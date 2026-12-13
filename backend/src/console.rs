//! Web console backend: phone sign-in for the web, web password, account-owned developer apps, and the
//! console page itself. Web sessions are limited by `auth_level` (see lib.rs): handlers that call
//! `auth_level(.., READ)` are the allowlist; everything else answers 403 `web_session_not_allowed`.
use crate::routes::{country, not_found, rate_limit, NewApp};
use crate::*;
use argon2::{
    password_hash::{rand_core::OsRng as PwRng, PasswordHash, SaltString},
    Argon2, PasswordHasher, PasswordVerifier,
};
use axum::{
    extract::{ConnectInfo, Path, Query, State},
    http::header,
    response::Html,
};
use std::{net::SocketAddr, sync::OnceLock};

const LOGIN_TTL_SECS: i64 = 300;

// ---------- passwords ----------

fn hash_password(pw: &str) -> Option<String> {
    Argon2::default()
        .hash_password(pw.as_bytes(), &SaltString::generate(&mut PwRng))
        .ok()
        .map(|h| h.to_string())
}

/// Always runs one argon2 verify (against a throwaway hash when there is no account), so the time
/// taken does not say whether the account exists.
pub async fn verify_password(pw: String, stored: Option<String>) -> bool {
    static DUMMY: OnceLock<String> = OnceLock::new();
    tokio::task::spawn_blocking(move || {
        let known = stored.is_some();
        let hash = stored.unwrap_or_else(|| {
            DUMMY
                .get_or_init(|| hash_password("dummy").unwrap_or_default())
                .clone()
        });
        let ok = PasswordHash::new(&hash)
            .map(|p| Argon2::default().verify_password(pw.as_bytes(), &p).is_ok())
            .unwrap_or(false);
        ok && known
    })
    .await
    .unwrap_or(false)
}

#[derive(Deserialize)]
pub struct PasswordIn {
    password: String,
}

/// Length check and argon2id hash of a new web password.
async fn new_password_hash(pw: String) -> R<String> {
    if !(8..=200).contains(&pw.chars().count()) {
        return Err(bad("password must be 8 to 200 characters"));
    }
    tokio::task::spawn_blocking(move || hash_password(&pw))
        .await
        .ok()
        .flatten()
        .ok_or_else(|| api(500, "internal", "internal error"))
}

pub async fn set_password(
    State(s): State<AppState>,
    h: HeaderMap,
    J(b): J<PasswordIn>,
) -> R<Json<Value>> {
    let u = auth_session(&s, &h).await?;
    let hash = new_password_hash(b.password).await?;
    let mut tx = s.db.begin().await?;
    sqlx::query(
        "UPDATE users SET password_hash=?, reset_hash=NULL, reset_expires_at=NULL WHERE id=?",
    )
    .bind(hash)
    .bind(&u)
    .execute(&mut *tx)
    .await?;
    end_web_sessions(&mut tx, &u).await?;
    tx.commit().await?;
    notify_changed(&s, &u, false);
    Ok(Json(json!({"has_password": true})))
}

pub async fn delete_password(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    let u = auth_session(&s, &h).await?;
    let mut tx = s.db.begin().await?;
    sqlx::query(
        "UPDATE users SET password_hash=NULL, reset_hash=NULL, reset_expires_at=NULL WHERE id=?",
    )
    .bind(&u)
    .execute(&mut *tx)
    .await?;
    end_web_sessions(&mut tx, &u).await?;
    tx.commit().await?;
    notify_changed(&s, &u, true);
    Ok(Json(json!({"has_password": false})))
}

/// A password change (set, reset or remove) signs out every web session of the account; app sessions stay.
async fn end_web_sessions(tx: &mut sqlx::SqliteConnection, uid: &str) -> R<()> {
    sqlx::query("DELETE FROM sessions WHERE user_id=? AND scope='web'")
        .bind(uid)
        .execute(tx)
        .await?;
    Ok(())
}

// ---------- emailed password reset ----------

const RESET_FROM: &str = "Keyala <support@services.keyala.io>";
const RESET_TTL_SECS: i64 = 1800;

#[derive(Deserialize)]
pub struct ForgotIn {
    email: String,
}

