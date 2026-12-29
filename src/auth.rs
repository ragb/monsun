//! Signing in: with a Music Assistant user name and password, in the browser
//! (Home Assistant and any other redirect provider), or with a token made in
//! the web interface.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use url::Url;

use crate::api::{ApiError, Client};

/// How long the browser gets; the server forgets the sign-in after ten minutes.
const BROWSER_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// A way to sign in that the server offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    pub id: String,
    /// Signs in on a page in the browser rather than with a password here.
    pub in_browser: bool,
}

pub async fn providers(client: &Client) -> Result<Vec<Provider>, ApiError> {
    let list = client.call("auth/providers", json!({})).await?;
    Ok(parse_providers(&list))
}

fn parse_providers(list: &Value) -> Vec<Provider> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(Provider {
                id: p.get("provider_id")?.as_str()?.to_owned(),
                in_browser: p
                    .get("requires_redirect")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect()
}

/// The name this computer's sign-in has in the user's list of devices.
fn device_name() -> String {
    format!("Monsun on {}", gethostname::gethostname().to_string_lossy())
}

pub async fn password(client: &Client, username: &str, password: &str) -> Result<String, String> {
    let answer = client
        .call(
            "auth/login",
            json!({ "username": username, "password": password, "device_name": device_name() }),
        )
        .await
        .map_err(|e| e.to_string())?;
    token_from(&answer)
}

fn token_from(answer: &Value) -> Result<String, String> {
    let token = ["access_token", "token"]
        .iter()
        .find_map(|k| answer.get(k)?.as_str());
    match token {
        Some(token) if !token.is_empty() => Ok(token.to_owned()),
        _ => Err(answer
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or(tr!("The sign-in was refused."))
            .to_owned()),
    }
}

fn random_text() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Signs in on a page in the browser, which `open` is given the address of.
///
/// The browser comes back to a listener on this computer. Its address has a
/// random part, so another page or program can't hand us a sign-in of its own.
/// Servers from 2.12 on hand back a one-time code to exchange; older ones hand
/// back the token itself.
pub async fn browser(
    client: &Client,
    provider: &str,
    open: impl FnOnce(&str),
) -> Result<String, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| tr!("Cannot wait for the browser: {e}", e))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let path = format!("/signin/{}", random_text());
    let return_url = format!("http://127.0.0.1:{port}{path}");
    let verifier = random_text();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));

    let mut args = json!({
        "provider_id": provider,
        "return_url": return_url,
        "code_challenge": challenge,
        "code_challenge_method": "S256",
    });
    let mut started = client.call("auth/authorization_url", args.clone()).await;
    let refused = |answer: &Result<Value, ApiError>| !matches!(answer, Ok(a) if a.get("authorization_url").is_some_and(Value::is_string));
    let mut state = None;
    if refused(&started) {
        // An older server: without the challenge, it takes the plain flow.
        if let Some(args) = args.as_object_mut() {
            args.remove("code_challenge");
            args.remove("code_challenge_method");
        }
        started = client.call("auth/authorization_url", args).await;
    } else if let Ok(answer) = &started {
        state = answer
            .get("state")
            .and_then(Value::as_str)
            .map(str::to_owned);
    }
    let answer = started.map_err(|e| e.to_string())?;
    let Some(address) = answer.get("authorization_url").and_then(Value::as_str) else {
        let reason = answer.get("error").and_then(Value::as_str);
        return Err(reason
            .unwrap_or(tr!("The server cannot sign in with the browser."))
            .to_owned());
    };
    // The address goes to the shell, so only ever a web page.
    if !Url::parse(address).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
        return Err(tr!("The server gave an address that is not a web page.").into());
    }
    open(address);

    let returned = tokio::time::timeout(BROWSER_TIMEOUT, wait_for_browser(&listener, &path))
        .await
        .map_err(|_| tr!("The sign-in in the browser took too long.").to_owned())??;
    match (state, returned.state) {
        (Some(expected), Some(state)) => {
            if state != expected {
                return Err(tr!("The browser came back from another sign-in. Try again.").into());
            }
            let answer = client
                .call(
                    "auth/exchange",
                    json!({
                        "state": state, "code": returned.code,
                        "code_verifier": verifier, "device_name": device_name(),
                    }),
                )
                .await
                .map_err(|e| e.to_string())?;
            token_from(&answer)
        }
        (Some(_), None) => {
            Err(tr!("The browser came back without the sign-in's state. Try again.").into())
        }
        (None, _) => Ok(returned.code),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Returned {
    code: String,
    state: Option<String>,
}

async fn wait_for_browser(listener: &TcpListener, path: &str) -> Result<Returned, String> {
    loop {
        let (mut stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
        // Browsers open spare connections and ask for icons: a request that
        // isn't ours, or never comes, mustn't hold up the one that is.
        let read = tokio::time::timeout(Duration::from_secs(5), read_target(&mut stream)).await;
        let Ok(Some(target)) = read else { continue };
        match parse_return(&target, path) {
            Some(result) => {
                let (title, text) = match &result {
                    Ok(_) => (
                        tr!("Signed in"),
                        tr!("You are signed in. Close this page and return to Monsun."),
                    ),
                    Err(_) => (
                        tr!("Sign-in failed"),
                        tr!("The sign-in did not work. Return to Monsun and try again."),
                    ),
                };
                respond(&mut stream, "200 OK", title, text).await;
                return result;
            }
            None => {
                respond(
                    &mut stream,
                    "404 Not Found",
                    tr!("Not found"),
                    tr!("There is nothing here."),
                )
                .await
            }
        }
    }
}

/// The path and query of an HTTP request.
async fn read_target(stream: &mut TcpStream) -> Option<String> {
    let mut data = Vec::new();
    let mut buffer = [0u8; 4096];
    while !data.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut buffer).await.ok()?;
        if n == 0 || data.len() > 64 * 1024 {
            return None;
        }
        data.extend_from_slice(&buffer[..n]);
    }
    let text = String::from_utf8_lossy(&data);
    let mut words = text.lines().next()?.split(' ');
    (words.next()? == "GET")
        .then(|| words.next().map(str::to_owned))
        .flatten()
}

