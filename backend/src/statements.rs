//! Manual usage statements (KEYALA-28): a PDF (and optionally a CSV) of what the user's own keys were used for
//! through Keyala in a UTC period, generated on demand and kept for 90 days.
//!
//! Everything is frozen at generation: the scope, the apps the user picked, every label, the integer micro-USD rows
//! and totals, the price version. Later renames or removals change nothing. Only the selected apps are ever read
//! into a statement, so an app the user did not pick never appears with a name or an amount. Cost is the sum of
//! `actual_micro` of completed calls that reported usage; unmetered and uncertain calls are counted, never priced.
//! Text-to-speech calls have a price computed from their input characters (`computed_micro`): shown on its own line
//! and CSV column, never added to the total.
//! This is a statement of Keyala's records, not a receipt or a tax invoice, and it says so.
//!
//! The PDF is rendered by Typst (pinned 0.15.1, a subprocess) from a fixed template that only lays out text this
//! module already localized; user text reaches Typst as data, never as markup. Content is sealed with the user's
//! data key. The canonical CSV is always built (its SHA-256 is printed in the PDF) but stored only when asked for.
use crate::routes::not_found;
use crate::usage::{apply_scope, period_of, Filter, BILLED, FROM};
use crate::*;
use axum::{
    extract::{Path, Query, State},
    http::header,
};
use chrono::{NaiveDate, Utc};

const TTL_DAYS: i64 = 90;
const MAX_STORED: i64 = 50;
const MAX_LINES: usize = 20_000;
const TEMPLATE: &str = include_str!("statement.typ");
const PDF_TIMEOUT: Duration = Duration::from_secs(60);

// ---------- shared: the lines a statement is made of ----------

/// One row of a statement (a group of calls, or a single call for `request` granularity).
#[derive(sqlx::FromRow, Clone)]
struct Line {
    d: Option<String>,
    request_id: Option<String>,
    created: Option<String>,
    st: Option<String>,
    key_id: Option<String>,
    kname: Option<String>,
    klast4: Option<String>,
    kstatus: Option<String>,
    kproject: Option<String>,
    provider: String,
    app_id: String,
    app_name: String,
    model_name: String,
    requests: i64,
    metered: i64,
    unmetered: i64,
    uncertain: i64,
    failed: i64,
    denied: i64,
    expired: i64,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    cost: Option<i64>,
    computed: Option<i64>,
}

const LINE_AGG: &str = "COUNT(*) AS requests, \
    COALESCE(SUM(r.status='completed' AND r.actual_micro IS NOT NULL),0) AS metered, \
    COALESCE(SUM(r.status='completed' AND r.actual_micro IS NULL),0) AS unmetered, \
    COALESCE(SUM(r.status='uncertain'),0) AS uncertain, COALESCE(SUM(r.status='failed'),0) AS failed, \
    COALESCE(SUM(r.status='denied'),0) AS denied, COALESCE(SUM(r.status='expired'),0) AS expired, \
    SUM(r.input_tokens) AS input_tokens, SUM(r.output_tokens) AS output_tokens, \
    SUM(CASE WHEN r.status='completed' THEN r.actual_micro END) AS cost, \
    SUM(CASE WHEN r.status='completed' THEN r.computed_micro END) AS computed";

fn lines_sql(granularity: &str, w: &str) -> String {
    let (day, req) = match granularity {
        "day" => ("substr(r.created_at,1,10)", "NULL"),
        _ => ("NULL", "NULL"),
    };
    let (rid, created, st) = if granularity == "request" {
        ("r.id", "r.created_at", "r.status")
    } else {
        (req, req, req)
    };
    let (group, order) = match granularity {
        "request" => ("r.id".to_string(), "r.created_at, r.id".to_string()),
        g => {
            let base = format!("r.key_id, {BILLED}, r.app_id, r.model");
            let ord =
                "provider, COALESCE(k.name,''), COALESCE(r.key_id,''), a.name, r.app_id, r.model";
            if g == "day" {
                (
                    format!("substr(r.created_at,1,10), {base}"),
                    format!("substr(r.created_at,1,10), {ord}"),
                )
            } else {
                (base, ord.to_string())
            }
        }
    };
    format!(
        "SELECT {day} AS d, {rid} AS request_id, {created} AS created, {st} AS st, r.key_id AS key_id, k.name AS kname, \
         k.last4 AS klast4, k.status AS kstatus, k.project AS kproject, {BILLED} AS provider, r.app_id AS app_id, \
         a.name AS app_name, r.model AS model_name, {LINE_AGG} {FROM} {w} GROUP BY {group} ORDER BY {order} LIMIT {}",
        MAX_LINES + 1
    )
}

async fn fetch_lines(s: &AppState, f: &Filter, granularity: &str) -> R<Vec<Line>> {
    let (w, binds) = f.sql();
    let sql = lines_sql(granularity, &w);
    let mut q = sqlx::query_as::<_, Line>(&sql);
    for b in &binds {
        q = q.bind(b);
    }
    Ok(q.fetch_all(&s.db).await?)
}

/// `1234567` -> `1.234567`: integer micro-USD as USD with six decimals, no floating point.
fn usd6(micro: i64) -> String {
    format!("{}.{:06}", micro / 1_000_000, micro % 1_000_000)
}

/// Integer micro-USD rounded half up to whole cents, as `12.35`: no floating point anywhere.
fn usd2(micro: i64) -> String {
    let cents = (micro + 5_000) / 10_000;
    format!("{}.{:02}", cents / 100, cents % 100)
}

fn key_label(l: &Line, t: &Tr) -> String {
    match (&l.key_id, &l.kname) {
        (Some(_), Some(n)) if l.kstatus.as_deref() == Some("removed") => {
            format!("{n} ({})", t.key_removed)
        }
        (Some(_), Some(n)) => n.clone(),
        _ => t.key_unknown.to_string(),
    }
}

// ---------- the canonical CSV ----------

/// RFC 4180 field. Text that starts like a spreadsheet formula (`= + - @`, tab, CR) gets a leading `'`.
fn csv_text(v: &str) -> String {
    let guarded = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    csv_raw(&guarded)
}
/// A field that is a number, a date or a server-made id: quoted only when it has to be.
fn csv_raw(v: &str) -> String {
    if v.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

struct Frozen<'a> {
    number: &'a str,
    from: NaiveDate,
    to: NaiveDate,
    scope: String,
    price: &'a str,
    granularity: &'a str,
}

