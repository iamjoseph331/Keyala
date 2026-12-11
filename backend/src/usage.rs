//! `GET /v1/me/usage`: what the user's own keys were used for through Keyala, by UTC day.
//! Integer micro-USD is the truth. Cost is the sum of `actual_micro` of completed calls that reported usage and is
//! NULL when there is none: never 0 for "unknown", never an estimate. Coupon-funded calls are not the user's money
//! and are left out. Text-to-speech calls are priced from their input characters (`computed_micro`): that sum is a
//! separate `computed_*` figure, never added to `cost_*`, so an estimate is never shown as reported usage. Only Keyala's own records are used (`source: keyala`); nothing is read from a provider.
use crate::routes::not_found;
use crate::*;
use axum::extract::{Query, State};
use chrono::{Datelike, NaiveDate};

pub fn parse_date(v: &str) -> R<NaiveDate> {
    NaiveDate::parse_from_str(v, "%Y-%m-%d")
        .ok()
        .filter(|d| d.to_string() == v)
        .ok_or_else(|| bad("dates must look like 2026-12-31"))
}

/// `from`..`to` (exclusive, UTC): 1 to 366 days, ending no later than tomorrow.
pub fn parse_period(q: &HashMap<String, String>) -> R<(NaiveDate, NaiveDate)> {
    let get = |k: &str| q.get(k).ok_or_else(|| bad(format!("{k} is required")));
    period_of(get("from")?, get("to")?)
}
pub fn period_of(from: &str, to: &str) -> R<(NaiveDate, NaiveDate)> {
    let (from, to) = (parse_date(from)?, parse_date(to)?);
    let days = (to - from).num_days();
    if !(1..=366).contains(&days) {
        return Err(bad("the period must be 1 to 366 days (to is exclusive)"));
    }
    if to > chrono::Utc::now().date_naive() + chrono::Duration::days(1) {
        return Err(bad("to cannot be later than tomorrow (UTC)"));
    }
    Ok((from, to))
}

/// Which requests count. Everything is scoped to the caller first; a key, app or project that belongs to someone
/// else simply matches nothing.
#[derive(Default, Clone)]
pub struct Filter {
    pub user: String,
    pub from: String,
    pub to: String,
    pub vendor: Option<String>,
    pub key_id: Option<String>,
    pub app_id: Option<String>,
    pub project: Option<String>,
    pub app_ids: Option<Vec<String>>,
    /// statement rows: only calls with a final outcome
    pub final_only: bool,
}

pub const BILLED: &str = "COALESCE(r.billing_vendor, r.vendor)";
pub const FROM: &str =
    "FROM requests r JOIN apps a ON a.id=r.app_id LEFT JOIN keys k ON k.id=r.key_id";

impl Filter {
    pub fn new(user: &str, from: NaiveDate, to: NaiveDate) -> Filter {
        Filter {
            user: user.into(),
            from: format!("{from}T00:00:00.000Z"),
            to: format!("{to}T00:00:00.000Z"),
            ..Default::default()
        }
    }
    /// WHERE clause and its binds, in order.
    pub fn sql(&self) -> (String, Vec<String>) {
        let mut w = String::from(
            "WHERE r.user_id=? AND r.coupon_id IS NULL AND r.created_at>=? AND r.created_at<?",
        );
        let mut b = vec![self.user.clone(), self.from.clone(), self.to.clone()];
        let mut eq = |col: &str, v: &Option<String>| {
            if let Some(v) = v {
                w.push_str(&format!(" AND {col}=?"));
                b.push(v.clone());
            }
        };
        eq(BILLED, &self.vendor);
        eq("r.key_id", &self.key_id);
        eq("r.app_id", &self.app_id);
        eq("k.project", &self.project);
        if self.final_only {
            w.push_str(" AND r.status IN ('completed','failed','denied','expired','uncertain')");
        }
        if let Some(ids) = &self.app_ids {
            w.push_str(&format!(
                " AND r.app_id IN ({})",
                vec!["?"; ids.len().max(1)].join(",")
            ));
            b.extend(ids.iter().cloned());
            if ids.is_empty() {
                b.push(String::new());
            }
        }
        (w, b)
    }
}

