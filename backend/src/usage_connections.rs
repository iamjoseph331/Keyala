//! Provider usage connections (KEYALA-42): the user opts one stored key in, then taps sync; Keyala asks the
//! provider's own free metadata endpoint (fixed URL, the stored key as credential) and keeps only the latest
//! normalized snapshot, sealed with the user's data key. Nothing is called on list or create.
use crate::keys::provider_name;
use crate::routes::not_found;
use crate::*;
use axum::{
    extract::{Path, State},
    http::header,
    response::Response,
};

const MAX_CONNECTIONS: i64 = 20;
const SYNC_GAP_SECS: i64 = 60;
const RETENTION_DAYS: i64 = 396; // exactly 396 days, a little over 13 months
const MAX_BODY: usize = 64 * 1024;
const MAX_NUMBER: f64 = 1e15;

fn supported(vendor: &str) -> bool {
    matches!(vendor, "openrouter" | "elevenlabs")
}

fn json_ns(status: StatusCode, v: Value) -> Response {
    (status, Json(v)).into_response() // no-store comes from the route layer
}

// ---------- provider answers -> one normalized snapshot ----------

/// What a sync stores and shows. `None` is unknown, never zero.
#[derive(Debug, PartialEq)]
pub struct Observed {
    pub unit: &'static str,
    pub used: Option<f64>,
    pub limit: Option<f64>,
    pub remaining: Option<f64>,
    pub reset_at: Option<String>,
    pub source: &'static str,
    /// ElevenLabs `max_credit_limit_extension`: how far usage may run past the plan (and be billed extra).
    /// None = not reported (OpenRouter, or ElevenLabs left it out); the TTS review warns when it is above 0.
    pub overage_limit: Option<f64>,
}

#[derive(Debug, PartialEq)]
pub enum Fail {
    Permission,
    Management,
    Unavailable,
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64()
        .filter(|n| n.is_finite() && (0.0..=MAX_NUMBER).contains(n))
}

/// OpenRouter `GET /api/v1/key`: only data.usage / limit / limit_remaining are read. A management key is refused.
pub fn parse_openrouter(body: &[u8]) -> Result<Observed, Fail> {
    let v: Value = serde_json::from_slice(body).map_err(|_| Fail::Unavailable)?;
    let d = v
        .get("data")
        .filter(|d| d.is_object())
        .ok_or(Fail::Unavailable)?;
    if d["is_management_key"].as_bool() == Some(true)
        || d["is_provisioning_key"].as_bool() == Some(true)
    {
        return Err(Fail::Management);
    }
    Ok(Observed {
        unit: "usd",
        used: num(&d["usage"]),
        limit: num(&d["limit"]),
        remaining: num(&d["limit_remaining"]),
        reset_at: None,
        source: "openrouter:key",
        overage_limit: None,
    })
}

/// ElevenLabs `GET /v1/user/subscription`: character_count / character_limit / next reset only.
pub fn parse_elevenlabs(body: &[u8]) -> Result<Observed, Fail> {
    let v: Value = serde_json::from_slice(body).map_err(|_| Fail::Unavailable)?;
    if !v.is_object() {
        return Err(Fail::Unavailable);
    }
    let (used, limit) = (num(&v["character_count"]), num(&v["character_limit"]));
    let reset_at = v["next_character_count_reset_unix"]
        .as_i64()
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .filter(|t| t.timestamp() > 0 && t.timestamp() < 4_102_444_800) // 1970 < t < 2100
        .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    Ok(Observed {
        unit: "characters",
        used,
        limit,
        remaining: used.zip(limit).map(|(u, l)| (l - u).max(0.0)),
        reset_at,
        source: "elevenlabs:subscription",
        overage_limit: num(&v["max_credit_limit_extension"]),
    })
}

fn parse(vendor: &str, body: &[u8]) -> Result<Observed, Fail> {
    match vendor {
        "openrouter" => parse_openrouter(body),
        _ => parse_elevenlabs(body),
    }
}

const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/key";
const ELEVENLABS_URL: &str = "https://api.elevenlabs.io/v1/user/subscription";

