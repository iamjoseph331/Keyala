//! Model allowlist, price table and cost estimation. Money is integer micro-USD.
use crate::{api, ApiError};
use serde_json::Value;

pub struct Model {
    pub vendor: &'static str,
    pub name: &'static str,
    /// micro-USD per million tokens
    pub in_price: i64,
    pub out_price: i64,
    pub default_max: i64,
    pub max_cap: i64,
    /// prompts with more than LONG_PROMPT input tokens bill at these rates instead (0 = no tier)
    pub long_in: i64,
    pub long_out: i64,
    /// prices checked against the vendor pricing page; unverified models need KEYALA_PRICES_VERIFIED=1
    pub verified: bool,
    /// not yet through its live release check (G4 ElevenLabs): refused outside mock mode for every grant kind,
    /// whatever the operator's KEYALA_PRICES_VERIFIED says (`proxy.rs`)
    pub gated: bool,
}

pub const LONG_PROMPT: i64 = 100_000;

/// Gated models the operator lets through for their live release check (KEYALA_RELEASE_CHECK, comma-separated
/// model names as in MODELS). Meant for staging only; production lifts a gate in code.
pub fn release_check(name: &str) -> bool {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES
        .get_or_init(|| {
            parse_release_check(&std::env::var("KEYALA_RELEASE_CHECK").unwrap_or_default())
        })
        .iter()
        .any(|n| n == name)
}

fn parse_release_check(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(String::from)
        .collect()
}

/// Names the price table in force: the date it was last verified plus a digest of every price, so changing a price
/// changes the name. Usage statements freeze it next to the amounts they computed with it.
pub fn price_version() -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for m in MODELS {
        h.update(format!(
            "{}|{}|{}|{}|{}|{};",
            m.vendor, m.name, m.in_price, m.out_price, m.long_in, m.long_out
        ));
    }
    let d = h.finalize();
    format!(
        "pricing-2026-11-18-{:02x}{:02x}{:02x}{:02x}",
        d[0], d[1], d[2], d[3]
    )
}

impl Model {
    /// (input, output) micro-USD per million tokens for a prompt of `in_tokens`.
    pub fn rates(&self, in_tokens: i64) -> (i64, i64) {
        if self.long_in > 0 && in_tokens > LONG_PROMPT {
            (self.long_in, self.long_out)
        } else {
            (self.in_price, self.out_price)
        }
    }
}

