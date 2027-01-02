//! Now Playing and its commands: media keys, headset buttons, Control Center and the lock screen.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::Arc;

use block2::RcBlock;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSImage;
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSData, NSDictionary, NSNumber, NSString};
use objc2_media_player::{
    MPChangePlaybackPositionCommandEvent, MPMediaItemArtwork, MPMediaItemPropertyAlbumTitle,
    MPMediaItemPropertyArtist, MPMediaItemPropertyArtwork, MPMediaItemPropertyPlaybackDuration,
    MPMediaItemPropertyTitle, MPNowPlayingInfoCenter, MPNowPlayingInfoPropertyDefaultPlaybackRate,
    MPNowPlayingInfoPropertyElapsedPlaybackTime, MPNowPlayingInfoPropertyPlaybackRate,
    MPNowPlayingPlaybackState, MPRemoteCommand, MPRemoteCommandCenter, MPRemoteCommandEvent,
    MPRemoteCommandHandlerStatus,
};
use wxdragon::prelude::Frame;

use crate::ui::media::{Button, Media};

/// A cover as the system takes it, or `None` for a file it can't read.
type Artwork = Option<Retained<MPMediaItemArtwork>>;

/// The controls, while they're shown. Dropping it takes them away.
pub struct MediaControls {
    /// Each command, with what undoes its handler.
    commands: Vec<(Retained<MPRemoteCommand>, Retained<AnyObject>)>,
    /// The cover they show: its file, and what the system takes.
    cover: RefCell<Option<(Arc<[u8]>, Artwork)>>,
}

fn artwork(data: &[u8]) -> Artwork {
    let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(data))?;
    let size = image.size();
    // The block has the picture for as long as the system may ask for it.
    let give = RcBlock::new(move |_: CGSize| NonNull::from(&*image));
    // SAFETY: the block gives a valid picture, which it keeps alive.
    Some(unsafe {
        MPMediaItemArtwork::initWithBoundsSize_requestHandler(
            MPMediaItemArtwork::alloc(),
            size,
            &give,
        )
    })
}

impl MediaControls {
    /// Calls `on_button`, on any thread, with what the user asks for.
    pub fn new(
        _frame: &Frame,
        on_button: impl Fn(Button) + Send + Clone + 'static,
    ) -> Option<Self> {
        let mut commands = Vec::new();
        // SAFETY: plain calls to the app's own command center. A command's event is valid during
        // its handler, which gets the kind of event that the command has.
        unsafe {
            let center = MPRemoteCommandCenter::sharedCommandCenter();
            for (command, button) in [
                (center.playCommand(), Button::Play),
                (center.pauseCommand(), Button::Pause),
                (center.togglePlayPauseCommand(), Button::PlayPause),
                (center.stopCommand(), Button::Stop),
                (center.nextTrackCommand(), Button::Next),
                (center.previousTrackCommand(), Button::Previous),
            ] {
                let press = on_button.clone();
                let handler = RcBlock::new(move |_: NonNull<MPRemoteCommandEvent>| {
                    press(button);
                    MPRemoteCommandHandlerStatus::Success
                });
                let target = command.addTargetWithHandler(&handler);
                commands.push((command, target));
            }
            let command = Retained::into_super(center.changePlaybackPositionCommand());
            let handler = RcBlock::new(move |event: NonNull<MPRemoteCommandEvent>| {
                let Some(event) = event
                    .as_ref()
                    .downcast_ref::<MPChangePlaybackPositionCommandEvent>()
                else {
                    return MPRemoteCommandHandlerStatus::CommandFailed;
                };
                on_button(Button::Seek(event.positionTime()));
                MPRemoteCommandHandlerStatus::Success
            });
            let target = command.addTargetWithHandler(&handler);
            commands.push((command, target));
        }
        Some(Self {
            commands,
            cover: RefCell::default(),
        })
    }

    pub fn show(&self, media: &Media) {
        let title = NSString::from_str(&media.title);
        let artist = NSString::from_str(&media.artist);
        let album = NSString::from_str(&media.album);
        let position = NSNumber::new_f64(media.position);
        let speed = NSNumber::new_f64(media.speed);
        let rate = NSNumber::new_f64(if media.playing { media.speed } else { 0.0 });
        let seconds = media.seconds.map(NSNumber::new_f64);
        let mut cover = self.cover.borrow_mut();
        if cover.as_ref().map(|(data, _)| data) != media.cover.as_ref() {
            *cover = (media.cover.clone()).map(|data| (data.clone(), artwork(&data)));
        }
        let cover = cover.as_ref().and_then(|(_, artwork)| artwork.as_ref());
        // SAFETY: the keys are constants of the framework, each with the kind of value it takes.
        unsafe {
            let mut keys: Vec<&NSString> = vec![
                MPMediaItemPropertyTitle,
                MPMediaItemPropertyArtist,
                MPMediaItemPropertyAlbumTitle,
                MPNowPlayingInfoPropertyElapsedPlaybackTime,
                MPNowPlayingInfoPropertyDefaultPlaybackRate,
                MPNowPlayingInfoPropertyPlaybackRate,
            ];
            let mut values: Vec<&AnyObject> =
                vec![&title, &artist, &album, &position, &speed, &rate];
            if let Some(seconds) = &seconds {
                keys.push(MPMediaItemPropertyPlaybackDuration);
                values.push(seconds);
            }
            if let Some(cover) = cover {
                keys.push(MPMediaItemPropertyArtwork);
                values.push(cover);
            }
            let info = NSDictionary::from_slices(&keys, &values);
            let center = MPNowPlayingInfoCenter::defaultCenter();
            center.setNowPlayingInfo(Some(&info));
            center.setPlaybackState(if media.playing {
                MPNowPlayingPlaybackState::Playing
            } else {
                MPNowPlayingPlaybackState::Paused
            });
        }
    }
}

impl Drop for MediaControls {
    fn drop(&mut self) {
        // SAFETY: each target is the one its command gave.
        unsafe {
            for (command, target) in &self.commands {
                command.removeTarget(Some(target));
            }
            let center = MPNowPlayingInfoCenter::defaultCenter();
            center.setNowPlayingInfo(None);
            center.setPlaybackState(MPNowPlayingPlaybackState::Stopped);
        }
    }
}
