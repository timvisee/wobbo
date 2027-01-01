//! The look of a project: a tint, a header and an emoji. It is optional, and
//! the same for everyone in the project.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize};

use crate::{
    App,
    auth::User,
    db::{Conn, client_id, new_id, now},
    error::{Error, Result},
    projects::{clean_color, require_editor, require_member},
};

/// Clients make pictures smaller than this before sending them.
const MAX_IMAGE_BYTES: usize = 600_000;
const MAX_IMAGE_SIDE: u16 = 2_000;
/// Size of the largest request, in which the picture is base64.
pub const MAX_BYTES: usize = 900_000;
/// The header that stands for the picture of the project itself.
const OWN: &str = "image";

/// Clients decide what the names mean, and skip those they don't know.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Color for the background.
    tint: Option<String>,
    /// Name of a drawing, or `image`.
    header: Option<String>,
    /// The picture to use as header.
    image: Option<String>,
    /// Which part of the picture to show, from 0 for the top to 100.
    #[serde(deserialize_with = "or_zero")]
    position: i64,
    /// Shown instead of the dot.
    emoji: Option<String>,
}

/// The first Android app sends null without a picture.
fn or_zero<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<i64, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

impl Look {
    fn clean(mut self) -> Result<Option<Self>> {
        for name in [&self.tint, &self.header].into_iter().flatten() {
            clean_color(name).map_err(|_| Error::bad("Unknown look"))?;
        }
        if let Some(emoji) = &self.emoji {
            let is_symbol = |c: char| !c.is_alphanumeric() && !c.is_whitespace() && !c.is_control();
            if emoji.len() > 40 || emoji.is_ascii() || !emoji.chars().all(is_symbol) {
                return Err(Error::bad("Choose a single emoji"));
            }
        }
        if self.header.as_deref() != Some(OWN) {
            self.image = None;
        } else if self.image.is_none() {
            self.header = None;
        }
        self.position = if self.image.is_some() {
            self.position.clamp(0, 100)
        } else {
            0
        };
        Ok((self != Self::default()).then_some(self))
    }
}

/// How it is read from the database.
#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct Stored(Option<Look>);

impl Stored {
    /// For those without an account. The picture is only for people in the project.
    pub fn without_image(&self) -> Option<Look> {
        let mut look = self.0.clone()?;
        look.image = None;
        look.clean().ok().flatten()
    }
}

impl From<Option<String>> for Stored {
    fn from(text: Option<String>) -> Self {
        Self(text.and_then(|text| serde_json::from_str(&text).ok()))
    }
}

async fn save(conn: &mut Conn, project_id: &str, look: Option<&Look>) -> Result<()> {
    sqlx::query("UPDATE projects SET look = $1 WHERE id = $2")
        .bind(look.map(serde_json::to_string).transpose()?)
        .bind(project_id)
        .execute(&mut *conn)
        .await?;
    // Only keep the picture that is in use.
    sqlx::query("DELETE FROM project_images WHERE project_id = $1 AND id <> $2")
        .bind(project_id)
        .bind(look.and_then(|look| look.image.as_deref()).unwrap_or(""))
        .execute(conn)
        .await?;
    Ok(())
}

/// Give a new project a look. Pictures don't come along with those.
pub async fn copy(conn: &mut Conn, project_id: &str, look: Option<Look>) -> Result<()> {
    let Some(mut look) = look else { return Ok(()) };
    look.image = None;
    save(conn, project_id, look.clean()?.as_ref()).await
}

