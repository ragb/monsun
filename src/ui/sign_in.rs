//! Signing in: which server, then how, in the ways the server offers.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use url::Url;
use wx_utils::form::Form;
use wx_utils::tasks::spawn_for;
use wx_utils::{add_ok_cancel_footer, build_ok_cancel_buttons};
use wxdragon::prelude::*;

use super::dialogs::message;
use crate::api::{self, Client, Connection};
use crate::auth::{self, Provider};
use crate::discovery;

pub struct SignedIn {
    pub url: Url,
    pub server_id: String,
    pub token: String,
}

const FIND_TIME: Duration = Duration::from_secs(4);

/// Goes through signing in. `None` when the user gives up.
pub fn run(parent: &Frame, address: &str) -> Option<SignedIn> {
    let (url, connection, providers) = choose_server(parent, address)?;
    let token = choose_method(parent, &connection, providers)?;
    let server_id = connection
        .info
        .get("server_id")
        .and_then(serde_json::Value::as_str);
    // Without an ID the address will do: all it's for is filing the token.
    let server_id = server_id
        .filter(|id| !id.is_empty())
        .unwrap_or(url.as_str())
        .to_owned();
    Some(SignedIn {
        url,
        server_id,
        token,
    })
}

type Reached = (Url, Connection, Vec<Provider>);

fn choose_server(parent: &Frame, address: &str) -> Option<Reached> {
    let dialog = Dialog::builder(parent, tr!("Sign in to Music Assistant")).build();
    let form = Form::new(dialog);
    let field = form.labeled(tr!("Server &address:"), |p| {
        TextCtrl::builder(p)
            .with_value(address)
            .with_size(Size::new(p.from_dip_int(360), -1))
            .build()
    });
    field.set_tooltip(tr!(
        "Such as homeassistant.local or http://192.168.1.10:8095"
    ));
    let list = form.labeled_above(tr!("Servers &found on your network:"), true, |p| {
        ListBox::builder(p)
            .with_choices(vec![tr!("Looking…").into()])
            .with_size(Size::new(-1, p.from_dip_int(110)))
            .build()
    });
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, tr!("Con&tinue"));
    add_ok_cancel_footer(form.sizer(), ok, cancel);
    dialog.set_sizer_and_fit(form.sizer(), true);
    dialog.centre();

    let found: Rc<RefCell<Vec<discovery::Server>>> = Rc::default();
    let shown = Rc::clone(&found);
    // Looks for as long as the dialog is open: a server can come up later, and macOS lets the
    // app on the local network only once the user has answered its question about it.
    spawn_for(&dialog, async move {
        let mut first = true;
        loop {
            let servers = match crate::rt()
                .spawn_blocking(|| discovery::find(FIND_TIME))
                .await
            {
                Ok(Ok(servers)) => servers,
                Ok(Err(e)) => {
                    tracing::warn!("cannot look for servers: {e}");
                    Vec::new()
                }
                Err(_) => return,
            };
            // The list changes only when the servers do, not to move the reader on every round.
            if !first && servers == *shown.borrow() {
                continue;
            }
            first = false;
            let chosen = list
                .get_selection()
                .and_then(|i| shown.borrow().get(i as usize).cloned());
            list.clear();
            if servers.is_empty() {
                list.append(tr!(
                    "None found yet. Still looking, or type the address above."
                ));
            }
            for server in &servers {
                list.append(&format!("{}, {}", server.name, server.url));
            }
            if let Some(i) = chosen.and_then(|c| servers.iter().position(|s| *s == c)) {
                list.set_selection(i as u32, true);
            } else if let [server] = servers.as_slice()
                // The only one there is, is most likely the one.
                && field.get_value().trim().is_empty()
            {
                field.change_value(&server.url);
                list.set_selection(0, true);
            }
            *shown.borrow_mut() = servers;
        }
    });
    list.on_selection_changed(move |_| {
        if let Some(server) = list
            .get_selection()
            .and_then(|i| found.borrow().get(i as usize).cloned())
        {
            field.change_value(&server.url);
        }
    });

    let reached: Rc<RefCell<Option<Reached>>> = Rc::default();
    let result = Rc::clone(&reached);
    ok.on_click(move |event| {
        // The dialog closes once the server has answered.
        event.event.skip(false);
        let url = match api::normalize_server_url(&field.get_value()) {
            Ok(url) => url,
            Err(e) => {
                message(&dialog, e, crate::APP_NAME);
                field.set_focus();
                return;
            }
        };
        ok.enable(false);
        let address = url.clone();
        let work = crate::rt().spawn(async move {
            let connection = api::connect(&address).await?;
            let providers = auth::providers(&connection.client).await?;
            Ok::<_, api::ApiError>((connection, providers))
        });
        let result = Rc::clone(&result);
        spawn_for(&dialog, async move {
            let answer = work.await;
            ok.enable(true);
            match answer {
                Ok(Ok((connection, providers))) => {
                    *result.borrow_mut() = Some((url, connection, providers));
                    dialog.end_modal(ID_OK);
                }
                Ok(Err(e)) => {
                    message(
                        &dialog,
                        tr!("Cannot reach Music Assistant at {url}\n{e}", url, e),
                        crate::APP_NAME,
                    );
                    field.set_focus();
                }
                Err(_) => {}
            }
        });
    });
    field.set_focus();
    let accepted = dialog.show_modal() == ID_OK;
    dialog.destroy();
    reached.take().filter(|_| accepted)
}

#[derive(Clone)]
enum Method {
    Browser(String),
    Password,
    Token,
}

