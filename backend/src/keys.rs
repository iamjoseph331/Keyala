//! Keys: several named keys per provider, each with a stable id (KEYALA-28).
//! The key itself is never returned. A removed key keeps a label row (name, vendor, last4, project) so history
//! and statements can still name it; its ciphertext is wiped. Ciphertext AAD is `user|vendor|key_id`.
use crate::routes::{not_found, vendor_ok};
use crate::*;
use axum::extract::{Path, State};

const MAX_PER_VENDOR: i64 = 20;
const MAX_ACTIVE: i64 = 60;
// shortcut: removed keys stay as label rows, so cap all rows per account; raise it or archive labels if anyone hits it
const MAX_ROWS: i64 = 500;

// ---------- provider registry ----------

/// How a provider wants its key on a request.
#[derive(Clone, Copy, PartialEq)]
pub enum Auth {
    Bearer,
    /// `x-api-key` plus `anthropic-version`
    Anthropic,
    /// ElevenLabs' `xi-api-key`
    XiApiKey,
}

/// One row per provider: everything that differs between providers lives here, not in `match vendor` arms.
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub hint: &'static str,
    pub caps: &'static [&'static str],
    pub console: &'static str,
    /// app grants may call it (connect, grants, coupons, enroll, usage filters: `vendor_ok`)
    pub app: bool,
    /// agent grants may call it (`agent.rs`); OpenAI chat-completions shape only
    pub agent: bool,
    /// the free, side-effect-free endpoint the key check calls
    pub key_check: &'static str,
    pub auth: Auth,
    /// key shape: must start with `prefix` ("" = no published prefix) and with none of `not`
    pub prefix: &'static str,
    pub not: &'static [&'static str],
    pub shape_msg: &'static str,
    /// fixed upstream URL and the Keyala path that reaches it (None: no proxy)
    pub upstream: Option<&'static str>,
    pub path: Option<&'static str>,
}

