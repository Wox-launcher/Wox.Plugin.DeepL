mod deepl;
mod icons;
mod languages;
mod popup;
mod view;

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{Arc, Mutex};
use wox_plugin::{
    export_wox_plugin, ActionContext, Context, CopyParams, DeleteCacheOption, FormActionContext,
    InitParams, InvokePluginToolHandlerOption, InvokePluginToolHandlerResult, LogLevel,
    PluginQueryHotkey, PluginResult, PromptQueryHotkeyOption, Query, QueryLayout, QueryRefinement,
    QueryRefinementOption, QueryResponse, QueryResult, QueryResultAction, QueryResultPayload,
    QueryResultTail, QueryType, ReadCacheOption, ResultPayloadType, ShowToastMsgOption,
    UpdatableResult, WoxApi, WoxImage, WoxPlugin, WoxPreview, WoxViewPreviewEvent,
    WriteCacheOption,
};

use deepl::{
    current_unix_secs, fetch_usage, reset_countdown, translate_text, ResetCountdown, Usage,
};
use languages::{language_short_name, parse_inline_target, TARGET_LANGUAGE_OPTIONS};
use popup::{open_popup_and_translate, paste_with_fallback, run_replace_flow, run_translation, PopupManager};
use view::{
    build_home_view, build_translation_view, format_number, HomeViewLabels, HomeViewState,
    HotkeySetupStatus, TranslationStatus, TranslationViewLabels, TranslationViewState,
};

const USAGE_CACHE_KEY: &str = "usage";
const USAGE_CACHE_TTL_SECS: i64 = 1800;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct CachedUsage {
    usage: Usage,
    fetched_at: i64,
}

fn load_cached_usage(ctx: &Context, api: &WoxApi) -> Option<CachedUsage> {
    let res = api.read_cache(ctx, ReadCacheOption::new(USAGE_CACHE_KEY));
    if !res.success || !res.found || res.data.trim().is_empty() {
        return None;
    }
    serde_json::from_str(&res.data).ok()
}

fn save_cached_usage(ctx: &Context, api: &WoxApi, usage: &Usage, fetched_at: i64) {
    let payload = CachedUsage {
        usage: usage.clone(),
        fetched_at,
    };
    if let Ok(data) = serde_json::to_string(&payload) {
        let _ = api.write_cache(ctx, WriteCacheOption::new(USAGE_CACHE_KEY, data));
    }
}

fn clear_cached_usage(ctx: &Context, api: &WoxApi, state: &Arc<Mutex<PluginState>>) {
    {
        let mut guard = state.lock().unwrap();
        guard.usage = None;
        guard.usage_fetched_at = None;
        guard.usage_error = None;
    }
    let _ = api.delete_cache(ctx, DeleteCacheOption::new(USAGE_CACHE_KEY));
}

const DEFAULT_NATIVE_LANGUAGE: &str = "zh";
const DEFAULT_FOREIGN_LANGUAGE: &str = "en-US";
const DEFAULT_FORMALITY: &str = "default";
const DEFAULT_SELECTION_ACTION: &str = "inline";
const DEFAULT_TRIGGER_KEYWORD: &str = "deepl";

const HOME_DOC_ID: &str = "deepl-home-view";
const TRANSLATION_DOC_ID: &str = "deepl-translation-view";

const REFINEMENT_TARGET_ID: &str = "target";

// ---------------------------------------------------------------------------
// Shared helpers & Settings
// ---------------------------------------------------------------------------

pub fn format_i18n(template: &str, params: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in params {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

pub fn t(ctx: &Context, api: &WoxApi, key: &str, params: &[(&str, &str)]) -> String {
    let translated = api.get_translation(ctx, key);
    let template = if translated.is_empty() {
        key.to_string()
    } else {
        translated
    };
    format_i18n(&template, params)
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub auth_key: String,
    pub native_language: String,
    pub foreign_language: String,
    pub formality: String,
    pub selection_default_action: String,
}

fn setting_or_default(value: String, default: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        default.to_string()
    } else {
        trimmed.to_string()
    }
}

fn normalize_selection_default_action(value: &str) -> &'static str {
    match value.trim() {
        "show" => "show",
        "replace" => "replace",
        _ => DEFAULT_SELECTION_ACTION,
    }
}

fn load_settings(ctx: &Context, api: &WoxApi) -> Settings {
    let auth_key = api.get_setting(ctx, "key").trim().to_string();
    // Backward compatibility: fall back to old languageB/languageA when new keys are empty.
    let native_raw = api.get_setting(ctx, "nativeLanguage");
    let native_language = if !native_raw.trim().is_empty() {
        native_raw.trim().to_string()
    } else {
        setting_or_default(api.get_setting(ctx, "languageB"), DEFAULT_NATIVE_LANGUAGE)
    };
    let foreign_raw = api.get_setting(ctx, "foreignLanguage");
    let foreign_language = if !foreign_raw.trim().is_empty() {
        foreign_raw.trim().to_string()
    } else {
        setting_or_default(api.get_setting(ctx, "languageA"), DEFAULT_FOREIGN_LANGUAGE)
    };
    let formality = setting_or_default(api.get_setting(ctx, "formality"), DEFAULT_FORMALITY);
    let selection_default_action = setting_or_default(
        api.get_setting(ctx, "selectionDefaultAction"),
        DEFAULT_SELECTION_ACTION,
    );
    Settings {
        auth_key,
        native_language,
        foreign_language,
        formality,
        selection_default_action,
    }
}

fn platform_hotkey(platform: &str, key: &str) -> String {
    let modifier = if platform.eq_ignore_ascii_case("darwin") || platform.eq_ignore_ascii_case("macos")
    {
        "cmd+shift+"
    } else {
        "ctrl+shift+"
    };
    format!("{modifier}{key}")
}

// ---------------------------------------------------------------------------
// Query Hotkey classification
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeepLHotkeyKind {
    Show,
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HotkeyMatch {
    status: HotkeySetupStatus,
    matched_query: Option<String>,
}

fn collect_trigger_keywords(ctx: &Context, api: &WoxApi, fallback_kw: &str) -> Vec<String> {
    let mut seen = Vec::<String>::new();
    let mut push = |raw: &str| {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "*" {
            return;
        }
        if !seen.iter().any(|k| k.eq_ignore_ascii_case(trimmed)) {
            seen.push(trimmed.to_string());
        }
    };
    for kw in api.get_trigger_keywords(ctx).trigger_keywords {
        push(&kw);
    }
    push(fallback_kw);
    seen
}

fn strip_trigger_keyword_prefix<'a>(
    query_lower: &'a str,
    keywords_lower: &[String],
) -> Option<&'a str> {
    for kw in keywords_lower {
        if let Some(rest) = query_lower.strip_prefix(kw.as_str()) {
            if rest.starts_with(|c: char| c == ' ' || c == '\t') {
                return Some(rest.trim_start());
            }
        }
    }
    None
}

fn match_query_hotkey(
    hotkeys: &[PluginQueryHotkey],
    trigger_keywords: &[String],
    kind: DeepLHotkeyKind,
) -> HotkeyMatch {
    let mut keywords_lower: Vec<String> = trigger_keywords
        .iter()
        .map(|kw| kw.trim().to_ascii_lowercase())
        .filter(|kw| !kw.is_empty() && kw != "*")
        .collect();
    keywords_lower.sort_by_key(|kw| std::cmp::Reverse(kw.len()));

    let verbs: &[&str] = match kind {
        DeepLHotkeyKind::Show => &["show", "s", "pop"],
        DeepLHotkeyKind::Replace => &["replace", "r"],
    };

    let mut fallback: Option<HotkeyMatch> = None;
    for hk in hotkeys {
        let q_trimmed = hk.query.trim();
        let q = q_trimmed.to_ascii_lowercase();
        let Some(rest) = strip_trigger_keyword_prefix(&q, &keywords_lower) else {
            continue;
        };
        let matched = verbs.iter().any(|verb| {
            rest == *verb
                || rest.starts_with(&format!("{verb} "))
                || rest.starts_with(&format!("{verb}\t"))
        });
        if !matched {
            continue;
        }
        if hk.hotkey.trim().is_empty() {
            continue;
        }
        if !hk.disabled && hk.is_silent_execution {
            return HotkeyMatch {
                status: HotkeySetupStatus::Configured(hk.hotkey.clone()),
                matched_query: Some(q_trimmed.to_string()),
            };
        }
        if hk.disabled {
            fallback = Some(HotkeyMatch {
                status: HotkeySetupStatus::Disabled(hk.hotkey.clone()),
                matched_query: Some(q_trimmed.to_string()),
            });
        } else if !hk.is_silent_execution
            && !matches!(
                fallback.as_ref().map(|m| &m.status),
                Some(HotkeySetupStatus::Disabled(_))
            )
        {
            fallback = Some(HotkeyMatch {
                status: HotkeySetupStatus::NotSilent(hk.hotkey.clone()),
                matched_query: Some(q_trimmed.to_string()),
            });
        }
    }
    fallback.unwrap_or(HotkeyMatch {
        status: HotkeySetupStatus::Unconfigured,
        matched_query: None,
    })
}

