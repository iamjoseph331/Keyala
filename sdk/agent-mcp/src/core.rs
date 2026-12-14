//! Shared core of the CLI and the MCP server: saved connection, token store, HTTP and the local journal
//! (docs/keyala-for-agents.md §9, §14). The journal never holds a prompt, a result or a token.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Keychain service name; the account is the server URL.
const SERVICE: &str = "io.keyala.agent";
/// Finished journal entries are kept this long; unresolved ones are never pruned.
const JOURNAL_KEEP_SECS: u64 = 7 * 24 * 3600;

pub type Res<T> = Result<T, String>;

pub fn home() -> PathBuf {
    if let Ok(h) = std::env::var("KEYALA_AGENT_HOME") {
        return h.into();
    }
    let base = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()));
    if cfg!(target_os = "macos") {
        base.join("Library/Application Support/keyala-agent")
    } else {
        base.join(".config/keyala-agent")
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha_hex(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}

fn write_atomic(path: &PathBuf, bytes: &[u8]) -> Res<()> {
    let dir = path.parent().ok_or("bad path")?;
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, path)).map_err(|e| format!("{}: {e}", path.display()))
}

/// Only https, except a server on this machine (tests, local development).
pub fn check_server(url: &str) -> Res<String> {
    let u = url.trim().trim_end_matches('/').to_string();
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"]
        .iter()
        .any(|p| u.strip_prefix(p).is_some_and(|r| r.is_empty() || r.starts_with(':') || r.starts_with('/')));
    if u.starts_with("https://") || local {
        Ok(u)
    } else {
        Err(format!("server must be an https:// URL, got {u}"))
    }
}

// ---------- saved connection ----------

pub struct Config {
    pub server: String,
    pub grant_id: String,
    pub vendor: String,
}

pub fn load_config() -> Option<Config> {
    let v: Value = serde_json::from_slice(&fs::read(home().join("config.json")).ok()?).ok()?;
    Some(Config {
        server: v["server"].as_str()?.into(),
        grant_id: v["grant_id"].as_str()?.into(),
        vendor: v["vendor"].as_str()?.into(),
    })
}

pub fn save_config(c: &Config) -> Res<()> {
    let v = json!({"server": c.server, "grant_id": c.grant_id, "vendor": c.vendor});
    write_atomic(&home().join("config.json"), v.to_string().as_bytes())
}

// ---------- grant token store ----------
// macOS Keychain. Restricting the item to the signed binary is gate G2 (docs §14, §16).

/// Debug builds only: a plain file instead of the Keychain, so automated tests never raise Keychain dialogs.
fn insecure_file() -> Option<PathBuf> {
    let on = cfg!(debug_assertions) && std::env::var("KEYALA_AGENT_INSECURE_FILE_STORE").as_deref() == Ok("1");
    on.then(|| home().join("token.insecure"))
}

pub fn store_token(server: &str, token: &str) -> Res<()> {
    if let Some(p) = insecure_file() {
        return write_atomic(&p, token.as_bytes());
    }
    keychain::set(server, token)
}

pub fn load_token(server: &str) -> Option<String> {
    match insecure_file() {
        Some(p) => fs::read_to_string(p).ok(),
        None => keychain::get(server),
    }
}

#[cfg(target_os = "macos")]
mod keychain {
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};
    pub fn set(server: &str, token: &str) -> super::Res<()> {
        let _ = delete_generic_password(super::SERVICE, server);
        set_generic_password(super::SERVICE, server, token.as_bytes()).map_err(|e| format!("Keychain: {e}"))
    }
    pub fn get(server: &str) -> Option<String> {
        String::from_utf8(get_generic_password(super::SERVICE, server).ok()?).ok()
    }
}

#[cfg(not(target_os = "macos"))]
mod keychain {
    pub fn set(_: &str, _: &str) -> super::Res<()> {
        Err("keyala-agent keeps its token in the macOS Keychain; this system is not supported yet".into())
    }
    pub fn get(_: &str) -> Option<String> {
        None
    }
}

// ---------- HTTP ----------

pub struct Resp {
    pub status: u16,
    /// `X-Keyala-Request-Id`: the server created (or found) a request record
    pub request_id: Option<String>,
    pub body: Value,
}

