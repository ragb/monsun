//! Covers from the server, and the icons on buttons.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use image::imageops::FilterType;
use wxdragon::prelude::*;

use super::App;
use crate::api::image_url;
use crate::config::pictures_dir;
use crate::platform;

/// How many covers stay in memory.
const KEPT: usize = 600;
/// The largest answer taken for a picture, in bytes.
const LARGEST: usize = 20_000_000;

/// How long they stay on disk, and how much room they take there at most, in bytes.
const KEPT_FOR: Duration = Duration::from_secs(60 * 24 * 60 * 60);
const ROOM: u64 = 200_000_000;

static SHOWN: AtomicBool = AtomicBool::new(true);

/// Whether the user wants covers and photos. Settled when the app starts.
pub fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

/// Before the first window: whether pictures are shown. Clears out the old ones meanwhile.
pub fn start(wanted: bool) {
    SHOWN.store(wanted, Ordering::Relaxed);
    std::thread::spawn(move || {
        let room = if wanted { ROOM } else { 0 };
        tidy(&pictures_dir(), SystemTime::now(), KEPT_FOR, room);
    });
}

/// Deletes the files in `dir` older than `kept_for`, and then the oldest until the rest take
/// no more than `room`.
fn tidy(dir: &Path, now: SystemTime, kept_for: Duration, mut room: u64) {
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = files
        .flatten()
        .filter_map(|file| {
            let about = file.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((about.modified().ok()?, about.len(), file.path()))
        })
        .collect();
    files.sort_by_key(|(at, ..)| std::cmp::Reverse(*at));
    for (at, size, file) in files {
        let old = now.duration_since(at).is_ok_and(|age| age > kept_for);
        if !old && size <= room {
            room -= size;
            continue;
        }
        // Once one doesn't fit, neither do those before it.
        room = 0;
        let _ = std::fs::remove_file(file);
    }
}

/// Where the picture at `url` is kept: by the server's name for it, which stands for what's in
/// it, and its size. `None` for a name that wouldn't do for a file.
fn file_for(url: &url::Url) -> Option<PathBuf> {
    let id = url.path_segments()?.next_back()?;
    let plain = !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric());
    let size = url.query_pairs().find(|(key, _)| key == "size")?.1;
    let size: u32 = size.parse().ok()?;
    plain.then(|| pictures_dir().join(format!("{id}-{size}")))
}

/// A picture's name on the server, and how wide it's shown.
type Key = (String, u32);
type Waiting = Vec<Box<dyn FnOnce(&Bitmap)>>;

/// The covers that were shown, and what waits for those on their way.
#[derive(Default)]
pub struct Covers {
    /// `None` for one that can't be had.
    known: HashMap<Key, Option<Bitmap>>,
    waiting: HashMap<Key, Waiting>,
}

/// A square picture on its way to the screen.
enum Picture {
    /// Pixels, a byte each of red, green, blue and alpha.
    Pixels(Vec<u8>),
    /// An SVG file, which only the UI thread can draw. The server has those for genres.
    Drawing(Vec<u8>),
}

impl Picture {
    fn draw(self, side: u32) -> Option<Bitmap> {
        let data = match self {
            Self::Pixels(data) => data,
            Self::Drawing(file) => {
                let size = Size::new(side as i32, side as i32);
                let drawn = BitmapBundle::from_svg_data(&file, size)?.get_bitmap(size)?;
                let mut data = drawn.get_rgba_data()?;
                if data.len() != (side * side * 4) as usize {
                    return None;
                }
                round(&mut data, side);
                data
            }
        };
        Bitmap::from_rgba(&data, side, side)
    }
}

/// Whether `file` is an SVG: XML rather than one of the formats with pixels.
pub fn is_drawing(file: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&file[..file.len().min(1000)]);
    let start = start.trim_start_matches('\u{feff}').trim_start();
    start.starts_with('<') && start.contains("<svg")
}

fn http() -> &'static reqwest::Client {
    static HTTP: OnceLock<reqwest::Client> = OnceLock::new();
    HTTP.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(4)
            .build()
            .unwrap_or_default()
    })
}

/// The picture at `url` as the server gives it: from the disk if it's there.
pub async fn load(url: url::Url) -> anyhow::Result<Vec<u8>> {
    let file = file_for(&url);
    if let Some(file) = file.clone() {
        let kept = tokio::task::spawn_blocking(move || std::fs::read(file)).await?;
        if let Ok(kept) = kept {
            return Ok(kept);
        }
    }
    // Not all at once: the server may have to make each of them.
    static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(6);
    let _turn = TURNS.acquire().await?;
    let answer = http().get(url).send().await?.error_for_status()?;
    let data = answer.bytes().await?;
    anyhow::ensure!(data.len() <= LARGEST, "the picture is too large");
    let data = data.to_vec();
    if let Some(file) = file {
        let copy = data.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(e) = keep(&file, &copy) {
                tracing::debug!("cannot keep a picture: {e}");
            }
        });
    }
    Ok(data)
}

