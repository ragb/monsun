//! Monsun: an accessible Music Assistant client and Sendspin player.
//!
//! The library holds everything; `main.rs` only starts it. The parts without a
//! window (`api`, `auth`, `library`, `player`, ...) don't depend on the UI, so
//! they can be tested against a server on their own.

// First, for the macros the others use.
#[macro_use]
pub mod i18n;

pub mod api;
pub mod auth;
pub mod autostart;
pub mod cli;
pub mod config;
pub mod discovery;
pub mod instance;
pub mod library;
pub mod logging;
#[cfg(target_os = "macos")]
mod macos;
pub mod model;
pub mod order;
pub mod player;
pub mod rows;
pub mod secrets;
pub mod session;
pub mod ui;

use std::sync::OnceLock;

use tokio::runtime::Runtime;

pub const APP_NAME: &str = "Monsun";

/// The background runtime: network and audio decoding run here, never on the UI thread.
pub fn rt() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("monsun-worker")
            .enable_all()
            .build()
            .expect("starting the background runtime")
    })
}