pub const STATS: &str = "COUNT(*) AS requests, \
    COALESCE(SUM(r.status='completed'),0) AS completed, COALESCE(SUM(r.status='failed'),0) AS failed, \
    COALESCE(SUM(r.status='denied'),0) AS denied, COALESCE(SUM(r.status='expired'),0) AS expired, \
    COALESCE(SUM(r.status='uncertain'),0) AS uncertain, \
    COALESCE(SUM(r.status IN ('pending','approved','sending')),0) AS pending, \
    COALESCE(SUM(r.status='completed' AND r.actual_micro IS NULL),0) AS unmetered, \
    SUM(CASE WHEN r.status='completed' THEN r.actual_micro END) AS cost_micro, \
    SUM(CASE WHEN r.status='completed' THEN r.computed_micro END) AS computed_micro, \
    SUM(r.input_tokens) AS input_tokens, SUM(r.output_tokens) AS output_tokens";

#[derive(sqlx::FromRow, Default)]
pub struct Stats {
    requests: i64,
    completed: i64,
    failed: i64,
    denied: i64,
    expired: i64,
    uncertain: i64,
    pending: i64,
    unmetered: i64,
    cost_micro: Option<i64>,
    /// computed from input (TTS), separate from `cost_micro`; NULL = none in this bucket
    computed_micro: Option<i64>,
    /// NULL = no call in this bucket reported tokens (unknown); a reported 0 stays 0
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
}
impl Stats {
    fn json(&self, date: Option<&str>) -> Value {
        let mut v = json!({"requests": self.requests, "completed": self.completed, "failed": self.failed,
            "denied": self.denied, "expired": self.expired, "uncertain": self.uncertain, "pending": self.pending,
            "unmetered": self.unmetered, "cost_micro": self.cost_micro, "cost_usd": self.cost_micro.map(usd),
            "computed_micro": self.computed_micro, "computed_usd": self.computed_micro.map(usd),
            "input_tokens": self.input_tokens, "output_tokens": self.output_tokens});
        if let Some(d) = date {
            v["date"] = d.into();
        }
        v
    }
}

/// Sum of two optional amounts: unknown only when both are unknown.
fn add_known(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (None, None) => None,
        (x, y) => Some(x.unwrap_or(0) + y.unwrap_or(0)),
    }
}

#[derive(sqlx::FromRow)]
struct Day {
    d: String,
    #[sqlx(flatten)]
    st: Stats,
}
#[derive(sqlx::FromRow)]
struct GroupDay {
    gid: Option<String>,
    label: Option<String>,
    gvendor: Option<String>,
    d: String,
    #[sqlx(flatten)]
    st: Stats,
}

async fn fetch<T: for<'r> sqlx::FromRow<'r, sqlx::sqlite::SqliteRow> + Send + Unpin>(
    c: &mut SqliteConnection,
    sql: &str,
    binds: &[String],
) -> R<Vec<T>> {
    let mut q = sqlx::query_as::<_, T>(sql);
    for b in binds {
        q = q.bind(b);
    }
    Ok(q.fetch_all(&mut *c).await?)
}

/// An optional filter value of at most `max` Unicode characters (not bytes: a project is 60 characters, as on keys).
fn opt(q: &HashMap<String, String>, k: &str, max: usize) -> R<Option<String>> {
    match q.get(k) {
        None => Ok(None),
        Some(v)
            if !v.is_empty() && v.chars().count() <= max && !v.chars().any(char::is_control) =>
        {
            Ok(Some(v.clone()))
        }
        Some(_) => Err(bad(format!("{k} is not valid"))),
    }
}

