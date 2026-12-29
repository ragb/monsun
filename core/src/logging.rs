//! A log file a day, five kept. `RUST_LOG` sets the detail. Tokens are never logged.

use anyhow::{Context, Result};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

/// Starts logging. Keep the guard until exit, so the last lines are written.
pub fn init() -> Result<WorkerGuard> {
    let dir = crate::config::log_dir();
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("monsun")
        .filename_suffix("log")
        .max_log_files(5)
        .build(&dir)
        .context("creating the log file")?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("warn,monsun=info,monsun_core=info,sendspin=info"));
    let stderr = cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr));
    // The subscriber also takes over the `log` crate, which the Sendspin library uses.
    tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_ansi(false).with_writer(writer))
        .with(stderr)
        .try_init()
        .context("starting the log")?;
    Ok(guard)
}
