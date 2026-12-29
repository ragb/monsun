#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clap::Parser;
use monsun::cli::Args;
use monsun::config::Config;
use monsun::{instance, logging, secrets, ui};

fn main() {
    // A Windows program has no console of its own: --help goes to the one it was typed in, if any.
    #[cfg(windows)]
    // SAFETY: a plain call; without a console it only fails.
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
    let args = Args::parse();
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
        instance::request_show();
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
