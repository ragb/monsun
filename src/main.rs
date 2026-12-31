#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use monsun::cli::Args;
use monsun::config::Config;
use monsun::{instance, logging, secrets, ui};

fn main() {
    let args = Args::read();
    if args.exit {
        // For the installer: nothing to see, and the exit code tells.
        std::process::exit(i32::from(!instance::request_exit()));
    }
    if args.forget {
        std::process::exit(i32::from(
            secrets::clear(&Config::load().server_id).is_err(),
        ));
    }
    let Some(instance) = instance::Instance::claim() else {
        // Started hidden, as at sign-in, it leaves the running copy as it is.
        if !args.tray {
            instance::request_show();
        }
        return;
    };
    let _log = logging::init()
        .inspect_err(|e| eprintln!("no log: {e:#}"))
        .ok();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        tracing::error!("{panic}");
        hook(panic);
    }));
    tracing::info!("Monsun {} starting", env!("CARGO_PKG_VERSION"));
    if let Err(e) = ui::run(instance, args.tray) {
        tracing::error!("{e:#}");
        std::process::exit(1);
    }
}
