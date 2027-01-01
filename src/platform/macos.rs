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
/// Names a picture for screen readers, as an image they can find, or with `None` has them pass
/// it by: while it's only a placeholder.
pub fn name_picture(widget: &impl WxWidget, name: Option<&str>) {
    // SAFETY: wxWidgets' handle of a window on macOS is its NSView, alive as long as the widget.
    let Some(view) = (unsafe { widget.get_handle().cast::<NSView>().as_ref() }) else {
        return;
    };
    // SAFETY: every NSView has these setters, of the NSAccessibility protocol.
    unsafe {
        let () = msg_send![view, setAccessibilityElement: name.is_some()];
        if let Some(name) = name {
            let () = msg_send![view, setAccessibilityRole: ns_string!("AXImage")];
            let () = msg_send![view, setAccessibilityLabel: &*NSString::from_str(name)];
        }
    }
}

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

/// How much each pixel of a square of `side` is covered by the SF Symbol `name`, which takes
/// `part` of it: the icons Apple's own apps have. `None` if there's no such symbol.
pub fn symbol(name: &str, side: i32, part: f64) -> Option<Vec<u8>> {
    use objc2::runtime::AnyClass;
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    let side_px = isize::try_from(side).ok().filter(|s| *s > 0)?;
    let (image_class, rep_class, context_class) = (
        AnyClass::get(c"NSImage")?,
        AnyClass::get(c"NSBitmapImageRep")?,
        AnyClass::get(c"NSGraphicsContext")?,
    );
    // SAFETY: AppKit's documented class and instance methods, with the types they take. The
    // bitmap is ours alone, and its pixels are read before it goes.
    unsafe {
        let none: *const AnyObject = std::ptr::null();
        let image: Option<Retained<AnyObject>> = msg_send![
            image_class,
            imageWithSystemSymbolName: &*NSString::from_str(name),
            accessibilityDescription: none
        ];
        let image = image?;
        let rep: Option<Retained<AnyObject>> = msg_send![
            msg_send![rep_class, alloc],
            initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(),
            pixelsWide: side_px,
            pixelsHigh: side_px,
            bitsPerSample: 8_isize,
            samplesPerPixel: 4_isize,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: ns_string!("NSDeviceRGBColorSpace"),
            bytesPerRow: side_px * 4,
            bitsPerPixel: 32_isize
        ];
        let rep = rep?;
        let context: Option<Retained<AnyObject>> =
            msg_send![context_class, graphicsContextWithBitmapImageRep: &*rep];
        let context = context?;
        let _: () = msg_send![context_class, saveGraphicsState];
        let _: () = msg_send![context_class, setCurrentContext: &*context];
        // As large as `part` of the square allows, in its own proportions, in the middle.
        let size: NSSize = msg_send![&image, size];
        let room = f64::from(side) * part;
        let scale = room / size.width.max(size.height).max(1.0);
        let (width, height) = (size.width * scale, size.height * scale);
        let at = NSPoint::new(
            (f64::from(side) - width) / 2.0,
            (f64::from(side) - height) / 2.0,
        );
        let rect = NSRect::new(at, NSSize::new(width, height));
        let whole = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        // 2 is NSCompositingOperationSourceOver.
        let _: () = msg_send![&image, drawInRect: rect, fromRect: whole, operation: 2_usize, fraction: 1.0_f64];
        let _: () = msg_send![context_class, restoreGraphicsState];
        let data: *const u8 = msg_send![&rep, bitmapData];
        if data.is_null() {
            return None;
        }
        let pixels = std::slice::from_raw_parts(data, (side_px * side_px * 4) as usize);
        // Symbols are drawn in one colour: how much shows is in the alpha. AppKit counts rows
        // from the bottom, and wxWidgets from the top.
        let rows = pixels.chunks_exact(side_px as usize * 4).rev();
        Some(
            rows.flat_map(|row| row.as_chunks::<4>().0.iter().map(|p| p[3]))
                .collect(),
        )
    }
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

#[cfg(test)]
mod tests {
    use super::symbol;

    #[test]
    fn icons_are_drawn_from_the_systems_symbols() {
        let side = 40;
        let play = symbol("play.fill", side, 0.8).expect("macOS has play.fill");
        assert_eq!(play.len(), (side * side) as usize);
        // Some of the square is the triangle and some isn't, with the corners left clear.
        let covered = play.iter().filter(|a| **a > 128).count();
        assert!(
            covered > 100 && covered < play.len() / 2,
            "{covered} pixels covered"
        );
        assert_eq!(play[0], 0);
        assert!(symbol("no.such.symbol.here", side, 0.8).is_none());
        // The right way up: a note's head, at its foot, is most of it.
        let note = symbol("music.note", side, 0.8).expect("macOS has music.note");
        let (top, bottom) = note.split_at(note.len() / 2);
        let ink = |half: &[u8]| half.iter().map(|a| u32::from(*a)).sum::<u32>();
        assert!(ink(bottom) > ink(top), "upside down");
    }
}
