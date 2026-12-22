use std::collections::HashMap;

pub struct LanguageOption {
    pub label: &'static str,
    pub code: &'static str,
    pub short_name: &'static str,
    pub keywords: &'static [&'static str],
}

pub const TARGET_LANGUAGE_OPTIONS: &[LanguageOption] = &[
    LanguageOption {
        label: "Bulgarian (bg)",
        code: "bg",
        short_name: "BG",
        keywords: &["bg", "bulgarian", "保加利亚语"],
    },
    LanguageOption {
        label: "Czech (cs)",
        code: "cs",
        short_name: "CS",
        keywords: &["cs", "czech", "捷克语"],
    },
    LanguageOption {
        label: "Danish (da)",
        code: "da",
        short_name: "DA",
        keywords: &["da", "danish", "丹麦语"],
    },
    LanguageOption {
        label: "German (de)",
        code: "de",
        short_name: "DE",
        keywords: &["de", "german", "deutsch", "德语"],
    },
    LanguageOption {
        label: "Greek (el)",
        code: "el",
        short_name: "EL",
        keywords: &["el", "greek", "希腊语"],
    },
    LanguageOption {
        label: "Spanish (es)",
        code: "es",
        short_name: "ES",
        keywords: &["es", "spanish", "espanol", "西班牙语"],
    },
    LanguageOption {
        label: "Estonian (et)",
        code: "et",
        short_name: "ET",
        keywords: &["et", "estonian", "爱沙尼亚语"],
    },
    LanguageOption {
        label: "Finnish (fi)",
        code: "fi",
        short_name: "FI",
        keywords: &["fi", "finnish", "芬兰语"],
    },
    LanguageOption {
        label: "French (fr)",
        code: "fr",
        short_name: "FR",
        keywords: &["fr", "french", "francais", "法语"],
    },
    LanguageOption {
        label: "Hungarian (hu)",
        code: "hu",
        short_name: "HU",
        keywords: &["hu", "hungarian", "匈牙利语"],
    },
    LanguageOption {
        label: "Indonesian (id)",
        code: "id",
        short_name: "ID",
        keywords: &["id", "indonesian", "印尼语"],
    },
    LanguageOption {
        label: "Italian (it)",
        code: "it",
        short_name: "IT",
        keywords: &["it", "italian", "italiano", "意大利语"],
    },
    LanguageOption {
        label: "Japanese (ja)",
        code: "ja",
        short_name: "JA",
        keywords: &["ja", "jp", "japanese", "日语", "日本語"],
    },
    LanguageOption {
        label: "Korean (ko)",
        code: "ko",
        short_name: "KO",
        keywords: &["ko", "kr", "korean", "韩语", "한국어"],
    },
    LanguageOption {
        label: "Lithuanian (lt)",
        code: "lt",
        short_name: "LT",
        keywords: &["lt", "lithuanian", "立陶宛语"],
    },
    LanguageOption {
        label: "Latvian (lv)",
        code: "lv",
        short_name: "LV",
        keywords: &["lv", "latvian", "拉脱维亚语"],
    },
    LanguageOption {
        label: "Norwegian Bokmal (nb)",
        code: "nb",
        short_name: "NB",
        keywords: &["nb", "norwegian", "挪威语"],
    },
    LanguageOption {
        label: "Dutch (nl)",
        code: "nl",
        short_name: "NL",
        keywords: &["nl", "dutch", "nederlands", "荷兰语"],
    },
    LanguageOption {
        label: "Polish (pl)",
        code: "pl",
        short_name: "PL",
        keywords: &["pl", "polish", "波兰语"],
    },
    LanguageOption {
        label: "Romanian (ro)",
        code: "ro",
        short_name: "RO",
        keywords: &["ro", "romanian", "罗马尼亚语"],
    },
    LanguageOption {
        label: "Russian (ru)",
        code: "ru",
        short_name: "RU",
        keywords: &["ru", "russian", "俄语"],
    },
    LanguageOption {
        label: "Slovak (sk)",
        code: "sk",
        short_name: "SK",
        keywords: &["sk", "slovak", "斯洛伐克语"],
    },
    LanguageOption {
        label: "Slovenian (sl)",
        code: "sl",
        short_name: "SL",
        keywords: &["sl", "slovenian", "斯洛文尼亚语"],
    },
    LanguageOption {
        label: "Swedish (sv)",
        code: "sv",
        short_name: "SV",
        keywords: &["sv", "swedish", "瑞典语"],
    },
    LanguageOption {
        label: "Turkish (tr)",
        code: "tr",
        short_name: "TR",
        keywords: &["tr", "turkish", "土耳其语"],
    },
    LanguageOption {
        label: "Ukrainian (uk)",
        code: "uk",
        short_name: "UK",
        keywords: &["uk", "ukrainian", "乌克兰语"],
    },
    LanguageOption {
        label: "Chinese (zh)",
        code: "zh",
        short_name: "ZH",
        keywords: &["zh", "cn", "chinese", "中文"],
    },
    LanguageOption {
        label: "English (UK) (en-GB)",
        code: "en-GB",
        short_name: "EN-GB",
        keywords: &["en-gb", "uk", "british", "english", "英式英语"],
    },
    LanguageOption {
        label: "English (US) (en-US)",
        code: "en-US",
        short_name: "EN-US",
        keywords: &["en", "en-us", "us", "american", "english", "英语", "美式英语"],
    },
    LanguageOption {
        label: "Portuguese (Brazil) (pt-BR)",
        code: "pt-BR",
        short_name: "PT-BR",
        keywords: &["pt-br", "br", "brazilian", "portuguese", "巴西葡萄牙语"],
    },
    LanguageOption {
        label: "Portuguese (Portugal) (pt-PT)",
        code: "pt-PT",
        short_name: "PT-PT",
        keywords: &["pt", "pt-pt", "portuguese", "葡萄牙语"],
    },
];

