//! The staging sample account. Render's free plan wipes staging whenever it restarts, which also wipes every
//! tester's data. `KEYALA_MOCK_LOGIN` (only accepted on staging or a local host, see `mock_host_ok`) gives staging one
//! account that is always there: `{username}@mock.invalid`, signed in through `POST /v1/auth/password`.
//!
//! * Its `users.transport` is `mock` (migration 0025). Key checks, usage syncs, OAuth exchanges and proxy calls of
//!   this account are answered by the built-in mock (`AppState::mock_transport`); every other account keeps the real
//!   transport. The column is written only here, when the row is created, and a trigger refuses any later change, so
//!   unsetting the env var later does not make the account live.
//! * At every start the account's data is deleted and regenerated in ONE transaction: three `[Mock]` keys, three
//!   `[Mock]` apps with an ask, a count and a revoked grant, about 30 days of history of every status, and two usage
//!   connections with a snapshot, plus one pending `ask` request to approve from the phone. Ids are fixed and scoped to the
//!   configured username (`scope`), so a restart (database kept) and a fresh database give the same rows, and an account
//!   left behind by an earlier username (it stays `mock`, untouched) can never collide with the current one.
//!   Only rows owned by this account are touched; no other account is read or written.
//! * Nothing here can reach a provider, a phone or a mailbox: no approved or sending request is written (the startup
//!   resume would send it; the one pending request waits for the phone owner), no app secret or grant token exists (the app secrets are random and discarded, grants
//!   have no token), nothing is pushed or emailed, and the key texts are fake.
use crate::keys::{endpoint, last4, KeyCheck};
use crate::*;

/// The configured sample login, but only on a host where it may exist. Production never qualifies.
pub fn enabled(cfg: &Config) -> Option<&(String, [u8; 32])> {
    cfg.mock_login
        .as_ref()
        .filter(|_| mock_host_ok(&cfg.public_url))
}

fn email_of(username: &str) -> String {
    format!("{username}@mock.invalid")
}

/// (id, email) of the sample account when sign-in may use it: a mock-transport row no Apple or Google identity
/// owns. A missing row (deleted while the server ran) is created again, with its sample data.
pub async fn account(s: &AppState, username: &str) -> R<Option<(String, String)>> {
    const Q: &str = "SELECT id, email FROM users WHERE email=? AND transport='mock' AND apple_sub IS NULL AND google_sub IS NULL";
    let email = email_of(username);
    if let Some(r) = sqlx::query_as(Q).bind(&email).fetch_optional(&s.db).await? {
        return Ok(Some(r));
    }
    seed(s).await?;
    Ok(sqlx::query_as(Q).bind(&email).fetch_optional(&s.db).await?)
}

/// Short, stable tag of the configured username: every id below carries it, so two usernames never share a row id
/// (a rotated login leaves the old account and its rows behind, untouched).
fn scope(username: &str) -> String {
    hash_token(&format!("mock-scope|{username}"))[..10].to_string()
}
fn sid(scope: &str, kind: &str, name: &str) -> String {
    format!("{kind}_mock_{scope}_{name}")
}

/// (name, display name)
const APPS: [(&str, &str); 3] = [
    ("notes", "[Mock] Notes Assistant"),
    ("studio", "[Mock] Image Studio"),
    ("reader", "[Mock] Voice Reader"),
];

/// (name = vendor, display name, fake key text)
const KEYS: [(&str, &str, &str); 3] = [
    ("openai", "[Mock] OpenAI key", "sk-mock-keyala-sample-0001"),
    (
        "openrouter",
        "[Mock] OpenRouter key",
        "sk-or-v1-mock-keyala-sample-0002",
    ),
    (
        "elevenlabs",
        "[Mock] ElevenLabs key",
        "mock-elevenlabs-keyala-sample-0003",
    ),
];

/// (name, app, vendor, key, mode, remaining count, revoked)
type SeedGrant = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<i64>,
    bool,
);
const GRANTS: [SeedGrant; 3] = [
    ("notes", "notes", "openai", "openai", "ask", None, false),
    (
        "studio",
        "studio",
        "openrouter",
        "openrouter",
        "count",
        Some(5),
        false,
    ),
    ("reader", "reader", "openai", "openai", "ask", None, true),
];