/// Give a new project the look that it had elsewhere, with its picture.
pub async fn restore(
    conn: &mut Conn,
    project_id: &str,
    look: Option<Look>,
    data: Option<String>,
) -> Result<()> {
    let Some(data) = data else {
        return copy(conn, project_id, look).await;
    };
    let Some(mut look) = look else { return Ok(()) };
    check_image(&data)?;
    let image = new_id();
    sqlx::query(
        "INSERT INTO project_images (id, project_id, data, created_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(&image)
    .bind(project_id)
    .bind(data)
    .bind(now())
    .execute(&mut *conn)
    .await?;
    look.image = Some(image);
    save(conn, project_id, look.clean()?.as_ref()).await
}

/// The pictures in use by projects of a user, by project.
pub async fn images(conn: &mut Conn, user_id: &str) -> Result<HashMap<String, String>> {
    let images: Vec<(String, String)> = sqlx::query_as(
        "SELECT i.project_id, i.data FROM project_images i
         JOIN project_members m ON m.project_id = i.project_id AND m.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(images.into_iter().collect())
}

#[derive(Deserialize)]
pub struct Change {
    look: Option<Look>,
    /// The picture as base64, when it is a new one.
    data: Option<String>,
}

pub async fn update(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<Change>,
) -> Result<StatusCode> {
    let look = input.look.map(Look::clean).transpose()?.flatten();
    let data = input.data.map(|data| check_image(&data).map(|()| data));
    let data = data.transpose()?;
    let mut tx = app.write().await?;
    require_editor(&mut tx, &user.id, &id).await?;
    if let Some(image) = look.as_ref().and_then(|look| look.image.clone()) {
        let image = client_id(Some(image))?;
        if let Some(data) = data {
            sqlx::query(
                "INSERT INTO project_images (id, project_id, data, created_at)
                 VALUES ($1, $2, $3, $4) ON CONFLICT (id) DO NOTHING",
            )
            .bind(&image)
            .bind(&id)
            .bind(data)
            .bind(now())
            .execute(&mut *tx)
            .await?;
        }
        if find(&mut tx, &id, &image).await?.is_none() {
            return Err(Error::bad("The picture is gone, choose it again"));
        }
    }
    save(&mut tx, &id, look.as_ref()).await?;
    tx.commit().await?;
    app.notify_project(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn find(conn: &mut Conn, project_id: &str, image: &str) -> Result<Option<String>> {
    let sql = "SELECT data FROM project_images WHERE id = $1 AND project_id = $2";
    Ok(sqlx::query_scalar(sql)
        .bind(image)
        .bind(project_id)
        .fetch_optional(conn)
        .await?)
}

/// The picture itself. Clients keep it along with their other data, so that it
/// is gone after signing out. That is why browsers are told not to.
pub async fn image(
    State(app): State<App>,
    user: User,
    Path((id, image)): Path<(String, String)>,
) -> Result<impl IntoResponse> {
    let mut tx = app.db.begin().await?;
    require_member(&mut tx, &user.id, &id).await?;
    let data = find(&mut tx, &id, &image).await?;
    let bytes = BASE64_STANDARD.decode(data.ok_or_else(Error::not_found)?)?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg")], bytes))
}

fn check_image(data: &str) -> Result<()> {
    let bytes = BASE64_STANDARD.decode(data);
    let bytes = bytes.map_err(|_| Error::bad("This picture can't be used"))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(Error::bad("This picture is too large"));
    }
    match jpeg_size(&bytes) {
        Some((width, height)) if width.max(height) > MAX_IMAGE_SIDE => {
            Err(Error::bad("This picture is too large"))
        }
        Some((1.., 1..)) => Ok(()),
        _ => Err(Error::bad("This picture can't be used")),
    }
}

/// The width and height of a JPEG. There is none for anything else, nor for
/// one with details that a camera adds, such as where it was taken.
fn jpeg_size(bytes: &[u8]) -> Option<(u16, u16)> {
    let mut rest = bytes.strip_prefix(&[0xff, 0xd8])?;
    let mut size = None;
    loop {
        let [0xff, marker, high, low, ..] = *rest else {
            return None;
        };
        let length = u16::from_be_bytes([high, low]) as usize;
        let segment = rest.get(4..2 + length)?;
        match marker {
            // Exif and XMP.
            0xe1 => return None,
            // The picture itself starts here.
            0xda => return size.filter(|_| bytes.ends_with(&[0xff, 0xd9])),
            0xc0..=0xc2 => {
                let [_, h1, h2, w1, w2, ..] = *segment else {
                    return None;
                };
                size = Some((u16::from_be_bytes([w1, w2]), u16::from_be_bytes([h1, h2])));
            }
            _ => {}
        }
        rest = &rest[2 + length..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(extra: &[u8], width: u16) -> Vec<u8> {
        let [w1, w2] = width.to_be_bytes();
        let mut bytes = vec![0xff, 0xd8];
        bytes.extend(extra);
        bytes.extend([0xff, 0xc0, 0, 8, 8, 0, 100, w1, w2, 1]);
        bytes.extend([0xff, 0xda, 0, 2, 1, 2, 3, 0xff, 0xd9]);
        bytes
    }

    #[test]
    fn reads_the_size_of_a_jpeg() {
        assert_eq!(jpeg_size(&jpeg(&[], 640)), Some((640, 100)));
        let jfif = [0xff, 0xe0, 0, 4, 1, 1];
        assert_eq!(jpeg_size(&jpeg(&jfif, 640)), Some((640, 100)));
        let exif = [0xff, 0xe1, 0, 4, 1, 1];
        assert_eq!(jpeg_size(&jpeg(&exif, 640)), None);
        let whole = jpeg(&jfif, 640);
        for end in 0..whole.len() {
            assert_eq!(jpeg_size(&whole[..end]), None, "{end}");
        }
        assert_eq!(
            jpeg_size(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            None
        );
        // A length that is too short to be true.
        assert_eq!(jpeg_size(&[0xff, 0xd8, 0xff, 0xe0, 0, 0, 0, 0]), None);
    }
}
