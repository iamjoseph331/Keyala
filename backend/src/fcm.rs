//! FCM HTTP v1 push (Android). No-op when not configured.
//! Privacy: the message is data only: a category, the session tag and a routing id (never prompt, response, app,
//! vendor, model, cost or provider, and no system-displayed notification). Auth is a service-account OAuth access
//! token, cached until shortly before it expires.
//! One attempt per message with finite timeouts: a failed push is logged and never retried (a retry could show the
//! same notification twice) and never touches request state.
use crate::push::{forget, Target};
use crate::*;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use std::time::Instant;

const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
const DEFAULT_API_URL: &str = "https://fcm.googleapis.com";
const TIMEOUT: Duration = Duration::from_secs(10);
/// FCM pushes that sat undelivered longer than a pending request lives are useless
const TTL: &str = "600s";

#[derive(Clone)]
pub struct FcmCfg {
    /// Firebase project the messages are sent through
    pub project_id: String,
    /// service account (`client_email`) and its RSA private key (PEM) that signs the OAuth assertion
    pub client_email: String,
    pub private_key_pem: String,
    /// Google's OAuth token endpoint; also the assertion audience. Always the constant in production
    /// (`from_env`); only tests build a config with a local stand-in.
    pub token_uri: String,
    /// FCM host; same rule as `token_uri`
    pub api_url: String,
}

/// (valid until, access token)
pub type TokenCache = tokio::sync::Mutex<Option<(Instant, String)>>;

#[derive(Deserialize)]
struct ServiceAccount {
    client_email: String,
    private_key: String,
    project_id: Option<String>,
}

impl FcmCfg {
    /// KEYALA_FCM_SERVICE_ACCOUNT_JSON (the service-account key file contents) turns FCM on;
    /// KEYALA_FCM_PROJECT_ID overrides the file's `project_id`. Nothing from the key is ever logged.
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Result<Option<FcmCfg>, String> {
        let Some(json) = env("KEYALA_FCM_SERVICE_ACCOUNT_JSON") else {
            return match env("KEYALA_FCM_PROJECT_ID") {
                Some(_) => {
                    Err("KEYALA_FCM_PROJECT_ID needs KEYALA_FCM_SERVICE_ACCOUNT_JSON".into())
                }
                None => Ok(None),
            };
        };
        let sa: ServiceAccount = serde_json::from_str(&json).map_err(|_| {
            "KEYALA_FCM_SERVICE_ACCOUNT_JSON must be a Google service-account key (JSON with client_email and private_key)"
        })?;
        let project_id = env("KEYALA_FCM_PROJECT_ID")
            .or(sa.project_id)
            .filter(|p| !p.is_empty())
            .ok_or(
                "KEYALA_FCM_PROJECT_ID is required: the service account key has no project_id",
            )?;
        if !project_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
        {
            return Err(
                "KEYALA_FCM_PROJECT_ID may only contain letters, digits and - _ . :".into(),
            );
        }
        let private_key_pem = sa.private_key.replace("\\n", "\n");
        EncodingKey::from_rsa_pem(private_key_pem.as_bytes()).map_err(|_| {
            "KEYALA_FCM_SERVICE_ACCOUNT_JSON private_key is not a valid RSA private key PEM"
        })?;
        // destinations are Google constants: the key file's token_uri and any environment value are ignored,
        // so the signed credential can only ever go to Google over HTTPS
        Ok(Some(FcmCfg {
            project_id,
            client_email: sa.client_email,
            private_key_pem,
            token_uri: DEFAULT_TOKEN_URI.into(),
            api_url: DEFAULT_API_URL.into(),
        }))
    }
}

/// RS256 OAuth assertion: claims {iss: service account, scope, aud: token endpoint, iat, exp}.
pub fn assertion(cfg: &FcmCfg, iat: i64) -> Result<String, String> {
    let key =
        EncodingKey::from_rsa_pem(cfg.private_key_pem.as_bytes()).map_err(|e| e.to_string())?;
    let claims = json!({"iss": cfg.client_email, "scope": SCOPE, "aud": cfg.token_uri, "iat": iat, "exp": iat + 3600});
    encode(&Header::new(Algorithm::RS256), &claims, &key).map_err(|e| e.to_string())
}

