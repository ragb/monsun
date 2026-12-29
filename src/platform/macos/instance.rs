//! The running copy listens on a socket in the settings folder, so a copy with settings of its
//! own is an app of its own. The socket file of a copy that crashed answers no one, and is
//! taken over.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::instance::{Ask, EXIT_WAIT};

fn socket_path() -> PathBuf {
    crate::config::config_dir().join("monsun.sock")
}

fn signal(ask: &[u8]) -> bool {
    UnixStream::connect(socket_path())
        .and_then(|mut s| s.write_all(ask))
        .is_ok()
}

/// Asks the running copy to come forward.
pub fn request_show() -> bool {
    signal(b"show")
}

/// Asks the running copy to quit. Returns whether none is left.
pub fn request_exit() -> bool {
    if !signal(b"exit") {
        return true;
    }
    let deadline = Instant::now() + EXIT_WAIT;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        // The running copy listens until it ends.
        if UnixStream::connect(socket_path()).is_err() {
            return true;
        }
    }
    false
}

/// The claim to being the running copy.
pub struct Instance {
    /// `None` when the socket couldn't be made: this copy runs, but can't be reached.
    listener: Option<UnixListener>,
}

impl Instance {
    /// Claims to be the running copy, or returns `None` if there is one already.
    pub fn claim() -> Option<Self> {
        let path = socket_path();
        if UnixStream::connect(&path).is_ok() {
            return None;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)
            .inspect_err(|e| tracing::warn!("cannot listen at {}: {e}", path.display()));
        Some(Self {
            listener: listener.ok(),
        })
    }

    /// Calls `asked` on a background thread whenever another launch asks for something.
    pub fn listen(&self, asked: impl Fn(Ask) + Send + 'static) {
        let Some(Ok(listener)) = self.listener.as_ref().map(UnixListener::try_clone) else {
            return;
        };
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let mut ask = Vec::new();
                let _ = stream.take(16).read_to_end(&mut ask);
                match ask.as_slice() {
                    b"show" => asked(Ask::Show),
                    b"exit" => asked(Ask::Exit),
                    _ => {}
                }
            }
        });
    }
}
