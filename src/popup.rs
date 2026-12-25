use std::sync::{Arc, Mutex};
use wox_plugin::{
    Context, CopyParams, CreateWindowOption, PasteOption, ShowToastMsgOption, WindowAnchor,
    WindowCloseOption, WindowContent, WindowContentUpdateOption, WindowEvent, WindowEventType,
    WindowOptions, WindowPresentation, WindowSetOptionsOption, WindowShowOption, WoxApi,
};

use crate::deepl::{translate_text, translate_with_native, Translation};
use crate::languages::language_short_name;
use crate::view::{
    build_loading_pill_view, build_popup_view, PopupViewLabels, PopupViewState, TranslationStatus,
};
use crate::{format_i18n, t, Settings};

const POPUP_WIDTH: f64 = 420.0;
const POPUP_OFFSET_X: f64 = 18.0;
const POPUP_OFFSET_Y: f64 = 18.0;
const POPUP_LOADING_HEIGHT: f64 = 124.0;
const POPUP_ERROR_HEIGHT: f64 = 168.0;
const POPUP_MIN_HEIGHT: f64 = 156.0;
const POPUP_MAX_BODY_HEIGHT: f64 = 340.0;
const POPUP_MAX_TOTAL_HEIGHT: f64 = 460.0;
// Actual translated popup chrome in `view.rs` is ~122px:
// root padding ($space3 * 2 = 24) + 4 gaps ($space2 * 4 = 32) + header (32)
// + 2 dividers (2) + footer (32). Keep an 8px buffer for font/rounding drift.
const POPUP_TRANSLATED_CHROME_HEIGHT: f64 = 130.0;
const POPUP_TRANSLATED_LINE_HEIGHT: f64 = 24.0;
// Expanded original card adds ~71px on top of the source text lines:
// 2 gaps (16) + divider (1) + card border (2) + card padding (16)
// + original header row (32) + inner gap (4).
const POPUP_ORIGINAL_CHROME_HEIGHT: f64 = 74.0;
const POPUP_ORIGINAL_LINE_HEIGHT: f64 = 20.0;

const PILL_WIDTH: f64 = 168.0;
const PILL_HEIGHT: f64 = 40.0;

#[derive(Debug, Clone)]
pub struct ActivePopup {
    pub window_id: String,
    pub settings: Settings,
    pub view: PopupViewState,
}

#[derive(Debug, Default)]
pub struct PopupManager {
    pub active_popup: Option<ActivePopup>,
    pub active_pill_id: Option<String>,
}

/// Estimates wrapped lines for a string given approximate display width in characters.
fn estimate_lines(text: &str, approx_chars_per_line: f64) -> usize {
    let mut lines = 0usize;
    for raw_line in text.split('\n') {
        let visual_len: f64 = raw_line
            .chars()
            .map(|c| if c.is_ascii() { 1.0 } else { 1.8 })
            .sum();
        let wrapped = (visual_len / approx_chars_per_line).ceil() as usize;
        lines += wrapped.max(1);
    }
    lines.max(1)
}

pub fn estimate_popup_height(
    status: &TranslationStatus,
    source_text: &str,
    show_original: bool,
) -> f64 {
    match status {
        TranslationStatus::Translating | TranslationStatus::Ready => POPUP_LOADING_HEIGHT,
        TranslationStatus::Error { .. } => POPUP_ERROR_HEIGHT,
        TranslationStatus::Translated {
            translated_text, ..
        } => {
            let lines = estimate_lines(translated_text, 38.0);
            let mut height =
                (POPUP_TRANSLATED_CHROME_HEIGHT + (lines as f64) * POPUP_TRANSLATED_LINE_HEIGHT)
                    .clamp(POPUP_MIN_HEIGHT, POPUP_MAX_BODY_HEIGHT);
            if show_original {
                let src_lines = estimate_lines(source_text, 44.0).min(4);
                height = (height
                    + POPUP_ORIGINAL_CHROME_HEIGHT
                    + (src_lines as f64) * POPUP_ORIGINAL_LINE_HEIGHT)
                    .min(POPUP_MAX_TOTAL_HEIGHT);
            }
            height
        }
    }
}