const HISTORY: usize = 36;

/// One sample request, computed before anything is written so the grants can carry matching totals.
struct Req {
    id: String,
    n: usize,
    grant: usize,
    status: &'static str,
    model: &'static str,
    endpoint: &'static str,
    estimated: i64,
    actual: Option<i64>,
    tokens: Option<(i64, i64)>,
    http: Option<i64>,
    age: i64,
}

/// Cost of `i` input and `o` output tokens, from the price table the server itself uses.
fn priced(vendor: &str, model: &str, i: i64, o: i64) -> i64 {
    crate::pricing::lookup(vendor, model).map_or(0, |m| {
        let (ip, op) = m.rates(i);
        crate::pricing::cost(i, ip) + crate::pricing::cost(o, op)
    })
}

fn requests(scope: &str) -> Vec<Req> {
    let mut v: Vec<Req> = (0..HISTORY)
        .map(|i| {
            let n = i as i64;
            let grant = i % 3;
            let vendor = GRANTS[grant].2;
            let (model, endpoint) = if vendor == "openrouter" {
                ("openai/gpt-4o-mini", "/v1/openrouter/chat/completions")
            } else {
                ("gpt-4o-mini", "/v1/openai/chat/completions")
            };
            let (inp, out) = (120 + (n * 37) % 400, 40 + (n * 53) % 260);
            let cost = priced(vendor, model, inp, out);
            let (status, estimated, actual, tokens, http) = match i % 12 {
                0..=5 => (
                    "completed",
                    cost + 800,
                    Some(cost),
                    Some((inp, out)),
                    Some(200),
                ),
                6 => ("completed", 1_500, None, None, Some(200)), // the provider sent no usage: unknown, not zero
                7 => ("completed", 900, Some(0), Some((0, 0)), Some(200)), // usage reported as zero
                8 => ("denied", 1_200, None, None, None),
                9 => ("failed", 1_100, None, None, Some(500)),
                10 => ("uncertain", 1_300, None, None, Some(504)),
                _ => ("expired", 1_000, None, None, None),
            };
            Req {
                id: format!("req_mock_{scope}_{i:02}"),
                n: i,
                grant,
                status,
                model,
                endpoint,
                estimated,
                actual,
                tokens,
                http,
                // the newest about a minute old, the oldest about 28 days: inside the 30-day content retention
                age: 90 + n * 70_000,
            }
        })
        .collect();
    // the one request still waiting for the phone: an ask grant, an estimate from the same table, sent only if the
    // phone owner approves it (and then answered by the mock)
    v.push(Req {
        id: format!("req_mock_{scope}_pending"),
        n: HISTORY,
        grant: 0,
        status: "pending",
        model: "gpt-4o-mini",
        endpoint: "/v1/openai/chat/completions",
        estimated: priced("openai", "gpt-4o-mini", 40, 200),
        actual: None,
        tokens: None,
        http: None,
        age: 30,
    });
    v
}

fn dispatched(status: &str) -> bool {
    matches!(status, "completed" | "failed" | "uncertain")
}