fn csv_bytes(z: &Frozen, lines: &[Line]) -> Vec<u8> {
    let en = tr("en");
    let mut head: Vec<&str> = vec!["statement_no", "period_start_utc", "period_end_utc"];
    match z.granularity {
        "day" => head.push("date_utc"),
        "request" => head.extend(["date_utc", "request_id", "created_at_utc", "status"]),
        _ => {}
    }
    head.extend([
        "provider",
        "account_scope",
        "project",
        "key_id",
        "key_name",
        "key_last4",
        "app_id",
        "app",
        "model",
        "requests",
        "metered_requests",
        "unmetered_requests",
        "uncertain_requests",
        "input_tokens",
        "output_tokens",
        "cost_usd_calculated",
        "cost_usd_computed_from_input",
        "price_table",
        "source",
    ]);
    let mut out = String::from('\u{feff}');
    out.push_str(&head.join(","));
    out.push_str("\r\n");
    let n = |v: Option<i64>| v.map(|v| v.to_string()).unwrap_or_default();
    for l in lines {
        let mut c: Vec<String> = vec![csv_raw(z.number), z.from.to_string(), z.to.to_string()];
        match z.granularity {
            "day" => c.push(csv_raw(l.d.as_deref().unwrap_or(""))),
            "request" => {
                let created = l.created.as_deref().unwrap_or("");
                c.push(csv_raw(created.get(..10).unwrap_or("")));
                c.push(csv_raw(l.request_id.as_deref().unwrap_or("")));
                c.push(csv_raw(created));
                c.push(csv_raw(l.st.as_deref().unwrap_or("")));
            }
            _ => {}
        }
        c.extend([
            csv_raw(&l.provider),
            csv_text(&z.scope),
            csv_text(l.kproject.as_deref().unwrap_or("")),
            csv_raw(l.key_id.as_deref().unwrap_or("")),
            csv_text(&key_label(l, en)),
            csv_text(l.klast4.as_deref().unwrap_or("")),
            csv_raw(&l.app_id),
            csv_text(&l.app_name),
            csv_text(&l.model_name),
            l.requests.to_string(),
            l.metered.to_string(),
            l.unmetered.to_string(),
            l.uncertain.to_string(),
            n(l.input_tokens),
            n(l.output_tokens),
            l.cost.map(usd6).unwrap_or_default(),
            l.computed.map(usd6).unwrap_or_default(),
            csv_raw(z.price),
            "keyala".into(),
        ]);
        out.push_str(&c.join(","));
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

// ---------- the PDF ----------

/// Statement text per language. Chosen by the user (`en`, `zh-Hant`, `ja`); never anything the user typed.
struct Tr {
    lang: &'static str,
    region: Option<&'static str>,
    fonts: [&'static str; 4],
    title: &'static str,
    number: &'static str,
    issued: &'static str,
    period: &'static str,
    scope: &'static str,
    apps: &'static str,
    detail: &'static str,
    label: &'static str,
    scope_all: &'static str,
    scope_vendor: &'static str,
    scope_project: &'static str,
    scope_key: &'static str,
    scope_app: &'static str,
    gran: [&'static str; 3],
    provisional: &'static str,
    summary: &'static str,
    requests: &'static str,
    metered: &'static str,
    unmetered: &'static str,
    uncertain: &'static str,
    failed: &'static str,
    denied: &'static str,
    expired: &'static str,
    total: &'static str,
    computed: &'static str,
    fee: &'static str,
    notes: &'static str,
    note_kind: &'static str,
    note_round: &'static str,
    note_hist: &'static str,
    note_source: &'static str,
    note_unpriced: &'static str,
    note_utc: &'static str,
    detail_title: &'static str,
    hash_title: &'static str,
    hash_note: &'static str,
    footer: &'static str,
    cols: [&'static str; 14],
    statuses: [&'static str; 5],
    key_unknown: &'static str,
    key_removed: &'static str,
}

const FONTS_EN: [&str; 4] = [
    "Libertinus Serif",
    "Noto Sans CJK JP",
    "Noto Sans CJK TC",
    "Noto Sans CJK SC",
];
const FONTS_TC: [&str; 4] = [
    "Noto Sans CJK TC",
    "Libertinus Serif",
    "Noto Sans CJK JP",
    "Noto Sans CJK SC",
];
const FONTS_JA: [&str; 4] = [
    "Noto Sans CJK JP",
    "Libertinus Serif",
    "Noto Sans CJK TC",
    "Noto Sans CJK SC",
];

static EN: Tr = Tr {
    lang: "en", region: None, fonts: FONTS_EN,
    title: "Usage statement", number: "Statement no.", issued: "Issued (UTC)", period: "Period (UTC)",
    scope: "Scope", apps: "Apps included", detail: "Detail level", label: "Label",
    scope_all: "All keys and providers", scope_vendor: "Provider", scope_project: "Project", scope_key: "Key", scope_app: "App",
    gran: ["By key, app and model", "By day, key, app and model", "Every request"],
    provisional: "Provisional: this period includes a day that has not finished. Calls made later in it are not in this statement.",
    summary: "Summary", requests: "Requests", metered: "Metered (priced from reported usage)",
    unmetered: "Unmetered (completed, no usage reported)", uncertain: "Uncertain (outcome unknown)",
    failed: "Failed", denied: "Denied", expired: "Expired",
    total: "Calculated total (metered requests only)",
    computed: "Computed from input characters (text-to-speech; not reported usage, not in the total)", fee: "Keyala fee (separate line, not in the total)",
    notes: "Notes", note_kind: "This is a usage statement. It is not a receipt, a tax invoice or a qualified invoice.",
    note_source: "Source: Keyala's own records. Amounts are token usage reported by the provider times the price table below; they can differ from the provider's invoice.",
    note_unpriced: "Unmetered and uncertain requests are counted but not priced, and no estimate is added.",
    note_round: "The total and the fee in the summary are rounded to cents; the rows and the CSV keep six decimals.",
    note_hist: "Amounts are the costs recorded when each request completed. They are not recalculated with a later price table, and the price table version of earlier requests is not tracked. Price table in force when this statement was generated: {v}.",
    note_utc: "All dates and times are UTC. The end of the period is not included.",
    detail_title: "Detail", hash_title: "Integrity", hash_note: "SHA-256 of the canonical CSV of this statement (generated even when only the PDF is kept):",
    footer: "Keyala usage statement",
    cols: ["Date", "Time (UTC)", "Provider", "Key", "App", "Model", "Requests", "Metered", "Unmetered", "Uncertain", "Input tokens", "Output tokens", "Cost (USD)", "Status"],
    statuses: ["completed", "failed", "denied", "expired", "uncertain"],
    key_unknown: "Unknown key", key_removed: "removed",
};
static TC: Tr = Tr {
    lang: "zh", region: Some("TW"), fonts: FONTS_TC,
    title: "使用明細", number: "明細編號", issued: "開立時間（UTC）", period: "期間（UTC）",
    scope: "範圍", apps: "包含的 App", detail: "明細層級", label: "備註",
    scope_all: "所有金鑰與供應商", scope_vendor: "供應商", scope_project: "專案", scope_key: "金鑰", scope_app: "App",
    gran: ["依金鑰、App、模型", "依日期、金鑰、App、模型", "每一筆請求"],
    provisional: "暫定：此期間包含尚未結束的一天，之後發生的呼叫不在這份明細內。",
    summary: "摘要", requests: "請求數", metered: "已計量（依回報的用量計價）",
    unmetered: "未計量（已完成但供應商未回報用量）", uncertain: "結果不明（無法確認）",
    failed: "失敗", denied: "已拒絕", expired: "已逾時",
    total: "計算合計（僅含已計量的請求）",
    computed: "依輸入字元估算（文字轉語音；非供應商回報的用量，不含在合計內）", fee: "Keyala 手續費（獨立列示，不含在合計內）",
    notes: "說明", note_kind: "本文件為使用明細，並非收據、發票或稅務憑證。",
    note_source: "資料來源：Keyala 自己的紀錄。金額為供應商回報的 token 用量乘以下列價格表，可能與供應商的帳單不同。",
    note_unpriced: "未計量與結果不明的請求只計入數量，不計價，也不加入估算。",
    note_round: "摘要中的合計與手續費四捨五入到分；明細列與 CSV 保留六位小數。",
    note_hist: "金額為每筆請求完成當時記錄的費用，不會以較新的價格表重新計算，過去請求所用的價格表版本也未被記錄。產生本明細時的價格表：{v}。",
    note_utc: "所有日期與時間皆為 UTC，期間的結束日不包含在內。",
    detail_title: "明細", hash_title: "完整性", hash_note: "本明細標準 CSV 的 SHA-256（即使只保留 PDF 也會產生）：",
    footer: "Keyala 使用明細",
    cols: ["日期", "時間（UTC）", "供應商", "金鑰", "App", "模型", "請求數", "已計量", "未計量", "不明", "輸入 token", "輸出 token", "費用（USD）", "狀態"],
    statuses: ["完成", "失敗", "已拒絕", "已逾時", "結果不明"],
    key_unknown: "未知的金鑰", key_removed: "已移除",
};
static JA: Tr = Tr {
    lang: "ja", region: None, fonts: FONTS_JA,
    title: "利用明細書", number: "明細書番号", issued: "発行日時（UTC）", period: "対象期間（UTC）",
    scope: "対象範囲", apps: "含まれるアプリ", detail: "明細の粒度", label: "メモ",
    scope_all: "すべてのキーとプロバイダ", scope_vendor: "プロバイダ", scope_project: "プロジェクト", scope_key: "キー", scope_app: "アプリ",
    gran: ["キー・アプリ・モデル別", "日・キー・アプリ・モデル別", "リクエストごと"],
    provisional: "暫定：この期間には終了していない日が含まれます。その後の呼び出しはこの明細に含まれません。",
    summary: "サマリー", requests: "リクエスト数", metered: "計測済み（報告された使用量から計算）",
    unmetered: "未計測（完了したが使用量の報告なし）", uncertain: "結果不明（確認できない）",
    failed: "失敗", denied: "拒否", expired: "期限切れ",
    total: "計算上の合計（計測済みのリクエストのみ）",
    computed: "入力文字数からの計算（音声合成。報告された使用量ではなく、合計には含みません）", fee: "Keyala 手数料（別行、合計には含みません）",
    notes: "注記", note_kind: "本書は利用明細であり、領収書・請求書・適格請求書ではありません。",
    note_source: "出典：Keyala 自身の記録。金額はプロバイダが報告したトークン使用量に下記の価格表を掛けたもので、プロバイダの請求書と異なる場合があります。",
    note_unpriced: "未計測・結果不明のリクエストは件数のみで金額は計算せず、推定値も加えません。",
    note_round: "サマリーの合計と手数料はセント単位に丸めています。明細行と CSV は小数点以下 6 桁のままです。",
    note_hist: "金額は各リクエスト完了時に記録された費用です。後の価格表で再計算はされず、過去のリクエストの価格表バージョンは記録されていません。この明細の生成時の価格表：{v}。",
    note_utc: "日付と時刻はすべて UTC です。期間の終了日は含まれません。",
    detail_title: "明細", hash_title: "完全性", hash_note: "この明細の標準 CSV の SHA-256（PDF のみ保存する場合も生成されます）：",
    footer: "Keyala 利用明細書",
    cols: ["日付", "時刻（UTC）", "プロバイダ", "キー", "アプリ", "モデル", "リクエスト", "計測済み", "未計測", "不明", "入力トークン", "出力トークン", "費用（USD）", "状態"],
    statuses: ["完了", "失敗", "拒否", "期限切れ", "結果不明"],
    key_unknown: "不明なキー", key_removed: "削除済み",
};

fn tr(lang: &str) -> &'static Tr {
    match lang {
        "zh-Hant" => &TC,
        "ja" => &JA,
        _ => &EN,
    }
}

struct Totals {
    requests: i64,
    metered: i64,
    unmetered: i64,
    uncertain: i64,
    failed: i64,
    denied: i64,
    expired: i64,
    known: i64,
    computed: i64,
}
fn totals_of(lines: &[Line]) -> Totals {
    let mut t = Totals {
        requests: 0,
        metered: 0,
        unmetered: 0,
        uncertain: 0,
        failed: 0,
        denied: 0,
        expired: 0,
        known: 0,
        computed: 0,
    };
    for l in lines {
        t.requests += l.requests;
        t.metered += l.metered;
        t.unmetered += l.unmetered;
        t.uncertain += l.uncertain;
        t.failed += l.failed;
        t.denied += l.denied;
        t.expired += l.expired;
        t.known += l.cost.unwrap_or(0);
        t.computed += l.computed.unwrap_or(0);
    }
    t
}

struct PdfInput<'a> {
    z: &'a Frozen<'a>,
    lang: &'a str,
    scope_type: &'a str,
    scope_label: Option<&'a str>,
    app_names: Vec<String>,
    available_apps: usize,
    user_label: Option<&'a str>,
    issued: String,
    provisional: bool,
    csv_sha: &'a str,
}

fn pdf_data(p: &PdfInput, lines: &[Line], t: &Totals) -> Value {
    let x = tr(p.lang);
    let dash = "—";
    let num = |v: Option<i64>| v.map_or_else(|| dash.to_string(), |v| v.to_string());
    let scope = match (p.scope_type, p.scope_label) {
        ("vendor", Some(l)) => format!("{}: {l}", x.scope_vendor),
        ("project", Some(l)) => format!("{}: {l}", x.scope_project),
        ("key", Some(l)) => format!("{}: {l}", x.scope_key),
        ("app", Some(l)) => format!("{}: {l}", x.scope_app),
        _ => x.scope_all.to_string(),
    };
    let gi = match p.z.granularity {
        "day" => 1,
        "request" => 2,
        _ => 0,
    };
    let last = p.z.to - chrono::Duration::days(1);
    let mut meta = vec![
        vec![x.number.to_string(), p.z.number.to_string()],
        vec![x.issued.to_string(), p.issued.clone()],
        vec![x.period.to_string(), format!("{} – {}", p.z.from, last)],
        vec![x.scope.to_string(), scope],
        vec![
            x.apps.to_string(),
            format!(
                "{}/{}: {}",
                p.app_names.len(),
                p.available_apps,
                p.app_names.join(", ")
            ),
        ],
        vec![x.detail.to_string(), x.gran[gi].to_string()],
    ];
    if let Some(l) = p.user_label {
        meta.push(vec![x.label.to_string(), l.to_string()]);
    }
    let cost = |c: Option<i64>| c.map_or_else(|| dash.to_string(), usd6);
    let status = |s: &str| {
        ["completed", "failed", "denied", "expired", "uncertain"]
            .iter()
            .position(|k| *k == s)
            .map_or(s.to_string(), |i| x.statuses[i].to_string())
    };
    let c = &x.cols;
    #[allow(clippy::type_complexity)]
    let (columns, widths, aligns, rows): (Vec<&str>, Vec<f64>, Vec<&str>, Vec<Vec<String>>) =
        match p.z.granularity {
            "request" => (
                vec![c[1], c[2], c[3], c[4], c[5], c[13], c[10], c[11], c[12]],
                vec![1.5, 1.0, 1.6, 1.3, 1.6, 1.0, 0.9, 0.9, 1.0],
                vec!["l", "l", "l", "l", "l", "l", "r", "r", "r"],
                lines
                    .iter()
                    .map(|l| {
                        let t = l.created.as_deref().unwrap_or("");
                        vec![
                            format!(
                                "{} {}",
                                t.get(..10).unwrap_or(""),
                                t.get(11..19).unwrap_or("")
                            ),
                            l.provider.clone(),
                            key_label(l, x),
                            l.app_name.clone(),
                            l.model_name.clone(),
                            status(l.st.as_deref().unwrap_or("")),
                            num(l.input_tokens),
                            num(l.output_tokens),
                            cost(l.cost),
                        ]
                    })
                    .collect(),
            ),
            g => {
                let day = g == "day";
                let mut columns = vec![];
                let mut widths = vec![];
                let mut aligns = vec![];
                if day {
                    columns.push(c[0]);
                    widths.push(1.2);
                    aligns.push("l");
                }
                columns.extend([
                    c[2], c[3], c[4], c[5], c[6], c[7], c[8], c[9], c[10], c[11], c[12],
                ]);
                widths.extend([1.1, 1.6, 1.4, 1.5, 0.8, 0.8, 0.9, 0.8, 1.0, 1.0, 1.1]);
                aligns.extend(["l", "l", "l", "l", "r", "r", "r", "r", "r", "r", "r"]);
                let rows = lines
                    .iter()
                    .map(|l| {
                        let mut r = vec![];
                        if day {
                            r.push(l.d.clone().unwrap_or_default());
                        }
                        r.extend([
                            l.provider.clone(),
                            key_label(l, x),
                            l.app_name.clone(),
                            l.model_name.clone(),
                            l.requests.to_string(),
                            l.metered.to_string(),
                            l.unmetered.to_string(),
                            l.uncertain.to_string(),
                            num(l.input_tokens),
                            num(l.output_tokens),
                            cost(l.cost),
                        ]);
                        r
                    })
                    .collect();
                (columns, widths, aligns, rows)
            }
        };
    let n = |v: i64| v.to_string();
    let mut summary = vec![
        vec![x.requests.to_string(), n(t.requests)],
        vec![x.metered.to_string(), n(t.metered)],
        vec![x.unmetered.to_string(), n(t.unmetered)],
        vec![x.uncertain.to_string(), n(t.uncertain)],
        vec![x.failed.to_string(), n(t.failed)],
        vec![x.denied.to_string(), n(t.denied)],
        vec![x.expired.to_string(), n(t.expired)],
        vec![x.total.to_string(), format!("USD {}", usd2(t.known))],
        vec![x.fee.to_string(), format!("USD {}", usd2(0))],
    ];
    if t.computed > 0 {
        // only when there is any, so statements without text-to-speech look exactly as before
        summary.insert(
            8,
            vec![x.computed.to_string(), format!("USD {}", usd2(t.computed))],
        );
    }
    json!({
        "title": x.title, "subtitle": format!("Keyala — {}", p.z.number), "lang": x.lang, "region": x.region,
        "fonts": x.fonts, "footer": format!("{} — {} — {}", x.footer, p.z.number, p.issued),
        "meta": meta, "provisional": p.provisional.then_some(x.provisional),
        "summary_title": x.summary, "summary": summary,
        "notes_title": x.notes,
        "disclaimer": x.note_kind,
        "notes": [x.note_source, x.note_unpriced, x.note_round, x.note_hist.replace("{v}", p.z.price), x.note_utc],
        "detail_title": x.detail_title, "columns": columns, "widths": widths, "aligns": aligns, "rows": rows,
        "hash_title": x.hash_title, "hash_note": x.hash_note, "csv_sha256": p.csv_sha,
    })
}

fn typst_bin() -> String {
    std::env::var("KEYALA_TYPST_BIN").unwrap_or_else(|_| "typst".into())
}

fn pdf_unavailable() -> ApiError {
    api(
        503,
        "pdf_unavailable",
        "PDF statements are not available on this server right now; nothing was saved",
    )
}

/// Is the Typst binary there? Asked before a statement number is taken, so a missing binary burns no number.
async fn typst_ready() -> bool {
    tokio::process::Command::new(typst_bin())
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .status()
        .await
        .is_ok_and(|s| s.success())
}

/// Private (0700) scratch directory for one render, removed when this guard drops: after success, after an error
/// and also when the request is cancelled mid-render (a dropped client connection drops the future, and with it
/// this guard and the Typst child, which is killed on drop).
struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new() -> R<Scratch> {
        let dir = std::env::temp_dir().join(format!("keyala-stm-{}", rand_b64(12)));
        let mut b = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        b.create(&dir).map_err(|e| {
            tracing::error!("statement pdf: scratch dir: {e}");
            api(
                500,
                "internal",
                "could not render the PDF; nothing was saved",
            )
        })?;
        Ok(Scratch(dir))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

static RENDER_SLOTS: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();

/// One of two statement slots, taken at the very start of `create` and held until it returns, so only two
/// statements at a time ever load rows, build the CSV or run Typst. Never waits: a full house is 503 `busy`.
fn take_slot() -> R<tokio::sync::SemaphorePermit<'static>> {
    RENDER_SLOTS
        .get_or_init(|| tokio::sync::Semaphore::new(2))
        .try_acquire()
        .map_err(|_| {
            api(
                503,
                "busy",
                "other statements are being generated right now; try again in a moment",
            )
        })
}
/// Runs `typst compile` in an empty scratch directory holding only the fixed template and the data file. No
/// network (the template imports no package), no environment, a time limit, and at most two renders at once.
async fn render_pdf(data: &Value, created_unix: i64) -> R<Vec<u8>> {
    let scratch = Scratch::new()?;
    let dir = scratch.0.clone();
    let internal = |what: &str, e: &dyn std::fmt::Display| {
        tracing::error!("statement pdf: {what}: {e}");
        api(
            500,
            "internal",
            "could not render the PDF; nothing was saved",
        )
    };
    let out = async {
        tokio::fs::write(dir.join("statement.typ"), TEMPLATE)
            .await
            .map_err(|e| internal("write template", &e))?;
        tokio::fs::write(dir.join("data.json"), data.to_string())
            .await
            .map_err(|e| internal("write data", &e))?;
        let mut cmd = tokio::process::Command::new(typst_bin());
        cmd.current_dir(&dir)
            .env_clear()
            .env("HOME", &dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .args([
                "compile",
                "--root",
                ".",
                "--pdf-standard",
                "ua-1",
                "--creation-timestamp",
            ])
            .arg(created_unix.to_string());
        if let Ok(fonts) = std::env::var("KEYALA_FONT_DIR") {
            cmd.arg("--font-path")
                .arg(fonts)
                .arg("--ignore-system-fonts");
        }
        let child = cmd
            .args(["statement.typ", "out.pdf"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null()) // diagnostics can quote the data
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| pdf_unavailable())?;
        let status = tokio::time::timeout(PDF_TIMEOUT, child.wait_with_output())
            .await
            .map_err(|_| {
                api(
                    500,
                    "internal",
                    "the PDF took too long to render; nothing was saved",
                )
            })?
            .map_err(|e| internal("wait", &e))?
            .status;
        if !status.success() {
            return Err(internal("typst failed", &status));
        }
        tokio::fs::read(dir.join("out.pdf"))
            .await
            .map_err(|e| internal("read pdf", &e))
    }
    .await;
    drop(scratch);
    out
}

// ---------- request validation ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeriodIn {
    from: String,
    to: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeIn {
    #[serde(rename = "type")]
    kind: String,
    id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewStatement {
    period: PeriodIn,
    scope: ScopeIn,
    app_ids: Vec<String>,
    formats: Vec<String>,
    language: String,
    granularity: String,
    user_label: Option<String>,
}

#[derive(sqlx::FromRow)]
struct AppLabel {
    id: String,
    name: String,
    deleted: bool,
}

/// Every app with statement-eligible calls inside this filter's period and scope (the filter must not carry
/// `app_ids`). The picked apps must all be among them: an app that merely has history elsewhere, or is not the
/// caller's, is the same 404, so nothing is learned about it. The count of them is the statement's
/// `available_app_count`.
async fn eligible_apps(s: &AppState, f: &Filter) -> R<Vec<AppLabel>> {
    let (w, binds) = f.sql();
    let sql = format!(
        "SELECT r.app_id AS id, a.name AS name, a.deleted_at IS NOT NULL AS deleted {FROM} {w} GROUP BY r.app_id ORDER BY a.name, r.app_id"
    );
    let mut q = sqlx::query_as::<_, AppLabel>(&sql);
    for b in &binds {
        q = q.bind(b);
    }
    Ok(q.fetch_all(&s.db).await?)
}

// ---------- options ----------

#[derive(sqlx::FromRow)]
struct AppCount {
    id: String,
    name: String,
    deleted: bool,
    requests: i64,
    metered: i64,
    unmetered: i64,
    uncertain: i64,
    cost: Option<i64>,
    computed: Option<i64>,
}

/// `GET /v1/me/statements/options`: which of the caller's apps have statement-eligible calls in this period and
/// scope, with counts, so the client can offer the checklist and preview totals for any selection.
pub async fn options(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    let (from, to) = crate::usage::parse_period(&q)?;
    let kind = q.get("scope_type").map_or("all", |v| v.as_str());
    let mut f = Filter::new(&u, from, to);
    f.final_only = true;
    let label = apply_scope(&s, &mut f, kind, q.get("scope_id").map(|v| v.as_str())).await?;
    let (w, binds) = f.sql();
    let sql = format!(
        "SELECT r.app_id AS id, a.name AS name, a.deleted_at IS NOT NULL AS deleted, COUNT(*) AS requests, \
         COALESCE(SUM(r.status='completed' AND r.actual_micro IS NOT NULL),0) AS metered, \
         COALESCE(SUM(r.status='completed' AND r.actual_micro IS NULL),0) AS unmetered, \
         COALESCE(SUM(r.status='uncertain'),0) AS uncertain, \
         SUM(CASE WHEN r.status='completed' THEN r.actual_micro END) AS cost, \
         SUM(CASE WHEN r.status='completed' THEN r.computed_micro END) AS computed {FROM} {w} GROUP BY r.app_id ORDER BY a.name, r.app_id"
    );
    let mut qy = sqlx::query_as::<_, AppCount>(&sql);
    for b in &binds {
        qy = qy.bind(b);
    }
    let apps = qy.fetch_all(&s.db).await?;
    let sum = |f: fn(&AppCount) -> i64| apps.iter().map(f).sum::<i64>();
    let cost = apps.iter().filter_map(|a| a.cost).reduce(|a, b| a + b);
    let computed = apps.iter().filter_map(|a| a.computed).reduce(|a, b| a + b);
    Ok(Json(json!({
        "period": {"from": from.to_string(), "to": to.to_string(), "timezone": "UTC"},
        "scope": {"type": kind, "id": q.get("scope_id"), "label": label},
        "generated_at": now(),
        "apps": apps.iter().map(|a| json!({"id": a.id, "name": a.name, "deleted": a.deleted, "requests": a.requests,
            "metered": a.metered, "unmetered": a.unmetered, "uncertain": a.uncertain,
            "cost_micro": a.cost, "cost_usd": a.cost.map(usd),
            "computed_micro": a.computed, "computed_usd": a.computed.map(usd)})).collect::<Vec<_>>(),
        "totals": {"requests": sum(|a| a.requests), "metered": sum(|a| a.metered), "unmetered": sum(|a| a.unmetered),
                   "uncertain": sum(|a| a.uncertain), "cost_micro": cost, "cost_usd": cost.map(usd),
                   "computed_micro": computed, "computed_usd": computed.map(usd)},
    })))
}

// ---------- create ----------

async fn allocate_number(s: &AppState, user: &str, at: chrono::DateTime<Utc>) -> R<String> {
    let ym = crate::usage::ym(at);
    // the counter is bumped atomically and survives deleting statements, so a number is never handed out twice
    let n: i64 = sqlx::query_scalar(
        "INSERT INTO statement_counters (user_id, ym, next) VALUES (?, ?, 2) ON CONFLICT(user_id, ym) DO UPDATE SET next=next+1 RETURNING next-1",
    )
    .bind(user)
    .bind(&ym)
    .fetch_one(&s.db)
    .await?;
    Ok(format!("KS-{ym}-{n:04}"))
}

fn rfc3339(t: chrono::DateTime<Utc>) -> String {
    t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    J(b): J<NewStatement>,
) -> R<(StatusCode, Json<Value>)> {
    let u = auth_level(&s, &h, ACT).await?;
    if crate::ops::storage_low(&s) {
        return Err(api(
            503,
            "storage_low",
            "Keyala is low on storage and creates no new statements for now; try again later",
        ));
    }
    let _slot = take_slot()?;
    let (from, to) = period_of(&b.period.from, &b.period.to)?;
    if !matches!(b.language.as_str(), "en" | "zh-Hant" | "ja") {
        return Err(bad("language must be en, zh-Hant or ja"));
    }
    if !matches!(b.granularity.as_str(), "key_app_model" | "day" | "request") {
        return Err(bad("granularity must be key_app_model, day or request"));
    }
    let mut formats = b.formats.clone();
    formats.sort();
    if formats.iter().any(|f| !matches!(f.as_str(), "pdf" | "csv"))
        || !formats.iter().any(|f| f == "pdf")
        || formats.windows(2).any(|w| w[0] == w[1])
    {
        return Err(bad(
            "formats must contain pdf, optionally csv, without repeats",
        ));
    }
    let want_csv = formats.iter().any(|f| f == "csv");
    let user_label = match b.user_label.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(l) if l.chars().count() <= 80 && !l.chars().any(char::is_control) => {
            Some(l.to_string())
        }
        Some(_) => {
            return Err(bad(
                "user_label must be at most 80 characters without control characters",
            ))
        }
    };
    let mut app_ids = b.app_ids.clone();
    if app_ids.is_empty()
        || app_ids.len() > 100
        || app_ids
            .iter()
            .any(|a| a.is_empty() || a.len() > 100 || a.chars().any(char::is_control))
    {
        return Err(bad("app_ids must list 1 to 100 app ids"));
    }
    app_ids.sort();
    if app_ids.windows(2).any(|w| w[0] == w[1]) {
        return Err(bad("app_ids must not repeat"));
    }
    let mut f = Filter::new(&u, from, to);
    f.final_only = true;
    let scope_label = apply_scope(&s, &mut f, &b.scope.kind, b.scope.id.as_deref()).await?;
    if b.scope.kind == "app" && !b.scope.id.as_ref().is_some_and(|i| app_ids.contains(i)) {
        return Err(bad("the app of an app scope must also be in app_ids"));
    }
    let eligible = eligible_apps(&s, &f).await?;
    if app_ids.iter().any(|a| !eligible.iter().any(|e| &e.id == a)) {
        return Err(not_found("app"));
    }
    let available_apps = eligible.len();
    let apps: Vec<AppLabel> = eligible
        .into_iter()
        .filter(|e| app_ids.contains(&e.id))
        .collect();
    f.app_ids = Some(app_ids.clone());
    let stored: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM statements WHERE user_id=? AND expires_at>?")
            .bind(&u)
            .bind(now())
            .fetch_one(&s.db)
            .await?;
    if stored >= MAX_STORED {
        return Err(api(
            409,
            "statement_limit",
            format!("you can keep {MAX_STORED} statements; delete one first"),
        ));
    }
    let lines = fetch_lines(&s, &f, &b.granularity).await?;
    if lines.len() > MAX_LINES {
        return Err(api(413, "statement_too_large", format!("this statement would have more than {MAX_LINES} rows; narrow the period, scope or apps")));
    }
    if !typst_ready().await {
        return Err(pdf_unavailable());
    }

    let created = Utc::now();
    let number = allocate_number(&s, &u, created).await?;
    let id = new_id("stm");
    let price = pricing::price_version();
    let account_scope = match (b.scope.kind.as_str(), scope_label.as_deref()) {
        ("all", _) | (_, None) => "Keyala account (all)".to_string(),
        (k, Some(l)) => format!("Keyala account ({k}: {l})"),
    };
    let z = Frozen {
        number: &number,
        from,
        to,
        scope: account_scope,
        price: &price,
        granularity: &b.granularity,
    };
    let csv = csv_bytes(&z, &lines);
    let csv_sha = sha256_hex(&csv);
    let totals = totals_of(&lines);
    let issued = created.format("%Y-%m-%d %H:%M UTC").to_string();
    let provisional = to > created.date_naive();
    let data = pdf_data(
        &PdfInput {
            z: &z,
            lang: &b.language,
            scope_type: &b.scope.kind,
            scope_label: scope_label.as_deref(),
            app_names: apps.iter().map(|a| a.name.clone()).collect(),
            available_apps,
            user_label: user_label.as_deref(),
            issued,
            provisional,
            csv_sha: &csv_sha,
        },
        &lines,
        &totals,
    );
    let pdf = render_pdf(&data, created.timestamp()).await?;

    let mut files = vec![
        json!({"format": "pdf", "filename": format!("keyala-statement-{id}.pdf"),
        "content_type": "application/pdf", "bytes": pdf.len(), "sha256": sha256_hex(&pdf)}),
    ];
    if want_csv {
        files.push(
            json!({"format": "csv", "filename": format!("keyala-statement-{id}.csv"),
            "content_type": "text/csv; charset=utf-8", "bytes": csv.len(), "sha256": csv_sha}),
        );
    }
    let expires = created + chrono::Duration::days(TTL_DAYS);
    let snapshot = json!({
        "id": id, "number": number, "status": "ready", "created_at": rfc3339(created), "issued_at": rfc3339(created),
        "expires_at": rfc3339(expires),
        "period": {"from": from.to_string(), "to": to.to_string(), "timezone": "UTC"}, "provisional": provisional,
        "scope": {"type": b.scope.kind, "id": b.scope.id, "label": scope_label},
        "app_ids": app_ids, "available_app_count": available_apps, "apps": apps.iter().map(|a| json!({"id": a.id, "name": a.name, "deleted": a.deleted})).collect::<Vec<_>>(),
        "formats": formats, "language": b.language, "granularity": b.granularity, "user_label": user_label,
        "price_version": price,
        "totals": {"requests": totals.requests, "metered": totals.metered, "unmetered": totals.unmetered,
                   "uncertain": totals.uncertain, "failed": totals.failed, "denied": totals.denied, "expired": totals.expired,
                   "known_cost_micro": totals.known, "known_cost_usd": usd(totals.known),
                   "computed_micro": totals.computed, "computed_usd": usd(totals.computed), "fee_micro": 0, "fee_usd": 0.0},
        "files": files,
    });

    let dek = user_dek(&s, &u).await?; // outside the write transaction: it may write the users row
    let seal = |field: &str, bytes: &[u8]| encrypt_bytes(&dek, &format!("stm|{id}|{field}"), bytes);
    let (snap_ct, snap_n) = seal("snapshot", snapshot.to_string().as_bytes());
    let mut tx = s.db.begin().await?;
    // the limit is re-checked in the INSERT itself: two statements generated at once cannot both take the last slot
    let r = sqlx::query("INSERT INTO statements (id,user_id,number,created_at,expires_at,snapshot,snapshot_nonce) SELECT ?1,?2,?3,?4,?5,?6,?7 WHERE (SELECT COUNT(*) FROM statements WHERE user_id=?2 AND expires_at>?4) < ?8")
        .bind(&id).bind(&u).bind(&number).bind(rfc3339(created)).bind(rfc3339(expires)).bind(snap_ct).bind(snap_n).bind(MAX_STORED)
        .execute(&mut *tx).await?;
    if r.rows_affected() != 1 {
        return Err(api(
            409,
            "statement_limit",
            format!("you can keep {MAX_STORED} statements; delete one first"),
        ));
    }
    let mut stored: Vec<(&str, &[u8])> = vec![("pdf", &pdf)];
    if want_csv {
        stored.push(("csv", &csv));
    }
    for (format, bytes) in stored {
        let (ct, n) = seal(&format!("file|{format}"), bytes);
        sqlx::query("INSERT INTO statement_files (statement_id,user_id,format,content,nonce) VALUES (?,?,?,?,?)")
            .bind(&id).bind(&u).bind(format).bind(ct).bind(n).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(snapshot)))
}

// ---------- read, list, download, delete ----------

fn unreadable() -> ApiError {
    api(
        503,
        "data_key_unreadable",
        "stored data cannot be decrypted with this server's key; the operator has been alerted",
    )
}

async fn open_snapshot(s: &AppState, dek: &[u8; 32], id: &str, ct: &[u8], n: &[u8]) -> R<Value> {
    let _ = s;
    decrypt_bytes(dek, &format!("stm|{id}|snapshot"), ct, n)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or_else(unreadable)
}

pub async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    let limit = match q.get("limit") {
        None => 20,
        Some(l) => l
            .parse::<i64>()
            .ok()
            .filter(|l| (1..=50).contains(l))
            .ok_or_else(|| bad("limit must be 1 to 50"))?,
    };
    let after: Option<(String, String)> = match q.get("cursor") {
        None => None,
        Some(c) => Some(
            URL_SAFE_NO_PAD
                .decode(c)
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|c| {
                    c.split_once('|')
                        .map(|(a, b)| (a.to_string(), b.to_string()))
                })
                .ok_or_else(|| bad("cursor is not valid"))?,
        ),
    };
    let (ca, ci) = after.unwrap_or_else(|| ("9999".into(), String::new()));
    let ci = if ci.is_empty() {
        "\u{10ffff}".to_string()
    } else {
        ci
    };
    let rows: Vec<(String, String, Vec<u8>, Vec<u8>)> = sqlx::query_as(
        "SELECT id, created_at, snapshot, snapshot_nonce FROM statements WHERE user_id=? AND expires_at>? AND (created_at<? OR (created_at=? AND id<?)) ORDER BY created_at DESC, id DESC LIMIT ?",
    )
    .bind(&u).bind(now()).bind(&ca).bind(&ca).bind(&ci).bind(limit + 1)
    .fetch_all(&s.db)
    .await?;
    let dek = user_dek(&s, &u).await?;
    let more = rows.len() as i64 > limit;
    let mut items = vec![];
    let mut next = None;
    for (id, created, ct, n) in rows.into_iter().take(limit as usize) {
        next = Some(URL_SAFE_NO_PAD.encode(format!("{created}|{id}")));
        items.push(open_snapshot(&s, &dek, &id, &ct, &n).await?);
    }
    Ok(Json(
        json!({"items": items, "next_cursor": if more { next } else { None }}),
    ))
}

async fn owned(s: &AppState, user: &str, id: &str) -> R<(Vec<u8>, Vec<u8>)> {
    sqlx::query_as(
        "SELECT snapshot, snapshot_nonce FROM statements WHERE id=? AND user_id=? AND expires_at>?",
    )
    .bind(id)
    .bind(user)
    .bind(now())
    .fetch_optional(&s.db)
    .await?
    .ok_or_else(|| not_found("statement"))
}

pub async fn get(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<Json<Value>> {
    let u = auth_level(&s, &h, READ).await?;
    let (ct, n) = owned(&s, &u, &id).await?;
    let dek = user_dek(&s, &u).await?;
    Ok(Json(open_snapshot(&s, &dek, &id, &ct, &n).await?))
}

pub async fn file(
    State(s): State<AppState>,
    h: HeaderMap,
    Path((id, format)): Path<(String, String)>,
) -> R<Response> {
    let u = auth_level(&s, &h, READ).await?;
    let (ct, n) = owned(&s, &u, &id).await?;
    let dek = user_dek(&s, &u).await?;
    let snap = open_snapshot(&s, &dek, &id, &ct, &n).await?;
    let meta = snap["files"]
        .as_array()
        .and_then(|f| f.iter().find(|f| f["format"] == format.as_str()))
        .ok_or_else(|| not_found("file"))?;
    let (content, nonce): (Vec<u8>, Vec<u8>) =
        sqlx::query_as("SELECT content, nonce FROM statement_files WHERE statement_id=? AND user_id=? AND format=?")
            .bind(&id).bind(&u).bind(&format)
            .fetch_optional(&s.db)
            .await?
            .ok_or_else(|| not_found("file"))?;
    let bytes = decrypt_bytes(&dek, &format!("stm|{id}|file|{format}"), &content, &nonce)
        .ok_or_else(unreadable)?;
    let mut r = (StatusCode::OK, bytes).into_response();
    let hd = r.headers_mut();
    let hv = |v: &str| HeaderValue::from_str(v).unwrap_or(HeaderValue::from_static(""));
    hd.insert(
        header::CONTENT_TYPE,
        hv(meta["content_type"]
            .as_str()
            .unwrap_or("application/octet-stream")),
    );
    hd.insert(
        header::CONTENT_DISPOSITION,
        hv(&format!(
            "attachment; filename={}",
            meta["filename"].as_str().unwrap_or("statement")
        )),
    );
    hd.insert(
        "x-content-sha256",
        hv(meta["sha256"].as_str().unwrap_or("")),
    );
    hd.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(r)
}

pub async fn remove(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> R<StatusCode> {
    let u = auth_level(&s, &h, ACT).await?;
    let mut tx = s.db.begin().await?;
    // files first (written explicitly, not left to the cascade); the counter stays so the number is never reused
    sqlx::query("DELETE FROM statement_files WHERE statement_id=? AND user_id=?")
        .bind(&id)
        .bind(&u)
        .execute(&mut *tx)
        .await?;
    let r = sqlx::query("DELETE FROM statements WHERE id=? AND user_id=? AND expires_at>?")
        .bind(&id)
        .bind(&u)
        .bind(now())
        .execute(&mut *tx)
        .await?;
    if r.rows_affected() != 1 {
        return Err(not_found("statement"));
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes statements past their 90 days. Run by the sweeper and once at startup, so it survives restarts.
pub async fn sweep(s: &AppState) -> Result<u64, sqlx::Error> {
    sqlx::query("DELETE FROM statement_files WHERE statement_id IN (SELECT id FROM statements WHERE expires_at<=?)")
        .bind(now())
        .execute(&s.db)
        .await?;
    Ok(sqlx::query("DELETE FROM statements WHERE expires_at<=?")
        .bind(now())
        .execute(&s.db)
        .await?
        .rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_amounts_round_half_up_to_cents_with_integers() {
        assert_eq!(usd2(0), "0.00");
        assert_eq!(usd2(4_999), "0.00");
        assert_eq!(usd2(5_000), "0.01");
        assert_eq!(usd2(123_456), "0.12");
        assert_eq!(usd2(1_235_000), "1.24");
        assert_eq!(usd2(12_345_678_900), "12345.68");
        assert_eq!(usd6(123_456), "0.123456");
    }

    #[test]
    fn a_third_statement_at_once_is_refused_busy_and_a_freed_slot_works_again() {
        let a = take_slot().unwrap();
        let b = take_slot().unwrap();
        let e = take_slot().expect_err("both slots taken");
        assert_eq!((e.0.as_u16(), e.1), (503, "busy"));
        drop(a);
        let c = take_slot().expect("a freed slot is usable");
        drop((b, c));
    }

    #[test]
    fn scratch_is_private_and_removed_on_drop_even_when_cancelled() {
        let s = Scratch::new().unwrap();
        let dir = s.0.clone();
        std::fs::write(dir.join("data.json"), "{}").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        // a render future dropped half way (client went away) drops its guard
        let fut = async move {
            let _keep = s;
            std::future::pending::<()>().await;
        };
        drop(fut);
        assert!(!dir.exists());
    }
}
