//! Small dialogs that ask which: players to group, a playlist, a player.

use wx_utils::form::Form;
use wx_utils::{add_ok_cancel_footer, build_ok_cancel_buttons};
use wxdragon::prelude::*;

/// Asks for one of `rows`, starting on the one at `start`, and returns its place in them.
pub fn one_of(
    parent: &Frame,
    title: &str,
    label: &str,
    ok_label: &str,
    rows: &[String],
    start: usize,
) -> Option<usize> {
    let dialog = Dialog::builder(parent, title).build();
    let form = Form::new(dialog);
    let list = form.labeled_above(label, true, |p| {
        let size = Size::new(p.from_dip_int(340), p.from_dip_int(220));
        ListBox::builder(p)
            .with_choices(rows.to_vec())
            .with_size(size)
            .build()
    });
    if !rows.is_empty() {
        list.set_selection(start as u32, true);
    }
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, ok_label);
    add_ok_cancel_footer(form.sizer(), ok, cancel);
    dialog.set_sizer_and_fit(form.sizer(), true);
    dialog.centre();
    list.on_item_double_clicked(move |_| dialog.end_modal(ID_OK));
    list.set_focus();
    let accepted = dialog.show_modal() == ID_OK;
    let chosen = list.get_selection().map(|i| i as usize);
    dialog.destroy();
    chosen.filter(|_| accepted)
}

/// A row to tick: what it says, whether it's ticked, and whether that can change.
pub struct Tick {
    pub label: String,
    pub ticked: bool,
    pub fixed: bool,
}

/// Asks which of `rows` to tick, and returns that for each. Real check boxes, which every
/// screen reader knows; the lists of them Windows apps draw for themselves are hit and miss.
pub fn some_of(parent: &Frame, title: &str, rows: &[Tick]) -> Option<Vec<bool>> {
    let dialog = Dialog::builder(parent, title).build();
    let form = Form::new(dialog);
    let boxes: Vec<CheckBox> = rows
        .iter()
        .map(|row| {
            // An ampersand in a name is not an access key.
            let check = form.check_box(&row.label.replace('&', "&&"));
            check.set_value(row.ticked);
            check.enable(!row.fixed);
            check
        })
        .collect();
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, tr!("OK"));
    add_ok_cancel_footer(form.sizer(), ok, cancel);
    dialog.set_sizer_and_fit(form.sizer(), true);
    dialog.centre();
    if let Some(first) = boxes.iter().find(|b| b.is_enabled()) {
        first.set_focus();
    }
    let accepted = dialog.show_modal() == ID_OK;
    let ticked = boxes.iter().map(CheckBox::get_value).collect();
    dialog.destroy();
    accepted.then_some(ticked)
}