/// Canned answers instead of the network, chosen by a marker inside the (fake) key.
async fn mock_body(key: &str, vendor: &str) -> Result<Vec<u8>, Fail> {
    if key.contains("KEYALA_MOCK_SLOW") {
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    if key.contains("KEYALA_MOCK_INVALID") {
        return Err(Fail::Permission);
    }
    if key.contains("KEYALA_MOCK_DOWN") {
        return Err(Fail::Unavailable);
    }
    if key.contains("KEYALA_MOCK_MALFORMED") {
        return Ok(b"<html>not json</html>".to_vec());
    }
    let reset = chrono::Utc::now().timestamp() + 86_400;
    let b = match (vendor, key) {
        ("openrouter", k) if k.contains("KEYALA_MOCK_MGMT") => {
            json!({"data": {"is_management_key": true, "usage": 1}})
        }
        ("openrouter", k) if k.contains("KEYALA_MOCK_NULLS") => {
            json!({"data": {"usage": null, "limit": null, "limit_remaining": null}})
        }
        ("openrouter", k) if k.contains("KEYALA_MOCK_BAD") => {
            json!({"data": {"usage": -3.0, "limit": 1e300, "limit_remaining": "x"}})
        }
        ("openrouter", k) if k.contains("KEYALA_MOCK_ZERO") => {
            json!({"data": {"usage": 0, "limit": 5, "limit_remaining": 5}})
        }
        ("openrouter", _) => {
            json!({"data": {"usage": 1.5, "limit": 10.0, "limit_remaining": 8.5, "is_management_key": false}})
        }
        (_, k) if k.contains("KEYALA_MOCK_NULLS") => json!({}),
        (_, k) if k.contains("KEYALA_MOCK_BAD") => {
            json!({"character_count": -1, "character_limit": 1e300, "next_character_count_reset_unix": -5})
        }
        _ => {
            json!({"character_count": 1200, "character_limit": 10000, "next_character_count_reset_unix": reset})
        }
    };
    Ok(b.to_string().into_bytes())
}

/// The provider call: fixed URL, no redirects (the shared client), 10 s, body capped at 64 KB.
/// `mock`: the account's transport is mock (`AppState::mock_transport`): canned answers, no network.
async fn fetch(s: &AppState, mock: bool, vendor: &str, key: &str) -> Result<Vec<u8>, Fail> {
    if mock {
        return mock_body(key, vendor).await;
    }
    let req = match vendor {
        "openrouter" => s.http.get(OPENROUTER_URL).bearer_auth(key),
        _ => s.http.get(ELEVENLABS_URL).header("xi-api-key", key),
    };
    let r = req
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| Fail::Unavailable)?;
    match r.status().as_u16() {
        200 => {}
        401 | 403 => return Err(Fail::Permission),
        _ => return Err(Fail::Unavailable),
    }
    read_capped(r).await.ok_or(Fail::Unavailable)
}

/// The body of a provider answer, or None if it is longer than 64 KB or cannot be read.
pub async fn read_capped(r: reqwest::Response) -> Option<Vec<u8>> {
    read_capped_n(r, MAX_BODY).await
}

/// The whole body, or None if it is larger than `max` or the read fails part-way.
pub async fn read_capped_n(mut r: reqwest::Response, max: usize) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(c) = r.chunk().await.ok()? {
        if body.len() + c.len() > max {
            return None;
        }
        body.extend_from_slice(&c);
    }
    Some(body)
}

/// OpenRouter's key answer flags a management or provisioning key.
pub fn is_management(body: &[u8]) -> bool {
    serde_json::from_slice::<Value>(body).is_ok_and(|v| {
        v["data"]["is_management_key"].as_bool() == Some(true)
            || v["data"]["is_provisioning_key"].as_bool() == Some(true)
    })
}

// ---------- JSON ----------

fn snapshot_aad(conn: &str, snap: &str) -> String {
    format!("usc|{conn}|{snap}")
}

fn cutoff() -> String {
    (chrono::Utc::now() - chrono::Duration::days(RETENTION_DAYS))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    key_id: String,
    vendor: String,
    created_at: String,
    key_name: String,
    key_last4: String,
    snap_id: Option<String>,
    snap_content: Option<Vec<u8>>,
    snap_nonce: Option<Vec<u8>>,
}

const SELECT: &str = "SELECT c.id, c.key_id, c.vendor, c.created_at, k.name AS key_name, k.last4 AS key_last4, \
    s.snapshot_id AS snap_id, s.content AS snap_content, s.nonce AS snap_nonce \
    FROM usage_connections c JOIN keys k ON k.id=c.key_id AND k.status='active' \
    LEFT JOIN usage_snapshots s ON s.connection_id=c.id AND s.key_version=k.key_version AND s.synced_at>?1";

