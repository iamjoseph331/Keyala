//! The staging sample account (`KEYALA_MOCK_LOGIN`): an isolated mock-transport account whose sample data is rebuilt at
//! every start. No real provider, mail or push service is ever called: every outbound HTTP request of the server is
//! sent to a local trap (`HTTPS_PROXY`), and the tests count what arrives there.
use keyala_server::{build_state, mock_host_ok, router, user_hash, AppState, Config};
use reqwest::{redirect::Policy, Client};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Once,
    },
    time::Duration,
};

const USER: &str = "sample-qa";
const PW: &str = "pw-sample-long-random-1";
/// a local host: the only kind (besides staging) where the sample account may exist
const URL: &str = "http://localhost:8080";

// ---------- network trap ----------

static HITS: AtomicUsize = AtomicUsize::new(0);
static TRAP: Once = Once::new();
/// Tests that count trap hits (or make live attempts) run one at a time, so a count means one test.
static GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Every outbound request of every server in this binary goes to a local listener that only counts and hangs up.
/// Called before any server is built: the shared HTTP client reads the proxy variables when it is created.
fn trap() {
    TRAP.call_once(|| {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        for k in [
            "HTTP_PROXY",
            "http_proxy",
            "HTTPS_PROXY",
            "https_proxy",
            "ALL_PROXY",
            "all_proxy",
        ] {
            std::env::set_var(k, &url);
        }
        for k in ["NO_PROXY", "no_proxy"] {
            std::env::remove_var(k);
        }
        std::thread::spawn(move || {
            for s in l.incoming() {
                if s.is_ok() {
                    HITS.fetch_add(1, Ordering::SeqCst);
                }
            }
        });
    });
}
fn hits() -> usize {
    HITS.load(Ordering::SeqCst)
}

// ---------- harness ----------

fn tmpdb() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mk-mock-{}", keyala_server::rand_b64(8)));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("masterkey.db")
}

fn cfg(db: &Path, login: Option<(&str, &str)>, url: &str) -> Config {
    Config {
        database_url: format!("sqlite://{}?mode=rwc", db.display()),
        master_key: [7u8; 32],
        dev_login: true,
        vendor_mock: false,
        public_url: url.into(),
        prices_verified: false,
        agents: true,
        apple_bundle_id: "app.keyala.ios".into(),
        apple_team_id: "TEAMID".into(),
        apple_jwks_url: "http://127.0.0.1:1/none".into(),
        google_client_ids: vec![],
        google_jwks_url: "http://127.0.0.1:1/none".into(),
        passkey_rp_id: "localhost".into(),
        passkey_origins: vec!["https://localhost".into()],
        android_app: None,
        apns: None,
        fcm: None,
        public_apps: vec![],
        country_header: None,
        password_login: None,
        mock_login: login.map(|(u, p)| (u.to_string(), Sha256::digest(p.as_bytes()).into())),
        apple_signin_key: None,
        apple_auth_url: "http://127.0.0.1:1".into(),
        pause_upstream: false,
        backup_dir: None,
        backup_keep: 7,
        backup_interval: Duration::from_secs(86_400),
        min_free_mb: 0,
        resend_api_key: None,
        email_from: None,
        email_mock: false,
        plaza_enabled: false,
        plaza_reviewers: vec![],
        operators: vec![],
    }
}

async fn serve(cfg: Config) -> (String, AppState) {
    trap();
    let st = build_state(cfg).await.unwrap();
    let app = router(st.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>())
            .await
            .unwrap()
    });
    (base, st)
}

/// The test client talks to the local server directly and follows no redirect.
fn client() -> Client {
    Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .build()
        .unwrap()
}

async fn call(
    c: &Client,
    method: &str,
    url: String,
    tok: Option<&str>,
    body: Option<Value>,
) -> (u16, Value) {
    let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
    let mut r = c.request(m, url);
    if let Some(t) = tok {
        r = r.bearer_auth(t);
    }
    if let Some(b) = body {
        r = r.json(&b);
    }
    let resp = r.send().await.unwrap();
    (
        resp.status().as_u16(),
        resp.json().await.unwrap_or(Value::Null),
    )
}
async fn get(c: &Client, base: &str, p: &str, tok: &str) -> (u16, Value) {
    call(c, "GET", format!("{base}{p}"), Some(tok), None).await
}
async fn post(c: &Client, base: &str, p: &str, tok: &str, b: Value) -> (u16, Value) {
    call(c, "POST", format!("{base}{p}"), Some(tok), Some(b)).await
}
fn etype(v: &Value) -> &str {
    v["error"]["type"].as_str().unwrap_or("")
}