/// Only `proxy` vendors may carry calls; ElevenLabs carries text-to-speech calls only.
/// Order is the order of `GET /v1/providers`.
pub const PROVIDERS: [Provider; 6] = [
    Provider {
        id: "openai",
        name: "OpenAI",
        hint: "sk-proj-… or sk-…",
        caps: &["proxy", "key_check"],
        console: "https://platform.openai.com/api-keys",
        app: true,
        agent: true,
        key_check: "https://api.openai.com/v1/models",
        auth: Auth::Bearer,
        prefix: "sk-",
        not: &["sk-ant-", "sk-or-", "sk-admin-"],
        shape_msg: "This is not an OpenAI API key. It starts with sk-proj- or sk- (admin keys are not accepted).",
        upstream: Some("https://api.openai.com/v1/chat/completions"),
        path: Some("/v1/openai/chat/completions"),
    },
    Provider {
        id: "anthropic",
        name: "Anthropic",
        hint: "sk-ant-api…",
        caps: &["proxy", "key_check"],
        console: "https://console.anthropic.com/settings/keys",
        app: true,
        agent: false,
        key_check: "https://api.anthropic.com/v1/models",
        auth: Auth::Anthropic,
        prefix: "sk-ant-",
        not: &["sk-ant-admin"],
        shape_msg: "This is not an Anthropic API key. It starts with sk-ant-api (admin keys are not accepted).",
        upstream: Some("https://api.anthropic.com/v1/messages"),
        path: Some("/v1/anthropic/messages"),
    },
    Provider {
        id: "openrouter",
        name: "OpenRouter",
        hint: "sk-or-…",
        caps: &[
            "proxy",
            "key_check",
            "oauth",
            "routing_target",
            "usage_connection",
        ],
        console: "https://openrouter.ai/keys",
        app: true,
        agent: true,
        key_check: "https://openrouter.ai/api/v1/key",
        auth: Auth::Bearer,
        prefix: "sk-or-",
        not: &[],
        shape_msg: "This is not an OpenRouter API key. It starts with sk-or-.",
        upstream: Some("https://openrouter.ai/api/v1/chat/completions"),
        path: Some("/v1/openrouter/chat/completions"),
    },
    Provider {
        id: "elevenlabs",
        name: "ElevenLabs",
        hint: "sk_…",
        caps: &["proxy", "key_check", "usage_connection"],
        console: "https://elevenlabs.io/app/settings/api-keys",
        app: true,
        agent: true,
        key_check: "https://api.elevenlabs.io/v1/user/subscription",
        auth: Auth::XiApiKey,
        prefix: "",
        not: &["sk-"], // OpenAI/Anthropic/OpenRouter keys use a hyphen; ElevenLabs sk_
        shape_msg: "This is not an ElevenLabs API key. It starts with sk_.",
        // text-to-speech only; the voice id (checked by `pricing::voice_ok`) is appended to both (`proxy::tts_url`)
        upstream: Some("https://api.elevenlabs.io/v1/text-to-speech"),
        path: Some("/v1/elevenlabs/text-to-speech"),
    },
    Provider {
        id: "gemini",
        name: "Google Gemini",
        hint: "Gemini API key",
        caps: &["proxy", "key_check"],
        console: "https://aistudio.google.com/apikey",
        app: true,
        agent: true,
        // OpenAI-compatible layer; the key always goes in a header, never in `?key=`
        key_check: "https://generativelanguage.googleapis.com/v1beta/openai/models",
        auth: Auth::Bearer,
        // Google publishes no key prefix (new keys are auth keys since 2026-05-28): only refuse other vendors' keys
        prefix: "",
        not: &["sk-", "sk_"],
        shape_msg: "This is not a Gemini API key (it looks like another provider's key).",
        upstream: Some("https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"),
        path: Some("/v1/gemini/chat/completions"),
    },
    Provider {
        id: "xai",
        name: "xAI Grok",
        hint: "xAI API key",
        caps: &["proxy", "key_check"],
        console: "https://console.x.ai",
        app: true,
        agent: true,
        key_check: "https://api.x.ai/v1/models",
        auth: Auth::Bearer,
        // xAI documents no key prefix: only refuse other vendors' keys
        prefix: "",
        not: &["sk-", "sk_"],
        shape_msg: "This is not an xAI API key (it looks like another provider's key).",
        upstream: Some("https://api.x.ai/v1/chat/completions"),
        path: Some("/v1/xai/chat/completions"),
    },
];

pub fn provider(vendor: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == vendor)
}

/// Unknown vendors fall back to Anthropic, as the old `match` arms did; callers validate the vendor first.
fn provider_or_default(vendor: &str) -> &'static Provider {
    provider(vendor).unwrap_or(&PROVIDERS[1])
}

/// "a, b or c" for an error message.
pub fn id_list(f: impl Fn(&Provider) -> bool) -> String {
    let ids: Vec<&str> = PROVIDERS.iter().filter(|p| f(p)).map(|p| p.id).collect();
    match ids.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => ids.join(""),
    }
}

/// Puts the key on a request the way this provider wants it.
pub fn with_auth(b: reqwest::RequestBuilder, auth: Auth, key: &str) -> reqwest::RequestBuilder {
    match auth {
        Auth::Bearer => b.header("authorization", format!("Bearer {key}")),
        Auth::Anthropic => b
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01"),
        Auth::XiApiKey => b.header("xi-api-key", key),
    }
}

pub fn provider_name(vendor: &str) -> &str {
    provider(vendor).map_or(vendor, |p| p.name)
}

/// `GET /v1/providers`: no auth, readable from any origin (it is the same for everyone).
pub async fn providers() -> Json<Value> {
    Json(Value::Array(
        PROVIDERS
            .iter()
            .map(|p| {
                json!({"id": p.id, "name": p.name, "logo_url": null, "key_pattern_hint": p.hint,
                       "capabilities": p.caps, "console_url": p.console})
            })
            .collect(),
    ))
}

