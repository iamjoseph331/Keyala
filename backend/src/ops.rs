//! Account controls and operations: sign out everywhere, stop-all, account deletion, pause switch,
//! status, in-process backups.
use crate::{proxy::refund, routes::rate_limit, *};
use axum::extract::{ConnectInfo, State};
use sqlx::Row;
use std::{net::SocketAddr, path::PathBuf};

// ---------- pause switch & status ----------

/// Directory of the SQLite file (where PAUSE_UPSTREAM and deleted-accounts.log live); None for in-memory.
pub fn db_dir(cfg: &Config) -> Option<PathBuf> {
    let rest = cfg
        .database_url
        .strip_prefix("sqlite://")
        .or_else(|| cfg.database_url.strip_prefix("sqlite:"))?;
    let path = rest
        .split('?')
        .next()
        .filter(|p| !p.is_empty() && !p.starts_with(":memory:"))?;
    Some(match std::path::Path::new(path).parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    })
}

/// True while the operator has paused new provider calls (env flag or a PAUSE_UPSTREAM file). Cheap: one stat.
pub fn paused(s: &AppState) -> bool {
    s.cfg.pause_upstream || db_dir(&s.cfg).is_some_and(|d| d.join("PAUSE_UPSTREAM").exists())
}

/// Bytes free for an unprivileged writer on the filesystem holding `dir`; None where unknown (the guard is then off).
#[cfg(unix)]
#[allow(clippy::useless_conversion)] // statvfs field widths differ between Linux and macOS
fn free_bytes(dir: &std::path::Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs only writes into `st`; `path` is NUL-terminated and outlives the call.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(path.as_ptr(), &mut st) } == 0)
        .then(|| u64::from(st.f_bavail).saturating_mul(u64::from(st.f_frsize)))
}
#[cfg(not(unix))]
fn free_bytes(_: &std::path::Path) -> Option<u64> {
    None
}

/// Less than KEYALA_MIN_FREE_MB free beside the database. One error line when it starts, one info line when it ends.
pub fn storage_low(s: &AppState) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static LOW: AtomicBool = AtomicBool::new(false);
    let low = s.cfg.min_free_mb > 0
        && db_dir(&s.cfg)
            .and_then(|d| free_bytes(&d))
            .is_some_and(|f| f < s.cfg.min_free_mb.saturating_mul(1 << 20));
    if LOW.swap(low, Relaxed) != low {
        if low {
            tracing::error!("storage_low: under KEYALA_MIN_FREE_MB free beside the database; new calls are refused");
        } else {
            tracing::info!("storage ok again: new calls are accepted");
        }
    }
    low
}

pub async fn status(State(s): State<AppState>) -> (StatusCode, Json<Value>) {
    let db = sqlx::query("SELECT 1").execute(&s.db).await.is_ok();
    let code = if db {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        code,
        Json(
            json!({"ok": db, "paused": paused(&s), "db": db, "version": env!("CARGO_PKG_VERSION"),
                   "coupon_email": if s.cfg.email_mock { "mock" } else if s.cfg.resend_api_key.is_some() && s.cfg.email_from.is_some() { "resend" } else { "off" }}),
        ),
    )
}

// ---------- operator dashboard ----------

/// The caller's stable identity is in KEYALA_OPERATORS or was added from the Ops tab.
pub async fn is_operator(s: &AppState, uid: &str) -> R<bool> {
    let Some(id) = crate::plaza::stable_id(s, uid).await? else {
        return Ok(false);
    };
    Ok(s.cfg.operators.contains(&id)
        || sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM operators WHERE stable_id=?")
            .bind(&id)
            .fetch_one(&s.db)
            .await?
            > 0)
}

/// Same 404 as an unknown route for anyone who is not an operator.
async fn operator_only(s: &AppState, h: &HeaderMap) -> R<String> {
    let u = auth_level(s, h, READ).await?;
    if !is_operator(s, &u).await? {
        return Err(crate::routes::not_found("page"));
    }
    Ok(u)
}

