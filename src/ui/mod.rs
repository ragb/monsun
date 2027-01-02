//! The window, made of native controls and lists that screen readers know.
//!
//! - A label is created right before its control: Windows takes the control's
//!   name and the tab order from that.
//! - The window has one list, or the start screen's few short ones, and under it a button that
//!   says what's playing and the ways to the queue and the players. The rest is a key away.
//! - Every command is in the menu bar with its key.
//! - Nothing updates a control the user is on, unless it really changed.

mod about;
mod bar;
mod choosers;
pub(crate) mod commands;
mod covers;
mod dialogs;
mod group;
mod home;
mod hotkeys;
mod list;
pub(crate) mod media;
mod music;
mod pictures;
mod player_bar;
mod players;
mod queue;
mod settings;
mod sidebar;
mod sign_in;
mod speech;
mod translations;

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use sendspin::audio::AppliedControls;
use serde_json::{Value, json};
use wx_utils::shortcuts::KeyChord;
use wx_utils::tasks::{sleep, spawn_for};
use wx_utils::tray::Visibility;
use wx_utils::{post_to_ui, window_geometry};
use wxdragon::prelude::*;

use crate::api::{ApiError, Client, Event, normalize_server_url};
use crate::config::{self, Config};
use crate::i18n;
use crate::instance::{Ask, Instance};
use crate::live::{Changed, Live};
use crate::model::PlayState;
use crate::platform::{self, GlobalHotkeys, Tray};
use crate::player::{self, LocalPlayer, Status};
use crate::rows::Rows;
use crate::secrets;
use crate::session::{Session, Update};
use bar::Bar;
use commands as id;
use hotkeys::{Act, Hotkey, Hotkeys, Target};
use media::MediaKeys;
use music::MusicPage;
use pictures::{Covers, Icon};
use player_bar::PlayerBar;
use players::PlayersPage;
use queue::QueuePage;
use sidebar::Sidebar;
use speech::Speech;

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// Runs `act` on the app, if it's still there.
fn with_app(act: impl FnOnce(&Rc<App>)) {
    // Cloned out first: `act` may open a dialog, and more comes in while it's open.
    if let Some(app) = APP.with(|a| a.borrow().clone()) {
        act(&app);
    }
}

pub fn run(instance: Instance, hidden: bool) -> Result<()> {
    let config = Config::load();
    i18n::start(config.language.as_deref());
    pictures::start(config.pictures);
    wxdragon::main(move |wx| {
        translations::tell_wx();
        wx.set_app_name(crate::APP_NAME);
        wx.set_app_display_name(crate::APP_NAME);
        let app = App::new(config, instance);
        APP.with(|a| *a.borrow_mut() = Some(Rc::clone(&app)));
        app.instance.listen(|ask| {
            if ask == Ask::Exit {
                // Should the window be stuck, the program still ends while the installer waits.
                std::thread::spawn(|| {
                    std::thread::sleep(EXIT_WAIT);
                    tracing::warn!("the window didn't close; quitting anyway");
                    std::process::exit(0);
                });
            }
            post_to_ui(move || {
                with_app(|app| match ask {
                    Ask::Show => app.come_forward(),
                    Ask::Exit => app.exit(),
                });
            });
        });
        app.start(hidden);
    })
    .map_err(|e| anyhow!("cannot start the window: {e}"))
}

/// How long what didn't work stays over the page.
const FAILURE_SHOWN: Duration = Duration::from_secs(10);
/// How long a start in the notification area waits for the icon before showing the window instead.
const TRAY_WAIT: Duration = Duration::from_secs(60);

/// How long the app takes to quit at most when another copy asks, which waits a little longer.
const EXIT_WAIT: Duration = Duration::from_secs(8);

// The pages, as `Pages` numbers them.
const MUSIC: usize = 0;
const QUEUE: usize = 1;
const PLAYERS: usize = 2;

/// The lists that take turns in the window.
struct Pages {
    holder: Panel,
    panels: [Panel; 3],
    open: Cell<usize>,
}

impl Pages {
    fn open(&self) -> usize {
        self.open.get()
    }

    /// Shows `page` and moves the focus with `focus` before the old page goes, so that it's
    /// never on something hidden.
    fn show(&self, page: usize, focus: impl FnOnce()) {
        let old = self.open.replace(page);
        self.panels[page].show(true);
        focus();
        if old != page {
            self.panels[old].show(false);
        }
        self.holder.layout();
    }
}

/// The server the app is signed in to.
struct Account {
    url: url::Url,
    token: String,
}

pub struct App {
    frame: Frame,
    toolbar: ToolBar,
    /// Says that the connection is gone, while it is.
    warning: InfoBar,
    /// Shows what didn't work, for a while.
    failure: InfoBar,
    /// Counts the failures, so the time of one doesn't end the next.
    failures: Cell<u64>,
    sidebar: Sidebar,
    visibility: Rc<Visibility>,
    pages: Pages,
    music: MusicPage,
    queue: QueuePage,
    players: PlayersPage,
    /// How the rows of both are worded.
    rows: Rc<RefCell<Rows>>,
    player_bar: PlayerBar,
    covers: RefCell<Covers>,
    /// The controls in the player window, while it's open.
    bar: RefCell<Option<Rc<Bar>>>,
    /// Counts moves of its sliders, so only the last one is sent.
    slider_moves: Cell<u64>,
    speech: Speech,
    config: RefCell<Config>,
    /// Settings changed since they were last written.
    unsaved: Cell<bool>,
    live: RefCell<Live>,
    account: RefCell<Option<Account>>,
    client: RefCell<Option<Client>>,
    session: RefCell<Option<Session>>,
    /// Numbers the sessions, so that nothing from an old one is taken for the new one's.
    session_number: Cell<u64>,
    local: RefCell<Option<LocalPlayer>>,
    local_status: RefCell<Status>,
    local_number: Cell<u64>,
    /// This computer's Sendspin ID, once there is one.
    client_id: RefCell<Option<String>>,
    /// What happened since the players were asked for, until they are there.
    early_events: RefCell<Option<Vec<Event>>>,
    /// The track last seen on the selected player, to say new ones.
    track: RefCell<Option<String>>,
    hotkeys: RefCell<Option<GlobalHotkeys>>,
    media: RefCell<MediaKeys>,
    /// What this computer's player plays, as the server calls its picture, and the picture.
    media_cover: RefCell<(Option<String>, media::Cover)>,
    tray: RefCell<Option<Tray>>,
    /// When the app started without a window, until its icon shows.
    hidden_since: Cell<Option<Instant>>,
    timer: Timer<Frame>,
    quitting: Cell<bool>,
    /// What makes this the only copy. Told when it's closing, so that a launch then isn't lost.
    instance: Instance,
}

