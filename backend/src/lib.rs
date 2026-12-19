//! Keyala server: lets users lend an API key to apps, approving calls from their phone.
mod agent;
mod apns;
mod apple;
mod console;
mod coupons;
mod enroll;
mod extended;
pub mod fcm;
mod keys;
mod mockseed;
mod oauth;
mod ops;
mod passkey;
mod plaza;
pub mod pricing;
mod proxy;
mod push;
mod records;
mod routes;
mod statements;
mod usage;
mod usage_connections;

use aes_gcm::{
    aead::{Aead, AeadCore, KeyInit, OsRng, Payload},
    Aes256Gcm, Key, Nonce,
};
use axum::{
    body::Bytes,
    extract::{FromRequest, Request},
    http::{HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, patch, post, put},
    Json, Router,
};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use sqlx::{sqlite::SqliteConnectOptions, SqliteConnection, SqlitePool};
use std::{
    collections::HashMap,
    str::FromStr,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::broadcast;

// ---------- config & state ----------

pub struct Config {
    pub database_url: String,
    pub master_key: [u8; 32],
    pub dev_login: bool,
    pub vendor_mock: bool,
    pub public_url: String,
    /// operator asserts pricing.rs was checked against vendor pricing (KEYALA_PRICES_VERIFIED=1)
    pub prices_verified: bool,
    /// Keyala For Agents on (KEYALA_AGENTS=1). Off: agent and Gemini routes are 404, Gemini is not offered or
    /// storable, and existing agent grants are refused (403 agents_disabled).
    pub agents: bool,
    /// Extended Access (KEYALA_EXTENDED_ACCESS=1): longer approval waits and agent connections an account opts in
    /// to. Only honoured when KEYALA_PUBLIC_URL is staging or local (`mock_host_ok`); production is always off.
    pub extended_access: bool,
    pub apple_bundle_id: String,
    /// Apple developer team, for the universal-link association file (KEYALA_APPLE_TEAM_ID)
    pub apple_team_id: String,
    /// Apple signing keys; overridable (KEYALA_APPLE_JWKS_URL) so tests can serve their own
    pub apple_jwks_url: String,
    pub apns: Option<apns::ApnsCfg>,
    /// FCM HTTP v1 push for Android (KEYALA_FCM_SERVICE_ACCOUNT_JSON, optional KEYALA_FCM_PROJECT_ID). None = no Android push.
    pub fcm: Option<fcm::FcmCfg>,
    /// Google OAuth client IDs accepted as ID-token audience (KEYALA_GOOGLE_CLIENT_IDS, comma
    /// separated: iOS, Android, web). Empty = Google sign-in off (404).
    pub google_client_ids: Vec<String>,
    /// overridable (KEYALA_GOOGLE_JWKS_URL) so tests can serve their own
    pub google_jwks_url: String,
    /// WebAuthn relying party = the host passkeys are bound to (KEYALA_PASSKEY_RP_ID, default the
    /// host of KEYALA_PUBLIC_URL). Changing it orphans every stored passkey.
    pub passkey_rp_id: String,
    /// accepted clientDataJSON origins: `https://{rp_id}`, KEYALA_PASSKEY_ORIGINS (comma separated),
    /// and `android:apk-key-hash:…` for each KEYALA_ANDROID_CERT_SHA256
    pub passkey_origins: Vec<String>,
    /// (package, SHA-256 cert fingerprints) for /.well-known/assetlinks.json (KEYALA_ANDROID_PACKAGE
    /// + KEYALA_ANDROID_CERT_SHA256 as `AB:CD:…`, comma separated). None = 404.
    pub android_app: Option<(String, Vec<String>)>,
    /// Browser apps declared by the operator (KEYALA_PUBLIC_APPS), upserted on every start so they
    /// survive a database reset (Render free plan). Lets a static page ship a fixed app id.
    pub public_apps: Vec<PublicApp>,
    /// Header a trusted edge in front of the server sets to the client's country (KEYALA_COUNTRY_HEADER,
    /// e.g. cf-ipcountry). Unset = no country in reports; clients could otherwise forge it.
    pub country_header: Option<String>,
    /// One operator-provisioned password account (KEYALA_PASSWORD_LOGIN=`username:sha256hex(password)`),
    /// a fallback while Sign in with Apple is unavailable. Unset = `POST /v1/auth/password` is 404.
    pub password_login: Option<(String, [u8; 32])>,
    /// The staging sample account (KEYALA_MOCK_LOGIN=`username:sha256hex(password)`, same format as above): a separate
    /// `{username}@mock.invalid` account whose transport is mock. Its sample data (keys, history, Plaza listings, sample
    /// coupons) is created once and versioned per account (`users.mock_fixtures`), never rebuilt on later starts.
    /// Only accepted when `KEYALA_PUBLIC_URL` is staging or a local address (`mock_host_ok`). Unset = inert.
    pub mock_login: Option<(String, [u8; 32])>,
    /// Sign in with Apple key for revoking tokens on account deletion: (key id, .p8 PEM). Optional.
    pub apple_signin_key: Option<(String, String)>,
    /// Apple's auth host, overridable so tests can serve a local one
    pub apple_auth_url: String,
    /// Operator switch (KEYALA_PAUSE_UPSTREAM=1, or a `PAUSE_UPSTREAM` file beside the database): no new upstream calls.
    pub pause_upstream: bool,
    /// In-process backups: directory (KEYALA_BACKUP_DIR), how many to keep, and how often.
    pub backup_dir: Option<std::path::PathBuf>,
    pub backup_keep: usize,
    pub backup_interval: Duration,
    /// Disk headroom (KEYALA_MIN_FREE_MB, default 100, 0 = off): below it beside the database, new proxy calls
    /// answer 503 storage_low and backups are skipped, before SQLite or a backup runs out of space half way.
    pub min_free_mb: u64,
    /// Coupon notification email (KEYALA_RESEND_API_KEY + KEYALA_EMAIL_FROM). The endpoint is fixed to
    /// https://api.resend.com/emails; nothing configurable can point it elsewhere. Unset = email off.
    pub resend_api_key: Option<String>,
    pub email_from: Option<String>,
    /// KEYALA_EMAIL_MOCK=1: "send" by recording the message as sent/mock in the outbox. No network.
    pub email_mock: bool,
    /// Plaza, the reviewed public app list (KEYALA_PLAZA_ENABLED=1; off = its routes are 404)
    pub plaza_enabled: bool,
    /// Stable identities allowed to review Plaza submissions (KEYALA_PLAZA_REVIEWERS, comma separated):
    /// `google:<sub>`, `apple:<sub>` or `password:<operator username>`; never emails or user ids. Empty = nobody can review, so nothing ever becomes public.
    pub plaza_reviewers: Vec<String>,
    /// Stable identities allowed to see the operator dashboard (KEYALA_OPERATORS, same format as
    /// KEYALA_PLAZA_REVIEWERS). Empty = nobody.
    pub operators: Vec<String>,
}

#[derive(Deserialize, Clone)]
pub struct PublicApp {
    pub id: String,
    pub name: String,
    pub homepage: Option<String>,
    pub allowed_origins: Vec<String>,
}

/// A web origin as browsers send it: `https://host[:port]`, or `http://` for localhost only. No path.
pub fn origin_ok(o: &str) -> bool {
    let (https, rest) = match (o.strip_prefix("https://"), o.strip_prefix("http://")) {
        (Some(r), _) => (true, r),
        (_, Some(r)) => (false, r),
        _ => return false,
    };
    let host = match rest.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => rest,
    };
    let chars = rest
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-:[]".contains(&b));
    o.len() <= 200
        && !host.is_empty()
        && chars
        && (https || matches!(host, "localhost" | "127.0.0.1" | "[::1]"))
}
pub fn origins_ok(v: &[String]) -> bool {
    !v.is_empty() && v.len() <= 10 && v.iter().all(|o| origin_ok(o))
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let mk = env("KEYALA_MASTER_KEY")
            .or_else(|| env("MK_MASTER_KEY"))
            .ok_or("KEYALA_MASTER_KEY is required: generate one with `openssl rand -base64 32`")?;
        let master_key: [u8; 32] = STANDARD
            .decode(mk.trim())
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or(
                "KEYALA_MASTER_KEY must be base64 of exactly 32 bytes (`openssl rand -base64 32`)",
            )?;
        let public_url = env("KEYALA_PUBLIC_URL")
            .or_else(|| env("RENDER_EXTERNAL_URL"))
            .unwrap_or_else(|| "http://localhost:8080".into())
            .trim_end_matches('/')
            .to_string();
        let list = |k: &str| -> Vec<String> {
            env(k)
                .map(|v| {
                    v.split(',')
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty())
                        .collect()
                })
                .unwrap_or_default()
        };
        let rp_id = env("KEYALA_PASSKEY_RP_ID").unwrap_or_else(|| {
            let host = public_url.split("://").nth(1).unwrap_or(&public_url);
            host.split(['/', ':'])
                .next()
                .unwrap_or("localhost")
                .to_string()
        });
        let certs = list("KEYALA_ANDROID_CERT_SHA256");
        let mut origins = vec![format!("https://{rp_id}")];
        origins.extend(list("KEYALA_PASSKEY_ORIGINS"));
        for c in &certs {
            let raw: Option<Vec<u8>> = c
                .split(':')
                .map(|b| u8::from_str_radix(b, 16).ok())
                .collect();
            match raw.filter(|r| r.len() == 32) {
                Some(r) => origins.push(format!("android:apk-key-hash:{}", URL_SAFE_NO_PAD.encode(r))),
                None => return Err("KEYALA_ANDROID_CERT_SHA256 must be SHA-256 fingerprints like AB:CD:… (32 bytes), comma separated".into()),
            }
        }
        Ok(Config {
            google_client_ids: list("KEYALA_GOOGLE_CLIENT_IDS"),
            google_jwks_url: env("KEYALA_GOOGLE_JWKS_URL")
                .unwrap_or_else(|| "https://www.googleapis.com/oauth2/v3/certs".into()),
            passkey_rp_id: rp_id,
            passkey_origins: origins,
            android_app: match env("KEYALA_ANDROID_PACKAGE") {
                Some(p) if !certs.is_empty() => Some((p, certs)),
                Some(_) => {
                    return Err("KEYALA_ANDROID_PACKAGE needs KEYALA_ANDROID_CERT_SHA256".into())
                }
                None => None,
            },
            database_url: env("KEYALA_DATABASE_URL")
                .unwrap_or_else(|| "sqlite://keyala.db?mode=rwc".into()),
            master_key,
            dev_login: env("KEYALA_DEV_LOGIN").as_deref() == Some("1"),
            vendor_mock: env("KEYALA_VENDOR_MOCK").as_deref() == Some("1"),
            prices_verified: env("KEYALA_PRICES_VERIFIED").as_deref() == Some("1"),
            agents: env("KEYALA_AGENTS").as_deref() == Some("1"),
            extended_access: env("KEYALA_EXTENDED_ACCESS").as_deref() == Some("1")
                && {
                    let ok = mock_host_ok(&public_url);
                    if !ok {
                        eprintln!("KEYALA_EXTENDED_ACCESS ignored: only staging or local hosts may turn it on");
                    }
                    ok
                },
            apple_bundle_id: env("KEYALA_APPLE_BUNDLE_ID")
                .unwrap_or_else(|| "app.sorevan.masterkey".into()),
            apple_team_id: env("KEYALA_APPLE_TEAM_ID").unwrap_or_else(|| "83APHP8F76".into()),
            apple_jwks_url: env("KEYALA_APPLE_JWKS_URL")
                .unwrap_or_else(|| "https://appleid.apple.com/auth/keys".into()),
            apns: apns::ApnsCfg::from_env(&env),
            fcm: fcm::FcmCfg::from_env(&env)?,
            apple_signin_key: match (
                env("KEYALA_APPLE_SIGNIN_KEY_ID"),
                env("KEYALA_APPLE_SIGNIN_KEY_P8"),
            ) {
                (Some(k), Some(p)) => Some((k, p.replace("\\n", "\n"))),
                _ => None,
            },
            apple_auth_url: env("KEYALA_APPLE_AUTH_URL")
                .unwrap_or_else(|| "https://appleid.apple.com".into())
                .trim_end_matches('/')
                .to_string(),
            pause_upstream: env("KEYALA_PAUSE_UPSTREAM").as_deref() == Some("1"),
            backup_dir: env("KEYALA_BACKUP_DIR").map(Into::into),
            backup_keep: env("KEYALA_BACKUP_KEEP")
                .and_then(|v| v.parse().ok())
                .filter(|k| *k >= 1)
                .unwrap_or(7),
            backup_interval: Duration::from_secs(
                env("KEYALA_BACKUP_INTERVAL_SECS")
                    .and_then(|v| v.parse().ok())
                    .filter(|s| *s >= 1)
                    .unwrap_or(86_400),
            ),
            min_free_mb: env("KEYALA_MIN_FREE_MB")
                .and_then(|v| v.parse().ok())
                .unwrap_or(100),
            resend_api_key: env("KEYALA_RESEND_API_KEY"),
            email_from: env("KEYALA_EMAIL_FROM")
                .filter(|f| f.len() <= 200 && !f.contains(['\r', '\n'])),
            email_mock: env("KEYALA_EMAIL_MOCK").as_deref() == Some("1"),
            country_header: env("KEYALA_COUNTRY_HEADER").map(|h| h.to_ascii_lowercase()),
            password_login: match env("KEYALA_PASSWORD_LOGIN") {
                None => None,
                Some(v) => Some(user_hash("KEYALA_PASSWORD_LOGIN", &v)?),
            },
            mock_login: match env("KEYALA_MOCK_LOGIN") {
                None => None,
                Some(v) => {
                    let m = user_hash("KEYALA_MOCK_LOGIN", &v)?;
                    // never on production (or any host that is not staging / local), and never the operator's name
                    if !mock_host_ok(&public_url) {
                        return Err("KEYALA_MOCK_LOGIN is only accepted when KEYALA_PUBLIC_URL is https://staging.keyala.io or a localhost address".into());
                    }
                    if env("KEYALA_PASSWORD_LOGIN")
                        .and_then(|p| p.trim().split_once(':').map(|(u, _)| u.to_string()))
                        .is_some_and(|u| u == m.0)
                    {
                        return Err("KEYALA_MOCK_LOGIN must not use the same username as KEYALA_PASSWORD_LOGIN".into());
                    }
                    Some(m)
                }
            },
            public_apps: match env("KEYALA_PUBLIC_APPS") {
                None => vec![],
                Some(j) => {
                    let apps: Vec<PublicApp> = serde_json::from_str(&j).map_err(|_| "KEYALA_PUBLIC_APPS must be a JSON array of {id, name, homepage?, allowed_origins}")?;
                    for a in &apps {
                        let id_ok = a.id.starts_with("app_")
                            && a.id.len() <= 64
                            && a.id
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
                        if !id_ok
                            || a.name.trim().is_empty()
                            || a.name.len() > 100
                            || !origins_ok(&a.allowed_origins)
                        {
                            return Err(format!("KEYALA_PUBLIC_APPS: invalid app '{}' (id app_[A-Za-z0-9_-], name 1-100 chars, 1-10 origins like https://example.com)", a.id));
                        }
                    }
                    apps
                }
            },
            plaza_enabled: env("KEYALA_PLAZA_ENABLED").as_deref() == Some("1"),
            plaza_reviewers: list("KEYALA_PLAZA_REVIEWERS"),
            operators: list("KEYALA_OPERATORS"),
            public_url,
        })
    }
}