/// KEYALA_OPERATORS first (`source: "env"`, removable only on the server), then the Ops tab's additions.
pub async fn operators(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    operator_only(&s, &h).await?;
    list_operators(&s).await
}

async fn list_operators(s: &AppState) -> R<Json<Value>> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT stable_id, created_at FROM operators ORDER BY created_at")
            .fetch_all(&s.db)
            .await?;
    let env = s
        .cfg
        .operators
        .iter()
        .map(|id| json!({"stable_id": id, "source": "env", "added_at": null}));
    let db = rows
        .into_iter()
        .filter(|(id, _)| !s.cfg.operators.contains(id))
        .map(|(id, at)| json!({"stable_id": id, "source": "console", "added_at": at}));
    Ok(Json(Value::Array(env.chain(db).collect())))
}

#[derive(Deserialize)]
pub struct OperatorIn {
    id: String,
}

/// `id` is a stable identity (`google:…`, `apple:…`, `password:…`) or the email of an account, which is
/// stored as that account's stable identity (so it survives an email change or a fresh database).
pub async fn add_operator(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<OperatorIn>,
) -> R<Json<Value>> {
    let u = operator_only(&s, &h).await?;
    let v = b.id.trim();
    let id = if v.len() <= 200
        && ["google:", "apple:", "password:"]
            .iter()
            .any(|p| v.len() > p.len() && v.starts_with(p))
    {
        v.to_string()
    } else {
        let uid: Option<String> =
            sqlx::query_scalar("SELECT id FROM users WHERE lower(email)=lower(?)")
                .bind(v)
                .fetch_optional(&s.db)
                .await?;
        let uid = uid.ok_or_else(|| api(404, "not_found", "no account has that email"))?;
        crate::plaza::stable_id(&s, &uid).await?.ok_or_else(|| {
            api(
                400,
                "no_stable_id",
                "that account has no Apple, Google or operator sign-in",
            )
        })?
    };
    let by = crate::plaza::stable_id(&s, &u).await?.unwrap_or_default();
    sqlx::query("INSERT OR IGNORE INTO operators (stable_id, added_by, created_at) VALUES (?,?,?)")
        .bind(&id)
        .bind(&by)
        .bind(now())
        .execute(&s.db)
        .await?;
    list_operators(&s).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    verdict: String,
}

/// `POST /v1/ops/requests/{id}/review` (operators only): records who checked an `uncertain` call, when, and what
/// they found. The status stays `uncertain`: a verdict is not proof of success, and nothing is resent or settled.
/// A later review replaces an earlier one.
pub async fn review_request(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    J(b): J<Review>,
) -> R<Json<Value>> {
    let op = operator_only(&s, &h).await?;
    if !["executed", "not_executed", "still_unknown"].contains(&b.verdict.as_str()) {
        return Err(bad(
            "verdict must be executed, not_executed or still_unknown",
        ));
    }
    let n = sqlx::query("UPDATE requests SET review_verdict=?, reviewed_by=?, reviewed_at=? WHERE id=? AND status='uncertain'")
        .bind(&b.verdict).bind(&op).bind(now()).bind(&id).execute(&s.db).await?.rows_affected();
    if n != 1 {
        return Err(api(404, "not_found", "no uncertain request with this id"));
    }
    emit_request(&s, "request.updated", &id).await;
    Ok(Json(json!({"request_id": id, "verdict": b.verdict})))
}

pub async fn remove_operator(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<OperatorIn>,
) -> R<Json<Value>> {
    operator_only(&s, &h).await?;
    if s.cfg.operators.contains(&b.id) {
        return Err(api(
            409,
            "env_operator",
            "set by KEYALA_OPERATORS; change it on the server",
        ));
    }
    sqlx::query("DELETE FROM operators WHERE stable_id=?")
        .bind(&b.id)
        .execute(&s.db)
        .await?;
    list_operators(&s).await
}