// Verified 2026-11-15 (standard tier, USD per 1M tokens, no cache/batch discounts):
//   https://developers.openai.com/api/docs/pricing
//   https://platform.claude.com/docs/en/about-claude/pricing
// OpenRouter entries verified 2026-11-18 against https://openrouter.ai/api/v1/models (same per-token
// prices as the providers). Only exact slugs: fallbacks (`models`), `provider` routing and plugins are rejected.
// When adding a model, leave `verified: false` until its price is checked the same way.
const fn m(vendor: &'static str, name: &'static str, i: i64, o: i64) -> Model {
    Model {
        vendor,
        name,
        in_price: i,
        out_price: o,
        default_max: 1024,
        max_cap: 4096,
        long_in: 0,
        long_out: 0,
        verified: true,
        gated: false,
    }
}
pub static MODELS: &[Model] = &[
    m("openai", "gpt-4o", 2_500_000, 10_000_000),
    m("openai", "gpt-4o-mini", 150_000, 600_000),
    m("openai", "gpt-4.1", 2_000_000, 8_000_000),
    m("openai", "gpt-4.1-mini", 400_000, 1_600_000),
    // gpt-6.1-terra, verified 2026-12-19 at https://developers.openai.com/api/docs/models/gpt-6.1-terra: $1 / $5;
    // prompts over 272K bill 2x input and 1.5x output for the whole request (LONG_PROMPT is 100K: conservative).
    // Reasoning model: reasoning tokens bill as output. Live check on staging 2026-12-21 (Flashcards, 10 cards):
    // max_completion_tokens + reasoning_effort + response_format accepted; reasoning_effort low billed ~108 more
    // output tokens than none, so completion_tokens includes reasoning.
    Model {
        long_in: 2_000_000,
        long_out: 7_500_000,
        ..m("openai", "gpt-6.1-terra", 1_000_000, 5_000_000)
    },
    m("anthropic", "claude-opus-5-5", 4_000_000, 20_000_000),
    m("anthropic", "claude-sonnet-5-5", 2_000_000, 10_000_000),
    // Haiku 5.5 bills prompts over 100K tokens at $0.50 / $2.50.
    Model {
        long_in: 500_000,
        long_out: 2_500_000,
        ..m("anthropic", "claude-haiku-5-5", 100_000, 500_000)
    },
    m("openrouter", "openai/gpt-4o", 2_500_000, 10_000_000),
    m("openrouter", "openai/gpt-4o-mini", 150_000, 600_000),
    m("openrouter", "openai/gpt-4.1", 2_000_000, 8_000_000),
    m("openrouter", "openai/gpt-4.1-mini", 400_000, 1_600_000),
    // https://openrouter.ai/api/v1/models, checked 2026-12-19: $1 / $5, same as OpenAI
    Model {
        long_in: 2_000_000,
        long_out: 7_500_000,
        gated: true,
        ..m("openrouter", "openai/gpt-6.1-terra", 1_000_000, 5_000_000)
    },
    m(
        "openrouter",
        "anthropic/claude-opus-5.5",
        4_000_000,
        20_000_000,
    ),
    m(
        "openrouter",
        "anthropic/claude-sonnet-5.5",
        2_000_000,
        10_000_000,
    ),
    // long-prompt tier kept from Anthropic's pricing: conservative if OpenRouter passes it through
    Model {
        long_in: 500_000,
        long_out: 2_500_000,
        ..m("openrouter", "anthropic/claude-haiku-5.5", 100_000, 500_000)
    },
    // Gemini (OpenAI-compatible endpoint), Standard tier, checked 2026-12-06 at https://ai.google.dev/gemini-api/docs/pricing.
    // Output includes thinking. 3.6 Flash uses its 2027-01-01 price (the higher one). Gate G1 passed 2026-12-13
    // (docs/keyala-for-agents.md §16): `max_tokens` caps thinking + output for both, but 3.6 Flash leaves thinking
    // out of `completion_tokens`, so `actual_cost` bills Gemini output as `total_tokens - prompt_tokens`.
    Model {
        default_max: 8192,
        max_cap: 8192,
        ..m("gemini", "gemini-3.5-flash-lite", 300_000, 2_500_000)
    },
    Model {
        default_max: 8192,
        max_cap: 8192,
        ..m("gemini", "gemini-3.6-flash", 1_500_000, 7_500_000)
    },
    // xAI Grok over the Responses API, standard tier, checked 2026-12-12 at https://docs.grok.com/developers/pricing.
    // Prompts of 200K+ tokens bill every token at the higher rate; the table has one global threshold (LONG_PROMPT,
    // 100K), so the higher rate starts at 100K here: conservative. Cached input is billed at the full rate: also
    // conservative. Reasoning models are left out: `max_output_tokens` "does not apply to tokens used for reasoning"
    // and grok-4.7's reasoning cannot be turned off, so no ceiling exists and its cost cannot be estimated.
    // Gate GX passed 2026-12-14: one real call with store:false and max_output_tokens 16 came back `completed`,
    // store false, 1 output token, 0 reasoning tokens and a reported `cost_in_usd_ticks` (US$0.000107) below the
    // token computation (US$0.000242). xAI adds a hidden prompt: a 9-token message was billed 191 input tokens.
    Model {
        long_in: 2_500_000,
        long_out: 5_000_000,
        ..m("xai", "grok-4.20-0309-non-reasoning", 1_250_000, 2_500_000)
    },
    // ElevenLabs text-to-speech, priced per input character: `in_price` is micro-USD per million characters and
    // `out_price` is 0, so `cost(chars, in_price)` is the call's price. API prices from docs/keyala-for-agents.md §6
    // (US$0.08 / 1K characters for Multilingual v2 and v3, US$0.04 for Flash), checked 2026-12-06. A subscription
    // plan deducts credits at a rate ElevenLabs does not publish, so this is "computed from input", never reported.
    // `gated` until gate G4 relates characters to what is deducted (docs/vendors-plan.md §3).
    Model {
        gated: true,
        ..m("elevenlabs", "eleven_multilingual_v2", 80_000_000, 0)
    },
    Model {
        gated: true,
        ..m("elevenlabs", "eleven_v3", 80_000_000, 0)
    },
    Model {
        gated: true,
        ..m("elevenlabs", "eleven_flash_v2_5", 40_000_000, 0)
    },
];

/// Characters per TTS call: the smallest model limit (eleven_v3), and a length a phone can still be read in full.
pub const TTS_MAX_CHARS: usize = 5_000;
/// Voices whose credit rate is confirmed (gate G4). Some shared voices deduct at a multiple; an unlisted voice is
/// 400 `cost_not_estimable` outside mock mode. Empty until G4.
pub const TTS_VOICES: &[&str] = &[];