pub struct Inner {
    pub db: SqlitePool,
    pub cfg: Config,
    /// (user_id, event name, json) — each SSE stream filters by user.
    pub events: broadcast::Sender<(String, String, String)>,
    pub http: reqwest::Client,
    pub app_limits: Mutex<HashMap<String, Vec<std::time::Instant>>>,
    pub jwks: apple::JwksCache,
    pub google_jwks: apple::JwksCache,
    pub apns_jwt: apns::JwtCache,
    pub fcm_token: fcm::TokenCache,
    /// the mock mail transport (KEYALA_EMAIL_MOCK=1): records attempts, scripts provider statuses
    pub mail_mock: std::sync::Mutex<MailMock>,
}
impl Inner {
    /// Mock transport for this account: the global `KEYALA_VENDOR_MOCK` switch, or the account's stored
    /// `transport = 'mock'` (set once by `mockseed`, never by an endpoint, and kept whatever the env says later).
    /// An unknown account is an error (`RowNotFound`), never "live": a key check or a call racing the deletion of its
    /// account must not fall through to the real transport.
    pub async fn mock_transport(&self, user: &str) -> Result<bool, sqlx::Error> {
        if self.cfg.vendor_mock {
            return Ok(true);
        }
        let t: String = sqlx::query_scalar("SELECT transport FROM users WHERE id=?")
            .bind(user)
            .fetch_one(&self.db)
            .await?;
        Ok(t == "mock")
    }
}
pub type AppState = Arc<Inner>;