fn file_len(p: &std::path::Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

/// Aggregates for the operator: counts and sizes only, never an email, id, key or content.
/// Everyone else gets the same 404 as an unknown route.
pub async fn stats(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    operator_only(&s, &h).await?;
    let (d1, d7, m5) = (after(-86_400), after(-7 * 86_400), after(-300));
    let c = sqlx::query(
        "SELECT (SELECT COUNT(*) FROM users), \
           (SELECT COUNT(*) FROM users WHERE created_at>=?1), (SELECT COUNT(*) FROM users WHERE created_at>=?2), \
           (SELECT COUNT(DISTINCT user_id) FROM devices WHERE platform='apns'), \
           (SELECT COUNT(DISTINCT user_id) FROM devices WHERE platform='fcm'), \
           (SELECT COUNT(DISTINCT user_id) FROM requests WHERE created_at>=?3), \
           (SELECT COUNT(DISTINCT user_id) FROM requests WHERE created_at>=?1), \
           (SELECT COUNT(DISTINCT user_id) FROM requests WHERE created_at>=?2), \
           (SELECT COUNT(*) FROM apps WHERE deleted_at IS NULL), \
           (SELECT COUNT(*) FROM grants WHERE revoked_at IS NULL AND (expires_at IS NULL OR expires_at>?4)), \
           (SELECT COUNT(*) FROM keys WHERE status='active'), \
           (SELECT COUNT(*) FROM coupon_batches WHERE revoked_at IS NULL AND stopped_at IS NULL), \
           (SELECT COUNT(*) FROM coupons)",
    )
    .bind(&d1)
    .bind(&d7)
    .bind(&m5)
    .bind(now())
    .fetch_one(&s.db)
    .await?;
    let by_status: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT status, SUM(created_at>=?1), COUNT(*) FROM requests WHERE created_at>=?2 GROUP BY status ORDER BY status",
    )
    .bind(&d1)
    .bind(&d7)
    .fetch_all(&s.db)
    .await?;
    let (mut day, mut week) = (serde_json::Map::new(), serde_json::Map::new());
    for (st, n1, n7) in by_status {
        day.insert(st.clone(), n1.into());
        week.insert(st, n7.into());
    }
    let (db_file, db_bytes): (String, i64) = sqlx::query_as(
        "SELECT (SELECT file FROM pragma_database_list WHERE name='main'), page_count * page_size \
         FROM pragma_page_count(), pragma_page_size()",
    )
    .fetch_one(&s.db)
    .await?;
    let wal =
        (!db_file.is_empty()).then(|| file_len(std::path::Path::new(&format!("{db_file}-wal"))));
    let bk = s.cfg.backup_dir.as_deref().map(backups).unwrap_or_default();
    const DAILY: [&str; 10] = [
        "users",
        "new_users",
        "active_users",
        "requests",
        "completed",
        "denied",
        "expired",
        "failed",
        "uncertain",
        "db_bytes",
    ];
    let daily: Vec<Value> = sqlx::query("SELECT * FROM metrics_daily ORDER BY day DESC LIMIT 30")
        .fetch_all(&s.db)
        .await?
        .iter()
        .map(|r| {
            let mut m = serde_json::Map::new();
            m.insert("day".into(), r.get::<String, _>("day").into());
            for k in DAILY {
                m.insert(k.into(), r.get::<i64, _>(k).into());
            }
            Value::Object(m)
        })
        .collect();
    let n = |i: usize| c.get::<i64, _>(i);
    Ok(Json(json!({
        "at": now(),
        "users": {"total": n(0), "new_24h": n(1), "new_7d": n(2), "with_ios_device": n(3), "with_android_device": n(4)},
        // "online" = made a call in the last 5 minutes (Joseph, KEYALA-39); active = made a call in the window
        "online_5m": n(5),
        "active": {"24h": n(6), "7d": n(7)},
        "requests": {"24h": day, "7d": week},
        "apps": n(8), "grants_active": n(9), "keys": n(10),
        "coupons": {"batches_open": n(11), "claimed": n(12)},
        "storage": {"db_bytes": db_bytes, "wal_bytes": wal, "free_bytes": db_dir(&s.cfg).and_then(|d| free_bytes(&d)),
                    "min_free_mb": s.cfg.min_free_mb, "backups": bk.len(), "backup_bytes": bk.iter().map(|p| file_len(p)).sum::<u64>()},
        "service": {"version": env!("CARGO_PKG_VERSION"), "paused": paused(&s), "plaza": s.cfg.plaza_enabled},
        "daily": daily,
    })))
}

