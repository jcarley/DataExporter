//! Needs the Docker servers in docker/README.md: `cargo test --test integration -- --ignored`.
use dataexporter_lib::refresh::{self, RefreshEvent, RunSummary};
use dataexporter_lib::{db, sqlpackage};
use dataexporter_lib::error::AppError;
use dataexporter_lib::runlog::RunLog;
use dataexporter_lib::model::{Auth, Connection, RowByRow};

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
    let mark = |key| t.iter().find(|t| t.key() == key).unwrap().row_by_row;
    assert_eq!((mark("dbo.Documents"), mark("dbo.Pictures")), (Some(RowByRow::Always), Some(RowByRow::Always)));
    assert_eq!(mark("dbo.Notes"), Some(RowByRow::Maybe));
    assert_eq!((mark("dbo.Customer"), mark("dbo.NoteTags")), (None, None));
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

// ---- refresh pipeline (share SeedLocal: run with --test-threads=1) ----

const SELECTED: [&str; 3] = ["dbo.Customer", "dbo.Order Lines", "dbo.Invoice"];

/// The run's result and the text of its log.
async fn refresh_from(src: &Connection, dest: &Connection, tables: &[&str]) -> (Result<RunSummary, AppError>, String) {
    refresh_hooked(src, dest, tables, |_| {}).await
}

/// `refresh_from` with a hook that sees every progress event.
async fn refresh_hooked(src: &Connection, dest: &Connection, tables: &[&str], emit: impl Fn(RefreshEvent) + Send + Sync) -> (Result<RunSummary, AppError>, String) {
    let exe = sqlpackage::locate().expect("sqlpackage not found on PATH; see the sqlpackage note in docker/README.md");
    let tables: Vec<String> = tables.iter().map(|t| t.to_string()).collect();
    let dir = tempfile::tempdir().unwrap();
    let secrets = [src.password.clone(), dest.password.clone()].into_iter().flatten().collect();
    let mut log = RunLog::create(dir.path(), secrets);
    let r = refresh::run(&exe, src, dest, &tables, "", emit, &mut log).await;
    let text = std::fs::read_to_string(log.path().expect("log enabled")).unwrap();
    (r, text)
}

async fn refresh_with(dest: &Connection, tables: &[&str]) -> (Result<RunSummary, AppError>, String) {
    refresh_from(&source(), dest, tables).await
}

async fn refresh_seed() -> RunSummary {
    refresh_with(&dest(), &SELECTED).await.0.unwrap()
}

async fn exec(c: &Connection, db: &str, sql: &str) {
    let mut cl = db::connect(c, db).await.unwrap();
    cl.simple_query(sql).await.unwrap().into_results().await.unwrap();
}

/// First column of the first row, which the SQL must CAST to bigint.
async fn scalar(c: &Connection, db: &str, sql: &str) -> i64 {
    let mut cl = db::connect(c, db).await.unwrap();
    let row = cl.simple_query(sql).await.unwrap().into_row().await.unwrap().expect(sql);
    row.get::<i64, _>(0).expect(sql)
}

async fn strings(c: &Connection, db: &str, sql: &str) -> Vec<String> {
    let mut cl = db::connect(c, db).await.unwrap();
    let rows = cl.simple_query(sql).await.unwrap().into_first_result().await.unwrap();
    rows.iter().map(|r| r.get::<&str, _>(0).unwrap().to_string()).collect()
}

async fn local(sql: &str) -> i64 {
    scalar(&dest(), "SeedLocal", sql).await
}

#[tokio::test]
#[ignore]
async fn refresh_into_missing_database() {
    exec(&dest(), "master", "IF DB_ID('SeedLocal') IS NOT NULL BEGIN ALTER DATABASE SeedLocal SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE SeedLocal; END").await;
    refresh_seed().await;
}

#[tokio::test]
#[ignore]
async fn refresh_copies_data_and_identity() {
    let s = refresh_seed().await;
    assert_eq!((s.tables_copied, s.rows_copied), (3, 1000 + 5000 + 100), "{s:?}");
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.Customer").await, 1000);
    for agg in ["MIN", "MAX"] {
        let q = format!("SELECT CAST({agg}(Id) AS bigint) FROM dbo.Customer");
        assert_eq!(local(&q).await, scalar(&source(), "SeedDb", &q).await, "{agg}(Id)");
    }
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.[Order Lines]").await, 5000);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.AuditLog").await, 0);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.Invoice").await, 100);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.Invoice WHERE Gross IS NULL OR Gross <> Net + Vat OR RowVer IS NULL").await, 0);
}