pub use coupons::{process_outbox, reconcile_hold, sweep_coupons, MailMock, SentMail};
pub use ops::snapshot_metrics;
pub use proxy::{purge_audio, purge_expired_content, send_request, sweep_stuck, RETENTION_DAYS};
pub use usage_connections::sweep as sweep_usage_snapshots;

pub async fn build_app(cfg: Config) -> Result<Router, Box<dyn std::error::Error>> {
    Ok(router(build_state(cfg).await?))
}

pub async fn build_state(cfg: Config) -> Result<AppState, Box<dyn std::error::Error>> {
    let opts = SqliteConnectOptions::from_str(&cfg.database_url)?
        .create_if_missing(true)
        .foreign_keys(true)
        // deleted rows (keys, prompts) are zeroed in the file, not left in free pages
        .pragma("secure_delete", "on")
        .busy_timeout(Duration::from_secs(10));
    let db = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    // one transaction: every old (user, vendor) key becomes a keys row with its own id, or nothing changes
    keys::migrate_legacy_keys(&db, &cfg.master_key).await?;
    // a crash mid-exchange: OpenRouter codes are single use, so never retry; say so instead
    sqlx::query("UPDATE oauth_flows SET status='failed', reason='interrupted', verifier=NULL WHERE status='exchanging'").execute(&db).await?;
    let state: AppState = Arc::new(Inner {
        db,
        cfg,
        events: broadcast::channel(256).0,
        http: reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .redirect(reqwest::redirect::Policy::none())
            .build()?,
        app_limits: Mutex::new(HashMap::new()),
        jwks: Default::default(),
        google_jwks: Default::default(),
        apns_jwt: Default::default(),
        fcm_token: Default::default(),
        mail_mock: Default::default(),
    });
    proxy::recover_sending(&state, true).await?;
    extended::clamp_when_off(&state).await?;
    coupons::startup(&state).await?;
    // retention first (nothing to encrypt that is due anyway), then encrypt rows written before 0013
    proxy::purge_expired_content(&state).await?;
    statements::sweep(&state).await?;
    usage_connections::sweep(&state).await?;
    if encrypt_legacy_requests(&state).await? > 0 {
        // one-time: rewrite the file so the old plaintext pages are gone too
        sqlx::query("VACUUM").execute(&state.db).await?;
    }
    for a in &state.cfg.public_apps {
        // the secret is random and discarded: declared apps are browser-only
        sqlx::query("INSERT INTO apps (id,name,homepage,secret_hash,allowed_origins,created_at) VALUES (?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET name=excluded.name, homepage=excluded.homepage, allowed_origins=excluded.allowed_origins")
            .bind(&a.id).bind(a.name.trim()).bind(&a.homepage).bind(hash_token(&new_token("keyala_app_"))).bind(serde_json::to_string(&a.allowed_origins)?).bind(now())
            .execute(&state.db).await?;
    }
    // the staging sample account: inert unless KEYALA_MOCK_LOGIN is set on staging / a local host
    mockseed::seed(&state).await?;
    if state.cfg.apns.is_none() {
        tracing::info!("APNs not configured (KEYALA_APNS_*): iOS push notifications are disabled");
    }
    if state.cfg.fcm.is_none() {
        tracing::info!(
            "FCM not configured (KEYALA_FCM_*): Android push notifications are disabled"
        );
    }
    // approved but never claimed = never sent, so sending is safe.
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM requests WHERE status='approved'")
        .fetch_all(&state.db)
        .await?;
    for id in ids {
        tokio::spawn(send_request(state.clone(), id));
    }
    tokio::spawn(proxy::sweeper(state.clone()));
    tokio::spawn(console::janitor(state.clone()));
    if state.cfg.backup_dir.is_some() {
        tokio::spawn(ops::backup_loop(state.clone()));
    }
    Ok(state)
}

/// CORS for developer endpoints only. They authenticate with bearer tokens, never cookies, so
/// allowing any origin exposes nothing a token holder couldn't already do; it lets static pages
/// (public clients) call Keyala directly. User endpoints (/v1/me) stay same-origin.
async fn cors(req: Request, next: Next) -> Response {
    let mut r = if req.method() == Method::OPTIONS {
        let mut r = StatusCode::NO_CONTENT.into_response();
        let h = r.headers_mut();
        h.insert(
            "access-control-allow-methods",
            HeaderValue::from_static("GET, POST, OPTIONS"),
        );
        h.insert("access-control-max-age", HeaderValue::from_static("600"));
        if let Some(v) = req.headers().get("access-control-request-headers") {
            h.insert("access-control-allow-headers", v.clone());
        }
        r
    } else {
        next.run(req).await
    };
    let h = r.headers_mut();
    h.insert("access-control-allow-origin", HeaderValue::from_static("*"));
    h.insert(
        "access-control-expose-headers",
        HeaderValue::from_static("x-keyala-request-id, x-request-id"),
    );
    r
}