/// Writes the totals of one finished UTC day into metrics_daily, once (true when it wrote the row).
/// The sweeper calls it for yesterday on every tick; after the first write it is a primary-key lookup.
/// Status counts are as of writing, so a call still pending at midnight counts in `requests` only.
pub async fn snapshot_metrics(s: &AppState, day: chrono::NaiveDate) -> Result<bool, sqlx::Error> {
    let d = day.format("%Y-%m-%d").to_string();
    let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM metrics_daily WHERE day=?")
        .bind(&d)
        .fetch_optional(&s.db)
        .await?;
    if exists.is_some() {
        return Ok(false);
    }
    let end = day
        .succ_opt()
        .unwrap_or(day)
        .format("%Y-%m-%dT00:00:00.000Z")
        .to_string();
    let r = sqlx::query(
        "INSERT OR IGNORE INTO metrics_daily SELECT ?1, \
           (SELECT COUNT(*) FROM users WHERE created_at<?3), \
           (SELECT COUNT(*) FROM users WHERE created_at>=?2 AND created_at<?3), \
           COUNT(DISTINCT user_id), COUNT(*), \
           COALESCE(SUM(status='completed'),0), COALESCE(SUM(status='denied'),0), COALESCE(SUM(status='expired'),0), \
           COALESCE(SUM(status='failed'),0), COALESCE(SUM(status='uncertain'),0), \
           (SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()), ?4 \
         FROM requests WHERE created_at>=?2 AND created_at<?3",
    )
    .bind(&d)
    .bind(format!("{d}T00:00:00.000Z"))
    .bind(end)
    .bind(now())
    .execute(&s.db)
    .await?;
    Ok(r.rows_affected() == 1)
}

// ---------- sessions & stop-all ----------

#[derive(Deserialize)]
pub struct RevokeReq {
    keep_current: Option<bool>,
}

pub async fn revoke_sessions(
    State(s): State<AppState>,
    h: HeaderMap,
    J(b): J<RevokeReq>,
) -> R<Json<Value>> {
    let u = auth_session(&s, &h).await?;
    let me = hash_token(bearer(&h, "keyala_sess_").unwrap_or_default());
    let keep = b.keep_current.unwrap_or(true);
    // revoked sessions take their push devices with them (devices.session_hash ON DELETE CASCADE)
    let r = sqlx::query("DELETE FROM sessions WHERE user_id=? AND (?=0 OR token_hash<>?)")
        .bind(&u)
        .bind(keep as i64)
        .bind(&me)
        .execute(&s.db)
        .await?;
    Ok(Json(json!({"revoked": r.rows_affected()})))
}

/// Ends only the session whose token is sent. A token that is already gone answers 401 like any
/// dead session, so clients treat 401 on logout as "already signed out" and clear local state either way.
pub async fn logout(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    auth_level(&s, &h, READ).await?; // a web session may sign itself out
    let me = hash_token(bearer(&h, "keyala_sess_").unwrap_or_default());
    // the push devices registered by this session go with it (devices.session_hash ON DELETE CASCADE)
    sqlx::query("DELETE FROM sessions WHERE token_hash=?")
        .bind(&me)
        .execute(&s.db)
        .await?;
    Ok(Json(json!({"signed_out": true})))
}