/// Always the same 200, whether or not the account exists, has a password or has a mail address, and the mail
/// goes out after the answer, so neither the body nor the timing says anything about the account.
pub async fn password_forgot(
    State(s): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    J(b): J<ForgotIn>,
) -> R<Json<Value>> {
    rate_limit(&s, peer, &headers, "pwforgot", 5, 3600, "reset requests")?;
    let name = b.email.trim().to_lowercase();
    let uid: Option<String> = sqlx::query_scalar(
        "SELECT id FROM users WHERE lower(email)=? AND password_hash IS NOT NULL",
    )
    .bind(&name)
    .fetch_optional(&s.db)
    .await?;
    // per account as well, quietly, so nobody can flood one inbox from many addresses
    if let Some(uid) =
        uid.filter(|u| !crate::routes::limited(&s, &format!("pwforgot:{u}"), 3, 3600))
    {
        let s = s.clone();
        tokio::spawn(async move { send_reset(&s, &uid).await });
    }
    Ok(Json(json!({"sent": true})))
}

/// Mails a fresh link (replacing any older one) to the account's verified address, the same address rules as
/// coupon mail (`coupons::recipient`): the requester never chooses where it goes. No address: nothing is sent.
fn mail_on(s: &AppState) -> bool {
    let on = s.cfg.email_mock || s.cfg.resend_api_key.is_some();
    if !on {
        tracing::info!("password email is off (set KEYALA_RESEND_API_KEY)");
    }
    on
}

async fn send_reset(s: &AppState, uid: &str) {
    if !mail_on(s) {
        return;
    }
    let Some(to) = crate::coupons::recipient(s, Some(uid)).await else {
        return;
    };
    let token = new_token("pwr_");
    let stored = sqlx::query("UPDATE users SET reset_hash=?, reset_expires_at=? WHERE id=? AND password_hash IS NOT NULL")
        .bind(hash_token(&token))
        .bind(after(RESET_TTL_SECS))
        .bind(uid)
        .execute(&s.db)
        .await;
    if !matches!(stored, Ok(r) if r.rows_affected() == 1) {
        return;
    }
    let text = format!(
        "Someone asked to reset the web password of your Keyala account.\n\n\
         Set a new password here (the link works once, for 30 minutes):\n{}/console#reset={token}\n\n\
         A new password signs out every web session. Your phone app stays signed in.\n\
         If this was not you, ignore this email: your password stays as it is.\n"
        , s.cfg.public_url
    );
    deliver(
        s,
        &to,
        "Reset your Keyala web password",
        text,
        "password reset",
    )
    .await;
}

/// After every set, reset or removal of the web password, a notice to the account's verified address (same
/// rules as the reset link), so an unexpected change is noticed. Sent after the answer; no address: nothing.
fn notify_changed(s: &AppState, uid: &str, removed: bool) {
    let (s, uid) = (s.clone(), uid.to_string());
    tokio::spawn(async move {
        if !mail_on(&s) {
            return;
        }
        let Some(to) = crate::coupons::recipient(&s, Some(&uid)).await else {
            return;
        };
        let what = if removed { "removed" } else { "changed" };
        let text = format!(
            "The web password of your Keyala account was {what} just now.\n\n\
             Every web session was signed out. Your phone app stays signed in.\n\n\
             If this was you, there is nothing to do. If it was not, open the Keyala app now and set a new web \
             password in Settings, or remove it.\n"
        );
        deliver(
            &s,
            &to,
            &format!("Your Keyala web password was {what}"),
            text,
            "password notice",
        )
        .await;
    });
}

async fn deliver(s: &AppState, to: &str, subject: &str, text: String, what: &str) {
    let body = json!({"from": RESET_FROM, "reply_to": "support@keyala.io", "to": [to], "subject": subject, "text": text});
    let key = new_id("pwm");
    let status = if s.cfg.email_mock {
        let mut m = s.mail_mock.lock().unwrap_or_else(|e| e.into_inner());
        m.sent.push(crate::coupons::SentMail {
            idempotency_key: key,
            body,
        });
        Ok(200)
    } else {
        crate::coupons::send_resend(s, &key, &body).await
    };
    match status {
        Ok(200..=299) => tracing::info!("{what} email sent"),
        Ok(c) => tracing::warn!("{what} email refused ({c})"),
        Err(e) => tracing::warn!("{what} email failed: {e}"),
    }
}

