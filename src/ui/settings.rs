//! The questions at first run, and the preferences.

use std::cell::RefCell;
use std::rc::Rc;

use quiet_list::{QuietList, Select};
use wx_utils::form::Form;
use wx_utils::{add_ok_cancel_footer, build_ok_cancel_buttons};
use wxdragon::prelude::*;

use super::dialogs::message;
use super::hotkeys::Hotkeys;
use crate::autostart;
use crate::config::Config;
use crate::i18n::{Language, Marked};
use crate::player::output_devices;
use crate::rows::{self, Details};

const TRAY_LABEL: Marked = if cfg!(windows) {
    mark!("Keep &running in the notification area when the window is closed or minimized")
} else {
    mark!("Keep &running in the menu bar when the window is closed or minimized")
};
const HOTKEYS_LABEL: Marked =
    mark!("Use &global hotkeys, which control the music from any program");
const START_LABEL: Marked = if cfg!(windows) {
    mark!("&Start Monsun when I sign in to Windows")
} else {
    mark!("&Start Monsun when I log in")
};
const HERE_LABEL: Marked = mark!("Use this &computer as a player");
const NAME_LABEL: Marked = mark!("Player &name:");

fn save_autostart(parent: &dyn WxWidget, wanted: bool) {
    if wanted != autostart::is_enabled()
        && let Err(e) = autostart::set_enabled(wanted)
    {
        message(parent, format!("{e:#}"), crate::APP_NAME);
    }
}

fn keep_name(config: &mut Config, typed: &str) {
    let typed = typed.trim();
    config.player_name = if typed.is_empty() {
        crate::config::default_player_name()
    } else {
        typed.to_owned()
    };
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
        let mut rows = vec![
            if cfg!(windows) {
                tr!("Windows' default device")
            } else {
                tr!("The system's default device")
            }
            .to_owned(),
        ];
        rows.extend(devices.iter().map(|d| d.name.clone()));
        let mut ids: Vec<Option<String>> = vec![None];
        ids.extend(devices.into_iter().map(|d| Some(d.id)));
        if config.output_device.is_some() && !ids.contains(&config.output_device) {
            rows.push(tr!("The device chosen before, not connected").into());
            ids.push(config.output_device.clone());
        }
        let current = ids
            .iter()
            .position(|id| *id == config.output_device)
            .unwrap_or(0);
        let choice = form.labeled(tr!("Sound &output:"), |p| {
            Choice::builder(p)
                .with_choices(rows)
                .with_selection(Some(current as u32))
                .build()
        });
        Self { choice, ids }
    }

    fn chosen(&self) -> Option<String> {
        self.choice
            .get_selection()
            .and_then(|i| self.ids.get(i as usize).cloned())
            .flatten()
    }
}

/// The details rows of music have, to show, hide and put in order.
struct DetailList {
    list: QuietList<&'static str>,
    details: RefCell<Details>,
    say: Box<dyn Fn(&str)>,
}

impl DetailList {
    fn new(
        form: &Form<Panel>,
        panel: &Panel,
        details: &Details,
        say: impl Fn(&str) + 'static,
    ) -> Rc<Self> {
        let label = StaticText::builder(panel)
            .with_label(tr!("Details after the &name:"))
            .build();
        let list = QuietList::new(panel, tr!("Details after the name"));
        let gap = wx_utils::dialog_padding(panel);
        let sizer = form.sizer();
        sizer.add(
            &label,
            0,
            SizerFlag::Left | SizerFlag::Right | SizerFlag::Top,
            gap,
        );
        sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, gap);
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        let button = |label: &str| {
            let button = Button::builder(panel).with_label(label).build();
            row.add(&button, 0, SizerFlag::Right, gap);
            button
        };
        let toggle = button(tr!("&Show or hide"));
        let up = button(tr!("Move &up"));
        let down = button(tr!("Move &down"));
        let reset = button(tr!("&Reset"));
        sizer.add_sizer(
            &row,
            0,
            SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom,
            gap,
        );

