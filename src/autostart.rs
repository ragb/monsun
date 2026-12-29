//! Starting when the user signs in, hidden in the notification area (the menu bar on macOS).
//! On Windows the installer writes the same registry value (installer/monsun.nsi); on macOS
//! this is a launch agent in ~/Library/LaunchAgents.

use anyhow::{Context, Result};
use auto_launch::{AutoLaunch, AutoLaunchBuilder};

/// Command-line flag: start hidden in the notification area.
pub const TRAY_ARG: &str = "--tray";

fn launcher() -> Result<AutoLaunch> {
    let exe = std::env::current_exe().context(tr!("finding the program file"))?;
    AutoLaunchBuilder::new()
        .set_app_name(crate::APP_NAME)
        // Written as it is: the quotes cover paths with spaces.
        .set_app_path(&format!("\"{}\"", exe.display()))
        .set_args(&[TRAY_ARG])
        .build()
        .context(tr!("setting up start at sign-in"))
}

pub fn is_enabled() -> bool {
    launcher()
        .and_then(|l| Ok(l.is_enabled()?))
        .unwrap_or(false)
}

pub fn set_enabled(enabled: bool) -> Result<()> {
    let launcher = launcher()?;
    if enabled {
        launcher
            .enable()
            .context(tr!("turning on start at sign-in"))
    } else {
        launcher
            .disable()
            .context(tr!("turning off start at sign-in"))
    }
}
