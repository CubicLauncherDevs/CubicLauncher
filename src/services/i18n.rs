use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};
use std::time::Duration;

use serde_json::Value;

use super::instances::cubic_home;

const API_BASE: &str = "https://i18n.cubiclauncher.org";
const ES_JSON: &str = include_str!("../../assets/i18n/es-ES.json");
const EN_JSON: &str = include_str!("../../assets/i18n/en-US.json");
pub const LANGUAGE_CODES: [&str; 7] = ["es", "en", "fr", "de", "uk", "ja", "ru"];

pub struct LanguageOption {
    pub code: String,
    pub label: String,
    pub percentage: Option<f32>,
    pub downloaded: bool,
}

static REMOTE_CODES: LazyLock<RwLock<Vec<String>>> = LazyLock::new(|| RwLock::new(Vec::new()));
static PERCENTAGES: LazyLock<RwLock<HashMap<String, f32>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

struct Catalog {
    es: HashMap<String, String>,
    en: HashMap<String, String>,
    reverse: HashMap<String, String>,
    templates: Vec<Template>,
    templates_by_char: HashMap<char, Vec<usize>>,
}

struct Template {
    key: String,
    placeholders: Vec<String>,
    parts: Vec<String>,
}

struct ActiveLocale {
    code: String,
    flat: HashMap<String, String>,
}

fn flatten_value(value: &Value, prefix: &str, out: &mut HashMap<String, String>) {
    if let Some(object) = value.as_object() {
        for (key, entry) in object {
            if prefix.is_empty() && matches!(key.as_str(), "id" | "version") {
                continue;
            }
            let full_key = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            flatten_value(entry, &full_key, out);
        }
    } else if let Some(text) = value.as_str() {
        out.insert(prefix.to_string(), text.to_string());
    }
}

fn flatten_json(text: &str) -> Option<HashMap<String, String>> {
    let value: Value = serde_json::from_str(text).ok()?;
    let mut out = HashMap::new();
    flatten_value(&value, "", &mut out);
    Some(out)
}

fn parse_template(key: &str, value: &str) -> Option<Template> {
    if !value.contains('{') {
        return None;
    }
    let mut parts = Vec::new();
    let mut placeholders = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find('{') {
        let end = rest[start + 1..].find('}')? + start + 1;
        parts.push(rest[..start].to_string());
        placeholders.push(rest[start + 1..end].to_string());
        rest = &rest[end + 1..];
    }
    parts.push(rest.to_string());
    if placeholders.is_empty() {
        return None;
    }
    if placeholders.len() > 1
        && parts
            .iter()
            .skip(1)
            .take(placeholders.len() - 1)
            .any(|part| part.is_empty())
    {
        return None;
    }
    Some(Template {
        key: key.to_string(),
        placeholders,
        parts,
    })
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let es = flatten_json(ES_JSON).unwrap_or_default();
    let en = flatten_json(EN_JSON).unwrap_or_default();
    let mut reverse = HashMap::new();
    let mut keys: Vec<&String> = es.keys().collect();
    keys.sort();
    for key in keys {
        if let Some(value) = es.get(key)
            && !value.is_empty()
        {
            reverse.entry(value.clone()).or_insert_with(|| key.clone());
        }
    }
    let mut templates = Vec::new();
    let mut templates_by_char: HashMap<char, Vec<usize>> = HashMap::new();
    for (key, value) in &es {
        if let Some(template) = parse_template(key, value) {
            let index = templates.len();
            let first = template
                .parts
                .first()
                .and_then(|part| part.chars().next())
                .unwrap_or('\0');
            templates_by_char.entry(first).or_default().push(index);
            templates.push(template);
        }
    }
    Catalog {
        es,
        en,
        reverse,
        templates,
        templates_by_char,
    }
});

static ACTIVE: LazyLock<RwLock<ActiveLocale>> = LazyLock::new(|| {
    let flat = flatten_json(ES_JSON).unwrap_or_default();
    RwLock::new(ActiveLocale {
        code: "es".to_string(),
        flat,
    })
});

