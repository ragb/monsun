//! What Windows does its own way.

pub mod instance;
mod media;
mod tray;

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::UI::Controls::{
    LVIR_LABEL, LVM_GETITEMRECT, LVM_SETICONSPACING, LoadIconWithScaleDown, TB_BUTTONCOUNT,
    TB_GETHOTITEM, TB_SETHOTITEM,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GW_OWNER, GWL_STYLE, GetForegroundWindow, GetSystemMetrics, GetWindow,
    GetWindowLongW, GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL, IsChild,
    IsWindowVisible, PostMessageW, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SendMessageW,
    WM_CLOSE, WM_SETICON, WS_CAPTION,
};
use wxdragon::accessible::{AccRole, AccStatus, Accessible, AccessibleImpl};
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

/// Windows draws icons from its own icon fonts instead: see `pictures::glyph`.
pub fn symbol(_name: &str, _side: i32, _part: f64) -> Option<Vec<u8>> {
    None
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

/// Goes to the toolbar, on the button the user was on, or else the first. wxWidgets' own way
/// does nothing there. Gives whether it could.
pub fn focus_toolbar(toolbar: &ToolBar) -> bool {
    let handle: HWND = toolbar.get_handle();
    // SAFETY: `handle` is a live toolbar of this thread, and these messages take no pointers.
    unsafe {
        SetFocus(handle);
        if SendMessageW(handle, TB_GETHOTITEM, 0, 0) < 0 {
            let count = SendMessageW(handle, TB_BUTTONCOUNT, 0, 0);
            for i in 0..count as usize {
                SendMessageW(handle, TB_SETHOTITEM, i, 0);
                if SendMessageW(handle, TB_GETHOTITEM, 0, 0) >= 0 {
                    break;
                }
            }
        }
        GetFocus() == handle
    }
}

/// Whether wxWidgets' data views are the system's own. Here it draws them itself, and its
/// tables, icon views and trees are the system's.
pub const DATA_VIEWS: bool = false;

/// Gives each item of an icon view this much room.
pub fn space_icons(list: &ListCtrl, room: Size) {
    let room = (room.width & 0xFFFF) | (room.height << 16);
    // SAFETY: the handle is a live list view of this thread, and the message takes no pointers.
    unsafe { SendMessageW(list.get_handle(), LVM_SETICONSPACING, 0, room as LPARAM) };
}

/// The lower left corner of the name of row `index` of a list view, where its menu goes.
pub fn row_corner(list: &impl WxWidget, index: usize) -> Option<Point> {
    let mut area = RECT {
        left: LVIR_LABEL as i32,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: the handle is a live list view of this thread, and `area` outlives the call.
    let found = unsafe {
        let area = std::ptr::from_mut(&mut area) as LPARAM;
        SendMessageW(list.get_handle(), LVM_GETITEMRECT, index, area)
    };
    (found != 0).then(|| Point::new(area.left, area.bottom))
}

/// For data views, which aren't used here.
pub fn read_only(_tree: &DataViewTreeCtrl) {}

/// The name of a window, and whether it's a group.
struct Named {
    name: String,
    group: bool,
}

impl AccessibleImpl for Named {
    // Zero would hide what's in it.
    fn get_child_count(&self) -> (AccStatus, i32) {
        (AccStatus::NotImplemented, 0)
    }

    fn get_role(&self, child: i32) -> (AccStatus, AccRole) {
        if child == 0 && self.group {
            (AccStatus::Ok, AccRole::Grouping)
        } else {
            (AccStatus::NotImplemented, AccRole::None)
        }
    }

    fn get_name(&self, child: i32) -> (AccStatus, Option<String>) {
        if child == 0 {
            (AccStatus::Ok, Some(self.name.clone()))
        } else {
            (AccStatus::NotImplemented, None)
        }
    }
}

/// Names a picture for screen readers, or with `None` leaves it nameless: while it's only a
/// placeholder.
pub fn name_picture(window: &impl WxWidget, name: Option<&str>) {
    self::name(window, name.unwrap_or_default(), false);
}

/// Names a window for screen readers: other than by its text, or as a `group` of what's in it.
pub fn name(window: &impl WxWidget, name: &str, group: bool) {
    let name = name.to_owned();
    window.set_accessible(Accessible::new(window, Named { name, group }));
}