fn classify_query_hotkey(
    hotkeys: &[PluginQueryHotkey],
    trigger_keywords: &[String],
    kind: DeepLHotkeyKind,
) -> HotkeySetupStatus {
    match_query_hotkey(hotkeys, trigger_keywords, kind).status
}

fn status_text_and_button(
    ctx: &Context,
    api: &WoxApi,
    status: &HotkeySetupStatus,
) -> (String, String) {
    match status {
        HotkeySetupStatus::Unconfigured => (
            t(ctx, api, "onboarding_status_unconfigured", &[]),
            t(ctx, api, "onboarding_btn_setup", &[]),
        ),
        HotkeySetupStatus::Configured(hotkey) => (
            t(ctx, api, "onboarding_status_configured", &[("hotkey", hotkey)]),
            t(ctx, api, "action_edit_hotkey", &[]),
        ),
        HotkeySetupStatus::Disabled(hotkey) => (
            t(ctx, api, "onboarding_status_disabled", &[("hotkey", hotkey)]),
            t(ctx, api, "action_fix_hotkey", &[]),
        ),
        HotkeySetupStatus::NotSilent(hotkey) => (
            t(ctx, api, "onboarding_status_not_silent", &[("hotkey", hotkey)]),
            t(ctx, api, "action_fix_hotkey", &[]),
        ),
    }
}

fn prompt_hotkey(ctx: &Context, api: &WoxApi, trigger_keyword: &str, kind: DeepLHotkeyKind) {
    let (name_key, verb) = match kind {
        DeepLHotkeyKind::Show => ("hotkey_name_show", "show"),
        DeepLHotkeyKind::Replace => ("hotkey_name_replace", "replace"),
    };
    let name = t(ctx, api, name_key, &[]);
    let hotkeys = api.list_query_hotkeys(ctx).hotkeys;
    let trigger_keywords = collect_trigger_keywords(ctx, api, trigger_keyword);
    let matched = match_query_hotkey(&hotkeys, &trigger_keywords, kind);
    let query = matched
        .matched_query
        .unwrap_or_else(|| format!("{trigger_keyword} {verb} {{wox:selected_text}}"));
    let res = api.prompt_query_hotkey(ctx, PromptQueryHotkeyOption::new(name, query).silent(true));
    if !res.success && !res.err_msg.is_empty() {
        api.show_toast_msg(ctx, ShowToastMsgOption::new(res.err_msg));
    }
}

// ---------------------------------------------------------------------------
// State & view helpers
// ---------------------------------------------------------------------------

#[derive(Default)]
struct PluginState {
    platform: String,
    usage: Option<Usage>,
    usage_fetched_at: Option<i64>,
    usage_loading: bool,
    usage_error: Option<String>,
    home_trigger_keyword: String,
    active_result_id: String,
    active_translation: Option<TranslationViewState>,
    active_settings: Option<Settings>,
    popup: Arc<Mutex<PopupManager>>,
}