#[derive(Deserialize)]
pub struct ResetIn {
    token: String,
    password: String,
}

/// Uses the link once: sets the password, clears the link, ends web sessions. Wrong, used or expired: 400.
pub async fn password_reset(
    State(s): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    J(b): J<ResetIn>,
) -> R<Json<Value>> {
    rate_limit(&s, peer, &headers, "pwreset", 10, 600, "reset attempts")?;
    let hash = new_password_hash(b.password).await?;
    let mut tx = s.db.begin().await?;
    let uid: Option<String> = sqlx::query_scalar(
        "UPDATE users SET password_hash=?, reset_hash=NULL, reset_expires_at=NULL \
         WHERE reset_hash=? AND reset_expires_at>? AND password_hash IS NOT NULL RETURNING id",
    )
    .bind(hash)
    .bind(hash_token(&b.token))
    .bind(now())
    .fetch_optional(&mut *tx)
    .await?;
    let Some(uid) = uid else {
        return Err(api(
            400,
            "invalid_reset_link",
            "this reset link is wrong, used or expired",
        ));
    };
    end_web_sessions(&mut tx, &uid).await?;
    tx.commit().await?;
    notify_changed(&s, &uid, false);
    tracing::info!("web password reset by email link");
    Ok(Json(json!({"has_password": true})))
}

pub async fn me(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    let (email, provider) = account(&s, &u).await?;
    let (pw, pk): (bool, bool) = sqlx::query_as(
        "SELECT password_hash IS NOT NULL, EXISTS(SELECT 1 FROM passkeys WHERE user_id=?1) FROM users WHERE id=?1",
    )
    .bind(&u)
    .fetch_one(&s.db)
    .await?;
    let sid = crate::plaza::stable_id(&s, &u).await?;
    let rid = sid.clone().filter(|_| s.cfg.plaza_enabled);
    let rev = crate::plaza::is_reviewer(&s, &u).await?;
    let op = crate::ops::is_operator(&s, &u).await?;
    Ok(Json(
        json!({"id": u, "auth_provider": provider, "email": email, "has_password": pw, "has_passkey": pk, "plaza_enabled": s.cfg.plaza_enabled, "plaza_reviewer": rev, "plaza_review_id": rid, "operator": op, "stable_id": sid}),
    ))
}

/// (email, auth_provider) of an account: how it was created, for picking the reauth UI.
pub(crate) async fn account(s: &AppState, uid: &str) -> R<(String, &'static str)> {
    let (email, apple, google): (String, bool, bool) = sqlx::query_as(
        "SELECT email, apple_sub IS NOT NULL, google_sub IS NOT NULL FROM users WHERE id=?",
    )
    .bind(uid)
    .fetch_one(&s.db)
    .await?;
    let p = if apple {
        "apple"
    } else if google {
        "google"
    } else if email.ends_with("@password.invalid") {
        "password"
    } else if email.ends_with("@mock.invalid") {
        "mock" // the staging sample account (never created by any other sign-in: `.invalid` is refused there)
    } else {
        "dev"
    };
    Ok((email, p))
}

// ---------- phone sign-in for the web ----------

fn login_id_ok(id: &str) -> bool {
    id.len() == 25
        && id.starts_with("wl_")
        && id[3..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(sqlx::FromRow)]
struct Login {
    secret_hash: String,
    status: String,
    user_id: Option<String>,
    user_agent: Option<String>,
    country: Option<String>,
    created_at: String,
    expires_at: String,
}
impl Login {
    /// pending/approved rows past their time read as `expired` even before the janitor deletes them
    fn status(&self) -> &str {
        if matches!(self.status.as_str(), "pending" | "approved")
            && self.expires_at.as_str() <= now().as_str()
        {
            "expired"
        } else {
            &self.status
        }
    }
}
async fn login_row(s: &AppState, id: &str) -> R<Login> {
    if !login_id_ok(id) {
        return Err(not_found("web login"));
    }
    sqlx::query_as("SELECT secret_hash,status,user_id,user_agent,country,created_at,expires_at FROM web_logins WHERE id=?")
        .bind(id)
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(|| not_found("web login"))
}

pub async fn web_login_start(
    State(s): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
) -> R<Json<Value>> {
    rate_limit(&s, peer, &h, "weblogin", 20, 600, "sign-in codes")?;
    let (id, secret, exp) = (
        format!("wl_{}", rand_b64(16)),
        new_token("keyala_wl_"),
        after(LOGIN_TTL_SECS),
    );
    let ua: Option<String> = h
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.chars().take(200).collect());
    sqlx::query("INSERT INTO web_logins (id,secret_hash,user_agent,country,created_at,expires_at) VALUES (?,?,?,?,?,?)")
        .bind(&id).bind(hash_token(&secret)).bind(ua).bind(country(&s, &h)).bind(now()).bind(&exp)
        .execute(&s.db).await?;
    let url = format!("{}/login/{id}", s.cfg.public_url);
    Ok(Json(
        json!({"login_id": id, "login_secret": secret, "qr_url": format!("{url}/qr.svg"), "url": url, "expires_at": exp}),
    ))
}

