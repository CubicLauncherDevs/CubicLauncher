use std::collections::HashMap;
use std::path::Path;

use serde_json::{Map, Value, json};
use toml::Value as TomlValue;
use toml::value::Table;

const MAX_EXTENDS_DEPTH: usize = 8;

fn text_of(value: &TomlValue) -> Option<String> {
    match value {
        TomlValue::String(text) => Some(text.clone()),
        TomlValue::Integer(number) => Some(number.to_string()),
        TomlValue::Float(number) => Some(number.to_string()),
        TomlValue::Boolean(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn number_of(value: &TomlValue) -> Option<f64> {
    match value {
        TomlValue::Float(number) => Some(*number),
        TomlValue::Integer(number) => Some(*number as f64),
        TomlValue::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn deep_merge(base: &mut Table, child: &Table) {
    for (key, value) in child {
        match (base.get_mut(key), value) {
            (Some(TomlValue::Table(base_table)), TomlValue::Table(child_table)) => {
                deep_merge(base_table, child_table);
            }
            _ => {
                base.insert(key.clone(), value.clone());
            }
        }
    }
}

fn merge_definitions(base: &mut Table, child: &Table) {
    // Assets, fonts, icons and CSS hooks belong to the theme that declares them.
    for key in ["fonts", "icons", "inject", "layout_pack"] {
        base.remove(key);
    }
    for (key, value) in child {
        match key.as_str() {
            "fonts" | "icons" | "inject" | "layout_pack" => {
                base.insert(key.clone(), value.clone());
            }
            "background" => {
                let mut merged = base
                    .get("background")
                    .and_then(TomlValue::as_table)
                    .cloned()
                    .unwrap_or_default();
                merged.remove("reference_path");
                if let Some(child_background) = value.as_table() {
                    for (entry, entry_value) in child_background {
                        merged.insert(entry.clone(), entry_value.clone());
                    }
                }
                base.insert(key.clone(), TomlValue::Table(merged));
            }
            _ => match (base.get_mut(key), value) {
                (Some(TomlValue::Table(base_table)), TomlValue::Table(child_table)) => {
                    deep_merge(base_table, child_table);
                }
                _ => {
                    base.insert(key.clone(), value.clone());
                }
            },
        }
    }
}

fn load_definition(
    theme_dir: &Path,
    id: &str,
    meta: &Table,
    themes_root: &Path,
    chain: &mut Vec<String>,
    depth: usize,
) -> Option<Table> {
    if depth > MAX_EXTENDS_DEPTH || chain.iter().any(|seen| seen == id) {
        return None;
    }
    chain.push(id.to_string());
    let content = std::fs::read_to_string(theme_dir.join("Definition.toml")).ok()?;
    let value: TomlValue = toml::from_str(&content).ok()?;
    let mut definition = value.as_table()?.clone();

    if let Some(base_id) = meta
        .get("extends")
        .and_then(TomlValue::as_str)
        .map(str::trim)
        .filter(|base| !base.is_empty())
    {
        let base_id = base_id.strip_prefix("user:").unwrap_or(base_id);
        if !base_id.is_empty()
            && !base_id.contains('/')
            && !base_id.contains('\\')
            && base_id != ".."
        {
            let base_dir = themes_root.join(base_id);
            if let Ok(base_meta_text) = std::fs::read_to_string(base_dir.join("Meta.toml"))
                && let Ok(base_meta) = toml::from_str::<TomlValue>(&base_meta_text)
                && let Some(base_meta_table) = base_meta.as_table()
                && let Some(mut base_definition) = load_definition(
                    &base_dir,
                    base_id,
                    base_meta_table,
                    themes_root,
                    chain,
                    depth + 1,
                )
            {
                merge_definitions(&mut base_definition, &definition);
                definition = base_definition;
            }
        }
    }

    chain.pop();
    Some(definition)
}

fn insert_section(
    definition: &Table,
    section: &str,
    prefix: &str,
    variables: &mut HashMap<String, String>,
) {
    let Some(entries) = definition.get(section).and_then(TomlValue::as_table) else {
        return;
    };
    for (key, value) in entries {
        if let Some(text) = text_of(value) {
            variables.insert(format!("{prefix}{key}"), text);
        }
    }
}

fn flatten(definition: &Table) -> HashMap<String, String> {
    let mut variables = HashMap::new();
    insert_section(definition, "colors", "--", &mut variables);
    insert_section(definition, "text", "--text-", &mut variables);
    insert_section(definition, "borders", "--border-", &mut variables);
    insert_section(definition, "layout", "--", &mut variables);
    insert_section(definition, "shadows", "--", &mut variables);
    insert_section(definition, "backgrounds", "--bg-", &mut variables);
    if let Some(entries) = definition.get("backdrop").and_then(TomlValue::as_table) {
        for (key, value) in entries {
            if let Some(number) = number_of(value) {
                variables.insert(format!("--backdrop-blur-{key}"), format!("{number}px"));
            }
        }
    }
    insert_section(definition, "others", "--", &mut variables);
    if let Some(typography) = definition.get("typography").and_then(TomlValue::as_table) {
        for (source, target) in [
            ("family", "--font-family"),
            ("size_base", "--font-size-base"),
            ("size_sm", "--font-size-sm"),
            ("size_lg", "--font-size-lg"),
            ("size_control", "--font-size-control"),
            ("size_label", "--font-size-label"),
            ("weight_normal", "--font-weight-normal"),
            ("weight_medium", "--font-weight-medium"),
            ("weight_bold", "--font-weight-bold"),
            ("line_height", "--line-height"),
        ] {
            if let Some(text) = typography.get(source).and_then(text_of) {
                variables.insert(target.to_string(), text);
            }
        }
    }
    insert_section(definition, "spacing", "--space-", &mut variables);
    insert_section(definition, "motion", "--transition-", &mut variables);
    if let Some(components) = definition.get("components").and_then(TomlValue::as_table) {
        for (component, entries) in components {
            let Some(entries) = entries.as_table() else {
                continue;
            };
            for (key, value) in entries {
                if let Some(text) = text_of(value) {
                    variables.insert(format!("--component-{component}-{key}"), text);
                }
            }
        }
    }
    if let Some(tokens) = definition.get("tokens").and_then(TomlValue::as_table) {
        for (key, value) in tokens {
            if !key.starts_with("--") {
                continue;
            }
            if let Some(text) = text_of(value) {
                variables.insert(key.clone(), text);
            }
        }
    }
    variables
}

fn resolve_icon(theme_dir: &Path, reference: &str) -> Option<String> {
    let reference = reference.trim();
    if reference.is_empty() {
        return None;
    }
    let path = if let Some(path) = reference.strip_prefix("file:") {
        std::path::PathBuf::from(path)
    } else if reference.starts_with('/') {
        std::path::PathBuf::from(reference)
    } else {
        theme_dir.join(reference)
    };
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

fn collect_fonts(definition: &Table, theme_dir: &Path) -> Vec<Value> {
    let mut fonts = Vec::new();
    let Some(entries) = definition.get("fonts").and_then(TomlValue::as_array) else {
        return fonts;
    };
    for entry in entries {
        let Some(entry) = entry.as_table() else {
            continue;
        };
        let Some(family) = entry.get("family").and_then(text_of) else {
            continue;
        };
        let Some(src) = entry
            .get("src")
            .and_then(text_of)
            .and_then(|src| resolve_icon(theme_dir, &src))
        else {
            continue;
        };
        let mut font = Map::new();
        font.insert("family".into(), json!(family));
        font.insert("src".into(), json!(src));
        if let Some(format) = entry.get("format").and_then(text_of) {
            font.insert("format".into(), json!(format));
        }
        if let Some(weight) = entry.get("weight").and_then(text_of) {
            font.insert("weight".into(), json!(weight));
        }
        if let Some(style) = entry.get("style").and_then(text_of) {
            font.insert("style".into(), json!(style));
        }
        fonts.push(Value::Object(font));
    }
    fonts
}

fn resolve_css_url(value: &str, theme_dir: &Path) -> Option<String> {
    let value = value.trim();
    let inner = if let Some(rest) = value.strip_prefix("url(") {
        rest.strip_suffix(')')?.trim().trim_matches(['"', '\''])
    } else {
        value
    };
    if inner.is_empty() || inner.starts_with("data:") {
        return None;
    }
    if let Some(path) = inner.strip_prefix("file:") {
        return Some(path.to_string());
    }
    let path = Path::new(inner);
    if path.is_absolute() {
        return path.is_file().then(|| inner.to_string());
    }
    resolve_icon(theme_dir, inner)
}

fn collect_icons(definition: &Table, theme_dir: &Path) -> Map<String, Value> {
    let mut icons = Map::new();
    let Some(entries) = definition.get("icons").and_then(TomlValue::as_table) else {
        return icons;
    };
    if let Some(path) = entries
        .get("preview")
        .and_then(text_of)
        .and_then(|path| resolve_icon(theme_dir, &path))
    {
        icons.insert("preview".to_string(), json!(path));
    }
    for (group, value) in entries {
        if group == "preview" {
            continue;
        }
        let Some(group_entries) = value.as_table() else {
            continue;
        };
        for (name, value) in group_entries {
            if let Some(path) = text_of(value).and_then(|path| resolve_icon(theme_dir, &path)) {
                icons.insert(format!("{group}:{name}"), json!(path));
            }
        }
    }
    icons
}

/// Converts a V2 theme (`Meta.toml` + `Definition.toml`) to the normalized
/// JSON shape used by the theme loader. CSS injection and layout packs are ignored.
pub(super) fn load_json(theme_dir: &Path, id: &str, themes_root: &Path) -> Option<String> {
    let meta_content = std::fs::read_to_string(theme_dir.join("Meta.toml")).ok()?;
    let meta_value: TomlValue = toml::from_str(&meta_content).ok()?;
    let meta = meta_value.as_table()?;
    let mut chain = Vec::new();
    let definition = load_definition(theme_dir, id, meta, themes_root, &mut chain, 0)?;
    let mut variables = flatten(&definition);
    let background = definition.get("background").and_then(TomlValue::as_table);

    let background_text = |key: &str| -> Option<String> {
        background
            .and_then(|entries| entries.get(key))
            .and_then(text_of)
            .filter(|text| !text.trim().is_empty())
    };
    let background_number = |key: &str| -> Option<f64> {
        background
            .and_then(|entries| entries.get(key))
            .and_then(number_of)
    };

    let bg_image = background_text("reference_path");
    let bg_blur = background_number("image_blur");
    let bg_opacity = background_number("image_opacity");
    let bg_size = background_text("mode");
    let bg_position = background_text("position");
    let bg_brightness = background_number("brightness");

    if let Some(blur) = bg_blur {
        variables
            .entry("--bg-image-blur".to_string())
            .or_insert_with(|| format!("{blur}px"));
    }
    if let Some(opacity) = bg_opacity {
        variables
            .entry("--bg-image-opacity".to_string())
            .or_insert_with(|| opacity.to_string());
    }
    if let Some(size) = bg_size.as_ref() {
        variables
            .entry("--bg-image-size".to_string())
            .or_insert_with(|| size.clone());
    }
    if let Some(position) = bg_position.as_ref() {
        variables
            .entry("--bg-image-position".to_string())
            .or_insert_with(|| position.clone());
    }
    if let Some(brightness) = bg_brightness {
        variables
            .entry("--bg-image-brightness".to_string())
            .or_insert_with(|| brightness.to_string());
    }
    for key in ["--cubic-logo", "--cubic-logo-fallback"] {
        if let Some(value) = variables.get(key).cloned()
            && let Some(resolved) = resolve_css_url(&value, theme_dir)
        {
            variables.insert(key.to_string(), format!("url(\"{resolved}\")"));
        }
    }

    let mut object = Map::new();
    let name = meta.get("name").and_then(TomlValue::as_str).unwrap_or("");
    let author = meta.get("author").and_then(TomlValue::as_str).unwrap_or("");
    let version = meta
        .get("version")
        .and_then(TomlValue::as_str)
        .unwrap_or("");
    object.insert("name".into(), json!(name));
    object.insert("author".into(), json!(author));
    object.insert("version".into(), json!(version));
    object.insert("type".into(), json!("user"));
    object.insert("variables".into(), json!(variables));
    if let Some(image) = bg_image {
        object.insert("bg_image".into(), json!(image));
    }
    if let Some(blur) = bg_blur {
        object.insert("bg_image_blur".into(), json!(blur));
    }
    if let Some(opacity) = bg_opacity {
        object.insert("bg_image_opacity".into(), json!(opacity));
    }
    if let Some(size) = bg_size {
        object.insert("bg_image_size".into(), json!(size));
    }
    if let Some(position) = bg_position {
        object.insert("bg_image_position".into(), json!(position));
    }
    if let Some(brightness) = bg_brightness {
        object.insert("bg_image_brightness".into(), json!(brightness));
    }
    let icons = collect_icons(&definition, theme_dir);
    if !icons.is_empty() {
        object.insert("icons".into(), Value::Object(icons));
    }
    let fonts = collect_fonts(&definition, theme_dir);
    if !fonts.is_empty() {
        object.insert("fonts".into(), Value::Array(fonts));
    }
    Some(Value::Object(object).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flattens_sections_and_tokens() {
        let value: TomlValue = toml::from_str(
            "[colors]\naccent = '#ff0000'\n[text]\nprimary = '#ffffff'\n[typography]\nfamily = 'Inter'\n[backgrounds]\nmain = '#101010'\n[backdrop]\nmodal = 6.0\n[spacing]\nsm = '8px'\n[tokens]\n'--sidebar-width' = '300px'\n",
        )
        .unwrap();
        let vars = flatten(value.as_table().unwrap());
        assert_eq!(vars.get("--accent").unwrap(), "#ff0000");
        assert_eq!(vars.get("--text-primary").unwrap(), "#ffffff");
        assert_eq!(vars.get("--font-family").unwrap(), "Inter");
        assert_eq!(vars.get("--bg-main").unwrap(), "#101010");
        assert_eq!(vars.get("--backdrop-blur-modal").unwrap(), "6px");
        assert_eq!(vars.get("--space-sm").unwrap(), "8px");
        assert_eq!(vars.get("--sidebar-width").unwrap(), "300px");
    }

    #[test]
    fn merges_child_over_base_without_assets() {
        let mut base: Table = toml::from_str(
            "[colors]\naccent = '#111111'\nbg = '#222222'\n[background]\nreference_path = 'base.webp'\nimage_blur = 4.0\n",
        )
        .unwrap();
        let child: Table =
            toml::from_str("[colors]\naccent = '#333333'\n[background]\nimage_blur = 9.0\n")
                .unwrap();
        merge_definitions(&mut base, &child);
        assert_eq!(
            base.get("colors")
                .and_then(TomlValue::as_table)
                .and_then(|colors| colors.get("accent"))
                .and_then(TomlValue::as_str),
            Some("#333333")
        );
        assert_eq!(
            base.get("colors")
                .and_then(TomlValue::as_table)
                .and_then(|colors| colors.get("bg"))
                .and_then(TomlValue::as_str),
            Some("#222222")
        );
        let background = base
            .get("background")
            .and_then(TomlValue::as_table)
            .unwrap();
        assert!(background.get("reference_path").is_none());
        assert_eq!(background.get("image_blur").and_then(number_of), Some(9.0));
    }
}