async fn rows(s: &AppState, user: &str, only: Option<&str>) -> R<Vec<Value>> {
    let q = format!(
        "{SELECT} WHERE c.user_id=?2 AND (?3 IS NULL OR c.id=?3) ORDER BY c.created_at, c.id"
    );
    let rows: Vec<Row> = sqlx::query_as(&q)
        .bind(cutoff())
        .bind(user)
        .bind(only)
        .fetch_all(&s.db)
        .await?;
    let dek = if rows.iter().any(|r| r.snap_content.is_some()) {
        Some(user_dek(s, user).await?)
    } else {
        None
    };
    Ok(rows
        .into_iter()
        .map(|r| {
            let latest = match (&dek, &r.snap_id, &r.snap_content, &r.snap_nonce) {
                (Some(d), Some(sid), Some(ct), Some(n)) => {
                    decrypt(d, &snapshot_aad(&r.id, sid), ct, n)
                        .and_then(|p| serde_json::from_str::<Value>(&p).ok())
                }
                _ => None,
            };
            json!({"id": r.id, "key_id": r.key_id, "vendor": r.vendor, "key_name": r.key_name,
                   "key_last4": r.key_last4, "scope": if r.vendor == "openrouter" { "key" } else { "account" },
                   "created_at": r.created_at, "latest": latest})
        })
        .collect())
}

// ---------- routes ----------