/// The browser polls with its login secret. When the phone approved, the first poll returns the web
/// session token (never again: the row becomes `used`).
pub async fn web_login_poll(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    let denied = || api(401, "unauthorized", "missing or invalid login secret");
    let t = bearer(&h, "keyala_wl_").ok_or_else(denied)?;
    let r = login_row(&s, &id).await.map_err(|_| denied())?;
    if !ct_eq(hash_token(t).as_bytes(), r.secret_hash.as_bytes()) {
        return Err(denied());
    }
    if r.status() == "approved" {
        let won = sqlx::query(
            "UPDATE web_logins SET status='used' WHERE id=? AND status='approved' AND expires_at>?",
        )
        .bind(&id)
        .bind(now())
        .execute(&s.db)
        .await?
        .rows_affected()
            == 1;
        if won {
            let uid = r
                .user_id
                .ok_or_else(|| api(500, "internal", "internal error"))?;
            let (email, provider) = account(&s, &uid).await?;
            let Json(mut v) = crate::routes::session_for(&s, &uid, &email, provider, true).await?;
            v["status"] = "approved".into();
            return Ok(Json(v));
        }
        return Ok(Json(json!({"status": "used"})));
    }
    Ok(Json(json!({"status": r.status()})))
}

pub async fn web_login_preview(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    auth_session(&s, &h).await?;
    let r = login_row(&s, &id).await?;
    Ok(Json(
        json!({"id": id, "status": r.status(), "created_at": r.created_at, "expires_at": r.expires_at, "user_agent": r.user_agent, "country": r.country}),
    ))
}

async fn decide(s: &AppState, h: &HeaderMap, id: &str, to: &str) -> R<Json<Value>> {
    let u = auth_session(s, h).await?;
    login_row(s, id).await?;
    let won = sqlx::query("UPDATE web_logins SET status=?, user_id=? WHERE id=? AND status='pending' AND expires_at>?")
        .bind(to).bind(&u).bind(id).bind(now())
        .execute(&s.db).await?.rows_affected() == 1;
    if !won {
        return Err(api(
            409,
            "not_pending",
            "this sign-in was already decided or has expired",
        ));
    }
    Ok(Json(json!({"id": id, "status": to})))
}
pub async fn web_login_approve(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    decide(&s, &h, &id, "approved").await
}
pub async fn web_login_deny(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    decide(&s, &h, &id, "denied").await
}

/// What a phone without the app sees after scanning the web sign-in QR.
pub async fn login_page(Path(id): Path<String>) -> R<Html<String>> {
    if !login_id_ok(&id) {
        return Err(not_found("web login"));
    }
    Ok(Html(format!(
        "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'><title>Keyala</title>\
         <body style='font-family:system-ui;text-align:center;margin:4rem 1rem'><h1>Sign in to the Keyala console</h1>\
         <p><a href='keyala://login/{id}' style='font-size:1.3rem'>Open in the Keyala app</a></p>\
         <p style='color:#666'>Approve the sign-in in the app. The code is valid for 5 minutes.</p>{}",
        crate::enroll::TRUST_LINK
    )))
}

pub async fn login_qr(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if !login_id_ok(&id) {
        return not_found("web login").into_response();
    }
    crate::enroll::svg(&format!("{}/login/{id}", s.cfg.public_url))
}

