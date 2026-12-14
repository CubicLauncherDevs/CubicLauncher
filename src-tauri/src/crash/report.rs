use super::session::{PanicRecord, SessionState};
use super::{display_stamp, file_stamp, frontend_log_path, now_datetime, now_ms};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

const MAX_LOG_BYTES: u64 = 512 * 1024;
const MAX_LOG_LINES: usize = 2000;

#[derive(Clone, Debug)]
pub(crate) struct CrashReport {
    pub incident_id: String,
    pub created_at: OffsetDateTime,
    pub started_at_ms: u64,
    pub ended_at_ms: u64,
    pub exit_code: Option<i32>,
    pub signal: Option<String>,
    pub reason: String,
    pub component: String,
    pub phase: String,
    pub panic: Option<PanicRecord>,
    pub session: Option<SessionState>,
    pub version: String,
    pub commit: String,
    pub environment: Vec<(String, String)>,
    pub webview: Option<String>,
    pub supervisor_log: String,
    pub frontend_log: String,
    pub report_path: Option<PathBuf>,
}

impl CrashReport {
    pub(crate) fn summary(&self) -> String {
        let mut text = String::new();
        text.push_str("CubicLauncher ");
        text.push_str(&self.version);
        if self.commit != "desconocido" {
            text.push_str(" (");
            text.push_str(&self.commit);
            text.push(')');
        }
        text.push('\n');
        text.push_str(&format!("Incidente: {}\n", self.incident_id));
        text.push_str(&format!("Fecha: {}\n", display_stamp(self.created_at)));
        text.push_str(&format!("Motivo: {}\n", self.reason));
        text.push_str(&format!("Componente: {}\n", self.component));
        if let Some(code) = self.exit_code {
            text.push_str(&format!("Código de salida: {code}\n"));
        }
        if let Some(signal) = &self.signal {
            text.push_str(&format!("Señal: {signal}\n"));
        }
        for (key, value) in &self.environment {
            if matches!(key.as_str(), "Sistema" | "Arquitectura" | "Sesión") {
                text.push_str(&format!("{key}: {value}\n"));
            }
        }
        if let Some(panic) = &self.panic {
            text.push_str(&format!("Panic: {}\n", panic.message));
        }
        if let Some(path) = &self.report_path {
            text.push_str(&format!("Reporte: {}\n", path.display()));
        }
        sanitize(&text)
    }

    pub(crate) fn to_text(&self) -> String {
        let mut text = String::new();
        text.push_str("CubicLauncher Crash Report\n");
        text.push_str("========================================\n\n");
        text.push_str(&format!("Identificador: {}\n", self.incident_id));
        text.push_str(&format!("Fecha: {}\n", display_stamp(self.created_at)));
        text.push_str(&format!(
            "Inicio de sesión: {}\n",
            ms_stamp(self.started_at_ms)
        ));
        text.push_str(&format!("Fin de sesión: {}\n", ms_stamp(self.ended_at_ms)));
        text.push_str(&format!("Versión: {}\n", self.version));
        text.push_str(&format!("Commit: {}\n", self.commit));
        text.push_str(&format!("Fase de inicialización: {}\n", self.phase));
        text.push_str(&format!("Componente: {}\n", self.component));
        text.push_str(&format!("Motivo: {}\n", self.reason));
        text.push_str(&format!(
            "Código de salida: {}\n",
            self.exit_code
                .map(|code| code.to_string())
                .unwrap_or_else(|| "desconocido".into())
        ));
        text.push_str(&format!(
            "Señal: {}\n",
            self.signal.as_deref().unwrap_or("ninguna")
        ));
        if let Some(session) = &self.session {
            text.push_str(&format!(
                "PID principal: {}\nPID supervisor: {}\n",
                session
                    .main_pid
                    .map(|pid| pid.to_string())
                    .unwrap_or_else(|| "desconocido".into()),
                session.supervisor_pid
            ));
            if let Some(expected) = &session.expected_exit {
                text.push_str(&format!("Salida esperada: {expected}\n"));
            }
        }

        text.push_str("\nEntorno\n----------------------------------------\n");
        for (key, value) in &self.environment {
            text.push_str(&format!("{key}: {value}\n"));
        }
        if let Some(webview) = &self.webview {
            text.push_str(&format!("WebView: {webview}\n"));
        }

        if let Some(panic) = &self.panic {
            text.push_str("\nPanic\n----------------------------------------\n");
            text.push_str(&format!("Mensaje: {}\n", panic.message));
            if let Some(location) = &panic.location {
                text.push_str(&format!("Ubicación: {location}\n"));
            }
            text.push_str(&format!("Hilo: {}\n", panic.thread));
            if let Some(backtrace) = &panic.backtrace {
                text.push_str("\nBacktrace:\n");
                text.push_str(backtrace.trim_end());
                text.push('\n');
            }
        }

        text.push_str("\nRegistros del launcher\n----------------------------------------\n");
        text.push_str(if self.supervisor_log.trim().is_empty() {
            "(sin registros del supervisor)\n"
        } else {
            &self.supervisor_log
        });
        if !self.supervisor_log.ends_with('\n') && !self.supervisor_log.is_empty() {
            text.push('\n');
        }

        text.push_str("\nErrores del frontend\n----------------------------------------\n");
        text.push_str(if self.frontend_log.trim().is_empty() {
            "(sin errores registrados)\n"
        } else {
            &self.frontend_log
        });
        if !self.frontend_log.ends_with('\n') && !self.frontend_log.is_empty() {
            text.push('\n');
        }

        sanitize(&text)
    }
}

