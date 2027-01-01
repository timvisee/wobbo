//! Reads large requests. What is small as text can take a lot more memory once it
//! is read, so this looks at how much there is first, and reads one at a time.

use axum::{
    Json,
    body::Bytes,
    extract::{FromRequest, Request},
    response::{IntoResponse, Response},
};
use serde::de::DeserializeOwned;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::{App, error::Error};

/// Way more than the largest import that is allowed has.
const MAX_OBJECTS: usize = 400_000;
const MAX_VALUES: usize = 4_000_000;

/// Like `Json`, for requests with a lot in them. Others wait until it is dropped.
pub struct Bulk<T>(pub T, pub OwnedSemaphorePermit);

impl<T: DeserializeOwned> FromRequest<App> for Bulk<T> {
    type Rejection = Response;

    async fn from_request(request: Request, app: &App) -> Result<Self, Response> {
        let body = Bytes::from_request(request, app)
            .await
            .map_err(IntoResponse::into_response)?;
        if !fits(&body) {
            return Err(Error::bad("This is too much at once").into_response());
        }
        let turn = Semaphore::acquire_owned(app.bulk.clone()).await;
        let turn = turn.expect("it is never closed");
        let Json(input) = Json::from_bytes(&body).map_err(IntoResponse::into_response)?;
        Ok(Self(input, turn))
    }
}

/// Whether this much JSON is fine to read.
pub fn fits(body: &[u8]) -> bool {
    let (objects, values) = count(body);
    objects <= MAX_OBJECTS && values <= MAX_VALUES
}

/// How many objects and separators there are in JSON, apart from those in text.
fn count(body: &[u8]) -> (usize, usize) {
    let (mut objects, mut values) = (0, 0);
    let mut in_text = false;
    let mut bytes = body.iter();
    while let Some(byte) = bytes.next() {
        match byte {
            b'"' => in_text = !in_text,
            b'\\' if in_text => {
                bytes.next();
            }
            b'{' if !in_text => objects += 1,
            b',' if !in_text => values += 1,
            _ => {}
        }
    }
    (objects, values)
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_what_is_not_text() {
        let json = br#"[{"a": "{,\\\"{,"}, {"b{": [1, 2, 3]}, "\\", {}]"#;
        assert_eq!(super::count(json), (3, 5));
    }
}