/// Expired web sessions and finished sign-in rows do not pile up.
pub async fn janitor(s: AppState) {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let _ = sqlx::query("DELETE FROM sessions WHERE expires_at IS NOT NULL AND expires_at<=?")
            .bind(now())
            .execute(&s.db)
            .await;
        let _ = sqlx::query("DELETE FROM web_logins WHERE expires_at<=?")
            .bind(after(-3600))
            .execute(&s.db)
            .await;
    }
}

// ---------- developer apps owned by accounts ----------

async fn owned_app(s: &AppState, user: &str, id: &str) -> R<()> {
    sqlx::query_scalar::<_, i64>(
        "SELECT 1 FROM apps WHERE id=? AND owner_user_id=? AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(user)
    .fetch_optional(&s.db)
    .await?
    .map(|_| ())
    .ok_or_else(|| not_found("app"))
}

type AppRowT = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    i64,
    i64,
    Option<String>,
);
fn app_summary(r: AppRowT) -> Value {
    let origins: Option<Value> = r.3.and_then(|o| serde_json::from_str(&o).ok());
    json!({"id": r.0, "name": r.1, "homepage": r.2, "allowed_origins": origins, "created_at": r.4, "requests_7d": r.5, "cost_usd_7d": usd(r.6), "plaza": r.7})
}
const APP_SUMMARY: &str = "SELECT a.id, a.name, a.homepage, a.allowed_origins, a.created_at, \
    (SELECT COUNT(*) FROM requests r WHERE r.app_id=a.id AND r.created_at>=?1), \
    (SELECT COALESCE(SUM(r.actual_micro),0) FROM requests r WHERE r.app_id=a.id AND r.created_at>=?1 AND r.status='completed'), \
    a.plaza_status \
    FROM apps a WHERE a.owner_user_id=?2 AND a.deleted_at IS NULL";
fn since_7d() -> String {
    format!(
        "{}T00:00:00",
        chrono::Utc::now().date_naive() - chrono::Duration::days(6)
    )
}

pub async fn apps_list(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    let rows: Vec<AppRowT> = sqlx::query_as(&format!("{APP_SUMMARY} ORDER BY a.created_at DESC"))
        .bind(since_7d())
        .bind(&u)
        .fetch_all(&s.db)
        .await?;
    Ok(Json(rows.into_iter().map(app_summary).collect()))
}

pub async fn apps_create(
    State(s): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    J(b): J<NewApp>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    rate_limit(&s, peer, &h, "meapps", 20, 3600, "apps created")?;
    crate::routes::register_app(&s, b, Some(&u)).await
}

#[derive(Deserialize)]
pub struct Claim {
    app_secret: String,
}

/// Attach an existing unowned app to this account by proving its secret.
pub async fn apps_claim(
    State(s): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    J(b): J<Claim>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    rate_limit(&s, peer, &h, "claim", 10, 600, "claim attempts")?;
    let id = crate::auth_app_token(&s, b.app_secret.trim())
        .await
        .map_err(|e| {
            if e.0 == StatusCode::UNAUTHORIZED {
                api(401, "invalid_app_secret", "that app secret is not valid")
            } else {
                e
            }
        })?;
    let won = sqlx::query(
        "UPDATE apps SET owner_user_id=? WHERE id=? AND deleted_at IS NULL AND (owner_user_id IS NULL OR owner_user_id=?)",
    )
    .bind(&u)
    .bind(&id)
    .bind(&u)
    .execute(&s.db)
    .await?
    .rows_affected()
        == 1;
    if !won {
        return Err(api(
            409,
            "already_owned",
            "this app already belongs to another account",
        ));
    }
    let r: AppRowT = sqlx::query_as(&format!("{APP_SUMMARY} AND a.id=?3"))
        .bind(since_7d())
        .bind(&u)
        .bind(&id)
        .fetch_one(&s.db)
        .await?;
    Ok(Json(app_summary(r)))
}

pub async fn apps_report(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    owned_app(&s, &u, &id).await?;
    crate::routes::report_json(&s, &id, &q).await
}