pub async fn usage(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    let (from, to) = parse_period(&q)?;
    if q.get("bucket").is_some_and(|b| b != "day") {
        return Err(bad("bucket must be day"));
    }
    let group_by = opt(&q, "group_by", 100)?;
    // (group id, group label, group vendor) expressions
    let g: Option<(&str, &str, &str)> = match group_by.as_deref() {
        None => None,
        Some("vendor") => Some((BILLED, BILLED, BILLED)),
        Some("key") => Some(("r.key_id", "k.name", "k.vendor")),
        Some("app") => Some(("r.app_id", "a.name", "NULL")),
        Some("model") => Some(("r.model", "r.model", "NULL")),
        Some(_) => return Err(bad("group_by must be vendor, key, app or model")),
    };
    let mut f = Filter::new(&u, from, to);
    f.vendor = opt(&q, "vendor", 100)?;
    if let Some(v) = &f.vendor {
        crate::routes::vendor_ok(v)?;
    }
    f.key_id = opt(&q, "key_id", 100)?;
    f.app_id = opt(&q, "app_id", 100)?;
    f.project = opt(&q, "project", 60)?;
    let (w, binds) = f.sql();

    // every read below sees one snapshot, so totals, unattributed, days and groups always add up
    let mut tx = s.db.begin().await?;
    let totals = fetch::<Stats>(&mut tx, &format!("SELECT {STATS} {FROM} {w}"), &binds)
        .await?
        .pop()
        .unwrap_or_default();
    let unattributed = fetch::<Stats>(
        &mut tx,
        &format!("SELECT {STATS} {FROM} {w} AND r.key_id IS NULL"),
        &binds,
    )
    .await?
    .pop()
    .unwrap_or_default();
    let days: Vec<Day> = fetch(
        &mut tx,
        &format!("SELECT substr(r.created_at,1,10) AS d, {STATS} {FROM} {w} GROUP BY d"),
        &binds,
    )
    .await?;
    let by_day: HashMap<String, Stats> = days.into_iter().map(|d| (d.d, d.st)).collect();
    let dates: Vec<String> = (0..(to - from).num_days())
        .map(|i| (from + chrono::Duration::days(i)).to_string())
        .collect();
    let series: Vec<Value> = dates
        .iter()
        .map(|d| {
            by_day
                .get(d)
                .map_or_else(|| Stats::default().json(Some(d)), |s| s.json(Some(d)))
        })
        .collect();

    let mut groups: Vec<Value> = vec![];
    if let Some((gid, label, gv)) = g {
        // a key group never holds unattributed calls (they are reported as `unattributed`)
        let extra = if group_by.as_deref() == Some("key") {
            " AND r.key_id IS NOT NULL"
        } else {
            ""
        };
        let rows: Vec<GroupDay> = fetch(
            &mut tx,
            &format!("SELECT {gid} AS gid, {label} AS label, {gv} AS gvendor, substr(r.created_at,1,10) AS d, {STATS} {FROM} {w}{extra} GROUP BY 1, 2, 3, 4"),
            &binds,
        )
        .await?;
        #[derive(Default)]
        struct G {
            label: String,
            vendor: Option<String>,
            days: HashMap<String, Stats>,
            tot: Stats,
        }
        let mut order: Vec<Option<String>> = vec![];
        let mut m: HashMap<Option<String>, G> = HashMap::new();
        for r in rows {
            let e = m.entry(r.gid.clone()).or_insert_with(|| {
                order.push(r.gid.clone());
                G {
                    label: r.label.clone().unwrap_or_default(),
                    vendor: r.gvendor.clone(),
                    ..Default::default()
                }
            });
            let t = &mut e.tot;
            let a = &r.st;
            t.requests += a.requests;
            t.completed += a.completed;
            t.failed += a.failed;
            t.denied += a.denied;
            t.expired += a.expired;
            t.uncertain += a.uncertain;
            t.pending += a.pending;
            t.unmetered += a.unmetered;
            t.cost_micro = add_known(t.cost_micro, a.cost_micro);
            t.computed_micro = add_known(t.computed_micro, a.computed_micro);
            t.input_tokens = add_known(t.input_tokens, a.input_tokens);
            t.output_tokens = add_known(t.output_tokens, a.output_tokens);
            e.days.insert(r.d, r.st);
        }
        let mut gs: Vec<(Option<String>, G)> = order
            .into_iter()
            .filter_map(|k| m.remove_entry(&k))
            .collect();
        gs.sort_by(|a, b| {
            // cost desc with unknown last, then requests desc, then id
            b.1.tot
                .cost_micro
                .is_some()
                .cmp(&a.1.tot.cost_micro.is_some())
                .then(b.1.tot.cost_micro.cmp(&a.1.tot.cost_micro))
                .then(b.1.tot.requests.cmp(&a.1.tot.requests))
                .then(a.0.cmp(&b.0))
        });
        for (id, g) in gs {
            let label = if group_by.as_deref() == Some("vendor") {
                crate::keys::provider_name(&g.label).to_string()
            } else {
                g.label
            };
            groups.push(json!({"id": id, "label": label, "vendor": g.vendor, "totals": g.tot.json(None),
                "series": dates.iter().map(|d| g.days.get(d).map_or_else(|| Stats::default().json(Some(d)), |s| s.json(Some(d)))).collect::<Vec<_>>()}));
        }
    }
    Ok(Json(json!({
        "period": {"from": from.to_string(), "to": to.to_string(), "timezone": "UTC"},
        "generated_at": now(), "source": "keyala", "bucket": "day", "group_by": group_by,
        "totals": totals.json(None), "series": series, "groups": groups, "unattributed": unattributed.json(None),
    })))
}