#[tokio::test]
#[ignore]
async fn refresh_skips_and_lists_linked_server_objects() {
    let s = refresh_seed().await;
    println!("skipped: {:#?}", s.skipped);
    let names: Vec<&str> = s.skipped.iter().map(|o| o.object.as_str()).collect();
    assert!(names.contains(&"View [dbo].[RemoteCustomers]"), "{names:?}");
    assert!(names.contains(&"View [dbo].[RemoteCustomerCount]"), "{names:?}");
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM sys.objects WHERE object_id IN (OBJECT_ID('dbo.GetCustomer'), OBJECT_ID('dbo.Fullname'))").await, 2);
    // Every source view, procedure and function is on dest or listed as skipped; never silently missing.
    let q = "SELECT QUOTENAME(SCHEMA_NAME(schema_id)) + '.' + QUOTENAME(name) FROM sys.objects WHERE type IN ('V','P','FN','IF','TF') AND is_ms_shipped = 0";
    let on_dest = strings(&dest(), "SeedLocal", q).await;
    let src = strings(&source(), "SeedDb", q).await;
    assert!(src.contains(&"[dbo].[RemoteCustomerProc]".to_string()), "{src:?}");
    for o in src {
        let listed = s.skipped.iter().any(|k| k.object.ends_with(&format!(" {o}")));
        assert!(on_dest.contains(&o) || listed, "{o} is neither on dest nor in skipped: {:?}", s.skipped);
    }
}

#[tokio::test]
#[ignore]
async fn refresh_leaves_constraints_enabled_untrusted() {
    refresh_seed().await;
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM sys.foreign_keys WHERE is_disabled = 1").await, 0);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM sys.foreign_keys WHERE parent_object_id = OBJECT_ID('dbo.[Order Lines]') AND is_not_trusted = 1").await, 1);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM sys.triggers WHERE name = 'trg_Customer_Audit' AND is_disabled = 0").await, 1);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM sys.triggers WHERE is_disabled = 1").await, 0);
}

#[tokio::test]
#[ignore]
async fn refresh_restarts_sequence() {
    refresh_seed().await;
    assert!(local("SELECT CAST(NEXT VALUE FOR dbo.InvoiceNo AS bigint)").await > 500);
}

#[tokio::test]
#[ignore]
async fn refresh_twice_replaces_database() {
    refresh_seed().await;
    let s = refresh_seed().await;
    assert_eq!(s.rows_copied, 6100);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.Customer").await, 1000);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.[Order Lines]").await, 5000);
}

#[tokio::test]
#[ignore]
async fn refresh_rejects_unsupported_table() {
    // geography: CLR type tiberius 0.13 can't read.
    for ty in ["geography"] {
        exec(&source(), "SeedDb", &format!("IF OBJECT_ID('dbo.Odd') IS NOT NULL DROP TABLE dbo.Odd; CREATE TABLE dbo.Odd (Id int, V {ty})")).await;
        let r = refresh_with(&dest(), &["dbo.Customer", "dbo.Odd"]).await.0;
        exec(&source(), "SeedDb", "DROP TABLE dbo.Odd").await;
        match r {
            Err(AppError::RefreshFailed { step, table, message, .. }) => {
                assert_eq!((step.as_str(), table.as_deref()), ("data", Some("dbo.Odd")), "{ty}");
                assert_eq!(message, format!("This kind of table isn't supported yet: column [V] of type {ty}."));
            }
            other => panic!("{ty}: {other:?}"),
        }
    }
}

/// One line per row and column: the SHA-256 of the value's raw bytes, so any change to a value
/// (rounding, re-encoding, truncation) shows, and NULL stays distinct from empty.
async fn assert_every_column_exact(table: &str, columns: usize) {
    let cols = strings(&source(), "SeedDb", &format!("SELECT name FROM sys.columns WHERE object_id = OBJECT_ID('{table}') AND name <> 'Id' ORDER BY column_id")).await;
    assert_eq!(cols.len(), columns, "{cols:?}");
    let q = cols
        .iter()
        .map(|c| {
            let v = if c == "X" { "CAST(X AS nvarchar(max))".to_string() } else { format!("[{c}]") };
            format!("SELECT CONCAT(Id, ' {c} ', ISNULL(CONVERT(varchar(70), HASHBYTES('SHA2_256', CONVERT(varbinary(max), {v})), 1), 'NULL')) FROM {table}")
        })
        .collect::<Vec<_>>()
        .join(" UNION ALL ")
        + " ORDER BY 1";
    let (src, dst) = (strings(&source(), "SeedDb", &q).await, strings(&dest(), "SeedLocal", &q).await);
    assert_eq!(src.len(), 4 * columns);
    let diff: Vec<_> = src.iter().zip(&dst).filter(|(a, b)| a != b).collect();
    assert!(diff.is_empty() && src.len() == dst.len(), "changed values: {diff:#?}");
}