fn format_usage_tooltip(
    ctx: &Context,
    api: &WoxApi,
    usage: Option<&Usage>,
    error: Option<&str>,
    clickable: bool,
) -> String {
    if let Some(err) = error {
        return t(ctx, api, "tooltip_usage_error", &[("error", err)]);
    }
    let Some(u) = usage else {
        let key = if clickable {
            "tooltip_usage_indicator_click"
        } else {
            "tooltip_usage_indicator"
        };
        return t(ctx, api, key, &[]);
    };
    let ratio = if u.character_limit > 0 {
        (u.character_count as f64 / u.character_limit as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let pct = ((ratio * 100.0).round() as u64).to_string();
    let used = format_number(u.character_count);
    let limit = format_number(u.character_limit);

    let reset_text = u
        .end_time
        .as_deref()
        .and_then(|end| current_unix_secs().and_then(|now| reset_countdown(end, now)))
        .map(|cd| match cd {
            ResetCountdown::Soon => t(ctx, api, "usage_reset_soon", &[]),
            ResetCountdown::LessThanOneDay => t(ctx, api, "usage_reset_lt_day", &[]),
            ResetCountdown::Days(1) => t(ctx, api, "usage_reset_one_day", &[]),
            ResetCountdown::Days(days) => {
                let d = days.to_string();
                t(ctx, api, "usage_reset_days", &[("days", &d)])
            }
        });

    if let Some(reset) = reset_text {
        t(
            ctx,
            api,
            "tooltip_usage_detail_reset",
            &[
                ("used", &used),
                ("limit", &limit),
                ("percent", &pct),
                ("reset", &reset),
            ],
        )
    } else {
        t(
            ctx,
            api,
            "tooltip_usage_detail",
            &[("used", &used), ("limit", &limit), ("percent", &pct)],
        )
    }
}

fn build_home_labels(
    ctx: &Context,
    api: &WoxApi,
    state: &HomeViewState,
) -> HomeViewLabels {
    let (show_status_text, show_button_label) =
        status_text_and_button(ctx, api, &state.show_hotkey_status);
    let (replace_status_text, replace_button_label) =
        status_text_and_button(ctx, api, &state.replace_hotkey_status);
    HomeViewLabels {
        type_hint: t(ctx, api, "onboarding_type_hint", &[]),
        usage_label: t(ctx, api, "label_usage", &[]),
        usage_loading: t(ctx, api, "label_usage_loading", &[]),
        usage_tooltip: format_usage_tooltip(
            ctx,
            api,
            state.usage.as_ref(),
            state.usage_error.as_deref(),
            true,
        ),
        show_title: t(ctx, api, "onboarding_show_title", &[]),
        show_desc: t(ctx, api, "onboarding_show_desc", &[]),
        show_status_text,
        show_button_label,
        replace_title: t(ctx, api, "onboarding_replace_title", &[]),
        replace_desc: t(ctx, api, "onboarding_replace_desc", &[]),
        replace_status_text,
        replace_button_label,
        demo_show_source: t(ctx, api, "demo_show_source", &[]),
        demo_show_translated: t(ctx, api, "demo_show_translated", &[]),
        demo_replace_source: t(ctx, api, "demo_replace_source", &[]),
        demo_replace_translated: t(ctx, api, "demo_replace_translated", &[]),
        demo_translating: t(ctx, api, "demo_translating", &[]),
    }
}

fn build_home_json(
    ctx: &Context,
    api: &WoxApi,
    state: &Arc<Mutex<PluginState>>,
    trigger_keyword: &str,
) -> String {
    let settings = load_settings(ctx, api);
    let hotkeys = api.list_query_hotkeys(ctx).hotkeys;
    let trigger_keywords = collect_trigger_keywords(ctx, api, trigger_keyword);
    let show_hotkey_status =
        classify_query_hotkey(&hotkeys, &trigger_keywords, DeepLHotkeyKind::Show);
    let replace_hotkey_status =
        classify_query_hotkey(&hotkeys, &trigger_keywords, DeepLHotkeyKind::Replace);
    let (usage, usage_loading, usage_error) = {
        let guard = state.lock().unwrap();
        (
            guard.usage.clone(),
            guard.usage_loading,
            guard.usage_error.clone(),
        )
    };
    let view_state = HomeViewState {
        native_lang: settings.native_language,
        foreign_lang: settings.foreign_language,
        usage,
        usage_loading,
        usage_error,
        show_hotkey_status,
        replace_hotkey_status,
    };
    let labels = build_home_labels(ctx, api, &view_state);
    build_home_view(&view_state, &labels).to_string()
}

fn build_translation_labels(
    ctx: &Context,
    api: &WoxApi,
    state: &TranslationViewState,
) -> TranslationViewLabels {
    TranslationViewLabels {
        auto_label: t(ctx, api, "label_auto", &[]),
        translating: t(ctx, api, "msg_translating", &[]),
        ready_hint: t(ctx, api, "msg_ready_to_translate", &[]),
        retry_hint: t(ctx, api, "msg_retry_hint", &[]),
        usage_label: t(ctx, api, "label_usage", &[]),
        usage_loading: t(ctx, api, "label_usage_loading", &[]),
        usage_tooltip: format_usage_tooltip(
            ctx,
            api,
            state.usage.as_ref(),
            state.usage_error.as_deref(),
            false,
        ),
    }
}

fn target_refinement(
    ctx: &Context,
    api: &WoxApi,
    platform: &str,
    native_lang: &str,
    foreign_lang: &str,
) -> QueryRefinement {
    let auto_title = t(
        ctx,
        api,
        "refinement_target_auto",
        &[
            ("native", &language_short_name(native_lang)),
            ("foreign", &language_short_name(foreign_lang)),
        ],
    );
    let mut options = Vec::with_capacity(TARGET_LANGUAGE_OPTIONS.len() + 1);
    options.push(QueryRefinementOption::new("auto", auto_title));
    for opt in TARGET_LANGUAGE_OPTIONS {
        let keywords: Vec<String> = opt.keywords.iter().map(|k| k.to_string()).collect();
        options.push(QueryRefinementOption::new(opt.code, opt.label).with_keywords(keywords));
    }
    QueryRefinement::single_select(
        REFINEMENT_TARGET_ID,
        t(ctx, api, "refinement_target_title", &[]),
        options,
    )
    .with_hotkey(platform_hotkey(platform, "l"))
    .with_default_value(vec!["auto".to_string()])
}

fn target_language_form(label: &str, default_value: &str) -> serde_json::Value {
    let options: Vec<serde_json::Value> = TARGET_LANGUAGE_OPTIONS
        .iter()
        .map(|opt| serde_json::json!({ "Label": opt.label, "Value": opt.code }))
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

fn update_translation_preview(
    ctx: &Context,
    api: &WoxApi,
    result_id: &str,
    view_state: &TranslationViewState,
    actions: Option<Vec<QueryResultAction>>,
    payload_text: Option<String>,
) {
    let labels = build_translation_labels(ctx, api, view_state);
    let data = build_translation_view(view_state, &labels).to_string();
    let mut update =
        UpdatableResult::new(result_id).with_preview(WoxPreview::wox_view(TRANSLATION_DOC_ID, data));
    if let Some(actions) = actions {
        update = update.with_actions(actions);
    }
    if let Some(text) = payload_text {
        update = update.with_payloads(vec![QueryResultPayload {
            payload_type: ResultPayloadType::Text,
            text,
            ..Default::default()
        }]);
    }
    api.update_result(ctx, update);
}

fn build_translated_actions(
    ctx: &Context,
    api: &WoxApi,
    state: &Arc<Mutex<PluginState>>,
    settings: Settings,
    source_text: String,
    translated_text: String,
    selected_target: String,
) -> Vec<QueryResultAction> {
    let platform = state.lock().unwrap().platform.clone();

    let copy_text = translated_text.clone();
    let copy_action = api
        .action(ctx, t(ctx, api, "action_copy", &[]), move |a_ctx, api, _| {
            api.copy(a_ctx, CopyParams::text(copy_text.clone()));
        })
        .with_icon(icons::copy_icon())
        .with_default(true);

    let paste_text = translated_text.clone();
    let paste_action = api
        .action(ctx, t(ctx, api, "action_paste", &[]), move |a_ctx, api, _| {
            paste_with_fallback(a_ctx, api, &paste_text);
        })
        .with_icon(icons::paste_icon())
        .with_hotkey(platform_hotkey(&platform, "v"));

    let popup_mgr = state.lock().unwrap().popup.clone();
    let popup_settings = settings.clone();
    let popup_src = source_text.clone();
    let popup_target = if selected_target == "auto" {
        None
    } else {
        Some(selected_target.clone())
    };
    let popup_action = api
        .action(
            ctx,
            t(ctx, api, "action_show_popup", &[]),
            move |a_ctx, api, _| {
                open_popup_and_translate(
                    a_ctx,
                    api,
                    &popup_mgr,
                    popup_settings.clone(),
                    popup_src.clone(),
                    popup_target.clone(),
                );
            },
        )
        .with_icon(icons::popup_icon())
        .with_hotkey(platform_hotkey(&platform, "o"));

    let orig_text = source_text.clone();
    let copy_orig = api
        .action(
            ctx,
            t(ctx, api, "action_copy_source", &[]),
            move |a_ctx, api, _| {
                api.copy(a_ctx, CopyParams::text(orig_text.clone()));
            },
        )
        .with_icon(icons::copy_original_icon());

    let re_state = state.clone();
    let retranslate_action = api
        .action(
            ctx,
            t(ctx, api, "action_retranslate", &[]),
            move |a_ctx, api, action: ActionContext| {
                execute_inline_translation(a_ctx, api, &re_state, &action.result_id);
            },
        )
        .with_icon(icons::refresh_icon())
        .with_prevent_hide(true);

    vec![
        copy_action,
        paste_action,
        popup_action,
        copy_orig,
        retranslate_action,
    ]
}

fn execute_inline_translation(
    ctx: &Context,
    api: &WoxApi,
    state: &Arc<Mutex<PluginState>>,
    result_id: &str,
) {
    let (mut view_state, settings) = {
        let mut guard = state.lock().unwrap();
        let Some(mut view) = guard.active_translation.clone() else {
            return;
        };
        let Some(settings) = guard.active_settings.clone() else {
            return;
        };
        view.status = TranslationStatus::Translating;
        guard.active_translation = Some(view.clone());
        guard.active_result_id = result_id.to_string();
        (view, settings)
    };

    update_translation_preview(ctx, api, result_id, &view_state, None, None);

    let target_override = if view_state.selected_target == "auto" {
        None
    } else {
        Some(view_state.selected_target.as_str())
    };
    match run_translation(ctx, api, &settings, &view_state.source_text, target_override) {
        Ok(res) => {
            view_state.status = TranslationStatus::Translated {
                translated_text: res.text.clone(),
                detected_source: res.detected_source,
                target_lang: res.target_lang,
            };
            state.lock().unwrap().active_translation = Some(view_state.clone());
            let actions = build_translated_actions(
                ctx,
                api,
                state,
                settings.clone(),
                view_state.source_text.clone(),
                res.text.clone(),
                view_state.selected_target.clone(),
            );
            update_translation_preview(ctx, api, result_id, &view_state, Some(actions), Some(res.text));

            let source_chars = view_state.source_text.chars().count() as u64;
            let (usage, usage_error) =
                sync_usage_after_translation(ctx, api, state, &settings, source_chars);
            view_state.usage = usage;
            view_state.usage_loading = false;
            view_state.usage_error = usage_error;
            state.lock().unwrap().active_translation = Some(view_state.clone());
            update_translation_preview(ctx, api, result_id, &view_state, None, None);
        }
        Err(error) => {
            view_state.status = TranslationStatus::Error {
                message: t(ctx, api, "msg_translation_failed", &[("errorMessage", &error)]),
            };
            state.lock().unwrap().active_translation = Some(view_state.clone());
            let retry_state = state.clone();
            let retry_action = api
                .action(
                    ctx,
                    t(ctx, api, "action_retry", &[]),
                    move |a_ctx, api, action: ActionContext| {
                        execute_inline_translation(a_ctx, api, &retry_state, &action.result_id);
                    },
                )
                .with_icon(icons::refresh_icon())
                .with_default(true)
                .with_prevent_hide(true);
            update_translation_preview(
                ctx,
                api,
                result_id,
                &view_state,
                Some(vec![retry_action]),
                None,
            );
        }
    }
}

fn execute_inline_with_target(
    ctx: &Context,
    api: &WoxApi,
    state: &Arc<Mutex<PluginState>>,
    result_id: &str,
    target: String,
) {
    {
        let mut guard = state.lock().unwrap();
        if let Some(view) = guard.active_translation.as_mut() {
            view.selected_target = target;
        }
    }
    execute_inline_translation(ctx, api, state, result_id);
}

fn update_home_preview(
    ctx: &Context,
    api: &WoxApi,
    state: &Arc<Mutex<PluginState>>,
    kw: &str,
) {
    let result_id = state.lock().unwrap().active_result_id.clone();
    if result_id.is_empty() {
        return;
    }
    let data = build_home_json(ctx, api, state, kw);
    api.update_result(
        ctx,
        UpdatableResult::new(result_id).with_preview(WoxPreview::wox_view(HOME_DOC_ID, data)),
    );
}

fn sync_usage_after_translation(
    ctx: &Context,
    api: &WoxApi,
    state: &Arc<Mutex<PluginState>>,
    settings: &Settings,
    translated_source_chars: u64,
) -> (Option<Usage>, Option<String>) {
    let now = current_unix_secs();
    let cached_update = {
        let mut guard = state.lock().unwrap();
        let fresh = match (guard.usage.as_ref(), guard.usage_fetched_at, now) {
            (Some(_), Some(fetched_at), Some(now_secs)) => {
                now_secs.saturating_sub(fetched_at) < USAGE_CACHE_TTL_SECS
            }
            (Some(_), Some(_), None) => true,
            _ => false,
        };
        if fresh {
            let fetched_at = guard.usage_fetched_at.unwrap_or(0);
            let updated_usage = if let Some(u) = guard.usage.as_mut() {
                u.character_count = u.character_count.saturating_add(translated_source_chars);
                Some(u.clone())
            } else {
                None
            };
            let err = guard.usage_error.clone();
            Some((updated_usage, fetched_at, err))
        } else {
            None
        }
    };

    if let Some((updated_usage, fetched_at, err)) = cached_update {
        if let Some(ref u) = updated_usage {
            save_cached_usage(ctx, api, u, fetched_at);
        }
        return (updated_usage, err);
    }

    match fetch_usage(ctx, api, &settings.auth_key) {
        Ok(usage) => {
            let fetched_at = now.unwrap_or(0);
            {
                let mut guard = state.lock().unwrap();
                guard.usage = Some(usage.clone());
                guard.usage_fetched_at = Some(fetched_at);
                guard.usage_error = None;
            }
            save_cached_usage(ctx, api, &usage, fetched_at);
            (Some(usage), None)
        }
        Err(err) => {
            let mut guard = state.lock().unwrap();
            guard.usage_error = Some(err.clone());
            (guard.usage.clone(), Some(err))
        }
    }
}

fn refresh_usage_in_home(ctx: &Context, api: &WoxApi, state: &Arc<Mutex<PluginState>>, kw: &str) {
    let settings = load_settings(ctx, api);
    {
        let mut guard = state.lock().unwrap();
        guard.usage_loading = true;
        guard.usage_error = None;
    }
    update_home_preview(ctx, api, state, kw);

    match fetch_usage(ctx, api, &settings.auth_key) {
        Ok(usage) => {
            let fetched_at = current_unix_secs().unwrap_or(0);
            {
                let mut guard = state.lock().unwrap();
                guard.usage_loading = false;
                guard.usage = Some(usage.clone());
                guard.usage_fetched_at = Some(fetched_at);
                guard.usage_error = None;
            }
            save_cached_usage(ctx, api, &usage, fetched_at);
        }
        Err(err) => {
            let mut guard = state.lock().unwrap();
            guard.usage_loading = false;
            guard.usage_error = Some(err);
        }
    }
    update_home_preview(ctx, api, state, kw);
}

// ---------------------------------------------------------------------------
// WoxPlugin implementation
// ---------------------------------------------------------------------------

pub struct DeepLPlugin {
    state: Arc<Mutex<PluginState>>,
}

impl Default for DeepLPlugin {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(PluginState::default())),
        }
    }
}