pub async fn list(State(s): State<AppState>, h: HeaderMap) -> R<Response> {
    let u = auth_level(&s, &h, ACT).await?;
    Ok(json_ns(
        StatusCode::OK,
        Value::Array(rows(&s, &u, None).await?),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewConnection {
    key_id: String,
}

pub async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    J(b): J<NewConnection>,
) -> R<Response> {
    let u = auth_level(&s, &h, ACT).await?;
    let vendor: String =
        sqlx::query_scalar("SELECT vendor FROM keys WHERE id=? AND user_id=? AND status='active'")
            .bind(&b.key_id)
            .bind(&u)
            .fetch_optional(&s.db)
            .await?
            .ok_or_else(|| not_found("key"))?;
    if !supported(&vendor) {
        return Err(api(
            422,
            "unsupported_vendor",
            format!(
                "{} keys cannot be connected for usage",
                provider_name(&vendor)
            ),
        ));
    }
    let id = new_id("uc");
    // the key is re-checked inside the INSERT itself: a key removed after the lookup above (its connections are
    // deleted in the removal transaction) cannot get a dangling connection
    let r = sqlx::query(
        "INSERT INTO usage_connections (id,user_id,key_id,vendor,created_at) \
         SELECT ?1,?2,k.id,k.vendor,?5 FROM keys k WHERE k.id=?3 AND k.user_id=?2 AND k.status='active' \
           AND k.vendor IN ('openrouter','elevenlabs') \
           AND (SELECT COUNT(*) FROM usage_connections WHERE user_id=?2) < ?6 \
         ON CONFLICT(key_id) DO NOTHING",
    )
    .bind(&id).bind(&u).bind(&b.key_id).bind(&vendor).bind(now()).bind(MAX_CONNECTIONS)
    .execute(&s.db)
    .await?;
    let created = r.rows_affected() == 1;
    let id = if created {
        id
    } else {
        let existing: Option<String> =
            sqlx::query_scalar("SELECT id FROM usage_connections WHERE key_id=? AND user_id=?")
                .bind(&b.key_id)
                .bind(&u)
                .fetch_optional(&s.db)
                .await?;
        match existing {
            Some(id) => id,
            None => {
                let active: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM keys WHERE id=? AND user_id=? AND status='active'",
                )
                .bind(&b.key_id)
                .bind(&u)
                .fetch_one(&s.db)
                .await?;
                return Err(if active == 0 {
                    not_found("key") // removed meanwhile
                } else {
                    api(409, "too_many_connections", format!("up to {MAX_CONNECTIONS} usage connections per account; disconnect one first"))
                });
            }
        }
    };
    let v = rows(&s, &u, Some(&id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| not_found("usage connection"))?;
    Ok(json_ns(
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        v,
    ))
}

pub async fn sync(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R<Response> {
    let u = auth_level(&s, &h, ACT).await?;
    // a new outbound call: the operator's pause switch covers it like proxy calls
    if crate::ops::paused(&s) {
        return Err(api(
            503,
            "upstream_paused",
            "the operator paused provider calls; try again later",
        ));
    }
    #[allow(clippy::type_complexity)]
    let row: Option<(String, String, Vec<u8>, Vec<u8>, i64)> = sqlx::query_as(
        "SELECT c.vendor, c.key_id, k.ciphertext, k.nonce, k.key_version FROM usage_connections c \
         JOIN keys k ON k.id=c.key_id AND k.status='active' AND k.ciphertext IS NOT NULL \
         WHERE c.id=? AND c.user_id=?",
    )
    .bind(&id)
    .bind(&u)
    .fetch_optional(&s.db)
    .await?;
    let (vendor, key_id, ct, nonce, version) = row.ok_or_else(|| not_found("usage connection"))?;
    // one sync per connection per minute, claimed atomically BEFORE the provider is asked (failures count too):
    // two syncs can never be in flight together, so an older answer cannot land after a newer one
    let t = now();
    let gap = (chrono::Utc::now() - chrono::Duration::seconds(SYNC_GAP_SECS))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let claimed = sqlx::query("UPDATE usage_connections SET last_sync_at=? WHERE id=? AND user_id=? AND (last_sync_at IS NULL OR last_sync_at<=?)")
        .bind(&t).bind(&id).bind(&u).bind(&gap)
        .execute(&s.db)
        .await?;
    if claimed.rows_affected() != 1 {
        let last: Option<String> = sqlx::query_scalar(
            "SELECT last_sync_at FROM usage_connections WHERE id=? AND user_id=?",
        )
        .bind(&id)
        .bind(&u)
        .fetch_optional(&s.db)
        .await?
        .flatten();
        let wait = last
            .and_then(|l| chrono::DateTime::parse_from_rfc3339(&l).ok())
            .map(|l| {
                SYNC_GAP_SECS - (chrono::Utc::now() - l.with_timezone(&chrono::Utc)).num_seconds()
            })
            .unwrap_or(SYNC_GAP_SECS)
            .clamp(1, SYNC_GAP_SECS);
        let body = json!({"error": {"type": "rate_limited", "message": format!("this connection was synced less than {SYNC_GAP_SECS} seconds ago; try again in {wait} seconds")}});
        let mut r = json_ns(StatusCode::TOO_MANY_REQUESTS, body);
        r.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from(wait));
        return Ok(r);
    }
    let key = decrypt(
        &s.cfg.master_key,
        &key_aad(&u, &vendor, &key_id),
        &ct,
        &nonce,
    )
    .ok_or_else(|| {
        api(
            503,
            "data_key_unreadable",
            "stored data cannot be decrypted with this server's key; the operator has been alerted",
        )
    })?;
    let mock = s.mock_transport(&u).await?;
    let obs = match fetch(&s, mock, &vendor, &key)
        .await
        .and_then(|b| parse(&vendor, &b))
    {
        Ok(o) => o,
        Err(Fail::Permission) => return Err(api(422, "provider_permission_required", "the provider refused this key for usage information (key rejected or missing permission)")),
        Err(Fail::Management) => return Err(api(422, "management_key_refused", "this is a management key; Keyala only reads usage with an ordinary key")),
        Err(Fail::Unavailable) => return Err(api(502, "provider_unavailable", "the provider could not be reached or answered unexpectedly")),
    };
    let synced = now();
    let snap_id = new_id("snap");
    let body = json!({"synced_at": synced, "period_start": null, "period_end": obs.reset_at, "unit": obs.unit,
                      "used": obs.used, "limit": obs.limit, "remaining": obs.remaining,
                      "reset_at": obs.reset_at, "source": obs.source, "overage_limit": obs.overage_limit});
    let dek = user_dek(&s, &u).await?;
    let (sct, sn) = encrypt(&dek, &snapshot_aad(&id, &snap_id), &body.to_string());
    // only while the connection exists and the key is still active at the version that was asked: a disconnect,
    // key removal or secret replacement during the provider call stores nothing
    let r = sqlx::query(
        "INSERT INTO usage_snapshots (connection_id,snapshot_id,user_id,key_version,synced_at,content,nonce) \
         SELECT ?1,?2,?3,?4,?5,?6,?7 WHERE EXISTS (SELECT 1 FROM usage_connections c JOIN keys k ON k.id=c.key_id \
           WHERE c.id=?1 AND c.user_id=?3 AND k.status='active' AND k.key_version=?4) \
         ON CONFLICT(connection_id) DO UPDATE SET snapshot_id=excluded.snapshot_id, key_version=excluded.key_version, \
           synced_at=excluded.synced_at, content=excluded.content, nonce=excluded.nonce \
           WHERE excluded.synced_at>=usage_snapshots.synced_at",
    )
    .bind(&id).bind(&snap_id).bind(&u).bind(version).bind(&synced).bind(sct).bind(sn)
    .execute(&s.db)
    .await?;
    if r.rows_affected() != 1 {
        return Err(not_found("usage connection")); // gone or its key changed meanwhile
    }
    let v = rows(&s, &u, Some(&id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| not_found("usage connection"))?;
    Ok(json_ns(StatusCode::OK, v))
}

pub async fn remove(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<StatusCode> {
    let u = auth_level(&s, &h, ACT).await?;
    let mut tx = s.db.begin().await?;
    sqlx::query("DELETE FROM usage_snapshots WHERE connection_id=? AND user_id=?")
        .bind(&id)
        .bind(&u)
        .execute(&mut *tx)
        .await?;
    let r = sqlx::query("DELETE FROM usage_connections WHERE id=? AND user_id=?")
        .bind(&id)
        .bind(&u)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    if r.rows_affected() != 1 {
        return Err(not_found("usage connection"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A key was removed (`secret_only` false) or its secret replaced (true): its snapshot goes, and so do the
/// connections when the key is gone.
pub async fn forget_key(
    c: &mut SqliteConnection,
    user: &str,
    key_id: &str,
    secret_only: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM usage_snapshots WHERE user_id=?1 AND connection_id IN (SELECT id FROM usage_connections WHERE key_id=?2 AND user_id=?1)")
        .bind(user).bind(key_id).execute(&mut *c).await?;
    if !secret_only {
        sqlx::query("DELETE FROM usage_connections WHERE key_id=? AND user_id=?")
            .bind(key_id)
            .bind(user)
            .execute(&mut *c)
            .await?;
    }
    Ok(())
}

/// Sweeper: snapshots older than the retention are deleted (reads already ignore them).
pub async fn sweep(s: &AppState) -> Result<u64, sqlx::Error> {
    Ok(
        sqlx::query("DELETE FROM usage_snapshots WHERE synced_at<=?")
            .bind(cutoff())
            .execute(&s.db)
            .await?
            .rows_affected(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openrouter_unknown_is_null_never_zero_and_bad_numbers_are_unknown() {
        let o = parse_openrouter(br#"{"data":{"usage":null,"limit":null}}"#).unwrap();
        assert_eq!((o.used, o.limit, o.remaining), (None, None, None));
        let o = parse_openrouter(br#"{"data":{"usage":0,"limit":5,"limit_remaining":5}}"#).unwrap();
        assert_eq!((o.used, o.remaining), (Some(0.0), Some(5.0)));
        let o = parse_openrouter(br#"{"data":{"usage":-1,"limit":1e300,"limit_remaining":"7"}}"#)
            .unwrap();
        assert_eq!((o.used, o.limit, o.remaining), (None, None, None));
        assert_eq!(
            parse_openrouter(br#"{"data":{"is_provisioning_key":true}}"#),
            Err(Fail::Management)
        );
        assert_eq!(parse_openrouter(b"nope"), Err(Fail::Unavailable));
        assert_eq!(parse_openrouter(br#"{"x":1}"#), Err(Fail::Unavailable));
    }

    #[test]
    fn elevenlabs_remaining_needs_both_and_never_goes_negative() {
        let o = parse_elevenlabs(br#"{"character_count":12000,"character_limit":10000,"next_character_count_reset_unix":1893456000,"max_credit_limit_extension":5000}"#).unwrap();
        assert_eq!(o.overage_limit, Some(5000.0));
        assert_eq!(
            (o.used, o.limit, o.remaining),
            (Some(12000.0), Some(10000.0), Some(0.0))
        );
        assert_eq!(o.reset_at.as_deref(), Some("2030-01-01T00:00:00Z"));
        let o = parse_elevenlabs(br#"{"character_count":5}"#).unwrap();
        assert_eq!(o.overage_limit, None);
        assert_eq!((o.limit, o.remaining, o.reset_at), (None, None, None));
        let o = parse_elevenlabs(
            br#"{"character_count":1,"character_limit":2,"next_character_count_reset_unix":-9}"#,
        )
        .unwrap();
        assert_eq!(o.reset_at, None);
    }
}
