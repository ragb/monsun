//! One copy at a time. A second launch brings the first one forward, and
//! `monsun --exit` closes it, for the installer.

use std::time::Duration;

pub use crate::platform::instance::{Instance, request_exit, request_show};

/// How long `--exit` waits for the running copy to end.
pub(crate) const EXIT_WAIT: Duration = Duration::from_secs(10);

/// What another launch asked of this copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Show,
    Exit,
}