impl DeepLPlugin {
    fn handle_show_or_replace(
        &self,
        ctx: &Context,
        api: &WoxApi,
        settings: Settings,
        raw_text: &str,
        is_replace: bool,
    ) -> PluginResult<QueryResponse> {
        let icon = WoxImage::relative_path("images/app.svg");
        let (inline_target, body_text) = parse_inline_target(raw_text);
        let text = body_text.trim().to_string();
        let popup_mgr = self.state.lock().unwrap().popup.clone();

        let show_settings = settings.clone();
        let show_text = text.clone();
        let show_target = inline_target.clone();
        let show_mgr = popup_mgr.clone();
        let show_action = api
            .action(
                ctx,
                t(ctx, api, "action_show_popup", &[]),
                move |a_ctx, api, _| {
                    open_popup_and_translate(
                        a_ctx,
                        api,
                        &show_mgr,
                        show_settings.clone(),
                        show_text.clone(),
                        show_target.clone(),
                    );
                },
            )
            .with_icon(icons::popup_icon())
            .with_default(!is_replace);

        let replace_settings = settings.clone();
        let replace_text = text.clone();
        let replace_target = inline_target.clone();
        let replace_mgr = popup_mgr;
        let replace_action = api
            .action(
                ctx,
                t(ctx, api, "action_replace_selection", &[]),
                move |a_ctx, api, _| {
                    run_replace_flow(
                        a_ctx,
                        api,
                        &replace_mgr,
                        replace_settings.clone(),
                        replace_text.clone(),
                        replace_target.clone(),
                    );
                },
            )
            .with_icon(icons::paste_icon())
            .with_default(is_replace);

        let title = if is_replace {
            t(ctx, api, "result_title_replace", &[])
        } else {
            t(ctx, api, "result_title_show", &[])
        };
        let subtitle = if text.is_empty() {
            t(ctx, api, "msg_empty_selection", &[])
        } else {
            text.clone()
        };
        let actions = if is_replace {
            vec![replace_action, show_action]
        } else {
            vec![show_action, replace_action]
        };
        let result = QueryResult::new(title)
            .with_subtitle(subtitle)
            .with_icon(icon)
            .with_actions(actions);
        Ok(QueryResponse::from_results(vec![result]))
    }

    fn handle_selection_query(
        &self,
        ctx: &Context,
        api: &WoxApi,
        settings: Settings,
        query: Query,
    ) -> PluginResult<QueryResponse> {
        if query.selection.selection_type != "text" {
            return Ok(QueryResponse::default());
        }
        let text = query.selection.text.trim().to_string();
        if text.is_empty() {
            return Ok(QueryResponse::default());
        }

        let icon = WoxImage::relative_path("images/app.svg");
        let refinement_target = query
            .refinements
            .get(REFINEMENT_TARGET_ID)
            .cloned()
            .filter(|v| !v.is_empty() && v != "auto");
        let selected_target = refinement_target
            .clone()
            .unwrap_or_else(|| "auto".to_string());
        let platform = self.state.lock().unwrap().platform.clone();

        {
            let mut guard = self.state.lock().unwrap();
            let usage = guard.usage.clone();
            let usage_loading = guard.usage_loading;
            let usage_error = guard.usage_error.clone();
            guard.active_settings = Some(settings.clone());
            guard.active_translation = Some(TranslationViewState {
                source_text: text.clone(),
                native_lang: settings.native_language.clone(),
                foreign_lang: settings.foreign_language.clone(),
                selected_target: selected_target.clone(),
                status: TranslationStatus::Ready,
                usage,
                usage_loading,
                usage_error,
            });
        }

        let default_mode = normalize_selection_default_action(&settings.selection_default_action);
        let popup_mgr = self.state.lock().unwrap().popup.clone();

        let show_mgr = popup_mgr.clone();
        let show_settings = settings.clone();
        let show_text = text.clone();
        let show_target = refinement_target.clone();
        let show_action = api
            .action(
                ctx,
                t(ctx, api, "action_show_popup", &[]),
                move |a_ctx, api, _| {
                    open_popup_and_translate(
                        a_ctx,
                        api,
                        &show_mgr,
                        show_settings.clone(),
                        show_text.clone(),
                        show_target.clone(),
                    );
                },
            )
            .with_icon(icons::popup_icon())
            .with_default(default_mode == "show");

        let replace_mgr = popup_mgr;
        let replace_settings = settings.clone();
        let replace_text = text.clone();
        let replace_target = refinement_target;
        let replace_action = api
            .action(
                ctx,
                t(ctx, api, "action_replace_selection", &[]),
                move |a_ctx, api, _| {
                    run_replace_flow(
                        a_ctx,
                        api,
                        &replace_mgr,
                        replace_settings.clone(),
                        replace_text.clone(),
                        replace_target.clone(),
                    );
                },
            )
            .with_icon(icons::paste_icon())
            .with_default(default_mode == "replace");

        let inline_state = self.state.clone();
        let inline_action = api
            .action(
                ctx,
                t(ctx, api, "action_translate", &[]),
                move |a_ctx, api, action: ActionContext| {
                    execute_inline_translation(a_ctx, api, &inline_state, &action.result_id);
                },
            )
            .with_icon(icons::execute_icon())
            .with_prevent_hide(true)
            .with_default(default_mode == "inline");

        let form_state = self.state.clone();
        let form_fallback_target = settings.foreign_language.clone();
        let form_action = api
            .form_action(
                ctx,
                t(ctx, api, "action_translate_with_target", &[]),
                move |a_ctx, api, form: FormActionContext| {
                    let target = form
                        .values
                        .get("targetLanguage")
                        .filter(|v| !v.is_empty())
                        .cloned()
                        .unwrap_or_else(|| form_fallback_target.clone());
                    execute_inline_with_target(a_ctx, api, &form_state, &form.result_id, target);
                },
            )
            .with_prevent_hide(true)
            .with_icon(icons::edit_icon())
            .with_form(vec![target_language_form(
                &t(ctx, api, "form_target_language_label", &[]),
                &settings.native_language,
            )]);

        let actions = match default_mode {
            "show" => vec![show_action, replace_action, inline_action, form_action],
            "replace" => vec![replace_action, inline_action, show_action, form_action],
            _ => vec![inline_action, show_action, replace_action, form_action],
        };

        let between = format!(
            "{} ↔ {}",
            language_short_name(&settings.native_language),
            language_short_name(&settings.foreign_language)
        );
        let result = QueryResult::new(t(ctx, api, "result_title_translate", &[]))
            .with_subtitle(text.clone())
            .with_icon(icon)
            .with_tails(vec![QueryResultTail::text(between)])
            .with_preview(WoxPreview::text(text))
            .with_actions(actions);

        Ok(QueryResponse::from_results(vec![result]).with_refinements(vec![target_refinement(
            ctx,
            api,
            &platform,
            &settings.native_language,
            &settings.foreign_language,
        )]))
    }

