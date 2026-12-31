//! Monsun without a window: Music Assistant, the sign-in, the library, the Sendspin player, the
//! settings and the translations. The desktop app is built on it, and so can others be, such as
//! one for iOS; nothing here depends on wxWidgets.

// First, for the macros the others use.
#[macro_use]
pub mod i18n;

pub mod api;
pub mod auth;
pub mod config;
pub mod discovery;
pub mod library;
pub mod live;
pub mod logging;
pub mod model;
pub mod order;
pub mod player;
pub mod rows;
#[cfg(not(target_os = "ios"))]
pub mod secrets;
pub mod session;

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
