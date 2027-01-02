//! The media keys, headset buttons and the system's own media controls, for this computer's player.
//!
//! They stand for the sound of this computer, so they're there only while its player is in use:
//! other apps have the keys the rest of the time.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;
use wx_utils::post_to_ui;

use super::pictures::{self, load};
use super::{App, with_app};
use crate::api::image_url;
use crate::model::PlayState;
use crate::platform::MediaControls;

/// What the user can ask for with them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Button {
    Play,
    Pause,
    /// Windows says which of the two it wants.
    #[cfg_attr(windows, allow(dead_code))]
    PlayPause,
    Stop,
    Next,
    Previous,
    /// To this many seconds in the track.
    Seek(f64),
}

/// What they show.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Whether there's still something to play after a pause.
    pub can_go_on: bool,
    /// How long the track is. Without it there's no position to change either.
    pub seconds: Option<f64>,
    pub position: f64,
    pub speed: f64,
    /// The cover, as the file the server gives.
    pub cover: Cover,
}

/// The file of a cover, if there is one.
pub type Cover = Option<Arc<[u8]>>;

/// How wide the cover is there, in pixels.
const COVER: u32 = 512;

/// How long nothing may play, such as between two tracks, before the controls go.
const GAP: Duration = Duration::from_secs(5);
/// How often the position is told while it moves as expected.
const REPEAT: Duration = Duration::from_secs(5);
/// How far from where it was expected a position is a jump, in seconds.
const JUMP: f64 = 1.5;

/// Whether the player is in use.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Use {
    #[default]
    Unused,
    Playing,
    Paused,
    /// Just stopped, at this time.
    Stopped(Instant),
}

impl Use {
    fn next(self, state: PlayState, can_go_on: bool, now: Instant) -> Self {
        match (state, self) {
            (PlayState::Playing, _) => Self::Playing,
            (PlayState::Paused, _) => Self::Paused,
            // The server stops a player that was paused for a while; play still goes on from there.
            (PlayState::Idle, Self::Paused) if can_go_on => Self::Paused,
            (PlayState::Idle, Self::Playing) => Self::Stopped(now),
            (PlayState::Idle, Self::Stopped(at)) if now.duration_since(at) < GAP => self,
            (PlayState::Idle, _) => Self::Unused,
        }
    }
}

/// Whether the system has to be told about `new`, after `old` was told `ago`.
fn is_news(old: &Media, ago: Duration, new: &Media) -> bool {
    let moved = if old.playing {
        ago.as_secs_f64() * old.speed
    } else {
        0.0
    };
    let same = Media {
        position: old.position,
        ..new.clone()
    } == *old;
    !same || (old.position + moved - new.position).abs() > JUMP || (new.playing && ago >= REPEAT)
}

#[derive(Default)]
pub struct MediaKeys {
    used: Use,
    controls: Option<MediaControls>,
    /// What the controls show, and since when.
    told: Option<(Media, Instant)>,
    /// They can't be had, so aren't asked for again.
    failed: bool,
}

impl MediaKeys {
    /// Shows what the player does: its state and what it plays, or `None` without a player.
    fn update(
        &mut self,
        player: Option<(PlayState, Media)>,
        make: impl FnOnce() -> Option<MediaControls>,
    ) {
        let now = Instant::now();
        self.used = match &player {
            Some((state, media)) => self.used.next(*state, media.can_go_on, now),
            None => Use::Unused,
        };
        let Some((_, mut media)) = player.filter(|_| self.used != Use::Unused && !self.failed)
        else {
            self.controls = None;
            self.told = None;
            return;
        };
        media.playing = self.used == Use::Playing;
        if media.title.is_empty()
            && !media.playing
            && let Some((old, _)) = &self.told
        {
            // Stopped, it may no longer say what it played.
            media = Media {
                playing: false,
                ..old.clone()
            };
        }
        if self.controls.is_none() {
            self.controls = make();
            tracing::debug!("media controls: shown");
            self.failed = self.controls.is_none();
            self.told = None;
        }
        let news = self
            .told
            .as_ref()
            .is_none_or(|(old, at)| is_news(old, now.duration_since(*at), &media));
        if let Some(controls) = &self.controls
            && news
        {
            controls.show(&media);
            self.told = Some((media, now));
        }
    }
}