/// The free, side-effect-free endpoint each provider's key check calls.
pub fn endpoint(vendor: &str) -> &'static str {
    provider_or_default(vendor).key_check
}

// ---------- shape and provider check ----------

pub fn last4(key: &str) -> String {
    key.chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// What the provider said about a key: `valid` 200, `invalid` 401, `unverified` 403 (a restricted key may lack
/// the models-list permission), `unreachable` anything else (network, 5xx, rate limit).
pub struct KeyCheck {
    pub result: &'static str,
    pub endpoint: Option<&'static str>,
    pub at: Option<String>,
}
impl KeyCheck {
    fn from_status(vendor: &str, status: u16) -> KeyCheck {
        KeyCheck {
            result: match status {
                200 => "valid",
                401 | MANAGEMENT => "invalid",
                403 => "unverified",
                _ => "unreachable",
            },
            endpoint: Some(endpoint(vendor)),
            at: Some(now()),
        }
    }
    /// The result recorded when an enrollment's key was uploaded and checked.
    pub fn stored(vendor: &str, result: Option<&str>) -> KeyCheck {
        let result = match result {
            Some("valid") => "valid",
            Some("unverified") => "unverified",
            Some("unreachable") => "unreachable",
            _ => {
                return KeyCheck {
                    result: "unknown",
                    endpoint: None,
                    at: None,
                }
            }
        };
        KeyCheck {
            result,
            endpoint: Some(endpoint(vendor)),
            at: Some(now()),
        }
    }
    /// A key the provider itself just issued to us (OAuth): nothing to ask it.
    pub fn issued(vendor: &str) -> KeyCheck {
        KeyCheck {
            result: "valid",
            endpoint: Some(endpoint(vendor)),
            at: Some(now()),
        }
    }
}

/// Vendors whose key may be stored: the proxy vendors, Gemini (agent grants only, see `agent.rs`) and usage-only
/// ElevenLabs. Every other caller of `vendor_ok` (connect, grants, coupons, enroll, usage filters) keeps rejecting both.
pub fn storable_ok(v: &str) -> R<()> {
    if provider(v).is_some() {
        Ok(())
    } else {
        vendor_ok(v)
    }
}

/// Shape check only (no network): admin keys and other vendors' keys are refused.
fn shape_check_storable(vendor: &str, raw: &str) -> R<String> {
    storable_ok(vendor)?;
    let key = raw.trim();
    if key.len() < 8 || key.len() > 512 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(bad("api_key looks invalid"));
    }
    let p = provider_or_default(vendor);
    let shape = key.starts_with(p.prefix) && !p.not.iter().any(|n| key.starts_with(n));
    if !shape {
        let msg = p.shape_msg;
        return Err(api(400, "invalid_key", msg));
    }
    Ok(key.to_string())
}

/// HTTP status of the provider's free model list for this key (0 = no answer). No inference, no cost.
/// `mock`: the account's transport is mock (`AppState::mock_transport`): canned answers, no network.
async fn probe(s: &AppState, mock: bool, vendor: &str, key: &str) -> u16 {
    if mock {
        return if key.contains("KEYALA_MOCK_MGMT") {
            MANAGEMENT
        } else if key.contains("KEYALA_MOCK_INVALID") {
            401
        } else if key.contains("KEYALA_MOCK_RESTRICTED") {
            403
        } else if key.contains("KEYALA_MOCK_DOWN") {
            0
        } else {
            200
        };
    }
    let req = with_auth(
        s.http.get(endpoint(vendor)),
        provider_or_default(vendor).auth,
        key,
    );
    match req.timeout(Duration::from_secs(10)).send().await {
        // OpenRouter's key endpoint says what kind of key this is: a management key is not an ordinary key
        Ok(r) if vendor == "openrouter" && r.status().as_u16() == 200 => {
            match crate::usage_connections::read_capped(r).await {
                Some(b) if crate::usage_connections::is_management(&b) => MANAGEMENT,
                _ => 200,
            }
        }
        Ok(r) => r.status().as_u16(),
        Err(_) => 0,
    }
}