/// Denies pending or approved-but-unsent requests and refunds their reservations. Run inside a
/// transaction that already holds the write lock (so nothing is claimed for sending meanwhile).
/// `source` goes to `decided_source`; `audit` is the deciding session's audit id, when a user's session decided.
pub(crate) async fn deny_unsent(
    tx: &mut sqlx::SqliteConnection,
    ids: Vec<String>,
    source: &str,
    audit: Option<&str>,
) -> Result<Vec<String>, sqlx::Error> {
    let mut denied = vec![];
    for id in ids {
        let won = sqlx::query("UPDATE requests SET status='denied', decided_at=?, decided_source=?, decided_audit_id=? WHERE id=? AND status IN ('pending','approved')").bind(now()).bind(source).bind(audit).bind(&id).execute(&mut *tx).await?.rows_affected() == 1;
        if won {
            let r: RequestRow = sqlx::query_as(&format!("{REQUEST_SELECT} WHERE r.id=?"))
                .bind(&id)
                .fetch_one(&mut *tx)
                .await?;
            refund(tx, &r).await?; // only requests that were never sent get here: no double refund
            denied.push(id);
        }
    }
    Ok(denied)
}

pub async fn stop_all(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    let (u, _, audit) = auth_audit(&s, &h, ACT).await?;
    let mut tx = s.db.begin().await?;
    // write first: takes the write lock, so nothing is claimed for sending while we deny
    let gids: Vec<String> = sqlx::query_scalar(
        "UPDATE grants SET revoked_at=?, revoked_source='stop_all', revoked_audit_id=? WHERE user_id=? AND revoked_at IS NULL RETURNING id",
    )
    .bind(now())
    .bind(&audit)
    .bind(&u)
    .fetch_all(&mut *tx)
    .await?;
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM requests WHERE user_id=? AND status IN ('pending','approved')",
    )
    .bind(&u)
    .fetch_all(&mut *tx)
    .await?;
    let denied = deny_unsent(&mut tx, ids, "stop_all", audit.as_deref()).await?;
    let in_flight: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE user_id=? AND status='sending'")
            .bind(&u)
            .fetch_one(&mut *tx)
            .await?;
    let enr = sqlx::query("UPDATE enrollments SET status='cancelled', ciphertext=NULL, nonce=NULL WHERE user_id=? AND status IN ('claimed','submitted')").bind(&u).execute(&mut *tx).await?.rows_affected();
    let flows = sqlx::query("UPDATE oauth_flows SET status='cancelled', verifier=NULL WHERE user_id=? AND status='pending'").bind(&u).execute(&mut *tx).await?.rows_affected();
    tx.commit().await?;
    for id in &denied {
        emit_request(&s, "request.updated", id).await;
    }
    for g in &gids {
        emit_grant(&s, g).await;
    }
    Ok(Json(
        json!({"grants_revoked": gids.len(), "requests_denied": denied.len(), "requests_in_flight": in_flight,
                   "enrollments_cancelled": enr, "flows_cancelled": flows}),
    ))
}

// ---------- account deletion ----------

/// Proof that the caller is the account owner right now (one of the four).
#[derive(Deserialize)]
pub struct FreshIdentity {
    id_token: Option<String>,
    password: Option<String>,
    email: Option<String>,
    /// any account with a passkey: an assertion for a `/v1/auth/passkey/options` challenge
    passkey: Option<crate::passkey::Assertion>,
}

/// Field names of [`FreshIdentity`], for endpoints that reject anything else.
pub const FRESH_FIELDS: [&str; 4] = ["id_token", "password", "email", "passkey"];

#[derive(Deserialize)]
pub struct DeleteReq {
    confirm: String,
    authorization_code: Option<String>,
    #[serde(flatten)]
    proof: FreshIdentity,
}

