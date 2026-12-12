//! Push notifications to a user's registered devices (APNs for iOS, FCM for Android).
//! Devices are bound to the session that registered them; delivery only reaches devices whose session is still
//! alive, so a signed-out phone stops buzzing even if its row has not been cleaned up yet. Sending is best effort:
//! nothing here can fail a request, change its state, or block the caller.
use crate::*;

/// Lock-screen text of every APNs push unless `detailed` is on. Nothing about the app, vendor, model, cost or
/// prompt. (FCM is data only: the Android app shows its own localized generic text.)
pub const GENERIC_TITLE: &str = "Keyala";
pub const GENERIC_BODY: &str = "Open Keyala to review a request";

/// One registration to deliver to: the token plus the session it is bound to (a stale send may only remove its own).
#[derive(sqlx::FromRow, Clone)]
pub struct Target {
    pub platform: String,
    pub token: String,
    pub user_id: String,
    pub session_hash: String,
    /// random per upsert: a stale send can only remove the exact registration it read
    pub registration_id: String,
}

/// APNs device tokens are hex (they go into a URL path); stored lowercase so one device is one row.
pub fn apns_token(t: &str) -> Option<String> {
    ((32..=200).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| t.to_ascii_lowercase())
}

/// FCM registration tokens are URL-safe-ish ASCII, about 160 characters today.
pub fn fcm_token(t: &str) -> Option<String> {
    ((32..=4096).contains(&t.len())
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b)))
    .then(|| t.to_string())
}

/// Registrations of this user whose app session is still valid (right user, app scope, not expired).
pub async fn live_targets(s: &AppState, user_id: &str) -> Vec<Target> {
    sqlx::query_as(
        "SELECT d.platform, d.token, d.user_id, d.session_hash, d.registration_id FROM devices d \
         JOIN sessions se ON se.token_hash=d.session_hash AND se.user_id=d.user_id \
         WHERE d.user_id=? AND se.scope='app' AND (se.expires_at IS NULL OR se.expires_at>?) \
         ORDER BY d.created_at, d.token",
    )
    .bind(user_id)
    .bind(now())
    .fetch_all(&s.db)
    .await
    .unwrap_or_default()
}

/// Removes exactly this registration (same platform, token, user, session and registration id). A token that was
/// rebound to another session or account, or registered again (even by the same session), since the send started
/// has a new registration id and is not touched.
pub async fn forget(s: &AppState, t: &Target) {
    let _ = sqlx::query(
        "DELETE FROM devices WHERE platform=? AND token=? AND user_id=? AND session_hash=? AND registration_id=?",
    )
    .bind(&t.platform)
    .bind(&t.token)
    .bind(&t.user_id)
    .bind(&t.session_hash)
    .bind(&t.registration_id)
    .execute(&s.db)
    .await;
}

/// Fire-and-forget: finds the live devices and sends to APNs and FCM at the same time. `detail` is the APNs text
/// used only when the operator turned `detailed` on; FCM never gets it.
fn notify(
    s: &AppState,
    user_id: &str,
    category: &'static str,
    route: (&'static str, String),
    detail: (String, String),
) {
    if s.cfg.apns.is_none() && s.cfg.fcm.is_none() {
        return;
    }
    let (s, user_id) = (s.clone(), user_id.to_string());
    tokio::spawn(async move {
        let (apns_targets, fcm_targets): (Vec<Target>, Vec<Target>) = live_targets(&s, &user_id)
            .await
            .into_iter()
            .partition(|t| t.platform == "apns");
        let apns_send = async {
            if let Some(cfg) = &s.cfg.apns {
                let payload = crate::apns::alert_payload(
                    cfg,
                    category,
                    &detail.0,
                    &detail.1,
                    (route.0, route.1.as_str()),
                );
                crate::apns::deliver(&s, cfg, &apns_targets, &payload).await;
            }
        };
        let fcm_send = async {
            if let Some(cfg) = &s.cfg.fcm {
                crate::fcm::deliver(&s, cfg, &fcm_targets, category, (route.0, route.1.as_str()))
                    .await;
            }
        };
        tokio::join!(apns_send, fcm_send);
    });
}

pub async fn request_created(s: &AppState, id: &str) {
    if s.cfg.apns.is_none() && s.cfg.fcm.is_none() {
        return;
    }
    if let Ok(Some(r)) = request_row(s, id).await {
        let text = request_text(
            &r.grant_kind,
            r.app_name(),
            &r.vendor,
            &r.model,
            usd(r.estimated_micro),
        );
        notify(
            s,
            &r.user_id,
            "KEYALA_REQUEST",
            ("request_id", r.id.clone()),
            text,
        );
    }
}

/// APNs text for a new request when `detailed` is on. Agent requests stay generic even then: the lock screen must
/// never show an agent's model, cost or target (docs/keyala-for-agents.md §15).
fn request_text(
    kind: &str,
    app: &str,
    vendor: &str,
    model: &str,
    est_usd: f64,
) -> (String, String) {
    if kind == "agent" {
        return (GENERIC_TITLE.into(), GENERIC_BODY.into());
    }
    (
        format!("{app} wants to use your {vendor} key"),
        format!("{model} - est. ${est_usd:.2}"),
    )
}

pub async fn spend_alert(s: &AppState, grant_id: &str) {
    if s.cfg.apns.is_none() && s.cfg.fcm.is_none() {
        return;
    }
    if let Ok(Some(g)) = sqlx::query_as::<_, GrantRow>(&format!("{GRANT_SELECT} WHERE g.id=?"))
        .bind(grant_id)
        .fetch_optional(&s.db)
        .await
    {
        let title = format!("{} passed your daily spend alert", g.app_name_str());
        notify(
            s,
            &g.user_id,
            "KEYALA_ALERT",
            ("grant_id", g.id.clone()),
            (title, "Daily spend alert reached".into()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_request_text_is_generic() {
        let agent = request_text("agent", "Claude Code", "gemini", "gemini-3.6-flash", 0.07);
        assert_eq!(agent, (GENERIC_TITLE.to_string(), GENERIC_BODY.to_string()));
        let app = request_text("app", "Story Studio", "openai", "gpt-5", 0.42);
        assert_eq!(app.0, "Story Studio wants to use your openai key");
        assert_eq!(app.1, "gpt-5 - est. $0.42");
    }

    #[test]
    fn token_shapes() {
        let hex = "AB".repeat(32);
        assert_eq!(apns_token(&hex), Some(hex.to_lowercase()));
        let bad_apns = [
            "".to_string(),
            "abc".into(),
            "zz".repeat(32),
            "ab".repeat(101),
            "ab cd".repeat(10),
        ];
        for bad in &bad_apns {
            assert_eq!(apns_token(bad), None, "{bad}");
        }
        let fcm = format!("fcm-token:{}", "A".repeat(150));
        assert_eq!(fcm_token(&fcm), Some(fcm.clone()));
        let bad_fcm = [
            "".to_string(),
            "short".into(),
            "a".repeat(4097),
            format!("{fcm} "),
            format!("{fcm}\""),
        ];
        for bad in &bad_fcm {
            assert_eq!(fcm_token(bad), None, "{bad}");
        }
    }
}