/// Pseudo status of `probe`: the provider says this is a management/provisioning key.
const MANAGEMENT: u16 = 1000;

/// Shape check, then the provider check. Only a 401 rejects (400 `invalid_key`); a 403 can be a restricted key
/// and the provider may be down, so those keys are kept and say so in `check`.
/// `user` is whose key it is (None = unknown, treated as live): a mock account's key never reaches a provider.
pub async fn check_key(
    s: &AppState,
    user: Option<&str>,
    vendor: &str,
    raw: &str,
) -> R<(String, KeyCheck)> {
    vendor_ok(vendor)?;
    check_key_storable(s, user, vendor, raw).await
}

/// Same, for the key routes: ElevenLabs allowed.
async fn check_key_storable(
    s: &AppState,
    user: Option<&str>,
    vendor: &str,
    raw: &str,
) -> R<(String, KeyCheck)> {
    let key = shape_check_storable(vendor, raw)?;
    let mock = match user {
        Some(u) => s.mock_transport(u).await?,
        None => s.cfg.vendor_mock,
    };
    let st = probe(s, mock, vendor, &key).await;
    if st == MANAGEMENT {
        return Err(api(
            400,
            "invalid_key",
            "this is a management key; Keyala only accepts ordinary API keys",
        ));
    }
    if st == 401 {
        return Err(api(
            400,
            "invalid_key",
            "the provider rejected this key (wrong, revoked or disabled)",
        ));
    }
    let c = KeyCheck::from_status(vendor, st);
    Ok((key, c))
}

// ---------- metadata ----------

fn text(v: &str, max: usize, what: &str) -> R<String> {
    let v = v.trim();
    if v.is_empty() || v.chars().count() > max || v.chars().any(char::is_control) {
        return Err(bad(format!(
            "{what} must be 1-{max} characters without control characters"
        )));
    }
    Ok(v.to_string())
}
fn opt_text(v: Option<String>, max: usize, what: &str) -> R<Option<String>> {
    v.filter(|v| !v.trim().is_empty())
        .map(|v| text(&v, max, what))
        .transpose()
}

pub struct Meta {
    pub name: String,
    pub purpose: Option<String>,
    pub project: Option<String>,
}
impl Meta {
    /// `name` may be absent only where a default exists (enroll/OAuth): `{Provider} ••••{last4}` is filled later.
    pub fn parse(
        name: Option<String>,
        purpose: Option<String>,
        project: Option<String>,
    ) -> R<(Option<String>, Option<String>, Option<String>)> {
        Ok((
            name.map(|n| text(&n, 60, "name")).transpose()?,
            opt_text(purpose, 200, "purpose")?,
            opt_text(project, 60, "project")?,
        ))
    }
    pub fn resolve(
        (name, purpose, project): (Option<String>, Option<String>, Option<String>),
        vendor: &str,
        key: &str,
    ) -> Meta {
        Meta {
            name: name.unwrap_or_else(|| format!("{} ••••{}", provider_name(vendor), last4(key))),
            purpose,
            project,
        }
    }
}

// ---------- the Key JSON ----------

const KEY_SELECT: &str = "SELECT k.id, k.vendor, k.name, k.purpose, k.project, k.last4, k.key_version, k.check_result, k.check_endpoint, k.checked_at, k.created_at, k.updated_at, k.secret_updated_at, \
    k.last_used_at AS last_used, \
    (SELECT COUNT(*) FROM grants g WHERE g.key_id=k.id AND g.revoked_at IS NULL) AS grant_count FROM keys k";

