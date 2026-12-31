//! The search field and the places music is in, beside whatever is open.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use wx_utils::tasks::{sleep, spawn_for};
use wxdragon::prelude::*;

use super::group::tab;
use super::music::SEARCH_KINDS;
use super::{App, MUSIC};
use crate::library::{self, Source};
use crate::model::{Item, MediaType};

/// How long the user rests on a place before it opens, so that going past the others is free.
const SETTLE: Duration = Duration::from_millis(250);

/// Somewhere the tree leads to.
#[derive(Clone)]
struct Place {
    title: String,
    source: Source,
    node: TreeItemId,
}

pub struct Sidebar {
    pub panel: Panel,
    pub search: TextCtrl,
    pub kind: Choice,
    tree: TreeCtrl,
    places: RefCell<Vec<Place>>,
    /// Where the playlists go.
    playlists: TreeItemId,
    shown: RefCell<Vec<(String, String)>>,
    /// While the app moves the selection rather than the user.
    quiet: Cell<bool>,
    moves: Cell<u64>,
    /// Whether the user went to a place that isn't open yet.
    moved: Cell<bool>,
}

fn same(a: &Source, b: &Source) -> bool {
    match (a, b) {
        (Source::Inside(a), Source::Inside(b)) => a.uri == b.uri,
        _ => a == b,
    }
}

impl Sidebar {
    pub fn new(parent: &impl WxWidget) -> Self {
        let panel = Panel::builder(parent).build();
        let gap = panel.from_dip_int(6);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let label = |text: &str| {
            let label = StaticText::builder(&panel).with_label(text).build();
            let around = SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top;
            sizer.add(&label, 0, around, gap);
        };
        let around = SizerFlag::Expand | SizerFlag::All;
        label(tr!("&Search for:"));
        let search = TextCtrl::builder(&panel)
            .with_style(TextCtrlStyle::ProcessEnter)
            .build();
        sizer.add(&search, 0, around, gap);
        label(tr!("&Kind:"));
        let kinds = SEARCH_KINDS.iter().map(|(name, _)| name.text().to_owned());
        let kind = Choice::builder(&panel)
            .with_choices(kinds.collect())
            .with_selection(Some(0))
            .build();
        sizer.add(&kind, 0, around, gap);
        label(tr!("Your library"));
        let tree = TreeCtrl::builder(&panel)
            .with_style(
                TreeCtrlStyle::HasButtons
                    | TreeCtrlStyle::LinesAtRoot
                    | TreeCtrlStyle::NoLines
                    | TreeCtrlStyle::Single
                    | TreeCtrlStyle::HideRoot,
            )
            .build();
        sizer.add(&tree, 1, around, gap);
        panel.set_sizer(sizer, true);

        let mut places = Vec::new();
        let mut add = |parent: &TreeItemId, title: &str, source| {
            let node = tree
                .append_item(parent, title, None, None)
                .expect("the tree takes items");
            places.push(Place {
                title: title.to_owned(),
                source,
                node: node.clone(),
            });
            node
        };
        let root = tree.add_root("", None, None).expect("the tree is new");
        add(&root, super::music::HOME_TITLE.text(), Source::Home);
        add(&root, tr!("Recommendations"), Source::Discover);
        for (title, source) in library::library() {
            add(&root, title, source);
        }
        let all = Source::Library {
            kind: MediaType::Playlist,
            favorites: false,
        };
        let playlists = add(&root, tr!("Playlists"), all);
        add(&root, tr!("Browse music providers"), Source::Browse(None));
        Self {
            panel,
            search,
            kind,
            tree,
            places: RefCell::new(places),
            playlists,
            shown: RefCell::default(),
            quiet: Cell::new(false),
            moves: Cell::new(0),
            moved: Cell::new(false),
        }
    }