/// Written beside and moved over, so that no one reads half a file.
fn keep(file: &Path, data: &[u8]) -> std::io::Result<()> {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    std::fs::create_dir_all(pictures_dir())?;
    let number = COUNT.fetch_add(1, Ordering::Relaxed);
    let staged = file.with_extension(format!("{number}.tmp"));
    std::fs::write(&staged, data)?;
    std::fs::rename(&staged, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&staged);
    })
}

async fn fetch(url: url::Url, side: u32) -> anyhow::Result<Picture> {
    let file = file_for(&url);
    let data = load(url).await?;
    if is_drawing(&data) {
        return Ok(Picture::Drawing(data));
    }
    tokio::task::spawn_blocking(move || {
        let picture = image::load_from_memory(&data).inspect_err(|_| {
            // Damaged, so that it's asked for again.
            if let Some(file) = file {
                let _ = std::fs::remove_file(file);
            }
        })?;
        let picture = picture.resize_to_fill(side, side, FilterType::CatmullRom);
        let mut data = picture.to_rgba8().into_raw();
        round(&mut data, side);
        Ok(Picture::Pixels(data))
    })
    .await?
}

/// Rounds the corners of a square picture.
fn round(data: &mut [u8], side: u32) {
    let radius = side as f32 / 20.0;
    for (i, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let from_edge = |at: usize| {
            let at = at as f32 + 0.5;
            (radius - at).max(at - (side as f32 - radius)).max(0.0)
        };
        let (x, y) = (i % side as usize, i / side as usize);
        let inside = radius - from_edge(x).hypot(from_edge(y)) + 0.5;
        pixel[3] = (f32::from(pixel[3]) * inside.clamp(0.0, 1.0)) as u8;
    }
}

/// What's shown until the cover comes, or without one: a note on a plain square.
pub fn blank(side: u32) -> Bitmap {
    let c = SystemSettings::get_colour(SystemColour::BtnShadow);
    let mut data = [c.r, c.g, c.b, 60].repeat((side * side) as usize);
    round(&mut data, side);
    if let Some(note) = glyph(Icon::Music, side as i32, 0.4) {
        for (pixel, note) in data.as_chunks_mut::<4>().0.iter_mut().zip(note) {
            pixel[3] = pixel[3].max(note);
        }
    }
    Bitmap::from_rgba(&data, side, side).unwrap_or_else(Bitmap::null_bitmap)
}

/// Icons, as Windows' own icon fonts number them.
#[derive(Clone, Copy)]
pub enum Icon {
    Back = 0xE72B,
    Refresh = 0xE72C,
    Sort = 0xE8CB,
    Filter = 0xE71C,
    Queue = 0xE90B,
    Players = 0xE7F5,
    Previous = 0xE892,
    Play = 0xE768,
    Pause = 0xE769,
    Next = 0xE893,
    Shuffle = 0xE8B1,
    Repeat = 0xE8EE,
    More = 0xE712,
    Music = 0xE8D6,
}

impl Icon {
    /// The SF Symbol for it, as macOS draws it.
    const fn symbol(self) -> &'static str {
        match self {
            Self::Back => "chevron.backward",
            Self::Refresh => "arrow.clockwise",
            Self::Sort => "arrow.up.arrow.down",
            Self::Filter => "line.3.horizontal.decrease",
            Self::Queue => "list.bullet",
            Self::Players => "hifispeaker.2",
            Self::Previous => "backward.fill",
            Self::Play => "play.fill",
            Self::Pause => "pause.fill",
            Self::Next => "forward.fill",
            Self::Shuffle => "shuffle",
            Self::Repeat => "repeat",
            Self::More => "ellipsis",
            Self::Music => "music.note",
        }
    }
}

/// The size icons are measured at.
const POINTS: i32 = 12;

