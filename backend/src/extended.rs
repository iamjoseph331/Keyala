//! Extended Access (KEYALA-67): an account may opt in to longer approval waits and, per agent pairing, a longer
//! connection. The server is the only authority: fixed value lists, server time, a revision checked in the same
//! statement as every change, and a one-time challenge plus fresh owner proof for anything that lengthens a deadline.
//! Off unless KEYALA_EXTENDED_ACCESS=1 on a staging or local host (`Config::extended_access`); off = routes are 404,
//! every new request waits 600 s and long agent connections are refused.
use crate::ops::{verify_fresh_identity, FreshIdentity};
use crate::routes::limit_key;
use crate::*;
use axum::extract::State;

pub const CAPABILITY: &str = "extended_access_v1";
pub const WAITS: [i64; 4] = [600, 1800, 3600, 86_400];
pub const CONNECTIONS: [i64; 4] = [86_400, 604_800, 1_209_600, 2_592_000];
pub const DEFAULT_WAIT: i64 = 600;
pub const DEFAULT_CONNECTION: i64 = 86_400;
const CHALLENGE_SECS: i64 = 300;

fn stale() -> ApiError {
    api(
        409,
        "extended_access_stale",
        "Extended Access changed since this screen was loaded; check the latest state and try again",
    )
}
fn challenge_invalid() -> ApiError {
    api(
        401,
        "challenge_invalid",
        "this confirmation is unknown, used, expired or for another change; start again",
    )
}
pub fn unavailable() -> ApiError {
    api(
        400,
        "extended_access_unavailable",
        "longer deadlines are not available on this server",
    )
}

fn session_hash(h: &HeaderMap) -> String {
    hash_token(bearer(h, "keyala_sess_").unwrap_or_default())
}

fn revision(r: &str) -> R<i64> {
    r.parse::<i64>()
        .ok()
        .filter(|r| *r >= 0)
        .ok_or_else(|| bad("revision must be the string GET /v1/me/extended-access returned"))
}

/// (enabled, wait_secs, revision) of the account.
async fn current(c: &mut SqliteConnection, u: &str) -> Result<(bool, i64, i64), sqlx::Error> {
    let (e, w, r): (i64, i64, i64) =
        sqlx::query_as("SELECT ext_enabled, ext_wait_secs, ext_revision FROM users WHERE id=?")
            .bind(u)
            .fetch_one(c)
            .await?;
    Ok((e != 0, w, r))
}

/// Approval window for a NEW request: the account's saved wait while the feature is on for the server and the
/// account; 600 s otherwise and always for coupon calls. Runs inside the proxy's write transaction.
pub async fn wait_for(s: &AppState, c: &mut SqliteConnection, u: &str, sponsored: bool) -> R<i64> {
    if !s.cfg.extended_access || sponsored {
        return Ok(DEFAULT_WAIT);
    }
    let (on, w, _) = current(c, u).await?;
    Ok(if on && WAITS.contains(&w) {
        w
    } else {
        DEFAULT_WAIT
    })
}

/// (created_at, expires_at) of a new request from one server instant: creation + `wait`, never after the agent
/// connection or the coupon ends.
pub async fn deadline(
    c: &mut SqliteConnection,
    wait: i64,
    agent_end: Option<&str>,
    coupon: Option<&str>,
) -> R<(String, String)> {
    let t = chrono::Utc::now();
    let fmt =
        |t: chrono::DateTime<chrono::Utc>| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let created = fmt(t);
    let mut end = fmt(t + chrono::Duration::seconds(wait));
    if let Some(a) = agent_end.filter(|a| *a < end.as_str()) {
        end = a.to_string();
    }
    if let Some(cid) = coupon {
        let ce: Option<String> = sqlx::query_scalar("SELECT expires_at FROM coupons WHERE id=?")
            .bind(cid)
            .fetch_optional(&mut *c)
            .await?;
        if let Some(ce) = ce.filter(|ce| *ce < end) {
            end = ce;
        }
    }
    Ok((created, end))
}

/// Uses a challenge once (deleted on the first attempt that names it) and then checks the owner proof.
#[allow(clippy::too_many_arguments)]
pub async fn prove(
    s: &AppState,
    u: &str,
    h: &HeaderMap,
    challenge_id: Option<&str>,
    op: &str,
    value: Option<i64>,
    target: Option<&str>,
    rev: i64,
    proof: &FreshIdentity,
) -> R<()> {
    let id = challenge_id.ok_or_else(|| {
        api(
            401,
            "proof_required",
            "this change needs a challenge_id and a fresh proof that it is you",
        )
    })?;
    #[allow(clippy::type_complexity)]
    let row: Option<(String, String, Option<i64>, Option<String>, i64, String)> = sqlx::query_as(
        "DELETE FROM ext_challenges WHERE id=? AND user_id=? RETURNING session_hash, op, value, target, revision, expires_at",
    )
    .bind(id)
    .bind(u)
    .fetch_optional(&s.db)
    .await?;
    let (sess, cop, cval, ctarget, crev, exp) = row.ok_or_else(challenge_invalid)?;
    if !ct_eq(sess.as_bytes(), session_hash(h).as_bytes())
        || cop != op
        || cval != value
        || ctarget.as_deref() != target
        || crev != rev
        || exp.as_str() <= now().as_str()
    {
        return Err(challenge_invalid());
    }
    verify_fresh_identity(s, u, proof).await?;
    Ok(())
}

