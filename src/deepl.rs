use serde::{Deserialize, Serialize};
use wox_plugin::{Context, HttpFetchOption, WoxApi};

use crate::languages::{
    detect_script, is_likely_unchanged, language_family, script_for_language, supports_formality,
    text_similarity,
};

pub const FREE_ENDPOINT: &str = "https://api-free.deepl.com/v2/translate";
pub const PRO_ENDPOINT: &str = "https://api.deepl.com/v2/translate";
pub const FREE_USAGE_ENDPOINT: &str = "https://api-free.deepl.com/v2/usage";
pub const PRO_USAGE_ENDPOINT: &str = "https://api.deepl.com/v2/usage";
pub const USER_AGENT: &str = concat!("Wox.Plugin.DeepL/", env!("CARGO_PKG_VERSION"));
pub const REQUEST_TIMEOUT_MS: i32 = 15000;
/// Minimum similarity difference needed to trust a direction guess for short, ambiguous text.
const SIMILARITY_GAP: f64 = 0.12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    pub text: String,
    pub detected_source: String,
    pub target_lang: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub character_count: u64,
    #[serde(default)]
    pub character_limit: u64,
    #[serde(default)]
    pub start_time: Option<String>,
    #[serde(default)]
    pub end_time: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetCountdown {
    Soon,
    LessThanOneDay,
    Days(u64),
}

pub fn current_unix_secs() -> Option<i64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

/// Howard Hinnant's civil-from-days inverse: days since 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Parses an ISO 8601 timestamp (`YYYY-MM-DDTHH:MM:SS[.frac](Z|±HH:MM|±HHMM)`) into Unix seconds.
pub fn parse_iso8601_unix_secs(input: &str) -> Option<i64> {
    let s = input.trim();
    let bytes = s.as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b' ') {
        return None;
    }
    if bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&min)
        || !(0..=60).contains(&sec)
    {
        return None;
    }

    let mut rest = &s[19..];
    if let Some(after_dot) = rest.strip_prefix('.') {
        let end = after_dot
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(after_dot.len());
        rest = &after_dot[end..];
    }

    let tz_offset_secs: i64 = if rest.is_empty() || rest == "Z" || rest == "z" {
        0
    } else if rest.starts_with('+') || rest.starts_with('-') {
        let sign: i64 = if rest.starts_with('-') { -1 } else { 1 };
        let tz = &rest[1..];
        let (tz_h, tz_m): (i64, i64) = if let Some((h, m)) = tz.split_once(':') {
            (h.parse().ok()?, m.parse().ok()?)
        } else if tz.len() == 4 {
            (tz.get(0..2)?.parse().ok()?, tz.get(2..4)?.parse().ok()?)
        } else if tz.len() == 2 {
            (tz.parse().ok()?, 0)
        } else {
            return None;
        };
        if !(0..=23).contains(&tz_h) || !(0..=59).contains(&tz_m) {
            return None;
        }
        sign * (tz_h * 3600 + tz_m * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day);
    let local_secs = days * 86_400 + hour * 3600 + min * 60 + sec;
    Some(local_secs - tz_offset_secs)
}

pub fn reset_countdown(end_time: &str, now_secs: i64) -> Option<ResetCountdown> {
    let end_secs = parse_iso8601_unix_secs(end_time)?;
    let delta = end_secs - now_secs;
    if delta <= 0 {
        Some(ResetCountdown::Soon)
    } else if delta < 86_400 {
        Some(ResetCountdown::LessThanOneDay)
    } else {
        Some(ResetCountdown::Days(((delta + 86_399) / 86_400) as u64))
    }
}

#[derive(Deserialize, Default)]
struct DeepLResponse {
    #[serde(default)]
    translations: Vec<DeepLTranslation>,
}

#[derive(Deserialize, Default)]
struct DeepLTranslation {
    #[serde(default)]
    detected_source_language: String,
    #[serde(default)]
    text: String,
}

#[derive(Deserialize, Default)]
struct DeepLError {
    #[serde(default)]
    message: String,
}

pub fn endpoint_for_key(auth_key: &str) -> &'static str {
    if auth_key.trim().ends_with(":fx") {
        FREE_ENDPOINT
    } else {
        PRO_ENDPOINT
    }
}

pub fn usage_endpoint_for_key(auth_key: &str) -> &'static str {
    if auth_key.trim().ends_with(":fx") {
        FREE_USAGE_ENDPOINT
    } else {
        PRO_USAGE_ENDPOINT
    }
}

