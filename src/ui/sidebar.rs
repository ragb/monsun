//! The search field and the places music is in, beside whatever is open.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::time::Duration;

use wx_utils::tasks::{sleep, spawn_for};
use wxdragon::DataViewTreeCtrlStyle;
use wxdragon::prelude::*;

use super::group::tab;
use super::music::SEARCH_KINDS;
use super::{App, MUSIC};
use crate::library::{self, Source};
use crate::model::{Item, MediaType};
use crate::platform;

/// How long the user rests on a place before it opens, so that going past the others is free.
const SETTLE: Duration = Duration::from_millis(250);

/// The tree: wxWidgets' own, or its data view where that's the system's.
#[derive(Clone, Copy)]
enum Tree {
    Plain(TreeCtrl),
    Data(DataViewTreeCtrl),
}

/// An item of the tree. A data view's is known by its ID, as its items can't be copied.
#[derive(Clone)]
enum Node {
    Plain(TreeItemId),
    Data(usize),
}

/// Somewhere the tree leads to.
#[derive(Clone)]
struct Place {
    title: String,
    source: Source,
    node: Node,
}

pub struct Sidebar {
    pub panel: Panel,
    pub search: TextCtrl,
    pub kind: Choice,
    tree: Tree,
    places: RefCell<Vec<Place>>,
    /// Where the playlists go.
    playlists: Node,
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

impl Tree {
    fn new(parent: &Panel) -> Self {
        if !platform::DATA_VIEWS {
            let style = TreeCtrlStyle::HasButtons
                | TreeCtrlStyle::LinesAtRoot
                | TreeCtrlStyle::NoLines
                | TreeCtrlStyle::Single
                | TreeCtrlStyle::HideRoot;
            return Self::Plain(TreeCtrl::builder(parent).with_style(style).build());
        }
        let tree = DataViewTreeCtrl::builder(parent)
            // wxWidgets' usual style for it, which wxDragon leaves out.
            .with_style(DataViewTreeCtrlStyle::from_bits_retain(
                DataViewStyle::NoHeader.bits(),
            ))
            .build();
        platform::read_only(&tree);
        // wxWidgets' own takes its name from the label before it, and this one doesn't.
        platform::name(&tree, tr!("Your library"), false);
        Self::Data(tree)
    }

    fn widget(&self) -> &dyn WxWidget {
        match self {
            Self::Plain(tree) => tree,
            Self::Data(tree) => tree,
        }
    }

    fn add_to(&self, sizer: &BoxSizer, flags: SizerFlag, gap: i32) {
        match self {
            Self::Plain(tree) => sizer.add(tree, 1, flags, gap),
            Self::Data(tree) => sizer.add(tree, 1, flags, gap),
        };
    }

    fn root(&self) -> Node {
        match self {
            Self::Plain(tree) => {
                Node::Plain(tree.add_root("", None, None).expect("the tree is new"))
            }
            // A data view's top items are under the invalid one.
            Self::Data(_) => Node::Data(0),
        }
    }

    /// `container` for an item that can have others under it.
    fn append(&self, parent: &Node, title: &str, container: bool) -> Option<Node> {
        match (self, parent) {
            (Self::Plain(tree), Node::Plain(parent)) => {
                tree.append_item(parent, title, None, None).map(Node::Plain)
            }
            (Self::Data(tree), Node::Data(_)) => {
                let parent = Self::item(parent)?;
                let item = if container {
                    tree.append_container(&parent, title, -1, -1)
                } else {
                    tree.append_item(&parent, title, -1)
                };
                Some(Node::Data(item.get_id::<c_void>()? as usize))
            }
            _ => None,
        }
    }

    /// The data view's item `node` stands for.
    fn item(node: &Node) -> Option<DataViewItem> {
        match node {
            // SAFETY: the ID of an item of the tree that is still there, or the invalid one.
            Node::Data(id) => Some(unsafe { DataViewItem::from_id_ptr(*id as *const c_void) }),
            Node::Plain(_) => None,
        }
    }

    fn select(&self, node: &Node) {
        match (self, node) {
            (Self::Plain(tree), Node::Plain(node)) => tree.select_item(node),
            (Self::Data(tree), Node::Data(_)) => {
                if let Some(item) = Self::item(node) {
                    tree.select(&item);
                    tree.ensure_visible(&item);
                }
            }
            _ => {}
        }
    }

    fn selected(&self) -> Option<Node> {
        match self {
            Self::Plain(tree) => tree.get_selection().map(Node::Plain),
            Self::Data(tree) => {
                let id = tree.get_selection()?.get_id::<c_void>()? as usize;
                Some(Node::Data(id))
            }
        }
    }

    fn is_selected(&self, node: &Node) -> bool {
        match (self, node) {
            (Self::Plain(tree), Node::Plain(node)) => tree.is_selected(node),
            (Self::Data(_), Node::Data(id)) => {
                matches!(self.selected(), Some(Node::Data(selected)) if selected == *id)
            }
            _ => false,
        }
    }

    fn is_expanded(&self, node: &Node) -> bool {
        match (self, node) {
            (Self::Plain(tree), Node::Plain(node)) => tree.is_expanded(node),
            (Self::Data(tree), Node::Data(_)) => {
                Self::item(node).is_some_and(|item| tree.is_expanded(&item))
            }
            _ => false,
        }
    }

    fn expand(&self, node: &Node) {
        match (self, node) {
            (Self::Plain(tree), Node::Plain(node)) => tree.expand(node),
            (Self::Data(tree), Node::Data(_)) => {
                if let Some(item) = Self::item(node) {
                    tree.expand(&item);
                }
            }
            _ => {}
        }
    }

    fn delete_children(&self, node: &Node) {
        match (self, node) {
            (Self::Plain(tree), Node::Plain(node)) => tree.delete_children(node),
            (Self::Data(tree), Node::Data(_)) => {
                if let Some(item) = Self::item(node) {
                    tree.delete_children(&item);
                }
            }
            _ => {}
        }
    }

    fn has_focus(&self) -> bool {
        // A data view's focus is on the table inside it.
        platform::has_focus_within(self.widget().get_handle())
    }

    fn on_selection_changed(&self, act: impl Fn() + 'static) {
        match self {
            Self::Plain(tree) => {
                tree.on_selection_changed(move |_| act());
            }
            Self::Data(tree) => {
                tree.on_selection_changed(move |_| act());
            }
        }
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
        let tree = Tree::new(&panel);
        tree.add_to(&sizer, around, gap);
        panel.set_sizer(sizer, true);

        let mut places = Vec::new();
        let mut add = |parent: &Node, title: &str, source| {
            let container = matches!(
                source,
                Source::Library {
                    kind: MediaType::Playlist,
                    ..
                }
            );
            let node = tree
                .append(parent, title, container)
                .expect("the tree takes items");
            places.push(Place {
                title: title.to_owned(),
                source,
                node: node.clone(),
            });
            node
        };
        let root = tree.root();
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
        bar.tree.on_selection_changed(move || {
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
        self.tree.widget().set_focus();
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
            self.quietly(|| self.tree.select(&place.node));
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
                self.tree.select(&self.playlists);
            }
            let mut places = self.places.borrow_mut();
            places.retain(|p| !matches!(p.source, Source::Inside(_)));
            self.tree.delete_children(&self.playlists);
            for playlist in playlists {
                let title = playlist.title();
                let node = self.tree.append(&self.playlists, &title, false);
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
