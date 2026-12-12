//! The staging sample account. Render's free plan wipes staging whenever it restarts, which also wipes every
//! tester's data. `KEYALA_MOCK_LOGIN` (only accepted on staging or a local host, see `mock_host_ok`) gives staging one
//! account that is always there: `{username}@mock.invalid`, signed in through `POST /v1/auth/password`.
//!
//! * Its `users.transport` is `mock` (migration 0025). Key checks, usage syncs, OAuth exchanges and proxy calls of
//!   this account are answered by the built-in mock (`AppState::mock_transport`); every other account keeps the real
//!   transport. The column is written only here, when the row is created, and a trigger refuses any later change, so
//!   unsetting the env var later does not make the account live.
//! * Sample data is versioned per account (`users.mock_fixtures`, migration 0028; `FIXTURE_VERSION` below). An account
//!   below the current version gets what is missing, once, in ONE transaction, with `INSERT OR IGNORE` and no delete:
//!   a new account gets everything, an account that holds the original data (version 0: it was rebuilt on every start)
//!   gets the newer fixtures next to it, and anything its owner added, changed or removed since is left alone. At the
//!   current version a start does nothing, so the changes made on staging's persistent disk (claimed coupons, approved
//!   requests, edits) survive restarts. Nothing resets the account any more; delete it (Settings) and sign in again
//!   for a fresh copy. A pending request that nobody approved within its hour is simply expired for good.
//!   * v1: three `[Mock]` keys, three `[Mock]` apps with an ask, a count and a revoked grant, about 30 days of history
//!     of every status, two usage connections with a snapshot, and one pending `ask` request to approve from the phone.
//!   * v2: three `[Mock]` Plaza listings (the account's own apps, approved, pointing at the published examples against
//!     staging) and four `[Mock]` coupon batches funded with sample money (`coupon_batches.funding = 'mock'`): one with
//!     an unclaimed code, one with an active coupon that has history and a pending request, one expired, one revoked.
//!
//!   Ids are fixed and scoped, so a fresh database gives the same v1 rows and an account left behind by an earlier
//!   username (it stays `mock`, untouched) can never collide with the current one. v1 ids carry the username; v2 ids
//!   carry a hash of the username AND the account id (`scope2`), so an account that was deleted and is created again
//!   gets new fixtures beside what the old one left (orphaned batches, unlisted apps, other accounts' coupons and
//!   grants) and nothing is ever deleted to make room. Only rows owned by this account and rows under its own
//!   fixture ids are written; no other account is read or written.
//! * Nothing here can reach a provider, a phone or a mailbox: no approved or sending request is written (the startup
//!   resume would send it; the pending requests wait for the phone owner and are answered by the mock), no app secret or
//!   grant token exists (the app secrets are random and discarded, grants have no token), nothing is pushed or emailed,
//!   and every key text is fake. Sample coupons are funded by `funding = 'mock'` batches only the seed creates; the
//!   claim, the connect and the send of a call all refuse a batch whose funding differs from the account's transport.
use crate::keys::{endpoint, last4, KeyCheck};
use crate::*;

/// Sample data version the seed brings an account to. 1 = the original data, 2 = plus Plaza and coupon fixtures.
const FIXTURE_VERSION: i64 = 2;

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
/// Scope of the v2 fixtures: the username AND the immutable account id, so a deleted and recreated account gets new ids
/// and never touches what the old one left behind (orphaned batches and listings, other accounts' coupons and grants).
fn scope2(username: &str, uid: &str) -> String {
    hash_token(&format!("mock-scope2|{username}|{uid}"))[..10].to_string()
}
/// The shareable code of a sample batch: `KC-` and 22 base64url characters, fixed per username and batch.
fn code_of(scope: &str, name: &str) -> String {
    format!(
        "KC-{}",
        &hash_token(&format!("mock-coupon|{scope}|{name}"))[..22]
    )
}

