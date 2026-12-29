//! The icon in the menu bar, with the basics in its menu: macOS's own status item rather than
//! wxWidgets' `TaskBarIcon`. That one shows a copy of the menu and deletes it as soon as the menu
//! closes, but AppKit runs the chosen item after that, on the deleted menu, and the app crashes.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSObject, NSString};
use wxdragon::prelude::Id;

use crate::ui::commands as id;

struct Ivars {
    command: Box<dyn Fn(Id)>,
}

define_class!(
    /// Where the menu's items send what was chosen.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(chosen:))]
        fn chosen(&self, item: &NSMenuItem) {
            (self.ivars().command)(item.tag() as Id);
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker, command: Box<dyn Fn(Id)>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { command });
        // SAFETY: NSObject's own initializer.
        unsafe { msg_send![super(this), init] }
    }
}

pub struct Tray {
    item: Retained<NSStatusItem>,
    /// The menu only points to its target, so the target has to live as long.
    _target: Retained<MenuTarget>,
    shown: Cell<bool>,
}

impl Tray {
    /// `command` gets the ID of what was chosen.
    pub fn new(command: impl Fn(Id) + Clone + 'static) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let target = MenuTarget::new(mtm, Box::new(command));
        let menu = NSMenu::new(mtm);
        let entries = [
            (Some(id::SHOW), tr!("Show Monsun")),
            (None, ""),
            (Some(id::PLAY_PAUSE), tr!("Play or pause")),
            (Some(id::NEXT), tr!("Next track")),
            (Some(id::PREVIOUS), tr!("Previous track")),
            (None, ""),
            (Some(id::EXIT), tr!("Quit Monsun")),
        ];
        for (command, title) in entries {
            let Some(command) = command else {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
                continue;
            };
            let chosen: Sel = sel!(chosen:);
            // SAFETY: the target has the action, and lives as long as the menu.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    Some(chosen),
                    &NSString::new(),
                )
            };
            item.setTag(command as isize);
            // SAFETY: as above.
            unsafe { item.setTarget(Some(&target)) };
            menu.addItem(&item);
        }
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        item.setMenu(Some(&menu));
        if let Some(button) = item.button(mtm) {
            let name = NSString::from_str(crate::APP_NAME);
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("music.note"),
                Some(&name),
            );
            match image {
                Some(image) => {
                    image.setTemplate(true);
                    button.setImage(Some(&image));
                }
                None => button.setTitle(&name),
            }
            button.setToolTip(Some(&name));
        }
        Some(Self {
            item,
            _target: target,
            shown: Cell::new(true),
        })
    }

    /// Whether the icon is there. The menu bar is always up, so it is from the start.
    pub fn is_shown(&self) -> bool {
        self.shown.get()
    }

    pub fn show(&self) {}

    /// The hover text, which VoiceOver reads on the icon.
    pub fn set_tooltip(&self, text: &str) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if let Some(button) = self.item.button(mtm) {
            button.setToolTip(Some(&NSString::from_str(text)));
            let label = NSString::from_str(text);
            let label: &AnyObject = &label;
            // SAFETY: NSAccessibility's label, on a view.
            let _: () = unsafe { msg_send![&*button, setAccessibilityLabel: label] };
        }
    }

    /// macOS has no balloons on the menu bar; the window says it when shown.
    pub fn balloon(&self, _text: &str) {}

    pub fn remove(&self) {
        if self.shown.replace(false) {
            NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
        }
    }
}
