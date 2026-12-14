use super::{now_ms, panic_path, session_path};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StartupPhase {
    Starting,
    TauriBuild,
    Setup,
    Services,
    Running,
}

impl StartupPhase {
    fn label(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::TauriBuild => "tauri_build",
            Self::Setup => "setup",
            Self::Services => "services",
            Self::Running => "running",
        }
    }

    pub(crate) fn component(self) -> &'static str {
        match self {
            Self::Starting => "Arranque del launcher",
            Self::TauriBuild => "Núcleo de Tauri",
            Self::Setup => "Inicialización de Tauri",
            Self::Services => "Servicios del launcher",
            Self::Running => "Launcher en ejecución",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SessionState {
    pub incident_id: String,
    pub supervisor_pid: u32,
    pub main_pid: Option<u32>,
    pub started_at_ms: u64,
    pub phase: String,
    pub component: String,
    pub expected_exit: Option<String>,
}

struct ChildSession {
    path: PathBuf,
    state: Mutex<SessionState>,
}

static CHILD: OnceLock<ChildSession> = OnceLock::new();

pub(crate) fn read_state(path: &Path) -> Option<SessionState> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(crate) fn write_state(path: &Path, state: &SessionState) {
    if let Ok(json) = serde_json::to_vec(state) {
        let _ = crate::core::atomic_file::write(path, &json);
    }
}

pub(crate) fn init_child() {
    let path = session_path();
    let Some(mut state) = read_state(&path) else {
        return;
    };
    state.main_pid = Some(std::process::id());
    write_state(&path, &state);
    let _ = std::fs::remove_file(panic_path());
    let _ = CHILD.set(ChildSession {
        path,
        state: Mutex::new(state),
    });
}

pub(crate) fn mark_phase(phase: StartupPhase) {
    let Some(session) = CHILD.get() else {
        return;
    };
    let mut state = session.state.lock();
    state.phase = phase.label().to_string();
    state.component = phase.component().to_string();
    write_state(&session.path, &state);
}

pub(crate) fn mark_component(component: impl Into<String>) {
    let Some(session) = CHILD.get() else {
        return;
    };
    let mut state = session.state.lock();
    state.component = component.into();
    write_state(&session.path, &state);
}

pub(crate) fn mark_intentional_exit(reason: &str) {
    let Some(session) = CHILD.get() else {
        return;
    };
    let mut state = session.state.lock();
    state.expected_exit = Some(reason.to_string());
    write_state(&session.path, &state);
}

pub(crate) fn expected_exit() -> Option<String> {
    CHILD
        .get()
        .and_then(|session| session.state.lock().expected_exit.clone())
}

pub(crate) fn mark_restart_exit() {
    if expected_exit().is_none() {
        mark_intentional_exit("restart");
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct PanicRecord {
    pub message: String,
    pub location: Option<String>,
    pub thread: String,
    pub backtrace: Option<String>,
    pub at_ms: u64,
}

pub(crate) fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|value| (*value).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panic sin mensaje".into());
        let location = info.location().map(|location| {
            format!(
                "{}:{}:{}",
                location.file(),
                location.line(),
                location.column()
            )
        });
        let thread = std::thread::current()
            .name()
            .unwrap_or("hilo sin nombre")
            .to_string();
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let redact = |value: &str| crate::core::sanitize::redact_log_line(value).into_owned();
        let record = PanicRecord {
            message: redact(&message),
            location: location.map(|value| redact(&value)),
            thread: redact(&thread),
            backtrace: Some(redact(&backtrace)),
            at_ms: now_ms(),
        };
        if let Ok(json) = serde_json::to_vec(&record) {
            let _ = crate::core::atomic_file::write(&panic_path(), &json);
        }
        previous(info);
    }));
}