pub(crate) fn reauth_failed() -> ApiError {
    api(
        401,
        "reauth_failed",
        "could not confirm it is you; sign in again and retry",
    )
}

fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Apple: revoke the user's tokens (needed by App Store rules). Best effort; the code and every token stay out of logs.
async fn apple_revoke(s: &AppState, code: &str) -> bool {
    let Some((kid, pem)) = &s.cfg.apple_signin_key else {
        return false;
    };
    let c = &s.cfg;
    let Ok(key) = jsonwebtoken::EncodingKey::from_ec_pem(pem.as_bytes()) else {
        return false;
    };
    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::ES256);
    header.kid = Some(kid.clone());
    let iat = unix_now();
    let claims = json!({"iss": c.apple_team_id, "iat": iat, "exp": iat + 300, "aud": apple::ISSUER, "sub": c.apple_bundle_id});
    let Ok(secret) = jsonwebtoken::encode(&header, &claims, &key) else {
        return false;
    };
    let post = |path: &str, form: Vec<(&str, &str)>| {
        s.http
            .post(format!("{}{path}", c.apple_auth_url))
            .timeout(Duration::from_secs(10))
            .form(&form)
            .send()
    };
    let Ok(r) = post(
        "/auth/token",
        vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", &c.apple_bundle_id),
            ("client_secret", &secret),
        ],
    )
    .await
    else {
        return false;
    };
    if !r.status().is_success() {
        return false;
    }
    let Some(refresh) = r
        .text()
        .await
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["refresh_token"].as_str().map(String::from))
    else {
        return false;
    };
    let form = vec![
        ("token", refresh.as_str()),
        ("token_type_hint", "refresh_token"),
        ("client_id", &c.apple_bundle_id),
        ("client_secret", &secret),
    ];
    post("/auth/revoke", form)
        .await
        .is_ok_and(|r| r.status().is_success())
}

/// Appends `{word} {user_id} {time}` (opaque id, no email) to deleted-accounts.log and fsyncs it.
/// A restore replays it (docs/ops/replay-deletions.sh). No data directory (in-memory DB): nothing to restore, nothing to write.
fn tombstone(s: &AppState, word: &str, u: &str) -> std::io::Result<()> {
    use std::io::Write;
    let Some(d) = db_dir(&s.cfg) else {
        return Ok(());
    };
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(d.join("deleted-accounts.log"))?;
    f.write_all(format!("{word} {u} {}\n", now()).as_bytes())?;
    f.sync_all()
}

async fn sending_count(
    db: impl sqlx::Executor<'_, Database = sqlx::Sqlite>,
    u: &str,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE user_id=? AND status='sending'")
        .bind(u)
        .fetch_one(db)
        .await
}