/// Long agent connections and extended pending requests: what turning the feature off revokes and cancels.
const AFFECTED_GRANTS: &str = "SELECT id, client_label, expires_at FROM grants WHERE user_id=? AND kind='agent' AND revoked_at IS NULL AND COALESCE(connection_secs,0)>86400";
const AFFECTED_REQUESTS: &str = "SELECT r.id, a.name, g.client_label, r.created_at, r.expires_at FROM requests r JOIN apps a ON a.id=r.app_id JOIN grants g ON g.id=r.grant_id \
    WHERE r.user_id=? AND r.status='pending' AND (COALESCE(r.wait_secs,600)>600 OR COALESCE(g.connection_secs,0)>86400)";

async fn state_json(s: &AppState, u: &str) -> R<Value> {
    let (on, wait, rev) = current(&mut *s.db.acquire().await?, u).await?;
    let grants: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(AFFECTED_GRANTS)
        .bind(u)
        .fetch_all(&s.db)
        .await?;
    #[allow(clippy::type_complexity)]
    let reqs: Vec<(String, String, Option<String>, String, String)> =
        sqlx::query_as(AFFECTED_REQUESTS)
            .bind(u)
            .fetch_all(&s.db)
            .await?;
    Ok(json!({
        "capability": CAPABILITY, "server_time": now(),
        "enabled": on, "wait_secs": wait, "revision": rev.to_string(),
        "wait_options": WAITS, "connection_options": CONNECTIONS,
        "defaults": {"wait_secs": DEFAULT_WAIT, "connection_secs": DEFAULT_CONNECTION},
        "affected_on_disable": {
            "connections": grants.iter().map(|(id, l, e)| json!({"grant_id": id, "client_label": l, "expires_at": e})).collect::<Vec<_>>(),
            "requests": reqs.iter().map(|(id, app, l, c, e)| json!({"request_id": id, "app_name": app, "client_label": l, "created_at": c, "expires_at": e})).collect::<Vec<_>>(),
        },
    }))
}

