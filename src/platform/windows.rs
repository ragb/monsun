//! What Windows does its own way.

pub mod instance;
mod media;
mod tray;

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::UI::Controls::LoadIconWithScaleDown;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GW_OWNER, GWL_STYLE, GetForegroundWindow, GetSystemMetrics, GetWindow,
    GetWindowLongW, GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL, IsChild,
    IsWindowVisible, PostMessageW, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SendMessageW,
    WM_CLOSE, WM_SETICON, WS_CAPTION,
};
use wxdragon::prelude::*;

pub use media::MediaControls;
pub use tray::Tray;
pub use wx_utils::global_hotkeys::GlobalHotkeys;

/// A Windows program has no console of its own: `--help` goes to the one it was typed in, if any.
pub fn attach_console() {
    // SAFETY: a plain call; without a console it only fails.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Whether this app is the one in front.
pub fn is_active() -> bool {
    let mut process = 0;
    // SAFETY: plain queries; a null window is not in any process.
    unsafe {
        let window = GetForegroundWindow();
        !window.is_null()
            && GetWindowThreadProcessId(window, &mut process) != 0
            && process == GetCurrentProcessId()
    }
}

/// Showing a window is enough here.
pub fn activate() {}

/// Whether the focus is on the window `handle` (a widget's `get_handle`) or inside it.
pub fn has_focus_within(handle: *mut c_void) -> bool {
    // SAFETY: queries about windows of this thread.
    unsafe {
        let focus = GetFocus();
        !focus.is_null() && (focus == handle || IsChild(handle, focus) != 0)
    }
}

/// The dialogs on screen, or hidden with the window: windows with a title bar that belong to another.
fn dialogs() -> Vec<HWND> {
    unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> i32 {
        // SAFETY: `found` is the vector below, which outlives the enumeration.
        unsafe {
            let titled = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
            if titled && IsWindowVisible(window) != 0 && !GetWindow(window, GW_OWNER).is_null() {
                (*(found as *mut Vec<HWND>)).push(window);
            }
        }
        1
    }
    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during the call.
    unsafe {
        EnumThreadWindows(
            GetCurrentThreadId(),
            Some(collect),
            &raw mut found as LPARAM,
        )
    };
    found
}

pub fn dialogs_open() -> bool {
    !dialogs().is_empty()
}

/// Asks the open dialogs to close, as Escape would. Returns whether there were any.
pub fn close_dialogs() -> bool {
    let open = dialogs();
    for window in &open {
        // SAFETY: a message to a window of this thread, without pointers.
        unsafe { PostMessageW(*window, WM_CLOSE, 0, 0) };
    }
    !open.is_empty()
}

/// The icon's resource ID, set in `build.rs`.
const ICON_ID: usize = 1;

/// Gives the window the program's icon: title bar, taskbar, Alt+Tab.
pub fn set_window_icon(frame: &Frame) {
    let window = frame.get_handle();
    // SAFETY: plain Win32 calls on our own window and module; the icons live as long as the program.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        for (kind, width, height) in [
            (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
            (ICON_BIG, SM_CXICON, SM_CYICON),
        ] {
            let mut icon: HICON = std::ptr::null_mut();
            let size = (GetSystemMetrics(width), GetSystemMetrics(height));
            let loaded =
                LoadIconWithScaleDown(module, ICON_ID as *const u16, size.0, size.1, &mut icon);
            if loaded == 0 && !icon.is_null() {
                SendMessageW(window, WM_SETICON, kind as usize, icon as isize);
            }
        }
    }
}