#[derive(sqlx::FromRow)]
struct KeyRow {
    id: String,
    vendor: String,
    name: String,
    purpose: Option<String>,
    project: Option<String>,
    last4: String,
    key_version: i64,
    check_result: String,
    check_endpoint: Option<String>,
    checked_at: Option<String>,
    created_at: String,
    updated_at: String,
    secret_updated_at: String,
    last_used: Option<String>,
    grant_count: i64,
}
impl KeyRow {
    fn json(&self) -> Value {
        json!({"id": self.id, "vendor": self.vendor, "name": self.name, "purpose": self.purpose,
               "project": self.project, "last4": self.last4, "status": "active", "key_version": self.key_version,
               "check": {"result": self.check_result, "endpoint": self.check_endpoint, "checked_at": self.checked_at},
               "created_at": self.created_at, "updated_at": self.updated_at, "secret_updated_at": self.secret_updated_at,
               "last_used_via_keyala_at": self.last_used, "grant_count": self.grant_count})
    }
}

/// One of the user's active keys; a foreign, unknown or removed id is the same 404.
pub async fn key_value(s: &AppState, user: &str, id: &str) -> R<Value> {
    let r: Option<KeyRow> = sqlx::query_as(&format!(
        "{KEY_SELECT} WHERE k.id=? AND k.user_id=? AND k.status='active'"
    ))
    .bind(id)
    .bind(user)
    .fetch_optional(&s.db)
    .await?;
    r.map(|r| r.json()).ok_or_else(|| not_found("key"))
}

/// The user's active keys of one vendor, for the connect preview.
pub async fn keys_of_vendor(s: &AppState, user: &str, vendor: &str) -> R<Vec<Value>> {
    let rows: Vec<KeyRow> = sqlx::query_as(&format!(
        "{KEY_SELECT} WHERE k.user_id=? AND k.vendor=? AND k.status='active' ORDER BY k.created_at, k.id"
    ))
    .bind(user)
    .bind(vendor)
    .fetch_all(&s.db)
    .await?;
    Ok(rows.iter().map(KeyRow::json).collect())
}

pub async fn list(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    let rows: Vec<KeyRow> = sqlx::query_as(&format!(
        "{KEY_SELECT} WHERE k.user_id=? AND k.status='active' ORDER BY k.vendor, k.created_at, k.id"
    ))
    .bind(u)
    .fetch_all(&s.db)
    .await?;
    Ok(Json(rows.iter().map(KeyRow::json).collect()))
}

// ---------- create ----------

