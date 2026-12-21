use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use regex::Regex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Unknown,
    Stderr,
    Launcher,
    Trace,
    Debug,
    Info,
    Message,
    Warn,
    Error,
    Fatal,
}

impl LogLevel {
    /// Detecta el nivel de una línea siguiendo formatos de Minecraft/log4j/Java.
    pub fn from_line(line: &str, stderr: bool) -> Self {
        let stripped = strip_ansi(line);
        if stripped.trim_start().starts_with("[CubicLauncher]")
            || stripped.trim_start().starts_with("[Cubite]")
        {
            return Self::Launcher;
        }
        if let Some(cap) = minecraft_level_regex().captures(&stripped)
            && let Some(level) = cap.get(1)
        {
            return Self::from_keyword(level.as_str());
        }
        if let Some(cap) = leading_level_regex().captures(&stripped)
            && let Some(level) = cap.get(1)
        {
            return Self::from_keyword(level.as_str());
        }
        if stderr { Self::Stderr } else { Self::Message }
    }

    fn from_keyword(word: &str) -> Self {
        match word.to_uppercase().as_str() {
            "TRACE" => Self::Trace,
            "DEBUG" => Self::Debug,
            "INFO" | "CONFIG" | "FINE" | "FINER" | "FINEST" => Self::Info,
            "WARN" | "WARNING" => Self::Warn,
            "ERROR" => Self::Error,
            "FATAL" | "SEVERE" => Self::Fatal,
            _ => Self::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "???",
            Self::Stderr => "STDERR",
            Self::Launcher => "APP",
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Message => "MSG",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Fatal => "FATAL",
        }
    }

    pub fn is_warning_or_error(self) -> bool {
        matches!(self, Self::Warn | Self::Error | Self::Fatal)
    }

    pub fn is_error(self) -> bool {
        matches!(self, Self::Error | Self::Fatal)
    }
}

fn minecraft_level_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\[[^\]/]{1,60}/\s*(TRACE|DEBUG|INFO|WARN|WARNING|ERROR|FATAL|SEVERE|CONFIG|FINE|FINER|FINEST)\s*\]").unwrap()
    })
}

fn leading_level_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:\d{4}[-/]\d{2}[-/]\d{2}[\sT])?(?:\d{1,2}:\d{2}:\d{2}(?:\.\d+)?(?:\s*[AP]M)?\s+)?(TRACE|DEBUG|INFO|WARN|WARNING|ERROR|FATAL|SEVERE)\b").unwrap()
    })
}

fn ansi_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[\x1b\x9b]\[[0-?]*[ -/]*[@-~]").unwrap())
}

pub fn strip_ansi(line: &str) -> String {
    ansi_regex().replace_all(line, "").into_owned()
}

/// Texto que sustituye a cualquier valor sensible.
const MASK: &str = "***";

struct Rule {
    re: Regex,
    replacement: &'static str,
}

/// Credenciales y material de sesión. El orden importa: las reglas más
/// específicas (cabecera Authorization completa) van antes que las genéricas.
static SECRET_RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    [
        (
            r#"(?i)(\bauthorization["']?\s*[:=]\s*["']?)[^\r\n"']+"#,
            "${1}***",
        ),
        (r#"(?i)(\bbearer\s+)[A-Za-z0-9\-._~+/]{8,}=*"#, "${1}***"),
        (r#"(?i)(\bXBL3\.0\s+x=)[^\s"']+"#, "${1}***"),
        (
            r#"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]*"#,
            MASK,
        ),
        (
            r#"(?i)([_-]?(?:token)|\buserhash|\bticket)(["']?\s*[:=]\s*["']?|\s+)([^\s"',;&<>]+)"#,
            "${1}${2}***",
        ),
        (
            r#"(?i)(session\s+id\s+is\s*[:=]?\s*)[A-Za-z0-9\-._=+/]+"#,
            "${1}***",
        ),
    ]
    .into_iter()
    .map(|(pattern, replacement)| Rule {
        re: Regex::new(pattern).expect("patrón de redacción inválido"),
        replacement,
    })
    .collect()
});

/// Datos personales que tampoco deben salir del equipo al subir un log.
static PRIVACY_RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    [
        (r#"(?i)[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}"#, "<email>"),
        (r#"\b(?:\d{1,3}\.){3}\d{1,3}\b"#, "<ip>"),
    ]
    .into_iter()
    .map(|(pattern, replacement)| Rule {
        re: Regex::new(pattern).expect("patrón de privacidad inválido"),
        replacement,
    })
    .collect()
});

fn redact_with<'a>(rules: &[Rule], text: &'a str) -> Cow<'a, str> {
    let mut redacted: Option<String> = None;
    for rule in rules {
        let haystack = redacted.as_deref().unwrap_or(text);
        if rule.re.is_match(haystack) {
            redacted = Some(rule.re.replace_all(haystack, rule.replacement).into_owned());
        }
    }
    match redacted {
        Some(value) => Cow::Owned(value),
        None => Cow::Borrowed(text),
    }
}

