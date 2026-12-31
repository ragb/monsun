//! What macOS does its own way. What's about windows runs on the UI thread.

mod hotkeys;
pub mod instance;
mod media;
mod tray;

use std::ffi::c_void;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::{NSApplication, NSPanel, NSView, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSString, ns_string};
use wxdragon::prelude::{Frame, ListCtrl, Point, Size, ToolBar, WxWidget};

pub use hotkeys::GlobalHotkeys;
pub use media::MediaControls;
pub use tray::Tray;

/// A program started from a terminal already writes to it.
pub fn attach_console() {}

fn app() -> Option<Retained<NSApplication>> {
    MainThreadMarker::new().map(NSApplication::sharedApplication)
}

/// Whether this app is the one in front.
pub fn is_active() -> bool {
    app().is_some_and(|app| app.isActive())
}

/// Makes this app the one in front, which showing a window doesn't.
pub fn activate() {
    wxdragon::app::activate_app();
}

/// The window takes the app bundle's icon.
pub fn set_window_icon(_frame: &Frame) {}

/// Whether the focus is on the view `handle` (a widget's [`get_handle`]) or inside it. A text
/// field's focus is on the editor it puts inside itself while it's being typed in.
///
/// [`get_handle`]: wxdragon::window::WxWidget::get_handle
pub fn has_focus_within(handle: *mut c_void) -> bool {
    // SAFETY: wxWidgets' handle of a window on macOS is its NSView, alive as long as the widget.
    let Some(view) = (unsafe { handle.cast::<NSView>().as_ref() }) else {
        return false;
    };
    let Some(responder) = view.window().and_then(|w| w.firstResponder()) else {
        return false;
    };
    responder
        .downcast_ref::<NSView>()
        .is_some_and(|focus| focus.isDescendantOf(view))
}

/// Whether wxWidgets' tables and icon views are the system's own. Here it draws them itself, so
/// plain lists stand in for them until there are native ones.
pub const LIST_VIEWS: bool = false;

/// For icon views, which aren't used here.
pub fn space_icons(_list: &ListCtrl, _room: Size) {}

/// For tables and icon views, which aren't used here.
pub fn row_corner(_list: &ListCtrl, _index: usize) -> Option<Point> {
    None
}

/// Not there: on macOS `Control+F5` goes to the toolbar, as in every program.
pub fn focus_toolbar(_toolbar: &ToolBar) -> bool {
    false
}

/// Names a widget for screen readers: other than by its text, or as a `group` of what's in it.
pub fn name(widget: &impl WxWidget, name: &str, group: bool) {
    // SAFETY: wxWidgets' handle of a window on macOS is its NSView, alive as long as the widget.
    let Some(view) = (unsafe { widget.get_handle().cast::<NSView>().as_ref() }) else {
        return;
    };
    let label = NSString::from_str(name);
    // SAFETY: every NSView has these setters, of the NSAccessibility protocol.
    unsafe {
        if group {
            let () = msg_send![view, setAccessibilityElement: true];
            let () = msg_send![view, setAccessibilityRole: ns_string!("AXGroup")];
        }
        let () = msg_send![view, setAccessibilityLabel: &*label];
    }
}

/// The dialogs on screen: wxWidgets makes them as panels with a title bar.
fn dialogs() -> Vec<Retained<NSWindow>> {
    let Some(app) = app() else { return Vec::new() };
    app.windows()
        .into_iter()
        .filter(|w| {
            w.isVisible()
                && w.styleMask().contains(NSWindowStyleMask::Titled)
                && w.downcast_ref::<NSPanel>().is_some()
        })
        .collect()
}

pub fn dialogs_open() -> bool {
    !dialogs().is_empty()
}

/// Asks the open dialogs to close, as Escape would. Returns whether there were any.
pub fn close_dialogs() -> bool {
    let open = dialogs();
    for window in &open {
        // What the close button does, which goes to wxWidgets as a request to close; unlike
        // `performClose:`, it works on dialogs without a close button too.
        let Some(delegate) = window.delegate() else {
            continue;
        };
        let delegate: &ProtocolObject<_> = &delegate;
        let delegate: &AnyObject = delegate.as_ref();
        // SAFETY: an NSWindowDelegate method, sent only when the delegate has it.
        unsafe {
            let has: bool = msg_send![delegate, respondsToSelector: sel!(windowShouldClose:)];
            if has {
                let _: bool = msg_send![delegate, windowShouldClose: &**window];
            }
        }
    }
    !open.is_empty()
}