pub fn popup_labels(ctx: &Context, api: &WoxApi, state: &PopupViewState) -> PopupViewLabels {
    let char_count = match &state.status {
        TranslationStatus::Translated {
            translated_text, ..
        } => translated_text.chars().count(),
        _ => state.source_text.chars().count(),
    };
    let count_str = char_count.to_string();
    PopupViewLabels {
        target_auto: t(
            ctx,
            api,
            "refinement_target_auto",
            &[
                ("native", &language_short_name(&state.native_lang)),
                ("foreign", &language_short_name(&state.foreign_lang)),
            ],
        ),
        translating: t(ctx, api, "msg_translating", &[]),
        retry: t(ctx, api, "action_retry", &[]),
        copy: t(ctx, api, "action_copy", &[]),
        copied: t(ctx, api, "msg_copied", &[]),
        replace: t(ctx, api, "action_replace_selection", &[]),
        pin: t(ctx, api, "action_pin", &[]),
        unpin: t(ctx, api, "action_unpin", &[]),
        close: t(ctx, api, "action_close", &[]),
        show_original: t(ctx, api, "action_show_original", &[]),
        hide_original: t(ctx, api, "action_hide_original", &[]),
        original: t(ctx, api, "label_original", &[]),
        copy_original: t(ctx, api, "action_copy_source", &[]),
        chars_label: t(ctx, api, "label_chars", &[("count", &count_str)]),
    }
}

pub fn paste_with_fallback(ctx: &Context, api: &WoxApi, text: &str) {
    let res = api.paste(ctx, PasteOption::text(text));
    if !res.success {
        api.copy(ctx, CopyParams::text(text));
        let fallback_msg = t(ctx, api, "msg_paste_fallback_copied", &[]);
        api.show_toast_msg(ctx, ShowToastMsgOption::new(fallback_msg));
    }
}

pub fn run_translation(
    ctx: &Context,
    api: &WoxApi,
    settings: &Settings,
    text: &str,
    target_override: Option<&str>,
) -> Result<Translation, String> {
    let trimmed = text.trim();
    if let Some(target) = target_override.filter(|s| !s.is_empty() && *s != "auto") {
        translate_text(
            ctx,
            api,
            &settings.auth_key,
            trimmed,
            target,
            None,
            &settings.formality,
        )
    } else {
        let mut call = |target: &str| {
            translate_text(
                ctx,
                api,
                &settings.auth_key,
                trimmed,
                target,
                None,
                &settings.formality,
            )
        };
        translate_with_native(
            trimmed,
            &settings.native_language,
            &settings.foreign_language,
            &mut call,
        )
    }
}

fn render_popup_json(ctx: &Context, api: &WoxApi, view: &PopupViewState) -> String {
    let labels = popup_labels(ctx, api, view);
    build_popup_view(view, &labels).to_string()
}

fn update_popup_window(
    ctx: &Context,
    api: &WoxApi,
    window_id: &str,
    view: &PopupViewState,
    resize: bool,
) {
    let data = render_popup_json(ctx, api, view);
    api.window_content_update(ctx, window_id, WindowContentUpdateOption { data, ..Default::default() });
    if resize {
        let height = estimate_popup_height(&view.status, &view.source_text, view.show_original);
        api.window_set_options(
            ctx,
            window_id,
            WindowSetOptionsOption {
                height: Some(height),
                ..Default::default()
            },
        );
    }
}

fn translate_into_popup(
    ctx: &Context,
    api: &WoxApi,
    manager: &Arc<Mutex<PopupManager>>,
    window_id: &str,
) {
    let (settings, source_text, selected_target) = {
        let guard = manager.lock().unwrap();
        let Some(active) = guard.active_popup.as_ref() else {
            return;
        };
        if active.window_id != window_id {
            return;
        }
        (
            active.settings.clone(),
            active.view.source_text.clone(),
            active.view.selected_target.clone(),
        )
    };

    let target_override = if selected_target == "auto" {
        None
    } else {
        Some(selected_target.as_str())
    };
    let next_status = match run_translation(ctx, api, &settings, &source_text, target_override) {
        Ok(res) => TranslationStatus::Translated {
            translated_text: res.text,
            detected_source: res.detected_source,
            target_lang: res.target_lang,
        },
        Err(err) => TranslationStatus::Error {
            message: format_i18n(
                &t(ctx, api, "msg_translation_failed", &[]),
                &[("errorMessage", &err)],
            ),
        },
    };

    let updated_view = {
        let mut guard = manager.lock().unwrap();
        let Some(active) = guard.active_popup.as_mut() else {
            return;
        };
        if active.window_id != window_id {
            return;
        }
        active.view.status = next_status;
        active.view.copied = false;
        active.view.clone()
    };

    update_popup_window(ctx, api, window_id, &updated_view, true);
}

