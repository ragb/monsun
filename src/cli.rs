//! The command line.

use clap::Parser;

/// An accessible Music Assistant client and Sendspin player.
#[derive(Debug, Parser)]
#[command(name = "monsun", version)]
pub struct Args {
    /// Start hidden in the notification area (the menu bar on macOS), as at sign-in
    #[arg(long)]
    pub tray: bool,
    /// Close the running Monsun, and wait until it has
    #[arg(long, conflicts_with = "tray")]
    pub exit: bool,
    /// Remove the saved sign-in, for the uninstaller
    #[arg(long, hide = true)]
    pub forget: bool,
}

impl Args {
    /// What the program was started with. Ends it here on `--help` or a mistake.
    pub fn read() -> Self {
        crate::platform::attach_console();
        Self::parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_windows_runs_at_sign_in_starts_hidden() {
        let args = Args::try_parse_from(["monsun", crate::autostart::TRAY_ARG]).unwrap();
        assert!(args.tray && !args.exit);
        assert!(!Args::try_parse_from(["monsun"]).unwrap().tray);
    }
}
