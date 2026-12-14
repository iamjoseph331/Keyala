//! Counters and the estimate log (Logs design §7, docs/keyala-for-agents.md §12). Both hold metadata from fixed
//! lists only: server error types, registry model ids, numbers. Nothing a caller wrote is stored. Best effort:
//! a failed write here never fails the call it describes.
use crate::*;

/// Counters are a rolling 30 days; the estimate log is kept 13 months.
pub const COUNTER_DAYS: i64 = 30;

/// Refusals that mean "this call could not be priced or was priced too high": they also go to the estimate log.
const ESTIMATE_REASONS: &[&str] = &[
    "model_not_allowed",
    "model_not_priced",
    "model_not_routable",
    "cost_over_limit",
    "cost_not_estimable",
];

/// Adds one to this hour's counter. `user`/`grant` only once the grant token was verified.
#[allow(clippy::too_many_arguments)]
pub async fn count(
    s: &AppState,
    user: Option<&str>,
    grant: Option<&str>,
    kind: &str,
    reason: &str,
    vendor: &str,
    model: Option<&str>,
    bytes: i64,
) {
    let hour = &now()[..13];
    let _ = sqlx::query(
        "INSERT INTO counters (hour,user_id,grant_id,kind,reason,vendor,model,n,bytes) VALUES (?,?,?,?,?,?,?,1,?) \
         ON CONFLICT (hour,grant_id,kind,reason,vendor,model) DO UPDATE SET n=n+1, bytes=bytes+excluded.bytes",
    )
    .bind(hour)
    .bind(user)
    .bind(grant.unwrap_or(""))
    .bind(kind)
    .bind(reason)
    .bind(vendor)
    .bind(model.unwrap_or(""))
    .bind(bytes)
    .execute(&s.db)
    .await;
}

/// The registry id of the model named in a request body, or None. Never the caller's string itself.
pub fn registry_model(vendor: &str, body: &[u8]) -> Option<&'static str> {
    let v: Value = serde_json::from_slice(body).ok()?;
    pricing::lookup(vendor, v["model"].as_str()?).map(|m| m.name)
}

/// What a refused proxy call leaves behind: one counter, plus an estimate-log row for pricing refusals.
pub struct Refusal<'a> {
    pub user: Option<&'a str>,
    pub grant: Option<&'a str>,
    pub vendor: &'a str,
    pub endpoint: &'a str,
    pub body: &'a [u8],
    /// (input token ceiling, output token ceiling, estimate) when the call got that far
    pub est: Option<(i64, i64, i64)>,
}

pub async fn refused(s: &AppState, r: Refusal<'_>, reason: &'static str) {
    let model = registry_model(r.vendor, r.body);
    let bytes = r.body.len() as i64;
    count(
        s, r.user, r.grant, "rejected", reason, r.vendor, model, bytes,
    )
    .await;
    if r.vendor != "elevenlabs" && ESTIMATE_REASONS.contains(&reason) {
        let (ein, eout, emicro) = r
            .est
            .map_or((None, None, None), |(a, b, c)| (Some(a), Some(b), Some(c)));
        let _ = sqlx::query("INSERT INTO estimate_log (day_utc,vendor,model,endpoint,input_bytes,est_input_tokens,est_output_tokens,est_micro,outcome,reason_code,price_version) VALUES (?,?,?,?,?,?,?,?,'rejected',?,?)")
            .bind(&now()[..10]).bind(r.vendor).bind(model).bind(r.endpoint).bind(bytes)
            .bind(ein).bind(eout).bind(emicro).bind(reason).bind(pricing::price_version())
            .execute(&s.db).await;
    }
}

fn deviation_ppm(actual: i64, estimate: i64) -> Option<i64> {
    if estimate <= 0 {
        return None;
    }
    let estimate = i128::from(estimate);
    i64::try_from((i128::from(actual) - estimate) * 1_000_000 / estimate).ok()
}

#[test]
fn signed_deviation_handles_limits() {
    assert_eq!(deviation_ppm(2, 3), Some(-333_333));
    assert_eq!(deviation_ppm(4, 3), Some(333_333));
    assert_eq!(deviation_ppm(0, 0), None);
    assert_eq!(deviation_ppm(0, i64::MAX), Some(-1_000_000));
    assert_eq!(deviation_ppm(i64::MAX, 1), None);
}

/// One finished token call: estimate against reported usage. `outcome` is completed | unmetered | uncertain.
#[allow(clippy::too_many_arguments)]
pub async fn estimate_done(
    s: &AppState,
    vendor: &str,
    model: &str,
    endpoint: &str,
    input_bytes: i64,
    est: (Option<i64>, Option<i64>, i64),
    actual: (Option<i64>, Option<i64>, Option<i64>),
    uncertain: Option<&'static str>,
    price_version: &str,
) {
    let model = pricing::lookup(vendor, model).map(|m| m.name);
    let deviation = actual.2.and_then(|a| deviation_ppm(a, est.2));
    let (outcome, reason) = match (uncertain, actual.2) {
        (Some(reason), _) => ("uncertain", Some(reason)),
        (None, None) => ("unmetered", Some("usage_missing")),
        (None, Some(_)) => ("completed", None),
    };
    let _ = sqlx::query("INSERT INTO estimate_log (day_utc,vendor,model,endpoint,input_bytes,est_input_tokens,est_output_tokens,est_micro,actual_input_tokens,actual_output_tokens,actual_micro,deviation_ppm,outcome,reason_code,price_version) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&now()[..10]).bind(vendor).bind(model).bind(endpoint).bind(input_bytes)
        .bind(est.0).bind(est.1).bind(est.2).bind(actual.0).bind(actual.1).bind(actual.2)
        .bind(deviation).bind(outcome).bind(reason).bind(price_version)
        .execute(&s.db).await;
}

pub async fn sweep(s: &AppState) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM counters WHERE hour < ?")
        .bind(&after(-COUNTER_DAYS * 86_400)[..13])
        .execute(&s.db)
        .await?;
    sqlx::query("DELETE FROM estimate_log WHERE day_utc < ?")
        .bind((chrono::Utc::now().date_naive() - chrono::Months::new(13)).to_string())
        .execute(&s.db)
        .await?;
    Ok(())
}

/// Per grant of this user: calls refused before a request existed, over the last 30 days (or since the grant was
/// created, if later). Every live grant gets an entry, so a missing entry never reads as zero.
pub async fn blocked_30d(
    s: &AppState,
    user: &str,
) -> Result<HashMap<String, (i64, Map<String, Value>)>, sqlx::Error> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT grant_id, reason, SUM(n) FROM counters WHERE user_id=? AND kind='rejected' AND hour>=? GROUP BY grant_id, reason",
    )
    .bind(user)
    .bind(&after(-COUNTER_DAYS * 86_400)[..13])
    .fetch_all(&s.db)
    .await?;
    let mut out: HashMap<String, (i64, Map<String, Value>)> = HashMap::new();
    for (g, reason, n) in rows {
        let e = out.entry(g).or_default();
        e.0 += n;
        e.1.insert(reason, n.into());
    }
    Ok(out)
}
