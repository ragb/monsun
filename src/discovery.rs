//! Finding Music Assistant servers on the local network.

use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};

const SERVICE: &str = "_mass._tcp.local.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub url: String,
}

/// Looks for servers for `time`. Blocks, so run it on a background thread.
pub fn find(time: Duration) -> Result<Vec<Server>, String> {
    let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
    let events = daemon.browse(SERVICE).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + time;
    let mut servers: Vec<Server> = Vec::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let Ok(event) = events.recv_timeout(left) else {
            break;
        };
        let ServiceEvent::ServiceResolved(info) = event else {
            continue;
        };
        let address = info
            .get_addresses_v4()
            .into_iter()
            .next()
            .map(|ip| format!("http://{ip}:{}", info.get_port()));
        let advertised = ["internal_url", "base_url"]
            .iter()
            .filter_map(|key| info.get_property_val_str(key))
            .find(|url| url.starts_with("http://") || url.starts_with("https://"))
            .map(|url| url.trim_end_matches('/').to_owned());
        let Some(url) = advertised.or(address) else {
            continue;
        };
        if servers.iter().any(|s| s.url == url) {
            continue;
        }
        let name = info
            .get_property_val_str("name")
            .or_else(|| info.get_property_val_str("friendly_name"))
            .filter(|n| !n.is_empty())
            .unwrap_or("Music Assistant")
            .to_owned();
        servers.push(Server { name, url });
    }
    let _ = daemon.shutdown();
    Ok(servers)
}
