//! One copy at a time. A second launch brings the first one forward, and
//! `monsun --exit` closes it, for the installer.

use std::time::{Duration, Instant};

#[cfg(unix)]
pub use unix::{Instance, request_exit, request_show};
#[cfg(windows)]
pub use windows::{Instance, request_exit, request_show};

const EXIT_WAIT: Duration = Duration::from_secs(10);

/// What another launch asked of this copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Show,
    Exit,
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForMultipleObjects,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

    use super::{Ask, Duration, EXIT_WAIT, Instant};

    fn event_name(kind: &str) -> Vec<u16> {
        // A copy with settings of its own is an app of its own.
        let own = std::env::var("MONSUN_CONFIG_DIR")
            .unwrap_or_default()
            .to_lowercase();
        let own: String = own
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
        format!("Local\\monsun{own}-{kind}")
            .encode_utf16()
            .chain(Some(0))
            .collect()
    }

    fn signal(kind: &str) -> bool {
        let name = event_name(kind);
        // SAFETY: plain Win32 calls with a NUL-terminated name; the handle is closed here.
        unsafe {
            let event = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
            if event.is_null() {
                return false;
            }
            SetEvent(event);
            CloseHandle(event);
        }
        true
    }

    /// Asks the running copy to come forward.
    pub fn request_show() -> bool {
        // SAFETY: lets the other copy take the foreground, which this one has as it was just started.
        unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        signal("show")
    }

    /// Asks the running copy to quit. Returns whether none is left.
    pub fn request_exit() -> bool {
        if !signal("exit") {
            return true;
        }
        let deadline = Instant::now() + EXIT_WAIT;
        let name = event_name("exit");
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
            // SAFETY: as in `signal`. The running copy holds the event until it ends.
            unsafe {
                let event = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
                if event.is_null() {
                    return true;
                }
                CloseHandle(event);
            }
        }
        false
    }

    /// The claim to being the running copy.
    pub struct Instance {
        events: [usize; 2],
    }

    impl Instance {
        /// Claims to be the running copy, or returns `None` if there is one already.
        pub fn claim() -> Option<Self> {
            let create = |kind: &str| {
                let name = event_name(kind);
                // SAFETY: a NUL-terminated name; the handles live as long as the program.
                unsafe {
                    let event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
                    (event as usize, GetLastError() == ERROR_ALREADY_EXISTS)
                }
            };
            let (show, exists) = create("show");
            if exists {
                // SAFETY: the handle was just opened. Kept, it would make the other copy look alive.
                unsafe { CloseHandle(show as HANDLE) };
                return None;
            }
            let (exit, _) = create("exit");
            Some(Self {
                events: [show, exit],
            })
        }

        /// Calls `asked` on a background thread whenever another launch asks for something.
        pub fn listen(&self, asked: impl Fn(Ask) + Send + 'static) {
            let events = self.events;
            std::thread::spawn(move || {
                let handles = events.map(|e| e as HANDLE);
                loop {
                    // SAFETY: the handles stay open for the program's lifetime.
                    match unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) } {
                        WAIT_OBJECT_0 => asked(Ask::Show),
                        n if n == WAIT_OBJECT_0 + 1 => asked(Ask::Exit),
                        _ => return,
                    }
                }
            });
        }
    }
}

/// The running copy listens on a socket in the settings folder, so a copy with settings of its
/// own is an app of its own. The socket file of a copy that crashed answers no one, and is
/// taken over.
#[cfg(unix)]
mod unix {
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    use super::{Ask, Duration, EXIT_WAIT, Instant};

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
}
