//! What chat apps and such show for a link: a title, a few words and a picture.
//!
//! Links for guests, walls and invites have the name of what they are for in it, which
//! anyone with the link gets to see anyway.

use std::{
    fs::Metadata,
    io::Cursor,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::{Once, OnceLock},
    time::Duration,
};

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use axum::{
    extract::{Path as UrlPath, State},
    http::header,
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use tokio::{sync::Mutex, task::spawn_blocking};
use unicode_normalization::UnicodeNormalization;

use crate::{
    App,
    auth::hex,
    error::{Error, Result},
    guests, invites, walls,
};

/// Of a name in the title. Apps make it shorter still if they have to.
const MAX_TITLE: usize = 100;

struct Preview {
    /// In `web/public/preview`, for when there is no name to draw.
    picture: &'static str,
    title: String,
    text: &'static str,
    /// What is in the picture, above the name.
    intro: &'static str,
    name: Option<String>,
}

/// What a link to `path` is for. Without a name if it doesn't work, or needs a password.
async fn find(app: &App, path: &str) -> Preview {
    let server = app.options().name.clone();
    let mut parts = path.split('/');
    let (kind, token) = (parts.next(), parts.next().unwrap_or_default());
    match kind {
        Some("shared") => {
            let name = guests::name(app, token).await.ok();
            Preview {
                picture: "shared",
                title: name.clone().unwrap_or("A shared list".into()),
                text: "Someone shares tasks with you. You don’t need an account.",
                intro: "Shared list",
                name,
            }
        }
        Some("wall") => {
            let name = walls::name(app, token).await.ok();
            Preview {
                picture: "wall",
                title: name.clone().unwrap_or("Wall display".into()),
                text: "Tasks for everyone in the room, on a screen on the wall.",
                intro: "Wall display",
                name,
            }
        }
        Some("invite") => {
            let found = invites::names(app, token).await.ok();
            let (inviter, project) = found.unzip();
            let place = project.flatten().unwrap_or(server);
            Preview {
                picture: "invite",
                title: match &inviter {
                    Some(inviter) => format!("{} invited you to {place}", shorten(inviter, 40)),
                    None => format!("You’re invited to {place}"),
                },
                text: "Open the link to join.",
                intro: "You’re invited to",
                name: inviter.map(|_| place),
            }
        }
        _ => Preview {
            picture: "wobbo",
            title: server,
            text: "Decide what to do today, and let Wobbo remember the rest.",
            intro: "",
            name: None,
        },
    }
}

fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let start: String = text.chars().take(most - 1).collect();
    format!("{}…", start.trim_end())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Add what to show for a link to a page.
pub async fn describe(app: &App, path: &str, page: &str) -> String {
    let preview = find(app, path).await;
    let url = &app.config.public_url;
    let drawn = preview
        .name
        .as_deref()
        .is_some_and(|name| letters(name).is_some());
    // The path is one that was found, so there is nothing else in it.
    let image = match drawn {
        true => {
            let token = path.split('/').nth(1).unwrap_or_default();
            format!("{url}/preview/{}/{token}", preview.picture)
        }
        false => format!("{url}/preview/{}.png", preview.picture),
    };
    let title = shorten(&preview.title, MAX_TITLE);
    let tags = [
        ("property", "og:site_name", &*app.options().name),
        ("property", "og:type", "website"),
        ("property", "og:title", &title),
        ("property", "og:description", preview.text),
        ("property", "og:image", &image),
        ("property", "og:image:type", "image/png"),
        ("property", "og:image:width", "1200"),
        ("property", "og:image:height", "630"),
        ("name", "twitter:card", "summary_large_image"),
        ("name", "description", preview.text),
    ]
    .map(|(kind, name, value)| {
        format!("<meta {kind}=\"{name}\" content=\"{}\" />\n", escape(value))
    })
    .concat();
    page.replacen("</head>", &format!("{tags}</head>"), 1)
}

// Keeping them. Chat apps ask for the same one again and again, and reading a file takes
// much less time than drawing it.

const KEEP: Duration = Duration::from_secs(60 * 60);
/// At some 100 kB each.
const MAX_KEPT: usize = 500;
/// Draws one at a time.
static DRAWING: Mutex<()> = Mutex::const_new(());

fn hash(parts: &[&str]) -> String {
    hex(&Sha256::digest(parts.join("\n")))[..32].to_owned()
}

/// The start of the name of the file for a link. Its secret can't be found back from that.
fn file_of(link: &str) -> String {
    format!("{}-", hash(&[link]))
}

fn folder(app: &App) -> Option<PathBuf> {
    Some(app.config.cache_dir.as_ref()?.join("previews"))
}

/// The pictures in a folder with their age, and nothing else that is there.
fn kept(folder: &Path) -> Vec<(PathBuf, Duration)> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let pictures = files.filter_map(|file| {
        let name = file.file_name().into_string().ok()?;
        let hashes = name.strip_suffix(".png")?.split_once('-')?;
        let is_ours = [hashes.0, hashes.1]
            .iter()
            .all(|hash| hash.len() == 32 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
        is_ours.then(|| Some((file.path(), age(&file.metadata().ok()?))))?
    });
    pictures.collect()
}

/// Old when the clock went back, so that it's never kept for too long.
fn age(file: &Metadata) -> Duration {
    let changed = file.modified().ok();
    let age = changed.and_then(|at| at.elapsed().ok());
    age.unwrap_or(Duration::MAX)
}

/// Delete what is too old, and the oldest when there are too many.
fn clear(folder: &Path) -> u64 {
    let mut count = 0;
    let mut left = kept(folder);
    left.sort_by_key(|(_, age)| *age);
    for (i, (path, age)) in left.iter().enumerate() {
        if (*age >= KEEP || i >= MAX_KEPT - 1) && std::fs::remove_file(path).is_ok() {
            count += 1;
        }
    }
    count
}

/// Delete those of a link.
fn forget(folder: &Path, link: &str) {
    let start = file_of(link);
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if file.file_name().to_string_lossy().starts_with(&start) {
            _ = std::fs::remove_file(file.path());
        }
    }
}

