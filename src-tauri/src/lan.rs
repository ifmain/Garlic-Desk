//! Local discovery for Garlic Desk codes bound to an Iroh endpoint key.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const LAN_PORT: u16 = 47777;

fn peer_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let map = load_peers_from_disk();
        Mutex::new(map)
    })
}

static ANDROID_PEERS_PATH: OnceLock<std::path::PathBuf> = OnceLock::new();

pub fn set_android_data_dir(dir: std::path::PathBuf) {
    let _ = ANDROID_PEERS_PATH.set(dir.join("peers.json"));
}

fn peers_path() -> std::path::PathBuf {
    if let Some(path) = ANDROID_PEERS_PATH.get() {
        return path.clone();
    }
    let base = std::env::var("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    base.join("Garlic Desk").join("peers.json")
}

fn load_peers_from_disk() -> HashMap<String, String> {
    std::fs::read_to_string(peers_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_peers_to_disk(map: &HashMap<String, String>) {
    let path = peers_path();
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    if let Ok(json) = serde_json::to_string_pretty(map) {
        let _ = std::fs::write(path, json);
    }
}

pub fn remember_peer(short_id: &str, endpoint_id: &str) {
    if short_id.len() != CODE_LEN || short_id_from_endpoint(endpoint_id) != short_id {
        return;
    }
    if let Ok(mut map) = peer_cache().lock() {
        if map.get(short_id) != Some(&endpoint_id.to_string()) {
            map.insert(short_id.to_string(), endpoint_id.to_string());
            save_peers_to_disk(&map);
        }
    }
}

pub fn cached_peer(short_id: &str) -> Option<String> {
    peer_cache().lock().ok()?.get(short_id)
        .filter(|endpoint| short_id_from_endpoint(endpoint) == short_id).cloned()
}

/// Host advertises and answers lookups on a fixed LAN port.
pub fn spawn_lan(short_id: String, endpoint_id: String) -> Arc<AtomicBool> {
    let running = Arc::new(AtomicBool::new(true));
    let flag = running.clone();
    std::thread::spawn(move || {
        let Ok(socket) = bind_host() else {
            tracing::warn!("lan bind failed on {LAN_PORT} — kısa ID LAN keşfi kapalı");
            return;
        };
        let _ = socket.set_read_timeout(Some(Duration::from_millis(200)));
        let hello = format!("PDHELLO|{short_id}|{endpoint_id}");
        let dest = SocketAddr::from((Ipv4Addr::BROADCAST, LAN_PORT));
        let mut last_hello = Instant::now() - Duration::from_secs(10);
        let mut buf = [0u8; 512];

        remember_peer(&short_id, &endpoint_id);

        while flag.load(Ordering::SeqCst) {
            if last_hello.elapsed() >= Duration::from_millis(600) {
                let _ = socket.send_to(hello.as_bytes(), dest);
                let _ = socket.send_to(
                    hello.as_bytes(),
                    SocketAddr::from((Ipv4Addr::LOCALHOST, LAN_PORT)),
                );
                last_hello = Instant::now();
            }
            if let Ok((n, from)) = socket.recv_from(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..n]).trim().to_string();
                if let Some(rest) = text.strip_prefix("PDLOOKUP|") {
                    if rest == short_id {
                        let reply = format!("PDFOUND|{short_id}|{endpoint_id}");
                        let _ = socket.send_to(reply.as_bytes(), from);
                    }
                } else if let Some(rest) = text.strip_prefix("PDHELLO|") {
                    let mut parts = rest.split('|');
                    let sid = parts.next().unwrap_or("");
                    let ep = parts.next().unwrap_or("");
                    if !sid.is_empty() && !ep.is_empty() {
                        remember_peer(sid, ep);
                    }
                }
            }
        }
    });
    running
}

/// Resolve a short ID. Uses cache, then LAN query from an ephemeral port.
pub fn lookup_short_id(short_id: &str, timeout: Duration) -> Option<String> {
    if let Some(ep) = cached_peer(short_id) {
        return Some(ep);
    }

    // Client must NOT bind the host port — ephemeral socket avoids clash with local host.
    let socket = match UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("lookup socket failed: {e}");
            return cached_peer(short_id);
        }
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(100)));

    let query = format!("PDLOOKUP|{short_id}");
    let mut destinations = vec![Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST];
    for interface in netdev::get_interfaces() {
        if interface.is_up() && !interface.is_loopback() {
            destinations.extend(interface.ipv4.iter()
                .filter(|network| network.prefix_len() < 31)
                .map(|network| network.broadcast()));
        }
    }
    destinations.sort_unstable();
    destinations.dedup();

    let deadline = Instant::now() + timeout;
    let mut buf = [0u8; 512];
    let mut next_query = Instant::now();
    while Instant::now() < deadline {
        if Instant::now() >= next_query {
            for ip in &destinations {
                let _ = socket.send_to(query.as_bytes(), SocketAddr::from((*ip, LAN_PORT)));
            }
            next_query = Instant::now() + Duration::from_millis(450);
        }
        if let Ok((n, _)) = socket.recv_from(&mut buf) {
            let text = String::from_utf8_lossy(&buf[..n]).trim().to_string();
            for prefix in ["PDFOUND|", "PDHELLO|"] {
                if let Some(rest) = text.strip_prefix(prefix) {
                    let mut parts = rest.split('|');
                    let sid = parts.next().unwrap_or("");
                    let ep = parts.next().unwrap_or("");
                    if sid.len() == CODE_LEN && short_id_from_endpoint(ep) == sid {
                        remember_peer(sid, ep);
                        if sid == short_id {
                            return Some(ep.to_string());
                        }
                    }
                }
            }
        }
        if let Some(ep) = cached_peer(short_id) {
            return Some(ep);
        }
    }
    cached_peer(short_id)
}

fn bind_host() -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, LAN_PORT)))?;
    socket.set_broadcast(true)?;
    Ok(socket)
}

const CODE_LEN: usize = 20;

pub fn normalize_short_id(input: &str) -> Option<String> {
    let input = input.to_ascii_uppercase();
    let code: String = input.trim().strip_prefix("GD-")?.chars()
        .filter(|c| *c != '-' && !c.is_ascii_whitespace()).collect();
    (code.len() == CODE_LEN && code.bytes().all(|b| b.is_ascii_hexdigit())).then_some(code)
}

pub fn format_short_id(id: &str) -> String {
    let mut formatted = String::from("GD");
    for group in id.as_bytes().chunks(4) {
        formatted.push('-');
        formatted.push_str(std::str::from_utf8(group).expect("ASCII endpoint code"));
    }
    formatted
}

pub fn short_id_from_endpoint(endpoint: &str) -> String {
    let Ok(key) = endpoint.parse::<iroh::EndpointId>() else { return String::new(); };
    use std::fmt::Write;
    let mut code = String::with_capacity(CODE_LEN);
    for byte in &key.as_bytes()[..CODE_LEN / 2] {
        write!(&mut code, "{byte:02X}").expect("writing to String cannot fail");
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatted_code_matches_only_its_endpoint() {
        let first = iroh::SecretKey::generate().public().to_string();
        let second = iroh::SecretKey::generate().public().to_string();
        let code = short_id_from_endpoint(&first);
        assert_eq!(normalize_short_id(&format_short_id(&code).to_lowercase()), Some(code.clone()));
        assert_ne!(code, short_id_from_endpoint(&second));
        assert_eq!(normalize_short_id("GD-FFFF"), None);
    }
}
