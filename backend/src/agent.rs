//! Keyala For Agents (thin slice): a local agent pairs without an app secret and gets a grant of kind `agent`.
//! It starts at ask and may be widened to count or budget like an app grant (never trust); it ends 24 h after
//! pairing whatever its policy says, and fixed per-call limits apply even to auto-approved calls
//! (docs/keyala-for-agents.md §8, §10, §11). Calls use the ordinary proxy routes.
use crate::routes::{limit_key, rate_limit, CODE_ALPHABET};
use crate::*;
use axum::extract::{ConnectInfo, Query, State};
use std::net::SocketAddr;

/// The built-in app every agent grant belongs to (migration 0023).
const AGENT_APP: &str = "app_local_agent";
/// Grant lifetime after the phone approves the pairing.
const TTL_SECS: i64 = 24 * 3600;
const MAX_PENDING: i64 = 3;
const SUBMITS: usize = 20;
const SUBMIT_WINDOW: u64 = 600;
/// Normalized request JSON (still readable in full on a phone).
const MAX_INPUT_BYTES: usize = 32 * 1024;
/// Per-call estimate ceiling, micro-USD. Normal calls stay far below it; it stops a mispriced model or setting.
const MAX_COST_MICRO: i64 = 500_000;

pub fn trust_not_allowed() -> ApiError {
    api(
        400,
        "trust_not_allowed",
        "an agent connection can use ask, count or budget, never trust",
    )
}

