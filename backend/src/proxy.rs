//! The metered proxy: policy check + reservation, hold-for-approval, at-most-once upstream send.
use crate::{pricing, *};
use axum::{
    extract::{Path, State},
    http::{header, HeaderValue},
};
use std::time::Instant;

// Upstream URLs are constants (`keys::PROVIDERS`): nothing in a request can choose the host.
const OPENROUTER_MESSAGES_URL: &str = "https://openrouter.ai/api/v1/messages";

pub async fn openai(State(s): State<AppState>, h: HeaderMap, body: Bytes) -> R<Response> {
    proxy(s, h, "openai", None, body).await
}
pub async fn anthropic(State(s): State<AppState>, h: HeaderMap, body: Bytes) -> R<Response> {
    proxy(s, h, "anthropic", None, body).await
}
pub async fn openrouter(State(s): State<AppState>, h: HeaderMap, body: Bytes) -> R<Response> {
    proxy(s, h, "openrouter", None, body).await
}
pub async fn gemini(State(s): State<AppState>, h: HeaderMap, body: Bytes) -> R<Response> {
    proxy(s, h, "gemini", None, body).await
}
pub async fn xai(State(s): State<AppState>, h: HeaderMap, body: Bytes) -> R<Response> {
    proxy(s, h, "xai", None, body).await
}
pub async fn elevenlabs_tts(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(voice): Path<String>,
    body: Bytes,
) -> R<Response> {
    proxy(s, h, "elevenlabs", Some(voice), body).await
}

/// Audio of one TTS result: at most 10 MB, kept 24 h unless the calling grant acks it first.
const AUDIO_MAX_BYTES: usize = 10 * 1024 * 1024;
const AUDIO_TTL_SECS: i64 = 86_400;
/// Live audio a user may have at once, and in all, so stored audio cannot fill the disk.
// ponytail: counts stored audio only, not TTS calls still pending; a per-user in-flight count if this is ever raced
const AUDIO_PER_USER: i64 = 5;
const AUDIO_TOTAL_BYTES: i64 = 500 * 1024 * 1024;
const TTS_PREFIX: &str = "/v1/elevenlabs/text-to-speech/";

/// The fixed upstream URL for a stored TTS endpoint (`/v1/elevenlabs/text-to-speech/{voice}`); None for anything else.
pub fn tts_url(endpoint: &str) -> Option<String> {
    let voice = endpoint.strip_prefix(TTS_PREFIX)?;
    let base = crate::keys::provider("elevenlabs")?.upstream?;
    pricing::voice_ok(voice).then(|| format!("{base}/{voice}?output_format=mp3_44100_128"))
}

/// Refuses a new TTS call when the user (or the server) already holds as much audio as allowed.
async fn audio_room(tx: &mut SqliteConnection, user: &str) -> R<()> {
    let (mine, total): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(user_id=?1),0), COALESCE(SUM(bytes),0) FROM request_audio WHERE expires_at>?2",
    )
    .bind(user)
    .bind(now())
    .fetch_one(&mut *tx)
    .await?;
    if mine >= AUDIO_PER_USER || total >= AUDIO_TOTAL_BYTES {
        return Err(api(
            429,
            "audio_storage_full",
            "too much text-to-speech audio is waiting to be downloaded; download and ack it, or try again later",
        ));
    }
    Ok(())
}

enum Decision {
    Auto {
        micro: i64,
        count: i64,
        over_alert: bool,
    },
    Ask,
}

/// Runs inside the caller's transaction; the caller has already taken the write lock.
async fn decide(c: &mut SqliteConnection, gid: &str, est: i64) -> R<(Decision, i64)> {
    #[allow(clippy::type_complexity)]
    let (mode, exp, alert, revoked, gen, coupon, long): (
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
        i64,
        Option<String>,
        bool,
    ) = sqlx::query_as(
        "SELECT mode, expires_at, alert_micro, revoked_at, policy_gen, coupon_id, COALESCE(connection_secs,0)>86400 FROM grants WHERE id=?",
    )
    .bind(gid)
    .fetch_one(&mut *c)
    .await?;
    if revoked.is_some() {
        return Err(api(401, "unauthorized", "grant revoked"));
    }
    if coupon.is_some() || long {
        // sponsored, or a long agent connection (Extended Access): every call waits for the phone, whatever the
        // stored policy says
        return Ok((Decision::Ask, gen));
    }
    let n = now();
    if exp.is_some_and(|e| e.as_str() <= n.as_str()) {
        return Ok((Decision::Ask, gen)); // expired policy behaves like `ask`
    }
    let won = |r: sqlx::sqlite::SqliteQueryResult| r.rows_affected() == 1;
    Ok((match mode.as_str() {
        "count" if won(sqlx::query("UPDATE grants SET remaining_count=remaining_count-1 WHERE id=? AND remaining_count>0").bind(gid).execute(&mut *c).await?) => {
            Decision::Auto { micro: 0, count: 1, over_alert: false }
        }
        "budget" if won(sqlx::query("UPDATE grants SET remaining_micro=remaining_micro-? WHERE id=? AND remaining_micro>=?").bind(est).bind(gid).bind(est).execute(&mut *c).await?) => {
            Decision::Auto { micro: est, count: 0, over_alert: false }
        }
        "trust" => {
            let today = format!("{}T00:00:00.000Z", &n[..10]);
            let spent: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(COALESCE(actual_micro, estimated_micro)),0) FROM requests WHERE grant_id=? AND created_at>=? AND status IN ('approved','sending','completed','uncertain')")
                .bind(gid).bind(today).fetch_one(&mut *c).await?;
            Decision::Auto { micro: 0, count: 0, over_alert: alert.is_some_and(|a| spent + est > a) }
        }
        _ => Decision::Ask,
    }, gen))
}

/// What the call had established when it was refused, for the counters and the estimate log.
#[derive(Default)]
struct Seen {
    user: Option<String>,
    grant: Option<String>,
    est: Option<(i64, i64, i64)>,
}

/// A refusal before any request row exists leaves a counter (and, for pricing refusals, an estimate-log row).
/// Server faults (`internal`) are not refusals and are not counted.
// ponytail: one UPSERT per refusal, including unauthenticated ones (bad tokens used to cost a read only); batch them
// in memory and flush once a minute if junk traffic ever contends for the SQLite write lock
async fn proxy(
    s: AppState,
    h: HeaderMap,
    vendor: &'static str,
    voice: Option<String>,
    body: Bytes,
) -> R<Response> {
    let mut seen = Seen::default();
    let r = proxy_call(s.clone(), h, vendor, voice, body.clone(), &mut seen).await;
    if let Err(e) = &r {
        if e.1 != "internal" {
            let endpoint = crate::keys::provider(vendor)
                .and_then(|p| p.path)
                .unwrap_or("");
            let refusal = crate::records::Refusal {
                user: seen.user.as_deref(),
                grant: seen.grant.as_deref(),
                vendor,
                endpoint,
                body: &body,
                est: seen.est,
            };
            crate::records::refused(&s, refusal, e.1).await;
        }
    }
    r
}

