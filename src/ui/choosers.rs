//! Small dialogs that ask which: players to group, a playlist, a player.

use wx_utils::form::Form;
use wx_utils::{add_ok_cancel_footer, build_ok_cancel_buttons};
use wxdragon::prelude::*;

use crate::model::{Fade, FadeLength};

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

/// What was chosen in the crossfade settings. There's no length if it wasn't asked.
pub struct Crossfade {
    pub fade: Fade,
    pub seconds: Option<i32>,
}

/// Asks how the player called `name` fades, among `fades`, and how long a standard fade is on every
/// player. `global` is what the server does for players that don't choose, if known.
pub fn crossfade(
    parent: &Frame,
    name: &str,
    fades: &[Fade],
    now: Fade,
    global: Option<Fade>,
    length: Option<FadeLength>,
) -> Option<Crossfade> {
    let words = |fade: &Fade| match (fade, global) {
        (Fade::Standard, _) => tr!("Standard: one fades out as the next fades in"),
        (Fade::Smart, _) => tr!("Smart: follows the beat of the music"),
        (Fade::Global, Some(Fade::Standard)) => tr!("The server's choice: standard"),
        (Fade::Global, Some(Fade::Smart)) => tr!("The server's choice: smart"),
        (Fade::Global, _) => tr!("The server's choice"),
    };
    let dialog = Dialog::builder(parent, tr!("Crossfade settings")).build();
    let form = Form::new(dialog);
    // An ampersand in a name is not an access key.
    let label = tr!("&Fade on {name}:", name = name.replace('&', "&&"));
    let choice = form.labeled(&label, |p| {
        Choice::builder(p)
            .with_choices(fades.iter().map(|f| words(f).to_owned()).collect())
            .with_selection(fades.iter().position(|f| *f == now).map(|i| i as u32))
            .build()
    });
    let spin = length.map(|length| {
        let label = tr!("&Length of a standard fade, on every player, in seconds:");
        form.labeled(label, |p| {
            SpinCtrl::builder(p)
                .with_min_value(length.min)
                .with_max_value(length.max)
                .with_initial_value(length.seconds)
                .build()
        })
    });
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, tr!("OK"));
    add_ok_cancel_footer(form.sizer(), ok, cancel);
    dialog.set_sizer_and_fit(form.sizer(), true);
    dialog.centre();
    choice.set_focus();
    let accepted = dialog.show_modal() == ID_OK;
    let fade = choice
        .get_selection()
        .and_then(|i| fades.get(i as usize).copied());
    let seconds = spin
        .zip(length)
        .map(|(spin, length)| spin.value().clamp(length.min, length.max));
    dialog.destroy();
    fade.filter(|_| accepted)
        .map(|fade| Crossfade { fade, seconds })
}
