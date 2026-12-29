#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use monsun::config::Config;
use monsun::{autostart, instance, logging, secrets, ui};

/// Command-line flag: forget the sign-in, for the uninstaller.
const FORGET_ARG: &str = "--forget";

fn main() {
    let asked = |arg: &str| std::env::args().any(|a| a == arg);
    if asked(instance::EXIT_ARG) {
        // For the installer: nothing to see, and the exit code tells.
        std::process::exit(i32::from(!instance::request_exit()));
    }
    if asked(FORGET_ARG) {
        std::process::exit(i32::from(secrets::clear(&Config::load().server_id).is_err()));
    }
    let Some(instance) = instance::Instance::claim() else {
        instance::request_show();
        return;
    };
    let _log = logging::init().inspect_err(|e| eprintln!("no log: {e:#}")).ok();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        tracing::error!("{panic}");
        hook(panic);
    }));
    tracing::info!("Monsun {} starting", env!("CARGO_PKG_VERSION"));
    if let Err(e) = ui::run(instance, asked(autostart::TRAY_ARG)) {
        tracing::error!("{e:#}");
        std::process::exit(1);
    }
}
