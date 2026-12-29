//! This computer as a player: a Sendspin client inside the app.
//!
//! It connects through Music Assistant's own web address with the user's
//! sign-in, so it needs no other port and nothing listens on this computer.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use cpal::traits::{DeviceTrait, HostTrait};
use futures_util::{SinkExt, StreamExt};
use sendspin::audio::decode::{Decoder, StreamDecoder};
use sendspin::audio::{
    AppliedControls, AudioBuffer, AudioFormat, CommitRejected, InstallRejected, OutputError,
    PlaybackControl, PlayerEvent, PlayerOutput, PlayerSession, SyncedPlayer, SyncedPlayerConfig,
};
use sendspin::protocol::messages::{
    AudioFormatSpec, GoodbyeReason, PlayerState, PlayerStateCommand, PlayerV1Support,
};
use sendspin::sync::ClockSync;
use sendspin::{FileStore, PersistenceProvider, ProtocolClientBuilder};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use url::Url;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// How often to look whether Windows' default device changed.
const DEVICE_CHECK: Duration = Duration::from_secs(2);
/// How long closing the app waits for the player to say goodbye.
const STOP_WAIT: Duration = Duration::from_secs(3);
/// The name the Sendspin library keeps the player's key under.
const IDENTITY_KEY: &str = "keypair";

#[derive(Debug, Clone)]
pub struct Settings {
    pub server: Url,
    pub token: String,
    pub name: String,
    /// `None` follows Windows' default device.
    pub device: Option<String>,
    pub volume: u8,
    pub muted: bool,
    pub static_delay_ms: u16,
    pub data_dir: std::path::PathBuf,
    /// Take the audio but open no device, for tests.
    pub silent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Connecting,
    /// Connected, with nothing playing.
    Ready,
    /// Playing, in a format such as "FLAC, 48 kHz, 24 bit".
    Playing(String),
    /// Connected, but the sound can't come out.
    NoSound(String),
    /// Not connected; it tries again by itself.
    Failed(String),
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputDevice {
    pub id: String,
    pub name: String,
}

pub fn output_devices() -> Vec<OutputDevice> {
    let devices = match cpal::default_host().output_devices() {
        Ok(devices) => devices,
        Err(e) => {
            tracing::warn!("cannot list the output devices: {e}");
            return Vec::new();
        }
    };
    devices
        .filter_map(|d| {
            Some(OutputDevice {
                id: d.id().ok()?.to_string(),
                name: d.description().ok()?.name().to_owned(),
            })
        })
        .collect()
}

/// The ID this player has on servers, once it has connected for the first time.
pub fn client_id(data_dir: &Path) -> Option<String> {
    let key = FileStore::new(data_dir).load(IDENTITY_KEY).ok()??;
    Some(id_of(key.try_into().ok()?))
}

fn id_of(private: [u8; 32]) -> String {
    let secret = x25519_dalek::StaticSecret::from(private);
    URL_SAFE_NO_PAD.encode(x25519_dalek::PublicKey::from(&secret).as_bytes())
}

/// The running player. Dropping it stops the player without waiting.
pub struct LocalPlayer {
    stop: watch::Sender<bool>,
    done: std::sync::mpsc::Receiver<()>,
}

impl LocalPlayer {
    /// Starts the player. It keeps itself connected until stopped. The
    /// callbacks run on a background thread.
    pub fn start(
        settings: Settings,
        status: impl Fn(Status) + Send + Sync + 'static,
        controls: impl Fn(AppliedControls) + Send + Sync + 'static,
    ) -> Self {
        let (stop, stopped) = watch::channel(false);
        let (finished, done) = std::sync::mpsc::channel();
        // A thread of its own: decoding is steady work, and audio devices like
        // to stay on the thread that opened them.
        let run = move || {
            crate::rt().block_on(keep_connected(
                settings,
                stopped,
                &status,
                Arc::new(controls),
            ));
            status(Status::Stopped);
            let _ = finished.send(());
        };
        if let Err(e) = std::thread::Builder::new()
            .name("monsun-player".into())
            .spawn(run)
        {
            tracing::error!("cannot start the player: {e}");
        }
        Self { stop, done }
    }

