//! The running copy waits for named events, which a second launch sets. They're local to the
//! Windows session, so a user signed in twice, as over Remote Desktop, has a copy in each: each
//! session has its own screen, tray and media keys.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForMultipleObjects,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use crate::instance::{Ask, EXIT_WAIT};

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
    while running() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Whether a copy is there: the running copy holds the exit event until it ends.
fn running() -> bool {
    let name = event_name("exit");
    // SAFETY: as in `signal`.
    unsafe {
        let event = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if event.is_null() {
            return false;
        }
        CloseHandle(event);
    }
    true
}

/// The claim to being the running copy.
pub struct Instance {
    /// The show and exit events, and one of its own that stops the listening.
    events: [usize; 3],
}

impl Instance {
    /// Claims to be the running copy, or returns `None` if there is one already. Waits for one
    /// that is closing to end.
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
        // One that is closing has let go of the show event already, but not of the exit event.
        let deadline = Instant::now() + EXIT_WAIT;
        while running() {
            if Instant::now() >= deadline {
                // SAFETY: as above.
                unsafe { CloseHandle(show as HANDLE) };
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let (exit, _) = create("exit");
        // SAFETY: an unnamed event, set by hand; the handle lives as long as the program.
        let stop = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        Some(Self {
            events: [show, exit, stop as usize],
        })
    }

    /// Calls `asked` on a background thread whenever another launch asks for something.
    pub fn listen(&self, asked: impl Fn(Ask) + Send + 'static) {
        let events = self.events;
        std::thread::spawn(move || {
            let handles = events.map(|e| e as HANDLE);
            loop {
                // SAFETY: the handles stay open while this waits; only this thread closes one.
                match unsafe { WaitForMultipleObjects(3, handles.as_ptr(), 0, INFINITE) } {
                    WAIT_OBJECT_0 => asked(Ask::Show),
                    n if n == WAIT_OBJECT_0 + 1 => asked(Ask::Exit),
                    n if n == WAIT_OBJECT_0 + 2 => {
                        // So that the next launch knows it's free to run.
                        // SAFETY: no longer waited for.
                        unsafe { CloseHandle(handles[0]) };
                        return;
                    }
                    _ => return,
                }
            }
        });
    }

    /// Stops listening, as this copy is closing. A launch from now on waits for it to end, and
    /// then runs on its own.
    pub fn close(&self) {
        // SAFETY: the stop event stays open for the program's lifetime.
        unsafe { SetEvent(self.events[2] as HANDLE) };
    }
}