#[tokio::test]
#[ignore]
async fn refresh_copies_every_column_type_exactly() {
    let s = refresh_with(&dest(), &["dbo.AllTypes"]).await.0.unwrap();
    assert_eq!((s.tables_copied, s.rows_copied), (1, 4), "{s:?}");
    assert!(s.tables_row_by_row.is_empty(), "{s:?}");
    assert_every_column_exact("dbo.AllTypes", 26).await;
}

#[tokio::test]
#[ignore]
async fn refresh_copies_every_column_type_exactly_row_by_row() {
    let s = refresh_with(&dest(), &["dbo.AllTypesXml"]).await.0.unwrap();
    assert_eq!((s.tables_copied, s.rows_copied), (1, 4), "{s:?}");
    assert_eq!(s.tables_row_by_row, ["dbo.AllTypesXml"], "{s:?}");
    assert_every_column_exact("dbo.AllTypesXml", 27).await;
}

/// One "Id hash" line per row: the SHA-256 of `expr`'s bytes, with NULL kept distinct.
fn hash_lines(table: &str, expr: &str) -> String {
    format!("SELECT CONCAT(Id, ' ', ISNULL(CONVERT(varchar(70), HASHBYTES('SHA2_256', {expr}), 1), 'NULL')) FROM {table} ORDER BY Id")
}

async fn same_on_both(sql: &str) {
    let (src, dst) = (strings(&source(), "SeedDb", sql).await, strings(&dest(), "SeedLocal", sql).await);
    assert!(!src.is_empty(), "{sql}");
    let diff: Vec<_> = src.iter().zip(&dst).filter(|(a, b)| a != b).collect();
    assert!(diff.is_empty() && src.len() == dst.len(), "{sql}: {} vs {} rows, changed: {diff:#?}", src.len(), dst.len());
}

#[tokio::test]
#[ignore]
async fn refresh_falls_back_mid_stream_without_duplicates() {
    // Makes the bulk attempt take 4 seconds, far longer than the inserts that follow.
    let hook = |e: RefreshEvent| {
        if matches!(&e, RefreshEvent::TableStarted { table, row_by_row: false, .. } if table == "dbo.Notes") {
            std::thread::sleep(std::time::Duration::from_secs(4));
        }
    };
    let (r, log) = refresh_hooked(&source(), &dest(), &["dbo.Notes", "dbo.NoteTags"], hook).await;
    let s = r.unwrap();
    assert_eq!(s.tables_row_by_row, ["dbo.Notes"], "{s:?}");
    let notes = s.tables.iter().find(|t| t.table == "dbo.Notes").unwrap();
    assert!(notes.millis >= 4000, "the failed bulk attempt isn't in the time: {notes:?}");
    assert!(log.contains("dbo.Notes: 5000 rows via bulk → insert (value over 64 KB: ") && log.contains("exceed column limit"), "{log}");
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.Notes").await, 5000);
    assert_eq!(local("SELECT CAST(MAX(Id) AS bigint) FROM dbo.Notes").await, 5001);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.Notes WHERE Id = 17").await, 0);
    assert_eq!(local("SELECT CAST(IDENT_CURRENT('dbo.Notes') AS bigint)").await, 5001);
    // The seed really holds cp1252 bytes (euro is 0x80), so the Latin comparison proves a round trip.
    assert_eq!(scalar(&source(), "SeedDb", "SELECT CAST(COUNT(*) AS bigint) FROM dbo.Notes WHERE CHARINDEX(CHAR(128), Latin) > 0").await, 8);
    for col in ["Body", "Latin"] {
        same_on_both(&hash_lines("dbo.Notes", &format!("CONVERT(varbinary(max), {col})"))).await;
    }
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.NoteTags").await, 10);
}

#[tokio::test]
#[ignore]
async fn refresh_copies_xml_tables() {
    let (r, log) = refresh_with(&dest(), &["dbo.Documents"]).await;
    let s = r.unwrap();
    assert!(log.contains("dbo.Documents: 4 rows via insert (xml or image column)"), "{log}");
    assert_eq!(s.tables_row_by_row, ["dbo.Documents"], "{s:?}");
    assert_eq!((s.tables_copied, s.rows_copied), (1, 4), "{s:?}");
    same_on_both("SELECT CONCAT(Id, ' ', Title) FROM dbo.Documents ORDER BY Id").await;
    same_on_both(&hash_lines("dbo.Documents", "CONVERT(varbinary(max), CAST(Body AS nvarchar(max)))")).await;
}