/// (name, display name)
const APPS: [(&str, &str); 3] = [
    ("notes", "[Mock] Notes Assistant"),
    ("studio", "[Mock] Image Studio"),
    ("reader", "[Mock] Voice Reader"),
];

/// (name, display name, example page): the three Plaza listings, owned by the sample account and approved without a
/// reviewer (it is owner-authorized sample data, written only on staging or a local host). They are also the apps the
/// sample coupons belong to. Each registers the browser origins the published examples run on, so a page can connect
/// to it with no secret (`POST /v1/connect` with `app_id`).
const PLAZA: [(&str, &str, &str); 3] = [
    ("resume", "[Mock] Resume Tailor", "resume-tailor"),
    ("cards", "[Mock] Flashcards", "flashcards"),
    ("reflect", "[Mock] Daily Reflection", "daily-reflection"),
];
const ORIGINS: [&str; 2] = ["https://keyala.io", "https://iamjoseph331.github.io"];

/// The listing's homepage: the published example against the staging backend and THIS fixture app. The examples
/// only honour `app` on localhost today (a published page connects its own app id), so off localhost the parameter is
/// ignored until the examples read it for `server=staging`; the listing is still a real page, never a dead link.
fn homepage(app_id: &str, page: &str) -> String {
    format!("https://keyala.io/examples/{page}/?server=staging&app={app_id}")
}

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
    prompt: String,
    grant: String,
    app: String,
    vendor: &'static str,
    /// the user's own key that paid for it; None for a coupon call (the batch's key does)
    key: Option<String>,
    coupon: Option<String>,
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
            let (gname, app, vendor, key, ..) = GRANTS[i % 3];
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
                prompt: format!("[Mock] sample prompt {i:02}"),
                grant: sid(scope, "grt", gname),
                app: sid(scope, "app", app),
                vendor,
                key: Some(sid(scope, "key", key)),
                coupon: None,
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
        prompt: "[Mock] Please approve this sample request".into(),
        grant: sid(scope, "grt", GRANTS[0].0),
        app: sid(scope, "app", GRANTS[0].1),
        vendor: "openai",
        key: Some(sid(scope, "key", GRANTS[0].3)),
        coupon: None,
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

// ---------- v2: coupons ----------

/// How the sample account's coupon of a batch stands.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// open and spendable
    Open,
    /// past its expiry: closed two days ago, its unused balance returned to the batch
    Expired,
    /// the batch was revoked a day ago: key wiped, coupon closed, unused balance returned
    Revoked,
}

/// (days ago the sample account claimed it, its settled calls), a call being (input tokens, output tokens, age in seconds)
type Claimed = (i64, &'static [(i64, i64, i64)]);
/// A sample coupon batch. `claimed` None = the code is unclaimed.
struct Cb {
    name: &'static str,
    app: &'static str,
    vendor: &'static str,
    model: &'static str,
    total: i64,
    validity_days: i64,
    deadline_days: i64,
    claimed: Option<Claimed>,
    end: End,
    /// one more call waiting for the phone, held against the coupon only when it is approved
    pending: bool,
}
/// Every sample coupon is worth $0.25; the issuer's batches hold several times that.
const PER_COUPON: i64 = 250_000;
const BATCHES: [Cb; 4] = [
    // an unclaimed code: the account can claim it (claim deadline far away, so it does not age out)
    Cb {
        name: "open",
        app: "resume",
        vendor: "openai",
        model: "gpt-4o-mini",
        total: 5_000_000,
        validity_days: 90,
        deadline_days: 365,
        claimed: None,
        end: End::Open,
        pending: false,
    },
    // an active coupon with history, and one call waiting for approval
    Cb {
        name: "live",
        app: "resume",
        vendor: "openai",
        model: "gpt-4o-mini",
        total: 5_000_000,
        validity_days: 90,
        deadline_days: 365,
        claimed: Some((3, &[(6_000, 3_000, 2 * 86_400), (4_200, 1_800, 86_400)])),
        end: End::Open,
        pending: true,
    },
    // expired: claimed nine days ago for seven
    Cb {
        name: "lapsed",
        app: "cards",
        vendor: "openai",
        model: "gpt-4o-mini",
        total: 2_000_000,
        validity_days: 7,
        deadline_days: -1,
        claimed: Some((9, &[(5_200, 2_400, 6 * 86_400)])),
        end: End::Expired,
        pending: false,
    },
    // revoked by its issuer
    Cb {
        name: "pulled",
        app: "reflect",
        vendor: "openrouter",
        model: "openai/gpt-4o-mini",
        total: 2_000_000,
        validity_days: 30,
        deadline_days: 10,
        claimed: Some((5, &[(3_000, 1_500, 3 * 86_400)])),
        end: End::Revoked,
        pending: false,
    },
];

fn plaza_app(scope: &str, name: &str) -> String {
    sid(scope, "app", name)
}
fn chat_endpoint(vendor: &str) -> &'static str {
    if vendor == "openrouter" {
        "/v1/openrouter/chat/completions"
    } else {
        "/v1/openai/chat/completions"
    }
}

