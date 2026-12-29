//! The questions at first run, and the settings.

use wx_utils::form::Form;
use wx_utils::{add_ok_cancel_footer, build_ok_cancel_buttons};
use wxdragon::prelude::*;

use super::dialogs::message;
use crate::autostart;
use crate::config::Config;
use crate::player::output_devices;

const TRAY_LABEL: &str = "&Keep running in the notification area when the window is closed or minimized";
const START_LABEL: &str = "&Start Monsun when I sign in to Windows";
const HERE_LABEL: &str = "Use this &computer as a player";
const NAME_LABEL: &str = "Player &name:";

fn save_autostart(parent: &dyn WxWidget, wanted: bool) {
    if wanted != autostart::is_enabled()
        && let Err(e) = autostart::set_enabled(wanted)
    {
        message(parent, format!("{e:#}"), crate::APP_NAME);
    }
}

fn keep_name(config: &mut Config, typed: &str) {
    let typed = typed.trim();
    config.player_name = if typed.is_empty() { crate::config::default_player_name() } else { typed.to_owned() };
}

/// Asked once, after the first sign-in. Cancelling keeps the defaults.
pub fn first_run(parent: &Frame, config: &mut Config) {
    let dialog = Dialog::builder(parent, "Welcome to Monsun").build();
    let form = Form::new(dialog);
    let here = form.check_box(HERE_LABEL);
    here.set_value(config.player_enabled);
    let name = form.labeled(NAME_LABEL, |p| TextCtrl::builder(p).with_value(&config.player_name).build());
    let start = form.check_box(START_LABEL);
    start.set_value(autostart::is_enabled());
    let tray = form.check_box(TRAY_LABEL);
    tray.set_value(config.keep_in_tray);
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, "&Finish");
    add_ok_cancel_footer(form.sizer(), ok, cancel);
    dialog.set_sizer_and_fit(form.sizer(), true);
    dialog.centre();
    here.on_toggled(move |_| name.enable(here.get_value()));
    here.set_focus();
    if dialog.show_modal() == ID_OK {
        config.player_enabled = here.get_value();
        keep_name(config, &name.get_value());
        config.keep_in_tray = tray.get_value();
        save_autostart(&dialog, start.get_value());
    }
    dialog.destroy();
}

/// Shows the settings and returns whether they were changed.
pub fn show(parent: &Frame, config: &mut Config) -> bool {
    let dialog = Dialog::builder(parent, "Settings").build();
    let form = Form::new(dialog);
    let here = form.check_box(HERE_LABEL);
    here.set_value(config.player_enabled);
    let name = form.labeled(NAME_LABEL, |p| TextCtrl::builder(p).with_value(&config.player_name).build());

    // The first row follows Windows; a chosen device that's unplugged keeps its row.
    let devices = output_devices();
    let mut rows = vec!["Windows' default device".to_owned()];
    rows.extend(devices.iter().map(|d| d.name.clone()));
    let mut ids: Vec<Option<String>> = vec![None];
    ids.extend(devices.into_iter().map(|d| Some(d.id)));
    if config.output_device.is_some() && !ids.contains(&config.output_device) {
        rows.push("The device chosen before, not connected".into());
        ids.push(config.output_device.clone());
    }
    let current = ids.iter().position(|id| *id == config.output_device).unwrap_or(0);
    let device = form.labeled("&Play through:", |p| {
        Choice::builder(p).with_choices(rows).with_selection(Some(current as u32)).build()
    });
    let delay = form.labeled("Speaker &delay to make up for, in milliseconds:", |p| {
        SpinCtrl::builder(p)
            .with_min_value(0)
            .with_max_value(5000)
            .with_initial_value(i32::from(config.static_delay_ms))
            .build()
    });
    delay.set_tooltip("For speakers that play late, such as Bluetooth ones, when playing together with other players");
    let announce = form.check_box("Say each new &track on the selected player");
    announce.set_value(config.announce_tracks);
    let start = form.check_box(START_LABEL);
    start.set_value(autostart::is_enabled());
    let tray = form.check_box(TRAY_LABEL);
    tray.set_value(config.keep_in_tray);
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, "OK");
    add_ok_cancel_footer(form.sizer(), ok, cancel);
    dialog.set_sizer_and_fit(form.sizer(), true);
    dialog.centre();

    let show_fields = move || {
        let on = here.get_value();
        name.enable(on);
        device.enable(on);
        delay.enable(on);
    };
    show_fields();
    here.on_toggled(move |_| show_fields());
    here.set_focus();
    let accepted = dialog.show_modal() == ID_OK;
    if accepted {
        config.player_enabled = here.get_value();
        keep_name(config, &name.get_value());
        config.output_device = device.get_selection().and_then(|i| ids.get(i as usize).cloned()).flatten();
        config.static_delay_ms = delay.value().clamp(0, 5000) as u16;
        config.announce_tracks = announce.get_value();
        config.keep_in_tray = tray.get_value();
        save_autostart(&dialog, start.get_value());
    }
    dialog.destroy();
    accepted
}