/// `POST /v1/elevenlabs/text-to-speech/{voice_id}`: the body as sent upstream, priced from its characters.
pub fn validate_tts(body: &mut Value, allow_unpriced: bool) -> Result<Checked, ApiError> {
    let obj = body
        .as_object_mut()
        .ok_or_else(|| api(400, "invalid_request", "body must be a JSON object"))?;
    // previous_text / next_text: whether they are billed is not documented. output_format is fixed by Keyala.
    const KEYS: &[&str] = &[
        "text",
        "model_id",
        "voice_settings",
        "language_code",
        "seed",
    ];
    if let Some(k) = obj.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(unsupported_opt(k));
    }
    let chars = match obj.get("text").and_then(Value::as_str) {
        Some(t) if !t.trim().is_empty() => t.chars().count(),
        _ => {
            return Err(api(
                400,
                "invalid_request",
                "text must be a non-empty string",
            ))
        }
    };
    if chars > TTS_MAX_CHARS {
        return Err(api(
            400,
            "input_too_large",
            format!("text is limited to {TTS_MAX_CHARS} characters"),
        ));
    }
    let name = obj.get("model_id").and_then(Value::as_str).unwrap_or("");
    let model = lookup("elevenlabs", name).ok_or_else(|| {
        api(
            400,
            "model_not_allowed",
            format!("model_id '{name}' is not allowed for elevenlabs (it is required)"),
        )
    })?;
    if !model.verified && !allow_unpriced {
        return Err(api(
            400,
            "model_not_priced",
            format!("prices for '{name}' are not verified on this server"),
        ));
    }
    if let Some(vs) = obj.get("voice_settings") {
        let o = vs
            .as_object()
            .ok_or_else(|| unsupported_opt("voice_settings"))?;
        for (k, v) in o {
            let ok = match k.as_str() {
                "stability" | "similarity_boost" | "style" => {
                    v.as_f64().is_some_and(|x| (0.0..=1.0).contains(&x))
                }
                "use_speaker_boost" => v.is_boolean(),
                _ => false,
            };
            if !ok {
                return Err(unsupported_opt(&format!("voice_settings.{k}")));
            }
        }
    }
    if let Some(l) = obj.get("language_code") {
        if !l.as_str().is_some_and(|l| {
            (2..=8).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
        }) {
            return Err(unsupported_opt("language_code"));
        }
    }
    if let Some(sd) = obj.get("seed") {
        if !sd.as_u64().is_some_and(|x| x <= u32::MAX as u64) {
            return Err(unsupported_opt("seed"));
        }
    }
    let chars = chars as i64;
    Ok(Checked {
        model,
        estimate_micro: cost(chars, model.in_price),
        in_tokens: chars,
        max_tokens: 0,
    })
}

/// A path voice id: ElevenLabs ids are short alphanumeric strings; anything else never reaches a URL.
pub fn voice_ok(v: &str) -> bool {
    (1..=64).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// OpenAI, OpenRouter and Gemini (its OpenAI-compatible endpoint) speak the OpenAI chat-completions shape.
pub fn openai_shape(vendor: &str) -> bool {
    !matches!(vendor, "anthropic" | "xai")
}

/// xAI is called through its Responses API (`input`, `max_output_tokens`, `usage.input_tokens`).
pub fn responses_shape(vendor: &str) -> bool {
    vendor == "xai"
}

pub fn lookup(vendor: &str, name: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.vendor == vendor && m.name == name)
}

/// ceil(tokens * price / 1e6)
pub fn cost(tokens: i64, price: i64) -> i64 {
    ((tokens.max(0) as i128 * price as i128 + 999_999) / 1_000_000) as i64
}

pub struct Checked {
    pub model: &'static Model,
    pub estimate_micro: i64,
    /// the ceilings the estimate was built from, so a routed request can be re-priced with the OpenRouter model's rates
    pub in_tokens: i64,
    pub max_tokens: i64,
}

impl Checked {
    /// Same token ceilings, another model's rates (used for OpenRouter-routed requests).
    pub fn reprice(&self, m: &Model) -> i64 {
        let (ip, op) = m.rates(self.in_tokens);
        cost(self.in_tokens, ip) + cost(self.max_tokens, op)
    }
}

/// Static, verified mapping from a direct-vendor model to its exact OpenRouter slug. No match = no routing
/// (fail closed): nothing is guessed, and OpenRouter's own fallback/`models` features are never used.
pub fn or_slug(vendor: &str, name: &str) -> Option<&'static str> {
    Some(match (vendor, name) {
        ("openai", "gpt-4o") => "openai/gpt-4o",
        ("openai", "gpt-4o-mini") => "openai/gpt-4o-mini",
        ("openai", "gpt-4.1") => "openai/gpt-4.1",
        ("openai", "gpt-4.1-mini") => "openai/gpt-4.1-mini",
        ("openai", "gpt-6.1-terra") => "openai/gpt-6.1-terra",
        ("anthropic", "claude-opus-5-5") => "anthropic/claude-opus-5.5",
        ("anthropic", "claude-sonnet-5-5") => "anthropic/claude-sonnet-5.5",
        ("anthropic", "claude-haiku-5-5") => "anthropic/claude-haiku-5.5",
        _ => return None,
    })
}