fn handle_popup_event(
    ctx: &Context,
    api: &WoxApi,
    manager: &Arc<Mutex<PopupManager>>,
    event: WindowEvent,
) {
    match event.event_type {
        WindowEventType::Closed => {
            let mut guard = manager.lock().unwrap();
            if guard
                .active_popup
                .as_ref()
                .is_some_and(|p| p.window_id == event.window_id)
            {
                guard.active_popup = None;
            }
        }
        WindowEventType::WoxViewEvent => {
            let handler = event
                .data
                .get("Handler")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let window_id = event.window_id;
            match handler {
                "popup_close" => {
                    api.window_close(ctx, &window_id, WindowCloseOption {});
                }
                "popup_copy_and_close" => {
                    let text = {
                        let guard = manager.lock().unwrap();
                        guard
                            .active_popup
                            .as_ref()
                            .filter(|p| p.window_id == window_id)
                            .and_then(|p| match &p.view.status {
                                TranslationStatus::Translated {
                                    translated_text, ..
                                } => Some(translated_text.clone()),
                                _ => None,
                            })
                    };
                    if let Some(t_text) = text {
                        api.copy(ctx, CopyParams::text(t_text));
                        api.window_close(ctx, &window_id, WindowCloseOption {});
                    }
                }
                "popup_copy" => {
                    let (text, updated_view) = {
                        let mut guard = manager.lock().unwrap();
                        let Some(active) = guard.active_popup.as_mut() else {
                            return;
                        };
                        if active.window_id != window_id {
                            return;
                        }
                        if let TranslationStatus::Translated {
                            translated_text, ..
                        } = &active.view.status
                        {
                            let copied_text = translated_text.clone();
                            active.view.copied = true;
                            (Some(copied_text), Some(active.view.clone()))
                        } else {
                            (None, None)
                        }
                    };
                    if let Some(t_text) = text {
                        api.copy(ctx, CopyParams::text(t_text));
                    }
                    if let Some(view) = updated_view {
                        update_popup_window(ctx, api, &window_id, &view, false);
                    }
                }
                "popup_copy_source" => {
                    let source = {
                        let guard = manager.lock().unwrap();
                        guard
                            .active_popup
                            .as_ref()
                            .filter(|p| p.window_id == window_id)
                            .map(|p| p.view.source_text.clone())
                    };
                    if let Some(src) = source {
                        api.copy(ctx, CopyParams::text(src));
                        api.show_toast_msg(ctx, ShowToastMsgOption::new(t(ctx, api, "msg_copied", &[])));
                    }
                }
                "popup_toggle_pin" => {
                    let (new_pinned, updated_view) = {
                        let mut guard = manager.lock().unwrap();
                        let Some(active) = guard.active_popup.as_mut() else {
                            return;
                        };
                        if active.window_id != window_id {
                            return;
                        }
                        active.view.pinned = !active.view.pinned;
                        (active.view.pinned, active.view.clone())
                    };
                    api.window_set_options(
                        ctx,
                        &window_id,
                        WindowSetOptionsOption {
                            close_on_blur: Some(!new_pinned),
                            ..Default::default()
                        },
                    );
                    update_popup_window(ctx, api, &window_id, &updated_view, false);
                }
                "popup_toggle_original" => {
                    let updated_view = {
                        let mut guard = manager.lock().unwrap();
                        let Some(active) = guard.active_popup.as_mut() else {
                            return;
                        };
                        if active.window_id != window_id {
                            return;
                        }
                        active.view.show_original = !active.view.show_original;
                        active.view.clone()
                    };
                    update_popup_window(ctx, api, &window_id, &updated_view, true);
                }
                "popup_select_target" => {
                    let new_target = event
                        .data
                        .get("Args")
                        .and_then(|v| v.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|v| v.as_str())
                        .unwrap_or("auto")
                        .to_string();
                    let updated_view = {
                        let mut guard = manager.lock().unwrap();
                        let Some(active) = guard.active_popup.as_mut() else {
                            return;
                        };
                        if active.window_id != window_id {
                            return;
                        }
                        active.view.selected_target = new_target;
                        active.view.status = TranslationStatus::Translating;
                        active.view.copied = false;
                        active.view.clone()
                    };
                    update_popup_window(ctx, api, &window_id, &updated_view, true);
                    translate_into_popup(ctx, api, manager, &window_id);
                }
                "popup_retry" => {
                    let updated_view = {
                        let mut guard = manager.lock().unwrap();
                        let Some(active) = guard.active_popup.as_mut() else {
                            return;
                        };
                        if active.window_id != window_id {
                            return;
                        }
                        active.view.status = TranslationStatus::Translating;
                        active.view.copied = false;
                        active.view.clone()
                    };
                    update_popup_window(ctx, api, &window_id, &updated_view, true);
                    translate_into_popup(ctx, api, manager, &window_id);
                }
                "popup_replace" => {
                    let translated = {
                        let guard = manager.lock().unwrap();
                        guard
                            .active_popup
                            .as_ref()
                            .filter(|p| p.window_id == window_id)
                            .and_then(|p| match &p.view.status {
                                TranslationStatus::Translated {
                                    translated_text, ..
                                } => Some(translated_text.clone()),
                                _ => None,
                            })
                    };
                    // Close the popup BEFORE restoring focus and pasting into the original app.
                    api.window_close(ctx, &window_id, WindowCloseOption {});
                    if let Some(text) = translated {
                        paste_with_fallback(ctx, api, &text);
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}

pub fn open_popup_and_translate(
    ctx: &Context,
    api: &WoxApi,
    manager: &Arc<Mutex<PopupManager>>,
    settings: Settings,
    text: String,
    target_override: Option<String>,
) {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        api.show_toast_msg(ctx, ShowToastMsgOption::new(t(ctx, api, "msg_empty_selection", &[])));
        return;
    }

    let selected_target = target_override
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_string());

    // When a popup is pinned, reuse it in place (preserving position, pin state, and CloseOnBlur=false)
    // instead of closing it and spawning a new unpinned window.
    let pinned_reuse = {
        let mut guard = manager.lock().unwrap();
        if let Some(active) = guard.active_popup.as_mut() {
            if active.view.pinned {
                active.settings = settings.clone();
                active.view.source_text = trimmed.clone();
                active.view.native_lang = settings.native_language.clone();
                active.view.foreign_lang = settings.foreign_language.clone();
                active.view.selected_target = selected_target.clone();
                active.view.status = TranslationStatus::Translating;
                active.view.copied = false;
                Some((active.window_id.clone(), active.view.clone()))
            } else {
                None
            }
        } else {
            None
        }
    };
    if let Some((window_id, loading_view)) = pinned_reuse {
        let data = render_popup_json(ctx, api, &loading_view);
        let updated = api.window_content_update(
            ctx,
            &window_id,
            WindowContentUpdateOption {
                data,
                ..Default::default()
            },
        );
        if updated.success {
            api.window_show(ctx, &window_id, WindowShowOption { activate: true });
            translate_into_popup(ctx, api, manager, &window_id);
            return;
        }
        // Stale window handle: drop it and fall through to create a fresh popup.
        let mut guard = manager.lock().unwrap();
        if guard
            .active_popup
            .as_ref()
            .is_some_and(|p| p.window_id == window_id)
        {
            guard.active_popup = None;
        }
    }

    let previous_id = {
        let mut guard = manager.lock().unwrap();
        guard.active_popup.take().map(|p| p.window_id)
    };
    if let Some(prev) = previous_id {
        api.window_close(ctx, &prev, WindowCloseOption {});
    }

    let initial_view = PopupViewState {
        source_text: trimmed,
        native_lang: settings.native_language.clone(),
        foreign_lang: settings.foreign_language.clone(),
        selected_target,
        status: TranslationStatus::Translating,
        pinned: false,
        show_original: false,
        copied: false,
    };
    let initial_data = render_popup_json(ctx, api, &initial_view);
    let mgr_for_cb = manager.clone();
    let created = api.create_window(
        ctx,
        CreateWindowOption {
            content: WindowContent::wox_view(initial_data),
            window: WindowOptions {
                presentation: Some(WindowPresentation::Overlay),
                anchor: Some(WindowAnchor::Cursor),
                offset_x: Some(POPUP_OFFSET_X),
                offset_y: Some(POPUP_OFFSET_Y),
                width: Some(POPUP_WIDTH),
                height: Some(POPUP_LOADING_HEIGHT),
                topmost: Some(true),
                focusable: Some(true),
                movable: Some(true),
                drag_content: Some(true),
                closable: Some(true),
                hide_chrome: Some(true),
                close_on_blur: Some(true),
                ..Default::default()
            },
        },
        move |cb_ctx, cb_api, ev| {
            handle_popup_event(cb_ctx, cb_api, &mgr_for_cb, ev);
        },
    );
    if !created.success || created.window_id.is_empty() {
        api.show_toast_msg(
            ctx,
            ShowToastMsgOption::new(if created.err_msg.is_empty() {
                "Failed to open popup window".to_string()
            } else {
                created.err_msg
            }),
        );
        return;
    }

    let window_id = created.window_id;
    {
        let mut guard = manager.lock().unwrap();
        guard.active_popup = Some(ActivePopup {
            window_id: window_id.clone(),
            settings,
            view: initial_view,
        });
    }
    api.window_show(ctx, &window_id, WindowShowOption { activate: true });
    translate_into_popup(ctx, api, manager, &window_id);
}

pub fn run_replace_flow(
    ctx: &Context,
    api: &WoxApi,
    manager: &Arc<Mutex<PopupManager>>,
    settings: Settings,
    text: String,
    target_override: Option<String>,
) {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        api.show_toast_msg(ctx, ShowToastMsgOption::new(t(ctx, api, "msg_empty_selection", &[])));
        return;
    }

    // Close any previous loading pill.
    let prev_pill = manager.lock().unwrap().active_pill_id.take();
    if let Some(id) = prev_pill {
        api.window_close(ctx, &id, WindowCloseOption {});
    }

    let pill_data = build_loading_pill_view(&t(ctx, api, "msg_translating", &[])).to_string();
    let created = api.create_window(
        ctx,
        CreateWindowOption {
            content: WindowContent::wox_view(pill_data),
            window: WindowOptions {
                presentation: Some(WindowPresentation::Overlay),
                anchor: Some(WindowAnchor::Cursor),
                offset_x: Some(POPUP_OFFSET_X),
                offset_y: Some(POPUP_OFFSET_Y),
                width: Some(PILL_WIDTH),
                height: Some(PILL_HEIGHT),
                topmost: Some(true),
                focusable: Some(false),
                closable: Some(false),
                hide_chrome: Some(true),
                close_on_blur: Some(false),
                ..Default::default()
            },
        },
        |_, _, _| {},
    );
    let pill_id = if created.success && !created.window_id.is_empty() {
        manager.lock().unwrap().active_pill_id = Some(created.window_id.clone());
        api.window_show(ctx, &created.window_id, WindowShowOption { activate: false });
        Some(created.window_id)
    } else {
        None
    };

    let result = run_translation(
        ctx,
        api,
        &settings,
        &trimmed,
        target_override.as_deref(),
    );

    // ALWAYS close the loading pill BEFORE activating the target app and pasting.
    if let Some(id) = pill_id {
        let mut guard = manager.lock().unwrap();
        if guard.active_pill_id.as_deref() == Some(id.as_str()) {
            guard.active_pill_id = None;
        }
        drop(guard);
        api.window_close(ctx, &id, WindowCloseOption {});
    }

    match result {
        Ok(translation) => paste_with_fallback(ctx, api, &translation.text),
        Err(error) => {
            let msg = t(ctx, api, "msg_translation_failed", &[("errorMessage", &error)]);
            api.show_toast_msg(ctx, ShowToastMsgOption::new(msg));
        }
    }
}

pub fn close_all(ctx: &Context, api: &WoxApi, manager: &Arc<Mutex<PopupManager>>) {
    let (popup_id, pill_id) = {
        let mut guard = manager.lock().unwrap();
        (
            guard.active_popup.take().map(|p| p.window_id),
            guard.active_pill_id.take(),
        )
    };
    if let Some(id) = popup_id {
        api.window_close(ctx, &id, WindowCloseOption {});
    }
    if let Some(id) = pill_id {
        api.window_close(ctx, &id, WindowCloseOption {});
    }
}