impl App {
    /// Brings the system's media controls up to date with this computer's player.
    pub fn refresh_media(self: &Rc<Self>) {
        let here = self
            .here()
            .filter(|p| p.available && self.local.borrow().is_some());
        let image = here.as_ref().and_then(|player| {
            let live = self.live.borrow();
            live.queue_of(player)?.image.clone()
        });
        let cover = self.media_cover(image);
        let playing = here.map(|player| {
            let live = self.live.borrow();
            let leader = live.leader(&player);
            let (position, seconds, speed) = live.position(&player);
            let media = Media {
                can_go_on: live
                    .queue_of(&player)
                    .is_none_or(|q| q.current_item_id.is_some()),
                title: leader.title.clone().unwrap_or_default(),
                artist: leader.artist.clone().unwrap_or_default(),
                album: leader.album.clone().unwrap_or_default(),
                playing: leader.state == PlayState::Playing,
                seconds,
                position: seconds.map_or(position, |s| position.min(s)),
                speed,
                cover,
            };
            (leader.state, media)
        });
        self.media.borrow_mut().update(playing, || {
            MediaControls::new(&self.frame, |button| {
                post_to_ui(move || with_app(|app| app.media_button(button)));
            })
        });
    }

    /// The cover the server calls `image`, if it's here. If not, the controls get it once it is.
    fn media_cover(self: &Rc<Self>, image: Option<String>) -> Cover {
        if self.media_cover.borrow().0 == image {
            return self.media_cover.borrow().1.clone();
        }
        self.media_cover.replace((image.clone(), None));
        let url = self.account.borrow().as_ref().map(|a| a.url.clone());
        let (Some(url), Some(id), true) = (url, &image, pictures::shown()) else {
            return None;
        };
        self.work(load(image_url(&url, id, COVER)), move |app, cover| {
            let cover = cover.inspect_err(|e| tracing::debug!("no cover: {e:#}"));
            if let Ok(cover) = cover
                // The system takes no drawings.
                && !pictures::is_drawing(&cover)
                && app.media_cover.borrow().0 == image
            {
                app.media_cover.borrow_mut().1 = Some(cover.into());
                app.refresh_media();
            }
        });
        None
    }

    fn media_button(self: &Rc<Self>, button: Button) {
        tracing::debug!("media controls: {button:?}");
        let Some(player) = self.here().filter(|_| self.is_connected()) else {
            return;
        };
        let mut args = json!({ "player_id": player.id });
        let command = match button {
            Button::Play => "players/cmd/play",
            Button::Pause => "players/cmd/pause",
            Button::PlayPause => "players/cmd/play_pause",
            Button::Stop => "players/cmd/stop",
            Button::Next => "players/cmd/next",
            Button::Previous => "players/cmd/previous",
            Button::Seek(seconds) => {
                args["position"] = json!(seconds.max(0.0) as i64);
                "players/cmd/seek"
            }
        };
        self.send(command, args, tr!("It didn't work"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_controls_stay_after_a_pause_but_not_after_stopping() {
        let start = Instant::now();
        let later = |s| start + Duration::from_secs(s);
        assert_eq!(Use::Unused.next(PlayState::Idle, true, start), Use::Unused);
        let paused = Use::Playing.next(PlayState::Paused, true, start);
        assert_eq!(paused.next(PlayState::Idle, true, later(60)), Use::Paused);
        assert_eq!(
            paused.next(PlayState::Idle, false, later(1)),
            Use::Unused,
            "the queue was cleared"
        );
        let stopped = Use::Playing.next(PlayState::Idle, true, start);
        assert_eq!(stopped.next(PlayState::Idle, true, later(2)), stopped);
        assert_eq!(
            stopped.next(PlayState::Playing, true, later(3)),
            Use::Playing
        );
        assert_eq!(stopped.next(PlayState::Idle, true, later(6)), Use::Unused);
    }

    #[test]
    fn the_system_is_told_only_what_it_cannot_know() {
        let old = Media {
            title: "Song".into(),
            playing: true,
            seconds: Some(200.0),
            position: 10.0,
            speed: 1.0,
            ..Media::default()
        };
        let at = |position| Media {
            position,
            ..old.clone()
        };
        let second = Duration::from_secs(1);
        assert!(!is_news(&old, second, &at(11.0)));
        assert!(is_news(&old, second, &at(90.0)), "a jump");
        assert!(is_news(&old, REPEAT, &at(15.0)), "now and then");
        let paused = Media {
            playing: false,
            ..at(11.0)
        };
        assert!(is_news(&old, second, &paused));
        assert!(!is_news(&paused, REPEAT, &paused.clone()));
    }
}
