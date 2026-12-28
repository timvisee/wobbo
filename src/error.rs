use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug)]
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

impl<E: Into<anyhow::Error>> From<E> for Error {
    fn from(error: E) -> Self {
        Self::Internal(error.into())
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Client(status, message) => (status, message),
            Self::Internal(error) => {
                tracing::error!("internal error: {error:#}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong".to_owned(),
                )
            }
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}