#[tokio::test]
#[ignore]
async fn refresh_copies_image_columns() {
    let s = refresh_with(&dest(), &["dbo.Pictures"]).await.0.unwrap();
    assert_eq!((s.tables_row_by_row, s.rows_copied), (vec!["dbo.Pictures".to_string()], 4));
    same_on_both(&hash_lines("dbo.Pictures", "CONVERT(varbinary(max), Img)")).await;
    same_on_both(&hash_lines("dbo.Pictures", "CONVERT(varbinary(max), CONVERT(nvarchar(max), Note))")).await;
    same_on_both(&hash_lines("dbo.Pictures", "CONVERT(varbinary(max), CONVERT(varchar(max), Old))")).await;
}

#[tokio::test]
#[ignore]
async fn refresh_keeps_source_collation_and_uses_simple_recovery() {
    refresh_seed().await;
    let q = "SELECT CAST(DATABASEPROPERTYEX(DB_NAME(), 'Collation') AS nvarchar(128))";
    let src = strings(&source(), "SeedDb", q).await;
    assert_ne!(src, strings(&dest(), "master", "SELECT CAST(SERVERPROPERTY('Collation') AS nvarchar(128))").await, "seed must use a non-default collation");
    assert_eq!(strings(&dest(), "SeedLocal", q).await, src);
    assert_eq!(strings(&dest(), "master", "SELECT recovery_model_desc FROM sys.databases WHERE name = 'SeedLocal'").await, ["SIMPLE"]);
}

