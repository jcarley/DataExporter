use crate::error::AppError;
use crate::model::{Auth, Connection, RowByRow, TableInfo, parse_server};
use crate::sqlpackage::scrub;
use futures_util::TryStreamExt;
use socket2::{SockRef, TcpKeepalive};
use std::time::Duration;
use tiberius::{AuthMethod, Config, SqlBrowser};
use tokio::net::TcpStream;
use tokio_util::compat::TokioAsyncWriteCompatExt;

pub type Client = tiberius::Client<tokio_util::compat::Compat<TcpStream>>;

fn conn_err(c: &Connection, e: impl std::fmt::Display) -> AppError {
    let secrets: Vec<&str> = c.password.as_deref().into_iter().collect();
    AppError::Connection { message: scrub(&e.to_string(), &secrets) }
}

fn auth(c: &Connection) -> Result<AuthMethod, AppError> {
    match c.auth {
        Auth::Sql => Ok(AuthMethod::sql_server(c.username.as_deref().unwrap_or(""), c.password.as_deref().unwrap_or(""))),
        #[cfg(windows)]
        Auth::Windows => Ok(AuthMethod::Integrated),
        #[cfg(not(windows))]
        Auth::Windows => Err(AppError::Connection { message: "Windows authentication is only available on Windows.".into() }),
    }
}

/// `.` and `(local)` mean this machine to SQL Server tools, but not to DNS.
fn tcp_host(host: &str) -> &str {
    if host == "." || host.eq_ignore_ascii_case("(local)") { "localhost" } else { host }
}

/// Keepalive fails the run a few minutes after the server goes silent (sleep, VPN drop) instead of waiting forever.
fn tune(tcp: &TcpStream) -> std::io::Result<()> {
    tcp.set_nodelay(true)?;
    let probes = TcpKeepalive::new().with_time(Duration::from_secs(60)).with_interval(Duration::from_secs(10));
    SockRef::from(tcp).set_tcp_keepalive(&probes)
}

pub async fn connect(c: &Connection, database: &str) -> Result<Client, AppError> {
    let parts = parse_server(&c.server);
    let host = tcp_host(&parts.host);
    let mut cfg = Config::new();
    cfg.host(host); // also where SQL Browser is asked for a named instance's port
    cfg.database(database);
    cfg.authentication(auth(c)?);
    // SQL Server can store half an emoji; it arrives as U+FFFD instead of failing the run.
    cfg.lossy_utf16_decoding(true);
    if c.trust_server_certificate {
        cfg.trust_cert();
    }
    // An explicit port wins over an instance name; otherwise SQL Browser resolves the instance's port.
    let tcp = match (parts.port, &parts.instance) {
        (Some(port), _) => {
            cfg.port(port);
            TcpStream::connect((host, port)).await
        }
        (None, Some(instance)) => {
            cfg.instance_name(instance);
            TcpStream::connect_named(&cfg).await.map_err(|e| std::io::Error::other(e.to_string()))
        }
        (None, None) => TcpStream::connect((host, 1433)).await,
    }
    .map_err(|e| conn_err(c, e))?;
    tune(&tcp).map_err(|e| conn_err(c, e))?;
    Client::connect(cfg, tcp.compat_write()).await.map_err(|e| conn_err(c, e))
}

pub async fn test_connection(c: &Connection) -> Result<(), AppError> {
    connect(c, &c.database).await.map(drop)
}

/// SQL condition on a `sys.tables t` row: tiberius 0.13's bulk copy can't send one of its columns' types.
pub const NEEDS_INSERTS: &str = "EXISTS (SELECT 1 FROM sys.columns c WHERE c.object_id = t.object_id AND c.is_computed = 0 AND TYPE_NAME(c.system_type_id) IN ('xml', 'image'))";

pub async fn list_tables(c: &Connection) -> Result<Vec<TableInfo>, AppError> {
    let mut client = connect(c, &c.database).await?;
    // A value over 64 KB fills at least 9 of the 8 KB pages SQL Server keeps long values in (allocation unit type 2).
    // shortcut: a columnstore table can compress one into fewer and go unmarked; count any page for those if it matters.
    let sql = format!("SELECT s.name, t.name, CAST(COALESCE(SUM(p.rows), 0) AS bigint), \
          CASE WHEN {NEEDS_INSERTS} THEN 'always' \
               WHEN EXISTS (SELECT 1 FROM sys.columns c WHERE c.object_id = t.object_id AND c.is_computed = 0 AND c.max_length = -1) \
                AND l.pages >= 9 THEN 'maybe' END \
        FROM sys.tables t \
        JOIN sys.schemas s ON s.schema_id = t.schema_id \
        LEFT JOIN sys.partitions p ON p.object_id = t.object_id AND p.index_id IN (0, 1) \
        LEFT JOIN (SELECT lp.object_id, SUM(a.used_pages) AS pages FROM sys.partitions lp \
            JOIN sys.allocation_units a ON a.container_id = lp.partition_id AND a.type = 2 \
            WHERE lp.index_id IN (0, 1) GROUP BY lp.object_id) l ON l.object_id = t.object_id \
        WHERE t.is_ms_shipped = 0 \
        GROUP BY s.name, t.name, t.object_id, l.pages ORDER BY s.name, t.name");
    let rows = client
        .simple_query(sql)
        .await
        .map_err(|e| conn_err(c, e))?
        .into_row_stream()
        .try_collect::<Vec<_>>()
        .await
        .map_err(|e| conn_err(c, e))?;
    Ok(rows
        .iter()
        .map(|r| TableInfo {
            schema: r.get::<&str, _>(0).unwrap_or_default().to_string(),
            name: r.get::<&str, _>(1).unwrap_or_default().to_string(),
            row_count: r.get::<i64, _>(2).unwrap_or(0),
            row_by_row: match r.get::<&str, _>(3) {
                Some("always") => Some(RowByRow::Always),
                Some(_) => Some(RowByRow::Maybe),
                None => None,
            },
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{tcp_host, tune};

    #[tokio::test]
    async fn connections_probe_a_silent_server() {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tcp = tokio::net::TcpStream::connect(server.local_addr().unwrap()).await.unwrap();
        tune(&tcp).unwrap();
        assert!(socket2::SockRef::from(&tcp).keepalive().unwrap());
    }

    #[test]
    fn local_aliases_connect_to_localhost() {
        for h in [".", "(local)", "(LOCAL)"] {
            assert_eq!(tcp_host(h), "localhost", "{h}");
        }
        assert_eq!(tcp_host("MYPC"), "MYPC");
        assert_eq!(tcp_host("127.0.0.1"), "127.0.0.1");
    }
}
