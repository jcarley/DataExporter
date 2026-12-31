use crate::error::{AppError, file_error};
use crate::model::{Connection, Setup};
use age::secrecy::SecretString;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

const CONNECTIONS: &str = "connections.enc";
const SELECTIONS: &str = "selections.json";

fn internal(what: &str, e: impl std::fmt::Display) -> AppError {
    AppError::Internal { message: format!("{what}: {e}") }
}

/// Writes to a temp file beside the target, then renames over it.
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), AppError> {
    std::fs::create_dir_all(dir).map_err(|e| file_error("create the folder", dir, e))?;
    let tmp = dir.join(format!("{name}.tmp"));
    let write = |mut f: std::fs::File| std::io::Write::write_all(&mut f, bytes).and_then(|_| f.sync_all());
    std::fs::File::create(&tmp).and_then(write).map_err(|e| file_error("write", &tmp, e))?;
    let target = dir.join(name);
    std::fs::rename(&tmp, &target).map_err(|e| file_error("replace", &target, e))
}

/// An error rather than `false` when it can't tell: "no saved setups" lets the user save over the file.
pub fn connections_exists(dir: &Path) -> Result<bool, AppError> {
    let path = dir.join(CONNECTIONS);
    match std::fs::metadata(&path) {
        Ok(m) => Ok(m.is_file()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(file_error("check", &path, e)),
    }
}

pub fn save_setups(dir: &Path, setups: &[Setup], password: &str) -> Result<(), AppError> {
    let json = serde_json::to_vec(setups).map_err(|e| internal("serialise connections", e))?;
    #[allow(unused_mut)]
    let mut r = age::scrypt::Recipient::new(SecretString::from(password.to_string()));
    #[cfg(test)]
    r.set_work_factor(10); // keep tests fast
    let enc = age::encrypt(&r, &json).map_err(|e| internal("encrypt connections", e))?;
    write_atomic(dir, CONNECTIONS, &enc)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Saved {
    Setups(Vec<Setup>),
    /// Written before setups had names.
    Single { source: Connection, destination: Connection },
}

pub fn load_setups(dir: &Path, password: &str) -> Result<Vec<Setup>, AppError> {
    let path = dir.join(CONNECTIONS);
    let enc = std::fs::read(&path).map_err(|e| file_error("read", &path, e))?;
    let id = age::scrypt::Identity::new(SecretString::from(password.to_string()));
    // Any decrypt failure (bad password, tampering, corrupt file) is reported as a wrong password.
    let json = age::decrypt(&id, &enc).map_err(|_| AppError::WrongPassword)?;
    match serde_json::from_slice(&json).map_err(|_| AppError::WrongPassword)? {
        Saved::Setups(setups) => Ok(setups),
        Saved::Single { source, destination } => {
            let unticked = load_unticked(dir, &source)?;
            let name = if source.database.trim().is_empty() { "My setup".into() } else { source.database.trim().to_string() };
            Ok(vec![Setup { name, source, destination, unticked }])
        }
    }
}

pub fn delete_connections(dir: &Path) -> Result<(), AppError> {
    let path = dir.join(CONNECTIONS);
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(file_error("delete", &path, e)),
        _ => Ok(()),
    }
}

type Selections = BTreeMap<String, Vec<String>>;

fn selection_key(c: &Connection) -> String {
    format!("{}/{}", c.server.to_lowercase(), c.database.to_lowercase())
}

fn read_selections(dir: &Path) -> Result<Selections, AppError> {
    let path = dir.join(SELECTIONS);
    match std::fs::read(&path) {
        // A corrupt file only loses saved unticks; it must not block loading or saving.
        Ok(b) => Ok(serde_json::from_slice(&b).unwrap_or_else(|e| {
            log::warn!("ignoring the saved table selections in {}: {e}", path.display());
            Selections::new()
        })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Selections::new()),
        Err(e) => Err(file_error("read", &path, e)),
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

    fn setup(name: &str, unticked: &[&str]) -> Setup {
        Setup {
            name: name.into(),
            source: conn("srvA.example", "Db1"),
            destination: conn("localhost", "Local"),
            unticked: unticked.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn both() -> Vec<Setup> {
        vec![setup("Full", &[]), setup("No audit", &["dbo.AuditLog"])]
    }

    #[test]
    fn setups_round_trip_in_order() {
        let d = tempfile::tempdir().unwrap();
        save_setups(d.path(), &both(), "pw").unwrap();
        assert!(connections_exists(d.path()).unwrap());
        assert_eq!(load_setups(d.path(), "pw").unwrap(), both());
    }

    #[test]
    fn a_file_from_before_names_opens_as_one_setup_with_its_ticks() {
        let d = tempfile::tempdir().unwrap();
        let want = setup("Db1", &["dbo.AuditLog"]);
        save_unticked(d.path(), &want.source, &want.unticked).unwrap();
        let json = serde_json::to_vec(&serde_json::json!({ "source": want.source, "destination": want.destination })).unwrap();
        let mut r = age::scrypt::Recipient::new(SecretString::from("pw".to_string()));
        r.set_work_factor(10);
        std::fs::write(d.path().join(CONNECTIONS), age::encrypt(&r, &json).unwrap()).unwrap();
        assert_eq!(load_setups(d.path(), "pw").unwrap(), [want]);
    }

    /// Unix only: Windows reports a file in the folder's place as "not found".
    #[cfg(unix)]
    #[test]
    fn an_uncheckable_file_is_an_error_not_missing() {
        let d = tempfile::tempdir().unwrap();
        let not_a_folder = d.path().join("a-file");
        std::fs::write(&not_a_folder, "").unwrap();
        assert!(matches!(connections_exists(&not_a_folder), Err(AppError::Internal { .. })));
        assert_eq!(connections_exists(&d.path().join("missing")), Ok(false));
    }

    #[test]
    fn unlocking_without_a_file_names_it() {
        let d = tempfile::tempdir().unwrap();
        let e = load_setups(d.path(), "pw").unwrap_err().to_string();
        assert!(e.contains(&d.path().join(CONNECTIONS).display().to_string()), "{e}");
    }

    #[test]
    fn wrong_password_is_wrong_password() {
        let d = tempfile::tempdir().unwrap();
        save_setups(d.path(), &both(), "pw").unwrap();
        assert_eq!(load_setups(d.path(), "other"), Err(AppError::WrongPassword));
    }

    #[test]
    fn file_holds_no_plaintext() {
        let d = tempfile::tempdir().unwrap();
        save_setups(d.path(), &both(), "pw").unwrap();
        let bytes = std::fs::read(d.path().join("connections.enc")).unwrap();
        let has = |n: &str| bytes.windows(n.len()).any(|w| w == n.as_bytes());
        assert!(!has("Sup3rSecretPw") && !has("srvA.example"));
    }

    #[test]
    fn delete_keeps_selections() {
        let d = tempfile::tempdir().unwrap();
        let c = setup("Full", &[]);
        save_setups(d.path(), std::slice::from_ref(&c), "pw").unwrap();
        save_unticked(d.path(), &c.source, &["dbo.A".into()]).unwrap();
        delete_connections(d.path()).unwrap();
        delete_connections(d.path()).unwrap();
        assert!(!connections_exists(d.path()).unwrap());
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
}
