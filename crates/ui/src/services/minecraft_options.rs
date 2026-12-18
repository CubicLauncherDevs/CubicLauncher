use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionCategory {
    Graphics,
    Sound,
    Interface,
    Gameplay,
}

impl OptionCategory {
    pub const ALL: [OptionCategory; 4] = [
        OptionCategory::Graphics,
        OptionCategory::Sound,
        OptionCategory::Interface,
        OptionCategory::Gameplay,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Graphics => "graphics",
            Self::Sound => "sound",
            Self::Interface => "interface",
            Self::Gameplay => "gameplay",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Graphics => "Gráficos",
            Self::Sound => "Sonido",
            Self::Interface => "Interfaz",
            Self::Gameplay => "Juego y controles",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeTransform {
    Plain,
    Percent,
    Fov,
}

#[derive(Debug, Clone, Copy)]
pub enum OptionKind {
    Toggle,
    Range {
        transform: RangeTransform,
        min: f32,
        max: f32,
        step: f32,
        unit: &'static str,
    },
    Select {
        choices: &'static [&'static str],
    },
}

pub struct OptionDef {
    pub key: &'static str,
    pub category: OptionCategory,
    pub default_raw: &'static str,
    pub kind: OptionKind,
}

const fn toggle(
    key: &'static str,
    category: OptionCategory,
    default_raw: &'static str,
) -> OptionDef {
    OptionDef {
        key,
        category,
        default_raw,
        kind: OptionKind::Toggle,
    }
}

const fn range(
    key: &'static str,
    category: OptionCategory,
    default_raw: &'static str,
    transform: RangeTransform,
    min: f32,
    max: f32,
    step: f32,
    unit: &'static str,
) -> OptionDef {
    OptionDef {
        key,
        category,
        default_raw,
        kind: OptionKind::Range {
            transform,
            min,
            max,
            step,
            unit,
        },
    }
}

const fn select(
    key: &'static str,
    category: OptionCategory,
    default_raw: &'static str,
    choices: &'static [&'static str],
) -> OptionDef {
    OptionDef {
        key,
        category,
        default_raw,
        kind: OptionKind::Select { choices },
    }
}