fn parse_return(target: &str, path: &str) -> Option<Result<Returned, String>> {
    let url = Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != path {
        return None;
    }
    let value = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    Some(match value("code").filter(|c| !c.is_empty()) {
        Some(code) => Ok(Returned {
            code,
            state: value("state"),
        }),
        None => Err(value("error_description")
            .or_else(|| value("error"))
            .unwrap_or_else(|| tr!("The browser came back without a sign-in.").into())),
    })
}

async fn respond(stream: &mut TcpStream, status: &str, title: &str, text: &str) {
    let language = crate::i18n::language().id();
    let body = format!(
        "<!DOCTYPE html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><title>{title} - Monsun</title></head>\
         <body><main><h1>{title}</h1><p>{text}</p></main></body></html>"
    );
    // The address holds the sign-in: keep it out of caches and referrers.
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body.as_bytes()).await;
    let _ = stream.shutdown().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browsers_return_is_read() {
        assert_eq!(
            parse_return("/signin/abc?code=t%2B1&state=s", "/signin/abc"),
            Some(Ok(Returned {
                code: "t+1".into(),
                state: Some("s".into())
            }))
        );
        assert_eq!(
            parse_return(
                "/signin/abc?error=denied&error_description=Not%20you",
                "/signin/abc"
            ),
            Some(Err("Not you".into()))
        );
        assert_eq!(parse_return("/favicon.ico", "/signin/abc"), None);
        assert_eq!(parse_return("/signin/other?code=x", "/signin/abc"), None);
    }

    #[test]
    fn a_refused_password_gives_the_servers_reason() {
        assert_eq!(
            token_from(&json!({"success": true, "access_token": "t"})),
            Ok("t".into())
        );
        assert_eq!(
            token_from(&json!({"success": false, "error": "Invalid"})),
            Err("Invalid".into())
        );
    }

    #[test]
    fn sign_in_providers_are_listed() {
        let list = json!([
            {"provider_id": "builtin", "requires_redirect": false},
            {"provider_id": "homeassistant", "requires_redirect": true},
        ]);
        let providers = parse_providers(&list);
        assert_eq!(providers.len(), 2);
        assert!(!providers[0].in_browser && providers[1].in_browser);
    }

    #[tokio::test]
    async fn stray_requests_do_not_end_the_wait() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let browser = tokio::spawn(async move {
            for target in ["/favicon.ico", "/signin/abc?code=token"] {
                let mut stream = TcpStream::connect(address).await.unwrap();
                stream
                    .write_all(format!("GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
                    .await
                    .unwrap();
                let mut answer = String::new();
                stream.read_to_string(&mut answer).await.unwrap();
            }
        });
        let returned = wait_for_browser(&listener, "/signin/abc").await.unwrap();
        assert_eq!(returned.code, "token");
        browser.await.unwrap();
    }
}
