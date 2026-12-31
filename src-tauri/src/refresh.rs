//! The refresh run: extract schema, rebuild the local database batch by batch, bulk-copy data.

use crate::db::{self, Client};
use crate::error::{AppError, file_message};
use crate::guard::check_destination;
use crate::model::{Connection, quote_ident};
use crate::script::{self, Batch};
use crate::runlog::RunLog;
use crate::sqlpackage;
use futures_util::{TryStreamExt, future::try_join_all};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tiberius::{ColumnData, Query, SqlBulkCopyOption, TokenRow};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Extract,
    Drop,
    Schema,
    Data,
    Sequences,
    Cleanup,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RefreshEvent {
    Step { step: Step },
    SchemaProgress { done: usize, total: usize },
    /// What the data step will copy: tables the schema step created, and their approximate rows.
    DataStarted { tables: usize, rows: i64 },
    /// Up to `COPIES` tables are between this and `TableFinished` or `TableDeferred` at once.
    TableStarted { table: String, row_count: i64, row_by_row: bool },
    /// Emitted at most every 10,000 rows and at table end.
    TableRows { table: String, rows: u64 },
    TableFinished { table: String, rows: u64 },
    /// Bulk copy hit a value over 64 KB; the table starts again from zero, row by row, after the others.
    TableDeferred { table: String },
    /// First event of every run; `path` is `None` when the log couldn't be written.
    LogFile { path: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedObject {
    pub object: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopiedTable {
    pub table: String,
    pub rows: u64,
    /// What the rows take up in the destination, without nonclustered indexes.
    pub bytes: i64,
    /// Includes a bulk copy that had to be started again row by row.
    pub millis: u64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub skipped: Vec<SkippedObject>,
    pub tables_copied: usize,
    pub rows_copied: u64,
    pub tables_skipped: Vec<String>,
    /// Copied with INSERTs (an xml or image column, or a value over 64 KB), in copy order.
    pub tables_row_by_row: Vec<String>,
    /// In the order they finished.
    pub tables: Vec<CopiedTable>,
    /// How long all the copying took; less than the tables' sum, as several copy at once.
    pub copy_millis: u64,
}

pub async fn run(
    exe: &Path,
    source: &Connection,
    dest: &Connection,
    tables: &[String],
    machine_name: &str,
    emit: impl Fn(RefreshEvent) + Send + Sync,
    log: &mut RunLog,
) -> Result<RunSummary, AppError> {
    emit(RefreshEvent::LogFile { path: log.path().map(|p| p.display().to_string()) });
    log.line(&format!("DataExporter {} on {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS));
    let clock = log.clock_line();
    log.line(&clock);
    #[cfg(windows)]
    log.line(&format!("Windows version: {}", windows_version().await));
    log.line(&format!("sqlpackage: {} (version {})", exe.display(), sqlpackage::version(exe).await));
    for (role, c) in [("source", source), ("destination", dest)] {
        log.line(&format!(
            "{role}: server={} database={} auth={:?} user={} trust_server_certificate={}",
            c.server, c.database, c.auth, c.username.as_deref().unwrap_or("-"), c.trust_server_certificate
        ));
    }
    log.line(&format!("selected tables ({}): {}", tables.len(), tables.join(", ")));

    let started = Instant::now();
    let log = Mutex::new(log);
    let say = |text: &str| lock(&log).line(text);
    let current = Mutex::new(None::<(Step, Instant)>);
    let end_step = || {
        if let Some((step, t)) = lock(&current).take() {
            say(&format!("{step:?} finished in {:.1?}", t.elapsed()));
        }
    };
    // Every event goes to the log too, so the log and the UI agree.
    let emit = |e: RefreshEvent| {
        if let RefreshEvent::Step { step } = e {
            end_step();
            *lock(&current) = Some((step, Instant::now()));
        }
        if logged(&e) {
            say(&format!("{e:?}"));
        }
        emit(e);
    };
    let result = run_inner(exe, source, dest, tables, machine_name, &emit, &say).await;
    end_step();

    let log = log.into_inner().unwrap_or_else(|p| p.into_inner());
    match &result {
        Ok(s) => {
            log.line(&format!(
                "Run succeeded in {:.1?}: {} tables, {} rows, {} bytes copied; {} objects skipped; {} tables skipped; {} tables copied row by row",
                started.elapsed(), s.tables_copied, s.rows_copied, s.tables.iter().map(|t| t.bytes).sum::<i64>(), s.skipped.len(), s.tables_skipped.len(), s.tables_row_by_row.len()
            ));
            for o in &s.skipped {
                log.line(&format!("skipped object: {}", o.object));
            }
            for t in &s.tables_skipped {
                log.line(&format!("skipped table (not created by the schema step): {t}"));
            }
            for t in &s.tables_row_by_row {
                log.line(&format!("copied row by row: {t}"));
            }
        }
        Err(e) => {
            log.line(&format!("Run failed after {:.1?}: {e}", started.elapsed()));
            if let AppError::RefreshFailed { step, table, output, .. } = e {
                log.line(&format!("failed step: {step}; table: {}", table.as_deref().unwrap_or("-")));
                if let Some(o) = output {
                    log.block("sqlpackage output", o);
                }
            }
        }
    }
    result
}

/// `run`'s work; split out so every early return reaches `run`'s failure log.
async fn run_inner(
    exe: &Path,
    source: &Connection,
    dest: &Connection,
    tables: &[String],
    machine_name: &str,
    emit: &(impl Fn(RefreshEvent) + Sync),
    say: &(impl Fn(&str) + Sync),
) -> Result<RunSummary, AppError> {
    check_destination(source, dest, machine_name)?;
    // Removed on drop, so every early return below cleans up too.
    let temp = std::env::temp_dir();
    let tmp = std::fs::create_dir_all(&temp)
        .and_then(|_| tempfile::tempdir())
        .map_err(|e| fail("extract", None, file_message("create a temporary folder in", &temp, &e)))?;
    let dacpac = tmp.path().join("schema.dacpac");
    let deploy = tmp.path().join("deploy.sql");

    // Checked before anything is dropped, so an unsupported or unknown selection leaves the destination untouched.
    let mut src = db::connect(source, &source.database).await.map_err(|e| fail("extract", None, e))?;
    say(&format!("source server: {}", server_info(&mut src).await));
    let mut master = db::connect(dest, "master").await.map_err(|e| fail("drop", None, e))?;
    say(&format!("destination server: {}", server_info(&mut master).await));
    if same_database(&mut src, &mut master, &dest.database).await.map_err(|e| fail("drop", None, e))? {
        return Err(AppError::DestinationIsSource);
    }
    drop(master);
    let selected = resolve_tables(&mut src, tables).await?;
    for t in &selected {
        say(&format!("source table {}: {} rows{}", t.key, t.row_count, if t.needs_inserts { ", has an xml or image column" } else { "" }));
    }
    let collation = source_collation(&mut src).await?;
    say(&format!("source collation: {collation}"));

    emit(RefreshEvent::Step { step: Step::Extract });
    let out = sqlpackage::extract(exe, source, &dacpac).await?;
    say(&format!("sqlpackage extract output:\n{out}"));

    emit(RefreshEvent::Step { step: Step::Drop });
    recreate_database(dest, &collation).await?;

    emit(RefreshEvent::Step { step: Step::Schema });
    let out = sqlpackage::script(exe, &dacpac, dest, &deploy).await?;
    say(&format!("sqlpackage script output:\n{out}"));
    let text = tokio::fs::read_to_string(&deploy).await.map_err(|e| fail("schema", None, file_message("read the schema script", &deploy, &e)))?;
    let mut dst = db::connect(dest, &dest.database).await.map_err(|e| fail("schema", None, e))?;
    let batches = script::split(&text);
    say(&format!("schema script: {} batches", batches.len()));
    let mut summary = RunSummary { skipped: run_script(&mut dst, &batches, emit, say).await, ..Default::default() };
    // After the script, which copies test's recovery model: a local copy needs no log backups,
    // and SIMPLE keeps the bulk copy from growing the log.
    let q = quote_ident(&dest.database);
    dst.simple_query(format!("ALTER DATABASE {q} SET RECOVERY SIMPLE")).await.map_err(|e| fail("schema", None, e))?.into_results().await.map_err(|e| fail("schema", None, e))?;

    emit(RefreshEvent::Step { step: Step::Data });
    let mut tables = Vec::new();
    for t in &selected {
        if exists(&mut dst, &t.quoted, "U").await.map_err(|e| fail("data", Some(&t.key), e))? {
            tables.push(t);
        } else {
            say(&format!("{}: not in the destination after the schema step; skipped", t.key));
            summary.tables_skipped.push(t.key.clone());
        }
    }
    let since = Instant::now();
    if let Err((t, e)) = copy_data(source, dest, &mut src, &mut dst, &tables, &mut summary, emit, say).await {
        describe_table(source, t, say).await;
        return Err(e);
    }
    summary.copy_millis = millis(since.elapsed());
    let sizes = data_sizes(&mut dst).await.map_err(|e| fail("data", None, e))?;
    for c in &mut summary.tables {
        c.bytes = tables.iter().find(|t| t.key == c.table).and_then(|t| sizes.get(&t.quoted)).copied().unwrap_or(0);
        say(&format!("{}: {} bytes, copied in {:.1?}", c.table, c.bytes, Duration::from_millis(c.millis)));
    }

    emit(RefreshEvent::Step { step: Step::Sequences });
    restart_sequences(&mut src, &mut dst).await.map_err(|e| fail("sequences", None, e))?;

    emit(RefreshEvent::Step { step: Step::Cleanup });
    let path = tmp.path().to_path_buf();
    tmp.close().map_err(|e| fail("cleanup", None, file_message("delete the temporary folder", &path, &e)))?;
    Ok(summary)
}

/// Tables copied at once. Each takes one connection to either server.
const COPIES: usize = 4;

/// Copies the tables' rows: bulk copies `COPIES` at a time, largest first so none is left running alone at the end,
/// then the row-by-row ones singly, as switching a table's constraints off and on locks the tables it references.
/// The first failure drops the other copies. `src` and `dst` are the run's own connections.
#[allow(clippy::too_many_arguments)]
async fn copy_data<'a>(
    source: &Connection,
    dest: &Connection,
    src: &mut Client,
    dst: &mut Client,
    tables: &[&'a Table],
    summary: &mut RunSummary,
    emit: &(impl Fn(RefreshEvent) + Sync),
    say: &(impl Fn(&str) + Sync),
) -> Result<(), (&'a Table, AppError)> {
    emit(RefreshEvent::DataStarted { tables: tables.len(), rows: tables.iter().map(|t| t.row_count).sum() });
    let (inserts, mut bulk): (Vec<&Table>, Vec<&Table>) = tables.iter().partition(|t| t.needs_inserts);
    bulk.sort_by_key(|t| Reverse(t.row_count));
    let workers = COPIES.min(bulk.len());
    let queue = Mutex::new(bulk.into_iter());
    // Each with how it got here, for the log, and the time already spent on it.
    let row_by_row = Mutex::new(inserts.into_iter().map(|t| (t, "insert (xml or image column)".to_string(), Duration::ZERO)).collect::<Vec<_>>());
    let summary = Mutex::new(summary);
    let started = |t: &Table, row_by_row| {
        let now = Instant::now();
        emit(RefreshEvent::TableStarted { table: t.key.clone(), row_count: t.row_count, row_by_row });
        now
    };
    let finished = |t: &Table, rows, path: &str, took: Duration| {
        say(&format!("{}: {rows} rows via {path} in {took:.1?}", t.key));
        emit(RefreshEvent::TableFinished { table: t.key.clone(), rows });
        let mut s = lock(&summary);
        s.tables_copied += 1;
        s.rows_copied += rows;
        s.tables.push(CopiedTable { table: t.key.clone(), rows, bytes: 0, millis: millis(took) });
    };

    let next = || lock(&queue).next();
    // shortcut: the copies share one CPU core, which tops out near 400,000 small rows a second (measured on an M-series Mac);
    // spawn them as tasks if the network and both servers are ever faster than that.
    try_join_all((0..workers).map(|_| async {
        let mut conns = None;
        while let Some(t) = next() {
            let since = started(t, false);
            say(&format!("{}: copying via bulk", t.key));
            let (src, dst) = match &mut conns {
                Some(pair) => pair,
                none => none.insert(connect_both(source, dest).await.map_err(|e| (t, fail("data", Some(&t.key), e)))?),
            };
            match copy_table(src, dst, t, emit).await {
                Ok(rows) => finished(t, rows, "bulk", since.elapsed()),
                Err(e) if is_too_large(&e) => {
                    say(&format!("{}: bulk copy hit a value over 64 KB ({e}); starting again with inserts after the other tables", t.key));
                    // The source stream and the bulk load are mid-flight, so the next table needs fresh connections.
                    conns = None;
                    lock(&row_by_row).push((t, format!("bulk → insert (value over 64 KB: {e})"), since.elapsed()));
                    emit(RefreshEvent::TableDeferred { table: t.key.clone() });
                }
                Err(e) => return Err((t, fail("data", Some(&t.key), e))),
            }
        }
        Ok(())
    }))
    .await?;

    let row_by_row = std::mem::take(&mut *lock(&row_by_row));
    for (t, path, spent) in row_by_row {
        let since = started(t, true);
        say(&format!("{}: copying via {path}", t.key));
        lock(&summary).tables_row_by_row.push(t.key.clone());
        let rows = insert_table(src, dst, t, emit).await.map_err(|e| (t, fail("data", Some(&t.key), e)))?;
        finished(t, rows, &path, spent + since.elapsed());
    }
    Ok(())
}

async fn connect_both(source: &Connection, dest: &Connection) -> Result<(Client, Client), AppError> {
    Ok((db::connect(source, &source.database).await?, db::connect(dest, &dest.database).await?))
}

/// Bytes each table's rows take up, by quoted name: what SSMS calls data space, so no nonclustered indexes.
async fn data_sizes(c: &mut Client) -> tiberius::Result<HashMap<String, i64>> {
    let sql = "SELECT QUOTENAME(s.name) + '.' + QUOTENAME(t.name), \
          CAST(SUM(CASE WHEN a.type = 1 THEN a.data_pages ELSE a.used_pages END) * 8192 AS bigint) \
        FROM sys.tables t JOIN sys.schemas s ON s.schema_id = t.schema_id \
        JOIN sys.partitions p ON p.object_id = t.object_id AND p.index_id IN (0, 1) \
        JOIN sys.allocation_units a ON a.container_id = p.partition_id \
        GROUP BY s.name, t.name";
    let rows = c.simple_query(sql).await?.into_first_result().await?;
    Ok(rows.iter().map(|r| (r.get::<&str, _>(0).unwrap_or_default().to_string(), r.get(1).unwrap_or(0))).collect())
}

fn millis(d: Duration) -> u64 {
    d.as_millis() as u64
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Schema progress comes once per batch; the log keeps every 100th and the last (the UI still gets all).
fn logged(e: &RefreshEvent) -> bool {
    !matches!(e, RefreshEvent::SchemaProgress { done, total } if done % 100 != 0 && done != total)
}

/// `check_destination` compares typed names, which miss aliases (an IP address, a full host name, an instance's port),
/// so ask the servers themselves. A server that won't give its name is treated as the same one.
async fn same_database(src: &mut Client, master: &mut Client, dest_db: &str) -> tiberius::Result<bool> {
    let id = |r: Option<tiberius::Row>| r.map(|r| (r.get::<&str, _>(0).map(str::to_lowercase), r.get::<i32, _>(1))).unwrap_or_default();
    let name = "SELECT CAST(SERVERPROPERTY('ServerName') AS nvarchar(128))";
    let (src_server, src_id) = id(src.simple_query(format!("{name}, CAST(DB_ID() AS int)")).await?.into_row().await?);
    let (dest_server, dest_id) = id(master.query(format!("{name}, CAST(DB_ID(@P1) AS int)"), &[&dest_db]).await?.into_row().await?);
    Ok(src_id == dest_id && (src_server == dest_server || src_server.is_none() || dest_server.is_none()))
}

/// `ver`'s output, or why it couldn't be read; for the run log.
#[cfg(windows)]
async fn windows_version() -> String {
    // No console window flashes up from the GUI app.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match tokio::process::Command::new("cmd").args(["/c", "ver"]).creation_flags(CREATE_NO_WINDOW).output().await {
        Ok(out) => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        Err(e) => format!("could not read: {e}"),
    }
}

/// `@@VERSION` and edition, or why they couldn't be read; for the run log.
async fn server_info(c: &mut Client) -> String {
    let row = match c.simple_query("SELECT @@VERSION, CAST(SERVERPROPERTY('Edition') AS nvarchar(128))").await {
        Ok(s) => s.into_row().await,
        Err(e) => Err(e),
    };
    match row {
        Ok(Some(r)) => format!("{} (edition: {})", r.get::<&str, _>(0).unwrap_or_default(), r.get::<&str, _>(1).unwrap_or_default()),
        Ok(None) => "no answer".into(),
        Err(e) => format!("could not read: {e}"),
    }
}

/// Best-effort, after a data-step failure: each source column's definition and read expression,
/// and the SELECT the copy ran. Metadata only, never row values. On a fresh connection, as the
/// run's may be mid-stream.
async fn describe_table(source: &Connection, t: &Table, say: &impl Fn(&str)) {
    let report = async {
        let mut c = db::connect(source, &source.database).await.map_err(|e| e.to_string())?;
        let reads = copy_columns(&mut c, t).await.map_err(|e| e.to_string())?;
        // One string per column, so no typed read can panic on an unexpected type.
        let sql = "SELECT QUOTENAME(c.name), CONCAT(QUOTENAME(c.name), N' ', TYPE_NAME(c.user_type_id), \
              CASE WHEN c.user_type_id <> c.system_type_id THEN N' (base ' + TYPE_NAME(c.system_type_id) + N')' ELSE N'' END, \
              N' max_length=', c.max_length, N' precision=', c.precision, N' scale=', c.scale, N' nullable=', CAST(c.is_nullable AS int), \
              N' collation=', COALESCE(c.collation_name, N'-'), N' computed=', CAST(c.is_computed AS int), N' identity=', CAST(c.is_identity AS int)) \
            FROM sys.columns c WHERE c.object_id = OBJECT_ID(@P1) ORDER BY c.column_id";
        let rows = c.query(sql, &[&t.quoted]).await.map_err(|e| e.to_string())?.into_first_result().await.map_err(|e| e.to_string())?;
        let text = |r: &tiberius::Row, i| r.try_get::<&str, _>(i).ok().flatten().unwrap_or_default().to_string();
        let lines: Vec<String> = rows
            .iter()
            .map(|r| column_line(&text(r, 1), reads.iter().find(|(name, _)| *name == text(r, 0)).map(|(_, expr)| expr.as_str())))
            .collect();
        Ok::<_, String>(format!("{}\nselect: {}", lines.join("\n"), select_sql(&reads, &t.quoted)))
    };
    match report.await {
        Ok(r) => say(&format!("{}: source columns\n{r}", t.key)),
        Err(e) => say(&format!("{}: source columns unavailable: {e}", t.key)),
    }
}

fn column_line(definition: &str, read: Option<&str>) -> String {
    format!("column {definition}; {}", read.map_or("not copied".to_string(), |r| format!("read as {r}")))
}

/// The SELECT both copy paths read with.
fn select_sql(cols: &[(String, String)], quoted: &str) -> String {
    format!("SELECT {} FROM {quoted}", cols.iter().map(|(_, expr)| expr.as_str()).collect::<Vec<_>>().join(", "))
}

/// tiberius 0.13 bulk load can't send a (max) value over 65,535 bytes; such tables fall back to inserts.
fn is_too_large(e: &tiberius::error::Error) -> bool {
    matches!(e, tiberius::error::Error::BulkInput(m) if m.contains("exceed column limit"))
}

fn fail(step: &str, table: Option<&str>, e: impl std::fmt::Display) -> AppError {
    let mut message = e.to_string();
    // tiberius prints the whole value it couldn't send, as `Binary(Some([1, 2]))`; row data must not reach the screen or the log.
    if let Some(found) = message.find("invalid data type, expecting").and_then(|_| message.find(" but found ")) {
        let value = message[found..].find('(').map_or(message.len(), |i| found + i);
        message.truncate(value);
    }
    AppError::RefreshFailed { step: step.into(), table: table.map(Into::into), message, output: None }
}

struct Table {
    key: String,
    quoted: String,
    row_count: i64,
    /// tiberius 0.13 bulk load sends xml in a form the server rejects and can't send image at all.
    needs_inserts: bool,
}

/// Matches `schema.name` keys to source tables and rejects kinds the copy can't handle.
async fn resolve_tables(src: &mut Client, keys: &[String]) -> Result<Vec<Table>, AppError> {
    let needs_inserts = db::NEEDS_INSERTS;
    let sql = format!("SELECT s.name, t.name, CAST(COALESCE((SELECT SUM(p.rows) FROM sys.partitions p \
            WHERE p.object_id = t.object_id AND p.index_id IN (0, 1)), 0) AS bigint), \
          CASE WHEN t.temporal_type = 1 THEN N'temporal history table' \
               WHEN t.temporal_type = 2 THEN N'system-versioned temporal table' \
               WHEN t.is_memory_optimized = 1 THEN N'memory-optimized table' \
               ELSE (SELECT TOP 1 N'column ' + QUOTENAME(c.name) + N' of type ' + TYPE_NAME(c.user_type_id) FROM sys.columns c \
                     WHERE c.object_id = t.object_id AND (TYPE_NAME(c.user_type_id) IN ('hierarchyid', 'geometry', 'geography') \
                       OR TYPE_NAME(c.system_type_id) = 'sql_variant') ORDER BY c.column_id) END, \
          CASE WHEN {needs_inserts} THEN 1 ELSE 0 END \
        FROM sys.tables t JOIN sys.schemas s ON s.schema_id = t.schema_id WHERE t.is_ms_shipped = 0");
    let rows = src.simple_query(sql).await.map_err(|e| fail("extract", None, e))?.into_first_result().await.map_err(|e| fail("extract", None, e))?;
    keys.iter()
        .map(|key| {
            let r = rows
                .iter()
                .find(|r| format!("{}.{}", r.get::<&str, _>(0).unwrap_or_default(), r.get::<&str, _>(1).unwrap_or_default()).eq_ignore_ascii_case(key))
                .ok_or_else(|| fail("data", Some(key), "This table was not found on the source."))?;
            if let Some(reason) = r.get::<&str, _>(3) {
                return Err(fail("data", Some(key), format!("This kind of table isn't supported yet: {reason}.")));
            }
            let (schema, name) = (r.get::<&str, _>(0).unwrap_or_default(), r.get::<&str, _>(1).unwrap_or_default());
            Ok(Table { key: key.clone(), quoted: format!("{}.{}", quote_ident(schema), quote_ident(name)), row_count: r.get(2).unwrap_or(0), needs_inserts: r.get::<i32, _>(4) == Some(1) })
        })
        .collect()
}

/// The source database's collation, so the local copy sorts and compares like test.
async fn source_collation(src: &mut Client) -> Result<String, AppError> {
    let f = |e: &dyn std::fmt::Display| fail("extract", None, e);
    let row = src.simple_query("SELECT CAST(DATABASEPROPERTYEX(DB_NAME(), 'Collation') AS nvarchar(128))").await.map_err(|e| f(&e))?.into_row().await.map_err(|e| f(&e))?;
    let name = row.and_then(|r| r.get::<&str, _>(0).map(str::to_string)).unwrap_or_default();
    if !is_plain_name(&name) {
        return Err(f(&format!("Unexpected source collation {name:?}.")));
    }
    Ok(name)
}

/// Spliced into CREATE DATABASE, so only `[A-Za-z0-9_]+` is accepted.
fn is_plain_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

async fn recreate_database(dest: &Connection, collation: &str) -> Result<(), AppError> {
    let f = |e: &dyn std::fmt::Display| fail("drop", None, e);
    let mut master = db::connect(dest, "master").await.map_err(|e| f(&e))?;
    let q = quote_ident(&dest.database);
    let row = master.query("SELECT CAST(CASE WHEN DB_ID(@P1) IS NULL THEN 0 ELSE 1 END AS int)", &[&dest.database]).await.map_err(|e| f(&e))?.into_row().await.map_err(|e| f(&e))?;
    let drop = if row.and_then(|r| r.get::<i32, _>(0)) == Some(1) {
        format!("ALTER DATABASE {q} SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE {q}; ")
    } else {
        String::new()
    };
    let sql = format!("{drop}CREATE DATABASE {q} COLLATE {collation};");
    master.simple_query(sql).await.map_err(|e| f(&e))?.into_results().await.map_err(|e| f(&e))?;
    Ok(())
}

/// Runs each batch, recording failures instead of stopping: linked-server objects can't be created locally.
async fn run_script(dst: &mut Client, batches: &[Batch], emit: &impl Fn(RefreshEvent), say: &impl Fn(&str)) -> Vec<SkippedObject> {
    let mut skipped = Vec::new();
    let total = batches.len();
    for (i, b) in batches.iter().enumerate() {
        if !is_sqlcmd_control(b) {
            let res = match dst.simple_query(b.sql.as_str()).await {
                Ok(stream) => stream.into_results().await.map(drop),
                Err(e) => Err(e),
            };
            if let Err(e) = res {
                let object = b.object.clone().unwrap_or_else(|| b.sql.chars().take(80).collect());
                say(&format!("skipped batch {} of {total}: {object}\nerror: {e}\nsql (first 500 chars):\n{}", i + 1, b.sql.chars().take(500).collect::<String>()));
                skipped.push(SkippedObject { object, error: e.to_string() });
            }
        }
        emit(RefreshEvent::SchemaProgress { done: i + 1, total });
    }
    skipped
}

/// sqlpackage's own `USE` and SQLCMD-mode-check batches: we are already connected to the new database
/// and run the script ourselves. Never true for a named object, so no object is dropped unlisted.
fn is_sqlcmd_control(b: &Batch) -> bool {
    let sql = b.sql.trim();
    let upper = sql.to_ascii_uppercase();
    // `$(__IsSqlCmdEnabled)` is already substituted by `split`, so match the check's fixed message instead.
    b.object.is_none()
        && (upper.starts_with("USE ")
            || matches!(upper.as_str(), "SET NOEXEC ON;" | "SET NOEXEC OFF;")
            || (upper.contains("SET NOEXEC ON") && sql.contains("SQLCMD mode must be enabled to successfully execute this script.")))
}

async fn exists(c: &mut Client, quoted: &str, kind: &str) -> tiberius::Result<bool> {
    let row = c.query("SELECT CAST(CASE WHEN OBJECT_ID(@P1, @P2) IS NULL THEN 0 ELSE 1 END AS int)", &[&quoted, &kind]).await?.into_row().await?;
    Ok(row.and_then(|r| r.get::<i32, _>(0)) == Some(1))
}

const PROGRESS_EVERY: u64 = 10_000;

/// Column names and the SELECT expression each is read with, shared by the bulk and insert paths.
async fn copy_columns(src: &mut Client, t: &Table) -> tiberius::Result<Vec<(String, String)>> {
    // Computed and rowversion columns can't be inserted; the destination computes and generates them.
    // Read as other types where tiberius 0.13 would change the value or send it wrongly:
    // money decodes to f64 (loses digits), and a nullable smalldatetime is declared to the server as datetime.
    // xml is read as text without its declaration, so inserting it back into the xml column converts cleanly.
    Ok(src
        .query(
            "SELECT QUOTENAME(c.name), CASE \
               WHEN TYPE_NAME(c.system_type_id) = 'money' THEN 'CAST(' + QUOTENAME(c.name) + ' AS decimal(19, 4))' \
               WHEN TYPE_NAME(c.system_type_id) = 'smallmoney' THEN 'CAST(' + QUOTENAME(c.name) + ' AS decimal(10, 4))' \
               WHEN TYPE_NAME(c.system_type_id) = 'smalldatetime' AND c.is_nullable = 1 THEN 'CAST(' + QUOTENAME(c.name) + ' AS datetime)' \
               WHEN TYPE_NAME(c.system_type_id) = 'xml' THEN 'CAST(' + QUOTENAME(c.name) + ' AS nvarchar(max))' \
               ELSE QUOTENAME(c.name) END \
             FROM sys.columns c WHERE c.object_id = OBJECT_ID(@P1) \
             AND c.is_computed = 0 AND TYPE_NAME(c.system_type_id) <> 'timestamp' ORDER BY c.column_id",
            &[&t.quoted],
        )
        .await?
        .into_first_result()
        .await?
        .iter()
        .map(|r| (r.get::<&str, _>(0).unwrap_or_default().to_string(), r.get::<&str, _>(1).unwrap_or_default().to_string()))
        .collect())
}

async fn copy_table(src: &mut Client, dst: &mut Client, t: &Table, emit: &impl Fn(RefreshEvent)) -> tiberius::Result<u64> {
    let cols = copy_columns(src, t).await?;
    let col_refs: Vec<&str> = cols.iter().map(|(name, _)| name.as_str()).collect();
    let q = &t.quoted;

    // Without CheckConstraints and FireTriggers the server skips both, so neither needs disabling.
    let mut rows = src.simple_query(select_sql(&cols, q)).await?.into_row_stream();
    let opts = SqlBulkCopyOption::KeepIdentity | SqlBulkCopyOption::KeepNulls | SqlBulkCopyOption::TableLock;
    let mut bulk = dst.bulk_insert_with_options(q, &col_refs, opts, &[]).await?;
    let mut n = 0u64;
    while let Some(row) = rows.try_next().await? {
        let mut out = TokenRow::new();
        row.into_iter().for_each(|v| out.push(v));
        bulk.send(out).await?;
        n += 1;
        if n.is_multiple_of(PROGRESS_EVERY) {
            emit(RefreshEvent::TableRows { table: t.key.clone(), rows: n });
        }
    }
    drop(rows);
    bulk.finalize().await?;
    emit(RefreshEvent::TableRows { table: t.key.clone(), rows: n });
    Ok(n)
}

/// The slow path: parameterised multi-row INSERTs, which carry xml and values of any size exactly.
async fn insert_table(src: &mut Client, dst: &mut Client, t: &Table, emit: &impl Fn(RefreshEvent)) -> tiberius::Result<u64> {
    let cols = copy_columns(src, t).await?;
    let names: Vec<&str> = cols.iter().map(|(name, _)| name.as_str()).collect();
    let q = &t.quoted;
    let enable = enable_sql(dst, q).await?;
    dst.simple_query(format!("ALTER TABLE {q} NOCHECK CONSTRAINT ALL; DISABLE TRIGGER ALL ON {q};")).await?.into_results().await?;
    // Rows a failed bulk copy left behind. Not TRUNCATE: it fails on a table a foreign key references, even with constraints disabled.
    dst.simple_query(format!("DELETE FROM {q}")).await?.into_results().await?;
    let identity = dst.query("SELECT CAST(OBJECTPROPERTY(OBJECT_ID(@P1), 'TableHasIdentity') AS int)", &[q]).await?.into_row().await?.and_then(|r| r.get::<i32, _>(0)) == Some(1);
    if identity {
        dst.simple_query(format!("SET IDENTITY_INSERT {q} ON")).await?.into_results().await?;
    }

    let head = format!("INSERT INTO {q} ({}) VALUES ", names.join(", "));
    let per = rows_per_insert(cols.len());
    let mut rows = src.simple_query(select_sql(&cols, q)).await?.into_row_stream();
    let mut buf = Vec::with_capacity(per);
    let mut bytes = 0usize;
    let mut n = 0u64;
    loop {
        let row = rows.try_next().await?;
        let done = row.is_none();
        if let Some(r) = row {
            bytes += r.cells().map(|(_, v)| value_size(v)).sum::<usize>();
            buf.push(r);
        }
        if !buf.is_empty() && (done || should_flush(buf.len(), bytes, per)) {
            bytes = 0;
            let values: Vec<String> = (0..buf.len())
                .map(|r| format!("({})", (1..=cols.len()).map(|c| format!("@P{}", r * cols.len() + c)).collect::<Vec<_>>().join(", ")))
                .collect();
            let mut query = Query::new(head.clone() + &values.join(", "));
            let before = n;
            n += buf.len() as u64;
            buf.drain(..).flatten().for_each(|v| query.bind(v));
            query.execute(dst).await?;
            if n / PROGRESS_EVERY > before / PROGRESS_EVERY {
                emit(RefreshEvent::TableRows { table: t.key.clone(), rows: n });
            }
        }
        if done {
            break;
        }
    }
    drop(rows);
    emit(RefreshEvent::TableRows { table: t.key.clone(), rows: n });

    if identity {
        dst.simple_query(format!("SET IDENTITY_INSERT {q} OFF")).await?.into_results().await?;
    }
    dst.simple_query(enable).await?.into_results().await?;
    Ok(n)
}

/// Statements that turn back on the table's triggers and constraints that are on now; ones the source has disabled stay off.
/// Without WITH CHECK: an unselected parent table may be empty, so existing rows aren't validated.
async fn enable_sql(dst: &mut Client, quoted: &str) -> tiberius::Result<String> {
    let sql = "SELECT N'ENABLE TRIGGER ' + QUOTENAME(name) FROM sys.triggers WHERE parent_id = OBJECT_ID(@P1) AND is_disabled = 0 \
        UNION ALL SELECT N'CHECK CONSTRAINT ' + QUOTENAME(name) FROM sys.foreign_keys WHERE parent_object_id = OBJECT_ID(@P1) AND is_disabled = 0 \
        UNION ALL SELECT N'CHECK CONSTRAINT ' + QUOTENAME(name) FROM sys.check_constraints WHERE parent_object_id = OBJECT_ID(@P1) AND is_disabled = 0";
    let rows = dst.query(sql, &[&quoted]).await?.into_first_result().await?;
    Ok(rows.iter().map(|r| format!("ALTER TABLE {quoted} {};", r.get::<&str, _>(0).unwrap_or_default())).collect())
}

/// Rows per INSERT: under SQL Server's 2,100 parameters and 1,000 rows per VALUES list.
// shortcut: a sparse wide table with more than 2,100 copyable columns exceeds the parameter limit even at one row
// and fails loudly; split each row across statements if such a table shows up.
fn rows_per_insert(columns: usize) -> usize {
    (2000 / columns.max(1)).clamp(1, 1000)
}

/// Buffered parameter bytes that end an INSERT early, so 1,000 rows of large values can't build a huge request.
const INSERT_BYTES: usize = 8 << 20;

/// Bytes a value adds to an INSERT: exact for text and binary (UTF-8 length; sent as UTF-16, so up to 2x), a small estimate otherwise.
fn value_size(v: &ColumnData) -> usize {
    match v {
        ColumnData::String(Some(s)) => s.len(),
        ColumnData::Binary(Some(b)) => b.len(),
        ColumnData::Xml(Some(x)) => AsRef::<str>::as_ref(x.as_ref()).len(),
        _ => 16,
    }
}

/// Send the buffered rows once the row cap or the byte cap is reached; a single row over the byte cap goes alone.
fn should_flush(rows: usize, bytes: usize, per: usize) -> bool {
    rows >= per || bytes >= INSERT_BYTES
}

/// Sets each destination sequence so its next value follows the source's last used one.
async fn restart_sequences(src: &mut Client, dst: &mut Client) -> tiberius::Result<()> {
    // shortcut: a sequence whose next value would pass its maximum fails this step; handle CYCLE/exhausted sequences if that shows up.
    let sql = "SELECT QUOTENAME(SCHEMA_NAME(schema_id)) + '.' + QUOTENAME(name), \
          CONVERT(nvarchar(40), CASE WHEN last_used_value IS NULL THEN CAST(start_value AS decimal(38, 0)) \
               ELSE CAST(current_value AS decimal(38, 0)) + CAST(increment AS decimal(38, 0)) END) \
        FROM sys.sequences";
    let seqs: Vec<(String, String)> = src
        .simple_query(sql)
        .await?
        .into_first_result()
        .await?
        .iter()
        .map(|r| (r.get::<&str, _>(0).unwrap_or_default().to_string(), r.get::<&str, _>(1).unwrap_or_default().to_string()))
        .collect();
    for (name, next) in seqs {
        if exists(dst, &name, "SO").await? {
            dst.simple_query(format!("ALTER SEQUENCE {name} RESTART WITH {next}")).await?.into_results().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(sql: &str, object: Option<&str>) -> Batch {
        Batch { sql: sql.into(), object: object.map(Into::into) }
    }

    #[test]
    fn sqlcmd_control_batches_are_skipped() {
        let check = "IF N'True' NOT LIKE N'True'\n    BEGIN\n        PRINT N'SQLCMD mode must be enabled to successfully execute this script.';\n        SET NOEXEC ON;\n    END";
        assert!(is_sqlcmd_control(&batch(check, None)));
        assert!(is_sqlcmd_control(&batch("USE [SeedLocal];", None)));
        assert!(is_sqlcmd_control(&batch("  SET NOEXEC OFF;  ", None)));
    }

    #[test]
    fn collation_must_be_a_plain_name() {
        assert!(is_plain_name("Latin1_General_100_CI_AS_SC"));
        assert!(!is_plain_name(""));
        assert!(!is_plain_name("Latin1; DROP DATABASE x"));
        assert!(!is_plain_name("Latin1]"));
    }

    #[test]
    fn failure_message_leaves_out_the_value() {
        let e = "BULK UPLOAD input failure: invalid data type, expecting Some(VarLenSized(Image)) but found String(Some(\"secret ( but found (\"))";
        match fail("data", Some("dbo.T"), e) {
            AppError::RefreshFailed { message, .. } => assert_eq!(message, "BULK UPLOAD input failure: invalid data type, expecting Some(VarLenSized(Image)) but found String"),
            other => panic!("{other:?}"),
        }
        match fail("data", None, "Login (a) failed but found (b)") {
            AppError::RefreshFailed { message, .. } => assert_eq!(message, "Login (a) failed but found (b)"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rows_per_insert_stays_under_server_limits_up_to_2100_columns() {
        assert_eq!(rows_per_insert(1), 1000);
        assert_eq!(rows_per_insert(2), 1000);
        assert_eq!(rows_per_insert(3), 666);
        assert_eq!(rows_per_insert(2000), 1);
        // One row of 2,100 parameters is the most a statement can carry; wider tables fail (see the shortcut note).
        assert_eq!(rows_per_insert(2100), 1);
    }

    #[test]
    fn schema_progress_is_logged_every_100th_batch_and_the_last() {
        let p = |done| logged(&RefreshEvent::SchemaProgress { done, total: 250 });
        assert!(!p(1) && !p(99) && p(100) && !p(101) && p(200) && p(250));
        assert!(logged(&RefreshEvent::Step { step: Step::Data }));
        assert!(logged(&RefreshEvent::TableRows { table: "t".into(), rows: 1 }));
    }

    #[test]
    fn column_report_lines() {
        assert_eq!(column_line("[Price] money", Some("CAST([Price] AS decimal(19, 4))")), "column [Price] money; read as CAST([Price] AS decimal(19, 4))");
        assert_eq!(column_line("[Total] int computed=1", None), "column [Total] int computed=1; not copied");
        let cols = [("[Id]".to_string(), "[Id]".to_string()), ("[Body]".to_string(), "CAST([Body] AS nvarchar(max))".to_string())];
        assert_eq!(select_sql(&cols, "[dbo].[Documents]"), "SELECT [Id], CAST([Body] AS nvarchar(max)) FROM [dbo].[Documents]");
    }

    #[test]
    fn value_size_counts_large_values_and_estimates_the_rest() {
        use std::borrow::Cow;
        assert_eq!(value_size(&ColumnData::String(Some(Cow::Owned("x".repeat(300_000))))), 300_000);
        assert_eq!(value_size(&ColumnData::Binary(Some(Cow::Owned(vec![0; 70_000])))), 70_000);
        assert_eq!(value_size(&ColumnData::Xml(Some(Cow::Owned(tiberius::xml::XmlData::new("<a/>"))))), 4);
        assert_eq!(value_size(&ColumnData::I32(Some(7))), 16);
        assert_eq!(value_size(&ColumnData::String(None)), 16);
    }

    #[test]
    fn insert_flushes_on_row_cap_or_byte_cap() {
        assert!(!should_flush(999, 1_000, 1000));
        assert!(should_flush(1000, 1_000, 1000));
        assert!(!should_flush(10, INSERT_BYTES - 1, 1000));
        assert!(should_flush(10, INSERT_BYTES, 1000));
        // A single row over the byte cap is still sent, alone.
        assert!(should_flush(1, 50 << 20, 1000));
    }

    #[test]
    fn object_batches_always_run() {
        let proc = "CREATE PROCEDURE dbo.Admin AS\n  SET NOEXEC ON;\n  SELECT 1;";
        assert!(!is_sqlcmd_control(&batch(proc, Some("Procedure [dbo].[Admin]"))));
        assert!(!is_sqlcmd_control(&batch(proc, None)));
        assert!(!is_sqlcmd_control(&batch("SET NOEXEC ON;", Some("Procedure [dbo].[X]"))));
        assert!(!is_sqlcmd_control(&batch("USE [Other];", Some("Procedure [dbo].[X]"))));
    }
}
