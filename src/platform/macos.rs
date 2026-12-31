//! What macOS does its own way. What's about windows runs on the UI thread.

mod hotkeys;
pub mod instance;
mod media;
mod tray;

use std::ffi::c_void;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSCell, NSControl, NSPanel, NSScrollView, NSTableView, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSString, ns_string};
use wxdragon::prelude::{DataViewTreeCtrl, Frame, ListCtrl, Point, Size, ToolBar, WxWidget};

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

/// Whether wxWidgets' data views are the system's own: here they are, and its tables, icon
/// views and trees are drawn by itself, which VoiceOver reads badly or not at all. So tables and
/// the sidebar are data views, and covers are buttons.
pub const DATA_VIEWS: bool = true;

/// For icon views, which aren't used here.
pub fn space_icons(_list: &ListCtrl, _room: Size) {}

/// The scroll view that is a data view's handle, and the table in it.
fn table_of(widget: &impl WxWidget) -> Option<(&NSScrollView, Retained<NSTableView>)> {
    // SAFETY: wxWidgets' handle of a data view on macOS is its NSScrollView, alive as long as
    // the widget.
    let view = unsafe { widget.get_handle().cast::<NSView>().as_ref() }?;
    let scroll = view.downcast_ref::<NSScrollView>()?;
    let table = scroll.documentView()?.downcast::<NSTableView>().ok()?;
    Some((scroll, table))
}

/// The lower left corner of row `index` of a data view, where its menu goes.
pub fn row_corner(list: &impl WxWidget, index: usize) -> Option<Point> {
    let (scroll, table) = table_of(list)?;
    let row = table.rectOfRow(isize::try_from(index).ok()?);
    if row.size.height <= 0.0 {
        return None;
    }
    // The table counts from its top, and wxWidgets from the top of the scroll view.
    let corner = NSPoint::new(row.origin.x, row.origin.y + row.size.height);
    let corner = table.convertPoint_toView(corner, Some(scroll));
    let y = if scroll.isFlipped() {
        corner.y
    } else {
        scroll.bounds().size.height - corner.y
    };
    Some(Point::new(corner.x as i32, y as i32))
}

/// wxWidgets makes the items of a `DataViewTreeCtrl` editable, so VoiceOver calls them edit
/// text and lets the user rename them.
pub fn read_only(tree: &DataViewTreeCtrl) {
    let Some((_, table)) = table_of(tree) else {
        return;
    };
    for column in table.tableColumns() {
        column.setEditable(false);
        // VoiceOver goes by the cell, which wxWidgets makes editable apart.
        if let Ok(cell) = column.dataCell().downcast::<NSCell>() {
            cell.setEditable(false);
        }
    }
}

/// Not there: on macOS `Control+F5` goes to the toolbar, as in every program.
pub fn focus_toolbar(_toolbar: &ToolBar) -> bool {
    false
}

/// Names a widget for screen readers: other than by its text, or as a `group` of what's in it.
pub fn name(widget: &impl WxWidget, name: &str, group: bool) {
    // A data view is read as the table in it.
    let table = table_of(widget).map(|(_, table)| table);
    // SAFETY: wxWidgets' handle of a window on macOS is its NSView, alive as long as the widget.
    let view = match &table {
        Some(table) => Some(&****table),
        None => unsafe { widget.get_handle().cast::<NSView>().as_ref() },
    };
    let Some(view) = view else {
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
    // A button is read as its cell, which doesn't take the name from the button.
    if let Some(cell) = view
        .downcast_ref::<NSControl>()
        .and_then(|control| control.cell())
    {
        // SAFETY: every NSCell has this setter, of the NSAccessibility protocol.
        let () = unsafe { msg_send![&*cell, setAccessibilityLabel: &*label] };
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