        let this = Rc::new(Self {
            list,
            details: RefCell::new(details.clone()),
            say: Box::new(say),
        });
        this.show(Select::Start);
        let weak = Rc::downgrade(&this);
        let run = move |act: fn(&Self)| {
            let weak = weak.clone();
            move || {
                if let Some(this) = weak.upgrade() {
                    act(&this);
                }
            }
        };
        let click = |button: &Button, act: fn(&Self)| {
            let act = run(act);
            button.on_click(move |_| act());
        };
        click(&toggle, Self::toggle);
        click(&up, |this| this.shift(-1));
        click(&down, |this| this.shift(1));
        click(&reset, |this| {
            this.details.replace(Details::default());
            this.show(Select::Start);
            (this.say)(tr!("Reset"));
        });
        this.list.on_space(run(Self::toggle));
        this.list.on_activate(run(Self::toggle));
        let (up, down) = (run(|this| this.shift(-1)), run(|this| this.shift(1)));
        this.list.on_key_down(move |event| {
            let WindowEventData::Keyboard(key) = event else {
                return false;
            };
            if !key.alt_down() || key.control_down() || key.shift_down() {
                return false;
            }
            match key.get_key_code() {
                Some(WXK_UP) => up(),
                Some(WXK_DOWN) => down(),
                _ => return false,
            }
            true
        });
        this
    }

    fn show(&self, select: Select<&'static str>) {
        let row = |c: &rows::Choice| {
            let state = if c.shown { tr!("shown") } else { tr!("hidden") };
            (c.detail.name(), format!("{}: {state}", c.detail.name()))
        };
        let rows = self.details.borrow().0.iter().map(row).collect();
        self.list.update_labelled(rows, select);
    }

    fn toggle(&self) {
        let Some(row) = self.list.selected_index() else {
            return;
        };
        let shown = {
            let choice = &mut self.details.borrow_mut().0[row];
            choice.shown = !choice.shown;
            choice.shown
        };
        self.show(Select::Keep);
        (self.say)(if shown { tr!("Shown") } else { tr!("Hidden") });
    }

    fn shift(&self, by: isize) {
        let Some(row) = self.list.selected_index() else {
            return;
        };
        let to = row
            .checked_add_signed(by)
            .filter(|to| *to < self.list.len());
        let Some(to) = to else {
            return (self.say)(tr!("Cannot move further"));
        };
        self.details.borrow_mut().0.swap(row, to);
        self.show(Select::Keep);
        (self.say)(&tr!("Moved to {place}", place = to + 1));
    }

    fn chosen(&self) -> Details {
        self.details.borrow().clone()
    }
}

/// Asked once, after the first sign-in. Cancelling keeps the defaults.
pub fn first_run(parent: &Frame, config: &mut Config) {
    let dialog = Dialog::builder(parent, tr!("Welcome to Monsun")).build();
    let form = Form::new(dialog);
    let here = form.check_box(HERE_LABEL.text());
    here.set_value(config.player_enabled);
    let name = form.labeled(NAME_LABEL.text(), |p| {
        TextCtrl::builder(p).with_value(&config.player_name).build()
    });
    let device = Device::new(&form, config);
    let output = device.choice;
    let start = form.check_box(START_LABEL.text());
    start.set_value(autostart::is_enabled());
    let tray = form.check_box(TRAY_LABEL.text());
    tray.set_value(config.keep_in_tray);
    let hotkeys = form.check_box(HOTKEYS_LABEL.text());
    hotkeys.set_value(config.global_hotkeys);
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, tr!("&Finish"));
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
        config.global_hotkeys = hotkeys.get_value();
        save_autostart(&dialog, start.get_value());
    }
    dialog.destroy();
}

