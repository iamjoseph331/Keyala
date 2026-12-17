//! APNs push (token-based auth, HTTP/2). No-op when not configured.
//! Privacy: pushes never contain prompt text. By default they are fully generic (nothing about the
//! app, vendor, model or spend on the lock screen); KEYALA_APNS_DETAILED=1 adds app/vendor/model/estimate.
use crate::push::{forget, Target, GENERIC_BODY, GENERIC_TITLE};
use crate::*;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use std::time::Instant;

#[derive(Clone)]
pub struct ApnsCfg {
    pub key_pem: String,
    pub key_id: String,
    pub team_id: String,
    pub topic: String,
    pub sandbox: bool,
    pub detailed: bool,
}

impl ApnsCfg {
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Option<ApnsCfg> {
        Some(ApnsCfg {
            key_pem: env("KEYALA_APNS_KEY_P8")?.replace("\\n", "\n"),
            key_id: env("KEYALA_APNS_KEY_ID")?,
            team_id: env("KEYALA_APNS_TEAM_ID")?,
            topic: env("KEYALA_APNS_TOPIC").unwrap_or_else(|| "app.sorevan.masterkey".into()),
            sandbox: env("KEYALA_APNS_SANDBOX").as_deref() == Some("1"),
            detailed: env("KEYALA_APNS_DETAILED").as_deref() == Some("1"),
        })
    }
    fn host(&self) -> &'static str {
        if self.sandbox {
            "https://api.sandbox.push.apple.com"
        } else {
            "https://api.push.apple.com"
        }
    }
}

pub type JwtCache = std::sync::Mutex<Option<(Instant, String)>>;
const JWT_TTL: Duration = Duration::from_secs(50 * 60); // Apple wants a refresh between 20 and 60 minutes

/// ES256 provider token: header {alg, kid}, claims {iss: team id, iat}.
pub fn provider_jwt(cfg: &ApnsCfg, iat: i64) -> Result<String, String> {
    let mut h = Header::new(Algorithm::ES256);
    h.kid = Some(cfg.key_id.clone());
    let key = EncodingKey::from_ec_pem(cfg.key_pem.as_bytes()).map_err(|e| e.to_string())?;
    encode(&h, &json!({"iss": cfg.team_id, "iat": iat}), &key).map_err(|e| e.to_string())
}

fn jwt(s: &AppState, cfg: &ApnsCfg) -> Option<String> {
    let mut c = s.apns_jwt.lock().unwrap();
    if let Some((t, j)) = c.as_ref() {
        if t.elapsed() < JWT_TTL {
            return Some(j.clone());
        }
    }
    match provider_jwt(cfg, chrono::Utc::now().timestamp()) {
        Ok(j) => {
            *c = Some((Instant::now(), j.clone()));
            Some(j)
        }
        Err(_) => {
            tracing::error!("APNs provider token could not be signed");
            None
        }
    }
}

pub fn alert_payload(
    cfg: &ApnsCfg,
    category: &str,
    title: &str,
    body: &str,
    extra: (&str, &str),
) -> Value {
    let (title, body) = if cfg.detailed {
        (title, body)
    } else {
        (GENERIC_TITLE, GENERIC_BODY)
    };
    json!({"aps": {"alert": {"title": title, "body": body}, "sound": "default", "category": category}, extra.0: extra.1})
}

/// One attempt per device (the caller already filtered to live sessions). A dead token (410, or 400
/// BadDeviceToken / DeviceTokenNotForTopic) is removed, but only the registration this send used.
pub async fn deliver(s: &AppState, cfg: &ApnsCfg, targets: &[Target], payload: &Value) {
    if targets.is_empty() {
        return;
    }
    let Some(jwt) = jwt(s, cfg) else { return };
    for t in targets {
        let r = s
            .http
            .post(format!("{}/3/device/{}", cfg.host(), t.token))
            .timeout(Duration::from_secs(10))
            .header("authorization", format!("bearer {jwt}"))
            .header("apns-topic", &cfg.topic)
            .header("apns-push-type", "alert")
            .header("apns-priority", "10")
            .header("content-type", "application/json")
            .body(payload.to_string())
            .send()
            .await;
        match r {
            Ok(r) if r.status().is_success() => tracing::info!("APNs accepted push"),
            Ok(r) => {
                let code = r.status().as_u16();
                let why = reason(&r.text().await.unwrap_or_default());
                if is_dead_token(code, why) {
                    tracing::warn!("APNs dropped dead token: {code} {why}");
                    forget(s, t).await;
                } else {
                    tracing::warn!("APNs rejected push: {code} {why}");
                }
                // 410 is an uninstalled app. A 400 bad token is also what a wrong environment (sandbox vs
                // production) or topic looks like, so it is counted like any other failure.
                if code != 410 {
                    push_failed(s, &format!("apns_{why}")).await;
                }
            }
            Err(e) => {
                tracing::warn!("APNs error: {}", crate::net_reason(&e));
                push_failed(s, &format!("apns_{}", crate::net_reason(&e))).await;
            }
        }
    }
}