/// A cached access token, or a fresh one from the token endpoint. The lock is held across the exchange so
/// concurrent pushes share one request. Errors are logged without any credential material.
async fn access_token(s: &AppState, cfg: &FcmCfg) -> Option<String> {
    let mut cache = s.fcm_token.lock().await;
    if let Some((valid_until, t)) = cache.as_ref() {
        if Instant::now() < *valid_until {
            return Some(t.clone());
        }
    }
    let jwt = match assertion(cfg, chrono::Utc::now().timestamp()) {
        Ok(j) => j,
        Err(_) => {
            tracing::error!("FCM service-account assertion could not be signed");
            return None;
        }
    };
    let r = s
        .http
        .post(&cfg.token_uri)
        .timeout(TIMEOUT)
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", jwt.as_str()),
        ])
        .send()
        .await;
    let r = match r {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            tracing::warn!(
                "FCM token endpoint refused the assertion: {}",
                r.status().as_u16()
            );
            return None;
        }
        Err(e) => {
            tracing::warn!("FCM token endpoint error: {}", crate::net_reason(&e));
            return None;
        }
    };
    let v: Value = serde_json::from_str(&r.text().await.ok()?).ok()?;
    let token = v["access_token"]
        .as_str()
        .filter(|t| !t.is_empty())?
        .to_string();
    let keep = cache_for(v["expires_in"].as_u64().unwrap_or(3600));
    *cache = (!keep.is_zero()).then(|| (Instant::now() + keep, token.clone()));
    Some(token)
}

/// The FCM v1 message: DATA ONLY (no `notification`, so the system never shows a queued push by itself; the app
/// builds the generic localized notification after checking `session_tag` against its current session). Exactly
/// `category`, `session_tag` (hash of the session the device is bound to, never the raw token) and the routing id.
pub fn message(token: &str, category: &str, session_tag: &str, route: (&str, &str)) -> Value {
    let mut data = Map::new();
    data.insert("category".into(), category.into());
    data.insert("session_tag".into(), session_tag.into());
    data.insert(route.0.into(), route.1.into());
    json!({"message": {
        "token": token,
        "data": data,
        "android": {"priority": "HIGH", "ttl": TTL},
    }})
}

/// How long an access token may be reused: its `expires_in` (at most an hour) minus two minutes. Zero = do not cache.
fn cache_for(expires_in: u64) -> Duration {
    Duration::from_secs(expires_in.min(3600).saturating_sub(120))
}

/// FCM's documented errorCode values.
const CODES: &[&str] = &[
    "UNSPECIFIED_ERROR",
    "INVALID_ARGUMENT",
    "UNREGISTERED",
    "SENDER_ID_MISMATCH",
    "QUOTA_EXCEEDED",
    "UNAVAILABLE",
    "INTERNAL",
    "THIRD_PARTY_AUTH_ERROR",
];

/// `error.details[].errorCode` of an FCM error body (`UNREGISTERED`, `INVALID_ARGUMENT`, ...), or `other` for a
/// value FCM does not document: provider text never reaches the log.
fn error_code(body: &str) -> Option<&'static str> {
    let v: Value = serde_json::from_str(body).ok()?;
    let c = v["error"]["details"]
        .as_array()?
        .iter()
        .find_map(|d| d["errorCode"].as_str())?;
    Some(CODES.iter().copied().find(|k| *k == c).unwrap_or("other"))
}

