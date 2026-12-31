//! Monsun: an accessible Music Assistant client and Sendspin player.
//!
//! The desktop app, for Windows and macOS: its windows, menus, tray, hotkeys and starting at
//! login. `main.rs` only starts it. Everything without a window (`api`, `auth`, `library`,
//! `player`, the translations, ...) is in monsun-core, which other apps can share; it's
//! re-exported here under the same names.

// Its macros (`tr!` and the others), everywhere in this crate.
#[macro_use]
extern crate monsun_core;

pub use monsun_core::{
    APP_NAME, api, auth, config, discovery, i18n, library, live, logging, model, order, player,
    rows, rt, secrets, session,
};

pub mod autostart;
pub mod cli;
pub mod instance;
mod platform;
pub mod ui;
