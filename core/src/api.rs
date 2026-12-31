//! The Music Assistant websocket API: one connection, commands and events.

use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use url::Url;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Listings of a streaming provider can take a while.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
/// A connection that has been silent this long gets a ping, and one that stays
/// silent for another interval is dropped, as after the computer slept.
const KEEPALIVE: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// The server answered with an error.
    Server {
        code: i64,
        message: String,
    },
    Connect(String),
    Disconnected,
    Timeout,
    Protocol(String),
}

impl ApiError {
    /// Whether the token is no longer good, so signing in again is the only way on.
    pub fn is_auth(&self) -> bool {
        // AuthenticationRequired, AuthenticationFailed, InvalidToken
        matches!(
            self,
            Self::Server {
                code: 20 | 21 | 23,
                ..
            }
        )
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Server { message, .. } => f.write_str(message),
            Self::Connect(e) => f.write_str(&tr!("Could not connect to Music Assistant: {e}", e)),
            Self::Disconnected => f.write_str(tr!("Not connected to Music Assistant")),
            Self::Timeout => f.write_str(tr!("Music Assistant did not answer in time")),
            Self::Protocol(e) => {
                f.write_str(&tr!("Unexpected answer from Music Assistant: {e}", e))
            }
        }
    }
}

impl std::error::Error for ApiError {}

/// An event the server pushed.
#[derive(Debug, Clone)]
pub struct Event {
    pub name: String,
    pub object_id: Option<String>,
    pub data: Value,
}

struct Request {
    command: String,
    args: Value,
    reply: oneshot::Sender<Result<Value, ApiError>>,
}

/// Sends commands over a connection. Cheap to clone.
#[derive(Clone)]
pub struct Client {
    tx: mpsc::UnboundedSender<Request>,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Client")
    }
}

impl Client {
    /// Runs `command`. The future can be awaited anywhere, the UI thread included.
    pub async fn call(&self, command: &str, args: Value) -> Result<Value, ApiError> {
        let (reply, answer) = oneshot::channel();
        self.tx
            .send(Request {
                command: command.to_owned(),
                args,
                reply,
            })
            .map_err(|_| ApiError::Disconnected)?;
        let waiting =
            crate::rt().spawn(async move { tokio::time::timeout(COMMAND_TIMEOUT, answer).await });
        match waiting.await {
            Ok(Ok(Ok(result))) => result,
            Ok(Err(_)) => Err(ApiError::Timeout),
            _ => Err(ApiError::Disconnected),
        }
    }

    pub fn is_open(&self) -> bool {
        !self.tx.is_closed()
    }
}

pub struct Connection {
    pub client: Client,
    /// What the server says about itself when a client connects.
    pub info: Value,
    /// Closes when the connection is lost.
    pub events: mpsc::UnboundedReceiver<Event>,
}

/// Turns what a user types ("192.168.1.5", "music.example.org/ma") into a base URL.
pub fn normalize_server_url(input: &str) -> Result<Url, String> {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(tr!("Enter the address of your Music Assistant server.").into());
    }
    let has_scheme = trimmed.contains("://");
    let text = if has_scheme {
        trimmed.to_owned()
    } else {
        format!("http://{trimmed}")
    };
    let mut url = Url::parse(&text).map_err(|e| {
        tr!(
            "\"{address}\" is not a valid address: {e}",
            address = trimmed,
            e
        )
    })?;
    if trimmed.ends_with(':') {
        return Err(tr!(
            "\"{address}\" is not a valid address.",
            address = input
        ));
    }
    if !matches!(url.scheme(), "http" | "https") {
        return Err(tr!("The address must start with http:// or https://.").into());
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(tr!(
            "\"{address}\" is not a valid address.",
            address = trimmed
        ));
    }
    // A bare host means the add-on's own port; a full URL is taken as given.
    if !has_scheme && url.port().is_none() {
        let _ = url.set_port(Some(8095));
    }
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// The websocket URL of `route` ("ws" or "sendspin") on the server at `base`.
pub fn websocket_url(base: &Url, route: &str) -> String {
    let scheme = if base.scheme() == "https" {
        "wss"
    } else {
        "ws"
    };
    let mut url = base.clone();
    let path = format!("{}/{route}", base.path().trim_end_matches('/'));
    url.set_path(&path);
    let text = url.to_string();
    match text.split_once("://") {
        Some((_, rest)) => format!("{scheme}://{rest}"),
        None => text,
    }
}

