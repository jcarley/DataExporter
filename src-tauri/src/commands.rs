//! Tauri commands: thin wrappers over the backend modules. Args are camelCase on the JS side.

use crate::error::{AppError, file_error};
use crate::model::{Connection, Setup, TableInfo};
use crate::refresh::{self, RunSummary};
use crate::runlog::{self, LogEntry, RunLog};
use crate::{db, guard, settings, sqlpackage};
use age::secrecy::{ExposeSecret, SecretString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

/// The connections password, kept in memory for the session once the user has unlocked or saved.
#[derive(Default)]
pub struct Session {
    pub password: Mutex<Option<SecretString>>,
    refreshing: tokio::sync::Mutex<()>,
}

fn machine_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

fn settings_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    app.path()
        .home_dir()
        .map(|h| h.join(".dataexporter"))
        .map_err(|e| AppError::Internal { message: format!("find home folder: {e}") })
}

fn log_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    Ok(settings_dir(app)?.join("logs"))
}

fn lock(session: &Session) -> std::sync::MutexGuard<'_, Option<SecretString>> {
    session.password.lock().unwrap_or_else(|p| p.into_inner())
}

/// A given password wins and is remembered; otherwise the session's; otherwise PasswordRequired.
pub fn resolve_password(given: Option<String>, session: &Mutex<Option<SecretString>>) -> Result<SecretString, AppError> {
    let mut slot = session.lock().unwrap_or_else(|p| p.into_inner());
    match given {
        Some(p) => {
            let s = SecretString::from(p);
            *slot = Some(s.clone());
            Ok(s)
        }
        None => slot.clone().ok_or(AppError::PasswordRequired),
    }
}

/// A saved file this session hasn't unlocked must not be replaced: startup may have missed it, as Windows reports an
/// offline network folder as "not found".
fn password_to_save(dir: &Path, given: Option<String>, session: &Mutex<Option<SecretString>>) -> Result<SecretString, AppError> {
    let locked = session.lock().unwrap_or_else(|p| p.into_inner()).is_none();
    if locked && settings::connections_exists(dir)? {
        return Err(AppError::Internal { message: "Saved setups already exist. Restart Data Exporter to unlock them.".into() });
    }
    resolve_password(given, session)
}

/// Puts a command's start and result in the app log. Never its arguments: they hold passwords.
/// A start without a result means the app hung or crashed there.
fn logged<T>(command: &str, work: impl FnOnce() -> Result<T, AppError>) -> Result<T, AppError> {
    log::info!("{command}: started");
    log_result(command, work())
}

async fn logged_async<T>(command: &str, work: impl Future<Output = Result<T, AppError>>) -> Result<T, AppError> {
    log::info!("{command}: started");
    log_result(command, work.await)
}

fn log_result<T>(command: &str, result: Result<T, AppError>) -> Result<T, AppError> {
    match &result {
        Ok(_) => log::info!("{command}: ok"),
        Err(e) => log::warn!("{command}: {e}"),
    }
    result
}

/// Held for the whole run: a reloaded page forgets its run, but the run goes on.
fn claim_refresh(session: &Session) -> Result<tokio::sync::MutexGuard<'_, ()>, AppError> {
    session.refreshing.try_lock().map_err(|_| AppError::Internal { message: "A refresh is already running. Wait for it to finish.".into() })
}

#[tauri::command]
pub fn check_sqlpackage() -> Option<String> {
    log::info!("check_sqlpackage: started");
    let path = sqlpackage::locate().map(|p| p.to_string_lossy().into_owned());
    log::info!("check_sqlpackage: {}", path.as_deref().unwrap_or("not found"));
    path
}

#[tauri::command]
pub fn connections_exist(app: AppHandle) -> Result<bool, AppError> {
    logged("connections_exist", || settings::connections_exists(&settings_dir(&app)?))
}

/// scrypt is slow (about a second), so keep it off the main thread.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, AppError> + Send + 'static) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Internal { message: format!("background task: {e}") })?
}

#[tauri::command]
pub async fn unlock_setups(app: AppHandle, session: State<'_, Session>, password: String) -> Result<Vec<Setup>, AppError> {
    logged_async("unlock_setups", async {
        let dir = settings_dir(&app)?;
        let pw = password.clone();
        let c = blocking(move || settings::load_setups(&dir, &pw)).await?;
        *lock(&session) = Some(SecretString::from(password));
        Ok(c)
    })
    .await
}

#[tauri::command]
pub async fn save_setups(
    app: AppHandle,
    session: State<'_, Session>,
    setups: Vec<Setup>,
    password: Option<String>,
) -> Result<(), AppError> {
    logged_async("save_setups", async {
        let dir = settings_dir(&app)?;
        let pw = password_to_save(&dir, password, &session.password)?;
        blocking(move || settings::save_setups(&dir, &setups, pw.expose_secret())).await
    })
    .await
}