    fn handle_home_query(
        &self,
        ctx: &Context,
        api: &WoxApi,
        settings: Settings,
        trigger_keyword: String,
    ) -> PluginResult<QueryResponse> {
        let icon = WoxImage::relative_path("images/app.svg");
        self.state.lock().unwrap().home_trigger_keyword = trigger_keyword.clone();
        let data = build_home_json(ctx, api, &self.state, &trigger_keyword);

        let cb_state = self.state.clone();
        let cb_kw = trigger_keyword.clone();
        let preview = api.wox_view_preview(
            HOME_DOC_ID,
            data,
            move |ev_ctx, ev_api, _doc_id, _event, payload: WoxViewPreviewEvent| {
                let handler = payload.handler.as_str();
                match handler {
                    "setup_show_hotkey" => {
                        prompt_hotkey(ev_ctx, ev_api, &cb_kw, DeepLHotkeyKind::Show);
                    }
                    "setup_replace_hotkey" => {
                        prompt_hotkey(ev_ctx, ev_api, &cb_kw, DeepLHotkeyKind::Replace);
                    }
                    "refresh_usage" => {
                        refresh_usage_in_home(ev_ctx, ev_api, &cb_state, &cb_kw);
                    }
                    _ => {}
                }
            },
        );

        let kw_show = trigger_keyword.clone();
        let setup_show_action = api
            .action(
                ctx,
                t(ctx, api, "action_setup_show_hotkey", &[]),
                move |a_ctx, api, _| {
                    prompt_hotkey(a_ctx, api, &kw_show, DeepLHotkeyKind::Show);
                },
            )
            .with_icon(icons::popup_icon())
            .with_default(true);

        let kw_replace = trigger_keyword.clone();
        let setup_replace_action = api
            .action(
                ctx,
                t(ctx, api, "action_setup_replace_hotkey", &[]),
                move |a_ctx, api, _| {
                    prompt_hotkey(a_ctx, api, &kw_replace, DeepLHotkeyKind::Replace);
                },
            )
            .with_icon(icons::paste_icon());

        let usage_state = self.state.clone();
        let usage_kw = trigger_keyword;
        let usage_action = api
            .action(
                ctx,
                t(ctx, api, "action_refresh_usage", &[]),
                move |a_ctx, api, action: ActionContext| {
                    usage_state.lock().unwrap().active_result_id = action.result_id.clone();
                    refresh_usage_in_home(a_ctx, api, &usage_state, &usage_kw);
                },
            )
            .with_icon(icons::refresh_icon())
            .with_prevent_hide(true);

        let between = format!(
            "{} ↔ {}",
            language_short_name(&settings.native_language),
            language_short_name(&settings.foreign_language)
        );
        let result = QueryResult::new(t(ctx, api, "result_title_home", &[]))
            .with_subtitle(between)
            .with_icon(icon)
            .with_preview(preview)
            .with_actions(vec![
                setup_show_action,
                setup_replace_action,
                usage_action,
            ]);

        Ok(QueryResponse::from_results(vec![result])
            .with_layout(QueryLayout::default().preview_width_ratio(0.0)))
    }

    fn handle_input_translate(
        &self,
        ctx: &Context,
        api: &WoxApi,
        settings: Settings,
        query: Query,
    ) -> PluginResult<QueryResponse> {
        let icon = WoxImage::relative_path("images/app.svg");
        let (inline_target, body_text) = parse_inline_target(&query.search);
        let refinement_target = query
            .refinements
            .get(REFINEMENT_TARGET_ID)
            .cloned()
            .filter(|v| !v.is_empty() && v != "auto");
        let selected_target = inline_target
            .or(refinement_target)
            .unwrap_or_else(|| "auto".to_string());
        let text = body_text.trim().to_string();

        let (usage, usage_loading, usage_error, platform, popup_mgr) = {
            let mut guard = self.state.lock().unwrap();
            let usage = guard.usage.clone();
            let usage_loading = guard.usage_loading;
            let usage_error = guard.usage_error.clone();
            guard.active_settings = Some(settings.clone());
            (
                usage,
                usage_loading,
                usage_error,
                guard.platform.clone(),
                guard.popup.clone(),
            )
        };

        let view_state = TranslationViewState {
            source_text: text.clone(),
            native_lang: settings.native_language.clone(),
            foreign_lang: settings.foreign_language.clone(),
            selected_target: selected_target.clone(),
            status: TranslationStatus::Ready,
            usage,
            usage_loading,
            usage_error,
        };
        self.state.lock().unwrap().active_translation = Some(view_state.clone());
        let labels = build_translation_labels(ctx, api, &view_state);
        let data = build_translation_view(&view_state, &labels).to_string();

        let preview = WoxPreview::wox_view(TRANSLATION_DOC_ID, data);

        let tr_state = self.state.clone();
        let translate_action = api
            .action(
                ctx,
                t(ctx, api, "action_translate", &[]),
                move |a_ctx, api, action: ActionContext| {
                    execute_inline_translation(a_ctx, api, &tr_state, &action.result_id);
                },
            )
            .with_icon(icons::execute_icon())
            .with_default(true)
            .with_prevent_hide(true);

        let show_mgr = popup_mgr.clone();
        let show_settings = settings.clone();
        let show_text = text.clone();
        let show_target = if selected_target == "auto" {
            None
        } else {
            Some(selected_target.clone())
        };
        let show_action = api
            .action(
                ctx,
                t(ctx, api, "action_show_popup", &[]),
                move |a_ctx, api, _| {
                    open_popup_and_translate(
                        a_ctx,
                        api,
                        &show_mgr,
                        show_settings.clone(),
                        show_text.clone(),
                        show_target.clone(),
                    );
                },
            )
            .with_icon(icons::popup_icon());

        let rep_mgr = popup_mgr;
        let rep_settings = settings.clone();
        let rep_text = text.clone();
        let rep_target = if selected_target == "auto" {
            None
        } else {
            Some(selected_target)
        };
        let replace_action = api
            .action(
                ctx,
                t(ctx, api, "action_replace_selection", &[]),
                move |a_ctx, api, _| {
                    run_replace_flow(
                        a_ctx,
                        api,
                        &rep_mgr,
                        rep_settings.clone(),
                        rep_text.clone(),
                        rep_target.clone(),
                    );
                },
            )
            .with_icon(icons::paste_icon());

        let form_state = self.state.clone();
        let form_fallback_target = settings.foreign_language.clone();
        let form_action = api
            .form_action(
                ctx,
                t(ctx, api, "action_translate_with_target", &[]),
                move |a_ctx, api, form: FormActionContext| {
                    let target = form
                        .values
                        .get("targetLanguage")
                        .filter(|v| !v.is_empty())
                        .cloned()
                        .unwrap_or_else(|| form_fallback_target.clone());
                    execute_inline_with_target(a_ctx, api, &form_state, &form.result_id, target);
                },
            )
            .with_prevent_hide(true)
            .with_icon(icons::edit_icon())
            .with_form(vec![target_language_form(
                &t(ctx, api, "form_target_language_label", &[]),
                &settings.native_language,
            )]);

        let result = QueryResult::new(t(ctx, api, "result_title_translate", &[]))
            .with_subtitle(text)
            .with_icon(icon)
            .with_preview(preview)
            .with_actions(vec![translate_action, show_action, replace_action, form_action]);

        Ok(QueryResponse::from_results(vec![result])
            .with_layout(QueryLayout::default().preview_width_ratio(0.0))
            .with_refinements(vec![target_refinement(
                ctx,
                api,
                &platform,
                &settings.native_language,
                &settings.foreign_language,
            )]))
    }
}