pub fn effective_formality(target: &str, formality: &str) -> Option<String> {
    let trimmed = formality.trim();
    if trimmed.is_empty() || trimmed == "default" {
        return None;
    }
    if !supports_formality(target) {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn build_translate_payload(
    text: &str,
    target: &str,
    source_lang: Option<&str>,
    formality: &str,
) -> serde_json::Value {
    let mut payload = serde_json::json!({
        "text": [text],
        "target_lang": target.to_ascii_uppercase(),
    });
    if let Some(src) = source_lang.map(str::trim).filter(|s| !s.is_empty()) {
        let family = language_family(src).to_ascii_uppercase();
        payload["source_lang"] = serde_json::Value::String(family);
    }
    if let Some(f) = effective_formality(target, formality) {
        payload["formality"] = serde_json::Value::String(f);
    }
    payload
}

pub fn parse_translation(body: &str, target_lang: &str) -> Result<Translation, String> {
    let parsed: DeepLResponse =
        serde_json::from_str(body).map_err(|e| format!("invalid DeepL response: {e}"))?;
    let first = parsed
        .translations
        .into_iter()
        .next()
        .ok_or_else(|| "DeepL returned no translations".to_string())?;
    Ok(Translation {
        text: first.text,
        detected_source: first.detected_source_language,
        target_lang: target_lang.to_string(),
    })
}

pub fn parse_usage(body: &str) -> Result<Usage, String> {
    serde_json::from_str(body).map_err(|e| format!("invalid DeepL usage response: {e}"))
}

pub fn parse_error_message(status: i32, body: &str) -> String {
    if let Ok(err) = serde_json::from_str::<DeepLError>(body) {
        if !err.message.is_empty() {
            return format!("{} (HTTP {status})", err.message);
        }
    }
    format!("HTTP {status}")
}

pub fn translate_text(
    ctx: &Context,
    api: &WoxApi,
    auth_key: &str,
    text: &str,
    target: &str,
    source_lang: Option<&str>,
    formality: &str,
) -> Result<Translation, String> {
    if ctx.is_canceled() {
        return Err("canceled".to_string());
    }
    let body = build_translate_payload(text, target, source_lang, formality).to_string();
    let res = api.http_fetch(
        ctx,
        HttpFetchOption::new(endpoint_for_key(auth_key))
            .method("POST")
            .header("Authorization", format!("DeepL-Auth-Key {}", auth_key.trim()))
            .header("Content-Type", "application/json")
            .header("User-Agent", USER_AGENT)
            .body(body)
            .timeout_ms(REQUEST_TIMEOUT_MS),
    );
    if !res.success {
        return Err(if res.err_msg.is_empty() {
            "request failed".to_string()
        } else {
            res.err_msg
        });
    }
    if !(200..300).contains(&res.status_code) {
        return Err(parse_error_message(res.status_code, &res.body));
    }
    parse_translation(&res.body, target)
}

pub fn fetch_usage(ctx: &Context, api: &WoxApi, auth_key: &str) -> Result<Usage, String> {
    if ctx.is_canceled() {
        return Err("canceled".to_string());
    }
    let res = api.http_fetch(
        ctx,
        HttpFetchOption::new(usage_endpoint_for_key(auth_key))
            .method("GET")
            .header("Authorization", format!("DeepL-Auth-Key {}", auth_key.trim()))
            .header("User-Agent", USER_AGENT)
            .timeout_ms(REQUEST_TIMEOUT_MS),
    );
    if !res.success {
        return Err(if res.err_msg.is_empty() {
            "request failed".to_string()
        } else {
            res.err_msg
        });
    }
    if !(200..300).contains(&res.status_code) {
        return Err(parse_error_message(res.status_code, &res.body));
    }
    parse_usage(&res.body)
}

/// Translates text using the user's native language and preferred foreign language.
/// - Any non-native language translates directly to `native_lang`.
/// - Native-language input translates to `foreign_lang`.
pub fn translate_with_native(
    text: &str,
    native_lang: &str,
    foreign_lang: &str,
    translate: &mut dyn FnMut(&str) -> Result<Translation, String>,
) -> Result<Translation, String> {
    let native_family = language_family(native_lang);
    let foreign_family = language_family(foreign_lang);

    let detected = detect_script(text);
    let native_script = script_for_language(&native_family);
    let foreign_script = script_for_language(&foreign_family);
    if let Some(detected) = detected {
        if let Some(ns) = native_script {
            if detected != ns {
                // Definitely non-native script: translate directly to native in 1 call.
                return translate(native_lang);
            }
            if foreign_script != Some(ns) && native_family != foreign_family {
                // Native script and foreign language uses a different script: 1 call to foreign.
                return translate(foreign_lang);
            }
        }
    }

    let to_native = translate(native_lang)?;
    if native_family == foreign_family {
        return Ok(to_native);
    }

    let detected_family = language_family(&to_native.detected_source);
    if detected_family == native_family {
        return translate(foreign_lang);
    }
    if !detected_family.is_empty() {
        return Ok(to_native);
    }

    // Short/ambiguous fallback when detected_source is empty.
    if is_likely_unchanged(text, &to_native.text) {
        let to_foreign = translate(foreign_lang)?;
        if !is_likely_unchanged(text, &to_foreign.text) {
            return Ok(to_foreign);
        }
        let sim_native = text_similarity(text, &to_native.text);
        let sim_foreign = text_similarity(text, &to_foreign.text);
        if (sim_native - sim_foreign).abs() >= SIMILARITY_GAP && sim_foreign < sim_native {
            return Ok(to_foreign);
        }
    }

    Ok(to_native)
}