/// Makes the window no narrower than the player bar needs, which is across all of it: with the
/// words on its buttons, in some languages and on some systems, that's more than the usual
/// narrowest window, and the last buttons were cut off.
fn fit_player_bar(frame: &Frame, bar: &Panel) {
    let border = frame.get_size().width - frame.get_client_size().width;
    let needed = bar.get_best_size().width + border;
    let least = frame.get_min_size();
    if needed > least.width {
        frame.set_min_size(Size::new(needed, least.height));
        let now = frame.get_size();
        if now.width < needed {
            frame.set_size(Size::new(needed, now.height));
        }
    }
}

impl App {
    fn new(config: Config, instance: Instance) -> Rc<Self> {
        let frame = Frame::builder().with_title(crate::APP_NAME).build();
        window_geometry::apply_defaults(&frame, Size::new(1100, 780), Size::new(800, 560));
        let rect = config.window.map(|[x, y, w, h]| Rect {
            x,
            y,
            width: w,
            height: h,
        });
        window_geometry::restore(
            &frame,
            window_geometry::WindowGeometry {
                rect,
                maximized: config.maximized,
            },
        );
        platform::set_window_icon(&frame);

        let panel = Panel::builder(&frame).build();
        let rows = Rows {
            details: config.details.clone(),
            ..Rows::default()
        };
        let rows = Rc::new(RefCell::new(rows));
        let split = SplitterWindow::builder(&panel)
            .with_style(SplitterWindowStyle::LiveUpdate)
            .build();
        let sidebar = Sidebar::new(&split);
        let holder = Panel::builder(&split).build();
        let warning = InfoBar::builder(&holder).build();
        warning.add_button(id::RECONNECT, tr!("Reconnect now"));
        let failure = InfoBar::builder(&holder).build();
        let music = MusicPage::new(&holder, Rc::clone(&rows));
        let queue = QueuePage::new(&holder, Rc::clone(&rows));
        let players = PlayersPage::new(&holder);
        queue.panel.show(false);
        players.panel.show(false);
        let pages = Pages {
            holder,
            panels: [music.panel, queue.panel, players.panel],
            open: Cell::new(MUSIC),
        };
        let player_bar = PlayerBar::new(&panel);
        let speech = Speech::new(StaticText::builder(&panel).with_label("").build());
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&warning, 0, SizerFlag::Expand, 0);
        sizer.add(&failure, 0, SizerFlag::Expand, 0);
        for page in &pages.panels {
            sizer.add(page, 1, SizerFlag::Expand, 0);
        }
        holder.set_sizer(sizer, true);
        split.set_minimum_pane_size(panel.from_dip_int(160));
        split.split_vertically(&sidebar.panel, &holder, panel.from_dip_int(230));
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&split, 1, SizerFlag::Expand, 0);
        sizer.add(&player_bar.panel, 0, SizerFlag::Expand, 0);
        panel.set_sizer(sizer, true);
        fit_player_bar(&frame, &player_bar.panel);
        let toolbar = toolbar(&frame);
        frame.set_menu_bar(commands::menu_bar());
        frame
            .create_status_bar(2, 0, -1, "status")
            .set_status_widths(&[-3, -2]);

        let app = Rc::new(Self {
            visibility: Rc::new(Visibility::new(frame)),
            timer: Timer::new(&frame),
            frame,
            toolbar,
            warning,
            failure,
            failures: Cell::new(0),
            sidebar,
            pages,
            music,
            queue,
            players,
            rows,
            player_bar,
            covers: RefCell::default(),
            bar: RefCell::default(),
            slider_moves: Cell::new(0),
            speech,
            config: RefCell::new(config),
            unsaved: Cell::new(false),
            live: RefCell::default(),
            account: RefCell::default(),
            client: RefCell::default(),
            session: RefCell::default(),
            session_number: Cell::new(0),
            local: RefCell::default(),
            local_status: RefCell::new(Status::Stopped),
            local_number: Cell::new(0),
            client_id: RefCell::default(),
            early_events: RefCell::default(),
            track: RefCell::default(),
            hotkeys: RefCell::default(),
            media: RefCell::default(),
            media_cover: RefCell::default(),
            tray: RefCell::default(),
            hidden_since: Cell::new(None),
            quitting: Cell::new(false),
            instance,
        });
        app.bind();
        app
    }

    fn bind(self: &Rc<Self>) {
        MusicPage::bind(self);
        QueuePage::bind(self);
        PlayersPage::bind(self);
        Sidebar::bind(self);
        PlayerBar::bind(self);
        let weak = Rc::downgrade(self);
        // Windows leaves the arrows to the toolbar, but not the way out of it.
        self.toolbar.on_char_hook(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), &event) else {
                return;
            };
            let forward = group::tab(key);
            let leaves = forward.is_some() || key.get_key_code() == Some(WXK_ESCAPE);
            event.skip(!leaves);
            match forward {
                Some(true) => app.sidebar.search.set_focus(),
                Some(false) => app.player_bar.focus_end(),
                None if leaves => app.focus_list(),
                None => {}
            }
        });
        let weak = Rc::downgrade(self);
        self.warning.on_button(move |event| {
            event.skip(false);
            if let Some(app) = weak.upgrade() {
                app.command(id::RECONNECT);
            }
        });
        let weak = Rc::downgrade(self);
        self.failure.on_button(move |event| {
            event.skip(false);
            if let Some(app) = weak.upgrade() {
                app.hide_failure();
            }
        });
        let weak = Rc::downgrade(self);
        self.frame.on_menu(move |event| {
            if let Some(app) = weak.upgrade() {
                app.command(event.get_id());
            }
        });
        // The players menu is about the row the user is on, which moves without the state changing.
        let weak = Rc::downgrade(self);
        self.frame.on_menu_opened(move |event| {
            if let Some(app) = weak.upgrade() {
                app.refresh_menu();
            }
            event.skip(true);
        });
        let weak = Rc::downgrade(self);
        self.frame.on_close(move |event| {
            let Some(app) = weak.upgrade() else { return };
            let WindowEventData::General(close) = &event else {
                return;
            };
            // Windows shutting down can't be put off.
            if app.stays_in_tray() && !app.quitting.get() && close.can_veto() {
                close.veto();
                close.skip(false);
                app.visibility.hide();
                return;
            }
            app.shut_down();
        });
        let minimized = Rc::downgrade(self);
        self.visibility.hide_when_minimized(
            move || minimized.upgrade().is_some_and(|app| app.stays_in_tray()),
            || {},
        );
        let weak = Rc::downgrade(self);
        self.timer.on_tick(move |_| {
            if let Some(app) = weak.upgrade() {
                app.refresh_position();
                app.refresh_player_bar_position();
                app.refresh_now();
                app.refresh_media();
                app.check_tray();
                if app.unsaved.take() {
                    app.save();
                }
            }
        });
        self.timer.start(1000, false);
    }

    fn start(self: &Rc<Self>, hidden: bool) {
        let tray = Tray::new(|command| {
            // Out of the icon's own event, which must be over before the icon can go.
            post_to_ui(move || with_app(|app| app.command(command)));
        });
        *self.tray.borrow_mut() = tray;
        if hidden {
            self.hidden_since.set(Some(Instant::now()));
        } else {
            self.show_window();
        }
        self.register_hotkeys();
        self.refresh();

        let config = self.config.borrow();
        let url = normalize_server_url(&config.server_url).ok();
        let server_id = config.server_id.clone();
        drop(config);
        // Not on the UI thread: macOS asks the user before a new build of the app may read the
        // keychain, and the window would stand still until they answer.
        let reading = crate::rt().spawn_blocking(move || secrets::load(&server_id));
        let weak = Rc::downgrade(self);
        spawn_for(&self.frame, async move {
            let token = reading.await.ok().flatten();
            let Some(app) = weak.upgrade() else { return };
            match url.zip(token) {
                Some((url, token)) => app.connect(Account { url, token }),
                None => {
                    app.status(tr!("Not signed in"));
                    if app.frame.is_shown() {
                        // Once the window is up, so the dialog is over it.
                        post_to_ui(|| with_app(App::sign_in));
                    }
                }
            }
        });
    }

    fn show_window(&self) {
        self.hidden_since.set(None);
        self.frame.show(true);
        self.focus_list();
    }

    fn has_tray_icon(&self) -> bool {
        self.tray.borrow().as_ref().is_some_and(Tray::is_shown)
    }

    fn stays_in_tray(&self) -> bool {
        self.config.borrow().keep_in_tray && self.has_tray_icon()
    }

    /// Puts the icon up once Windows can show it. A hidden app without one would be out of reach.
    fn check_tray(&self) {
        if let Some(tray) = &*self.tray.borrow() {
            tray.show();
        }
        if self.has_tray_icon() {
            self.hidden_since.set(None);
        } else if self
            .hidden_since
            .get()
            .is_some_and(|since| since.elapsed() > TRAY_WAIT)
        {
            tracing::warn!("no icon in the notification area; showing the window");
            self.show_window();
        }
    }

    fn save(&self) {
        if let Err(e) = self.config.borrow().save() {
            tracing::error!("cannot save the settings: {e:#}");
        }
    }

    /// Brings the app to the front.
    fn come_forward(&self) {
        platform::activate();
        self.visibility.come_forward();
    }

    /// Quits, whatever is open.
    fn exit(self: &Rc<Self>) {
        self.quitting.set(true);
        self.instance.close();
        // Closing the window under a dialog upsets wxWidgets, so once they're gone.
        if !self.frame.is_shown() && self.visibility.has_dialog() {
            // Hidden along with the window; it answers only when shown.
            self.visibility.come_forward();
        }
        if platform::close_dialogs() {
            let weak = Rc::downgrade(self);
            spawn_for(&self.frame, async move {
                sleep(Duration::from_millis(100)).await;
                if let Some(app) = weak.upgrade() {
                    app.exit();
                }
            });
            return;
        }
        self.frame.close(true);
    }

    /// The last things, as the window closes. The player on this computer goes with the app.
    fn shut_down(&self) {
        tracing::info!("closing");
        self.quitting.set(true);
        self.instance.close();
        self.timer.stop();
        let geometry = window_geometry::capture(&self.frame);
        {
            let mut config = self.config.borrow_mut();
            if let Some(rect) = geometry.rect {
                config.window = Some([rect.x, rect.y, rect.width, rect.height]);
            }
            config.maximized = geometry.maximized;
        }
        self.save();
        self.hotkeys.take();
        self.media.take();
        if let Some(tray) = self.tray.take() {
            tray.remove();
        }
        self.stop_local();
        self.session.take();
        APP.with(|a| a.borrow_mut().take());
    }

    // Saying things

    fn status(&self, text: &str) {
        self.frame.set_status_text(text, 0);
    }

    /// Shows `text` in the status bar and says it.
    fn report(&self, text: &str) {
        self.status(text);
        self.speech.say_after(text);
    }

    /// Shows over the page what didn't work, for a while, and says it. The status bar keeps it.
    fn fail(self: &Rc<Self>, text: &str) {
        self.report(text);
        self.show_failure(text);
    }

    fn show_failure(self: &Rc<Self>, text: &str) {
        let this = self.failures.get() + 1;
        self.failures.set(this);
        // What's wrong with the connection says enough.
        if self.warning.is_shown() {
            return;
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        self.failure.show_message(&text, InfoBarStyle::Error);
        let weak = Rc::downgrade(self);
        spawn_for(&self.frame, async move {
            sleep(FAILURE_SHOWN).await;
            // Not from under a user who went to it.
            if let Some(app) = weak.upgrade()
                && app.failures.get() == this
                && !platform::has_focus_within(app.failure.get_handle())
            {
                app.hide_failure();
            }
        });
    }

    fn hide_failure(&self) {
        if !self.failure.is_shown() {
            return;
        }
        if platform::has_focus_within(self.failure.get_handle()) {
            self.focus_list();
        }
        self.failure.dismiss();
    }

    /// Asks about something in the open list, and goes back to it.
    fn confirm(&self, question: impl std::fmt::Display, title: &str) -> bool {
        let yes = dialogs::confirm(&self.frame, question, title);
        self.focus_list();
        yes
    }

    // Talking to the server

    fn client(&self) -> Option<Client> {
        self.client.borrow().clone()
    }

    fn is_connected(&self) -> bool {
        self.client.borrow().is_some()
    }

    /// Does `work` in the background, then `done` with its result here.
    fn work<T: Send + 'static>(
        self: &Rc<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&Rc<Self>, T) + 'static,
    ) {
        let work = crate::rt().spawn(work);
        let weak = Rc::downgrade(self);
        spawn_for(&self.frame, async move {
            if let (Ok(result), Some(app)) = (work.await, weak.upgrade()) {
                done(&app, result);
            }
        });
    }

    fn ask(
        self: &Rc<Self>,
        command: &'static str,
        args: Value,
        done: impl FnOnce(&Rc<Self>, Result<Value, ApiError>) + 'static,
    ) {
        let Some(client) = self.client() else {
            return self.fail(tr!("Not connected"));
        };
        self.work(async move { client.call(command, args).await }, done);
    }

    /// Sends a command whose effect comes back as an event. If it fails, says so.
    fn send(self: &Rc<Self>, command: &'static str, args: Value, failed: &'static str) {
        self.ask(command, args, move |app, answer| {
            if let Err(e) = answer {
                tracing::warn!("{command}: {e}");
                app.fail(&format!("{failed}: {e}"));
            }
        });
    }

    fn sign_in(self: &Rc<Self>) {
        let address = self.config.borrow().server_url.clone();
        let Some(signed_in) = sign_in::run(&self.frame, &address) else {
            return;
        };
        if let Err(e) = secrets::store(&signed_in.server_id, &signed_in.token) {
            dialogs::message(
                &self.frame,
                tr!(
                    "You are signed in, but will have to sign in again next time: {e}",
                    e = format!("{e:#}")
                ),
                crate::APP_NAME,
            );
        }
        let first = {
            let mut config = self.config.borrow_mut();
            config.server_url = signed_in.url.to_string();
            config.server_id = signed_in.server_id;
            !config.set_up
        };
        self.save();
        if first {
            // On a copy: the dialog runs events, and those read the settings.
            let mut config = self.config.borrow().clone();
            settings::first_run(&self.frame, &mut config);
            config.set_up = true;
            self.config.replace(config);
            self.save();
            self.use_new_hotkeys();
        }
        self.disconnect();
        self.connect(Account {
            url: signed_in.url,
            token: signed_in.token,
        });
    }

    fn sign_out(self: &Rc<Self>) {
        if self.account.borrow().is_none() {
            return self.fail(tr!("Not signed in"));
        }
        let question = tr!(
            "Sign out of Music Assistant? This computer stops being a player until you sign in again."
        );
        if !dialogs::confirm(&self.frame, question, tr!("Sign out")) {
            return;
        }
        let server_id = self.config.borrow().server_id.clone();
        if let Err(e) = secrets::clear(&server_id) {
            dialogs::message(&self.frame, format!("{e:#}"), crate::APP_NAME);
        }
        // Best effort: it makes the token worthless on the server too.
        if let Some(client) = self.client() {
            self.stop_local();
            self.work(
                async move { drop(client.call("auth/logout", json!({})).await) },
                |app, ()| app.disconnect(),
            );
        } else {
            self.disconnect();
        }
        self.report(tr!("Signed out"));
    }

    fn connect(self: &Rc<Self>, account: Account) {
        let number = self.session_number.get() + 1;
        self.session_number.set(number);
        let session = Session::start(account.url.clone(), account.token.clone(), move |update| {
            post_to_ui(move || {
                with_app(|app| {
                    if app.session_number.get() == number {
                        app.on_update(update);
                    }
                });
            });
        });
        self.session.replace(Some(session));
        self.account.replace(Some(account));
        self.refresh_menu();
        self.start_local();
    }

    /// Tries again now rather than after a while.
    fn reconnect(self: &Rc<Self>) {
        if let Some(account) = self.account.take() {
            self.connect(account);
        }
    }

    /// Shows what's wrong with the connection over the page, or that nothing is.
    fn warn(&self, problem: Option<&str>) {
        match problem {
            Some(problem) => {
                // Windows' own words for it can be on more than one line.
                let problem = problem.split_whitespace().collect::<Vec<_>>().join(" ");
                self.hide_failure();
                self.warning.show_message(&problem, InfoBarStyle::Warning);
            }
            None if self.warning.is_shown() => {
                if platform::has_focus_within(self.warning.get_handle()) {
                    self.focus_list();
                }
                self.warning.dismiss();
            }
            None => {}
        }
    }

    fn disconnect(self: &Rc<Self>) {
        self.session_number.set(self.session_number.get() + 1);
        self.session.take();
        self.client.take();
        self.account.take();
        self.stop_local();
        self.live.replace(Live::default());
        if self.music.home.has_focus() {
            self.sidebar.set_focus();
        }
        self.music.home.clear();
        self.music.reset();
        self.covers.take();
        self.refresh_playlists();
        self.show_place();
        self.warn(None);
        self.refresh();
        self.reload_queue();
    }

    fn on_update(self: &Rc<Self>, update: Update) {
        match update {
            Update::Connecting => self.status(tr!("Connecting…")),
            Update::Connected {
                client,
                server_name,
                user_name,
                ..
            } => {
                self.client.replace(Some(client.clone()));
                self.config.borrow_mut().user_name = user_name;
                self.unsaved.set(true);
                self.warn(None);
                self.report(&tr!("Connected to {server_name}", server_name));
                self.early_events.replace(Some(Vec::new()));
                let work = async move {
                    let players = client.call("players/all", json!({})).await?;
                    let queues = client.call("player_queues/all", json!({})).await?;
                    // Only for the names of sources, so not worth failing over.
                    let providers = client
                        .call("providers", json!({}))
                        .await
                        .unwrap_or_default();
                    Ok::<_, ApiError>((players, queues, providers))
                };
                let number = self.session_number.get();
                self.work(work, move |app, answer| match answer {
                    _ if app.session_number.get() != number => {}
                    Ok((players, queues, providers)) => {
                        app.rows.borrow_mut().read_sources(&providers);
                        app.music.reword();
                        app.refresh_home(true);
                        app.refresh_playlists();
                        // Newer than the answer: this computer's player often connects in between.
                        let early = app.early_events.take().unwrap_or_default();
                        let mut live = Live::new(&players, &queues);
                        for event in &early {
                            live.apply(event);
                        }
                        app.live.replace(live);
                        app.refresh();
                        app.reload_queue();
                    }
                    Err(e) => {
                        app.early_events.take();
                        app.fail(&tr!("Cannot read the players: {e}", e));
                    }
                });
            }
            Update::Event(event) => self.on_event(&event),
            Update::Lost(reason) => {
                // Said once, not at every new try.
                if self.client.take().is_some() {
                    self.speech.say_after(tr!("Connection lost. Trying again."));
                }
                self.live.replace(Live::default());
                self.refresh();
                let reason = tr!("{reason}. Trying again.", reason);
                self.status(&reason);
                self.warn(Some(&reason));
            }
            Update::SignInExpired => {
                self.disconnect();
                self.fail(tr!(
                    "The sign-in has expired. Sign in again from the File menu."
                ));
                if self.frame.is_shown() && !platform::dialogs_open() {
                    self.sign_in();
                } else if let Some(tray) = &*self.tray.borrow() {
                    tray.balloon(tr!(
                        "The sign-in has expired. Open Monsun to sign in again."
                    ));
                }
            }
        }
    }

    fn on_event(self: &Rc<Self>, event: &Event) {
        if let Some(early) = &mut *self.early_events.borrow_mut() {
            early.push(event.clone());
        }
        // Out of the match, whose arms need the state themselves.
        let changed = self.live.borrow_mut().apply(event);
        match changed {
            Changed::Nothing => {}
            Changed::State => self.refresh(),
            Changed::QueueItems(queue) => {
                self.refresh();
                if self.queue_id().as_ref() == Some(&queue) {
                    self.reload_queue();
                }
            }
        }
    }

    /// Shows the players' state as it is now.
    fn refresh(self: &Rc<Self>) {
        self.refresh_now();
        self.refresh_bar();
        self.refresh_player_bar();
        self.refresh_menu();
        self.refresh_players();
        self.refresh_queue();
        self.refresh_media();
        let text = self.now_playing_text();
        let title = match self.selected() {
            Some(player) if player.state != PlayState::Idle => {
                format!("{text} - {}", crate::APP_NAME)
            }
            _ => crate::APP_NAME.to_owned(),
        };
        if self.frame.get_title() != title {
            self.frame.set_title(&title);
            if let Some(tray) = &*self.tray.borrow() {
                // Windows cuts tooltips off at 127 characters.
                tray.set_tooltip(&title.chars().take(120).collect::<String>());
            }
        }
        self.refresh_local_status();
        self.say_new_track(&text);
    }

    fn say_new_track(&self, text: &str) {
        let Some(player) = self.selected().filter(|p| p.state == PlayState::Playing) else {
            return;
        };
        let track = Some(format!(
            "{}{:?}{:?}",
            player.id, player.title, player.artist
        ));
        let before = self.track.replace(track.clone());
        // Not the first one seen: the user just chose the player or the music.
        // On the button, the screen reader reads its new text already.
        if self.player_bar.now.button.has_focus() {
            return;
        }
        if before.is_some()
            && before != track
            && player.title.is_some()
            && self.config.borrow().announce_tracks
        {
            self.speech.say_after(text);
        }
    }

    // The player on this computer

    fn client_id(&self) -> Option<String> {
        if self.client_id.borrow().is_none() {
            *self.client_id.borrow_mut() = player::client_id(&config::config_dir());
        }
        self.client_id.borrow().clone()
    }

    fn start_local(self: &Rc<Self>) {
        self.stop_local();
        let config = self.config.borrow();
        let account = self.account.borrow();
        let Some(account) = account.as_ref().filter(|_| config.player_enabled) else {
            return;
        };
        let settings = player::Settings {
            server: account.url.clone(),
            token: account.token.clone(),
            name: config.player_name.clone(),
            device: config.output_device.clone(),
            volume: config.player_volume,
            muted: config.player_muted,
            static_delay_ms: config.static_delay_ms,
            data_dir: config::config_dir(),
            silent: std::env::var_os("MONSUN_SILENT").is_some(),
        };
        let number = self.local_number.get() + 1;
        self.local_number.set(number);
        // What an old player still had to say is not about this one.
        let current = move |app: &Rc<Self>| app.local_number.get() == number;
        let local = LocalPlayer::start(
            settings,
            move |status| {
                post_to_ui(move || {
                    with_app(|app| {
                        if current(app) {
                            app.on_local_status(status)
                        }
                    })
                });
            },
            move |controls| {
                post_to_ui(move || {
                    with_app(|app| {
                        if current(app) {
                            app.on_local_controls(&controls)
                        }
                    })
                });
            },
        );
        self.local.replace(Some(local));
    }

    fn stop_local(&self) {
        self.local_number.set(self.local_number.get() + 1);
        if let Some(local) = self.local.take() {
            local.stop();
        }
        self.local_status.replace(Status::Stopped);
        self.refresh_local_status();
    }

    fn on_local_status(&self, status: Status) {
        tracing::debug!("player: {status:?}");
        if let Status::NoSound(reason) = &status {
            self.speech
                .say_after(&tr!("No sound on this computer: {reason}", reason));
        }
        self.local_status.replace(status);
        self.refresh_local_status();
    }

    /// The volume follows the player over restarts, wherever it was changed.
    fn on_local_controls(&self, now: &AppliedControls) {
        let mut config = self.config.borrow_mut();
        config.player_volume = now.volume;
        config.player_muted = now.muted;
        config.static_delay_ms = now.static_delay_ms;
        self.unsaved.set(true);
    }

    /// The sound of what this computer plays, as its source has it.
    fn quality_here(&self) -> Option<String> {
        let here = self.here()?;
        self.live.borrow().queue_of(&here)?.quality.clone()
    }

    fn refresh_local_status(&self) {
        let text = match &*self.local_status.borrow() {
            Status::Stopped if self.config.borrow().player_enabled => String::new(),
            Status::Stopped => tr!("This computer is not a player").into(),
            Status::Connecting => tr!("This computer: connecting…").into(),
            Status::Ready => tr!("This computer: ready to play").into(),
            // Not the format the sound comes in: the server converts everything to that one.
            Status::Playing(_) => match self.quality_here() {
                Some(quality) => tr!("This computer: {what}", what = quality),
                None => tr!("This computer: playing").into(),
            },
            Status::NoSound(reason) => tr!("This computer: no sound, {reason}", reason),
            Status::Failed(reason) => tr!("This computer: {what}", what = reason),
        };
        self.frame.set_status_text(&text, 1);
    }

    fn change_settings(self: &Rc<Self>) {
        let before = self.config.borrow().clone();
        // On a copy: the dialog runs events, and those read the settings.
        let mut edited = before.clone();
        let app = Rc::clone(self);
        let edit_hotkeys = move |parent: &Dialog, current: &Hotkeys| {
            // Given back meanwhile, so that pressing one in the dialog types it there.
            app.hotkeys.take();
            let changed = dialogs::shortcuts(parent, current);
            app.register_hotkeys();
            changed
        };
        let app = Rc::downgrade(self);
        let say = move |text: &str| {
            if let Some(app) = app.upgrade() {
                app.speech.say(text);
            }
        };
        if !settings::show(&self.frame, &mut edited, edit_hotkeys, say) {
            return;
        }
        {
            // Only what the dialog has, as the volume may have changed under it.
            let mut config = self.config.borrow_mut();
            config.player_enabled = edited.player_enabled;
            config.player_name.clone_from(&edited.player_name);
            config.output_device.clone_from(&edited.output_device);
            config.static_delay_ms = edited.static_delay_ms;
            config.announce_tracks = edited.announce_tracks;
            config.keep_in_tray = edited.keep_in_tray;
            config.details.clone_from(&edited.details);
            config.pictures = edited.pictures;
            config.volume_step = edited.volume_step;
            config.skip_seconds = edited.skip_seconds;
            config.global_hotkeys = edited.global_hotkeys;
            config.hotkeys.clone_from(&edited.hotkeys);
        }
        self.save();
        let player = |c: &Config| {
            (
                c.player_enabled,
                c.player_name.clone(),
                c.output_device.clone(),
                c.static_delay_ms,
            )
        };
        if player(&before) != player(&edited) {
            self.start_local();
        }
        if before.details != edited.details {
            self.rows.borrow_mut().details.clone_from(&edited.details);
            self.music.reword();
            self.queue.reword();
        }
        if (before.global_hotkeys, &before.hotkeys) != (edited.global_hotkeys, &edited.hotkeys) {
            self.use_new_hotkeys();
        }
        self.refresh();
    }

    // Global hotkeys

    fn register_hotkeys(self: &Rc<Self>) -> Vec<KeyChord> {
        // The old ones go first, or they'd be in the way.
        self.hotkeys.take();
        let bindings = {
            let config = self.config.borrow();
            if !config.global_hotkeys {
                return Vec::new();
            }
            Hotkeys(config.hotkeys.clone()).bindings()
        };
        let (registered, failed) = GlobalHotkeys::register(bindings, |hotkey: Hotkey| {
            post_to_ui(move || with_app(|app| app.hotkey(hotkey)));
        });
        self.hotkeys.replace(registered);
        for chord in &failed {
            tracing::warn!(
                "another program has the hotkey {}",
                chord.to_shortcut_string()
            );
        }
        failed
    }

    fn use_new_hotkeys(self: &Rc<Self>) {
        let failed = self.register_hotkeys();
        if !failed.is_empty() {
            let keys: Vec<String> = failed.iter().map(KeyChord::to_display_string).collect();
            let message = tr!(
                "Another program already uses these keys, so they won't work here:\n{keys}",
                keys = keys.join("\n")
            );
            dialogs::message(&self.frame, message, tr!("Global hotkeys"));
        }
    }

    fn hotkey(self: &Rc<Self>, (target, act): Hotkey) {
        let command = match act {
            Act::ShowWindow => return self.visibility.toggle(),
            Act::NextPlayer => return self.select_next_player(),
            Act::PlayPause => id::PLAY_PAUSE,
            Act::Stop => id::STOP,
            Act::Previous => id::PREVIOUS,
            Act::Next => id::NEXT,
            Act::VolumeUp => id::VOLUME_UP,
            Act::VolumeDown => id::VOLUME_DOWN,
            Act::Mute => id::MUTE,
            Act::WhatsPlaying => id::WHATS_PLAYING,
            Act::FavoritePlaying => id::FAVORITE_PLAYING,
        };
        if !self.is_connected() {
            return self.speech.say(tr!("Monsun is not connected"));
        }
        let player = match target {
            Target::ThisComputer => self.here().filter(|p| p.available),
            Target::Selected => self.selected(),
        };
        match (player, target) {
            (Some(player), _) => self.player_command(command, &player),
            (None, Target::ThisComputer) => {
                self.speech.say(tr!("This computer is not a player now"))
            }
            (None, Target::Selected) => self.speech.say(tr!("No player")),
        }
    }

    // Commands

    /// Does what a command says to `player`.
    fn player_command(self: &Rc<Self>, command: Id, player: &crate::model::Player) {
        let simple = |command: &'static str| {
            self.send(
                command,
                json!({ "player_id": player.id }),
                tr!("It didn't work"),
            );
        };
        match command {
            id::PLAY_PAUSE => simple("players/cmd/play_pause"),
            id::STOP => simple("players/cmd/stop"),
            id::PREVIOUS => simple("players/cmd/previous"),
            id::NEXT => simple("players/cmd/next"),
            id::REWIND => self.skip_seconds(player, -i64::from(self.config.borrow().skip_seconds)),
            id::FORWARD => self.skip_seconds(player, self.config.borrow().skip_seconds.into()),
            id::VOLUME_UP => self.change_volume(player, self.volume_step()),
            id::VOLUME_DOWN => self.change_volume(player, -self.volume_step()),
            id::MUTE => self.toggle_mute(player),
            id::WHATS_PLAYING => {
                let text = bar::describe_playing(&self.live.borrow(), player);
                self.speech.say(&format!("{text}. {}", player.name));
            }
            id::FAVORITE_PLAYING => self.favorite_playing(player),
            id::SELECT_PLAYER => self.select_player(&player.id, true),
            id::GROUP => self.group_dialog(player),
            id::JOIN => self.join_dialog(player),
            id::UNGROUP => self.leave_group(player),
            id::TRANSFER => self.transfer_dialog(player),
            id::BRING => self.bring_dialog(player),
            id::SLEEP_TIMER => self.sleep_dialog(player),
            id::POWER => {
                let on = player.powered == Some(false);
                self.send(
                    "players/cmd/power",
                    json!({ "player_id": player.id, "powered": on }),
                    tr!("It didn't work"),
                );
            }
            _ => {}
        }
    }

    fn volume_step(&self) -> i16 {
        self.config.borrow().volume_step.into()
    }

    fn command(self: &Rc<Self>, command: Id) {
        match command {
            id::SIGN_IN => self.sign_in(),
            id::SIGN_OUT => self.sign_out(),
            id::SETTINGS => self.change_settings(),
            id::HIDE => {
                if self.has_tray_icon() {
                    self.visibility.hide();
                }
            }
            id::SHOW => self.come_forward(),
            id::EXIT => self.exit(),

            id::OPEN if self.pages.open() == QUEUE => self.play_queue_item(),
            id::OPEN if self.pages.open() == MUSIC => self.open_or_play(),
            id::PLAY => self.play_item(None, Value::Null),
            id::PLAY_NEXT => self.play_item(Some("next"), Value::Null),
            id::ADD_TO_QUEUE => self.play_item(Some("add"), Value::Null),
            id::START_RADIO => self.play_item(None, json!({ "radio_mode": true })),
            id::FAVORITE => self.toggle_favorite(),
            id::IN_LIBRARY => self.toggle_library(),
            id::ADD_TO_PLAYLIST => self.add_to_playlist(),
            id::REMOVE_FROM_PLAYLIST => self.remove_from_playlist(),
            id::MOVE_UP => self.move_in_playlist(-1),
            id::MOVE_DOWN => self.move_in_playlist(1),
            id::RENAME => self.rename_playlist(),
            id::MARK_PLAYED => self.toggle_played(),
            id::GO_TO_ARTIST => self.go_to_artist(),
            id::GO_TO_ALBUM => self.go_to_album(),
            id::SIMILAR => self.show_similar(),

            id::SHUFFLE => self.toggle_shuffle(),
            id::REPEAT_OFF => self.set_repeat(crate::model::Repeat::Off),
            id::REPEAT_ONE => self.set_repeat(crate::model::Repeat::One),
            id::REPEAT_ALL => self.set_repeat(crate::model::Repeat::All),
            id::AUTOPLAY => self.toggle_autoplay(),
            id::CROSSFADE => self.toggle_crossfade(),
            id::CROSSFADE_SETTINGS => self.crossfade_settings(),
            id::SPEED => self.choose_speed(),
            id::QUEUE_REMOVE => self.remove_queue_item(),
            id::QUEUE_UP => self.move_queue_item(-1),
            id::QUEUE_DOWN => self.move_queue_item(1),
            id::QUEUE_SAVE => self.save_queue(),
            id::QUEUE_CLEAR => self.clear_queue(),

            id::HOME => self.go_home(),
            id::PAGE_MUSIC => self.show_page(MUSIC),
            id::PAGE_QUEUE => self.show_page(QUEUE),
            id::PAGE_PLAYERS => self.show_page(PLAYERS),
            id::PLAYER_WINDOW => self.player_window(),
            id::NEXT_PANE => self.go_to_pane(1),
            id::PREVIOUS_PANE => self.go_to_pane(-1),
            id::RECONNECT => self.reconnect(),
            listed
                if (id::PLAYER_FIRST..id::PLAYER_FIRST + id::PLAYERS_LISTED as Id)
                    .contains(&listed) =>
            {
                self.choose_listed_player((listed - id::PLAYER_FIRST) as usize);
            }
            id::SEARCH => self.start_search(),
            // From the queue and the players, to the music as it was left.
            id::BACK if self.pages.open() != MUSIC => self.show_page(MUSIC),
            id::BACK => self.go_back(),
            id::SORT => self.sort_music(),
            id::FILTER => self.start_filter(),
            id::HIDE_PLAYED => self.toggle_hide_played(),
            id::REFRESH if self.pages.open() == MUSIC => self.refresh_music(),
            id::REFRESH => self.reload_queue(),
            id::NEXT_PLAYER => self.select_next_player(),
            id::OPEN_LOGS => {
                launch_default_application(&config::log_dir().to_string_lossy());
            }
            id::ABOUT => dialogs::message(
                &self.frame,
                tr!(
                    "Monsun {version}\nAn accessible Music Assistant client and Sendspin player.\n\n\
                     Monsun is the monsoon, from the Portuguese monção: the wind sailors waited for to carry \
                     them across the ocean. This one carries your music around the house.",
                    version = env!("CARGO_PKG_VERSION")
                ),
                tr!("About Monsun"),
            ),
            _ => match self.player_meant() {
                Some(player) => self.player_command(command, &player),
                None => self.fail(if self.is_connected() {
                    tr!("No players")
                } else {
                    tr!("Not connected")
                }),
            },
        }
    }

    fn show_page(&self, page: usize) {
        self.pages.show(page, || self.focus_list_of(page));
        self.show_place();
    }

    fn focus_list(&self) {
        self.focus_list_of(self.pages.open());
    }

    fn focus_list_of(&self, page: usize) {
        match page {
            // Nothing to be on yet.
            MUSIC if self.music.at_home() && self.music.home.is_empty() => self.sidebar.set_focus(),
            MUSIC => self.music.set_focus(),
            QUEUE => self.queue.list.set_focus(),
            _ => self.players.list.set_focus(),
        }
    }

    /// F6: around the toolbar, the sidebar, the page and the player.
    fn go_to_pane(&self, by: isize) {
        let now = if self.toolbar.has_focus() {
            0
        } else if self.sidebar.has_focus() {
            1
        } else if self.player_bar.has_focus() {
            3
        } else {
            2
        };
        let nothing =
            self.pages.open() == MUSIC && self.music.at_home() && self.music.home.is_empty();
        match (now + by).rem_euclid(4) {
            0 if platform::focus_toolbar(&self.toolbar) => {}
            0 if by < 0 => self.player_bar.set_focus(),
            0 | 1 => self.sidebar.set_focus(),
            // Past an empty page.
            2 if nothing && by < 0 => self.sidebar.set_focus(),
            2 if !nothing => self.focus_list(),
            _ => self.player_bar.set_focus(),
        }
    }

    /// `Tab` out of a page that is one stop.
    fn leave_page(&self, forward: bool) {
        if forward {
            self.player_bar.set_focus();
        } else {
            self.sidebar.set_focus();
        }
    }
}

