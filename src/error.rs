use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub type Result<T, E = Error> = std::result::Result<T, E>;

pub enum Error {
    /// An expected failure with a message that is safe to show to the user.
    Client(StatusCode, String),
    Internal(anyhow::Error),
}

impl Error {
    pub fn bad(message: impl Into<String>) -> Self {
        Self::Client(StatusCode::BAD_REQUEST, message.into())
    }
    pub fn not_found() -> Self {
        Self::Client(StatusCode::NOT_FOUND, "Not found".into())
    }
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::Client(StatusCode::FORBIDDEN, message.into())
    }
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::Client(StatusCode::UNAUTHORIZED, message.into())
    }
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Client(StatusCode::CONFLICT, message.into())
    }
}

/// For the log, on a single line.
impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Client(_, message) => f.write_str(message),
            Self::Internal(error) => write!(f, "{error:#}"),
        }
    }
}

impl<E: Into<anyhow::Error>> From<E> for Error {
    fn from(error: E) -> Self {
        let error = error.into();
        // PostgreSQL can't store a null character. Nobody types those.
        let code = match error.downcast_ref::<sqlx::Error>() {
            Some(sqlx::Error::Database(error)) => error.code(),
            _ => None,
        };
        if code.as_deref() == Some("22021") {
            return Self::bad("This has characters that can't be saved");
        }
        Self::Internal(error)
    }
}

/// Whether the disk is full, or can't be written to.
fn cannot_save(error: &anyhow::Error) -> bool {
    let Some(sqlx::Error::Database(error)) = error.downcast_ref() else {
        return false;
    };
    let code = error.code().unwrap_or_default();
    // SQLite has details in the higher bits of a number.
    let sqlite = code.parse::<u32>().ok().filter(|_| code.len() < 5);
    matches!(sqlite.map(|code| code & 0xff), Some(8 | 13)) || matches!(&*code, "53100" | "25006")
}

/// Whether the database is gone, or has too much to do.
fn cannot_reach(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref(),
        Some(sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed | sqlx::Error::Io(_))
    )
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Client(status, message) => (status, message),
            Self::Internal(error) => {
                tracing::error!("internal error: {error:#}");
                let message = if cannot_save(&error) {
                    "The server can't save anything right now, its disk may be full"
                } else if cannot_reach(&error) {
                    "The server can't reach its database right now, try again later"
                } else {
                    "Something went wrong"
                };
                (StatusCode::INTERNAL_SERVER_ERROR, message.to_owned())
            }
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}
