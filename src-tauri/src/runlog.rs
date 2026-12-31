//! A plain-text log of one refresh run, written so a failure can be diagnosed from the file alone.

use crate::error::{AppError, file_error, file_message};
use crate::sqlpackage::scrub;
use serde::Serialize;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use time::{OffsetDateTime, UtcOffset, macros::format_description};

pub const KEEP: usize = 20;

/// Best-effort: any I/O error disables the log and the run carries on.
pub struct RunLog {
    file: Option<(PathBuf, File)>,
    secrets: Vec<String>,
    offset: UtcOffset,
    /// The local offset couldn't be read, so times are UTC.
    fell_back: bool,
}

impl RunLog {
    pub fn create(dir: &Path, mut secrets: Vec<String>) -> RunLog {
        // Longest first, so a secret containing another is replaced whole.
        secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
        // On Unix this fails once threads exist; UTC is then good enough for a dev laptop.
        let local = UtcOffset::current_local_offset().ok();
        let (offset, fell_back) = (local.unwrap_or(UtcOffset::UTC), local.is_none());
        let file = open(dir, offset).inspect_err(|e| log::warn!("this refresh has no log: {}", file_message("write a log in", dir, e))).ok();
        RunLog { file, secrets, offset, fell_back }
    }

    pub fn disabled() -> RunLog {
        RunLog { file: None, secrets: Vec::new(), offset: UtcOffset::UTC, fell_back: true }
    }

    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(|(p, _)| p.as_path())
    }

    /// The run's start as a full local date-time with its UTC offset.
    pub fn clock_line(&self) -> String {
        clock_line(now(self.offset), self.fell_back)
    }

    /// A timestamp, then the scrubbed text; continuation lines are indented by 2 spaces.
    pub fn line(&mut self, text: &str) {
        let Some((_, f)) = &mut self.file else { return };
        let secrets: Vec<&str> = self.secrets.iter().map(String::as_str).collect();
        let text = scrub(text, &secrets).replace("\r\n", "\n").trim_end().replace('\n', "\n  ");
        let stamp = now(self.offset).format(format_description!("[hour]:[minute]:[second].[subsecond digits:3]")).unwrap_or_default();
        // An unbuffered File: each line reaches the OS at once, so a crash keeps what was written.
        if f.write_all(format!("{stamp} {text}\n").as_bytes()).is_err() {
            log::warn!("the refresh log stopped: it can't be written any more");
            self.file = None;
        }
    }

    pub fn block(&mut self, title: &str, body: &str) {
        let body = if body.trim().is_empty() { "(empty)" } else { body };
        self.line(&format!("{title}:\n{body}"));
    }
}

/// A new file named after the current time, once old logs are pruned.
fn open(dir: &Path, offset: UtcOffset) -> std::io::Result<(PathBuf, File)> {
    std::fs::create_dir_all(dir)?;
    prune(dir);
    let stamp = now(offset).format(format_description!("[year]-[month]-[day]-[hour][minute][second]")).map_err(std::io::Error::other)?;
    let mut n = 1;
    loop {
        let name = if n == 1 { format!("refresh-{stamp}.log") } else { format!("refresh-{stamp}-{n}.log") };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 99 => n += 1,
            opened => return opened.map(|f| (path, f)),
        }
    }
}

fn now(offset: UtcOffset) -> OffsetDateTime {
    OffsetDateTime::now_utc().to_offset(offset)
}

fn clock_line(t: OffsetDateTime, fell_back: bool) -> String {
    let stamp = t.format(format_description!("[year]-[month]-[day] [hour]:[minute]:[second] [offset_hour sign:mandatory]:[offset_minute]")).unwrap_or_default();
    format!("started {stamp} ({})", if fell_back { "UTC: the local offset couldn't be read" } else { "local time" })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Succeeded,
    Failed,
    Unfinished,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub name: String,
    pub outcome: Outcome,
}

fn outcome(text: &str) -> Outcome {
    if text.contains("Run succeeded") {
        Outcome::Succeeded
    } else if text.contains("Run failed") {
        Outcome::Failed
    } else {
        Outcome::Unfinished
    }
}

