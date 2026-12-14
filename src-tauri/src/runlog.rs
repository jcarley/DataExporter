//! A plain-text log of one refresh run, written so a failure can be diagnosed from the file alone.

use crate::sqlpackage::scrub;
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
        let file = std::fs::create_dir_all(dir).ok().and_then(|_| {
            prune(dir);
            let stamp = now(offset).format(format_description!("[year]-[month]-[day]-[hour][minute][second]")).ok()?;
            (1..100).find_map(|n| {
                let name = if n == 1 { format!("refresh-{stamp}.log") } else { format!("refresh-{stamp}-{n}.log") };
                let path = dir.join(name);
                match OpenOptions::new().write(true).create_new(true).open(&path) {
                    Ok(f) => Some(Some((path, f))),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(_) => Some(None),
                }
            })?
        });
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
            self.file = None;
        }
    }

    pub fn block(&mut self, title: &str, body: &str) {
        let body = if body.trim().is_empty() { "(empty)" } else { body };
        self.line(&format!("{title}:\n{body}"));
    }
}

fn now(offset: UtcOffset) -> OffsetDateTime {
    OffsetDateTime::now_utc().to_offset(offset)
}

fn clock_line(t: OffsetDateTime, fell_back: bool) -> String {
    let stamp = t.format(format_description!("[year]-[month]-[day] [hour]:[minute]:[second] [offset_hour sign:mandatory]:[offset_minute]")).unwrap_or_default();
    format!("started {stamp} ({})", if fell_back { "UTC: the local offset couldn't be read" } else { "local time" })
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
}