#[tauri::command]
pub fn reset_connections(app: AppHandle, session: State<'_, Session>) -> Result<(), AppError> {
    logged("reset_connections", || {
        settings::delete_connections(&settings_dir(&app)?)?;
        *lock(&session) = None;
        Ok(())
    })
}

#[tauri::command]
pub fn load_unticked(app: AppHandle, source: Connection) -> Result<Vec<String>, AppError> {
    logged("load_unticked", || settings::load_unticked(&settings_dir(&app)?, &source))
}

#[tauri::command]
pub fn save_unticked(app: AppHandle, source: Connection, unticked: Vec<String>) -> Result<(), AppError> {
    logged("save_unticked", || settings::save_unticked(&settings_dir(&app)?, &source, &unticked))
}

#[tauri::command]
pub async fn test_connection(connection: Connection) -> Result<(), AppError> {
    logged_async("test_connection", db::test_connection(&connection)).await
}

#[tauri::command]
pub async fn list_tables(connection: Connection) -> Result<Vec<TableInfo>, AppError> {
    logged_async("list_tables", db::list_tables(&connection)).await
}

#[tauri::command]
pub fn check_destination(source: Connection, destination: Connection) -> Result<(), AppError> {
    logged("check_destination", || guard::check_destination(&source, &destination, &machine_name()))
}

#[tauri::command]
pub fn list_logs(app: AppHandle) -> Result<Vec<LogEntry>, AppError> {
    logged("list_logs", || {
        let dir = log_dir(&app)?;
        runlog::list(&dir).map_err(|e| file_error("read the folder", &dir, e))
    })
}

#[tauri::command]
pub fn read_log(app: AppHandle, name: String) -> Result<String, AppError> {
    logged("read_log", || runlog::read(&log_dir(&app)?, &name))
}

#[tauri::command]
pub fn delete_log(app: AppHandle, name: String) -> Result<(), AppError> {
    logged("delete_log", || runlog::delete(&log_dir(&app)?, &name))
}

/// Opened from Rust so the frontend's opener permission stays limited to revealing one file.
#[tauri::command]
pub fn open_logs_folder(app: AppHandle) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    logged("open_logs_folder", || {
        let dir = log_dir(&app)?;
        std::fs::create_dir_all(&dir).map_err(|e| file_error("create the folder", &dir, e))?;
        app.opener()
            .open_path(dir.to_string_lossy(), None::<&str>)
            .map_err(|e| AppError::Internal { message: format!("Can't open {}. ({e})", dir.display()) })
    })
}

#[tauri::command]
pub async fn start_refresh(
    app: AppHandle,
    session: State<'_, Session>,
    source: Connection,
    destination: Connection,
    tables: Vec<String>,
) -> Result<RunSummary, AppError> {
    logged_async("start_refresh", async {
        let _running = claim_refresh(&session)?;
        let exe = sqlpackage::locate().ok_or(AppError::SqlpackageMissing)?;
        let secrets = [sqlpackage::secrets(&source), sqlpackage::secrets(&destination)].concat();
        let mut log = log_dir(&app).map(|d| RunLog::create(&d, secrets)).unwrap_or_else(|e| {
            log::warn!("this refresh has no log: {e}");
            RunLog::disabled()
        });
        refresh::run(&exe, &source, &destination, &tables, &machine_name(), |event| {
            let _ = app.emit("refresh-progress", event);
        }, &mut log)
        .await
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_refresh_at_a_time() {
        let session = Session::default();
        let first = claim_refresh(&session).unwrap();
        assert_eq!(claim_refresh(&session).unwrap_err(), AppError::Internal { message: "A refresh is already running. Wait for it to finish.".into() });
        drop(first);
        assert!(claim_refresh(&session).is_ok());
    }

    #[test]
    fn a_locked_file_is_never_saved_over() {
        let d = tempfile::tempdir().unwrap();
        settings::save_setups(d.path(), &[], "old").unwrap();
        let session = Mutex::new(None);
        for given in [None, Some("new".to_string())] {
            assert!(matches!(password_to_save(d.path(), given, &session), Err(AppError::Internal { .. })));
            assert!(session.lock().unwrap().is_none(), "a refused password must not be remembered");
        }
        assert!(settings::load_setups(d.path(), "old").is_ok());

        *session.lock().unwrap() = Some(SecretString::from("old".to_string()));
        assert!(password_to_save(d.path(), None, &session).is_ok());

        *session.lock().unwrap() = None;
        settings::delete_connections(d.path()).unwrap();
        assert!(password_to_save(d.path(), Some("new".into()), &session).is_ok());
    }

    #[test]
    fn save_requires_password_first_time() {
        let session = Mutex::new(None);
        assert_eq!(resolve_password(None, &session).unwrap_err(), AppError::PasswordRequired);

        let got = resolve_password(Some("x".into()), &session).unwrap();
        assert_eq!(got.expose_secret(), "x");
        assert_eq!(session.lock().unwrap().as_ref().unwrap().expose_secret(), "x");

        let again = resolve_password(None, &session).unwrap();
        assert_eq!(again.expose_secret(), "x");
    }
}
