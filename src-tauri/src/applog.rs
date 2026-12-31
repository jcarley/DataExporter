//! The app's own log, `~/.dataexporter/logs/app.log`: what startup and each command did, so a failure can be
//! diagnosed from the file alone. Best-effort: without a writable folder the app runs unlogged.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use time::{OffsetDateTime, UtcOffset, macros::format_description};

const MAX_BYTES: u64 = 1024 * 1024;

static APP_LOG: OnceLock<AppLog> = OnceLock::new();
/// Tells a crash while running from a failure to start.
static PAGE_LOADED: AtomicBool = AtomicBool::new(false);

struct AppLog {
    path: PathBuf,
    file: Mutex<File>,
    offset: UtcOffset,
}

impl Log for AppLog {
    fn enabled(&self, m: &Metadata) -> bool {
        keeps(m.target(), m.level())
    }

    fn log(&self, r: &Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let stamp = OffsetDateTime::now_utc()
            .to_offset(self.offset)
            .format(format_description!("[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:3] [offset_hour sign:mandatory]:[offset_minute]"))
            .unwrap_or_default();
        let text = r.args().to_string().replace('\n', "\n  ");
        // An unbuffered File: each line reaches the OS at once, so a crash keeps what was written.
        let _ = self.file.lock().unwrap_or_else(|p| p.into_inner()).write_all(format!("{stamp} {} {text}\n", r.level()).as_bytes());
    }

    fn flush(&self) {}
}

/// Other crates are left out, as the database and encryption ones could log connection details.
fn keeps(target: &str, level: Level) -> bool {
    if target.starts_with("dataexporter") {
        level <= Level::Info
    } else {
        level <= Level::Warn && (target.starts_with("tauri") || target.starts_with("wry"))
    }
}

/// Opens `app.log` in the first folder that takes it, and says why the ones before it didn't.
fn open(dirs: &[PathBuf]) -> (Option<(PathBuf, File)>, Vec<String>) {
    let mut problems = Vec::new();
    for dir in dirs {
        match open_in(dir) {
            Ok(opened) => return (Some(opened), problems),
            Err(e) => problems.push(crate::error::file_message("write app.log in", dir, &e)),
        }
    }
    (None, problems)
}

fn open_in(dir: &Path) -> std::io::Result<(PathBuf, File)> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("app.log");
    let file = OpenOptions::new().create(true).append(true).open(&path)?;
    if file.metadata()?.len() > MAX_BYTES {
        // Through a second handle: Windows refuses to truncate one opened for append.
        OpenOptions::new().write(true).truncate(true).open(&path)?;
    }
    Ok((path, file))
}

/// Call first in `run()`: before Tauri, so its failures are logged, and before any thread, so the local time can be read.
pub fn init() {
    let home = std::env::home_dir().map(|h| h.join(".dataexporter").join("logs"));
    let dirs: Vec<PathBuf> = home.into_iter().chain([std::env::temp_dir().join("DataExporter")]).collect();
    let (opened, problems) = open(&dirs);
    if let Some((path, file)) = opened {
        let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
        if log::set_logger(APP_LOG.get_or_init(|| AppLog { path, file: Mutex::new(file), offset })).is_ok() {
            log::set_max_level(LevelFilter::Info);
        }
    }
    log::info!("---- DataExporter {} starting on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    for p in problems {
        log::warn!("{p}");
    }
    match std::env::current_exe() {
        Ok(exe) => log::info!("running from {}", exe.display()),
        Err(e) => log::warn!("couldn't read the app's own path: {e}"),
    }
    if let Some(l) = APP_LOG.get() {
        log::info!("logging to {}", l.path.display());
    }
}

pub fn page_loaded() {
    if !PAGE_LOADED.swap(true, Ordering::Relaxed) {
        log::info!("page loaded");
    }
}

/// The release build has no console and aborts on a panic, so without this it closes without a word.
pub fn report_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("{info}");
        default(info);
        #[cfg(all(windows, not(debug_assertions)))]
        show(&crash_message(PAGE_LOADED.load(Ordering::Relaxed), &info.to_string(), APP_LOG.get().map(|l| l.path.as_path())));
    }));
}

#[cfg(any(test, all(windows, not(debug_assertions))))]
fn crash_message(page_loaded: bool, reason: &str, log: Option<&Path>) -> String {
    let what = if page_loaded { "Data Exporter stopped working." } else { "Data Exporter couldn't start." };
    let log = log.map(|p| format!("\n\nThe log has more detail:\n{}", p.display())).unwrap_or_default();
    format!("{what}\n\n{reason}{log}")
}

#[cfg(all(windows, not(debug_assertions)))]
fn show(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("Data Exporter"));
    // On its own thread: the box runs a message loop, which on a panicking main thread would re-enter Tauri.
    let _ = std::thread::Builder::new()
        // SAFETY: both strings are NUL-terminated and outlive the call; a null owner is allowed.
        .spawn(move || unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND) })
        .map(|t| t.join());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_the_folder_and_appends() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("a").join("logs");
        for line in ["one\n", "two\n"] {
            let (opened, problems) = open(std::slice::from_ref(&dir));
            assert!(problems.is_empty(), "{problems:?}");
            opened.unwrap().1.write_all(line.as_bytes()).unwrap();
        }
        assert_eq!(std::fs::read_to_string(dir.join("app.log")).unwrap(), "one\ntwo\n");
    }

    #[test]
    fn falls_back_and_says_why() {
        let d = tempfile::tempdir().unwrap();
        let blocked = d.path().join("a-file");
        std::fs::write(&blocked, "").unwrap();
        let good = d.path().join("good");
        let (opened, problems) = open(&[blocked.clone(), good.clone()]);
        assert_eq!(opened.unwrap().0, good.join("app.log"));
        assert!(problems.len() == 1 && problems[0].contains("a-file"), "{problems:?}");
        assert!(open(&[blocked]).0.is_none());
    }

    #[test]
    fn starts_over_when_too_big() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("app.log");
        std::fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        let (_, mut file) = open_in(d.path()).unwrap();
        file.write_all(b"new\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new\n");
    }

    #[test]
    fn keeps_only_our_lines_and_tauri_warnings() {
        assert!(keeps("dataexporter_lib::commands", Level::Info));
        assert!(!keeps("dataexporter_lib::commands", Level::Debug));
        assert!(keeps("tauri::manager::webview", Level::Error) && keeps("wry", Level::Warn));
        assert!(!keeps("tauri", Level::Info));
        assert!(!keeps("tiberius::client", Level::Error) && !keeps("age", Level::Error));
    }

    #[test]
    fn crash_message_names_the_stage_and_the_log() {
        let m = crash_message(false, "boom", Some(Path::new("app.log")));
        assert!(m.starts_with("Data Exporter couldn't start.") && m.contains("boom") && m.ends_with("app.log"), "{m}");
        assert_eq!(crash_message(true, "boom", None), "Data Exporter stopped working.\n\nboom");
    }
}
