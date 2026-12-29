//! Dialogs of wx-utils, and closing whichever is open.

use std::fmt::Display;

use wx_utils::shortcuts::{ShortcutModel, prompt_for_shortcuts};
use wxdragon::prelude::*;

/// Shows a dialog of wx-utils and gets rid of it after. Some of them (as of 0.5.3) are only
/// hidden when they close, and then count as the open dialog for good.
fn shown<T>(parent: &dyn WxWidget, show: impl FnOnce() -> T) -> T {
    let answer = show();
    // The name wxWidgets gives every dialog.
    if let Some(left) = parent
        .find_window_by_name("dialog")
        .filter(|d| !d.is_shown())
    {
        left.destroy();
    }
    answer
}

pub fn confirm(frame: &Frame, question: impl Display, title: &str) -> bool {
    shown(frame, || wx_utils::confirm(frame, question, title))
}

/// Shows a message until the user closes it. Not the system's own message box: while one is open,
/// nothing that comes from other threads is handled, so the whole app would stand still.
pub fn message(parent: &dyn WxWidget, text: impl Display, title: &str) {
    let dialog = Dialog::builder(parent, title).build();
    let padding = wx_utils::dialog_padding(&dialog);
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    // An ampersand in a name is not an access key.
    let label = StaticText::builder(&dialog)
        .with_label(&text.to_string().replace('&', "&&"))
        .build();
    label.wrap(dialog.from_dip_int(460));
    sizer.add(&label, 1, SizerFlag::Expand | SizerFlag::All, padding * 2);
    let ok = Button::builder(&dialog)
        .with_id(ID_OK)
        .with_label(tr!("OK"))
        .build();
    ok.set_default();
    wx_utils::add_single_button_footer(sizer, ok);
    dialog.set_affirmative_id(ID_OK);
    dialog.set_escape_id(ID_OK);
    dialog.set_sizer_and_fit(sizer, true);
    dialog.centre();
    ok.set_focus();
    dialog.show_modal();
    dialog.destroy();
}

pub fn number(frame: &Frame, title: &str, label: &str, max: i32, initial: i32) -> Option<i32> {
    shown(frame, || {
        wx_utils::prompt_number(frame, title, label, tr!("OK"), 0, max, initial)
    })
}

/// `parent` must not have the name dialogs have, or it'd be taken for what's left over.
pub fn shortcuts<M: ShortcutModel + 'static>(parent: &dyn WxWidget, current: &M) -> Option<M> {
    shown(parent, || prompt_for_shortcuts(parent, current))
}

#[cfg(windows)]
mod open {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GW_OWNER, GWL_STYLE, GetWindow, GetWindowLongW, IsWindowVisible,
        PostMessageW, WM_CLOSE, WS_CAPTION,
    };

    /// The dialogs on screen, or hidden with the window: windows with a title bar that belong to another.
    fn open() -> Vec<HWND> {
        unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> i32 {
            // SAFETY: `found` is the vector below, which outlives the enumeration.
            unsafe {
                let titled = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
                if titled && IsWindowVisible(window) != 0 && !GetWindow(window, GW_OWNER).is_null()
                {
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

    pub fn any_open() -> bool {
        !open().is_empty()
    }

    /// Asks the open dialogs to close, as Escape would. Returns whether there were any.
    pub fn close_all() -> bool {
        let open = open();
        for window in &open {
            // SAFETY: a message to a window of this thread, without pointers.
            unsafe { PostMessageW(*window, WM_CLOSE, 0, 0) };
        }
        !open.is_empty()
    }
}

#[cfg(target_os = "macos")]
mod open {
    pub fn any_open() -> bool {
        crate::macos::dialogs_open()
    }

    /// Asks the open dialogs to close, as Escape would. Returns whether there were any.
    pub fn close_all() -> bool {
        crate::macos::close_dialogs()
    }
}

pub use open::{any_open, close_all};
