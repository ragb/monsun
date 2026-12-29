//! Hotkeys that work in every program, through Carbon's `RegisterEventHotKey`: still how macOS
//! does it, and it needs no permission. The same interface as wx-utils' `GlobalHotkeys`, which
//! does it only on Windows.

use std::ffi::c_void;

use key_chord::KeyChord;

type OsStatus = i32;
type Handler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> OsStatus;

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

#[repr(C)]
#[derive(Default)]
struct EventHotKeyId {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: u32,
        types: *const EventTypeSpec,
        data: *mut c_void,
        installed: *mut *mut c_void,
    ) -> OsStatus;
    fn RemoveEventHandler(installed: *mut c_void) -> OsStatus;
    fn RegisterEventHotKey(
        key: u32,
        modifiers: u32,
        id: EventHotKeyId,
        target: *mut c_void,
        options: u32,
        registered: *mut *mut c_void,
    ) -> OsStatus;
    fn UnregisterEventHotKey(registered: *mut c_void) -> OsStatus;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        wanted: u32,
        actual: *mut u32,
        size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> OsStatus;
}

const fn four(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

const SIGNATURE: u32 = four(b"Mnsn");
const KEYBOARD: u32 = four(b"keyb");
const HOT_KEY_PRESSED: u32 = 5;
const DIRECT_OBJECT: u32 = four(b"----");
const HOT_KEY_ID: u32 = four(b"hkid");

const CMD: u32 = 1 << 8;
const SHIFT: u32 = 1 << 9;
const OPTION: u32 = 1 << 11;
const CONTROL: u32 = 1 << 12;

/// The key's code, which is where it is on the keyboard: letters and punctuation are where
/// a US keyboard has them.
fn key_code(key: &str) -> Option<u32> {
    let code = match key {
        "Space" => 0x31,
        "Enter" => 0x24,
        "Tab" => 0x30,
        "Backspace" => 0x33,
        "Delete" => 0x75,
        "Escape" => 0x35,
        "Home" => 0x73,
        "End" => 0x77,
        "PageUp" => 0x74,
        "PageDown" => 0x79,
        "Left" => 0x7B,
        "Right" => 0x7C,
        "Down" => 0x7D,
        "Up" => 0x7E,
        "F1" => 0x7A,
        "F2" => 0x78,
        "F3" => 0x63,
        "F4" => 0x76,
        "F5" => 0x60,
        "F6" => 0x61,
        "F7" => 0x62,
        "F8" => 0x64,
        "F9" => 0x65,
        "F10" => 0x6D,
        "F11" => 0x67,
        "F12" => 0x6F,
        "F13" => 0x69,
        "F14" => 0x6B,
        "F15" => 0x71,
        "F16" => 0x6A,
        "F17" => 0x40,
        "F18" => 0x4F,
        "F19" => 0x50,
        "F20" => 0x5A,
        _ => {
            let mut chars = key.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else {
                return None;
            };
            const KEYS: &str = "ASDFHGZXCV\0BQWERYT123465=97-80]OU[IP\0LJ'K;\\,/NM.";
            KEYS.chars().position(|k| k == c.to_ascii_uppercase())? as u32
        }
    };
    Some(code)
}

fn modifiers(chord: &KeyChord) -> u32 {
    let mut modifiers = 0;
    for (on, flag) in [
        (chord.ctrl, CMD),
        (chord.raw_ctrl, CONTROL),
        (chord.alt, OPTION),
        (chord.shift, SHIFT),
    ] {
        if on {
            modifiers |= flag;
        }
    }
    modifiers
}

/// Registered hotkeys. Dropping it gives every chord back to the system.
pub struct GlobalHotkeys {
    handler: *mut c_void,
    registered: Vec<*mut c_void>,
    /// What the handler gets: it lives as long as the handler is installed.
    pressed: *mut Box<dyn Fn(u32)>,
}

unsafe extern "C" fn on_event(
    _next: *mut c_void,
    event: *mut c_void,
    data: *mut c_void,
) -> OsStatus {
    let mut id = EventHotKeyId::default();
    // SAFETY: the parameter of a hot key event is its ID, written into a value of its size.
    let status = unsafe {
        GetEventParameter(
            event,
            DIRECT_OBJECT,
            HOT_KEY_ID,
            std::ptr::null_mut(),
            size_of::<EventHotKeyId>(),
            std::ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status == 0 && id.signature == SIGNATURE {
        // SAFETY: `data` is `GlobalHotkeys::pressed`, freed only after the handler is removed.
        unsafe { (*data.cast::<Box<dyn Fn(u32)>>())(id.id) };
    }
    0
}

impl GlobalHotkeys {
    /// Registers each chord in `bindings` system-wide, calling `on_hotkey` with its value when
    /// it's pressed, on the UI thread. Returns the handle, or `None` when nothing could be
    /// registered, and the chords that couldn't be: another app has them, or there's no such key.
    pub fn register<T: Clone + 'static>(
        bindings: Vec<(KeyChord, T)>,
        on_hotkey: impl Fn(T) + 'static,
    ) -> (Option<Self>, Vec<KeyChord>) {
        let (chords, values): (Vec<KeyChord>, Vec<T>) = bindings.into_iter().unzip();
        let pressed: Box<dyn Fn(u32)> = Box::new(move |id| {
            if let Some(value) = values.get(id as usize) {
                on_hotkey(value.clone());
            }
        });
        let pressed = Box::into_raw(Box::new(pressed));
        let mut this = Self {
            handler: std::ptr::null_mut(),
            registered: Vec::new(),
            pressed,
        };
        let spec = EventTypeSpec {
            class: KEYBOARD,
            kind: HOT_KEY_PRESSED,
        };
        // SAFETY: the handler and its data stay until `drop` removes them.
        let status = unsafe {
            InstallEventHandler(
                GetApplicationEventTarget(),
                on_event,
                1,
                &spec,
                pressed.cast(),
                &mut this.handler,
            )
        };
        if status != 0 {
            tracing::warn!("cannot listen for hotkeys: {status}");
            return (None, chords);
        }
        let mut failed = Vec::new();
        for (i, chord) in chords.into_iter().enumerate() {
            let Some(key) = key_code(&chord.key) else {
                failed.push(chord);
                continue;
            };
            let id = EventHotKeyId {
                signature: SIGNATURE,
                id: i as u32,
            };
            let mut registered = std::ptr::null_mut();
            // SAFETY: a plain registration; the reference is kept to undo it.
            let status = unsafe {
                RegisterEventHotKey(
                    key,
                    modifiers(&chord),
                    id,
                    GetApplicationEventTarget(),
                    0,
                    &mut registered,
                )
            };
            if status == 0 {
                this.registered.push(registered);
            } else {
                failed.push(chord);
            }
        }
        if this.registered.is_empty() {
            return (None, failed);
        }
        (Some(this), failed)
    }
}

impl Drop for GlobalHotkeys {
    fn drop(&mut self) {
        // SAFETY: everything here was made by `register`, and goes once.
        unsafe {
            for registered in self.registered.drain(..) {
                UnregisterEventHotKey(registered);
            }
            if !self.handler.is_null() {
                RemoveEventHandler(self.handler);
            }
            drop(Box::from_raw(self.pressed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_codes_of_a_us_keyboard() {
        assert_eq!(key_code("A"), Some(0x00));
        assert_eq!(key_code("m"), Some(0x2E));
        assert_eq!(key_code("W"), Some(0x0D));
        assert_eq!(key_code("S"), Some(0x01));
        assert_eq!(key_code("0"), Some(0x1D));
        assert_eq!(key_code("."), Some(0x2F));
        assert_eq!(key_code("Space"), Some(0x31));
        assert_eq!(key_code("PageDown"), Some(0x79));
        assert_eq!(key_code("Nope"), None);
    }

    #[test]
    fn the_command_modifier_is_cmd() {
        assert_eq!(
            modifiers(&KeyChord::new(true, true, true, "Space")),
            CMD | OPTION | SHIFT
        );
        assert_eq!(
            modifiers(&KeyChord::new_raw_ctrl(true, false, false, "M")),
            CONTROL
        );
    }
}