impl WoxPlugin for DeepLPlugin {
    fn init(&mut self, ctx: &Context, api: &WoxApi, params: InitParams) -> PluginResult<()> {
        self.state.lock().unwrap().platform = params.platform;
        if let Some(cached) = load_cached_usage(ctx, api) {
            let mut guard = self.state.lock().unwrap();
            guard.usage = Some(cached.usage);
            guard.usage_fetched_at = Some(cached.fetched_at);
        }
        if api.get_setting(ctx, "key").trim().is_empty() {
            let message = t(ctx, api, "log_set_api_key_in_settings", &[]);
            api.log(ctx, LogLevel::Warning, message);
        }
        let setting_state = self.state.clone();
        api.on_setting_changed(ctx, move |s_ctx, s_api, key, _value| {
            if key == "key" {
                clear_cached_usage(s_ctx, s_api, &setting_state);
            }
        });
        let popup_mgr = self.state.lock().unwrap().popup.clone();
        api.on_unload(ctx, move |u_ctx, u_api| {
            popup::close_all(u_ctx, u_api, &popup_mgr);
        });
        Ok(())
    }

    fn on_scheduled(&mut self, ctx: &Context, api: &WoxApi, handler: &str) -> PluginResult<()> {
        if handler == "refresh_usage" {
            let settings = load_settings(ctx, api);
            if settings.auth_key.is_empty() {
                return Ok(());
            }
            match fetch_usage(ctx, api, &settings.auth_key) {
                Ok(usage) => {
                    let fetched_at = current_unix_secs().unwrap_or(0);
                    {
                        let mut guard = self.state.lock().unwrap();
                        guard.usage = Some(usage.clone());
                        guard.usage_fetched_at = Some(fetched_at);
                        guard.usage_error = None;
                    }
                    save_cached_usage(ctx, api, &usage, fetched_at);
                }
                Err(err) => {
                    api.log(
                        ctx,
                        LogLevel::Warning,
                        format!("scheduled DeepL usage refresh failed: {err}"),
                    );
                }
            }
        }
        Ok(())
    }

    fn query(&mut self, ctx: &Context, api: &WoxApi, query: Query) -> PluginResult<QueryResponse> {
        let settings = load_settings(ctx, api);
        let icon = WoxImage::relative_path("images/app.svg");
        if settings.auth_key.is_empty() {
            let result = QueryResult::new(t(ctx, api, "msg_api_key_not_set", &[]))
                .with_icon(icon)
                .with_preview(WoxPreview::text(t(
                    ctx,
                    api,
                    "msg_set_api_key_in_settings",
                    &[],
                )));
            return Ok(QueryResponse::from_results(vec![result]));
        }

        if query.query_type == QueryType::Selection {
            return self.handle_selection_query(ctx, api, settings, query);
        }

        let cmd = query.command.trim().to_ascii_lowercase();
        if cmd == "replace" || cmd == "r" {
            return self.handle_show_or_replace(ctx, api, settings, &query.search, true);
        }
        if cmd == "show" || cmd == "s" || cmd == "pop" {
            return self.handle_show_or_replace(ctx, api, settings, &query.search, false);
        }

        if query.search.trim().is_empty() {
            let kw = if query.trigger_keyword.trim().is_empty() {
                DEFAULT_TRIGGER_KEYWORD.to_string()
            } else {
                query.trigger_keyword.clone()
            };
            return self.handle_home_query(ctx, api, settings, kw);
        }

        self.handle_input_translate(ctx, api, settings, query)
    }

    fn on_manifest_tool(
        &mut self,
        ctx: &Context,
        api: &WoxApi,
        handler: &str,
        option: InvokePluginToolHandlerOption,
    ) -> InvokePluginToolHandlerResult {
        let settings = load_settings(ctx, api);
        if settings.auth_key.is_empty() {
            return InvokePluginToolHandlerResult::err(
                "MISSING_API_KEY",
                t(ctx, api, "msg_set_api_key_in_settings", &[]),
            );
        }

        match handler {
            "translate" => {
                let text = option
                    .arguments
                    .get("text")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .unwrap_or_default();
                if text.is_empty() {
                    return InvokePluginToolHandlerResult::err(
                        "INVALID_INPUT",
                        "text is required",
                    );
                }
                let target_lang = option
                    .arguments
                    .get("target_lang")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let source_lang = option
                    .arguments
                    .get("source_lang")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let formality = option
                    .arguments
                    .get("formality")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&settings.formality);

                let res = if let Some(target) = target_lang {
                    translate_text(
                        ctx,
                        api,
                        &settings.auth_key,
                        text,
                        target,
                        source_lang,
                        formality,
                    )
                } else {
                    let mut call = |target: &str| {
                        translate_text(
                            ctx,
                            api,
                            &settings.auth_key,
                            text,
                            target,
                            source_lang,
                            formality,
                        )
                    };
                    deepl::translate_with_native(
                        text,
                        &settings.native_language,
                        &settings.foreign_language,
                        &mut call,
                    )
                };

                match res {
                    Ok(tr) => {
                        let mut out = serde_json::Map::new();
                        out.insert("text".to_string(), json!(tr.text));
                        out.insert("detected_source_lang".to_string(), json!(tr.detected_source));
                        out.insert("target_lang".to_string(), json!(tr.target_lang));
                        InvokePluginToolHandlerResult::ok(out)
                    }
                    Err(err) => InvokePluginToolHandlerResult::err("TRANSLATION_FAILED", err),
                }
            }
            "get_usage" => match fetch_usage(ctx, api, &settings.auth_key) {
                Ok(usage) => {
                    let mut out = serde_json::Map::new();
                    out.insert("character_count".to_string(), json!(usage.character_count));
                    out.insert("character_limit".to_string(), json!(usage.character_limit));
                    InvokePluginToolHandlerResult::ok(out)
                }
                Err(err) => InvokePluginToolHandlerResult::err("USAGE_FAILED", err),
            },
            _ => InvokePluginToolHandlerResult::err(
                "TOOL_NOT_FOUND",
                format!("unhandled manifest tool handler: {handler}"),
            ),
        }
    }
}

