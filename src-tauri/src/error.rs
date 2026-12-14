use serde::Serialize;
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
