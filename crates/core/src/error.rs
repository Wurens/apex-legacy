use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{0}")]
    Conflict(&'static str),
    #[error("{0}")]
    Unsafe(&'static str),
    #[error("io")]
    Io(#[from] std::io::Error),
    #[error("metadata")]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Serialize)]
pub struct UserError {
    pub code: String,
}
impl From<Error> for UserError {
    fn from(error: Error) -> Self {
        // Avoid exposing personal paths in logs or IPC errors.
        let code = match error {
            Error::Invalid(code) | Error::Conflict(code) | Error::Unsafe(code) => code,
            Error::Json(_) => "metadata",
            Error::Io(ref e) => match e.raw_os_error() {
                Some(32 | 33) => "locked",
                Some(112 | 39) => "space",
                _ => match e.kind() {
                    std::io::ErrorKind::PermissionDenied => "permission",
                    std::io::ErrorKind::NotFound => "missing",
                    _ => "io",
                },
            },
        };
        tracing::warn!(code, "operation_failed");
        Self { code: code.into() }
    }
}