fn normalize_code(code: &str) -> String {
    code.trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn cache_dir() -> std::path::PathBuf {
    cubic_home().join("cache").join("i18n")
}

fn read_cached_locale(code: &str) -> Option<HashMap<String, String>> {
    let dir = cache_dir();
    let entries = std::fs::read_dir(&dir).ok()?;
    let mut paths: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    paths.sort();
    for path in paths {
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let stem_code = normalize_code(stem);
        if stem_code != code && !stem.eq_ignore_ascii_case(code) {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&content) else {
            continue;
        };
        let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
        if normalize_code(id) != code {
            continue;
        }
        if let Some(flat) = flatten_json(&content) {
            return Some(flat);
        }
    }
    None
}

pub fn set_language(code: &str) -> bool {
    let code = normalize_code(code);
    let catalog = &*CATALOG;
    let (flat, loaded) = match code.as_str() {
        "es" => (catalog.es.clone(), true),
        "en" => (catalog.en.clone(), true),
        _ => match read_cached_locale(&code) {
            Some(flat) => (flat, true),
            None => (catalog.en.clone(), false),
        },
    };
    let mut active = ACTIVE.write().unwrap_or_else(|error| error.into_inner());
    active.code = code;
    active.flat = flat;
    loaded
}

pub fn current_language() -> String {
    ACTIVE
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .code
        .clone()
}

pub fn t(key: &str) -> String {
    let active = ACTIVE.read().unwrap_or_else(|error| error.into_inner());
    if let Some(value) = active.flat.get(key) {
        return value.clone();
    }
    if let Some(value) = CATALOG.en.get(key) {
        return value.clone();
    }
    key.to_string()
}

pub fn t_params(key: &str, params: &[(&str, &str)]) -> String {
    let mut text = t(key);
    for (name, value) in params {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

pub fn is_downloaded(code: &str) -> bool {
    let code = normalize_code(code);
    matches!(code.as_str(), "es" | "en") || read_cached_locale(&code).is_some()
}

pub fn format_percentage(percentage: f32) -> String {
    let mut text = format!("{percentage:.1}");
    if let Some(stripped) = text.strip_suffix(".0") {
        text = stripped.to_string();
    }
    if current_language() == "es" {
        text = text.replace('.', ",");
    }
    format!("{text} %")
}

pub fn language_options() -> Vec<LanguageOption> {
    let mut codes: Vec<String> = LANGUAGE_CODES.iter().map(|code| code.to_string()).collect();
    {
        let remote = REMOTE_CODES
            .read()
            .unwrap_or_else(|error| error.into_inner());
        for code in remote.iter() {
            if !codes.contains(code) {
                codes.push(code.clone());
            }
        }
    }
    let percentages = PERCENTAGES
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    codes
        .into_iter()
        .map(|code| {
            let key = format!("languages.{code}");
            let label = t(&key);
            let label = if label == key {
                match code.as_str() {
                    "es" => "Español".to_string(),
                    "en" => "English".to_string(),
                    "fr" => "Français".to_string(),
                    "de" => "Deutsch".to_string(),
                    "uk" => "Українська".to_string(),
                    "ja" => "日本語".to_string(),
                    "ru" => "Русский".to_string(),
                    "zh" => "中文".to_string(),
                    _ => code.clone(),
                }
            } else {
                label
            };
            LanguageOption {
                percentage: percentages.get(&code).copied(),
                downloaded: is_downloaded(&code),
                code,
                label,
            }
        })
        .collect()
}

fn http_client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("CubicLauncher/27.0.1")
        .timeout(Duration::from_secs(10))
        .build()
        .ok()
}

fn parse_locale_progress(text: &str) -> Vec<(String, f32)> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let code = normalize_code(item.get("code").and_then(Value::as_str)?);
            if code.is_empty() {
                return None;
            }
            let percentage = item.get("percentage").and_then(Value::as_f64)? as f32;
            Some((code, percentage))
        })
        .collect()
}

pub async fn fetch_locale_progress() -> bool {
    if !PERCENTAGES
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .is_empty()
    {
        return true;
    }
    let Some(client) = http_client() else {
        return false;
    };
    let Ok(response) = client.get(format!("{API_BASE}/locales")).send().await else {
        return false;
    };
    let Ok(response) = response.error_for_status() else {
        return false;
    };
    let Ok(text) = response.text().await else {
        return false;
    };
    let parsed = parse_locale_progress(&text);
    if parsed.is_empty() {
        return false;
    }
    let mut codes = REMOTE_CODES
        .write()
        .unwrap_or_else(|error| error.into_inner());
    *codes = parsed.iter().map(|(code, _)| code.clone()).collect();
    let mut percentages = PERCENTAGES
        .write()
        .unwrap_or_else(|error| error.into_inner());
    *percentages = parsed.into_iter().collect();
    true
}

