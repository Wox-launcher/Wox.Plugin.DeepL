use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use wox_plugin::{
    export_wox_plugin, ActionContext, Context, CopyParams, FormActionContext, HttpFetchOption,
    InitParams, LogLevel, Query, QueryResponse, QueryResult, QueryResultAction, QueryResultTail,
    QueryType, UpdatableResult, WoxApi, WoxImage, WoxPlugin, WoxPreview,
};

const DEFAULT_LANGUAGE_A: &str = "en-US";
const DEFAULT_LANGUAGE_B: &str = "zh";
const FREE_ENDPOINT: &str = "https://api-free.deepl.com/v2/translate";
const PRO_ENDPOINT: &str = "https://api.deepl.com/v2/translate";
const REQUEST_TIMEOUT_MS: i32 = 15000;
/// Minimum similarity difference needed to trust a direction guess for short, ambiguous text.
const SIMILARITY_GAP: f64 = 0.12;

const TARGET_LANGUAGE_OPTIONS: &[(&str, &str)] = &[
    ("Bulgarian (bg)", "bg"),
    ("Czech (cs)", "cs"),
    ("Danish (da)", "da"),
    ("German (de)", "de"),
    ("Greek (el)", "el"),
    ("Spanish (es)", "es"),
    ("Estonian (et)", "et"),
    ("Finnish (fi)", "fi"),
    ("French (fr)", "fr"),
    ("Hungarian (hu)", "hu"),
    ("Indonesian (id)", "id"),
    ("Italian (it)", "it"),
    ("Japanese (ja)", "ja"),
    ("Korean (ko)", "ko"),
    ("Lithuanian (lt)", "lt"),
    ("Latvian (lv)", "lv"),
    ("Norwegian Bokmal (nb)", "nb"),
    ("Dutch (nl)", "nl"),
    ("Polish (pl)", "pl"),
    ("Romanian (ro)", "ro"),
    ("Russian (ru)", "ru"),
    ("Slovak (sk)", "sk"),
    ("Slovenian (sl)", "sl"),
    ("Swedish (sv)", "sv"),
    ("Turkish (tr)", "tr"),
    ("Ukrainian (uk)", "uk"),
    ("Chinese (zh)", "zh"),
    ("English (UK) (en-GB)", "en-GB"),
    ("English (US) (en-US)", "en-US"),
    ("Portuguese (Brazil) (pt-BR)", "pt-BR"),
    ("Portuguese (Portugal) (pt-PT)", "pt-PT"),
];

// ---------------------------------------------------------------------------
// i18n helpers
// ---------------------------------------------------------------------------