    pub fn bind(app: &Rc<App>) {
        let bar = &app.sidebar;
        let weak = Rc::downgrade(app);
        bar.search.on_text_enter(move |_| {
            if let Some(app) = weak.upgrade() {
                app.search();
            }
        });
        let weak = Rc::downgrade(app);
        bar.tree.on_selection_changed(move |_| {
            if let Some(app) = weak.upgrade().filter(|app| !app.sidebar.quiet.get()) {
                app.open_place_soon();
            }
        });
        let weak = Rc::downgrade(app);
        bar.panel.on_char_hook(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), &event) else {
                return;
            };
            let bar = &app.sidebar;
            let on_tree = bar.tree.has_focus();
            let code = key.get_key_code();
            let plain = !key.control_down() && !key.alt_down() && !key.shift_down();
            let enter = plain && matches!(code, Some(WXK_RETURN | WXK_NUMPAD_ENTER));
            let done = if on_tree && (enter || tab(key) == Some(true)) {
                // `Tab` on the way round leaves the page as it is.
                if enter || bar.moved.get() {
                    app.open_place();
                }
                app.focus_list();
                true
            } else if on_tree && plain && code == Some(WXK_BACK) {
                app.go_back();
                true
            } else if !on_tree && code == Some(WXK_ESCAPE) {
                app.focus_list();
                true
            } else {
                false
            };
            event.skip(!done);
        });
    }

    pub fn has_focus(&self) -> bool {
        crate::platform::has_focus_within(self.panel.get_handle())
    }

    pub fn on_tree(&self) -> bool {
        self.tree.has_focus()
    }

    pub fn set_focus(&self) {
        self.tree.set_focus();
    }

    fn quietly(&self, act: impl FnOnce()) {
        let before = self.quiet.replace(true);
        act();
        self.quiet.set(before);
    }

    /// Goes to the place that `source` is, if it's one.
    pub fn select(&self, source: &Source) {
        let places = self.places.borrow();
        if let Some(place) = places.iter().find(|p| same(&p.source, source))
            && !self.tree.is_selected(&place.node)
        {
            self.quietly(|| self.tree.select_item(&place.node));
        }
    }

    fn selected(&self) -> Option<Place> {
        let places = self.places.borrow();
        let place = places.iter().find(|p| self.tree.is_selected(&p.node));
        place.cloned()
    }

    /// Puts `playlists` under theirs, if they aren't the same as before.
    pub fn show_playlists(&self, playlists: Vec<Item>) {
        let names: Vec<_> = playlists
            .iter()
            .map(|p| (p.uri.clone(), p.title()))
            .collect();
        if *self.shown.borrow() == names {
            return;
        }
        self.shown.replace(names);
        let was = self.selected();
        self.quietly(|| {
            let open = self.tree.is_expanded(&self.playlists);
            if was
                .as_ref()
                .is_some_and(|p| matches!(p.source, Source::Inside(_)))
            {
                self.tree.select_item(&self.playlists);
            }
            let mut places = self.places.borrow_mut();
            places.retain(|p| !matches!(p.source, Source::Inside(_)));
            self.tree.delete_children(&self.playlists);
            for playlist in playlists {
                let title = playlist.title();
                let node = self.tree.append_item(&self.playlists, &title, None, None);
                if let Some(node) = node {
                    let source = Source::Inside(Box::new(playlist));
                    places.push(Place {
                        title,
                        source,
                        node,
                    });
                }
            }
            if open {
                self.tree.expand(&self.playlists);
            }
        });
        if let Some(place) = was {
            self.select(&place.source);
        }
    }
}

impl App {
    fn open_place_soon(self: &Rc<Self>) {
        let this = self.sidebar.moves.get() + 1;
        self.sidebar.moves.set(this);
        self.sidebar.moved.set(true);
        let weak = Rc::downgrade(self);
        spawn_for(&self.frame, async move {
            sleep(SETTLE).await;
            if let Some(app) = weak.upgrade().filter(|app| app.sidebar.moves.get() == this) {
                app.open_place();
            }
        });
    }

    /// Opens the place the user is on in the tree, unless it's open.
    fn open_place(self: &Rc<Self>) {
        self.sidebar.moves.set(self.sidebar.moves.get() + 1);
        self.sidebar.moved.set(false);
        let Some(place) = self.sidebar.selected() else {
            return;
        };
        // The focus stays where the user is.
        self.pages.show(MUSIC, || {});
        self.open_root(place.source, &place.title);
    }

    pub fn refresh_playlists(self: &Rc<Self>) {
        let Some(client) = self.client() else {
            return self.sidebar.show_playlists(Vec::new());
        };
        self.work(
            async move { library::playlists(&client).await },
            |app, playlists| match playlists {
                Ok(playlists) => app.sidebar.show_playlists(playlists),
                Err(e) => tracing::warn!("cannot read the playlists: {e}"),
            },
        );
    }
}