/// Extra limits when a direct-protocol request is forwarded through OpenRouter. We have not verified that
/// OpenRouter handles these options identically, so they are rejected instead of assumed to work.
pub fn check_routable(vendor: &str, body: &Value) -> Result<(), ApiError> {
    let obj = body
        .as_object()
        .ok_or_else(|| api(400, "invalid_request", "body must be a JSON object"))?;
    // gpt-6 models are reasoning models: OpenRouter lists max_completion_tokens for them (checked 2026-12-19)
    let reasoning = obj["model"]
        .as_str()
        .is_some_and(|m| m.starts_with("gpt-6"));
    let banned: &[&str] = if vendor == "anthropic" {
        &["metadata", "top_k"]
    } else if reasoning {
        &["n"]
    } else {
        &["max_completion_tokens", "n"]
    };
    if let Some(k) = banned.iter().find(|k| obj.contains_key(**k)) {
        return Err(api(
            400,
            "unsupported_option",
            format!("'{k}' is not supported when this app is routed through OpenRouter"),
        ));
    }
    let developer = obj
        .get("messages")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|m| m["role"] == "developer"));
    if developer {
        return Err(api(
            400,
            "unsupported_option",
            "role 'developer' is not supported when this app is routed through OpenRouter",
        ));
    }
    Ok(())
}

fn unsupported() -> ApiError {
    api(
        400,
        "unsupported_content",
        "only plain text messages are supported (no images, audio, files or tools)",
    )
}
fn unsupported_opt(k: &str) -> ApiError {
    api(400, "unsupported_option", format!("'{k}' is not supported"))
}

const OPENAI_KEYS: &[&str] = &[
    "model",
    "messages",
    "max_tokens",
    "max_completion_tokens",
    "temperature",
    "top_p",
    "stop",
    "presence_penalty",
    "frequency_penalty",
    "seed",
    "user",
    "response_format",
    "n",
    "stream",
    // reasoning models; max_completion_tokens caps reasoning plus output, so the ceiling holds
    "reasoning_effort",
];
/// Gemini ignores parameters it does not support without an error, so only these pass. No `max_completion_tokens`
/// (one output cap only), `reasoning_effort`, `n`, `tools`, `response_format`, `service_tier` or `extra_body`.
/// xAI uses the same list: it also keeps out `search_parameters` (paid search) and `service_tier` (priority is 2x).
const GEMINI_KEYS: &[&str] = &[
    "model",
    "messages",
    "max_tokens",
    "temperature",
    "top_p",
    "stop",
    "seed",
];
const ANTHROPIC_KEYS: &[&str] = &[
    "model",
    "messages",
    "max_tokens",
    "system",
    "temperature",
    "top_p",
    "top_k",
    "stop_sequences",
    "metadata",
    "stream",
];

/// Text bytes of a content value: a string, or an array of `{type:"text", text}` parts (nothing else).
fn content_bytes(c: &Value) -> Result<usize, ApiError> {
    match c {
        Value::String(s) => Ok(s.len()),
        Value::Array(parts) => parts.iter().try_fold(0, |n, p| {
            let o = p.as_object().ok_or_else(unsupported)?;
            if o.get("type").and_then(Value::as_str) != Some("text") {
                return Err(unsupported());
            }
            if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "type" | "text")) {
                return Err(unsupported_opt(k));
            }
            Ok(n + o
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| api(400, "invalid_request", "text part needs a string 'text'"))?
                .len())
        }),
        _ => Err(unsupported()),
    }
}

fn type_check(obj: &serde_json::Map<String, Value>) -> Result<(), ApiError> {
    for (k, v) in obj {
        let ok = match k.as_str() {
            "temperature" | "top_p" | "top_k" | "presence_penalty" | "frequency_penalty" => {
                v.is_number()
            }
            "seed" => v.is_i64() || v.is_u64(),
            "user" | "reasoning_effort" => v.is_string(),
            "metadata" => v.is_object(),
            "stop" => v.is_string() || v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
            "stop_sequences" => v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
            _ => true,
        };
        if !ok {
            return Err(api(
                400,
                "invalid_request",
                format!("'{k}' has the wrong type"),
            ));
        }
    }
    Ok(())
}

