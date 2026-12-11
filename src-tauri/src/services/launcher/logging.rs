use super::history::crash_log_snapshot_lines;
use launchwerk::auth::{AccountType, MinecraftUser};
use parking_lot::RwLock;
use regex::Regex;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// No se pudo clasificar la línea.
    Unknown,
    /// Error estándar genérico.
    Stderr,
    /// Mensajes propios del launcher.
    Launcher,
    Trace,
    Debug,
    Info,
    /// Mensajes de Minecraft u otros sin tag (texto plano).
    Message,
    Warn,
    Error,
    Fatal,
}

impl LogLevel {
    /// Detecta el nivel de una línea de log siguiendo formatos comunes de
    /// Minecraft, log4j/logback y Java.
    pub fn from_line(line: &str, stderr: bool) -> Self {
        let stripped = strip_ansi(line);

        // Mensajes marcados por el launcher.
        if stripped.trim_start().starts_with("[CubicLauncher]")
            || stripped.trim_start().starts_with("[Cubite]")
        {
            return Self::Launcher;
        }

        // Formato típico de Minecraft/modloaders:
        // [12:34:56] [Server thread/INFO]: ...
        if let Some(cap) = minecraft_level_regex().captures(&stripped)
            && let Some(level) = cap.get(1)
        {
            return Self::from_keyword(level.as_str());
        }

        // Palabra de nivel suelta al inicio de la línea (log4j básico, etc).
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
}

fn minecraft_level_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\[[^\]/\s]{1,60}/\s*(TRACE|DEBUG|INFO|WARN|WARNING|ERROR|FATAL|SEVERE|CONFIG|FINE|FINER|FINEST)\s*\]").unwrap()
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

pub(super) fn strip_ansi(line: &str) -> String {
    ansi_regex().replace_all(line, "").into_owned()
}

/// Limpia líneas que puedan contener credenciales. Oculta solo el valor,
/// no descarta la línea completa.
fn sanitize_line(line: &str) -> String {
    crate::core::sanitize::redact_log_line(line).into_owned()
}

#[derive(Clone)]
struct SensitiveFilter {
    patterns: Vec<(Regex, String)>,
}

impl SensitiveFilter {
    fn from_user(user: &MinecraftUser) -> Self {
        let mut patterns = Vec::new();

        let mut add = |value: &str, label: &str| {
            if value.len() >= 2 {
                patterns.push((value.to_string(), format!("<{label}>")));
            }
        };

        add(&user.username, "username");
        add(&user.uuid, "uuid");

        // Only mask real-looking secrets to avoid replacing short placeholders
        // such as the cracked account access_token "0".
        if user.user_type != AccountType::Cracked && user.access_token.len() >= 8 {
            add(&user.access_token, "access_token");
        }
        if user.user_type != AccountType::Cracked {
            if let Some(ref token) = user.refresh_token
                && token.len() >= 8
            {
                add(token, "refresh_token");
            }
            if let Some(ref token) = user.client_token
                && token.len() >= 8
            {
                add(token, "client_token");
            }
        }

        // Replace longest needles first to avoid partial matches shadowing longer values.
        patterns.sort_by_key(|b| std::cmp::Reverse(b.0.len()));

        let compiled = patterns
            .into_iter()
            .filter_map(|(needle, replacement)| {
                let escaped = regex::escape(&needle);
                Regex::new(&format!(r"(?i)\b{}\b", escaped))
                    .ok()
                    .map(|re| (re, replacement))
            })
            .collect();

        Self { patterns: compiled }
    }

    fn apply(&self, line: &str) -> String {
        let mut out = line.to_string();
        for (re, replacement) in &self.patterns {
            out = re.replace_all(&out, replacement.as_str()).into_owned();
        }
        out
    }
}

static USER_FILTER: OnceLock<RwLock<Option<Arc<SensitiveFilter>>>> = OnceLock::new();

fn user_filter() -> &'static RwLock<Option<Arc<SensitiveFilter>>> {
    USER_FILTER.get_or_init(|| RwLock::new(None))
}

/// Crea o actualiza el filtro de datos sensibles a partir del usuario activo.
/// Debe llamarse después de cargar los tokens del almacenamiento seguro.
pub(crate) fn set_user_filter(user: &MinecraftUser) {
    let filter = Arc::new(SensitiveFilter::from_user(user));
    *user_filter().write() = Some(filter);
}

/// Sanitiza una línea aplicando el filtro de usuario (si existe) y luego el
/// reemplazo genérico de tokens.
pub(crate) fn sanitize_with_user(line: &str) -> String {
    let guard = user_filter().read();
    let user_cleaned = guard
        .as_ref()
        .map(|filter| filter.apply(line))
        .unwrap_or_else(|| line.to_string());
    drop(guard);
    sanitize_line(&user_cleaned)
}

/// Igual que [`sanitize_with_user`], pero aplica primero el filtro genérico a
/// las líneas de log. Permite reutilizar el mismo filtro para muchas líneas sin
/// volver a tomar el lock en cada una.
fn sanitize_log_line_with_filter(filter: Option<&SensitiveFilter>, line: &str) -> String {
    let generic = crate::core::sanitize::redact_log_line(line);
    let user_cleaned = match filter {
        Some(filter) => filter.apply(generic.as_ref()),
        None => generic.into_owned(),
    };
    sanitize_line(&user_cleaned)
}

pub(crate) fn sanitize_log_line(line: &str) -> String {
    let guard = user_filter().read();
    sanitize_log_line_with_filter(guard.as_deref(), line)
}

pub(crate) fn sanitize_log_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let guard = user_filter().read();
    let filter = guard.as_deref();
    lines
        .into_iter()
        .map(|line| sanitize_log_line_with_filter(filter, line))
        .collect()
}

/// Une el snapshot del anillo en un solo texto, saneando todas las líneas sin
/// volver a tomar el lock del filtro en cada una.
pub async fn crash_log_snapshot_text(id: &str) -> Option<String> {
    let lines = crash_log_snapshot_lines(id).await?;
    let guard = user_filter().read();
    let filter = guard.as_deref();
    let mut text = String::new();
    for line in lines {
        let sanitized = sanitize_log_line_with_filter(filter, line.text.as_ref());
        text.push_str(&sanitized);
        text.push('\n');
    }
    Some(text)
}