/// Edit name, homepage and allowed origins (null origins = server app only). New connections use the
/// new values; existing grants keep working.
// ponytail: the sealed secret still carries the old record, which only matters if the row vanishes
// (database reset); re-creation would bring back the old values. Re-seal on edit if that ever matters.
pub async fn apps_update(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    J(b): J<NewApp>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    owned_app(&s, &u, &id).await?;
    crate::routes::check_app(&b)?;
    let origins = b
        .allowed_origins
        .as_ref()
        .map(|o| serde_json::to_string(o).unwrap_or_default());
    // A changed name or homepage drops any Plaza submission/approval in this same statement (SQLite
    // reads the old values on the right of SET), so a reviewer never approves text that has moved on.
    sqlx::query("UPDATE apps SET plaza_status=CASE WHEN name IS NOT ?1 OR homepage IS NOT ?2 THEN NULL ELSE plaza_status END, name=?1, homepage=?2, allowed_origins=?3 WHERE id=?4 AND owner_user_id=?5 AND deleted_at IS NULL")
        .bind(b.name.trim())
        .bind(&b.homepage)
        .bind(&origins)
        .bind(&id)
        .bind(&u)
        .execute(&s.db)
        .await?;
    let r: AppRowT = sqlx::query_as(&format!("{APP_SUMMARY} AND a.id=?3"))
        .bind(since_7d())
        .bind(&u)
        .bind(&id)
        .fetch_one(&s.db)
        .await?;
    Ok(Json(app_summary(r)))
}

/// Delete an app: its secret stops working, every user's grant for it is revoked, waiting calls are
/// denied (never sent, reservations refunded) and pending connect codes are refused. Users keep
/// their history. Calls already being sent finish.
pub async fn apps_delete(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    let mut tx = s.db.begin().await?;
    // write first: takes the write lock, so nothing is claimed for sending while we deny
    let n = sqlx::query(
        "UPDATE apps SET deleted_at=? WHERE id=? AND owner_user_id=? AND deleted_at IS NULL",
    )
    .bind(now())
    .bind(&id)
    .bind(&u)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n != 1 {
        return Err(not_found("app"));
    }
    let gids: Vec<String> = sqlx::query_scalar(
        "UPDATE grants SET revoked_at=?, revoked_source='app_deleted' WHERE app_id=? AND revoked_at IS NULL RETURNING id",
    )
    .bind(now())
    .bind(&id)
    .fetch_all(&mut *tx)
    .await?;
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM requests WHERE app_id=? AND status IN ('pending','approved')",
    )
    .bind(&id)
    .fetch_all(&mut *tx)
    .await?;
    let denied = crate::ops::deny_unsent(&mut tx, ids, "app_deleted", None).await?;
    sqlx::query("UPDATE connect_codes SET status='denied' WHERE app_id=? AND status='pending'")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    // its coupon batches end with it: keys wiped, unused balances returned, held calls stay settled by their results
    let mut denied = denied;
    denied.extend(crate::coupons::revoke_app_batches(&mut tx, &id).await?);
    tx.commit().await?;
    for r in &denied {
        emit_request(&s, "request.updated", r).await;
    }
    for g in &gids {
        emit_grant(&s, g).await;
    }
    Ok(Json(
        json!({"deleted": true, "grants_revoked": gids.len(), "requests_denied": denied.len()}),
    ))
}

pub async fn apps_rotate(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    owned_app(&s, &u, &id).await?;
    crate::routes::rotate_app_secret(&s, &id).await
}

// ---------- the page ----------

const PAGE: &str = include_str!("console.html");
const SCRIPT: &str = include_str!("console.js");

pub async fn page() -> axum::response::Response {
    use axum::response::IntoResponse;
    // script comes from this origin only; styles are inline; nothing leaves the origin
    let csp = "default-src 'self'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
    (
        [
            (header::CONTENT_SECURITY_POLICY, csp),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_FRAME_OPTIONS, "DENY"),
        ],
        Html(PAGE),
    )
        .into_response()
}

pub async fn script(State(s): State<AppState>) -> axum::response::Response {
    use axum::response::IntoResponse;
    let models: Vec<Value> = pricing::MODELS
        .iter()
        .filter(|m| m.verified || s.cfg.vendor_mock || s.cfg.prices_verified)
        .map(|m| json!({"vendor": m.vendor, "name": m.name}))
        .collect();
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        SCRIPT.replace("/*COUPON_MODELS*/[]", &json!(models).to_string()),
    )
        .into_response()
}
