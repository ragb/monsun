//! Covers from the server, and the icons on buttons.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use image::imageops::FilterType;
use wxdragon::prelude::*;

use super::App;
use crate::api::image_url;
use crate::platform;

/// How many covers stay in memory.
const KEPT: usize = 600;
/// The largest answer taken for a picture, in bytes.
const LARGEST: usize = 20_000_000;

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

/// Pixels, a byte each of red, green, blue and alpha.
struct Pixels {
    data: Vec<u8>,
    side: u32,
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

async fn fetch(url: url::Url, side: u32) -> anyhow::Result<Pixels> {
    // Not all at once: the server may have to make each of them.
    static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(6);
    let _turn = TURNS.acquire().await?;
    let answer = http().get(url).send().await?.error_for_status()?;
    let data = answer.bytes().await?;
    anyhow::ensure!(data.len() <= LARGEST, "the picture is too large");
    tokio::task::spawn_blocking(move || {
        let picture = image::load_from_memory(&data)?;
        let picture = picture.resize_to_fill(side, side, FilterType::CatmullRom);
        let mut data = picture.to_rgba8().into_raw();
        round(&mut data, side);
        Ok(Pixels { data, side })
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
        let (Some(id), Some(url)) = (id, url) else {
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
        self.work(fetch(url, side), move |app, pixels| {
            let cover = pixels
                .inspect_err(|e| tracing::debug!("no cover: {e:#}"))
                .ok()
                .and_then(|p| Bitmap::from_rgba(&p.data, p.side, p.side));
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