/// One attempt per device. A token FCM reports as UNREGISTERED is removed, but only the registration this
/// send used (same session): a token that was refreshed or rebound meanwhile stays.
pub async fn deliver(
    s: &AppState,
    cfg: &FcmCfg,
    targets: &[Target],
    category: &str,
    route: (&str, &str),
) {
    if targets.is_empty() {
        return;
    }
    let Some(access) = access_token(s, cfg).await else {
        return;
    };
    for t in targets {
        let r = s
            .http
            .post(format!(
                "{}/v1/projects/{}/messages:send",
                cfg.api_url, cfg.project_id
            ))
            .timeout(TIMEOUT)
            .bearer_auth(&access)
            .header("content-type", "application/json")
            .body(message(&t.token, category, &t.session_hash, route).to_string())
            .send()
            .await;
        match r {
            Ok(r) if r.status().is_success() => tracing::info!("FCM accepted push"),
            Ok(r) => {
                let code = r.status().as_u16();
                let reason = error_code(&r.text().await.unwrap_or_default());
                if reason == Some("UNREGISTERED") {
                    tracing::warn!("FCM dropped dead token: {code} UNREGISTERED");
                    forget(s, t).await;
                } else {
                    if code == 401 {
                        // the access token was refused: drop it so the next push signs in again
                        *s.fcm_token.lock().await = None;
                    }
                    tracing::warn!("FCM rejected push: {code} {}", reason.unwrap_or("-"));
                    crate::apns::push_failed(s, &format!("fcm_{}", reason.unwrap_or("other")))
                        .await;
                }
            }
            Err(e) => {
                tracing::warn!("FCM error: {}", crate::net_reason(&e));
                crate::apns::push_failed(s, &format!("fcm_{}", crate::net_reason(&e))).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{decode, decode_header, DecodingKey, Validation};

    fn cfg() -> FcmCfg {
        FcmCfg {
            project_id: "demo-project".into(),
            client_email: "push@demo-project.iam.gserviceaccount.com".into(),
            private_key_pem: include_str!("../tests/fixtures/test_rsa_private.pem").into(),
            token_uri: "https://oauth2.example/token".into(),
            api_url: "https://fcm.example".into(),
        }
    }

    #[test]
    fn assertion_is_rs256_for_the_service_account() {
        let j = assertion(&cfg(), 1_700_000_000).unwrap();
        assert_eq!(decode_header(&j).unwrap().alg, Algorithm::RS256);
        // the fixture is the same RSA key the Apple/Google tests publish as a JWK
        let n = "4THxC83HyIW-SGwL1LK6E4ZjnFFjoBoYqWXnPOOXxmjYyUvEmxqb68lVvcbz0K-fpdTLTQCL6dSZkuutLYwzgMMwL1-9Z0HJHjnWTVk-Xq4WtAiZ-Gmeg-gj8n4C9DgpnRN0VOkOqXFMxWnQGiRdaH5AL45Yvyab0ENumIO4Hc6alaSfuEozHGI3uTbtcP2u2_Bad67DH5fDbQV8CJMRlh0UIpjUbShc4xnEkhU5RYty_83VKr76Mm4uNEVjd76OKg1wAAXSfHSxxX7j7hebk74Vk2-99vz6z3-hUNShZmQGpQNFExRjfx3ucyano5_N_2rKGD-IAWZCBXwfs1Gz_w";
        let mut v = Validation::new(Algorithm::RS256);
        v.validate_exp = false;
        v.set_audience(&["https://oauth2.example/token"]);
        let c = decode::<Value>(
            &j,
            &DecodingKey::from_rsa_components(n, "AQAB").unwrap(),
            &v,
        )
        .unwrap()
        .claims;
        assert_eq!(c["iss"], "push@demo-project.iam.gserviceaccount.com");
        assert_eq!(c["scope"], SCOPE);
        assert_eq!(
            c["exp"].as_i64().unwrap() - c["iat"].as_i64().unwrap(),
            3600
        );
    }

    #[test]
    fn message_is_data_only_with_session_tag_and_routing_id() {
        let m = message("tok", "KEYALA_REQUEST", "tag_1", ("request_id", "req_1"));
        assert_eq!(
            m,
            json!({"message": {
                "token": "tok",
                "data": {"category": "KEYALA_REQUEST", "session_tag": "tag_1", "request_id": "req_1"},
                "android": {"priority": "HIGH", "ttl": "600s"}}})
        );
        assert!(m["message"].get("notification").is_none());
    }

    #[test]
    fn access_token_cache_never_outlives_expires_in() {
        assert_eq!(cache_for(3600), Duration::from_secs(3480));
        assert_eq!(cache_for(99_999), Duration::from_secs(3480));
        assert_eq!(cache_for(300), Duration::from_secs(180));
        for short in [0, 1, 30, 120] {
            assert!(cache_for(short).is_zero(), "{short}");
        }
    }

    #[test]
    fn error_codes_are_read_from_details() {
        let body = r#"{"error":{"code":404,"status":"NOT_FOUND","details":[{"@type":"x","errorCode":"UNREGISTERED"}]}}"#;
        assert_eq!(error_code(body), Some("UNREGISTERED"));
        let hostile = r#"{"error":{"details":[{"errorCode":"sk-LEAKED secret text"}]}}"#;
        assert_eq!(error_code(hostile), Some("other"));
        assert_eq!(error_code(r#"{"error":{"status":"INTERNAL"}}"#), None);
        assert_eq!(error_code("not json"), None);
    }

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn config_needs_the_service_account_and_validates_it() {
        assert!(FcmCfg::from_env(&env(&[])).unwrap().is_none());
        assert!(FcmCfg::from_env(&env(&[("KEYALA_FCM_PROJECT_ID", "p")])).is_err());
        assert!(FcmCfg::from_env(&env(&[("KEYALA_FCM_SERVICE_ACCOUNT_JSON", "{}")])).is_err());
        let pem = include_str!("../tests/fixtures/test_rsa_private.pem");
        let with = |key: &str| {
            // a hostile token_uri in the key file and a KEYALA_FCM_API_URL value must both be ignored
            let j = json!({"client_email": "a@b.iam", "private_key": key, "project_id": "p-1",
                "token_uri": "http://evil.example/token"})
            .to_string();
            FcmCfg::from_env(&move |k: &str| match k {
                "KEYALA_FCM_SERVICE_ACCOUNT_JSON" => Some(j.clone()),
                "KEYALA_FCM_API_URL" => Some("http://evil.example".into()),
                _ => None,
            })
        };
        let out = with(pem).unwrap().unwrap();
        assert_eq!(
            (
                out.project_id.as_str(),
                out.token_uri.as_str(),
                out.api_url.as_str()
            ),
            ("p-1", DEFAULT_TOKEN_URI, DEFAULT_API_URL)
        );
        assert!(with("not a pem").is_err());
    }
}