/// An agent grant takes the same policies as an app grant except `trust`. Its expiry is the end of the
/// connection: `secs` (None = TTL_SECS) after pairing (`end` None), then kept as is; a policy never moves it.
/// A connection longer than 24 h (Extended Access) stays at ask for its whole life.
pub fn fit(mut p: Policy, end: Option<&str>, secs: Option<i64>) -> R<Policy> {
    if p.mode == "trust" {
        return Err(trust_not_allowed());
    }
    let secs = secs.unwrap_or(TTL_SECS);
    if secs > TTL_SECS && p.mode != "ask" {
        return Err(api(
            400,
            "ask_only",
            "a connection longer than 24 hours asks for every call",
        ));
    }
    p.expires_at = Some(end.map_or_else(|| after(secs), str::to_string));
    Ok(p)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewAgentConnect {
    vendor: String,
    /// what the agent says it is ("Claude Code on mbp"), shown on the phone as self-reported
    client_label: String,
}

/// `POST /v1/agent/connect`: no auth (rate-limited per IP). The code is longer than an app's.
pub async fn connect(
    State(s): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    J(b): J<NewAgentConnect>,
) -> R<Json<Value>> {
    rate_limit(
        &s,
        peer,
        &headers,
        "agent_connect",
        20,
        600,
        "agent connect codes",
    )?;
    // OpenAI chat-completions shape only, so one adapter speaks to all of them. Never OpenRouter-routed.
    if !crate::keys::provider(&b.vendor).is_some_and(|p| p.agent) {
        return Err(bad(format!(
            "vendor must be {}",
            crate::keys::id_list(|p| p.agent)
        )));
    }
    let label = b.client_label.trim();
    if label.is_empty() || label.chars().count() > 60 || label.chars().any(char::is_control) {
        return Err(bad("client_label is required (max 60 characters)"));
    }
    let secret = new_token("keyala_cs_");
    let sp = policy_json("ask", None, None, None, &None).to_string();
    let expires = after(600);
    for _ in 0..5 {
        let code = format!(
            "KY-{}",
            (0..8)
                .map(|_| CODE_ALPHABET
                    [rand::Rng::gen_range(&mut rand::thread_rng(), 0..CODE_ALPHABET.len())]
                    as char)
                .collect::<String>()
        );
        let r = sqlx::query("INSERT OR IGNORE INTO connect_codes (code,app_id,vendor,suggested_policy,created_at,expires_at,secret_hash,kind,client_label) VALUES (?,?,?,?,?,?,?,'agent',?)")
            .bind(&code).bind(AGENT_APP).bind(&b.vendor).bind(&sp).bind(now()).bind(&expires).bind(hash_token(&secret)).bind(label)
            .execute(&s.db).await?;
        if r.rows_affected() == 1 {
            let url = format!("{}/connect/{code}", s.cfg.public_url);
            return Ok(Json(json!({"connect_code": code, "connect_url": url,
                "connect_qr_url": format!("{url}/qr.svg"), "expires_at": expires, "connect_secret": secret})));
        }
    }
    Err(api(500, "internal", "could not allocate a connect code"))
}

async fn agent_grant(s: &AppState, h: &HeaderMap) -> R<GrantRow> {
    let g = auth_grant(s, h, false).await?;
    if g.kind != "agent" {
        return Err(api(
            403,
            "not_agent_grant",
            "this route is for agent connections",
        ));
    }
    Ok(g)
}

/// `a***@example.com`: enough for the person at the terminal to recognise their account.
fn mask(email: &str) -> String {
    let (local, domain) = email.split_once('@').unwrap_or((email, ""));
    let first = local.chars().next().unwrap_or('*');
    if domain.is_empty() {
        format!("{first}***")
    } else {
        format!("{first}***@{domain}")
    }
}

/// `GET /v1/agent/grant`: what this grant is bound to, so the adapter can show it before saving the token.
/// Nothing secret.
pub async fn grant_info(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    let g = agent_grant(&s, &h).await?;
    let email: String = sqlx::query_scalar("SELECT email FROM users WHERE id=?")
        .bind(&g.user_id)
        .fetch_one(&s.db)
        .await?;
    let key: Option<(String, String, String, i64)> =
        sqlx::query_as("SELECT id, name, last4, key_version FROM keys WHERE id=? AND user_id=?")
            .bind(&g.key_id)
            .bind(&g.user_id)
            .fetch_optional(&s.db)
            .await?;
    let mock = s.mock_transport(&g.user_id).await?;
    let models: Vec<&str> = pricing::MODELS
        .iter()
        .filter(|m| m.vendor == g.vendor && (m.verified || mock))
        .map(|m| m.name)
        .collect();
    Ok(Json(json!({
        "grant_id": g.id, "vendor": g.vendor, "client_label": g.client_label,
        "account": mask(&email),
        "key": key.map(|(id, name, last4, v)| json!({"id": id, "name": name, "last4": last4, "key_version": v})),
        "models": models,
        "limits": {"max_pending": MAX_PENDING, "calls_per_10_min": SUBMITS, "max_input_bytes": MAX_INPUT_BYTES,
                   "max_estimated_usd": usd(MAX_COST_MICRO)},
        "expires_at": g.expires_at(),
    })))
}

/// `GET /v1/agent/requests?idempotency_key=…`: the request this grant made with that key, for an adapter whose
/// `202` was lost. 404 only means "not found now"; the adapter must not resubmit on its own.
pub async fn find_request(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> R<Json<Value>> {
    let g = agent_grant(&s, &h).await?;
    let k = q
        .get("idempotency_key")
        .ok_or_else(|| bad("idempotency_key is required"))?;
    let r: Option<(String, String, String)> = sqlx::query_as(
        "SELECT id, status, expires_at FROM requests WHERE grant_id=? AND idem_key=?",
    )
    .bind(&g.id)
    .bind(k)
    .fetch_optional(&s.db)
    .await?;
    let (id, status, exp) = r.ok_or_else(|| api(404, "not_found", "no request with this key"))?;
    Ok(Json(
        json!({"request_id": id, "status": status, "expires_at": exp}),
    ))
}

/// Before anything is stored: an agent call needs an Idempotency-Key, fits the input and cost ceilings, and stays
/// under the grant's submit rate. A repeat of an earlier call counts toward the rate too.
pub fn check_call(
    s: &AppState,
    grant: &str,
    h: &HeaderMap,
    payload: &Value,
    estimate_micro: i64,
) -> R<()> {
    if !h.contains_key("idempotency-key") {
        return Err(api(
            400,
            "idempotency_key_required",
            "agent calls need an Idempotency-Key header",
        ));
    }
    let bytes = serde_json::to_string(payload).map_or(usize::MAX, |b| b.len());
    if bytes > MAX_INPUT_BYTES {
        return Err(api(
            400,
            "input_too_large",
            format!("agent calls are limited to {MAX_INPUT_BYTES} bytes of request JSON"),
        ));
    }
    if estimate_micro > MAX_COST_MICRO {
        return Err(api(
            400,
            "cost_over_limit",
            format!(
                "this call is estimated above the US${:.2} limit for agent calls",
                usd(MAX_COST_MICRO)
            ),
        ));
    }
    limit_key(
        s,
        &format!("agent_submit:{grant}"),
        SUBMITS,
        SUBMIT_WINDOW,
        "calls for this agent connection",
    )
}

/// Inside the proxy's write transaction, before a new request is inserted.
pub async fn check_pending(tx: &mut SqliteConnection, grant: &str) -> R<()> {
    let n: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE grant_id=? AND status='pending'")
            .bind(grant)
            .fetch_one(&mut *tx)
            .await?;
    if n >= MAX_PENDING {
        return Err(api(
            429,
            "too_many_pending",
            format!("{MAX_PENDING} calls are already waiting for approval on the phone"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn mask_keeps_first_letter_and_domain() {
        assert_eq!(super::mask("alice@example.com"), "a***@example.com");
        assert_eq!(super::mask("qa-user"), "q***");
        assert_eq!(super::mask(""), "****");
    }
}