/// Inserts a new active key and returns its id. The cap is checked inside the INSERT itself, so concurrent
/// creations cannot slip past it. A new key is never bound to any grant here: a grant without a key (an old one
/// whose user had none when KEYALA-28 shipped) stays `no_key` until the user rebinds it explicitly.
pub async fn insert_key(
    s: &AppState,
    c: &mut SqliteConnection,
    user: &str,
    vendor: &str,
    key: &str,
    m: &Meta,
    chk: &KeyCheck,
) -> R<String> {
    let id = format!("key_{}", rand_b64(16));
    let (ct, nonce) = encrypt(&s.cfg.master_key, &key_aad(user, vendor, &id), key);
    let t = now();
    let r = sqlx::query(
        "INSERT INTO keys (id,user_id,vendor,name,purpose,project,last4,ciphertext,nonce,check_result,check_endpoint,checked_at,created_at,updated_at,secret_updated_at) \
         SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13,?13 \
         WHERE (SELECT COUNT(*) FROM keys WHERE user_id=?2 AND vendor=?3 AND status='active') < ?14 \
           AND (SELECT COUNT(*) FROM keys WHERE user_id=?2 AND status='active') < ?15 \
           AND (SELECT COUNT(*) FROM keys WHERE user_id=?2) < ?16",
    )
    .bind(&id).bind(user).bind(vendor).bind(&m.name).bind(&m.purpose).bind(&m.project).bind(last4(key))
    .bind(ct).bind(nonce).bind(chk.result).bind(chk.endpoint).bind(&chk.at).bind(&t)
    .bind(MAX_PER_VENDOR).bind(MAX_ACTIVE).bind(MAX_ROWS)
    .execute(&mut *c)
    .await?;
    if r.rows_affected() != 1 {
        // removed keys stay as label rows, so the total-rows cap cannot be cleared by removing a key
        let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM keys WHERE user_id=?")
            .bind(user)
            .fetch_one(&mut *c)
            .await?;
        let msg = if rows >= MAX_ROWS {
            format!("this account has reached its limit of {MAX_ROWS} stored key records (removed keys count); no more keys can be added")
        } else {
            format!("you can keep up to {MAX_PER_VENDOR} keys per provider and {MAX_ACTIVE} in total; remove one first")
        };
        return Err(api(409, "too_many_keys", msg));
    }
    Ok(id)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewKey {
    vendor: String,
    api_key: String,
    name: String,
    purpose: Option<String>,
    project: Option<String>,
}

pub async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    J(b): J<NewKey>,
) -> R<(StatusCode, Json<Value>)> {
    let u = auth_level(&s, &h, ACT).await?;
    let (name, purpose, project) = Meta::parse(Some(b.name), b.purpose, b.project)?;
    let (key, chk) = check_key_storable(&s, Some(u.as_str()), &b.vendor, &b.api_key).await?;
    let m = Meta::resolve((name, purpose, project), &b.vendor, &key);
    let mut tx = s.db.begin().await?;
    let id = insert_key(&s, &mut tx, &u, &b.vendor, &key, &m, &chk).await?;
    tx.commit().await?;
    let k = key_value(&s, &u, &id).await?;
    emit(&s, &u, "key.updated", &k);
    Ok((StatusCode::CREATED, Json(k)))
}

// ---------- update ----------

fn some<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchKey {
    #[serde(default, deserialize_with = "some")]
    name: Option<Option<String>>,
    #[serde(default, deserialize_with = "some")]
    purpose: Option<Option<String>>,
    #[serde(default, deserialize_with = "some")]
    project: Option<Option<String>>,
}

pub async fn patch(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    J(b): J<PatchKey>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, ACT).await?;
    if b.name.is_none() && b.purpose.is_none() && b.project.is_none() {
        return Err(bad("send at least one of name, purpose, project"));
    }
    let name = match b.name {
        Some(None) => return Err(bad("name cannot be null")),
        Some(Some(n)) => Some(text(&n, 60, "name")?),
        None => None,
    };
    let purpose = b.purpose.map(|v| opt_text(v, 200, "purpose")).transpose()?;
    let project = b.project.map(|v| opt_text(v, 60, "project")).transpose()?;
    let r = sqlx::query(
        "UPDATE keys SET name=CASE WHEN ?1 THEN ?2 ELSE name END, purpose=CASE WHEN ?3 THEN ?4 ELSE purpose END, \
         project=CASE WHEN ?5 THEN ?6 ELSE project END, updated_at=?7 WHERE id=?8 AND user_id=?9 AND status='active'",
    )
    .bind(name.is_some()).bind(&name)
    .bind(purpose.is_some()).bind(purpose.flatten())
    .bind(project.is_some()).bind(project.flatten())
    .bind(now()).bind(&id).bind(&u)
    .execute(&s.db)
    .await?;
    if r.rows_affected() != 1 {
        return Err(not_found("key"));
    }
    let k = key_value(&s, &u, &id).await?;
    emit(&s, &u, "key.updated", &k);
    Ok(Json(k))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewSecret {
    api_key: String,
}

