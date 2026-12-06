//! Access control: password, one-time approval, view-only sessions.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::oneshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessSettings {
    pub password: Option<String>,
}

impl Default for AccessSettings {
    fn default() -> Self {
        Self { password: None }
    }
}

fn settings_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("Garlic Desk").join("access.json")
}

fn store() -> &'static Mutex<AccessSettings> {
    static S: OnceLock<Mutex<AccessSettings>> = OnceLock::new();
    S.get_or_init(|| {
        let s = std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Mutex::new(s)
    })
}

fn save_to_disk(s: &AccessSettings) -> std::io::Result<()> {
    let path = settings_path();
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let mut v = serde_json::to_value(s).unwrap_or_default();
    if let Some(obj) = v.as_object_mut() {
        obj.insert("schema".into(), serde_json::json!(2));
    }
    std::fs::write(path, serde_json::to_string_pretty(&v)?)
}

pub fn load() -> AccessSettings {
    store().lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn save(s: AccessSettings) {
    if let Ok(mut g) = store().lock() {
        *g = s.clone();
    }
    let _ = save_to_disk(&s);
}

pub fn set_password(pw: Option<String>) {
    let mut s = load();
    s.password = pw.filter(|p| !p.trim().is_empty()).map(|p| p.trim().to_string());
    save(s);
}

pub fn check_password(client_pw: Option<&str>) -> Result<(), String> {
    let s = load();
    match &s.password {
        None => Ok(()),
        Some(expected) => {
            let got = client_pw.unwrap_or("");
            if got == expected {
                Ok(())
            } else {
                Err("WRONG_PASSWORD".into())
            }
        }
    }
}

/// Pending approval waiters: peer_id → oneshot sender.
type Pending = Mutex<std::collections::HashMap<String, Option<oneshot::Sender<bool>>>>;

fn pending() -> &'static Pending {
    static P: OnceLock<Pending> = OnceLock::new();
    P.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Host UI answers via `answer_connection`.
pub async fn wait_approval(peer_hex: &str, timeout: Duration, notify: impl FnOnce()) -> bool {
    let (tx, rx) = oneshot::channel();
    {
        let Ok(mut map) = pending().lock() else { return false; };
        if map.contains_key(peer_hex) { return false; }
        map.insert(peer_hex.to_string(), Some(tx));
    }
    notify();
    let result = tokio::time::timeout(timeout, rx).await;
    let Ok(mut map) = pending().lock() else { return false; };
    map.remove(peer_hex);
    matches!(result, Ok(Ok(true)))
}

pub fn answer_connection(peer_hex: &str, allow: bool) {
    if let Ok(mut map) = pending().lock() {
        if let Some(tx) = map.get_mut(peer_hex).and_then(Option::take) {
            let _ = tx.send(allow);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn approval_must_be_given_to_an_existing_request() {
        let timeout = Duration::from_millis(20);
        answer_connection("approved", true);
        assert!(!wait_approval("approved", timeout, || {}).await);
        assert!(wait_approval("approved", timeout, || answer_connection("approved", true)).await);
        assert!(!wait_approval("declined", timeout, || answer_connection("declined", false)).await);
    }
}
