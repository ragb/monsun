//! The running copy holds the lock of a file in the settings folder and listens on a socket
//! there, so a copy with settings of its own is an app of its own. The system lets go of the
//! lock when a copy ends, even if it crashed. The socket file of a copy that crashed answers no
//! one, and is taken over.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::instance::{Ask, EXIT_WAIT};

/// The running copy's lock, kept until it ends.
static LOCK: OnceLock<File> = OnceLock::new();

fn socket_path() -> PathBuf {
    crate::config::config_dir().join("monsun.sock")
}

/// The file whose lock says that a copy is there: starting, running or closing. It's in the
/// temporary folder if the settings folder can't be written, so that even then one copy runs.
fn lock_file() -> Option<File> {
    let dir = crate::config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("monsun.lock");
    let open = |path: &Path| {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
    };
    open(&path)
        .or_else(|_| File::open(&path))
        .or_else(|_| {
            let own: String = (dir.to_string_lossy().chars())
                .map(|c| if c.is_alphanumeric() { c } else { '-' })
                .collect();
            open(&std::env::temp_dir().join(format!("monsun{own}.lock")))
        })
        .inspect_err(|e| tracing::warn!("no lock file: {e}"))
        .ok()
}

/// Whether a copy is there. Older ones hold no lock, but listen until they end.
fn running() -> bool {
    let locked = lock_file().is_some_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock)));
    locked || UnixStream::connect(socket_path()).is_ok()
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
    // One that is closing already doesn't listen, but is waited for all the same.
    signal(b"exit");
    let deadline = Instant::now() + EXIT_WAIT;
    while running() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// The claim to being the running copy.
pub struct Instance {
    /// `None` when the socket couldn't be made: this copy runs, but can't be reached.
    listener: Option<UnixListener>,
    closing: Arc<AtomicBool>,
}

impl Instance {
    /// Claims to be the running copy, or returns `None` if there is one already. Waits for one
    /// that is closing to end.
    pub fn claim() -> Option<Self> {
        let path = socket_path();
        let lock = lock_file();
        if let Some(lock) = &lock {
            let deadline = Instant::now() + EXIT_WAIT;
            loop {
                match lock.try_lock() {
                    Ok(()) => break,
                    Err(TryLockError::WouldBlock) => {
                        // The copy with the lock listens, unless it's only starting or closing.
                        if UnixStream::connect(&path).is_ok() || Instant::now() >= deadline {
                            return None;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(TryLockError::Error(e)) => {
                        tracing::warn!("cannot lock: {e}");
                        break;
                    }
                }
            }
        }
        // An older copy, which holds no lock.
        if UnixStream::connect(&path).is_ok() {
            return None;
        }
        if let Some(lock) = lock {
            let _ = LOCK.set(lock);
        }
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)
            .inspect_err(|e| tracing::warn!("cannot listen at {}: {e}", path.display()));
        Some(Self {
            listener: listener.ok(),
            closing: Arc::default(),
        })
    }

    /// Calls `asked` on a background thread whenever another launch asks for something.
    pub fn listen(&self, asked: impl Fn(Ask) + Send + 'static) {
        let Some(Ok(listener)) = self.listener.as_ref().map(UnixListener::try_clone) else {
            return;
        };
        let closing = Arc::clone(&self.closing);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let mut ask = Vec::new();
                let _ = stream.take(16).read_to_end(&mut ask);
                if closing.load(Ordering::SeqCst) {
                    continue;
                }
                match ask.as_slice() {
                    b"show" => asked(Ask::Show),
                    b"exit" => asked(Ask::Exit),
                    _ => {}
                }
            }
        });
    }

    /// Stops listening, as this copy is closing. A launch from now on waits for it to end, and
    /// then runs on its own.
    pub fn close(&self) {
        if !self.closing.swap(true, Ordering::SeqCst) && self.listener.is_some() {
            let _ = std::fs::remove_file(socket_path());
        }
    }
}
