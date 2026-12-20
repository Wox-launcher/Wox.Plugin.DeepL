use serde_json::{json, Value};

use crate::deepl::Usage;
use crate::languages::{language_short_name, TARGET_LANGUAGE_OPTIONS};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeySetupStatus {
    Unconfigured,
    Configured(String),
    Disabled(String),
    NotSilent(String),
}

#[derive(Debug, Clone)]
pub enum TranslationStatus {
    Ready,
    Translating,
    Translated {
        translated_text: String,
        detected_source: String,
        target_lang: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone)]
pub struct TranslationViewState {
    pub source_text: String,
    pub native_lang: String,
    pub foreign_lang: String,
    /// `"auto"` or a canonical code from `TARGET_LANGUAGE_OPTIONS`.
    pub selected_target: String,
    pub status: TranslationStatus,
    pub usage: Option<Usage>,
    pub usage_loading: bool,
    pub usage_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TranslationViewLabels {
    pub auto_label: String,
    pub translating: String,
    pub ready_hint: String,
    pub retry_hint: String,
    pub usage_label: String,
    pub usage_loading: String,
    pub usage_tooltip: String,
}

#[derive(Debug, Clone)]
pub struct HomeViewState {
    pub native_lang: String,
    pub foreign_lang: String,
    pub usage: Option<Usage>,
    pub usage_loading: bool,
    pub usage_error: Option<String>,
    pub show_hotkey_status: HotkeySetupStatus,
    pub replace_hotkey_status: HotkeySetupStatus,
}

#[derive(Debug, Clone)]
pub struct HomeViewLabels {
    pub type_hint: String,
    pub usage_label: String,
    pub usage_loading: String,
    pub usage_tooltip: String,
    pub show_title: String,
    pub show_desc: String,
    pub show_status_text: String,
    pub show_button_label: String,
    pub replace_title: String,
    pub replace_desc: String,
    pub replace_status_text: String,
    pub replace_button_label: String,
    pub demo_show_source: String,
    pub demo_show_translated: String,
    pub demo_replace_source: String,
    pub demo_replace_translated: String,
    pub demo_translating: String,
}

#[derive(Debug, Clone)]
pub struct PopupViewState {
    pub source_text: String,
    pub native_lang: String,
    pub foreign_lang: String,
    pub selected_target: String,
    pub status: TranslationStatus,
    pub pinned: bool,
    pub show_original: bool,
    pub copied: bool,
}

#[derive(Debug, Clone)]
pub struct PopupViewLabels {
    pub target_auto: String,
    pub translating: String,
    pub retry: String,
    pub copy: String,
    pub copied: String,
    pub replace: String,
    pub pin: String,
    pub unpin: String,
    pub close: String,
    pub show_original: String,
    pub hide_original: String,
    pub original: String,
    pub copy_original: String,
    pub chars_label: String,
}

fn target_select_options(auto_label: &str) -> Vec<Value> {
    let mut opts = Vec::with_capacity(TARGET_LANGUAGE_OPTIONS.len() + 1);
    opts.push(json!({ "value": "auto", "label": auto_label }));
    for opt in TARGET_LANGUAGE_OPTIONS {
        opts.push(json!({ "value": opt.code, "label": opt.label }));
    }
    opts
}

fn normalized_select_value(selected_target: &str) -> String {
    if selected_target == "auto" {
        return "auto".to_string();
    }
    if TARGET_LANGUAGE_OPTIONS
        .iter()
        .any(|opt| opt.code == selected_target)
    {
        selected_target.to_string()
    } else {
        "auto".to_string()
    }
}

fn format_keycap_label(token: &str) -> String {
    match token.trim().to_ascii_lowercase().as_str() {
        "cmd" | "command" | "meta" | "super" => "Cmd".to_string(),
        "ctrl" | "control" => "Ctrl".to_string(),
        "shift" => "Shift".to_string(),
        "alt" | "option" | "opt" => "Alt".to_string(),
        "enter" | "return" => "Enter".to_string(),
        "space" => "Space".to_string(),
        "tab" => "Tab".to_string(),
        "esc" | "escape" => "Esc".to_string(),
        "capslock" | "caps_lock" | "caps" => "CapsLock".to_string(),
        other => other.to_ascii_uppercase(),
    }
}

fn build_hotkey_status_node(status: &HotkeySetupStatus, status_text: &str) -> Value {
    match status {
        HotkeySetupStatus::Configured(hotkey) => {
            let mut children = vec![json!({
                "type": "text",
                "props": {
                    "text": "✓",
                    "style": {
                        "color": "$success",
                        "fontSize": "$fontMd",
                        "fontWeight": "semibold"
                    }
                }
            })];
            for token in hotkey.split('+').map(str::trim).filter(|s| !s.is_empty()) {
                children.push(json!({
                    "type": "view",
                    "props": {
                        "style": {
                            "padding": { "horizontal": 8, "vertical": 4 },
                            "backgroundColor": { "light": "#0000000f", "dark": "#ffffff14" },
                            "borderRadius": "$radiusSm"
                        }
                    },
                    "children": [
                        {
                            "type": "text",
                            "props": {
                                "text": format_keycap_label(token),
                                "style": {
                                    "color": "$text",
                                    "fontSize": "$fontMd",
                                    "fontWeight": "semibold"
                                }
                            }
                        }
                    ]
                }));
            }
            json!({
                "type": "row",
                "props": { "style": { "gap": 6, "alignItems": "center" } },
                "children": children
            })
        }
        HotkeySetupStatus::Disabled(_) | HotkeySetupStatus::NotSilent(_) => json!({
            "type": "text",
            "props": {
                "text": status_text,
                "style": {
                    "color": "$warning",
                    "fontSize": "$fontMd"
                }
            }
        }),
        HotkeySetupStatus::Unconfigured => json!({
            "type": "text",
            "props": {
                "text": status_text,
                "style": {
                    "color": "$textSecondary",
                    "fontSize": "$fontMd"
                }
            }
        }),
    }
}

fn build_hotkey_action_row(
    key: &str,
    status: &HotkeySetupStatus,
    status_text: &str,
    button_label: &str,
    handler: &str,
) -> Value {
    match status {
        HotkeySetupStatus::Configured(_) => json!({
            "type": "row",
            "props": {
                "style": {
                    "gap": "$space3",
                    "alignItems": "center",
                    "padding": { "top": 4 }
                }
            },
            "children": [
                build_hotkey_status_node(status, status_text),
                {
                    "type": "button",
                    "key": format!("{key}-btn"),
                    "props": {
                        "label": button_label,
                        "variant": "text",
                        "onPress": { "$handler": handler }
                    }
                }
            ]
        }),
        HotkeySetupStatus::Unconfigured => json!({
            "type": "row",
            "props": {
                "style": {
                    "gap": "$space2",
                    "alignItems": "center",
                    "padding": { "top": 4 }
                }
            },
            "children": [
                {
                    "type": "button",
                    "key": format!("{key}-btn"),
                    "props": {
                        "label": button_label,
                        "variant": "primary",
                        "onPress": { "$handler": handler }
                    }
                }
            ]
        }),
        HotkeySetupStatus::Disabled(_) | HotkeySetupStatus::NotSilent(_) => json!({
            "type": "row",
            "props": {
                "style": {
                    "gap": "$space3",
                    "alignItems": "center",
                    "padding": { "top": 4 }
                }
            },
            "children": [
                {
                    "type": "text",
                    "props": {
                        "text": status_text,
                        "style": {
                            "color": "$warning",
                            "fontSize": "$fontSm"
                        }
                    }
                },
                {
                    "type": "button",
                    "key": format!("{key}-btn"),
                    "props": {
                        "label": button_label,
                        "variant": "primary",
                        "onPress": { "$handler": handler }
                    }
                }
            ]
        }),
    }
}

pub fn format_number(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn format_compact_number(n: u64) -> String {
    if n >= 1_000_000 {
        let m = n as f64 / 1_000_000.0;
        if (m - m.round()).abs() < 0.05 {
            format!("{}M", m.round() as u64)
        } else {
            format!("{m:.1}M")
        }
    } else if n >= 1_000 {
        let k = n as f64 / 1_000.0;
        if (k - k.round()).abs() < 0.05 {
            format!("{}k", k.round() as u64)
        } else {
            format!("{k:.1}k")
        }
    } else {
        n.to_string()
    }
}

struct UsageIndicatorProps<'a> {
    key_prefix: &'a str,
    usage: &'a Option<Usage>,
    loading: bool,
    error: &'a Option<String>,
    label: &'a str,
    loading_label: &'a str,
    tooltip: &'a str,
    on_press_handler: Option<&'static str>,
}

fn build_usage_indicator(props: UsageIndicatorProps<'_>) -> Value {
    let row_key = format!("{}-usage-indicator", props.key_prefix);
    let ring_key = format!("{}-usage-ring", props.key_prefix);

    if props.loading {
        return json!({
            "type": "row",
            "key": row_key,
            "props": {
                "label": props.label,
                "tooltip": props.tooltip,
                "style": {
                    "gap": "$space2",
                    "alignItems": "center",
                    "padding": { "horizontal": "$space2", "vertical": 4 },
                    "borderRadius": "$radiusSm"
                }
            },
            "children": [
                {
                    "type": "loading",
                    "props": { "style": { "width": 18, "color": "$accent" } }
                },
                {
                    "type": "text",
                    "props": {
                        "text": props.loading_label,
                        "style": { "color": "$textSecondary", "fontSize": "$fontSm" }
                    }
                }
            ]
        });
    }

    let (ring_values, ring_colors, text_label, text_color) = if let Some(err) = props.error {
        let short = if err.chars().count() > 24 {
            format!("{}…", err.chars().take(24).collect::<String>())
        } else {
            err.clone()
        };
        (vec![1.0], vec!["$error"], short, "$error")
    } else if let Some(usage) = props.usage {
        let ratio = if usage.character_limit > 0 {
            (usage.character_count as f64 / usage.character_limit as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pct = (ratio * 100.0).round() as u64;
        let ring_color = if pct >= 95 {
            "$error"
        } else if pct >= 80 {
            "$warning"
        } else {
            "$accent"
        };
        let used = usage.character_count as f64;
        let remaining = usage.character_limit.saturating_sub(usage.character_count) as f64;
        let (values, colors) = if used == 0.0 && remaining == 0.0 {
            (vec![1.0], vec!["$border"])
        } else {
            (vec![used, remaining], vec![ring_color, "$border"])
        };
        let summary = format!(
            "{pct}% · {}/{}",
            format_compact_number(usage.character_count),
            format_compact_number(usage.character_limit)
        );
        (values, colors, summary, "$textSecondary")
    } else {
        (
            vec![1.0],
            vec!["$border"],
            props.label.to_string(),
            "$textSecondary",
        )
    };

    let mut row_props = serde_json::Map::new();
    row_props.insert("label".to_string(), json!(props.label));
    row_props.insert("tooltip".to_string(), json!(props.tooltip));
    row_props.insert(
        "style".to_string(),
        json!({
            "gap": "$space2",
            "alignItems": "center",
            "padding": { "horizontal": "$space2", "vertical": 4 },
            "borderRadius": "$radiusSm"
        }),
    );
    if let Some(handler) = props.on_press_handler {
        row_props.insert("onPress".to_string(), json!({ "$handler": handler }));
        row_props.insert(
            "hoverStyle".to_string(),
            json!({ "backgroundColor": "$hover" }),
        );
    }

    json!({
        "type": "row",
        "key": row_key,
        "props": Value::Object(row_props),
        "children": [
            {
                "type": "pie-chart",
                "key": ring_key,
                "props": {
                    "values": ring_values,
                    "label": props.label,
                    "chart": {
                        "innerRadius": 0.66,
                        "colors": ring_colors,
                        "hover": false,
                        "tooltip": false
                    },
                    "style": { "width": 22, "height": 22 }
                }
            },
            {
                "type": "text",
                "props": {
                    "text": text_label,
                    "style": { "color": text_color, "fontSize": "$fontSm" }
                }
            }
        ]
    })
}

fn build_show_illustration(labels: &HomeViewLabels) -> Value {
    json!({
        "type": "stack",
        "key": "demo-show-stage",
        "props": {
            "style": {
                "width": 268,
                "height": 112,
                "backgroundColor": { "light": "#0000000b", "dark": "#00000033" },
                "borderRadius": "$radiusMd"
            }
        },
        "children": [
            // Dim mock document header line
            {
                "type": "view",
                "key": "demo-show-doc-line-1",
                "props": {
                    "style": {
                        "left": 14,
                        "top": 12,
                        "width": 96,
                        "height": 5,
                        "borderRadius": 3,
                        "backgroundColor": { "light": "#00000018", "dark": "#ffffff1c" }
                    }
                }
            },
            // Highlighted selection text
            {
                "type": "view",
                "key": "demo-show-selection",
                "props": {
                    "style": {
                        "left": 14,
                        "top": 24,
                        "padding": { "horizontal": 6, "vertical": 2 },
                        "borderRadius": 4,
                        "backgroundColor": { "light": "#3b82f624", "dark": "#60a5fa30" }
                    },
                    "timeline": {
                        "playbackId": "demo-show-sel",
                        "duration": 4200,
                        "loop": true,
                        "keyframes": [
                            { "at": 0, "opacity": 0.45 },
                            { "at": 400, "opacity": 1.0 },
                            { "at": 3600, "opacity": 1.0 },
                            { "at": 4000, "opacity": 0.45 },
                            { "at": 4200, "opacity": 0.45 }
                        ]
                    }
                },
                "children": [
                    {
                        "type": "text",
                        "props": {
                            "text": labels.demo_show_source,
                            "style": { "color": "$text", "fontSize": "$fontSm" }
                        }
                    }
                ]
            },
            // Floating popup card sliding in beside selection
            {
                "type": "column",
                "key": "demo-show-popup",
                "props": {
                    "style": {
                        "shadow": "md",
                        "left": 24,
                        "right": 12,
                        "top": 52,
                        "padding": { "horizontal": 10, "vertical": 7 },
                        "gap": 3,
                        "borderRadius": "$radiusSm",
                        "backgroundColor": "$surface",
                        "borderColor": { "light": "#00000018", "dark": "#ffffff22" },
                        "borderWidth": 1
                    },
                    "timeline": {
                        "playbackId": "demo-show-pop",
                        "duration": 4200,
                        "loop": true,
                        "keyframes": [
                            { "at": 0, "opacity": 0.0, "translateY": 8, "scale": 0.96 },
                            { "at": 900, "opacity": 0.0, "translateY": 8, "scale": 0.96 },
                            { "at": 1300, "opacity": 1.0, "translateY": 0, "scale": 1.0 },
                            { "at": 3450, "opacity": 1.0, "translateY": 0, "scale": 1.0 },
                            { "at": 3900, "opacity": 0.0, "translateY": 4, "scale": 0.98 },
                            { "at": 4200, "opacity": 0.0, "translateY": 8, "scale": 0.96 }
                        ]
                    }
                },
                "children": [
                    {
                        "type": "row",
                        "props": { "style": { "gap": 6, "alignItems": "center" } },
                        "children": [
                            {
                                "type": "text",
                                "props": {
                                    "text": "EN → ZH",
                                    "style": {
                                        "color": "$textSecondary",
                                        "fontSize": "$fontSm",
                                        "fontWeight": "semibold"
                                    }
                                }
                            },
                            { "type": "spacer" },
                            {
                                "type": "image",
                                "props": {
                                    "icon": "action.copy",
                                    "style": { "width": 12, "height": 12 }
                                }
                            }
                        ]
                    },
                    {
                        "type": "text",
                        "props": {
                            "text": labels.demo_show_translated,
                            "style": {
                                "color": "$text",
                                "fontSize": "$fontSm",
                                "fontWeight": "semibold"
                            }
                        }
                    }
                ]
            }
        ]
    })
}

fn build_replace_illustration(labels: &HomeViewLabels) -> Value {
    json!({
        "type": "stack",
        "key": "demo-replace-stage",
        "props": {
            "style": {
                "width": 268,
                "height": 112,
                "backgroundColor": { "light": "#0000000b", "dark": "#00000033" },
                "borderRadius": "$radiusMd"
            }
        },
        "children": [
            // Subtle top skeleton line for editor context
            {
                "type": "view",
                "key": "demo-replace-doc-line-top",
                "props": {
                    "style": {
                        "left": 16,
                        "top": 18,
                        "width": 124,
                        "height": 5,
                        "borderRadius": 3,
                        "backgroundColor": { "light": "#00000016", "dark": "#ffffff18" }
                    }
                }
            },
            // Subtle bottom skeleton line for editor context
            {
                "type": "view",
                "key": "demo-replace-doc-line-bottom",
                "props": {
                    "style": {
                        "left": 16,
                        "top": 88,
                        "width": 88,
                        "height": 5,
                        "borderRadius": 3,
                        "backgroundColor": { "light": "#00000016", "dark": "#ffffff18" }
                    }
                }
            },
            // Phase 1: Highlighted original text
            {
                "type": "view",
                "key": "demo-replace-phase-src",
                "props": {
                    "style": {
                        "left": 16,
                        "top": 44,
                        "padding": { "horizontal": 6, "vertical": 3 },
                        "borderRadius": 4,
                        "backgroundColor": { "light": "#3b82f624", "dark": "#60a5fa30" }
                    },
                    "timeline": {
                        "playbackId": "demo-rep-src",
                        "duration": 4200,
                        "loop": true,
                        "keyframes": [
                            { "at": 0, "opacity": 1.0 },
                            { "at": 1150, "opacity": 1.0 },
                            { "at": 1400, "opacity": 0.0 },
                            { "at": 3850, "opacity": 0.0 },
                            { "at": 4150, "opacity": 1.0 },
                            { "at": 4200, "opacity": 1.0 }
                        ]
                    }
                },
                "children": [
                    {
                        "type": "text",
                        "props": {
                            "text": labels.demo_replace_source,
                            "style": { "color": "$text", "fontSize": "$fontSm" }
                        }
                    }
                ]
            },
            // Phase 2: Translating spinner pill
            {
                "type": "row",
                "key": "demo-replace-phase-loading",
                "props": {
                    "style": {
                        "left": 16,
                        "top": 44,
                        "gap": 6,
                        "alignItems": "center"
                    },
                    "timeline": {
                        "playbackId": "demo-rep-load",
                        "duration": 4200,
                        "loop": true,
                        "keyframes": [
                            { "at": 0, "opacity": 0.0 },
                            { "at": 1350, "opacity": 0.0 },
                            { "at": 1550, "opacity": 1.0 },
                            { "at": 2150, "opacity": 1.0 },
                            { "at": 2350, "opacity": 0.0 },
                            { "at": 4200, "opacity": 0.0 }
                        ]
                    }
                },
                "children": [
                    {
                        "type": "loading",
                        "props": { "style": { "width": 12, "color": "$accent" } }
                    },
                    {
                        "type": "text",
                        "props": {
                            "text": labels.demo_translating,
                            "style": { "color": "$textSecondary", "fontSize": "$fontSm" }
                        }
                    }
                ]
            },
            // Phase 3: Replaced translated text + blinking caret
            {
                "type": "row",
                "key": "demo-replace-phase-done",
                "props": {
                    "style": {
                        "left": 16,
                        "top": 44,
                        "gap": 4,
                        "alignItems": "center"
                    },
                    "timeline": {
                        "playbackId": "demo-rep-done",
                        "duration": 4200,
                        "loop": true,
                        "keyframes": [
                            { "at": 0, "opacity": 0.0, "translateY": 4 },
                            { "at": 2250, "opacity": 0.0, "translateY": 4 },
                            { "at": 2550, "opacity": 1.0, "translateY": 0 },
                            { "at": 3650, "opacity": 1.0, "translateY": 0 },
                            { "at": 3900, "opacity": 0.0, "translateY": 0 },
                            { "at": 4200, "opacity": 0.0, "translateY": 4 }
                        ]
                    }
                },
                "children": [
                    {
                        "type": "text",
                        "props": {
                            "text": labels.demo_replace_translated,
                            "style": {
                                "color": "$text",
                                "fontSize": "$fontSm",
                                "fontWeight": "semibold"
                            }
                        }
                    },
                    {
                        "type": "view",
                        "key": "demo-replace-caret",
                        "props": {
                            "style": {
                                "width": 2,
                                "height": 15,
                                "borderRadius": 1,
                                "backgroundColor": "$accent"
                            },
                            "animation": { "type": "pulse", "duration": 900 }
                        }
                    }
                ]
            }
        ]
    })
}

fn build_feature_row(
    key: &str,
    icon: &str,
    title: &str,
    desc: &str,
    illustration: Value,
    status: &HotkeySetupStatus,
    status_text: &str,
    button_label: &str,
    handler: &str,
) -> Value {
    json!({
        "type": "row",
        "key": key,
        "props": {
            "style": {
                "flex": 1,
                "padding": "$space4",
                "gap": "$space4",
                "alignItems": "center",
                "backgroundColor": { "light": "#00000008", "dark": "#ffffff0b" },
                "borderRadius": 10
            }
        },
        "children": [
            {
                "type": "column",
                "props": {
                    "style": {
                        "flex": 1,
                        "gap": "$space2",
                        "justifyContent": "center"
                    }
                },
                "children": [
                    {
                        "type": "row",
                        "props": { "style": { "gap": "$space2", "alignItems": "center" } },
                        "children": [
                            {
                                "type": "image",
                                "props": {
                                    "icon": icon,
                                    "style": { "width": 18, "height": 18 }
                                }
                            },
                            {
                                "type": "text",
                                "props": {
                                    "text": title,
                                    "style": {
                                        "color": "$text",
                                        "fontSize": "$fontLg",
                                        "fontWeight": "semibold"
                                    }
                                }
                            }
                        ]
                    },
                    {
                        "type": "text",
                        "props": {
                            "text": desc,
                            "style": {
                                "color": "$textSecondary",
                                "fontSize": "$fontSm",
                                "lineHeight": 20
                            }
                        }
                    },
                    build_hotkey_action_row(key, status, status_text, button_label, handler)
                ]
            },
            illustration
        ]
    })
}

pub fn build_home_view(state: &HomeViewState, labels: &HomeViewLabels) -> Value {
    let pair = format!(
        "{} ↔ {}",
        language_short_name(&state.native_lang),
        language_short_name(&state.foreign_lang)
    );

    let show_row = build_feature_row(
        "onboarding-show-card",
        "action.preview",
        &labels.show_title,
        &labels.show_desc,
        build_show_illustration(labels),
        &state.show_hotkey_status,
        &labels.show_status_text,
        &labels.show_button_label,
        "setup_show_hotkey",
    );
    let replace_row = build_feature_row(
        "onboarding-replace-card",
        "action.paste",
        &labels.replace_title,
        &labels.replace_desc,
        build_replace_illustration(labels),
        &state.replace_hotkey_status,
        &labels.replace_status_text,
        &labels.replace_button_label,
        "setup_replace_hotkey",
    );

    json!({
        "version": 1,
        "root": {
            "type": "column",
            "key": "deepl-home-root",
            "props": {
                "style": {
                    "padding": "$space4",
                    "gap": "$space3",
                    "flex": 1,
                    "alignItems": "stretch"
                }
            },
            "children": [
                {
                    "type": "row",
                    "key": "home-header",
                    "props": { "style": { "gap": "$space2", "alignItems": "center" } },
                    "children": [
                        {
                            "type": "tag",
                            "key": "pair-tag",
                            "props": { "text": pair, "style": { "color": "$text" } }
                        },
                        {
                            "type": "text",
                            "props": {
                                "text": labels.type_hint,
                                "style": { "color": "$textSecondary", "fontSize": "$fontSm" }
                            }
                        },
                        { "type": "spacer" },
                        build_usage_indicator(UsageIndicatorProps {
                            key_prefix: "home",
                            usage: &state.usage,
                            loading: state.usage_loading,
                            error: &state.usage_error,
                            label: &labels.usage_label,
                            loading_label: &labels.usage_loading,
                            tooltip: &labels.usage_tooltip,
                            on_press_handler: Some("refresh_usage"),
                        })
                    ]
                },
                {
                    "type": "column",
                    "key": "onboarding-cards",
                    "props": {
                        "style": {
                            "flex": 1,
                            "gap": "$space3",
                            "alignItems": "stretch"
                        }
                    },
                    "children": [show_row, replace_row]
                }
            ]
        }
    })
}

pub fn build_translation_view(state: &TranslationViewState, labels: &TranslationViewLabels) -> Value {
    let direction_label = match &state.status {
        TranslationStatus::Translated {
            detected_source,
            target_lang,
            ..
        } => {
            if !detected_source.trim().is_empty() {
                format!(
                    "{} → {}",
                    language_short_name(detected_source),
                    language_short_name(target_lang)
                )
            } else {
                language_short_name(target_lang)
            }
        }
        _ if state.selected_target != "auto" => {
            format!(
                "{} → {}",
                labels.auto_label,
                language_short_name(&state.selected_target)
            )
        }
        _ => format!(
            "{} ↔ {}",
            language_short_name(&state.native_lang),
            language_short_name(&state.foreign_lang)
        ),
    };

    let is_long_translated = match &state.status {
        TranslationStatus::Translated {
            translated_text, ..
        } => translated_text.chars().count() > 420 || translated_text.lines().count() > 8,
        _ => false,
    };

    let body_node = if let (true, TranslationStatus::Translated { translated_text, .. }) =
        (is_long_translated, &state.status)
    {
        json!({
            "type": "scroll",
            "key": "body-scroll",
            "props": { "style": { "flex": 1 } },
            "children": [
                {
                    "type": "text",
                    "key": "translated-text",
                    "props": {
                        "text": translated_text,
                        "style": {
                            "color": "$text",
                            "fontSize": "$fontLg",
                            "lineHeight": 26,
                            "textAlign": "center"
                        }
                    }
                }
            ]
        })
    } else {
        let children = match &state.status {
            TranslationStatus::Ready => vec![json!({
                "type": "text",
                "key": "ready-hint",
                "props": {
                    "text": labels.ready_hint,
                    "style": {
                        "color": "$textSecondary",
                        "fontSize": "$fontLg",
                        "textAlign": "center"
                    }
                }
            })],
            TranslationStatus::Translating => vec![json!({
                "type": "row",
                "key": "translating-row",
                "props": { "style": { "gap": "$space2", "alignItems": "center", "justifyContent": "center" } },
                "children": [
                    {
                        "type": "loading",
                        "props": { "style": { "width": 18, "color": "$accent" } }
                    },
                    {
                        "type": "text",
                        "props": {
                            "text": labels.translating,
                            "style": { "color": "$textSecondary", "fontSize": "$fontLg" }
                        }
                    }
                ]
            })],
            TranslationStatus::Translated {
                translated_text, ..
            } => {
                let is_short = translated_text.chars().count() <= 80;
                vec![json!({
                    "type": "text",
                    "key": "translated-text",
                    "props": {
                        "text": translated_text,
                        "style": {
                            "color": "$text",
                            "fontSize": if is_short { "$fontTitle" } else { "$fontLg" },
                            "lineHeight": if is_short { 32 } else { 26 },
                            "textAlign": "center"
                        }
                    }
                })]
            }
            TranslationStatus::Error { message } => vec![
                json!({
                    "type": "text",
                    "props": {
                        "text": message,
                        "style": {
                            "color": "$error",
                            "fontSize": "$fontMd",
                            "textAlign": "center"
                        }
                    }
                }),
                json!({
                    "type": "text",
                    "props": {
                        "text": labels.retry_hint,
                        "style": {
                            "color": "$textSecondary",
                            "fontSize": "$fontSm",
                            "textAlign": "center"
                        }
                    }
                }),
            ],
        };
        json!({
            "type": "column",
            "key": "body-center",
            "props": {
                "style": {
                    "flex": 1,
                    "justifyContent": "center",
                    "alignItems": "center",
                    "padding": { "horizontal": "$space4" },
                    "gap": "$space3"
                }
            },
            "children": children
        })
    };

    json!({
        "version": 1,
        "root": {
            "type": "column",
            "key": "deepl-translation-root",
            "props": {
                "style": {
                    "padding": "$space4",
                    "gap": "$space3",
                    "flex": 1,
                    "alignItems": "stretch"
                }
            },
            "children": [
                {
                    "type": "row",
                    "key": "header",
                    "props": { "style": { "gap": "$space2", "alignItems": "center" } },
                    "children": [
                        {
                            "type": "tag",
                            "key": "direction-tag",
                            "props": { "text": direction_label, "style": { "color": "$text" } }
                        },
                        { "type": "spacer" },
                        build_usage_indicator(UsageIndicatorProps {
                            key_prefix: "translation",
                            usage: &state.usage,
                            loading: state.usage_loading,
                            error: &state.usage_error,
                            label: &labels.usage_label,
                            loading_label: &labels.usage_loading,
                            tooltip: &labels.usage_tooltip,
                            on_press_handler: None,
                        })
                    ]
                },
                body_node
            ]
        }
    })
}

pub fn build_loading_pill_view(text: &str) -> Value {
    json!({
        "version": 1,
        "root": {
            "type": "row",
            "key": "deepl-loading-pill",
            "props": {
                "style": {
                    "flex": 1,
                    "padding": { "horizontal": "$space3", "vertical": "$space2" },
                    "gap": "$space2",
                    "alignItems": "center",
                    "justifyContent": "center"
                }
            },
            "children": [
                {
                    "type": "loading",
                    "props": { "style": { "width": 14, "color": "$accent" } }
                },
                {
                    "type": "text",
                    "props": {
                        "text": text,
                        "style": { "color": "$text", "fontSize": "$fontSm" }
                    }
                }
            ]
        }
    })
}

pub fn build_popup_view(state: &PopupViewState, labels: &PopupViewLabels) -> Value {
    let source_badge = match &state.status {
        TranslationStatus::Translated {
            detected_source, ..
        } if !detected_source.trim().is_empty() => language_short_name(detected_source),
        _ => "DeepL".to_string(),
    };

    let pin_icon = if state.pinned {
        "control.pin-filled"
    } else {
        "control.pin"
    };
    let pin_label = if state.pinned {
        &labels.unpin
    } else {
        &labels.pin
    };
    let copy_icon = if state.copied {
        "control.check"
    } else {
        "action.copy"
    };
    let copy_label = if state.copied {
        &labels.copied
    } else {
        &labels.copy
    };

    let mut header_children = vec![
        json!({
            "type": "tag",
            "key": "popup-source-tag",
            "props": { "text": source_badge, "style": { "color": "$text" } }
        }),
        json!({
            "type": "text",
            "props": { "text": "→", "style": { "color": "$textSecondary", "fontSize": "$fontSm" } }
        }),
        json!({
            "type": "select",
            "key": "popup-target-select",
            "props": {
                "name": "target_lang",
                "label": "",
                "value": normalized_select_value(&state.selected_target),
                "options": target_select_options(&labels.target_auto),
                "onChange": { "$handler": "popup_select_target" },
                "style": { "width": 172 }
            }
        }),
        json!({ "type": "spacer" }),
        json!({
            "type": "icon-button",
            "key": "popup-pin-btn",
            "props": {
                "icon": pin_icon,
                "label": pin_label,
                "tooltip": pin_label,
                "onPress": { "$handler": "popup_toggle_pin" }
            }
        }),
    ];

    if matches!(state.status, TranslationStatus::Translated { .. }) {
        let copy_tooltip = if state.copied {
            copy_label.to_string()
        } else {
            format!("{copy_label} (Enter)")
        };
        header_children.push(json!({
            "type": "icon-button",
            "key": "popup-copy-btn",
            "props": {
                "icon": copy_icon,
                "label": copy_label,
                "tooltip": copy_tooltip,
                "onPress": { "$handler": "popup_copy" }
            }
        }));
        header_children.push(json!({
            "type": "icon-button",
            "key": "popup-replace-btn",
            "props": {
                "icon": "action.paste",
                "label": labels.replace,
                "tooltip": format!("{} (Shift+Enter)", labels.replace),
                "onPress": { "$handler": "popup_replace" }
            }
        }));
    }

    header_children.push(json!({
        "type": "icon-button",
        "key": "popup-close-btn",
        "props": {
            "icon": "control.close",
            "label": labels.close,
            "tooltip": format!("{} (Esc)", labels.close),
            "onPress": { "$handler": "popup_close" }
        }
    }));

    let body = match &state.status {
        TranslationStatus::Translating | TranslationStatus::Ready => json!({
            "type": "row",
            "key": "popup-loading",
            "props": { "style": { "gap": "$space2", "alignItems": "center", "padding": "$space2" } },
            "children": [
                {
                    "type": "loading",
                    "props": { "style": { "width": 16, "color": "$accent" } }
                },
                {
                    "type": "text",
                    "props": {
                        "text": labels.translating,
                        "style": { "color": "$textSecondary", "fontSize": "$fontMd" }
                    }
                }
            ]
        }),
        TranslationStatus::Translated {
            translated_text, ..
        } => {
            let mut children = vec![json!({
                "type": "text",
                "key": "popup-translated-text",
                "props": {
                    "text": translated_text,
                    "selectable": true,
                    "style": {
                        "color": "$text",
                        "fontSize": "$fontLg",
                        "lineHeight": 24
                    }
                }
            })];
            if state.show_original {
                children.push(json!({ "type": "divider" }));
                children.push(json!({
                    "type": "column",
                    "key": "popup-original-card",
                    "props": {
                        "style": {
                            "padding": "$space2",
                            "backgroundColor": "$surface",
                            "borderColor": "$border",
                            "borderWidth": 1,
                            "borderRadius": "$radiusSm",
                            "gap": "$space1"
                        }
                    },
                    "children": [
                        {
                            "type": "row",
                            "props": { "style": { "alignItems": "center", "gap": "$space2" } },
                            "children": [
                                {
                                    "type": "text",
                                    "props": {
                                        "text": labels.original,
                                        "style": { "color": "$textSecondary", "fontSize": "$fontSm" }
                                    }
                                },
                                { "type": "spacer" },
                                {
                                    "type": "icon-button",
                                    "key": "popup-copy-source-btn",
                                    "props": {
                                        "icon": "action.copy",
                                        "label": labels.copy_original,
                                        "tooltip": labels.copy_original,
                                        "onPress": { "$handler": "popup_copy_source" }
                                    }
                                }
                            ]
                        },
                        {
                            "type": "text",
                            "key": "popup-source-text",
                            "props": {
                                "text": state.source_text,
                                "selectable": true,
                                "style": { "color": "$textSecondary", "fontSize": "$fontSm", "lineHeight": 20 }
                            }
                        }
                    ]
                }));
            }
            json!({
                "type": "column",
                "key": "popup-translated-body",
                "props": { "style": { "gap": "$space2" } },
                "children": children
            })
        }
        TranslationStatus::Error { message } => json!({
            "type": "column",
            "key": "popup-error-body",
            "props": { "style": { "gap": "$space2" } },
            "children": [
                {
                    "type": "text",
                    "props": {
                        "text": message,
                        "selectable": true,
                        "style": { "color": "$error", "fontSize": "$fontMd" }
                    }
                },
                {
                    "type": "row",
                    "props": { "style": { "gap": "$space2" } },
                    "children": [
                        {
                            "type": "button",
                            "key": "popup-retry-btn",
                            "props": {
                                "label": labels.retry,
                                "variant": "outline",
                                "onPress": { "$handler": "popup_retry" }
                            }
                        }
                    ]
                }
            ]
        }),
    };

    let mut root_children = vec![
        json!({
            "type": "row",
            "key": "popup-header",
            "props": { "style": { "gap": "$space1", "alignItems": "center" } },
            "children": header_children
        }),
        json!({ "type": "divider" }),
        json!({
            "type": "scroll",
            "key": "popup-body-scroll",
            "props": { "style": { "flex": 1 } },
            "children": [body]
        }),
    ];

    if matches!(state.status, TranslationStatus::Translated { .. }) {
        let toggle_label = if state.show_original {
            format!("{} ▾", labels.hide_original)
        } else {
            format!("{} ▸", labels.show_original)
        };
        root_children.push(json!({ "type": "divider" }));
        root_children.push(json!({
            "type": "row",
            "key": "popup-footer",
            "props": { "style": { "alignItems": "center", "gap": "$space2" } },
            "children": [
                {
                    "type": "button",
                    "key": "popup-toggle-original-btn",
                    "props": {
                        "label": toggle_label,
                        "variant": "text",
                        "onPress": { "$handler": "popup_toggle_original" }
                    }
                },
                { "type": "spacer" },
                {
                    "type": "text",
                    "props": {
                        "text": labels.chars_label,
                        "style": { "color": "$textSecondary", "fontSize": "$fontSm" }
                    }
                }
            ]
        }));
    }

    let mut root_props = serde_json::Map::new();
    root_props.insert(
        "style".to_string(),
        json!({
            "padding": "$space3",
            "gap": "$space2",
            "flex": 1
        }),
    );
    match &state.status {
        TranslationStatus::Translated { .. } => {
            root_props.insert(
                "shortcuts".to_string(),
                json!([
                    { "key": "enter", "onPress": { "$handler": "popup_copy_and_close" } },
                    { "key": "shift+enter", "onPress": { "$handler": "popup_replace" } }
                ]),
            );
        }
        TranslationStatus::Error { .. } => {
            root_props.insert(
                "shortcuts".to_string(),
                json!([
                    { "key": "enter", "onPress": { "$handler": "popup_retry" } }
                ]),
            );
        }
        TranslationStatus::Ready | TranslationStatus::Translating => {}
    }

    json!({
        "version": 1,
        "root": {
            "type": "column",
            "key": "deepl-popup-root",
            "props": Value::Object(root_props),
            "children": root_children
        }
    })
}