/// Replaces the key material. The id stays; `key_version` goes up so a statement or request can say which
/// version of the key it used. Calls already `sending` keep the secret they captured.
pub async fn replace_secret(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    J(b): J<NewSecret>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, ACT).await?;
    let vendor: String =
        sqlx::query_scalar("SELECT vendor FROM keys WHERE id=? AND user_id=? AND status='active'")
            .bind(&id)
            .bind(&u)
            .fetch_optional(&s.db)
            .await?
            .ok_or_else(|| not_found("key"))?;
    let (key, chk) = check_key_storable(&s, Some(u.as_str()), &vendor, &b.api_key).await?;
    let (ct, nonce) = encrypt(&s.cfg.master_key, &key_aad(&u, &vendor, &id), &key);
    let t = now();
    let mut tx = s.db.begin().await?;
    let r = sqlx::query("UPDATE keys SET ciphertext=?, nonce=?, last4=?, key_version=key_version+1, check_result=?, check_endpoint=?, checked_at=?, secret_updated_at=?, updated_at=? WHERE id=? AND user_id=? AND status='active'")
        .bind(ct).bind(nonce).bind(last4(&key)).bind(chk.result).bind(chk.endpoint).bind(&chk.at).bind(&t).bind(&t).bind(&id).bind(&u)
        .execute(&mut *tx).await?;
    if r.rows_affected() != 1 {
        return Err(not_found("key")); // removed while the provider was being asked
    }
    // a snapshot read with the old secret may belong to another account
    crate::usage_connections::forget_key(&mut tx, &u, &id, true).await?;
    tx.commit().await?;
    let k = key_value(&s, &u, &id).await?;
    emit(&s, &u, "key.updated", &k);
    Ok(Json(k))
}

/// Asks the provider again. Never deletes or rejects the key: a 401 is recorded as `invalid`.
pub async fn check(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, ACT).await?;
    let row: Option<(String, Vec<u8>, Vec<u8>, i64)> = sqlx::query_as("SELECT vendor, ciphertext, nonce, key_version FROM keys WHERE id=? AND user_id=? AND status='active' AND ciphertext IS NOT NULL")
        .bind(&id).bind(&u).fetch_optional(&s.db).await?;
    let (vendor, ct, nonce, version) = row.ok_or_else(|| not_found("key"))?;
    let key = decrypt(&s.cfg.master_key, &key_aad(&u, &vendor, &id), &ct, &nonce)
        .ok_or_else(|| api(503, "data_key_unreadable", "stored data cannot be decrypted with this server's key; the operator has been alerted"))?;
    let mock = s.mock_transport(&u).await?;
    let chk = KeyCheck::from_status(&vendor, probe(&s, mock, &vendor, &key).await);
    // only if the secret was not replaced meanwhile: a result about an old secret says nothing about the new one
    sqlx::query("UPDATE keys SET check_result=?, check_endpoint=?, checked_at=?, updated_at=? WHERE id=? AND user_id=? AND status='active' AND key_version=?")
        .bind(chk.result).bind(chk.endpoint).bind(&chk.at).bind(now()).bind(&id).bind(&u).bind(version)
        .execute(&s.db).await?;
    let k = key_value(&s, &u, &id).await?;
    emit(&s, &u, "key.updated", &k);
    Ok(Json(k))
}

// ---------- remove ----------