pub fn redact_log_line(text: &str) -> Cow<'_, str> {
    let mut out = redact_with(&SECRET_RULES, text);
    for rule in PRIVACY_RULES.iter() {
        if rule.re.is_match(out.as_ref()) {
            out = Cow::Owned(
                rule.re
                    .replace_all(out.as_ref(), rule.replacement)
                    .into_owned(),
            );
        }
    }
    out
}

/// ANSI + redacción genérica. Para líneas que se persisten o se muestran.
pub fn sanitize_line(line: &str) -> String {
    redact_log_line(&strip_ansi(line)).into_owned()
}

static USER_FILTER: LazyLock<Mutex<Option<(String, Regex)>>> = LazyLock::new(|| Mutex::new(None));

fn redact_username<'a>(text: &'a str, username: Option<&str>) -> Cow<'a, str> {
    let Some(username) = username.filter(|name| name.len() >= 2) else {
        return Cow::Borrowed(text);
    };
    let mut guard = USER_FILTER
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let stale = guard.as_ref().is_none_or(|(cached, _)| cached != username);
    if stale {
        let escaped = regex::escape(username);
        *guard = Regex::new(&format!(r"(?i)\b{escaped}\b"))
            .ok()
            .map(|re| (username.to_string(), re));
    }
    match guard.as_ref() {
        Some((_, re)) => re.replace_all(text, "<username>"),
        None => Cow::Borrowed(text),
    }
}

#[derive(Clone)]
pub struct LogLine {
    pub id: u64,
    pub text: Arc<str>,
    pub level: LogLevel,
}

static LINE_ID_COUNTER: AtomicU64 = AtomicU64::new(0);
static RINGS: LazyLock<Mutex<HashMap<String, VecDeque<LogLine>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn history_limit() -> usize {
    crate::services::tasks::settings_document()
        .get("console_history_limit")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(3000)
        .clamp(100, 3000) as usize
}

fn make_line(cleaned: String, level: LogLevel) -> LogLine {
    LogLine {
        id: LINE_ID_COUNTER.fetch_add(1, Ordering::Relaxed),
        text: Arc::from(cleaned.as_str()),
        level,
    }
}

/// Sanitiza, clasifica y guarda la línea en el ring de la instancia.
pub fn push_line(key: &str, raw: &str, username: Option<&str>) -> LogLine {
    let cleaned = redact_username(&redact_log_line(raw), username).into_owned();
    let entry = make_line(cleaned, LogLevel::from_line(raw, false));
    let cap = history_limit();
    let mut rings = RINGS.lock().unwrap_or_else(|error| error.into_inner());
    let ring = rings.entry(key.to_string()).or_default();
    ring.push_back(entry.clone());
    while ring.len() > cap {
        ring.pop_front();
    }
    entry
}

pub fn snapshot(key: &str) -> Vec<LogLine> {
    RINGS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(key)
        .map(|ring| ring.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn clear(key: &str) {
    if let Some(ring) = RINGS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get_mut(key)
    {
        ring.clear();
    }
}

/// Últimas `limit` líneas del archivo de log de una instancia, ya saneadas.
pub fn history_from_disk(instance_name: &str, limit: usize) -> Vec<LogLine> {
    let path = super::instances::cubic_home()
        .join("logs")
        .join(format!("{instance_name}.log"));
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    content
        .lines()
        .rev()
        .take(limit)
        .collect::<Vec<_>>()
        .iter()
        .rev()
        .map(|line| {
            let cleaned = sanitize_line(line);
            let level = LogLevel::from_line(&cleaned, false);
            make_line(cleaned, level)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_minecraft_and_plain_lines() {
        assert_eq!(
            LogLevel::from_line("[12:00:00] [Server thread/INFO]: hola", false),
            LogLevel::Info
        );
        assert_eq!(
            LogLevel::from_line("[12:00:00] [Render thread/WARN]: ojo", false),
            LogLevel::Warn
        );
        assert_eq!(
            LogLevel::from_line("ERROR algo explotó", true),
            LogLevel::Error
        );
        assert_eq!(
            LogLevel::from_line("[CubicLauncher] lanzando", false),
            LogLevel::Launcher
        );
        assert_eq!(LogLevel::from_line("texto plano", false), LogLevel::Message);
        assert_eq!(LogLevel::from_line("texto plano", true), LogLevel::Stderr);
    }

    #[test]
    fn redacts_secrets_and_privacy() {
        let line =
            "token=abc12345 user a@b.com from 192.168.0.1 Authorization: Bearer secrettoken123";
        let cleaned = redact_log_line(line);
        assert!(!cleaned.contains("abc12345"), "{cleaned}");
        assert!(!cleaned.contains("a@b.com"), "{cleaned}");
        assert!(!cleaned.contains("192.168.0.1"), "{cleaned}");
        assert!(!cleaned.contains("secrettoken123"), "{cleaned}");
    }

    #[test]
    fn strip_ansi_removes_escapes() {
        assert_eq!(strip_ansi("\u{1b}[31mrojo\u{1b}[0m"), "rojo");
    }
}