/// `GET /v1/me/extended-access`
pub async fn get(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    Ok(Json(state_json(&s, &u).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChallengeReq {
    op: String,
    value: Option<i64>,
    /// the agent connect code, for `pair`
    code: Option<String>,
    revision: String,
}

/// `POST /v1/me/extended-access/challenge`: a one-time challenge for a change that needs owner proof.
pub async fn challenge(
    State(s): State<AppState>,
    h: HeaderMap,
    J(b): J<ChallengeReq>,
) -> R<Json<Value>> {
    let u = auth_session(&s, &h).await?;
    limit_key(
        &s,
        &format!("ext_challenge:{u}"),
        10,
        600,
        "Extended Access confirmations",
    )?;
    let rev = revision(&b.revision)?;
    let (on, wait, cur) = current(&mut *s.db.acquire().await?, &u).await?;
    let target = match (b.op.as_str(), b.value, &b.code) {
        ("enable", None, None) if !on => None,
        ("wait", Some(v), None) if on && WAITS.contains(&v) && v > wait => None,
        ("pair", Some(v), Some(code)) if on && CONNECTIONS.contains(&v) && v > DEFAULT_CONNECTION => {
            Some(code.clone())
        }
        ("enable" | "wait" | "pair", ..) if cur == rev => {
            return Err(bad(
                "no proof is needed or allowed for this change (enable while off; wait or pair longer than now)",
            ))
        }
        ("enable" | "wait" | "pair", ..) => return Err(stale()),
        _ => return Err(bad("op must be enable, wait or pair")),
    };
    if cur != rev {
        return Err(stale());
    }
    let id = new_id("exc");
    let exp = after(CHALLENGE_SECS);
    sqlx::query("DELETE FROM ext_challenges WHERE user_id=? AND expires_at<=?")
        .bind(&u)
        .bind(now())
        .execute(&s.db)
        .await?;
    sqlx::query("INSERT INTO ext_challenges (id,user_id,session_hash,op,value,target,revision,expires_at) VALUES (?,?,?,?,?,?,?,?)")
        .bind(&id).bind(&u).bind(session_hash(&h)).bind(&b.op).bind(b.value).bind(&target).bind(rev).bind(&exp)
        .execute(&s.db).await?;
    Ok(Json(
        json!({"challenge_id": id, "expires_at": exp, "op": b.op, "value": b.value, "revision": b.revision}),
    ))
}

#[derive(Deserialize)]
pub struct ChangeReq {
    op: String,
    value: Option<i64>,
    revision: String,
    challenge_id: Option<String>,
    #[serde(flatten)]
    proof: FreshIdentity,
}

/// `POST /v1/me/extended-access`: enable | disable | wait. Enabling and lengthening the wait need a challenge and
/// fresh owner proof; disabling and shortening need only the current revision.
pub async fn change(State(s): State<AppState>, h: HeaderMap, J(b): J<ChangeReq>) -> R<Json<Value>> {
    let (u, _, audit) = auth_audit(&s, &h, ACT).await?;
    let rev = revision(&b.revision)?;
    let (_, wait, _) = current(&mut *s.db.acquire().await?, &u).await?;
    let (set, guard, longer): (&str, &str, bool) = match (b.op.as_str(), b.value) {
        ("enable", None) => ("ext_enabled=1", "ext_enabled=0 AND ?5 IS NULL", true),
        ("disable", None) => (
            "ext_enabled=0, ext_wait_secs=600",
            "ext_enabled=1 AND ?5 IS NULL",
            false,
        ),
        ("wait", Some(v)) if WAITS.contains(&v) => (
            "ext_wait_secs=?5",
            "ext_enabled=1 AND ext_wait_secs<>?5",
            v > wait,
        ),
        ("wait", _) => return Err(bad("value must be one of 600, 1800, 3600, 86400")),
        _ => {
            return Err(bad(
                "op must be enable, disable or wait (value only with wait)",
            ))
        }
    };
    if longer {
        limit_key(
            &s,
            &format!("ext_change:{u}"),
            10,
            600,
            "Extended Access changes",
        )?;
        prove(
            &s,
            &u,
            &h,
            b.challenge_id.as_deref(),
            &b.op,
            b.value,
            None,
            rev,
            &b.proof,
        )
        .await?;
    }
    let mut tx = s.db.begin().await?;
    // the revision and the precondition are checked in the statement that writes (and takes the write lock)
    let won = sqlx::query(&format!("UPDATE users SET {set}, ext_revision=ext_revision+1, ext_updated_at=?3, ext_updated_audit_id=?4 WHERE id=?1 AND ext_revision=?2 AND {guard}"))
        .bind(&u).bind(rev).bind(now()).bind(&audit).bind(b.value)
        .execute(&mut *tx).await?.rows_affected() == 1;
    if !won {
        return Err(stale());
    }
    let (mut gids, mut denied): (Vec<String>, Vec<String>) = (vec![], vec![]);
    if b.op == "disable" {
        gids = sqlx::query_scalar(
            "UPDATE grants SET revoked_at=?, revoked_source='extended_access_off', revoked_audit_id=? WHERE user_id=? AND kind='agent' AND revoked_at IS NULL AND COALESCE(connection_secs,0)>86400 RETURNING id",
        )
        .bind(now())
        .bind(&audit)
        .bind(&u)
        .fetch_all(&mut *tx)
        .await?;
        // extended waits still pending, and anything of a revoked long connection not yet sent
        let ids: Vec<String> = sqlx::query_scalar(
            "SELECT r.id FROM requests r JOIN grants g ON g.id=r.grant_id WHERE r.user_id=? AND \
             ((r.status='pending' AND COALESCE(r.wait_secs,600)>600) OR (r.status IN ('pending','approved') AND g.revoked_source='extended_access_off' AND COALESCE(g.connection_secs,0)>86400))",
        )
        .bind(&u)
        .fetch_all(&mut *tx)
        .await?;
        denied =
            crate::ops::deny_unsent(&mut tx, ids, "extended_access_off", audit.as_deref()).await?;
    }
    tx.commit().await?;
    for id in &denied {
        emit_request(&s, "request.updated", id).await;
    }
    for g in &gids {
        emit_grant(&s, g).await;
    }
    let mut v = state_json(&s, &u).await?;
    v["revoked_connections"] = gids.len().into();
    v["cancelled_requests"] = denied.len().into();
    emit(&s, &u, "extended_access.updated", &v);
    Ok(Json(v))
}

/// At startup with the feature off: pending requests created with a longer wait now end 600 s after creation.
pub async fn clamp_when_off(s: &AppState) -> Result<(), sqlx::Error> {
    if !s.cfg.extended_access {
        sqlx::query("UPDATE requests SET expires_at=MIN(expires_at, strftime('%Y-%m-%dT%H:%M:%fZ', created_at, '+600 seconds')) WHERE status='pending' AND COALESCE(wait_secs,600)>600")
            .execute(&s.db).await?;
    }
    Ok(())
}
