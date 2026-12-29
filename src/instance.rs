//! One copy at a time. A second launch brings the first one forward, and
//! `monsun --exit` closes it, for the installer.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForMultipleObjects,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

/// Command-line flag: ask the running copy to quit, and wait for it.
pub const EXIT_ARG: &str = "--exit";
const EXIT_WAIT: Duration = Duration::from_secs(10);

fn event_name(kind: &str) -> Vec<u16> {
    // A copy with settings of its own is an app of its own.
    let own = std::env::var("MONSUN_CONFIG_DIR").unwrap_or_default().to_lowercase();
    let own: String = own.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    format!("Local\\monsun{own}-{kind}").encode_utf16().chain(Some(0)).collect()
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

/// What another launch asked of this copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Show,
    Exit,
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
        Some(Self { events: [show, exit] })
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