fn format_i18n(template: &str, params: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in params {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

fn t(ctx: &Context, api: &WoxApi, key: &str, params: &[(&str, &str)]) -> String {
    let translated = api.get_translation(ctx, key);
    let template = if translated.is_empty() {
        key.to_string()
    } else {
        translated
    };
    format_i18n(&template, params)
}

// ---------------------------------------------------------------------------
// Language & script detection
// ---------------------------------------------------------------------------

/// Region-less lowercase language code, e.g. "en-US" -> "en".
fn language_family(code: &str) -> String {
    code.split('-').next().unwrap_or(code).to_ascii_lowercase()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Cjk,
    Kana,
    Hangul,
    Cyrillic,
    Greek,
    Latin,
}

fn script_for_language(family: &str) -> Option<Script> {
    match family {
        "zh" => Some(Script::Cjk),
        "ja" => Some(Script::Kana),
        "ko" => Some(Script::Hangul),
        "ru" | "uk" | "bg" => Some(Script::Cyrillic),
        "el" => Some(Script::Greek),
        "en" | "de" | "fr" | "es" | "pt" | "it" | "nl" | "da" | "sv" | "nb" | "fi" | "et"
        | "lt" | "lv" | "pl" | "cs" | "sk" | "sl" | "ro" | "hu" | "id" | "tr" => {
            Some(Script::Latin)
        }
        _ => None,
    }
}

fn detect_script(text: &str) -> Option<Script> {
    let (mut cjk, mut latin, mut cyrillic, mut hangul, mut kana, mut greek, mut total) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    for ch in text.chars() {
        if ch.is_whitespace() {
            continue;
        }
        total += 1;
        let code = ch as u32;
        if (0x4e00..=0x9fff).contains(&code)
            || (0x3400..=0x4dbf).contains(&code)
            || (0xf900..=0xfaff).contains(&code)
        {
            cjk += 1;
        } else if (0x3040..=0x309f).contains(&code) || (0x30a0..=0x30ff).contains(&code) {
            kana += 1;
        } else if (0xac00..=0xd7af).contains(&code) {
            hangul += 1;
        } else if (0x0400..=0x04ff).contains(&code) {
            cyrillic += 1;
        } else if (0x0370..=0x03ff).contains(&code) {
            greek += 1;
        } else if (0x41..=0x5a).contains(&code)
            || (0x61..=0x7a).contains(&code)
            || (0xc0..=0x24f).contains(&code)
        {
            latin += 1;
        }
    }
    if total == 0 {
        return None;
    }
    let ratio = |n: usize| n as f64 / total as f64;
    // Japanese mixes kana with CJK ideographs.
    if kana > 0 && ratio(kana + cjk) > 0.3 {
        return Some(Script::Kana);
    }
    if ratio(cjk) > 0.3 {
        return Some(Script::Cjk);
    }
    if ratio(hangul) > 0.3 {
        return Some(Script::Hangul);
    }
    if ratio(cyrillic) > 0.3 {
        return Some(Script::Cyrillic);
    }
    if ratio(greek) > 0.3 {
        return Some(Script::Greek);
    }
    if ratio(latin) > 0.5 {
        return Some(Script::Latin);
    }
    None
}

fn normalize_for_compare(text: &str) -> String {
    const PUNCTUATION: &str = ".,!?;:()\"'[]{}<>`~@#$%^&*+=|\\/，。！？；：（）【】《》、“”‘’";
    let stripped: String = text
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !PUNCTUATION.contains(*c))
        .collect();
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_likely_unchanged(input: &str, output: &str) -> bool {
    normalize_for_compare(input) == normalize_for_compare(output)
}

/// Dice coefficient over character bigrams. Works on chars so CJK text is never split mid-codepoint.
fn text_similarity(input: &str, output: &str) -> f64 {
    let a: Vec<char> = normalize_for_compare(input).chars().collect();
    let b: Vec<char> = normalize_for_compare(output).chars().collect();
    if a == b {
        return 1.0;
    }
    if a.len() < 2 || b.len() < 2 {
        return 0.0;
    }
    let mut b_grams: HashMap<(char, char), usize> = HashMap::new();
    for pair in b.windows(2) {
        *b_grams.entry((pair[0], pair[1])).or_insert(0) += 1;
    }
    let mut a_grams: HashMap<(char, char), usize> = HashMap::new();
    for pair in a.windows(2) {
        *a_grams.entry((pair[0], pair[1])).or_insert(0) += 1;
    }
    let overlap: usize = a_grams
        .iter()
        .map(|(gram, count)| (*count).min(b_grams.get(gram).copied().unwrap_or(0)))
        .sum();
    (2 * overlap) as f64 / ((a.len() - 1) + (b.len() - 1)) as f64
}

// ---------------------------------------------------------------------------
// DeepL client
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Translation {
    text: String,
    detected_source: String,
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

fn endpoint_for_key(auth_key: &str) -> &'static str {
    // Free-plan keys end with ":fx" and must use the free API host.
    if auth_key.trim().ends_with(":fx") {
        FREE_ENDPOINT
    } else {
        PRO_ENDPOINT
    }
}

fn parse_translation(body: &str) -> Result<Translation, String> {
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
    })
}

fn parse_error_message(status: i32, body: &str) -> String {
    if let Ok(err) = serde_json::from_str::<DeepLError>(body) {
        if !err.message.is_empty() {
            return format!("{} (HTTP {status})", err.message);
        }
    }
    format!("HTTP {status}")
}

fn translate_text(
    ctx: &Context,
    api: &WoxApi,
    auth_key: &str,
    text: &str,
    target: &str,
) -> Result<Translation, String> {
    let body = serde_json::json!({
        "text": [text],
        "target_lang": target.to_ascii_uppercase(),
    })
    .to_string();
    let res = api.http_fetch(
        ctx,
        HttpFetchOption::new(endpoint_for_key(auth_key))
            .method("POST")
            .header("Authorization", format!("DeepL-Auth-Key {}", auth_key.trim()))
            .header("Content-Type", "application/json")
            .header("User-Agent", "Wox.Plugin.DeepL/1.0.0")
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
    parse_translation(&res.body)
}

// ---------------------------------------------------------------------------
// Translation direction
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Translated(String),
    /// The source language was detected but is neither language of the configured pair.
    OnlyPairSupported { detected_source: String },
}