export_wox_plugin!(DeepLPlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use deepl::{
        endpoint_for_key, parse_error_message, parse_translation, translate_with_native,
        Translation, FREE_ENDPOINT, PRO_ENDPOINT,
    };
    use languages::{detect_script, is_likely_unchanged, language_family, text_similarity, Script};
    use popup::estimate_popup_height;
    use view::{build_home_view, build_loading_pill_view, build_popup_view, PopupViewLabels, PopupViewState};

    fn fake(text: &str, detected: &str, target: &str) -> Translation {
        Translation {
            text: text.to_string(),
            detected_source: detected.to_string(),
            target_lang: target.to_string(),
        }
    }

    #[test]
    fn translation_actions_distinguish_the_original_from_the_translation() {
        let ctx = Context::default();
        let actions = build_translated_actions(
            &ctx,
            &WoxApi,
            &Arc::new(Mutex::new(PluginState::default())),
            load_settings(&ctx, &WoxApi),
            "hello".into(),
            "你好".into(),
            "zh".into(),
        );
        let copy = actions.iter().find(|action| action.is_default).unwrap();
        let original = actions
            .iter()
            .find(|action| action.name == "action_copy_source")
            .unwrap();
        assert_eq!(copy.icon.image_data, icons::ACTION_COPY_SVG);
        assert_eq!(original.icon.image_data, icons::ACTION_COPY_ORIGINAL_SVG);
        assert_ne!(copy.icon.image_data, original.icon.image_data);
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
            format_i18n("{native} <-> {foreign}", &[("native", "zh"), ("foreign", "en")]),
            "zh <-> en"
        );
        assert_eq!(format_i18n("{missing}", &[]), "{missing}");
    }

    #[test]
    fn parses_deepl_payloads() {
        let ok = r#"{"translations":[{"detected_source_language":"EN","text":"你好"}]}"#;
        assert_eq!(parse_translation(ok, "zh").unwrap(), fake("你好", "EN", "zh"));
        assert!(parse_translation(r#"{"translations":[]}"#, "zh").is_err());
        assert_eq!(
            parse_error_message(403, r#"{"message":"Forbidden"}"#),
            "Forbidden (HTTP 403)"
        );
        assert_eq!(parse_error_message(500, "oops"), "HTTP 500");
    }

    #[test]
    fn native_model_translates_third_language_to_native_in_one_call() {
        let mut calls = Vec::new();
        let mut translate = |target: &str| {
            calls.push(target.to_string());
            Ok(fake("你好世界", "JA", target))
        };
        let res = translate_with_native("こんにちは世界", "zh", "en-US", &mut translate).unwrap();
        assert_eq!(res.text, "你好世界");
        assert_eq!(calls, vec!["zh"]);
    }

    #[test]
    fn native_model_translates_native_to_foreign_in_one_call() {
        let mut calls = Vec::new();
        let mut translate = |target: &str| {
            calls.push(target.to_string());
            Ok(fake("Hello world", "ZH", target))
        };
        let res = translate_with_native("你好世界", "zh", "en-US", &mut translate).unwrap();
        assert_eq!(res.text, "Hello world");
        assert_eq!(calls, vec!["en-US"]);
    }

    #[test]
    fn native_model_same_script_uses_detection() {
        // English native + French preferred foreign, input is German (third language).
        let mut calls = Vec::new();
        let mut translate = |target: &str| {
            calls.push(target.to_string());
            Ok(fake("Good morning", "DE", target))
        };
        let res = translate_with_native("Guten Morgen", "en-US", "fr", &mut translate).unwrap();
        assert_eq!(res.text, "Good morning");
        assert_eq!(calls, vec!["en-US"]);

        // Now input is English (native) -> translates to French (foreign).
        let mut calls2 = Vec::new();
        let mut translate2 = |target: &str| {
            calls2.push(target.to_string());
            match target {
                "en-US" => Ok(fake("Good morning", "EN", target)),
                _ => Ok(fake("Bonjour", "EN", target)),
            }
        };
        let res2 = translate_with_native("Good morning", "en-US", "fr", &mut translate2).unwrap();
        assert_eq!(res2.text, "Bonjour");
        assert_eq!(calls2, vec!["en-US", "fr"]);
    }

    #[test]
    fn inline_target_parsing_works() {
        assert_eq!(
            parse_inline_target(">ja hello world"),
            (Some("ja".to_string()), "hello world".to_string())
        );
        assert_eq!(
            parse_inline_target("->de good morning"),
            (Some("de".to_string()), "good morning".to_string())
        );
        assert_eq!(
            parse_inline_target("to:fr bonjour"),
            (Some("fr".to_string()), "bonjour".to_string())
        );
        assert_eq!(
            parse_inline_target("TO:ja hello"),
            (Some("ja".to_string()), "hello".to_string())
        );
        assert_eq!(
            parse_inline_target("hello world"),
            (None, "hello world".to_string())
        );
        assert_eq!(
            parse_inline_target("(也许这里我们可以优化一些,因为这点并不容易发现)"),
            (
                None,
                "(也许这里我们可以优化一些,因为这点并不容易发现)".to_string()
            )
        );
        assert_eq!(
            parse_inline_target("ab中文测试"),
            (None, "ab中文测试".to_string())
        );
    }

    #[test]
    fn hotkey_status_classification() {
        let hotkeys = vec![
            PluginQueryHotkey {
                name: "Popup".into(),
                hotkey: "alt+t".into(),
                query: "deepl show {wox:selected_text}".into(),
                is_silent_execution: true,
                disabled: false,
            },
            PluginQueryHotkey {
                name: "Replace".into(),
                hotkey: "alt+r".into(),
                query: "deepl replace {wox:selected_text}".into(),
                is_silent_execution: false,
                disabled: false,
            },
        ];
        let single_kw = vec!["deepl".to_string()];
        assert_eq!(
            classify_query_hotkey(&hotkeys, &single_kw, DeepLHotkeyKind::Show),
            HotkeySetupStatus::Configured("alt+t".into())
        );
        assert_eq!(
            classify_query_hotkey(&hotkeys, &single_kw, DeepLHotkeyKind::Replace),
            HotkeySetupStatus::NotSilent("alt+r".into())
        );
        assert_eq!(
            match_query_hotkey(&[], &single_kw, DeepLHotkeyKind::Show),
            HotkeyMatch {
                status: HotkeySetupStatus::Unconfigured,
                matched_query: None,
            }
        );

        // Multi-keyword matching recognizes hotkeys bound to any effective trigger keyword.
        let multi_kw = vec!["deepl".to_string(), "fy".to_string()];
        assert_eq!(
            match_query_hotkey(&hotkeys, &multi_kw, DeepLHotkeyKind::Show),
            HotkeyMatch {
                status: HotkeySetupStatus::Configured("alt+t".into()),
                matched_query: Some("deepl show {wox:selected_text}".into()),
            }
        );
        assert_eq!(
            match_query_hotkey(&hotkeys, &multi_kw, DeepLHotkeyKind::Replace),
            HotkeyMatch {
                status: HotkeySetupStatus::NotSilent("alt+r".into()),
                matched_query: Some("deepl replace {wox:selected_text}".into()),
            }
        );

        // Word boundary & wildcard handling: "*" is ignored, "deepl" doesn't match "deeplx",
        // and multi-word trigger keywords like "deepl pro" match cleanly.
        let edge_hotkeys = vec![
            PluginQueryHotkey {
                name: "OtherPlugin".into(),
                hotkey: "alt+x".into(),
                query: "deeplx show {wox:selected_text}".into(),
                is_silent_execution: true,
                disabled: false,
            },
            PluginQueryHotkey {
                name: "ProShow".into(),
                hotkey: "alt+p".into(),
                query: "deepl pro show {wox:selected_text}".into(),
                is_silent_execution: true,
                disabled: false,
            },
        ];
        assert_eq!(
            match_query_hotkey(
                &edge_hotkeys,
                &["*".to_string(), "deepl".to_string()],
                DeepLHotkeyKind::Show,
            ),
            HotkeyMatch {
                status: HotkeySetupStatus::Unconfigured,
                matched_query: None,
            }
        );
        assert_eq!(
            match_query_hotkey(
                &edge_hotkeys,
                &["deepl".to_string(), "deepl pro".to_string()],
                DeepLHotkeyKind::Show,
            ),
            HotkeyMatch {
                status: HotkeySetupStatus::Configured("alt+p".into()),
                matched_query: Some("deepl pro show {wox:selected_text}".into()),
            }
        );
    }

    #[test]
    fn popup_height_grows_with_original() {
        let status = TranslationStatus::Translated {
            translated_text: "Hello world".into(),
            detected_source: "ZH".into(),
            target_lang: "en-US".into(),
        };
        let collapsed = estimate_popup_height(&status, "你好世界", false);
        let expanded = estimate_popup_height(&status, "你好世界", true);
        assert!(expanded - collapsed >= 91.0);
        assert!(collapsed >= 156.0 && expanded <= 460.0);
    }

    #[test]
    fn popup_height_accounts_for_chrome_and_wrapped_lines() {
        let two_line_status = TranslationStatus::Translated {
            translated_text: "因无人响应，此问题已关闭。如需进行修改，请重新提交 PR。".into(),
            detected_source: "EN".into(),
            target_lang: "zh".into(),
        };
        let two_line_height = estimate_popup_height(&two_line_status, "sample", false);
        assert!(
            two_line_height >= 170.0,
            "expected >= 170.0 for 2-line CJK popup, got {two_line_height}"
        );
        assert_eq!(two_line_height, 178.0);

        let three_line_status = TranslationStatus::Translated {
            translated_text: "第一行文本内容较长\n第二行文本内容较长\n第三行文本内容较长".into(),
            detected_source: "EN".into(),
            target_lang: "zh".into(),
        };
        let three_line_height = estimate_popup_height(&three_line_status, "sample", false);
        assert!(
            three_line_height > two_line_height && three_line_height >= 194.0,
            "expected 3-line height > 2-line and >= 194.0, got {three_line_height}"
        );
    }

    #[test]
    fn woxview_builders_emit_valid_version_1_json() {
        let pill = build_loading_pill_view("Translating...");
        assert_eq!(pill["version"], 1);

        let home = build_home_view(
            &HomeViewState {
                native_lang: "zh".into(),
                foreign_lang: "en-US".into(),
                usage: None,
                usage_loading: false,
                usage_error: None,
                show_hotkey_status: HotkeySetupStatus::Unconfigured,
                replace_hotkey_status: HotkeySetupStatus::Configured("alt+r".into()),
            },
            &HomeViewLabels {
                type_hint: "Type to translate".into(),
                usage_label: "Quota".into(),
                usage_loading: "Loading...".into(),
                usage_tooltip: "Monthly DeepL usage indicator".into(),
                show_title: "Show".into(),
                show_desc: "Show popup".into(),
                show_status_text: "Not set".into(),
                show_button_label: "Set up".into(),
                replace_title: "Replace".into(),
                replace_desc: "Replace selection".into(),
                replace_status_text: "✓ alt+r".into(),
                replace_button_label: "Edit".into(),
                demo_show_source: "Hello".into(),
                demo_show_translated: "你好".into(),
                demo_replace_source: "你好".into(),
                demo_replace_translated: "Hello".into(),
                demo_translating: "Translating...".into(),
            },
        );
        assert_eq!(home["version"], 1);

        let popup = build_popup_view(
            &PopupViewState {
                source_text: "Hello".into(),
                native_lang: "zh".into(),
                foreign_lang: "en-US".into(),
                selected_target: "auto".into(),
                status: TranslationStatus::Translated {
                    translated_text: "你好".into(),
                    detected_source: "EN".into(),
                    target_lang: "zh".into(),
                },
                pinned: false,
                show_original: true,
                copied: false,
            },
            &PopupViewLabels {
                target_auto: "Auto".into(),
                translating: "Translating...".into(),
                retry: "Retry".into(),
                copy: "Copy".into(),
                copied: "Copied".into(),
                replace: "Replace".into(),
                pin: "Pin".into(),
                unpin: "Unpin".into(),
                close: "Close".into(),
                show_original: "Show original".into(),
                hide_original: "Hide original".into(),
                original: "Original".into(),
                copy_original: "Copy original".into(),
                chars_label: "2 chars".into(),
            },
        );
        assert_eq!(popup["version"], 1);
        let popup_json = popup.to_string();
        for expected in [
            r#""tooltip":"Pin""#,
            r#""tooltip":"Copy (Enter)""#,
            r#""tooltip":"Replace (Shift+Enter)""#,
            r#""tooltip":"Close (Esc)""#,
            r#""tooltip":"Copy original""#,
            r#""key":"enter""#,
            r#""$handler":"popup_copy_and_close""#,
            r#""key":"shift+enter""#,
            r#""$handler":"popup_replace""#,
        ] {
            assert!(
                popup_json.contains(expected),
                "missing {expected} in popup JSON: {popup_json}"
            );
        }

        let translation_labels = TranslationViewLabels {
            auto_label: "Auto".into(),
            translating: "Translating...".into(),
            ready_hint: "Press Enter to translate".into(),
            retry_hint: "Press Enter to retry".into(),
            usage_label: "Monthly quota".into(),
            usage_loading: "Checking API usage...".into(),
            usage_tooltip: "Monthly usage: 1,200 / 500,000 chars (0%) · Resets in 10 days".into(),
        };
        let sample_usage = Usage {
            character_count: 1200,
            character_limit: 500_000,
            start_time: None,
            end_time: Some("2099-01-01T00:00:00Z".into()),
        };
        for (name, status) in [
            ("ready", TranslationStatus::Ready),
            ("translating", TranslationStatus::Translating),
            (
                "translated",
                TranslationStatus::Translated {
                    translated_text: "你好".into(),
                    detected_source: "EN".into(),
                    target_lang: "zh".into(),
                },
            ),
            (
                "error",
                TranslationStatus::Error {
                    message: "boom".into(),
                },
            ),
        ] {
            let doc = build_translation_view(
                &TranslationViewState {
                    source_text: "Hello".into(),
                    native_lang: "zh".into(),
                    foreign_lang: "en-US".into(),
                    selected_target: "auto".into(),
                    status,
                    usage: Some(sample_usage.clone()),
                    usage_loading: false,
                    usage_error: None,
                },
                &translation_labels,
            );
            assert_eq!(doc["version"], 1);
            let serialized = doc.to_string();
            assert!(!serialized.contains(r#""type":"button""#));
            assert!(!serialized.contains(r#""type":"icon-button""#));
            assert!(!serialized.contains(r#""type":"select""#));
            assert!(!serialized.contains(r#""selectable":true"#));
            assert!(serialized.contains(r#""justifyContent":"center""#));
            assert!(serialized.contains(r#""alignItems":"center""#));
            if name != "translating" {
                assert!(serialized.contains(r#""textAlign":"center""#));
            }
            if name == "ready" || name == "translated" {
                assert!(!serialized.contains("Hello"));
            }
            if name == "translated" {
                assert!(serialized.contains("你好"));
            }
            assert!(serialized.contains(r#""type":"pie-chart""#));
            assert!(serialized.contains(r#""tooltip":"Monthly usage: 1,200 / 500,000 chars (0%) · Resets in 10 days""#));
        }
    }

    #[test]
    fn iso8601_and_reset_countdown_work() {
        use deepl::{parse_iso8601_unix_secs, reset_countdown, ResetCountdown};

        let base = parse_iso8601_unix_secs("2026-01-01T00:00:00Z").unwrap();
        assert_eq!(
            parse_iso8601_unix_secs("2026-01-01T02:00:00+02:00").unwrap(),
            base
        );
        assert_eq!(
            parse_iso8601_unix_secs("2026-01-01T00:00:00.500Z").unwrap(),
            base
        );
        assert_eq!(
            reset_countdown("2026-01-01T00:00:00Z", base + 10),
            Some(ResetCountdown::Soon)
        );
        assert_eq!(
            reset_countdown("2026-01-01T12:00:00Z", base),
            Some(ResetCountdown::LessThanOneDay)
        );
        assert_eq!(
            reset_countdown("2026-01-02T00:00:00Z", base),
            Some(ResetCountdown::Days(1))
        );
        assert_eq!(
            reset_countdown("2026-01-11T00:00:01Z", base),
            Some(ResetCountdown::Days(11))
        );
    }

    #[test]
    fn cached_usage_roundtrips_json() {
        let entry = CachedUsage {
            usage: Usage {
                character_count: 1200,
                character_limit: 500_000,
                start_time: Some("2026-01-01T00:00:00Z".into()),
                end_time: Some("2026-02-01T00:00:00Z".into()),
            },
            fetched_at: 1_767_225_600,
        };
        let encoded = serde_json::to_string(&entry).unwrap();
        let decoded: CachedUsage = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, entry);
    }

    #[test]
    fn selection_default_action_defaults_to_inline() {
        assert_eq!(DEFAULT_SELECTION_ACTION, "inline");
        assert_eq!(normalize_selection_default_action(""), "inline");
        assert_eq!(normalize_selection_default_action("unknown"), "inline");
        assert_eq!(normalize_selection_default_action("inline"), "inline");
        assert_eq!(normalize_selection_default_action("show"), "show");
        assert_eq!(normalize_selection_default_action("replace"), "replace");

        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../plugin.json")).unwrap();
        let setting = manifest["SettingDefinitions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|def| def["Value"]["Key"] == "selectionDefaultAction")
            .unwrap();
        assert_eq!(setting["Value"]["DefaultValue"], "inline");
        assert_eq!(
            setting["Value"]["Options"][0]["Value"],
            "inline"
        );
    }
}