async fn password(c: &Client, base: &str, user: &str, pw: &str) -> (u16, Value) {
    call(
        c,
        "POST",
        format!("{base}/v1/auth/password"),
        None,
        Some(json!({"username": user, "password": pw})),
    )
    .await
}
async fn sample_session(c: &Client, base: &str) -> String {
    let (s, v) = password(c, base, USER, PW).await;
    assert_eq!(s, 200, "{v}");
    v["session_token"].as_str().unwrap().to_string()
}
async fn dev_session(c: &Client, base: &str, email: &str) -> String {
    let (s, v) = call(
        c,
        "POST",
        format!("{base}/v1/auth/dev"),
        None,
        Some(json!({"email": email})),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    v["session_token"].as_str().unwrap().to_string()
}

async fn n(st: &AppState, q: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(q)
        .fetch_one(&st.db)
        .await
        .unwrap()
}
async fn ids(st: &AppState, q: &str) -> Vec<String> {
    sqlx::query_scalar::<_, String>(q)
        .fetch_all(&st.db)
        .await
        .unwrap()
}

/// Every sample row of the mock account, as ids (the user id itself is random per database).
async fn snapshot(st: &AppState) -> Vec<Vec<String>> {
    let mu = "(SELECT id FROM users WHERE transport='mock')";
    let mut v = vec![];
    for t in ["keys", "grants", "requests", "usage_connections"] {
        v.push(
            ids(
                st,
                &format!("SELECT id FROM {t} WHERE user_id={mu} ORDER BY id"),
            )
            .await,
        );
    }
    v.push(
        ids(
            st,
            &format!("SELECT connection_id FROM usage_snapshots WHERE user_id={mu} ORDER BY 1"),
        )
        .await,
    );
    v.push(
        ids(
            st,
            "SELECT id FROM apps WHERE id LIKE 'app_mock_%' ORDER BY id",
        )
        .await,
    );
    v
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ---------- inert unless configured, and never on production ----------

#[tokio::test]
async fn startup_is_inert_without_the_login() {
    let (base, st) = serve(cfg(&tmpdb(), None, URL)).await;
    assert_eq!(n(&st, "SELECT COUNT(*) FROM users").await, 0);
    assert_eq!(
        n(&st, "SELECT COUNT(*) FROM apps WHERE id LIKE 'app_mock_%'").await,
        0
    );
    let (s, v) = password(&client(), &base, USER, PW).await;
    assert_eq!((s, etype(&v)), (401, "invalid_credentials"));
}

#[tokio::test]
async fn only_staging_and_local_hosts_ever_seed_or_sign_in() {
    for url in [
        "https://app.keyala.io",
        "https://app.keyala.io/",
        "http://staging.keyala.io",
        "https://staging.keyala.io:8443",
        "https://staging.keyala.io.evil.example",
        "https://localhost.evil.example",
        "https://user@staging.keyala.io@evil.example",
        "http://mk.test",
        "",
    ] {
        assert!(!mock_host_ok(url), "{url}");
        // even a Config built by hand (not from the environment) seeds nothing and signs nobody in
        let (base, st) = serve(cfg(&tmpdb(), Some((USER, PW)), url)).await;
        assert_eq!(n(&st, "SELECT COUNT(*) FROM users").await, 0, "{url}");
        assert_eq!(
            n(&st, "SELECT COUNT(*) FROM keys").await,
            0,
            "{url}: no sample keys"
        );
        let (s, _) = password(&client(), &base, USER, PW).await;
        assert_eq!(s, 401, "{url}");
    }
    for url in [
        "https://staging.keyala.io",
        "https://staging.keyala.io/",
        "https://localhost",
        "http://localhost:8080",
        "http://127.0.0.1:3000",
        "http://[::1]:3000",
    ] {
        assert!(mock_host_ok(url), "{url}");
    }
}

#[test]
fn malformed_logins_are_refused() {
    let good = format!("{USER}:{}", hex(Sha256::digest(PW.as_bytes()).as_slice()));
    let (u, h) = user_hash("KEYALA_MOCK_LOGIN", &good).unwrap();
    assert_eq!(u, USER);
    assert_eq!(h, <[u8; 32]>::from(Sha256::digest(PW.as_bytes())));
    let h64 = hex(Sha256::digest(PW.as_bytes()).as_slice());
    for bad in [
        String::new(),
        "no-colon".to_string(),
        format!("{USER}:"),
        format!("{USER}:{}", &h64[..62]),    // short hash
        format!("{USER}:{h64}00"),           // long hash
        format!("{USER}:{}zz", &h64[..62]),  // not hex
        format!("ab:{h64}"),                 // username too short
        format!("Sample-QA:{h64}"),          // uppercase
        format!("sample qa:{h64}"),          // space
        format!("{}:{h64}", "a".repeat(41)), // too long
    ] {
        let e = user_hash("KEYALA_MOCK_LOGIN", &bad).unwrap_err();
        assert!(e.starts_with("KEYALA_MOCK_LOGIN must be"), "{bad}: {e}");
    }
}

/// The real startup path (`Config::from_env`): production is refused outright, as are the operator's own name and a
/// malformed value. Run as the real binary, so the process exit and the message are what an operator would see.
#[test]
fn startup_refuses_the_login_on_production_and_for_the_operators_name() {
    let good = format!("{USER}:{}", hex(Sha256::digest(PW.as_bytes()).as_slice()));
    let other = format!("ops:{}", hex(Sha256::digest(b"other").as_slice()));
    let run = |url: &str, mock: &str, operator: Option<&str>| -> (Option<i32>, String) {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_keyala-server"));
        c.env_clear()
            .env("KEYALA_MASTER_KEY", format!("{}=", "A".repeat(43)))
            .env("KEYALA_PUBLIC_URL", url)
            .env("KEYALA_MOCK_LOGIN", mock)
            .stderr(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null());
        if let Some(o) = operator {
            c.env("KEYALA_PASSWORD_LOGIN", o);
        }
        let mut child = c.spawn().unwrap();
        // a refused configuration exits at once; if one were accepted the server would run, so never wait for it
        for _ in 0..100 {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = child.kill();
        let out = child.wait_with_output().unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    for url in ["https://app.keyala.io", "https://example.com"] {
        let (code, err) = run(url, &good, None);
        assert_eq!(code, Some(1), "{url}: {err}");
        assert!(err.contains("KEYALA_MOCK_LOGIN is only accepted"), "{err}");
    }
    let (code, err) = run("https://staging.keyala.io", &good, Some(&good));
    assert_eq!(code, Some(1), "{err}");
    assert!(err.contains("same username"), "{err}");
    let (code, err) = run("https://staging.keyala.io", "bad", Some(&other));
    assert_eq!(code, Some(1), "{err}");
    assert!(err.contains("KEYALA_MOCK_LOGIN must be"), "{err}");
}

// ---------- login and the baseline ----------

#[tokio::test]
async fn sign_in_gives_an_isolated_account_with_a_complete_labelled_baseline() {
    let (base, st) = serve(cfg(&tmpdb(), Some((USER, PW)), URL)).await;
    let c = client();
    // both parts are always checked; one wrong part is the same 401
    for (u, p) in [(USER, "wrong"), ("other-name", PW), ("other-name", "wrong")] {
        let (s, v) = password(&c, &base, u, p).await;
        assert_eq!((s, etype(&v)), (401, "invalid_credentials"));
    }
    let (s, v) = password(&c, &base, USER, PW).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["user"]["email"], format!("{USER}@mock.invalid"));
    assert_eq!(v["user"]["auth_provider"], "mock");
    let tok = v["session_token"].as_str().unwrap().to_string();
    assert_eq!(
        n(&st, "SELECT COUNT(*) FROM users WHERE transport='mock'").await,
        1
    );

    let me = get(&c, &base, "/v1/me", &tok).await.1;
    assert_eq!(me["auth_provider"], "mock");
    assert_eq!(
        (&me["operator"], &me["plaza_reviewer"], &me["stable_id"]),
        (&json!(false), &json!(false), &Value::Null)
    );

    let keys = get(&c, &base, "/v1/me/keys", &tok).await.1;
    let keys = keys.as_array().unwrap();
    assert_eq!(keys.len(), 3);
    for k in keys {
        assert!(k["name"].as_str().unwrap().starts_with("[Mock]"), "{k}");
        assert_eq!(k["check"]["result"], "valid");
    }
    let vendors: Vec<&str> = keys.iter().map(|k| k["vendor"].as_str().unwrap()).collect();
    assert_eq!(vendors, ["elevenlabs", "openai", "openrouter"]);

    // ask and count are listed; the revoked one is history only
    let grants = get(&c, &base, "/v1/me/grants", &tok).await.1;
    let mut modes: Vec<&str> = grants
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["policy"]["mode"].as_str().unwrap())
        .collect();
    modes.sort();
    assert_eq!(modes, ["ask", "count"]);
    for g in grants.as_array().unwrap() {
        assert!(g["app"]["name"].as_str().unwrap().starts_with("[Mock]"));
    }
    assert_eq!(
        n(
            &st,
            "SELECT COUNT(*) FROM grants WHERE revoked_at IS NOT NULL"
        )
        .await,
        1
    );

    let reqs = get(&c, &base, "/v1/me/requests?limit=200", &tok).await.1;
    let reqs = reqs.as_array().unwrap();
    assert_eq!(reqs.len(), 37);
    let count = |s: &str| reqs.iter().filter(|r| r["status"] == s).count();
    assert_eq!(
        [
            count("completed"),
            count("denied"),
            count("failed"),
            count("uncertain"),
            count("expired"),
            count("pending")
        ],
        [24, 3, 3, 3, 3, 1]
    );
    let done: Vec<&Value> = reqs.iter().filter(|r| r["status"] == "completed").collect();
    assert!(
        done.iter()
            .any(|r| r["input_tokens"].is_null() && r["actual_usd"].is_null()),
        "completed with unknown usage"
    );
    assert!(
        done.iter()
            .any(|r| r["input_tokens"] == 0 && r["output_tokens"] == 0 && r["actual_usd"] == 0.0),
        "completed with usage reported as zero"
    );
    assert!(done
        .iter()
        .any(|r| r["actual_usd"].as_f64().is_some_and(|c| c > 0.0)));
    // the newest completed call is about a minute old, so "today" is never empty
    let newest =
        chrono::DateTime::parse_from_rfc3339(done[0]["created_at"].as_str().unwrap()).unwrap();
    assert!(
        (chrono::Utc::now() - newest.with_timezone(&chrono::Utc)).num_seconds() < 300,
        "{newest}"
    );
    let waiting: Vec<&Value> = reqs.iter().filter(|r| r["status"] == "pending").collect();
    assert_eq!(waiting.len(), 1);
    let (_, w) = get(
        &c,
        &base,
        &format!("/v1/me/requests/{}", waiting[0]["id"].as_str().unwrap()),
        &tok,
    )
    .await;
    assert!(w["payload"]["messages"][0]["content"]
        .as_str()
        .unwrap()
        .starts_with("[Mock]"));
    let until = chrono::DateTime::parse_from_rfc3339(
        &sqlx::query_scalar::<_, String>("SELECT expires_at FROM requests WHERE status='pending'")
            .fetch_one(&st.db)
            .await
            .unwrap(),
    )
    .unwrap();
    let left = (until.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_seconds();
    assert!((3000..=3600).contains(&left), "{left}");
    let (_, d) = get(
        &c,
        &base,
        &format!("/v1/me/requests/{}", done[0]["id"].as_str().unwrap()),
        &tok,
    )
    .await;
    assert!(d["payload"]["messages"][0]["content"]
        .as_str()
        .unwrap()
        .starts_with("[Mock]"));
    assert!(d["response"]["choices"][0]["message"]["content"]
        .as_str()
        .unwrap()
        .starts_with("[Mock]"));

    let uc = get(&c, &base, "/v1/me/usage-connections", &tok).await.1;
    let uc = uc.as_array().unwrap();
    assert_eq!(uc.len(), 2);
    for u in uc {
        assert!(u["key_name"].as_str().unwrap().starts_with("[Mock]"));
        assert!(u["latest"]["used"].as_f64().is_some(), "{u}");
    }

    // everything belongs to the one mock account; nothing can be sent, called or used by anyone else
    let mu = "(SELECT id FROM users WHERE transport='mock')";
    for t in [
        "keys",
        "grants",
        "requests",
        "usage_connections",
        "usage_snapshots",
    ] {
        assert_eq!(
            n(
                &st,
                &format!("SELECT COUNT(*) FROM {t} WHERE user_id<>{mu}")
            )
            .await,
            0,
            "{t}"
        );
    }
    assert_eq!(
        n(
            &st,
            "SELECT COUNT(*) FROM requests WHERE status IN ('approved','sending')"
        )
        .await,
        0,
        "no seed request is approved or in flight (the startup resume would send it)"
    );
    assert_eq!(
        n(
            &st,
            "SELECT COUNT(*) FROM grants WHERE token_hash IS NOT NULL"
        )
        .await,
        0
    );
    assert_eq!(
        n(&st, "SELECT COUNT(*) FROM devices").await,
        0,
        "nothing to push to"
    );
    assert_eq!(
        n(
            &st,
            "SELECT COUNT(*) FROM apps WHERE id LIKE 'app_mock_%' AND name NOT LIKE '[Mock]%'"
        )
        .await,
        0
    );
}

// ---------- restart, wipe, isolation from real accounts ----------

#[tokio::test]
async fn restart_and_a_wiped_database_rebuild_the_same_baseline_and_touch_no_real_account() {
    let db = tmpdb();
    let login = Some((USER, PW));
    let (base1, st1) = serve(cfg(&db, login, URL)).await;
    let base = snapshot(&st1).await;
    assert_eq!(
        base.iter().map(Vec::len).collect::<Vec<_>>(),
        [3, 3, 37, 2, 2, 3]
    );

    // a tester adds a key, and a real account exists beside the sample one
    let c = client();
    let tok = sample_session(&c, &base1).await;
    let (s, v) = post(
        &c,
        &base1,
        "/v1/me/keys",
        &tok,
        json!({"vendor": "openai", "name": "tester key", "api_key": "sk-test-extra-0000"}),
    )
    .await;
    assert_eq!(s, 201, "{v}");
    assert_eq!(snapshot(&st1).await[0].len(), 4);
    sqlx::query("INSERT INTO users (id,email,created_at) VALUES ('usr_real','real@x.co','2026-01-01T00:00:00.000Z')")
        .execute(&st1.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO keys (id,user_id,vendor,name,last4,ciphertext,nonce,created_at,updated_at,secret_updated_at) VALUES ('key_real','usr_real','openai','real','9999',x'0102',x'030405','2026-01-01T00:00:00.000Z','2026-01-01T00:00:00.000Z','2026-01-01T00:00:00.000Z')")
        .execute(&st1.db)
        .await
        .unwrap();
    let real = |st: &AppState| {
        let st = st.clone();
        async move {
            sqlx::query_as::<_, (String, String, String, String)>(
                "SELECT u.id, u.email, u.transport, k.name || hex(k.ciphertext) FROM users u JOIN keys k ON k.user_id=u.id WHERE u.id='usr_real'",
            )
            .fetch_all(&st.db)
            .await
            .unwrap()
        }
    };
    let real_before = real(&st1).await;
    assert_eq!(real_before.len(), 1);
    assert_eq!(real_before[0].2, "live");

    // restart on the same database (nothing wiped): the tester's extras are gone, the baseline is exact
    let (_b2, st2) = serve(cfg(&db, login, URL)).await;
    assert_eq!(snapshot(&st2).await, base);
    assert_eq!(real(&st2).await, real_before);
    assert_eq!(
        n(&st2, "SELECT COUNT(*) FROM users WHERE transport='mock'").await,
        1,
        "no second sample account"
    );
    // again: still no duplicates
    let (_b3, st3) = serve(cfg(&db, login, URL)).await;
    assert_eq!(snapshot(&st3).await, base);

    // a fresh database (staging was wiped) gives the same rows
    let (_b4, st4) = serve(cfg(&tmpdb(), login, URL)).await;
    assert_eq!(snapshot(&st4).await, base);
}

#[tokio::test]
async fn the_mock_flag_outlives_the_env_and_no_endpoint_can_change_it() {
    let _g = GATE.lock().await;
    let db = tmpdb();
    let (base1, _st1) = serve(cfg(&db, Some((USER, PW)), URL)).await;
    let c = client();
    let tok = sample_session(&c, &base1).await;

    // KEYALA_MOCK_LOGIN is unset from now on (and the global mock switch is off): sign-in is gone ...
    let (base2, st2) = serve(cfg(&db, None, URL)).await;
    assert_eq!(password(&c, &base2, USER, PW).await.0, 401);
    // ... the account is still mock: its key check never leaves (the canned answer proves it), the session still works
    let before = hits();
    let (s, v) = post(
        &c,
        &base2,
        "/v1/me/keys",
        &tok,
        json!({"vendor": "openai", "name": "x", "api_key": "sk-test-KEYALA_MOCK_INVALID-0000"}),
    )
    .await;
    assert_eq!((s, etype(&v)), (400, "invalid_key"));
    assert_eq!(hits(), before);
    // the stored column cannot be changed, either way, by anything (a trigger refuses it)
    assert!(sqlx::query("UPDATE users SET transport='live'")
        .execute(&st2.db)
        .await
        .is_err());
    sqlx::query("INSERT INTO users (id,email,created_at) VALUES ('usr_l','l@x.co','2026-01-01T00:00:00.000Z')")
        .execute(&st2.db)
        .await
        .unwrap();
    assert!(
        sqlx::query("UPDATE users SET transport='mock' WHERE email='l@x.co'")
            .execute(&st2.db)
            .await
            .is_err()
    );
    // and the one way in is closed: a dev login cannot take the reserved address
    let (s, _) = call(
        &c,
        "POST",
        format!("{base2}/v1/auth/dev"),
        None,
        Some(json!({"email": format!("{USER}@mock.invalid")})),
    )
    .await;
    assert_eq!(s, 400);
    assert_eq!(
        n(&st2, "SELECT COUNT(*) FROM users WHERE transport='mock'").await,
        1
    );
}

// ---------- the transport ----------

/// The sample account's key checks, usage sync, OAuth, enrollment, proxy calls and agent model list never reach
/// the network; the trap counts every attempt of the server, and it stays at zero.
#[tokio::test]
async fn the_sample_accounts_provider_traffic_is_all_mock() {
    let _g = GATE.lock().await;
    let (base, _st) = serve(cfg(&tmpdb(), Some((USER, PW)), URL)).await;
    let c = client();
    let tok = sample_session(&c, &base).await;
    let start = hits();

    // key checks: add, re-check, replace; a canned marker shows the mock answered
    let (s, v) = post(
        &c,
        &base,
        "/v1/me/keys",
        &tok,
        json!({"vendor": "openai", "name": "fresh", "api_key": "sk-test-KEYALA_MOCK_INVALID-0000"}),
    )
    .await;
    assert_eq!((s, etype(&v)), (400, "invalid_key"));
    let (s, k) = post(
        &c,
        &base,
        "/v1/me/keys",
        &tok,
        json!({"vendor": "openai", "name": "fresh", "api_key": "sk-test-fresh-4321"}),
    )
    .await;
    assert_eq!(s, 201, "{k}");
    assert_eq!(k["check"]["result"], "valid");
    let kid = k["id"].as_str().unwrap();
    let (s, k2) = post(
        &c,
        &base,
        &format!("/v1/me/keys/{kid}/check"),
        &tok,
        json!({}),
    )
    .await;
    assert_eq!((s, &k2["check"]["result"]), (200, &json!("valid")));
    let (s, v) = call(
        &c,
        "PUT",
        format!("{base}/v1/me/keys/{kid}/secret"),
        Some(&tok),
        Some(json!({"api_key": "sk-test-KEYALA_MOCK_RESTRICTED-1"})),
    )
    .await;
    assert_eq!((s, &v["check"]["result"]), (200, &json!("unverified")));

    // usage: a new OpenRouter key with a canned "zero usage" marker; only the mock can answer that
    let (s, ork) = post(&c, &base, "/v1/me/keys", &tok, json!({"vendor": "openrouter", "name": "zero", "api_key": "sk-or-v1-KEYALA_MOCK_ZERO-0000"})).await;
    assert_eq!(s, 201, "{ork}");
    let (s, uc) = post(
        &c,
        &base,
        "/v1/me/usage-connections",
        &tok,
        json!({"key_id": ork["id"]}),
    )
    .await;
    assert_eq!(s, 201, "{uc}");
    let (s, synced) = post(
        &c,
        &base,
        &format!(
            "/v1/me/usage-connections/{}/sync",
            uc["id"].as_str().unwrap()
        ),
        &tok,
        json!({}),
    )
    .await;
    assert_eq!(s, 200, "{synced}");
    assert_eq!(
        (&synced["latest"]["used"], &synced["latest"]["limit"]),
        (&json!(0.0), &json!(5.0))
    );
    // the seeded connection syncs at once too (no 60 s gap held over from the seed)
    let seeded = get(&c, &base, "/v1/me/usage-connections", &tok).await.1;
    let seeded = seeded
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["vendor"] == "elevenlabs")
        .unwrap()
        .clone();
    let ecid = seeded["id"].as_str().unwrap().to_string();
    let (s, v) = post(
        &c,
        &base,
        &format!("/v1/me/usage-connections/{ecid}/sync"),
        &tok,
        json!({}),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert_ne!(v["latest"]["synced_at"], seeded["latest"]["synced_at"]);

    // OAuth: our own consent page, our own exchange
    let (s, flow) = post(
        &c,
        &base,
        "/v1/me/oauth/openrouter",
        &tok,
        json!({"name": "via oauth"}),
    )
    .await;
    assert_eq!(s, 200, "{flow}");
    let auth = reqwest::Url::parse(flow["auth_url"].as_str().unwrap()).unwrap();
    assert_eq!(auth.path(), "/oauth/openrouter/mock", "{auth}");
    assert_eq!(auth.host_str(), Some("localhost"));
    let state = auth
        .query_pairs()
        .find(|(k, _)| k == "state")
        .unwrap()
        .1
        .to_string();
    let r = c
        .get(format!("{base}/oauth/openrouter/mock?state={state}"))
        .send()
        .await
        .unwrap();
    assert!(r.status().is_redirection(), "{}", r.status());
    let r = c
        .get(format!(
            "{base}/oauth/openrouter/callback?code=mock&state={state}"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let (_, f) = get(
        &c,
        &base,
        &format!(
            "/v1/me/oauth/openrouter/flows/{}",
            flow["flow_id"].as_str().unwrap()
        ),
        &tok,
    )
    .await;
    assert_eq!(f["status"], "saved", "{f}");

    // key from a computer: the enrollment belongs to the phone that claimed it
    let (s, en) = call(
        &c,
        "POST",
        format!("{base}/v1/enroll"),
        None,
        Some(json!({"vendor": "openai"})),
    )
    .await;
    assert_eq!(s, 200, "{en}");
    let (eid, secret) = (
        en["enroll_id"].as_str().unwrap(),
        en["enroll_secret"].as_str().unwrap(),
    );
    assert_eq!(
        post(
            &c,
            &base,
            &format!("/v1/me/enroll/{eid}/claim"),
            &tok,
            json!({})
        )
        .await
        .0,
        200
    );
    let up = |key: &'static str| {
        let (c, base, secret, eid) = (c.clone(), base.clone(), secret.to_string(), eid.to_string());
        async move {
            call(
                &c,
                "POST",
                format!("{base}/v1/enroll/{eid}/key"),
                Some(&secret),
                Some(json!({"api_key": key})),
            )
            .await
        }
    };
    let (s, v) = up("sk-test-KEYALA_MOCK_INVALID-0000").await;
    assert_eq!((s, etype(&v)), (400, "invalid_key"));
    let (s, v) = up("sk-test-enrolled-7777").await;
    assert_eq!((s, &v["checked"]), (200, &json!(true)), "{v}");

    let keys = get(&c, &base, "/v1/me/keys", &tok).await.1;
    let sample_key = keys
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["name"] == "[Mock] OpenAI key")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    // proxy: an app connects to the sample account; the call is answered by the mock with the sample key
    let (_, app) = call(
        &c,
        "POST",
        format!("{base}/v1/apps"),
        None,
        Some(json!({"name": "Demo"})),
    )
    .await;
    let secret = app["app_secret"].as_str().unwrap();
    let (_, conn) = call(
        &c,
        "POST",
        format!("{base}/v1/connect"),
        Some(secret),
        Some(json!({"vendor": "openai"})),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap();
    let (s, g) = post(
        &c,
        &base,
        &format!("/v1/me/connect/{code}/approve"),
        &tok,
        json!({"policy": {"mode": "ask"}, "key_id": sample_key}),
    )
    .await;
    assert_eq!(s, 200, "{g}");
    let (_, p) = call(
        &c,
        "GET",
        format!("{base}/v1/connect/{code}"),
        Some(secret),
        None,
    )
    .await;
    let grant = p["grant_token"].as_str().unwrap().to_string();
    let r = c
        .post(format!("{base}/v1/openai/chat/completions"))
        .bearer_auth(&grant)
        .header("X-Keyala-Wait", "0")
        .json(&json!({"model": "gpt-4o-mini", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 50}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 202);
    let rid = r.json::<Value>().await.unwrap()["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        post(
            &c,
            &base,
            &format!("/v1/me/requests/{rid}/approve"),
            &tok,
            json!({})
        )
        .await
        .0,
        200
    );
    let mut out = Value::Null;
    for _ in 0..100 {
        out = call(
            &c,
            "GET",
            format!("{base}/v1/requests/{rid}"),
            Some(&grant),
            None,
        )
        .await
        .1;
        if out["status"] == "completed" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(out["status"], "completed", "{out}");
    assert_eq!(out["response"]["mock_key_last4"], "0001");

    // agent: a gated model is allowed here, because the call is mocked (and refused for a live account, below)
    let (models, gt) = agent_pair(&c, &base, &tok).await;
    assert_eq!(models, ["gemini-3.5-flash-lite", "gemini-3.6-flash"]);
    let (s, v) = agent_call(&c, &base, &gt).await;
    assert_eq!(s, 202, "{v}");

    assert_eq!(hits(), start, "the sample account reached the network");
}

/// One agent call to a Gemini model that has not passed its release check (`gated`): refused for a live account
/// (`model_not_allowed`), allowed under the mock transport (and answered by the mock).
async fn agent_call(c: &Client, base: &str, gt: &str) -> (u16, Value) {
    let r = c
        .post(format!("{base}/v1/gemini/chat/completions"))
        .bearer_auth(gt)
        .header("X-Keyala-Wait", "0")
        .header("Idempotency-Key", "k1")
        .json(&json!({"model": "gemini-3.6-flash", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 100}))
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// Pairs an agent for `gemini` and returns the models its grant lists and the agent's grant token.
async fn agent_pair(c: &Client, base: &str, tok: &str) -> (Vec<String>, String) {
    let (s, k) = post(
        c,
        base,
        "/v1/me/keys",
        tok,
        json!({"vendor": "gemini", "name": "g", "api_key": "AIzaTEST-gemini-KEY1234"}),
    )
    .await;
    assert_eq!(s, 201, "{k}");
    let (s, pair) = call(
        c,
        "POST",
        format!("{base}/v1/agent/connect"),
        None,
        Some(json!({"vendor": "gemini", "client_label": "Claude Code (test)"})),
    )
    .await;
    assert_eq!(s, 200, "{pair}");
    let (code, cs) = (
        pair["connect_code"].as_str().unwrap(),
        pair["connect_secret"].as_str().unwrap(),
    );
    let (s, g) = post(
        c,
        base,
        &format!("/v1/me/connect/{code}/approve"),
        tok,
        json!({"policy": {"mode": "ask"}}),
    )
    .await;
    assert_eq!(s, 200, "{g}");
    let (_, p) = call(
        c,
        "GET",
        format!("{base}/v1/connect/{code}"),
        Some(cs),
        None,
    )
    .await;
    let gt = p["grant_token"].as_str().unwrap();
    let (s, info) = call(c, "GET", format!("{base}/v1/agent/grant"), Some(gt), None).await;
    assert_eq!(s, 200, "{info}");
    let models = info["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().to_string())
        .collect();
    (models, gt.to_string())
}

/// The control: on the same server, an ordinary account still uses the real transport (here, the trap), so the
/// zero above means something.
#[tokio::test]
async fn an_ordinary_account_on_the_same_server_keeps_the_live_transport() {
    let _g = GATE.lock().await;
    let (base, st) = serve(cfg(&tmpdb(), Some((USER, PW)), URL)).await;
    let c = client();
    let tok = dev_session(&c, &base, "ordinary@x.co").await;
    assert_eq!(
        n(
            &st,
            "SELECT COUNT(*) FROM users WHERE email='ordinary@x.co' AND transport='live'"
        )
        .await,
        1
    );
    let before = hits();
    // the marker that the mock turns into a 400 is just a key to the real transport, which here is unreachable
    let (s, k) = post(
        &c,
        &base,
        "/v1/me/keys",
        &tok,
        json!({"vendor": "openai", "name": "live", "api_key": "sk-test-KEYALA_MOCK_INVALID-0000"}),
    )
    .await;
    assert_eq!(s, 201, "{k}");
    assert_eq!(k["check"]["result"], "unreachable");
    assert!(
        hits() > before,
        "the live key check did not try the network"
    );
    // agent: Gemini has not passed its release check (`gated`), so a live account's call is refused outright, while
    // the same call from the sample account is accepted above (its answer would be the mock's)
    let (_models, gt) = agent_pair(&c, &base, &tok).await;
    let (s, v) = agent_call(&c, &base, &gt).await;
    assert_eq!((s, etype(&v)), (400, "model_not_allowed"), "{v}");
}

// ---------- coupons, operators, mail, push ----------

#[tokio::test]
async fn the_sample_account_cannot_issue_or_claim_coupons_or_move_real_balances() {
    let _g = GATE.lock().await;
    let (base, st) = serve(cfg(&tmpdb(), Some((USER, PW)), URL)).await;
    let c = client();
    let mock = sample_session(&c, &base).await;
    let issuer = dev_session(&c, &base, "issuer@x.co").await;
    let (_, app) = post(
        &c,
        &base,
        "/v1/me/apps",
        &issuer,
        json!({"name": "Sponsor App"}),
    )
    .await;
    let (app_id, app_secret) = (
        app["app_id"].as_str().unwrap(),
        app["app_secret"].as_str().unwrap(),
    );
    let deadline = (chrono::Utc::now() + chrono::Duration::days(3)).to_rfc3339();
    let body = json!({"vendor": "openai", "models": ["gpt-4o-mini"], "api_key": "sk-test-BATCHKEY9999",
                      "per_coupon_usd": 0.5, "total_usd": 2.0, "claim_deadline": deadline});
    let (s, batch) = post(
        &c,
        &base,
        &format!("/v1/me/apps/{app_id}/coupons"),
        &issuer,
        body.clone(),
    )
    .await;
    assert_eq!(s, 200, "{batch}");
    let code = batch["coupon_code"].as_str().unwrap();
    let money = |st: AppState| async move {
        sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT available_micro, spent_micro, overshoot_micro FROM coupon_batches",
        )
        .fetch_all(&st.db)
        .await
        .unwrap()
    };
    let (before, ledger) = (
        money(st.clone()).await,
        n(&st, "SELECT COUNT(*) FROM coupon_ledger").await,
    );

    // claiming
    let (s, v) = post(
        &c,
        &base,
        &format!("/v1/me/coupons/{code}/claim"),
        &mock,
        json!({}),
    )
    .await;
    assert_eq!((s, etype(&v)), (403, "mock_account_restricted"));
    // claiming through a sponsored connect
    let (_, conn) = call(
        &c,
        "POST",
        format!("{base}/v1/connect"),
        Some(app_secret),
        Some(json!({"vendor": "openai", "coupon_code": code})),
    )
    .await;
    let cc = conn["connect_code"].as_str().unwrap();
    let (s, v) = post(
        &c,
        &base,
        &format!("/v1/me/connect/{cc}/approve"),
        &mock,
        json!({"policy": {"mode": "ask"}}),
    )
    .await;
    assert_eq!((s, etype(&v)), (403, "mock_account_restricted"), "{v}");
    // issuing, from an app of its own
    let (_, own) = post(&c, &base, "/v1/me/apps", &mock, json!({"name": "mine"})).await;
    let (s, v) = post(
        &c,
        &base,
        &format!("/v1/me/apps/{}/coupons", own["app_id"].as_str().unwrap()),
        &mock,
        body,
    )
    .await;
    assert_eq!((s, etype(&v)), (403, "mock_account_restricted"));

    assert_eq!(money(st.clone()).await, before, "a coupon balance moved");
    assert_eq!(n(&st, "SELECT COUNT(*) FROM coupon_ledger").await, ledger);
    assert_eq!(n(&st, "SELECT COUNT(*) FROM coupons").await, 0);
    assert_eq!(n(&st, "SELECT COUNT(*) FROM coupon_batches").await, 1);
    assert_eq!(
        n(&st, "SELECT COUNT(*) FROM grants WHERE user_id=(SELECT id FROM users WHERE transport='mock')").await,
        3,
        "the refused connect made no grant"
    );

    // the guard is not wider than the account: an ordinary recipient claims as before
    let rec = dev_session(&c, &base, "recipient@x.co").await;
    let (s, v) = post(
        &c,
        &base,
        &format!("/v1/me/coupons/{code}/claim"),
        &rec,
        json!({}),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(n(&st, "SELECT COUNT(*) FROM coupons").await, 1);
}

#[tokio::test]
async fn the_sample_account_has_no_operator_rights_no_mail_and_no_push() {
    let db = tmpdb();
    let ops_pw = "pw-ops-long-random-1";
    let c = Config {
        operators: vec![format!("password:{USER}"), "password:ops-qa".into()],
        plaza_reviewers: vec![format!("password:{USER}"), "password:ops-qa".into()],
        plaza_enabled: true,
        email_mock: true,
        password_login: Some(("ops-qa".into(), Sha256::digest(ops_pw.as_bytes()).into())),
        ..cfg(&db, Some((USER, PW)), URL)
    };
    let (base, st) = serve(c).await;
    let c = client();
    let tok = sample_session(&c, &base).await;

    // listed by name in both allowlists, the account still has neither right (it has no stable identity)
    let me = get(&c, &base, "/v1/me", &tok).await.1;
    assert_eq!(
        (&me["operator"], &me["plaza_reviewer"]),
        (&json!(false), &json!(false))
    );
    assert_eq!(get(&c, &base, "/v1/ops/stats", &tok).await.0, 404);
    assert_eq!(get(&c, &base, "/v1/plaza/review", &tok).await.0, 404);
    // the operator account, same server, is the control
    let (s, v) = password(&c, &base, "ops-qa", ops_pw).await;
    assert_eq!(s, 200, "{v}");
    let op = v["session_token"].as_str().unwrap();
    assert_eq!(get(&c, &base, "/v1/ops/stats", op).await.0, 200);

    // no mail and no push: none from the seed, none from signing in
    assert_eq!(st.mail_mock.lock().unwrap().sent.len(), 0);
    assert_eq!(n(&st, "SELECT COUNT(*) FROM coupon_outbox").await, 0);
    assert_eq!(
        n(
            &st,
            "SELECT COUNT(*) FROM users WHERE transport='mock' AND notify_email IS NOT NULL"
        )
        .await,
        0
    );
    assert_eq!(n(&st, "SELECT COUNT(*) FROM devices").await, 0);
    // a password reset for the reserved address finds no account with a password: still no mail
    let (s, _) = call(
        &c,
        "POST",
        format!("{base}/v1/auth/password/forgot"),
        None,
        Some(json!({"email": format!("{USER}@mock.invalid")})),
    )
    .await;
    assert_eq!(s, 200);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(st.mail_mock.lock().unwrap().sent.len(), 0);
}

// ---------- approving the pending sample request ----------

/// The phone owner approves the one waiting sample request; no app, secret or grant token is involved, the account's
/// transport answers it, and nothing leaves the server.
#[tokio::test]
async fn the_pending_sample_request_is_approved_once_and_completes_with_the_mock() {
    let _g = GATE.lock().await;
    let (base, st) = serve(cfg(&tmpdb(), Some((USER, PW)), URL)).await;
    let c = client();
    let tok = sample_session(&c, &base).await;
    let start = hits();
    let (_, l) = get(&c, &base, "/v1/me/requests?status=pending", &tok).await;
    let l = l.as_array().unwrap();
    assert_eq!(l.len(), 1, "{l:?}");
    let id = l[0]["id"].as_str().unwrap().to_string();
    assert_eq!(l[0]["status"], "pending");
    let spent = |st: AppState| async move {
        sqlx::query_scalar::<_, i64>("SELECT request_count FROM grants WHERE id=(SELECT grant_id FROM requests WHERE status='pending' OR id LIKE '%pending')").fetch_one(&st.db).await.unwrap()
    };
    let before = spent(st.clone()).await;
    let (s, v) = post(
        &c,
        &base,
        &format!("/v1/me/requests/{id}/approve"),
        &tok,
        json!({}),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    let mut done = Value::Null;
    for _ in 0..100 {
        done = get(&c, &base, &format!("/v1/me/requests/{id}"), &tok)
            .await
            .1;
        if done["status"] == "completed" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(done["status"], "completed", "{done}");
    assert_eq!(done["response"]["mock_key_last4"], "0001");
    assert_eq!(
        done["response"]["choices"][0]["message"]["content"],
        "Hello from the Keyala mock vendor."
    );
    assert_eq!(spent(st.clone()).await, before + 1);
    // once: a second approval is refused, and nothing is waiting any more
    let (s, v) = post(
        &c,
        &base,
        &format!("/v1/me/requests/{id}/approve"),
        &tok,
        json!({}),
    )
    .await;
    assert_eq!((s, etype(&v)), (409, "not_pending"));
    assert_eq!(
        get(&c, &base, "/v1/me/requests?status=pending", &tok)
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        hits(),
        start,
        "approving the sample request reached the network"
    );
}

// ---------- rotation and unknown accounts ----------

/// Rotating KEYALA_MOCK_LOGIN's username on a kept database: the old account stays mock and untouched, the new one is
/// seeded beside it (ids are scoped to the username, so nothing collides), and returning to the old name still works.
#[tokio::test]
async fn rotating_the_login_username_leaves_the_old_account_untouched() {
    let db = tmpdb();
    let (b1, st1) = serve(cfg(&db, Some((USER, PW)), URL)).await;
    let first = snapshot_of(&st1, USER).await;
    assert_eq!(
        first.iter().map(Vec::len).collect::<Vec<_>>(),
        [3, 3, 37, 2, 2, 3]
    );
    sqlx::query("INSERT INTO users (id,email,created_at) VALUES ('usr_real','real@x.co','2026-01-01T00:00:00.000Z')")
        .execute(&st1.db)
        .await
        .unwrap();
    let old_tok = sample_session(&client(), &b1).await;

    let (b2, st2) = serve(cfg(&db, Some(("sample-two", PW)), URL)).await;
    let second = snapshot_of(&st2, "sample-two").await;
    assert_eq!(
        second.iter().map(Vec::len).collect::<Vec<_>>(),
        [3, 3, 37, 2, 2, 3]
    );
    // the old account's rows are exactly as they were, and none is shared
    assert_eq!(snapshot_of(&st2, USER).await, first);
    for (a, b) in first.iter().zip(&second) {
        assert!(
            a.iter().all(|id| !b.contains(id)),
            "shared ids: {a:?} {b:?}"
        );
    }
    assert_eq!(
        n(&st2, "SELECT COUNT(*) FROM users WHERE transport='mock'").await,
        2
    );
    assert_eq!(
        n(
            &st2,
            "SELECT COUNT(*) FROM users WHERE id='usr_real' AND transport='live'"
        )
        .await,
        1
    );
    assert_eq!(
        n(
            &st2,
            "SELECT COUNT(*) FROM keys WHERE user_id='usr_real' OR user_id IS NULL"
        )
        .await,
        0
    );
    // the old name no longer signs in, the old session still sees its old data, the new name signs in
    let c = client();
    assert_eq!(password(&c, &b2, USER, PW).await.0, 401);
    let keys = get(&c, &b2, "/v1/me/keys", &old_tok).await.1;
    assert_eq!(keys.as_array().unwrap().len(), 3);
    let (s, v) = password(&c, &b2, "sample-two", PW).await;
    assert_eq!(
        (s, v["user"]["email"].as_str()),
        (200, Some("sample-two@mock.invalid"))
    );
    // and back: both accounts again, no duplicate rows
    let (_b3, st3) = serve(cfg(&db, Some((USER, PW)), URL)).await;
    assert_eq!(snapshot_of(&st3, USER).await, first);
    assert_eq!(snapshot_of(&st3, "sample-two").await, second);
    assert_eq!(
        n(&st3, "SELECT COUNT(*) FROM users WHERE transport='mock'").await,
        2
    );
}

/// Sample rows of one named account, as ids.
async fn snapshot_of(st: &AppState, username: &str) -> Vec<Vec<String>> {
    let mu = format!("(SELECT id FROM users WHERE email='{username}@mock.invalid')");
    let mut v = vec![];
    for t in ["keys", "grants", "requests", "usage_connections"] {
        v.push(
            ids(
                st,
                &format!("SELECT id FROM {t} WHERE user_id={mu} ORDER BY id"),
            )
            .await,
        );
    }
    v.push(
        ids(
            st,
            &format!("SELECT connection_id FROM usage_snapshots WHERE user_id={mu} ORDER BY 1"),
        )
        .await,
    );
    v.push(
        ids(
            st,
            &format!("SELECT DISTINCT app_id FROM grants WHERE user_id={mu} ORDER BY 1"),
        )
        .await,
    );
    v
}

/// An account that is not in the table is an error, never "live": a key check racing the deletion of its account
/// must not fall through to the real network. The global mock switch still answers true without a lookup.
#[tokio::test]
async fn an_unknown_account_fails_closed_not_live() {
    let _g = GATE.lock().await;
    let (_base, st) = serve(cfg(&tmpdb(), None, URL)).await;
    let start = hits();
    let e = st.mock_transport("usr_deleted").await.unwrap_err();
    assert!(matches!(e, sqlx::Error::RowNotFound), "{e:?}");
    sqlx::query("INSERT INTO users (id,email,created_at) VALUES ('usr_live','l@x.co','2026-01-01T00:00:00.000Z')")
        .execute(&st.db)
        .await
        .unwrap();
    assert!(!st.mock_transport("usr_live").await.unwrap());
    let (_b, st2) = serve(Config {
        vendor_mock: true,
        ..cfg(&tmpdb(), None, URL)
    })
    .await;
    assert!(st2.mock_transport("usr_deleted").await.unwrap());
    assert_eq!(hits(), start);
}

#[tokio::test]
async fn operators_can_be_added_and_removed_from_the_ops_tab() {
    let db = tmpdb();
    let ops_pw = "pw-ops-long-random-2";
    let c = Config {
        operators: vec!["google:env-root".into()],
        password_login: Some(("ops-qa".into(), Sha256::digest(ops_pw.as_bytes()).into())),
        ..cfg(&db, Some((USER, PW)), URL)
    };
    let (base, st) = serve(c).await;
    let c = client();
    let (s, v) = password(&c, &base, "ops-qa", ops_pw).await;
    assert_eq!(s, 200, "{v}");
    let op = v["session_token"].as_str().unwrap().to_string();
    let sample = sample_session(&c, &base).await;

    // not yet an operator: the admin list is hidden like an unknown route
    assert_eq!(get(&c, &base, "/v1/ops/operators", &op).await.0, 404);
    assert_eq!(
        post(
            &c,
            &base,
            "/v1/ops/operators",
            &sample,
            json!({"id": "apple:x"})
        )
        .await
        .0,
        404
    );

    // a row in the table (as if added from the console) is enough
    sqlx::query("INSERT INTO operators (stable_id, added_by, created_at) VALUES ('password:ops-qa', 'seed', '2026-01-01T00:00:00Z')")
        .execute(&st.db)
        .await
        .unwrap();
    assert_eq!(get(&c, &base, "/v1/ops/stats", &op).await.0, 200);
    assert_eq!(
        get(&c, &base, "/v1/me", &op).await.1["operator"],
        json!(true)
    );

    // adding by email stores that account's stable identity, never the email
    sqlx::query("INSERT INTO users (id, email, created_at, apple_sub) VALUES ('u-apple', 'Joe@Example.com', '2026-01-01T00:00:00Z', 'apple-sub-1')")
        .execute(&st.db)
        .await
        .unwrap();
    let (s, v) = post(
        &c,
        &base,
        "/v1/ops/operators",
        &op,
        json!({"id": " joe@example.com "}),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    let ids: Vec<(&str, &str)> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["stable_id"].as_str().unwrap(),
                o["source"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        ids,
        [
            ("google:env-root", "env"),
            ("password:ops-qa", "console"),
            ("apple:apple-sub-1", "console")
        ]
    );
    // unknown email, an account without a stable identity
    assert_eq!(
        post(
            &c,
            &base,
            "/v1/ops/operators",
            &op,
            json!({"id": "nobody@example.com"})
        )
        .await
        .0,
        404
    );
    let sample_email: String =
        sqlx::query_scalar("SELECT email FROM users WHERE email LIKE '%@mock.invalid'")
            .fetch_one(&st.db)
            .await
            .unwrap();
    let (s, v) = post(
        &c,
        &base,
        "/v1/ops/operators",
        &op,
        json!({"id": sample_email}),
    )
    .await;
    assert_eq!((s, etype(&v)), (400, "no_stable_id"));

    // the server's own list cannot be changed here
    let (s, v) = post(
        &c,
        &base,
        "/v1/ops/operators/remove",
        &op,
        json!({"id": "google:env-root"}),
    )
    .await;
    assert_eq!((s, etype(&v)), (409, "env_operator"));
    // removing yourself takes effect at once
    let (s, _) = post(
        &c,
        &base,
        "/v1/ops/operators/remove",
        &op,
        json!({"id": "password:ops-qa"}),
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(get(&c, &base, "/v1/ops/stats", &op).await.0, 404);
}
