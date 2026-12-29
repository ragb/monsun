//! Everything that each system does its own way, behind the same names, so that the rest of the
//! app calls it without asking which system it's on. What's added to one has to be added to the
//! other, or it doesn't compile there. Only wording that differs stays where it's shown.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(any(windows, target_os = "macos")))]
compile_error!("Monsun runs on Windows and macOS only");