/// Decides between Language A and B and translates. `translate(target)` performs one DeepL call.
fn translate_between_pair(
    text: &str,
    language_a: &str,
    language_b: &str,
    translate: &mut dyn FnMut(&str) -> Result<Translation, String>,
) -> Result<Outcome, String> {
    let family_a = language_family(language_a);
    let family_b = language_family(language_b);

    // Different scripts let us pick the direction locally and save an API call.
    let detected = detect_script(text);
    let script_a = script_for_language(&family_a);
    let script_b = script_for_language(&family_b);
    if let Some(detected) = detected {
        if script_a != script_b && (Some(detected) == script_a || Some(detected) == script_b) {
            let target = if Some(detected) == script_a {
                language_b
            } else {
                language_a
            };
            return Ok(Outcome::Translated(translate(target)?.text));
        }
    }

    let to_a = translate(language_a)?;
    let detected_family = language_family(&to_a.detected_source);
    if detected_family == family_b {
        return Ok(Outcome::Translated(to_a.text));
    }
    if detected_family == family_a {
        return Ok(Outcome::Translated(translate(language_b)?.text));
    }

    // Detection can be noisy for short text: translate both ways and see which side is unchanged.
    let to_b = translate(language_b)?;
    let unchanged_a = is_likely_unchanged(text, &to_a.text);
    let unchanged_b = is_likely_unchanged(text, &to_b.text);
    if unchanged_a && !unchanged_b {
        return Ok(Outcome::Translated(to_b.text));
    }
    if unchanged_b && !unchanged_a {
        return Ok(Outcome::Translated(to_a.text));
    }
    let similarity_a = text_similarity(text, &to_a.text);
    let similarity_b = text_similarity(text, &to_b.text);
    if (similarity_a - similarity_b).abs() >= SIMILARITY_GAP {
        let chosen = if similarity_a < similarity_b { to_a } else { to_b };
        return Ok(Outcome::Translated(chosen.text));
    }
    Ok(Outcome::OnlyPairSupported {
        detected_source: to_a.detected_source,
    })
}

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

/// Everything an action needs, captured by value because settings may change between queries.
struct Job {
    auth_key: String,
    language_a: String,
    language_b: String,
    text: String,
}

fn update_preview(
    ctx: &Context,
    api: &WoxApi,
    result_id: &str,
    text: String,
    actions: Option<Vec<QueryResultAction>>,
) {
    let mut update = UpdatableResult::new(result_id).with_preview(WoxPreview::text(text));
    if let Some(actions) = actions {
        update = update.with_actions(actions);
    }
    api.update_result(ctx, update);
}

/// Shows the translation with a Copy action so the user can paste it elsewhere.
fn show_translation(ctx: &Context, api: &WoxApi, result_id: &str, translated: String) {
    let copy_name = t(ctx, api, "action_copy", &[]);
    let text = translated.clone();
    let copy = api
        .action(ctx, copy_name, move |action_ctx, api, _| {
            api.copy(action_ctx, CopyParams::text(text.clone()));
        })
        .with_default(true);
    update_preview(ctx, api, result_id, translated, Some(vec![copy]));
}

fn show_error(ctx: &Context, api: &WoxApi, result_id: &str, error: String) {
    let message = t(ctx, api, "msg_translation_failed", &[("errorMessage", &error)]);
    update_preview(ctx, api, result_id, message, None);
}

fn run_auto_translate(ctx: &Context, api: &WoxApi, result_id: &str, job: &Job) {
    let text = job.text.trim();
    if text.is_empty() {
        return;
    }
    if language_family(&job.language_a) == language_family(&job.language_b) {
        let message = t(
            ctx,
            api,
            "msg_invalid_language_pair",
            &[("languageA", &job.language_a), ("languageB", &job.language_b)],
        );
        update_preview(ctx, api, result_id, message, None);
        return;
    }
    let translating = t(ctx, api, "msg_translating", &[]);
    update_preview(ctx, api, result_id, translating, None);

    let mut translate = |target: &str| translate_text(ctx, api, &job.auth_key, text, target);
    match translate_between_pair(text, &job.language_a, &job.language_b, &mut translate) {
        Ok(Outcome::Translated(translated)) => show_translation(ctx, api, result_id, translated),
        Ok(Outcome::OnlyPairSupported { detected_source }) => {
            let message = t(
                ctx,
                api,
                "msg_only_pair_supported",
                &[
                    ("detectedSourceLang", &detected_source),
                    ("languageA", &job.language_a),
                    ("languageB", &job.language_b),
                ],
            );
            update_preview(ctx, api, result_id, message, None);
        }
        Err(error) => show_error(ctx, api, result_id, error),
    }
}