/// The `type` of an API error response, left on the response for the access log.
#[derive(Clone, Copy)]
struct ErrType(&'static str);

/// One `event=http` line per request and `X-Request-Id` on every response. Only values the server chose are
/// written: the route template (never the path, which carries connect codes, enroll/login ids, OAuth state),
/// a known method, the status and the error type. No user id, address or header: join through the request id.
async fn access_log(req: Request, next: Next) -> Response {
    let route = req
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .map(|m| m.as_str().to_owned());
    if route.as_deref() == Some("/healthz") {
        return next.run(req).await;
    }
    let method = match *req.method() {
        Method::GET => "GET",
        Method::POST => "POST",
        Method::PUT => "PUT",
        Method::PATCH => "PATCH",
        Method::DELETE => "DELETE",
        Method::OPTIONS => "OPTIONS",
        Method::HEAD => "HEAD",
        _ => "other",
    };
    let id = rand_b64(9);
    let t = std::time::Instant::now();
    let mut r = next.run(req).await;
    tracing::info!(
        "event=http id={id} method={method} route={} status={} error={} ms={}",
        route.as_deref().unwrap_or("unmatched"),
        r.status().as_u16(),
        r.extensions().get::<ErrType>().map_or("-", |e| e.0),
        t.elapsed().as_millis()
    );
    if let Ok(v) = HeaderValue::from_str(&id) {
        r.headers_mut().insert("x-request-id", v);
    }
    r
}

pub fn router(state: AppState) -> Router {
    use routes::*;
    let mut developer = Router::new();
    if state.cfg.agents {
        developer = developer
            .route("/v1/agent/connect", post(agent::connect))
            .route("/v1/agent/grant", get(agent::grant_info))
            .route("/v1/agent/requests", get(agent::find_request));
    }
    let mut extended = Router::new();
    if state.cfg.extended_access {
        extended = extended
            .route(
                "/v1/me/extended-access",
                get(extended::get).post(extended::change),
            )
            .route(
                "/v1/me/extended-access/challenge",
                post(extended::challenge),
            );
    }
    let developer = developer
        .route("/v1/connect", post(create_connect))
        .route("/v1/connect/{code}", get(poll_connect))
        .route("/v1/openai/chat/completions", post(proxy::openai))
        .route("/v1/anthropic/messages", post(proxy::anthropic))
        .route("/v1/anthropic/v1/messages", post(proxy::anthropic)) // official SDK: base_url + /v1/messages
        .route("/v1/openrouter/chat/completions", post(proxy::openrouter))
        .route("/v1/gemini/chat/completions", post(proxy::gemini))
        .route("/v1/xai/responses", post(proxy::xai))
        .route(
            "/v1/elevenlabs/text-to-speech/{voice_id}",
            post(proxy::elevenlabs_tts),
        )
        .route("/v1/requests/{id}/audio", get(proxy::grant_audio))
        .route("/v1/requests/{id}/audio/ack", post(proxy::ack_audio))
        .route("/v1/requests/{id}", get(proxy::poll_request))
        .route("/v1/apps", post(create_app))
        .route("/v1/app", get(get_app))
        .route("/v1/app/secret", post(rotate_secret))
        .route("/v1/app/report", get(app_report))
        .route("/connect/{code}/qr.svg", get(enroll::connect_qr))
        .route("/v1/plaza", get(plaza::list))
        .route("/v1/providers", get(keys::providers))
        .layer(middleware::from_fn(cors));
    Router::new()
        .merge(developer)
        .merge(extended)
        .route("/healthz", get(|| async { "ok" }))
        .route(
            "/",
            get(|| async { axum::response::Redirect::to(routes::GET_APP_URL) }),
        )
        .route("/v1/status", get(ops::status))
        .route("/v1/ops/stats", get(ops::stats))
        .route(
            "/v1/ops/operators",
            get(ops::operators).post(ops::add_operator),
        )
        .route("/v1/ops/operators/remove", post(ops::remove_operator))
        .route("/v1/ops/requests/{id}/review", post(ops::review_request))
        .route("/v1/me/sessions/revoke-all", post(ops::revoke_sessions))
        .route("/v1/me/stop-all", post(ops::stop_all))
        .route("/v1/me/delete", post(ops::delete_account))
        .route("/connect/{code}", get(connect_page))
        .route("/.well-known/apple-app-site-association", get(enroll::aasa))
        .route("/.well-known/assetlinks.json", get(passkey::assetlinks))
        .route("/add-key", get(enroll::add_key_page))
        .route("/sdk/keyala.js", get(enroll::sdk_js))
        .route("/about", get(enroll::trust_page))
        .route("/privacy", get(enroll::trust_page))
        .route("/v1/me/logout", post(ops::logout))
        .route("/enroll/{id}", get(enroll::enroll_page))
        .route("/enroll/{id}/qr.svg", get(enroll::enroll_qr))
        .route("/v1/enroll", post(enroll::create))
        .route("/v1/enroll/{id}", get(enroll::poll))
        .route("/v1/enroll/{id}/key", post(enroll::upload))
        .route("/v1/me/enroll/{id}", get(enroll::preview))
        .route("/v1/me/enroll/{id}/claim", post(enroll::claim))
        .route("/v1/me/enroll/{id}/confirm", post(enroll::confirm))
        .route("/v1/me/enroll/{id}/cancel", post(enroll::cancel))
        .route("/v1/me/oauth/openrouter", post(oauth::start))
        .route("/v1/me/oauth/openrouter/flows/{id}", get(oauth::status))
        .route(
            "/v1/me/oauth/openrouter/flows/{id}/cancel",
            post(oauth::cancel),
        )
        .route("/oauth/openrouter/callback", get(oauth::callback))
        .route("/oauth/openrouter/mock", get(oauth::mock_consent))
        .route("/v1/auth/dev", post(dev_login))
        .route("/v1/auth/apple", post(apple_login))
        .route("/v1/auth/methods", get(auth_methods))
        .route("/v1/auth/google", post(google_login))
        .route("/v1/auth/passkey/options", post(passkey::login_options))
        .route("/v1/auth/passkey", post(passkey::login))
        .route("/v1/me/passkeys", get(passkey::list))
        .route(
            "/v1/me/passkeys/register/options",
            post(passkey::register_options),
        )
        .route("/v1/me/passkeys/register", post(passkey::register))
        .route(
            "/v1/me/passkeys/{id}",
            axum::routing::delete(passkey::remove),
        )
        .route("/v1/auth/password", post(password_login))
        .route("/v1/auth/password/forgot", post(console::password_forgot))
        .route("/v1/auth/password/reset", post(console::password_reset))
        .route("/v1/me", get(console::me))
        .route(
            "/v1/me/password",
            axum::routing::put(console::set_password).delete(console::delete_password),
        )
        .route("/v1/web/login", post(console::web_login_start))
        .route("/v1/web/login/{id}", get(console::web_login_poll))
        .route("/v1/me/web-login/{id}", get(console::web_login_preview))
        .route(
            "/v1/me/web-login/{id}/approve",
            post(console::web_login_approve),
        )
        .route("/v1/me/web-login/{id}/deny", post(console::web_login_deny))
        .route("/login/{id}", get(console::login_page))
        .route("/login/{id}/qr.svg", get(console::login_qr))
        .route("/console", get(console::page))
        .route("/console.js", get(console::script))
        .route(
            "/v1/me/apps",
            get(console::apps_list).post(console::apps_create),
        )
        .route("/v1/me/apps/claim", post(console::apps_claim))
        .route(
            "/v1/me/apps/{id}",
            put(console::apps_update).delete(console::apps_delete),
        )
        .route("/v1/me/apps/{id}/report", get(console::apps_report))
        .route("/v1/me/apps/{id}/secret", post(console::apps_rotate))
        .route("/v1/me/coupons", get(coupons::list_mine))
        .route("/v1/me/coupons/{code}", get(coupons::preview))
        .route("/v1/me/coupons/{code}/claim", post(coupons::claim))
        .route(
            "/v1/me/apps/{id}/coupons",
            get(coupons::issuer_list).post(coupons::issuer_create),
        )
        .route(
            "/v1/me/apps/{id}/coupons/{batch_id}",
            axum::routing::delete(coupons::issuer_revoke),
        )
        .route(
            "/v1/me/apps/{id}/coupons/{batch_id}/report",
            get(coupons::issuer_report),
        )
        .route("/coupon/{code}", get(coupons::page))
        .route("/coupon/{code}/qr.svg", get(coupons::qr))
        .route(
            "/v1/me/apps/{id}/plaza",
            post(plaza::submit).delete(plaza::withdraw),
        )
        .route("/v1/plaza/review", get(plaza::review_list))
        .route("/v1/plaza/review/{id}", post(plaza::review_decide))
        .route("/examples", get(plaza::page))
        .route("/examples/", get(plaza::page))
        .route("/examples/plaza.js", get(plaza::script))
        .route("/v1/me/preferences", get(get_prefs).patch(patch_prefs))
        .route("/v1/me/keys", get(keys::list).post(keys::create))
        .route("/v1/me/keys/{id}", patch(keys::patch).delete(keys::remove))
        .route("/v1/me/keys/{id}/secret", put(keys::replace_secret))
        .route("/v1/me/keys/{id}/check", post(keys::check))
        .route("/v1/me/grants/{id}/key", put(rebind_grant_key))
        .route("/v1/me/usage", get(usage::usage))
        .merge(
            // every response of these routes (errors, 204, 429) is no-store
            Router::new()
                .route(
                    "/v1/me/usage-connections",
                    get(usage_connections::list).post(usage_connections::create),
                )
                .route(
                    "/v1/me/usage-connections/{id}/sync",
                    post(usage_connections::sync),
                )
                .route(
                    "/v1/me/usage-connections/{id}",
                    axum::routing::delete(usage_connections::remove),
                )
                .route("/v1/me/inbox-summary", get(usage::inbox_summary))
                .layer(middleware::from_fn(no_store)),
        )
        .route("/v1/me/statements/options", get(statements::options))
        .route(
            "/v1/me/statements",
            get(statements::list).post(statements::create),
        )
        .route(
            "/v1/me/statements/{id}",
            get(statements::get).delete(statements::remove),
        )
        .route(
            "/v1/me/statements/{id}/files/{format}",
            get(statements::file),
        )
        .route("/v1/me/devices", post(add_device))
        .route("/v1/me/connect/{code}", get(preview_connect))
        .route("/v1/me/connect/{code}/approve", post(approve_connect))
        .route("/v1/me/connect/{code}/deny", post(deny_connect))
        .route("/v1/me/grants", get(list_grants))
        .route(
            "/v1/me/grants/{id}",
            patch(patch_grant).delete(revoke_grant),
        )
        .route("/v1/me/requests", get(list_requests))
        .route("/v1/me/requests/{id}", get(get_request))
        .route("/v1/me/requests/{id}/audio", get(proxy::my_audio))
        .route("/v1/me/requests/{id}/approve", post(proxy::approve_request))
        .route("/v1/me/requests/{id}/deny", post(proxy::deny_request))
        .route("/v1/me/events", get(events))
        .layer(middleware::from_fn(access_log))
        .with_state(state)
}

async fn no_store(req: Request, next: Next) -> Response {
    let mut r = next.run(req).await;
    r.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    r
}

// ---------- errors ----------

#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub &'static str, pub String);
pub type R<T> = Result<T, ApiError>;

pub fn api(status: u16, ty: &'static str, msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::from_u16(status).unwrap(), ty, msg.into())
}
pub fn bad(msg: impl Into<String>) -> ApiError {
    api(400, "invalid_request", msg)
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut r = (
            self.0,
            Json(json!({"error": {"type": self.1, "message": self.2}})),
        )
            .into_response();
        r.extensions_mut().insert(ErrType(self.1));
        r
    }
}
impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        if let sqlx::Error::Protocol(m) = &e {
            if m.ends_with(UNREADABLE) {
                // wrong KEYALA_MASTER_KEY for this database (see RUNBOOK): say so, never mint a new key over it
                tracing::error!(
                    "{m}: is KEYALA_MASTER_KEY the one this database was written with?"
                );
                return api(503, "data_key_unreadable", "stored data cannot be decrypted with this server's key; the operator has been alerted");
            }
        }
        tracing::error!("db error: {}", db_reason(&e));
        api(500, "internal", "internal error")
    }
}

