//! Needs the Docker servers in docker/README.md: `cargo test --test integration -- --ignored`.
use dataexporter_lib::db;
use dataexporter_lib::error::AppError;
use dataexporter_lib::model::{Auth, Connection};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set; see docker/README.md"))
}

fn conn(server_var: &str, database: &str) -> Connection {
    Connection {
        server: env(server_var),
        database: database.into(),
        auth: Auth::Sql,
        username: Some("sa".into()),
        password: Some(env("DX_PASSWORD")),
        trust_server_certificate: true,
    }
}

pub fn source() -> Connection {
    conn("DX_SOURCE", "SeedDb")
}

#[allow(dead_code)]
pub fn dest() -> Connection {
    conn("DX_DEST", "SeedLocal")
}

#[tokio::test]
#[ignore]
async fn connects_to_source() {
    db::test_connection(&source()).await.unwrap();
}

#[tokio::test]
#[ignore]
async fn connects_to_dest() {
    db::connect(&dest(), "master").await.unwrap();
}

#[tokio::test]
#[ignore]
async fn bad_password_is_connection_error_without_password() {
    let mut c = source();
    c.password = Some("Wrong#Pass9".into());
    match db::test_connection(&c).await {
        Err(AppError::Connection { message }) => assert!(!message.contains("Wrong#Pass9"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
#[ignore]
async fn lists_seed_tables() {
    let t = db::list_tables(&source()).await.unwrap();
    assert_eq!(t.iter().find(|t| t.key() == "dbo.Customer").unwrap().row_count, 1000);
    assert!(t.iter().any(|t| t.key() == "dbo.Order Lines"));
}

#[tokio::test]
async fn windows_auth_is_rejected_off_windows() {
    if cfg!(windows) {
        return;
    }
    let mut c = Connection { server: "localhost".into(), database: "x".into(), auth: Auth::Windows, username: None, password: None, trust_server_certificate: true };
    c.server = "localhost,1".into();
    match db::test_connection(&c).await {
        Err(AppError::Connection { message }) => assert_eq!(message, "Windows authentication is only available on Windows."),
        other => panic!("{other:?}"),
    }
}
