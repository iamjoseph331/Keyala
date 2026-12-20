use keyala_server::{build_state, origin_ok, router, send_request, AppState, Config, PublicApp};
use reqwest::{Client, Response};
use serde_json::{json, Value};
use std::{net::SocketAddr, time::Duration};

/// apple/apns defaults for struct-update syntax
fn extra() -> Config {
    Config {
        database_url: String::new(),
        master_key: [0; 32],
        dev_login: false,
        vendor_mock: false,
        public_url: String::new(),
        prices_verified: false,
        agents: true,
        extended_access: false,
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
        mock_login: None,
        apple_signin_key: None,
        apple_auth_url: "http://127.0.0.1:1".into(),
        pause_upstream: false,
        backup_dir: None,
        backup_keep: 7,
        backup_interval: Duration::from_secs(86_400),
        min_free_mb: 100,
        resend_api_key: None,
        email_from: None,
        email_mock: false,
        plaza_enabled: false,
        plaza_reviewers: vec![],
        operators: vec![],
    }
}

async fn set_key_as(c: &Client, base: &str, sess: &str, vendor: &str, key: &str) -> Response {
    let keys: Value = c
        .get(format!("{base}/v1/me/keys"))
        .bearer_auth(sess)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let existing = keys
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["vendor"] == vendor)
        .map(|k| k["id"].as_str().unwrap().to_string());
    match existing {
        Some(id) => c
            .put(format!("{base}/v1/me/keys/{id}/secret"))
            .bearer_auth(sess)
            .json(&json!({"api_key": key}))
            .send()
            .await
            .unwrap(),
        None => c
            .post(format!("{base}/v1/me/keys"))
            .bearer_auth(sess)
            .json(&json!({"vendor": vendor, "name": format!("{vendor} key"), "api_key": key}))
            .send()
            .await
            .unwrap(),
    }
}

async fn key_id_of(c: &Client, base: &str, sess: &str, vendor: &str) -> String {
    let keys: Value = c
        .get(format!("{base}/v1/me/keys"))
        .bearer_auth(sess)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    keys.as_array()
        .unwrap()
        .iter()
        .find(|k| k["vendor"] == vendor)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string()
}

struct T {
    base: String,
    c: Client,
    sess: String,
    state: AppState,
}

async fn server() -> (String, Client, AppState) {
    server_with(vec![]).await
}

async fn server_with(public_apps: Vec<PublicApp>) -> (String, Client, AppState) {
    serve(Config {
        public_apps,
        ..test_cfg()
    })
    .await
}

fn test_cfg() -> Config {
    // one directory per test server: PAUSE_UPSTREAM and deleted-accounts.log live beside the database
    let dir = std::env::temp_dir().join(format!("mk-test-{}", keyala_server::rand_b64(8)));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("masterkey.db");
    Config {
        database_url: format!("sqlite://{}?mode=rwc", db.display()),
        master_key: [7u8; 32],
        dev_login: true,
        vendor_mock: true,
        public_url: "http://mk.test".into(),
        prices_verified: false,
        country_header: Some("cf-ipcountry".into()),
        ..extra()
    }
}

/// Every server log line of this test binary, at the production level (info), so the log test can check what all
/// of these flows wrote. Installed by the first `serve`.
#[derive(Clone, Default)]
struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
impl std::io::Write for Captured {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
static LOGS: std::sync::OnceLock<Captured> = std::sync::OnceLock::new();
fn logs() -> &'static Captured {
    LOGS.get_or_init(|| {
        let c = Captured::default();
        let w = c.clone();
        let _ = tracing_subscriber::fmt()
            .with_writer(move || w.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .try_init();
        c
    })
}

async fn serve(cfg: Config) -> (String, Client, AppState) {
    logs();
    let state = build_state(cfg).await.unwrap();
    let app = router(state.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>())
            .await
            .unwrap()
    });
    (base, Client::new(), state)
}

async fn json_of(r: Response) -> Value {
    r.json().await.unwrap()
}

impl T {
    /// server + logged-in user with an OpenAI key
    async fn new() -> T {
        Self::on(server().await).await
    }
    async fn on((base, c, state): (String, Client, AppState)) -> T {
        let r = json_of(
            c.post(format!("{base}/v1/auth/dev"))
                .json(&json!({"email": "a@b.co"}))
                .send()
                .await
                .unwrap(),
        )
        .await;
        let sess = r["session_token"].as_str().unwrap().to_string();
        let t = T {
            base,
            c,
            sess,
            state,
        };
        let r = t.set_key("openai", "sk-test-SECRET1234").await;
        assert_eq!(r.status(), 201);
        t
    }
    /// The key of this vendor is created, or (when one exists) its secret is replaced: the old one-key-per-vendor
    /// behaviour most tests assume. 201 = created, 200 = replaced.
    async fn set_key(&self, vendor: &str, key: &str) -> Response {
        set_key_as(&self.c, &self.base, &self.sess, vendor, key).await
    }
    #[allow(dead_code)]
    async fn user_put(&self, p: &str, b: Value) -> Response {
        self.c
            .put(format!("{}{p}", self.base))
            .bearer_auth(&self.sess)
            .json(&b)
            .send()
            .await
            .unwrap()
    }
    async fn user_post(&self, p: &str, b: Value) -> Response {
        self.c
            .post(format!("{}{p}", self.base))
            .bearer_auth(&self.sess)
            .json(&b)
            .send()
            .await
            .unwrap()
    }
    async fn user_get_raw(&self, p: &str) -> Response {
        self.c
            .get(format!("{}{p}", self.base))
            .bearer_auth(&self.sess)
            .send()
            .await
            .unwrap()
    }
    async fn user_get(&self, p: &str) -> Value {
        json_of(
            self.c
                .get(format!("{}{p}", self.base))
                .bearer_auth(&self.sess)
                .send()
                .await
                .unwrap(),
        )
        .await
    }
    /// register app, connect, approve with `policy`, return grant token
    async fn grant(&self, vendor: &str, policy: Value) -> String {
        let app = json_of(
            self.c
                .post(format!("{}/v1/apps", self.base))
                .json(&json!({"name": "Demo"}))
                .send()
                .await
                .unwrap(),
        )
        .await;
        let secret = app["app_secret"].as_str().unwrap();
        let conn = json_of(
            self.c
                .post(format!("{}/v1/connect", self.base))
                .bearer_auth(secret)
                .json(&json!({"vendor": vendor}))
                .send()
                .await
                .unwrap(),
        )
        .await;
        let code = conn["connect_code"].as_str().unwrap();
        assert!(conn["connect_url"]
            .as_str()
            .unwrap()
            .ends_with(&format!("/connect/{code}")));
        let poll = |c: &Client| {
            c.get(format!("{}/v1/connect/{code}", self.base))
                .bearer_auth(secret)
                .send()
        };
        assert_eq!(
            json_of(poll(&self.c).await.unwrap()).await["status"],
            "pending"
        );
        let prev = self.user_get(&format!("/v1/me/connect/{code}")).await;
        assert_eq!(prev["app"]["name"], "Demo");
        // Each helper-created app is new. Model a user deliberately widening the
        // first ask-only grant through the Grants screen when a test needs a broad policy.
        let approved_policy = if policy["mode"] == "ask" {
            policy.clone()
        } else {
            json!({"mode": "ask"})
        };
        let g = json_of(
            self.user_post(
                &format!("/v1/me/connect/{code}/approve"),
                json!({"policy": approved_policy}),
            )
            .await,
        )
        .await;
        assert_eq!(g["vendor"], vendor);
        let p = json_of(poll(&self.c).await.unwrap()).await;
        assert_eq!(p["status"], "approved");
        let tok = p["grant_token"].as_str().unwrap().to_string();
        assert!(tok.starts_with("keyala_grant_"));
        if policy["mode"] != "ask" {
            let r = self
                .c
                .patch(format!(
                    "{}/v1/me/grants/{}",
                    self.base,
                    g["id"].as_str().unwrap()
                ))
                .bearer_auth(&self.sess)
                .json(&json!({"policy": policy}))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 200);
        }
        // token is delivered once
        assert!(json_of(poll(&self.c).await.unwrap())
            .await
            .get("grant_token")
            .is_none());
        tok
    }
    async fn chat(&self, tok: &str, wait: u32, body: Value) -> Response {
        self.c
            .post(format!("{}/v1/openai/chat/completions", self.base))
            .bearer_auth(tok)
            .header("X-Keyala-Wait", wait.to_string())
            .json(&body)
            .send()
            .await
            .unwrap()
    }
    async fn pending(&self) -> String {
        for _ in 0..100 {
            let l = self.user_get("/v1/me/requests?status=pending").await;
            if let Some(r) = l.as_array().unwrap().first() {
                return r["id"].as_str().unwrap().to_string();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("no pending request");
    }
    async fn wait_status(&self, id: &str, want: &str) -> Value {
        for _ in 0..100 {
            let r = self.user_get(&format!("/v1/me/requests/{id}")).await;
            if r["status"] == want {
                return r;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("request never reached {want}");
    }
}

fn msg() -> Value {
    json!({"model": "gpt-4o-mini", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 50})
}

#[tokio::test]
async fn first_grant_is_ask_only_per_user_and_app_even_after_revoke() {
    let t = T::new().await;
    assert_eq!(
        t.set_key("anthropic", "sk-ant-test-SECRET1234")
            .await
            .status(),
        201
    );
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "Same app"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let secret = app["app_secret"].as_str().unwrap();
    async fn new_code(t: &T, secret: &str, vendor: &str) -> String {
        let resp =
            t.c.post(format!("{}/v1/connect", t.base))
                .bearer_auth(secret)
                .json(&json!({"vendor": vendor}))
                .send()
                .await
                .unwrap();
        json_of(resp).await["connect_code"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    let first_code = new_code(&t, secret, "openai").await;
    let first_preview = t.user_get(&format!("/v1/me/connect/{first_code}")).await;
    assert_eq!(first_preview["requires_ask"], true);
    let rejected = t
        .user_post(
            &format!("/v1/me/connect/{first_code}/approve"),
            json!({"policy":{"mode":"budget","remaining_usd":2.0}}),
        )
        .await;
    assert_eq!(rejected.status(), 400);
    assert_eq!(
        json_of(rejected).await["error"]["type"],
        "policy_not_allowed_yet"
    );
    // Rejection rolled back the connect status, so ask can still be approved.
    let first = json_of(
        t.user_post(
            &format!("/v1/me/connect/{first_code}/approve"),
            json!({"policy":{"mode":"ask"}}),
        )
        .await,
    )
    .await;
    assert_eq!(first["policy"]["mode"], "ask");
    let first_id = first["id"].as_str().unwrap();
    assert_eq!(
        t.c.delete(format!("{}/v1/me/grants/{first_id}", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap()
            .status(),
        204
    );

    // Any grant history counts, including revoked grants and grants for another vendor.
    let later_code = new_code(&t, secret, "anthropic").await;
    let later_preview = t.user_get(&format!("/v1/me/connect/{later_code}")).await;
    assert_eq!(later_preview["requires_ask"], false);
    let later = t
        .user_post(
            &format!("/v1/me/connect/{later_code}/approve"),
            json!({"policy":{"mode":"trust"}}),
        )
        .await;
    assert_eq!(later.status(), 200);

    // History is scoped to the authenticated user, even for the same app.
    let other = json_of(
        t.c.post(format!("{}/v1/auth/dev", t.base))
            .json(&json!({"email":"other@b.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let other_session = other["session_token"].as_str().unwrap();
    let key = set_key_as(
        &t.c,
        &t.base,
        other_session,
        "openai",
        "sk-other-SECRET1234",
    )
    .await;
    assert_eq!(key.status(), 201);
    let other_code = new_code(&t, secret, "openai").await;
    let preview =
        t.c.get(format!("{}/v1/me/connect/{other_code}", t.base))
            .bearer_auth(other_session)
            .send()
            .await
            .unwrap();
    let preview = json_of(preview).await;
    assert_eq!(preview["requires_ask"], true);
    let rejected =
        t.c.post(format!("{}/v1/me/connect/{other_code}/approve", t.base))
            .bearer_auth(other_session)
            .json(&json!({"policy":{"mode":"count","remaining_count":3}}))
            .send()
            .await
            .unwrap();
    assert_eq!(rejected.status(), 400);
    assert_eq!(
        json_of(rejected).await["error"]["type"],
        "policy_not_allowed_yet"
    );
}

#[tokio::test]
async fn full_connect_flow_and_proxy_call() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let r = t.chat(&tok, 0, msg()).await;
    assert_eq!(r.status(), 200);
    let rid = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    let b = json_of(r).await;
    assert_eq!(b["object"], "chat.completion");
    assert!(b["usage"]["prompt_tokens"].as_i64().unwrap() > 0);
    let d = t.user_get(&format!("/v1/me/requests/{rid}")).await;
    assert_eq!(d["status"], "completed");
    assert!(d["actual_usd"].as_f64().unwrap() > 0.0);
    assert_eq!(d["payload"]["model"], "gpt-4o-mini");
    let grants = t.user_get("/v1/me/grants").await;
    assert_eq!(grants[0]["request_count"], 1);
    // grant poll endpoint
    let p = json_of(
        t.c.get(format!("{}/v1/requests/{rid}", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(p["status"], "completed");
    assert_eq!(p["response"]["object"], "chat.completion");
}

#[tokio::test]
async fn ask_held_then_approved() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let (t2, tok2) = (t.base.clone(), tok.clone());
    let call = tokio::spawn(async move {
        Client::new()
            .post(format!("{t2}/v1/openai/chat/completions"))
            .bearer_auth(tok2)
            .header("X-Keyala-Wait", "10")
            .json(&msg())
            .send()
            .await
            .unwrap()
    });
    let id = t.pending().await;
    let detail = t.user_get(&format!("/v1/me/requests/{id}")).await;
    assert_eq!(detail["payload"]["messages"][0]["content"], "hi");
    assert!(detail["estimated_usd"].as_f64().unwrap() > 0.0);
    assert_eq!(
        t.user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
            .await
            .status(),
        200
    );
    let r = call.await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["x-keyala-request-id"], id.as_str());
    assert_eq!(json_of(r).await["object"], "chat.completion");
}

#[tokio::test]
async fn deny_gives_403() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let (t2, tok2) = (t.base.clone(), tok.clone());
    let call = tokio::spawn(async move {
        Client::new()
            .post(format!("{t2}/v1/openai/chat/completions"))
            .bearer_auth(tok2)
            .header("X-Keyala-Wait", "10")
            .json(&msg())
            .send()
            .await
            .unwrap()
    });
    let id = t.pending().await;
    assert_eq!(
        t.user_post(&format!("/v1/me/requests/{id}/deny"), json!({}))
            .await
            .status(),
        200
    );
    let r = call.await.unwrap();
    assert_eq!(r.status(), 403);
    assert_eq!(json_of(r).await["error"]["type"], "keyala_denied");
}

#[tokio::test]
async fn wait_zero_202_then_approve_completes() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let r = t.chat(&tok, 0, msg()).await;
    assert_eq!(r.status(), 202);
    let b = json_of(r).await;
    assert_eq!(b["status"], "pending");
    let id = b["request_id"].as_str().unwrap().to_string();
    t.user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
        .await;
    let d = t.wait_status(&id, "completed").await;
    assert_eq!(d["response"]["object"], "chat.completion");
    let p = json_of(
        t.c.get(format!("{}/v1/requests/{id}", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(p["status"], "completed");
    assert!(p["response"].is_object());
}

#[tokio::test]
async fn count_policy_auto_approves_n_then_asks() {
    let t = T::new().await;
    let tok = t
        .grant("openai", json!({"mode": "count", "remaining_count": 2}))
        .await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 200);
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 200);
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    let g = t.user_get("/v1/me/grants").await;
    assert_eq!(g[0]["policy"]["remaining_count"], 0);
}

#[tokio::test]
async fn approve_with_count_policy_means_next_n() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    t.user_post(
        &format!("/v1/me/requests/{id}/approve"),
        json!({"policy": {"mode": "count", "remaining_count": 3}}),
    )
    .await;
    t.wait_status(&id, "completed").await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 200);
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 200);
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
}

#[tokio::test]
async fn budget_exhausts_and_failure_refunds() {
    let t = T::new().await;
    // gpt-4o-mini, max_tokens 50: estimate is a few hundredths of a cent; budget fits ~2 calls at 1000 max_tokens
    let big = json!({"model": "gpt-4o", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 1000}); // est ~ $0.010
    let tok = t
        .grant("openai", json!({"mode": "budget", "remaining_usd": 0.025}))
        .await;
    assert_eq!(t.chat(&tok, 0, big.clone()).await.status(), 200);
    // reservation (~$0.010) was settled to the tiny actual cost: nearly all budget is back
    let left = t.user_get("/v1/me/grants").await[0]["policy"]["remaining_usd"]
        .as_f64()
        .unwrap();
    assert!(
        left > 0.0245 && left < 0.025,
        "settled to actual cost: {left}"
    );
    // budget below the next reservation -> needs approval
    let r = t.user_get("/v1/me/grants").await;
    let gid = r[0]["id"].as_str().unwrap();
    let patch =
        t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .json(&json!({"policy": {"mode": "budget", "remaining_usd": 0.005}}))
            .send()
            .await
            .unwrap();
    assert_eq!(patch.status(), 200);
    assert_eq!(t.chat(&tok, 0, big.clone()).await.status(), 202);
    // upstream failure refunds the reservation
    let t2 = T::new().await;
    let tok2 = t2
        .grant("openai", json!({"mode": "budget", "remaining_usd": 1.0}))
        .await;
    let mut fail = big.clone();
    fail["messages"][0]["content"] = json!("KEYALA_MOCK_FAIL");
    let r = t2.chat(&tok2, 0, fail).await;
    assert_eq!(r.status(), 500);
    let left = t2.user_get("/v1/me/grants").await[0]["policy"]["remaining_usd"]
        .as_f64()
        .unwrap();
    assert!((left - 1.0).abs() < 1e-9, "reservation refunded: {left}");
}

#[tokio::test]
async fn validation_rejections() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let cases = [
        (
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":"x"}], "stream": true}),
            "streaming_unsupported",
        ),
        (
            json!({"model": "gpt-99", "messages": [{"role":"user","content":"x"}]}),
            "model_not_allowed",
        ),
        (
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":"x"}], "n": 2}),
            "unsupported_option",
        ),
        (
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":"x"}], "tools": []}),
            "unsupported_option",
        ),
        (
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":"x"}], "logit_bias": {}}),
            "unsupported_option",
        ),
        (
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":[{"type":"text","text":"x","cache_control":{}}]}]}),
            "unsupported_option",
        ),
        (
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":"x","tool_calls":[]}]}),
            "unsupported_option",
        ),
        (
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":"x"}], "response_format": {"type":"json_schema"}}),
            "unsupported_option",
        ),
        (
            json!({"model": "gpt-4o", "messages": [{"role":"tool","content":"x"}]}),
            "invalid_request",
        ),
        (
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":[{"type":"image_url","image_url":{"url":"http://x/y.png"}}]}]}),
            "unsupported_content",
        ),
        (
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":"x"}], "max_tokens": 999999}),
            "max_tokens_too_large",
        ),
    ];
    for (body, ty) in cases {
        let r = t.chat(&tok, 0, body).await;
        assert_eq!(r.status(), 400, "{ty}");
        assert_eq!(json_of(r).await["error"]["type"], ty);
    }
    // missing max_tokens gets the default injected and the call works
    let r = t
        .chat(
            &tok,
            0,
            json!({"model": "gpt-4o", "messages": [{"role":"user","content":"x"}]}),
        )
        .await;
    assert_eq!(r.status(), 200);
    let id = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id}")).await["payload"]["max_tokens"],
        1024
    );
}

#[tokio::test]
async fn keys_never_returned() {
    let t = T::new().await;
    let list =
        t.c.get(format!("{}/v1/me/keys", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
    assert!(list.contains("\"last4\":\"1234\""));
    assert!(!list.contains("SECRET") && !list.contains("sk-test"));
    let put = t
        .set_key("openai", "sk-test-OTHER5678")
        .await
        .text()
        .await
        .unwrap();
    assert!(!put.contains("OTHER") && put.contains("5678"));
    // also absent from request detail / grants after a call
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let r = t.chat(&tok, 0, msg()).await.text().await.unwrap();
    assert!(!r.contains("OTHER"));
}

#[tokio::test]
async fn grant_cannot_cross_vendors() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let r = t.c.post(format!("{}/v1/anthropic/messages", t.base)).bearer_auth(&tok)
        .json(&json!({"model": "claude-haiku-5-5", "max_tokens": 10, "messages": [{"role":"user","content":"x"}]})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    assert_eq!(json_of(r).await["error"]["type"], "vendor_mismatch");
}

#[tokio::test]
async fn anthropic_mock_shape() {
    let t = T::new().await;
    t.set_key("anthropic", "sk-ant-test-0000").await;
    let tok = t.grant("anthropic", json!({"mode": "trust"})).await;
    let r = t.c.post(format!("{}/v1/anthropic/messages", t.base)).bearer_auth(&tok)
        .json(&json!({"model": "claude-haiku-5-5", "system": "be brief", "messages": [{"role":"user","content":[{"type":"text","text":"hi"}]}]})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let b = json_of(r).await;
    assert_eq!(b["type"], "message");
    assert!(b["usage"]["input_tokens"].as_i64().unwrap() > 0);
}

#[tokio::test]
async fn double_approve_sends_once() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let path = format!("/v1/me/requests/{id}/approve");
    let (a, b) = tokio::join!(t.user_post(&path, json!({})), t.user_post(&path, json!({})));
    let mut codes = [a.status().as_u16(), b.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    t.wait_status(&id, "completed").await;
    assert_eq!(t.user_post(&path, json!({})).await.status(), 409);
    assert_eq!(t.user_get("/v1/me/grants").await[0]["request_count"], 1);
}

#[tokio::test]
async fn misc_auth_and_pages() {
    let t = T::new().await;
    assert_eq!(
        t.c.get(format!("{}/healthz", t.base))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "ok"
    );
    let r =
        t.c.get(format!("{}/v1/me/keys", t.base))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 401);
    assert_eq!(json_of(r).await["error"]["type"], "unauthorized");
    let page =
        t.c.get(format!("{}/connect/KY-ABCD", t.base))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
    assert!(page.contains("keyala://connect/KY-ABCD") && page.contains("Open in the Keyala app"));
    assert_eq!(
        t.c.get(format!("{}/connect/<script>", t.base))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        t.user_post("/v1/me/devices", json!({"apns_token": APNS_A}))
            .await
            .status(),
        204
    );
    // app registration is rate limited
    let mut last = 0;
    for _ in 0..11 {
        last =
            t.c.post(format!("{}/v1/apps", t.base))
                .json(&json!({"name": "x"}))
                .send()
                .await
                .unwrap()
                .status()
                .as_u16();
    }
    assert_eq!(last, 429);
}

#[tokio::test]
async fn sse_events_filtered_by_user() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let mut ev =
        t.c.get(format!("{}/v1/me/events", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap();
    assert_eq!(ev.status(), 200);
    t.chat(&tok, 0, msg()).await;
    let chunk = tokio::time::timeout(Duration::from_secs(5), ev.chunk())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let s = String::from_utf8_lossy(&chunk);
    assert!(s.contains("event: request.created"), "{s}");
}

#[tokio::test]
async fn request_history_cursor_is_stable_and_owner_scoped() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    for _ in 0..5 {
        assert_eq!(t.chat(&tok, 0, msg()).await.status(), 200);
    }
    let ask_tok = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&ask_tok, 0, msg()).await.status(), 202);

    // Force a timestamp tie so the ID tie-breaker is exercised on every page.
    let uid: String = sqlx::query_scalar("SELECT user_id FROM sessions WHERE token_hash=?")
        .bind(keyala_server::hash_token(&t.sess))
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    sqlx::query("UPDATE requests SET created_at='2026-11-14T00:00:00.000Z' WHERE user_id=?")
        .bind(&uid)
        .execute(&t.state.db)
        .await
        .unwrap();

    let all = t
        .user_get("/v1/me/requests?status=completed&limit=200")
        .await;
    let expected: Vec<String> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(expected.len(), 5);
    let mut found = Vec::new();
    let mut before = None;
    loop {
        let path = match &before {
            Some(id) => format!("/v1/me/requests?status=completed&limit=2&before_id={id}"),
            None => "/v1/me/requests?status=completed&limit=2".to_string(),
        };
        let page = t.user_get(&path).await;
        let rows = page.as_array().unwrap();
        assert!(rows.len() <= 2);
        for row in rows {
            assert!(row.get("payload").is_none());
            assert!(row.get("response").is_none());
            found.push(row["id"].as_str().unwrap().to_string());
        }
        if rows.len() < 2 {
            break;
        }
        before = Some(rows.last().unwrap()["id"].as_str().unwrap().to_string());
    }
    assert_eq!(
        found, expected,
        "pages must cover the ordered history without gaps or duplicates"
    );

    // A cursor is valid only for the authenticated owner; missing and foreign IDs are both 404.
    let second = json_of(
        t.c.post(format!("{}/v1/auth/dev", t.base))
            .json(&json!({"email":"other@b.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let other_sess = second["session_token"].as_str().unwrap();
    let foreign =
        t.c.get(format!(
            "{}/v1/me/requests?before_id={}",
            t.base, expected[0]
        ))
        .bearer_auth(other_sess)
        .send()
        .await
        .unwrap();
    assert_eq!(foreign.status(), 404);
    let missing =
        t.c.get(format!(
            "{}/v1/me/requests?before_id=missing-request",
            t.base
        ))
        .bearer_auth(&t.sess)
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), 404);
}

async fn user_b(t: &T) -> String {
    let r = json_of(
        t.c.post(format!("{}/v1/auth/dev", t.base))
            .json(&json!({"email": "b@b.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    r["session_token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn auth_isolation() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let tok2 = t.grant("openai", json!({"mode": "ask"})).await;
    let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let gid = t.user_get("/v1/me/grants").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let b = user_b(&t).await;
    let bget = |p: String| t.c.get(format!("{}{p}", t.base)).bearer_auth(&b).send();
    assert_eq!(
        bget("/v1/me/requests".into())
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap(),
        json!([])
    );
    assert_eq!(
        bget("/v1/me/grants".into())
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap(),
        json!([])
    );
    assert_eq!(
        bget(format!("/v1/me/requests/{id}"))
            .await
            .unwrap()
            .status(),
        404
    );
    for act in ["approve", "deny"] {
        let r =
            t.c.post(format!("{}/v1/me/requests/{id}/{act}", t.base))
                .bearer_auth(&b)
                .json(&json!({}))
                .send()
                .await
                .unwrap();
        assert_eq!(r.status(), 404);
    }
    assert_eq!(
        t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&b)
            .json(&json!({"policy":{"mode":"trust"}}))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        t.c.delete(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&b)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    // still pending for A
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id}")).await["status"],
        "pending"
    );
    // another grant cannot poll this request
    assert_eq!(
        t.c.get(format!("{}/v1/requests/{id}", t.base))
            .bearer_auth(&tok2)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    // token kinds are not interchangeable
    assert_eq!(t.chat(&t.sess, 0, msg()).await.status(), 401);
    assert_eq!(
        t.c.get(format!("{}/v1/me/keys", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    // x-api-key is only for anthropic proxy routes
    let r =
        t.c.post(format!("{}/v1/openai/chat/completions", t.base))
            .header("x-api-key", &tok)
            .json(&msg())
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 401);
}

#[tokio::test]
async fn revoke_denies_pending() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let gid = t.user_get("/v1/me/grants").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        t.c.delete(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id}")).await["status"],
        "denied"
    );
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 401);
}

#[tokio::test]
async fn deleted_key_fails_request_and_refunds() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let kid = key_id_of(&t.c, &t.base, &t.sess, "openai").await;
    t.c.delete(format!("{}/v1/me/keys/{kid}", t.base))
        .bearer_auth(&t.sess)
        .send()
        .await
        .unwrap();
    t.user_post(
        &format!("/v1/me/requests/{id}/approve"),
        json!({"policy": {"mode": "budget", "remaining_usd": 1.0}}),
    )
    .await;
    let d = t.wait_status(&id, "failed").await;
    assert_eq!(d["response"]["error"]["type"], "no_key");
    let left = t.user_get("/v1/me/grants").await[0]["policy"]["remaining_usd"]
        .as_f64()
        .unwrap();
    assert!((left - 1.0).abs() < 1e-9, "{left}");
}

#[tokio::test]
async fn replaced_key_is_used_at_send_time() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    t.set_key("openai", "sk-test-NEWKEY9999").await;
    t.user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
        .await;
    assert_eq!(
        t.wait_status(&id, "completed").await["response"]["mock_key_last4"],
        "9999"
    );
}

#[tokio::test]
async fn approve_needs_sufficient_allowance() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let big = json!({"model": "gpt-4o", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 1000}); // est ~ $0.010
    let id = json_of(t.chat(&tok, 0, big).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let path = format!("/v1/me/requests/{id}/approve");
    for pol in [
        json!({"mode": "budget", "remaining_usd": 0.001}),
        json!({"mode": "count", "remaining_count": 0}),
    ] {
        let r = t.user_post(&path, json!({"policy": pol})).await;
        assert_eq!(r.status(), 400);
        assert_eq!(json_of(r).await["error"]["type"], "insufficient_allowance");
        assert_eq!(
            t.user_get(&format!("/v1/me/requests/{id}")).await["status"],
            "pending"
        );
    }
    assert_eq!(
        t.user_get("/v1/me/grants").await[0]["policy"]["mode"],
        "ask"
    );
    assert_eq!(
        t.user_post(
            &path,
            json!({"policy": {"mode": "budget", "remaining_usd": 0.05}})
        )
        .await
        .status(),
        200
    );
}

#[tokio::test]
async fn policy_validation() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let _ = tok;
    let gid = t.user_get("/v1/me/grants").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    for pol in [
        json!({"mode": "budget", "remaining_usd": -1.0}),
        json!({"mode": "budget", "remaining_usd": 1e300}),
        json!({"mode": "budget", "remaining_usd": 10001.0}),
        json!({"mode": "count", "remaining_count": -5}),
        json!({"mode": "count", "remaining_count": 9_000_000_000_000_i64}),
        json!({"mode": "trust", "alert_usd_per_day": -0.5}),
        json!({"mode": "trust", "alert_usd_per_day": 1e30}),
        json!({"mode": "ask", "expires_at": "tomorrow"}),
    ] {
        let r =
            t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
                .bearer_auth(&t.sess)
                .json(&json!({"policy": pol}))
                .send()
                .await
                .unwrap();
        assert_eq!(r.status(), 400, "{pol}");
    }
}

#[tokio::test]
async fn verified_prices_work_outside_mock_and_haiku_long_prompt_tier() {
    use keyala_server::pricing::{actual_cost, lookup, validate};
    let mut body = json!({"model": "gpt-4o", "messages": [{"role": "user", "content": "x"}]});
    assert!(
        validate("openai", &mut body, false).is_ok(),
        "verified models must not need KEYALA_PRICES_VERIFIED"
    );
    let h = lookup("anthropic", "claude-haiku-5-5").unwrap();
    // 100K input tokens: short tier $0.10 -> 10_000 micro; 100_001: long tier $0.50 -> 50_001 micro (ceil).
    assert_eq!(
        actual_cost(
            "anthropic",
            h,
            &json!({"usage": {"input_tokens": 100_000, "output_tokens": 0}})
        ),
        Some(10_000)
    );
    assert_eq!(
        actual_cost(
            "anthropic",
            h,
            &json!({"usage": {"input_tokens": 100_001, "output_tokens": 0}})
        ),
        Some(50_001)
    );
    assert_eq!(
        actual_cost(
            "anthropic",
            h,
            &json!({"usage": {"input_tokens": 200_000, "output_tokens": 1_000_000}})
        ),
        Some(100_000 + 2_500_000)
    );
}

/// helper: make a pending request on an ask grant and force it to `approved` in the DB (simulates a
/// queued send), returning (request id, grant id).
async fn queued(t: &T, tok: &str) -> (String, String) {
    let id = json_of(t.chat(tok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let gid = t.user_get("/v1/me/grants").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    sqlx_exec(
        t,
        &format!("UPDATE requests SET status='approved', reserved_micro=5000 WHERE id='{id}'"),
    )
    .await;
    (id, gid)
}
async fn sqlx_exec(t: &T, q: &str) {
    // AppState exposes the pool
    sqlx_query(&t.state, q).await;
}
async fn sqlx_query(s: &AppState, q: &str) {
    s.db.execute(q).await.unwrap();
}
use sqlx::Executor;

#[tokio::test]
async fn revoked_grant_cannot_send_and_refunds() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let (id, gid) = queued(&t, &tok).await;
    t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
        .bearer_auth(&t.sess)
        .json(&json!({"policy": {"mode": "budget", "remaining_usd": 0.5}}))
        .send()
        .await
        .unwrap();
    sqlx_exec(&t, &format!("UPDATE requests SET policy_gen=(SELECT policy_gen FROM grants WHERE id='{gid}') WHERE id='{id}'")).await;
    assert_eq!(
        t.c.delete(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap()
            .status(),
        204
    );
    send_request(t.state.clone(), id.clone()).await;
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id}")).await["status"],
        "denied"
    );
    let rem: i64 = sqlx::query_scalar("SELECT remaining_micro FROM grants WHERE id=?")
        .bind(&gid)
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(rem, 505_000);
}

#[tokio::test]
async fn settlement_ignores_replaced_policy() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let (id, gid) = queued(&t, &tok).await; // request reserved under the old policy generation
    t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
        .bearer_auth(&t.sess)
        .json(&json!({"policy": {"mode": "budget", "remaining_usd": 0.5}}))
        .send()
        .await
        .unwrap();
    send_request(t.state.clone(), id.clone()).await;
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id}")).await["status"],
        "completed"
    );
    let rem: i64 = sqlx::query_scalar("SELECT remaining_micro FROM grants WHERE id=?")
        .bind(&gid)
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(
        rem, 500_000,
        "new allowance untouched by the old reservation's settlement"
    );
}

#[tokio::test]
async fn startup_sends_approved_and_marks_sending_uncertain() {
    let db = std::env::temp_dir().join(format!("mk-test-{}.db", keyala_server::rand_b64(8)));
    let cfg = || Config {
        database_url: format!("sqlite://{}?mode=rwc", db.display()),
        master_key: [7u8; 32],
        dev_login: true,
        vendor_mock: true,
        public_url: "http://x".into(),
        prices_verified: false,
        ..extra()
    };
    let s1 = build_state(cfg()).await.unwrap();
    let r =
        |email: &str| format!("INSERT INTO users (id,email,created_at) VALUES ('u','{email}','t')");
    s1.db.execute(r("a@b.co").as_str()).await.unwrap();
    for q in [
        "INSERT INTO apps (id,name,secret_hash,created_at) VALUES ('a','A','h','t')",
        "INSERT INTO grants (id,user_id,app_id,vendor,mode,created_at) VALUES ('g','u','a','openai','trust','t')",
    ] { s1.db.execute(q).await.unwrap(); }
    let (ct, nonce) = keyala_server::encrypt(
        &[7u8; 32],
        &keyala_server::legacy_key_aad("u", "openai"),
        "sk-test-ABCD1234",
    );
    sqlx::query("INSERT INTO api_keys (user_id,vendor,ciphertext,nonce,last4,created_at) VALUES ('u','openai',?,?,'1234','t')").bind(ct).bind(nonce).execute(&s1.db).await.unwrap();
    for (id, st) in [("r1", "approved"), ("r2", "sending")] {
        sqlx::query("INSERT INTO requests (id,grant_id,user_id,app_id,vendor,model,endpoint,status,estimated_micro,payload,created_at,expires_at) VALUES (?, 'g','u','a','openai','gpt-4o-mini','/x',?,10,?,'t','9999')")
            .bind(id).bind(st).bind(msg().to_string()).execute(&s1.db).await.unwrap();
    }
    let s2 = build_state(cfg()).await.unwrap();
    for _ in 0..100 {
        let st: String = sqlx::query_scalar("SELECT status FROM requests WHERE id='r1'")
            .fetch_one(&s2.db)
            .await
            .unwrap();
        if st == "completed" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let st = |id: &'static str| {
        sqlx::query_scalar::<_, String>("SELECT status FROM requests WHERE id=?")
            .bind(id)
            .fetch_one(&s2.db)
    };
    assert_eq!(st("r1").await.unwrap(), "completed");
    assert_eq!(st("r2").await.unwrap(), "uncertain");
    // the crash leaves its reason and time on the record (KEYALA-37 Phase 1)
    let (why, at): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT uncertain_reason, uncertain_at FROM requests WHERE id='r2'")
            .fetch_one(&s2.db)
            .await
            .unwrap();
    assert_eq!(why.as_deref(), Some("startup_recovery"));
    let logged: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM estimate_log WHERE outcome='uncertain' AND reason_code='startup_recovery'")
        .fetch_one(&s2.db).await.unwrap();
    assert_eq!(logged, 1);
    assert!(at.is_some());
}

#[tokio::test]
async fn anthropic_x_api_key_and_sdk_path() {
    let t = T::new().await;
    t.set_key("anthropic", "sk-ant-test-0000").await;
    let tok = t.grant("anthropic", json!({"mode": "trust"})).await;
    let body = json!({"model": "claude-haiku-5-5", "max_tokens": 10, "messages": [{"role":"user","content":"x"}]});
    for path in ["/v1/anthropic/messages", "/v1/anthropic/v1/messages"] {
        let r =
            t.c.post(format!("{}{path}", t.base))
                .header("x-api-key", &tok)
                .json(&body)
                .send()
                .await
                .unwrap();
        assert_eq!(r.status(), 200, "{path}");
    }
}

#[tokio::test]
async fn missing_usage_keeps_actual_null_and_charges_estimate() {
    let t = T::new().await;
    let tok = t
        .grant("openai", json!({"mode": "budget", "remaining_usd": 1.0}))
        .await;
    let body = json!({"model": "gpt-4o", "messages": [{"role": "user", "content": "KEYALA_MOCK_NOUSAGE"}], "max_tokens": 1000});
    let r = t.chat(&tok, 0, body).await;
    assert_eq!(r.status(), 200);
    let id = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    let d = t.user_get(&format!("/v1/me/requests/{id}")).await;
    assert!(d["actual_usd"].is_null());
    let est = d["estimated_usd"].as_f64().unwrap();
    let logged: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM estimate_log WHERE outcome='unmetered' AND reason_code='usage_missing' AND actual_micro IS NULL AND deviation_ppm IS NULL")
        .fetch_one(&t.state.db).await.unwrap();
    assert_eq!(logged, 1);
    let g = t.user_get("/v1/me/grants").await;
    assert!((g[0]["spent_usd"].as_f64().unwrap() - est).abs() < 1e-9);
    assert!((g[0]["policy"]["remaining_usd"].as_f64().unwrap() - (1.0 - est)).abs() < 1e-9);
}

// ---------- Sign in with Apple ----------
const RSA_PEM: &str = include_str!("fixtures/test_rsa_private.pem");
const RSA_N: &str = "4THxC83HyIW-SGwL1LK6E4ZjnFFjoBoYqWXnPOOXxmjYyUvEmxqb68lVvcbz0K-fpdTLTQCL6dSZkuutLYwzgMMwL1-9Z0HJHjnWTVk-Xq4WtAiZ-Gmeg-gj8n4C9DgpnRN0VOkOqXFMxWnQGiRdaH5AL45Yvyab0ENumIO4Hc6alaSfuEozHGI3uTbtcP2u2_Bad67DH5fDbQV8CJMRlh0UIpjUbShc4xnEkhU5RYty_83VKr76Mm4uNEVjd76OKg1wAAXSfHSxxX7j7hebk74Vk2-99vz6z3-hUNShZmQGpQNFExRjfx3ucyano5_N_2rKGD-IAWZCBXwfs1Gz_w";

/// server whose Apple JWKS is served locally (counting fetches); returns (base, client, jwks fetch count)
async fn apple_server(
    kid_served: &'static str,
) -> (
    String,
    Client,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let h2 = hits.clone();
    let jwks = json!({"keys": [{"kty": "RSA", "kid": kid_served, "use": "sig", "alg": "RS256", "n": RSA_N, "e": "AQAB"}]});
    let app = axum::Router::new().route(
        "/keys",
        axum::routing::get(move || {
            h2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let j = jwks.clone();
            async move { axum::Json(j) }
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let jurl = format!("http://{}/keys", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let db = std::env::temp_dir().join(format!("mk-test-{}.db", keyala_server::rand_b64(8)));
    let cfg = Config {
        database_url: format!("sqlite://{}?mode=rwc", db.display()),
        master_key: [7u8; 32],
        vendor_mock: true,
        google_jwks_url: jurl.clone(),
        google_client_ids: vec!["gid.apps.googleusercontent.com".into()],
        apple_jwks_url: jurl,
        email_mock: true,
        ..extra()
    };
    let state = build_state(cfg).await.unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = router(state);
    tokio::spawn(async move {
        axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>())
            .await
            .unwrap()
    });
    (base, Client::new(), hits)
}

fn apple_token(
    kid: &str,
    sub: &str,
    aud: &str,
    iss: &str,
    exp_delta: i64,
    email: Option<&str>,
) -> String {
    let mut h = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
    h.kid = Some(kid.into());
    let exp = chrono_now() + exp_delta;
    let mut c = json!({"iss": iss, "aud": aud, "sub": sub, "exp": exp, "iat": exp - 100});
    if let Some(e) = email {
        c["email"] = e.into();
    }
    jsonwebtoken::encode(
        &h,
        &c,
        &jsonwebtoken::EncodingKey::from_rsa_pem(RSA_PEM.as_bytes()).unwrap(),
    )
    .unwrap()
}
fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

#[tokio::test]
async fn apple_login_verifies_token() {
    let (base, c, hits) = apple_server("k1").await;
    let iss = "https://appleid.apple.com";
    let login = |tok: String| {
        let (c, base) = (c.clone(), base.clone());
        async move {
            c.post(format!("{base}/v1/auth/apple"))
                .json(&json!({"id_token": tok}))
                .send()
                .await
                .unwrap()
        }
    };
    let ok = login(apple_token(
        "k1",
        "001.abc",
        "app.keyala.ios",
        iss,
        600,
        Some("me@icloud.com"),
    ))
    .await;
    assert_eq!(ok.status(), 200);
    let j = json_of(ok).await;
    assert_eq!(j["user"]["email"], "me@icloud.com");
    let sess = j["session_token"].as_str().unwrap();
    assert_eq!(
        c.get(format!("{base}/v1/me/keys"))
            .bearer_auth(sess)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    // same sub => same user, even if the email claim changes
    let j2 = json_of(
        login(apple_token(
            "k1",
            "001.abc",
            "app.keyala.ios",
            iss,
            600,
            Some("other@icloud.com"),
        ))
        .await,
    )
    .await;
    assert_eq!(j2["user"]["id"], j["user"]["id"]);
    // JWKS cached across logins
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    // a different sub with a taken email must not attach to the existing account
    let j3 = json_of(
        login(apple_token(
            "k1",
            "001.zzz",
            "app.keyala.ios",
            iss,
            600,
            Some("me@icloud.com"),
        ))
        .await,
    )
    .await;
    assert_ne!(j3["user"]["id"], j["user"]["id"]);
    // rejections
    for (name, tok) in [
        (
            "wrong aud",
            apple_token("k1", "s", "com.evil.app", iss, 600, None),
        ),
        (
            "wrong iss",
            apple_token(
                "k1",
                "s",
                "app.keyala.ios",
                "https://evil.example",
                600,
                None,
            ),
        ),
        (
            "expired",
            apple_token("k1", "s", "app.keyala.ios", iss, -3600, None),
        ),
        (
            "unknown kid",
            apple_token("nope", "s", "app.keyala.ios", iss, 600, None),
        ),
        ("garbage", "not.a.jwt".to_string()),
    ] {
        let r = login(tok).await;
        assert_eq!(r.status(), 401, "{name}");
    }
}

// ---------- reservation ceiling & idempotency ----------

#[tokio::test]
async fn reservation_is_a_real_upper_bound() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let bodies = [
        r##"!@#$%^&*()_+-=[]{}|;':",./<>?~`\"##.repeat(100),
        "你好世界こんにちは안녕하세요😀🎉🔥".repeat(80),
        "x".to_string(),
    ];
    for (i, text) in bodies.iter().enumerate() {
        let mut m = json!({"role": "user", "content": text});
        if i == 2 {
            m["name"] = json!("n".repeat(4000)); // long OpenAI `name`
        }
        let body = json!({"model": "gpt-4o", "messages": [m], "max_tokens": 50});
        let mut norm = body.clone();
        let chk = keyala_server::pricing::validate("openai", &mut norm, true).unwrap();
        let sent_bytes = norm.to_string().len() as i64;
        let (ip, op) = chk.model.rates(sent_bytes);
        let ceiling =
            keyala_server::pricing::cost(sent_bytes, ip) + keyala_server::pricing::cost(50, op);
        assert!(
            chk.estimate_micro >= ceiling,
            "case {i}: {} < {ceiling}",
            chk.estimate_micro
        );
        // mock reports prompt_tokens = payload bytes (worst case): actual must never exceed the reservation
        let r = t.chat(&tok, 0, body).await;
        assert_eq!(r.status(), 200);
        let rid = r.headers()["x-keyala-request-id"]
            .to_str()
            .unwrap()
            .to_string();
        let b = json_of(r).await;
        assert_eq!(b["usage"]["prompt_tokens"], sent_bytes);
        let d = t.user_get(&format!("/v1/me/requests/{rid}")).await;
        assert!(
            d["actual_usd"].as_f64().unwrap() <= d["estimated_usd"].as_f64().unwrap(),
            "case {i}"
        );
    }
}

#[tokio::test]
async fn idempotency_key_dedupes_and_conflicts() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let post = |key: &'static str, body: Value| {
        t.c.post(format!("{}/v1/openai/chat/completions", t.base))
            .bearer_auth(&tok)
            .header("Idempotency-Key", key)
            .header("X-Keyala-Wait", "0")
            .json(&body)
            .send()
    };
    let r1 = post("k1", msg()).await.unwrap();
    assert_eq!(r1.status(), 200);
    let id1 = r1.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    let r2 = post("k1", msg()).await.unwrap();
    assert_eq!(r2.status(), 200);
    assert_eq!(r2.headers()["x-keyala-request-id"].to_str().unwrap(), id1);
    assert_eq!(json_of(r2).await["object"], "chat.completion");
    // same key, different body
    let mut other = msg();
    other["messages"][0]["content"] = json!("different");
    let r3 = post("k1", other).await.unwrap();
    assert_eq!(r3.status(), 409);
    assert_eq!(json_of(r3).await["error"]["type"], "idempotency_conflict");
    // bad keys
    let long: &'static str = Box::leak("k".repeat(129).into_boxed_str());
    assert_eq!(post(long, msg()).await.unwrap().status(), 400);
    // another key is a new request
    assert_eq!(post("k2", msg()).await.unwrap().status(), 200);
    assert_eq!(t.user_get("/v1/me/grants").await[0]["request_count"], 2);
    assert_eq!(
        t.user_get("/v1/me/requests")
            .await
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn concurrent_duplicates_send_once() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let calls = (0..5).map(|_| {
        t.c.post(format!("{}/v1/openai/chat/completions", t.base))
            .bearer_auth(&tok)
            .header("Idempotency-Key", "same")
            .json(&msg())
            .send()
    });
    let rs = futures_join(calls).await;
    let mut ids = std::collections::HashSet::new();
    for r in rs {
        let r = r.unwrap();
        assert_eq!(r.status(), 200);
        ids.insert(
            r.headers()["x-keyala-request-id"]
                .to_str()
                .unwrap()
                .to_string(),
        );
    }
    assert_eq!(ids.len(), 1);
    assert_eq!(t.user_get("/v1/me/grants").await[0]["request_count"], 1);
    assert_eq!(
        t.user_get("/v1/me/requests")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

async fn futures_join<F: std::future::Future + Send + 'static>(
    fs: impl Iterator<Item = F>,
) -> Vec<F::Output>
where
    F::Output: Send + 'static,
{
    let hs: Vec<_> = fs.map(tokio::spawn).collect();
    let mut out = vec![];
    for h in hs {
        out.push(h.await.unwrap());
    }
    out
}

#[tokio::test]
async fn idempotent_repeat_while_pending_creates_one_request() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let post = || {
        t.c.post(format!("{}/v1/openai/chat/completions", t.base))
            .bearer_auth(&tok)
            .header("Idempotency-Key", "p1")
            .header("X-Keyala-Wait", "0")
            .json(&msg())
            .send()
    };
    let a = json_of(post().await.unwrap()).await;
    let b = json_of(post().await.unwrap()).await;
    assert_eq!(a["status"], "pending");
    assert_eq!(a["request_id"], b["request_id"]);
    assert_eq!(
        t.user_get("/v1/me/requests?status=pending")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

// ---------- public (browser) clients ----------

const ORIGIN: &str = "https://demo.example.com";

#[test]
fn origin_validation() {
    for ok in [
        "https://a.github.io",
        "https://x.com:8443",
        "http://localhost:3001",
        "http://127.0.0.1:3001",
        "http://[::1]:5000",
    ] {
        assert!(origin_ok(ok), "{ok}");
    }
    for bad in [
        "http://example.com",
        "https://a.io/",
        "https://a.io/path",
        "https://A.io",
        "ftp://a.io",
        "https://",
        "http://localhost.evil.com",
        "null",
        "",
    ] {
        assert!(!origin_ok(bad), "{bad}");
    }
}

#[tokio::test]
async fn public_client_connect_and_cors() {
    let t = T::new().await;
    let b = &t.base;
    // invalid origins rejected at registration
    for o in [
        json!([]),
        json!(["http://example.com"]),
        json!(["https://a.io/x"]),
    ] {
        let r =
            t.c.post(format!("{b}/v1/apps"))
                .json(&json!({"name": "X", "allowed_origins": o}))
                .send()
                .await
                .unwrap();
        assert_eq!(r.status(), 400, "{o}");
    }
    let app = json_of(
        t.c.post(format!("{b}/v1/apps"))
            .json(&json!({"name": "Static", "allowed_origins": [ORIGIN]}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let app_id = app["app_id"].as_str().unwrap();
    let connect = |origin: Option<&str>, id: &str| {
        let mut r =
            t.c.post(format!("{b}/v1/connect"))
                .json(&json!({"vendor": "openai", "app_id": id}));
        if let Some(o) = origin {
            r = r.header("origin", o);
        }
        r.send()
    };
    // wrong or missing origin, unknown app
    for (o, id) in [
        (Some("https://evil.example"), app_id),
        (None, app_id),
        (Some(ORIGIN), "app_nope"),
    ] {
        let r = connect(o, id).await.unwrap();
        assert_eq!(r.status(), 403);
        assert_eq!(json_of(r).await["error"]["type"], "origin_not_allowed");
    }
    let r = connect(Some(ORIGIN), app_id).await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["access-control-allow-origin"], "*");
    let c = json_of(r).await;
    let (code, cs) = (
        c["connect_code"].as_str().unwrap(),
        c["connect_secret"].as_str().unwrap(),
    );
    assert!(cs.starts_with("keyala_cs_"));
    let poll = |tok: &str| {
        t.c.get(format!("{b}/v1/connect/{code}"))
            .bearer_auth(tok)
            .send()
    };
    // the code alone (or another code's secret) never claims the grant
    assert_eq!(
        t.c.get(format!("{b}/v1/connect/{code}"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(poll("keyala_cs_wrong").await.unwrap().status(), 404);
    assert_eq!(json_of(poll(cs).await.unwrap()).await["status"], "pending");
    // the phone sees where the connect came from
    let prev = t.user_get(&format!("/v1/me/connect/{code}")).await;
    assert_eq!(prev["origin"], ORIGIN);
    assert_eq!(prev["app"]["name"], "Static");
    assert_eq!(prev["requires_ask"], true);
    let denied_wide = t
        .user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"policy": {"mode": "trust"}}),
        )
        .await;
    assert_eq!(denied_wide.status(), 400);
    assert_eq!(
        json_of(denied_wide).await["error"]["type"],
        "policy_not_allowed_yet"
    );
    let first_grant = json_of(
        t.user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"policy": {"mode": "ask"}}),
        )
        .await,
    )
    .await;
    assert_eq!(first_grant["policy"]["mode"], "ask");
    let r =
        t.c.patch(format!(
            "{b}/v1/me/grants/{}",
            first_grant["id"].as_str().unwrap()
        ))
        .bearer_auth(&t.sess)
        .json(&json!({"policy": {"mode": "trust"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let p = json_of(poll(cs).await.unwrap()).await;
    let grant = p["grant_token"].as_str().unwrap();
    assert!(
        json_of(poll(cs).await.unwrap())
            .await
            .get("grant_token")
            .is_none(),
        "token is shown once"
    );
    // the browser can call the proxy and read the request id
    let r =
        t.c.post(format!("{b}/v1/openai/chat/completions"))
            .header("origin", ORIGIN)
            .bearer_auth(grant)
            .json(&json!({"model": "gpt-4o-mini", "messages": [{"role": "user", "content": "hi"}]}))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["access-control-allow-origin"], "*");
    assert_eq!(
        r.headers()["access-control-expose-headers"],
        "x-keyala-request-id, x-request-id"
    );
    // preflight on developer routes; none on user routes
    let pre = |p: &str| {
        t.c.request(reqwest::Method::OPTIONS, format!("{b}{p}"))
            .header("origin", ORIGIN)
            .header("access-control-request-method", "POST")
            .header(
                "access-control-request-headers",
                "authorization,content-type,idempotency-key,x-keyala-wait",
            )
            .send()
    };
    let r = pre("/v1/openai/chat/completions").await.unwrap();
    assert_eq!(r.status(), 204);
    assert_eq!(
        r.headers()["access-control-allow-headers"],
        "authorization,content-type,idempotency-key,x-keyala-wait"
    );
    assert_eq!(pre("/v1/connect").await.unwrap().status(), 204);
    let r = pre("/v1/me/keys").await.unwrap();
    assert!(r.headers().get("access-control-allow-origin").is_none());
    // server apps are unchanged: no connect_secret, and no Origin needed
    let srv = json_of(
        t.c.post(format!("{b}/v1/apps"))
            .json(&json!({"name": "Server"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let c = json_of(
        t.c.post(format!("{b}/v1/connect"))
            .bearer_auth(srv["app_secret"].as_str().unwrap())
            .json(&json!({"vendor": "openai"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert!(c.get("connect_secret").is_none() && c["connect_code"].is_string());
    // a server app cannot be used from a browser by id
    let r = connect(Some(ORIGIN), srv["app_id"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
}

#[tokio::test]
async fn declared_public_apps_are_seeded_and_updated() {
    let app = |name: &str| PublicApp {
        id: "app_resume_tailor".into(),
        name: name.into(),
        homepage: None,
        allowed_origins: vec![ORIGIN.into()],
    };
    let (b, c, state) = server_with(vec![app("Resume Tailor")]).await;
    let r = c
        .post(format!("{b}/v1/connect"))
        .header("origin", ORIGIN)
        .json(&json!({"vendor": "anthropic", "app_id": "app_resume_tailor"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    // a restart with a changed declaration updates the row instead of failing
    let mut cfg = Config {
        database_url: state.cfg.database_url.clone(),
        master_key: [7u8; 32],
        public_apps: vec![app("Renamed")],
        ..extra()
    };
    cfg.vendor_mock = true;
    let s2 = build_state(cfg).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT name FROM apps WHERE id='app_resume_tailor'")
        .fetch_one(&s2.db)
        .await
        .unwrap();
    assert_eq!(name, "Renamed");
}

#[tokio::test]
async fn public_connect_is_rate_limited() {
    let app = PublicApp {
        id: "app_rl".into(),
        name: "RL".into(),
        homepage: None,
        allowed_origins: vec![ORIGIN.into()],
    };
    let (b, c, _) = server_with(vec![app]).await;
    let mut last = 0;
    for _ in 0..21 {
        last = c
            .post(format!("{b}/v1/connect"))
            .header("origin", ORIGIN)
            .json(&json!({"vendor": "openai", "app_id": "app_rl"}))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16();
    }
    assert_eq!(last, 429);
}

#[tokio::test]
async fn developer_app_info_rotation_and_report() {
    let t = T::new().await;
    let r =
        t.c.request(reqwest::Method::OPTIONS, format!("{}/v1/apps", t.base))
            .header("origin", "https://x.dev")
            .header("access-control-request-method", "POST")
            .send()
            .await
            .unwrap();
    assert_eq!(r.headers()["access-control-allow-origin"], "*");
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "Reports", "allowed_origins": ["https://x.dev"]}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let secret = app["app_secret"].as_str().unwrap().to_string();
    let info = json_of(
        t.c.get(format!("{}/v1/app", t.base))
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        (info["name"].as_str(), info["allowed_origins"][0].as_str()),
        (Some("Reports"), Some("https://x.dev"))
    );
    // empty report: every day present, zeros
    let rep = json_of(
        t.c.get(format!("{}/v1/app/report?days=7", t.base))
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(rep["daily"].as_array().unwrap().len(), 7);
    assert_eq!(rep["totals"]["requests"], 0);
    assert_eq!(
        t.c.get(format!("{}/v1/app/report?days=0", t.base))
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap()
            .status(),
        400
    );

    // connect approved from a phone in Japan, then 2 completed calls and 1 denied
    let conn = json_of(
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(&secret)
            .json(&json!({"vendor": "openai"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap();
    let r =
        t.c.post(format!("{}/v1/me/connect/{code}/approve", t.base))
            .bearer_auth(&t.sess)
            .header("cf-ipcountry", "jp")
            .json(&json!({"policy": {"mode": "ask"}}))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 200);
    let tok = json_of(
        t.c.get(format!("{}/v1/connect/{code}", t.base))
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap(),
    )
    .await["grant_token"]
        .as_str()
        .unwrap()
        .to_string();
    for decision in ["approve", "approve", "deny"] {
        assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
        let id = t.pending().await;
        assert_eq!(
            t.user_post(&format!("/v1/me/requests/{id}/{decision}"), json!({}))
                .await
                .status(),
            200
        );
        t.wait_status(
            &id,
            if decision == "approve" {
                "completed"
            } else {
                "denied"
            },
        )
        .await;
    }

    // rotation: old secret stops working
    let new = json_of(
        t.c.post(format!("{}/v1/app/secret", t.base))
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap(),
    )
    .await["app_secret"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        t.c.get(format!("{}/v1/app", t.base))
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );

    let rep = json_of(
        t.c.get(format!("{}/v1/app/report", t.base))
            .bearer_auth(&new)
            .send()
            .await
            .unwrap(),
    )
    .await;
    let tot = &rep["totals"];
    assert_eq!(
        (
            tot["requests"].as_i64(),
            tot["completed"].as_i64(),
            tot["denied"].as_i64(),
            tot["users"].as_i64(),
            tot["new_users"].as_i64()
        ),
        (Some(3), Some(2), Some(1), Some(1), Some(1))
    );
    assert!(
        tot["cost_usd"].as_f64().unwrap() > 0.0
            && tot["input_tokens"].as_i64().unwrap() > 0
            && tot["output_tokens"].as_i64().unwrap() > 0
    );
    assert_eq!(tot["unmetered"], 0);
    assert_eq!(rep["daily"].as_array().unwrap().len(), 30);
    assert_eq!(rep["daily"][29]["requests"], 3);
    let hours = rep["hours_utc"].as_array().unwrap();
    assert_eq!((hours.len(), hours[0].as_array().unwrap().len()), (7, 24));
    let now = chrono::Utc::now();
    use chrono::{Datelike, Timelike};
    let cell = |t: chrono::DateTime<chrono::Utc>| {
        hours[t.weekday().num_days_from_sunday() as usize][t.hour() as usize]
            .as_i64()
            .unwrap()
    };
    assert_eq!(
        hours
            .iter()
            .flat_map(|r| r.as_array().unwrap())
            .map(|v| v.as_i64().unwrap())
            .sum::<i64>(),
        3
    );
    let earlier = now - chrono::Duration::minutes(5); // the test may straddle an hour boundary
    assert_eq!(
        cell(now)
            + if earlier.hour() != now.hour() {
                cell(earlier)
            } else {
                0
            },
        3,
        "calls land in the current UTC hour"
    );
    assert_eq!(rep["models"][0]["model"], "gpt-4o-mini");
    assert_eq!(rep["models"][0]["completed"], 2);
    assert_eq!(
        rep["countries"],
        json!([{"country": "JP", "users": 1, "requests": 3, "cost_usd": tot["cost_usd"]}])
    );
    let s = rep.to_string();
    assert!(
        !s.contains(&t.sess) && !s.contains("a@b.co") && !s.contains("\"hi\""),
        "report leaks user data"
    );

    // another app sees none of it
    let other = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "Other"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let rep = json_of(
        t.c.get(format!("{}/v1/app/report", t.base))
            .bearer_auth(other["app_secret"].as_str().unwrap())
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(rep["totals"]["requests"], 0);
    assert_eq!(rep["countries"], json!([]));
}

#[tokio::test]
async fn app_secret_survives_database_reset_and_rotation_wins() {
    let t = T::new().await;
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "Durable", "allowed_origins": ["https://d.dev"]}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let old = app["app_secret"].as_str().unwrap().to_string();
    let get = |s: &str| t.c.get(format!("{}/v1/app", t.base)).bearer_auth(s).send();
    let wipe = || async {
        sqlx_query(&t.state, "DELETE FROM connect_codes WHERE app_id IN (SELECT id FROM apps WHERE name='Durable'); DELETE FROM apps WHERE name='Durable'").await
    };

    // free-plan reset: the app row is gone, the token brings it back with its settings
    wipe().await;
    let info = json_of(get(&old).await.unwrap()).await;
    assert_eq!(
        (
            info["app_id"].as_str(),
            info["name"].as_str(),
            info["allowed_origins"][0].as_str()
        ),
        (
            app["app_id"].as_str(),
            Some("Durable"),
            Some("https://d.dev")
        )
    );
    // and it can connect again
    assert_eq!(
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(&old)
            .json(&json!({"vendor": "openai"}))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );

    // rotate, reset, then the leaked old token arrives first: the newer token still takes over
    let new = json_of(
        t.c.post(format!("{}/v1/app/secret", t.base))
            .bearer_auth(&old)
            .send()
            .await
            .unwrap(),
    )
    .await["app_secret"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(get(&old).await.unwrap().status(), 401);
    wipe().await;
    assert_eq!(get(&old).await.unwrap().status(), 200);
    assert_eq!(get(&new).await.unwrap().status(), 200);
    assert_eq!(get(&old).await.unwrap().status(), 401);

    // tampered or foreign tokens are refused
    let mut bad = new.clone().into_bytes();
    let i = bad.len() - 5;
    bad[i] = if bad[i] == b'A' { b'B' } else { b'A' };
    assert_eq!(
        get(&String::from_utf8(bad).unwrap())
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        get("keyala_app_not-a-real-token").await.unwrap().status(),
        401
    );
}

#[tokio::test]
async fn password_login_single_operator_account() {
    use sha2::{Digest, Sha256};
    // no operator account configured: user web passwords still work, so it answers 401 rather than 404
    let (base, c, _) = server().await;
    let r = c
        .post(format!("{base}/v1/auth/password"))
        .json(&json!({"username": "qa", "password": "x"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);

    let pw = "correct-horse-battery-staple-9f3a";
    let (base, c, _) = serve(Config {
        password_login: Some(("staging-qa".into(), Sha256::digest(pw).into())),
        dev_login: false,
        ..test_cfg()
    })
    .await;
    let login = |u: &'static str, p: &'static str| {
        c.post(format!("{base}/v1/auth/password"))
            .json(&json!({"username": u, "password": p}))
            .send()
    };
    for (u, p) in [("staging-qa", "wrong"), ("other", pw), ("staging-qa", "")] {
        let r = login(u, p).await.unwrap();
        assert_eq!(r.status(), 401);
        assert_eq!(json_of(r).await["error"]["type"], "invalid_credentials");
    }
    let a = json_of(login("Staging-QA", pw).await.unwrap()).await;
    let b = json_of(login("staging-qa", pw).await.unwrap()).await;
    assert_eq!(a["user"]["email"], "staging-qa@password.invalid");
    assert_eq!(a["user"]["id"], b["user"]["id"]);
    let sess = a["session_token"].as_str().unwrap();
    assert_eq!(
        c.get(format!("{base}/v1/me/keys"))
            .bearer_auth(sess)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    // dev login stays off; 10 attempts per 10 min per address (5 used above)
    assert_eq!(
        c.post(format!("{base}/v1/auth/dev"))
            .json(&json!({"email": "staging-qa@password.invalid"}))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    for _ in 0..5 {
        login("staging-qa", "wrong").await.unwrap();
    }
    assert_eq!(login("staging-qa", pw).await.unwrap().status(), 429);
}

#[tokio::test]
async fn key_shape_and_vendor_check() {
    let t = T::new().await;
    for (v, k) in [
        ("openai", "sk-ant-api03-wrongvendor"),
        ("openai", "sk-admin-orgwide1234"),
        ("anthropic", "sk-proj-wrongvendor1"),
        ("anthropic", "sk-ant-admin01-orgwide"),
        ("openai", "sk-proj-KEYALA_MOCK_INVALID"),
    ] {
        let r = t.set_key(v, k).await;
        assert_eq!(r.status(), 400, "{v} {k}");
        assert_eq!(json_of(r).await["error"]["type"], "invalid_key");
    }
    let keys = t.user_get("/v1/me/keys").await;
    assert_eq!(
        keys[0]["last4"], "1234",
        "rejected keys never replace the stored one"
    );
    // 403 may be a restricted key without the models-list permission: saved, but not claimed as checked
    let k = json_of(t.set_key("openai", "sk-proj-KEYALA_MOCK_RESTRICTED9").await).await;
    assert_eq!(
        (k["last4"].as_str(), k["check"]["result"].as_str()),
        (Some("TED9"), Some("unverified"))
    );
    let k = json_of(t.set_key("openai", "sk-proj-fine00001234").await).await;
    assert_eq!(k["check"]["result"], "valid");
}

#[tokio::test]
async fn key_enrollment_from_a_computer() {
    let t = T::new().await;
    let other = json_of(
        t.c.post(format!("{}/v1/auth/dev", t.base))
            .json(&json!({"email": "x@y.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await["session_token"]
        .as_str()
        .unwrap()
        .to_string();
    let start = || async {
        json_of(
            t.c.post(format!("{}/v1/enroll", t.base))
                .json(&json!({"vendor": "anthropic"}))
                .send()
                .await
                .unwrap(),
        )
        .await
    };
    let e = start().await;
    let (id, sec) = (
        e["enroll_id"].as_str().unwrap().to_string(),
        e["enroll_secret"].as_str().unwrap().to_string(),
    );
    assert!(
        sec.starts_with("keyala_es_")
            && e["enroll_url"]
                .as_str()
                .unwrap()
                .ends_with(&format!("/enroll/{id}"))
    );
    let b = |p: &str| format!("{}{p}", t.base);
    let poll = || async {
        json_of(
            t.c.get(b(&format!("/v1/enroll/{id}")))
                .bearer_auth(&sec)
                .send()
                .await
                .unwrap(),
        )
        .await
    };
    let upload = |k: &'static str| {
        t.c.post(b(&format!("/v1/enroll/{id}/key")))
            .bearer_auth(&sec)
            .json(&json!({"api_key": k}))
            .send()
    };
    assert_eq!(poll().await["status"], "pending");
    // the browser cannot upload before a phone claims it, and needs the secret
    assert_eq!(
        upload("sk-ant-api03-early0000").await.unwrap().status(),
        409
    );
    assert_eq!(
        t.c.get(b(&format!("/v1/enroll/{id}")))
            .bearer_auth("keyala_es_wrong")
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    // phone: preview + claim; a second account can no longer see or claim it
    assert_eq!(
        t.user_get(&format!("/v1/me/enroll/{id}")).await["vendor"],
        "anthropic"
    );
    assert_eq!(
        t.user_post(&format!("/v1/me/enroll/{id}/claim"), json!({}))
            .await
            .status(),
        200
    );
    assert_eq!(
        t.c.post(b(&format!("/v1/me/enroll/{id}/claim")))
            .bearer_auth(&other)
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        t.c.get(b(&format!("/v1/me/enroll/{id}")))
            .bearer_auth(&other)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    // confirm before upload is refused; a wrong-vendor key is refused at upload
    assert_eq!(
        t.user_post(&format!("/v1/me/enroll/{id}/confirm"), json!({}))
            .await
            .status(),
        409
    );
    assert_eq!(upload("sk-proj-openai000000").await.unwrap().status(), 400);
    let u = json_of(upload("sk-ant-api03-firstAAAA").await.unwrap()).await;
    assert_eq!(
        (u["status"].as_str(), u["last4"].as_str()),
        (Some("submitted"), Some("AAAA"))
    );
    // the candidate is immutable once submitted: what the phone reviews is what it saves
    assert_eq!(
        upload("sk-ant-api03-secondBBBB").await.unwrap().status(),
        409
    );
    assert_eq!(
        t.user_get(&format!("/v1/me/enroll/{id}")).await["last4"],
        "AAAA"
    );
    assert_eq!(
        t.c.post(b(&format!("/v1/me/enroll/{id}/confirm")))
            .bearer_auth(&other)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let k = json_of(
        t.user_post(&format!("/v1/me/enroll/{id}/confirm"), json!({}))
            .await,
    )
    .await;
    assert_eq!(
        (k["vendor"].as_str(), k["last4"].as_str()),
        (Some("anthropic"), Some("AAAA"))
    );
    assert_eq!(poll().await["status"], "saved");
    // single use: no second confirm, no further upload, ciphertext wiped
    assert_eq!(
        t.user_post(&format!("/v1/me/enroll/{id}/confirm"), json!({}))
            .await
            .status(),
        409
    );
    assert_eq!(
        upload("sk-ant-api03-thirdCCCC").await.unwrap().status(),
        409
    );
    let ct: Option<Vec<u8>> = sqlx::query_scalar("SELECT ciphertext FROM enrollments WHERE id=?")
        .bind(&id)
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert!(ct.is_none());
    // the saved key is the one the proxy uses
    let keys = t.user_get("/v1/me/keys").await;
    assert!(keys
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k["vendor"] == "anthropic" && k["last4"] == "AAAA"));

    // cancel on the phone wipes an uploaded key
    let e = start().await;
    let (id2, sec2) = (
        e["enroll_id"].as_str().unwrap().to_string(),
        e["enroll_secret"].as_str().unwrap().to_string(),
    );
    t.user_post(&format!("/v1/me/enroll/{id2}/claim"), json!({}))
        .await;
    t.c.post(b(&format!("/v1/enroll/{id2}/key")))
        .bearer_auth(&sec2)
        .json(&json!({"api_key": "sk-ant-api03-cancelDDDD"}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        t.user_post(&format!("/v1/me/enroll/{id2}/cancel"), json!({}))
            .await
            .status(),
        204
    );
    assert_eq!(
        t.user_post(&format!("/v1/me/enroll/{id2}/confirm"), json!({}))
            .await
            .status(),
        409
    );
    assert_eq!(
        t.user_get("/v1/me/keys")
            .await
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["vendor"] == "anthropic")
            .unwrap()["last4"],
        "AAAA"
    );

    // pages, QR, universal links; no CORS on enrollment
    let page = t.c.get(b("/add-key")).send().await.unwrap();
    let csp = page.headers()["content-security-policy"].clone();
    assert!(page.headers().get("access-control-allow-origin").is_none());
    let html = page.text().await.unwrap();
    // the provider choices come from the same list as the phone apps, never a hand-kept copy
    assert!(html.contains("call(\"/v1/providers\")") && !html.contains("data-v=\"openai\""));
    assert!(csp.to_str().unwrap().contains("frame-ancestors 'none'"));
    let qr =
        t.c.get(b(&format!("/enroll/{id}/qr.svg")))
            .send()
            .await
            .unwrap();
    assert_eq!(qr.headers()["content-type"], "image/svg+xml");
    assert_eq!(
        t.c.get(b("/connect/KY-0000/qr.svg"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let aasa = json_of(
        t.c.get(b("/.well-known/apple-app-site-association"))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        aasa["applinks"]["details"][0]["appIDs"][0],
        "TEAMID.app.keyala.ios"
    );
    let pre =
        t.c.request(reqwest::Method::OPTIONS, b("/v1/enroll"))
            .header("origin", "https://evil.example")
            .send()
            .await
            .unwrap();
    assert!(pre.headers().get("access-control-allow-origin").is_none());
}

#[tokio::test]
async fn openrouter_one_tap_and_proxy() {
    let t = T::new().await;
    // OAuth start needs a session; in mock mode the consent page is the server's own stand-in
    assert_eq!(
        t.c.post(format!("{}/v1/me/oauth/openrouter", t.base))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        t.user_post("/v1/me/oauth/openrouter", json!({"limit_usd": -1}))
            .await
            .status(),
        400
    );
    let s = json_of(
        t.user_post("/v1/me/oauth/openrouter", json!({"limit_usd": 5}))
            .await,
    )
    .await;
    let flow = s["flow_id"].as_str().unwrap().to_string();
    assert!(flow.starts_with("of_"));
    assert_eq!(
        t.user_get(&format!("/v1/me/oauth/openrouter/flows/{flow}"))
            .await["status"],
        "pending"
    );
    // another account cannot see or cancel the flow
    let other = json_of(
        t.c.post(format!("{}/v1/auth/dev", t.base))
            .json(&json!({"email": "z@z.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await["session_token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        t.c.get(format!("{}/v1/me/oauth/openrouter/flows/{flow}", t.base))
            .bearer_auth(&other)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        t.c.post(format!(
            "{}/v1/me/oauth/openrouter/flows/{flow}/cancel",
            t.base
        ))
        .bearer_auth(&other)
        .send()
        .await
        .unwrap()
        .status(),
        404
    );
    let auth = s["auth_url"].as_str().unwrap().to_string();
    // test public_url is http://mk.test: rebase onto the real listener and follow by hand
    let local = auth.replace("http://mk.test", &t.base);
    let nr = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let r = nr.get(&local).send().await.unwrap();
    assert_eq!(r.status(), 303);
    let cb = r.headers()["location"]
        .to_str()
        .unwrap()
        .replace("http://mk.test", &t.base);
    let page = nr.get(&cb).send().await.unwrap().text().await.unwrap();
    assert!(
        page.contains(&format!("keyala://oauth/openrouter?status=ok&flow={flow}")),
        "{page}"
    );
    assert!(
        !page.contains("sk-or-"),
        "the key never reaches the browser"
    );
    let f = t
        .user_get(&format!("/v1/me/oauth/openrouter/flows/{flow}"))
        .await;
    assert_eq!(f["status"], "saved");
    let keys = t.user_get("/v1/me/keys").await;
    assert!(keys
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k["vendor"] == "openrouter" && k["last4"] == f["last4"]));
    // the state is single use (a replay neither exchanges again nor changes the flow); no state = declined
    assert!(nr
        .get(&cb)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap()
        .contains("status=error&reason=expired"));
    assert_eq!(
        t.user_get(&format!("/v1/me/oauth/openrouter/flows/{flow}"))
            .await["status"],
        "saved"
    );
    assert!(nr
        .get(format!("{}/oauth/openrouter/callback?code=x", t.base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap()
        .contains("reason=cancelled"));
    // cancel works only while pending, and a cancelled flow's callback does nothing
    let s2 = json_of(t.user_post("/v1/me/oauth/openrouter", json!({})).await).await;
    let flow2 = s2["flow_id"].as_str().unwrap().to_string();
    assert_eq!(
        json_of(
            t.user_post(
                &format!("/v1/me/oauth/openrouter/flows/{flow2}/cancel"),
                json!({})
            )
            .await
        )
        .await["status"],
        "cancelled"
    );
    let r = nr
        .get(
            s2["auth_url"]
                .as_str()
                .unwrap()
                .replace("http://mk.test", &t.base),
        )
        .send()
        .await
        .unwrap();
    let cb2 = r.headers()["location"]
        .to_str()
        .unwrap()
        .replace("http://mk.test", &t.base);
    assert!(nr
        .get(&cb2)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap()
        .contains("reason=expired"));
    assert_eq!(
        json_of(
            t.user_post(
                &format!("/v1/me/oauth/openrouter/flows/{flow}/cancel"),
                json!({})
            )
            .await
        )
        .await["status"],
        "saved"
    );

    // an OpenRouter grant calls the OpenAI-shaped endpoint with exact slugs only
    let tok = t.grant("openrouter", json!({"mode": "trust"})).await;
    let call = |body: Value| {
        t.c.post(format!("{}/v1/openrouter/chat/completions", t.base))
            .bearer_auth(&tok)
            .json(&body)
            .send()
    };
    let ok = json_of(call(json!({"model": "anthropic/claude-haiku-5.5", "messages": [{"role": "user", "content": "hi"}]})).await.unwrap()).await;
    assert_eq!(ok["object"], "chat.completion");
    for (k, v) in [
        ("provider", json!({"order": ["x"]})),
        ("models", json!(["openai/gpt-4o"])),
        ("plugins", json!([{"id": "web"}])),
    ] {
        let mut b =
            json!({"model": "openai/gpt-4o-mini", "messages": [{"role": "user", "content": "hi"}]});
        b[k] = v;
        let r = call(b).await.unwrap();
        assert_eq!(r.status(), 400, "{k}");
        assert_eq!(json_of(r).await["error"]["type"], "unsupported_option");
    }
    let r = call(
        json!({"model": "meta-llama/llama-3-70b", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await
    .unwrap();
    assert_eq!(json_of(r).await["error"]["type"], "model_not_allowed");
    // OpenRouter keys are checked for their own shape
    let r = t.set_key("openrouter", "sk-proj-notopenrouter").await;
    assert_eq!(json_of(r).await["error"]["type"], "invalid_key");
    let r = t.set_key("openai", "sk-or-v1-wrongvendor0").await;
    assert_eq!(json_of(r).await["error"]["type"], "invalid_key");
}

#[tokio::test]
async fn openrouter_live_auth_url_shape() {
    let (base, c, _) = serve(Config {
        vendor_mock: false,
        ..test_cfg()
    })
    .await;
    let sess = json_of(
        c.post(format!("{base}/v1/auth/dev"))
            .json(&json!({"email": "o@r.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await["session_token"]
        .as_str()
        .unwrap()
        .to_string();
    let s = json_of(
        c.post(format!("{base}/v1/me/oauth/openrouter"))
            .bearer_auth(&sess)
            .json(&json!({"limit_usd": 12.5}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let u = reqwest::Url::parse(s["auth_url"].as_str().unwrap()).unwrap();
    assert_eq!(
        (u.scheme(), u.host_str(), u.path()),
        ("https", Some("openrouter.ai"), "/auth")
    );
    let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
    assert_eq!(
        q["callback_url"],
        "http://mk.test/oauth/openrouter/callback"
    );
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(q["code_challenge"].len(), 43); // base64url(sha256)
    assert_eq!(q["limit"], "12.50");
    assert!(q["state"].len() >= 20);
    // the mock consent page does not exist outside mock mode
    assert_eq!(
        c.get(format!("{base}/oauth/openrouter/mock?state=x"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
}

// ---------- launch readiness: account controls & operations ----------

fn db_dir(t: &T) -> std::path::PathBuf {
    let u = t
        .state
        .cfg
        .database_url
        .strip_prefix("sqlite://")
        .unwrap()
        .split('?')
        .next()
        .unwrap();
    std::path::Path::new(u).parent().unwrap().to_path_buf()
}
async fn dev_session(c: &Client, base: &str, email: &str) -> String {
    json_of(
        c.post(format!("{base}/v1/auth/dev"))
            .json(&json!({"email": email}))
            .send()
            .await
            .unwrap(),
    )
    .await["session_token"]
        .as_str()
        .unwrap()
        .to_string()
}
async fn user_id(t: &T, email: &str) -> String {
    sqlx::query_scalar("SELECT id FROM users WHERE email=?")
        .bind(email)
        .fetch_one(&t.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn revoke_all_sessions_keeps_current_by_default() {
    let t = T::new().await;
    let other = dev_session(&t.c, &t.base, "a@b.co").await;
    let keys = |tok: String| {
        let (c, u) = (t.c.clone(), format!("{}/v1/me/keys", t.base));
        async move {
            c.get(u)
                .bearer_auth(tok)
                .send()
                .await
                .unwrap()
                .status()
                .as_u16()
        }
    };
    let r = json_of(t.user_post("/v1/me/sessions/revoke-all", json!({})).await).await;
    assert_eq!(r["revoked"], 1);
    assert_eq!(
        (keys(t.sess.clone()).await, keys(other.clone()).await),
        (200, 401)
    );
    let r = json_of(
        t.user_post("/v1/me/sessions/revoke-all", json!({"keep_current": false}))
            .await,
    )
    .await;
    assert_eq!(r["revoked"], 1);
    assert_eq!(keys(t.sess.clone()).await, 401);
}

#[tokio::test]
async fn stop_all_kills_grants_and_denies_pending_but_keeps_keys() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    let id = t.pending().await;
    // an open key enrollment and OpenRouter attempt are cancelled too
    let en = json_of(
        t.c.post(format!("{}/v1/enroll", t.base))
            .json(&json!({"vendor": "anthropic"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let eid = en["enroll_id"].as_str().unwrap();
    assert_eq!(
        t.user_post(&format!("/v1/me/enroll/{eid}/claim"), json!({}))
            .await
            .status(),
        200
    );
    let fl = json_of(t.user_post("/v1/me/oauth/openrouter", json!({})).await).await;
    let r = json_of(t.user_post("/v1/me/stop-all", json!({})).await).await;
    assert_eq!(
        r,
        json!({"grants_revoked": 1, "requests_denied": 1, "requests_in_flight": 0, "enrollments_cancelled": 1, "flows_cancelled": 1})
    );
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id}")).await["status"],
        "denied"
    );
    assert_eq!(
        t.chat(&tok, 0, msg()).await.status(),
        401,
        "grant token must die"
    );
    assert_eq!(
        t.user_get("/v1/me/keys").await.as_array().unwrap().len(),
        1,
        "keys stay"
    );
    assert_eq!(
        t.user_get(&format!("/v1/me/enroll/{eid}")).await["status"],
        "cancelled"
    );
    let flow = t
        .user_get(&format!(
            "/v1/me/oauth/openrouter/flows/{}",
            fl["flow_id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(flow["status"], "cancelled");
    // idempotent, and a fresh connect works afterwards
    let r = json_of(t.user_post("/v1/me/stop-all", json!({})).await).await;
    assert_eq!(r["grants_revoked"], 0);
    let tok2 = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&tok2, 0, msg()).await.status(), 202);
}

#[tokio::test]
async fn pause_blocks_proxy_and_holds_approved_requests_and_stop_all_refunds_them() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    let id = t.pending().await;
    let st = json_of(
        t.c.get(format!("{}/v1/status", t.base))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        (st["ok"].clone(), st["paused"].clone(), st["db"].clone()),
        (json!(true), json!(false), json!(true))
    );
    let flag = db_dir(&t).join("PAUSE_UPSTREAM");
    std::fs::write(&flag, "").unwrap();
    assert_eq!(
        json_of(
            t.c.get(format!("{}/v1/status", t.base))
                .send()
                .await
                .unwrap()
        )
        .await["paused"],
        true
    );
    // new calls are refused before anything is stored
    let r = t.chat(&tok, 0, msg()).await;
    assert_eq!(r.status(), 503);
    assert_eq!(json_of(r).await["error"]["type"], "upstream_paused");
    assert_eq!(
        t.user_get("/v1/me/requests")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // approving with a budget reserves money, but nothing is sent while paused
    let a = t
        .user_post(
            &format!("/v1/me/requests/{id}/approve"),
            json!({"policy": {"mode": "budget", "remaining_usd": 1.0}}),
        )
        .await;
    assert_eq!(a.status(), 200);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id}")).await["status"],
        "approved"
    );
    let remaining = || async {
        sqlx::query_scalar::<_, i64>("SELECT remaining_micro FROM grants")
            .fetch_one(&t.state.db)
            .await
            .unwrap()
    };
    assert!(remaining().await < 1_000_000);
    // unpaused: the held request is sent (the sweeper does this every 30 s; call it directly here)
    std::fs::remove_file(&flag).unwrap();
    send_request(t.state.clone(), id.clone()).await;
    assert_eq!(t.wait_status(&id, "completed").await["status"], "completed");
    // a second request approved while paused, then stop-all: denied, reservation back
    let gid = t.user_get("/v1/me/grants").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r =
        t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .json(&json!({"policy": {"mode": "ask"}}))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    let id2 = t.pending().await;
    std::fs::write(&flag, "").unwrap();
    t.user_post(&format!("/v1/me/requests/{id2}/approve"), json!({}))
        .await;
    let before = remaining().await;
    let r = json_of(t.user_post("/v1/me/stop-all", json!({})).await).await;
    assert_eq!(r["requests_denied"], 1);
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id2}")).await["status"],
        "denied"
    );
    assert!(remaining().await >= before);
    std::fs::remove_file(&flag).unwrap();
    send_request(t.state.clone(), id2.clone()).await;
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id2}")).await["status"],
        "denied",
        "never sent afterwards"
    );
}

#[tokio::test]
async fn pause_env_flag_blocks_proxy() {
    let (base, c, _) = serve(Config {
        pause_upstream: true,
        ..test_cfg()
    })
    .await;
    let r = c
        .post(format!("{base}/v1/openai/chat/completions"))
        .bearer_auth("keyala_grant_x")
        .json(&msg())
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 503);
    assert_eq!(
        json_of(c.get(format!("{base}/v1/status")).send().await.unwrap()).await["paused"],
        true
    );
}

/// The restore-time replay (docs/ops/replay-deletions.sh) must name every table that points at a user, as
/// delete_account does, so an account deleted after a backup stays deleted after a restore. Found from the schema.
#[tokio::test]
async fn replay_script_names_every_table_that_points_at_a_user() {
    let (_, _, state) = server().await;
    let tables: Vec<String> = sqlx::query_scalar("SELECT DISTINCT m.name FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type='table' AND (p.name='user_id' OR p.name LIKE '%\\_user\\_id' ESCAPE '\\')").fetch_all(&state.db).await.unwrap();
    assert!(tables.len() >= 10, "schema query found {tables:?}");
    let script = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/ops/replay-deletions.sh"),
    )
    .unwrap();
    let words: std::collections::HashSet<&str> = script
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .collect();
    let missing: Vec<&String> = tables
        .iter()
        .filter(|t| !words.contains(t.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "replay-deletions.sh does not handle {missing:?}"
    );
}

/// every table that has a user_id column, found from the schema so a future table is caught
async fn user_tables(t: &T) -> Vec<String> {
    sqlx::query_scalar("SELECT m.name FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type='table' AND p.name='user_id'").fetch_all(&t.state.db).await.unwrap()
}
async fn rows_for(t: &T, uid: &str) -> i64 {
    let mut n = 0;
    for tab in user_tables(t).await {
        n += sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM {tab} WHERE user_id=?"))
            .bind(uid)
            .fetch_one(&t.state.db)
            .await
            .unwrap();
    }
    n + sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users WHERE id=?")
        .bind(uid)
        .fetch_one(&t.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn delete_account_needs_fresh_identity_and_removes_everything() {
    let t = T::new().await;
    // another user whose data must survive
    let o = dev_session(&t.c, &t.base, "other@b.co").await;
    let r = set_key_as(&t.c, &t.base, &o, "openai", "sk-test-OTHER0000").await;
    assert_eq!(r.status(), 201);
    // data of every kind for the user
    let trust = t.grant("openai", json!({"mode": "trust"})).await;
    assert_eq!(t.chat(&trust, 5, msg()).await.status(), 200);
    let ask = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&ask, 0, msg()).await.status(), 202);
    assert_eq!(
        t.user_post("/v1/me/devices", json!({"apns_token": APNS_B}))
            .await
            .status(),
        204
    );
    let en = json_of(
        t.c.post(format!("{}/v1/enroll", t.base))
            .json(&json!({"vendor": "anthropic"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    t.user_post(
        &format!("/v1/me/enroll/{}/claim", en["enroll_id"].as_str().unwrap()),
        json!({}),
    )
    .await;
    t.user_post("/v1/me/oauth/openrouter", json!({})).await;
    let uid = user_id(&t, "a@b.co").await;
    let oid = user_id(&t, "other@b.co").await;
    assert!(rows_for(&t, &uid).await >= 8);
    assert!(
        user_tables(&t).await.len() >= 6,
        "{:?}",
        user_tables(&t).await
    );
    let del = |body: Value, tok: String| {
        let (c, u) = (t.c.clone(), format!("{}/v1/me/delete", t.base));
        async move { c.post(u).bearer_auth(tok).json(&body).send().await.unwrap() }
    };
    // refusals: no confirmation, bare session, wrong email
    let r = del(
        json!({"confirm": "delete", "email": "a@b.co"}),
        t.sess.clone(),
    )
    .await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (400, json!("confirmation_required"))
    );
    for body in [
        json!({"confirm": "DELETE"}),
        json!({"confirm": "DELETE", "email": "other@b.co"}),
        json!({"confirm": "DELETE", "password": "x"}),
    ] {
        let r = del(body, t.sess.clone()).await;
        assert_eq!(
            (
                r.status().as_u16(),
                json_of(r).await["error"]["type"].clone()
            ),
            (401, json!("reauth_failed"))
        );
    }
    assert!(rows_for(&t, &uid).await >= 8);
    // a request being sent blocks deletion; an uncertain one does not
    sqlx::query("UPDATE requests SET status='sending' WHERE user_id=? AND status='completed'")
        .bind(&uid)
        .execute(&t.state.db)
        .await
        .unwrap();
    let r = del(
        json!({"confirm": "DELETE", "email": "A@b.co"}),
        t.sess.clone(),
    )
    .await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (409, json!("request_in_flight"))
    );
    assert_eq!(
        t.c.get(format!("{}/v1/me/keys", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap()
            .status(),
        200,
        "session survives a 409"
    );
    sqlx::query("UPDATE requests SET status='uncertain' WHERE status='sending'")
        .execute(&t.state.db)
        .await
        .unwrap();
    let r = del(
        json!({"confirm": "DELETE", "email": "A@b.co"}),
        t.sess.clone(),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(
        json_of(r).await,
        json!({"deleted": true, "apple_revoked": null})
    );
    assert_eq!(rows_for(&t, &uid).await, 0);
    assert!(rows_for(&t, &oid).await >= 2, "other user untouched");
    assert_eq!(
        t.c.get(format!("{}/v1/me/keys", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        t.chat(&trust, 0, msg()).await.status(),
        401,
        "grant tokens died"
    );
    assert_eq!(
        t.c.get(format!("{}/v1/me/keys", t.base))
            .bearer_auth(&o)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    // opaque id (no email) in the deletion log
    let log = std::fs::read_to_string(db_dir(&t).join("deleted-accounts.log")).unwrap();
    assert!(
        log.starts_with(&format!("deleted {uid} ")) && !log.contains('@'),
        "{log}"
    );
}

#[tokio::test]
async fn delete_account_rate_limited_and_dev_email_needs_dev_login() {
    let (base, c, _) = serve(Config {
        dev_login: true,
        ..test_cfg()
    })
    .await;
    let sess = dev_session(&c, &base, "rl@b.co").await;
    let mut last = 0;
    for _ in 0..6 {
        last = c
            .post(format!("{base}/v1/me/delete"))
            .bearer_auth(&sess)
            .json(&json!({"confirm": "DELETE", "email": "nope@b.co"}))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16();
    }
    assert_eq!(last, 429);
}

#[tokio::test]
async fn delete_password_account_needs_the_password() {
    use sha2::{Digest, Sha256};
    let pw = "a-random-staging-password";
    let (base, c, _) = serve(Config {
        password_login: Some(("staging-qa".into(), Sha256::digest(pw).into())),
        dev_login: false,
        ..test_cfg()
    })
    .await;
    let sess = json_of(
        c.post(format!("{base}/v1/auth/password"))
            .json(&json!({"username": "staging-qa", "password": pw}))
            .send()
            .await
            .unwrap(),
    )
    .await["session_token"]
        .as_str()
        .unwrap()
        .to_string();
    let del = |body: Value| {
        let (c, u, s) = (c.clone(), format!("{base}/v1/me/delete"), sess.clone());
        async move { c.post(u).bearer_auth(s).json(&body).send().await.unwrap() }
    };
    assert_eq!(
        del(json!({"confirm": "DELETE", "password": "wrong"}))
            .await
            .status(),
        401
    );
    assert_eq!(
        del(json!({"confirm": "DELETE", "email": "staging-qa@password.invalid"}))
            .await
            .status(),
        401,
        "dev email path is off"
    );
    assert_eq!(
        del(json!({"confirm": "DELETE", "password": pw}))
            .await
            .status(),
        200
    );
    assert_eq!(
        c.get(format!("{base}/v1/me/keys"))
            .bearer_auth(&sess)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
}

/// Apple stand-in: JWKS plus token/revoke endpoints; records each call's path and form.
type AppleLog =
    std::sync::Arc<std::sync::Mutex<Vec<(String, std::collections::HashMap<String, String>)>>>;
async fn apple_ops_server(token_ok: bool, with_key: bool) -> (String, Client, AppleLog) {
    use axum::{
        extract::Form,
        routing::{get, post},
    };
    type F = Form<std::collections::HashMap<String, String>>;
    let log: AppleLog = Default::default();
    let (l1, l2) = (log.clone(), log.clone());
    let jwks = json!({"keys": [{"kty": "RSA", "kid": "k1", "use": "sig", "alg": "RS256", "n": RSA_N, "e": "AQAB"}]});
    let app = axum::Router::new()
        .route(
            "/auth/keys",
            get(move || {
                let j = jwks.clone();
                async move { axum::Json(j) }
            }),
        )
        .route(
            "/auth/token",
            post(move |Form(f): F| {
                l1.lock().unwrap().push(("token".into(), f));
                async move {
                    if token_ok {
                        (
                            axum::http::StatusCode::OK,
                            axum::Json(json!({"refresh_token": "r-123", "access_token": "a"})),
                        )
                    } else {
                        (
                            axum::http::StatusCode::BAD_REQUEST,
                            axum::Json(json!({"error": "invalid_grant"})),
                        )
                    }
                }
            }),
        )
        .route(
            "/auth/revoke",
            post(move |Form(f): F| {
                l2.lock().unwrap().push(("revoke".into(), f));
                async move { axum::Json(json!({})) }
            }),
        );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let cfg = Config {
        apple_jwks_url: format!("{host}/auth/keys"),
        apple_auth_url: host,
        apple_bundle_id: "app.keyala.ios".into(),
        apple_signin_key: with_key.then(|| {
            (
                "KEYID123".to_string(),
                include_str!("fixtures/test_ec_private.pem").to_string(),
            )
        }),
        ..test_cfg()
    };
    let (base, c, _) = serve(cfg).await;
    (base, c, log)
}
fn apple_token_at(sub: &str, iat_age: Option<i64>) -> String {
    let mut h = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
    h.kid = Some("k1".into());
    let now = chrono_now();
    let mut c = json!({"iss": "https://appleid.apple.com", "aud": "app.keyala.ios", "sub": sub, "exp": now + 600});
    if let Some(a) = iat_age {
        c["iat"] = (now - a).into();
    }
    jsonwebtoken::encode(
        &h,
        &c,
        &jsonwebtoken::EncodingKey::from_rsa_pem(RSA_PEM.as_bytes()).unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn delete_apple_account_reauth_and_revocation() {
    for (token_ok, with_key, want) in [
        (true, true, json!(true)),
        (false, true, json!(false)),
        (true, false, json!(false)),
    ] {
        let (base, c, log) = apple_ops_server(token_ok, with_key).await;
        let sess = json_of(
            c.post(format!("{base}/v1/auth/apple"))
                .json(&json!({"id_token": apple_token_at("001.del", Some(10))}))
                .send()
                .await
                .unwrap(),
        )
        .await["session_token"]
            .as_str()
            .unwrap()
            .to_string();
        let del = |body: Value| {
            let (c, u, s) = (c.clone(), format!("{base}/v1/me/delete"), sess.clone());
            async move { c.post(u).bearer_auth(s).json(&body).send().await.unwrap() }
        };
        // not fresh, no iat, wrong subject, missing token: all the same 401, and nothing is sent to Apple
        for body in [
            json!({"confirm": "DELETE", "id_token": apple_token_at("001.del", Some(900)), "authorization_code": "CODE"}),
            json!({"confirm": "DELETE", "id_token": apple_token_at("001.del", None), "authorization_code": "CODE"}),
            json!({"confirm": "DELETE", "id_token": apple_token_at("001.other", Some(5)), "authorization_code": "CODE"}),
            json!({"confirm": "DELETE", "authorization_code": "CODE"}),
        ] {
            let r = del(body).await;
            assert_eq!(
                (
                    r.status().as_u16(),
                    json_of(r).await["error"]["type"].clone()
                ),
                (401, json!("reauth_failed"))
            );
        }
        assert!(log.lock().unwrap().is_empty());
        let r = del(json!({"confirm": "DELETE", "id_token": apple_token_at("001.del", Some(5)), "authorization_code": "CODE"})).await;
        assert_eq!(r.status(), 200);
        assert_eq!(
            json_of(r).await,
            json!({"deleted": true, "apple_revoked": want}),
            "token_ok={token_ok} key={with_key}"
        );
        assert_eq!(
            c.get(format!("{base}/v1/me/keys"))
                .bearer_auth(&sess)
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
        let calls = log.lock().unwrap().clone();
        if with_key {
            assert_eq!(calls[0].0, "token");
            assert_eq!(
                (
                    calls[0].1["code"].as_str(),
                    calls[0].1["grant_type"].as_str(),
                    calls[0].1["client_id"].as_str()
                ),
                ("CODE", "authorization_code", "app.keyala.ios")
            );
            let hdr = jsonwebtoken::decode_header(&calls[0].1["client_secret"]).unwrap();
            assert_eq!(
                (hdr.alg, hdr.kid.as_deref()),
                (jsonwebtoken::Algorithm::ES256, Some("KEYID123"))
            );
            assert_eq!(calls.len(), if token_ok { 2 } else { 1 });
            if token_ok {
                assert_eq!(
                    (calls[1].0.as_str(), calls[1].1["token"].as_str()),
                    ("revoke", "r-123")
                );
            }
        } else {
            assert!(calls.is_empty());
        }
    }
}

#[tokio::test]
async fn in_process_backup_runs_prunes_and_is_a_database() {
    let dir = std::env::temp_dir().join(format!("mk-bk-{}", keyala_server::rand_b64(6)));
    let (_, _, _) = serve(Config {
        backup_dir: Some(dir.clone()),
        backup_keep: 2,
        backup_interval: Duration::from_secs(1),
        ..test_cfg()
    })
    .await;
    tokio::time::sleep(Duration::from_millis(4500)).await;
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(std::fs::read(&files[1])
        .unwrap()
        .starts_with(b"SQLite format 3"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&files[1]).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

/// Under KEYALA_MIN_FREE_MB free beside the database: new calls answer 503 storage_low (no request row) and backups
/// are skipped. Here the headroom asked for (1 EiB) is more than any disk has.
#[tokio::test]
async fn low_disk_refuses_new_calls_and_skips_backups() {
    let dir = std::env::temp_dir().join(format!("mk-bk-{}", keyala_server::rand_b64(6)));
    let (base, c, state) = serve(Config {
        min_free_mb: 1 << 40,
        backup_dir: Some(dir.clone()),
        backup_interval: Duration::from_secs(1),
        ..test_cfg()
    })
    .await;
    let sess = dev_session(&c, &base, "a@b.co").await;
    let t = T {
        base,
        c,
        sess,
        state,
    };
    t.set_key("openai", "sk-test-SECRET1234").await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let r = t.chat(&tok, 0, msg()).await;
    assert_eq!(r.status(), 503);
    assert_eq!(json_of(r).await["error"]["type"], "storage_low");
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM requests")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(n, 0);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(
        std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0),
        0,
        "no backup written"
    );
}

#[tokio::test]
async fn logout_ends_only_the_current_session() {
    let t = T::new().await;
    let second = dev_session(&t.c, &t.base, "a@b.co").await; // same user, another device
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    let keys = |tok: String| {
        let (c, u) = (t.c.clone(), format!("{}/v1/me/keys", t.base));
        async move {
            c.get(u)
                .bearer_auth(tok)
                .send()
                .await
                .unwrap()
                .status()
                .as_u16()
        }
    };
    let out = |tok: String| {
        let (c, u) = (t.c.clone(), format!("{}/v1/me/logout", t.base));
        async move { c.post(u).bearer_auth(tok).send().await.unwrap() }
    };
    assert_eq!(
        out("keyala_sess_bogus".into()).await.status(),
        401,
        "unknown token"
    );
    assert_eq!(
        t.c.post(format!("{}/v1/me/logout", t.base))
            .send()
            .await
            .unwrap()
            .status(),
        401,
        "no token"
    );
    let r = out(t.sess.clone()).await;
    assert_eq!(
        (r.status().as_u16(), json_of(r).await),
        (200, json!({"signed_out": true}))
    );
    assert_eq!(keys(t.sess.clone()).await, 401, "current token is dead");
    assert_eq!(
        keys(second.clone()).await,
        200,
        "same user's other session unaffected"
    );
    assert_eq!(keys(other.clone()).await, 200, "other user unaffected");
    assert_eq!(
        out(t.sess.clone()).await.status(),
        401,
        "repeat = 401, clients treat it as already signed out"
    );
    assert_eq!(out(other.clone()).await.status(), 200);
    assert_eq!(keys(second).await, 200);
}

#[tokio::test]
async fn login_reports_auth_provider() {
    use sha2::{Digest, Sha256};
    let (base, c, _) = serve(Config {
        password_login: Some(("qa-user".into(), Sha256::digest("pw-long-random").into())),
        ..test_cfg()
    })
    .await;
    let d = json_of(
        c.post(format!("{base}/v1/auth/dev"))
            .json(&json!({"email": "x@b.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(d["user"]["auth_provider"], "dev");
    let p = json_of(
        c.post(format!("{base}/v1/auth/password"))
            .json(&json!({"username": "qa-user", "password": "pw-long-random"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        (
            p["user"]["auth_provider"].clone(),
            p["user"]["email"].clone()
        ),
        (json!("password"), json!("qa-user@password.invalid"))
    );
    // a typed dev email can never reach the password or Apple placeholder identities
    let r = c
        .post(format!("{base}/v1/auth/dev"))
        .json(&json!({"email": "qa-user@password.invalid"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
}

#[tokio::test]
async fn deletion_without_a_tombstone_deletes_nothing() {
    let t = T::new().await;
    let uid = user_id(&t, "a@b.co").await;
    // the tombstone file cannot be opened (a directory is in its place): deletion must refuse, not proceed
    let log = db_dir(&t).join("deleted-accounts.log");
    std::fs::create_dir(&log).unwrap();
    let r = t
        .user_post(
            "/v1/me/delete",
            json!({"confirm": "DELETE", "email": "a@b.co"}),
        )
        .await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (503, json!("deletion_unavailable"))
    );
    assert!(
        rows_for(&t, &uid).await >= 2,
        "user, session and key still there"
    );
    assert_eq!(
        t.c.get(format!("{}/v1/me/keys", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    // once the log is writable again the same request succeeds
    std::fs::remove_dir(&log).unwrap();
    assert_eq!(
        t.user_post(
            "/v1/me/delete",
            json!({"confirm": "DELETE", "email": "a@b.co"})
        )
        .await
        .status(),
        200
    );
    assert!(std::fs::read_to_string(&log)
        .unwrap()
        .starts_with(&format!("deleted {uid} ")));
}

#[tokio::test]
async fn trust_pages_are_served_and_linked() {
    let t = T::new().await;
    for p in ["/about", "/privacy"] {
        let r = t.c.get(format!("{}{p}", t.base)).send().await.unwrap();
        assert_eq!(r.status(), 200);
        let body = r.text().await.unwrap();
        assert!(
            body.contains("personal experimental project")
                && body.contains("support@keyala.io")
                && body.contains("decrypts"),
            "{p}"
        );
        assert!(!body.contains('\u{b7}'));
    }
    for p in [
        "/add-key",
        "/enroll/en_abcdefghijklmnopqrstuv",
        "/connect/KY-ABCD",
    ] {
        let r = t.c.get(format!("{}{p}", t.base)).send().await.unwrap();
        assert_eq!(r.status(), 200, "{p}");
        assert!(
            r.text().await.unwrap().contains("/privacy"),
            "{p} links to the disclosure"
        );
    }
}

#[tokio::test]
async fn connect_reports_where_the_link_was_seen_and_serves_the_sdk() {
    let t = T::new().await;
    let b = &t.base;
    let app = json_of(
        t.c.post(format!("{b}/v1/apps"))
            .json(&json!({"name": "Seen", "allowed_origins": [ORIGIN]}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let c = json_of(
        t.c.post(format!("{b}/v1/connect"))
            .header("origin", ORIGIN)
            .json(&json!({"vendor": "openai", "app_id": app["app_id"]}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let (code, cs) = (
        c["connect_code"].as_str().unwrap(),
        c["connect_secret"].as_str().unwrap(),
    );
    let seen = || async {
        json_of(
            t.c.get(format!("{b}/v1/connect/{code}"))
                .bearer_auth(cs)
                .send()
                .await
                .unwrap(),
        )
        .await["seen"]
            .clone()
    };
    assert_eq!(seen().await, Value::Null);
    // phone without the app: the browser lands on the page, which offers the install path and the app scheme
    let page =
        t.c.get(format!("{b}/connect/{code}"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
    assert!(page.contains(&format!("keyala://connect/{code}")) && page.contains("Get Keyala"));
    assert_eq!(seen().await, "web");
    // after installing, the app previews it
    assert_eq!(
        t.user_get(&format!("/v1/me/connect/{code}")).await["vendor"],
        "openai"
    );
    assert_eq!(seen().await, "app");
    let r = t.c.get(format!("{b}/sdk/keyala.js")).send().await.unwrap();
    assert!(r.headers()["content-type"]
        .to_str()
        .unwrap()
        .starts_with("text/javascript"));
    assert!(r.text().await.unwrap().contains("Keyala.connect"));
}

// ---------- OpenRouter routing for OpenAI/Anthropic-protocol apps ----------

const OR_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
const OR_MSG_URL: &str = "https://openrouter.ai/api/v1/messages";
const OPENAI_URL: &str = "https://api.openai.com/v1/chat/completions";

async fn set_pref(t: &T, on: bool) -> Value {
    let r =
        t.c.patch(format!("{}/v1/me/preferences", t.base))
            .bearer_auth(&t.sess)
            .json(&json!({"openrouter_for_direct_apis": on}))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 200);
    json_of(r).await
}
async fn add_or_key(t: &T) {
    assert_eq!(
        t.set_key("openrouter", "sk-or-v1-testORKEY9999")
            .await
            .status(),
        201
    );
}
async fn anthropic_call(t: &T, tok: &str, body: Value) -> Response {
    t.c.post(format!("{}/v1/anthropic/messages", t.base))
        .bearer_auth(tok)
        .header("X-Keyala-Wait", "5")
        .json(&body)
        .send()
        .await
        .unwrap()
}
fn haiku() -> Value {
    json!({"model": "claude-haiku-5-5", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 16})
}

#[tokio::test]
async fn routing_preference_is_off_by_default_and_owner_scoped() {
    let t = T::new().await;
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    let get = |tok: String| {
        let (c, u) = (t.c.clone(), format!("{}/v1/me/preferences", t.base));
        async move { c.get(u).bearer_auth(tok).send().await.unwrap() }
    };
    assert_eq!(
        json_of(get(t.sess.clone()).await).await,
        json!({"openrouter_for_direct_apis": false})
    );
    assert_eq!(
        t.c.get(format!("{}/v1/me/preferences", t.base))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        set_pref(&t, true).await,
        json!({"openrouter_for_direct_apis": true})
    );
    assert_eq!(
        json_of(get(t.sess.clone()).await).await["openrouter_for_direct_apis"],
        true
    );
    assert_eq!(
        json_of(get(other).await).await["openrouter_for_direct_apis"],
        false,
        "other user unaffected"
    );
    let bad =
        t.c.patch(format!("{}/v1/me/preferences", t.base))
            .bearer_auth(&t.sess)
            .json(&json!({"openrouter_for_direct_apis": "yes"}))
            .send()
            .await
            .unwrap();
    assert!(bad.status().is_client_error());
    assert_eq!(
        json_of(get(t.sess.clone()).await).await["openrouter_for_direct_apis"],
        true,
        "bad body changes nothing"
    );
}

#[tokio::test]
async fn openai_and_anthropic_apps_work_with_only_an_openrouter_key() {
    let (base, c, state) = server().await;
    let sess = dev_session(&c, &base, "only-or@b.co").await;
    let t = T {
        base,
        c,
        sess,
        state,
    };
    add_or_key(&t).await; // no OpenAI or Anthropic key at all
    set_pref(&t, true).await;
    // OpenAI protocol
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let grants = t.user_get("/v1/me/grants").await;
    assert_eq!(
        (
            grants[0]["vendor"].clone(),
            grants[0]["billing_vendor"].clone()
        ),
        (json!("openai"), json!("openrouter"))
    );
    let r = t.chat(&tok, 5, msg()).await;
    assert_eq!(r.status(), 200);
    let body = json_of(r).await;
    assert_eq!(body["mock_url"], OR_URL);
    assert_eq!(
        body["mock_key_last4"], "9999",
        "the OpenRouter key, not a direct key"
    );
    assert_eq!(
        body["model"], "openai/gpt-4o-mini",
        "exact mapped slug is what is sent"
    );
    assert!(
        body["choices"].is_array(),
        "response stays in the OpenAI shape"
    );
    // Anthropic protocol: native Messages endpoint, Anthropic response shape
    let atok = t.grant("anthropic", json!({"mode": "trust"})).await;
    let r = anthropic_call(&t, &atok, haiku()).await;
    assert_eq!(r.status(), 200);
    let body = json_of(r).await;
    assert_eq!(body["mock_url"], OR_MSG_URL);
    assert_eq!(body["model"], "anthropic/claude-haiku-5.5");
    assert!(body["content"].is_array() && body["usage"]["input_tokens"].is_number());
    // the review record keeps the original model and discloses the route; actual cost comes from usage at OpenRouter prices
    let reqs = t.user_get("/v1/me/requests").await;
    let a = &reqs[0];
    assert_eq!(
        (
            a["vendor"].clone(),
            a["billing_vendor"].clone(),
            a["model"].clone(),
            a["upstream_model"].clone()
        ),
        (
            json!("anthropic"),
            json!("openrouter"),
            json!("claude-haiku-5-5"),
            json!("anthropic/claude-haiku-5.5")
        )
    );
    assert!(
        a["actual_usd"].is_number()
            && a["estimated_usd"].as_f64().unwrap() >= a["actual_usd"].as_f64().unwrap()
    );
    let detail = t
        .user_get(&format!("/v1/me/requests/{}", a["id"].as_str().unwrap()))
        .await;
    assert_eq!(
        detail["payload"]["model"], "claude-haiku-5-5",
        "stored payload is the original, immutable one"
    );
}

#[tokio::test]
async fn route_is_frozen_per_grant_and_visible_before_approval() {
    let t = T::new().await; // has a direct OpenAI key (last4 1234)
    add_or_key(&t).await;
    let direct = t.grant("openai", json!({"mode": "trust"})).await; // setting off
    set_pref(&t, true).await;
    // preview shows the route; approving with a stale route is refused
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "Late"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let secret = app["app_secret"].as_str().unwrap();
    let code = |vendor: &str| {
        let (c, u, s) = (
            t.c.clone(),
            format!("{}/v1/connect", t.base),
            secret.to_string(),
        );
        let v = vendor.to_string();
        async move {
            json_of(
                c.post(u)
                    .bearer_auth(s)
                    .json(&json!({"vendor": v}))
                    .send()
                    .await
                    .unwrap(),
            )
            .await["connect_code"]
                .as_str()
                .unwrap()
                .to_string()
        }
    };
    let c1 = code("openai").await;
    assert_eq!(
        t.user_get(&format!("/v1/me/connect/{c1}")).await["billing_vendor"],
        "openrouter"
    );
    set_pref(&t, false).await;
    let r = t
        .user_post(
            &format!("/v1/me/connect/{c1}/approve"),
            json!({"policy": {"mode": "ask"}, "billing_vendor": "openrouter"}),
        )
        .await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (409, json!("route_changed"))
    );
    set_pref(&t, true).await;
    let routed = t
        .user_post(
            &format!("/v1/me/connect/{c1}/approve"),
            json!({"policy": {"mode": "ask"}, "billing_vendor": "openrouter"}),
        )
        .await;
    assert_eq!(routed.status(), 200);
    // toggling again never switches an existing grant; the old direct grant stays direct
    set_pref(&t, false).await;
    let r = json_of(t.chat(&direct, 5, msg()).await).await;
    assert_eq!(
        (r["mock_url"].clone(), r["mock_key_last4"].clone()),
        (json!(OPENAI_URL), json!("1234"))
    );
    let grants = t.user_get("/v1/me/grants").await;
    let billing: Vec<&str> = grants
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["billing_vendor"].as_str().unwrap())
        .collect();
    assert!(
        billing.contains(&"openai") && billing.contains(&"openrouter"),
        "{billing:?}"
    );
}

#[tokio::test]
async fn routed_connect_needs_an_openrouter_key_and_unsupported_options_are_refused_unsent() {
    let t = T::new().await; // direct OpenAI key only
    set_pref(&t, true).await;
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "NoOr"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let secret = app["app_secret"].as_str().unwrap();
    let conn = json_of(
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(secret)
            .json(&json!({"vendor": "openai"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap();
    let r = t
        .user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"policy": {"mode": "ask"}}),
        )
        .await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (409, json!("no_key")),
        "the direct key is not a fallback"
    );
    // with a key, options we have not verified on OpenRouter are rejected before anything is stored or sent
    add_or_key(&t).await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    for extra in [json!({"max_completion_tokens": 10}), json!({"n": 1})] {
        let mut b = msg();
        b.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let r = t.chat(&tok, 0, b).await;
        assert_eq!(
            (
                r.status().as_u16(),
                json_of(r).await["error"]["type"].clone()
            ),
            (400, json!("unsupported_option"))
        );
    }
    let dev = json!({"model": "gpt-4o-mini", "messages": [{"role": "developer", "content": "x"}], "max_tokens": 10});
    assert_eq!(t.chat(&tok, 0, dev).await.status(), 400);
    let atok = t.grant("anthropic", json!({"mode": "trust"})).await;
    let mut b = haiku();
    b["top_k"] = json!(5);
    assert_eq!(anthropic_call(&t, &atok, b).await.status(), 400);
    assert_eq!(
        t.user_get("/v1/me/requests")
            .await
            .as_array()
            .unwrap()
            .len(),
        0,
        "nothing was stored or sent"
    );
}

#[tokio::test]
async fn routed_request_is_at_most_once_never_falls_back_to_a_direct_key_and_missing_usage_stays_null(
) {
    let t = T::new().await;
    add_or_key(&t).await;
    set_pref(&t, true).await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    // a repeated POST with the same Idempotency-Key is one request
    let send = || {
        t.c.post(format!("{}/v1/openai/chat/completions", t.base))
            .bearer_auth(&tok)
            .header("X-Keyala-Wait", "5")
            .header("Idempotency-Key", "route-1")
            .json(&msg())
            .send()
    };
    let (a, b) = (send().await.unwrap(), send().await.unwrap());
    assert_eq!((a.status().as_u16(), b.status().as_u16()), (200, 200));
    assert_eq!(
        t.user_get("/v1/me/requests")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // missing usage: actual stays null (not zero, not the estimate)
    let mut nu = msg();
    nu["messages"][0]["content"] = json!("KEYALA_MOCK_NOUSAGE");
    assert_eq!(t.chat(&tok, 5, nu).await.status(), 200);
    let reqs = t.user_get("/v1/me/requests").await;
    assert!(reqs[0]["actual_usd"].is_null() && reqs[0]["estimated_usd"].as_f64().unwrap() > 0.0);
    // removing the OpenRouter key: the routed call fails with no_key; the direct OpenAI key is never used
    assert_eq!(
        t.c.delete(format!(
            "{}/v1/me/keys/{}",
            t.base,
            key_id_of(&t.c, &t.base, &t.sess, "openrouter").await
        ))
        .bearer_auth(&t.sess)
        .send()
        .await
        .unwrap()
        .status(),
        204
    );
    let r = t.chat(&tok, 5, msg()).await;
    assert_eq!(r.status(), 400);
    assert_eq!(json_of(r).await["error"]["type"], "no_key");
}

// ---------- content at rest: per-user key, retention, no residue ----------

async fn raw_content(s: &AppState, id: &str) -> (String, Option<String>) {
    sqlx::query_as("SELECT payload, response FROM requests WHERE id=?")
        .bind(id)
        .fetch_one(&s.db)
        .await
        .unwrap()
}

fn secret_msg(word: &str) -> Value {
    json!({"model": "gpt-4o-mini", "messages": [{"role": "user", "content": word}], "max_tokens": 50})
}

#[tokio::test]
async fn request_content_is_encrypted_at_rest_and_reads_back() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let r = t.chat(&tok, 0, secret_msg("PROMPT-SECRET-7731")).await;
    assert_eq!(r.status(), 200);
    let rid = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    let (p, resp) = raw_content(&t.state, &rid).await;
    let resp = resp.unwrap();
    assert!(p.starts_with("enc1:") && resp.starts_with("enc1:"));
    assert!(!p.contains("PROMPT-SECRET") && !resp.contains("mock vendor"));
    // the user, the developer poll and the report still see what they did before
    let d = t.user_get(&format!("/v1/me/requests/{rid}")).await;
    assert_eq!(d["payload"]["messages"][0]["content"], "PROMPT-SECRET-7731");
    assert_eq!(d["response"]["object"], "chat.completion");
    assert_eq!(d["purged"], false);
    let p = json_of(
        t.c.get(format!("{}/v1/requests/{rid}", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(p["response"]["object"], "chat.completion");
    let (i, o): (Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT input_tokens, output_tokens FROM requests WHERE id=?")
            .bind(&rid)
            .fetch_one(&t.state.db)
            .await
            .unwrap();
    assert!(i.unwrap() > 0 && o.unwrap() > 0);
    // the data key itself is stored wrapped, never as raw bytes
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users WHERE dek_ct IS NOT NULL AND length(dek_ct) > 32",
    )
    .fetch_one(&t.state.db)
    .await
    .unwrap();
    assert_eq!(n, 1, "one wrapped key (ciphertext + GCM tag)");
}

#[tokio::test]
async fn plaintext_rows_from_before_encryption_are_sealed_at_startup() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let r = t.chat(&tok, 0, msg()).await;
    let rid = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    // simulate a row written by a build without encryption
    sqlx::query("UPDATE requests SET payload=?, response=? WHERE id=?")
        .bind(r#"{"model":"gpt-4o-mini","note":"LEGACY-PLAIN"}"#)
        .bind(r#"{"object":"chat.completion","note":"LEGACY-RESP"}"#)
        .bind(&rid)
        .execute(&t.state.db)
        .await
        .unwrap();
    // legacy plaintext stays readable before the pass
    let d = t.user_get(&format!("/v1/me/requests/{rid}")).await;
    assert_eq!(d["payload"]["note"], "LEGACY-PLAIN");
    // restart on the same file and master key
    let s2 = build_state(Config {
        database_url: t.state.cfg.database_url.clone(),
        ..test_cfg()
    })
    .await
    .unwrap();
    let (p, resp) = raw_content(&s2, &rid).await;
    assert!(p.starts_with("enc1:") && resp.unwrap().starts_with("enc1:"));
    let row = keyala_server::request_row(&s2, &rid)
        .await
        .unwrap()
        .unwrap();
    assert!(row.payload.contains("LEGACY-PLAIN"));
    assert!(row.response.unwrap().contains("LEGACY-RESP"));
}

/// The purge drops body_hash (an unsalted hash can confirm a guessed prompt) but keeps idem_key: a repeat with the
/// same key after 30 days still gets the original request and is never sent again, whatever its body.
#[tokio::test]
async fn idempotency_key_outlives_the_content_purge_without_the_body_hash() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let send = |body: Value| {
        t.c.post(format!("{}/v1/openai/chat/completions", t.base))
            .bearer_auth(&tok)
            .header("Idempotency-Key", "job-42")
            .json(&body)
            .send()
    };
    let r = send(msg()).await.unwrap();
    assert_eq!(r.status(), 200);
    let rid = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    let old = chrono_days_ago(keyala_server::RETENTION_DAYS + 1);
    sqlx::query("UPDATE requests SET completed_at=?, decided_at=?, created_at=?")
        .bind(&old)
        .bind(&old)
        .bind(&old)
        .execute(&t.state.db)
        .await
        .unwrap();
    assert_eq!(
        keyala_server::purge_expired_content(&t.state)
            .await
            .unwrap(),
        1
    );
    let (hash, key): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT body_hash, idem_key FROM requests WHERE id=?")
            .bind(&rid)
            .fetch_one(&t.state.db)
            .await
            .unwrap();
    assert_eq!(hash, None);
    assert_eq!(key.as_deref(), Some("job-42"));
    let r = send(secret_msg("A-DIFFERENT-BODY")).await.unwrap();
    assert_eq!(r.headers()["x-keyala-request-id"], rid.as_str());
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM requests")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(n, 1, "nothing new created or sent");
}

#[tokio::test]
async fn retention_removes_content_and_keeps_metadata() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let r = t.chat(&tok, 0, msg()).await;
    let rid = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    // a pending one, just as old, is kept: nobody has decided it yet
    let pending = json_of(
        t.chat(&t.grant("openai", json!({"mode": "ask"})).await, 0, msg())
            .await,
    )
    .await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let old = chrono_days_ago(keyala_server::RETENTION_DAYS + 1);
    sqlx::query("UPDATE requests SET completed_at=?, decided_at=?, created_at=?")
        .bind(&old)
        .bind(&old)
        .bind(&old)
        .execute(&t.state.db)
        .await
        .unwrap();
    assert_eq!(
        keyala_server::purge_expired_content(&t.state)
            .await
            .unwrap(),
        1
    );
    let d = t.user_get(&format!("/v1/me/requests/{rid}")).await;
    assert_eq!(d["purged"], true);
    assert!(d["payload"].is_null() && d["response"].is_null());
    assert_eq!(d["status"], "completed");
    assert!(d["actual_usd"].as_f64().unwrap() > 0.0);
    let (p, resp) = raw_content(&t.state, &rid).await;
    assert!(p.is_empty() && resp.is_none());
    let i: Option<i64> = sqlx::query_scalar("SELECT input_tokens FROM requests WHERE id=?")
        .bind(&rid)
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert!(i.unwrap() > 0, "token counts survive the purge");
    let pd = t.user_get(&format!("/v1/me/requests/{pending}")).await;
    assert_eq!(pd["purged"], false);
    assert!(pd["payload"].is_object());
}

fn chrono_days_ago(days: i64) -> String {
    let t = std::time::SystemTime::now() - Duration::from_secs((days * 86_400) as u64);
    let secs = t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    // RFC3339 UTC with milliseconds, like the server writes
    let (d, s) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, m, dd) = civil(d);
    format!(
        "{y:04}-{m:02}-{dd:02}T{:02}:{:02}:{:02}.000Z",
        s / 3600,
        s % 3600 / 60,
        s % 60
    )
}
/// days since 1970-01-01 -> (year, month, day) (Howard Hinnant's algorithm)
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[tokio::test]
async fn deleted_account_leaves_no_content_in_the_database_file() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "trust"})).await;
    let r = t.chat(&tok, 0, msg()).await;
    let rid = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    let (sealed_payload, _) = raw_content(&t.state, &rid).await;
    let key_ct: Vec<u8> = sqlx::query_scalar("SELECT ciphertext FROM keys")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    let r = t
        .user_post(
            "/v1/me/delete",
            json!({"confirm": "DELETE", "email": "a@b.co"}),
        )
        .await;
    assert_eq!(r.status(), 200);
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&t.state.db)
        .await
        .unwrap();
    let path = t.state.cfg.database_url.trim_start_matches("sqlite://");
    let path = path.split('?').next().unwrap();
    let mut file = std::fs::read(path).unwrap();
    if let Ok(w) = std::fs::read(format!("{path}-wal")) {
        file.extend(w);
    }
    let has = |needle: &[u8]| file.windows(needle.len()).any(|w| w == needle);
    assert!(
        !has(&sealed_payload.as_bytes()[..40]),
        "request content left in free pages"
    );
    assert!(!has(&key_ct[..16]), "API key ciphertext left in free pages");
}

// ---------- web console ----------

async fn call(
    t: &T,
    m: reqwest::Method,
    path: &str,
    tok: Option<&str>,
    body: Option<Value>,
) -> Response {
    let mut r = t.c.request(m, format!("{}{path}", t.base));
    if let Some(k) = tok {
        r = r.bearer_auth(k);
    }
    if let Some(b) = body {
        r = r.json(&b);
    }
    r.send().await.unwrap()
}
use reqwest::Method as M;

/// phone sign-in for the web: returns the web session token
async fn web_via_phone(t: &T) -> String {
    let s = json_of(call(t, M::POST, "/v1/web/login", None, None).await).await;
    let (id, sec) = (
        s["login_id"].as_str().unwrap(),
        s["login_secret"].as_str().unwrap(),
    );
    let r = call(
        t,
        M::POST,
        &format!("/v1/me/web-login/{id}/approve"),
        Some(&t.sess),
        None,
    )
    .await;
    assert_eq!(r.status(), 200);
    let p = json_of(call(t, M::GET, &format!("/v1/web/login/{id}"), Some(sec), None).await).await;
    p["session_token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn web_login_phone_flow_deny_expiry_and_secret() {
    let t = T::new().await;
    let s = json_of(
        t.c.post(format!("{}/v1/web/login", t.base))
            .header("user-agent", "Browser/1 ".repeat(40))
            .header("cf-ipcountry", "jp")
            .send()
            .await
            .unwrap(),
    )
    .await;
    let (id, sec) = (
        s["login_id"].as_str().unwrap().to_string(),
        s["login_secret"].as_str().unwrap().to_string(),
    );
    assert!(id.starts_with("wl_") && id.len() == 25);
    assert_eq!(s["url"], format!("http://mk.test/login/{id}"));
    assert_eq!(s["qr_url"], format!("http://mk.test/login/{id}/qr.svg"));
    let poll = |tok: String, id: String| {
        let (c, b) = (t.c.clone(), t.base.clone());
        async move {
            c.get(format!("{b}/v1/web/login/{id}"))
                .bearer_auth(tok)
                .send()
                .await
                .unwrap()
        }
    };
    assert_eq!(
        json_of(poll(sec.clone(), id.clone()).await).await["status"],
        "pending"
    );
    // wrong or missing secret, and an unknown id, are all 401
    assert_eq!(
        poll("keyala_wl_nope".into(), id.clone()).await.status(),
        401
    );
    assert_eq!(
        poll(sec.clone(), "wl_AAAAAAAAAAAAAAAAAAAAAA".into())
            .await
            .status(),
        401
    );
    assert_eq!(
        call(&t, M::GET, &format!("/v1/web/login/{id}"), None, None)
            .await
            .status(),
        401
    );
    // the phone sees what it is approving; a web login cannot be previewed without an app session
    let v = json_of(
        call(
            &t,
            M::GET,
            &format!("/v1/me/web-login/{id}"),
            Some(&t.sess),
            None,
        )
        .await,
    )
    .await;
    assert_eq!(
        (v["id"].as_str(), v["status"].as_str()),
        (Some(id.as_str()), Some("pending"))
    );
    assert_eq!(v["user_agent"].as_str().unwrap().chars().count(), 200);
    assert_eq!(v["country"], "JP");
    assert!(v["expires_at"].is_string() && v["created_at"].is_string());
    assert_eq!(
        call(&t, M::GET, &format!("/v1/me/web-login/{id}"), None, None)
            .await
            .status(),
        401
    );
    let r = call(
        &t,
        M::POST,
        &format!("/v1/me/web-login/{id}/approve"),
        Some(&t.sess),
        None,
    )
    .await;
    assert_eq!(json_of(r).await["status"], "approved");
    // second decision loses
    let r = call(
        &t,
        M::POST,
        &format!("/v1/me/web-login/{id}/deny"),
        Some(&t.sess),
        None,
    )
    .await;
    assert_eq!(r.status(), 409);
    let a = json_of(poll(sec.clone(), id.clone()).await).await;
    assert_eq!(a["status"], "approved");
    let web = a["session_token"].as_str().unwrap().to_string();
    assert!(a["expires_at"].is_string());
    // the token is handed out once
    let b = json_of(poll(sec.clone(), id.clone()).await).await;
    assert_eq!(b["status"], "used");
    assert!(b.get("session_token").is_none());
    let me = json_of(call(&t, M::GET, "/v1/me", Some(&web), None).await).await;
    assert_eq!(
        (me["email"].as_str(), me["has_password"].as_bool()),
        (Some("a@b.co"), Some(false))
    );

    // deny
    let s = json_of(call(&t, M::POST, "/v1/web/login", None, None).await).await;
    let (id, sec) = (
        s["login_id"].as_str().unwrap().to_string(),
        s["login_secret"].as_str().unwrap().to_string(),
    );
    call(
        &t,
        M::POST,
        &format!("/v1/me/web-login/{id}/deny"),
        Some(&t.sess),
        None,
    )
    .await;
    let d = json_of(poll(sec.clone(), id.clone()).await).await;
    assert_eq!(d["status"], "denied");
    assert!(d.get("session_token").is_none());

    // expiry: neither approve nor an already approved row can be used past 5 minutes
    let s = json_of(call(&t, M::POST, "/v1/web/login", None, None).await).await;
    let (id, sec) = (
        s["login_id"].as_str().unwrap().to_string(),
        s["login_secret"].as_str().unwrap().to_string(),
    );
    sqlx_exec(
        &t,
        &format!("UPDATE web_logins SET expires_at='2000-01-01T00:00:00.000Z' WHERE id='{id}'"),
    )
    .await;
    let r = call(
        &t,
        M::POST,
        &format!("/v1/me/web-login/{id}/approve"),
        Some(&t.sess),
        None,
    )
    .await;
    assert_eq!(r.status(), 409);
    assert_eq!(
        json_of(poll(sec, id.clone()).await).await["status"],
        "expired"
    );
    // pages
    let r = call(&t, M::GET, &format!("/login/{id}"), None, None).await;
    assert!(r
        .text()
        .await
        .unwrap()
        .contains(&format!("keyala://login/{id}")));
    let r = call(&t, M::GET, &format!("/login/{id}/qr.svg"), None, None).await;
    assert_eq!(r.headers()["content-type"], "image/svg+xml");
    assert_eq!(
        call(&t, M::GET, "/login/bad", None, None).await.status(),
        404
    );
    // universal links
    let aasa = call(
        &t,
        M::GET,
        "/.well-known/apple-app-site-association",
        None,
        None,
    )
    .await
    .text()
    .await
    .unwrap();
    assert!(aasa.contains("/login/*"));
}

#[tokio::test]
async fn web_session_is_limited_and_expires() {
    let t = T::new().await;
    let gtok = t.grant("openai", json!({"mode": "ask"})).await;
    let rid = json_of(t.chat(&gtok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let gid = t.user_get("/v1/me/grants").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let web = web_via_phone(&t).await;
    let kid = key_id_of(&t.c, &t.base, &t.sess, "openai").await;
    let (d0, d1) = {
        let today = chrono::Utc::now().date_naive();
        (
            today - chrono::Duration::days(3),
            today + chrono::Duration::days(1),
        )
    };
    // allowed: reads
    for p in [
        "/v1/me",
        "/v1/me/keys",
        "/v1/me/grants",
        "/v1/me/requests",
        "/v1/me/preferences",
        "/v1/me/apps",
        &format!("/v1/me/usage?from={d0}&to={d1}"),
        &format!("/v1/me/statements/options?from={d0}&to={d1}"),
        "/v1/me/statements",
    ] {
        assert_eq!(
            call(&t, M::GET, p, Some(&web), None).await.status(),
            200,
            "{p}"
        );
    }
    let d = call(
        &t,
        M::GET,
        &format!("/v1/me/requests/{rid}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(d.status(), 200);
    // blocked: everything that spends, changes keys or policy, or touches the account
    let blocked: Vec<(M, String, Option<Value>)> = vec![
        (
            M::POST,
            format!("/v1/me/requests/{rid}/approve"),
            Some(json!({})),
        ),
        (M::POST, format!("/v1/me/requests/{rid}/deny"), None),
        (
            M::POST,
            "/v1/me/keys".into(),
            Some(json!({"vendor": "openai", "name": "x", "api_key": "sk-test-XXXXXXXX1234"})),
        ),
        (
            M::PATCH,
            format!("/v1/me/keys/{kid}"),
            Some(json!({"name": "renamed"})),
        ),
        (
            M::PUT,
            format!("/v1/me/keys/{kid}/secret"),
            Some(json!({"api_key": "sk-test-XXXXXXXX1234"})),
        ),
        (M::POST, format!("/v1/me/keys/{kid}/check"), None),
        (M::DELETE, format!("/v1/me/keys/{kid}"), None),
        (
            M::PUT,
            format!("/v1/me/grants/{gid}/key"),
            Some(json!({"key_id": kid})),
        ),
        (
            M::POST,
            "/v1/me/statements".into(),
            Some(
                json!({"period": {"from": d0.to_string(), "to": d1.to_string()}, "scope": {"type": "all", "id": null},
                        "app_ids": ["app_x"], "formats": ["pdf"], "language": "en", "granularity": "day"}),
            ),
        ),
        (M::DELETE, "/v1/me/statements/stm_x".into(), None),
        (
            M::PATCH,
            format!("/v1/me/grants/{gid}"),
            Some(json!({"policy": {"mode": "ask"}})),
        ),
        (
            M::PATCH,
            "/v1/me/preferences".into(),
            Some(json!({"openrouter_for_direct_apis": true})),
        ),
        (
            M::POST,
            "/v1/me/devices".into(),
            Some(json!({"apns_token": APNS_A})),
        ),
        (M::POST, "/v1/me/oauth/openrouter".into(), Some(json!({}))),
        (
            M::PUT,
            "/v1/me/password".into(),
            Some(json!({"password": "a-long-enough-password"})),
        ),
        (M::DELETE, "/v1/me/password".into(), None),
        (
            M::POST,
            "/v1/me/web-login/wl_AAAAAAAAAAAAAAAAAAAAAA/approve".into(),
            None,
        ),
        (
            M::GET,
            "/v1/me/web-login/wl_AAAAAAAAAAAAAAAAAAAAAA".into(),
            None,
        ),
        (M::POST, "/v1/me/stop-all".into(), None),
        (
            M::POST,
            "/v1/me/sessions/revoke-all".into(),
            Some(json!({})),
        ),
        (
            M::POST,
            "/v1/me/delete".into(),
            Some(json!({"confirm": "DELETE", "email": "a@b.co"})),
        ),
    ];
    for (m, p, b) in blocked {
        let r = call(&t, m.clone(), &p, Some(&web), b).await;
        let st = r.status();
        let j = json_of(r).await;
        assert_eq!(
            (st.as_u16(), j["error"]["type"].as_str()),
            (403, Some("web_session_not_allowed")),
            "{m} {p}"
        );
    }
    // nothing above changed anything
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{rid}")).await["status"],
        "pending"
    );
    assert_eq!(t.user_get("/v1/me/keys").await.as_array().unwrap().len(), 1);
    // revoking a grant is allowed, and denies its pending request
    assert_eq!(
        call(
            &t,
            M::DELETE,
            &format!("/v1/me/grants/{gid}"),
            Some(&web),
            None
        )
        .await
        .status(),
        204
    );
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{rid}")).await["status"],
        "denied"
    );
    // logout works and ends only this session
    assert_eq!(
        call(&t, M::POST, "/v1/me/logout", Some(&web), None)
            .await
            .status(),
        200
    );
    assert_eq!(
        call(&t, M::GET, "/v1/me", Some(web.as_str()), None)
            .await
            .status(),
        401
    );
    assert_eq!(
        call(&t, M::GET, "/v1/me", Some(&t.sess), None)
            .await
            .status(),
        200
    );
    // expiry
    let web2 = web_via_phone(&t).await;
    assert_eq!(
        call(&t, M::GET, "/v1/me", Some(&web2), None).await.status(),
        200
    );
    sqlx_exec(
        &t,
        "UPDATE sessions SET expires_at='2000-01-01T00:00:00.000Z' WHERE scope='web'",
    )
    .await;
    assert_eq!(
        call(&t, M::GET, "/v1/me", Some(&web2), None).await.status(),
        401
    );
    // the app session is untouched by any of this and never expires
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sessions WHERE scope='app' AND expires_at IS NULL",
    )
    .fetch_one(&t.state.db)
    .await
    .unwrap();
    assert!(n >= 1);
}

#[tokio::test]
async fn web_password_set_login_and_operator_account_unchanged() {
    use sha2::{Digest, Sha256};
    let (base, c, state) = serve(Config {
        password_login: Some(("qa-user".into(), Sha256::digest("pw-long-random").into())),
        ..test_cfg()
    })
    .await;
    let t = T {
        sess: dev_session(&c, &base, "Pw@b.co").await,
        base,
        c,
        state,
    };
    let login = |u: &str, p: &str| {
        call(
            &t,
            M::POST,
            "/v1/auth/password",
            None,
            Some(json!({"username": u, "password": p})),
        )
    };
    // not set yet
    assert_eq!(login("pw@b.co", "a-very-long-password").await.status(), 401);
    // validation, then set (app session only)
    for bad in ["7-chars", &"x".repeat(201)] {
        assert_eq!(
            call(
                &t,
                M::PUT,
                "/v1/me/password",
                Some(&t.sess),
                Some(json!({"password": bad}))
            )
            .await
            .status(),
            400
        );
    }
    assert_eq!(
        call(
            &t,
            M::PUT,
            "/v1/me/password",
            None,
            Some(json!({"password": "a-very-long-password"}))
        )
        .await
        .status(),
        401
    );
    let r = call(
        &t,
        M::PUT,
        "/v1/me/password",
        Some(&t.sess),
        Some(json!({"password": "a-very-long-password"})),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(t.user_get("/v1/me").await["has_password"], true);
    let stored: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE email='pw@b.co'")
            .fetch_one(&t.state.db)
            .await
            .unwrap();
    assert!(stored.starts_with("$argon2id$") && !stored.contains("a-very-long"));
    // same 401 for a wrong password and an unknown user
    for (u, p) in [
        ("pw@b.co", "wrong-password-here"),
        ("nobody@b.co", "a-very-long-password"),
    ] {
        let r = login(u, p).await;
        assert_eq!(r.status(), 401);
        assert_eq!(json_of(r).await["error"]["type"], "invalid_credentials");
    }
    let r = json_of(login("PW@b.co", "a-very-long-password").await).await;
    assert_eq!(
        (r["scope"].as_str(), r["user"]["email"].as_str()),
        (Some("web"), Some("pw@b.co"))
    );
    let web = r["session_token"].as_str().unwrap();
    assert_eq!(
        call(&t, M::GET, "/v1/me/grants", Some(web), None)
            .await
            .status(),
        200
    );
    assert_eq!(
        call(&t, M::POST, "/v1/me/stop-all", Some(web), None)
            .await
            .status(),
        403
    );
    // resetting the password signs out web sessions (password or phone sign-in), not app sessions
    let phone_web = web_via_phone(&t).await;
    assert_eq!(
        call(
            &t,
            M::PUT,
            "/v1/me/password",
            Some(&t.sess),
            Some(json!({"password": "another-long-password"}))
        )
        .await
        .status(),
        200
    );
    for tok in [web, phone_web.as_str()] {
        assert_eq!(
            call(&t, M::GET, "/v1/me", Some(tok), None).await.status(),
            401
        );
    }
    assert_eq!(t.user_get("/v1/me").await["has_password"], true);
    assert_eq!(login("pw@b.co", "a-very-long-password").await.status(), 401);
    let web = json_of(login("pw@b.co", "another-long-password").await).await;
    let web = web["session_token"].as_str().unwrap().to_string();
    // operator account: app-scoped session exactly as before
    let op = json_of(login("qa-user", "pw-long-random").await).await;
    assert_eq!(op["user"]["email"], "qa-user@password.invalid");
    assert!(op.get("scope").is_none());
    let op_tok = op["session_token"].as_str().unwrap();
    assert_eq!(
        call(
            &t,
            M::POST,
            "/v1/me/sessions/revoke-all",
            Some(op_tok),
            Some(json!({}))
        )
        .await
        .status(),
        200
    );
    // removing the password closes the door again
    assert_eq!(
        call(&t, M::DELETE, "/v1/me/password", Some(&t.sess), None)
            .await
            .status(),
        200
    );
    assert_eq!(
        login("pw@b.co", "another-long-password").await.status(),
        401
    );
    assert_eq!(
        call(&t, M::GET, "/v1/me", Some(web.as_str()), None)
            .await
            .status(),
        401
    );
}

#[tokio::test]
async fn web_password_email_reset_link() {
    let (base, c, state) = serve(Config {
        email_mock: true,
        ..test_cfg()
    })
    .await;
    let t = T {
        sess: dev_session(&c, &base, "Rs@b.co").await,
        base,
        c,
        state,
    };
    let post = |path: &'static str, body: Value| call(&t, M::POST, path, None, Some(body));
    let all = || t.state.mail_mock.lock().unwrap().sent.clone();
    let of = |subject: &'static str| {
        all()
            .into_iter()
            .filter(|m| m.body["subject"].as_str().unwrap().starts_with(subject))
            .collect::<Vec<_>>()
    };
    let sent = || of("Reset");
    let notices = || of("Your Keyala web password was");
    let wait_mail = |n: usize| async move {
        for _ in 0..100 {
            if sent().len() >= n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no reset mail");
    };
    // no password yet, unknown account: same answer, no mail
    for e in ["rs@b.co", "nobody@b.co"] {
        let r = json_of(post("/v1/auth/password/forgot", json!({"email": e})).await).await;
        assert_eq!(r["sent"], true);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(all().is_empty());
    call(
        &t,
        M::PUT,
        "/v1/me/password",
        Some(&t.sess),
        Some(json!({"password": "first-long-password"})),
    )
    .await;
    let web = json_of(
        post(
            "/v1/auth/password",
            json!({"username": "rs@b.co", "password": "first-long-password"}),
        )
        .await,
    )
    .await;
    let web = web["session_token"].as_str().unwrap().to_string();
    // a second request replaces the first link
    for _ in 0..2 {
        assert_eq!(
            post("/v1/auth/password/forgot", json!({"email": " RS@b.co "}))
                .await
                .status(),
            200
        );
    }
    wait_mail(2).await;
    let mails = sent();
    for m in &mails {
        assert_eq!(m.body["from"], "Keyala <support@services.keyala.io>");
        assert_eq!(m.body["to"][0], "rs@b.co");
    }
    let (old, tok) = (link_of(&mails[0].body), link_of(&mails[1].body));
    let reset = |tok: String, pw: &'static str| {
        post(
            "/v1/auth/password/reset",
            json!({"token": tok, "password": pw}),
        )
    };
    let r = reset(old, "second-long-password").await;
    assert_eq!(r.status(), 400);
    assert_eq!(json_of(r).await["error"]["type"], "invalid_reset_link");
    assert_eq!(reset(tok.clone(), "short").await.status(), 400);
    assert_eq!(
        reset(tok.clone(), "second-long-password").await.status(),
        200
    );
    // once only; old password and web session gone, app session and new password work
    assert_eq!(reset(tok, "third-long-password").await.status(), 400);
    // a notice after setting it in the app and after the reset, to the same verified address
    tokio::time::sleep(Duration::from_millis(200)).await;
    let n = notices();
    assert_eq!(n.len(), 2);
    assert!(n.iter().all(|m| m.body["to"][0] == "rs@b.co"
        && m.body["subject"] == "Your Keyala web password was changed"));
    assert_eq!(
        call(&t, M::GET, "/v1/me", Some(&web), None).await.status(),
        401
    );
    assert_eq!(t.user_get("/v1/me").await["has_password"], true);
    let login = |pw: &'static str| {
        post(
            "/v1/auth/password",
            json!({"username": "rs@b.co", "password": pw}),
        )
    };
    assert_eq!(login("first-long-password").await.status(), 401);
    assert_eq!(login("second-long-password").await.status(), 200);
    // an expired link does nothing
    post("/v1/auth/password/forgot", json!({"email": "rs@b.co"})).await;
    wait_mail(3).await;
    let tok = link_of(&sent()[2].body);
    sqlx::query("UPDATE users SET reset_expires_at='2000-01-01T00:00:00.000Z'")
        .execute(&t.state.db)
        .await
        .unwrap();
    assert_eq!(reset(tok, "fourth-long-password").await.status(), 400);
}

fn link_of(b: &Value) -> String {
    let text = b["text"].as_str().unwrap();
    text.split("#reset=")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn console_apps_create_list_claim_report_rotate_and_isolation() {
    let t = T::new().await;
    let web = web_via_phone(&t).await;
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    // create (web session allowed): the secret is shown once and works as a normal app secret
    let r = call(
        &t,
        M::POST,
        "/v1/me/apps",
        Some(&web),
        Some(json!({"name": "Mine", "allowed_origins": ["https://x.dev"]})),
    )
    .await;
    assert_eq!(r.status(), 200);
    let a = json_of(r).await;
    let (id, secret) = (
        a["app_id"].as_str().unwrap().to_string(),
        a["app_secret"].as_str().unwrap().to_string(),
    );
    assert_eq!(
        call(
            &t,
            M::POST,
            "/v1/me/apps",
            Some(&web),
            Some(json!({"name": ""}))
        )
        .await
        .status(),
        400
    );
    assert_eq!(
        call(&t, M::GET, "/v1/app", Some(&secret), None)
            .await
            .status(),
        200
    );
    let l = json_of(call(&t, M::GET, "/v1/me/apps", Some(&web), None).await).await;
    assert_eq!(l.as_array().unwrap().len(), 1);
    assert_eq!(
        (
            l[0]["id"].as_str(),
            l[0]["name"].as_str(),
            l[0]["requests_7d"].as_i64()
        ),
        (Some(id.as_str()), Some("Mine"), Some(0))
    );
    assert_eq!(l[0]["allowed_origins"][0], "https://x.dev");
    // some traffic: a grant for this app, one call
    let conn = json_of(
        call(
            &t,
            M::POST,
            "/v1/connect",
            Some(&secret),
            Some(json!({"vendor": "openai"})),
        )
        .await,
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap().to_string();
    call(
        &t,
        M::POST,
        &format!("/v1/me/connect/{code}/approve"),
        Some(&t.sess),
        Some(json!({"policy": {"mode": "ask"}})),
    )
    .await;
    let g = json_of(
        call(
            &t,
            M::GET,
            &format!("/v1/connect/{code}"),
            Some(&secret),
            None,
        )
        .await,
    )
    .await;
    let gt = g["grant_token"].as_str().unwrap().to_string();
    t.chat(&gt, 0, msg()).await;
    let rid = t.pending().await;
    call(
        &t,
        M::POST,
        &format!("/v1/me/requests/{rid}/approve"),
        Some(&t.sess),
        Some(json!({})),
    )
    .await;
    t.wait_status(&rid, "completed").await;
    // report = exactly the /v1/app/report shape
    let mine = json_of(
        call(
            &t,
            M::GET,
            &format!("/v1/me/apps/{id}/report?days=7"),
            Some(&web),
            None,
        )
        .await,
    )
    .await;
    let direct =
        json_of(call(&t, M::GET, "/v1/app/report?days=7", Some(&secret), None).await).await;
    assert_eq!(mine, direct);
    assert_eq!(mine["totals"]["completed"], 1);
    assert_eq!(
        call(
            &t,
            M::GET,
            &format!("/v1/me/apps/{id}/report?days=0"),
            Some(&web),
            None
        )
        .await
        .status(),
        400
    );
    let l = json_of(call(&t, M::GET, "/v1/me/apps", Some(&web), None).await).await;
    assert_eq!(l[0]["requests_7d"], 1);
    assert!(l[0]["cost_usd_7d"].as_f64().unwrap() > 0.0);
    // another account sees nothing and cannot touch it
    assert_eq!(
        json_of(call(&t, M::GET, "/v1/me/apps", Some(&other), None).await)
            .await
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        call(
            &t,
            M::GET,
            &format!("/v1/me/apps/{id}/report"),
            Some(&other),
            None
        )
        .await
        .status(),
        404
    );
    assert_eq!(
        call(
            &t,
            M::POST,
            &format!("/v1/me/apps/{id}/secret"),
            Some(&other),
            None
        )
        .await
        .status(),
        404
    );
    let r = call(
        &t,
        M::POST,
        "/v1/me/apps/claim",
        Some(&other),
        Some(json!({"app_secret": secret})),
    )
    .await;
    assert_eq!(r.status(), 409);
    assert_eq!(json_of(r).await["error"]["type"], "already_owned");
    // rotate: the old secret dies at once
    let n = json_of(
        call(
            &t,
            M::POST,
            &format!("/v1/me/apps/{id}/secret"),
            Some(&web),
            None,
        )
        .await,
    )
    .await;
    let secret2 = n["app_secret"].as_str().unwrap().to_string();
    assert_ne!(secret, secret2);
    assert_eq!(
        call(&t, M::GET, "/v1/app", Some(&secret), None)
            .await
            .status(),
        401
    );
    assert_eq!(
        call(&t, M::GET, "/v1/app", Some(&secret2), None)
            .await
            .status(),
        200
    );
    // claim an unowned app by its secret; a bad secret is 401
    let free = json_of(
        call(
            &t,
            M::POST,
            "/v1/apps",
            None,
            Some(json!({"name": "Old one"})),
        )
        .await,
    )
    .await;
    let fsec = free["app_secret"].as_str().unwrap();
    let r = call(
        &t,
        M::POST,
        "/v1/me/apps/claim",
        Some(&web),
        Some(json!({"app_secret": fsec})),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(json_of(r).await["name"], "Old one");
    assert_eq!(
        call(
            &t,
            M::POST,
            "/v1/me/apps/claim",
            Some(&web),
            Some(json!({"app_secret": fsec}))
        )
        .await
        .status(),
        200
    ); // idempotent for the owner
    assert_eq!(
        call(
            &t,
            M::POST,
            "/v1/me/apps/claim",
            Some(&web),
            Some(json!({"app_secret": "keyala_app_nope"}))
        )
        .await
        .status(),
        401
    );
    assert_eq!(
        json_of(call(&t, M::GET, "/v1/me/apps", Some(&web), None).await)
            .await
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // deleting the account detaches the apps; they keep working with their secret
    let r = call(
        &t,
        M::POST,
        "/v1/me/delete",
        Some(&t.sess),
        Some(json!({"confirm": "DELETE", "email": "a@b.co"})),
    )
    .await;
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    let owner: Option<String> = sqlx::query_scalar("SELECT owner_user_id FROM apps WHERE id=?")
        .bind(&id)
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert!(owner.is_none());
    assert_eq!(
        call(&t, M::GET, "/v1/app", Some(&secret2), None)
            .await
            .status(),
        200
    );
}

#[tokio::test]
async fn console_page_is_served_with_strict_csp() {
    let t = T::new().await;
    let r = call(&t, M::GET, "/console", None, None).await;
    assert_eq!(r.status(), 200);
    let csp = r.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        csp.contains("default-src 'self'")
            && csp.contains("frame-ancestors 'none'")
            && csp.contains("connect-src 'self'")
    );
    assert!(!csp.contains("script-src 'unsafe-inline'"));
    assert!(r.text().await.unwrap().contains("/console.js"));
    let r = call(&t, M::GET, "/console.js", None, None).await;
    assert_eq!(r.status(), 200);
    let js = r.text().await.unwrap();
    assert!(js.contains("textContent"));
    // the sign-in QR page shows the QR and polls, but never prints the raw login URL
    assert!(js.contains("s.qr_url") && js.contains("s.login_secret"));
    assert!(!js.contains("s.url"));
}

#[tokio::test]
async fn console_apps_edit_and_delete() {
    let t = T::new().await;
    let web = web_via_phone(&t).await;
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    let a = json_of(
        call(
            &t,
            M::POST,
            "/v1/me/apps",
            Some(&web),
            Some(json!({"name": "Old", "allowed_origins": ["https://old.dev"]})),
        )
        .await,
    )
    .await;
    let (id, secret) = (
        a["app_id"].as_str().unwrap().to_string(),
        a["app_secret"].as_str().unwrap().to_string(),
    );
    let public = |o: &'static str| {
        t.c.post(format!("{}/v1/connect", t.base))
            .header("origin", o)
            .json(&json!({"vendor": "openai", "app_id": id}))
            .send()
    };
    assert_eq!(public("https://old.dev").await.unwrap().status(), 200);

    // edit: new name + origin; old origin refused, new accepted, secret unchanged
    let path = format!("/v1/me/apps/{id}");
    let e = call(&t, M::PUT, &path, Some(&web), Some(json!({"name": "New", "homepage": "https://new.dev/", "allowed_origins": ["https://new.dev"]}))).await;
    assert_eq!(e.status(), 200);
    let e = json_of(e).await;
    assert_eq!(
        (e["name"].as_str(), e["allowed_origins"][0].as_str()),
        (Some("New"), Some("https://new.dev"))
    );
    assert_eq!(public("https://old.dev").await.unwrap().status(), 403);
    assert_eq!(public("https://new.dev").await.unwrap().status(), 200);
    assert_eq!(
        json_of(call(&t, M::GET, "/v1/app", Some(&secret), None).await).await["name"],
        "New"
    );
    for bad in [
        json!({"name": ""}),
        json!({"name": "X", "allowed_origins": ["https://new.dev/path"]}),
    ] {
        assert_eq!(
            call(&t, M::PUT, &path, Some(&web), Some(bad))
                .await
                .status(),
            400
        );
    }
    assert_eq!(
        call(
            &t,
            M::PUT,
            &path,
            Some(&other),
            Some(json!({"name": "Mine now"}))
        )
        .await
        .status(),
        404
    );
    assert_eq!(
        call(&t, M::DELETE, &path, Some(&other), None)
            .await
            .status(),
        404
    );

    // traffic: an approved grant with one waiting call, plus a second pending connect code
    let code = json_of(
        call(
            &t,
            M::POST,
            "/v1/connect",
            Some(&secret),
            Some(json!({"vendor": "openai"})),
        )
        .await,
    )
    .await["connect_code"]
        .as_str()
        .unwrap()
        .to_string();
    call(
        &t,
        M::POST,
        &format!("/v1/me/connect/{code}/approve"),
        Some(&t.sess),
        Some(json!({"policy": {"mode": "ask"}})),
    )
    .await;
    let gt = json_of(
        call(
            &t,
            M::GET,
            &format!("/v1/connect/{code}"),
            Some(&secret),
            None,
        )
        .await,
    )
    .await["grant_token"]
        .as_str()
        .unwrap()
        .to_string();
    t.chat(&gt, 0, msg()).await;
    let rid = t.pending().await;
    let code2 = json_of(
        call(
            &t,
            M::POST,
            "/v1/connect",
            Some(&secret),
            Some(json!({"vendor": "openai"})),
        )
        .await,
    )
    .await["connect_code"]
        .as_str()
        .unwrap()
        .to_string();

    // delete
    let d = call(&t, M::DELETE, &path, Some(&web), None).await;
    assert_eq!(d.status(), 200);
    let d = json_of(d).await;
    assert_eq!(
        (d["grants_revoked"].as_i64(), d["requests_denied"].as_i64()),
        (Some(1), Some(1))
    );
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{rid}")).await["status"],
        "denied"
    );
    assert_eq!(t.chat(&gt, 0, msg()).await.status(), 401);
    assert_eq!(
        call(&t, M::GET, "/v1/app", Some(&secret), None)
            .await
            .status(),
        401
    );
    assert_eq!(
        call(
            &t,
            M::POST,
            "/v1/connect",
            Some(&secret),
            Some(json!({"vendor": "openai"}))
        )
        .await
        .status(),
        401
    );
    assert_eq!(public("https://new.dev").await.unwrap().status(), 403);
    assert_eq!(
        call(
            &t,
            M::POST,
            &format!("/v1/me/connect/{code2}/approve"),
            Some(&t.sess),
            Some(json!({"policy": {"mode": "ask"}}))
        )
        .await
        .status(),
        404
    );
    assert_eq!(
        json_of(call(&t, M::GET, "/v1/me/apps", Some(&web), None).await)
            .await
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        call(
            &t,
            M::GET,
            &format!("/v1/me/apps/{id}/report"),
            Some(&web),
            None
        )
        .await
        .status(),
        404
    );
    assert_eq!(
        call(&t, M::PUT, &path, Some(&web), Some(json!({"name": "Back"})))
            .await
            .status(),
        404
    );
    assert_eq!(
        call(&t, M::DELETE, &path, Some(&web), None).await.status(),
        404
    );
    let c = call(
        &t,
        M::POST,
        "/v1/me/apps/claim",
        Some(&web),
        Some(json!({"app_secret": secret})),
    )
    .await;
    assert_eq!(c.status(), 401);
    // the user's history keeps the call and the app name
    let h = t.user_get(&format!("/v1/me/requests/{rid}")).await;
    assert_eq!(h["status"], "denied");
}

fn idp_token(kid: &str, claims: Value) -> String {
    let mut h = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
    h.kid = Some(kid.into());
    let mut c = claims;
    c["exp"] = (chrono_now() + 600).into();
    c["iat"] = chrono_now().into();
    jsonwebtoken::encode(
        &h,
        &c,
        &jsonwebtoken::EncodingKey::from_rsa_pem(RSA_PEM.as_bytes()).unwrap(),
    )
    .unwrap()
}

/// Coupon notification mail goes only to the address of a VERIFIED identity token. Apple used to store any address
/// it was given for the account; that stays, but it never becomes a mail recipient unless the token says verified.
#[tokio::test]
async fn coupon_mail_address_comes_only_from_a_verified_apple_or_google_token() {
    let (base, c, _) = apple_server("k1").await;
    let login = |path: &'static str, claims: Value| {
        let (c, base) = (c.clone(), base.clone());
        async move {
            json_of(
                c.post(format!("{base}{path}"))
                    .json(&json!({"id_token": idp_token("k1", claims)}))
                    .send()
                    .await
                    .unwrap(),
            )
            .await
        }
    };
    let apple = |sub: &str, email: &str, verified: Option<Value>| {
        let mut v = json!({"iss": "https://appleid.apple.com", "aud": "app.keyala.ios", "sub": sub, "email": email});
        if let Some(x) = verified {
            v["email_verified"] = x;
        }
        v
    };
    let google = |sub: &str, email: &str, verified: bool| json!({"iss": "https://accounts.google.com", "aud": "gid.apps.googleusercontent.com", "sub": sub, "email": email, "email_verified": verified});
    // can this session's apps send coupon mail? (a batch reports email_enabled)
    let mailable = |tok: String| {
        let (c, base) = (c.clone(), base.clone());
        async move {
            let a = json_of(
                c.post(format!("{base}/v1/me/apps"))
                    .bearer_auth(&tok)
                    .json(&json!({"name": "M"}))
                    .send()
                    .await
                    .unwrap(),
            )
            .await;
            let app = a["app_id"].as_str().unwrap().to_string();
            let b = json_of(
                c.post(format!("{base}/v1/me/apps/{app}/coupons"))
                    .bearer_auth(&tok)
                    .json(&json!({"vendor": "openai", "models": ["gpt-4o-mini"], "api_key": "sk-test-ABCDEFGH1234", "per_coupon_usd": 0.1, "total_usd": 0.2,
                                  "claim_deadline": (chrono::Utc::now() + chrono::Duration::days(2)).to_rfc3339()}))
                    .send()
                    .await
                    .unwrap(),
            )
            .await;
            b["email_enabled"].clone()
        }
    };
    let tok = |r: &Value| r["session_token"].as_str().unwrap().to_string();
    // Apple, verified (Apple sends the claim as the string "true"): mailable
    let r = login(
        "/v1/auth/apple",
        apple("a1", "v1@icloud.com", Some(json!("true"))),
    )
    .await;
    assert_eq!(mailable(tok(&r)).await, true);
    // Apple, no email_verified claim: the account keeps its address as before, but it is never a recipient
    let r = login("/v1/auth/apple", apple("a2", "u2@icloud.com", None)).await;
    assert_eq!(r["user"]["email"], "u2@icloud.com");
    assert_eq!(mailable(tok(&r)).await, false);
    let r = login(
        "/v1/auth/apple",
        apple("a3", "u3@icloud.com", Some(json!(false))),
    )
    .await;
    assert_eq!(mailable(tok(&r)).await, false);
    // an existing account that signs in again without a verified address loses it (fail closed), and regains it
    // only from a later verified token
    let r = login("/v1/auth/apple", apple("a1", "v1@icloud.com", None)).await;
    assert_eq!(mailable(tok(&r)).await, false);
    let r = login(
        "/v1/auth/apple",
        apple("a1", "v1@icloud.com", Some(json!(true))),
    )
    .await;
    assert_eq!(mailable(tok(&r)).await, true);
    // Google: verified yes, unverified no
    let r = login("/v1/auth/google", google("g1", "g1@gmail.com", true)).await;
    assert_eq!(mailable(tok(&r)).await, true);
    let r = login("/v1/auth/google", google("g2", "g2@gmail.com", false)).await;
    assert_eq!(mailable(tok(&r)).await, false);
}

#[tokio::test]
async fn google_login_is_its_own_account() {
    let (base, c, _) = apple_server("k1").await;
    let post = |path: &'static str, tok: String| {
        let (c, base) = (c.clone(), base.clone());
        async move {
            c.post(format!("{base}{path}"))
                .json(&json!({"id_token": tok}))
                .send()
                .await
                .unwrap()
        }
    };
    let g = |sub: &str, aud: &str, iss: &str, verified: bool| {
        idp_token(
            "k1",
            json!({"iss": iss, "aud": aud, "sub": sub, "email": "same@b.co", "email_verified": verified}),
        )
    };
    let gi = "https://accounts.google.com";
    let aud = "gid.apps.googleusercontent.com";
    let r = json_of(post("/v1/auth/google", g("s1", aud, gi, true)).await).await;
    assert_eq!(r["user"]["auth_provider"], "google");
    assert_eq!(r["user"]["email"], "same@b.co");
    let gid = r["user"]["id"].as_str().unwrap().to_string();
    // same Google sub -> same account; the bare issuer form is accepted too
    let r = json_of(post("/v1/auth/google", g("s1", aud, "accounts.google.com", true)).await).await;
    assert_eq!(r["user"]["id"], gid.as_str());
    // Apple with the same sub string and email: a different account, never linked by email
    let a = idp_token(
        "k1",
        json!({"iss": "https://appleid.apple.com", "aud": "app.keyala.ios", "sub": "s1", "email": "same@b.co"}),
    );
    let r = json_of(post("/v1/auth/apple", a).await).await;
    assert_ne!(r["user"]["id"], gid.as_str());
    assert_eq!(r["user"]["email"], "s1@apple.invalid");
    // unverified Google email is not used
    let r = json_of(post("/v1/auth/google", g("s2", aud, gi, false)).await).await;
    assert_eq!(r["user"]["email"], "s2@google.invalid");
    let sess = r["session_token"].as_str().unwrap().to_string();
    let me = json_of(
        c.get(format!("{base}/v1/me"))
            .bearer_auth(&sess)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(me["auth_provider"], "google");
    assert_eq!(me["has_passkey"], false);
    for bad in [
        g("s1", "app.keyala.ios", gi, true),
        g("s1", aud, "https://appleid.apple.com", true),
    ] {
        let r = post("/v1/auth/google", bad).await;
        assert_eq!(r.status(), 401);
        assert_eq!(json_of(r).await["error"]["type"], "invalid_token");
    }
    // a Google token is not an Apple token
    assert_eq!(
        post("/v1/auth/apple", g("s1", aud, gi, true))
            .await
            .status(),
        401
    );
    // deletion needs a fresh Google token for the same sub
    let del = |body: Value| {
        let (c, base, sess) = (c.clone(), base.clone(), sess.clone());
        async move {
            c.post(format!("{base}/v1/me/delete"))
                .bearer_auth(&sess)
                .json(&body)
                .send()
                .await
                .unwrap()
        }
    };
    assert_eq!(
        del(json!({"confirm": "DELETE", "id_token": g("s1", aud, gi, true)}))
            .await
            .status(),
        401
    );
    let r = del(json!({"confirm": "DELETE", "id_token": g("s2", aud, gi, true)})).await;
    assert_eq!(r.status(), 200);
}

#[tokio::test]
async fn google_login_off_without_client_ids() {
    let t = T::new().await;
    let r =
        t.c.post(format!("{}/v1/auth/google", t.base))
            .json(&json!({"id_token": "x"}))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 404);
    assert_eq!(
        t.c.get(format!("{}/.well-known/assetlinks.json", t.base))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
}

/// a software authenticator: one P-256 passkey for rp "localhost"
struct Authn {
    kp: ring::signature::EcdsaKeyPair,
    id: Vec<u8>,
}
fn b64u(b: &[u8]) -> String {
    base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, b)
}
impl Authn {
    fn new() -> Authn {
        use ring::signature::{EcdsaKeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
        let rng = ring::rand::SystemRandom::new();
        let p8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let kp =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, p8.as_ref(), &rng).unwrap();
        Authn {
            kp,
            id: keyala_server::rand_b64(16).into_bytes(),
        }
    }
    fn auth_data(flags: u8, count: u32) -> Vec<u8> {
        use sha2::Digest;
        [
            &sha2::Sha256::digest(b"localhost")[..],
            &[flags],
            &count.to_be_bytes(),
        ]
        .concat()
    }
    fn client_data(ty: &str, ch: &Value, origin: &str) -> Vec<u8> {
        json!({"type": ty, "challenge": ch, "origin": origin})
            .to_string()
            .into_bytes()
    }
    fn registration(&self, opts: &Value) -> Value {
        self.registration_with(opts, 0x45, None)
    }
    fn registration_with(&self, opts: &Value, flags: u8, cross: Option<Value>) -> Value {
        use ciborium::Value as C;
        use ring::signature::KeyPair;
        let pk = self.kp.public_key().as_ref();
        let i = |n: i64| C::Integer(n.into());
        let cose = C::Map(vec![
            (i(1), i(2)),
            (i(3), i(-7)),
            (i(-1), i(1)),
            (i(-2), C::Bytes(pk[1..33].to_vec())),
            (i(-3), C::Bytes(pk[33..].to_vec())),
        ]);
        let mut key = vec![];
        ciborium::into_writer(&cose, &mut key).unwrap();
        let ad = [
            Self::auth_data(flags, 0),
            vec![0; 16],
            (self.id.len() as u16).to_be_bytes().to_vec(),
            self.id.clone(),
            key,
        ]
        .concat();
        let att = C::Map(vec![
            (C::Text("fmt".into()), C::Text("none".into())),
            (C::Text("attStmt".into()), C::Map(vec![])),
            (C::Text("authData".into()), C::Bytes(ad)),
        ]);
        let mut ao = vec![];
        ciborium::into_writer(&att, &mut ao).unwrap();
        let mut cd: Value = serde_json::from_slice(&Self::client_data(
            "webauthn.create",
            &opts["challenge"],
            "https://localhost",
        ))
        .unwrap();
        if let Some(c) = cross {
            cd["crossOrigin"] = c;
        }
        json!({"challenge_id": opts["challenge_id"], "credential_id": b64u(&self.id), "attestation_object": b64u(&ao),
            "client_data_json": b64u(cd.to_string().as_bytes()), "name": "iPhone"})
    }
    fn assertion(&self, opts: &Value, origin: &str, count: u32) -> Value {
        use sha2::Digest;
        let ad = Self::auth_data(0x05, count);
        let cd = Self::client_data("webauthn.get", &opts["challenge"], origin);
        let msg = [&ad[..], &sha2::Sha256::digest(&cd)[..]].concat();
        let sig = self
            .kp
            .sign(&ring::rand::SystemRandom::new(), &msg)
            .unwrap();
        json!({"challenge_id": opts["challenge_id"], "credential_id": b64u(&self.id), "authenticator_data": b64u(&ad),
            "client_data_json": b64u(&cd), "signature": b64u(sig.as_ref())})
    }
}

#[tokio::test]
async fn passkey_register_sign_in_and_delete() {
    let t = T::new().await;
    let post = |path: String, tok: Option<String>, body: Value| {
        let (c, base) = (t.c.clone(), t.base.clone());
        async move {
            let mut r = c.post(format!("{base}{path}")).json(&body);
            if let Some(tok) = tok {
                r = r.bearer_auth(tok);
            }
            r.send().await.unwrap()
        }
    };
    let me = Some(t.sess.clone());
    let a = Authn::new();
    let opts = json_of(
        post(
            "/v1/me/passkeys/register/options".into(),
            me.clone(),
            json!({"email": "a@b.co"}),
        )
        .await,
    )
    .await;
    assert_eq!(opts["rp_id"], "localhost");
    assert_eq!(opts["user_name"], "a@b.co");
    let reg = a.registration(&opts);
    let r = post("/v1/me/passkeys/register".into(), me.clone(), reg.clone()).await;
    assert_eq!(r.status(), 200);
    assert_eq!(json_of(r).await["name"], "iPhone");
    // challenges are single use
    let r = post("/v1/me/passkeys/register".into(), me.clone(), reg).await;
    assert_eq!(json_of(r).await["error"]["type"], "challenge_expired");
    // wrong origin at registration
    let opts = json_of(
        post(
            "/v1/me/passkeys/register/options".into(),
            me.clone(),
            json!({"email": "a@b.co"}),
        )
        .await,
    )
    .await;
    assert_eq!(opts["exclude_credentials"][0], b64u(&a.id));
    let mut bad = Authn::new().registration(&opts);
    bad["client_data_json"] = b64u(&Authn::client_data(
        "webauthn.create",
        &opts["challenge"],
        "https://evil.example",
    ))
    .into();
    assert_eq!(
        json_of(post("/v1/me/passkeys/register".into(), me.clone(), bad).await).await["error"]
            ["type"],
        "passkey_rejected"
    );
    let info = json_of(
        t.c.get(format!("{}/v1/me", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(info["has_passkey"], true);
    let uid = info["id"].as_str().unwrap().to_string();

    // sign in with no session at all
    let lo =
        || async { json_of(post("/v1/auth/passkey/options".into(), None, json!({})).await).await };
    let o = lo().await;
    let r = json_of(
        post(
            "/v1/auth/passkey".into(),
            None,
            a.assertion(&o, "https://localhost", 0),
        )
        .await,
    )
    .await;
    assert_eq!(r["user"]["id"], uid.as_str());
    assert_eq!(r["user"]["auth_provider"], "dev");
    // bad origin, someone else's key, tampered signature: all the same 401
    let other = Authn {
        kp: Authn::new().kp,
        id: a.id.clone(),
    };
    let mut tampered = a.assertion(&lo().await, "https://localhost", 0);
    tampered["signature"] = a.assertion(&lo().await, "https://localhost", 0)["signature"].clone();
    for body in [
        a.assertion(&lo().await, "https://evil.example", 0),
        other.assertion(&lo().await, "https://localhost", 0),
        tampered,
    ] {
        let r = post("/v1/auth/passkey".into(), None, body).await;
        assert_eq!(r.status(), 401);
        assert_eq!(json_of(r).await["error"]["type"], "passkey_failed");
    }
    // a counter, once used, must go up
    assert_eq!(
        post(
            "/v1/auth/passkey".into(),
            None,
            a.assertion(&lo().await, "https://localhost", 5)
        )
        .await
        .status(),
        200
    );
    assert_eq!(
        post(
            "/v1/auth/passkey".into(),
            None,
            a.assertion(&lo().await, "https://localhost", 5)
        )
        .await
        .status(),
        401
    );
    let list = json_of(
        t.c.get(format!("{}/v1/me/passkeys", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert!(list[0]["last_used_at"].is_string());

    // a passkey is a fresh identity for deletion
    let r = post(
        "/v1/me/delete".into(),
        me.clone(),
        json!({"confirm": "DELETE", "passkey": a.assertion(&lo().await, "https://localhost", 6)}),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(rows_for(&t, &uid).await, 0);
}

#[tokio::test]
async fn passkey_registration_needs_fresh_identity() {
    let t = T::new().await;
    let opts_req = |tok: String, body: Option<Value>| {
        let r =
            t.c.post(format!("{}/v1/me/passkeys/register/options", t.base))
                .bearer_auth(tok);
        match body {
            Some(b) => r.json(&b).send(),
            None => r.send(),
        }
    };
    let fresh = |tok: String, email: &'static str| {
        let response = opts_req(tok, Some(json!({ "email": email })));
        async move { json_of(response.await.unwrap()).await }
    };
    // a session alone, wrong email, unknown field, extra field next to a valid proof, non-object: all 401 reauth_failed
    for body in [
        None,
        Some(json!({})),
        Some(json!({"email": "someone@else.co"})),
        Some(json!({"nope": 1})),
        Some(json!({"email": "a@b.co", "confirm": "DELETE"})),
        Some(json!([])),
    ] {
        let r = opts_req(t.sess.clone(), body.clone()).await.unwrap();
        assert_eq!(r.status(), 401, "{body:?}");
        assert_eq!(json_of(r).await["error"]["type"], "reauth_failed");
    }
    // a valid proof works, and the challenge is bound to this account
    let a = Authn::new();
    let opts = fresh(t.sess.clone(), " A@B.co ").await;
    let reg = |tok: &str, body: Value| {
        t.c.post(format!("{}/v1/me/passkeys/register", t.base))
            .bearer_auth(tok.to_string())
            .json(&body)
            .send()
    };
    let o = dev_session(&t.c, &t.base, "other@b.co").await;
    assert_eq!(
        json_of(reg(&o, a.registration(&opts)).await.unwrap()).await["error"]["type"],
        "challenge_expired"
    );
    // crossOrigin true (or not a boolean) and BS without BE are rejected
    for (flags, cross) in [
        (0x45, Some(json!(true))),
        (0x45, Some(json!("true"))),
        (0x55, None),
    ] {
        let opts = fresh(t.sess.clone(), "a@b.co").await;
        let r = reg(&t.sess, a.registration_with(&opts, flags, cross))
            .await
            .unwrap();
        assert_eq!(json_of(r).await["error"]["type"], "passkey_rejected");
    }
    // crossOrigin false with BE+BS is fine
    let opts = fresh(t.sess.clone(), "a@b.co").await;
    let r = reg(
        &t.sess,
        a.registration_with(&opts, 0x5d, Some(json!(false))),
    )
    .await
    .unwrap();
    assert_eq!(r.status(), 200);
    // an existing passkey of this user is a valid proof; another user's passkey is not
    let lo = || async {
        json_of(
            t.c.post(format!("{}/v1/auth/passkey/options", t.base))
                .send()
                .await
                .unwrap(),
        )
        .await
    };
    let r = opts_req(
        t.sess.clone(),
        Some(json!({"passkey": a.assertion(&lo().await, "https://localhost", 0)})),
    )
    .await
    .unwrap();
    assert_eq!(r.status(), 200);
    let b = Authn::new();
    let ob = fresh(o.clone(), "other@b.co").await;
    assert_eq!(reg(&o, b.registration(&ob)).await.unwrap().status(), 200);
    let r = opts_req(
        t.sess.clone(),
        Some(json!({"passkey": b.assertion(&lo().await, "https://localhost", 0)})),
    )
    .await
    .unwrap();
    assert_eq!(r.status(), 401);
    assert_eq!(json_of(r).await["error"]["type"], "reauth_failed");
}

#[tokio::test]
async fn passkey_remove_is_owner_only() {
    let t = T::new().await;
    let a = Authn::new();
    let opts = json_of(
        t.c.post(format!("{}/v1/me/passkeys/register/options", t.base))
            .bearer_auth(&t.sess)
            .json(&json!({"email": "a@b.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let pk = json_of(
        t.c.post(format!("{}/v1/me/passkeys/register", t.base))
            .bearer_auth(&t.sess)
            .json(&a.registration(&opts))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let id = pk["id"].as_str().unwrap();
    let o = dev_session(&t.c, &t.base, "other@b.co").await;
    let del = |tok: String| {
        t.c.delete(format!("{}/v1/me/passkeys/{id}", t.base))
            .bearer_auth(tok)
            .send()
    };
    assert_eq!(del(o).await.unwrap().status(), 404);
    assert_eq!(del(t.sess.clone()).await.unwrap().status(), 204);
    assert_eq!(del(t.sess.clone()).await.unwrap().status(), 404);
}

#[tokio::test]
async fn auth_methods_reports_what_is_configured() {
    let methods = |cfg: Config| async move {
        let (base, c, _) = serve(cfg).await;
        let r = c
            .get(format!("{base}/v1/auth/methods"))
            .send()
            .await
            .unwrap(); // no auth header
        assert_eq!(r.status(), 200);
        r.json::<Value>().await.unwrap()
    };
    // test default: http public_url, no Google client IDs
    let v = methods(test_cfg()).await;
    assert_eq!(
        v,
        json!({"google": false, "passkeys": false, "passkey_rp_id": null, "password": false})
    );
    // Google configured; an http public URL still means no passkeys
    let v = methods(Config {
        google_client_ids: vec!["g.apps.googleusercontent.com".into()],
        passkey_rp_id: "mk.test".into(),
        ..test_cfg()
    })
    .await;
    assert_eq!(
        v,
        json!({"google": true, "passkeys": false, "passkey_rp_id": null, "password": false})
    );
    // https public URL whose host is the RP ID
    let v = methods(Config {
        public_url: "https://app.keyala.io".into(),
        passkey_rp_id: "app.keyala.io".into(),
        ..test_cfg()
    })
    .await;
    assert_eq!(
        v,
        json!({"google": false, "passkeys": true, "passkey_rp_id": "app.keyala.io", "password": false})
    );
    // https but the RP ID is another host (KEYALA_PASSKEY_RP_ID override): off
    let v = methods(Config {
        public_url: "https://staging.keyala.io".into(),
        passkey_rp_id: "keyala.io".into(),
        ..test_cfg()
    })
    .await;
    assert_eq!(v["passkeys"], false);
    // operator password account configured
    let v = methods(Config {
        password_login: Some(("reviewer".into(), [0; 32])),
        ..test_cfg()
    })
    .await;
    assert_eq!(v["password"], true);
}

// ---------- Plaza ----------

/// (owner, reviewer): Plaza on; the only reviewer is the Google identity `google:rev-sub`, seeded onto
/// the `rev@b.co` account the way a verified Google sign-in would store it.
async fn plaza_server() -> (T, String) {
    let (base, c, state) = serve(Config {
        plaza_enabled: true,
        plaza_reviewers: vec!["google:rev-sub".into()],
        ..test_cfg()
    })
    .await;
    let owner = dev_session(&c, &base, "owner@b.co").await;
    let rev = dev_session(&c, &base, "rev@b.co").await;
    sqlx::query("UPDATE users SET google_sub='rev-sub' WHERE email='rev@b.co'")
        .execute(&state.db)
        .await
        .unwrap();
    (
        T {
            base,
            c,
            sess: owner,
            state,
        },
        rev,
    )
}

async fn plaza_app(t: &T, name: &str, homepage: Option<&str>) -> String {
    let r = call(
        t,
        M::POST,
        "/v1/me/apps",
        Some(&t.sess),
        Some(json!({"name": name, "homepage": homepage})),
    )
    .await;
    assert_eq!(r.status(), 200);
    let v = json_of(r).await;
    // the create response keeps its shape
    assert_eq!(v.as_object().unwrap().len(), 2);
    v["app_id"].as_str().unwrap().to_string()
}

async fn plaza_public(t: &T) -> Value {
    let r = call(t, M::GET, "/v1/plaza", None, None).await;
    assert_eq!(r.status(), 200);
    json_of(r).await
}

async fn plaza_mine(t: &T, id: &str) -> Value {
    let v = json_of(call(t, M::GET, "/v1/me/apps", Some(&t.sess), None).await).await;
    v.as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .unwrap()["plaza"]
        .clone()
}

async fn plaza_decide(t: &T, rev: &str, id: &str, d: &str, name: &str, hp: &str) -> Response {
    call(
        t,
        M::POST,
        &format!("/v1/plaza/review/{id}"),
        Some(rev),
        Some(json!({"decision": d, "name": name, "homepage": hp})),
    )
    .await
}

async fn plaza_post(t: &T, id: &str) -> u16 {
    call(
        t,
        M::POST,
        &format!("/v1/me/apps/{id}/plaza"),
        Some(&t.sess),
        None,
    )
    .await
    .status()
    .as_u16()
}

#[tokio::test]
async fn plaza_is_off_by_default_and_needs_listed_reviewers() {
    // flag off: nothing exists
    let t = T::new().await;
    let id = plaza_app(&t, "A", Some("https://a.dev/")).await;
    for (m, p) in [
        (M::GET, "/v1/plaza".to_string()),
        (M::GET, "/examples".to_string()),
        (M::GET, "/examples/".to_string()),
        (M::GET, "/examples/plaza.js".to_string()),
        (M::GET, "/v1/plaza/review".to_string()),
        (M::POST, format!("/v1/me/apps/{id}/plaza")),
        (M::DELETE, format!("/v1/me/apps/{id}/plaza")),
    ] {
        assert_eq!(
            call(&t, m, &p, Some(&t.sess), None).await.status(),
            404,
            "{p}"
        );
    }
    let me = json_of(call(&t, M::GET, "/v1/me", Some(&t.sess), None).await).await;
    assert_eq!(me["plaza_enabled"], false);
    assert_eq!(me["plaza_reviewer"], false);
    assert_eq!(me["plaza_review_id"], Value::Null);
    // flag on but reviewer list empty: nobody can review, so nothing can become public
    let (base, c, state) = serve(Config {
        plaza_enabled: true,
        ..test_cfg()
    })
    .await;
    let sess = dev_session(&c, &base, "x@b.co").await;
    let t2 = T {
        base,
        c,
        sess: sess.clone(),
        state,
    };
    assert_eq!(
        call(&t2, M::GET, "/v1/plaza/review", Some(&sess), None)
            .await
            .status(),
        404
    );
    assert_eq!(plaza_public(&t2).await, json!([]));
}

#[tokio::test]
async fn plaza_submit_review_and_public_list() {
    let (t, rev) = plaza_server().await;
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    let hp = "https://cool-app.dev/";
    let id = plaza_app(&t, "Cool", Some(hp)).await;
    let path = format!("/v1/me/apps/{id}/plaza");
    assert_eq!(plaza_mine(&t, &id).await, Value::Null);
    assert_eq!(plaza_public(&t).await, json!([]));

    // CORS: any origin may read the list; reviewer routes are not opened
    let r = call(&t, M::GET, "/v1/plaza", None, None).await;
    assert_eq!(r.headers()["access-control-allow-origin"], "*");
    let r = call(&t, M::OPTIONS, "/v1/plaza", None, None).await;
    assert_eq!(r.status(), 204);
    assert_eq!(r.headers()["access-control-allow-origin"], "*");
    let r = call(&t, M::GET, "/v1/plaza/review", None, None).await;
    assert!(r.headers().get("access-control-allow-origin").is_none());

    // only the owner submits
    assert_eq!(
        call(&t, M::POST, &path, Some(&other), None).await.status(),
        404
    );
    assert_eq!(call(&t, M::POST, &path, None, None).await.status(), 401);
    let r = call(&t, M::POST, &path, Some(&t.sess), None).await;
    assert_eq!(json_of(r).await, json!({"status": "pending"}));
    assert_eq!(plaza_mine(&t, &id).await, "pending");
    assert_eq!(plaza_post(&t, &id).await, 409);
    assert_eq!(plaza_public(&t).await, json!([]), "pending is not public");

    // the owner is not a reviewer and sees 404; the reviewer sees public fields only
    assert_eq!(
        call(&t, M::GET, "/v1/plaza/review", Some(&t.sess), None)
            .await
            .status(),
        404
    );
    assert_eq!(
        plaza_decide(&t, &t.sess, &id, "approve", "Cool", hp)
            .await
            .status(),
        404
    );
    assert_eq!(
        call(&t, M::GET, "/v1/plaza/review", None, None)
            .await
            .status(),
        401
    );
    let me = json_of(call(&t, M::GET, "/v1/me", Some(&rev), None).await).await;
    assert_eq!(me["plaza_enabled"], true);
    assert_eq!(me["plaza_reviewer"], true);
    assert_eq!(me["plaza_review_id"], "google:rev-sub");
    let q = json_of(call(&t, M::GET, "/v1/plaza/review", Some(&rev), None).await).await;
    assert_eq!(q.as_array().unwrap().len(), 1);
    let mut keys: Vec<_> = q[0].as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["app_id", "homepage", "name", "status", "submitted_at"]
    );
    assert_eq!(
        call(
            &t,
            M::GET,
            "/v1/plaza/review?status=bogus",
            Some(&rev),
            None
        )
        .await
        .status(),
        400
    );

    // a decision on text the reviewer did not see is refused and changes nothing
    for (n, h) in [("Other", hp), ("Cool", "https://evil.dev/")] {
        let r = plaza_decide(&t, &rev, &id, "approve", n, h).await;
        assert_eq!(r.status(), 409);
        assert_eq!(json_of(r).await["error"]["type"], "stale_submission");
    }
    assert_eq!(
        plaza_decide(&t, &rev, &id, "bogus", "Cool", hp)
            .await
            .status(),
        400
    );
    assert_eq!(plaza_mine(&t, &id).await, "pending");

    // the owner edits between the review screen and the click: approval is refused
    let put = |n: &'static str, h: &'static str| {
        let (t, id) = (&t, id.clone());
        async move {
            call(
                t,
                M::PUT,
                &format!("/v1/me/apps/{id}"),
                Some(&t.sess),
                Some(json!({"name": n, "homepage": h, "allowed_origins": null})),
            )
            .await
        }
    };
    assert_eq!(put("Cool", "https://cool-app.dev/new").await.status(), 200);
    assert_eq!(plaza_mine(&t, &id).await, Value::Null);
    assert_eq!(
        plaza_decide(&t, &rev, &id, "approve", "Cool", hp)
            .await
            .status(),
        409
    );
    assert_eq!(plaza_public(&t).await, json!([]));

    // resubmit the new text, approve it
    let hp = "https://cool-app.dev/new";
    assert_eq!(plaza_post(&t, &id).await, 200);
    let r = plaza_decide(&t, &rev, &id, "approve", "Cool", hp).await;
    assert_eq!(json_of(r).await["status"], "approved");
    assert_eq!(
        plaza_decide(&t, &rev, &id, "approve", "Cool", hp)
            .await
            .status(),
        409
    );
    assert_eq!(
        plaza_public(&t).await,
        json!([{"name": "Cool", "homepage": hp}])
    );
    assert_eq!(plaza_mine(&t, &id).await, "approved");
    assert_eq!(plaza_post(&t, &id).await, 409);

    // origins alone keep the listing; a new name or homepage drops it at once
    let r = call(
        &t,
        M::PUT,
        &format!("/v1/me/apps/{id}"),
        Some(&t.sess),
        Some(
            json!({"name": " Cool ", "homepage": hp, "allowed_origins": ["https://cool-app.dev"]}),
        ),
    )
    .await;
    assert_eq!(json_of(r).await["plaza"], "approved");
    assert_eq!(plaza_public(&t).await.as_array().unwrap().len(), 1);
    assert_eq!(put("Cooler", hp).await.status(), 200);
    assert_eq!(plaza_public(&t).await, json!([]));
    assert_eq!(plaza_mine(&t, &id).await, Value::Null);

    // reviewer reject / take-down; a rejected app may resubmit; the owner may withdraw
    assert_eq!(plaza_post(&t, &id).await, 200);
    assert_eq!(
        plaza_decide(&t, &rev, &id, "withdraw", "Cooler", hp)
            .await
            .status(),
        409,
        "withdraw needs approved"
    );
    assert_eq!(
        plaza_decide(&t, &rev, &id, "reject", "Cooler", hp)
            .await
            .status(),
        200
    );
    assert_eq!(plaza_mine(&t, &id).await, "rejected");
    let rej = json_of(
        call(
            &t,
            M::GET,
            "/v1/plaza/review?status=rejected",
            Some(&rev),
            None,
        )
        .await,
    )
    .await;
    assert_eq!(rej.as_array().unwrap().len(), 1);
    assert_eq!(plaza_post(&t, &id).await, 200);
    assert_eq!(
        plaza_decide(&t, &rev, &id, "approve", "Cooler", hp)
            .await
            .status(),
        200
    );
    assert_eq!(
        plaza_decide(&t, &rev, &id, "withdraw", "Cooler", hp)
            .await
            .status(),
        200
    );
    assert_eq!(plaza_public(&t).await, json!([]));
    assert_eq!(plaza_post(&t, &id).await, 200);
    assert_eq!(
        call(&t, M::DELETE, &path, Some(&other), None)
            .await
            .status(),
        404
    );
    let r = call(&t, M::DELETE, &path, Some(&t.sess), None).await;
    assert_eq!(json_of(r).await, json!({"status": null}));
    assert_eq!(plaza_mine(&t, &id).await, Value::Null);

    // deleting an approved app hides it and removes it from review
    assert_eq!(plaza_post(&t, &id).await, 200);
    assert_eq!(
        plaza_decide(&t, &rev, &id, "approve", "Cooler", hp)
            .await
            .status(),
        200
    );
    assert_eq!(plaza_public(&t).await.as_array().unwrap().len(), 1);
    let r = call(
        &t,
        M::DELETE,
        &format!("/v1/me/apps/{id}"),
        Some(&t.sess),
        None,
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(plaza_public(&t).await, json!([]));
    assert_eq!(
        plaza_decide(&t, &rev, &id, "withdraw", "Cooler", hp)
            .await
            .status(),
        404
    );
}

#[tokio::test]
async fn plaza_rejects_unsafe_homepages() {
    let (t, rev) = plaza_server().await;
    let none = plaza_app(&t, "NoHome", None).await;
    assert_eq!(plaza_post(&t, &none).await, 400);
    for bad in [
        "http://a.dev/",
        "https://localhost/",
        "https://127.0.0.1/",
        "https://a.dev@evil.dev/",
        "https://user:pw@a.dev/",
        "https://printer.local/",
        "https://[::1]/",
        "javascript:alert(1)",
        "https://a.dev/<script>",
        "https://0x7f.0x1/",
        "https://nodots/",
        "https://a.dev:abc/",
        "https://example.com:999999/",
        "https://a.dev:/<x",
        "https://127.1/",
        "https://a.dev/ x",
    ] {
        let id = plaza_app(&t, "Bad", Some(bad)).await;
        assert_eq!(plaza_post(&t, &id).await, 400, "{bad}");
    }
    // valid Unicode path and IDN host are accepted, and the raw string is kept as typed
    for ok in ["https://good.dev/日本語/ページ?q=é", "https://例え.jp/"] {
        let id = plaza_app(&t, "Uni", Some(ok)).await;
        assert_eq!(plaza_post(&t, &id).await, 200, "{ok}");
        let q = json_of(call(&t, M::GET, "/v1/plaza/review", Some(&rev), None).await).await;
        let row = q
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["app_id"] == id)
            .unwrap()
            .clone();
        assert_eq!(row["homepage"], ok);
        let r = plaza_decide(&t, &rev, &id, "approve", "Uni", ok).await;
        assert_eq!(r.status(), 200, "{ok}");
    }
    // even a pending row cannot be approved if its homepage is somehow not valid
    let id = plaza_app(&t, "Good", Some("https://good.dev:8443/p?q=1")).await;
    assert_eq!(plaza_post(&t, &id).await, 200);
    sqlx_query(
        &t.state,
        &format!("UPDATE apps SET homepage='http://good.dev/' WHERE id='{id}'"),
    )
    .await;
    let r = plaza_decide(&t, &rev, &id, "approve", "Good", "http://good.dev/").await;
    assert_eq!(r.status(), 400);
}

#[tokio::test]
async fn plaza_page_is_served_with_strict_csp() {
    let (t, _) = plaza_server().await;
    for p in ["/examples", "/examples/"] {
        let r = call(&t, M::GET, p, None, None).await;
        assert_eq!(r.status(), 200);
        let csp = r.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .to_string();
        assert!(
            csp.contains("script-src 'self'")
                && csp.contains("frame-ancestors 'none'")
                && !csp.contains("script-src 'unsafe")
        );
        assert!(r.text().await.unwrap().contains("community-plaza"));
    }
    let r = call(&t, M::GET, "/examples/plaza.js", None, None).await;
    assert_eq!(r.status(), 200);
    assert!(r.text().await.unwrap().contains("/v1/plaza"));
}

async fn me_of(t: &T, s: &str) -> Value {
    json_of(call(t, M::GET, "/v1/me", Some(s), None).await).await
}

#[tokio::test]
async fn plaza_reviewers_are_stable_verified_identities() {
    use sha2::{Digest, Sha256};
    let pw = "pw-long-random";
    let cfg = |url: Option<String>, list: &[&str]| Config {
        plaza_enabled: true,
        dev_login: true,
        password_login: Some(("ops".into(), Sha256::digest(pw).into())),
        plaza_reviewers: list.iter().map(|x| x.to_string()).collect(),
        database_url: url.unwrap_or_else(|| test_cfg().database_url),
        ..test_cfg()
    };
    let list = ["google:g1", "apple:a1", "password:ops", "g1", "x@y.co"];
    // the same verified subject is a reviewer on two fresh databases, under different user ids
    let mut uids = vec![];
    for _ in 0..2 {
        let (base, c, state) = serve(cfg(None, &list)).await;
        let t = T {
            base: base.clone(),
            c: c.clone(),
            sess: String::new(),
            state,
        };
        let g = dev_session(&c, &base, "g@b.co").await;
        sqlx::query("UPDATE users SET google_sub='g1' WHERE email='g@b.co'")
            .execute(&t.state.db)
            .await
            .unwrap();
        let me = me_of(&t, &g).await;
        assert_eq!(
            (me["plaza_reviewer"].clone(), me["plaza_review_id"].clone()),
            (json!(true), json!("google:g1"))
        );
        uids.push(me["id"].clone());
        // Apple, and the operator password identity
        let a = dev_session(&c, &base, "a@b.co").await;
        sqlx::query("UPDATE users SET apple_sub='a1' WHERE email='a@b.co'")
            .execute(&t.state.db)
            .await
            .unwrap();
        assert_eq!(me_of(&t, &a).await["plaza_review_id"], "apple:a1");
        let r = c
            .post(format!("{base}/v1/auth/password"))
            .json(&json!({"username": "ops", "password": pw}))
            .send()
            .await
            .unwrap();
        let ops = json_of(r).await["session_token"]
            .as_str()
            .unwrap()
            .to_string();
        let me = me_of(&t, &ops).await;
        assert_eq!(
            (me["plaza_reviewer"].clone(), me["plaza_review_id"].clone()),
            (json!(true), json!("password:ops"))
        );
        // dev login: no identity, never a reviewer, cannot reach the password identity by email
        let d = dev_session(&c, &base, "x@y.co").await;
        let me = me_of(&t, &d).await;
        assert_eq!(
            (me["plaza_reviewer"].clone(), me["plaza_review_id"].clone()),
            (json!(false), Value::Null)
        );
        let r = c
            .post(format!("{base}/v1/auth/dev"))
            .json(&json!({"email": "ops@password.invalid"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 400);
        // same email, different provider subject: identity is the subject, not the email
        let e = dev_session(&c, &base, "same@b.co").await;
        sqlx::query("UPDATE users SET google_sub='g2' WHERE email='same@b.co'")
            .execute(&t.state.db)
            .await
            .unwrap();
        let me = me_of(&t, &e).await;
        assert_eq!(
            (me["plaza_reviewer"].clone(), me["plaza_review_id"].clone()),
            (json!(false), json!("google:g2"))
        );
        assert_eq!(
            call(&t, M::GET, "/v1/plaza/review", Some(&e), None)
                .await
                .status(),
            404
        );
    }
    assert_ne!(uids[0], uids[1], "user ids differ per database");
    // a former random user id in the list is no longer enough
    let (base, c, state) = serve(cfg(None, &[])).await;
    let s = dev_session(&c, &base, "u@b.co").await;
    let t = T {
        base: base.clone(),
        c: c.clone(),
        sess: s.clone(),
        state,
    };
    let uid = me_of(&t, &s).await["id"].as_str().unwrap().to_string();
    let (base, c, state) = serve(Config {
        database_url: t.state.cfg.database_url.clone(),
        ..cfg(None, &[&uid])
    })
    .await;
    let t = T {
        base,
        c,
        sess: s.clone(),
        state,
    };
    let me = me_of(&t, &s).await;
    assert_eq!(me["plaza_reviewer"], false);
    // flag off hides the id
    let (base, c, state) = serve(Config {
        plaza_enabled: false,
        ..cfg(None, &list)
    })
    .await;
    let g = dev_session(&c, &base, "g@b.co").await;
    sqlx::query("UPDATE users SET google_sub='g1' WHERE email='g@b.co'")
        .execute(&state.db)
        .await
        .unwrap();
    let t = T {
        base,
        c,
        sess: g.clone(),
        state,
    };
    let me = me_of(&t, &g).await;
    assert_eq!(
        (me["plaza_reviewer"].clone(), me["plaza_review_id"].clone()),
        (json!(false), Value::Null)
    );
}

// ---------- push devices (APNs + FCM), session binding ----------

const APNS_A: &str = concat!("aaaaaaaa", "aaaaaaaa", "aaaaaaaa", "aaaaaaaa", "aaaaaaaa");
const APNS_B: &str = concat!("bbbbbbbb", "bbbbbbbb", "bbbbbbbb", "bbbbbbbb", "bbbbbbbb");
const FCM_A: &str = "fcm-registration-token-aaaaaaaaaaaaaaaaaaaa:APA91bAAAA";
const FCM_B: &str = "fcm-registration-token-bbbbbbbbbbbbbbbbbbbb:APA91bBBBB";
const FCM_C: &str = "fcm-registration-token-cccccccccccccccccccc:APA91bCCCC";

async fn reg(t: &T, tok: &str, body: Value) -> Response {
    t.c.post(format!("{}/v1/me/devices", t.base))
        .bearer_auth(tok)
        .json(&body)
        .send()
        .await
        .unwrap()
}

/// (platform, token, user id, session hash) of every stored registration
async fn device_rows(t: &T) -> Vec<(String, String, String, String)> {
    sqlx::query_as(
        "SELECT platform, token, user_id, session_hash FROM devices ORDER BY platform, token",
    )
    .fetch_all(&t.state.db)
    .await
    .unwrap()
}

fn row(platform: &str, token: &str, user: &str, session: &str) -> (String, String, String, String) {
    (
        platform.into(),
        token.into(),
        user.into(),
        keyala_server::hash_token(session),
    )
}

#[tokio::test]
async fn device_registration_needs_a_native_session_and_exactly_one_valid_token() {
    let t = T::new().await;
    let uid = user_id(&t, "a@b.co").await;
    // no auth, and a web-scoped session, cannot register
    assert_eq!(
        t.c.post(format!("{}/v1/me/devices", t.base))
            .json(&json!({"apns_token": APNS_A}))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let web = web_via_phone(&t).await;
    assert_eq!(
        reg(&t, &web, json!({"apns_token": APNS_A})).await.status(),
        403
    );
    // none, both, empty, null, malformed, wrong type, too long, and any extra field (a body can never pick the
    // user or session) are all rejected and store nothing
    let bad = [
        json!({}),
        json!({"apns_token": APNS_A, "fcm_token": FCM_A}),
        json!({"apns_token": "", "fcm_token": FCM_A}),
        json!({"apns_token": ""}),
        json!({"fcm_token": ""}),
        json!({"fcm_token": null}),
        json!({"apns_token": null, "fcm_token": null}),
        json!({"apns_token": "zz".repeat(20)}),
        json!({"apns_token": "abc"}),
        json!({"apns_token": "ab".repeat(101)}),
        json!({"fcm_token": "short"}),
        json!({"fcm_token": format!("{FCM_A} with spaces")}),
        json!({"fcm_token": "a".repeat(4097)}),
        json!({"apns_token": APNS_A, "user_id": "usr_x"}),
        json!({"apns_token": APNS_A, "session_hash": "x"}),
        json!({"apns_token": ["x"]}),
        json!({"apns_token": 5}),
    ];
    for b in bad {
        let r = reg(&t, &t.sess, b.clone()).await;
        assert_eq!(r.status(), 400, "{b}");
        assert_eq!(json_of(r).await["error"]["type"], "invalid_request");
    }
    assert!(device_rows(&t).await.is_empty());

    // user and session come from the bearer token; hex is stored lowercase
    assert_eq!(
        reg(&t, &t.sess, json!({"apns_token": APNS_A.to_uppercase()}))
            .await
            .status(),
        204
    );
    assert_eq!(
        device_rows(&t).await,
        vec![row("apns", APNS_A, &uid, &t.sess)]
    );
    assert_eq!(
        reg(&t, &t.sess, json!({"fcm_token": FCM_A})).await.status(),
        204
    );
    assert_eq!(device_rows(&t).await.len(), 2);
    // the same token again changes nothing; a refreshed token replaces the session's old one per platform
    assert_eq!(
        reg(&t, &t.sess, json!({"apns_token": APNS_A}))
            .await
            .status(),
        204
    );
    assert_eq!(device_rows(&t).await.len(), 2);
    assert_eq!(
        reg(&t, &t.sess, json!({"apns_token": APNS_B}))
            .await
            .status(),
        204
    );
    assert_eq!(
        device_rows(&t).await,
        vec![
            row("apns", APNS_B, &uid, &t.sess),
            row("fcm", FCM_A, &uid, &t.sess)
        ]
    );
    // a signed-out session binds nothing
    let gone = dev_session(&t.c, &t.base, "a@b.co").await;
    assert_eq!(
        call(&t, M::POST, "/v1/me/logout", Some(&gone), None)
            .await
            .status(),
        200
    );
    assert_eq!(
        reg(&t, &gone, json!({"fcm_token": FCM_B})).await.status(),
        401
    );
    assert_eq!(device_rows(&t).await.len(), 2);
}

#[tokio::test]
async fn device_token_rebinds_to_the_current_session_and_account() {
    let t = T::new().await;
    let a = user_id(&t, "a@b.co").await;
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    let b = user_id(&t, "other@b.co").await;
    for body in [json!({"fcm_token": FCM_A}), json!({"apns_token": APNS_A})] {
        assert_eq!(reg(&t, &t.sess, body).await.status(), 204);
    }
    assert_eq!(
        device_rows(&t).await,
        vec![
            row("apns", APNS_A, &a, &t.sess),
            row("fcm", FCM_A, &a, &t.sess)
        ]
    );
    // account switch on the same phone: the other account registers the same tokens and now owns them
    for body in [json!({"fcm_token": FCM_A}), json!({"apns_token": APNS_A})] {
        assert_eq!(reg(&t, &other, body).await.status(), 204);
    }
    assert_eq!(
        device_rows(&t).await,
        vec![
            row("apns", APNS_A, &b, &other),
            row("fcm", FCM_A, &b, &other)
        ]
    );
    // switching back rebinds only what is registered again
    assert_eq!(
        reg(&t, &t.sess, json!({"fcm_token": FCM_A})).await.status(),
        204
    );
    assert_eq!(
        device_rows(&t).await,
        vec![
            row("apns", APNS_A, &b, &other),
            row("fcm", FCM_A, &a, &t.sess)
        ]
    );
    // another install of the same account (its own session) keeps its own token next to the first
    let second = dev_session(&t.c, &t.base, "a@b.co").await;
    assert_eq!(
        reg(&t, &second, json!({"fcm_token": FCM_B})).await.status(),
        204
    );
    assert_eq!(
        device_rows(&t).await,
        vec![
            row("apns", APNS_A, &b, &other),
            row("fcm", FCM_A, &a, &t.sess),
            row("fcm", FCM_B, &a, &second)
        ]
    );
}

#[tokio::test]
async fn ending_a_session_removes_exactly_its_devices() {
    let t = T::new().await;
    let a = user_id(&t, "a@b.co").await;
    let (s1, s2) = (t.sess.clone(), dev_session(&t.c, &t.base, "a@b.co").await);
    let s3 = dev_session(&t.c, &t.base, "a@b.co").await;
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    let b = user_id(&t, "other@b.co").await;
    for (tok, body) in [
        (&s1, json!({"apns_token": APNS_A})),
        (&s1, json!({"fcm_token": FCM_A})),
        (&s2, json!({"apns_token": APNS_B})),
        (&s3, json!({"fcm_token": FCM_B})),
        (&other, json!({"fcm_token": FCM_C})),
    ] {
        assert_eq!(reg(&t, tok, body).await.status(), 204);
    }
    assert_eq!(device_rows(&t).await.len(), 5);
    // logout: only that session's device
    assert_eq!(
        call(&t, M::POST, "/v1/me/logout", Some(&s2), None)
            .await
            .status(),
        200
    );
    assert_eq!(
        device_rows(&t).await,
        vec![
            row("apns", APNS_A, &a, &s1),
            row("fcm", FCM_A, &a, &s1),
            row("fcm", FCM_B, &a, &s3),
            row("fcm", FCM_C, &b, &other)
        ]
    );
    // revoke the others (keep_current default): s3's device goes, the current session's stay
    let r = json_of(
        call(
            &t,
            M::POST,
            "/v1/me/sessions/revoke-all",
            Some(&s1),
            Some(json!({})),
        )
        .await,
    )
    .await;
    assert_eq!(r["revoked"], 1);
    assert_eq!(
        device_rows(&t).await,
        vec![
            row("apns", APNS_A, &a, &s1),
            row("fcm", FCM_A, &a, &s1),
            row("fcm", FCM_C, &b, &other)
        ]
    );
    // revoke everything including this session
    let r = call(
        &t,
        M::POST,
        "/v1/me/sessions/revoke-all",
        Some(&s1),
        Some(json!({"keep_current": false})),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(device_rows(&t).await, vec![row("fcm", FCM_C, &b, &other)]);
    // account deletion removes the rest of that user's devices
    let r = call(
        &t,
        M::POST,
        "/v1/me/delete",
        Some(&other),
        Some(json!({"confirm": "DELETE", "email": "other@b.co"})),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert!(device_rows(&t).await.is_empty());
}

#[tokio::test]
async fn migration_drops_old_unbound_apns_rows() {
    let t = T::new().await;
    // put the database back the way it was before 0019: apns-only rows with no session link
    sqlx_exec(
        &t,
        "DROP TABLE devices; \
         CREATE TABLE devices (user_id TEXT NOT NULL REFERENCES users(id), apns_token TEXT NOT NULL, created_at TEXT NOT NULL, PRIMARY KEY (user_id, apns_token)); \
         INSERT INTO devices SELECT id, 'oldoldoldoldoldoldoldoldoldoldoldoldold', 't' FROM users; \
         DELETE FROM _sqlx_migrations WHERE version=19;",
    )
    .await;
    let old: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM devices")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(old, 1);
    // starting the server applies the migration: the unbound rows are gone (iOS registers again on sign-in)
    let s2 = build_state(Config {
        database_url: t.state.cfg.database_url.clone(),
        ..test_cfg()
    })
    .await
    .unwrap();
    let (rows, cols): (i64, i64) = (
        sqlx::query_scalar("SELECT COUNT(*) FROM devices")
            .fetch_one(&s2.db)
            .await
            .unwrap(),
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('devices') WHERE name IN ('platform','token','session_hash','registration_id')",
        )
        .fetch_one(&s2.db)
        .await
        .unwrap(),
    );
    assert_eq!((rows, cols), (0, 4));
    assert_eq!(
        reg(&t, &t.sess, json!({"apns_token": APNS_A}))
            .await
            .status(),
        204
    );
    assert_eq!(device_rows(&t).await.len(), 1);
}

// ---------- FCM against a local stand-in (no real provider or network) ----------

type Fut = std::pin::Pin<Box<dyn std::future::Future<Output = (u16, Value)> + Send>>;
type FcmDecide = std::sync::Arc<dyn Fn(Value) -> Fut + Send + Sync>;

/// (Authorization header, message body) of every send
type Seen = std::sync::Arc<std::sync::Mutex<Vec<(Option<String>, Value)>>>;

struct FcmMock {
    cfg: keyala_server::fcm::FcmCfg,
    seen: Seen,
    token_hits: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

fn decide(f: impl Fn(Value) -> Fut + Send + Sync + 'static) -> FcmDecide {
    std::sync::Arc::new(f)
}
fn fcm_ok() -> FcmDecide {
    decide(|_| -> Fut {
        Box::pin(async { (200, json!({"name": "projects/demo-project/messages/1"})) })
    })
}
fn unregistered() -> (u16, Value) {
    (
        404,
        json!({"error": {"code": 404, "message": "gone", "status": "NOT_FOUND", "details": [
            {"@type": "type.googleapis.com/google.firebase.fcm.v1.FcmError", "errorCode": "UNREGISTERED"}]}}),
    )
}

async fn fcm_mock(decision: FcmDecide) -> FcmMock {
    use axum::{extract::Form, http::HeaderMap, http::StatusCode, routing::post, Json};
    use std::sync::atomic::Ordering::SeqCst;
    let seen: Seen = Default::default();
    let token_hits: std::sync::Arc<std::sync::atomic::AtomicUsize> = Default::default();
    let (s2, h2) = (seen.clone(), token_hits.clone());
    let app = axum::Router::new()
        .route(
            "/token",
            post(move |Form(f): Form<std::collections::HashMap<String, String>>| {
                assert_eq!(f["grant_type"], "urn:ietf:params:oauth:grant-type:jwt-bearer");
                assert_eq!(f["assertion"].split('.').count(), 3, "a signed JWT");
                h2.fetch_add(1, SeqCst);
                async {
                    Json(json!({"access_token": "mock-access-token", "token_type": "Bearer", "expires_in": 3600}))
                }
            }),
        )
        .route(
            "/v1/projects/demo-project/messages:send",
            post(move |headers: HeaderMap, Json(body): Json<Value>| {
                let auth = headers
                    .get("authorization")
                    .map(|v| v.to_str().unwrap().to_string());
                s2.lock().unwrap().push((auth, body.clone()));
                let d = decision.clone();
                async move {
                    let (code, v) = d(body).await;
                    (StatusCode::from_u16(code).unwrap(), Json(v))
                }
            }),
        );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    FcmMock {
        cfg: keyala_server::fcm::FcmCfg {
            project_id: "demo-project".into(),
            client_email: "push@demo-project.iam.gserviceaccount.com".into(),
            private_key_pem: RSA_PEM.into(),
            token_uri: format!("{host}/token"),
            api_url: host,
        },
        seen,
        token_hits,
    }
}

async fn wait_pushes(m: &FcmMock, n: usize) -> Vec<(Option<String>, Value)> {
    for _ in 0..100 {
        {
            let s = m.seen.lock().unwrap();
            if s.len() >= n {
                return s.clone();
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("expected {n} FCM sends");
}

/// a signed-in user with an OpenAI key on a server whose FCM points at the stand-in
async fn fcm_server(cfg: keyala_server::fcm::FcmCfg) -> T {
    let (base, c, state) = serve(Config {
        fcm: Some(cfg),
        ..test_cfg()
    })
    .await;
    let sess = dev_session(&c, &base, "a@b.co").await;
    let t = T {
        base,
        c,
        sess,
        state,
    };
    assert_eq!(
        t.set_key("openai", "sk-test-SECRET1234").await.status(),
        201
    );
    t
}

/// What the server logs (every flow in this binary, captured at the production level, info) holds no grant token,
/// app secret, provider key, email, session, connect code, push token or prompt, nor a rejected model name, an
/// unmatched path or query, an unknown method or a hostile provider error body. Route templates are there.
#[tokio::test]
async fn logs_hold_no_secrets_content_or_provider_text() {
    let m = fcm_mock(decide(|_| -> Fut {
        Box::pin(async {
            (500, json!({"error": {"code": 500, "message": "LOGLEAK-FCM-TEXT", "details": [{"errorCode": "LOGLEAK-FCM-CODE"}]}}))
        })
    }))
    .await;
    let t = fcm_server(m.cfg.clone()).await;
    assert_eq!(
        reg(&t, &t.sess, json!({"fcm_token": FCM_A})).await.status(),
        204
    );
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "Demo"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let secret = app["app_secret"].as_str().unwrap().to_string();
    let conn = json_of(
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(&secret)
            .json(&json!({"vendor": "openai"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap().to_string();
    assert_eq!(
        t.c.get(format!("{}/connect/{code}", t.base))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    t.user_get(&format!("/v1/me/connect/{code}")).await;
    t.user_post(
        &format!("/v1/me/connect/{code}/approve"),
        json!({"policy": {"mode": "ask"}}),
    )
    .await;
    let p = json_of(
        t.c.get(format!("{}/v1/connect/{code}", t.base))
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap(),
    )
    .await;
    let tok = p["grant_token"].as_str().unwrap().to_string();
    assert_eq!(
        t.chat(&tok, 0, secret_msg("PROMPT-LOGLEAK-77"))
            .await
            .status(),
        202
    );
    wait_pushes(&m, 1).await;
    let bad = t
        .chat(&tok, 0, json!({"model": "LOGLEAK-MODEL", "messages": [{"role": "user", "content": "x"}], "max_tokens": 5}))
        .await;
    assert_eq!(bad.status(), 400);
    let r =
        t.c.get(format!("{}/nope/LOGLEAK-PATH?state=LOGLEAK-QUERY", t.base))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 404);
    assert!(r.headers().contains_key("x-request-id"));
    t.c.request(
        reqwest::Method::from_bytes(b"LOGLEAK").unwrap(),
        format!("{}/v1/status", t.base),
    )
    .send()
    .await
    .unwrap();
    t.c.get(format!("{}/healthz", t.base)).send().await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;

    let out = String::from_utf8(logs().0.lock().unwrap().clone()).unwrap();
    for want in [
        "event=http",
        "route=/connect/{code} status=200",
        "route=/v1/openai/chat/completions status=202",
        "route=/v1/openai/chat/completions status=400 error=",
        "route=unmatched status=404",
        "method=other",
        "FCM rejected push: 500 other",
    ] {
        assert!(out.contains(want), "missing {want:?} in logs:\n{out}");
    }
    assert!(
        !out.contains("route=/healthz"),
        "health checks are not logged"
    );
    for leak in [
        "LOGLEAK",
        secret.as_str(),
        code.as_str(),
        tok.as_str(),
        t.sess.as_str(),
        "sk-test-SECRET1234",
        "a@b.co",
        FCM_A,
    ] {
        assert!(!out.contains(leak), "{leak:?} reached the logs:\n{out}");
    }
}

#[tokio::test]
async fn fcm_pushes_for_requests_and_spend_alerts_are_generic_and_share_one_access_token() {
    let m = fcm_mock(fcm_ok()).await;
    let t = fcm_server(m.cfg.clone()).await;
    assert_eq!(
        reg(&t, &t.sess, json!({"fcm_token": FCM_A})).await.status(),
        204
    );
    // an APNs registration of the same user is not sent to FCM (and APNs is not configured here)
    assert_eq!(
        reg(
            &t,
            &dev_session(&t.c, &t.base, "a@b.co").await,
            json!({"apns_token": APNS_A})
        )
        .await
        .status(),
        204
    );

    // request created
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let r = t.chat(&tok, 0, secret_msg("PROMPT-SECRET-7731")).await;
    assert_eq!(r.status(), 202);
    let rid = json_of(r).await["request_id"].as_str().unwrap().to_string();
    let seen = wait_pushes(&m, 1).await;
    let (auth, body) = &seen[0];
    assert_eq!(auth.as_deref(), Some("Bearer mock-access-token"));
    assert_eq!(
        *body,
        json!({"message": {
            "token": FCM_A,
            "data": {"category": "KEYALA_REQUEST", "session_tag": keyala_server::hash_token(&t.sess), "request_id": rid},
            "android": {"priority": "HIGH", "ttl": "600s"}}})
    );
    assert!(body["message"].get("notification").is_none(), "data only");
    let text = body.to_string();
    for leak in [
        "Demo",
        "PROMPT",
        "gpt-",
        "openai",
        "est.",
        "$",
        "sk-test",
        t.sess.as_str(),
    ] {
        assert!(!text.contains(leak), "push leaks {leak}");
    }

    // spend alert: a trust grant whose daily alert is already exceeded
    let tok2 = t
        .grant(
            "openai",
            json!({"mode": "trust", "alert_usd_per_day": 0.000001}),
        )
        .await;
    assert_eq!(t.chat(&tok2, 5, msg()).await.status(), 200);
    let seen = wait_pushes(&m, 2).await;
    let alert = &seen[1].1["message"];
    assert!(alert.get("notification").is_none());
    assert_eq!(alert["data"]["category"], "KEYALA_ALERT");
    assert_eq!(
        alert["data"]["session_tag"],
        keyala_server::hash_token(&t.sess)
    );
    let gids: Vec<String> = t
        .user_get("/v1/me/grants")
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap().to_string())
        .collect();
    assert!(gids.contains(&alert["data"]["grant_id"].as_str().unwrap().to_string()));
    assert_eq!(alert["data"].as_object().unwrap().len(), 3);
    assert!(!seen[1].1.to_string().contains("Demo"));
    // the OAuth access token was fetched once and reused; the iOS row got nothing
    assert_eq!(m.token_hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(m.seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn fcm_failures_never_touch_requests_and_are_never_retried() {
    let fail = decide(|_| -> Fut {
        Box::pin(async { (500, json!({"error": {"code": 500, "status": "INTERNAL"}})) })
    });
    let m = fcm_mock(fail).await;
    let t = fcm_server(m.cfg.clone()).await;
    assert_eq!(
        reg(&t, &t.sess, json!({"fcm_token": FCM_A})).await.status(),
        204
    );
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    wait_pushes(&m, 1).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(m.seen.lock().unwrap().len(), 1, "one attempt, no retry");
    // the request and the device are untouched, and approving still works
    let id = t.pending().await;
    assert_eq!(device_rows(&t).await.len(), 1);
    assert_eq!(
        t.user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
            .await
            .status(),
        200
    );
    t.wait_status(&id, "completed").await;

    // the token endpoint is down: no message is sent, and the request path is unaffected
    let down = keyala_server::fcm::FcmCfg {
        token_uri: "http://127.0.0.1:1/token".into(),
        ..m.cfg.clone()
    };
    let t2 = fcm_server(down).await;
    assert_eq!(
        reg(&t2, &t2.sess, json!({"fcm_token": FCM_B}))
            .await
            .status(),
        204
    );
    let tok2 = t2.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t2.chat(&tok2, 0, msg()).await.status(), 202);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(m.seen.lock().unwrap().len(), 1);
    assert_eq!(device_rows(&t2).await.len(), 1);
    t2.pending().await;
}

#[tokio::test]
async fn unregistered_fcm_token_is_removed_only_for_its_own_registration() {
    // FCM_A is dead, FCM_B is fine; only FCM_A's row goes
    let m = fcm_mock(decide(|b: Value| -> Fut {
        Box::pin(async move {
            if b["message"]["token"] == FCM_A {
                unregistered()
            } else {
                (200, json!({}))
            }
        })
    }))
    .await;
    let t = fcm_server(m.cfg.clone()).await;
    let second = dev_session(&t.c, &t.base, "a@b.co").await;
    assert_eq!(
        reg(&t, &t.sess, json!({"fcm_token": FCM_A})).await.status(),
        204
    );
    assert_eq!(
        reg(&t, &second, json!({"fcm_token": FCM_B})).await.status(),
        204
    );
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    wait_pushes(&m, 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let a = user_id(&t, "a@b.co").await;
    assert_eq!(device_rows(&t).await, vec![row("fcm", FCM_B, &a, &second)]);
    t.pending().await;

    // a token that was rebound to another account while the send was in flight is not deleted by the stale result
    let ctx: std::sync::Arc<std::sync::Mutex<Option<(String, String)>>> = Default::default();
    let c2 = ctx.clone();
    let m = fcm_mock(decide(move |b: Value| -> Fut {
        let c2 = c2.clone();
        Box::pin(async move {
            let (base, sess_b) = c2.lock().unwrap().clone().unwrap();
            let r = Client::new()
                .post(format!("{base}/v1/me/devices"))
                .bearer_auth(sess_b)
                .json(&json!({"fcm_token": b["message"]["token"]}))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 204);
            unregistered()
        })
    }))
    .await;
    let t = fcm_server(m.cfg.clone()).await;
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    let b = user_id(&t, "other@b.co").await;
    *ctx.lock().unwrap() = Some((t.base.clone(), other.clone()));
    assert_eq!(
        reg(&t, &t.sess, json!({"fcm_token": FCM_A})).await.status(),
        204
    );
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    wait_pushes(&m, 1).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(
        device_rows(&t).await,
        vec![row("fcm", FCM_A, &b, &other)],
        "the new owner keeps the token"
    );
    t.pending().await;
}

#[tokio::test]
async fn push_delivery_only_reaches_live_app_sessions_of_the_right_user() {
    let m = fcm_mock(fcm_ok()).await;
    let t = fcm_server(m.cfg.clone()).await;
    let (s2, s3) = (
        dev_session(&t.c, &t.base, "a@b.co").await,
        dev_session(&t.c, &t.base, "a@b.co").await,
    );
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    for (tok, f) in [
        (&t.sess, FCM_A),
        (&s2, FCM_B),
        (&s3, FCM_C),
        (
            &other,
            "fcm-registration-token-xxxxxxxxxxxxxxxxxxxx:APA91bXXXX",
        ),
    ] {
        assert_eq!(reg(&t, tok, json!({"fcm_token": f})).await.status(), 204);
    }
    // s2 expired, s3 is not an app session: their rows still exist but must not be sent to
    sqlx::query("UPDATE sessions SET expires_at='2000-01-01T00:00:00.000Z' WHERE token_hash=?")
        .bind(keyala_server::hash_token(&s2))
        .execute(&t.state.db)
        .await
        .unwrap();
    sqlx::query("UPDATE sessions SET scope='web' WHERE token_hash=?")
        .bind(keyala_server::hash_token(&s3))
        .execute(&t.state.db)
        .await
        .unwrap();
    assert_eq!(device_rows(&t).await.len(), 4);
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    wait_pushes(&m, 1).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let sent: Vec<Value> = m
        .seen
        .lock()
        .unwrap()
        .iter()
        .map(|(_, b)| b["message"]["token"].clone())
        .collect();
    assert_eq!(sent, vec![json!(FCM_A)]);
}

#[tokio::test]
async fn re_registering_the_same_token_in_the_same_session_survives_a_stale_unregistered() {
    let ctx: std::sync::Arc<std::sync::Mutex<Option<(String, String)>>> = Default::default();
    let c2 = ctx.clone();
    let m = fcm_mock(decide(move |b: Value| -> Fut {
        let c2 = c2.clone();
        Box::pin(async move {
            // while the send is in flight the app registers the very same token again, from the same session
            let (base, sess) = c2.lock().unwrap().clone().unwrap();
            let r = Client::new()
                .post(format!("{base}/v1/me/devices"))
                .bearer_auth(sess)
                .json(&json!({"fcm_token": b["message"]["token"]}))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 204);
            unregistered()
        })
    }))
    .await;
    let t = fcm_server(m.cfg.clone()).await;
    *ctx.lock().unwrap() = Some((t.base.clone(), t.sess.clone()));
    assert_eq!(
        reg(&t, &t.sess, json!({"fcm_token": FCM_A})).await.status(),
        204
    );
    let reg_id = || async {
        sqlx::query_scalar::<_, String>("SELECT registration_id FROM devices WHERE token=?")
            .bind(FCM_A)
            .fetch_all(&t.state.db)
            .await
            .unwrap()
    };
    let before = reg_id().await;
    assert_eq!(before.len(), 1);
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    wait_pushes(&m, 1).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let a = user_id(&t, "a@b.co").await;
    assert_eq!(device_rows(&t).await, vec![row("fcm", FCM_A, &a, &t.sess)]);
    let after = reg_id().await;
    assert_eq!(after.len(), 1);
    assert_ne!(before, after, "every registration gets a fresh id");
    t.pending().await;
}

// ---------- operator dashboard ----------

#[tokio::test]
async fn ops_stats_are_operator_only_aggregates() {
    let (base, c, state) = serve(Config {
        operators: vec!["google:op-sub".into()],
        ..test_cfg()
    })
    .await;
    let t = T {
        sess: dev_session(&c, &base, "user@b.co").await,
        base,
        c,
        state,
    };
    let r = t.set_key("openai", "sk-test-SECRET1234").await;
    assert_eq!(r.status(), 201);
    let tok = t
        .grant("openai", json!({"mode": "count", "remaining_count": 5}))
        .await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 200);
    let op = dev_session(&t.c, &t.base, "op@b.co").await;
    sqlx::query("UPDATE users SET google_sub='op-sub' WHERE email='op@b.co'")
        .execute(&t.state.db)
        .await
        .unwrap();
    let get = |tok: Option<String>| {
        let t = &t;
        async move { call(t, M::GET, "/v1/ops/stats", tok.as_deref(), None).await }
    };
    // nobody else learns the route exists
    assert_eq!(get(None).await.status(), 401);
    assert_eq!(get(Some(t.sess.clone())).await.status(), 404);
    assert_eq!(me_of(&t, &t.sess).await["operator"], false);
    assert_eq!(me_of(&t, &op).await["operator"], true);
    // the console shows this so an operator can find their own entry, Plaza on or off
    let me = me_of(&t, &op).await;
    assert_eq!(me["stable_id"], "google:op-sub");
    assert_eq!(me["plaza_review_id"], Value::Null);
    assert_eq!(me_of(&t, &t.sess).await["stable_id"], Value::Null);
    let stats = || async { json_of(get(Some(op.clone())).await).await };
    let v = stats().await;
    assert_eq!(v["users"]["total"], 2);
    assert_eq!(v["online_5m"], 1);
    assert_eq!(v["active"]["24h"], 1);
    assert_eq!(v["requests"]["24h"]["completed"], 1);
    assert_eq!(
        (v["keys"].clone(), v["grants_active"].clone()),
        (json!(1), json!(1))
    );
    // the keys metric counts ACTIVE keys: creating one raises it, removing one lowers it (labels of removed keys do not count)
    let second = new_key(&t, "openai", "Second", "sk-test-SECOND5678").await;
    assert_eq!(stats().await["keys"], 2);
    let r = me_send(
        &t,
        reqwest::Method::DELETE,
        &t.sess,
        &format!("/v1/me/keys/{}", second["id"].as_str().unwrap()),
        json!({}),
    )
    .await;
    assert_eq!(r.status(), 204);
    assert_eq!(stats().await["keys"], 1);
    assert!(v["storage"]["db_bytes"].as_i64().unwrap() > 0);
    let text = v.to_string();
    assert!(!text.contains("user@b.co") && !text.contains("sk-test") && !text.contains("op@b.co"));
    // a call 10 minutes ago is active today but not online
    let old = |at: &str| {
        sqlx::query("UPDATE requests SET created_at=?")
            .bind(at.to_string())
            .execute(&t.state.db)
    };
    old(&(chrono::Utc::now() - chrono::Duration::minutes(10))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    .await
    .unwrap();
    let v = stats().await;
    assert_eq!(
        (v["online_5m"].clone(), v["active"]["24h"].clone()),
        (json!(0), json!(1))
    );
    // one row per finished day, written once
    old("2020-01-02T10:00:00.000Z").await.unwrap();
    sqlx::query("UPDATE users SET created_at='2020-01-02T09:00:00.000Z' WHERE email='user@b.co'")
        .execute(&t.state.db)
        .await
        .unwrap();
    let day = chrono::NaiveDate::from_ymd_opt(2020, 1, 2).unwrap();
    assert!(keyala_server::snapshot_metrics(&t.state, day)
        .await
        .unwrap());
    assert!(!keyala_server::snapshot_metrics(&t.state, day)
        .await
        .unwrap());
    let d = &stats().await["daily"][0];
    assert_eq!(
        [
            &d["day"],
            &d["users"],
            &d["new_users"],
            &d["active_users"],
            &d["requests"],
            &d["completed"]
        ],
        [
            &json!("2020-01-02"),
            &json!(1),
            &json!(1),
            &json!(1),
            &json!(1),
            &json!(1)
        ]
    );
}

// ================= KEYALA-28: multi-key, usage, statements =================

async fn me_get(t: &T, sess: &str, p: &str) -> Response {
    t.c.get(format!("{}{p}", t.base))
        .bearer_auth(sess)
        .send()
        .await
        .unwrap()
}
async fn me_send(t: &T, m: reqwest::Method, sess: &str, p: &str, b: Value) -> Response {
    t.c.request(m, format!("{}{p}", t.base))
        .bearer_auth(sess)
        .json(&b)
        .send()
        .await
        .unwrap()
}
async fn new_key(t: &T, vendor: &str, name: &str, key: &str) -> Value {
    let r = t
        .user_post(
            "/v1/me/keys",
            json!({"vendor": vendor, "name": name, "api_key": key}),
        )
        .await;
    assert_eq!(r.status(), 201, "{name}");
    json_of(r).await
}

/// App named `name` with a grant on `vendor` (ask first, then widened to trust). Returns (grant token, app id, grant id).
async fn trust_app(
    t: &T,
    name: &str,
    vendor: &str,
    key_id: Option<&str>,
) -> (String, String, String) {
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": name}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let secret = app["app_secret"].as_str().unwrap().to_string();
    let conn = json_of(
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(&secret)
            .json(&json!({"vendor": vendor}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap().to_string();
    let mut body = json!({"policy": {"mode": "ask"}});
    if let Some(k) = key_id {
        body["key_id"] = k.into();
    }
    let g = json_of(
        t.user_post(&format!("/v1/me/connect/{code}/approve"), body)
            .await,
    )
    .await;
    let gid = g["id"].as_str().unwrap().to_string();
    let p = json_of(
        t.c.get(format!("{}/v1/connect/{code}", t.base))
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap(),
    )
    .await;
    let tok = p["grant_token"].as_str().unwrap().to_string();
    let r =
        t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .json(&json!({"policy": {"mode": "trust"}}))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 200);
    (tok, app["app_id"].as_str().unwrap().to_string(), gid)
}

async fn ask_once(t: &T, tok: &str, text: &str) -> Value {
    let r = t.chat(tok, 5, json!({"model": "gpt-4o-mini", "messages": [{"role": "user", "content": text}], "max_tokens": 50})).await;
    let id = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    t.user_get(&format!("/v1/me/requests/{id}")).await
}

#[tokio::test]
async fn providers_registry_lists_exactly_the_six_vendors() {
    let t = T::new().await;
    let r =
        t.c.get(format!("{}/v1/providers", t.base))
            .send()
            .await
            .unwrap();
    assert_eq!(r.headers()["access-control-allow-origin"], "*");
    let v = json_of(r).await;
    let ids: Vec<&str> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "openai",
            "anthropic",
            "openrouter",
            "elevenlabs",
            "gemini",
            "xai"
        ]
    );
    assert_eq!(v[5]["capabilities"], json!(["proxy", "key_check"]));
    assert_eq!(v[4]["capabilities"], json!(["proxy", "key_check"]));
    assert!(v[2]["capabilities"]
        .as_array()
        .unwrap()
        .contains(&json!("routing_target")));
    assert_eq!(
        v[2]["capabilities"].as_array().unwrap().last().unwrap(),
        "usage_connection"
    );
    // text-to-speech proxy (vendors plan V2), no routing or OAuth
    assert_eq!(
        v[3]["capabilities"],
        json!(["proxy", "key_check", "usage_connection"])
    );
    assert_eq!(v[0]["capabilities"], json!(["proxy", "key_check"]));
    assert!(
        v[0]["logo_url"].is_null()
            && v[0]["console_url"]
                .as_str()
                .unwrap()
                .starts_with("https://")
    );
}

#[tokio::test]
async fn keys_crud_ownership_caps_and_no_legacy_aliases() {
    let t = T::new().await;
    let k1 = json_of(t.user_get_raw("/v1/me/keys").await).await[0].clone();
    assert_eq!(
        (
            k1["status"].as_str(),
            k1["key_version"].as_i64(),
            k1["grant_count"].as_i64()
        ),
        (Some("active"), Some(1), Some(0))
    );
    assert!(
        k1["id"].as_str().unwrap().starts_with("key_") && k1["id"].as_str().unwrap().len() == 26
    );
    assert_eq!(k1["check"]["result"], "valid");
    assert_eq!(k1["check"]["endpoint"], "https://api.openai.com/v1/models");
    let k2 = new_key(&t, "openai", "Work laptop", "sk-test-SECOND5678").await;
    let id2 = k2["id"].as_str().unwrap().to_string();
    // metadata
    let r = me_send(
        &t,
        reqwest::Method::PATCH,
        &t.sess,
        &format!("/v1/me/keys/{id2}"),
        json!({"purpose": "nightly jobs", "project": "Atlas"}),
    )
    .await;
    let p = json_of(r).await;
    assert_eq!(
        (
            p["purpose"].as_str(),
            p["project"].as_str(),
            p["name"].as_str()
        ),
        (Some("nightly jobs"), Some("Atlas"), Some("Work laptop"))
    );
    let p = json_of(
        me_send(
            &t,
            reqwest::Method::PATCH,
            &t.sess,
            &format!("/v1/me/keys/{id2}"),
            json!({"project": null}),
        )
        .await,
    )
    .await;
    assert!(p["project"].is_null() && p["purpose"] == "nightly jobs");
    for bad in [
        json!({}),
        json!({"name": null}),
        json!({"name": ""}),
        json!({"name": "x".repeat(61)}),
        json!({"colour": "red"}),
        json!({"name": "a\u{7}b"}),
    ] {
        let r = me_send(
            &t,
            reqwest::Method::PATCH,
            &t.sess,
            &format!("/v1/me/keys/{id2}"),
            bad.clone(),
        )
        .await;
        assert_eq!(r.status(), 400, "{bad}");
    }
    // replacing the secret keeps the id, raises the version; a rejected key changes nothing
    let r = me_send(
        &t,
        reqwest::Method::PUT,
        &t.sess,
        &format!("/v1/me/keys/{id2}/secret"),
        json!({"api_key": "sk-proj-KEYALA_MOCK_INVALID"}),
    )
    .await;
    assert_eq!(r.status(), 400);
    let r = json_of(
        me_send(
            &t,
            reqwest::Method::PUT,
            &t.sess,
            &format!("/v1/me/keys/{id2}/secret"),
            json!({"api_key": "sk-test-THIRD9999"}),
        )
        .await,
    )
    .await;
    assert_eq!(
        (
            r["id"].as_str(),
            r["key_version"].as_i64(),
            r["last4"].as_str()
        ),
        (Some(id2.as_str()), Some(2), Some("9999"))
    );
    let c = json_of(
        me_send(
            &t,
            reqwest::Method::POST,
            &t.sess,
            &format!("/v1/me/keys/{id2}/check"),
            json!({}),
        )
        .await,
    )
    .await;
    assert_eq!(c["check"]["result"], "valid");
    let restricted = new_key(
        &t,
        "openai",
        "Restricted",
        "sk-proj-KEYALA_MOCK_RESTRICTED9",
    )
    .await;
    assert_eq!(restricted["check"]["result"], "unverified");
    // another account sees none of it and can change none of it
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    assert_eq!(
        json_of(me_get(&t, &other, "/v1/me/keys").await)
            .await
            .as_array()
            .unwrap()
            .len(),
        0
    );
    for (m, p, b) in [
        (
            reqwest::Method::PATCH,
            format!("/v1/me/keys/{id2}"),
            json!({"name": "x"}),
        ),
        (
            reqwest::Method::PUT,
            format!("/v1/me/keys/{id2}/secret"),
            json!({"api_key": "sk-test-ZZZZZZZZ"}),
        ),
        (
            reqwest::Method::POST,
            format!("/v1/me/keys/{id2}/check"),
            json!({}),
        ),
        (
            reqwest::Method::DELETE,
            format!("/v1/me/keys/{id2}"),
            json!({}),
        ),
    ] {
        assert_eq!(
            me_send(&t, m.clone(), &other, &p, b).await.status(),
            404,
            "{m} {p}"
        );
    }
    // remove: gone from the list, 404 afterwards, key never returned anywhere
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &t.sess,
            &format!("/v1/me/keys/{id2}"),
            json!({})
        )
        .await
        .status(),
        204
    );
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &t.sess,
            &format!("/v1/me/keys/{id2}"),
            json!({})
        )
        .await
        .status(),
        404
    );
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::PATCH,
            &t.sess,
            &format!("/v1/me/keys/{id2}"),
            json!({"name": "x"})
        )
        .await
        .status(),
        404
    );
    let list = t.user_get("/v1/me/keys").await;
    assert!(!list
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k["id"] == id2.as_str()));
    let row: (Option<Vec<u8>>, String, Option<String>) =
        sqlx::query_as("SELECT ciphertext, status, purpose FROM keys WHERE id=?")
            .bind(&id2)
            .fetch_one(&t.state.db)
            .await
            .unwrap();
    assert!(row.0.is_none() && row.1 == "removed" && row.2.is_none());
    // no legacy vendor aliases
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::PUT,
            &t.sess,
            "/v1/me/keys/openai",
            json!({"api_key": "sk-test-ABCDEFGH"})
        )
        .await
        .status(),
        405
    );
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &t.sess,
            "/v1/me/keys/openai",
            json!({})
        )
        .await
        .status(),
        404
    );
    // validation of create
    for bad in [
        json!({"vendor": "elevenlabs", "name": "x", "api_key": "sk-test-ABCDEFGH"}),
        json!({"vendor": "openai", "api_key": "sk-test-ABCDEFGH"}),
        json!({"vendor": "openai", "name": "x", "api_key": "sk-test-ABCDEFGH", "extra": 1}),
        json!({"vendor": "openai", "name": "x", "api_key": "sk-ant-ABCDEFGHIJ"}),
    ] {
        assert_eq!(
            t.user_post("/v1/me/keys", bad.clone()).await.status(),
            400,
            "{bad}"
        );
    }
    // cap: 20 active per vendor (2 active openai now: the first and Restricted)
    for i in 0..18 {
        new_key(
            &t,
            "openai",
            &format!("k{i}"),
            &format!("sk-test-CAP{i:05}"),
        )
        .await;
    }
    let r = t
        .user_post(
            "/v1/me/keys",
            json!({"vendor": "openai", "name": "21st", "api_key": "sk-test-OVERFLOW1"}),
        )
        .await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (409, json!("too_many_keys"))
    );
    // removing one frees a slot
    let some = t.user_get("/v1/me/keys").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    me_send(
        &t,
        reqwest::Method::DELETE,
        &t.sess,
        &format!("/v1/me/keys/{some}"),
        json!({}),
    )
    .await;
    new_key(&t, "openai", "again", "sk-test-AGAIN0001").await;
}

#[tokio::test]
async fn dispatch_freezes_the_key_rebind_and_removal_fail_without_fallback() {
    let t = T::new().await;
    let a = t.user_get("/v1/me/keys").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (tok, _app, gid) = trust_app(&t, "Frozen", "openai", None).await; // the only key is chosen
    let g = &t.user_get("/v1/me/grants").await[0];
    assert_eq!(
        (
            g["key_id"].as_str(),
            g["key"]["last4"].as_str(),
            g["key"]["removed"].as_bool()
        ),
        (Some(a.as_str()), Some("1234"), Some(false))
    );
    let b = new_key(&t, "openai", "Second", "sk-test-SECOND5678").await;
    let b_id = b["id"].as_str().unwrap().to_string();
    // call 1 uses A and records it with its version and the tokens
    let r1 = ask_once(&t, &tok, "one").await;
    assert_eq!(r1["status"], "completed");
    assert_eq!(
        (r1["key_id"].as_str(), r1["key_version"].as_i64()),
        (Some(a.as_str()), Some(1))
    );
    assert_eq!(r1["response"]["mock_key_last4"], "1234");
    assert!(r1["input_tokens"].as_i64().unwrap() > 0 && r1["output_tokens"].as_i64().unwrap() > 0);
    assert_eq!(
        t.user_get("/v1/me/keys")
            .await
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["id"] == a.as_str())
            .unwrap()["grant_count"],
        1
    );
    // rebind: same billing vendor, owned, active only
    let anth = new_key(&t, "anthropic", "Claude", "sk-ant-test-CLAUDE0001").await;
    let rb = |k: &str| {
        let (t, p, k) = (&t, format!("/v1/me/grants/{gid}/key"), k.to_string());
        async move { me_send(t, reqwest::Method::PUT, &t.sess, &p, json!({"key_id": k})).await }
    };
    let r = rb(anth["id"].as_str().unwrap()).await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (409, json!("key_vendor_mismatch"))
    );
    assert_eq!(rb("key_doesnotexist0000000000").await.status(), 404);
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    let foreign = json_of(
        me_send(
            &t,
            reqwest::Method::POST,
            &other,
            "/v1/me/keys",
            json!({"vendor": "openai", "name": "theirs", "api_key": "sk-test-THEIRS0001"}),
        )
        .await,
    )
    .await;
    assert_eq!(rb(foreign["id"].as_str().unwrap()).await.status(), 404);
    let g = json_of(rb(&b_id).await).await;
    assert_eq!(g["key_id"], b_id.as_str());
    let used = |id: String| {
        let t = &t;
        async move {
            t.user_get("/v1/me/keys")
                .await
                .as_array()
                .unwrap()
                .iter()
                .find(|k| k["id"] == id.as_str())
                .map(|k| k["last_used_via_keyala_at"].clone())
        }
    };
    assert_eq!(
        used(b_id.clone()).await,
        Some(Value::Null),
        "never used yet"
    );
    assert!(
        used(a.clone()).await.unwrap().is_string(),
        "A was captured by call 1"
    );
    let r2 = ask_once(&t, &tok, "two").await;
    assert!(
        used(b_id.clone()).await.unwrap().is_string(),
        "B's secret was captured by call 2"
    );
    assert_eq!(
        (
            r2["key_id"].as_str(),
            r2["response"]["mock_key_last4"].as_str()
        ),
        (Some(b_id.as_str()), Some("5678"))
    );
    // replacing B's secret: next call records version 2 and uses the new secret; the older request keeps its facts
    me_send(
        &t,
        reqwest::Method::PUT,
        &t.sess,
        &format!("/v1/me/keys/{b_id}/secret"),
        json!({"api_key": "sk-test-NEWSEC4242"}),
    )
    .await;
    let r3 = ask_once(&t, &tok, "three").await;
    assert_eq!(
        (
            r3["key_version"].as_i64(),
            r3["response"]["mock_key_last4"].as_str()
        ),
        (Some(2), Some("4242"))
    );
    let again = t
        .user_get(&format!("/v1/me/requests/{}", r2["id"].as_str().unwrap()))
        .await;
    assert_eq!(again["key_version"], 1);
    // a call that waits for approval is resolved at dispatch: rebind between creation and approval takes effect
    let ask = me_send(
        &t,
        reqwest::Method::PATCH,
        &t.sess,
        &format!("/v1/me/grants/{gid}"),
        json!({"policy": {"mode": "ask"}}),
    )
    .await;
    assert_eq!(ask.status(), 200);
    let held = t.chat(&tok, 0, json!({"model": "gpt-4o-mini", "messages": [{"role": "user", "content": "held"}], "max_tokens": 50})).await;
    assert_eq!(held.status(), 202);
    let pid = t.pending().await;
    assert!(t.user_get(&format!("/v1/me/requests/{pid}")).await["key_id"].is_null());
    rb(&a).await;
    t.user_post(&format!("/v1/me/requests/{pid}/approve"), json!({}))
        .await;
    let done = t.wait_status(&pid, "completed").await;
    assert_eq!(
        (
            done["key_id"].as_str(),
            done["response"]["mock_key_last4"].as_str()
        ),
        (Some(a.as_str()), Some("1234"))
    );
    // removed key: the call fails with no_key and never uses another key; the reservation comes back
    me_send(
        &t,
        reqwest::Method::PATCH,
        &t.sess,
        &format!("/v1/me/grants/{gid}"),
        json!({"policy": {"mode": "budget", "remaining_usd": 1.0}}),
    )
    .await;
    let before = t.user_get("/v1/me/grants").await[0]["policy"]["remaining_usd"]
        .as_f64()
        .unwrap();
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &t.sess,
            &format!("/v1/me/keys/{a}"),
            json!({})
        )
        .await
        .status(),
        204
    );
    let g = t.user_get("/v1/me/grants").await[0].clone();
    assert_eq!(
        (g["key_id"].as_str(), g["key"]["removed"].as_bool()),
        (Some(a.as_str()), Some(true))
    );
    let failed = ask_once(&t, &tok, "after removal").await;
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["response"]["error"]["type"], "no_key");
    assert_eq!(failed["key"]["removed"], true);
    let after = t.user_get("/v1/me/grants").await[0]["policy"]["remaining_usd"]
        .as_f64()
        .unwrap();
    assert_eq!(before, after, "reservation refunded");
    // rebinding to a removed key is refused, to the live one works again
    assert_eq!(rb(&a).await.status(), 404);
    assert_eq!(rb(&b_id).await.status(), 200);
    assert_eq!(ask_once(&t, &tok, "back").await["status"], "completed");
}

#[tokio::test]
async fn approve_resolves_keys_and_refuses_ambiguity_and_wrong_vendor() {
    let t = T::new().await;
    let a = t.user_get("/v1/me/keys").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let b = new_key(&t, "openai", "Second", "sk-test-SECOND5678").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let anth = new_key(&t, "anthropic", "Claude", "sk-ant-test-CLAUDE0001").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "Pick"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let secret = app["app_secret"].as_str().unwrap();
    let code = json_of(
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(secret)
            .json(&json!({"vendor": "openai"}))
            .send()
            .await
            .unwrap(),
    )
    .await["connect_code"]
        .as_str()
        .unwrap()
        .to_string();
    let prev = t.user_get(&format!("/v1/me/connect/{code}")).await;
    assert_eq!(prev["keys"].as_array().unwrap().len(), 2);
    let approve = |b: Value| {
        let (t, p) = (&t, format!("/v1/me/connect/{code}/approve"));
        async move { t.user_post(&p, b).await }
    };
    let r = approve(json!({"policy": {"mode": "ask"}})).await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (409, json!("key_required"))
    );
    let r = approve(json!({"key_id": anth})).await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (409, json!("key_vendor_mismatch"))
    );
    assert_eq!(
        approve(json!({"key_id": "key_nope0000000000000000"}))
            .await
            .status(),
        404
    );
    let g = json_of(approve(json!({"key_id": b})).await).await;
    assert_eq!(g["key_id"], b.as_str());
    let _ = a;
    // no key at all for the vendor: no_key
    let app2 = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "NoKey"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code2 = json_of(
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(app2["app_secret"].as_str().unwrap())
            .json(&json!({"vendor": "openrouter"}))
            .send()
            .await
            .unwrap(),
    )
    .await["connect_code"]
        .as_str()
        .unwrap()
        .to_string();
    let r = t
        .user_post(&format!("/v1/me/connect/{code2}/approve"), json!({}))
        .await;
    assert_eq!(
        (
            r.status().as_u16(),
            json_of(r).await["error"]["type"].clone()
        ),
        (409, json!("no_key"))
    );
}

#[tokio::test]
async fn enroll_and_oauth_create_new_keys_with_ids() {
    let t = T::new().await;
    let before = t.user_get("/v1/me/keys").await.as_array().unwrap().len();
    let e = json_of(
        t.c.post(format!("{}/v1/enroll", t.base))
            .json(&json!({"vendor": "openai", "name": "From desktop", "project": "Atlas"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let (id, sec) = (
        e["enroll_id"].as_str().unwrap().to_string(),
        e["enroll_secret"].as_str().unwrap().to_string(),
    );
    t.user_post(&format!("/v1/me/enroll/{id}/claim"), json!({}))
        .await;
    let prev = t.user_get(&format!("/v1/me/enroll/{id}")).await;
    assert!(prev.get("current_last4").is_none());
    t.c.post(format!("{}/v1/enroll/{id}/key", t.base))
        .bearer_auth(&sec)
        .json(&json!({"api_key": "sk-proj-ENROLLED0001"}))
        .send()
        .await
        .unwrap();
    let r = t
        .user_post(&format!("/v1/me/enroll/{id}/confirm"), json!({}))
        .await;
    assert_eq!(r.status(), 201);
    let k = json_of(r).await;
    assert_eq!(
        (
            k["name"].as_str(),
            k["project"].as_str(),
            k["last4"].as_str()
        ),
        (Some("From desktop"), Some("Atlas"), Some("0001"))
    );
    let poll = json_of(
        t.c.get(format!("{}/v1/enroll/{id}", t.base))
            .bearer_auth(&sec)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(poll["key_id"], k["id"]);
    assert_eq!(
        t.user_get("/v1/me/keys").await.as_array().unwrap().len(),
        before + 1,
        "a new key, no overwrite"
    );
    // OAuth (mock consent): a second OpenRouter flow makes a second key
    for n in 0..2 {
        let f = json_of(
            t.user_post(
                "/v1/me/oauth/openrouter",
                json!({"name": format!("OR {n}")}),
            )
            .await,
        )
        .await;
        let url = f["auth_url"].as_str().unwrap();
        let state = url
            .split("state=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap();
        t.c.get(format!(
            "{}/oauth/openrouter/callback?state={state}&code=c{n}",
            t.base
        ))
        .send()
        .await
        .unwrap();
        let fl = t
            .user_get(&format!(
                "/v1/me/oauth/openrouter/flows/{}",
                f["flow_id"].as_str().unwrap()
            ))
            .await;
        assert_eq!(fl["status"], "saved");
        assert!(fl["key_id"].as_str().unwrap().starts_with("key_"));
    }
    let or: Vec<_> = t
        .user_get("/v1/me/keys")
        .await
        .as_array()
        .unwrap()
        .iter()
        .filter(|k| k["vendor"] == "openrouter")
        .cloned()
        .collect();
    assert_eq!(or.len(), 2);
}

fn now_minus_days(d: i64) -> chrono::NaiveDate {
    chrono::Utc::now().date_naive() - chrono::Duration::days(d)
}

#[tokio::test]
async fn usage_buckets_by_utc_day_keeps_unknown_cost_null_and_hides_foreign_data() {
    let t = T::new().await;
    let kid = t.user_get("/v1/me/keys").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (tok, app_id, _g) = trust_app(&t, "Meter", "openai", None).await;
    let metered = ask_once(&t, &tok, "priced").await;
    let unmetered = ask_once(&t, &tok, "KEYALA_MOCK_NOUSAGE").await;
    assert_eq!(unmetered["status"], "completed");
    assert!(unmetered["actual_usd"].is_null());
    // one still waiting for the phone: never dispatched, so no key
    let (ask_tok, _a2, ask_gid) = trust_app(&t, "Waiting", "openai", None).await;
    me_send(
        &t,
        reqwest::Method::PATCH,
        &t.sess,
        &format!("/v1/me/grants/{ask_gid}"),
        json!({"policy": {"mode": "ask"}}),
    )
    .await;
    t.chat(&ask_tok, 0, msg()).await;
    // place the calls on specific UTC days, right at the boundaries
    let (d1, d0) = (now_minus_days(1), now_minus_days(0));
    for (id, ts) in [
        (
            metered["id"].as_str().unwrap(),
            format!("{d1}T23:59:59.999Z"),
        ),
        (
            unmetered["id"].as_str().unwrap(),
            format!("{d0}T00:00:00.000Z"),
        ),
    ] {
        sqlx::query("UPDATE requests SET created_at=? WHERE id=?")
            .bind(ts)
            .bind(id)
            .execute(&t.state.db)
            .await
            .unwrap();
    }
    let to = d0 + chrono::Duration::days(1);
    let q = format!("/v1/me/usage?from={d1}&to={to}&group_by=key");
    let u = t.user_get(&q).await;
    assert_eq!(
        (
            u["source"].as_str(),
            u["bucket"].as_str(),
            u["period"]["timezone"].as_str()
        ),
        (Some("keyala"), Some("day"), Some("UTC"))
    );
    let s = u["series"].as_array().unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(
        (
            s[0]["date"].as_str().unwrap(),
            s[0]["requests"].as_i64().unwrap()
        ),
        (d1.to_string().as_str(), 1)
    );
    let micro = (metered["actual_usd"].as_f64().unwrap() * 1e6).round() as i64;
    assert_eq!(s[0]["cost_micro"].as_i64(), Some(micro));
    // the day with only an unmetered call and a waiting one: counts yes, cost unknown (null, not 0)
    assert_eq!(
        (
            s[1]["requests"].as_i64(),
            s[1]["unmetered"].as_i64(),
            s[1]["pending"].as_i64()
        ),
        (Some(2), Some(1), Some(1))
    );
    assert!(s[1]["cost_micro"].is_null() && s[1]["cost_usd"].is_null());
    // tokens too: a day with only an unmetered call and a waiting one reported none, so they are unknown (null), not 0
    assert!(s[1]["input_tokens"].is_null() && s[1]["output_tokens"].is_null());
    assert!(
        s[0]["input_tokens"].as_i64().unwrap() > 0,
        "a metered day has known tokens"
    );
    // a REPORTED zero stays 0: the metered call's tokens are set to 0 and the day sums to 0, not null
    sqlx::query("UPDATE requests SET input_tokens=0, output_tokens=0 WHERE id=?")
        .bind(metered["id"].as_str().unwrap())
        .execute(&t.state.db)
        .await
        .unwrap();
    let z = t
        .user_get(&format!("/v1/me/usage?from={d1}&to={to}&group_by=key"))
        .await;
    assert_eq!(
        (
            z["series"][0]["input_tokens"].as_i64(),
            z["series"][0]["output_tokens"].as_i64()
        ),
        (Some(0), Some(0))
    );
    assert!(z["series"][1]["input_tokens"].is_null());
    assert_eq!(
        z["totals"]["input_tokens"], 0,
        "known zero plus unknown is zero"
    );
    assert_eq!(z["groups"][0]["totals"]["output_tokens"], 0);
    // groups: a group whose calls reported nothing is null
    sqlx::query("UPDATE requests SET input_tokens=NULL, output_tokens=NULL")
        .execute(&t.state.db)
        .await
        .unwrap();
    let n = t
        .user_get(&format!("/v1/me/usage?from={d1}&to={to}&group_by=key"))
        .await;
    assert!(
        n["totals"]["input_tokens"].is_null()
            && n["groups"][0]["totals"]["output_tokens"].is_null()
    );
    assert!(n["groups"][0]["series"][0]["input_tokens"].is_null());
    assert!(n["unattributed"]["input_tokens"].is_null());
    assert_eq!(n["totals"]["requests"], 3, "counts stay numbers");
    assert_eq!(
        (
            u["totals"]["requests"].as_i64(),
            u["totals"]["cost_micro"].as_i64()
        ),
        (Some(3), Some(micro))
    );
    assert_eq!(
        (
            u["unattributed"]["requests"].as_i64(),
            u["unattributed"]["pending"].as_i64()
        ),
        (Some(1), Some(1))
    );
    let g = u["groups"].as_array().unwrap();
    assert_eq!(
        (
            g.len(),
            g[0]["id"].as_str(),
            g[0]["totals"]["requests"].as_i64()
        ),
        (1, Some(kid.as_str()), Some(2))
    );
    // filters: key, app, vendor, project; groups by app/model/vendor
    let by = |extra: &str| {
        let (t, p) = (&t, format!("/v1/me/usage?from={d1}&to={to}{extra}"));
        async move { t.user_get(&p).await }
    };
    assert_eq!(by(&format!("&key_id={kid}")).await["totals"]["requests"], 2);
    assert_eq!(
        by(&format!("&app_id={app_id}")).await["totals"]["requests"],
        2
    );
    assert_eq!(by("&vendor=anthropic").await["totals"]["requests"], 0);
    assert_eq!(by("&project=nothing").await["totals"]["requests"], 0);
    assert_eq!(
        by("&group_by=app").await["groups"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        by("&group_by=model").await["groups"][0]["label"],
        "gpt-4o-mini"
    );
    assert_eq!(by("&group_by=vendor").await["groups"][0]["label"], "OpenAI");
    me_send(
        &t,
        reqwest::Method::PATCH,
        &t.sess,
        &format!("/v1/me/keys/{kid}"),
        json!({"project": "Atlas"}),
    )
    .await;
    assert_eq!(by("&project=Atlas").await["totals"]["requests"], 2);
    // someone else's key id or app id: an empty answer, no error, nothing revealed
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    let f = json_of(
        me_get(
            &t,
            &other,
            &format!("/v1/me/usage?from={d1}&to={to}&key_id={kid}"),
        )
        .await,
    )
    .await;
    assert_eq!(
        (
            f["totals"]["requests"].as_i64(),
            f["totals"]["cost_micro"].is_null()
        ),
        (Some(0), true)
    );
    let f = json_of(
        me_get(
            &t,
            &other,
            &format!("/v1/me/usage?from={d1}&to={to}&group_by=app"),
        )
        .await,
    )
    .await;
    assert!(f["groups"].as_array().unwrap().is_empty());
    // coupon-free, validated input
    let far = d0 + chrono::Duration::days(3);
    for bad in [
        format!("from={d0}&to={d0}"),
        format!("from={d1}&to={far}"),
        "from=2025-01-01&to=2026-12-31".to_string(),
        "from=2026-1-1&to=2026-1-2".to_string(),
        format!("from={d1}&to={to}&bucket=hour"),
        format!("from={d1}&to={to}&group_by=foo"),
        format!("from={d1}"),
    ] {
        assert_eq!(
            me_get(&t, &t.sess, &format!("/v1/me/usage?{bad}"))
                .await
                .status(),
            400,
            "{bad}"
        );
    }
}

#[tokio::test]
async fn legacy_keys_migrate_in_one_transaction_and_roll_back_on_failure() {
    let url = test_cfg().database_url;
    let mk = || Config {
        database_url: url.clone(),
        ..test_cfg()
    };
    let s1 = build_state(Config {
        database_url: url.clone(),
        ..test_cfg()
    })
    .await
    .unwrap();
    for q in [
        "INSERT INTO users (id,email,created_at) VALUES ('u','a@b.co','t')",
        "INSERT INTO apps (id,name,secret_hash,created_at) VALUES ('a','A','h','t')",
        "INSERT INTO grants (id,user_id,app_id,vendor,mode,created_at) VALUES ('g1','u','a','openai','trust','t')",
        "INSERT INTO grants (id,user_id,app_id,vendor,mode,created_at,billing_vendor) VALUES ('g2','u','a','openai','trust','t','openrouter')",
    ] {
        sqlx::query(q).execute(&s1.db).await.unwrap();
    }
    for (v, k) in [
        ("openai", "sk-test-LEGACY1111"),
        ("openrouter", "sk-or-v1-LEGACY2222"),
    ] {
        let (ct, n) = keyala_server::encrypt(&[7u8; 32], &keyala_server::legacy_key_aad("u", v), k);
        sqlx::query("INSERT INTO api_keys (user_id,vendor,ciphertext,nonce,last4,created_at) VALUES ('u',?,?,?,?,'t')")
            .bind(v).bind(ct).bind(n).bind(&k[k.len() - 4..]).execute(&s1.db).await.unwrap();
    }
    // a row that cannot be decrypted: the whole move is refused and nothing changes
    sqlx::query("INSERT INTO api_keys (user_id,vendor,ciphertext,nonce,last4,created_at) VALUES ('u','anthropic',x'0102',x'000000000000000000000000','zzzz','t')").execute(&s1.db).await.unwrap();
    drop(s1);
    assert!(
        build_state(mk()).await.is_err(),
        "startup must refuse a half-readable key store"
    );
    let db = sqlx::SqlitePool::connect(&url).await.unwrap();
    let n = |q: &'static str| {
        let db = db.clone();
        async move {
            sqlx::query_scalar::<_, i64>(q)
                .fetch_one(&db)
                .await
                .unwrap()
        }
    };
    assert_eq!(
        (
            n("SELECT COUNT(*) FROM keys").await,
            n("SELECT COUNT(*) FROM api_keys").await
        ),
        (0, 3)
    );
    assert_eq!(
        n("SELECT COUNT(*) FROM grants WHERE key_id IS NOT NULL").await,
        0
    );
    sqlx::query("DELETE FROM api_keys WHERE vendor='anthropic'")
        .execute(&db)
        .await
        .unwrap();
    db.close().await;
    let s2 = build_state(mk()).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM api_keys")
            .fetch_one(&s2.db)
            .await
            .unwrap(),
        0
    );
    #[allow(clippy::type_complexity)]
    let rows: Vec<(String, String, String, Vec<u8>, Vec<u8>)> =
        sqlx::query_as("SELECT id, vendor, name, ciphertext, nonce FROM keys ORDER BY vendor")
            .fetch_all(&s2.db)
            .await
            .unwrap();
    assert_eq!(rows.len(), 2);
    for (id, v, name, ct, nonce) in &rows {
        assert!(id.starts_with("key_"));
        assert!(name.starts_with(if v == "openai" {
            "OpenAI ••••"
        } else {
            "OpenRouter ••••"
        }));
        let plain =
            keyala_server::decrypt(&[7u8; 32], &keyala_server::key_aad("u", v, id), ct, nonce)
                .expect("new AAD");
        assert!(plain.ends_with(if v == "openai" { "1111" } else { "2222" }));
        assert!(
            keyala_server::decrypt(
                &[7u8; 32],
                &keyala_server::legacy_key_aad("u", v),
                ct,
                nonce
            )
            .is_none(),
            "old AAD no longer opens it"
        );
    }
    // grants follow their BILLING vendor: the routed one binds the OpenRouter key
    let g: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT id, key_id FROM grants ORDER BY id")
            .fetch_all(&s2.db)
            .await
            .unwrap();
    assert_eq!(g[0].1.as_deref(), Some(rows[0].0.as_str()));
    assert_eq!(g[1].1.as_deref(), Some(rows[1].0.as_str()));
    // restarting again changes nothing
    drop(s2);
    let s3 = build_state(mk()).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM keys")
            .fetch_one(&s3.db)
            .await
            .unwrap(),
        2
    );
}

#[tokio::test]
async fn coupon_calls_never_touch_personal_keys_even_with_none() {
    // the sponsored path has its own tests (tests/coupon.rs); here: a connect to a normal vendor with no key stays no_key
    let t = T::new().await;
    let kid = t.user_get("/v1/me/keys").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    me_send(
        &t,
        reqwest::Method::DELETE,
        &t.sess,
        &format!("/v1/me/keys/{kid}"),
        json!({}),
    )
    .await;
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "X"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = json_of(
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(app["app_secret"].as_str().unwrap())
            .json(&json!({"vendor": "openai"}))
            .send()
            .await
            .unwrap(),
    )
    .await["connect_code"]
        .as_str()
        .unwrap()
        .to_string();
    let r = t
        .user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"key_id": kid}),
        )
        .await;
    assert_eq!(r.status(), 404, "a removed key cannot fund a grant");
}

/// Statement tests need the pinned Typst binary: KEYALA_TYPST_BIN, or the one in .local/tools, or `typst` on PATH.
/// Without any, they say so and pass (CI installs Typst 0.15.1 and runs them for real).
fn typst_for_tests() -> bool {
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.local/tools");
        let local = root.join("typst-aarch64-apple-darwin/typst");
        if std::env::var("KEYALA_TYPST_BIN").is_err() && local.exists() {
            std::env::set_var("KEYALA_TYPST_BIN", &local);
        }
        if std::env::var("KEYALA_FONT_DIR").is_err() && root.join("fonts").exists() {
            std::env::set_var("KEYALA_FONT_DIR", root.join("fonts"));
        }
        let bin = std::env::var("KEYALA_TYPST_BIN").unwrap_or_else(|_| "typst".into());
        let ok = std::process::Command::new(bin)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            eprintln!("SKIPPED: no Typst binary (set KEYALA_TYPST_BIN)");
        }
        ok
    })
}

fn sha_hex(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

async fn stm_body(t: &T, apps: &[&str], extra: Value) -> Value {
    let today = chrono::Utc::now().date_naive();
    let mut b = json!({"period": {"from": (today - chrono::Duration::days(2)).to_string(), "to": (today + chrono::Duration::days(1)).to_string()},
        "scope": {"type": "all", "id": null}, "app_ids": apps, "formats": ["pdf", "csv"], "language": "en", "granularity": "key_app_model", "user_label": null});
    for (k, v) in extra.as_object().unwrap() {
        b[k] = v.clone();
    }
    let _ = t;
    b
}

#[tokio::test]
async fn statements_are_frozen_private_hashed_numbered_and_expire() {
    if !typst_for_tests() {
        return;
    }
    let t = T::new().await;
    let kid = t.user_get("/v1/me/keys").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    me_send(
        &t,
        reqwest::Method::PATCH,
        &t.sess,
        &format!("/v1/me/keys/{kid}"),
        json!({"name": "=HYPERLINK(\"x\")", "project": "Atlas"}),
    )
    .await;
    let (tok_a, app_a, _) = trust_app(&t, "Visible App", "openai", None).await;
    let (tok_b, app_b, _) = trust_app(&t, "Hidden Unselected App", "openai", None).await;
    let ra = ask_once(&t, &tok_a, "a").await;
    ask_once(&t, &tok_a, "KEYALA_MOCK_NOUSAGE").await;
    ask_once(&t, &tok_b, "b").await;
    let micro_a = (ra["actual_usd"].as_f64().unwrap() * 1e6).round() as i64;
    let today = chrono::Utc::now().date_naive();
    let (from, to) = (
        (today - chrono::Duration::days(2)).to_string(),
        (today + chrono::Duration::days(1)).to_string(),
    );

    // options: only apps with eligible calls in period + scope; totals preview
    let o = t
        .user_get(&format!("/v1/me/statements/options?from={from}&to={to}"))
        .await;
    let names: Vec<&str> = o["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Hidden Unselected App", "Visible App"]);
    assert_eq!(o["apps"][1]["requests"], 2);
    assert_eq!(
        (
            o["apps"][1]["metered"].as_i64(),
            o["apps"][1]["unmetered"].as_i64()
        ),
        (Some(1), Some(1))
    );
    assert_eq!(o["totals"]["requests"], 3);
    let o = t
        .user_get(&format!(
            "/v1/me/statements/options?from={from}&to={to}&scope_type=app&scope_id={app_a}"
        ))
        .await;
    assert_eq!(o["apps"].as_array().unwrap().len(), 1);
    let o = t
        .user_get(&format!(
            "/v1/me/statements/options?from={from}&to={to}&scope_type=project&scope_id=Atlas"
        ))
        .await;
    assert_eq!(o["scope"]["label"], "Atlas");
    let other = dev_session(&t.c, &t.base, "other@b.co").await;
    assert_eq!(
        me_get(
            &t,
            &other,
            &format!("/v1/me/statements/options?from={from}&to={to}&scope_type=key&scope_id={kid}")
        )
        .await
        .status(),
        404
    );
    assert_eq!(
        me_get(
            &t,
            &other,
            &format!("/v1/me/statements/options?from={from}&to={to}")
        )
        .await
        .status(),
        200
    );
    assert_eq!(
        json_of(
            me_get(
                &t,
                &other,
                &format!("/v1/me/statements/options?from={from}&to={to}")
            )
            .await
        )
        .await["apps"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // create: selected app only
    let r = t
        .user_post(
            "/v1/me/statements",
            stm_body(&t, &[&app_a], json!({"user_label": "Q4 =review"})).await,
        )
        .await;
    assert_eq!(r.status(), 201);
    let s1 = json_of(r).await;
    let ym = chrono::Utc::now().format("%Y-%m").to_string();
    assert_eq!(s1["number"], format!("KS-{ym}-0001"));
    assert_eq!(
        (
            s1["totals"]["requests"].as_i64(),
            s1["totals"]["metered"].as_i64(),
            s1["totals"]["unmetered"].as_i64()
        ),
        (Some(2), Some(1), Some(1))
    );
    assert_eq!(
        (
            s1["totals"]["known_cost_micro"].as_i64(),
            s1["totals"]["fee_micro"].as_i64()
        ),
        (Some(micro_a), Some(0))
    );
    assert_eq!(s1["provisional"], true);
    assert_eq!(s1["apps"].as_array().unwrap().len(), 1);
    assert_eq!(
        s1["available_app_count"], 2,
        "one of two eligible apps selected"
    );
    assert_eq!(s1["scope"]["type"], "all");
    assert!(s1["price_version"]
        .as_str()
        .unwrap()
        .starts_with("pricing-"));
    let sid = s1["id"].as_str().unwrap().to_string();
    let files = s1["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    // downloads match the recorded hashes; CSV is canonical, guarded and private
    let csv = t
        .user_get_raw(&format!("/v1/me/statements/{sid}/files/csv"))
        .await;
    assert_eq!(csv.headers()["content-type"], "text/csv; charset=utf-8");
    assert_eq!(csv.headers()["cache-control"], "no-store");
    assert!(csv.headers()["content-disposition"]
        .to_str()
        .unwrap()
        .starts_with("attachment; filename="));
    let hdr_sha = csv.headers()["x-content-sha256"]
        .to_str()
        .unwrap()
        .to_string();
    let csv = csv.bytes().await.unwrap();
    assert_eq!(hdr_sha, sha_hex(&csv));
    assert_eq!(files[1]["sha256"], hdr_sha.as_str());
    assert!(csv.starts_with(&[0xEF, 0xBB, 0xBF]));
    let text = String::from_utf8(csv.to_vec()).unwrap();
    assert!(text.ends_with("\r\n") && !text.replace("\r\n", "").contains('\n'));
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert_eq!(lines[0], "statement_no,period_start_utc,period_end_utc,provider,account_scope,project,key_id,key_name,key_last4,app_id,app,model,requests,metered_requests,unmetered_requests,uncertain_requests,input_tokens,output_tokens,cost_usd_calculated,cost_usd_computed_from_input,price_table,source");
    assert_eq!(lines.len(), 3, "header + one row + trailing empty");
    assert!(
        text.contains("'=HYPERLINK(\"\"x\"\")"),
        "formula guard + RFC4180 quoting: {text}"
    );
    assert!(text.contains(&format!(
        "{}.{:06}",
        micro_a / 1_000_000,
        micro_a % 1_000_000
    )));
    assert!(
        !text.contains("Hidden Unselected") && !text.contains(&app_b),
        "an unselected app never appears"
    );
    let pdf = t
        .user_get_raw(&format!("/v1/me/statements/{sid}/files/pdf"))
        .await;
    assert_eq!(pdf.headers()["content-type"], "application/pdf");
    let pdf_sha = pdf.headers()["x-content-sha256"]
        .to_str()
        .unwrap()
        .to_string();
    let pdf = pdf.bytes().await.unwrap();
    assert!(
        pdf.starts_with(b"%PDF")
            && sha_hex(&pdf) == pdf_sha
            && files[0]["sha256"] == pdf_sha.as_str()
    );
    assert_eq!(
        t.user_get_raw(&format!("/v1/me/statements/{sid}/files/xls"))
            .await
            .status(),
        404
    );
    // stored sealed: neither the pdf bytes nor the csv text are in the database in clear
    let blob: Vec<u8> = sqlx::query_scalar(
        "SELECT content FROM statement_files WHERE statement_id=? AND format='csv'",
    )
    .bind(&sid)
    .fetch_one(&t.state.db)
    .await
    .unwrap();
    assert!(!blob.windows(6).any(|w| w == b"HYPERL") && blob != csv.to_vec());
    let snap: Vec<u8> = sqlx::query_scalar("SELECT snapshot FROM statements WHERE id=?")
        .bind(&sid)
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert!(!snap.windows(7).any(|w| w == b"Visible"));

    // frozen: renaming and removing the key later changes nothing already generated
    me_send(
        &t,
        reqwest::Method::PATCH,
        &t.sess,
        &format!("/v1/me/keys/{kid}"),
        json!({"name": "Renamed"}),
    )
    .await;
    me_send(
        &t,
        reqwest::Method::PUT,
        &t.sess,
        "/v1/me/keys/x",
        json!({}),
    )
    .await;
    let again = t
        .user_get_raw(&format!("/v1/me/statements/{sid}/files/csv"))
        .await
        .bytes()
        .await
        .unwrap();
    assert_eq!(again, csv);
    assert_eq!(t.user_get(&format!("/v1/me/statements/{sid}")).await, s1);

    // PDF-only: no csv entry or file, but numbering continues; zh-Hant and ja render
    let r = t
        .user_post(
            "/v1/me/statements",
            stm_body(
                &t,
                &[&app_a, &app_b],
                json!({"formats": ["pdf"], "language": "zh-Hant", "granularity": "request"}),
            )
            .await,
        )
        .await;
    assert_eq!(r.status(), 201);
    let s2 = json_of(r).await;
    assert_eq!(s2["number"], format!("KS-{ym}-0002"));
    assert_eq!(s2["files"].as_array().unwrap().len(), 1);
    assert_eq!(s2["totals"]["requests"], 3);
    assert_eq!(
        t.user_get_raw(&format!(
            "/v1/me/statements/{}/files/csv",
            s2["id"].as_str().unwrap()
        ))
        .await
        .status(),
        404
    );
    let r = t
        .user_post(
            "/v1/me/statements",
            stm_body(
                &t,
                &[&app_a],
                json!({"language": "ja", "granularity": "day", "formats": ["csv", "pdf"]}),
            )
            .await,
        )
        .await;
    assert_eq!(r.status(), 201);
    let s3 = json_of(r).await;
    assert_eq!(s3["number"], format!("KS-{ym}-0003"));
    assert_eq!(s3["formats"], json!(["csv", "pdf"]));
    // the number of a deleted statement is never handed out again
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &t.sess,
            &format!("/v1/me/statements/{}", s3["id"].as_str().unwrap()),
            json!({})
        )
        .await
        .status(),
        204
    );
    assert_eq!(
        t.user_get_raw(&format!("/v1/me/statements/{}", s3["id"].as_str().unwrap()))
            .await
            .status(),
        404
    );
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &t.sess,
            &format!("/v1/me/statements/{}", s3["id"].as_str().unwrap()),
            json!({})
        )
        .await
        .status(),
        404
    );
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM statement_files WHERE statement_id=?")
        .bind(s3["id"].as_str().unwrap())
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
    let s4 = json_of(
        t.user_post(
            "/v1/me/statements",
            stm_body(&t, &[&app_a], json!({"formats": ["pdf"]})).await,
        )
        .await,
    )
    .await;
    assert_eq!(s4["number"], format!("KS-{ym}-0004"));
    // a finished period is not provisional
    let d = (today - chrono::Duration::days(1)).to_string();
    // an app whose calls are all outside the period is not eligible in it, even though it has history
    let r = t
        .user_post(
            "/v1/me/statements",
            stm_body(
                &t,
                &[&app_a],
                json!({"period": {"from": from, "to": d}, "formats": ["pdf"]}),
            )
            .await,
        )
        .await;
    assert_eq!(r.status(), 404, "app has no eligible call in this period");
    sqlx::query("UPDATE requests SET created_at=?")
        .bind(format!(
            "{}T12:00:00.000Z",
            today - chrono::Duration::days(2)
        ))
        .execute(&t.state.db)
        .await
        .unwrap();
    let past = json_of(
        t.user_post(
            "/v1/me/statements",
            stm_body(
                &t,
                &[&app_a],
                json!({"period": {"from": from, "to": d}, "formats": ["pdf"]}),
            )
            .await,
        )
        .await,
    )
    .await;
    assert_eq!(
        (
            past["provisional"].as_bool(),
            past["totals"]["requests"].as_i64(),
            past["available_app_count"].as_i64()
        ),
        (Some(false), Some(2), Some(2))
    );

    // listing: newest first, cursor pages, bad input
    let p1 = t.user_get("/v1/me/statements?limit=2").await;
    assert_eq!(p1["items"].as_array().unwrap().len(), 2);
    assert_eq!(p1["items"][0]["number"], past["number"]);
    let cur = p1["next_cursor"].as_str().unwrap();
    let p2 = t
        .user_get(&format!("/v1/me/statements?limit=2&cursor={cur}"))
        .await;
    assert_eq!(p2["items"].as_array().unwrap().len(), 2);
    assert_ne!(p2["items"][0]["id"], p1["items"][1]["id"]);
    assert!(p2["next_cursor"].is_null());
    for q in ["limit=0", "limit=51", "cursor=@@@"] {
        assert_eq!(
            t.user_get_raw(&format!("/v1/me/statements?{q}"))
                .await
                .status(),
            400,
            "{q}"
        );
    }
    // another account sees none of it
    assert_eq!(
        me_get(&t, &other, &format!("/v1/me/statements/{sid}"))
            .await
            .status(),
        404
    );
    assert_eq!(
        me_get(&t, &other, &format!("/v1/me/statements/{sid}/files/pdf"))
            .await
            .status(),
        404
    );
    assert_eq!(
        json_of(me_get(&t, &other, "/v1/me/statements").await).await["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &other,
            &format!("/v1/me/statements/{sid}"),
            json!({})
        )
        .await
        .status(),
        404
    );

    // refused input: nothing about other apps leaks, nothing is stored
    let before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM statements")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    for (why, b, st) in [
        (
            "foreign app",
            stm_body(&t, &["app_notmine00000000000"], json!({})).await,
            404,
        ),
        (
            "foreign app of someone with data",
            stm_body(&t, &[&app_a], json!({})).await,
            404,
        ),
        ("empty apps", stm_body(&t, &[], json!({})).await, 400),
        (
            "duplicate apps",
            stm_body(&t, &[&app_a, &app_a], json!({})).await,
            400,
        ),
        (
            "no pdf",
            stm_body(&t, &[&app_a], json!({"formats": ["csv"]})).await,
            400,
        ),
        (
            "dup format",
            stm_body(&t, &[&app_a], json!({"formats": ["pdf", "pdf"]})).await,
            400,
        ),
        (
            "bad language",
            stm_body(&t, &[&app_a], json!({"language": "fr"})).await,
            400,
        ),
        (
            "bad granularity",
            stm_body(&t, &[&app_a], json!({"granularity": "hour"})).await,
            400,
        ),
        (
            "unknown field",
            stm_body(&t, &[&app_a], json!({"currency": "JPY"})).await,
            400,
        ),
        (
            "scope app not in apps",
            stm_body(
                &t,
                &[&app_a],
                json!({"scope": {"type": "app", "id": app_b}}),
            )
            .await,
            400,
        ),
        (
            "foreign key scope",
            stm_body(
                &t,
                &[&app_a],
                json!({"scope": {"type": "key", "id": "key_nope0000000000000000"}}),
            )
            .await,
            404,
        ),
        (
            "scope needs id",
            stm_body(
                &t,
                &[&app_a],
                json!({"scope": {"type": "vendor", "id": null}}),
            )
            .await,
            400,
        ),
        (
            "long label",
            stm_body(&t, &[&app_a], json!({"user_label": "x".repeat(81)})).await,
            400,
        ),
        (
            "bad range",
            stm_body(
                &t,
                &[&app_a],
                json!({"period": {"from": to.clone(), "to": from.clone()}}),
            )
            .await,
            400,
        ),
    ] {
        if why == "foreign app of someone with data" {
            // an app that exists but that this user never used
            let o2 = trust_app_for(&t, &other, "Other's App").await;
            let r = t
                .user_post("/v1/me/statements", stm_body(&t, &[&o2], json!({})).await)
                .await;
            assert_eq!(r.status(), st, "{why}");
            continue;
        }
        let r = t.user_post("/v1/me/statements", b).await;
        assert_eq!(r.status(), st, "{why}");
    }
    let after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM statements")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(before, after);

    // a removed key still labels history: the new statement says so
    me_send(
        &t,
        reqwest::Method::DELETE,
        &t.sess,
        &format!("/v1/me/keys/{kid}"),
        json!({}),
    )
    .await;
    let s5 = json_of(
        t.user_post(
            "/v1/me/statements",
            stm_body(&t, &[&app_a], json!({"scope": {"type": "key", "id": kid}})).await,
        )
        .await,
    )
    .await;
    assert_eq!(s5["scope"]["label"], "Renamed (removed)");
    let c5 = String::from_utf8(
        t.user_get_raw(&format!(
            "/v1/me/statements/{}/files/csv",
            s5["id"].as_str().unwrap()
        ))
        .await
        .bytes()
        .await
        .unwrap()
        .to_vec(),
    )
    .unwrap();
    assert!(c5.contains("Renamed (removed)"));

    // 90-day expiry: expired reads as gone at once, and a restart's sweep removes the rows
    sqlx::query("UPDATE statements SET expires_at='2000-01-01T00:00:00.000Z' WHERE id=?")
        .bind(&sid)
        .execute(&t.state.db)
        .await
        .unwrap();
    assert_eq!(
        t.user_get_raw(&format!("/v1/me/statements/{sid}"))
            .await
            .status(),
        404
    );
    assert_eq!(
        t.user_get_raw(&format!("/v1/me/statements/{sid}/files/pdf"))
            .await
            .status(),
        404
    );
    assert!(!t.user_get("/v1/me/statements?limit=50").await["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["id"] == sid.as_str()));
    let url = t.state.cfg.database_url.clone();
    let s2s = build_state(Config {
        database_url: url,
        ..test_cfg()
    })
    .await
    .unwrap();
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM statements WHERE id=?")
        .bind(&sid)
        .fetch_one(&s2s.db)
        .await
        .unwrap();
    let frows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM statement_files WHERE statement_id=?")
            .bind(&sid)
            .fetch_one(&s2s.db)
            .await
            .unwrap();
    assert_eq!((rows, frows), (0, 0));
    // expiry is 90 days after issue
    let (c, e) = (
        chrono::DateTime::parse_from_rfc3339(s1["created_at"].as_str().unwrap()).unwrap(),
        chrono::DateTime::parse_from_rfc3339(s1["expires_at"].as_str().unwrap()).unwrap(),
    );
    assert_eq!((e - c).num_days(), 90);

    // account deletion takes keys, labels, statements and counters with it
    let r = t
        .user_post(
            "/v1/me/delete",
            json!({"confirm": "DELETE", "email": "a@b.co"}),
        )
        .await;
    assert_eq!(r.status(), 200);
    for tab in ["statements", "statement_files", "statement_counters"] {
        let n: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {tab}"))
            .fetch_one(&s2s.db)
            .await
            .unwrap();
        assert_eq!(n, 0, "{tab}");
    }
    // only the other account's own key is left: the deleted account's keys and removed-key labels are gone
    let left: Vec<String> = sqlx::query_scalar("SELECT name FROM keys")
        .fetch_all(&s2s.db)
        .await
        .unwrap();
    assert_eq!(left, ["k"]);
}

async fn trust_app_for(t: &T, sess: &str, name: &str) -> String {
    let k = json_of(
        me_send(
            t,
            reqwest::Method::POST,
            sess,
            "/v1/me/keys",
            json!({"vendor": "openai", "name": "k", "api_key": "sk-test-OTHERKEY01"}),
        )
        .await,
    )
    .await;
    let _ = k;
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": name}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = json_of(
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(app["app_secret"].as_str().unwrap())
            .json(&json!({"vendor": "openai"}))
            .send()
            .await
            .unwrap(),
    )
    .await["connect_code"]
        .as_str()
        .unwrap()
        .to_string();
    let r = me_send(
        t,
        reqwest::Method::POST,
        sess,
        &format!("/v1/me/connect/{code}/approve"),
        json!({}),
    )
    .await;
    assert_eq!(r.status(), 200);
    // a call by the other user, so the app has history, but not this user's
    let p = json_of(
        t.c.get(format!("{}/v1/connect/{code}", t.base))
            .bearer_auth(app["app_secret"].as_str().unwrap())
            .send()
            .await
            .unwrap(),
    )
    .await;
    let tok = p["grant_token"].as_str().unwrap();
    t.chat(tok, 0, msg()).await;
    app["app_id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_new_key_never_binds_old_unbound_grants_and_usage_filters_are_validated() {
    let t = T::new().await;
    // an old grant that never had a key (as left by the migration for a user without one)
    let (tok, _app, gid) = trust_app(&t, "Legacy", "openai", None).await;
    sqlx::query("UPDATE grants SET key_id=NULL WHERE id=?")
        .bind(&gid)
        .execute(&t.state.db)
        .await
        .unwrap();
    let new = new_key(&t, "openai", "Fresh", "sk-test-FRESH0001").await;
    let g = &t.user_get("/v1/me/grants").await[0];
    assert!(
        g["key_id"].is_null() && g["key"].is_null(),
        "creating a key must not rebind it"
    );
    assert_eq!(new["grant_count"], 0);
    let r = ask_once(&t, &tok, "x").await;
    assert_eq!(
        (
            r["status"].as_str(),
            r["response"]["error"]["type"].as_str()
        ),
        (Some("failed"), Some("no_key"))
    );
    // only an explicit rebind fixes it
    let r = me_send(
        &t,
        reqwest::Method::PUT,
        &t.sess,
        &format!("/v1/me/grants/{gid}/key"),
        json!({"key_id": new["id"]}),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(ask_once(&t, &tok, "y").await["status"], "completed");

    // usage filters: project is 60 characters (not bytes), an unknown vendor is a 400
    let today = chrono::Utc::now().date_naive();
    let (f, to) = (
        today - chrono::Duration::days(1),
        today + chrono::Duration::days(1),
    );
    let project: String = "專案".repeat(17); // 34 characters, 102 bytes
    let r = me_send(
        &t,
        reqwest::Method::PATCH,
        &t.sess,
        &format!("/v1/me/keys/{}", new["id"].as_str().unwrap()),
        json!({"project": project}),
    )
    .await;
    assert_eq!(r.status(), 200);
    let enc: String = project.bytes().map(|b| format!("%{b:02X}")).collect();
    let u = json_of(
        me_get(
            &t,
            &t.sess,
            &format!("/v1/me/usage?from={f}&to={to}&project={enc}"),
        )
        .await,
    )
    .await;
    assert_eq!(u["totals"]["requests"], 1);
    let too_long: String = "專"
        .repeat(61)
        .bytes()
        .map(|b| format!("%{b:02X}"))
        .collect();
    assert_eq!(
        me_get(
            &t,
            &t.sess,
            &format!("/v1/me/usage?from={f}&to={to}&project={too_long}")
        )
        .await
        .status(),
        400
    );
    assert_eq!(
        me_get(
            &t,
            &t.sess,
            &format!("/v1/me/usage?from={f}&to={to}&vendor=nope")
        )
        .await
        .status(),
        400
    );
    assert_eq!(
        me_get(
            &t,
            &t.sess,
            &format!("/v1/me/usage?from={f}&to={to}&vendor=anthropic")
        )
        .await
        .status(),
        200
    );
}

#[tokio::test]
async fn statements_refuse_when_storage_is_low() {
    let (base, c, state) = serve(Config {
        min_free_mb: 1 << 40,
        ..test_cfg()
    })
    .await;
    let sess = dev_session(&c, &base, "a@b.co").await;
    let t = T {
        base,
        c,
        sess,
        state,
    };
    let today = chrono::Utc::now().date_naive();
    let body = json!({"period": {"from": (today - chrono::Duration::days(1)).to_string(), "to": today.to_string()},
        "scope": {"type": "all", "id": null}, "app_ids": ["app_x"], "formats": ["pdf"], "language": "en", "granularity": "day"});
    let r = t.user_post("/v1/me/statements", body).await;
    assert_eq!(r.status(), 503);
    assert_eq!(json_of(r).await["error"]["type"], "storage_low");
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM statements")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

// ---------- KEYALA-42: usage connections ----------

async fn uc_post(t: &T, sess: &str, p: &str, b: Value) -> Response {
    me_send(t, reqwest::Method::POST, sess, p, b).await
}
async fn uc_create(t: &T, key_id: &str) -> Value {
    let r = uc_post(
        t,
        &t.sess,
        "/v1/me/usage-connections",
        json!({"key_id": key_id}),
    )
    .await;
    assert!(r.status() == 201 || r.status() == 200);
    json_of(r).await
}
async fn uc_sync(t: &T, id: &str) -> Response {
    let r = uc_post(
        t,
        &t.sess,
        &format!("/v1/me/usage-connections/{id}/sync"),
        json!(null),
    )
    .await;
    sqlx_exec(t, "UPDATE usage_connections SET last_sync_at=NULL").await; // skip the 60 s gap
    r
}
async fn uc_err(r: Response, status: u16, ty: &str) {
    assert_eq!(r.status(), status);
    let v = json_of(r).await;
    assert_eq!(v["error"]["type"], ty, "{v}");
    // generic text only: nothing from the provider or the key
    assert!(!v.to_string().contains("sk-"), "{v}");
}
async fn snapshots(t: &T) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM usage_snapshots")
        .fetch_one(&t.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn usage_connections_connect_sync_list_disconnect() {
    let t = T::new().await;
    let or = new_key(&t, "openrouter", "Router", "sk-or-GOODKEY1111").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let e1 = new_key(&t, "elevenlabs", "Voice A", "sk_eleven_AAAA1111").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let e2 = new_key(&t, "elevenlabs", "Voice B", "sk_eleven_BBBB2222").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let openai = key_id_of(&t.c, &t.base, &t.sess, "openai").await;

    // auth, unsupported vendor, foreign key, unknown field
    let r =
        t.c.get(format!("{}/v1/me/usage-connections", t.base))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 401);
    uc_err(
        uc_post(
            &t,
            &t.sess,
            "/v1/me/usage-connections",
            json!({"key_id": openai}),
        )
        .await,
        422,
        "unsupported_vendor",
    )
    .await;
    let b = user_b(&t).await;
    uc_err(
        uc_post(&t, &b, "/v1/me/usage-connections", json!({"key_id": or})).await,
        404,
        "not_found",
    )
    .await;
    assert_eq!(
        uc_post(
            &t,
            &t.sess,
            "/v1/me/usage-connections",
            json!({"key_id": or, "x": 1})
        )
        .await
        .status(),
        400
    );

    // create calls no provider, is idempotent, no-store
    let r = uc_post(
        &t,
        &t.sess,
        "/v1/me/usage-connections",
        json!({"key_id": or}),
    )
    .await;
    assert_eq!(
        (
            r.status().as_u16(),
            r.headers()["cache-control"].to_str().unwrap()
        ),
        (201, "no-store")
    );
    let c = json_of(r).await;
    let id = c["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("uc_"));
    assert_eq!(
        (
            c["vendor"].as_str(),
            c["scope"].as_str(),
            c["key_name"].as_str(),
            c["key_last4"].as_str()
        ),
        (
            Some("openrouter"),
            Some("key"),
            Some("Router"),
            Some("1111")
        )
    );
    assert!(c["latest"].is_null());
    assert_eq!(snapshots(&t).await, 0);
    let again = uc_post(
        &t,
        &t.sess,
        "/v1/me/usage-connections",
        json!({"key_id": or}),
    )
    .await;
    assert_eq!(again.status(), 200);
    assert_eq!(json_of(again).await["id"], id);
    // another user's session cannot sync or delete it
    uc_err(
        uc_post(
            &t,
            &b,
            &format!("/v1/me/usage-connections/{id}/sync"),
            json!(null),
        )
        .await,
        404,
        "not_found",
    )
    .await;
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &b,
            &format!("/v1/me/usage-connections/{id}"),
            json!(null)
        )
        .await
        .status(),
        404
    );

    // sync: second one inside 60 s is refused, list shows the stored snapshot without a provider call
    let r = uc_post(
        &t,
        &t.sess,
        &format!("/v1/me/usage-connections/{id}/sync"),
        json!(null),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["cache-control"], "no-store");
    let l = json_of(r).await["latest"].clone();
    assert_eq!(
        (
            l["unit"].as_str(),
            l["used"].as_f64(),
            l["limit"].as_f64(),
            l["remaining"].as_f64()
        ),
        (Some("usd"), Some(1.5), Some(10.0), Some(8.5))
    );
    assert_eq!(
        (
            l["source"].as_str(),
            l["period_start"].is_null(),
            l["period_end"].is_null(),
            l["reset_at"].is_null()
        ),
        (Some("openrouter:key"), true, true, true)
    );
    chrono::DateTime::parse_from_rfc3339(l["synced_at"].as_str().unwrap()).unwrap();
    uc_err(
        uc_post(
            &t,
            &t.sess,
            &format!("/v1/me/usage-connections/{id}/sync"),
            json!(null),
        )
        .await,
        429,
        "rate_limited",
    )
    .await;
    let list = json_of(t.user_get_raw("/v1/me/usage-connections").await).await;
    assert_eq!(list[0]["latest"], l);

    // ElevenLabs: account scope, never summed across keys
    let (c1, c2) = (uc_create(&t, &e1).await, uc_create(&t, &e2).await);
    let (s1, s2) = (
        json_of(uc_sync(&t, c1["id"].as_str().unwrap()).await).await["latest"].clone(),
        json_of(uc_sync(&t, c2["id"].as_str().unwrap()).await).await["latest"].clone(),
    );
    for s in [&s1, &s2] {
        assert_eq!(
            (
                s["unit"].as_str(),
                s["used"].as_f64(),
                s["limit"].as_f64(),
                s["remaining"].as_f64()
            ),
            (
                Some("characters"),
                Some(1200.0),
                Some(10000.0),
                Some(8800.0)
            )
        );
        assert_eq!(
            (s["source"].as_str(), s["period_end"].clone()),
            (Some("elevenlabs:subscription"), s["reset_at"].clone())
        );
        assert!(s["reset_at"].is_string() && s["period_start"].is_null());
    }
    assert_eq!(
        json_of(t.user_get_raw("/v1/me/usage-connections").await)
            .await
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // nothing readable at rest: sealed content, no raw provider JSON or labels
    let blobs: Vec<Vec<u8>> = sqlx::query_scalar("SELECT content FROM usage_snapshots")
        .fetch_all(&t.state.db)
        .await
        .unwrap();
    assert_eq!(blobs.len(), 3);
    for b in blobs {
        let txt = String::from_utf8_lossy(&b).to_string();
        for w in [
            "openrouter",
            "elevenlabs",
            "usage",
            "character",
            "synced_at",
        ] {
            assert!(!txt.contains(w), "{w}");
        }
    }

    // disconnect removes the snapshot, keeps the key
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &t.sess,
            &format!("/v1/me/usage-connections/{id}"),
            json!(null)
        )
        .await
        .status(),
        204
    );
    assert_eq!(snapshots(&t).await, 2);
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &t.sess,
            &format!("/v1/me/usage-connections/{id}"),
            json!(null)
        )
        .await
        .status(),
        404
    );
    assert!(json_of(t.user_get_raw("/v1/me/keys").await)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k["id"] == or.as_str()));

    // removing a key removes its connection and snapshot; replacing the secret clears the snapshot
    let cid = c1["id"].as_str().unwrap();
    let r = me_send(
        &t,
        reqwest::Method::PUT,
        &t.sess,
        &format!("/v1/me/keys/{e1}/secret"),
        json!({"api_key": "sk_eleven_CCCC3333"}),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert_eq!(snapshots(&t).await, 1);
    let l = json_of(t.user_get_raw("/v1/me/usage-connections").await).await;
    assert!(l
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == cid)
        .unwrap()["latest"]
        .is_null());
    assert_eq!(
        me_send(
            &t,
            reqwest::Method::DELETE,
            &t.sess,
            &format!("/v1/me/keys/{e2}"),
            json!(null)
        )
        .await
        .status(),
        204
    );
    assert_eq!(snapshots(&t).await, 0);
    assert_eq!(
        json_of(t.user_get_raw("/v1/me/usage-connections").await)
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // account deletion takes connections and snapshots
    uc_sync(&t, cid).await;
    assert_eq!(snapshots(&t).await, 1);
    let r = t
        .user_post(
            "/v1/me/delete",
            json!({"confirm": "DELETE", "email": "a@b.co"}),
        )
        .await;
    assert_eq!(r.status(), 200);
    assert_eq!(snapshots(&t).await, 0);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM usage_connections")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn usage_connection_failures_keep_the_last_snapshot_and_unknown_is_never_zero() {
    let t = T::new().await;
    let k = new_key(&t, "openrouter", "R", "sk-or-GOODKEY1111").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let id = uc_create(&t, &k).await["id"].as_str().unwrap().to_string();
    assert_eq!(uc_sync(&t, &id).await.status(), 200);
    // same key version, other provider behaviour: swap the stored secret directly
    let swap = |secret: &'static str| {
        let (db, u) = (t.state.db.clone(), t.state.cfg.master_key);
        let (k, t2) = (k.clone(), json_of_sync_user(&t));
        async move {
            let (ct, n) = keyala_server::encrypt(
                &u,
                &keyala_server::key_aad(&t2.await, "openrouter", &k),
                secret,
            );
            sqlx::query("UPDATE keys SET ciphertext=?, nonce=? WHERE id=?")
                .bind(ct)
                .bind(n)
                .bind(&k)
                .execute(&db)
                .await
                .unwrap();
        }
    };
    for (secret, status, ty) in [
        ("sk-or-KEYALA_MOCK_DOWN", 502, "provider_unavailable"),
        ("sk-or-KEYALA_MOCK_MALFORMED", 502, "provider_unavailable"),
        (
            "sk-or-KEYALA_MOCK_INVALID",
            422,
            "provider_permission_required",
        ),
        ("sk-or-KEYALA_MOCK_MGMT", 422, "management_key_refused"),
    ] {
        swap(secret).await;
        uc_err(uc_sync(&t, &id).await, status, ty).await;
        let l = json_of(t.user_get_raw("/v1/me/usage-connections").await).await;
        assert_eq!(l[0]["latest"]["used"], 1.5, "{ty}: previous snapshot kept");
    }
    // a failed sync still counts against the 60 s gap
    sqlx_exec(&t, "UPDATE usage_connections SET last_sync_at=NULL").await;
    swap("sk-or-KEYALA_MOCK_DOWN").await;
    let id2 = id.clone();
    let _ = uc_post(
        &t,
        &t.sess,
        &format!("/v1/me/usage-connections/{id2}/sync"),
        json!(null),
    )
    .await;
    uc_err(
        uc_post(
            &t,
            &t.sess,
            &format!("/v1/me/usage-connections/{id}/sync"),
            json!(null),
        )
        .await,
        429,
        "rate_limited",
    )
    .await;
    // unknown stays null, zero stays zero, hostile numbers become unknown
    for (secret, want) in [
        ("sk-or-KEYALA_MOCK_NULLS", json!([null, null, null])),
        ("sk-or-KEYALA_MOCK_ZERO", json!([0.0, 5.0, 5.0])),
        ("sk-or-KEYALA_MOCK_BAD", json!([null, null, null])),
    ] {
        swap(secret).await;
        let l = json_of(uc_sync(&t, &id).await).await["latest"].clone();
        assert_eq!(
            json!([l["used"], l["limit"], l["remaining"]]),
            want,
            "{secret}"
        );
    }
}

async fn json_of_sync_user(t: &T) -> String {
    sqlx::query_scalar("SELECT user_id FROM sessions WHERE token_hash=?")
        .bind(keyala_server::hash_token(&t.sess))
        .fetch_one(&t.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn disconnect_or_rotation_during_a_sync_cannot_resurrect_a_snapshot() {
    let t = T::new().await;
    let k = new_key(&t, "openrouter", "R", "sk-or-KEYALA_MOCK_SLOW1").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    for rotate in [false, true] {
        let id = uc_create(&t, &k).await["id"].as_str().unwrap().to_string();
        sqlx_exec(&t, "UPDATE usage_connections SET last_sync_at=NULL").await;
        let (c, base, sess, id2) = (t.c.clone(), t.base.clone(), t.sess.clone(), id.clone());
        let h = tokio::spawn(async move {
            c.post(format!("{base}/v1/me/usage-connections/{id2}/sync"))
                .bearer_auth(sess)
                .send()
                .await
                .unwrap()
                .status()
                .as_u16()
        });
        tokio::time::sleep(Duration::from_millis(250)).await;
        if rotate {
            let r = me_send(
                &t,
                reqwest::Method::PUT,
                &t.sess,
                &format!("/v1/me/keys/{k}/secret"),
                json!({"api_key": "sk-or-KEYALA_MOCK_SLOW2"}),
            )
            .await;
            assert_eq!(r.status(), 200);
        } else {
            assert_eq!(
                me_send(
                    &t,
                    reqwest::Method::DELETE,
                    &t.sess,
                    &format!("/v1/me/usage-connections/{id}"),
                    json!(null)
                )
                .await
                .status(),
                204
            );
        }
        assert_eq!(h.await.unwrap(), 404, "rotate={rotate}");
        assert_eq!(snapshots(&t).await, 0, "rotate={rotate}");
    }
}

#[tokio::test]
async fn usage_connection_cap_retention_and_elevenlabs_key_rules() {
    let t = T::new().await;
    for i in 0..20 {
        let k = new_key(
            &t,
            "openrouter",
            &format!("R{i}"),
            &format!("sk-or-KEY{i:04}xxxx"),
        )
        .await;
        uc_create(&t, k["id"].as_str().unwrap()).await;
    }
    let e = new_key(&t, "elevenlabs", "V", "sk_eleven_AAAA1111").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    uc_err(
        uc_post(
            &t,
            &t.sess,
            "/v1/me/usage-connections",
            json!({"key_id": e}),
        )
        .await,
        409,
        "too_many_connections",
    )
    .await;
    // an existing key stays idempotent at the cap
    let first = json_of(t.user_get_raw("/v1/me/usage-connections").await).await[0]["key_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        uc_post(
            &t,
            &t.sess,
            "/v1/me/usage-connections",
            json!({"key_id": first})
        )
        .await
        .status(),
        200
    );

    // retention: older than 396 days is not shown and the sweeper deletes it
    let id = json_of(t.user_get_raw("/v1/me/usage-connections").await).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(uc_sync(&t, &id).await.status(), 200);
    let old = (chrono::Utc::now() - chrono::Duration::days(397))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    sqlx::query("UPDATE usage_snapshots SET synced_at=?")
        .bind(&old)
        .execute(&t.state.db)
        .await
        .unwrap();
    assert!(json_of(t.user_get_raw("/v1/me/usage-connections").await).await[0]["latest"].is_null());
    assert_eq!(
        keyala_server::sweep_usage_snapshots(&t.state)
            .await
            .unwrap(),
        1
    );
    assert_eq!(snapshots(&t).await, 0);

    // ElevenLabs: storable key shape; since V2 it is a proxy vendor, so enroll and the usage filter accept it
    let r = t
        .user_post(
            "/v1/me/keys",
            json!({"vendor": "elevenlabs", "name": "x", "api_key": "sk-ant-api03-notmine"}),
        )
        .await;
    assert_eq!(r.status(), 400);
    let r = t.user_post("/v1/me/keys", json!({"vendor": "elevenlabs", "name": "x", "api_key": "sk_eleven_KEYALA_MOCK_INVALID"})).await;
    assert_eq!(r.status(), 400);
    assert!(t
        .c
        .post(format!("{}/v1/enroll", t.base))
        .json(&json!({"vendor": "elevenlabs"}))
        .send()
        .await
        .unwrap()
        .status()
        .is_success());
    assert_eq!(
        t.user_get_raw("/v1/me/usage?from=2026-12-01&to=2026-12-02&vendor=elevenlabs")
            .await
            .status(),
        200
    );
    assert_eq!(
        t.user_get_raw("/v1/me/usage?from=2026-12-01&to=2026-12-02&vendor=openai")
            .await
            .status(),
        200
    );
}

#[tokio::test]
async fn usage_connection_responses_are_all_no_store_and_429_has_retry_after() {
    let t = T::new().await;
    let k = new_key(&t, "openrouter", "R", "sk-or-GOODKEY1111").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let id = uc_create(&t, &k).await["id"].as_str().unwrap().to_string();
    let ns = |r: &Response| r.headers()["cache-control"].to_str().unwrap().to_string();
    let sync = format!("/v1/me/usage-connections/{id}/sync");
    let r = uc_post(&t, &t.sess, &sync, json!(null)).await;
    assert_eq!((r.status().as_u16(), ns(&r).as_str()), (200, "no-store"));
    let r = uc_post(&t, &t.sess, &sync, json!(null)).await;
    assert_eq!((r.status().as_u16(), ns(&r).as_str()), (429, "no-store"));
    let wait: i64 = r.headers()["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&wait));
    assert_eq!(json_of(r).await["error"]["type"], "rate_limited");
    // errors: no session, bad body, unknown id, wrong method, delete 204
    let r =
        t.c.get(format!("{}/v1/me/usage-connections", t.base))
            .send()
            .await
            .unwrap();
    assert_eq!((r.status().as_u16(), ns(&r).as_str()), (401, "no-store"));
    let r = uc_post(&t, &t.sess, "/v1/me/usage-connections", json!({"nope": 1})).await;
    assert_eq!((r.status().as_u16(), ns(&r).as_str()), (400, "no-store"));
    let r = uc_post(
        &t,
        &t.sess,
        "/v1/me/usage-connections/uc_nope/sync",
        json!(null),
    )
    .await;
    assert_eq!((r.status().as_u16(), ns(&r).as_str()), (404, "no-store"));
    let r = t
        .user_get_raw(&format!("/v1/me/usage-connections/{id}"))
        .await;
    assert_eq!((r.status().as_u16(), ns(&r).as_str()), (405, "no-store"));
    let r = me_send(
        &t,
        reqwest::Method::DELETE,
        &t.sess,
        &format!("/v1/me/usage-connections/{id}"),
        json!(null),
    )
    .await;
    assert_eq!((r.status().as_u16(), ns(&r).as_str()), (204, "no-store"));
    let r = me_send(
        &t,
        reqwest::Method::DELETE,
        &t.sess,
        &format!("/v1/me/usage-connections/{id}"),
        json!(null),
    )
    .await;
    assert_eq!((r.status().as_u16(), ns(&r).as_str()), (404, "no-store"));
}

#[tokio::test]
async fn usage_connection_create_racing_key_removal_never_leaves_a_dangling_connection() {
    let t = T::new().await;
    for i in 0..15 {
        let k = new_key(&t, "openrouter", "R", &format!("sk-or-RACE{i:04}xxxx")).await["id"]
            .as_str()
            .unwrap()
            .to_string();
        let kp = format!("/v1/me/keys/{k}");
        let (a, b) = tokio::join!(
            uc_post(
                &t,
                &t.sess,
                "/v1/me/usage-connections",
                json!({"key_id": k})
            ),
            me_send(&t, reqwest::Method::DELETE, &t.sess, &kp, json!(null)),
        );
        assert!([201, 404].contains(&a.status().as_u16()), "{}", a.status());
        assert_eq!(b.status().as_u16(), 204);
        let dangling: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM usage_connections c WHERE NOT EXISTS (SELECT 1 FROM keys k WHERE k.id=c.key_id AND k.status='active')")
            .fetch_one(&t.state.db).await.unwrap();
        assert_eq!(dangling, 0, "round {i}");
    }
}

#[tokio::test]
async fn management_keys_are_refused_on_create_rotate_and_check_and_pause_stops_sync() {
    let t = T::new().await;
    let r = t
        .user_post(
            "/v1/me/keys",
            json!({"vendor": "openrouter", "name": "m", "api_key": "sk-or-KEYALA_MOCK_MGMT1"}),
        )
        .await;
    assert_eq!(r.status(), 400);
    assert_eq!(json_of(r).await["error"]["type"], "invalid_key");
    let k = new_key(&t, "openrouter", "R", "sk-or-GOODKEY1111").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = me_send(
        &t,
        reqwest::Method::PUT,
        &t.sess,
        &format!("/v1/me/keys/{k}/secret"),
        json!({"api_key": "sk-or-KEYALA_MOCK_MGMT1"}),
    )
    .await;
    assert_eq!(r.status(), 400);
    let v = json_of(t.user_get_raw("/v1/me/keys").await).await;
    assert_eq!(
        v.as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == k.as_str())
            .unwrap()["last4"],
        "1111"
    );
    // an existing key that turns out to be a management key is marked invalid by the re-check
    let u = json_of_sync_user(&t).await;
    let (ct, n) = keyala_server::encrypt(
        &t.state.cfg.master_key,
        &keyala_server::key_aad(&u, "openrouter", &k),
        "sk-or-KEYALA_MOCK_MGMT2",
    );
    sqlx::query("UPDATE keys SET ciphertext=?, nonce=? WHERE id=?")
        .bind(ct)
        .bind(n)
        .bind(&k)
        .execute(&t.state.db)
        .await
        .unwrap();
    let r = uc_post(&t, &t.sess, &format!("/v1/me/keys/{k}/check"), json!(null)).await;
    assert_eq!(json_of(r).await["check"]["result"], "invalid");

    // the operator pause switch stops new provider metadata calls too
    let k2 = new_key(&t, "elevenlabs", "V", "sk_eleven_AAAA1111").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let id = uc_create(&t, &k2).await["id"].as_str().unwrap().to_string();
    let path = t
        .state
        .cfg
        .database_url
        .trim_start_matches("sqlite://")
        .split('?')
        .next()
        .unwrap()
        .to_string();
    let flag = std::path::Path::new(&path)
        .parent()
        .unwrap()
        .join("PAUSE_UPSTREAM");
    std::fs::write(&flag, "").unwrap();
    uc_err(
        uc_post(
            &t,
            &t.sess,
            &format!("/v1/me/usage-connections/{id}/sync"),
            json!(null),
        )
        .await,
        503,
        "upstream_paused",
    )
    .await;
    std::fs::remove_file(&flag).unwrap();
    assert_eq!(
        uc_post(
            &t,
            &t.sess,
            &format!("/v1/me/usage-connections/{id}/sync"),
            json!(null)
        )
        .await
        .status(),
        200,
        "the refused sync did not use up the 60 s gap"
    );
}

#[tokio::test]
async fn inbox_summary_counts_only_this_owners_unexpired_pending_requests() {
    let t = T::new().await;
    let _tok = t.grant("openai", json!({"mode": "ask"})).await;
    let me = json_of_sync_user(&t).await;
    let other = {
        let b = user_b(&t).await;
        sqlx::query_scalar::<_, String>("SELECT user_id FROM sessions WHERE token_hash=?")
            .bind(keyala_server::hash_token(&b))
            .fetch_one(&t.state.db)
            .await
            .unwrap()
    };
    let grant: String = sqlx::query_scalar("SELECT id FROM grants WHERE user_id=? LIMIT 1")
        .bind(&me)
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    let r = t.user_get_raw("/v1/me/inbox-summary").await;
    assert_eq!(
        (
            r.status().as_u16(),
            r.headers()["cache-control"].to_str().unwrap()
        ),
        (200, "no-store")
    );
    let v = json_of(r).await;
    assert_eq!(v["pending_count"], 0);
    assert_eq!(v.as_object().unwrap().len(), 2);
    chrono::DateTime::parse_from_rfc3339(v["as_of"].as_str().unwrap()).unwrap();

    let future = keyala_server::after(3600);
    let past = keyala_server::after(-3600);
    let mut n = 0;
    let mut add = |user: &str, status: &str, exp: &str, coupon: Option<&str>| {
        n += 1;
        let q = sqlx::query("INSERT INTO requests (id,grant_id,user_id,app_id,vendor,model,endpoint,status,estimated_micro,payload,created_at,expires_at,coupon_id) VALUES (?,?,?,'a','openai','m','/x',?,10,'p',?,?,?)")
            .bind(format!("req_fake{n}")).bind(grant.clone()).bind(user.to_string()).bind(status.to_string())
            .bind(keyala_server::now()).bind(exp.to_string()).bind(coupon.map(String::from));
        q
    };
    // more than one 200-row page of pending, plus coupon-funded
    // coupon-funded rows point at a coupon row this test does not need: FK checks off on this connection only
    let mut tx = t.state.db.acquire().await.unwrap();
    sqlx::query("PRAGMA foreign_keys=OFF")
        .execute(&mut *tx)
        .await
        .unwrap();
    for i in 0..205 {
        let c = (i % 5 == 0).then_some("cp_none");
        add(&me, "pending", &future, c)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    for (u, st, exp) in [
        (&me, "pending", &past),
        (&me, "approved", &future),
        (&me, "sending", &future),
        (&me, "denied", &future),
        (&me, "completed", &future),
        (&me, "expired", &future),
        (&other, "pending", &future),
    ] {
        add(u, st, exp, None).execute(&mut *tx).await.unwrap();
    }
    sqlx::query("PRAGMA foreign_keys=ON")
        .execute(&mut *tx)
        .await
        .unwrap();
    drop(tx);
    let v = t.user_get("/v1/me/inbox-summary").await;
    assert_eq!(v["pending_count"], 205);
    let b = user_b(&t).await;
    let r =
        t.c.get(format!("{}/v1/me/inbox-summary", t.base))
            .bearer_auth(&b)
            .send()
            .await
            .unwrap();
    assert_eq!(json_of(r).await["pending_count"], 1);
    let r =
        t.c.get(format!("{}/v1/me/inbox-summary", t.base))
            .send()
            .await
            .unwrap();
    assert_eq!(
        (
            r.status().as_u16(),
            r.headers()["cache-control"].to_str().unwrap()
        ),
        (401, "no-store")
    );
}

// ---------- Keyala For Agents (thin slice) ----------

async fn agent_call(t: &T, tok: &str, idem: Option<&str>, body: Value) -> Response {
    let mut r =
        t.c.post(format!("{}/v1/gemini/chat/completions", t.base))
            .bearer_auth(tok)
            .header("X-Keyala-Wait", "0");
    if let Some(k) = idem {
        r = r.header("Idempotency-Key", k);
    }
    r.json(&body).send().await.unwrap()
}

async fn error_type(r: Response) -> Value {
    json_of(r).await["error"]["type"].clone()
}

fn gmsg() -> Value {
    json!({"model": "gemini-3.6-flash", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 100})
}

#[tokio::test]
async fn agent_pairing_is_limited_and_really_expires() {
    let t = T::new().await;
    // a Gemini key may have any shape except another provider's
    assert_eq!(
        t.set_key("gemini", "sk-proj-not-gemini00").await.status(),
        400
    );
    assert_eq!(
        t.set_key("gemini", "AIzaTEST-gemini-KEY1234")
            .await
            .status(),
        201
    );
    // apps may connect to Gemini too (vendors plan V1); agents only to OpenAI-shaped vendors, and must name themselves
    let app = json_of(
        t.c.post(format!("{}/v1/apps", t.base))
            .json(&json!({"name": "Demo"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let r =
        t.c.post(format!("{}/v1/connect", t.base))
            .bearer_auth(app["app_secret"].as_str().unwrap())
            .json(&json!({"vendor": "gemini"}))
            .send()
            .await
            .unwrap();
    assert!(r.status().is_success(), "{}", r.status());
    for b in [
        json!({"vendor": "anthropic", "client_label": "x"}),
        json!({"vendor": "gemini", "client_label": " "}),
    ] {
        let r =
            t.c.post(format!("{}/v1/agent/connect", t.base))
                .json(&b)
                .send()
                .await
                .unwrap();
        assert_eq!(r.status(), 400);
    }

    let conn = json_of(
        t.c.post(format!("{}/v1/agent/connect", t.base))
            .json(&json!({"vendor": "gemini", "client_label": "Claude Code (test)"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 11, "agent codes are KY- plus 8 characters");
    let cs = conn["connect_secret"].as_str().unwrap().to_string();
    let page =
        t.c.get(format!("{}/connect/{code}", t.base))
            .send()
            .await
            .unwrap();
    assert_eq!(page.status(), 200);
    let prev = t.user_get(&format!("/v1/me/connect/{code}")).await;
    assert_eq!(
        [
            &prev["kind"],
            &prev["client_label"],
            &prev["requires_ask"],
            &prev["app"]["name"],
            &prev["billing_vendor"]
        ],
        [
            &json!("agent"),
            &json!("Claude Code (test)"),
            &json!(true),
            &json!("Local agent"),
            &json!("gemini")
        ]
    );
    // an agent never gets `trust`
    let r = t
        .user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"policy": {"mode": "trust"}}),
        )
        .await;
    assert_eq!(error_type(r).await, "trust_not_allowed");
    let g = json_of(
        t.user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"policy": {"mode": "ask"}}),
        )
        .await,
    )
    .await;
    assert_eq!(
        (&g["kind"], &g["policy"]["mode"]),
        (&json!("agent"), &json!("ask"))
    );
    let exp = g["policy"]["expires_at"].as_str().unwrap().to_string();
    assert!(
        exp > keyala_server::after(23 * 3600) && exp <= keyala_server::after(24 * 3600),
        "{exp}"
    );
    let gid = g["id"].as_str().unwrap().to_string();
    let r =
        t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .json(&json!({"policy": {"mode": "trust"}}))
            .send()
            .await
            .unwrap();
    assert_eq!(error_type(r).await, "trust_not_allowed");
    let tok = json_of(
        t.c.get(format!("{}/v1/connect/{code}", t.base))
            .bearer_auth(&cs)
            .send()
            .await
            .unwrap(),
    )
    .await["grant_token"]
        .as_str()
        .unwrap()
        .to_string();

    // what the adapter shows before saving the token: nothing secret
    let info = json_of(
        t.c.get(format!("{}/v1/agent/grant", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        [
            &info["vendor"],
            &info["account"],
            &info["key"]["last4"],
            &info["key"]["key_version"],
            &info["expires_at"]
        ],
        [
            &json!("gemini"),
            &json!("a***@b.co"),
            &json!("1234"),
            &json!(1),
            &json!(exp)
        ]
    );
    assert_eq!(
        info["models"],
        json!(["gemini-3.5-flash-lite", "gemini-3.6-flash"])
    );
    assert_eq!(info["limits"]["max_pending"], 3);

    // every call needs an Idempotency-Key and waits for the phone
    assert_eq!(
        error_type(agent_call(&t, &tok, None, gmsg()).await).await,
        "idempotency_key_required"
    );
    assert_eq!(agent_call(&t, &tok, Some("k1"), gmsg()).await.status(), 202);
    let id = t.pending().await;
    let r = t
        .user_post(
            &format!("/v1/me/requests/{id}/approve"),
            json!({"policy": {"mode": "trust"}}),
        )
        .await;
    assert_eq!(error_type(r).await, "trust_not_allowed");
    // approved once; the call goes out with the bound key to Gemini's fixed URL
    t.user_post(
        &format!("/v1/me/requests/{id}/approve"),
        json!({"policy": {"mode": "ask"}}),
    )
    .await;
    let done = t.wait_status(&id, "completed").await;
    assert_eq!(done["response"]["mock_key_last4"], "1234");
    // a request says it came from an agent; no grant lookup needed
    assert_eq!(
        (&done["grant_kind"], &done["client_label"]),
        (&json!("agent"), &json!("Claude Code (test)"))
    );
    // an agent keeps the key it paired with
    let r = t
        .user_put(
            &format!("/v1/me/grants/{gid}/key"),
            json!({"key_id": info["key"]["id"]}),
        )
        .await;
    assert_eq!(r.status(), 409);
    assert_eq!(error_type(r).await, "agent_grant_key");
    assert_eq!(
        done["response"]["mock_url"],
        "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
    );
    let grants = t.user_get("/v1/me/grants").await;
    let mine = grants
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == gid)
        .unwrap();
    assert_eq!(
        mine["policy"]["expires_at"],
        json!(exp),
        "approval kept the expiry"
    );

    // a lost 202 is found by its key; a repeat returns the result and sends nothing
    let f = json_of(
        t.c.get(format!("{}/v1/agent/requests?idempotency_key=k1", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        (&f["request_id"], &f["status"]),
        (&json!(id), &json!("completed"))
    );
    let r =
        t.c.get(format!("{}/v1/agent/requests?idempotency_key=nope", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 404);
    assert_eq!(agent_call(&t, &tok, Some("k1"), gmsg()).await.status(), 200);

    // fixed limits: output cap, Gemini's own allowlist, input size
    let mut big = gmsg();
    big["max_tokens"] = 9000.into();
    assert_eq!(
        error_type(agent_call(&t, &tok, Some("k2"), big).await).await,
        "max_tokens_too_large"
    );
    let mut opt = gmsg();
    opt["max_completion_tokens"] = 10.into();
    assert_eq!(
        error_type(agent_call(&t, &tok, Some("k3"), opt).await).await,
        "unsupported_option"
    );
    let mut long = gmsg();
    long["messages"][0]["content"] = "x".repeat(33_000).into();
    assert_eq!(
        error_type(agent_call(&t, &tok, Some("k4"), long).await).await,
        "input_too_large"
    );
    for k in ["p1", "p2", "p3"] {
        assert_eq!(agent_call(&t, &tok, Some(k), gmsg()).await.status(), 202);
    }
    let r = agent_call(&t, &tok, Some("p4"), gmsg()).await;
    assert_eq!(r.status(), 429);
    assert_eq!(error_type(r).await, "too_many_pending");

    // expiry is real for agents: nothing approved after it is sent, and the agent is told to pair again
    sqlx::query("UPDATE grants SET expires_at=? WHERE id=?")
        .bind(keyala_server::after(-1))
        .bind(&gid)
        .execute(&t.state.db)
        .await
        .unwrap();
    let pid = t.pending().await;
    t.user_post(&format!("/v1/me/requests/{pid}/approve"), json!({}))
        .await;
    t.wait_status(&pid, "denied").await;
    assert_eq!(
        error_type(agent_call(&t, &tok, Some("p5"), gmsg()).await).await,
        "grant_expired"
    );
    let r =
        t.c.delete(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 204);
    let r =
        t.c.get(format!("{}/v1/agent/grant", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap();
    assert_eq!(error_type(r).await, "grant_revoked");
}

#[tokio::test]
async fn connect_code_guessing_is_limited_per_account() {
    let t = T::new().await;
    let conn = json_of(
        t.c.post(format!("{}/v1/agent/connect", t.base))
            .json(&json!({"vendor": "openai", "client_label": "x"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap();
    for i in 0..10 {
        let r = t
            .user_get_raw(&format!("/v1/me/connect/KY-GUESS{i:03}"))
            .await;
        assert_eq!(r.status(), 404);
    }
    // checked before the lookup: past the limit even the right code is refused
    let r = t.user_get_raw(&format!("/v1/me/connect/{code}")).await;
    assert_eq!(r.status(), 429);
}

#[tokio::test]
async fn agent_grants_take_count_and_budget_but_keep_their_end() {
    let t = T::new().await;
    assert_eq!(
        t.set_key("gemini", "AIzaTEST-gemini-KEY1234")
            .await
            .status(),
        201
    );
    let conn = json_of(
        t.c.post(format!("{}/v1/agent/connect", t.base))
            .json(&json!({"vendor": "gemini", "client_label": "c"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap().to_string();
    let cs = conn["connect_secret"].as_str().unwrap().to_string();
    // a pairing starts at ask, like a first app connection; the client's expiry is ignored
    let r = t
        .user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"policy": {"mode": "count", "remaining_count": 2}}),
        )
        .await;
    assert_eq!(error_type(r).await, "policy_not_allowed_yet");
    let g = json_of(
        t.user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"policy": {"mode": "ask", "expires_at": "2099-01-01T00:00:00Z"}}),
        )
        .await,
    )
    .await;
    let end = g["policy"]["expires_at"].as_str().unwrap().to_string();
    assert!(end <= keyala_server::after(24 * 3600), "{end}");
    let gid = g["id"].as_str().unwrap().to_string();
    let tok = json_of(
        t.c.get(format!("{}/v1/connect/{code}", t.base))
            .bearer_auth(&cs)
            .send()
            .await
            .unwrap(),
    )
    .await["grant_token"]
        .as_str()
        .unwrap()
        .to_string();
    // approving the first call can allow more, as for an app
    assert_eq!(agent_call(&t, &tok, Some("a0"), gmsg()).await.status(), 202);
    let id = t.pending().await;
    // "next 3 calls" counts this one, as for an app
    t.user_post(
        &format!("/v1/me/requests/{id}/approve"),
        json!({"policy": {"mode": "count", "remaining_count": 3}}),
    )
    .await;
    t.wait_status(&id, "completed").await;
    for k in ["a1", "a2"] {
        let r = agent_call(&t, &tok, Some(k), gmsg()).await;
        let st = r.status();
        let b = json_of(r).await;
        if st == 202 {
            t.wait_status(b["request_id"].as_str().unwrap(), "completed")
                .await;
        } else {
            assert_eq!(st, 200, "{b}");
        }
    }
    assert_eq!(agent_call(&t, &tok, Some("a3"), gmsg()).await.status(), 202);
    let id = t.pending().await;
    // a budget set while approving keeps the end; fixed per-call limits still apply
    t.user_post(
        &format!("/v1/me/requests/{id}/approve"),
        json!({"policy": {"mode": "budget", "remaining_usd": 1.0}}),
    )
    .await;
    t.wait_status(&id, "completed").await;
    let r =
        t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .json(&json!({"policy": {"mode": "budget", "remaining_usd": 2.0, "expires_at": "2099-01-01T00:00:00Z"}}))
            .send()
            .await
            .unwrap();
    let g = json_of(r).await;
    assert_eq!(
        (&g["policy"]["mode"], &g["policy"]["expires_at"]),
        (&json!("budget"), &json!(end))
    );
    let mut long = gmsg();
    long["messages"][0]["content"] = "x".repeat(33_000).into();
    assert_eq!(
        error_type(agent_call(&t, &tok, Some("a4"), long).await).await,
        "input_too_large"
    );
}

#[tokio::test]
async fn agents_off_by_default_hide_every_agent_surface() {
    let t = T::on(
        serve(Config {
            agents: false,
            ..test_cfg()
        })
        .await,
    )
    .await;
    for p in ["/v1/agent/connect"] {
        let r =
            t.c.post(format!("{}{p}", t.base))
                .json(&json!({}))
                .send()
                .await
                .unwrap();
        assert_eq!(r.status(), 404, "{p}");
    }
    let providers = json_of(
        t.c.get(format!("{}/v1/providers", t.base))
            .send()
            .await
            .unwrap(),
    )
    .await;
    // Gemini no longer hangs on the agents switch: apps can use it (vendors plan V1)
    assert!(providers
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == "gemini"));
    assert_eq!(
        t.set_key("gemini", "AIzaTEST-gemini-KEY1234")
            .await
            .status(),
        201
    );
    // an app request says so
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let r =
        t.c.post(format!("{}/v1/openai/chat/completions", t.base))
            .bearer_auth(&tok)
            .header("X-Keyala-Wait", "0")
            .json(&msg())
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 202);
    let id = t.pending().await;
    let req = t.user_get(&format!("/v1/me/requests/{id}")).await;
    assert_eq!(
        (&req["grant_kind"], &req["client_label"]),
        (&json!("app"), &Value::Null)
    );
    // an agent grant left from before the switch was turned off is refused
    sqlx::query("UPDATE grants SET kind='agent'")
        .execute(&t.state.db)
        .await
        .unwrap();
    let r =
        t.c.post(format!("{}/v1/openai/chat/completions", t.base))
            .bearer_auth(&tok)
            .json(&msg())
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 403);
    assert_eq!(error_type(r).await, "agents_disabled");
}

/// a server on `url`'s database (a restart of the same disposable DB) with the agents switch set as given
fn cfg_on(url: &str, agents: bool) -> Config {
    Config {
        database_url: url.to_string(),
        agents,
        ..test_cfg()
    }
}

async fn chat_id(t: &T, tok: &str) -> String {
    let r =
        t.c.post(format!("{}/v1/openai/chat/completions", t.base))
            .bearer_auth(tok)
            .header("X-Keyala-Wait", "0")
            .header("Idempotency-Key", keyala_server::rand_b64(8))
            .json(&msg())
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 202);
    json_of(r).await["request_id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn agents_off_after_restart_blocks_approving_and_sending_agent_requests() {
    let url = test_cfg().database_url;
    let t = T::on(serve(cfg_on(&url, true)).await).await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let pending = chat_id(&t, &tok).await; // submitted with ask while on: 202 pending
    let queued_id = chat_id(&t, &tok).await;
    let gid = t.user_get("/v1/me/grants").await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    // pause upstream (file beside the db) so this server's sweeper cannot send the synthetic approved request
    let pause = std::path::PathBuf::from(
        url.trim_start_matches("sqlite://")
            .split('?')
            .next()
            .unwrap(),
    )
    .with_file_name("PAUSE_UPSTREAM");
    std::fs::write(&pause, "").unwrap();
    sqlx_exec(&t, "UPDATE grants SET kind='agent', mode='budget', remaining_micro=500000, expires_at=9999999999").await;
    sqlx_exec(&t, &format!("UPDATE requests SET status='approved', reserved_micro=5000, policy_gen=(SELECT policy_gen FROM grants WHERE id='{gid}') WHERE id='{queued_id}'")).await;

    // the original server's pool is closed so its background tasks cannot race the restarted server for the row
    t.state.db.close().await;
    std::fs::remove_file(&pause).unwrap();
    // restart with the switch off: startup resume runs inside build_state and must deny + refund, not send
    let (base, c, state) = serve(cfg_on(&url, false)).await;
    let t2 = T {
        base,
        c,
        sess: t.sess.clone(),
        state,
    };
    t2.wait_status(&queued_id, "denied").await;
    let rem = || async {
        sqlx::query_scalar::<_, i64>("SELECT remaining_micro FROM grants WHERE id=?")
            .bind(&gid)
            .fetch_one(&t2.state.db)
            .await
            .unwrap()
    };
    assert_eq!(rem().await, 505_000);
    // the shared send path (sweeper, direct) stays shut and never refunds twice
    send_request(t2.state.clone(), queued_id.clone()).await;
    assert_eq!(rem().await, 505_000);

    // the phone cannot approve the pending one while off, and it stays pending
    let r = t2
        .user_post(&format!("/v1/me/requests/{pending}/approve"), json!({}))
        .await;
    assert_eq!(r.status(), 403);
    assert_eq!(error_type(r).await, "agents_disabled");
    assert_eq!(
        t2.user_get(&format!("/v1/me/requests/{pending}")).await["status"],
        "pending"
    );
}

#[tokio::test]
async fn agents_off_keeps_app_requests_working_and_agents_on_still_sends() {
    // off: an ordinary app request approves and completes
    let t = T::on(
        serve(Config {
            agents: false,
            ..test_cfg()
        })
        .await,
    )
    .await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let id = chat_id(&t, &tok).await;
    t.user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
        .await;
    t.wait_status(&id, "completed").await;
    // on: an agent-kind grant's approved request is still sent
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    sqlx_exec(&t, "UPDATE grants SET kind='agent', expires_at=9999999999").await;
    let id = chat_id(&t, &tok).await;
    t.user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
        .await;
    t.wait_status(&id, "completed").await;
}

async fn vendor_call(t: &T, vendor: &str, tok: &str, body: Value) -> Response {
    let path = if vendor == "xai" {
        "responses"
    } else {
        "chat/completions"
    };
    t.c.post(format!("{}/v1/{vendor}/{path}", t.base))
        .bearer_auth(tok)
        .header("X-Keyala-Wait", "5")
        .json(&body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn apps_reach_gemini_and_xai_at_their_fixed_hosts() {
    let t = T::new().await;
    // xAI documents no key prefix: any shape but another provider's
    assert_eq!(t.set_key("xai", "sk-proj-not-xai0000").await.status(), 400);
    assert_eq!(t.set_key("xai", "xai-TESTKEY00001234").await.status(), 201);
    assert_eq!(
        t.set_key("gemini", "AIzaTEST-gemini-KEY1234")
            .await
            .status(),
        201
    );
    let tok = t.grant("gemini", json!({"mode": "trust"})).await;
    let body = json!({"model": "gemini-3.6-flash", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 50});
    let v = json_of(vendor_call(&t, "gemini", &tok, body).await).await;
    assert_eq!(
        v["mock_url"],
        "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
    );
    assert_eq!(v["usage"]["completion_tokens"], 12, "OpenAI shape");
    // xAI over its Responses API; the old chat-completions path is gone
    let tok = t.grant("xai", json!({"mode": "trust"})).await;
    let body = json!({"model": "grok-4.20-0309-non-reasoning", "input": [{"role": "user", "content": "hi"}], "max_output_tokens": 50});
    let r = vendor_call(&t, "xai", &tok, body).await;
    assert_eq!(r.status(), 200);
    let v = json_of(r).await;
    assert_eq!(v["mock_url"], "https://api.x.ai/v1/responses");
    assert_eq!(v["usage"]["output_tokens"], 12, "Responses shape");
    let old =
        t.c.post(format!("{}/v1/xai/chat/completions", t.base))
            .bearer_auth(&tok)
            .json(&json!({}))
            .send()
            .await
            .unwrap();
    assert!(
        old.status() == 404 || old.status() == 405,
        "{}",
        old.status()
    );
}

#[tokio::test]
async fn xai_refuses_options_that_change_the_price() {
    let t = T::new().await;
    assert_eq!(t.set_key("xai", "xai-TESTKEY00001234").await.status(), 201);
    let tok = t.grant("xai", json!({"mode": "trust"})).await;
    let base = json!({"model": "grok-4.20-0309-non-reasoning", "input": [{"role": "user", "content": "hi"}], "max_output_tokens": 50});
    for (k, v) in [
        ("search_parameters", json!({"mode": "on"})),
        ("service_tier", json!("priority")),
        ("max_tokens", json!(50)),
        ("text", json!({"format": {"type": "json_object"}})),
        ("tools", json!([{"type": "x_search"}])),
        ("reasoning", json!({"effort": "high"})),
        ("previous_response_id", json!("resp_1")),
        ("store", json!(true)),
        ("include", json!(["reasoning.encrypted_content"])),
        ("messages", json!([])),
    ] {
        let mut b = base.clone();
        b[k] = v;
        let r = vendor_call(&t, "xai", &tok, b).await;
        assert_eq!(r.status(), 400, "{k}");
        assert_eq!(error_type(r).await, "unsupported_option", "{k}");
    }
    let mut b = base.clone();
    b["input"][0]["name"] = json!("x");
    assert_eq!(
        error_type(vendor_call(&t, "xai", &tok, b).await).await,
        "unsupported_option"
    );
    let mut b = base.clone();
    b["model"] = json!("grok-4.7"); // reasoning tokens are not capped by max_output_tokens
    assert_eq!(
        error_type(vendor_call(&t, "xai", &tok, b).await).await,
        "model_not_allowed"
    );
}

#[tokio::test]
async fn gated_models_stay_closed_to_apps_despite_the_price_override() {
    // not mock mode, and the operator asserts prices: TTS stays closed for an app grant (G4; xAI passed GX)
    // built by hand: T::on would store an OpenAI key, which outside mock mode asks the real provider
    let (base, c, state) = serve(Config {
        vendor_mock: false,
        prices_verified: true,
        ..test_cfg()
    })
    .await;
    let sess = json_of(
        c.post(format!("{base}/v1/auth/dev"))
            .json(&json!({"email": "a@b.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await["session_token"]
        .as_str()
        .unwrap()
        .to_string();
    let t = T {
        base,
        c,
        sess,
        state,
    };
    let uid: String = sqlx::query_scalar("SELECT id FROM users WHERE email='a@b.co'")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    // TTS: a voice without a confirmed credit rate cannot be priced, and the models are gated until G4
    let (ct, n) = keyala_server::encrypt(
        &[7u8; 32],
        &keyala_server::key_aad(&uid, "elevenlabs", "key_e"),
        "sk_eleven_TESTKEY1234",
    );
    sqlx::query("INSERT INTO keys (id,user_id,vendor,name,last4,ciphertext,nonce,created_at,updated_at,secret_updated_at) VALUES ('key_e',?,'elevenlabs','e','1234',?,?,'t','t','t')")
        .bind(&uid).bind(ct).bind(n).execute(&t.state.db).await.unwrap();
    let tok = t.grant("elevenlabs", json!({"mode": "trust"})).await;
    let r = tts(
        &t,
        &tok,
        "VOICE1",
        None,
        json!({"text": "hi", "model_id": "eleven_v3"}),
    )
    .await;
    assert_eq!(error_type(r).await, "cost_not_estimable");
    let tts_rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM estimate_log WHERE vendor='elevenlabs'")
            .fetch_one(&t.state.db)
            .await
            .unwrap();
    assert_eq!(tts_rows, 0);
}

async fn tts(t: &T, tok: &str, voice: &str, idem: Option<&str>, body: Value) -> Response {
    let mut r =
        t.c.post(format!("{}/v1/elevenlabs/text-to-speech/{voice}", t.base))
            .bearer_auth(tok)
            .header("X-Keyala-Wait", "5");
    if let Some(k) = idem {
        r = r.header("Idempotency-Key", k);
    }
    r.json(&body).send().await.unwrap()
}

async fn tts_app(t: &T) -> String {
    assert_eq!(
        t.set_key("elevenlabs", "sk_eleven_TESTKEY0001")
            .await
            .status(),
        201
    );
    t.grant("elevenlabs", json!({"mode": "trust"})).await
}

fn speak(text: &str) -> Value {
    json!({"text": text, "model_id": "eleven_flash_v2_5", "voice_settings": {"stability": 0.5}})
}

#[tokio::test]
async fn tts_audio_is_delivered_played_acked_and_never_regenerated() {
    let t = T::new().await;
    let tok = tts_app(&t).await;
    let r = tts(&t, &tok, "VOICE1", Some("k1"), speak("héllo there")).await;
    assert_eq!(r.status(), 200);
    let id = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    let v = json_of(r).await;
    let url = v["audio"]["download_url"].as_str().unwrap().to_string();
    assert_eq!(url, format!("/v1/requests/{id}/audio"));
    assert_eq!(v["audio"]["content_type"], "audio/mpeg");
    // the reviewed voice went to the fixed host, with the fixed output format
    let get = |tok: String| {
        let c = t.c.clone();
        let u = format!("{}{url}", t.base);
        async move { c.get(u).bearer_auth(tok).send().await.unwrap() }
    };
    let r = get(tok.clone()).await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-type"], "audio/mpeg");
    let audio = r.bytes().await.unwrap();
    assert_eq!(
        &audio[..],
        b"ID3 keyala mock audio https://api.elevenlabs.io/v1/text-to-speech/VOICE1?output_format=mp3_44100_128"
    );
    // computed from 11 input characters at US$0.04/1K, never presented as reported usage
    let req = t.user_get(&format!("/v1/me/requests/{id}")).await;
    assert_eq!(
        (
            &req["unit"],
            &req["est_qty"],
            &req["actual_qty"],
            &req["qty_method"],
            &req["actual_usd"]
        ),
        (
            &json!("character"),
            &json!(11),
            &Value::Null,
            &json!("computed_from_input"),
            &Value::Null
        )
    );
    assert_eq!(req["computed_usd"], req["estimated_usd"]);
    assert_eq!(req["endpoint"], "/v1/elevenlabs/text-to-speech/VOICE1");
    // the phone plays it without deleting it
    let me = format!("/v1/me/requests/{id}/audio");
    assert_eq!(t.user_get_raw(&me).await.status(), 200);
    assert_eq!(get(tok.clone()).await.status(), 200);
    // same key and body to another voice is another request: conflict, nothing sent
    let r = tts(&t, &tok, "VOICE2", Some("k1"), speak("héllo there")).await;
    assert_eq!(r.status(), 409);
    // same voice, same key, other settings: conflict too
    let mut other = speak("héllo there");
    other["voice_settings"]["stability"] = json!(0.6);
    assert_eq!(
        tts(&t, &tok, "VOICE1", Some("k1"), other).await.status(),
        409
    );
    // the grant acks: gone for everyone, 410, and a repeat of the call returns the old result, not new audio
    let ack = |tok: String| {
        let c = t.c.clone();
        let u = format!("{}{url}/ack", t.base);
        async move { json_of(c.post(u).bearer_auth(tok).send().await.unwrap()).await }
    };
    assert_eq!(ack(tok.clone()).await["deleted"], true);
    assert_eq!(ack(tok.clone()).await["deleted"], false);
    let r = get(tok.clone()).await;
    assert_eq!(
        (r.status().as_u16(), error_type(r).await),
        (410, json!("audio_expired"))
    );
    assert_eq!(t.user_get_raw(&me).await.status(), 410);
    let r = tts(&t, &tok, "VOICE1", Some("k1"), speak("héllo there")).await;
    assert_eq!(json_of(r).await["audio"]["download_url"], url);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE vendor='elevenlabs'")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(n, 1);
    // another grant cannot read or ack it
    let other = t.grant("openai", json!({"mode": "trust"})).await;
    assert_eq!(get(other.clone()).await.status(), 404);
    // usage and statement options: the computed price is its own figure, never in cost
    let day = chrono::Utc::now().date_naive();
    let (f, to) = (day, day + chrono::Duration::days(1));
    let u = t
        .user_get(&format!("/v1/me/usage?from={f}&to={to}&vendor=elevenlabs"))
        .await;
    assert_eq!(
        (
            &u["totals"]["cost_usd"],
            &u["totals"]["computed_micro"],
            &u["totals"]["unmetered"]
        ),
        (&Value::Null, &json!(440), &json!(1))
    );
    let o = t
        .user_get(&format!("/v1/me/statements/options?from={f}&to={to}"))
        .await;
    assert_eq!(o["totals"]["computed_micro"], 440);
}

#[tokio::test]
async fn tts_audio_expires_is_capped_and_a_cut_read_is_uncertain() {
    let t = T::new().await;
    let tok = tts_app(&t).await;
    // a cut-off or oversized answer: the provider may have billed it, so uncertain, never retried, no audio
    let r = tts(&t, &tok, "VOICE1", None, speak("KEYALA_MOCK_CUT")).await;
    assert_eq!(r.status(), 504);
    // five live audio results per user, then 429 before anything is stored or sent
    let mut ids = vec![];
    for i in 0..5 {
        let r = tts(&t, &tok, "VOICE1", None, speak(&format!("line {i}"))).await;
        assert_eq!(r.status(), 200);
        ids.push(
            r.headers()["x-keyala-request-id"]
                .to_str()
                .unwrap()
                .to_string(),
        );
    }
    let r = tts(&t, &tok, "VOICE1", None, speak("one more")).await;
    assert_eq!(
        (r.status().as_u16(), error_type(r).await),
        (429, json!("audio_storage_full"))
    );
    // past 24 h: unreadable at once (410), then removed by the sweeper's purge
    sqlx::query("UPDATE request_audio SET expires_at='2000-01-01T00:00:00.000Z'")
        .execute(&t.state.db)
        .await
        .unwrap();
    let r =
        t.c.get(format!("{}/v1/requests/{}/audio", t.base, ids[0]))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 410);
    assert_eq!(keyala_server::purge_audio(&t.state).await.unwrap(), 5);
    assert_eq!(
        tts(&t, &tok, "VOICE1", None, speak("room again"))
            .await
            .status(),
        200
    );
    // TTS-only options and limits
    for b in [
        json!({"text": "hi", "model_id": "eleven_v3", "output_format": "pcm_44100"}),
        json!({"text": "hi", "model_id": "eleven_v3", "previous_text": "x"}),
        json!({"text": "hi"}),
    ] {
        assert_eq!(tts(&t, &tok, "VOICE1", None, b).await.status(), 400);
    }
    assert_eq!(
        tts(&t, &tok, "bad.voice", None, speak("hi")).await.status(),
        400
    );
}

// ---------- records, KEYALA-37 Phase 1 ----------

#[tokio::test]
async fn records_keep_approval_evidence_grant_origin_and_outcome() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let grants = t.user_get("/v1/me/grants").await;
    let g = &grants[0];
    let audit = g["created_audit_id"].as_str().unwrap().to_string();
    assert!(audit.starts_with("aud_"), "{audit}");
    assert_eq!(g["revoked_source"], Value::Null);

    // approved on the phone: source, the approving session's audit id, the send and its outcome
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    let id = t.pending().await;
    assert_eq!(
        t.user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
            .await
            .status(),
        200
    );
    let r = t.wait_status(&id, "completed").await;
    assert_eq!(r["decided_source"], "app");
    assert_eq!(r["decided_audit_id"], audit.as_str());
    assert!(r["sending_at"].is_string());
    assert_eq!(r["outcome_reason"], "completed");
    assert_eq!(r["upstream_status"], 200);
    assert_eq!(r["upstream_request_id"], "req_mock_0001");
    assert!(r["price_version"].is_string());
    assert_eq!(r["uncertain_reason"], Value::Null);
    assert_eq!(r["review"], Value::Null);

    // a provider failure is recorded as such
    assert_eq!(t.chat(&tok, 0, json!({"model": "gpt-4o-mini", "messages": [{"role": "user", "content": "KEYALA_MOCK_FAIL"}], "max_tokens": 50})).await.status(), 202);
    let id = t.pending().await;
    t.user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
        .await;
    let r = t.wait_status(&id, "failed").await;
    assert_eq!(
        (r["outcome_reason"].clone(), r["upstream_status"].clone()),
        (json!("upstream_error"), json!(500))
    );

    // denied on the phone
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    let id = t.pending().await;
    t.user_post(&format!("/v1/me/requests/{id}/deny"), json!({}))
        .await;
    let r = t.user_get(&format!("/v1/me/requests/{id}")).await;
    assert_eq!(
        (r["decided_source"].clone(), r["decided_audit_id"].clone()),
        (json!("app"), json!(audit))
    );

    // revoking the grant: pending calls say why, and the grant says who
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    let id = t.pending().await;
    let gid = g["id"].as_str().unwrap();
    let r =
        t.c.delete(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 204);
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id}")).await["decided_source"],
        "grant_revoked"
    );
    let (src, by): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT revoked_source, revoked_audit_id FROM grants WHERE id=?")
            .bind(gid)
            .fetch_one(&t.state.db)
            .await
            .unwrap();
    assert_eq!(
        (src.as_deref(), by.as_deref()),
        (Some("app"), Some(audit.as_str()))
    );

    // auto-approved by the stored policy
    let tok = t
        .grant("openai", json!({"mode": "count", "remaining_count": 3}))
        .await;
    let r = t.chat(&tok, 0, msg()).await;
    let id = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(
        t.user_get(&format!("/v1/me/requests/{id}")).await["decided_source"],
        "policy"
    );
}

#[tokio::test]
async fn refusals_are_counted_per_grant_without_caller_strings() {
    let t = T::new().await;
    let tok = t
        .grant("openai", json!({"mode": "count", "remaining_count": 5}))
        .await;
    let secret_model = "sk-proj-LEAKED-in-model";
    for _ in 0..2 {
        let r = t.chat(&tok, 0, json!({"model": secret_model, "messages": [{"role": "user", "content": "PROMPT_MARKER"}], "max_tokens": 50})).await;
        assert_eq!(r.status(), 400);
    }
    let reason = json_of(t.chat(&tok, 0, json!({"model": secret_model, "messages": [{"role": "user", "content": "x"}], "max_tokens": 50})).await).await["error"]["type"].as_str().unwrap().to_string();
    // before the grant is known: counted, but for nobody
    let r = t.chat("keyala_grant_nope", 0, msg()).await;
    assert_eq!(r.status(), 401);
    // a completed call is not a refusal
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 200);

    let g = &t.user_get("/v1/me/grants").await[0];
    let b = &g["blocked_30d"];
    assert_eq!(b["total"], 3, "{b}");
    assert_eq!(b["by_reason"][&reason], 3);
    let logged: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM estimate_log WHERE outcome='rejected' AND model IS NULL AND length(day_utc)=10 AND input_bytes>0 AND reason_code='model_not_allowed'")
        .fetch_one(&t.state.db).await.unwrap();
    assert_eq!(logged, 3);
    assert!(b["since"].as_str().unwrap() >= g["created_at"].as_str().unwrap());
    let anon: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(n),0) FROM counters WHERE grant_id='' AND user_id IS NULL AND reason='unauthorized'")
        .fetch_one(&t.state.db).await.unwrap();
    assert_eq!(anon, 1);

    // nothing the caller wrote reaches counters or the estimate log
    let dump: Vec<String> = sqlx::query_scalar("SELECT hour||'|'||COALESCE(user_id,'')||'|'||grant_id||'|'||kind||'|'||reason||'|'||vendor||'|'||model FROM counters \
        UNION ALL SELECT vendor||'|'||COALESCE(model,'')||'|'||endpoint||'|'||outcome||'|'||COALESCE(reason_code,'')||'|'||price_version FROM estimate_log")
        .fetch_all(&t.state.db).await.unwrap();
    let all = dump.join("\n");
    for bad in [
        secret_model,
        "PROMPT_MARKER",
        "keyala_grant_",
        "sk-test-SECRET1234",
        "a@b.co",
    ] {
        assert!(!all.contains(bad), "{bad} leaked into records:\n{all}");
    }
    // the completed call was logged for calibration, with no user/grant/request id
    let (outcome, dev, est): (String, Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT outcome, deviation_ppm, est_output_tokens FROM estimate_log WHERE outcome<>'rejected'",
    ).fetch_one(&t.state.db).await.unwrap();
    assert_eq!(outcome, "completed");
    assert!(
        dev.is_some_and(|d| d <= 0),
        "actual never exceeds the reservation ceiling: {dev:?}"
    );
    assert_eq!(est, Some(50));
}

#[tokio::test]
async fn stuck_sending_turns_uncertain_and_is_never_settled_twice() {
    let t = T::new().await;
    let tok = t
        .grant("openai", json!({"mode": "count", "remaining_count": 5}))
        .await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 200);
    let (gid, spent): (String, i64) =
        sqlx::query_as("SELECT id, spent_micro FROM grants WHERE revoked_at IS NULL")
            .fetch_one(&t.state.db)
            .await
            .unwrap();
    let old = "2000-01-01T00:00:00.000Z";
    for (id, at) in [
        ("req_stuck", old),
        ("req_fresh", "9999-01-01T00:00:00.000Z"),
    ] {
        sqlx::query("INSERT INTO requests (id,grant_id,user_id,app_id,vendor,model,endpoint,status,estimated_micro,payload,created_at,expires_at,sending_at,decided_at) \
            SELECT ?, id, user_id, app_id, 'openai','gpt-4o-mini','/v1/openai/chat/completions','sending',10,'',?, '9999', ?, ? FROM grants WHERE id=?")
            .bind(id).bind(old).bind(at).bind(old).bind(&gid).execute(&t.state.db).await.unwrap();
    }
    let changed = keyala_server::sweep_stuck(&t.state).await.unwrap();
    assert_eq!(changed, vec!["req_stuck".to_string()]);
    assert!(keyala_server::sweep_stuck(&t.state)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM estimate_log WHERE outcome='uncertain' AND reason_code='stuck' AND est_input_tokens IS NULL"
        )
        .fetch_one(&t.state.db)
        .await
        .unwrap(),
        1
    );
    let r = t.user_get("/v1/me/requests/req_stuck").await;
    assert_eq!(
        (r["status"].clone(), r["uncertain_reason"].clone()),
        (json!("uncertain"), json!("stuck"))
    );
    assert_eq!(
        t.user_get("/v1/me/requests/req_fresh").await["status"],
        "sending"
    );
    // a late send cannot finish a request the sweeper already closed: nothing changes, nothing is charged
    keyala_server::send_request(t.state.clone(), "req_stuck".into()).await;
    let now: i64 = sqlx::query_scalar("SELECT spent_micro FROM grants WHERE id=?")
        .bind(&gid)
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(now, spent);
    assert_eq!(
        t.user_get("/v1/me/requests/req_stuck").await["status"],
        "uncertain"
    );
}

#[tokio::test]
async fn operators_record_a_review_of_an_uncertain_call() {
    let (base, c, state) = serve(Config {
        operators: vec!["google:op-sub".into()],
        ..test_cfg()
    })
    .await;
    let t = T {
        sess: dev_session(&c, &base, "user@b.co").await,
        base,
        c,
        state,
    };
    assert_eq!(
        t.set_key("openai", "sk-test-SECRET1234").await.status(),
        201
    );
    let tok = t
        .grant("openai", json!({"mode": "count", "remaining_count": 5}))
        .await;
    let r = t.chat(&tok, 0, msg()).await;
    let done = r.headers()["x-keyala-request-id"]
        .to_str()
        .unwrap()
        .to_string();
    sqlx::query("INSERT INTO requests (id,grant_id,user_id,app_id,vendor,model,endpoint,status,estimated_micro,payload,created_at,expires_at,uncertain_reason) \
        SELECT 'req_u', grant_id, user_id, app_id, vendor, model, endpoint, 'uncertain', 10, '', created_at, expires_at, 'timeout' FROM requests WHERE id=?")
        .bind(&done).execute(&t.state.db).await.unwrap();
    let op = dev_session(&t.c, &t.base, "op@b.co").await;
    sqlx::query("UPDATE users SET google_sub='op-sub' WHERE email='op@b.co'")
        .execute(&t.state.db)
        .await
        .unwrap();
    let review = |tok: String, id: &str, verdict: &str| {
        let (c, url, v) = (
            t.c.clone(),
            format!("{}/v1/ops/requests/{id}/review", t.base),
            verdict.to_string(),
        );
        async move {
            c.post(url)
                .bearer_auth(tok)
                .json(&json!({"verdict": v}))
                .send()
                .await
                .unwrap()
        }
    };
    // not an operator: the route does not exist
    assert_eq!(
        review(t.sess.clone(), "req_u", "executed").await.status(),
        404
    );
    assert_eq!(review(op.clone(), "req_u", "maybe").await.status(), 400);
    // only uncertain calls are reviewed
    assert_eq!(review(op.clone(), &done, "executed").await.status(), 404);
    assert_eq!(
        review(op.clone(), "req_u", "not_executed").await.status(),
        200
    );
    let r = t.user_get("/v1/me/requests/req_u").await;
    assert_eq!(
        r["status"], "uncertain",
        "a verdict never changes the status"
    );
    assert_eq!(r["review"]["verdict"], "not_executed");
    assert!(r["review"]["reviewed_at"].is_string());
    assert!(
        r["review"].get("reviewed_by").is_none(),
        "the user does not see which operator"
    );
}

#[tokio::test]
async fn stop_all_records_its_source_on_grants_and_requests() {
    let t = T::new().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    assert_eq!(t.chat(&tok, 0, msg()).await.status(), 202);
    let id = t.pending().await;
    assert_eq!(
        t.user_post("/v1/me/stop-all", json!({})).await.status(),
        200
    );
    let r = t.user_get(&format!("/v1/me/requests/{id}")).await;
    assert_eq!(r["decided_source"], "stop_all");
    assert!(r["decided_audit_id"].as_str().unwrap().starts_with("aud_"));
    let src: String = sqlx::query_scalar("SELECT revoked_source FROM grants")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(src, "stop_all");
}

// ---------- Extended Access (KEYALA-67) ----------

fn ext_cfg(db: Option<&str>, on: bool) -> Config {
    let mut c = test_cfg();
    if let Some(db) = db {
        c.database_url = db.to_string();
    }
    Config {
        extended_access: on,
        ..c
    }
}
async fn ext_server() -> T {
    T::on(serve(ext_cfg(None, true)).await).await
}
async fn ext_post(t: &T, sess: &str, p: &str, b: Value) -> Response {
    t.c.post(format!("{}/v1/me/extended-access{p}", t.base))
        .bearer_auth(sess)
        .json(&b)
        .send()
        .await
        .unwrap()
}
async fn ext_state(t: &T) -> Value {
    t.user_get("/v1/me/extended-access").await
}
/// challenge + fresh proof (dev login: the account email) for `op`; returns the change response
async fn ext_proved(t: &T, op: &str, value: Option<i64>) -> Response {
    t.state.app_limits.lock().unwrap().clear(); // loops below exceed the 10-per-10-minutes limit on purpose
    let rev = ext_state(t).await["revision"].clone();
    let ch = json_of(
        ext_post(
            t,
            &t.sess,
            "/challenge",
            json!({"op": op, "value": value, "revision": rev}),
        )
        .await,
    )
    .await;
    let id = ch["challenge_id"].as_str().expect("challenge").to_string();
    ext_post(
        t,
        &t.sess,
        "",
        json!({"op": op, "value": value, "revision": rev, "challenge_id": id, "email": "a@b.co"}),
    )
    .await
}
async fn ext_plain(t: &T, op: &str, value: Option<i64>) -> Response {
    let rev = ext_state(t).await["revision"].clone();
    ext_post(
        t,
        &t.sess,
        "",
        json!({"op": op, "value": value, "revision": rev}),
    )
    .await
}
fn secs_between(a: &Value, b: &Value) -> i64 {
    let p = |v: &Value| chrono::DateTime::parse_from_rfc3339(v.as_str().unwrap()).unwrap();
    (p(b) - p(a)).num_seconds()
}
/// pairs an agent; `secs` > 86400 goes through the challenge and proof. Returns (token, grant json).
async fn ext_pair(t: &T, secs: Option<i64>) -> (String, Value) {
    let conn = json_of(
        t.c.post(format!("{}/v1/agent/connect", t.base))
            .json(&json!({"vendor": "gemini", "client_label": "Claude Code (ext)"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap().to_string();
    let mut body = json!({"policy": {"mode": "ask"}});
    if let Some(s) = secs {
        t.state.app_limits.lock().unwrap().clear();
        let rev = ext_state(t).await["revision"].clone();
        let ch = json_of(
            ext_post(
                t,
                &t.sess,
                "/challenge",
                json!({"op": "pair", "value": s, "code": code, "revision": rev}),
            )
            .await,
        )
        .await;
        body = json!({"policy": {"mode": "ask"}, "connection_secs": s, "revision": rev,
                      "challenge_id": ch["challenge_id"], "email": "a@b.co"});
    }
    let g = json_of(
        t.user_post(&format!("/v1/me/connect/{code}/approve"), body)
            .await,
    )
    .await;
    let tok = json_of(
        t.c.get(format!("{}/v1/connect/{code}", t.base))
            .bearer_auth(conn["connect_secret"].as_str().unwrap())
            .send()
            .await
            .unwrap(),
    )
    .await["grant_token"]
        .as_str()
        .unwrap_or_else(|| panic!("no token: {g}"))
        .to_string();
    (tok, g)
}

#[tokio::test]
async fn extended_access_is_off_by_default() {
    let t = T::new().await;
    assert_eq!(t.user_get_raw("/v1/me/extended-access").await.status(), 404);
    assert_eq!(
        ext_post(
            &t,
            &t.sess,
            "/challenge",
            json!({"op": "enable", "revision": "0"})
        )
        .await
        .status(),
        404
    );
    // a saved preference does nothing while the server flag is off
    sqlx_exec(&t, "UPDATE users SET ext_enabled=1, ext_wait_secs=86400").await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = t.user_get(&format!("/v1/me/requests/{id}")).await;
    assert_eq!(r["wait_secs"], 600);
    assert_eq!(secs_between(&r["created_at"], &r["expires_at"]), 600);
    // an agent cannot be paired for longer
    t.set_key("gemini", "AIzaTEST-gemini-KEY1234").await;
    let conn = json_of(
        t.c.post(format!("{}/v1/agent/connect", t.base))
            .json(&json!({"vendor": "gemini", "client_label": "x"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let r = t
        .user_post(
            &format!(
                "/v1/me/connect/{}/approve",
                conn["connect_code"].as_str().unwrap()
            ),
            json!({"policy": {"mode": "ask"}, "connection_secs": 604800}),
        )
        .await;
    assert_eq!(error_type(r).await, "extended_access_unavailable");
}

#[tokio::test]
async fn extended_access_needs_fresh_bound_one_time_proof() {
    let t = ext_server().await;
    let s = ext_state(&t).await;
    assert_eq!(
        (
            &s["capability"],
            &s["enabled"],
            &s["wait_secs"],
            &s["revision"]
        ),
        (
            &json!("extended_access_v1"),
            &json!(false),
            &json!(600),
            &json!("0")
        )
    );
    assert_eq!(
        s["connection_options"],
        json!([86400, 604800, 1209600, 2592000])
    );
    assert!(s["server_time"].is_string());
    // no proof, bad input, stale screen
    assert_eq!(
        error_type(ext_plain(&t, "enable", None).await).await,
        "proof_required"
    );
    assert_eq!(
        error_type(ext_plain(&t, "wait", Some(1234)).await).await,
        "invalid_request"
    );
    assert_eq!(
        error_type(ext_plain(&t, "wait", Some(1800)).await).await,
        "proof_required"
    );
    assert_eq!(
        error_type(ext_plain(&t, "sideways", None).await).await,
        "invalid_request"
    );
    let r = ext_post(
        &t,
        &t.sess,
        "/challenge",
        json!({"op": "enable", "revision": "7"}),
    )
    .await;
    assert_eq!(error_type(r).await, "extended_access_stale");
    let r = ext_post(
        &t,
        &t.sess,
        "/challenge",
        json!({"op": "wait", "value": 3600, "revision": "0"}),
    )
    .await;
    assert_eq!(error_type(r).await, "invalid_request", "wait needs it on");

    let ch = |sess: String| {
        let t = &t;
        async move {
            json_of(
                ext_post(
                    t,
                    &sess,
                    "/challenge",
                    json!({"op": "enable", "revision": "0"}),
                )
                .await,
            )
            .await["challenge_id"]
                .as_str()
                .unwrap()
                .to_string()
        }
    };
    let enable = |sess: String, id: String, email: &'static str| {
        let t = &t;
        async move {
            ext_post(
                t,
                &sess,
                "",
                json!({"op": "enable", "revision": "0", "challenge_id": id, "email": email}),
            )
            .await
        }
    };
    // wrong proof burns the challenge
    let id = ch(t.sess.clone()).await;
    assert_eq!(
        error_type(enable(t.sess.clone(), id.clone(), "x@b.co").await).await,
        "reauth_failed"
    );
    assert_eq!(
        error_type(enable(t.sess.clone(), id, "a@b.co").await).await,
        "challenge_invalid"
    );
    // another session of the same account (another phone) cannot use it
    let other = json_of(
        t.c.post(format!("{}/v1/auth/dev", t.base))
            .json(&json!({"email": "a@b.co"}))
            .send()
            .await
            .unwrap(),
    )
    .await["session_token"]
        .as_str()
        .unwrap()
        .to_string();
    let id = ch(other.clone()).await;
    assert_eq!(
        error_type(enable(t.sess.clone(), id, "a@b.co").await).await,
        "challenge_invalid"
    );
    // nor another account
    let b = user_b(&t).await;
    let id = ch(b.clone()).await;
    assert_eq!(
        error_type(enable(t.sess.clone(), id.clone(), "a@b.co").await).await,
        "challenge_invalid"
    );
    // still B's (A could not touch it); B's own proof is checked
    assert_eq!(
        error_type(enable(b.clone(), id, "a@b.co").await).await,
        "reauth_failed"
    );
    // a challenge for one value cannot confirm another
    let id = ch(t.sess.clone()).await;
    let r = ext_post(&t, &t.sess, "", json!({"op": "wait", "value": 3600, "revision": "0", "challenge_id": id, "email": "a@b.co"})).await;
    assert_eq!(error_type(r).await, "challenge_invalid");

    let s = json_of(ext_proved(&t, "enable", None).await).await;
    assert_eq!(
        (&s["enabled"], &s["wait_secs"], &s["revision"]),
        (&json!(true), &json!(600), &json!("1"))
    );
    // enabling changed no deadline; lengthening needs proof, shortening does not
    let s = json_of(ext_proved(&t, "wait", Some(3600)).await).await;
    assert_eq!(
        (&s["wait_secs"], &s["revision"]),
        (&json!(3600), &json!("2"))
    );
    let s = json_of(ext_plain(&t, "wait", Some(1800)).await).await;
    assert_eq!(
        (&s["wait_secs"], &s["revision"]),
        (&json!(1800), &json!("3"))
    );
    let r = ext_post(
        &t,
        &t.sess,
        "",
        json!({"op": "wait", "value": 600, "revision": "2"}),
    )
    .await;
    assert_eq!(error_type(r).await, "extended_access_stale");
    // turning it off needs no proof, from any signed-in phone of the account
    let r = ext_post(&t, &other, "", json!({"op": "disable", "revision": "3"})).await;
    assert_eq!(r.status(), 200);
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let r = json_of(t.chat(&tok, 0, msg()).await).await;
    let id = r["request_id"].as_str().unwrap().to_string();
    let row = t.user_get(&format!("/v1/me/requests/{id}")).await;
    assert_eq!(row["wait_secs"], 600, "{row}");
    let s = json_of(ext_proved(&t, "enable", None).await).await;
    assert_eq!(s["wait_secs"], 600, "disable reset the wait");
    json_of(ext_proved(&t, "wait", Some(1800)).await).await;
    let r = json_of(t.chat(&tok, 0, msg()).await).await;
    let row = t
        .user_get(&format!(
            "/v1/me/requests/{}",
            r["request_id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(row["wait_secs"], 1800);
    assert_eq!(secs_between(&row["created_at"], &row["expires_at"]), 1800);
    assert_eq!(
        r["expires_at"], row["expires_at"],
        "the 202 carries the deadline"
    );
}

#[tokio::test]
async fn extended_agent_connection_is_ask_only_capped_and_revoked_on_disable() {
    let t = ext_server().await;
    t.set_key("gemini", "AIzaTEST-gemini-KEY1234").await;
    let (short_tok, _) = ext_pair(&t, None).await;
    // a long pairing needs Extended Access on first
    let conn = json_of(
        t.c.post(format!("{}/v1/agent/connect", t.base))
            .json(&json!({"vendor": "gemini", "client_label": "x"}))
            .send()
            .await
            .unwrap(),
    )
    .await;
    let code = conn["connect_code"].as_str().unwrap();
    let r = ext_post(
        &t,
        &t.sess,
        "/challenge",
        json!({"op": "pair", "value": 604800, "code": code, "revision": "0"}),
    )
    .await;
    assert_eq!(error_type(r).await, "invalid_request");
    json_of(ext_proved(&t, "enable", None).await).await;
    let r = t
        .user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"policy": {"mode": "ask"}, "connection_secs": 604800, "revision": "1"}),
        )
        .await;
    assert_eq!(error_type(r).await, "proof_required");
    let r = t
        .user_post(
            &format!("/v1/me/connect/{code}/approve"),
            json!({"policy": {"mode": "ask"}, "connection_secs": 1234, "revision": "1"}),
        )
        .await;
    assert_eq!(error_type(r).await, "invalid_request");

    let (tok, g) = ext_pair(&t, Some(604800)).await;
    assert_eq!(g["connection_secs"], 604800);
    let exp = g["policy"]["expires_at"].as_str().unwrap().to_string();
    assert!(
        exp > keyala_server::after(7 * 86400 - 60) && exp <= keyala_server::after(7 * 86400),
        "{exp}"
    );
    // never widened to auto-approval
    let gid = g["id"].as_str().unwrap().to_string();
    let r =
        t.c.patch(format!("{}/v1/me/grants/{gid}", t.base))
            .bearer_auth(&t.sess)
            .json(&json!({"policy": {"mode": "count", "remaining_count": 5}}))
            .send()
            .await
            .unwrap();
    assert_eq!(error_type(r).await, "ask_only");
    sqlx_exec(
        &t,
        &format!("UPDATE grants SET mode='budget', remaining_micro=9000000 WHERE id='{gid}'"),
    )
    .await;
    let r = json_of(agent_call(&t, &tok, Some("k1"), gmsg()).await).await;
    assert_eq!(
        r["status"], "pending",
        "a long connection asks even with a stored budget: {r}"
    );
    let first = r["request_id"].as_str().unwrap().to_string();

    // a request never outlives its connection
    json_of(ext_proved(&t, "wait", Some(86400)).await).await;
    let soon = keyala_server::after(120);
    sqlx_exec(
        &t,
        &format!("UPDATE grants SET expires_at='{soon}' WHERE id='{gid}'"),
    )
    .await;
    let r = json_of(agent_call(&t, &tok, Some("k2"), gmsg()).await).await;
    assert_eq!(r["expires_at"], json!(soon));

    // turning it off lists, then atomically revokes and cancels; ordinary grants stay
    let s = ext_state(&t).await;
    assert_eq!(
        s["affected_on_disable"]["connections"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        s["affected_on_disable"]["requests"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let short_pending = json_of(agent_call(&t, &short_tok, Some("k3"), gmsg()).await).await;
    let v = json_of(ext_plain(&t, "disable", None).await).await;
    assert_eq!(
        (&v["enabled"], &v["wait_secs"], &v["revoked_connections"]),
        (&json!(false), &json!(600), &json!(1))
    );
    // the long connection's two calls, and the short connection's call made with the 24 h wait
    assert_eq!(v["cancelled_requests"], 3, "{v}");
    let r = t.user_get(&format!("/v1/me/requests/{first}")).await;
    assert_eq!(
        (&r["status"], &r["decided_source"]),
        (&json!("denied"), &json!("extended_access_off"))
    );
    assert_eq!(
        error_type(agent_call(&t, &tok, Some("k4"), gmsg()).await).await,
        "grant_revoked"
    );
    let r = json_of(agent_call(&t, &short_tok, Some("k5"), gmsg()).await).await;
    assert_eq!(
        r["status"], "pending",
        "the 24 h connection keeps working: {r}"
    );
    let r = t
        .user_get(&format!(
            "/v1/me/requests/{}",
            short_pending["request_id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(r["status"], "denied");
}

#[tokio::test]
async fn extended_wait_recovers_by_id_without_a_second_charge() {
    let t = ext_server().await;
    t.set_key("gemini", "AIzaTEST-gemini-KEY1234").await;
    json_of(ext_proved(&t, "enable", None).await).await;
    json_of(ext_proved(&t, "wait", Some(3600)).await).await;
    let (tok, _) = ext_pair(&t, None).await;
    let r = json_of(agent_call(&t, &tok, Some("op-1"), gmsg()).await).await;
    let id = r["request_id"].as_str().unwrap().to_string();
    // the client lost its connection; a repeat and a lookup both give the same request
    let again = json_of(agent_call(&t, &tok, Some("op-1"), gmsg()).await).await;
    assert_eq!(again["request_id"], json!(id));
    let found = json_of(
        t.c.get(format!("{}/v1/agent/requests?idempotency_key=op-1", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        (&found["request_id"], &found["status"]),
        (&json!(id), &json!("pending"))
    );
    assert_eq!(found["expires_at"], r["expires_at"]);
    // the phone approves much later (still before the deadline): the same id completes once
    sqlx_exec(
        &t,
        &format!(
            "UPDATE requests SET created_at='{}' WHERE id='{id}'",
            keyala_server::after(-50 * 60)
        ),
    )
    .await;
    assert_eq!(
        t.user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
            .await
            .status(),
        200
    );
    t.wait_status(&id, "completed").await;
    let poll = json_of(
        t.c.get(format!("{}/v1/requests/{id}", t.base))
            .bearer_auth(&tok)
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(poll["status"], "completed");
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE idem_key='op-1'")
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn extended_deadline_boundary_uses_server_time() {
    let t = ext_server().await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    for (offset, ok) in [(-1, false), (5, true)] {
        let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
            .as_str()
            .unwrap()
            .to_string();
        sqlx_exec(
            &t,
            &format!(
                "UPDATE requests SET expires_at='{}' WHERE id='{id}'",
                keyala_server::after(offset)
            ),
        )
        .await;
        let r = t
            .user_post(&format!("/v1/me/requests/{id}/approve"), json!({}))
            .await;
        assert_eq!(r.status().is_success(), ok, "offset {offset}");
    }
}

#[tokio::test]
async fn extended_disable_races_approve_and_revoke_races_approve() {
    let t = ext_server().await;
    t.set_key("gemini", "AIzaTEST-gemini-KEY1234").await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    for _ in 0..8 {
        json_of(ext_proved(&t, "enable", None).await).await;
        json_of(ext_proved(&t, "wait", Some(3600)).await).await;
        let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
            .as_str()
            .unwrap()
            .to_string();
        let path = format!("/v1/me/requests/{id}/approve");
        let (a, d) = tokio::join!(
            t.user_post(&path, json!({})),
            ext_plain(&t, "disable", None)
        );
        let d = json_of(d).await;
        assert_eq!(d["enabled"], false, "{d}");
        // exactly one wins: approved (and the disable cancelled nothing) or cancelled (and approve refused)
        assert_ne!(a.status().is_success(), d["cancelled_requests"] == 1, "{d}");
    }
    // revoking a long connection against an approval: never sent after the revoke
    json_of(ext_proved(&t, "enable", None).await).await;
    for i in 0..6 {
        let (atok, g) = ext_pair(&t, Some(1209600)).await;
        let gid = g["id"].as_str().unwrap().to_string();
        let id = json_of(agent_call(&t, &atok, Some(&format!("r{i}")), gmsg()).await).await
            ["request_id"]
            .as_str()
            .unwrap()
            .to_string();
        let path = format!("/v1/me/requests/{id}/approve");
        let (a, _) = tokio::join!(
            t.user_post(&path, json!({})),
            t.c.delete(format!("{}/v1/me/grants/{gid}", t.base))
                .bearer_auth(&t.sess)
                .send()
        );
        let approved = a.status().is_success();
        let mut st = Value::Null;
        for _ in 0..100 {
            st = t.user_get(&format!("/v1/me/requests/{id}")).await;
            if !matches!(
                st["status"].as_str(),
                Some("approved" | "sending" | "pending")
            ) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let sent: Option<String> = sqlx::query_scalar("SELECT sending_at FROM requests WHERE id=?")
            .bind(&id)
            .fetch_one(&t.state.db)
            .await
            .unwrap();
        // timestamps are taken before each statement waits for the write lock, so they cannot order the two;
        // the invariant is: a send happened only if the approval won, and otherwise nothing is left to send
        if sent.is_some() {
            assert!(approved, "sent without a winning approval: {st}");
        } else {
            assert_eq!(st["status"], "denied", "{st}");
        }
    }
}

#[tokio::test]
async fn extended_off_after_restart_clamps_waits_and_refuses_long_connections() {
    let cfg = ext_cfg(None, true);
    let db = cfg.database_url.clone();
    let t = T::on(serve(cfg).await).await;
    t.set_key("gemini", "AIzaTEST-gemini-KEY1234").await;
    json_of(ext_proved(&t, "enable", None).await).await;
    json_of(ext_proved(&t, "wait", Some(86400)).await).await;
    let tok = t.grant("openai", json!({"mode": "ask"})).await;
    let id = json_of(t.chat(&tok, 0, msg()).await).await["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let (atok, _) = ext_pair(&t, Some(2592000)).await;
    // restart with the flag on: everything kept
    let (base, c, state) = serve(ext_cfg(Some(&db), true)).await;
    let t2 = T {
        base,
        c,
        sess: t.sess.clone(),
        state,
    };
    let r = t2.user_get(&format!("/v1/me/requests/{id}")).await;
    assert_eq!(secs_between(&r["created_at"], &r["expires_at"]), 86400);
    assert_eq!(ext_state(&t2).await["wait_secs"], 86400);
    // restart with the flag off: the pending request now ends 600 s after creation, the long connection is refused
    let (base, c, state) = serve(ext_cfg(Some(&db), false)).await;
    let t3 = T {
        base,
        c,
        sess: t.sess.clone(),
        state,
    };
    let r = t3.user_get(&format!("/v1/me/requests/{id}")).await;
    assert_eq!(secs_between(&r["created_at"], &r["expires_at"]), 600);
    assert_eq!(
        error_type(agent_call(&t3, &atok, Some("x"), gmsg()).await).await,
        "extended_access_disabled"
    );
    assert_eq!(
        t3.user_get_raw("/v1/me/extended-access").await.status(),
        404
    );
}