pub static OPTIONS: &[OptionDef] = &[
    select(
        "graphicsMode",
        OptionCategory::Graphics,
        "1",
        &["0", "1", "2"],
    ),
    range(
        "renderDistance",
        OptionCategory::Graphics,
        "12",
        RangeTransform::Plain,
        2.0,
        32.0,
        1.0,
        "",
    ),
    range(
        "simulationDistance",
        OptionCategory::Graphics,
        "12",
        RangeTransform::Plain,
        5.0,
        32.0,
        1.0,
        "",
    ),
    select(
        "maxFps",
        OptionCategory::Graphics,
        "120",
        &["30", "60", "90", "120", "144", "240", "260"],
    ),
    range(
        "fov",
        OptionCategory::Graphics,
        "0.0",
        RangeTransform::Fov,
        30.0,
        110.0,
        1.0,
        "°",
    ),
    range(
        "gamma",
        OptionCategory::Graphics,
        "0.5",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    select(
        "guiScale",
        OptionCategory::Graphics,
        "0",
        &["0", "1", "2", "3", "4"],
    ),
    select("particles", OptionCategory::Graphics, "0", &["0", "1", "2"]),
    select(
        "renderClouds",
        OptionCategory::Graphics,
        "\"true\"",
        &["\"true\"", "\"fast\"", "\"false\""],
    ),
    toggle("ao", OptionCategory::Graphics, "true"),
    toggle("entityShadows", OptionCategory::Graphics, "true"),
    toggle("enableVsync", OptionCategory::Graphics, "true"),
    range(
        "biomeBlendRadius",
        OptionCategory::Graphics,
        "2",
        RangeTransform::Plain,
        0.0,
        7.0,
        1.0,
        "",
    ),
    select(
        "mipmapLevels",
        OptionCategory::Graphics,
        "4",
        &["0", "1", "2", "3", "4"],
    ),
    range(
        "soundCategory_master",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "soundCategory_music",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "soundCategory_record",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "soundCategory_weather",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "soundCategory_block",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "soundCategory_hostile",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "soundCategory_neutral",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "soundCategory_player",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "soundCategory_ambient",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "soundCategory_voice",
        OptionCategory::Sound,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    select(
        "narrator",
        OptionCategory::Sound,
        "0",
        &["0", "1", "2", "3"],
    ),
    select(
        "lang",
        OptionCategory::Interface,
        "es_es",
        &[
            "es_es", "es_mx", "en_us", "pt_br", "fr_fr", "de_de", "it_it", "ru_ru", "pl_pl",
            "tr_tr", "zh_cn", "ja_jp", "ko_kr",
        ],
    ),
    range(
        "chatOpacity",
        OptionCategory::Interface,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "chatScale",
        OptionCategory::Interface,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "chatWidth",
        OptionCategory::Interface,
        "1.0",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "textBackgroundOpacity",
        OptionCategory::Interface,
        "0.5",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    toggle("chatColors", OptionCategory::Interface, "true"),
    toggle("chatLinks", OptionCategory::Interface, "true"),
    toggle("backgroundForChatOnly", OptionCategory::Interface, "true"),
    toggle("reducedDebugInfo", OptionCategory::Interface, "false"),
    toggle("advancedItemTooltips", OptionCategory::Interface, "false"),
    toggle("heldItemTooltips", OptionCategory::Interface, "true"),
    toggle("autoJump", OptionCategory::Gameplay, "false"),
    toggle("toggleSprint", OptionCategory::Gameplay, "false"),
    toggle("toggleCrouch", OptionCategory::Gameplay, "false"),
    toggle("invertYMouse", OptionCategory::Gameplay, "false"),
    range(
        "mouseSensitivity",
        OptionCategory::Gameplay,
        "0.5",
        RangeTransform::Percent,
        0.0,
        100.0,
        1.0,
        "%",
    ),
    range(
        "mouseWheelSensitivity",
        OptionCategory::Gameplay,
        "1.0",
        RangeTransform::Plain,
        0.1,
        2.0,
        0.1,
        "",
    ),
    select(
        "mainHand",
        OptionCategory::Gameplay,
        "\"right\"",
        &["\"right\"", "\"left\""],
    ),
    select(
        "attackIndicator",
        OptionCategory::Gameplay,
        "1",
        &["0", "1", "2"],
    ),
    toggle("pauseOnLostFocus", OptionCategory::Gameplay, "true"),
    toggle("forceUnicodeFont", OptionCategory::Gameplay, "false"),
    toggle("skipMultiplayerWarning", OptionCategory::Gameplay, "false"),
];

pub fn option_by_key(key: &str) -> Option<&'static OptionDef> {
    OPTIONS.iter().find(|option| option.key == key)
}

pub fn parse_options(text: &str) -> HashMap<String, String> {
    let mut values = HashMap::new();
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        let Some(index) = line.find(':') else {
            continue;
        };
        if index == 0 {
            continue;
        }
        let key = &line[..index];
        if !values.contains_key(key) {
            values.insert(key.to_string(), line[index + 1..].to_string());
        }
    }
    values
}

pub fn count_advanced_options(text: &str) -> usize {
    parse_options(text)
        .keys()
        .filter(|key| option_by_key(key).is_none())
        .count()
}

pub fn set_option(text: &str, key: &str, value: &str) -> String {
    if text.is_empty() {
        return format!("{key}:{value}");
    }
    let separator = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let prefix = format!("{key}:");
    let mut lines: Vec<String> = text.split(separator).map(str::to_string).collect();
    for line in &mut lines {
        if line.starts_with(&prefix) {
            *line = format!("{prefix}{value}");
            return lines.join(separator);
        }
    }
    let last = lines.len().saturating_sub(1);
    if !lines.is_empty() && lines[last].is_empty() {
        lines.insert(last, format!("{prefix}{value}"));
    } else {
        lines.push(format!("{prefix}{value}"));
    }
    lines.join(separator)
}

pub fn remove_option(text: &str, key: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let separator = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let prefix = format!("{key}:");
    let lines: Vec<&str> = text.split(separator).collect();
    if !lines.iter().any(|line| line.starts_with(&prefix)) {
        return text.to_string();
    }
    lines
        .into_iter()
        .filter(|line| !line.starts_with(&prefix))
        .collect::<Vec<_>>()
        .join(separator)
}

fn trim_number(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let mut text = format!("{value:.2}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text.is_empty() || text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

pub fn range_display_value(option: &OptionDef, raw: Option<&str>) -> f32 {
    let OptionKind::Range { transform, .. } = option.kind else {
        return 0.0;
    };
    let default = option.default_raw.parse::<f32>().unwrap_or(0.0);
    let parsed = raw
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(default);
    match transform {
        RangeTransform::Percent => (parsed * 100.0).round(),
        RangeTransform::Fov => (70.0 + parsed * 40.0).round(),
        RangeTransform::Plain => parsed,
    }
}

pub fn range_raw_value(option: &OptionDef, display: f32) -> String {
    let OptionKind::Range { transform, .. } = option.kind else {
        return String::new();
    };
    match transform {
        RangeTransform::Percent => trim_number(display / 100.0),
        RangeTransform::Fov => trim_number((display - 70.0) / 40.0),
        RangeTransform::Plain => trim_number(display),
    }
}

pub fn format_range_value(option: &OptionDef, display: f32) -> String {
    let OptionKind::Range { unit, .. } = option.kind else {
        return String::new();
    };
    let value = if (display - display.round()).abs() < f32::EPSILON {
        format!("{}", display.round() as i64)
    } else {
        trim_number(display)
    };
    format!("{value}{unit}")
}

pub fn field_label(key: &str) -> &'static str {
    match key {
        "graphicsMode" => "Gráficos",
        "renderDistance" => "Distancia de render",
        "simulationDistance" => "Distancia de simulación",
        "maxFps" => "FPS máximo",
        "fov" => "Campo de visión",
        "gamma" => "Brillo",
        "guiScale" => "Escala de interfaz",
        "particles" => "Partículas",
        "renderClouds" => "Nubes",
        "ao" => "Iluminación suave",
        "entityShadows" => "Sombras de entidades",
        "enableVsync" => "V-Sync",
        "biomeBlendRadius" => "Mezcla de biomas",
        "mipmapLevels" => "Mipmaps",
        "soundCategory_master" => "Volumen general",
        "soundCategory_music" => "Música",
        "soundCategory_record" => "Bloques musicales",
        "soundCategory_weather" => "Clima",
        "soundCategory_block" => "Bloques",
        "soundCategory_hostile" => "Criaturas hostiles",
        "soundCategory_neutral" => "Criaturas neutrales",
        "soundCategory_player" => "Jugadores",
        "soundCategory_ambient" => "Ambiente",
        "soundCategory_voice" => "Voz",
        "narrator" => "Narrador",
        "lang" => "Idioma del juego",
        "chatOpacity" => "Opacidad del chat",
        "chatScale" => "Escala del chat",
        "chatWidth" => "Ancho del chat",
        "textBackgroundOpacity" => "Fondo del texto del chat",
        "chatColors" => "Colores del chat",
        "chatLinks" => "Enlaces del chat",
        "backgroundForChatOnly" => "Fondo solo con el chat abierto",
        "reducedDebugInfo" => "Depuración reducida (F3)",
        "advancedItemTooltips" => "Tooltips avanzados de objetos",
        "heldItemTooltips" => "Tooltip del objeto en mano",
        "autoJump" => "Salto automático",
        "toggleSprint" => "Sprint en toggle",
        "toggleCrouch" => "Agacharse en toggle",
        "invertYMouse" => "Invertir eje Y del ratón",
        "mouseSensitivity" => "Sensibilidad del ratón",
        "mouseWheelSensitivity" => "Sensibilidad de la rueda",
        "mainHand" => "Mano principal",
        "attackIndicator" => "Indicador de ataque",
        "pauseOnLostFocus" => "Pausar al perder el foco",
        "forceUnicodeFont" => "Fuente Unicode forzada",
        "skipMultiplayerWarning" => "Omitir aviso multijugador",
        _ => "Opción",
    }
}

pub fn choice_label(key: &str, value: &str) -> String {
    let trimmed = value.trim_matches('"');
    let suffix: String = trimmed
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    let lookup = format!("{key}_{suffix}");
    let label = match lookup.as_str() {
        "graphicsMode_0" => "Rápidos",
        "graphicsMode_1" => "Detallados",
        "graphicsMode_2" => "Fabulosos",
        "maxFps_30" => "30 FPS",
        "maxFps_60" => "60 FPS",
        "maxFps_90" => "90 FPS",
        "maxFps_120" => "120 FPS",
        "maxFps_144" => "144 FPS",
        "maxFps_240" => "240 FPS",
        "maxFps_260" => "260 FPS",
        "guiScale_0" => "Automática",
        "guiScale_1" => "Pequeña",
        "guiScale_2" => "Normal",
        "guiScale_3" => "Grande",
        "guiScale_4" => "Muy grande",
        "particles_0" => "Todas",
        "particles_1" => "Reducidas",
        "particles_2" => "Mínimas",
        "renderClouds_true" => "Detalladas",
        "renderClouds_fast" => "Rápidas",
        "renderClouds_false" => "Desactivadas",
        "mipmapLevels_0" => "Desactivados",
        "mipmapLevels_1" => "1 nivel",
        "mipmapLevels_2" => "2 niveles",
        "mipmapLevels_3" => "3 niveles",
        "mipmapLevels_4" => "4 niveles",
        "narrator_0" => "Desactivado",
        "narrator_1" => "Todo",
        "narrator_2" => "Chat",
        "narrator_3" => "Sistema",
        "lang_eses" => "Español (España)",
        "lang_esmx" => "Español (México)",
        "lang_enus" => "Inglés (EE. UU.)",
        "lang_ptbr" => "Portugués (Brasil)",
        "lang_frfr" => "Francés",
        "lang_dede" => "Alemán",
        "lang_itit" => "Italiano",
        "lang_ruru" => "Ruso",
        "lang_plpl" => "Polaco",
        "lang_trtr" => "Turco",
        "lang_zhcn" => "Chino simplificado",
        "lang_jajp" => "Japonés",
        "lang_kokr" => "Coreano",
        "mainHand_right" => "Derecha",
        "mainHand_left" => "Izquierda",
        "attackIndicator_0" => "Desactivado",
        "attackIndicator_1" => "Mira",
        "attackIndicator_2" => "Barra rápida",
        _ => trimmed,
    };
    label.to_string()
}

pub const CREATE_PRESETS: [&str; 3] = ["performance", "pvp", "quality"];

pub fn preset_name(id: &str) -> &'static str {
    match id {
        "performance" => "Rendimiento",
        "pvp" => "PvP",
        "quality" => "Calidad alta",
        _ => "Vanilla",
    }
}

pub fn preset_description(id: &str) -> &'static str {
    match id {
        "performance" => "Prioriza los FPS y reduce los efectos visuales.",
        "pvp" => "Visión amplia, más FPS y sprint en toggle.",
        "quality" => "Más distancia de render y mejores efectos visuales.",
        _ => "Opciones predeterminadas de Minecraft.",
    }
}