/// The frontend picks logs by name, so only a bare `refresh-<digits and dashes>.log` is accepted.
fn is_log_name(name: &str) -> bool {
    name.strip_prefix("refresh-")
        .and_then(|n| n.strip_suffix(".log"))
        .is_some_and(|stem| !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
}

/// The refresh logs in `dir`, newest first; a missing folder has none.
pub fn list(dir: &Path) -> std::io::Result<Vec<LogEntry>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut logs: Vec<LogEntry> = entries
        .filter_map(|e| {
            let e = e.ok()?;
            let name = e.file_name().into_string().ok().filter(|n| is_log_name(n))?;
            let text = std::fs::read(e.path())
                .inspect_err(|err| log::warn!("left out of the log list: {}", file_message("read", &e.path(), err)))
                .ok()?;
            Some(LogEntry { outcome: outcome(&String::from_utf8_lossy(&text)), name })
        })
        .collect();
    // By stem, so `refresh-T-2.log` sorts after `refresh-T.log`.
    logs.sort_by(|a, b| b.name.trim_end_matches(".log").cmp(a.name.trim_end_matches(".log")));
    Ok(logs)
}

fn log_path(dir: &Path, name: &str) -> Result<PathBuf, AppError> {
    if is_log_name(name) { Ok(dir.join(name)) } else { Err(AppError::Internal { message: "Not a log file.".into() }) }
}

/// Permanently. A log that is already gone counts as deleted.
pub fn delete(dir: &Path, name: &str) -> Result<(), AppError> {
    match std::fs::remove_file(log_path(dir, name)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(AppError::Internal { message: e.to_string() }),
        _ => Ok(()),
    }
}

