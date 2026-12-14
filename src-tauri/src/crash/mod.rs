//! Supervisión y diagnóstico de los fallos del propio launcher.
//!
//! El proceso que abre el usuario es un supervisor mínimo: lanza el binario
//! real como hijo y espera su salida con las primitivas del sistema operativo.
//! Solo si el hijo termina de forma anómala se carga la ventana de diagnóstico.
//! Nada de esto participa en la supervisión de Minecraft.

mod logging;
mod report;
mod rotation;
mod session;
mod supervisor;
pub(crate) mod ui;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[doc(hidden)]
pub use logging::prepare_launcher_child;
pub(crate) use session::{StartupPhase, mark_phase, mark_restart_exit};
pub use supervisor::{is_launcher_child, run_supervisor};
pub use ui::{FrontendError, report_frontend_error};

#[tauri::command]
pub fn mark_launcher_intentional_exit(reason: String) -> Result<(), String> {
    if !matches!(
        reason.as_str(),
        "normal" | "restart" | "update" | "external"
    ) {
        return Err("Motivo de salida no válido".into());
    }
    session::mark_intentional_exit(&reason);
    Ok(())
}

const CHILD_ENV: &str = "CUBIC_CRASH_CHILD";
const SESSION_ENV: &str = "CUBIC_CRASH_SESSION";
const CRASH_DIR_ENV: &str = "CUBIC_CRASH_DIR";
const HANDLER_GUARD: &str = ".handler-failed";

pub(crate) const DEFAULT_REPORT_LIMIT: u32 = 30;
pub(crate) const DEFAULT_REPORT_MAX_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RetentionPolicy {
    pub limit: u32,
    pub max_bytes: u64,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            limit: DEFAULT_REPORT_LIMIT,
            max_bytes: DEFAULT_REPORT_MAX_BYTES,
        }
    }
}

pub(crate) fn reports_dir() -> PathBuf {
    std::env::var_os(CRASH_DIR_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            crate::core::PathManager::get()
                .get_crash_reports_dir()
                .to_path_buf()
        })
}

pub(crate) fn logs_dir() -> PathBuf {
    crate::core::PathManager::get().get_logs_dir().to_path_buf()
}

pub(crate) fn session_path() -> PathBuf {
    std::env::var_os(SESSION_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| reports_dir().join(".session.json"))
}

pub(crate) fn panic_path_for(session: &Path) -> PathBuf {
    let stem = session
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(".session");
    let id = stem.strip_prefix(".session-").unwrap_or("current");
    session.with_file_name(format!(".panic-{id}.json"))
}

pub(crate) fn panic_path() -> PathBuf {
    panic_path_for(&session_path())
}

pub(crate) fn handler_guard_path() -> PathBuf {
    reports_dir().join(HANDLER_GUARD)
}

pub(crate) fn launcher_log_path() -> PathBuf {
    logs_dir().join("launcher.log")
}

pub(crate) fn frontend_log_path() -> PathBuf {
    logs_dir().join("frontend-errors.log")
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn now_datetime() -> time::OffsetDateTime {
    time::OffsetDateTime::now_utc()
}

pub(crate) fn file_stamp(at: time::OffsetDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        at.year(),
        at.month() as u8,
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

pub(crate) fn display_stamp(at: time::OffsetDateTime) -> String {
    let offset = at.offset().whole_hours();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC{}{:02}:{:02}",
        at.year(),
        at.month() as u8,
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
        if offset < 0 { '-' } else { '+' },
        offset.unsigned_abs(),
        at.offset().whole_minutes().unsigned_abs() % 60
    )
}

fn settings_value() -> Option<serde_json::Value> {
    let path = crate::core::PathManager::get()
        .get_settings_dir()
        .join("settings.cub");
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(crate) fn settings_language() -> String {
    settings_value()
        .and_then(|value| {
            value
                .get("language")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "es".into())
}

pub(crate) fn retention_policy() -> RetentionPolicy {
    let value = settings_value();
    let limit = value
        .as_ref()
        .and_then(|v| v.get("crash_report_limit"))
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_REPORT_LIMIT);
    let max_bytes = value
        .as_ref()
        .and_then(|v| v.get("crash_report_max_bytes"))
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_REPORT_MAX_BYTES);
    RetentionPolicy { limit, max_bytes }
}

#[cfg(test)]
#[path = "../tests/crash.rs"]
mod tests;