/// Region-less lowercase language code, e.g. "en-US" -> "en".
pub fn language_family(code: &str) -> String {
    code.split('-').next().unwrap_or(code).to_ascii_lowercase()
}

/// Resolves a user/alias language code to the canonical DeepL target code in `TARGET_LANGUAGE_OPTIONS`.
pub fn resolve_language_code(input: &str) -> Option<&'static str> {
    let norm = input.trim().to_ascii_lowercase().replace('_', "-");
    if norm.is_empty() {
        return None;
    }
    let aliased = match norm.as_str() {
        "en" => "en-us",
        "zh-cn" | "zh-hans" | "zh-sg" | "cn" => "zh",
        "jp" => "ja",
        "kr" => "ko",
        "pt" => "pt-pt",
        other => other,
    };
    TARGET_LANGUAGE_OPTIONS
        .iter()
        .find(|opt| opt.code.eq_ignore_ascii_case(aliased))
        .map(|opt| opt.code)
}

pub fn language_short_name(code: &str) -> String {
    if let Some(opt) = TARGET_LANGUAGE_OPTIONS
        .iter()
        .find(|opt| opt.code.eq_ignore_ascii_case(code))
    {
        return opt.short_name.to_string();
    }
    let upper = code.trim().to_ascii_uppercase();
    if upper.is_empty() {
        "?".to_string()
    } else {
        upper
    }
}

/// DeepL only accepts `formality` on a subset of target languages; sending it elsewhere returns HTTP 400.
pub fn supports_formality(target_code: &str) -> bool {
    let norm = target_code.trim().to_ascii_lowercase().replace('_', "-");
    matches!(
        norm.as_str(),
        "de" | "fr" | "it" | "es" | "nl" | "pl" | "pt-br" | "pt-pt" | "ja" | "ru" | "vi"
    )
}

/// Parses an optional inline target prefix: `><lang> <text>`, `-><lang> <text>`, or `to:<lang> <text>`.
/// Returns `(None, raw)` when there is no valid language prefix or when the remaining text is empty.
pub fn parse_inline_target(raw: &str) -> (Option<String>, String) {
    let trimmed = raw.trim_start();
    let after_prefix = if let Some(rest) = trimmed.strip_prefix("->") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix('>') {
        rest
    } else if trimmed
        .get(..3)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("to:"))
    {
        &trimmed[3..]
    } else {
        return (None, raw.to_string());
    };

    let Some(ws_idx) = after_prefix.find(char::is_whitespace) else {
        return (None, raw.to_string());
    };
    let lang_token = &after_prefix[..ws_idx];
    let body = after_prefix[ws_idx..].trim_start();
    if body.is_empty() {
        return (None, raw.to_string());
    }
    if let Some(canonical) = resolve_language_code(lang_token) {
        (Some(canonical.to_string()), body.to_string())
    } else {
        (None, raw.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Cjk,
    Kana,
    Hangul,
    Cyrillic,
    Greek,
    Latin,
}

pub fn script_for_language(family: &str) -> Option<Script> {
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

pub fn detect_script(text: &str) -> Option<Script> {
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

pub fn normalize_for_compare(text: &str) -> String {
    const PUNCTUATION: &str = ".,!?;:()\"'[]{}<>`~@#$%^&*+=|\\/，。！？；：（）【】《》、“”‘’";
    let stripped: String = text
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !PUNCTUATION.contains(*c))
        .collect();
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_likely_unchanged(input: &str, output: &str) -> bool {
    normalize_for_compare(input) == normalize_for_compare(output)
}

/// Dice coefficient over character bigrams. Works on chars so CJK text is never split mid-codepoint.
pub fn text_similarity(input: &str, output: &str) -> f64 {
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