/// A database error as a bounded reason for logs: the kind and SQLite's numeric code, never the error text
/// (a decode or constraint message can quote stored values).
pub fn db_reason(e: &sqlx::Error) -> String {
    match e {
        sqlx::Error::Database(d) => format!(
            "database code={}",
            d.code()
                .filter(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit()))
                .as_deref()
                .unwrap_or("-")
        ),
        sqlx::Error::RowNotFound => "row_not_found".into(),
        sqlx::Error::PoolTimedOut => "pool_timed_out".into(),
        sqlx::Error::PoolClosed => "pool_closed".into(),
        sqlx::Error::Io(e) => format!("io {:?}", e.kind()),
        sqlx::Error::Configuration(_) => "configuration".into(),
        sqlx::Error::ColumnDecode { .. } | sqlx::Error::Decode(_) => "decode".into(),
        _ => "other".into(),
    }
}

/// A network error as a bounded reason for logs (reqwest's text can carry the URL).
pub(crate) fn net_reason(e: &reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "timeout"
    } else if e.is_connect() {
        "connect"
    } else if e.is_body() || e.is_decode() {
        "body"
    } else {
        "request"
    }
}

/// JSON body extractor that fails with our error shape; empty body = `{}`.
pub struct J<T>(pub T);
impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for J<T> {
    type Rejection = ApiError;
    async fn from_request(req: Request, st: &S) -> Result<Self, ApiError> {
        let b = Bytes::from_request(req, st)
            .await
            .map_err(|_| bad("unreadable body"))?;
        let b: &[u8] = if b.is_empty() { b"{}" } else { &b };
        // generic message on purpose: serde errors can echo values (e.g. api keys).
        serde_json::from_slice(b)
            .map(J)
            .map_err(|_| bad("invalid JSON body (check field names and types)"))
    }
}

// ---------- ids, tokens, time, crypto ----------

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
pub fn after(secs: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::seconds(secs))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
pub fn rand_b64(n: usize) -> String {
    let mut b = vec![0u8; n];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut b);
    URL_SAFE_NO_PAD.encode(b)
}
pub fn new_token(prefix: &str) -> String {
    format!("{prefix}{}", rand_b64(32))
}
pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", rand_b64(12))
}
pub fn username_ok(u: &str) -> bool {
    (3..=40).contains(&u.len())
        && u.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}
/// `username:<64 hex chars of sha256(password)>`, the format of KEYALA_PASSWORD_LOGIN and KEYALA_MOCK_LOGIN.
pub fn user_hash(var: &str, v: &str) -> Result<(String, [u8; 32]), String> {
    let err = format!("{var} must be `username:<64 hex chars of sha256(password)>` (username 3-40 of a-z 0-9 . _ -)");
    let (u, h) = v.trim().split_once(':').ok_or_else(|| err.clone())?;
    let hash: Vec<u8> = (0..h.len())
        .step_by(2)
        .map(|i| h.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok()))
        .collect::<Option<_>>()
        .ok_or_else(|| err.clone())?;
    let hash: [u8; 32] = hash.try_into().map_err(|_| err.clone())?;
    if !username_ok(u) {
        return Err(err);
    }
    Ok((u.to_string(), hash))
}
/// Hosts where the mock account may exist: `https://staging.keyala.io` (no port) and local addresses. Everything
/// else, production `app.keyala.io` included, is refused.
pub fn mock_host_ok(public_url: &str) -> bool {
    let lower = public_url.trim().to_ascii_lowercase();
    let Some((scheme, rest)) = lower.split_once("://") else {
        return false;
    };
    let hostport = rest.split(['/', '?', '#']).next().unwrap_or("");
    if hostport.contains('@') {
        return false;
    }
    let host = match hostport.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => hostport,
    };
    match scheme {
        "https" if hostport == "staging.keyala.io" => true,
        "http" | "https" => matches!(host, "localhost" | "127.0.0.1" | "[::1]"),
        _ => false,
    }
}
/// Equal-length byte compare whose time does not depend on where the inputs differ.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
pub fn hash_token(t: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(t.as_bytes()))
}
pub fn usd(micro: i64) -> f64 {
    micro as f64 / 1_000_000.0
}

pub fn encrypt(master: &[u8; 32], aad: &str, plain: &str) -> (Vec<u8>, Vec<u8>) {
    encrypt_bytes(master, aad, plain.as_bytes())
}
pub fn encrypt_bytes(master: &[u8; 32], aad: &str, plain: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let c = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(master));
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ct = c
        .encrypt(
            &nonce,
            Payload {
                msg: plain,
                aad: aad.as_bytes(),
            },
        )
        .expect("aes-gcm encrypt");
    (ct, nonce.to_vec())
}
pub fn decrypt(master: &[u8; 32], aad: &str, ct: &[u8], nonce: &[u8]) -> Option<String> {
    String::from_utf8(decrypt_bytes(master, aad, ct, nonce)?).ok()
}
pub fn decrypt_bytes(master: &[u8; 32], aad: &str, ct: &[u8], nonce: &[u8]) -> Option<Vec<u8>> {
    if nonce.len() != 12 {
        return None;
    }
    let c = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(master));
    c.decrypt(
        Nonce::from_slice(nonce),
        Payload {
            msg: ct,
            aad: aad.as_bytes(),
        },
    )
    .ok()
}
/// AAD of a coupon batch's dedicated key: bound to the batch and its vendor, never to a user.
pub fn batch_key_aad(batch: &str, vendor: &str) -> String {
    format!("batch|{batch}|{vendor}")
}
/// AAD binds a key ciphertext to its (user, vendor, key id) row.
pub fn key_aad(user: &str, vendor: &str, key_id: &str) -> String {
    format!("{user}|{vendor}|{key_id}")
}
/// AAD of the single-key-per-vendor ciphertexts written before migration 0021 (moved by `migrate_legacy_keys`).
pub fn legacy_key_aad(user: &str, vendor: &str) -> String {
    format!("{user}|{vendor}")
}

const UNREADABLE: &str = " could not be decrypted";
fn unreadable(what: &str) -> sqlx::Error {
    sqlx::Error::Protocol(format!("{what}{UNREADABLE}"))
}

/// The user's data key: created on first use, stored wrapped with the master key (AAD `dek|{user}`).
/// Call it outside any open write transaction (it may write the users row itself).
pub async fn user_dek(s: &AppState, user: &str) -> Result<[u8; 32], sqlx::Error> {
    let aad = format!("dek|{user}");
    for _ in 0..2 {
        let (ct, n): (Option<Vec<u8>>, Option<Vec<u8>>) =
            sqlx::query_as("SELECT dek_ct, dek_nonce FROM users WHERE id=?")
                .bind(user)
                .fetch_one(&s.db)
                .await?;
        if let (Some(ct), Some(n)) = (ct, n) {
            return decrypt(&s.cfg.master_key, &aad, &ct, &n)
                .and_then(|k| STANDARD.decode(k).ok())
                .and_then(|k| k.try_into().ok())
                .ok_or_else(|| unreadable("user data key"));
        }
        let mut k = [0u8; 32];
        rand::RngCore::fill_bytes(&mut OsRng, &mut k);
        let (ct, n) = encrypt(&s.cfg.master_key, &aad, &STANDARD.encode(k));
        // a concurrent first use may win: then the loop reads that one
        sqlx::query("UPDATE users SET dek_ct=?, dek_nonce=? WHERE id=? AND dek_ct IS NULL")
            .bind(ct)
            .bind(n)
            .bind(user)
            .execute(&s.db)
            .await?;
    }
    Err(unreadable("user data key"))
}