pub async fn remove(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<StatusCode> {
    let u = auth_level(&s, &h, ACT).await?;
    let t = now();
    let mut tx = s.db.begin().await?;
    let r = sqlx::query("UPDATE keys SET status='removed', ciphertext=NULL, nonce=NULL, purpose=NULL, removed_at=?, updated_at=? WHERE id=? AND user_id=? AND status='active'")
        .bind(&t).bind(&t).bind(&id).bind(&u).execute(&mut *tx).await?;
    if r.rows_affected() != 1 {
        return Err(not_found("key"));
    }
    crate::usage_connections::forget_key(&mut tx, &u, &id, false).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- startup: the one-key-per-vendor rows become keys ----------

/// Moves every `api_keys` row into `keys` in ONE transaction: decrypt with the old AAD (`user|vendor`), mint a key
/// id, re-encrypt with the new AAD (`user|vendor|key_id`), bind the user's grants of that billing vendor to it and
/// delete the old row. Any failure (an unreadable ciphertext, a wrong master key) rolls everything back and fails
/// startup: no key is left half-moved and the old rows stay as they were.
pub async fn migrate_legacy_keys(
    db: &SqlitePool,
    master: &[u8; 32],
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut tx = db.begin().await?;
    // a write first: the rows read below cannot change under us
    let moved = sqlx::query("UPDATE api_keys SET last4=last4")
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if moved == 0 {
        return Ok(0);
    }
    #[allow(clippy::type_complexity)]
    let rows: Vec<(String, String, Vec<u8>, Vec<u8>, String, String)> = sqlx::query_as(
        "SELECT user_id, vendor, ciphertext, nonce, last4, created_at FROM api_keys ORDER BY created_at, user_id, vendor",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (user, vendor, ct, nonce, l4, created) in &rows {
        let plain = decrypt(master, &legacy_key_aad(user, vendor), ct, nonce).ok_or_else(|| {
            format!("a stored {vendor} key could not be decrypted: is KEYALA_MASTER_KEY the one this database was written with? Nothing was changed.")
        })?;
        let id = format!("key_{}", rand_b64(16));
        let (nct, nn) = encrypt(master, &key_aad(user, vendor, &id), &plain);
        let name = format!("{} ••••{}", provider_name(vendor), l4);
        sqlx::query("INSERT INTO keys (id,user_id,vendor,name,last4,ciphertext,nonce,created_at,updated_at,secret_updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8,?8)")
            .bind(&id).bind(user).bind(vendor).bind(name).bind(l4).bind(nct).bind(nn).bind(created)
            .execute(&mut *tx).await?;
        sqlx::query("UPDATE grants SET key_id=? WHERE user_id=? AND coupon_id IS NULL AND COALESCE(billing_vendor,vendor)=?")
            .bind(&id).bind(user).bind(vendor).execute(&mut *tx).await?;
    }
    sqlx::query("DELETE FROM api_keys")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    tracing::info!("moved {} stored key(s) to per-key ids", rows.len());
    Ok(rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_table_keeps_old_rules() {
        assert_eq!(
            id_list(|p| p.app),
            "openai, anthropic, openrouter, elevenlabs, gemini or xai"
        );
        assert_eq!(
            id_list(|p| p.agent),
            "openai, openrouter, elevenlabs, gemini or xai"
        );
        let ok = |v: &str, k: &str| {
            let p = provider(v).unwrap();
            k.starts_with(p.prefix) && !p.not.iter().any(|n| k.starts_with(n))
        };
        assert!(
            ok("openai", "sk-proj-abc") && !ok("openai", "sk-ant-x") && !ok("openai", "sk-admin-x")
        );
        assert!(ok("anthropic", "sk-ant-api03") && !ok("anthropic", "sk-ant-admin01"));
        assert!(ok("openrouter", "sk-or-v1") && !ok("openrouter", "sk-x"));
        assert!(ok("elevenlabs", "sk_abc") && !ok("elevenlabs", "sk-abc"));
        assert!(ok("gemini", "AIzaabc") && !ok("gemini", "sk_abc") && !ok("gemini", "sk-abc"));
        assert!(ok("xai", "xai-abc") && !ok("xai", "sk-proj-abc") && !ok("xai", "sk_abc"));
        // every proxy-capable row has a fixed upstream and a Keyala path
        for p in &PROVIDERS {
            assert_eq!(p.caps.contains(&"proxy"), p.upstream.is_some(), "{}", p.id);
            assert_eq!(p.upstream.is_some(), p.path.is_some(), "{}", p.id);
        }
        assert_eq!(endpoint("nope"), "https://api.anthropic.com/v1/models");
    }
}