/// Validates the body against explicit per-vendor allowlists, injects the default output cap if
/// missing, and computes the reservation CEILING: input tokens <= len(normalized request JSON)
/// plus 16 per message plus 64 (1 token per byte is a safe upper bound for BPE tokenizers), output = max_tokens.
/// `allow_unpriced`: mock mode or operator asserted prices (KEYALA_PRICES_VERIFIED=1).
pub fn validate(vendor: &str, body: &mut Value, allow_unpriced: bool) -> Result<Checked, ApiError> {
    let obj = body
        .as_object_mut()
        .ok_or_else(|| api(400, "invalid_request", "body must be a JSON object"))?;
    if !matches!(
        obj.get("stream"),
        None | Some(Value::Null) | Some(Value::Bool(false))
    ) {
        return Err(api(
            400,
            "streaming_unsupported",
            "stream:true is not supported in v1",
        ));
    }
    let allowed = match vendor {
        "anthropic" => ANTHROPIC_KEYS,
        "gemini" => GEMINI_KEYS,
        _ => OPENAI_KEYS,
    };
    if let Some(k) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(unsupported_opt(k));
    }
    type_check(obj)?;
    let name = obj.get("model").and_then(Value::as_str).unwrap_or("");
    let model = lookup(vendor, name).ok_or_else(|| {
        api(
            400,
            "model_not_allowed",
            format!("model '{name}' is not allowed for {vendor}"),
        )
    })?;
    if !model.verified && !allow_unpriced {
        return Err(api(400, "model_not_priced", format!("prices for '{name}' are not verified on this server (operator: check pricing.rs, then set KEYALA_PRICES_VERIFIED=1)")));
    }
    if obj.get("n").is_some_and(|n| n.as_i64() != Some(1)) {
        return Err(unsupported_opt("n"));
    }
    if let Some(rf) = obj.get("response_format") {
        let o = rf
            .as_object()
            .ok_or_else(|| unsupported_opt("response_format"))?;
        if let Some(k) = o.keys().find(|k| *k != "type") {
            return Err(unsupported_opt(&format!("response_format.{k}")));
        }
        if !matches!(
            o.get("type").and_then(Value::as_str),
            Some("text" | "json_object")
        ) {
            return Err(unsupported_opt("response_format.type"));
        }
    }
    // output cap
    let keys: &[&str] = if openai_shape(vendor) {
        &["max_tokens", "max_completion_tokens"]
    } else {
        &["max_tokens"]
    };
    let mut max_tokens: Option<i64> = None;
    for k in keys {
        match obj.get(*k) {
            None | Some(Value::Null) => {}
            Some(v) => match v.as_i64() {
                Some(t) if t >= 1 && t <= model.max_cap => {
                    max_tokens = Some(max_tokens.unwrap_or(0).max(t))
                }
                Some(t) if t > model.max_cap => {
                    return Err(api(
                        400,
                        "max_tokens_too_large",
                        format!(
                            "{k} {t} exceeds the cap of {} for {}",
                            model.max_cap, model.name
                        ),
                    ))
                }
                _ => {
                    return Err(api(
                        400,
                        "invalid_request",
                        format!("{k} must be a positive integer"),
                    ))
                }
            },
        }
    }
    let max_tokens = match max_tokens {
        Some(t) => t,
        None => {
            // OpenAI reasoning models take max_completion_tokens, not max_tokens
            let k = if model.name.starts_with("gpt-6") {
                "max_completion_tokens"
            } else {
                "max_tokens"
            };
            obj.insert(k.into(), model.default_max.into());
            model.default_max
        }
    };
    // messages
    let roles: &[&str] = match vendor {
        "anthropic" => &["user", "assistant"],
        "gemini" => &["user", "assistant", "system"],
        _ => &["user", "assistant", "system", "developer"],
    };
    let msg_keys: &[&str] = if openai_shape(vendor) && vendor != "gemini" {
        &["role", "content", "name"]
    } else {
        &["role", "content"]
    };
    let msgs = obj
        .get("messages")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| api(400, "invalid_request", "messages must be a non-empty array"))?;
    for msg in msgs {
        let m = msg
            .as_object()
            .ok_or_else(|| api(400, "invalid_request", "each message must be an object"))?;
        if let Some(k) = m.keys().find(|k| !msg_keys.contains(&k.as_str())) {
            return Err(unsupported_opt(&format!("messages[].{k}")));
        }
        if !m
            .get("role")
            .and_then(Value::as_str)
            .is_some_and(|r| roles.contains(&r))
        {
            return Err(api(
                400,
                "invalid_request",
                format!("message role must be one of {roles:?}"),
            ));
        }
        if m.get("name").is_some_and(|n| !n.is_string()) {
            return Err(api(400, "invalid_request", "name must be a string"));
        }
        content_bytes(m.get("content").unwrap_or(&Value::Null))?; // validation only
    }
    if let Some(sys) = obj.get("system") {
        content_bytes(sys)?; // validation only; the system prompt is inside the JSON measured below
    }
    let n_msgs = msgs.len() as i64;
    let json_bytes = serde_json::to_string(&*body)
        .map(|s| s.len())
        .unwrap_or(usize::MAX / 4) as i64; // exactly what is forwarded
    let in_tokens = json_bytes + 16 * n_msgs + 64;
    // the estimate overcounts input tokens, so picking the tier from it is also conservative.
    let (ip, op) = model.rates(in_tokens);
    Ok(Checked {
        model,
        estimate_micro: cost(in_tokens, ip) + cost(max_tokens, op),
        in_tokens,
        max_tokens,
    })
}