pub async fn download_language(code: &str) -> bool {
    let code = normalize_code(code);
    if matches!(code.as_str(), "es" | "en") {
        return true;
    }
    let Some(client) = http_client() else {
        return false;
    };
    let Ok(response) = client.get(format!("{API_BASE}/{code}")).send().await else {
        return false;
    };
    let Ok(response) = response.error_for_status() else {
        return false;
    };
    let Ok(text) = response.text().await else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    if normalize_code(value.get("id").and_then(Value::as_str).unwrap_or_default()) != code {
        return false;
    }
    let Some(flat) = flatten_json(&text) else {
        return false;
    };
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or(&code)
        .to_string();
    let dir = cache_dir();
    if std::fs::create_dir_all(&dir).is_ok() {
        let path = dir.join(format!("{id}.json"));
        let temp = path.with_extension("json.tmp");
        if std::fs::write(&temp, &text).is_ok() {
            let _ = std::fs::rename(temp, path);
        }
    }
    let mut active = ACTIVE.write().unwrap_or_else(|error| error.into_inner());
    if active.code == code {
        active.flat = flat;
    }
    true
}

fn template_matches<'a>(template: &Template, input: &'a str) -> Option<Vec<&'a str>> {
    let mut rest = input;
    if !template.parts[0].is_empty() {
        rest = rest.strip_prefix(&template.parts[0])?;
    }
    let mut captures = Vec::with_capacity(template.placeholders.len());
    for index in 0..template.placeholders.len() {
        let literal = &template.parts[index + 1];
        if index + 1 == template.placeholders.len() {
            if literal.is_empty() {
                captures.push(rest);
                rest = "";
            } else {
                let captured = rest.strip_suffix(literal)?;
                captures.push(captured);
                rest = "";
            }
        } else {
            let position = rest.find(literal)?;
            captures.push(&rest[..position]);
            rest = &rest[position + literal.len()..];
        }
    }
    rest.is_empty().then_some(captures)
}

fn fill_template(template: &str, placeholders: &[String], captures: &[&str]) -> String {
    let mut out = template.to_string();
    for (name, value) in placeholders.iter().zip(captures) {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

pub fn translate_text(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    let active = ACTIVE.read().unwrap_or_else(|error| error.into_inner());
    if active.code == "es" {
        return None;
    }
    let catalog = &*CATALOG;
    if let Some(key) = catalog.reverse.get(text) {
        let translated = active.flat.get(key).or_else(|| catalog.en.get(key));
        if let Some(translated) = translated
            && translated != text
        {
            return Some(translated.clone());
        }
        return None;
    }
    let first = text.chars().next().unwrap_or('\0');
    let mut candidates: Vec<usize> = Vec::new();
    if let Some(list) = catalog.templates_by_char.get(&first) {
        candidates.extend(list.iter().copied());
    }
    if first != '\0'
        && let Some(list) = catalog.templates_by_char.get(&'\0')
    {
        candidates.extend(list.iter().copied());
    }
    for index in candidates {
        let template = &catalog.templates[index];
        let Some(captures) = template_matches(template, text) else {
            continue;
        };
        let Some(translated) = active
            .flat
            .get(&template.key)
            .or_else(|| catalog.en.get(&template.key))
        else {
            continue;
        };
        let source = catalog
            .es
            .get(&template.key)
            .map(String::as_str)
            .unwrap_or_default();
        if translated == source {
            continue;
        }
        return Some(fill_template(translated, &template.placeholders, &captures));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_locale_progress_and_skips_incomplete_items() {
        let text = r#"[
            {"code":"fr","id":"fr-FR","percentage":94.3},
            {"code":"zh","percentage":100},
            {"code":"de"},
            {"percentage":50}
        ]"#;
        assert_eq!(
            parse_locale_progress(text),
            vec![("fr".to_string(), 94.3), ("zh".to_string(), 100.0)]
        );
        assert!(parse_locale_progress("no json").is_empty());
    }

    #[test]
    fn formats_percentage_per_active_language() {
        set_language("es");
        assert_eq!(format_percentage(94.3), "94,3 %");
        assert_eq!(format_percentage(100.0), "100 %");
        set_language("en");
        assert_eq!(format_percentage(94.3), "94.3 %");
        assert_eq!(format_percentage(100.0), "100 %");
        set_language("es");
    }

    #[test]
    fn bundled_languages_count_as_downloaded() {
        assert!(is_downloaded("es"));
        assert!(is_downloaded("en"));
        assert!(!is_downloaded("xx"));
    }
}
