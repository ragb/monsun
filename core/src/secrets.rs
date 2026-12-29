//! The access token, kept in Windows' Credential Manager or the macOS keychain.

use anyhow::{Context, Result};
use keyring::{Entry, Error};

const SERVICE: &str = "monsun";

fn entry(server_id: &str) -> Result<Entry> {
    Entry::new(SERVICE, server_id).context(tr!("opening the credential store"))
}

pub fn load(server_id: &str) -> Option<String> {
    if server_id.is_empty() {
        return None;
    }
    match entry(server_id).and_then(|e| Ok(e.get_password()?)) {
        Ok(token) => Some(token),
        Err(e) => {
            if !matches!(e.downcast_ref::<Error>(), Some(Error::NoEntry)) {
                tracing::warn!("cannot read the saved sign-in: {e:#}");
            }
            None
        }
    }
}

pub fn store(server_id: &str, token: &str) -> Result<()> {
    entry(server_id)?
        .set_password(token)
        .context(tr!("saving the sign-in"))
}

pub fn clear(server_id: &str) -> Result<()> {
    if server_id.is_empty() {
        return Ok(());
    }
    match entry(server_id)?.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(e) => Err(e).context(tr!("removing the saved sign-in")),
    }
}