fn preset_value(preset: &str, key: &str) -> Option<&'static str> {
    match preset {
        "vanilla" => option_by_key(key).map(|option| option.default_raw),
        "performance" => match key {
            "graphicsMode" => Some("0"),
            "renderDistance" => Some("6"),
            "simulationDistance" => Some("5"),
            "maxFps" => Some("120"),
            "fov" => Some("0.0"),
            "guiScale" => Some("2"),
            "particles" => Some("2"),
            "renderClouds" => Some("\"false\""),
            "ao" => Some("false"),
            "entityShadows" => Some("false"),
            "enableVsync" => Some("false"),
            "biomeBlendRadius" => Some("0"),
            "mipmapLevels" => Some("0"),
            "soundCategory_master" => Some("1.0"),
            "soundCategory_music" => Some("0.0"),
            "mouseSensitivity" => Some("0.5"),
            _ => None,
        },
        "pvp" => match key {
            "graphicsMode" => Some("0"),
            "renderDistance" => Some("8"),
            "simulationDistance" => Some("8"),
            "maxFps" => Some("240"),
            "fov" => Some("0.5"),
            "guiScale" => Some("2"),
            "particles" => Some("2"),
            "renderClouds" => Some("\"false\""),
            "ao" => Some("false"),
            "entityShadows" => Some("false"),
            "enableVsync" => Some("false"),
            "biomeBlendRadius" => Some("2"),
            "mipmapLevels" => Some("0"),
            "soundCategory_master" => Some("1.0"),
            "soundCategory_music" => Some("0.0"),
            "mouseSensitivity" => Some("0.5"),
            "toggleSprint" => Some("true"),
            "mainHand" => Some("\"right\""),
            _ => None,
        },
        "quality" => match key {
            "graphicsMode" => Some("2"),
            "renderDistance" => Some("16"),
            "simulationDistance" => Some("12"),
            "maxFps" => Some("144"),
            "fov" => Some("0.0"),
            "guiScale" => Some("2"),
            "particles" => Some("0"),
            "renderClouds" => Some("\"true\""),
            "ao" => Some("true"),
            "entityShadows" => Some("true"),
            "enableVsync" => Some("true"),
            "biomeBlendRadius" => Some("5"),
            "mipmapLevels" => Some("4"),
            "soundCategory_master" => Some("1.0"),
            "soundCategory_music" => Some("1.0"),
            "mouseSensitivity" => Some("0.5"),
            _ => None,
        },
        _ => None,
    }
}

pub fn preset_content(preset: &str) -> String {
    OPTIONS
        .iter()
        .filter_map(|option| {
            preset_value(preset, option.key).map(|value| format!("{}:{value}", option.key))
        })
        .collect::<Vec<_>>()
        .join("\n")
}