/// Delete what is too old, also when nobody asks for any again. Returns how many.
pub async fn tidy(app: &App) -> u64 {
    let Some(folder) = folder(app) else { return 0 };
    let done = spawn_blocking(move || clear(&folder)).await;
    done.unwrap_or(0)
}

fn read(path: &Path) -> Option<Vec<u8>> {
    let is_new = age(&std::fs::metadata(path).ok()?) < KEEP;
    is_new.then(|| std::fs::read(path).ok())?
}

fn save(folder: &Path, path: &Path, picture: &[u8]) -> std::io::Result<()> {
    if !folder.exists() {
        // They have names of projects in them.
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700).create(folder)?;
    }
    // Nobody reads half a picture.
    let part = folder.join("unfinished");
    std::fs::write(&part, picture)?;
    std::fs::rename(&part, path)
}

/// The picture of a link, with the name of what it's for.
pub async fn show(
    State(app): State<App>,
    UrlPath((kind, token)): UrlPath<(String, String)>,
) -> Result<Response> {
    let link = format!("{kind}/{token}");
    let folder = folder(&app);
    // Always what it's called now, and only while the link works.
    let preview = find(&app, &link).await;
    let Some(name) = preview.name else {
        if let Some(folder) = folder {
            _ = spawn_blocking(move || forget(&folder, &link)).await;
        }
        return Err(Error::not_found());
    };
    let picture = picture_of(folder, kind, link, preview.intro, name).await?;
    let headers = [
        (header::CONTENT_TYPE, "image/png"),
        (header::CACHE_CONTROL, "no-cache"),
    ];
    let mut response = (headers, picture).into_response();
    guests::hide(response.headers_mut());
    Ok(response)
}

/// Draws it if it isn't kept. With another name it's another file.
async fn picture_of(
    folder: Option<PathBuf>,
    kind: String,
    link: String,
    intro: &'static str,
    name: String,
) -> Result<Vec<u8>> {
    let place = folder.map(|folder| {
        let drawn = hash(&[env!("CARGO_PKG_VERSION"), intro, &name]);
        let path = folder.join(format!("{}{drawn}.png", file_of(&link)));
        (folder, path)
    });
    let find = |place: Option<(PathBuf, PathBuf)>| async {
        let (_, path) = place?;
        spawn_blocking(move || read(&path)).await.ok()?
    };
    if let Some(picture) = find(place.clone()).await {
        return Ok(picture);
    }
    let _one = DRAWING.lock().await;
    // Someone else could ask for it at the same time.
    if let Some(picture) = find(place.clone()).await {
        return Ok(picture);
    }
    let work = spawn_blocking(move || {
        let picture = draw(&kind, intro, &name)?;
        if let Some((folder, path)) = place {
            forget(&folder, &link);
            clear(&folder);
            // It works without, and is just slower.
            if let Err(error) = save(&folder, &path, &picture) {
                static TOLD: Once = Once::new();
                TOLD.call_once(|| {
                    tracing::warn!("can't keep pictures in {}: {error}", folder.display());
                });
            }
        }
        Some(picture)
    });
    (work.await)
        .map_err(anyhow::Error::from)?
        .ok_or_else(Error::not_found)
}