/// How much each pixel of a square of `side` is covered by `icon`, which takes `part` of it:
/// from the system's own icons on macOS, from Windows' icon fonts there. `None` where the
/// system has neither.
fn glyph(icon: Icon, side: i32, part: f64) -> Option<Vec<u8>> {
    if let Some(symbol) = platform::symbol(icon.symbol(), side, part) {
        return Some(symbol);
    }
    let mut font = ["Segoe Fluent Icons", "Segoe MDL2 Assets"]
        .into_iter()
        .find_map(|name| {
            let font = Font::builder()
                .with_point_size(POINTS)
                .with_face_name(name)
                .build()?;
            (font.get_face_name() == name).then_some(font)
        })?;
    let mut canvas = Bitmap::new(side, side)?;
    let mut dc = MemoryDC::new();
    dc.select_object(&mut canvas);
    let (black, white) = (Colour::rgb(0, 0, 0), Colour::rgb(255, 255, 255));
    dc.set_background(black);
    dc.clear();
    dc.set_font(&font);
    dc.set_text_foreground(white);
    let text = char::from_u32(icon as u32)?.to_string();
    // Fonts go by points here, and how many pixels that is depends on the screen.
    let tall = f64::from(dc.get_text_extent(&text).1.max(1));
    font.set_point_size((f64::from(POINTS * side) * part / tall) as i32);
    dc.set_font(&font);
    let (width, height) = dc.get_text_extent(&text);
    dc.draw_text(&text, (side - width) / 2, (side - height) / 2);
    drop(dc);
    let data = canvas.get_rgba_data()?;
    Some(data.as_chunks::<4>().0.iter().map(|p| p[1]).collect())
}

/// `icon` in the colour of the text on buttons.
pub fn icon(window: &impl WxWidget, icon: Icon) -> Option<Bitmap> {
    let side = window.from_dip_int(20);
    let c = SystemSettings::get_colour(SystemColour::BtnText);
    let data: Vec<_> = glyph(icon, side, 0.8)?
        .into_iter()
        .flat_map(|covered| [c.r, c.g, c.b, covered])
        .collect();
    Bitmap::from_rgba(&data, side as u32, side as u32)
}

impl App {
    /// Runs `show` with the picture `id` at `side` pixels: now if it's there, or once it comes.
    pub fn cover(
        self: &Rc<Self>,
        id: Option<&str>,
        side: u32,
        show: impl FnOnce(&Bitmap) + 'static,
    ) {
        let url = self.account.borrow().as_ref().map(|a| a.url.clone());
        let (Some(id), Some(url), true) = (id, url, shown()) else {
            return;
        };
        let key = (id.to_owned(), side);
        let mut covers = self.covers.borrow_mut();
        if let Some(known) = covers.known.get(&key).cloned() {
            drop(covers);
            if let Some(cover) = known {
                show(&cover);
            }
            return;
        }
        let waiting = covers.waiting.entry(key.clone()).or_default();
        waiting.push(Box::new(show));
        if waiting.len() > 1 {
            return;
        }
        drop(covers);
        let url = image_url(&url, id, side);
        self.work(fetch(url, side), move |app, picture| {
            let cover = picture
                .inspect_err(|e| tracing::debug!("no cover: {e:#}"))
                .ok()
                .and_then(|picture| picture.draw(side));
            let waiting = {
                let mut covers = app.covers.borrow_mut();
                if covers.known.len() >= KEPT {
                    covers.known.clear();
                }
                covers.known.insert(key.clone(), cover.clone());
                covers.waiting.remove(&key).unwrap_or_default()
            };
            if let Some(cover) = cover {
                for show in waiting {
                    show(&cover);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_pictures_go_and_then_the_oldest() {
        let dir = std::env::temp_dir().join(format!("monsun-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = SystemTime::now();
        for (name, age) in [("new", 1), ("newer", 0), ("older", 2), ("ancient", 100)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            file.set_len(10).unwrap();
            file.set_modified(now - Duration::from_secs(age * 60))
                .unwrap();
        }
        let left = || {
            let mut names: Vec<_> = (std::fs::read_dir(&dir).unwrap())
                .map(|f| f.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        let hour = Duration::from_secs(60 * 60);
        tidy(&dir, now, hour, 1000);
        assert_eq!(left(), ["new", "newer", "older"]);
        tidy(&dir, now, hour, 25);
        assert_eq!(left(), ["new", "newer"]);
        tidy(&dir, now, hour, 0);
        assert!(left().is_empty());
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn drawings_are_told_from_pictures() {
        assert!(is_drawing(b"<svg xmlns=\"x\"/>"));
        assert!(is_drawing(b"\xef\xbb\xbf<?xml version=\"1.0\"?>\n<svg/>"));
        assert!(!is_drawing(b"\xff\xd8\xff\xe0JFIF<svg"));
        assert!(!is_drawing(b"<html></html>"));
        assert!(!is_drawing(b""));
    }

    #[test]
    fn only_plain_names_become_files() {
        let base = url::Url::parse("http://server:8095").unwrap();
        let file = file_for(&image_url(&base, "0a1b", 100)).unwrap();
        assert_eq!(file.file_name().unwrap(), "0a1b-160");
        assert_eq!(file_for(&image_url(&base, "..", 100)), None);
        assert_eq!(file_for(&image_url(&base, "a%5Cb", 100)), None);
    }
}