fn ms_stamp(value: u64) -> String {
    OffsetDateTime::from_unix_timestamp_nanos(value as i128 * 1_000_000)
        .map(display_stamp)
        .unwrap_or_else(|_| format!("{value} ms"))
}

fn sanitize(text: &str) -> String {
    let home = std::env::var("HOME").ok();
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let redacted = crate::core::sanitize::redact_log_line(line);
        let redacted = match &home {
            Some(home) if !home.is_empty() => redacted.replace(home, "~"),
            _ => redacted.into_owned(),
        };
        out.push_str(&redacted);
        out.push('\n');
    }
    out
}

pub(crate) fn write_report(dir: &Path, report: &CrashReport) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let base = format!("crash-{}.txt", file_stamp(report.created_at));
    let mut path = dir.join(&base);
    if path.exists() {
        let suffix = &report.incident_id[..report.incident_id.len().min(8)];
        path = dir.join(format!(
            "crash-{}-{suffix}.txt",
            file_stamp(report.created_at)
        ));
    }
    crate::core::atomic_file::write(&path, report.to_text().as_bytes())?;
    Ok(path)
}

pub(crate) fn collect_environment() -> Vec<(String, String)> {
    let mut values = vec![
        ("Sistema".into(), std::env::consts::OS.to_string()),
        ("Arquitectura".into(), std::env::consts::ARCH.to_string()),
    ];
    let session = std::env::var("XDG_SESSION_TYPE")
        .ok()
        .or_else(|| {
            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                Some("wayland".into())
            } else if std::env::var_os("DISPLAY").is_some() {
                Some("x11".into())
            } else {
                None
            }
        })
        .unwrap_or_else(|| "desconocida".into());
    values.push(("Sesión".into(), session));

    const ALLOWED: &[&str] = &[
        "XDG_CURRENT_DESKTOP",
        "DESKTOP_SESSION",
        "GDK_BACKEND",
        "QT_QPA_PLATFORM",
        "LANG",
        "LC_ALL",
        "RUST_BACKTRACE",
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "CUBICLAUNCHER_WEBKIT_SOFTWARE",
        "__NV_DISABLE_EXPLICIT_SYNC",
        "__EGL_VENDOR_LIBRARY_FILENAMES",
        "LIBGL_DRIVERS_PATH",
    ];
    for key in ALLOWED {
        if let Ok(value) = std::env::var(key)
            && !value.is_empty()
        {
            values.push((key.to_string(), value));
        }
    }
    values
}

pub(crate) fn launcher_log_tail(limit: usize) -> String {
    let path = super::launcher_log_path();
    read_tail(&path, MAX_LOG_BYTES, limit.min(MAX_LOG_LINES))
}

pub(crate) fn frontend_log_tail(limit: usize) -> String {
    read_tail(
        &frontend_log_path(),
        MAX_LOG_BYTES,
        limit.min(MAX_LOG_LINES),
    )
}

pub(crate) fn supervisor_log_tail(limit: usize) -> String {
    read_tail(
        &super::logs_dir().join("supervisor.log"),
        MAX_LOG_BYTES,
        limit.min(MAX_LOG_LINES),
    )
}

pub(crate) fn read_tail(path: &Path, max_bytes: u64, max_lines: usize) -> String {
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let start = len.saturating_sub(max_bytes);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut buffer = Vec::new();
    if file.take(max_bytes).read_to_end(&mut buffer).is_err() {
        return String::new();
    }
    let mut text = String::from_utf8_lossy(&buffer).into_owned();
    if start > 0
        && let Some(index) = text.find('\n')
    {
        text = text[index + 1..].to_string();
    }
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(max_lines)..].join("\n")
}

pub(crate) fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

pub(crate) fn commit() -> String {
    option_env!("CUBIC_GIT_COMMIT")
        .or(option_env!("GIT_COMMIT"))
        .or(option_env!("VERGEN_GIT_SHA"))
        .unwrap_or("desconocido")
        .to_string()
}

pub(crate) fn empty_report(incident_id: String, reason: String, component: String) -> CrashReport {
    CrashReport {
        incident_id,
        created_at: now_datetime(),
        started_at_ms: now_ms(),
        ended_at_ms: now_ms(),
        exit_code: None,
        signal: None,
        reason,
        component,
        phase: "starting".into(),
        panic: None,
        session: None,
        version: version(),
        commit: commit(),
        environment: collect_environment(),
        webview: None,
        supervisor_log: String::new(),
        frontend_log: String::new(),
        report_path: None,
    }
}