// Drawing. The pictures without a name are made by `design/preview/make.mjs`.

const WIDTH: usize = 1200;
const HEIGHT: usize = 630;
const INK: [u8; 3] = [0x3a, 0x14, 0x20];
/// Where the text goes.
const LEFT: f32 = 620.0;
const ROOM: f32 = 520.0;
const MIDDLE: f32 = HEIGHT as f32 / 2.0;
const INTRO_SIZE: f32 = 42.0;
/// From one line to the next, for its size.
const LINE: f32 = 1.08;
/// The largest size that fits in this many lines.
const SIZES: [(f32, usize); 4] = [(96.0, 2), (80.0, 2), (66.0, 3), (54.0, 4)];

fn font() -> &'static FontRef<'static> {
    static FONT: OnceLock<FontRef> = OnceLock::new();
    FONT.get_or_init(|| {
        FontRef::try_from_slice(include_bytes!("preview/young-serif.ttf")).expect("a font")
    })
}

/// How far each letter is from the start, and the width of them all.
fn place(text: &str, size: f32) -> (Vec<(char, f32)>, f32) {
    let font = font().as_scaled(size_of(size));
    let (mut x, mut last) = (0.0, None);
    let mut letters = Vec::new();
    for letter in text.chars() {
        let id = font.glyph_id(letter);
        x += last.map_or(0.0, |last| font.kern(last, id));
        letters.push((letter, x));
        x += font.h_advance(id);
        last = Some(id);
    }
    (letters, x)
}

/// As elsewhere, where a size is that of the em square.
fn size_of(size: f32) -> PxScale {
    font().pt_to_px_scale(size * 0.75).expect("a size")
}

fn fits(text: &str, size: f32) -> bool {
    place(text, size).1 <= ROOM
}

/// Cut off what doesn't fit on a line.
fn cut(text: &str, size: f32) -> String {
    let mut text = text.to_owned();
    while !fits(&format!("{}…", text.trim_end()), size) && text.pop().is_some() {}
    format!("{}…", text.trim_end())
}

/// What to draw of a name. Nothing if the font doesn't have its letters.
fn letters(name: &str) -> Option<String> {
    let has = |letter: char| font().glyph_id(letter).0 != 0;
    // Emoji and such are left out, but not parts of words.
    let name: String = (name.nfc())
        .map(|letter| if letter.is_whitespace() { ' ' } else { letter })
        .filter(|&letter| letter.is_alphanumeric() || has(letter))
        .take(200)
        .collect();
    if !name.chars().all(has) || !name.chars().any(char::is_alphanumeric) {
        return None;
    }
    Some(name)
}

/// Divide a name over lines, as large as possible.
fn lay_out(name: &str) -> Option<(f32, Vec<String>)> {
    let name = letters(name)?;
    let words: Vec<&str> = name.split_whitespace().collect();
    for (size, most) in SIZES {
        let lines = wrap(&words, size);
        if lines.len() <= most && lines.iter().all(|line| fits(line, size)) {
            return Some((size, lines));
        }
    }
    let (size, most) = SIZES[SIZES.len() - 1];
    let mut lines = wrap(&words, size);
    let more = lines.len() > most;
    lines.truncate(most);
    let last = lines.len() - 1;
    for (i, line) in lines.iter_mut().enumerate() {
        if !fits(line, size) || (more && i == last) {
            *line = cut(line, size);
        }
    }
    Some((size, lines))
}

fn wrap(words: &[&str], size: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in words {
        match lines.last_mut() {
            Some(line) if fits(&format!("{line} {word}"), size) => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push((*word).to_owned()),
        }
    }
    lines
}

fn write(pixels: &mut [u8], text: &str, size: f32, baseline: f32) {
    let scale = size_of(size);
    for (letter, x) in place(text, size).0 {
        let glyph = font()
            .glyph_id(letter)
            .with_scale_and_position(scale, point(LEFT + x, baseline));
        let Some(outline) = font().outline_glyph(glyph) else {
            continue;
        };
        let bounds = outline.px_bounds();
        outline.draw(|x, y, cover| {
            let (x, y) = (
                bounds.min.x as i64 + x as i64,
                bounds.min.y as i64 + y as i64,
            );
            if !(0..WIDTH as i64).contains(&x) || !(0..HEIGHT as i64).contains(&y) {
                return;
            }
            let at = (y as usize * WIDTH + x as usize) * 3;
            for (pixel, ink) in pixels[at..at + 3].iter_mut().zip(INK) {
                let (from, to) = (f32::from(*pixel), f32::from(ink));
                *pixel = (from + (to - from) * cover.clamp(0.0, 1.0)).round() as u8;
            }
        });
    }
}

