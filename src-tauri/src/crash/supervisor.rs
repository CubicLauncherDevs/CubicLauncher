use super::report::{
    CrashReport, collect_environment, empty_report, frontend_log_tail, launcher_log_tail,
    supervisor_log_tail, write_report,
};
use super::rotation::rotate;
use super::session::{PanicRecord, SessionState, read_state, write_state};
use super::{
    CHILD_ENV, CRASH_DIR_ENV, SESSION_ENV, display_stamp, handler_guard_path, logs_dir,
    now_datetime, now_ms, panic_path_for, reports_dir, retention_policy,
};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, SystemTime};

const LOOP_WINDOW: Duration = Duration::from_secs(10 * 60);
const HANDLER_GUARD_TTL: Duration = Duration::from_secs(60 * 60);
const STALE_STATE_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TerminationKind {
    Normal,
    Restart,
    Update,
    External,
    Crash,
}

impl TerminationKind {
    fn label(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Restart => "restart",
            Self::Update => "update",
            Self::External => "external",
            Self::Crash => "crash",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Termination {
    pub kind: TerminationKind,
    pub exit_code: Option<i32>,
    pub signal: Option<String>,
    pub reason: String,
}

impl Termination {
    fn new(kind: TerminationKind, exit_code: Option<i32>, reason: impl Into<String>) -> Self {
        Self {
            kind,
            exit_code,
            signal: None,
            reason: reason.into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub(super) struct LoopState {
    pub(super) last_crash_ms: u64,
    pub(super) consecutive: u32,
}

pub fn is_launcher_child() -> bool {
    std::env::var_os(CHILD_ENV).is_some() && std::env::var_os(SESSION_ENV).is_some()
}

fn supervisor_log(message: &str) {
    let path = logs_dir().join("supervisor.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let raw = format!("[{}] {message}\n", display_stamp(now_datetime()));
    let line = crate::core::sanitize::redact_log_line(&raw);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

fn loop_path() -> PathBuf {
    reports_dir().join(".loop.json")
}

fn read_loop_state() -> LoopState {
    std::fs::read(loop_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_loop_state(state: &LoopState) {
    if let Ok(bytes) = serde_json::to_vec(state) {
        let _ = crate::core::atomic_file::write(&loop_path(), &bytes);
    }
}

pub(super) fn next_loop_state(previous: LoopState, crashed: bool) -> LoopState {
    if !crashed {
        return LoopState::default();
    }
    let now = now_ms();
    let consecutive =
        if now.saturating_sub(previous.last_crash_ms) <= LOOP_WINDOW.as_millis() as u64 {
            previous.consecutive.saturating_add(1)
        } else {
            1
        };
    LoopState {
        last_crash_ms: now,
        consecutive,
    }
}

fn cleanup_stale_state(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let state_file = name.starts_with(".session-")
            || name.starts_with(".panic-")
            || matches!(name.as_str(), ".session.json" | ".panic.json");
        if !state_file {
            continue;
        }
        if std::fs::metadata(entry.path())
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > STALE_STATE_AGE)
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn handler_guard_is_fresh() -> bool {
    std::fs::metadata(handler_guard_path())
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age < HANDLER_GUARD_TTL)
}

fn set_handler_guard() {
    let _ = std::fs::write(handler_guard_path(), now_ms().to_string());
}

fn clear_handler_guard() {
    let _ = std::fs::remove_file(handler_guard_path());
}

fn read_panic(path: &Path) -> Option<PanicRecord> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(unix)]
fn classify_unix(status: ExitStatus, expected: Option<&str>) -> Termination {
    use std::os::unix::process::ExitStatusExt;

    if let Some(kind) = expected_kind(expected) {
        return Termination::new(kind, status.code(), "Cierre solicitado");
    }
    if let Some(signal) = status.signal() {
        let (kind, reason) = match signal {
            1 | 2 | 3 | 15 => (
                TerminationKind::External,
                "Finalización externa".to_string(),
            ),
            6 => (
                TerminationKind::Crash,
                "Abortado por el proceso (SIGABRT)".to_string(),
            ),
            11 => (
                TerminationKind::Crash,
                "Violación de acceso a memoria (SIGSEGV)".to_string(),
            ),
            7 => (TerminationKind::Crash, "Error de bus (SIGBUS)".to_string()),
            4 => (
                TerminationKind::Crash,
                "Instrucción ilegal (SIGILL)".to_string(),
            ),
            8 => (
                TerminationKind::Crash,
                "Error aritmético (SIGFPE)".to_string(),
            ),
            5 => (
                TerminationKind::Crash,
                "Trampa del depurador (SIGTRAP)".to_string(),
            ),
            9 => (
                TerminationKind::Crash,
                "El proceso fue terminado externamente (SIGKILL); no se pudo determinar la causa"
                    .to_string(),
            ),
            other => (
                TerminationKind::Crash,
                format!("Señal de terminación {other}"),
            ),
        };
        let mut termination = Termination::new(kind, None, reason);
        termination.signal = Some(signal_name(signal));
        return termination;
    }
    let code = status.code();
    if code == Some(0) {
        return Termination::new(TerminationKind::Normal, code, "Cierre normal");
    }
    Termination::new(
        TerminationKind::Crash,
        code,
        format!(
            "Finalización inesperada de origen desconocido (código {})",
            code.map(|code| code.to_string())
                .unwrap_or_else(|| "desconocido".into())
        ),
    )
}

#[cfg(windows)]
fn classify_windows(status: ExitStatus, expected: Option<&str>) -> Termination {
    let code = status.code();
    if let Some(kind) = expected_kind(expected) {
        return Termination::new(kind, code, "Cierre solicitado");
    }
    let Some(raw) = code else {
        return Termination::new(
            TerminationKind::Crash,
            None,
            "Finalización inesperada de origen desconocido",
        );
    };
    let unsigned = raw as u32;
    let (kind, reason) = match unsigned {
        0 => (TerminationKind::Normal, "Cierre normal".to_string()),
        0xC000_013A => (
            TerminationKind::External,
            "Finalización externa".to_string(),
        ),
        0xC000_0005 => (
            TerminationKind::Crash,
            "Violación de acceso a memoria".to_string(),
        ),
        0xC000_0374 => (
            TerminationKind::Crash,
            "Corrupción del montículo del proceso".to_string(),
        ),
        0xC000_0409 => (
            TerminationKind::Crash,
            "Desbordamiento del búfer de pila".to_string(),
        ),
        0xC000_001D => (TerminationKind::Crash, "Instrucción ilegal".to_string()),
        0xC000_0094 => (TerminationKind::Crash, "División por cero".to_string()),
        0xC000_00FD => (TerminationKind::Crash, "Desbordamiento de pila".to_string()),
        _ => (
            TerminationKind::Crash,
            format!("Finalización inesperada de origen desconocido (código 0x{unsigned:08X})"),
        ),
    };
    Termination::new(kind, code, reason)
}

#[cfg(not(any(unix, windows)))]
fn classify_other(status: ExitStatus, expected: Option<&str>) -> Termination {
    if let Some(kind) = expected_kind(expected) {
        return Termination::new(kind, status.code(), "Cierre solicitado");
    }
    match status.code() {
        Some(0) => Termination::new(TerminationKind::Normal, Some(0), "Cierre normal"),
        code => Termination::new(
            TerminationKind::Crash,
            code,
            "Finalización inesperada de origen desconocido",
        ),
    }
}

fn expected_kind(expected: Option<&str>) -> Option<TerminationKind> {
    match expected? {
        "normal" => Some(TerminationKind::Normal),
        "restart" => Some(TerminationKind::Restart),
        "update" => Some(TerminationKind::Update),
        "external" => Some(TerminationKind::External),
        _ => None,
    }
}

pub(super) fn classify(status: ExitStatus, expected: Option<&str>) -> Termination {
    #[cfg(unix)]
    {
        classify_unix(status, expected)
    }
    #[cfg(windows)]
    {
        classify_windows(status, expected)
    }
    #[cfg(not(any(unix, windows)))]
    {
        classify_other(status, expected)
    }
}

#[cfg(unix)]
fn signal_name(signal: i32) -> String {
    let name = match signal {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        7 => "SIGBUS",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        15 => "SIGTERM",
        _ => return format!("señal {signal}"),
    };
    format!("{name} ({signal})")
}

fn graphics_related(session: Option<&SessionState>, panic: Option<&PanicRecord>) -> bool {
    if session.is_some_and(|session| session.phase == "tauri_build") {
        return true;
    }
    let Some(panic) = panic else {
        return false;
    };
    let haystack = format!(
        "{} {}",
        panic.message,
        panic.backtrace.as_deref().unwrap_or_default()
    )
    .to_lowercase();
    ["webview", "webkit", "wry", "gtk", "egl", "gpu", "opengl"]
        .iter()
        .any(|needle| haystack.contains(needle))
}

fn build_report(
    incident_id: &str,
    started_at_ms: u64,
    session: Option<&SessionState>,
    panic: Option<PanicRecord>,
    termination: &Termination,
) -> CrashReport {
    let created_at = now_datetime();
    let component = session
        .map(|session| session.component.clone())
        .filter(|component| !component.is_empty())
        .unwrap_or_else(|| "Launcher".into());
    let phase = session
        .map(|session| session.phase.clone())
        .unwrap_or_else(|| "desconocida".into());
    let mut report = CrashReport {
        incident_id: incident_id.to_string(),
        created_at,
        started_at_ms,
        ended_at_ms: now_ms(),
        exit_code: termination.exit_code,
        signal: termination.signal.clone(),
        reason: termination.reason.clone(),
        component,
        phase,
        panic,
        session: session.cloned(),
        version: super::report::version(),
        commit: super::report::commit(),
        environment: collect_environment(),
        webview: tauri::webview_version().ok(),
        supervisor_log: supervisor_log_tail(400),
        frontend_log: frontend_log_tail(200),
        report_path: None,
    };
    report.supervisor_log = format!(
        "{}\n[captura] Proceso principal terminado: {}\n[captura] Registros del launcher:\n{}",
        report.supervisor_log.trim_end(),
        termination.reason,
        launcher_log_tail(500)
    );
    report
}

pub fn run_supervisor() {
    let args: Vec<OsString> = std::env::args_os().collect();
    let dir = reports_dir();
    let log_dir = logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::create_dir_all(&log_dir);
    cleanup_stale_state(&dir);
    if handler_guard_is_fresh() {
        supervisor_log("Un intento anterior de abrir la ventana de diagnóstico falló");
    }

    let incident_id = uuid::Uuid::new_v4().to_string();
    let started_at_ms = now_ms();
    let path = dir.join(format!(".session-{incident_id}.json"));
    let panic_file = panic_path_for(&path);
    let mut state = SessionState {
        incident_id: incident_id.clone(),
        supervisor_pid: std::process::id(),
        main_pid: None,
        started_at_ms,
        phase: "starting".into(),
        component: "Arranque del launcher".into(),
        expected_exit: None,
    };
    write_state(&path, &state);

    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            supervisor_log(&format!("No se pudo resolver el ejecutable: {error}"));
            supervisor_log("El launcher no pudo iniciarse");
            std::process::exit(1);
        }
    };
    let child = Command::new(exe)
        .args(args.iter().skip(1))
        .env(CHILD_ENV, "1")
        .env(SESSION_ENV, &path)
        .env(CRASH_DIR_ENV, &dir)
        .spawn();

    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            supervisor_log(&format!("No se pudo iniciar el proceso principal: {error}"));
            let mut report = empty_report(
                incident_id,
                format!("No se pudo iniciar CubicLauncher: {error}"),
                "Arranque del launcher".into(),
            );
            report.started_at_ms = started_at_ms;
            report.ended_at_ms = now_ms();
            if let Ok(report_path) = write_report(&dir, &report) {
                report.report_path = Some(report_path);
            }
            if let Err(error) = super::ui::run_crash_window(report.clone(), args.clone(), 0) {
                supervisor_log(&format!("La ventana de diagnóstico falló: {error}"));
                super::ui::fallback_notify(&report, true);
            }
            std::process::exit(1);
        }
    };

    state.main_pid = Some(child.id());
    write_state(&path, &state);
    supervisor_log(&format!(
        "Proceso principal iniciado con PID {}",
        child.id()
    ));

    let status = child.wait();
    let session = read_state(&path);
    let expected = session
        .as_ref()
        .and_then(|state| state.expected_exit.as_deref());
    let mut termination = match status {
        Ok(status) => classify(status, expected),
        Err(error) => Termination::new(
            TerminationKind::Crash,
            None,
            format!("No se pudo obtener el estado de salida: {error}"),
        ),
    };
    let panic = read_panic(&panic_file);
    if let Some(panic) = &panic
        && expected.is_none()
    {
        termination.kind = TerminationKind::Crash;
        termination.reason = panic.message.clone();
    }

    supervisor_log(&format!(
        "Proceso principal finalizado: {} ({})",
        termination.reason,
        termination.kind.label()
    ));

    let crashed = termination.kind == TerminationKind::Crash;
    let loop_state = next_loop_state(read_loop_state(), crashed);
    write_loop_state(&loop_state);
    if !crashed {
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&panic_file);
        return;
    }

    let session_ref = session.as_ref();
    let mut report = build_report(
        &incident_id,
        started_at_ms,
        session_ref,
        panic.clone(),
        &termination,
    );
    if let Ok(report_path) = write_report(&dir, &report) {
        report.report_path = Some(report_path.clone());
        supervisor_log(&format!("Reporte guardado en {}", report_path.display()));
        let keep = report_path;
        let policy = retention_policy();
        std::thread::spawn(move || {
            rotate(keep.parent().unwrap_or(Path::new(".")), Some(&keep), policy)
        });
    } else {
        supervisor_log("No se pudo escribir el reporte de crash");
    }
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&panic_file);

    let fallback = graphics_related(session_ref, panic.as_ref()) || handler_guard_is_fresh();
    if fallback {
        supervisor_log("Se usa la notificación alternativa para el crash");
        super::ui::fallback_notify(&report, true);
        return;
    }

    set_handler_guard();
    match super::ui::run_crash_window(report.clone(), args, loop_state.consecutive) {
        Ok(()) => clear_handler_guard(),
        Err(error) => {
            supervisor_log(&format!("La ventana de diagnóstico falló: {error}"));
            super::ui::fallback_notify(&report, true);
        }
    }
}
