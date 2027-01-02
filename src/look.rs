//! The look of a project: a tint, a header and an emoji. It is optional, and
//! the same for everyone in the project, except for those who chose their own.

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
    db::{Conn, client_id, id_taken, new_id, now},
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
#[derive(Debug, Default, Serialize)]
#[serde(transparent)]
pub struct Stored(Option<Look>);

impl Stored {
    pub fn is_plain(&self) -> bool {
        self.0.is_none()
    }

    /// What someone chose for themselves, if anything. Plain is a choice too.
    pub fn chosen(&self) -> Option<Self> {
        let look = self.0.clone()?;
        Some(Self((look != Look::default()).then_some(look)))
    }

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

/// For everyone.
async fn save(conn: &mut Conn, project_id: &str, look: Option<&Look>) -> Result<()> {
    sqlx::query("UPDATE projects SET look = $1 WHERE id = $2")
        .bind(look.map(serde_json::to_string).transpose()?)
        .bind(project_id)
        .execute(&mut *conn)
        .await?;
    // Only keep the picture that is in use.
    sqlx::query(
        "DELETE FROM project_images WHERE project_id = $1 AND id <> $2 AND user_id IS NULL",
    )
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

/// Only for one member. Without a look they see the same as everyone.
async fn save_own(
    conn: &mut Conn,
    project_id: &str,
    user_id: &str,
    look: Option<&Look>,
) -> Result<()> {
    sqlx::query("UPDATE project_members SET own_look = $1 WHERE project_id = $2 AND user_id = $3")
        .bind(look.map(serde_json::to_string).transpose()?)
        .bind(project_id)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM project_images WHERE project_id = $1 AND id <> $2 AND user_id = $3")
        .bind(project_id)
        .bind(look.and_then(|look| look.image.as_deref()).unwrap_or(""))
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Forget the look that someone has for themselves.
pub async fn forget(conn: &mut Conn, project_id: &str, user_id: &str) -> Result<()> {
    save_own(conn, project_id, user_id, None).await
}

/// The pictures that a user sees in projects, by project.
pub async fn images(conn: &mut Conn, user_id: &str) -> Result<HashMap<String, String>> {
    let images: Vec<(String, String)> = sqlx::query_as(
        "SELECT i.project_id, i.data FROM project_images i
         JOIN project_members m ON m.project_id = i.project_id AND m.user_id = $1
         WHERE i.user_id = $1 OR (i.user_id IS NULL AND m.own_look IS NULL)",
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
    if input.data.is_some() {
        user.require_no_demo()?;
    }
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
        if find(&mut tx, &id, &user.id, &image).await?.is_none() {
            return Err(Error::bad("The picture is gone, choose it again"));
        }
        // It may be one that only they had until now.
        sqlx::query("UPDATE project_images SET user_id = NULL WHERE id = $1")
            .bind(&image)
            .execute(&mut *tx)
            .await?;
    }
    save(&mut tx, &id, look.as_ref()).await?;
    // Or they wouldn't see what they just changed.
    forget(&mut tx, &id, &user.id).await?;
    tx.commit().await?;
    app.notify_project(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Change how it looks for this user only.
pub async fn update_own(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<Change>,
) -> Result<StatusCode> {
    let look = input.look.map(Look::clean).transpose()?.flatten();
    let mut look = look.unwrap_or_default();
    if input.data.is_some() {
        user.require_no_demo()?;
    }
    let data = input.data.map(|data| check_image(&data).map(|()| data));
    let data = data.transpose()?;
    let mut tx = app.write().await?;
    let project = require_member(&mut tx, &user.id, &id).await?;
    if project.is_inbox.0 {
        return Err(Error::bad("Only you see your inbox already"));
    }
    if let Some(image) = look.image.take() {
        let mut image = client_id(Some(image))?;
        let found = match data {
            Some(data) => Some((data, None)),
            None => find(&mut tx, &id, &user.id, &image).await?,
        };
        let (data, owner) =
            found.ok_or_else(|| Error::bad("The picture is gone, choose it again"))?;
        if owner.is_none() {
            // That of everyone can be replaced, so this needs one of its own.
            if id_taken(&mut tx, "project_images", &image).await? {
                image = new_id();
            }
            sqlx::query(
                "INSERT INTO project_images (id, project_id, data, created_at, user_id)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(&image)
            .bind(&id)
            .bind(data)
            .bind(now())
            .bind(&user.id)
            .execute(&mut *tx)
            .await?;
        }
        look.image = Some(image);
    }
    save_own(&mut tx, &id, &user.id, Some(&look)).await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

/// Go back to what everyone sees.
pub async fn delete_own(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    require_member(&mut tx, &user.id, &id).await?;
    forget(&mut tx, &id, &user.id).await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

/// A picture that this user can see, and whether it's only for them.
async fn find(
    conn: &mut Conn,
    project_id: &str,
    user_id: &str,
    image: &str,
) -> Result<Option<(String, Option<String>)>> {
    let sql = "SELECT data, user_id FROM project_images
         WHERE id = $1 AND project_id = $2 AND (user_id IS NULL OR user_id = $3)";
    Ok(sqlx::query_as(sql)
        .bind(image)
        .bind(project_id)
        .bind(user_id)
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
    let found = find(&mut tx, &id, &user.id, &image).await?;
    let (data, _) = found.ok_or_else(Error::not_found)?;
    let bytes = BASE64_STANDARD.decode(data)?;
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