/// Request content at rest: `enc1:` + base64url(nonce || AES-GCM ciphertext), AAD `req|{id}|{field}`.
pub fn seal_text(dek: &[u8; 32], id: &str, field: &str, plain: &str) -> String {
    let (ct, nonce) = encrypt(dek, &format!("req|{id}|{field}"), plain);
    format!("enc1:{}", URL_SAFE_NO_PAD.encode([nonce, ct].concat()))
}
/// Plaintext (rows from before encryption) passes through unchanged.
fn open_text(dek: &[u8; 32], id: &str, field: &str, stored: &str) -> Option<String> {
    let Some(b) = stored.strip_prefix("enc1:") else {
        return Some(stored.to_string());
    };
    let b = URL_SAFE_NO_PAD.decode(b).ok().filter(|b| b.len() > 12)?;
    decrypt(dek, &format!("req|{id}|{field}"), &b[12..], &b[..12])
}
fn sealed(v: &str) -> bool {
    v.starts_with("enc1:")
}

/// Encrypts request content stored before migration 0013, in small batches. Returns rows changed.
async fn encrypt_legacy_requests(s: &AppState) -> Result<usize, sqlx::Error> {
    let mut done = 0;
    loop {
        let rows: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
            // only rows whose user exists (requests.user_id has no foreign key); deletion removes the rest
            "SELECT r.id, r.user_id, r.payload, r.response FROM requests r JOIN users u ON u.id=r.user_id WHERE r.purged=0 AND (r.payload NOT LIKE 'enc1:%' OR r.response NOT LIKE 'enc1:%') LIMIT 100",
        )
        .fetch_all(&s.db)
        .await?;
        if rows.is_empty() {
            return Ok(done);
        }
        for (id, user, payload, response) in rows {
            let dek = user_dek(s, &user).await?;
            let p = if sealed(&payload) {
                payload
            } else {
                seal_text(&dek, &id, "payload", &payload)
            };
            let r = response.map(|r| {
                if sealed(&r) {
                    r
                } else {
                    seal_text(&dek, &id, "response", &r)
                }
            });
            sqlx::query("UPDATE requests SET payload=?, response=? WHERE id=?")
                .bind(p)
                .bind(r)
                .bind(&id)
                .execute(&s.db)
                .await?;
            done += 1;
        }
    }
}

// ---------- auth ----------

pub(crate) fn bearer<'a>(h: &'a HeaderMap, prefix: &str) -> Option<&'a str> {
    h.get("authorization")?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|t| t.starts_with(prefix))
}
fn unauthorized() -> ApiError {
    api(401, "unauthorized", "missing or invalid bearer token")
}
/// What a session may do. `READ` = allowed for web-scoped sessions (the explicit allowlist is the set of
/// handlers that say `READ`); `ACT` = app sessions only. `auth_session` is `ACT`, so a handler that does
/// nothing special is closed to web sessions (fail closed).
pub type Level = u8;
pub const READ: Level = 0;
pub const ACT: Level = 1;
pub const WEB_TTL_SECS: i64 = 12 * 3600;

pub async fn auth_level(s: &AppState, h: &HeaderMap, level: Level) -> R<String> {
    Ok(auth_audit(s, h, level).await?.0)
}
/// The session's user, its scope (`app` | `web`) and its audit id: a random, non-credential id written on the
/// requests and grants this session decides, so the evidence outlives the session.
pub async fn auth_audit(
    s: &AppState,
    h: &HeaderMap,
    level: Level,
) -> R<(String, String, Option<String>)> {
    let t = bearer(h, "keyala_sess_").ok_or_else(unauthorized)?;
    let (uid, scope, audit): (String, String, Option<String>) = sqlx::query_as(
        "SELECT user_id, scope, audit_id FROM sessions WHERE token_hash=? AND (expires_at IS NULL OR expires_at>?)",
    )
    .bind(hash_token(t))
    .bind(now())
    .fetch_optional(&s.db)
    .await?
    .ok_or_else(unauthorized)?;
    if level == ACT && scope == "web" {
        return Err(api(
            403,
            "web_session_not_allowed",
            "this needs the Keyala app on your phone; a web session cannot do it",
        ));
    }
    Ok((uid, scope, audit))
}
pub async fn auth_session(s: &AppState, h: &HeaderMap) -> R<String> {
    auth_level(s, h, ACT).await
}
/// What an app secret carries: the app record, sealed (AES-GCM) with the master key.
#[derive(Serialize, Deserialize)]
pub struct AppRecord {
    pub id: String,
    pub name: String,
    pub homepage: Option<String>,
    pub icon_url: Option<String>,
    pub allowed_origins: Option<Vec<String>>,
    pub gen: i64,
}
const APP_AAD: &str = "app-secret";
pub fn seal_app(master: &[u8; 32], a: &AppRecord) -> String {
    let (ct, nonce) = encrypt(
        master,
        APP_AAD,
        &serde_json::to_string(a).unwrap_or_default(),
    );
    format!(
        "keyala_app_{}",
        URL_SAFE_NO_PAD.encode([nonce, ct].concat())
    )
}
fn open_app(master: &[u8; 32], t: &str) -> Option<AppRecord> {
    let b = URL_SAFE_NO_PAD
        .decode(t.strip_prefix("keyala_app_")?)
        .ok()?;
    if b.len() < 13 {
        return None;
    }
    serde_json::from_str(&decrypt(master, APP_AAD, &b[12..], &b[..12])?).ok()
}
/// Known secret -> its app. Unknown but sealed by this server -> the database was reset (free
/// plan), so re-create the app from the token. A rotated secret (higher gen) supersedes older ones;
/// an older one is refused once a newer one has been seen since the reset.
pub async fn auth_app(s: &AppState, h: &HeaderMap) -> R<String> {
    auth_app_token(s, bearer(h, "keyala_app_").ok_or_else(unauthorized)?).await
}
pub async fn auth_app_token(s: &AppState, t: &str) -> R<String> {
    if let Some(id) =
        sqlx::query_scalar("SELECT id FROM apps WHERE secret_hash=? AND deleted_at IS NULL")
            .bind(hash_token(t))
            .fetch_optional(&s.db)
            .await?
    {
        return Ok(id);
    }
    let a = open_app(&s.cfg.master_key, t).ok_or_else(unauthorized)?;
    let origins = a
        .allowed_origins
        .as_ref()
        .map(|o| serde_json::to_string(o).unwrap_or_default());
    let r = sqlx::query("INSERT INTO apps (id,name,homepage,icon_url,secret_hash,allowed_origins,secret_gen,created_at) VALUES (?,?,?,?,?,?,?,?) \
                         ON CONFLICT(id) DO UPDATE SET secret_hash=excluded.secret_hash, secret_gen=excluded.secret_gen WHERE excluded.secret_gen > apps.secret_gen AND apps.deleted_at IS NULL")
        .bind(&a.id).bind(&a.name).bind(&a.homepage).bind(&a.icon_url).bind(hash_token(t)).bind(&origins).bind(a.gen).bind(now())
        .execute(&s.db).await?;
    if r.rows_affected() == 1 {
        Ok(a.id)
    } else {
        Err(unauthorized())
    }
}
/// `x_api_key`: Anthropic proxy routes also accept the grant token in `x-api-key` (official SDK).
pub async fn auth_grant(s: &AppState, h: &HeaderMap, x_api_key: bool) -> R<GrantRow> {
    let xk = || {
        h.get("x-api-key")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|t| t.starts_with("keyala_grant_"))
    };
    let t = bearer(h, "keyala_grant_")
        .or_else(|| if x_api_key { xk() } else { None })
        .ok_or_else(unauthorized)?;
    let g: GrantRow = sqlx::query_as(&format!("{GRANT_SELECT} WHERE g.token_hash=?"))
        .bind(hash_token(t))
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(unauthorized)?;
    // An agent is told why it must stop (and pair again). An app grant's policy expiry only means "ask again".
    if g.kind == "agent" {
        if !s.cfg.agents {
            return Err(api(
                403,
                "agents_disabled",
                "agent connections are turned off on this server",
            ));
        }
        if g.revoked_at.is_some() {
            return Err(api(
                403,
                "grant_revoked",
                "this agent connection was revoked; pair again",
            ));
        }
        if g.expires_at.as_deref().is_some_and(|e| e <= now().as_str()) {
            return Err(api(
                403,
                "grant_expired",
                "this agent connection expired; pair again",
            ));
        }
        if g.long() && !s.cfg.extended_access {
            return Err(api(
                403,
                "extended_access_disabled",
                "longer agent connections are turned off on this server; pair again",
            ));
        }
    } else if g.revoked_at.is_some() {
        return Err(unauthorized());
    }
    Ok(g)
}