const RESPONSES_KEYS: &[&str] = &[
    "model",
    "input",
    "instructions",
    "max_output_tokens",
    "temperature",
    "top_p",
    "store",
];

const XAI_HIDDEN_PROMPT: i64 = 256;

/// xAI Responses API: an explicit allowlist (text in, text out; no tools, search, reasoning options, stored
/// conversations or priority tier), `store:false` always (xAI keeps responses 30 days by default), the output cap
/// injected when missing. Reservation ceiling: request JSON bytes + 16 per message + 64 + XAI_HIDDEN_PROMPT.
pub fn validate_responses(body: &mut Value, allow_unpriced: bool) -> Result<Checked, ApiError> {
    let obj = body
        .as_object_mut()
        .ok_or_else(|| api(400, "invalid_request", "body must be a JSON object"))?;
    if let Some(k) = obj.keys().find(|k| !RESPONSES_KEYS.contains(&k.as_str())) {
        return Err(unsupported_opt(k));
    }
    if obj.get("store").is_some_and(|v| v != &Value::Bool(false)) {
        return Err(api(
            400,
            "unsupported_option",
            "'store' can only be false: Keyala never lets xAI keep a conversation",
        ));
    }
    type_check(obj)?;
    if obj.get("instructions").is_some_and(|v| !v.is_string()) {
        return Err(api(400, "invalid_request", "instructions must be a string"));
    }
    let name = obj.get("model").and_then(Value::as_str).unwrap_or("");
    let model = lookup("xai", name).ok_or_else(|| {
        api(
            400,
            "model_not_allowed",
            format!("model '{name}' is not allowed for xai"),
        )
    })?;
    if !model.verified && !allow_unpriced {
        return Err(api(400, "model_not_priced", format!("prices for '{name}' are not verified on this server (operator: check pricing.rs, then set KEYALA_PRICES_VERIFIED=1)")));
    }
    let max_tokens = match obj.get("max_output_tokens") {
        None | Some(Value::Null) => model.default_max,
        Some(v) => match v.as_i64() {
            Some(t) if (1..=model.max_cap).contains(&t) => t,
            Some(t) if t > model.max_cap => {
                return Err(api(
                    400,
                    "max_tokens_too_large",
                    format!(
                        "max_output_tokens {t} exceeds the cap of {} for {}",
                        model.max_cap, model.name
                    ),
                ))
            }
            _ => {
                return Err(api(
                    400,
                    "invalid_request",
                    "max_output_tokens must be a positive integer",
                ))
            }
        },
    };
    obj.insert("max_output_tokens".into(), max_tokens.into());
    obj.insert("store".into(), false.into());
    let n_msgs = match obj.get("input") {
        Some(Value::String(s)) if !s.is_empty() => 1,
        Some(Value::Array(a)) if !a.is_empty() => {
            for msg in a {
                let m = msg.as_object().ok_or_else(|| {
                    api(400, "invalid_request", "each input item must be an object")
                })?;
                if let Some(k) = m.keys().find(|k| !matches!(k.as_str(), "role" | "content")) {
                    return Err(unsupported_opt(&format!("input[].{k}")));
                }
                if !matches!(
                    m.get("role").and_then(Value::as_str),
                    Some("user" | "assistant" | "system")
                ) {
                    return Err(api(
                        400,
                        "invalid_request",
                        "input role must be user, assistant or system",
                    ));
                }
                // text only: content parts (images, files) are not accepted
                if !m.get("content").is_some_and(Value::is_string) {
                    return Err(unsupported());
                }
            }
            a.len() as i64
        }
        _ => {
            return Err(api(
                400,
                "invalid_request",
                "input must be a non-empty string or array of messages",
            ))
        }
    };
    let json_bytes = serde_json::to_string(&*body)
        .map(|s| s.len())
        .unwrap_or(usize::MAX / 4) as i64; // exactly what is forwarded
                                           // + XAI_HIDDEN_PROMPT: xAI bills ~180 input tokens it adds itself (GX: 9-token message -> 191)
    let in_tokens = json_bytes + 16 * n_msgs + 64 + XAI_HIDDEN_PROMPT;
    let (ip, op) = model.rates(in_tokens);
    Ok(Checked {
        model,
        estimate_micro: cost(in_tokens, ip) + cost(max_tokens, op),
        in_tokens,
        max_tokens,
    })
}