/// The sizes the server gives pictures in, in pixels.
const IMAGE_SIZES: [u32; 5] = [80, 160, 256, 512, 1024];

/// Where the server at `base` has the picture `id`, at least `pixels` wide if it can be.
pub fn image_url(base: &Url, id: &str, pixels: u32) -> Url {
    let size = IMAGE_SIZES
        .into_iter()
        .find(|s| *s >= pixels)
        .unwrap_or(IMAGE_SIZES[IMAGE_SIZES.len() - 1]);
    let mut url = base.clone();
    url.set_path(&format!(
        "{}/imageproxy/{id}",
        base.path().trim_end_matches('/')
    ));
    url.set_query(Some(&format!("size={size}&fmt=jpeg")));
    url
}

/// Opens a connection. It isn't signed in yet: see [`sign_in`].
pub async fn connect(base: &Url) -> Result<Connection, ApiError> {
    let url = websocket_url(base, "ws");
    let (mut socket, _) = tokio::time::timeout(CONNECT_TIMEOUT, connect_async(&url))
        .await
        .map_err(|_| ApiError::Connect(tr!("no answer").into()))?
        .map_err(|e| ApiError::Connect(e.to_string()))?;

    // The server speaks first.
    let info = tokio::time::timeout(CONNECT_TIMEOUT, async {
        while let Some(message) = socket.next().await {
            match message {
                Ok(Message::Text(text)) => {
                    return serde_json::from_str::<Value>(&text)
                        .map_err(|e| ApiError::Protocol(e.to_string()));
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(e) => return Err(ApiError::Connect(e.to_string())),
            }
        }
        Err(ApiError::Connect(
            tr!("the server closed the connection").into(),
        ))
    })
    .await
    .map_err(|_| ApiError::Connect(tr!("no answer").into()))??;
    if info.get("server_version").is_none() {
        return Err(ApiError::Connect(
            tr!("this is not a Music Assistant server").into(),
        ));
    }

    let (tx, rx) = mpsc::unbounded_channel();
    let (event_tx, events) = mpsc::unbounded_channel();
    tokio::spawn(drive(socket, rx, event_tx));
    Ok(Connection {
        client: Client { tx },
        info,
        events,
    })
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Pending {
    reply: oneshot::Sender<Result<Value, ApiError>>,
    /// Long listings arrive in parts.
    parts: Vec<Value>,
}

async fn drive(
    socket: Socket,
    mut requests: mpsc::UnboundedReceiver<Request>,
    events: mpsc::UnboundedSender<Event>,
) {
    let (mut write, mut read) = socket.split();
    let mut pending: HashMap<String, Pending> = HashMap::new();
    let mut next_id: u64 = 0;
    let mut keepalive = tokio::time::interval(KEEPALIVE);
    keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut heard = true;
    loop {
        tokio::select! {
            request = requests.recv() => {
                // Every client is gone: nobody needs the connection any more.
                let Some(request) = request else { break };
                next_id += 1;
                let id = next_id.to_string();
                let text = json!({ "message_id": id, "command": request.command, "args": request.args }).to_string();
                pending.insert(id, Pending { reply: request.reply, parts: Vec::new() });
                if let Err(e) = write.send(Message::text(text)).await {
                    tracing::warn!("sending to the server failed: {e}");
                    break;
                }
            }
            message = read.next() => {
                heard = true;
                match message {
                    Some(Ok(Message::Text(text))) => match serde_json::from_str::<Value>(&text) {
                        Ok(value) => dispatch(value, &mut pending, &events),
                        Err(e) => tracing::warn!("message that isn't JSON: {e}"),
                    },
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(e)) => {
                        tracing::warn!("connection lost: {e}");
                        break;
                    }
                }
            }
            _ = keepalive.tick() => {
                if !heard {
                    tracing::warn!("the server went silent; dropping the connection");
                    break;
                }
                heard = false;
                if write.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = write.close().await;
}

fn dispatch(
    mut value: Value,
    pending: &mut HashMap<String, Pending>,
    events: &mpsc::UnboundedSender<Event>,
) {
    if let Some(name) = value
        .get("event")
        .and_then(Value::as_str)
        .map(str::to_owned)
    {
        let _ = events.send(Event {
            name,
            object_id: value
                .get("object_id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            data: value
                .get_mut("data")
                .map(Value::take)
                .unwrap_or(Value::Null),
        });
        return;
    }
    let id = match value.get("message_id") {
        Some(Value::String(id)) => id.clone(),
        Some(Value::Number(id)) => id.to_string(),
        _ => return,
    };
    if let Some(code) = value.get("error_code").and_then(Value::as_i64) {
        if let Some(request) = pending.remove(&id) {
            let message = value
                .get("details")
                .and_then(Value::as_str)
                .filter(|d| !d.is_empty());
            let message = message
                .unwrap_or(tr!("The server refused the command"))
                .to_owned();
            let _ = request.reply.send(Err(ApiError::Server { code, message }));
        }
        return;
    }
    let result = value
        .get_mut("result")
        .map(Value::take)
        .unwrap_or(Value::Null);
    if value
        .get("partial")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        if let (Some(request), Value::Array(mut part)) = (pending.get_mut(&id), result) {
            request.parts.append(&mut part);
        }
        return;
    }
    let Some(mut request) = pending.remove(&id) else {
        return;
    };
    let result = match result {
        Value::Array(mut last) if !request.parts.is_empty() => {
            request.parts.append(&mut last);
            Value::Array(request.parts)
        }
        other => other,
    };
    let _ = request.reply.send(Ok(result));
}

/// Signs the connection in with an access token. Returns the user.
pub async fn sign_in(client: &Client, token: &str) -> Result<Value, ApiError> {
    let mut answer = client.call("auth", json!({ "token": token })).await?;
    Ok(answer
        .get_mut("user")
        .map(Value::take)
        .unwrap_or(Value::Null))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_people_type_become_urls() {
        let url = |s: &str| normalize_server_url(s).unwrap().to_string();
        assert_eq!(url("192.168.0.2"), "http://192.168.0.2:8095/");
        assert_eq!(
            url(" homeassistant.local:8095/ "),
            "http://homeassistant.local:8095/"
        );
        assert_eq!(
            url("https://music.example.org/"),
            "https://music.example.org/"
        );
        assert_eq!(url("https://example.org/ma/"), "https://example.org/ma");
        assert!(normalize_server_url("").is_err());
        assert!(normalize_server_url("ftp://x").is_err());
        assert!(normalize_server_url("http://").is_err());
    }

    #[test]
    fn websocket_urls_keep_the_path_and_security() {
        let ws = |s: &str| websocket_url(&normalize_server_url(s).unwrap(), "ws");
        assert_eq!(ws("192.168.0.2"), "ws://192.168.0.2:8095/ws");
        assert_eq!(ws("https://example.org/ma"), "wss://example.org/ma/ws");
        assert_eq!(ws("https://example.org"), "wss://example.org/ws");
    }

    fn waiting(
        pending: &mut HashMap<String, Pending>,
    ) -> oneshot::Receiver<Result<Value, ApiError>> {
        let (reply, answer) = oneshot::channel();
        pending.insert(
            "1".into(),
            Pending {
                reply,
                parts: Vec::new(),
            },
        );
        answer
    }

    #[test]
    fn partial_results_are_joined() {
        let (tx, _events) = mpsc::unbounded_channel();
        let mut pending = HashMap::new();
        let mut answer = waiting(&mut pending);
        dispatch(
            json!({"message_id": "1", "result": [1, 2], "partial": true}),
            &mut pending,
            &tx,
        );
        assert!(answer.try_recv().is_err());
        dispatch(
            json!({"message_id": "1", "result": [3], "partial": false}),
            &mut pending,
            &tx,
        );
        assert_eq!(answer.try_recv().unwrap().unwrap(), json!([1, 2, 3]));
    }

    #[test]
    fn errors_and_events_are_told_apart() {
        let (tx, mut events) = mpsc::unbounded_channel();
        let mut pending = HashMap::new();
        let mut answer = waiting(&mut pending);
        dispatch(
            json!({"message_id": "1", "error_code": 23, "details": "Invalid token"}),
            &mut pending,
            &tx,
        );
        assert!(answer.try_recv().unwrap().unwrap_err().is_auth());
        dispatch(
            json!({"event": "player_updated", "object_id": "p1", "data": {"a": 1}}),
            &mut pending,
            &tx,
        );
        let event = events.try_recv().unwrap();
        assert_eq!(
            (event.name.as_str(), event.object_id.as_deref()),
            ("player_updated", Some("p1"))
        );
    }
}