// ---------- policy ----------

pub struct Policy {
    pub mode: String,
    pub count: Option<i64>,
    pub micro: Option<i64>,
    pub alert: Option<i64>,
    pub expires_at: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct PolicyIn {
    mode: String,
    remaining_count: Option<i64>,
    remaining_usd: Option<f64>,
    alert_usd_per_day: Option<f64>,
    expires_at: Option<String>,
}

fn to_micro(usd: f64) -> R<i64> {
    if usd.is_finite() && (0.0..=10_000.0).contains(&usd) {
        Ok((usd * 1e6).round() as i64)
    } else {
        Err(bad("usd amounts must be between 0 and 10000"))
    }
}

impl PolicyIn {
    pub fn parse(self) -> R<Policy> {
        let mut p = Policy {
            mode: self.mode,
            count: None,
            micro: None,
            alert: None,
            expires_at: None,
        };
        match p.mode.as_str() {
            "ask" | "trust" => {}
            "count" => {
                p.count = Some(
                    self.remaining_count
                        .filter(|c| (0..=1_000_000).contains(c))
                        .ok_or_else(|| {
                            bad("count policy needs remaining_count between 0 and 1000000")
                        })?,
                )
            }
            "budget" => {
                p.micro = Some(to_micro(
                    self.remaining_usd
                        .ok_or_else(|| bad("budget policy needs remaining_usd"))?,
                )?)
            }
            _ => return Err(bad("policy.mode must be ask, count, budget or trust")),
        }
        p.alert = self.alert_usd_per_day.map(to_micro).transpose()?;
        p.expires_at = match self.expires_at {
            None => None,
            Some(e) => Some(
                chrono::DateTime::parse_from_rfc3339(&e)
                    .map_err(|_| bad("expires_at must be RFC3339"))?
                    .with_timezone(&chrono::Utc)
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            ),
        };
        Ok(p)
    }
}

pub fn policy_json(
    mode: &str,
    count: Option<i64>,
    micro: Option<i64>,
    alert: Option<i64>,
    exp: &Option<String>,
) -> Value {
    let mut m = Map::new();
    m.insert("mode".into(), mode.into());
    if mode == "count" {
        m.insert("remaining_count".into(), count.unwrap_or(0).into());
    }
    if mode == "budget" {
        m.insert("remaining_usd".into(), usd(micro.unwrap_or(0)).into());
    }
    if let Some(a) = alert {
        m.insert("alert_usd_per_day".into(), usd(a).into());
    }
    m.insert("expires_at".into(), exp.clone().into());
    Value::Object(m)
}

pub async fn set_policy(
    c: &mut SqliteConnection,
    grant_id: &str,
    p: &Policy,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE grants SET policy_gen=policy_gen+1, mode=?, remaining_count=?, remaining_micro=?, alert_micro=?, expires_at=? WHERE id=?")
        .bind(&p.mode).bind(p.count).bind(p.micro).bind(p.alert).bind(&p.expires_at).bind(grant_id)
        .execute(c).await?;
    Ok(())
}

// ---------- row types & JSON ----------

/// JSON of a claimed coupon (contract `Coupon`) built in SQL from aliases c (coupons), b (coupon_batches), a (apps).
/// NULL when the row has no coupon. Status is derived so it is always current: revoked | expired | exhausted | active.
#[macro_export]
macro_rules! coupon_json_sql {
    () => {
        "CASE WHEN c.id IS NULL THEN NULL ELSE json_object('id', c.id, 'batch_id', b.id, \
         'app', json_object('id', a.id, 'name', a.name, 'homepage', a.homepage, 'icon_url', a.icon_url), \
         'vendor', b.vendor, 'models', json(b.models), 'remaining_usd', c.remaining_micro/1000000.0, 'expires_at', c.expires_at, \
         'status', CASE WHEN b.revoked_at IS NOT NULL THEN 'revoked' \
           WHEN c.expires_at<=strftime('%Y-%m-%dT%H:%M:%fZ','now') THEN 'expired' \
           WHEN c.remaining_micro<=0 OR b.stopped_at IS NOT NULL THEN 'exhausted' ELSE 'active' END) END"
    };
}

/// JSON of a `KeyLabel` for the keys alias `$a`: survives removal of the key (`removed: true`). NULL = no key.
#[macro_export]
macro_rules! key_label_sql {
    ($a:literal) => {
        concat!(
            "CASE WHEN ",
            $a,
            ".id IS NULL THEN NULL ELSE json_object('id', ",
            $a,
            ".id, 'name', ",
            $a,
            ".name, 'vendor', ",
            $a,
            ".vendor, 'last4', ",
            $a,
            ".last4, 'removed', json(CASE WHEN ",
            $a,
            ".status='removed' THEN 'true' ELSE 'false' END)) END"
        )
    };
}

pub const GRANT_SELECT: &str = concat!("SELECT g.id, g.user_id, g.app_id, g.vendor, COALESCE(g.billing_vendor, g.vendor) AS billing_vendor, g.mode, g.remaining_count, g.remaining_micro, g.alert_micro, g.expires_at, g.created_at, g.last_used_at, g.spent_micro, g.request_count, g.coupon_id, g.key_id, g.kind, g.client_label, g.connection_secs, g.revoked_at, g.created_audit_id, g.revoked_source, g.revoked_audit_id, ", key_label_sql!("gk"), " AS key_json, a.name AS app_name, a.homepage AS app_homepage, a.icon_url AS app_icon_url, ", coupon_json_sql!(), " AS coupon_json FROM grants g JOIN apps a ON a.id=g.app_id LEFT JOIN keys gk ON gk.id=g.key_id LEFT JOIN coupons c ON c.id=g.coupon_id LEFT JOIN coupon_batches b ON b.id=c.batch_id");
pub const REQUEST_SELECT: &str = concat!("SELECT r.id, r.grant_id, r.user_id, r.app_id, r.vendor, COALESCE(r.billing_vendor, r.vendor) AS billing_vendor, r.upstream_model, r.model, r.endpoint, r.status, r.estimated_micro, r.actual_micro, r.reserved_micro, r.reserved_count, r.policy_gen, r.payload, r.response, r.http_status, r.purged, r.created_at, r.decided_at, r.completed_at, r.coupon_id, r.key_id, r.key_version, r.input_tokens, r.output_tokens, r.unit, r.est_qty, r.actual_qty, r.qty_method, r.computed_micro, r.decided_source, r.decided_audit_id, r.sending_at, r.outcome_reason, r.upstream_status, r.upstream_request_id, r.uncertain_reason, r.uncertain_at, r.review_verdict, r.reviewed_at, r.price_version, r.expires_at, r.wait_secs, ", key_label_sql!("rk"), " AS key_json, a.name AS app_name, a.homepage AS app_homepage, a.icon_url AS app_icon_url, ", coupon_json_sql!(), " AS coupon_json, rg.kind AS grant_kind, rg.client_label AS client_label FROM requests r JOIN apps a ON a.id=r.app_id JOIN grants rg ON rg.id=r.grant_id LEFT JOIN keys rk ON rk.id=r.key_id LEFT JOIN coupons c ON c.id=r.coupon_id LEFT JOIN coupon_batches b ON b.id=c.batch_id");

pub fn app_json(id: &str, name: &str, homepage: &Option<String>, icon: &Option<String>) -> Value {
    json!({"id": id, "name": name, "homepage": homepage, "icon_url": icon})
}

#[derive(sqlx::FromRow)]
pub struct GrantRow {
    pub id: String,
    pub user_id: String,
    pub app_id: String,
    pub vendor: String,
    /// who is billed: the same as `vendor` (direct) or `openrouter` (routed); frozen at approval
    pub billing_vendor: String,
    mode: String,
    remaining_count: Option<i64>,
    remaining_micro: Option<i64>,
    alert_micro: Option<i64>,
    expires_at: Option<String>,
    created_at: String,
    last_used_at: Option<String>,
    spent_micro: i64,
    request_count: i64,
    /// funding coupon (None = the user's own key); never changes after approval
    pub coupon_id: Option<String>,
    pub key_id: Option<String>,
    /// `app` or `agent` (a local agent paired with POST /v1/agent/connect)
    pub kind: String,
    /// what the agent said it is when pairing; never verified
    pub client_label: Option<String>,
    /// agent only: connection length chosen at pairing (None = 24 h)
    pub connection_secs: Option<i64>,
    pub revoked_at: Option<String>,
    created_audit_id: Option<String>,
    revoked_source: Option<String>,
    revoked_audit_id: Option<String>,
    key_json: Option<String>,
    app_name: String,
    app_homepage: Option<String>,
    app_icon_url: Option<String>,
    coupon_json: Option<String>,
}
fn coupon_value(j: &Option<String>) -> Value {
    j.as_deref()
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or(Value::Null)
}
impl GrantRow {
    pub fn app_name_str(&self) -> &str {
        &self.app_name
    }
    pub fn expires_at(&self) -> Option<&str> {
        self.expires_at.as_deref()
    }
    /// an agent connection longer than the fixed 24 h (Extended Access): ask-only, refused while the feature is off
    pub fn long(&self) -> bool {
        self.connection_secs.unwrap_or(0) > extended::DEFAULT_CONNECTION
    }
    pub fn json(&self) -> Value {
        json!({"id": self.id, "app": app_json(&self.app_id, &self.app_name, &self.app_homepage, &self.app_icon_url),
               "vendor": self.vendor, "billing_vendor": self.billing_vendor,
               "policy": policy_json(&self.mode, self.remaining_count, self.remaining_micro, self.alert_micro, &self.expires_at),
               "created_at": self.created_at, "last_used_at": self.last_used_at,
               "spent_usd": usd(self.spent_micro), "request_count": self.request_count,
               "coupon": coupon_value(&self.coupon_json),
               "key_id": self.key_id, "key": coupon_value(&self.key_json),
               "kind": self.kind, "client_label": self.client_label, "connection_secs": self.connection_secs,
               "created_audit_id": self.created_audit_id, "revoked_at": self.revoked_at,
               "revoked_source": self.revoked_source, "revoked_audit_id": self.revoked_audit_id})
    }
}

#[derive(sqlx::FromRow)]
pub struct RequestRow {
    pub id: String,
    pub grant_id: String,
    pub user_id: String,
    pub app_id: String,
    pub vendor: String,
    pub billing_vendor: String,
    /// exact OpenRouter slug actually sent when routed (the original model stays in `model`); None = direct
    pub upstream_model: Option<String>,
    pub model: String,
    pub endpoint: String,
    pub status: String,
    pub estimated_micro: i64,
    pub actual_micro: Option<i64>,
    pub reserved_micro: i64,
    pub reserved_count: i64,
    pub policy_gen: i64,
    pub payload: String,
    pub response: Option<String>,
    pub http_status: Option<i64>,
    /// 1 = content removed by the retention sweep
    pub purged: i64,
    created_at: String,
    decided_at: Option<String>,
    completed_at: Option<String>,
    pub coupon_id: Option<String>,
    key_id: Option<String>,
    key_version: Option<i64>,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    /// `token` or `character` (text-to-speech); what `est_qty` / `actual_qty` count
    pub unit: String,
    est_qty: Option<i64>,
    actual_qty: Option<i64>,
    qty_method: Option<String>,
    /// price computed from the input (TTS), never presented as reported usage
    computed_micro: Option<i64>,
    decided_source: Option<String>,
    decided_audit_id: Option<String>,
    sending_at: Option<String>,
    outcome_reason: Option<String>,
    upstream_status: Option<i64>,
    upstream_request_id: Option<String>,
    uncertain_reason: Option<String>,
    uncertain_at: Option<String>,
    review_verdict: Option<String>,
    reviewed_at: Option<String>,
    pub price_version: Option<String>,
    /// absolute approval deadline (server time), already capped by the agent connection or coupon end
    pub expires_at: String,
    wait_secs: Option<i64>,
    key_json: Option<String>,
    app_name: String,
    app_homepage: Option<String>,
    app_icon_url: Option<String>,
    coupon_json: Option<String>,
    /// the grant's kind (`app` | `agent`) and an agent's self-reported label, so a client never has to look the grant up
    grant_kind: String,
    client_label: Option<String>,
}
impl RequestRow {
    pub fn app_name(&self) -> &str {
        &self.app_name
    }
    pub fn json(&self, detail: bool) -> Value {
        let mut v = json!({"id": self.id, "grant_id": self.grant_id,
            "app": app_json(&self.app_id, &self.app_name, &self.app_homepage, &self.app_icon_url),
            "vendor": self.vendor, "billing_vendor": self.billing_vendor, "model": self.model, "upstream_model": self.upstream_model,
            "endpoint": self.endpoint, "status": self.status,
            "estimated_usd": usd(self.estimated_micro), "actual_usd": self.actual_micro.map(usd),
            "created_at": self.created_at, "decided_at": self.decided_at, "completed_at": self.completed_at,
            "purged": self.purged != 0, "coupon": coupon_value(&self.coupon_json),
            "key_id": self.key_id, "key_version": self.key_version, "key": coupon_value(&self.key_json),
            "input_tokens": self.input_tokens, "output_tokens": self.output_tokens,
            "unit": self.unit, "est_qty": self.est_qty, "actual_qty": self.actual_qty, "qty_method": self.qty_method,
            "computed_usd": self.computed_micro.map(usd),
            "grant_kind": self.grant_kind, "client_label": self.client_label,
            "decided_source": self.decided_source, "decided_audit_id": self.decided_audit_id,
            "sending_at": self.sending_at, "outcome_reason": self.outcome_reason,
            "upstream_status": self.upstream_status, "upstream_request_id": self.upstream_request_id,
            "uncertain_reason": self.uncertain_reason, "uncertain_at": self.uncertain_at,
            "review": self.review_verdict.as_ref().map(|v| json!({"verdict": v, "reviewed_at": self.reviewed_at})),
            "price_version": self.price_version,
            "expires_at": self.expires_at, "wait_secs": self.wait_secs.unwrap_or(extended::DEFAULT_WAIT)});
        if detail && self.purged != 0 {
            // content removed by the retention sweep; only metadata is left
            v["payload"] = Value::Null;
            v["response"] = Value::Null;
        } else if detail {
            fn parse(s: &str) -> Value {
                serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.into()))
            }
            v["payload"] = parse(&self.payload);
            v["response"] = self.response.as_deref().map(parse).unwrap_or(Value::Null);
        }
        v
    }
}

