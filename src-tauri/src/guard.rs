use crate::error::AppError;
use crate::model::{Connection, parse_server};

pub fn is_local_server(server: &str, machine_name: &str) -> bool {
    let host = parse_server(server).host.to_lowercase();
    ["localhost", ".", "(local)", "127.0.0.1"].contains(&host.as_str())
        || (!machine_name.is_empty() && host == machine_name.to_lowercase())
}

pub fn check_destination(source: &Connection, dest: &Connection, machine_name: &str) -> Result<(), AppError> {
    if !is_local_server(&dest.server, machine_name) {
        return Err(AppError::DestinationNotLocal);
    }
    // Local aliases collapse to "localhost"; a missing port means the default 1433 unless an instance is named.
    let norm = |s: &str| {
        let p = parse_server(s);
        let host = if is_local_server(s, machine_name) { "localhost".to_string() } else { p.host.to_lowercase() };
        let port = p.port.or(if p.instance.is_none() { Some(1433) } else { None });
        (host, p.instance.map(|i| i.to_lowercase()), port)
    };
    if norm(&source.server) == norm(&dest.server) && source.database.eq_ignore_ascii_case(&dest.database) {
        return Err(AppError::DestinationIsSource);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Auth;

    fn c(server: &str, db: &str) -> Connection {
        Connection {
            server: server.into(),
            database: db.into(),
            auth: Auth::Windows,
            username: None,
            password: None,
            trust_server_certificate: false,
        }
    }

    #[test]
    fn is_local_server_accepts_local_forms() {
        for s in ["localhost", "LOCALHOST\\SQL2022", ".", "(local)", "127.0.0.1,1433", "tcp:localhost,14332"] {
            assert!(is_local_server(s, "mypc"), "{s}");
        }
        assert!(is_local_server("MYPC\\inst", "mypc"));
        assert!(!is_local_server("testsql01", "mypc"));
        assert!(!is_local_server("10.0.0.5", "mypc"));
        assert!(!is_local_server("MYPC", ""));
    }

    #[test]
    fn check_destination_rejects_same_as_source() {
        let src = c("localhost,14331", "Db");
        assert_eq!(check_destination(&src, &c("localhost,14331", "DB"), "m"), Err(AppError::DestinationIsSource));
        assert_eq!(check_destination(&src, &c("localhost,14331", "Db2"), "m"), Ok(()));
    }

    #[test]
    fn check_destination_treats_aliases_as_same_server() {
        for (s, d) in [(".", "localhost"), ("localhost", "localhost,1433"), ("(local)", "127.0.0.1"), ("MYPC", "localhost")] {
            assert_eq!(check_destination(&c(s, "Db"), &c(d, "Db"), "mypc"), Err(AppError::DestinationIsSource), "{s} vs {d}");
        }
        assert_eq!(check_destination(&c("localhost,14331", "SeedDb"), &c("localhost,14332", "SeedLocal"), "m"), Ok(()));
        assert_eq!(check_destination(&c("localhost,14331", "Db"), &c("localhost,14332", "Db"), "m"), Ok(()));
    }

    #[test]
    fn check_destination_rejects_remote() {
        assert_eq!(check_destination(&c("x", "Db"), &c("testsql01", "Db"), "m"), Err(AppError::DestinationNotLocal));
    }
}