fn run_targeted_translate(ctx: &Context, api: &WoxApi, result_id: &str, job: &Job, target: &str) {
    let text = job.text.trim();
    if text.is_empty() {
        return;
    }
    let translating = t(ctx, api, "msg_translating", &[]);
    update_preview(ctx, api, result_id, translating, None);
    match translate_text(ctx, api, &job.auth_key, text, target) {
        Ok(translation) => show_translation(ctx, api, result_id, translation.text),
        Err(error) => show_error(ctx, api, result_id, error),
    }
}

fn target_language_form(label: &str, default_value: &str) -> serde_json::Value {
    let options: Vec<serde_json::Value> = TARGET_LANGUAGE_OPTIONS
        .iter()
        .map(|(name, value)| serde_json::json!({ "Label": name, "Value": value }))
        .collect();
    serde_json::json!({
        "Type": "select",
        "Value": {
            "Key": "targetLanguage",
            "Label": label,
            "DefaultValue": default_value,
            "Options": options,
        },
        "DisabledInPlatforms": [],
        "IsPlatformSpecific": false,
    })
}

fn setting_or_default(value: String, default: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        default.to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Default)]
pub struct DeepLPlugin;

impl WoxPlugin for DeepLPlugin {
    fn init(&mut self, ctx: &Context, api: &WoxApi, _params: InitParams) -> Result<(), String> {
        if api.get_setting(ctx, "key").trim().is_empty() {
            let message = t(ctx, api, "log_set_api_key_in_settings", &[]);
            api.log(ctx, LogLevel::Warning, message);
        }
        Ok(())
    }

    fn query(&mut self, ctx: &Context, api: &WoxApi, query: Query) -> Result<QueryResponse, String> {
        let text = match query.query_type {
            QueryType::Selection => query.selection.text.clone(),
            _ => query.search.clone(),
        };
        if text.is_empty() {
            return Ok(QueryResponse::default());
        }

        // Settings are read per query so changes apply immediately, without change callbacks.
        let auth_key = api.get_setting(ctx, "key").trim().to_string();
        let icon = WoxImage::relative_path("images/app.png");
        if auth_key.is_empty() {
            let result = QueryResult::new(t(ctx, api, "msg_api_key_not_set", &[]))
                .with_icon(icon)
                .with_preview(WoxPreview::text(t(ctx, api, "msg_set_api_key_in_settings", &[])));
            return Ok(QueryResponse::from_results(vec![result]));
        }

        let language_a = setting_or_default(api.get_setting(ctx, "languageA"), DEFAULT_LANGUAGE_A);
        let language_b = setting_or_default(api.get_setting(ctx, "languageB"), DEFAULT_LANGUAGE_B);
        let job = Arc::new(Job {
            auth_key,
            language_a: language_a.clone(),
            language_b: language_b.clone(),
            text: text.clone(),
        });

        let translate_job = job.clone();
        let translate_action = api
            .action(ctx, t(ctx, api, "action_translate", &[]), move |ctx, api, action: ActionContext| {
                run_auto_translate(ctx, api, &action.result_id, &translate_job);
            })
            .with_default(true)
            .with_prevent_hide(true);

        let target_job = job.clone();
        let target_action = api
            .form_action(
                ctx,
                t(ctx, api, "action_translate_with_target", &[]),
                move |ctx, api, form: FormActionContext| {
                    let target = form
                        .values
                        .get("targetLanguage")
                        .filter(|v| !v.is_empty())
                        .cloned()
                        .unwrap_or_else(|| target_job.language_b.clone());
                    run_targeted_translate(ctx, api, &form.result_id, &target_job, &target);
                },
            )
            .with_prevent_hide(true)
            .with_form(vec![target_language_form(
                &t(ctx, api, "form_target_language_label", &[]),
                &language_b,
            )]);

        let between = t(
            ctx,
            api,
            "translate_between",
            &[("languageA", &language_a), ("languageB", &language_b)],
        );
        let result = QueryResult::new(t(ctx, api, "result_title_translate", &[]))
            .with_icon(icon)
            .with_tails(vec![QueryResultTail::text(between)])
            .with_preview(WoxPreview::text(text))
            .with_actions(vec![translate_action, target_action]);
        Ok(QueryResponse::from_results(vec![result]))
    }
}

