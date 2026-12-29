//! The questions at first run, and the preferences.

use std::cell::RefCell;
use std::rc::Rc;

use wx_utils::form::Form;
use wx_utils::{add_ok_cancel_footer, build_ok_cancel_buttons};
use wxdragon::prelude::*;

use super::dialogs::message;
use super::hotkeys::Hotkeys;
use crate::autostart;
use crate::config::Config;
use crate::player::output_devices;

const TRAY_LABEL: &str = "Keep &running in the notification area when the window is closed or minimized";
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

/// The choice of where this computer's player sounds.
struct Device {
    choice: Choice,
    ids: Vec<Option<String>>,
}

impl Device {
    fn new<P: WxWidget + Copy>(form: &Form<P>, config: &Config) -> Self {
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
        let choice = form.labeled("Sound &output:", |p| {
            Choice::builder(p).with_choices(rows).with_selection(Some(current as u32)).build()
        });
        Self { choice, ids }
    }

    fn chosen(&self) -> Option<String> {
        self.choice.get_selection().and_then(|i| self.ids.get(i as usize).cloned()).flatten()
    }
}

/// Asked once, after the first sign-in. Cancelling keeps the defaults.
pub fn first_run(parent: &Frame, config: &mut Config) {
    let dialog = Dialog::builder(parent, "Welcome to Monsun").build();
    let form = Form::new(dialog);
    let here = form.check_box(HERE_LABEL);
    here.set_value(config.player_enabled);
    let name = form.labeled(NAME_LABEL, |p| TextCtrl::builder(p).with_value(&config.player_name).build());
    let device = Device::new(&form, config);
    let output = device.choice;
    let start = form.check_box(START_LABEL);
    start.set_value(autostart::is_enabled());
    let tray = form.check_box(TRAY_LABEL);
    tray.set_value(config.keep_in_tray);
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, "&Finish");
    add_ok_cancel_footer(form.sizer(), ok, cancel);
    dialog.set_sizer_and_fit(form.sizer(), true);
    dialog.centre();
    here.on_toggled(move |_| {
        name.enable(here.get_value());
        output.enable(here.get_value());
    });
    here.set_focus();
    if dialog.show_modal() == ID_OK {
        config.player_enabled = here.get_value();
        keep_name(config, &name.get_value());
        config.output_device = device.chosen();
        config.keep_in_tray = tray.get_value();
        save_autostart(&dialog, start.get_value());
    }
    dialog.destroy();
}

/// Shows the preferences and returns whether they're to be kept. `edit_hotkeys` lets the user
/// change the hotkeys, over the dialog it's given.
pub fn show(
    parent: &Frame,
    config: &mut Config,
    edit_hotkeys: impl Fn(&Dialog, &Hotkeys) -> Option<Hotkeys> + Clone + 'static,
) -> bool {
    let dialog = Dialog::builder(parent, "Preferences").build();
    // Not the name every dialog has: see `dialogs::shortcuts`.
    dialog.set_name("preferences");
    let tabs = Notebook::builder(&dialog).build();
    let tab = |title: &str| {
        let panel = Panel::builder(&tabs).with_style(PanelStyle::TabTraversal).build();
        (Form::new(panel), panel, title.to_owned())
    };
    let add = |(form, panel, title): (Form<Panel>, Panel, String)| {
        panel.set_sizer_and_fit(form.sizer(), true);
        tabs.add_page(&panel, &title, false, None);
    };
    let spin = |form: &Form<Panel>, label: &str, min: i32, max: i32, value: i32| {
        form.labeled(label, |p| {
            SpinCtrl::builder(p).with_min_value(min).with_max_value(max).with_initial_value(value).build()
        })
    };

    let general = tab("General");
    let start = general.0.check_box(START_LABEL);
    start.set_value(autostart::is_enabled());
    let tray = general.0.check_box(TRAY_LABEL);
    tray.set_value(config.keep_in_tray);
    let announce = general.0.check_box("Say each new &track on the selected player");
    announce.set_value(config.announce_tracks);
    let step = spin(&general.0, "&Volume change for each key press, in percent:", 1, 25, config.volume_step.into());
    let skip = spin(&general.0, "S&kip back and forward this far, in seconds:", 1, 300, config.skip_seconds.into());
    add(general);

    let lists = tab("Lists");
    lists.0.add(|p| StaticText::builder(p).with_label("After the name, rows of music say:").build());
    let mut details = config.details.clone();
    let boxes = details.choices().map(|(label, on)| {
        let check = lists.0.check_box(label);
        check.set_value(*on);
        check
    });
    add(lists);

    let computer = tab("This computer");
    let here = computer.0.check_box(HERE_LABEL);
    here.set_value(config.player_enabled);
    let name = computer.0.labeled(NAME_LABEL, |p| TextCtrl::builder(p).with_value(&config.player_name).build());
    let device = Device::new(&computer.0, config);
    let delay_label = "Speaker &delay to make up for, in milliseconds:";
    let delay = spin(&computer.0, delay_label, 0, 5000, config.static_delay_ms.into());
    delay.set_tooltip("For speakers that play late, such as Bluetooth ones, when playing together with other players");
    add(computer);

    let hotkeys = Rc::new(RefCell::new(Hotkeys(config.hotkeys.clone())));
    let keys = tab("Global hotkeys");
    keys.0.add(|p| {
        let text = "Global hotkeys work in every program. One set is for this computer's player, the other for \
                    the player selected in Monsun.";
        let text = StaticText::builder(p).with_label(text).build();
        text.wrap(p.from_dip_int(420));
        text
    });
    let change = keys.0.add(|p| Button::builder(p).with_label("Change &hotkeys…").build());
    let edited = Rc::clone(&hotkeys);
    change.on_click(move |_| {
        let current = edited.borrow().clone();
        if let Some(changed) = edit_hotkeys(&dialog, &current) {
            edited.replace(changed);
        }
    });
    add(keys);

    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    sizer.add(&tabs, 1, SizerFlag::Expand | SizerFlag::All, wx_utils::dialog_padding(&dialog));
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, "OK");
    add_ok_cancel_footer(sizer, ok, cancel);
    dialog.set_sizer_and_fit(sizer, true);
    dialog.centre();

    let output = device.choice;
    let show_fields = move || {
        let on = here.get_value();
        name.enable(on);
        output.enable(on);
        delay.enable(on);
    };
    show_fields();
    here.on_toggled(move |_| show_fields());
    tabs.set_focus();
    let accepted = dialog.show_modal() == ID_OK;
    if accepted {
        config.player_enabled = here.get_value();
        keep_name(config, &name.get_value());
        config.output_device = device.chosen();
        config.static_delay_ms = delay.value().clamp(0, 5000) as u16;
        config.announce_tracks = announce.get_value();
        config.keep_in_tray = tray.get_value();
        for ((_, on), check) in config.details.choices().into_iter().zip(&boxes) {
            *on = check.get_value();
        }
        config.volume_step = step.value().clamp(1, 25) as u8;
        config.skip_seconds = skip.value().clamp(1, 300) as u16;
        config.hotkeys = hotkeys.borrow().0.clone();
        save_autostart(&dialog, start.get_value());
    }
    dialog.destroy();
    accepted
}
