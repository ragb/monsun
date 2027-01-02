//! Settings, kept as JSON in the user's application data.
//! `MONSUN_CONFIG_DIR` puts everything somewhere else, for a second copy or tests.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::rows::Details;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub server_url: String,
    /// Identifies the server, whatever its address; the saved sign-in is filed under it.
    pub server_id: String,
    pub user_name: String,
    /// The first-run questions have been answered.
    pub set_up: bool,

    /// Whether this computer is a player.
    pub player_enabled: bool,
    pub player_name: String,
    /// The output device's ID; `None` follows Windows' default device.
    pub output_device: Option<String>,
    pub player_volume: u8,
    pub player_muted: bool,
    pub static_delay_ms: u16,

    /// The player commands go to.
    pub selected_player: Option<String>,
    /// Closing or minimizing the window leaves the app in the notification area.
    pub keep_in_tray: bool,
    /// Say the new track when the selected player moves to one.
    pub announce_tracks: bool,
    /// Show covers and photos.
    pub pictures: bool,
    /// What rows of music say.
    pub details: Details,
    /// The orders chosen for lists of music, by kind of list. The usual ones are left out.
    pub orders: BTreeMap<String, String>,
    /// Leave out the episodes of podcasts that were played to the end.
    pub hide_played: bool,
    /// How much the volume keys change it, in percent.
    pub volume_step: u8,
    /// How far the skip keys move in the track, in seconds.
    pub skip_seconds: u16,
    /// Whether there are hotkeys that work in every program.
    pub global_hotkeys: bool,
    /// Hotkeys the user changed, by action. An empty chord means none.
    pub hotkeys: BTreeMap<String, String>,
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
    /// The ID of the language to use, or `None` for the system's.
    pub language: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server_url: String::new(),
            server_id: String::new(),
            user_name: String::new(),
            set_up: false,
            player_enabled: true,
            player_name: default_player_name(),
            output_device: None,
            player_volume: 50,
            player_muted: false,
            static_delay_ms: 0,
            selected_player: None,
            keep_in_tray: true,
            announce_tracks: false,
            pictures: true,
            details: Details::default(),
            orders: BTreeMap::new(),
            hide_played: false,
            volume_step: 5,
            skip_seconds: 10,
            global_hotkeys: false,
            hotkeys: BTreeMap::new(),
            window: None,
            maximized: false,
            language: None,
        }
    }
}

pub fn default_player_name() -> String {
    let name = gethostname::gethostname()
        .to_string_lossy()
        .trim()
        .to_owned();
    if name.is_empty() {
        "This computer".into()
    } else {
        name
    }
}

fn override_dir() -> Option<PathBuf> {
    std::env::var_os("MONSUN_CONFIG_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "Monsun")
}

/// Where the settings and the player's identity are.
pub fn config_dir() -> PathBuf {
    override_dir()
        .or_else(|| project_dirs().map(|d| d.config_dir().to_owned()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn log_dir() -> PathBuf {
    override_dir()
        .or_else(|| project_dirs().map(|d| d.data_local_dir().to_owned()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("logs")
}

/// Where pictures from the server are kept. They can be had again.
pub fn pictures_dir() -> PathBuf {
    override_dir()
        .or_else(|| project_dirs().map(|d| d.cache_dir().to_owned()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("pictures")
}

fn config_file() -> PathBuf {
    config_dir().join("settings.json")
}

impl Config {
    /// The saved settings. A file that can't be read is set aside, not overwritten.
    pub fn load() -> Self {
        let file = config_file();
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!("cannot read {}: {e}", file.display());
                }
                return Self::default();
            }
        };
        match serde_json::from_str(&text) {
            Ok(config) => config,
            Err(e) => {
                tracing::warn!("{} is damaged ({e}); starting afresh", file.display());
                let _ = std::fs::rename(&file, file.with_extension("damaged.json"));
                Self::default()
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        let file = config_file();
        let dir = config_dir();
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        // Written beside and moved over, so a crash can't leave half a file.
        let staged = file.with_extension("json.tmp");
        std::fs::write(&staged, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("writing {}", staged.display()))?;
        std::fs::rename(&staged, &file).with_context(|| format!("writing {}", file.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_other_versions_load() {
        let config: Config =
            serde_json::from_str(r#"{"server_url": "http://x", "from_the_future": 1}"#).unwrap();
        assert_eq!(config.server_url, "http://x");
        assert!(config.player_enabled && config.keep_in_tray && !config.global_hotkeys);
        let text = serde_json::to_string(&config).unwrap();
        assert_eq!(serde_json::from_str::<Config>(&text).unwrap(), config);
    }
}