/// Actual cost from the vendor `usage` block; None when usage is missing.
pub fn actual_cost(vendor: &str, model: &Model, resp: &Value) -> Option<i64> {
    let u = resp.get("usage")?;
    if responses_shape(vendor) {
        // xAI reports the exact cost in ticks (1e10 per US$, so 1e4 per micro-USD): use it, rounded up
        if let Some(t) = u["cost_in_usd_ticks"].as_i64().filter(|t| *t >= 0) {
            return Some((t + 9_999) / 10_000);
        }
        // otherwise from tokens; reasoning tokens are reported apart from output_tokens and billed: count them as output
        let (it, ot) = (u["input_tokens"].as_i64()?, u["output_tokens"].as_i64()?);
        let rt = u["output_tokens_details"]["reasoning_tokens"]
            .as_i64()
            .unwrap_or(0);
        let (ip, op) = model.rates(it);
        return Some(cost(it, ip) + cost(ot + rt, op));
    }
    let (i, o) = if openai_shape(vendor) {
        ("prompt_tokens", "completion_tokens")
    } else {
        ("input_tokens", "output_tokens")
    };
    let (it, mut ot) = (u.get(i)?.as_i64()?, u.get(o)?.as_i64()?);
    if vendor == "gemini" {
        // thinking is billed as output but may be missing from completion_tokens (G1, 3.6 Flash)
        ot = ot.max(u["total_tokens"].as_i64().unwrap_or(0) - it);
    }
    let (ip, op) = model.rates(it);
    Some(cost(it, ip) + cost(ot, op))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_check_list_parses_trimmed_names() {
        assert_eq!(
            parse_release_check(" gpt-6.1-terra, openai/gpt-6.1-terra ,,"),
            ["gpt-6.1-terra", "openai/gpt-6.1-terra"]
        );
        assert!(parse_release_check("").is_empty());
    }

    #[test]
    fn terra_is_priced_open_direct_gated_routed_and_capped_with_max_completion_tokens() {
        let m = lookup("openai", "gpt-6.1-terra").unwrap();
        assert!(m.verified && !m.gated);
        // the OpenRouter route has not had its own live call yet
        assert!(lookup("openrouter", "openai/gpt-6.1-terra").unwrap().gated);
        let mut b = serde_json::json!({"model": "gpt-6.1-terra", "messages": [{"role": "user", "content": "hi"}]});
        let c = validate("openai", &mut b, false).unwrap();
        assert_eq!(
            (c.max_tokens, b["max_completion_tokens"].as_i64()),
            (1024, Some(1024))
        );
        assert!(b.get("max_tokens").is_none());
        // 1,024 output tokens at $5 / 1M = 5,120 micro-USD of the ceiling
        assert!(c.estimate_micro >= 5_120);
        let mut eff = serde_json::json!({"model": "gpt-6.1-terra", "reasoning_effort": "none", "max_completion_tokens": 1800,
            "response_format": {"type": "json_object"}, "messages": [{"role": "user", "content": "hi"}]});
        assert_eq!(
            validate("openai", &mut eff, false).unwrap().max_tokens,
            1800
        );
        eff["reasoning_effort"] = 3.into();
        assert!(validate("openai", &mut eff, false).is_err());
        // routed through OpenRouter, the injected max_completion_tokens is allowed for gpt-6 only
        assert!(check_routable("openai", &b).is_ok());
        let old =
            serde_json::json!({"model": "gpt-4o", "max_completion_tokens": 10, "messages": []});
        assert!(check_routable("openai", &old).is_err());
        let r = serde_json::json!({"usage": {"prompt_tokens": 1000, "completion_tokens": 600}});
        assert_eq!(actual_cost("openai", m, &r), Some(1_000 + 3_000));
    }

    #[test]
    fn gemini_bills_hidden_thinking_as_output() {
        let m = lookup("gemini", "gemini-3.6-flash").unwrap();
        assert!(!m.gated);
        // G1: completion_tokens 80, total 2087, prompt 43 -> 2044 output tokens billed
        let r = serde_json::json!({"usage": {"prompt_tokens": 43, "completion_tokens": 80, "total_tokens": 2087}});
        let thin = serde_json::json!({"usage": {"prompt_tokens": 43, "completion_tokens": 2044}});
        assert_eq!(
            actual_cost("gemini", m, &r),
            actual_cost("gemini", m, &thin)
        );
        assert!(actual_cost("gemini", m, &r) > actual_cost("openai", m, &r));
    }

    #[test]
    fn xai_responses_are_strict_unstored_and_priced_with_reasoning() {
        let m = "grok-4.20-0309-non-reasoning";
        let mut b = serde_json::json!({"model": m, "input": "hi"});
        let c = validate_responses(&mut b, true).unwrap();
        assert_eq!((b["store"].clone(), c.max_tokens), (false.into(), 1024));
        assert_eq!(b["max_output_tokens"], 1024);
        let ok = serde_json::json!({"model": m, "input": [{"role": "system", "content": "be brief"},
            {"role": "user", "content": "hi"}], "instructions": "x", "max_output_tokens": 50, "store": false});
        assert!(validate_responses(&mut ok.clone(), true).is_ok());
        for bad in [
            serde_json::json!({"model": m, "input": "hi", "store": true}),
            serde_json::json!({"model": m, "input": "hi", "tools": [{"type": "web_search"}]}),
            serde_json::json!({"model": m, "input": "hi", "previous_response_id": "resp_1"}),
            serde_json::json!({"model": m, "input": "hi", "reasoning": {"effort": "high"}}),
            serde_json::json!({"model": m, "input": "hi", "service_tier": "priority"}),
            serde_json::json!({"model": m, "input": "hi", "stream": true}),
            serde_json::json!({"model": m, "input": "hi", "max_tokens": 5}),
            serde_json::json!({"model": m, "input": "hi", "max_output_tokens": 999_999}),
            serde_json::json!({"model": m, "input": ""}),
            serde_json::json!({"model": m, "messages": [{"role": "user", "content": "hi"}]}),
            serde_json::json!({"model": m, "input": [{"role": "developer", "content": "hi"}]}),
            serde_json::json!({"model": m, "input": [{"role": "user", "content": [{"type": "input_image"}]}]}),
            serde_json::json!({"model": m, "input": [{"type": "message", "role": "user", "content": "hi"}]}),
            serde_json::json!({"model": "grok-4.7", "input": "hi"}),
        ] {
            assert!(validate_responses(&mut bad.clone(), true).is_err(), "{bad}");
        }
        let model = lookup("xai", m).unwrap();
        assert!(!model.gated);
        // GX: "ok" was billed 191 input tokens; the ceiling must cover it even at max_output_tokens 1
        let tiny = validate_responses(
            &mut serde_json::json!({"model": m, "input": "ok", "max_output_tokens": 1}),
            true,
        );
        assert!(tiny.unwrap().in_tokens >= 191);
        let resp = serde_json::json!({"usage": {"input_tokens": 1_000_000, "output_tokens": 500_000,
            "output_tokens_details": {"reasoning_tokens": 500_000}}});
        // long-prompt rates (1M input >= 100K): $2.50 in + 1M output tokens x $5.00
        assert_eq!(actual_cost("xai", model, &resp), Some(7_500_000));
        // the cost xAI reports wins over the token computation
        let mut reported = resp.clone();
        reported["usage"]["cost_in_usd_ticks"] = 37_500_001.into(); // US$0.0037500001
        assert_eq!(actual_cost("xai", model, &reported), Some(3_751));
    }

    #[test]
    fn tts_is_priced_per_character_and_strict() {
        let mut b = serde_json::json!({"text": "héllo", "model_id": "eleven_flash_v2_5"});
        let c = validate_tts(&mut b, false).unwrap();
        assert_eq!((c.in_tokens, c.estimate_micro), (5, 200)); // 5 chars x US$0.04/1K
        let long = "a".repeat(TTS_MAX_CHARS + 1);
        for bad in [
            serde_json::json!({"text": "hi"}),
            serde_json::json!({"text": "", "model_id": "eleven_v3"}),
            serde_json::json!({"text": long, "model_id": "eleven_v3"}),
            serde_json::json!({"text": "hi", "model_id": "eleven_v3", "previous_text": "x"}),
            serde_json::json!({"text": "hi", "model_id": "eleven_v3", "output_format": "pcm_44100"}),
            serde_json::json!({"text": "hi", "model_id": "eleven_v3", "voice_settings": {"speed": 2}}),
            serde_json::json!({"text": "hi", "model_id": "eleven_v3", "voice_settings": {"stability": 3}}),
            serde_json::json!({"text": "hi", "model_id": "eleven_v3", "seed": -1}),
        ] {
            assert!(validate_tts(&mut bad.clone(), false).is_err(), "{bad}");
        }
        assert!(voice_ok("21m00Tcm4TlvDq8ikWAM"));
        assert!(!voice_ok("../x") && !voice_ok("a?b") && !voice_ok(""));
    }

    /// Every direct model must map to an existing, verified OpenRouter entry; anything else maps to nothing (fail closed).
    #[test]
    fn every_direct_model_has_a_verified_openrouter_mapping_and_unknowns_have_none() {
        for m in MODELS
            .iter()
            .filter(|m| matches!(m.vendor, "openai" | "anthropic"))
        {
            let slug = or_slug(m.vendor, m.name)
                .unwrap_or_else(|| panic!("{} {} has no mapping", m.vendor, m.name));
            let om = lookup("openrouter", slug)
                .unwrap_or_else(|| panic!("{slug} missing from the OpenRouter table"));
            assert!(om.verified && om.max_cap >= m.max_cap);
        }
        assert_eq!(or_slug("openai", "gpt-unknown"), None);
        assert_eq!(or_slug("anthropic", "gpt-4o"), None);
        assert_eq!(
            or_slug("openrouter", "openai/gpt-4o"),
            None,
            "OpenRouter apps are never re-routed"
        );
    }
}