/// `voice`: the path voice id of a text-to-speech call (vendor `elevenlabs`); None for chat calls.
async fn proxy_call(
    s: AppState,
    h: HeaderMap,
    vendor: &'static str,
    voice: Option<String>,
    body: Bytes,
    seen: &mut Seen,
) -> R<Response> {
    if crate::ops::paused(&s) {
        return Err(api(
            503,
            "upstream_paused",
            "the operator paused provider calls; try again later",
        ));
    }
    if crate::ops::storage_low(&s) {
        return Err(api(
            503,
            "storage_low",
            "Keyala is low on storage and accepts no new calls for now; try again later",
        ));
    }
    let g = auth_grant(&s, &h, vendor == "anthropic").await?;
    seen.user = Some(g.user_id.clone());
    seen.grant = Some(g.id.clone());
    if g.vendor != vendor {
        return Err(api(
            403,
            "vendor_mismatch",
            format!("this grant is for {}, not {vendor}", g.vendor),
        ));
    }
    let agent = g.kind == "agent";
    // the global mock switch or this account's stored transport: the pricing gates below follow the transport
    let mock = s.mock_transport(&g.user_id).await?;
    let mut payload: Value =
        serde_json::from_slice(&body).map_err(|_| bad("body must be valid JSON"))?;
    // an agent grant never takes the operator's "prices verified" override: unverified models only in mock mode
    let allow_unpriced = mock || (s.cfg.prices_verified && !agent);
    let chk = match &voice {
        Some(v) => {
            if !pricing::voice_ok(v) {
                return Err(bad("voice_id must be 1-64 letters or digits"));
            }
            // some shared voices deduct credits at a multiple: an unconfirmed voice cannot be priced
            if !mock && !pricing::TTS_VOICES.contains(&v.as_str()) {
                return Err(api(
                    400,
                    "cost_not_estimable",
                    format!("voice '{v}' has no confirmed credit rate on this server"),
                ));
            }
            pricing::validate_tts(&mut payload, allow_unpriced)?
        }
        None if pricing::responses_shape(vendor) => {
            pricing::validate_responses(&mut payload, allow_unpriced)?
        }
        None => pricing::validate(vendor, &mut payload, allow_unpriced)?,
    };
    seen.est = Some((chk.in_tokens, chk.max_tokens, chk.estimate_micro));
    if chk.model.gated && !mock && !pricing::release_check(chk.model.name) {
        return Err(api(
            400,
            "model_not_allowed",
            format!(
                "model '{}' has not passed its release check on this server yet",
                chk.model.name
            ),
        ));
    }
    // Routed grant (frozen at approval): same protocol and model as the app asked for, but billed to the user's
    // OpenRouter key under the exact mapped slug and OpenRouter's price. Unknown model or option = refuse, never fall back.
    let routed = g.billing_vendor != vendor;
    let mut estimate_micro = chk.estimate_micro;
    let mut upstream_model: Option<&'static str> = None;
    if routed {
        pricing::check_routable(vendor, &payload)?;
        let slug = pricing::or_slug(vendor, chk.model.name).ok_or_else(|| {
            api(400, "model_not_routable", format!("'{}' has no verified OpenRouter mapping; this app is routed through OpenRouter", chk.model.name))
        })?;
        let om = pricing::lookup("openrouter", slug)
            .filter(|m| m.verified || mock || s.cfg.prices_verified)
            .ok_or_else(|| {
                api(
                    400,
                    "model_not_priced",
                    format!("OpenRouter price for '{slug}' is not verified on this server"),
                )
            })?;
        estimate_micro = chk.reprice(om);
        seen.est = Some((chk.in_tokens, chk.max_tokens, estimate_micro));
        upstream_model = Some(slug);
    }
    if agent {
        crate::agent::check_call(&s, &g.id, &h, &payload, estimate_micro)?;
    }
    let wait = h
        .get("x-keyala-wait")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(60)
        .min(120);
    let base = crate::keys::provider(vendor)
        .and_then(|p| p.path)
        .unwrap_or("/v1/anthropic/messages");
    // a TTS call's voice is part of what was reviewed: it is frozen in `endpoint` and in the idempotency hash
    let endpoint = match &voice {
        Some(v) => format!("{base}/{v}"),
        None => base.to_string(),
    };

    let idem = match h.get("idempotency-key") {
        None => None,
        Some(v) => Some(
            v.to_str()
                .ok()
                .filter(|k| {
                    (1..=128).contains(&k.len()) && k.bytes().all(|b| (0x21..0x7f).contains(&b))
                })
                .ok_or_else(|| bad("Idempotency-Key must be 1-128 visible ASCII characters"))?
                .to_string(),
        ),
    };
    let body_hash = match &voice {
        Some(_) => hash_token(&format!("{endpoint}\n{}", String::from_utf8_lossy(&body))),
        None => hash_token(&String::from_utf8_lossy(&body)),
    };

    let mut id = new_id("req");
    let mut created = true;
    let dek = user_dek(&s, &g.user_id).await?; // before the write tx: it may write the users row
    let mut tx = s.db.begin().await?;
    // write first: takes the SQLite write lock so reservation can't race another request.
    sqlx::query("UPDATE grants SET last_used_at=? WHERE id=?")
        .bind(now())
        .bind(&g.id)
        .execute(&mut *tx)
        .await?;
    // a repeat of an earlier POST (same key, same body) gets that request's outcome: nothing new is created or sent.
    // After the content purge the body can no longer be compared: the key alone decides.
    let dup: Option<(String, Option<String>)> = match &idem {
        Some(k) => {
            sqlx::query_as("SELECT id, body_hash FROM requests WHERE grant_id=? AND idem_key=?")
                .bind(&g.id)
                .bind(k)
                .fetch_optional(&mut *tx)
                .await?
        }
        None => None,
    };
    let mut status = "";
    let mut over_alert = false;
    if let Some((did, dhash)) = dup {
        if dhash.is_some_and(|d| d != body_hash) {
            return Err(api(
                409,
                "idempotency_conflict",
                "this Idempotency-Key was already used with a different request body",
            ));
        }
        (id, created) = (did, false);
    } else {
        if agent {
            crate::agent::check_pending(&mut tx, &g.id).await?;
        }
        if voice.is_some() {
            audio_room(&mut tx, &g.user_id).await?;
        }
        if let Some(cid) = &g.coupon_id {
            crate::coupons::check_use(
                &mut tx,
                cid,
                &g.user_id,
                &g.app_id,
                &g.vendor,
                Some(chk.model.name),
                estimate_micro,
            )
            .await?;
        }
        let (d, gen) = decide(&mut tx, &g.id, estimate_micro).await?;
        let wait =
            crate::extended::wait_for(&s, &mut tx, &g.user_id, g.coupon_id.is_some()).await?;
        let (created_at, expires) = crate::extended::deadline(
            &mut tx,
            wait,
            agent.then(|| g.expires_at()).flatten(),
            g.coupon_id.as_deref(),
        )
        .await?;
        let (st, micro, count) = match d {
            Decision::Auto { micro, count, .. } => ("approved", micro, count),
            Decision::Ask => ("pending", 0, 0),
        };
        status = st;
        over_alert = matches!(
            d,
            Decision::Auto {
                over_alert: true,
                ..
            }
        );
        sqlx::query("INSERT INTO requests (id,grant_id,user_id,app_id,vendor,model,endpoint,status,estimated_micro,reserved_micro,reserved_count,payload,created_at,decided_at,expires_at,policy_gen,idem_key,body_hash,billing_vendor,upstream_model,coupon_id,unit,est_qty,price_version,decided_source,wait_secs) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(&id).bind(&g.id).bind(&g.user_id).bind(&g.app_id).bind(vendor).bind(chk.model.name).bind(&endpoint).bind(status)
            .bind(estimate_micro).bind(micro).bind(count).bind(seal_text(&dek, &id, "payload", &payload.to_string())).bind(&created_at)
            .bind((status == "approved").then_some(&created_at)).bind(&expires).bind(gen).bind(&idem).bind(&body_hash)
            .bind(&g.billing_vendor).bind(upstream_model).bind(&g.coupon_id)
            .bind(if voice.is_some() { "character" } else { "token" }).bind(voice.is_some().then_some(chk.in_tokens))
            .bind(pricing::price_version()).bind((status == "approved").then_some("policy")).bind(wait)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    if over_alert {
        emit_grant(&s, &g.id).await;
        crate::push::spend_alert(&s, &g.id).await;
    }

    if created && status == "approved" {
        // spawned so a dropped client connection can't abandon a request mid-send.
        let (s2, id2) = (s.clone(), id.clone());
        let _ = tokio::spawn(async move { send_request(s2, id2).await }).await;
    } else {
        if created {
            emit_request(&s, "request.created", &id).await;
            crate::push::request_created(&s, &id).await;
        }
        // ponytail: polls the DB every 100ms; swap for a per-request Notify if hold load matters.
        let deadline = Instant::now() + Duration::from_secs(wait);
        while Instant::now() < deadline
            && matches!(
                current_status(&s, &id).await?.as_str(),
                "pending" | "approved" | "sending"
            )
        {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    respond(&s, &id).await
}

async fn current_status(s: &AppState, id: &str) -> R<String> {
    Ok(sqlx::query_scalar("SELECT status FROM requests WHERE id=?")
        .bind(id)
        .fetch_one(&s.db)
        .await?)
}

/// Turns the stored request state into the HTTP answer for the developer.
async fn respond(s: &AppState, id: &str) -> R<Response> {
    let r = request_row(s, id)
        .await?
        .ok_or_else(|| api(500, "internal", "request vanished"))?;
    let mut resp = match r.status.as_str() {
        "completed" | "failed" => {
            let code = if r.status == "completed" { 200 } else { r.http_status.unwrap_or(502) as u16 };
            let mut b = (StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_GATEWAY), r.response.unwrap_or_default()).into_response();
            b.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
            b
        }
        "denied" => api(403, "keyala_denied", "the user denied this request").into_response(),
        "expired" => api(410, "keyala_expired", "the request expired before the user decided").into_response(),
        "uncertain" => api(504, "keyala_uncertain", "the vendor call may or may not have completed; it was not retried. Check GET /v1/requests/{id}").into_response(),
        st => (StatusCode::ACCEPTED, Json(json!({"request_id": r.id, "status": st, "expires_at": r.expires_at}))).into_response(),
    };
    resp.headers_mut()
        .insert("x-keyala-request-id", HeaderValue::from_str(id).unwrap());
    Ok(resp)
}

pub async fn poll_request(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    let g = auth_grant(&s, &h, false).await?;
    let r = request_row(&s, &id)
        .await?
        .filter(|r| r.grant_id == g.id)
        .ok_or_else(|| api(404, "not_found", "request not found"))?;
    let mut v = json!({"request_id": r.id, "status": r.status, "expires_at": r.expires_at});
    if let Some(resp) = &r.response {
        v["response"] = serde_json::from_str(resp).unwrap_or(Value::String(resp.clone()));
    }
    Ok(Json(v))
}

// ---------- user decisions ----------

#[derive(Deserialize)]
pub struct ApproveReq {
    policy: Option<PolicyIn>,
}

pub async fn approve_request(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
    J(b): J<ApproveReq>,
) -> R<Json<Value>> {
    let (u, _, audit) = auth_audit(&s, &h, ACT).await?;
    let policy = b.policy.map(PolicyIn::parse).transpose()?;
    let (sponsored, kind, end, conn): (Option<String>, String, Option<String>, Option<i64>) = sqlx::query_as(
        "SELECT r.coupon_id, g.kind, g.expires_at, g.connection_secs FROM requests r JOIN grants g ON g.id=r.grant_id WHERE r.id=? AND r.user_id=?",
    )
    .bind(&id)
    .bind(&u)
    .fetch_optional(&s.db)
    .await?
    .unwrap_or((None, String::new(), None, None));
    // a sponsored call is approved once; approving it can never widen what later calls may do
    if sponsored.is_some() && policy.as_ref().is_some_and(|p| p.mode != "ask") {
        return Err(crate::routes::sponsored_ask_only());
    }
    if kind == "agent" && !s.cfg.agents {
        return Err(api(
            403,
            "agents_disabled",
            "agent connections are turned off on this server",
        ));
    }
    // an agent grant: no trust, and the connection's end never moves
    let policy = match policy {
        Some(p) if kind == "agent" => Some(crate::agent::fit(p, end.as_deref(), conn)?),
        p => p,
    };
    let mut tx = s.db.begin().await?;
    // conditional UPDATE first: it's both the single-decision guard and the write lock.
    let r = sqlx::query("UPDATE requests SET status='approved', decided_at=?, decided_source='app', decided_audit_id=? WHERE id=? AND user_id=? AND status='pending' AND expires_at>?")
        .bind(now()).bind(&audit).bind(&id).bind(&u).bind(now()).execute(&mut *tx).await?;
    if r.rows_affected() != 1 {
        drop(tx);
        return Err(
            match request_row(&s, &id).await?.filter(|r| r.user_id == u) {
                None => api(404, "not_found", "request not found"),
                Some(r) => api(
                    409,
                    "not_pending",
                    format!("request is already {}", r.status),
                ),
            },
        );
    }
    if sponsored.is_some() {
        // reserve this call's estimate from the coupon now; expired, revoked, mismatched or short = not approved
        crate::coupons::hold(&mut tx, &id).await?;
    }
    if let Some(mut p) = policy {
        // Choice: "next N calls" = count policy with N-1 remaining after this one, since this
        // approval consumes one call; "up to $X" = budget X minus this request's reservation.
        // A policy that cannot cover this very request is rejected (tx rolls back, stays pending).
        let (gid, est): (String, i64) =
            sqlx::query_as("SELECT grant_id, estimated_micro FROM requests WHERE id=?")
                .bind(&id)
                .fetch_one(&mut *tx)
                .await?;
        let (mut rm, mut rc) = (0, 0);
        if let Some(c) = p.count {
            if c < 1 {
                return Err(api(
                    400,
                    "insufficient_allowance",
                    "count policy must allow at least 1 call",
                ));
            }
            rc = 1;
            p.count = Some(c - 1);
        }
        if let Some(m) = p.micro {
            if m < est {
                return Err(api(
                    400,
                    "insufficient_allowance",
                    "budget is smaller than this request's estimated cost",
                ));
            }
            rm = est;
            p.micro = Some(m - rm);
        }
        set_policy(&mut tx, &gid, &p).await?;
        sqlx::query("UPDATE requests SET reserved_micro=?, reserved_count=?, policy_gen=(SELECT policy_gen FROM grants WHERE id=?) WHERE id=?").bind(rm).bind(rc).bind(&gid).bind(&id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    emit_request(&s, "request.updated", &id).await;
    if let Some(r) = request_row(&s, &id).await? {
        emit_grant(&s, &r.grant_id).await;
    }
    let (s2, id2) = (s.clone(), id.clone());
    tokio::spawn(send_request(s2, id2));
    let r = request_row(&s, &id)
        .await?
        .ok_or_else(|| api(500, "internal", "request vanished"))?;
    Ok(Json(r.json(true)))
}

pub async fn deny_request(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    let (u, _, audit) = auth_audit(&s, &h, ACT).await?;
    let r = sqlx::query("UPDATE requests SET status='denied', decided_at=?, decided_source='app', decided_audit_id=? WHERE id=? AND user_id=? AND status='pending'").bind(now()).bind(&audit).bind(&id).bind(&u).execute(&s.db).await?;
    if r.rows_affected() != 1 {
        return Err(
            match request_row(&s, &id).await?.filter(|r| r.user_id == u) {
                None => api(404, "not_found", "request not found"),
                Some(r) => api(
                    409,
                    "not_pending",
                    format!("request is already {}", r.status),
                ),
            },
        );
    }
    emit_request(&s, "request.updated", &id).await;
    let r = request_row(&s, &id)
        .await?
        .ok_or_else(|| api(500, "internal", "request vanished"))?;
    Ok(Json(r.json(true)))
}

/// Prompts and responses are kept this long after a request is decided, then removed (metadata stays).
pub const RETENTION_DAYS: i64 = 30;

/// Removes content of finished requests older than RETENTION_DAYS. Undecided, in-flight and
/// `uncertain` requests keep theirs (someone may still need to check them).
pub async fn purge_expired_content(s: &AppState) -> Result<u64, sqlx::Error> {
    // body_hash goes too (an unsalted hash of the prompt can confirm a guess); idem_key stays, so a repeat is never sent again
    Ok(sqlx::query("UPDATE requests SET payload='', response=NULL, body_hash=NULL, purged=1 WHERE purged=0 AND status IN ('completed','failed','denied','expired') AND COALESCE(completed_at, decided_at, created_at) < ?")
        .bind(after(-RETENTION_DAYS * 86_400))
        .execute(&s.db)
        .await?
        .rows_affected())
}

/// Expires stale pending requests (10 minutes) and applies content retention.
pub async fn sweeper(s: AppState) {
    let _ = purge_audio(&s).await; // at startup too: a restored backup may hold old audio
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let _ = purge_expired_content(&s).await;
        let _ = purge_audio(&s).await;
        let _ = crate::records::sweep(&s).await;
        crate::routes::prune_rate_limits(&s);
        let _ = crate::coupons::sweep_coupons(&s).await;
        if let Some(y) = chrono::Utc::now().date_naive().pred_opt() {
            let _ = crate::ops::snapshot_metrics(&s, y).await;
        }
        let _ = crate::statements::sweep(&s).await;
        let _ = crate::usage_connections::sweep(&s).await;
        // key enrollments never outlive their 10 minutes, and neither does an uploaded key
        let _ = sqlx::query("UPDATE enrollments SET status='expired', ciphertext=NULL, nonce=NULL WHERE expires_at<=? AND status IN ('pending','claimed','submitted')").bind(now()).execute(&s.db).await;
        // flows stay readable for a day after their 10 minutes, then go
        let _ = sqlx::query(
            "UPDATE oauth_flows SET verifier=NULL WHERE expires_at<=? AND verifier IS NOT NULL",
        )
        .bind(now())
        .execute(&s.db)
        .await;
        let _ = sqlx::query("DELETE FROM oauth_flows WHERE expires_at<=?")
            .bind(after(-86_400))
            .execute(&s.db)
            .await;
        if !crate::ops::paused(&s) {
            // approved while paused (or lost at a restart): never claimed, so sending is safe
            let held: Vec<String> = sqlx::query_scalar(
                "SELECT id FROM requests WHERE status='approved' AND decided_at<=?",
            )
            .bind(after(-5))
            .fetch_all(&s.db)
            .await
            .unwrap_or_default();
            for id in held {
                tokio::spawn(send_request(s.clone(), id));
            }
        }
        let ids: Vec<String> =
            sqlx::query_scalar("SELECT id FROM requests WHERE status='pending' AND expires_at<=?")
                .bind(now())
                .fetch_all(&s.db)
                .await
                .unwrap_or_default();
        for id in ids {
            let r = sqlx::query("UPDATE requests SET status='expired', decided_at=?, decided_source='expiry' WHERE id=? AND status='pending'").bind(now()).bind(&id).execute(&s.db).await;
            if r.is_ok_and(|r| r.rows_affected() == 1) {
                emit_request(&s, "request.updated", &id).await;
            }
        }
        for id in sweep_stuck(&s).await.unwrap_or_default() {
            emit_request(&s, "request.updated", &id).await;
        }
    }
}

/// Claimed but never finished (a database write failed after the claim and the process kept running): the
/// outcome is unknown, so `uncertain`. The reservation stays and nothing is resent. Returns the ids it changed.
pub async fn sweep_stuck(s: &AppState) -> Result<Vec<String>, sqlx::Error> {
    recover_sending(s, false).await
}

/// Only the winner of the sending -> uncertain transition records calibration data.
pub(super) async fn recover_sending(
    s: &AppState,
    startup: bool,
) -> Result<Vec<String>, sqlx::Error> {
    let reason = if startup { "startup_recovery" } else { "stuck" };
    let ids: Vec<String> = sqlx::query_scalar("UPDATE requests SET status='uncertain', outcome_reason='uncertain', uncertain_reason=?, uncertain_at=? WHERE status='sending' AND (? OR sending_at<=?) RETURNING id")
        .bind(reason).bind(now()).bind(startup).bind(after(-STUCK_SECS)).fetch_all(&s.db).await?;
    for id in &ids {
        if let Ok(Some(r)) = request_row(s, id).await {
            log_estimate(s, &r, (None, None, None), Some(reason)).await;
        }
    }
    Ok(ids)
}

/// A `sending` request older than this is stuck: 5 times the 120 s upstream timeout. Counted from `sending_at`,
/// never `decided_at`, so a call approved during a pause and sent later is not mistaken for a stuck one.
pub const STUCK_SECS: i64 = 600;

// ---------- sending ----------

enum Up {
    /// status, body, and the provider's request id when it has a strict id shape
    Done(u16, String, Option<String>),
    /// a successful TTS call: the audio bytes and their content type
    Audio(Vec<u8>, String),
    NotSent(String),
    /// sent, outcome unknown: the reason (`timeout` | `network` | `response_cut`) and the error text
    Unknown(&'static str, String),
}

/// After the request may have left: a timeout, or any other transport failure.
fn unknown(e: reqwest::Error) -> Up {
    Up::Unknown(
        if e.is_timeout() { "timeout" } else { "network" },
        e.without_url().to_string(),
    )
}

/// The provider's request id (`x-request-id` or `request-id`), only when it is 8-64 letters, digits, `-` or `_`.
fn upstream_id(h: &reqwest::header::HeaderMap) -> Option<String> {
    ["x-request-id", "request-id"]
        .iter()
        .find_map(|k| h.get(*k)?.to_str().ok())
        .filter(|v| {
            (8..=64).contains(&v.len())
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .map(String::from)
}

/// At-most-once: only the caller that flips approved -> sending talks to the vendor.
pub async fn send_request(s: AppState, id: String) {
    match try_send(&s, &id).await {
        Ok(()) => {}
        Err(e) => tracing::error!("send_request {id}: {}", crate::db_reason(&e)),
    }
}

async fn try_send(s: &AppState, id: &str) -> Result<(), sqlx::Error> {
    if crate::ops::paused(s) {
        return Ok(()); // stays `approved`; the sweeper sends it once unpaused
    }
    // a sponsored call is only sent while its coupon is still this user's, open, unexpired and unrevoked, and
    // still bound to this app and vendor: checked in the very statement that claims the send
    // The key is chosen in the same statement and the same transaction that claims the send: the grant's current
    // key_id and that key's key_version are frozen on the request, and the ciphertext is read right after under the
    // same write lock, so a rebind, a secret replacement or a removal can never split the attribution from the
    // secret actually used. A coupon call takes no personal key at all.
    let mut tx = s.db.begin().await?;
    let won = sqlx::query("UPDATE requests SET status='sending', sending_at=?2, \
        key_id=CASE WHEN requests.coupon_id IS NULL THEN (SELECT key_id FROM grants WHERE id=requests.grant_id) END, \
        key_version=CASE WHEN requests.coupon_id IS NULL THEN (SELECT k.key_version FROM keys k WHERE k.id=(SELECT key_id FROM grants WHERE id=requests.grant_id) AND k.user_id=requests.user_id) END \
        WHERE id=?1 AND status='approved' AND EXISTS (SELECT 1 FROM grants WHERE id=requests.grant_id AND revoked_at IS NULL AND (kind<>'agent' OR (?3 AND expires_at>?2 AND (COALESCE(connection_secs,0)<=86400 OR ?4)))) \
        AND (requests.coupon_id IS NULL OR EXISTS (SELECT 1 FROM coupons c JOIN coupon_batches b ON b.id=c.batch_id WHERE c.id=requests.coupon_id AND c.user_id=requests.user_id AND c.closed_at IS NULL AND c.expires_at>?2 \
        AND b.revoked_at IS NULL AND b.stopped_at IS NULL AND b.app_id=requests.app_id AND b.vendor=requests.vendor \
        AND b.funding=(SELECT u.transport FROM users u WHERE u.id=requests.user_id)))").bind(id).bind(now()).bind(s.cfg.agents).bind(s.cfg.extended_access).execute(&mut *tx).await?.rows_affected() == 1;
    // (key id, ciphertext, nonce) of the frozen key; only an active key of the billed vendor, the user's own, has any
    let own_key: Option<(String, Vec<u8>, Vec<u8>)> = if won {
        sqlx::query_as("SELECT k.id, k.ciphertext, k.nonce FROM requests r JOIN keys k ON k.id=r.key_id AND k.user_id=r.user_id AND k.vendor=COALESCE(r.billing_vendor, r.vendor) \
            WHERE r.id=? AND r.coupon_id IS NULL AND k.status='active' AND k.ciphertext IS NOT NULL AND k.nonce IS NOT NULL")
            .bind(id).fetch_optional(&mut *tx).await?
    } else {
        None
    };
    if let Some((kid, _, _)) = &own_key {
        // same transaction as the claim: "last used" is exactly the keys whose secret was captured for a call
        sqlx::query("UPDATE keys SET last_used_at=? WHERE id=?")
            .bind(now())
            .bind(kid)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    if !won {
        // still approved here means the claim lost to a revoked (or expired, or switched-off agent) grant: deny and give the reservation back.
        let mut tx = s.db.begin().await?;
        let r = sqlx::query(
            "UPDATE requests SET status='denied', decided_at=?, decided_source='claim_refused' WHERE id=? AND status='approved'",
        )
        .bind(now())
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if r.rows_affected() == 1 {
            if let Some(r) = request_row(s, id).await? {
                refund(&mut tx, &r).await?;
            }
            tx.commit().await?;
            emit_request(s, "request.updated", id).await;
        }
        return Ok(());
    }
    let r = request_row(s, id).await?.ok_or(sqlx::Error::RowNotFound)?;
    sqlx::query("UPDATE grants SET request_count=request_count+1, last_used_at=? WHERE id=?")
        .bind(now())
        .bind(&r.grant_id)
        .execute(&s.db)
        .await?;
    emit_request(s, "request.updated", id).await;

    // the key of whoever is billed: the user's OpenRouter key for a routed request, never the direct vendor key.
    // A sponsored call uses only its batch's dedicated key; there is no fallback to the user's own keys.
    let key = if let Some(cid) = &r.coupon_id {
        #[allow(clippy::type_complexity)]
        let row: Option<(String, String, Option<Vec<u8>>, Option<Vec<u8>>)> = sqlx::query_as(
            "SELECT b.id, b.vendor, b.key_ct, b.key_nonce FROM coupons c JOIN coupon_batches b ON b.id=c.batch_id WHERE c.id=?",
        )
        .bind(cid)
        .fetch_optional(&s.db)
        .await?;
        row.and_then(|(bid, vendor, ct, n)| {
            if vendor != r.billing_vendor {
                return None;
            }
            decrypt(&s.cfg.master_key, &batch_key_aad(&bid, &vendor), &ct?, &n?)
        })
    } else {
        // never another key: a removed or missing key fails the call (and refunds its reservation)
        own_key.and_then(|(kid, ct, n)| {
            decrypt(
                &s.cfg.master_key,
                &key_aad(&r.user_id, &r.billing_vendor, &kid),
                &ct,
                &n,
            )
        })
    };
    let mut audio: Option<(Vec<u8>, String)> = None;
    let (mut up_status, mut up_id, mut why) = (None, None, None);
    let (status, http, body, actual, reason) = match key {
        None => (
            "failed",
            400,
            json!({"error": {"type": "no_key", "message": "no usable API key for this vendor"}})
                .to_string(),
            None,
            "no_key",
        ),
        Some(key) => match call_upstream(s, &r, &key).await {
            // no per-call usage from ElevenLabs: actual stays NULL; the computed price is recorded in `finish`
            Up::Audio(bytes, ct) => {
                let summary = json!({"audio": {"bytes": bytes.len(), "content_type": ct,
                    "expires_at": after(AUDIO_TTL_SECS), "download_url": format!("/v1/requests/{id}/audio")}});
                audio = Some((bytes, ct));
                up_status = Some(200);
                ("completed", 200, summary.to_string(), None, "completed")
            }
            Up::Done(code, body, rid) if (200..300).contains(&code) => {
                (up_status, up_id) = (Some(code as i64), rid);
                // price from the billed vendor's table (OpenRouter slug when routed); usage fields follow the protocol
                let model = pricing::lookup(
                    &r.billing_vendor,
                    r.upstream_model.as_deref().unwrap_or(&r.model),
                );
                let actual = model.and_then(|m| {
                    serde_json::from_str::<Value>(&body)
                        .ok()
                        .and_then(|v| pricing::actual_cost(&r.vendor, m, &v))
                });
                // no usable usage block: actual stays NULL; reservation stays charged (see finish).
                let reason = if actual.is_some() {
                    "completed"
                } else {
                    "usage_missing"
                };
                ("completed", code, body, actual, reason)
            }
            Up::Done(code, body, rid) => {
                (up_status, up_id) = (Some(code as i64), rid);
                ("failed", code, body, None, "upstream_error")
            }
            Up::NotSent(e) => (
                "failed",
                502,
                json!({"error": {"type": "upstream_unreachable", "message": e}}).to_string(),
                None,
                "upstream_unreachable",
            ),
            Up::Unknown(w, e) => {
                why = Some(w);
                (
                    "uncertain",
                    504,
                    json!({"error": {"type": "keyala_uncertain", "message": e}}).to_string(),
                    None,
                    "uncertain",
                )
            }
        },
    };
    let fin = Fin {
        status,
        http,
        body: &body,
        actual,
        audio,
        reason,
        up_status,
        up_id,
        why,
    };
    finish(s, &r, fin).await?;
    emit_request(s, "request.updated", id).await;
    emit_grant(s, &r.grant_id).await;
    Ok(())
}

pub(crate) async fn refund(tx: &mut SqliteConnection, r: &RequestRow) -> Result<(), sqlx::Error> {
    if r.reserved_micro > 0 {
        sqlx::query("UPDATE grants SET remaining_micro=remaining_micro+? WHERE id=? AND mode='budget' AND policy_gen=?").bind(r.reserved_micro).bind(&r.grant_id).bind(r.policy_gen).execute(&mut *tx).await?;
    }
    if r.reserved_count > 0 {
        sqlx::query("UPDATE grants SET remaining_count=remaining_count+? WHERE id=? AND mode='count' AND policy_gen=?").bind(r.reserved_count).bind(&r.grant_id).bind(r.policy_gen).execute(&mut *tx).await?;
    }
    if r.coupon_id.is_some() {
        // sponsored calls hold coupon balance, never the user's own budget; released at most once
        crate::coupons::release(tx, &r.id).await?;
    }
    Ok(())
}

/// What the send produced. `reason` is the fixed `outcome_reason`; `why` the `uncertain_reason`, if uncertain.
struct Fin<'a> {
    status: &'a str,
    http: u16,
    body: &'a str,
    actual: Option<i64>,
    audio: Option<(Vec<u8>, String)>,
    reason: &'static str,
    up_status: Option<i64>,
    up_id: Option<String>,
    why: Option<&'static str>,
}

async fn finish(s: &AppState, r: &RequestRow, f: Fin<'_>) -> Result<(), sqlx::Error> {
    let Fin {
        status,
        http,
        body,
        actual,
        audio,
        ..
    } = f;
    // token counts kept as columns: reports must not need the (encrypted, later purged) response
    let usage = serde_json::from_str::<Value>(body)
        .ok()
        .map(|v| v["usage"].clone());
    let tokens = |a: &str, b: &str| {
        usage
            .as_ref()
            .and_then(|u| u[a].as_i64().or_else(|| u[b].as_i64()))
    };
    let dek = user_dek(s, &r.user_id).await?;
    let sealed_body = seal_text(&dek, &r.id, "response", body);
    let mut tx = s.db.begin().await?;
    let (tin, tout) = (
        tokens("prompt_tokens", "input_tokens"),
        tokens("completion_tokens", "output_tokens"),
    );
    let finished = sqlx::query("UPDATE requests SET status=?, http_status=?, response=?, actual_micro=?, completed_at=?, input_tokens=?, output_tokens=?, \
        outcome_reason=?, upstream_status=?, upstream_request_id=?, uncertain_reason=?, uncertain_at=? WHERE id=? AND status='sending'")
        .bind(status).bind(http as i64).bind(sealed_body).bind(actual).bind(now()).bind(tin).bind(tout)
        .bind(f.reason).bind(f.up_status).bind(&f.up_id).bind(f.why).bind(f.why.map(|_| now()))
        .bind(&r.id).execute(&mut *tx).await?.rows_affected() == 1;
    if !finished {
        // the sweeper already called it uncertain (stuck): settle nothing twice, and leave its record as it is
        return Ok(());
    }
    if finished && status == "completed" && r.unit == "character" {
        // priced from the validated input characters: the computed price, never reported usage
        sqlx::query("UPDATE requests SET qty_method='computed_from_input', computed_micro=estimated_micro WHERE id=?")
            .bind(&r.id)
            .execute(&mut *tx)
            .await?;
    }
    if let (true, Some((bytes, ct))) = (finished, audio) {
        let (ct_bytes, nonce) = encrypt_bytes(&dek, &audio_aad(&r.user_id, &r.id), &bytes);
        sqlx::query("INSERT INTO request_audio (request_id,user_id,grant_id,ciphertext,nonce,content_type,bytes,created_at,expires_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(&r.id).bind(&r.user_id).bind(&r.grant_id).bind(ct_bytes).bind(nonce).bind(ct)
            .bind(bytes.len() as i64).bind(now()).bind(after(AUDIO_TTL_SECS))
            .execute(&mut *tx).await?;
    }
    match status {
        "completed" => {
            // no usage: charge the estimate and keep the reservation as is.
            sqlx::query("UPDATE grants SET spent_micro=spent_micro+? WHERE id=?")
                .bind(actual.unwrap_or(r.estimated_micro))
                .bind(&r.grant_id)
                .execute(&mut *tx)
                .await?;
            if r.coupon_id.is_some() && finished {
                // real cost when the provider reported usage, otherwise the held estimate is charged
                crate::coupons::settle(&mut tx, &r.id, actual).await?;
            }
            if let (Some(a), true) = (actual, r.reserved_micro > 0) {
                // settle reservation to actual cost (refund difference; extra is deducted, floor 0);
                // only if the policy hasn't been replaced since.
                sqlx::query("UPDATE grants SET remaining_micro=MAX(0, remaining_micro+?) WHERE id=? AND mode='budget' AND policy_gen=?").bind(r.reserved_micro - a).bind(&r.grant_id).bind(r.policy_gen).execute(&mut *tx).await?;
            }
        }
        // vendor never did (billable) work: give the reservation back.
        "failed" if finished => refund(&mut tx, r).await?,
        _ => {} // uncertain: keep the reservation, never retry
    }
    tx.commit().await?;
    if r.coupon_id.is_some() {
        crate::coupons::kick(s);
    }
    if status != "failed" {
        log_estimate(s, r, (tin, tout, actual), f.why).await;
    }
    Ok(())
}

async fn log_estimate(
    s: &AppState,
    r: &RequestRow,
    usage: (Option<i64>, Option<i64>, Option<i64>),
    why: Option<&'static str>,
) {
    if r.unit == "token" {
        let limits = ceilings(r);
        let pv = r
            .price_version
            .clone()
            .unwrap_or_else(pricing::price_version);
        crate::records::estimate_done(
            s,
            &r.billing_vendor,
            r.upstream_model.as_deref().unwrap_or(&r.model),
            crate::keys::provider(&r.vendor)
                .and_then(|p| p.path)
                .unwrap_or(""),
            r.payload.len() as i64,
            (limits.map(|v| v.0), limits.map(|v| v.1), r.estimated_micro),
            usage,
            why,
            &pv,
        )
        .await;
    }
}

/// The token ceilings the estimate was built from, recomputed from the stored (already normalized) payload.
fn ceilings(r: &RequestRow) -> Option<(i64, i64)> {
    let mut v: Value = serde_json::from_str(&r.payload).ok()?;
    let c = if pricing::responses_shape(&r.vendor) {
        pricing::validate_responses(&mut v, true)
    } else {
        pricing::validate(&r.vendor, &mut v, true)
    };
    c.ok().map(|c| (c.in_tokens, c.max_tokens))
}

/// `r.vendor` is the protocol the app spoke (and the response shape); `r.billing_vendor` decides the host and key.
async fn call_upstream(s: &AppState, r: &RequestRow, key: &str) -> Up {
    if r.vendor == "elevenlabs" {
        return call_tts(s, r, key).await;
    }
    let billing = crate::keys::provider(&r.billing_vendor).unwrap_or(&crate::keys::PROVIDERS[1]);
    let url = match (billing.id, r.vendor.as_str()) {
        ("openrouter", "anthropic") => OPENROUTER_MESSAGES_URL, // native Anthropic Messages on OpenRouter: no conversion
        _ => match billing.upstream {
            Some(u) => u,
            None => return Up::NotSent(format!("{} has no proxy", billing.id)), // nothing was sent
        },
    };
    // routed: only the model is rewritten (exact mapped slug); everything else is the reviewed payload
    let payload = match &r.upstream_model {
        None => r.payload.clone(),
        Some(slug) => match serde_json::from_str::<Value>(&r.payload) {
            Ok(mut v) => {
                v["model"] = slug.clone().into();
                v.to_string()
            }
            Err(e) => return Up::NotSent(e.to_string()), // nothing was sent
        },
    };
    // a failed lookup sends nothing: the transport must be known before anything leaves the server
    match s.mock_transport(&r.user_id).await {
        Ok(true) => return mock(&r.vendor, &payload, key, url),
        Ok(false) => {}
        Err(e) => return Up::NotSent(crate::db_reason(&e)),
    }
    let req = if r.billing_vendor == "openrouter" {
        let b = s
            .http
            .post(url)
            .header("authorization", format!("Bearer {key}"))
            .header("x-title", "Keyala");
        if r.vendor == "anthropic" {
            b.header("anthropic-version", "2023-06-01")
        } else {
            b
        }
    } else {
        crate::keys::with_auth(s.http.post(url), billing.auth, key)
    };
    match req
        .header("content-type", "application/json")
        .body(payload)
        .send()
        .await
    {
        // connect errors mean the request never left; anything else may have been processed.
        Err(e) if e.is_connect() => Up::NotSent(e.without_url().to_string()),
        Err(e) => unknown(e),
        Ok(resp) => {
            let code = resp.status().as_u16();
            let rid = upstream_id(resp.headers());
            match resp.text().await {
                Ok(b) => Up::Done(code, b, rid),
                Err(e) => Up::Unknown("response_cut", e.without_url().to_string()),
            }
        }
    }
}

/// Fake vendor with realistic shapes and `usage`. A message containing KEYALA_MOCK_FAIL gets a 500.
fn mock(vendor: &str, payload: &str, key: &str, url: &str) -> Up {
    if payload.contains("KEYALA_MOCK_FAIL") {
        return Up::Done(
            500,
            json!({"error": {"type": "server_error", "message": "mock upstream failure"}})
                .to_string(),
            Some("req_mock_failure".into()),
        );
    }
    let model = serde_json::from_str::<Value>(payload)
        .ok()
        .and_then(|v| v["model"].as_str().map(String::from))
        .unwrap_or_default();
    // worst case on purpose: 1 token per payload byte (the reservation ceiling must still cover it)
    let (inp, out) = (payload.len() as i64, 12);
    let text = "Hello from the Keyala mock vendor.";
    let last4: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let mut v = if pricing::responses_shape(vendor) {
        json!({"id": "resp_mock", "object": "response", "created_at": 0, "model": model, "status": "completed",
               "output": [{"type": "message", "role": "assistant", "status": "completed",
                           "content": [{"type": "output_text", "text": text, "annotations": []}]}],
               "store": false,
               "usage": {"input_tokens": inp, "output_tokens": out, "output_tokens_details": {"reasoning_tokens": 0},
                         "total_tokens": inp + out,
                         "cost_in_usd_ticks": (inp * 1_250_000 + out * 2_500_000) * 10}})
    } else if pricing::openai_shape(vendor) {
        json!({"id": "chatcmpl-mock", "object": "chat.completion", "created": 0, "model": model,
               "choices": [{"index": 0, "message": {"role": "assistant", "content": text}, "finish_reason": "stop"}],
               "usage": {"prompt_tokens": inp, "completion_tokens": out, "total_tokens": inp + out}})
    } else {
        json!({"id": "msg_mock", "type": "message", "role": "assistant", "model": model,
               "content": [{"type": "text", "text": text}], "stop_reason": "end_turn", "stop_sequence": null,
               "usage": {"input_tokens": inp, "output_tokens": out}})
    };
    if payload.contains("KEYALA_MOCK_NOUSAGE") {
        v.as_object_mut().unwrap().remove("usage");
    }
    v["mock_key_last4"] = last4.into(); // mock mode only: lets tests see which key was used
    v["mock_url"] = url.into(); // mock mode only: which fixed upstream URL would have been called
    Up::Done(200, v.to_string(), Some("req_mock_0001".into()))
}

fn audio_aad(user: &str, request: &str) -> String {
    format!("{user}|{request}|audio")
}

/// Text-to-speech: the reviewed body to the fixed voice URL frozen at submission; the answer is audio, read capped.
async fn call_tts(s: &AppState, r: &RequestRow, key: &str) -> Up {
    let Some(url) = tts_url(&r.endpoint) else {
        return Up::NotSent("not a text-to-speech request".into()); // nothing was sent
    };
    match s.mock_transport(&r.user_id).await {
        Ok(true) => {
            return if r.payload.contains("KEYALA_MOCK_FAIL") {
                Up::Done(
                    500,
                    json!({"detail": {"status": "mock_failure"}}).to_string(),
                    None,
                )
            } else if r.payload.contains("KEYALA_MOCK_CUT") {
                Up::Unknown("response_cut", "audio larger than 10 MB or cut off".into())
            } else {
                Up::Audio(
                    format!("ID3 keyala mock audio {url}").into_bytes(),
                    "audio/mpeg".into(),
                )
            };
        }
        Ok(false) => {}
        Err(e) => return Up::NotSent(crate::db_reason(&e)),
    }
    let req = crate::keys::with_auth(s.http.post(&url), crate::keys::Auth::XiApiKey, key)
        .header("content-type", "application/json")
        .header("accept", "audio/mpeg")
        .body(r.payload.clone());
    match req.send().await {
        Err(e) if e.is_connect() => Up::NotSent(e.without_url().to_string()),
        Err(e) => unknown(e),
        Ok(resp) if resp.status().is_success() => {
            let ct = resp
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .filter(|v| v.starts_with("audio/"))
                .unwrap_or("audio/mpeg")
                .to_string();
            // too large or cut off after the provider did the (billed) work: outcome unknown, never retried
            match crate::usage_connections::read_capped_n(resp, AUDIO_MAX_BYTES).await {
                Some(b) => Up::Audio(b, ct),
                None => Up::Unknown("response_cut", "audio larger than 10 MB or cut off".into()),
            }
        }
        Ok(resp) => {
            let code = resp.status().as_u16();
            let rid = upstream_id(resp.headers());
            match resp.text().await {
                Ok(b) => Up::Done(code, b, rid),
                Err(e) => Up::Unknown("response_cut", e.without_url().to_string()),
            }
        }
    }
}

/// Removes audio past its 24 hours. Run by the sweeper, and once at startup.
pub async fn purge_audio(s: &AppState) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query("DELETE FROM request_audio WHERE expires_at<=?")
        .bind(now())
        .execute(&s.db)
        .await?
        .rows_affected())
}

/// The audio of request `id`, if `owner` (a grant id, or a user id for the phone) may read it.
async fn audio_response(
    s: &AppState,
    id: &str,
    by_grant: Option<&str>,
    by_user: Option<&str>,
) -> R<Response> {
    let row: Option<(String, Vec<u8>, Vec<u8>, String)> = sqlx::query_as(
        "SELECT user_id, ciphertext, nonce, content_type FROM request_audio WHERE request_id=?1 AND expires_at>?2 \
         AND (?3 IS NULL OR grant_id=?3) AND (?4 IS NULL OR user_id=?4)",
    )
    .bind(id)
    .bind(now())
    .bind(by_grant)
    .bind(by_user)
    .fetch_optional(&s.db)
    .await?;
    let Some((user, ct, nonce, content_type)) = row else {
        // a TTS result that is gone (acked or past its 24 h) is 410 and is never generated again; anything else 404
        let done: bool = sqlx::query_scalar(
            "SELECT COUNT(*)>0 FROM requests WHERE id=?1 AND vendor='elevenlabs' AND status='completed' \
             AND (?2 IS NULL OR grant_id=?2) AND (?3 IS NULL OR user_id=?3)",
        )
        .bind(id)
        .bind(by_grant)
        .bind(by_user)
        .fetch_one(&s.db)
        .await?;
        return Err(if done {
            api(410, "audio_expired", "this audio was already acknowledged or is past its 24 hours; it is not generated again")
        } else {
            api(404, "not_found", "audio not found")
        });
    };
    let dek = user_dek(s, &user).await?;
    let bytes = decrypt_bytes(&dek, &audio_aad(&user, id), &ct, &nonce)
        .ok_or_else(|| api(503, "data_key_unreadable", "this audio cannot be decrypted"))?;
    let mut resp = bytes.into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).unwrap_or(HeaderValue::from_static("audio/mpeg")),
    );
    Ok(resp)
}

/// `GET /v1/requests/{id}/audio`: the calling grant downloads its audio (does not delete it).
pub async fn grant_audio(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Response> {
    let g = auth_grant(&s, &h, false).await?;
    audio_response(&s, &id, Some(&g.id), None).await
}

/// `GET /v1/me/requests/{id}/audio`: the owner plays it on the phone. Read-only: never an ack, never deletes.
pub async fn my_audio(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Response> {
    let u = auth_level(&s, &h, READ).await?;
    audio_response(&s, &id, None, Some(&u)).await
}

/// `POST /v1/requests/{id}/audio/ack`: the calling grant has the audio; it is deleted now. Repeats are harmless.
pub async fn ack_audio(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    let g = auth_grant(&s, &h, false).await?;
    let mine: bool =
        sqlx::query_scalar("SELECT COUNT(*)>0 FROM requests WHERE id=? AND grant_id=?")
            .bind(&id)
            .bind(&g.id)
            .fetch_one(&s.db)
            .await?;
    if !mine {
        return Err(api(404, "not_found", "request not found"));
    }
    let deleted = sqlx::query("DELETE FROM request_audio WHERE request_id=? AND grant_id=?")
        .bind(&id)
        .bind(&g.id)
        .execute(&s.db)
        .await?
        .rows_affected()
        == 1;
    Ok(Json(json!({"request_id": id, "deleted": deleted})))
}
