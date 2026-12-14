use crate::error::AppError;
use crate::model::{Connection, Connections, TableInfo};
use age::secrecy::SecretString;
use std::collections::BTreeMap;
use std::path::Path;

const CONNECTIONS: &str = "connections.enc";
const SELECTIONS: &str = "selections.json";

fn internal(what: &str, e: impl std::fmt::Display) -> AppError {
    AppError::Internal { message: format!("{what}: {e}") }
}

/// Writes to a temp file beside the target, then renames over it.
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), AppError> {
    std::fs::create_dir_all(dir).map_err(|e| internal("create settings folder", e))?;
    let tmp = dir.join(format!("{name}.tmp"));
    let write = |mut f: std::fs::File| std::io::Write::write_all(&mut f, bytes).and_then(|_| f.sync_all());
    std::fs::File::create(&tmp).and_then(write).map_err(|e| internal("write settings", e))?;
    std::fs::rename(&tmp, dir.join(name)).map_err(|e| internal("replace settings", e))
}

pub fn connections_exists(dir: &Path) -> bool {
    dir.join(CONNECTIONS).is_file()
}

pub fn save_connections(dir: &Path, c: &Connections, password: &str) -> Result<(), AppError> {
    let json = serde_json::to_vec(c).map_err(|e| internal("serialise connections", e))?;
    #[allow(unused_mut)]
    let mut r = age::scrypt::Recipient::new(SecretString::from(password.to_string()));
    #[cfg(test)]
    r.set_work_factor(10); // keep tests fast
    let enc = age::encrypt(&r, &json).map_err(|e| internal("encrypt connections", e))?;
    write_atomic(dir, CONNECTIONS, &enc)
}

pub fn load_connections(dir: &Path, password: &str) -> Result<Connections, AppError> {
    let enc = std::fs::read(dir.join(CONNECTIONS)).map_err(|e| internal("read connections", e))?;
    let id = age::scrypt::Identity::new(SecretString::from(password.to_string()));
    // Any decrypt failure (bad password, tampering, corrupt file) is reported as a wrong password.
    let json = age::decrypt(&id, &enc).map_err(|_| AppError::WrongPassword)?;
    serde_json::from_slice(&json).map_err(|_| AppError::WrongPassword)
}

pub fn delete_connections(dir: &Path) -> Result<(), AppError> {
    match std::fs::remove_file(dir.join(CONNECTIONS)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(internal("delete connections", e)),
        _ => Ok(()),
    }
}

type Selections = BTreeMap<String, Vec<String>>;

fn selection_key(c: &Connection) -> String {
    format!("{}/{}", c.server.to_lowercase(), c.database.to_lowercase())
}

fn read_selections(dir: &Path) -> Result<Selections, AppError> {
    match std::fs::read(dir.join(SELECTIONS)) {
        // A corrupt file only loses saved unticks; it must not block loading or saving.
        Ok(b) => Ok(serde_json::from_slice(&b).unwrap_or_default()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Selections::new()),
        Err(e) => Err(internal("read selections", e)),
    }
}

pub fn load_unticked(dir: &Path, source: &Connection) -> Result<Vec<String>, AppError> {
    Ok(read_selections(dir)?.remove(&selection_key(source)).unwrap_or_default())
}

pub fn save_unticked(dir: &Path, source: &Connection, unticked: &[String]) -> Result<(), AppError> {
    let mut all = read_selections(dir)?;
    all.insert(selection_key(source), unticked.to_vec());
    let json = serde_json::to_vec_pretty(&all).map_err(|e| internal("serialise selections", e))?;
    write_atomic(dir, SELECTIONS, &json)
}

/// Saved keys that still exist live (case-insensitive), returned in the live casing.
pub fn applicable_unticked(saved: &[String], live: &[TableInfo]) -> Vec<String> {
    live.iter()
        .map(TableInfo::key)
        .filter(|k| saved.iter().any(|s| s.eq_ignore_ascii_case(k)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Auth;

    fn conn(server: &str, db: &str) -> Connection {
        Connection {
            server: server.into(),
            database: db.into(),
            auth: Auth::Sql,
            username: Some("sa".into()),
            password: Some("Sup3rSecretPw".into()),
            trust_server_certificate: true,
        }
    }

    fn both() -> Connections {
        Connections { source: conn("srvA.example", "Db1"), destination: conn("localhost", "Local") }
    }

    fn t(schema: &str, name: &str) -> TableInfo {
        TableInfo { schema: schema.into(), name: name.into(), row_count: 0 }
    }

    #[test]
    fn connections_round_trip() {
        let d = tempfile::tempdir().unwrap();
        save_connections(d.path(), &both(), "pw").unwrap();
        assert!(connections_exists(d.path()));
        assert_eq!(load_connections(d.path(), "pw").unwrap(), both());
    }

    #[test]
    fn wrong_password_is_wrong_password() {
        let d = tempfile::tempdir().unwrap();
        save_connections(d.path(), &both(), "pw").unwrap();
        assert_eq!(load_connections(d.path(), "other"), Err(AppError::WrongPassword));
    }

    #[test]
    fn file_holds_no_plaintext() {
        let d = tempfile::tempdir().unwrap();
        save_connections(d.path(), &both(), "pw").unwrap();
        let bytes = std::fs::read(d.path().join("connections.enc")).unwrap();
        let has = |n: &str| bytes.windows(n.len()).any(|w| w == n.as_bytes());
        assert!(!has("Sup3rSecretPw") && !has("srvA.example"));
    }

    #[test]
    fn delete_keeps_selections() {
        let d = tempfile::tempdir().unwrap();
        let c = both();
        save_connections(d.path(), &c, "pw").unwrap();
        save_unticked(d.path(), &c.source, &["dbo.A".into()]).unwrap();
        delete_connections(d.path()).unwrap();
        delete_connections(d.path()).unwrap();
        assert!(!connections_exists(d.path()));
        assert_eq!(load_unticked(d.path(), &c.source).unwrap(), vec!["dbo.A".to_string()]);
    }

    #[test]
    fn selections_keyed_by_source() {
        let d = tempfile::tempdir().unwrap();
        save_unticked(d.path(), &conn("srvA", "Db1"), &["dbo.A".into()]).unwrap();
        save_unticked(d.path(), &conn("srvA", "Db3"), &["dbo.B".into()]).unwrap();
        assert!(load_unticked(d.path(), &conn("srvA", "Db2")).unwrap().is_empty());
        assert_eq!(load_unticked(d.path(), &conn("SRVA", "db1")).unwrap(), vec!["dbo.A".to_string()]);
        assert_eq!(load_unticked(d.path(), &conn("srvA", "Db3")).unwrap(), vec!["dbo.B".to_string()]);
    }

    #[test]
    fn corrupt_selections_read_as_empty_and_are_replaced() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("selections.json"), b"{ not json").unwrap();
        let c = conn("srvA", "Db1");
        assert!(load_unticked(d.path(), &c).unwrap().is_empty());
        save_unticked(d.path(), &c, &["dbo.A".into()]).unwrap();
        assert_eq!(load_unticked(d.path(), &c).unwrap(), vec!["dbo.A".to_string()]);
    }

    #[test]
    fn applicable_unticked_is_case_insensitive() {
        let live = [t("dbo", "Customer"), t("dbo", "New")];
        let saved = ["dbo.customer".to_string(), "dbo.Gone".to_string()];
        assert_eq!(applicable_unticked(&saved, &live), vec!["dbo.Customer".to_string()]);
    }
}
