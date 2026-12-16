use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Auth {
    Sql,
    Windows,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub server: String,
    pub database: String,
    pub auth: Auth,
    pub username: Option<String>,
    pub password: Option<String>,
    pub trust_server_certificate: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub name: String,
    pub source: Connection,
    pub destination: Connection,
    /// `schema.table` of each table whose data is not copied.
    pub unticked: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableInfo {
    pub schema: String,
    pub name: String,
    pub row_count: i64,
    /// `None` when bulk copy will do.
    pub row_by_row: Option<RowByRow>,
}

/// Whether a table will be copied with INSERTs, as far as its metadata can tell.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RowByRow {
    /// It has an xml or image column.
    Always,
    /// It stores enough long data to hold a value over 64 KB; only reading the rows would tell.
    Maybe,
}

impl TableInfo {
    pub fn key(&self) -> String {
        format!("{}.{}", self.schema, self.name)
    }
}

pub fn quote_ident(s: &str) -> String {
    format!("[{}]", s.replace(']', "]]"))
}

/// Quoted when needed; unquoted spaces at the ends would be dropped.
pub(crate) fn ado_value(v: &str) -> String {
    if v != v.trim() || v.contains([';', '"', '\'', '{', '}', '=']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

/// ADO.NET connection string for `c`, targeting `database`.
pub fn ado_string(c: &Connection, database: &str) -> String {
    let mut s = format!("Server={};Database={}", ado_value(&c.server), ado_value(database));
    match c.auth {
        Auth::Windows => s.push_str(";Integrated Security=True"),
        Auth::Sql => {
            s.push_str(&format!(
                ";User ID={};Password={}",
                ado_value(c.username.as_deref().unwrap_or("")),
                ado_value(c.password.as_deref().unwrap_or(""))
            ));
        }
    }
    if c.trust_server_certificate {
        s.push_str(";TrustServerCertificate=True");
    }
    s
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServerParts {
    pub host: String,
    pub instance: Option<String>,
    pub port: Option<u16>,
}

/// Parses `[tcp:]host[\instance][,port]`.
pub fn parse_server(server: &str) -> ServerParts {
    let s = server.trim();
    let s = match s.get(..4) {
        Some(p) if p.eq_ignore_ascii_case("tcp:") => &s[4..],
        _ => s,
    };
    let (rest, port) = match s.split_once(',') {
        Some((r, p)) => (r, p.trim().parse().ok()),
        None => (s, None),
    };
    let (host, instance) = match rest.split_once('\\') {
        Some((h, i)) => (h, Some(i.to_string())),
        None => (rest, None),
    };
    ServerParts { host: host.trim().to_string(), instance, port }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn(server: &str, db: &str) -> Connection {
        Connection {
            server: server.into(),
            database: db.into(),
            auth: Auth::Sql,
            username: Some("sa".into()),
            password: Some("p;a\"s'w{o}r=d".into()),
            trust_server_certificate: true,
        }
    }

    #[test]
    fn quote_ident_escapes_bracket() {
        assert_eq!(quote_ident("a]b"), "[a]]b]");
        assert_eq!(quote_ident("Order Lines"), "[Order Lines]");
    }

    #[test]
    fn ado_string_quotes_special_password() {
        let s = ado_string(&conn("localhost,14331", "X"), "Db");
        assert!(s.contains("Password=\"p;a\"\"s'w{o}r=d\""), "{s}");
        assert!(s.contains("Server=localhost,14331"));
        assert!(s.contains("Database=Db"));
        assert!(s.contains("TrustServerCertificate=True"));
        let mut w = conn("localhost", "X");
        w.auth = Auth::Windows;
        let s = ado_string(&w, "Db");
        assert!(s.contains("Integrated Security=True"));
        assert!(!s.contains("User ID"));
    }

    #[test]
    fn ado_value_keeps_spaces_at_the_ends() {
        assert_eq!(ado_value("pw "), "\"pw \"");
        assert_eq!(ado_value(" pw"), "\" pw\"");
        assert_eq!(ado_value("p w"), "p w");
    }

    #[test]
    fn table_key() {
        let t = TableInfo { schema: "dbo".into(), name: "T".into(), row_count: 1, row_by_row: None };
        assert_eq!(t.key(), "dbo.T");
    }

    #[test]
    fn parse_server_forms() {
        let p = parse_server("tcp:localhost,14331");
        assert_eq!((p.host.as_str(), p.instance, p.port), ("localhost", None, Some(14331)));
        let p = parse_server("MYPC\\SQL2022");
        assert_eq!((p.host.as_str(), p.instance.as_deref(), p.port), ("MYPC", Some("SQL2022"), None));
        assert_eq!(parse_server(".").host, ".");
        let p = parse_server("TCP:h\\i,1433");
        assert_eq!((p.host.as_str(), p.instance.as_deref(), p.port), ("h", Some("i"), Some(1433)));
    }
}