/// `YYYY-MM` of a UTC date, for statement numbers.
pub fn ym(d: chrono::DateTime<chrono::Utc>) -> String {
    format!("{:04}-{:02}", d.year(), d.month())
}

/// Resolves a statement scope to filter fields, or 404 when the id is not the caller's. Returns the label.
pub async fn apply_scope(
    s: &AppState,
    f: &mut Filter,
    kind: &str,
    id: Option<&str>,
) -> R<Option<String>> {
    let need = || id.ok_or_else(|| bad("scope.id is required for this scope type"));
    match kind {
        "all" => {
            if id.is_some() {
                return Err(bad("scope.id must be null for type all"));
            }
            Ok(None)
        }
        "vendor" => {
            let v = need()?;
            crate::routes::vendor_ok(v)?;
            f.vendor = Some(v.into());
            Ok(Some(crate::keys::provider_name(v).into()))
        }
        "project" => {
            let p = need()?;
            let ok: Option<i64> =
                sqlx::query_scalar("SELECT 1 FROM keys WHERE user_id=? AND project=? LIMIT 1")
                    .bind(&f.user)
                    .bind(p)
                    .fetch_optional(&s.db)
                    .await?;
            ok.ok_or_else(|| not_found("project"))?;
            f.project = Some(p.into());
            Ok(Some(p.into()))
        }
        "key" => {
            let k = need()?;
            let name: Option<(String, String)> =
                sqlx::query_as("SELECT name, status FROM keys WHERE user_id=? AND id=?")
                    .bind(&f.user)
                    .bind(k)
                    .fetch_optional(&s.db)
                    .await?;
            let (name, status) = name.ok_or_else(|| not_found("key"))?;
            f.key_id = Some(k.into());
            Ok(Some(if status == "removed" {
                format!("{name} (removed)")
            } else {
                name
            }))
        }
        "app" => {
            let a = need()?;
            let name: Option<String> = sqlx::query_scalar("SELECT a.name FROM apps a WHERE a.id=? AND EXISTS (SELECT 1 FROM requests r WHERE r.app_id=a.id AND r.user_id=?)")
                .bind(a).bind(&f.user).fetch_optional(&s.db).await?;
            let name = name.ok_or_else(|| not_found("app"))?;
            f.app_id = Some(a.into());
            Ok(Some(name))
        }
        _ => Err(bad("scope.type must be all, vendor, project, key or app")),
    }
}

/// `GET /v1/me/inbox-summary`: how many of the caller's requests wait for approval right now (pending and not
/// yet expired at `as_of`, coupon-funded included, any provider). One count, no content.
pub async fn inbox_summary(State(s): State<AppState>, h: HeaderMap) -> R<Json<Value>> {
    let u = auth_level(&s, &h, ACT).await?;
    let as_of = now();
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM requests WHERE user_id=? AND status='pending' AND expires_at>?",
    )
    .bind(&u)
    .bind(&as_of)
    .fetch_one(&s.db)
    .await?;
    Ok(Json(json!({"pending_count": n, "as_of": as_of})))
}