fn pixels_of(file: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let mut reader = png::Decoder::new(Cursor::new(file)).read_info().ok()?;
    let mut pixels = vec![0; width * height * 3];
    reader.next_frame(&mut pixels).ok()?;
    Some(pixels)
}

/// A picture without text.
fn background(kind: &str) -> Option<Vec<u8>> {
    let file: &[u8] = match kind {
        "shared" => include_bytes!("preview/shared.png"),
        "wall" => include_bytes!("preview/wall.png"),
        "invite" => include_bytes!("preview/invite.png"),
        _ => return None,
    };
    pixels_of(file, WIDTH, HEIGHT)
}

const LOGO: (usize, usize) = (260, 56);

/// Goes below the text.
fn add_logo(pixels: &mut [u8], top: usize) -> Option<()> {
    let logo = pixels_of(include_bytes!("preview/logo.png"), LOGO.0, LOGO.1)?;
    for (y, row) in logo.chunks(LOGO.0 * 3).enumerate() {
        let at = ((top + y) * WIDTH + LEFT as usize) * 3;
        pixels[at..at + row.len()].copy_from_slice(row);
    }
    Some(())
}

/// Where the text of a picture goes: the baselines of the intro and the first line of the
/// name, and the top of the logo. Together they are in the middle.
fn rows(size: f32, lines: usize) -> (f32, f32, f32) {
    let intro = INTRO_SIZE * 0.7;
    let first = intro + 26.0 + size * 0.74;
    let logo = first + size * LINE * (lines - 1) as f32 + size * 0.2 + 32.0;
    let top = MIDDLE - (logo + LOGO.1 as f32) / 2.0;
    (top + intro, top + first, top + logo)
}

fn draw(kind: &str, intro: &str, name: &str) -> Option<Vec<u8>> {
    let mut pixels = background(kind)?;
    let (size, lines) = lay_out(name)?;
    let (intro_at, first, logo) = rows(size, lines.len());
    write(&mut pixels, intro, INTRO_SIZE, intro_at);
    for (i, line) in lines.iter().enumerate() {
        write(&mut pixels, line, size, first + size * LINE * i as f32);
    }
    add_logo(&mut pixels, logo as usize)?;
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, WIDTH as u32, HEIGHT as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_any_length_fit() {
        let long = "An extraordinarily long name ".repeat(12);
        for name in [
            "Home",
            "Groceries for the weekend",
            "Żółta łódź & café Ğ",
            "Donaudampfschifffahrtsgesellschaftskapitänsmützenabzeichen",
            &"W".repeat(500),
            &long,
            "  🏡 Home\n",
        ] {
            let (size, lines) = lay_out(name).unwrap();
            assert!(lines.iter().all(|line| fits(line, size)), "{lines:?}");
            let (intro, _, logo) = rows(size, lines.len());
            assert!(intro > 80.0 && logo < 500.0, "{name}: {intro} {logo}");
            assert!(draw("shared", "Shared list", name).is_some());
        }
        assert_eq!(lay_out("🏡 Home").unwrap().1, ["Home"]);
        assert!(lay_out(&long).unwrap().1.last().unwrap().ends_with('…'));
    }

    /// Makes pictures to look at: `SHOW=/tmp cargo test --lib shows_pictures`.
    #[test]
    fn shows_pictures() {
        let Ok(folder) = std::env::var("SHOW") else {
            return;
        };
        for (i, (kind, intro, name)) in [
            ("shared", "Shared list", "Groceries"),
            ("wall", "Wall display", "Kitchen"),
            ("invite", "You’re invited to", "Home"),
            (
                "wall",
                "Wall display",
                "The hallway on the first floor next to the stairs",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let file = draw(kind, intro, name).unwrap();
            std::fs::write(format!("{folder}/drawn{i}.png"), file).unwrap();
        }
    }

    #[test]
    fn names_that_cannot_be_drawn_are_left_out() {
        for name in ["買い物", "Список", "قائمة", "🏡", ""] {
            assert!(lay_out(name).is_none(), "{name}");
        }
    }

    #[test]
    fn titles_are_safe_and_short() {
        assert_eq!(escape("<a \"&>"), "&lt;a &quot;&amp;&gt;");
        assert_eq!(shorten("Groceries", 5), "Groc…");
        assert_eq!(shorten("Żółta", 5), "Żółta");
    }
}