/// Resets and regenerates the sample account. Inert unless the login is configured for a host where it may exist.
pub async fn seed(s: &AppState) -> Result<(), sqlx::Error> {
    let Some((username, _)) = enabled(&s.cfg) else {
        if s.cfg.mock_login.is_some() {
            tracing::warn!("a sample login is configured for a host that is not staging or local: no sample account");
        }
        return Ok(());
    };
    let email = email_of(username);
    let scope = scope(username);
    // the row is created once, with its transport; an address that already belongs to something else is left alone
    sqlx::query(
        "INSERT OR IGNORE INTO users (id,email,created_at,transport) VALUES (?,?,?,'mock')",
    )
    .bind(new_id("usr"))
    .bind(&email)
    .bind(now())
    .execute(&s.db)
    .await?;
    let (uid, transport, federated): (String, String, bool) = sqlx::query_as(
        "SELECT id, transport, apple_sub IS NOT NULL OR google_sub IS NOT NULL FROM users WHERE email=?",
    )
    .bind(&email)
    .fetch_one(&s.db)
    .await?;
    if transport != "mock" || federated {
        tracing::error!(
            "the sample account address is taken by a real account: nothing was seeded"
        );
        return Ok(());
    }
    let dek = user_dek(s, &uid).await?; // before the write transaction: it may write the users row

    let mut tx = s.db.begin().await?;
    // reset: everything this account owns, whoever created it. Every statement is bound to this one user id.
    for q in [
        "DELETE FROM request_audio WHERE user_id=?1",
        "DELETE FROM requests WHERE user_id=?1",
        "DELETE FROM usage_snapshots WHERE user_id=?1",
        "DELETE FROM usage_connections WHERE user_id=?1",
        "DELETE FROM statements WHERE user_id=?1",
        "DELETE FROM statement_counters WHERE user_id=?1",
        "DELETE FROM connect_codes WHERE grant_id IN (SELECT id FROM grants WHERE user_id=?1)",
        "DELETE FROM grants WHERE user_id=?1",
        "DELETE FROM keys WHERE user_id=?1",
        "DELETE FROM enrollments WHERE user_id=?1",
        "DELETE FROM oauth_flows WHERE user_id=?1",
    ] {
        sqlx::query(q).bind(&uid).execute(&mut *tx).await?;
    }
    for (name, display) in APPS {
        // the secret is random and discarded: nobody can connect to, or call as, a sample app
        sqlx::query("INSERT INTO apps (id,name,secret_hash,created_at) VALUES (?,?,?,?) ON CONFLICT(id) DO UPDATE SET name=excluded.name")
            .bind(sid(&scope, "app", name)).bind(display).bind(hash_token(&new_token("keyala_app_"))).bind(now())
            .execute(&mut *tx).await?;
    }
    let created = after(-29 * 86_400);
    for (name, display, key) in KEYS {
        let id = sid(&scope, "key", name);
        let (ct, nonce) = encrypt(&s.cfg.master_key, &key_aad(&uid, name, &id), key);
        let chk = KeyCheck::issued(name);
        sqlx::query("INSERT INTO keys (id,user_id,vendor,name,purpose,project,last4,ciphertext,nonce,check_result,check_endpoint,checked_at,created_at,updated_at,secret_updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13,?13)")
            .bind(&id).bind(&uid).bind(name).bind(display)
            .bind("[Mock] sample data, no real provider is called").bind("[Mock] Sample")
            .bind(last4(key)).bind(ct).bind(nonce).bind(chk.result).bind(endpoint(name)).bind(&chk.at).bind(&created)
            .execute(&mut *tx).await?;
    }
    let reqs = requests(&scope);
    for (gi, (name, app, vendor, key, mode, count, revoked)) in GRANTS.iter().enumerate() {
        let used: Vec<&Req> = reqs
            .iter()
            .filter(|r| r.grant == gi && dispatched(r.status))
            .collect();
        let spent: i64 = used.iter().map(|r| r.actual.unwrap_or(r.estimated)).sum();
        let last = used.iter().map(|r| r.age).min().map(|a| after(-a));
        sqlx::query("INSERT INTO grants (id,user_id,app_id,vendor,mode,remaining_count,created_at,last_used_at,spent_micro,request_count,revoked_at,key_id,kind) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,'app')")
            .bind(sid(&scope, "grt", name)).bind(&uid).bind(sid(&scope, "app", app)).bind(vendor).bind(mode).bind(count).bind(&created).bind(last)
            .bind(spent).bind(used.len() as i64).bind(revoked.then(|| after(-2 * 86_400))).bind(sid(&scope, "key", key))
            .execute(&mut *tx).await?;
    }
    for r in &reqs {
        let (gname, app, vendor, key, ..) = GRANTS[r.grant];
        let (grant_id, app_id, key_id) = (
            sid(&scope, "grt", gname),
            sid(&scope, "app", app),
            sid(&scope, "key", key),
        );
        let (id, ts) = (&r.id, |secs: i64| after(-(r.age - secs)));
        let prompt = if r.status == "pending" {
            "[Mock] Please approve this sample request".to_string()
        } else {
            format!("[Mock] sample prompt {:02}", r.n)
        };
        let payload = json!({"model": r.model, "messages": [{"role": "user", "content": prompt}], "max_tokens": 200});
        let response = match r.status {
            "completed" => {
                let mut v = json!({"id": format!("chatcmpl-{id}"), "object": "chat.completion", "model": r.model,
                    "choices": [{"index": 0, "message": {"role": "assistant", "content": "[Mock] sample answer"}, "finish_reason": "stop"}]});
                if let Some((i, o)) = r.tokens {
                    v["usage"] = json!({"prompt_tokens": i, "completion_tokens": o, "total_tokens": i + o});
                }
                Some(v.to_string())
            }
            "failed" => Some(json!({"error": {"type": "server_error", "message": "[Mock] sample upstream failure"}}).to_string()),
            "uncertain" => Some(json!({"error": {"type": "keyala_uncertain", "message": "[Mock] sample: the call may or may not have completed"}}).to_string()),
            _ => None,
        };
        let sent = dispatched(r.status);
        let pending = r.status == "pending";
        sqlx::query("INSERT INTO requests (id,grant_id,user_id,app_id,vendor,model,endpoint,status,estimated_micro,actual_micro,payload,response,http_status,created_at,decided_at,completed_at,expires_at,input_tokens,output_tokens,key_id,key_version) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(&grant_id).bind(&uid).bind(&app_id).bind(vendor).bind(r.model).bind(r.endpoint).bind(r.status)
            .bind(r.estimated).bind(r.actual)
            .bind(seal_text(&dek, id, "payload", &payload.to_string()))
            .bind(response.map(|b| seal_text(&dek, id, "response", &b)))
            .bind(r.http)
            .bind(ts(0))
            .bind((r.status != "expired" && !pending).then(|| ts(20)))
            .bind(sent.then(|| ts(35)))
            // a waiting request stays open for an hour from this start; history rows were long closed
            .bind(if pending { after(3600) } else { ts(600) })
            .bind(r.tokens.map(|t| t.0)).bind(r.tokens.map(|t| t.1))
            .bind(sent.then_some(&key_id)).bind(sent.then_some(1i64))
            .execute(&mut *tx).await?;
    }
    let synced = now();
    // (name = vendor, unit, used, limit, reset, source)
    let usage = [
        ("openrouter", "usd", 1.5, 10.0, None, "openrouter:key"),
        (
            "elevenlabs",
            "characters",
            1200.0,
            10000.0,
            Some(after(20 * 86_400)),
            "elevenlabs:subscription",
        ),
    ];
    for (name, unit, used, limit, reset, source) in usage {
        let (conn, snap) = (sid(&scope, "uc", name), sid(&scope, "snap", name));
        // never synced by a tap yet (last_sync_at stays empty), so the first sync is not held back by the 60 s gap
        sqlx::query("INSERT INTO usage_connections (id,user_id,key_id,vendor,created_at) VALUES (?,?,?,?,?)")
            .bind(&conn).bind(&uid).bind(sid(&scope, "key", name)).bind(name).bind(&created)
            .execute(&mut *tx).await?;
        let body = json!({"synced_at": synced, "period_start": null, "period_end": reset, "unit": unit,
                          "used": used, "limit": limit, "remaining": limit - used, "reset_at": reset, "source": source});
        let (ct, nonce) = encrypt(&dek, &format!("usc|{conn}|{snap}"), &body.to_string());
        sqlx::query("INSERT INTO usage_snapshots (connection_id,snapshot_id,user_id,key_version,synced_at,content,nonce) VALUES (?,?,?,1,?,?,?)")
            .bind(&conn).bind(&snap).bind(&uid).bind(&synced).bind(ct).bind(nonce)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    tracing::info!("sample account ready");
    Ok(())
}