/// The commands for the page that's open.
fn toolbar(frame: &Frame) -> ToolBar {
    let bar = frame
        .create_tool_bar(
            Some(ToolBarStyle::Default | ToolBarStyle::Text),
            ID_ANY as Id,
        )
        .expect("the window has no other toolbar");
    let picture = |icon| {
        let side = frame.from_dip_int(20) as u32;
        let none = || Bitmap::from_rgba(&vec![0; (side * side * 4) as usize], side, side);
        pictures::icon(frame, icon)
            .or_else(none)
            .unwrap_or_else(Bitmap::null_bitmap)
    };
    let add = |id, text: &str, icon| {
        bar.add_tool(id, text, &picture(icon), text);
    };
    add(id::BACK, tr!("Back"), Icon::Back);
    add(id::REFRESH, tr!("Refresh"), Icon::Refresh);
    add(id::SORT, tr!("Sort"), Icon::Sort);
    add(id::FILTER, tr!("Filter"), Icon::Filter);
    bar.add_separator();
    for (id, text, icon) in [
        (id::PAGE_QUEUE, tr!("Queue"), Icon::Queue),
        (id::PAGE_PLAYERS, tr!("Players"), Icon::Players),
    ] {
        bar.add_check_tool(id, text, &picture(icon), text);
    }
    bar.realize();
    bar
}
