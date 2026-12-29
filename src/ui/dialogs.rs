//! Dialogs of wx-utils, and the app's own message box.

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