/// Fresh identity for user `u`, same generic 401 for every failure. Returns whether the account is an
/// Apple one (deletion then revokes the Apple tokens).
pub(crate) async fn verify_fresh_identity(s: &AppState, u: &str, b: &FreshIdentity) -> R<bool> {
    let (email, apple_sub, google_sub): (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT email, apple_sub, google_sub FROM users WHERE id=?")
            .bind(u)
            .fetch_one(&s.db)
            .await?;
    let is_apple = apple_sub.is_some();
    if let Some(a) = &b.passkey {
        // the challenge is at most 5 minutes old and single use, so this is fresh too
        let who = crate::passkey::verify_assertion(s, a)
            .await
            .map_err(|_| reauth_failed())?;
        if who != u {
            return Err(reauth_failed());
        }
    } else if let Some(sub) = apple_sub.as_ref().or(google_sub.as_ref()) {
        let tok = b.id_token.as_deref().ok_or_else(reauth_failed)?;
        let c = if is_apple {
            apple::verify(s, tok).await
        } else {
            apple::verify_google(s, tok).await
        }
        .map_err(|_| reauth_failed())?;
        let iat = c.iat.ok_or_else(reauth_failed)?;
        if !ct_eq(c.sub.as_bytes(), sub.as_bytes())
            || iat < unix_now() - 300
            || iat > unix_now() + 60
        {
            return Err(reauth_failed());
        }
    } else if let Some((_, hash)) = s
        .cfg
        .password_login
        .as_ref()
        .filter(|(n, _)| email == format!("{n}@password.invalid"))
    {
        let pw = b.password.as_deref().ok_or_else(reauth_failed)?;
        if !ct_eq(Sha256::digest(pw.as_bytes()).as_slice(), hash) {
            return Err(reauth_failed());
        }
    } else if let Some((_, hash)) =
        crate::mockseed::enabled(&s.cfg).filter(|(n, _)| email == format!("{n}@mock.invalid"))
    {
        // the staging sample account re-confirms with its login password (it has no Apple or Google identity)
        let pw = b.password.as_deref().ok_or_else(reauth_failed)?;
        if !ct_eq(Sha256::digest(pw.as_bytes()).as_slice(), hash) {
            return Err(reauth_failed());
        }
    } else if !(s.cfg.dev_login
        && b.email
            .as_deref()
            .is_some_and(|e| e.trim().eq_ignore_ascii_case(&email)))
    {
        return Err(reauth_failed());
    }
    Ok(is_apple)
}

pub async fn delete_account(
    State(s): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    J(b): J<DeleteReq>,
) -> R<Json<Value>> {
    let u = auth_session(&s, &h).await?;
    if b.confirm != "DELETE" {
        return Err(api(
            400,
            "confirmation_required",
            "send {\"confirm\": \"DELETE\"} to delete the account",
        ));
    }
    rate_limit(&s, peer, &h, "delete", 5, 600, "account deletion attempts")?;
    let is_apple = verify_fresh_identity(&s, &u, &b.proof).await?;
    let in_flight = || {
        api(
            409,
            "request_in_flight",
            "a call is being sent to a provider; try again in about a minute",
        )
    };
    if sending_count(&s.db, &u).await? > 0 {
        return Err(in_flight());
    }
    let mut tx = s.db.begin().await?;
    sqlx::query("DELETE FROM sessions WHERE user_id=?")
        .bind(&u)
        .execute(&mut *tx)
        .await?; // write first (lock)
    if sending_count(&mut *tx, &u).await? > 0 {
        return Err(in_flight()); // tx drops: sessions stay
    }
    // coupons first: waiting calls are denied, unknown-outcome holds are charged, unused balances return, an
    // issuer's batches are revoked. Their rows stay as aggregates in the batch/ledger tables (no identity).
    let other_denied = crate::coupons::detach_user(&mut tx, &u).await?;
    // FK-safe order. Every table with a user_id column is listed (a test fails if a new one appears).
    for q in [
        "DELETE FROM connect_codes WHERE grant_id IN (SELECT id FROM grants WHERE user_id=?1)",
        "DELETE FROM request_audio WHERE user_id=?1",
        "DELETE FROM counters WHERE user_id=?1",
        "DELETE FROM requests WHERE user_id=?1",
        "DELETE FROM grants WHERE user_id=?1",
        "DELETE FROM coupons WHERE user_id=?1",
        "DELETE FROM usage_snapshots WHERE user_id=?1",
        "DELETE FROM usage_connections WHERE user_id=?1",
        "DELETE FROM statement_files WHERE user_id=?1",
        "DELETE FROM statements WHERE user_id=?1",
        "DELETE FROM statement_counters WHERE user_id=?1",
        "DELETE FROM keys WHERE user_id=?1",
        "DELETE FROM api_keys WHERE user_id=?1",
        "DELETE FROM devices WHERE user_id=?1",
        "DELETE FROM enrollments WHERE user_id=?1",
        "DELETE FROM oauth_flows WHERE user_id=?1",
        "DELETE FROM web_logins WHERE user_id=?1",
        "DELETE FROM passkeys WHERE user_id=?1",
        "DELETE FROM passkey_challenges WHERE user_id=?1",
        "DELETE FROM ext_challenges WHERE user_id=?1",
        // apps outlive their owner: they keep working with their secret
        "UPDATE apps SET owner_user_id=NULL, plaza_status=NULL WHERE owner_user_id=?1",
        "DELETE FROM users WHERE id=?1",
    ] {
        sqlx::query(q).bind(&u).execute(&mut *tx).await?;
    }
    // Tombstone BEFORE commit, flushed to disk: if it cannot be written the transaction rolls back and
    // nothing is deleted (503), so a restore can never resurrect an account we told the user was gone.
    // If the commit itself then fails, an `undeleted` line cancels the tombstone.
    tombstone(&s, "deleted", &u).map_err(|e| {
        tracing::error!("deletion tombstone failed, account kept: {:?}", e.kind());
        api(
            503,
            "deletion_unavailable",
            "could not record the deletion safely; nothing was deleted, try again later",
        )
    })?;
    if let Err(e) = tx.commit().await {
        let _ = tombstone(&s, "undeleted", &u);
        return Err(e.into());
    }
    for id in &other_denied {
        emit_request(&s, "request.updated", id).await;
    }
    // after the commit, so a refused deletion (409, tombstone failure) never revokes Apple access
    let apple_revoked = match (is_apple, b.authorization_code.as_deref()) {
        (false, _) => Value::Null,
        (true, Some(code)) => apple_revoke(&s, code).await.into(),
        (true, None) => false.into(),
    };
    tracing::info!("account deleted");
    Ok(Json(
        json!({"deleted": true, "apple_revoked": apple_revoked}),
    ))
}

// ---------- in-process backups ----------

fn backups(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("masterkey-") && n.ends_with(".db"))
        })
        .collect();
    v.sort(); // names embed a UTC timestamp
    v
}

