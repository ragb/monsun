//! Staying connected and signed in, and telling the app what happens.

use std::time::{Duration, Instant};

use tokio::task::JoinHandle;
use url::Url;

use crate::api::{self, ApiError, Client, Event};

const MAX_BACKOFF: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum Update {
    Connecting,
    Connected {
        client: Client,
        server_id: String,
        server_name: String,
        user_name: String,
    },
    Event(Event),
    /// The connection was lost; it's being tried again.
    Lost(String),
    /// The saved sign-in is no longer good. The session has ended.
    SignInExpired,
}

/// The running session. Dropping it disconnects.
pub struct Session {
    task: JoinHandle<()>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Session {
    /// `update` runs on a background thread.
    pub fn start(
        server: Url,
        token: String,
        update: impl Fn(Update) + Send + Sync + 'static,
    ) -> Self {
        Self {
            task: crate::rt().spawn(run(server, token, update)),
        }
    }
}

async fn run(server: Url, token: String, update: impl Fn(Update) + Send + Sync) {
    let mut backoff = Duration::from_secs(1);
    loop {
        update(Update::Connecting);
        let started = Instant::now();
        let reason = match connected(&server, &token, &update).await {
            Err(e) if e.is_auth() => {
                tracing::warn!("the sign-in is no longer valid: {e}");
                update(Update::SignInExpired);
                return;
            }
            Err(e) => e.to_string(),
            Ok(()) => tr!("The connection to Music Assistant was lost").into(),
        };
        tracing::info!("disconnected: {reason}");
        update(Update::Lost(reason));
        if started.elapsed() > Duration::from_secs(30) {
            backoff = Duration::from_secs(1);
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

async fn connected(
    server: &Url,
    token: &str,
    update: &(impl Fn(Update) + Send + Sync),
) -> Result<(), ApiError> {
    let mut connection = api::connect(server).await?;
    let user = api::sign_in(&connection.client, token).await?;
    let text = |v: &serde_json::Value, key: &str| {
        v.get(key)
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let info = &connection.info;
    tracing::info!(
        "connected to Music Assistant {}",
        text(info, "server_version").unwrap_or_default()
    );
    update(Update::Connected {
        client: connection.client.clone(),
        server_id: text(info, "server_id").unwrap_or_default(),
        server_name: text(info, "name").unwrap_or_else(|| "Music Assistant".into()),
        user_name: text(&user, "display_name")
            .or_else(|| text(&user, "username"))
            .unwrap_or_default(),
    });
    while let Some(event) = connection.events.recv().await {
        update(Update::Event(event));
    }
    Ok(())
}
