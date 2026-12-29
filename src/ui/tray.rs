//! The icon in the notification area, with the basics in its menu.

#[cfg(target_os = "macos")]
pub use crate::macos::tray::Tray;
#[cfg(windows)]
pub use windows::Tray;

#[cfg(windows)]
mod windows {
    use std::cell::{Cell, RefCell};

    use wxdragon::prelude::*;

    use crate::ui::commands as id;

    const SVG: &[u8] = include_bytes!("../../assets/monsun-small.svg");
    /// Logical size; wx scales it for the screen.
    const SIZE: i32 = 16;

    pub struct Tray {
        icon: TaskBarIcon,
        image: BitmapBundle,
        /// The icon only points to its menu, so the menu has to live as long.
        _menu: RefCell<Menu>,
        shown: Cell<bool>,
    }

    impl Tray {
        /// `command` gets the ID of what was chosen; clicking the icon is [`id::SHOW`].
        pub fn new(command: impl Fn(Id) + Clone + 'static) -> Option<Self> {
            let image = BitmapBundle::from_svg_data(SVG, Size::new(SIZE, SIZE))
                .filter(BitmapBundle::is_ok)?;
            let icon = TaskBarIcon::builder().with_tooltip(crate::APP_NAME).build();
            let mut menu = Menu::builder()
                .append_item(id::SHOW, tr!("&Show Monsun"), "")
                .append_separator()
                .append_item(id::PLAY_PAUSE, tr!("&Play or pause"), "")
                .append_item(id::NEXT, tr!("&Next track"), "")
                .append_item(id::PREVIOUS, tr!("P&revious track"), "")
                .append_separator()
                .append_item(id::EXIT, tr!("E&xit"), "")
                .build();
            icon.set_popup_menu(&mut menu);
            let chosen = command.clone();
            icon.on_menu(move |event| chosen(event.get_id()));
            icon.on_left_up(move |_| command(id::SHOW));
            let tray = Self {
                icon,
                image,
                _menu: RefCell::new(menu),
                shown: Cell::new(false),
            };
            tray.show();
            Some(tray)
        }

        /// Whether the icon is there. It can't be until Windows' taskbar is up, which at sign-in
        /// may take longer than the app; [`Self::show`] tries again.
        pub fn is_shown(&self) -> bool {
            self.shown.get()
        }

        pub fn show(&self) {
            if !self.shown.get() {
                self.shown
                    .set(self.icon.set_icon_bundle(&self.image, crate::APP_NAME));
            }
        }

        /// The hover text, which screen readers read on the icon.
        pub fn set_tooltip(&self, text: &str) {
            if self.shown.get() {
                self.icon.set_icon_bundle(&self.image, text);
            }
        }

        pub fn balloon(&self, text: &str) {
            if self.shown.get() {
                self.icon
                    .show_balloon(crate::APP_NAME, text, 10_000, 0, None);
            }
        }

        /// Takes the icon away. As long as this object is there, shown or not, wx keeps the program running.
        pub fn remove(&self) {
            self.icon.remove_icon();
            self.icon.destroy();
        }
    }
}