fn is_dead_token(code: u16, why: &str) -> bool {
    code == 410 || (code == 400 && matches!(why, "BadDeviceToken" | "DeviceTokenNotForTopic"))
}

/// APNs' documented `reason` values. Anything else is `other`: provider text never reaches the log.
const REASONS: &[&str] = &[
    "BadCollapseId",
    "BadDeviceToken",
    "BadExpirationDate",
    "BadMessageId",
    "BadPriority",
    "BadTopic",
    "DeviceTokenNotForTopic",
    "DuplicateHeaders",
    "IdleTimeout",
    "InvalidPushType",
    "MissingDeviceToken",
    "MissingTopic",
    "PayloadEmpty",
    "TopicDisallowed",
    "BadCertificate",
    "BadCertificateEnvironment",
    "ExpiredProviderToken",
    "Forbidden",
    "InvalidProviderToken",
    "MissingProviderToken",
    "UnrelatedKeyIdInToken",
    "BadEnvironmentKeyIdInToken",
    "BadPath",
    "MethodNotAllowed",
    "ExpiredToken",
    "Unregistered",
    "PayloadTooLarge",
    "TooManyProviderTokenUpdates",
    "TooManyRequests",
    "InternalServerError",
    "ServiceUnavailable",
    "Shutdown",
];

fn reason(body: &str) -> &'static str {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let r = v["reason"].as_str().unwrap_or_default();
    REASONS.iter().copied().find(|k| *k == r).unwrap_or("other")
}

/// A push that did not go through, counted without user, device or token (reasons come from fixed lists).
pub(crate) async fn push_failed(s: &AppState, reason: &str) {
    crate::records::count(s, None, None, "push_failed", reason, "", None, 0).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{decode, decode_header, DecodingKey, Validation};

    fn cfg(detailed: bool) -> ApnsCfg {
        ApnsCfg {
            key_pem: include_str!("../tests/fixtures/test_ec_private.pem").into(),
            key_id: "KEY123".into(),
            team_id: "TEAM456".into(),
            topic: "app.keyala.ios".into(),
            sandbox: true,
            detailed,
        }
    }

    #[test]
    fn provider_jwt_is_es256_with_kid_team_iat() {
        let j = provider_jwt(&cfg(false), 1_700_000_000).unwrap();
        let h = decode_header(&j).unwrap();
        assert_eq!(h.alg, Algorithm::ES256);
        assert_eq!(h.kid.as_deref(), Some("KEY123"));
        let mut v = Validation::new(Algorithm::ES256);
        v.required_spec_claims.clear();
        v.validate_exp = false;
        let c = decode::<Value>(
            &j,
            &DecodingKey::from_ec_pem(include_bytes!("../tests/fixtures/test_ec_public.pem"))
                .unwrap(),
            &v,
        )
        .unwrap()
        .claims;
        assert_eq!(c["iss"], "TEAM456");
        assert_eq!(c["iat"], 1_700_000_000);
    }

    #[test]
    fn payloads_are_generic_by_default_and_never_contain_prompts() {
        let p = alert_payload(
            &cfg(false),
            "KEYALA_REQUEST",
            "Demo wants to use your openai key",
            "gpt-4o - est. $0.01",
            ("request_id", "req_1"),
        );
        assert_eq!(p["aps"]["category"], "KEYALA_REQUEST");
        assert_eq!(p["request_id"], "req_1");
        let s = p.to_string();
        assert!(!s.contains("Demo") && !s.contains("gpt-4o") && !s.contains('\u{b7}'));
        let d = alert_payload(
            &cfg(true),
            "KEYALA_REQUEST",
            "Demo wants to use your openai key",
            "gpt-4o - est. $0.01",
            ("request_id", "req_1"),
        );
        assert_eq!(
            d["aps"]["alert"]["title"],
            "Demo wants to use your openai key"
        );
        assert_eq!(d["aps"]["alert"]["body"], "gpt-4o - est. $0.01");
    }

    #[test]
    fn rejection_reasons_are_known_values_only() {
        assert_eq!(reason(r#"{"reason":"BadDeviceToken"}"#), "BadDeviceToken");
        assert_eq!(reason(r#"{"reason":"sk-LEAKED secret text"}"#), "other");
        assert_eq!(reason("<html>sk-LEAKED</html>"), "other");
    }

    #[test]
    fn only_dead_tokens_are_forgotten() {
        assert!(is_dead_token(410, "Unregistered"));
        assert!(is_dead_token(400, "BadDeviceToken"));
        assert!(is_dead_token(400, "DeviceTokenNotForTopic"));
        assert!(!is_dead_token(400, "BadTopic"));
        assert!(!is_dead_token(403, "InvalidProviderToken"));
        assert!(!is_dead_token(403, "BadEnvironmentKeyIdInToken"));
        assert!(!is_dead_token(429, "TooManyRequests"));
    }

    #[test]
    fn host_follows_sandbox_flag() {
        assert!(cfg(false).host().contains("sandbox"));
    }
}