/// Shows the preferences and returns whether they're to be kept. `edit_hotkeys` lets the user
/// change the hotkeys, over the dialog it's given. `say` speaks through the screen reader.
pub fn show(
    parent: &Frame,
    config: &mut Config,
    edit_hotkeys: impl Fn(&Dialog, &Hotkeys) -> Option<Hotkeys> + Clone + 'static,
    say: impl Fn(&str) + 'static,
) -> bool {
    let dialog = Dialog::builder(parent, tr!("Preferences")).build();
    // Not the name every dialog has: see `dialogs::shortcuts`.
    dialog.set_name("preferences");
    let tabs = Notebook::builder(&dialog).build();
    let tab = |title: &str| {
        let panel = Panel::builder(&tabs)
            .with_style(PanelStyle::TabTraversal)
            .build();
        (Form::new(panel), panel, title.to_owned())
    };
    let add = |(form, panel, title): (Form<Panel>, Panel, String)| {
        panel.set_sizer_and_fit(form.sizer(), true);
        tabs.add_page(&panel, &title, false, None);
    };
    let spin = |form: &Form<Panel>, label: &str, min: i32, max: i32, value: i32| {
        form.labeled(label, |p| {
            SpinCtrl::builder(p)
                .with_min_value(min)
                .with_max_value(max)
                .with_initial_value(value)
                .build()
        })
    };

    let general = tab(tr!("General"));
    let languages = Language::ALL.map(|l| Some(l.id()));
    let mut names = vec![tr!("The system's language").to_owned()];
    names.extend(Language::ALL.map(|l| l.name().to_owned()));
    let chosen = languages
        .iter()
        .position(|id| *id == config.language.as_deref())
        .map_or(0, |i| i + 1);
    let language = general.0.labeled(tr!("&Language:"), |p| {
        Choice::builder(p)
            .with_choices(names)
            .with_selection(Some(chosen as u32))
            .build()
    });
    let start = general.0.check_box(START_LABEL.text());
    start.set_value(autostart::is_enabled());
    let tray = general.0.check_box(TRAY_LABEL.text());
    tray.set_value(config.keep_in_tray);
    let announce = general
        .0
        .check_box(tr!("Say each new &track on the selected player"));
    announce.set_value(config.announce_tracks);
    let pictures = general.0.check_box(tr!("Show &covers and photos"));
    pictures.set_value(config.pictures);
    let step = spin(
        &general.0,
        tr!("&Volume change for each key press, in percent:"),
        1,
        25,
        config.volume_step.into(),
    );
    let skip = spin(
        &general.0,
        tr!("S&kip back and forward this far, in seconds:"),
        1,
        300,
        config.skip_seconds.into(),
    );
    add(general);

    let lists = tab(tr!("Item details"));
    let details = DetailList::new(&lists.0, &lists.1, &config.details, say);
    add(lists);

    let computer = tab(tr!("This computer"));
    let here = computer.0.check_box(HERE_LABEL.text());
    here.set_value(config.player_enabled);
    let name = computer.0.labeled(NAME_LABEL.text(), |p| {
        TextCtrl::builder(p).with_value(&config.player_name).build()
    });
    let device = Device::new(&computer.0, config);
    let delay_label = tr!("Speaker &delay to make up for, in milliseconds:");
    let delay = spin(
        &computer.0,
        delay_label,
        0,
        5000,
        config.static_delay_ms.into(),
    );
    delay.set_tooltip(tr!("For speakers that play late, such as Bluetooth ones, when playing together with other players"));
    add(computer);

    let hotkeys = Rc::new(RefCell::new(Hotkeys(config.hotkeys.clone())));
    let keys = tab(tr!("Global hotkeys"));
    let use_keys = keys.0.check_box(HOTKEYS_LABEL.text());
    use_keys.set_value(config.global_hotkeys);
    keys.0.add(|p| {
        let text = tr!("One set is for this computer's player, the other for \
                    the player selected in Monsun.");
        let text = StaticText::builder(p).with_label(text).build();
        text.wrap(p.from_dip_int(420));
        text
    });
    let change = keys.0.add(|p| {
        Button::builder(p)
            .with_label(tr!("Change &hotkeys…"))
            .build()
    });
    change.enable(config.global_hotkeys);
    use_keys.on_toggled(move |_| change.enable(use_keys.get_value()));
    let edited = Rc::clone(&hotkeys);
    change.on_click(move |_| {
        let current = edited.borrow().clone();
        if let Some(changed) = edit_hotkeys(&dialog, &current) {
            edited.replace(changed);
        }
    });
    add(keys);

    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    sizer.add(
        &tabs,
        1,
        SizerFlag::Expand | SizerFlag::All,
        wx_utils::dialog_padding(&dialog),
    );
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, tr!("OK"));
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
        let mut later = Vec::new();
        let language = language
            .get_selection()
            .and_then(|row| *languages.get((row as usize).checked_sub(1)?)?);
        if config.language.as_deref() != language {
            config.language = language.map(str::to_owned);
            later.push(tr!("The language changes the next time you start Monsun."));
        }
        if config.pictures != pictures.get_value() {
            config.pictures = pictures.get_value();
            later.push(if config.pictures {
                tr!("Covers and photos come back the next time you start Monsun.")
            } else {
                tr!("Covers and photos go the next time you start Monsun.")
            });
        }
        if !later.is_empty() {
            message(&dialog, later.join("\n"), crate::APP_NAME);
        }
        config.player_enabled = here.get_value();
        keep_name(config, &name.get_value());
        config.output_device = device.chosen();
        config.static_delay_ms = delay.value().clamp(0, 5000) as u16;
        config.announce_tracks = announce.get_value();
        config.keep_in_tray = tray.get_value();
        config.details = details.chosen();
        config.volume_step = step.value().clamp(1, 25) as u8;
        config.skip_seconds = skip.value().clamp(1, 300) as u16;
        config.global_hotkeys = use_keys.get_value();
        config.hotkeys = hotkeys.borrow().0.clone();
        save_autostart(&dialog, start.get_value());
    }
    dialog.destroy();
    accepted
}