async fn backup_once(s: &AppState, dir: &std::path::Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("io {:?}", e.kind()))?;
    // a copy needs the database's size on top of the headroom; skip rather than fill the disk
    if s.cfg.min_free_mb > 0 {
        let size: i64 = sqlx::query_scalar(
            "SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()",
        )
        .fetch_one(&s.db)
        .await
        .map_err(|e| crate::db_reason(&e))?;
        let need = (size.max(0) as u64).saturating_add(s.cfg.min_free_mb.saturating_mul(1 << 20));
        if free_bytes(dir).is_some_and(|f| f < need) {
            return Err(
                "storage_low: not enough free space for a copy plus KEYALA_MIN_FREE_MB".into(),
            );
        }
    }
    let path = dir.join(format!(
        "masterkey-{}.db",
        chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ")
    ));
    sqlx::query("VACUUM INTO ?")
        .bind(path.to_string_lossy().to_string())
        .execute(&s.db)
        .await
        .map_err(|e| crate::db_reason(&e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    let all = backups(dir);
    for old in all.iter().take(all.len().saturating_sub(s.cfg.backup_keep)) {
        let _ = std::fs::remove_file(old);
    }
    Ok(path)
}

/// Once per interval, counted from the newest existing backup so frequent restarts or deploys neither
/// pile up backups nor push out older ones. The file holds user data and encrypted keys, never the master key.
pub async fn backup_loop(s: AppState) {
    let Some(dir) = s.cfg.backup_dir.clone() else {
        return;
    };
    loop {
        let age = backups(&dir)
            .last()
            .and_then(|p| std::fs::metadata(p).ok()?.modified().ok()?.elapsed().ok());
        if let Some(wait) = age.and_then(|a| s.cfg.backup_interval.checked_sub(a)) {
            tokio::time::sleep(wait).await;
        }
        match backup_once(&s, &dir).await {
            Ok(p) => tracing::info!("backup written: {}", p.display()),
            Err(e) => tracing::error!("backup failed: {e}"),
        }
        tokio::time::sleep(s.cfg.backup_interval).await;
    }
}
