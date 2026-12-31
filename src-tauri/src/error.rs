use serde::Serialize;
use std::io::ErrorKind;
use std::path::Path;
use thiserror::Error;

/// Errors sent to the frontend as `{ "kind": "...", ... }`. Display text never contains a password.
#[derive(Debug, Clone, PartialEq, Error, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppError {
    #[error("sqlpackage was not found")]
    SqlpackageMissing,
    #[error("wrong password")]
    WrongPassword,
    #[error("a password is required")]
    PasswordRequired,
    #[error("connection failed: {message}")]
    Connection { message: String },
    #[error("the destination must be a local server")]
    DestinationNotLocal,
    #[error("the destination is the same as the source")]
    DestinationIsSource,
    /// `step` is one of: extract, drop, schema, data, sequences, cleanup.
    #[error("refresh failed at step {step}: {message}")]
    RefreshFailed {
        step: String,
        table: Option<String>,
        message: String,
        output: Option<String>,
    },
    #[error("internal error: {message}")]
    Internal { message: String },
}

/// "Can't <action> <path>.", what the user can do about it, then the system's own words.
pub fn file_message(action: &str, path: &Path, e: &std::io::Error) -> String {
    let hint = match e.kind() {
        ErrorKind::PermissionDenied => " Check that your account has access to it and that security software isn't blocking it.",
        ErrorKind::NotFound => " It doesn't exist or can't be reached.",
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => " The disk is full. Free some space and try again.",
        _ => "",
    };
    format!("Can't {action} {}.{hint} ({e})", path.display())
}

pub fn file_error(action: &str, path: &Path, e: std::io::Error) -> AppError {
    AppError::Internal { message: file_message(action, path, &e) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_message_names_the_path_and_what_to_do() {
        let m = |k: ErrorKind| file_message("read", Path::new("x.enc"), &k.into());
        for (kind, hint) in [(ErrorKind::PermissionDenied, "security software"), (ErrorKind::NotFound, "doesn't exist"), (ErrorKind::StorageFull, "disk is full")] {
            assert!(m(kind).starts_with("Can't read x.enc. ") && m(kind).contains(hint), "{}", m(kind));
        }
        assert_eq!(m(ErrorKind::TimedOut), "Can't read x.enc. (timed out)");
    }
}