/// The coupons of the account have no key of its own: their calls are paid from the batch.
#[allow(clippy::too_many_arguments)]
async fn ledger_row(
    tx: &mut sqlx::SqliteConnection,
    batch: &str,
    coupon: &str,
    request: Option<&str>,
    model: Option<&str>,
    kind: &str,
    micro: i64,
    ukey: String,
    secs_ago: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT OR IGNORE INTO coupon_ledger (batch_id,coupon_id,request_id,model,kind,micro,ukey,created_at) VALUES (?,?,?,?,?,?,?,?)")
        .bind(batch).bind(coupon).bind(request).bind(model).bind(kind).bind(micro).bind(ukey).bind(after(-secs_ago))
        .execute(&mut *tx).await?;
    Ok(())
}

/// The Plaza apps and the coupon batches, coupons, ledger and coupon grants of the sample account. Returns the coupon
/// calls (inserted with the other requests, after their grants exist).
async fn coupon_fixtures(
    s: &AppState,
    tx: &mut sqlx::SqliteConnection,
    uid: &str,
    scope: &str,
) -> Result<Vec<Req>, sqlx::Error> {
    for (name, display, page) in PLAZA {
        // the secret is random and discarded: nobody can call as a sample app (browsers connect by origin instead)
        let id = plaza_app(scope, name);
        sqlx::query("INSERT OR IGNORE INTO apps (id,name,homepage,secret_hash,created_at,owner_user_id,plaza_status,plaza_at,allowed_origins) VALUES (?,?,?,?,?,?,'approved',?,?)")
            .bind(&id).bind(display).bind(homepage(&id, page)).bind(hash_token(&new_token("keyala_app_")))
            .bind(after(-29 * 86_400)).bind(uid).bind(after(-2 * 86_400)).bind(json!(ORIGINS).to_string())
            .execute(&mut *tx).await?;
    }
    let mut reqs = vec![];
    for b in &BATCHES {
        let (batch, app) = (sid(scope, "cpb", b.name), plaza_app(scope, b.app));
        let key = format!("sk-mock-keyala-coupon-{}", b.name);
        let (ct, nonce) = encrypt(&s.cfg.master_key, &batch_key_aad(&batch, b.vendor), &key);
        let calls: Vec<(i64, i64, i64)> = b.claimed.map_or(vec![], |(_, c)| c.to_vec());
        let costs: Vec<i64> = calls
            .iter()
            .map(|&(i, o, _)| priced(b.vendor, b.model, i, o))
            .collect();
        let spent: i64 = costs.iter().sum();
        let (claimed_ago, closed_ago) = match (b.claimed, b.end) {
            (Some((d, _)), End::Open) => (d * 86_400, None),
            (Some((d, _)), End::Expired) => (d * 86_400, Some(2 * 86_400)),
            (Some((d, _)), End::Revoked) => (d * 86_400, Some(86_400)),
            (None, _) => (0, None),
        };
        // the budget: one coupon's worth is reserved while the coupon is open; a closed coupon returned its rest
        let available = match (b.claimed.is_some(), closed_ago) {
            (false, _) => b.total,
            (true, None) => b.total - PER_COUPON,
            (true, Some(_)) => b.total - spent,
        };
        let revoked = b.end == End::Revoked;
        sqlx::query("INSERT OR IGNORE INTO coupon_batches (id,code,app_id,owner_user_id,vendor,models,key_ct,key_nonce,key_last4,per_coupon_micro,total_micro,available_micro,spent_micro,validity_days,claim_deadline,created_at,revoked_at,funding) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,'mock')")
            .bind(&batch).bind(code_of(scope, b.name)).bind(&app).bind(uid).bind(b.vendor)
            .bind(json!([b.model]).to_string())
            .bind((!revoked).then_some(ct)).bind((!revoked).then_some(nonce)).bind(last4(&key))
            .bind(PER_COUPON).bind(b.total).bind(available).bind(spent).bind(b.validity_days)
            .bind(after(b.deadline_days * 86_400)).bind(after(-20 * 86_400))
            .bind(revoked.then(|| after(-closed_ago.unwrap_or(0))))
            .execute(&mut *tx).await?;
        let Some((_, _)) = b.claimed else { continue };
        let (coupon, grant) = (
            sid(scope, "cpn", b.name),
            sid(scope, "grt", &format!("cpn_{}", b.name)),
        );
        let closed = closed_ago.map(|a| after(-a));
        sqlx::query("INSERT OR IGNORE INTO coupons (id,batch_id,user_id,remaining_micro,held_micro,spent_micro,claimed_at,expires_at,closed_at) VALUES (?,?,?,?,0,?,?,?,?)")
            .bind(&coupon).bind(&batch).bind(uid)
            .bind(if closed.is_some() { 0 } else { PER_COUPON - spent }).bind(spent)
            .bind(after(-claimed_ago)).bind(after(-claimed_ago + b.validity_days * 86_400)).bind(&closed)
            .execute(&mut *tx).await?;
        ledger_row(
            tx,
            &batch,
            &coupon,
            None,
            None,
            "claim",
            PER_COUPON,
            format!("claim:{coupon}"),
            claimed_ago,
        )
        .await?;
        for (i, &(inp, out, age)) in calls.iter().enumerate() {
            let id = format!("req_mock_{scope}_cpn_{}_{i}", b.name);
            let est = costs[i] + 800;
            ledger_row(
                tx,
                &batch,
                &coupon,
                Some(&id),
                Some(b.model),
                "hold",
                est,
                format!("hold:{id}"),
                age - 20,
            )
            .await?;
            ledger_row(
                tx,
                &batch,
                &coupon,
                Some(&id),
                Some(b.model),
                "settle",
                costs[i],
                format!("close:{id}"),
                age - 35,
            )
            .await?;
            if i == 0 {
                ledger_row(
                    tx,
                    &batch,
                    &coupon,
                    None,
                    None,
                    "first_success",
                    0,
                    format!("first:{coupon}"),
                    age - 35,
                )
                .await?;
            }
            reqs.push(Req {
                id,
                prompt: format!("[Mock] sample coupon prompt {i}"),
                grant: grant.clone(),
                app: app.clone(),
                vendor: b.vendor,
                key: None,
                coupon: Some(coupon.clone()),
                status: "completed",
                model: b.model,
                endpoint: chat_endpoint(b.vendor),
                estimated: est,
                actual: Some(costs[i]),
                tokens: Some((inp, out)),
                http: Some(200),
                age,
            });
        }
        if let Some(a) = closed_ago {
            ledger_row(
                tx,
                &batch,
                &coupon,
                None,
                None,
                "return",
                PER_COUPON - spent,
                format!("return:{coupon}"),
                a,
            )
            .await?;
        }
        if b.pending {
            reqs.push(Req {
                id: format!("req_mock_{scope}_cpn_{}_pending", b.name),
                prompt: "[Mock] Please approve this sample coupon request".into(),
                grant: grant.clone(),
                app: app.clone(),
                vendor: b.vendor,
                key: None,
                coupon: Some(coupon.clone()),
                status: "pending",
                model: b.model,
                endpoint: chat_endpoint(b.vendor),
                estimated: priced(b.vendor, b.model, 40, 200),
                actual: None,
                tokens: None,
                http: None,
                age: 30,
            });
        }
        let used = reqs
            .iter()
            .filter(|r| r.grant == grant && dispatched(r.status))
            .count() as i64;
        let last = calls.iter().map(|c| c.2).min().map(|a| after(-a));
        // as in production, revoking a batch leaves the recipient's grant in place: its calls are refused instead
        sqlx::query("INSERT OR IGNORE INTO grants (id,user_id,app_id,vendor,mode,created_at,last_used_at,spent_micro,request_count,kind,coupon_id) VALUES (?,?,?,?,'ask',?,?,?,?,'app',?)")
            .bind(&grant).bind(uid).bind(&app).bind(b.vendor).bind(after(-claimed_ago)).bind(last).bind(spent).bind(used)
            .bind(&coupon)
            .execute(&mut *tx).await?;
    }
    Ok(reqs)
}

