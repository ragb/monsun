//! The System Media Transport Controls: media keys, headset buttons, and the media controls in
//! quick settings and on the lock screen.

use std::cell::RefCell;
use std::sync::Arc;

use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton as Key, SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::{
    DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, Result, factory};
use wxdragon::prelude::*;

use crate::ui::media::{Button, Media};

/// The controls, while they're shown. Dropping it takes them away.
pub struct MediaControls {
    controls: SystemMediaTransportControls,
    pressed: i64,
    moved: i64,
    /// The cover they show.
    cover: RefCell<Option<Arc<[u8]>>>,
}

fn time(seconds: f64) -> TimeSpan {
    TimeSpan {
        Duration: (seconds * 10_000_000.0) as i64,
    }
}

fn stream(data: &[u8]) -> Result<RandomAccessStreamReference> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(data)?;
    // In memory, so there's nothing to wait for.
    writer.StoreAsync()?.join()?;
    // Or it would close with the writer.
    writer.DetachStream()?;
    RandomAccessStreamReference::CreateFromStream(&stream)
}

impl MediaControls {
    /// Calls `on_button`, on any thread, with what the user asks for.
    pub fn new(frame: &Frame, on_button: impl Fn(Button) + Send + Clone + 'static) -> Option<Self> {
        Self::make(HWND(frame.get_handle()), on_button)
            .inspect_err(|e| tracing::warn!("no media controls: {e}"))
            .ok()
    }

    fn make(window: HWND, on_button: impl Fn(Button) + Send + Clone + 'static) -> Result<Self> {
        let interop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: the window is the app's own, and outlives the controls.
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(window) }?;
        let press = on_button.clone();
        let pressed = controls.ButtonPressed(&TypedEventHandler::new(
            move |_,
                  event: windows::core::Ref<
                windows::Media::SystemMediaTransportControlsButtonPressedEventArgs,
            >| {
                let button = match event.ok()?.Button()? {
                    Key::Play => Button::Play,
                    Key::Pause => Button::Pause,
                    Key::Stop => Button::Stop,
                    Key::Next => Button::Next,
                    Key::Previous => Button::Previous,
                    _ => return Ok(()),
                };
                press(button);
                Ok(())
            },
        ))?;
        let moved = controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(
            move |_,
                  event: windows::core::Ref<
                windows::Media::PlaybackPositionChangeRequestedEventArgs,
            >| {
                let to = event.ok()?.RequestedPlaybackPosition()?.Duration;
                on_button(Button::Seek(to as f64 / 10_000_000.0));
                Ok(())
            },
        ))?;
        // Undoes what's done so far, should the rest fail.
        let this = Self {
            controls,
            pressed,
            moved,
            cover: RefCell::default(),
        };
        this.controls.SetIsPlayEnabled(true)?;
        this.controls.SetIsPauseEnabled(true)?;
        this.controls.SetIsStopEnabled(true)?;
        this.controls.SetIsNextEnabled(true)?;
        this.controls.SetIsPreviousEnabled(true)?;
        this.controls.SetIsEnabled(true)?;
        Ok(this)
    }

    pub fn show(&self, media: &Media) {
        if let Err(e) = self.try_show(media) {
            tracing::warn!("cannot update the media controls: {e}");
        }
    }

    fn try_show(&self, media: &Media) -> Result<()> {
        let display = self.controls.DisplayUpdater()?;
        display.SetType(MediaPlaybackType::Music)?;
        let music = display.MusicProperties()?;
        music.SetTitle(&HSTRING::from(&media.title))?;
        music.SetArtist(&HSTRING::from(&media.artist))?;
        music.SetAlbumTitle(&HSTRING::from(&media.album))?;
        if *self.cover.borrow() != media.cover {
            let cover = media.cover.as_deref().map(stream).transpose()?;
            display.SetThumbnail(cover.as_ref())?;
            self.cover.replace(media.cover.clone());
        }
        display.Update()?;

        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        if let Some(seconds) = media.seconds {
            timeline.SetEndTime(time(seconds))?;
            timeline.SetMaxSeekTime(time(seconds))?;
            timeline.SetPosition(time(media.position))?;
        }
        self.controls.UpdateTimelineProperties(&timeline)?;
        self.controls.SetPlaybackRate(media.speed)?;
        self.controls.SetPlaybackStatus(if media.playing {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        })
    }
}

impl Drop for MediaControls {
    fn drop(&mut self) {
        // The window's controls are the same object next time, so its handlers have to go.
        let _ = self.controls.RemoveButtonPressed(self.pressed);
        let _ = self
            .controls
            .RemovePlaybackPositionChangeRequested(self.moved);
        let _ = self.controls.SetPlaybackStatus(MediaPlaybackStatus::Closed);
        if let Ok(display) = self.controls.DisplayUpdater() {
            let _ = display.ClearAll().and_then(|()| display.Update());
        }
        let _ = self.controls.SetIsEnabled(false);
    }
}
