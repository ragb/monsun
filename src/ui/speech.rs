//! Telling screen reader users what changed, whichever window they're in.

use std::cell::RefCell;

use live_region::{Priority, announce_with_priority, set_live_region};
use prismer::{Backend, Features, Prism};
use wxdragon::prelude::*;

pub struct Speech {
    /// An unseen label that announcements are made through while the app is in front.
    label: StaticText,
    /// Speaks from the background, where a window's announcements go unheard.
    prism: Option<&'static Prism>,
    reader: RefCell<Option<Backend<'static>>>,
}

#[cfg(windows)]
fn in_front() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let mut process = 0;
    // SAFETY: plain queries; a null window is not in any process.
    unsafe {
        let window = GetForegroundWindow();
        !window.is_null()
            && GetWindowThreadProcessId(window, &mut process) != 0
            && process == GetCurrentProcessId()
    }
}

#[cfg(target_os = "macos")]
fn in_front() -> bool {
    crate::macos::is_active()
}

impl Speech {
    pub fn new(label: StaticText) -> Self {
        set_live_region(&label);
        // One for the program's lifetime: the backends borrow from it.
        let prism = Prism::new()
            .inspect_err(|e| tracing::warn!("no speech in the background: {e}"))
            .ok();
        Self {
            label,
            prism: prism.map(|p| &*Box::leak(Box::new(p))),
            reader: RefCell::new(None),
        }
    }

    /// Says `text` now. Without a screen reader running, nothing is said.
    pub fn say(&self, text: &str) {
        if in_front() {
            announce_with_priority(self.label, text, Priority::High);
        } else {
            self.say_in_background(text, true);
        }
    }

    /// Says `text` once what's being said has finished.
    pub fn say_after(&self, text: &str) {
        if in_front() {
            announce_with_priority(self.label, text, Priority::Medium);
        } else {
            self.say_in_background(text, false);
        }
    }

    fn say_in_background(&self, text: &str, interrupt: bool) {
        let Some(prism) = self.prism else { return };
        let mut reader = self.reader.borrow_mut();
        let spoken = |r: &Option<Backend<'static>>| {
            r.as_ref()
                .is_some_and(|r| r.output(text, interrupt).is_ok())
        };
        if spoken(&reader) {
            return;
        }
        // None yet, or it was closed: the app often starts before the screen reader. Only
        // screen readers count, never a voice of the system's own talking over the music.
        *reader = prism
            .create_best()
            .ok()
            .filter(|r| r.supports(Features::IS_SCREEN_READER));
        spoken(&reader);
    }
}