    /// Stops the player and waits, for a moment, until it has left the server.
    pub fn stop(self) {
        let _ = self.stop.send(true);
        let _ = self.done.recv_timeout(STOP_WAIT);
    }
}

impl Drop for LocalPlayer {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

type ControlsCallback = Arc<dyn Fn(AppliedControls) + Send + Sync>;

async fn wait_for_stop(stopped: &mut watch::Receiver<bool>) {
    // An error means the handle is gone, which is a stop too.
    let _ = stopped.wait_for(|stop| *stop).await;
}

async fn keep_connected(
    mut settings: Settings,
    mut stopped: watch::Receiver<bool>,
    status: &(impl Fn(Status) + Send + Sync),
    controls: ControlsCallback,
) {
    let mut backoff = Duration::from_secs(1);
    loop {
        status(Status::Connecting);
        let started = std::time::Instant::now();
        // The volume changes along the way; a reconnection carries on from it.
        let (latest_tx, latest) = watch::channel(None);
        let result =
            connect_and_play(&settings, stopped.clone(), status, &controls, latest_tx).await;
        if *stopped.borrow() || stopped.has_changed().is_err() {
            return;
        }
        if let Some(now) = latest.borrow().clone() {
            let now: AppliedControls = now;
            (settings.volume, settings.muted, settings.static_delay_ms) =
                (now.volume, now.muted, now.static_delay_ms);
        }
        let reason = result
            .err()
            .unwrap_or_else(|| tr!("the server closed the connection").into());
        tracing::warn!("player disconnected: {reason}");
        status(Status::Failed(reason));
        if started.elapsed() > Duration::from_secs(30) {
            backoff = Duration::from_secs(1);
        }
        tokio::select! {
            () = tokio::time::sleep(backoff) => {}
            () = wait_for_stop(&mut stopped) => return,
        }
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

fn find_device(id: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(id) = id {
        let chosen = host
            .output_devices()
            .ok()?
            .find(|d| d.id().is_ok_and(|i| i.to_string() == id));
        if chosen.is_some() {
            return chosen;
        }
        tracing::info!("the chosen output device is not there; using the default one");
    }
    host.default_output_device()
}

fn device_id(device: &cpal::Device) -> Option<String> {
    device.id().ok().map(|i| i.to_string())
}

/// The formats to offer, the device's own rate first so nothing resamples needlessly.
fn formats(device: Option<&cpal::Device>) -> Vec<AudioFormatSpec> {
    let native = device
        .and_then(|d| d.default_output_config().ok())
        .map(|c| c.sample_rate());
    let ranges: Vec<_> = device
        .and_then(|d| d.supported_output_configs().ok())
        .into_iter()
        .flatten()
        .filter(|r| r.channels() == 2)
        .map(|r| (r.min_sample_rate(), r.max_sample_rate()))
        .collect();
    offer(native, &ranges)
}

fn offer(native: Option<u32>, ranges: &[(u32, u32)]) -> Vec<AudioFormatSpec> {
    let mut rates: Vec<u32> = [48_000, 44_100, 96_000, 88_200, 192_000]
        .into_iter()
        .filter(|rate| ranges.iter().any(|(min, max)| (min..=max).contains(&rate)))
        .collect();
    if rates.is_empty() {
        rates.push(48_000);
    }
    // Stable, so the others keep their order.
    rates.sort_by_key(|rate| Some(*rate) != native);
    let spec = |codec: &str, sample_rate, bit_depth| AudioFormatSpec {
        codec: codec.to_owned(),
        channels: 2,
        sample_rate,
        bit_depth,
    };
    let mut formats = Vec::new();
    for codec in ["flac", "pcm"] {
        for rate in &rates {
            formats.push(spec(codec, *rate, 24));
            formats.push(spec(codec, *rate, 16));
        }
    }
    if rates.contains(&48_000) {
        formats.push(spec("opus", 48_000, 16));
    }
    formats
}

/// Where the decoded audio goes: a device, or nowhere in tests.
#[derive(Clone)]
enum Output {
    Device(PlaybackControl),
    Silent,
}

impl PlayerOutput for Output {
    fn commit(&self, buffer: AudioBuffer) -> Result<(), OutputError> {
        match self {
            Self::Device(control) => control.commit(buffer),
            Self::Silent => Ok(()),
        }
    }
    fn clear(&self) -> Result<(), OutputError> {
        match self {
            Self::Device(control) => control.clear(),
            Self::Silent => Ok(()),
        }
    }
    fn set_volume(&self, volume: u8) -> Result<(), OutputError> {
        match self {
            Self::Device(control) => control.set_volume(volume),
            Self::Silent => Ok(()),
        }
    }
    fn set_mute(&self, muted: bool) -> Result<(), OutputError> {
        match self {
            Self::Device(control) => control.set_mute(muted),
            Self::Silent => Ok(()),
        }
    }
    fn set_static_delay(&self, delay_ms: u16) -> Result<(), OutputError> {
        match self {
            Self::Device(control) => control.set_static_delay(delay_ms),
            Self::Silent => Ok(()),
        }
    }
}

type Clock = Arc<parking_lot::Mutex<ClockSync>>;

/// The open device, which plays for as long as this is kept.
struct Opened {
    player: Option<SyncedPlayer>,
    device: Option<String>,
    rate: u32,
    channels: u8,
}

fn open_output(
    session: &mut PlayerSession<Output>,
    format: &AudioFormat,
    clock: &Clock,
    settings: &Settings,
    opened: &mut Option<Opened>,
) -> Result<(), String> {
    if let Err(e) = session.release_output() {
        tracing::debug!("releasing the output: {e}");
    }
    drop(opened.take());
    let (player, output, device) = if settings.silent {
        (None, Output::Silent, None)
    } else {
        let device = find_device(settings.device.as_deref())
            .ok_or(tr!("this computer has no sound output"))?;
        let id = device_id(&device);
        let now = session.controls().borrow().clone();
        let config = SyncedPlayerConfig {
            device: Some(device),
            volume: now.volume,
            muted: now.muted,
            buffer_size: None,
        };
        let player = SyncedPlayer::new(format.clone(), Arc::clone(clock), config)
            .map_err(|e| e.to_string())?;
        let output = Output::Device(player.control());
        (Some(player), output, id)
    };
    match session
        .begin_output_install()
        .and_then(|permit| permit.install(output))
    {
        Ok(()) => {
            *opened = Some(Opened {
                player,
                device,
                rate: format.sample_rate,
                channels: format.channels,
            });
            Ok(())
        }
        Err(InstallRejected::Closed) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn describe(format: &AudioFormat) -> String {
    let khz = f64::from(format.sample_rate) / 1000.0;
    format!(
        "{}, {khz} kHz, {} bit",
        format!("{:?}", format.codec).to_uppercase(),
        format.bit_depth
    )
}

async fn connect_and_play(
    settings: &Settings,
    mut stopped: watch::Receiver<bool>,
    status: &(impl Fn(Status) + Send + Sync),
    on_controls: &ControlsCallback,
    latest: watch::Sender<Option<AppliedControls>>,
) -> Result<(), String> {
    let device = if settings.silent {
        None
    } else {
        find_device(settings.device.as_deref())
    };
    let builder = ProtocolClientBuilder::builder()
        .persistence(Arc::new(FileStore::new(&settings.data_dir)))
        // Only the server this connects to, signed in, can use it: nothing listens here.
        .unpaired_access(true)
        .name(settings.name.clone())
        .product_name(Some(
            if cfg!(windows) {
                "Monsun for Windows"
            } else {
                "Monsun for macOS"
            }
            .into(),
        ))
        .manufacturer(Some("Monsun".into()))
        .software_version(Some(env!("CARGO_PKG_VERSION").into()))
        .player_v1_support(PlayerV1Support {
            supported_formats: formats(device.as_ref()),
            buffer_capacity: 16 * 1024 * 1024,
            supported_commands: vec!["volume".into(), "mute".into()],
        })
        .initial_player_state(PlayerState {
            volume: Some(settings.volume.min(100)),
            muted: Some(settings.muted),
            static_delay_ms: Some(settings.static_delay_ms),
            required_lead_time_ms: Some(250),
            min_buffer_ms: Some(500),
            supported_commands: Some(vec![PlayerStateCommand::SetStaticDelay]),
        })
        .build();
    // A device holds nothing to let go of on macOS.
    #[cfg_attr(target_os = "macos", allow(clippy::drop_non_drop))]
    drop(device);

    let connecting = async {
        let url = crate::api::websocket_url(&settings.server, "sendspin");
        let (mut socket, _) = connect_async(&url).await.map_err(|e| e.to_string())?;
        let hello = json!({ "type": "auth", "token": settings.token }).to_string();
        socket
            .send(Message::text(hello))
            .await
            .map_err(|e| e.to_string())?;
        loop {
            match socket.next().await {
                Some(Ok(Message::Text(text))) => {
                    let answer: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                    if answer.get("type").and_then(Value::as_str) == Some("auth_ok") {
                        break;
                    }
                    return Err(tr!("the server refused the sign-in").to_owned());
                }
                Some(Ok(Message::Close(frame))) => {
                    let reason = frame
                        .map(|f| f.reason.to_string())
                        .filter(|r| !r.is_empty());
                    return Err(
                        reason.unwrap_or_else(|| tr!("the server closed the connection").into())
                    );
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.to_string()),
                None => return Err(tr!("the server closed the connection").into()),
            }
        }
        builder.accept(socket).await.map_err(|e| e.to_string())
    };
    let client = tokio::select! {
        client = tokio::time::timeout(CONNECT_TIMEOUT, connecting) => client.map_err(|_| tr!("no answer").to_owned())??,
        () = wait_for_stop(&mut stopped) => return Ok(()),
    };

    let connection = client.split();
    drop(connection.artwork);
    drop(connection.visualizer);
    drop(connection.messages);
    let clock = connection.clock_sync;
    let mut session: PlayerSession<Output> = connection.player.attach_empty();
    let mut controls = session.controls();
    controls.mark_unchanged();
    tracing::info!("player connected as \"{}\"", settings.name);
    status(Status::Ready);

    let mut opened: Option<Opened> = None;
    let mut decoder: Option<StreamDecoder> = None;
    let mut retry_output = false;
    let mut check = tokio::time::interval(DEVICE_CHECK);
    check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let mut reopen = false;
        tokio::select! {
            event = session.recv() => match event {
                None => break,
                Some(PlayerEvent::OutputLost(e)) => {
                    tracing::warn!("sound output lost: {e}");
                    reopen = true;
                }
                Some(PlayerEvent::Start(config)) => match StreamDecoder::new(&config) {
                    Ok(new) => {
                        let format = new.format();
                        // What's buffered plays on when the open device suits the new format.
                        let suits = opened
                            .as_ref()
                            .is_some_and(|o| o.rate == format.sample_rate && o.channels == format.channels);
                        reopen = !suits;
                        if suits {
                            status(Status::Playing(describe(format)));
                        }
                        decoder = Some(new);
                    }
                    Err(e) => {
                        decoder = None;
                        status(Status::NoSound(tr!("the audio format is not supported: {e}", e)));
                    }
                },
                Some(PlayerEvent::Audio(work)) => {
                    let Some(decoder) = decoder.as_ref() else { continue };
                    match decoder.decode(work.data()) {
                        Ok(samples) => {
                            let buffer = AudioBuffer {
                                timestamp: work.timestamp(), samples, format: decoder.format().clone(),
                            };
                            // A failed device comes back as `OutputLost`.
                            if let Err(CommitRejected::Output(e)) = work.commit(buffer) {
                                tracing::debug!("the output refused audio: {e}");
                            }
                        }
                        // One damaged piece is a click, not the end of the music.
                        Err(e) => tracing::warn!("cannot decode a piece of audio: {e}"),
                    }
                }
                Some(PlayerEvent::Clear) => {}
                Some(PlayerEvent::End) => {
                    let _ = session.release_output();
                    drop(opened.take());
                    decoder = None;
                    retry_output = false;
                    status(Status::Ready);
                }
            },
            changed = controls.changed() => {
                if changed.is_err() {
                    break;
                }
                let now = controls.borrow_and_update().clone();
                let _ = latest.send(Some(now.clone()));
                on_controls(now);
            }
            _ = check.tick() => {
                if let Some(error) = opened.as_ref().and_then(|o| o.player.as_ref()).and_then(SyncedPlayer::take_error) {
                    tracing::warn!("sound output failed: {error}");
                    reopen = true;
                }
                let moved = !settings.silent && opened.as_ref().is_some_and(|o| {
                    find_device(settings.device.as_deref()).and_then(|d| device_id(&d)) != o.device
                });
                reopen |= moved || retry_output;
            }
            () = wait_for_stop(&mut stopped) => break,
        }
        if reopen && let Some(decoder) = decoder.as_ref() {
            match open_output(
                &mut session,
                decoder.format(),
                &clock,
                settings,
                &mut opened,
            ) {
                Ok(()) => {
                    retry_output = false;
                    status(Status::Playing(describe(decoder.format())));
                }
                Err(e) => {
                    if !retry_output {
                        tracing::warn!("cannot open the sound output: {e}");
                        status(Status::NoSound(e));
                    }
                    retry_output = true;
                }
            }
        }
    }
    session.shutdown().await;
    drop(opened);
    if *stopped.borrow() || stopped.has_changed().is_err() {
        let goodbye = connection.guard.disconnect(GoodbyeReason::Shutdown);
        let _ = tokio::time::timeout(Duration::from_secs(2), goodbye).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_devices_own_rate_is_offered_first() {
        let formats = offer(Some(44_100), &[(8_000, 96_000)]);
        assert_eq!(
            (
                formats[0].codec.as_str(),
                formats[0].sample_rate,
                formats[0].bit_depth
            ),
            ("flac", 44_100, 24)
        );
        assert!(formats.iter().any(|f| f.codec == "opus"));
        assert!(formats.iter().all(|f| f.sample_rate <= 96_000));
    }

    #[test]
    fn a_device_that_says_nothing_gets_a_safe_format() {
        let formats = offer(None, &[]);
        assert!(
            formats
                .iter()
                .all(|f| f.sample_rate == 48_000 && f.channels == 2)
        );
        assert!(!formats.is_empty());
    }

    #[test]
    fn the_id_is_the_public_key() {
        // RFC 7748, section 6.1: Alice's keys.
        let private = [
            0x77, 0x07, 0x6d, 0x0a, 0x73, 0x18, 0xa5, 0x7d, 0x3c, 0x16, 0xc1, 0x72, 0x51, 0xb2,
            0x66, 0x45, 0xdf, 0x4c, 0x2f, 0x87, 0xeb, 0xc0, 0x99, 0x2a, 0xb1, 0x77, 0xfb, 0xa5,
            0x1d, 0xb9, 0x2c, 0x2a,
        ];
        assert_eq!(
            id_of(private),
            "hSDwCYkwp1R0i33ctD73Wg2_Og0mOBr066SpjqqbTmo"
        );
    }
}