/// One request with its content decrypted (the only way content is read back).
pub async fn request_row(s: &AppState, id: &str) -> Result<Option<RequestRow>, sqlx::Error> {
    let r: Option<RequestRow> = sqlx::query_as(&format!("{REQUEST_SELECT} WHERE r.id=?"))
        .bind(id)
        .fetch_optional(&s.db)
        .await?;
    let Some(mut r) = r else { return Ok(None) };
    if sealed(&r.payload) || r.response.as_deref().is_some_and(sealed) {
        let dek = user_dek(s, &r.user_id).await?;
        r.payload = open_text(&dek, &r.id, "payload", &r.payload)
            .ok_or_else(|| unreadable("request payload"))?;
        r.response = match r.response.take() {
            None => None,
            Some(v) => Some(
                open_text(&dek, &r.id, "response", &v)
                    .ok_or_else(|| unreadable("request response"))?,
            ),
        };
    }
    Ok(Some(r))
}

// ---------- events ----------

pub fn emit(s: &AppState, user: &str, event: &str, data: &Value) {
    let _ = s
        .events
        .send((user.to_string(), event.to_string(), data.to_string()));
}
pub async fn emit_request(s: &AppState, event: &str, id: &str) {
    if let Ok(Some(r)) = request_row(s, id).await {
        emit(s, &r.user_id, event, &r.json(false));
    }
}
pub async fn emit_grant(s: &AppState, id: &str) {
    if let Ok(Some(g)) = sqlx::query_as::<_, GrantRow>(&format!("{GRANT_SELECT} WHERE g.id=?"))
        .bind(id)
        .fetch_optional(&s.db)
        .await
    {
        emit(s, &g.user_id, "grant.updated", &g.json());
    }
}
