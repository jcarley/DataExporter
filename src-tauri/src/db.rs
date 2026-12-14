use crate::error::AppError;
use crate::model::{Auth, Connection, TableInfo, parse_server};
use crate::sqlpackage::scrub;
use futures_util::TryStreamExt;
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

pub async fn connect(c: &Connection, database: &str) -> Result<Client, AppError> {
    let parts = parse_server(&c.server);
    let mut cfg = Config::new();
    cfg.host(&parts.host);
    cfg.database(database);
    cfg.authentication(auth(c)?);
    if c.trust_server_certificate {
        cfg.trust_cert();
    }
    // An explicit port wins over an instance name; otherwise SQL Browser resolves the instance's port.
    let tcp = match (parts.port, &parts.instance) {
        (Some(port), _) => {
            cfg.port(port);
            TcpStream::connect((parts.host.as_str(), port)).await
        }
        (None, Some(instance)) => {
            cfg.instance_name(instance);
            TcpStream::connect_named(&cfg).await.map_err(|e| std::io::Error::other(e.to_string()))
        }
        (None, None) => TcpStream::connect((parts.host.as_str(), 1433)).await,
    }
    .map_err(|e| conn_err(c, e))?;
    tcp.set_nodelay(true).map_err(|e| conn_err(c, e))?;
    Client::connect(cfg, tcp.compat_write()).await.map_err(|e| conn_err(c, e))
}

pub async fn test_connection(c: &Connection) -> Result<(), AppError> {
    connect(c, &c.database).await.map(drop)
}

pub async fn list_tables(c: &Connection) -> Result<Vec<TableInfo>, AppError> {
    let mut client = connect(c, &c.database).await?;
    let sql = "SELECT s.name, t.name, CAST(COALESCE(SUM(p.rows), 0) AS bigint) \
        FROM sys.tables t \
        JOIN sys.schemas s ON s.schema_id = t.schema_id \
        LEFT JOIN sys.partitions p ON p.object_id = t.object_id AND p.index_id IN (0, 1) \
        WHERE t.is_ms_shipped = 0 \
        GROUP BY s.name, t.name ORDER BY s.name, t.name";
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
        })
        .collect())
}