impl Method {
    fn label(&self) -> String {
        match self {
            Self::Browser(id) if id == "homeassistant" => {
                tr!("Home Assistant, in your browser").into()
            }
            Self::Browser(id) => tr!("{provider}, in your browser", provider = id),
            Self::Password => tr!("Music Assistant user name and password").into(),
            Self::Token => tr!("Access token").into(),
        }
    }
}

fn choose_method(
    parent: &Frame,
    connection: &Connection,
    providers: Vec<Provider>,
) -> Option<String> {
    let mut methods: Vec<Method> = providers
        .into_iter()
        .map(|p| {
            if p.in_browser {
                Method::Browser(p.id)
            } else {
                Method::Password
            }
        })
        .collect();
    // Home Assistant's own sign-in is the one most people have.
    methods.sort_by_key(|m| !matches!(m, Method::Browser(_)));
    methods.push(Method::Token);

    let dialog = Dialog::builder(parent, tr!("Sign in to Music Assistant")).build();
    let form = Form::new(dialog);
    let wide = Size::new(dialog.from_dip_int(320), -1);
    let method = form.labeled(tr!("Sign in &with:"), |p| {
        Choice::builder(p)
            .with_choices(methods.iter().map(Method::label).collect())
            .with_selection(Some(0))
            .build()
    });
    let user = form.labeled(tr!("&User name:"), |p| {
        TextCtrl::builder(p).with_size(wide).build()
    });
    let password = form.labeled(tr!("&Password:"), |p| {
        TextCtrl::builder(p)
            .with_style(TextCtrlStyle::Password)
            .with_size(wide)
            .build()
    });
    let token = form.labeled(tr!("Access &token:"), |p| {
        TextCtrl::builder(p)
            .with_style(TextCtrlStyle::Password)
            .with_size(wide)
            .build()
    });
    token.set_tooltip(tr!("Made in Music Assistant, in your profile's settings"));
    let (ok, cancel) = build_ok_cancel_buttons(&dialog, tr!("&Sign in"));
    let progress = form.add(|p| StaticText::builder(p).with_label(" ").build());
    add_ok_cancel_footer(form.sizer(), ok, cancel);
    dialog.set_sizer_and_fit(form.sizer(), true);
    dialog.centre();

    let methods = Rc::new(methods);
    let chosen = {
        let methods = Rc::clone(&methods);
        move || {
            method
                .get_selection()
                .and_then(|i| methods.get(i as usize).cloned())
                .unwrap_or(Method::Token)
        }
    };
    let show_fields = {
        let chosen = chosen.clone();
        move || {
            let now = chosen();
            user.enable(matches!(now, Method::Password));
            password.enable(matches!(now, Method::Password));
            token.enable(matches!(now, Method::Token));
        }
    };
    show_fields();
    method.on_selection_changed(move |_| show_fields());

    let accepted: Rc<RefCell<Option<String>>> = Rc::default();
    let result = Rc::clone(&accepted);
    let client = connection.client.clone();
    ok.on_click(move |event| {
        event.event.skip(false);
        let how = chosen();
        let (name, secret, pasted) = (user.get_value(), password.get_value(), token.get_value());
        let missing = match how {
            Method::Password if name.trim().is_empty() => {
                Some((tr!("Enter your user name."), user))
            }
            Method::Password if secret.is_empty() => Some((tr!("Enter your password."), password)),
            Method::Token if pasted.trim().is_empty() => {
                Some((tr!("Enter an access token."), token))
            }
            _ => None,
        };
        if let Some((problem, field)) = missing {
            message(&dialog, problem, crate::APP_NAME);
            field.set_focus();
            return;
        }
        ok.enable(false);
        let text = if matches!(how, Method::Browser(_)) {
            tr!("Finish signing in in your browser.")
        } else {
            tr!("Signing in…")
        };
        progress.set_label(text);
        live_region::announce(progress, text);
        let client = client.clone();
        let work =
            crate::rt().spawn(async move { sign_in(client, how, name, secret, pasted).await });
        // Closing the dialog drops this, which stops waiting for the browser.
        let work = AbortOnDrop(work);
        let result = Rc::clone(&result);
        spawn_for(&dialog, async move {
            let mut work = work;
            let answer = (&mut work.0).await;
            ok.enable(true);
            progress.set_label(" ");
            match answer {
                Ok(Ok(token)) => {
                    *result.borrow_mut() = Some(token);
                    dialog.end_modal(ID_OK);
                }
                Ok(Err(e)) => {
                    dialog.raise();
                    message(&dialog, e, tr!("Cannot sign in"));
                }
                Err(_) => {}
            }
        });
    });
    method.set_focus();
    let done = dialog.show_modal() == ID_OK;
    dialog.destroy();
    accepted.take().filter(|_| done)
}

struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Gets a token and makes sure the server takes it.
async fn sign_in(
    client: Client,
    how: Method,
    user: String,
    password: String,
    pasted: String,
) -> Result<String, String> {
    let token = match how {
        Method::Browser(provider) => {
            let open = |url: &str| {
                let url = url.to_owned();
                wx_utils::post_to_ui(move || {
                    if !launch_default_browser(&url, BrowserLaunchFlags::Default) {
                        tracing::warn!("cannot open the browser");
                    }
                });
            };
            auth::browser(&client, &provider, open).await?
        }
        Method::Password => auth::password(&client, user.trim(), &password).await?,
        Method::Token => pasted.trim().to_owned(),
    };
    api::sign_in(&client, &token)
        .await
        .map_err(|e| e.to_string())?;
    Ok(token)
}