pub fn read(dir: &Path, name: &str) -> Result<String, AppError> {
    let path = log_path(dir, name)?;
    std::fs::read(&path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .map_err(|e| file_error("read", &path, e))
}

/// Leaves room for one more: deletes all but the newest `KEEP - 1` refresh logs.
fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("refresh-") && n.ends_with(".log"))
        .collect();
    // By stem, so `refresh-T-2.log` sorts after `refresh-T.log`.
    names.sort_by(|a, b| a.trim_end_matches(".log").cmp(b.trim_end_matches(".log")));
    for n in &names[..names.len().saturating_sub(KEEP - 1)] {
        let _ = std::fs::remove_file(dir.join(n));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logs(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("refresh-") && n.ends_with(".log"))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn clock_line_shows_offset_and_says_when_it_fell_back() {
        let t = time::macros::datetime!(2026-12-14 15:03:22 +01:00);
        assert_eq!(clock_line(t, false), "started 2026-12-14 15:03:22 +01:00 (local time)");
        let u = time::macros::datetime!(2026-12-14 14:03:22 UTC);
        assert_eq!(clock_line(u, true), "started 2026-12-14 14:03:22 +00:00 (UTC: the local offset couldn't be read)");
    }

    #[test]
    fn creates_named_file() {
        let dir = tempfile::tempdir().unwrap();
        let log = RunLog::create(dir.path(), vec![]);
        let name = log.path().expect("enabled").file_name().unwrap().to_str().unwrap().to_string();
        // refresh-YYYY-MM-DD-HHMMSS.log
        let shape: String = name.chars().map(|c| if c.is_ascii_digit() { '9' } else { c }).collect();
        assert_eq!(shape, "refresh-9999-99-99-999999.log");
    }

    #[test]
    fn same_second_gets_a_suffix() {
        let dir = tempfile::tempdir().unwrap();
        let a = RunLog::create(dir.path(), vec![]);
        let b = RunLog::create(dir.path(), vec![]);
        assert_ne!(a.path(), b.path());
        assert!(b.path().is_some());
    }

    #[test]
    fn scrubs_every_write() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RunLog::create(dir.path(), vec!["p@ss".into(), "'p@ss'".into()]);
        log.line("login failed for p@ss");
        log.block("out", "x 'p@ss' y\nsecond line");
        let text = std::fs::read_to_string(log.path().unwrap()).unwrap();
        assert!(!text.contains("p@ss"), "{text}");
        assert!(text.contains("***"), "{text}");
        assert!(text.contains("\n  second line"), "continuation lines are indented: {text}");
    }

    #[test]
    fn prune_keeps_newest_20() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..25 {
            std::fs::write(dir.path().join(format!("refresh-2026-01-01-0000{n:02}.log")), "").unwrap();
        }
        std::fs::write(dir.path().join("other.txt"), "").unwrap();
        let log = RunLog::create(dir.path(), vec![]);
        let left = logs(dir.path());
        assert_eq!(left.len(), KEEP, "{left:?}");
        assert_eq!(left[0], "refresh-2026-01-01-000006.log");
        assert!(left.contains(&log.path().unwrap().file_name().unwrap().to_string_lossy().into_owned()));
        assert!(dir.path().join("other.txt").exists());
    }

    #[test]
    fn unwritable_dir_is_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a-file");
        std::fs::write(&file, "").unwrap();
        let mut log = RunLog::create(&file, vec![]);
        assert!(log.path().is_none());
        log.line("no panic");
        log.block("t", "b");
    }

    fn write(dir: &Path, name: &str, body: &str) {
        std::fs::write(dir.join(name), body).unwrap();
    }

    #[test]
    fn list_logs_missing_dir_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(list(&dir.path().join("logs")).unwrap().is_empty());
    }

    #[test]
    fn list_sorts_newest_first_and_reads_outcomes() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "refresh-2026-12-01-090000.log", "09:00 a\n09:01 Run succeeded in 2s: 1 tables\n");
        write(dir.path(), "refresh-2026-12-02-090000.log", "09:00 a\n09:01 Run failed after 1s: boom\n");
        write(dir.path(), "refresh-2026-12-03-090000.log", "09:00 a\n");
        write(dir.path(), "connections.enc", "x");
        write(dir.path(), "notes.txt", "Run succeeded");
        let got: Vec<(String, Outcome)> = list(dir.path()).unwrap().into_iter().map(|e| (e.name, e.outcome)).collect();
        assert_eq!(
            got,
            vec![
                ("refresh-2026-12-03-090000.log".to_string(), Outcome::Unfinished),
                ("refresh-2026-12-02-090000.log".to_string(), Outcome::Failed),
                ("refresh-2026-12-01-090000.log".to_string(), Outcome::Succeeded),
            ]
        );
    }

    #[test]
    fn outcome_unfinished_without_result_line() {
        assert_eq!(outcome("09:00 started\n09:01 Step data\n"), Outcome::Unfinished);
    }

    #[test]
    fn delete_removes_only_the_named_log() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        write(&logs, "refresh-2026-12-01-090000.log", "a");
        write(&logs, "refresh-2026-12-02-090000.log", "b");
        write(&logs, "notes.txt", "c");
        write(dir.path(), "connections.enc", "x");
        delete(&logs, "refresh-2026-12-01-090000.log").unwrap();
        delete(&logs, "refresh-2026-12-01-090000.log").unwrap(); // already gone
        for bad in ["../connections.enc", "notes.txt", "", "refresh-../../connections.enc.log"] {
            assert!(delete(&logs, bad).is_err(), "{bad}");
        }
        assert_eq!(list(&logs).unwrap().len(), 1);
        assert!(logs.join("notes.txt").exists() && dir.path().join("connections.enc").exists());
    }

    #[test]
    fn read_log_refuses_non_log_names() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["../connections.enc", "refresh-1.log/../x", "/etc/passwd", "..\\x.log", "connections.enc", "refresh-2026.txt", "refresh-../a.log", ""] {
            assert!(read(dir.path(), name).is_err(), "{name:?} was accepted");
        }
    }

    #[test]
    fn read_returns_contents() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "refresh-2026-12-14-154210-2.log", "hello\n");
        assert_eq!(read(dir.path(), "refresh-2026-12-14-154210-2.log").unwrap(), "hello\n");
    }
}