export_wox_plugin!(DeepLPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(text: &str, detected: &str) -> Translation {
        Translation {
            text: text.to_string(),
            detected_source: detected.to_string(),
        }
    }

    #[test]
    fn endpoint_follows_key_plan() {
        assert_eq!(endpoint_for_key("abc:fx"), FREE_ENDPOINT);
        assert_eq!(endpoint_for_key(" abc:fx "), FREE_ENDPOINT);
        assert_eq!(endpoint_for_key("abc"), PRO_ENDPOINT);
    }

    #[test]
    fn language_family_drops_region() {
        assert_eq!(language_family("en-US"), "en");
        assert_eq!(language_family("PT-br"), "pt");
        assert_eq!(language_family("zh"), "zh");
    }

    #[test]
    fn detects_scripts() {
        assert_eq!(detect_script("你好世界"), Some(Script::Cjk));
        assert_eq!(detect_script("こんにちは世界"), Some(Script::Kana));
        assert_eq!(detect_script("안녕하세요"), Some(Script::Hangul));
        assert_eq!(detect_script("Привет мир"), Some(Script::Cyrillic));
        assert_eq!(detect_script("Γειά σου"), Some(Script::Greek));
        assert_eq!(detect_script("hello world"), Some(Script::Latin));
        assert_eq!(detect_script("  "), None);
        assert_eq!(detect_script("123 456"), None);
    }

    #[test]
    fn similarity_is_char_safe() {
        assert_eq!(text_similarity("你好，世界", "你好世界"), 1.0);
        assert!(text_similarity("你好世界", "再见朋友") < 0.2);
        assert_eq!(text_similarity("a", "b"), 0.0);
        assert!(is_likely_unchanged("Hello, World!", "hello world"));
    }

    #[test]
    fn i18n_placeholders_are_replaced() {
        assert_eq!(
            format_i18n("{languageA} <-> {languageB}", &[("languageA", "en"), ("languageB", "zh")]),
            "en <-> zh"
        );
        assert_eq!(format_i18n("{missing}", &[]), "{missing}");
    }

    #[test]
    fn parses_deepl_payloads() {
        let ok = r#"{"translations":[{"detected_source_language":"EN","text":"你好"}]}"#;
        assert_eq!(parse_translation(ok).unwrap(), fake("你好", "EN"));
        assert!(parse_translation(r#"{"translations":[]}"#).is_err());
        assert_eq!(
            parse_error_message(403, r#"{"message":"Forbidden"}"#),
            "Forbidden (HTTP 403)"
        );
        assert_eq!(parse_error_message(500, "oops"), "HTTP 500");
    }

    #[test]
    fn different_scripts_need_a_single_call() {
        let mut calls = Vec::new();
        let mut translate = |target: &str| {
            calls.push(target.to_string());
            Ok(fake("你好", "EN"))
        };
        let outcome = translate_between_pair("hello", "en-US", "zh", &mut translate).unwrap();
        assert_eq!(outcome, Outcome::Translated("你好".to_string()));
        assert_eq!(calls, vec!["zh"]);
    }

    #[test]
    fn same_script_falls_back_to_detected_language() {
        // French <-> English share a script, so DeepL's detection decides the direction.
        let mut translate = |target: &str| match target {
            "en-US" => Ok(fake("hello", "FR")),
            _ => Ok(fake("bonjour", "FR")),
        };
        let outcome = translate_between_pair("bonjour", "en-US", "fr", &mut translate).unwrap();
        assert_eq!(outcome, Outcome::Translated("hello".to_string()));
    }

    #[test]
    fn unrelated_language_is_rejected() {
        let mut translate = |target: &str| match target {
            "en-US" => Ok(fake("some english", "DE")),
            _ => Ok(fake("quelque chose", "DE")),
        };
        let outcome =
            translate_between_pair("etwas ganz anderes", "en-US", "fr", &mut translate).unwrap();
        assert_eq!(
            outcome,
            Outcome::OnlyPairSupported {
                detected_source: "DE".to_string()
            }
        );
    }

    #[test]
    fn target_form_lists_every_language() {
        let form = target_language_form("Target", "zh");
        assert_eq!(form["Value"]["Options"].as_array().unwrap().len(), 31);
        assert_eq!(form["Value"]["DefaultValue"], "zh");
    }
}