impl Resp {
    pub fn err_type(&self) -> &str {
        self.body["error"]["type"].as_str().unwrap_or("")
    }
    pub fn err_text(&self) -> String {
        let m = self.body["error"]["message"].as_str().unwrap_or("");
        format!("{} {} {m}", self.status, self.err_type())
    }
}

pub struct Api {
    pub server: String,
    token: Option<String>,
    http: reqwest::blocking::Client,
}

impl Api {
    pub fn new(server: &str, token: Option<String>) -> Api {
        let http = reqwest::blocking::Client::builder()
            // short: a tool call's deadline (45 s) plus one request must stay under Codex's 60 s tool timeout
            .timeout(Duration::from_secs(10))
            .user_agent(concat!("keyala-agent/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("http client");
        Api { server: server.into(), token, http }
    }

    /// `Err` only when no HTTP answer arrived (the request may or may not have reached the server).
    pub fn send(&self, method: &str, path: &str, body: Option<&[u8]>, headers: &[(&str, &str)]) -> Res<Resp> {
        let url = format!("{}{path}", self.server);
        let mut rb = if method == "POST" { self.http.post(&url) } else { self.http.get(&url) };
        if let Some(t) = &self.token {
            rb = rb.bearer_auth(t);
        }
        for (k, v) in headers {
            rb = rb.header(*k, *v);
        }
        if let Some(b) = body {
            rb = rb.header("Content-Type", "application/json").body(b.to_vec());
        }
        let r = rb.send().map_err(|e| format!("no answer from {}: {e}", self.server))?;
        let status = r.status().as_u16();
        let request_id = r
            .headers()
            .get("x-keyala-request-id")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = r.bytes().map_err(|e| format!("reading the answer: {e}"))?;
        let body = serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()));
        Ok(Resp { status, request_id, body })
    }

    pub fn get(&self, path: &str) -> Res<Resp> {
        self.send("GET", path, None, &[])
    }
}

// ---------- journal ----------
// One file per server and grant. Written before a call is submitted; lets a restarted agent find its calls.

fn journal_path(c: &Config) -> PathBuf {
    let g: String = c.grant_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    home().join("journal").join(format!("{}-{g}.json", &sha_hex(c.server.as_bytes())[..8]))
}

fn finished(status: &str) -> bool {
    matches!(status, "completed" | "failed" | "denied" | "expired" | "rejected")
}

pub fn journal(c: &Config) -> Vec<Value> {
    let all: Vec<Value> = fs::read(journal_path(c)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let cutoff = now().saturating_sub(JOURNAL_KEEP_SECS);
    all.into_iter()
        .filter(|e| !finished(e["status"].as_str().unwrap_or("")) || e["at"].as_u64().unwrap_or(0) >= cutoff)
        .collect()
}

/// Merges `fields` into the entry with this operation id (creating it), stamps `at`, and saves.
pub fn journal_put(c: &Config, op: &str, fields: Value) {
    let mut all = journal(c);
    let i = all.iter().position(|e| e["op"] == op).unwrap_or_else(|| {
        all.push(json!({"op": op}));
        all.len() - 1
    });
    if let (Some(e), Some(f)) = (all[i].as_object_mut(), fields.as_object()) {
        e.extend(f.clone());
        e.insert("at".into(), now().into());
    }
    if let Err(e) = write_atomic(&journal_path(c), Value::from(all).to_string().as_bytes()) {
        eprintln!("keyala-agent: could not write the journal: {e}");
    }
}

pub fn unresolved(c: &Config) -> Vec<Value> {
    journal(c).into_iter().filter(|e| !finished(e["status"].as_str().unwrap_or(""))).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn server_must_be_https_or_this_machine() {
        let ok = |u: &str| super::check_server(u).is_ok();
        assert!(ok("https://app.keyala.io/") && ok("http://localhost:18797") && ok("http://127.0.0.1"));
        assert!(!ok("http://app.keyala.io") && !ok("http://localhost.evil.com") && !ok("ftp://x"));
        assert_eq!(super::check_server("https://a.io/").unwrap(), "https://a.io");
    }
}