/// Brings the sample account up to `FIXTURE_VERSION`. Inert unless the login is configured for a host where it may
/// exist, and a no-op for an account that is already current (its changes are kept).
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
    .await?
    .rows_affected();
    let (uid, transport, federated, version): (String, String, bool, i64) = sqlx::query_as(
        "SELECT id, transport, apple_sub IS NOT NULL OR google_sub IS NOT NULL, mock_fixtures FROM users WHERE email=?",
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
    if version >= FIXTURE_VERSION {
        return Ok(()); // current: whatever the owner did since stays
    }
    let dek = user_dek(s, &uid).await?; // before the write transaction: it may write the users row

    let mut tx = s.db.begin().await?;
    for (name, display) in APPS {
        // the secret is random and discarded: nobody can connect to, or call as, a sample app
        sqlx::query("INSERT INTO apps (id,name,secret_hash,created_at) VALUES (?,?,?,?) ON CONFLICT(id) DO NOTHING")
            .bind(sid(&scope, "app", name)).bind(display).bind(hash_token(&new_token("keyala_app_"))).bind(now())
            .execute(&mut *tx).await?;
    }
    let created_at = after(-29 * 86_400);
    for (name, display, key) in KEYS {
        let id = sid(&scope, "key", name);
        let (ct, nonce) = encrypt(&s.cfg.master_key, &key_aad(&uid, name, &id), key);
        let chk = KeyCheck::issued(name);
        sqlx::query("INSERT OR IGNORE INTO keys (id,user_id,vendor,name,purpose,project,last4,ciphertext,nonce,check_result,check_endpoint,checked_at,created_at,updated_at,secret_updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13,?13)")
            .bind(&id).bind(&uid).bind(name).bind(display)
            .bind("[Mock] sample data, no real provider is called").bind("[Mock] Sample")
            .bind(last4(key)).bind(ct).bind(nonce).bind(chk.result).bind(endpoint(name)).bind(&chk.at).bind(&created_at)
            .execute(&mut *tx).await?;
    }
    let mut reqs = requests(&scope);
    for (name, app, vendor, key, mode, count, revoked) in GRANTS.iter() {
        let grant = sid(&scope, "grt", name);
        let used: Vec<&Req> = reqs
            .iter()
            .filter(|r| r.grant == grant && dispatched(r.status))
            .collect();
        let spent: i64 = used.iter().map(|r| r.actual.unwrap_or(r.estimated)).sum();
        let last = used.iter().map(|r| r.age).min().map(|a| after(-a));
        sqlx::query("INSERT OR IGNORE INTO grants (id,user_id,app_id,vendor,mode,remaining_count,created_at,last_used_at,spent_micro,request_count,revoked_at,key_id,kind) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,'app')")
            .bind(&grant).bind(&uid).bind(sid(&scope, "app", app)).bind(vendor).bind(mode).bind(count).bind(&created_at).bind(last)
            .bind(spent).bind(used.len() as i64).bind(revoked.then(|| after(-2 * 86_400))).bind(sid(&scope, "key", key))
            .execute(&mut *tx).await?;
    }
    reqs.extend(coupon_fixtures(s, &mut tx, &uid, &scope2(username, &uid)).await?);
    for r in &reqs {
        let id = &r.id;
        let ts = |secs: i64| after(-(r.age - secs));
        let payload = json!({"model": r.model, "messages": [{"role": "user", "content": r.prompt}], "max_tokens": 200});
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
        let key = r.key.as_ref().filter(|_| sent);
        sqlx::query("INSERT OR IGNORE INTO requests (id,grant_id,user_id,app_id,vendor,model,endpoint,status,estimated_micro,actual_micro,payload,response,http_status,created_at,decided_at,completed_at,expires_at,input_tokens,output_tokens,key_id,key_version,coupon_id) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(&r.grant).bind(&uid).bind(&r.app).bind(r.vendor).bind(r.model).bind(r.endpoint).bind(r.status)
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
            .bind(key).bind(key.map(|_| 1i64)).bind(&r.coupon)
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
        sqlx::query("INSERT OR IGNORE INTO usage_connections (id,user_id,key_id,vendor,created_at) VALUES (?,?,?,?,?)")
            .bind(&conn).bind(&uid).bind(sid(&scope, "key", name)).bind(name).bind(&created_at)
            .execute(&mut *tx).await?;
        let body = json!({"synced_at": synced, "period_start": null, "period_end": reset, "unit": unit,
                          "used": used, "limit": limit, "remaining": limit - used, "reset_at": reset, "source": source});
        let (ct, nonce) = encrypt(&dek, &format!("usc|{conn}|{snap}"), &body.to_string());
        sqlx::query("INSERT OR IGNORE INTO usage_snapshots (connection_id,snapshot_id,user_id,key_version,synced_at,content,nonce) VALUES (?,?,?,1,?,?,?)")
            .bind(&conn).bind(&snap).bind(&uid).bind(&synced).bind(ct).bind(nonce)
            .execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE users SET mock_fixtures=? WHERE id=? AND transport='mock'")
        .bind(FIXTURE_VERSION)
        .bind(&uid)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    tracing::info!("sample account ready (fixtures v{FIXTURE_VERSION})");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plaza_homepages_pass_the_listing_rules_and_name_the_fixture_app() {
        for (name, _, page) in PLAZA {
            let id = plaza_app("abc", name);
            let hp = homepage(&id, page);
            assert!(crate::plaza::homepage_ok(&hp), "{hp}");
            assert_eq!(
                hp,
                format!("https://keyala.io/examples/{page}/?server=staging&app={id}")
            );
        }
    }

    #[test]
    fn coupon_codes_have_the_public_shape_and_are_distinct() {
        let s = scope2("sample-qa", "usr_1");
        let codes: Vec<String> = BATCHES.iter().map(|b| code_of(&s, b.name)).collect();
        for c in &codes {
            assert!(crate::coupons::code_ok(c), "{c}");
        }
        assert_eq!(
            codes.len(),
            codes.iter().collect::<std::collections::HashSet<_>>().len()
        );
        assert_ne!(
            code_of(&s, "open"),
            code_of(&scope2("sample-qa", "usr_2"), "open")
        );
    }
}