#[tokio::test]
#[ignore]
async fn source_failure_before_extract_is_labelled_extract() {
    let mut src = source();
    src.password = Some("Wrong#Pass9".into());
    match refresh_from(&src, &dest(), &["dbo.Customer"]).await.0 {
        Err(AppError::RefreshFailed { step, table: None, message, .. }) => {
            assert_eq!(step, "extract");
            assert!(!message.contains("Wrong#Pass9"), "{message}");
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
#[ignore]
async fn successful_run_writes_log() {
    let (r, log) = refresh_with(&dest(), &["dbo.Customer"]).await;
    r.unwrap();
    for want in ["Microsoft SQL Server", "Step { step: Extract }", "Step { step: Data }", "Step { step: Cleanup }", "dbo.Customer", "1000 rows via bulk", "Run succeeded"] {
        assert!(log.contains(want), "missing {want:?}:\n{log}");
    }
    assert!(!log.contains(&env("DX_PASSWORD")), "{log}");
}

#[tokio::test]
#[ignore]
async fn failed_run_writes_log_without_password() {
    let mut src = source();
    src.password = Some("Wrong#Pass9".into());
    let (r, log) = refresh_from(&src, &dest(), &["dbo.Customer"]).await;
    let e = r.unwrap_err();
    assert!(log.contains("Run failed") && log.contains(&e.to_string()), "{log}");
    assert!(!log.contains("Wrong#Pass9") && !log.contains(&env("DX_PASSWORD")), "{log}");
}

#[tokio::test]
#[ignore]
async fn data_failure_logs_path_and_columns_without_values() {
    // Between the schema and data steps, give the destination table a column the copy can't fill.
    let hook = |e: RefreshEvent| {
        if matches!(&e, RefreshEvent::TableStarted { table, .. } if table == "dbo.Customer") {
            std::thread::spawn(|| {
                tokio::runtime::Runtime::new().unwrap().block_on(exec(&dest(), "SeedLocal", "ALTER TABLE dbo.Customer ADD Broken int NOT NULL"))
            })
            .join()
            .unwrap();
        }
    };
    let (r, log) = refresh_hooked(&source(), &dest(), &["dbo.Customer"], hook).await;
    match r {
        Err(AppError::RefreshFailed { step, table, .. }) => assert_eq!((step.as_str(), table.as_deref()), ("data", Some("dbo.Customer"))),
        other => panic!("{other:?}"),
    }
    for want in [
        "dbo.Customer: copying via bulk",
        "dbo.Customer: source columns",
        "column [Id] int max_length=4 precision=10 scale=0 nullable=0 collation=- computed=0 identity=1; read as [Id]",
        "column [FirstName] nvarchar",
        "SELECT [Id], [FirstName]",
        "Run failed",
    ] {
        assert!(log.contains(want), "missing {want:?}:\n{log}");
    }
    let first = strings(&source(), "SeedDb", "SELECT TOP 1 FirstName FROM dbo.Customer ORDER BY Id").await;
    assert_eq!(first, ["First1"]);
    assert!(!log.contains("First1") && !log.contains("Last1") && !log.contains(&env("DX_PASSWORD")), "{log}");
}

#[tokio::test]
#[ignore]
async fn refresh_copies_four_tables_at_once_then_row_by_row_ones_singly() {
    let tables = ["dbo.Customer", "dbo.Order Lines", "dbo.AuditLog", "dbo.Invoice", "dbo.AllTypes", "dbo.NoteTags", "dbo.Documents", "dbo.Notes"];
    let events = std::sync::Mutex::new(Vec::new());
    let s = refresh_hooked(&source(), &dest(), &tables, |e| events.lock().unwrap().push(e)).await.0.unwrap();
    assert_eq!(s.tables_copied, tables.len(), "{s:?}");

    let (mut open, mut most, mut finished, mut deferred, mut rows_total) = (Vec::new(), 0, Vec::new(), Vec::new(), 0);
    for e in events.into_inner().unwrap() {
        match e {
            RefreshEvent::DataStarted { tables: n, .. } => assert_eq!(n, tables.len()),
            RefreshEvent::TableStarted { table, row_by_row, .. } => {
                assert!(!row_by_row || open.is_empty(), "{table} started beside {open:?}");
                open.push(table);
                most = most.max(open.len());
            }
            RefreshEvent::TableFinished { table, rows } => {
                open.retain(|t| *t != table);
                finished.push(table);
                rows_total += rows;
            }
            RefreshEvent::TableDeferred { table } => {
                open.retain(|t| *t != table);
                deferred.push(table);
            }
            _ => {}
        }
    }
    assert_eq!((most, open.len()), (4, 0));
    assert_eq!(deferred, ["dbo.Notes"]);
    assert_eq!(finished[6..], ["dbo.Documents", "dbo.Notes"]);
    assert_eq!(rows_total, s.rows_copied);

    assert_eq!(s.tables.iter().map(|t| t.table.as_str()).collect::<Vec<_>>(), finished);
    assert!(s.copy_millis > 0 && s.tables.iter().all(|t| t.millis <= s.copy_millis), "{s:?}");
    for t in &s.tables {
        // SQL Server's own figure for the same thing, from a different view.
        let want = local(&format!(
            "SELECT CAST(SUM(in_row_data_page_count + lob_used_page_count + row_overflow_used_page_count) * 8192 AS bigint) \
             FROM sys.dm_db_partition_stats WHERE object_id = OBJECT_ID('{}') AND index_id IN (0, 1)", t.table)).await;
        assert!(want > 0 && t.bytes == want, "{}: {} vs {want}", t.table, t.bytes);
    }
    for t in tables {
        let q = format!("SELECT CAST(COUNT(*) AS bigint) FROM {}", t.replace("Order Lines", "[Order Lines]"));
        assert_eq!(local(&q).await, scalar(&source(), "SeedDb", &q).await, "{t}");
    }
}

#[tokio::test]
#[ignore]
async fn one_failed_table_fails_the_run_and_is_named() {
    // Smaller than Order Lines, so both are being copied when Customer fails.
    let hook = |e: RefreshEvent| {
        if matches!(&e, RefreshEvent::DataStarted { .. }) {
            std::thread::spawn(|| {
                tokio::runtime::Runtime::new().unwrap().block_on(exec(&dest(), "SeedLocal", "ALTER TABLE dbo.Customer ADD Broken int NOT NULL"))
            })
            .join()
            .unwrap();
        }
    };
    let (r, log) = refresh_hooked(&source(), &dest(), &["dbo.Customer", "dbo.Order Lines", "dbo.Documents"], hook).await;
    match r {
        Err(AppError::RefreshFailed { step, table, .. }) => assert_eq!((step.as_str(), table.as_deref()), ("data", Some("dbo.Customer"))),
        other => panic!("{other:?}"),
    }
    assert!(log.contains("dbo.Customer: source columns") && !log.contains("dbo.Documents: copying"), "{log}");
}

#[tokio::test]
#[ignore]
async fn refresh_rejects_unknown_table() {
    match refresh_with(&dest(), &["dbo.NoSuchTable"]).await.0 {
        Err(AppError::RefreshFailed { step, table, .. }) => assert_eq!((step.as_str(), table.as_deref()), ("data", Some("dbo.NoSuchTable"))),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
#[ignore]
async fn refresh_refuses_source_as_dest() {
    let (r, log) = refresh_with(&source(), &SELECTED).await;
    assert_eq!(r, Err(AppError::DestinationIsSource));
    assert!(log.contains("Run failed") && log.contains("the destination is the same as the source"), "{log}");
    assert_eq!(scalar(&source(), "master", "SELECT CAST(COUNT(*) AS bigint) FROM sys.databases WHERE name = 'SeedDb'").await, 1);
}

#[tokio::test]
#[ignore]
async fn refresh_refuses_source_as_dest_under_another_name() {
    // "127.1" reaches this machine, but the name check can't tell.
    let mut src = source();
    src.server = src.server.replace("localhost", "127.1");
    assert_eq!(dataexporter_lib::guard::check_destination(&src, &source(), ""), Ok(()));
    let (r, _) = refresh_from(&src, &source(), &["dbo.Customer"]).await;
    assert_eq!(r, Err(AppError::DestinationIsSource));
    assert_eq!(scalar(&source(), "SeedDb", "SELECT CAST(COUNT(*) AS bigint) FROM dbo.Customer").await, 1000);
}

#[tokio::test]
#[ignore]
async fn refresh_rejects_temporal_tables_before_dropping() {
    refresh_seed().await;
    let drop = "IF OBJECT_ID('dbo.Versioned') IS NOT NULL BEGIN ALTER TABLE dbo.Versioned SET (SYSTEM_VERSIONING = OFF); DROP TABLE dbo.Versioned; DROP TABLE dbo.VersionedHistory; END";
    exec(&source(), "SeedDb", drop).await;
    exec(&source(), "SeedDb", "CREATE TABLE dbo.Versioned (Id int PRIMARY KEY, F datetime2 GENERATED ALWAYS AS ROW START NOT NULL, T datetime2 GENERATED ALWAYS AS ROW END NOT NULL, \
        PERIOD FOR SYSTEM_TIME (F, T)) WITH (SYSTEM_VERSIONING = ON (HISTORY_TABLE = dbo.VersionedHistory)); INSERT dbo.Versioned (Id) VALUES (1)").await;
    exec(&source(), "SeedDb", "UPDATE dbo.Versioned SET Id = 2").await;
    let mut got = Vec::new();
    for table in ["dbo.Versioned", "dbo.VersionedHistory"] {
        got.push(refresh_with(&dest(), &[table]).await.0);
    }
    exec(&source(), "SeedDb", drop).await;
    for (r, kind) in got.into_iter().zip(["system-versioned temporal table", "temporal history table"]) {
        match r {
            Err(AppError::RefreshFailed { message, .. }) => assert_eq!(message, format!("This kind of table isn't supported yet: {kind}.")),
            other => panic!("{kind}: {other:?}"),
        }
    }
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.Customer").await, 1000, "the destination was dropped");
}

#[tokio::test]
#[ignore]
async fn refresh_copies_utf8_varchar_exactly() {
    let s = refresh_with(&dest(), &["dbo.Utf8Latin", "dbo.Utf8LatinXml"]).await.0.unwrap();
    assert_eq!(s.tables_row_by_row, ["dbo.Utf8LatinXml"], "{s:?}");
    for table in ["dbo.Utf8Latin", "dbo.Utf8LatinXml"] {
        for col in ["V", "C"] {
            same_on_both(&hash_lines(table, &format!("CONVERT(varbinary(max), {col})"))).await;
        }
    }
}

#[tokio::test]
#[ignore]
async fn refresh_keeps_triggers_and_constraints_as_on_source() {
    // Bulk, xml insert, over-64-KB fallback, and one table that isn't copied. The triggers fail if they ever fire.
    let tables = ["dbo.TrgBulk", "dbo.TrgXml", "dbo.TrgBig", "dbo.TrgNotCopied"];
    let drop: String = tables.iter().map(|t| format!("DROP TABLE IF EXISTS {t};")).collect();
    exec(&source(), "SeedDb", &drop).await;
    for t in tables {
        let n = &t[4..];
        let (ty, big) = if n == "TrgXml" { ("xml", "N'<a/>'") } else { ("nvarchar(max)", if n == "TrgBig" { "REPLICATE(CAST(N'z' AS nvarchar(max)), 100000)" } else { "N'x'" }) };
        exec(&source(), "SeedDb", &format!(
            "CREATE TABLE {t} (Id int PRIMARY KEY, V int, Body {ty}, CONSTRAINT CK_{n}_Off CHECK (V > 10), CONSTRAINT CK_{n}_On CHECK (V < 10)); \
             ALTER TABLE {t} NOCHECK CONSTRAINT CK_{n}_Off; \
             INSERT {t} VALUES (1, 1, NULL), (2, 2, {big}); \
             EXEC('CREATE TRIGGER dbo.{n}_On ON {t} AFTER INSERT, DELETE AS THROW 50000, ''trigger fired'', 1'); \
             EXEC('CREATE TRIGGER dbo.{n}_Off ON {t} AFTER INSERT, DELETE AS THROW 50000, ''trigger fired'', 1'); \
             DISABLE TRIGGER dbo.{n}_Off ON {t};"
        )).await;
    }
    let state = "SELECT CONCAT(name, ' disabled=', is_disabled) FROM (SELECT name, is_disabled FROM sys.triggers WHERE name LIKE 'Trg%' \
        UNION ALL SELECT name, is_disabled FROM sys.check_constraints WHERE name LIKE 'CK[_]Trg%') x ORDER BY name";
    let want = strings(&source(), "SeedDb", state).await;
    let r = refresh_with(&dest(), &tables[..3]).await.0;
    exec(&source(), "SeedDb", &drop).await;
    let s = r.unwrap();
    assert_eq!((s.rows_copied, s.tables_row_by_row), (6, vec!["dbo.TrgXml".to_string(), "dbo.TrgBig".to_string()]));
    assert_eq!(want.iter().filter(|l| l.ends_with("=1")).count(), 8, "{want:?}");
    assert_eq!(strings(&dest(), "SeedLocal", state).await, want);
}

#[tokio::test]
#[ignore]
async fn refresh_copies_child_table_without_its_parent() {
    let s = refresh_with(&dest(), &["dbo.Order Lines"]).await.0.unwrap();
    assert_eq!(s.rows_copied, 5000);
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM dbo.Customer").await, 0);
}

#[tokio::test]
#[ignore]
async fn refresh_replaces_half_characters_instead_of_failing() {
    let drop = "DROP TABLE IF EXISTS dbo.HalfEmoji, dbo.HalfEmojiXml";
    exec(&source(), "SeedDb", drop).await;
    // 0x3DD8 is the first half of an emoji: 'a', the half, 'b'.
    exec(&source(), "SeedDb", "CREATE TABLE dbo.HalfEmoji (Id int PRIMARY KEY, S nvarchar(10), M nvarchar(max)); \
        INSERT dbo.HalfEmoji VALUES (1, CAST(0x61003DD86200 AS nvarchar(10)), CAST(0x61003DD86200 AS nvarchar(max))); \
        SELECT *, CAST(N'<a/>' AS xml) AS X INTO dbo.HalfEmojiXml FROM dbo.HalfEmoji").await;
    let bytes = |t: &str| format!("SELECT CONCAT(CONVERT(varchar(50), CAST(S AS varbinary(20)), 1), ' ', CONVERT(varchar(50), CAST(M AS varbinary(20)), 1)) FROM {t}");
    let before = strings(&source(), "SeedDb", &bytes("dbo.HalfEmoji")).await;
    let r = refresh_with(&dest(), &["dbo.HalfEmoji", "dbo.HalfEmojiXml"]).await.0;
    exec(&source(), "SeedDb", drop).await;
    assert_eq!(before, ["0x61003DD86200 0x61003DD86200"]);
    r.unwrap();
    for t in ["dbo.HalfEmoji", "dbo.HalfEmojiXml"] {
        // U+FFFD, the replacement character.
        assert_eq!(strings(&dest(), "SeedLocal", &bytes(t)).await, ["0x6100FDFF6200 0x6100FDFF6200"], "{t}");
    }
}

#[tokio::test]
#[ignore]
async fn refresh_works_with_spaces_around_the_password() {
    let drop = "IF SUSER_ID('dx_space') IS NOT NULL DROP LOGIN dx_space";
    exec(&source(), "master", drop).await;
    exec(&source(), "master", "CREATE LOGIN dx_space WITH PASSWORD = ' Spaced#2026 '; ALTER SERVER ROLE sysadmin ADD MEMBER dx_space").await;
    let mut src = source();
    (src.username, src.password) = (Some("dx_space".into()), Some(" Spaced#2026 ".into()));
    let r = refresh_from(&src, &dest(), &["dbo.Customer"]).await.0;
    exec(&source(), "master", drop).await;
    assert_eq!(r.unwrap().rows_copied, 1000);
}

#[tokio::test]
#[ignore]
async fn refresh_keeps_line_endings_in_code() {
    let drop = "DROP PROCEDURE IF EXISTS dbo.LineEnds";
    exec(&source(), "SeedDb", drop).await;
    exec(&source(), "SeedDb", "CREATE PROCEDURE dbo.LineEnds AS\r\n  SELECT 'a\r\nb' AS Crlf, 'a\nb' AS Lf;").await;
    let body = "SELECT CONVERT(varchar(max), CAST(definition AS varbinary(max)), 2) FROM sys.sql_modules WHERE object_id = OBJECT_ID('dbo.LineEnds')";
    let want = strings(&source(), "SeedDb", body).await;
    let r = refresh_with(&dest(), &["dbo.Customer"]).await.0;
    exec(&source(), "SeedDb", drop).await;
    r.unwrap();
    assert_eq!(strings(&dest(), "SeedLocal", body).await, want);
}

#[tokio::test]
#[ignore]
async fn refresh_keeps_code_with_go_in_a_comment() {
    let drop = "DROP PROCEDURE IF EXISTS dbo.OldGo";
    exec(&source(), "SeedDb", drop).await;
    exec(&source(), "SeedDb", "CREATE PROCEDURE dbo.OldGo AS\n/* old:\nGO\nCREATE TABLE dbo.FromComment (Id int);\nGO\n*/\nSELECT 1 AS One;").await;
    let body = "SELECT definition FROM sys.sql_modules WHERE object_id = OBJECT_ID('dbo.OldGo')";
    let want = strings(&source(), "SeedDb", body).await;
    let r = refresh_with(&dest(), &["dbo.Customer"]).await.0;
    exec(&source(), "SeedDb", drop).await;
    let s = r.unwrap();
    assert_eq!(local("SELECT CAST(COUNT(*) AS bigint) FROM sys.tables WHERE name = 'FromComment'").await, 0, "commented-out SQL ran");
    assert_eq!(strings(&dest(), "SeedLocal", body).await, want, "{:?}", s.skipped);
}

// Spike result: tiberius 0.13 implements `IntoSql` for `ColumnData` (column_data.rs), so a source
// `Row::into_iter()` value binds as a parameter unconverted; no `to_param` is needed. A String over
// 4000 chars is declared nvarchar(max), Binary is varbinary(max), Xml is xml (column_data.rs type_name).
#[tokio::test]
#[ignore]
async fn insert_parameters_round_trip_large_values() {
    let (src, dst) = (source(), dest());
    exec(&dst, "SeedLocal", "DROP TABLE IF EXISTS dbo.ParamProbe").await;
    exec(&dst, "SeedLocal", "CREATE TABLE dbo.ParamProbe (Id int, N nvarchar(max), V varchar(max), B varbinary(max), X xml)").await;
    let mut s = db::connect(&src, "SeedDb").await.unwrap();
    let row = s
        .simple_query(r#"SELECT 1, REPLICATE(CAST(N'é' AS nvarchar(max)), 100000), REPLICATE(CAST('a' AS varchar(max)), 200000), CAST(REPLICATE(CAST('b' AS varchar(max)), 150000) AS varbinary(max)), CAST(N'<?xml version="1.0" encoding="utf-16"?><r a="ü">x</r>' AS nvarchar(max))"#)
        .await
        .unwrap()
        .into_row()
        .await
        .unwrap()
        .unwrap();
    let mut d = db::connect(&dst, "SeedLocal").await.unwrap();
    let mut q = tiberius::Query::new("INSERT dbo.ParamProbe VALUES (@P1, @P2, @P3, @P4, @P5)");
    for v in row {
        q.bind(v);
    }
    q.execute(&mut d).await.unwrap();

    let sizes = "SELECT CAST(DATALENGTH(N) AS bigint) FROM dbo.ParamProbe";
    assert_eq!(scalar(&dst, "SeedLocal", sizes).await, 200000);
    assert_eq!(scalar(&dst, "SeedLocal", "SELECT CAST(DATALENGTH(V) AS bigint) FROM dbo.ParamProbe").await, 200000);
    assert_eq!(scalar(&dst, "SeedLocal", "SELECT CAST(DATALENGTH(B) AS bigint) FROM dbo.ParamProbe").await, 150000);
    let hash = |t: &str| format!("SELECT CONVERT(varchar(70), HASHBYTES('SHA2_256', {t}), 1)");
    for (col, expr) in [
        ("N", "REPLICATE(CAST(N'é' AS nvarchar(max)), 100000)"),
        ("V", "REPLICATE(CAST('a' AS varchar(max)), 200000)"),
        ("B", "CAST(REPLICATE(CAST('b' AS varchar(max)), 150000) AS varbinary(max))"),
    ] {
        let want = strings(&src, "SeedDb", &hash(expr)).await;
        let got = strings(&dst, "SeedLocal", &format!("{} FROM dbo.ParamProbe", hash(col))).await;
        assert_eq!(got, want, "hash of {col}");
    }
    let x = strings(&dst, "SeedLocal", "SELECT CAST(X AS nvarchar(max)) FROM dbo.ParamProbe").await;
    assert_eq!(x, vec!["<r a=\"ü\">x</r>".to_string()]);
    exec(&dst, "SeedLocal", "DROP TABLE IF EXISTS dbo.ParamProbe").await;
}
