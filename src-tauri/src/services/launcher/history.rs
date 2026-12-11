use super::logging::{LogLevel, sanitize_with_user};
use dashmap::DashMap;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

// Matches the console's visible history cap in the frontend
// (DEFAULT_CONSOLE_HISTORY_LIMIT). Anything above it is never rendered.
pub(super) const LOG_RING_CAPACITY: usize = 3000;

static LINE_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, serde::Serialize)]
pub struct LogLine {
    pub id: u64,
    pub text: Arc<str>,
    pub stream: String,
    pub level: LogLevel,
    pub timestamp: u64,
}

struct LogLineRaw {
    id: u64,
    text: Arc<str>,
    stream: u8,
    level: LogLevel,
    timestamp: u64,
}

pub struct LogRing {
    inner: tokio::sync::Mutex<VecDeque<LogLineRaw>>,
}

impl LogRing {
    pub(super) fn new() -> Self {
        Self {
            inner: tokio::sync::Mutex::new(VecDeque::with_capacity(LOG_RING_CAPACITY)),
        }
    }

    pub async fn push(&self, text: Arc<str>, level: LogLevel, stream: u8) -> (u64, u64) {
        let mut guard = self.inner.lock().await;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if guard.len() >= LOG_RING_CAPACITY {
            guard.pop_front();
        }
        let id = LINE_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
        guard.push_back(LogLineRaw {
            id,
            text,
            stream,
            level,
            timestamp: ts,
        });
        (id, ts)
    }

    pub async fn snapshot(&self, limit: Option<usize>) -> Vec<LogLine> {
        let guard = self.inner.lock().await;
        let to_skip = limit.and_then(|l| guard.len().checked_sub(l)).unwrap_or(0);
        guard
            .iter()
            .skip(to_skip)
            .map(|raw| LogLine {
                id: raw.id,
                text: raw.text.clone(),
                stream: match raw.stream {
                    0 => "stdout".into(),
                    1 => "stderr".into(),
                    _ => "launcher".into(),
                },
                level: raw.level,
                timestamp: raw.timestamp,
            })
            .collect()
    }
}

static LOG_STATE: OnceLock<LogState> = OnceLock::new();

struct LogState {
    rings: DashMap<Arc<str>, Arc<LogRing>>,
    history: DashMap<Arc<str>, Vec<CrashRun>>,
    snapshots: DashMap<Arc<str>, CrashLogSnapshot>,
}

impl LogState {
    fn new() -> Self {
        Self {
            rings: DashMap::new(),
            history: DashMap::new(),
            snapshots: DashMap::new(),
        }
    }
}

fn log_state() -> &'static LogState {
    LOG_STATE.get_or_init(LogState::new)
}

pub(super) fn get_log_ring(id: &str) -> Arc<LogRing> {
    log_state()
        .rings
        .entry(Arc::from(id))
        .or_insert_with(|| Arc::new(LogRing::new()))
        .clone()
}

pub async fn get_log_history(id: &str, limit: Option<usize>) -> Vec<LogLine> {
    let ring = log_state().rings.get(id).map(|entry| entry.clone());

    if let Some(ring) = ring {
        ring.snapshot(limit).await
    } else {
        get_crash_log_snapshot(id, limit).await.unwrap_or_default()
    }
}

pub fn remove_log_ring(id: &str) {
    if let Some(state) = LOG_STATE.get() {
        state.rings.remove(id);
    }
}

/// Un arranque que terminó en crash: cuándo (ms desde epoch) y con qué salida.
#[derive(Clone, Copy, Debug)]
pub struct CrashRun {
    pub at: u64,
    pub exit_code: Option<i32>,
}

const CRASH_HISTORY_MAX: usize = 8;

struct CrashLogSnapshot {
    lines: Vec<LogLine>,
    created: std::time::Instant,
    /// El diagnóstico ignora crash reports anteriores a este instante.
    crashed_at: std::time::SystemTime,
    /// Salida del proceso; el anillo y `latest.log` no la imprimen.
    exit_code: Option<i32>,
}

/// Guarda un snapshot de los logs de una instancia antes de descartar el
/// anillo, para que la ventana de logs del crash siga teniendo historial.
pub async fn save_crash_log_snapshot(id: &str, exit_code: Option<i32>) {
    let snapshot = CrashLogSnapshot {
        lines: get_log_ring(id).snapshot(None).await,
        created: std::time::Instant::now(),
        crashed_at: std::time::SystemTime::now(),
        exit_code,
    };
    crash_log_snapshots().insert(Arc::from(id), snapshot);
    cleanup_crash_log_snapshots();
    // Un crash que se repite al relanzar es la señal de un problema que sigue.
    let mut history = crash_history().entry(Arc::from(id)).or_default();
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    history.push(CrashRun { at, exit_code });
    let excess = history.len().saturating_sub(CRASH_HISTORY_MAX);
    history.drain(..excess);
}

pub fn crash_log_snapshot_time(id: &str) -> Option<std::time::SystemTime> {
    crash_log_snapshots()
        .get(id)
        .map(|entry| entry.value().crashed_at)
}

/// Arranques que terminaron en crash, del más antiguo al más reciente.
pub fn crash_run_history(id: &str) -> Vec<CrashRun> {
    crash_history()
        .get(id)
        .map(|runs| runs.clone())
        .unwrap_or_default()
}

/// Olvida los crashes previos: llamar al arrancar una sesión nueva.
pub fn clear_crash_runs(id: &str) {
    crash_history().remove(id);
}

fn crash_history() -> &'static DashMap<Arc<str>, Vec<CrashRun>> {
    &log_state().history
}

/// Salida del proceso del crash que dejó el snapshot actual.
pub fn crash_log_snapshot_exit_code(id: &str) -> Option<i32> {
    crash_log_snapshots()
        .get(id)
        .and_then(|entry| entry.value().exit_code)
}

pub async fn crash_log_snapshot_lines(id: &str) -> Option<Vec<LogLine>> {
    get_crash_log_snapshot(id, None).await
}

pub fn clear_crash_log_snapshot(id: &str) {
    crash_log_snapshots().remove(id);
}

async fn get_crash_log_snapshot(id: &str, limit: Option<usize>) -> Option<Vec<LogLine>> {
    crash_log_snapshots().get(id).map(|entry| {
        let lines = &entry.value().lines;
        let to_skip = limit.and_then(|l| lines.len().checked_sub(l)).unwrap_or(0);
        lines.iter().skip(to_skip).cloned().collect()
    })
}

fn crash_log_snapshots() -> &'static DashMap<Arc<str>, CrashLogSnapshot> {
    &log_state().snapshots
}

const CRASH_LOG_SNAPSHOT_TTL: std::time::Duration = std::time::Duration::from_secs(3600);
const CRASH_LOG_SNAPSHOT_MAX: usize = 8;

fn cleanup_crash_log_snapshots() {
    let now = std::time::Instant::now();
    let snapshots = crash_log_snapshots();
    snapshots.retain(|_, snapshot| now.duration_since(snapshot.created) < CRASH_LOG_SNAPSHOT_TTL);
    // Repeated crashes must not keep full log rings alive indefinitely.
    while snapshots.len() > CRASH_LOG_SNAPSHOT_MAX {
        let Some(oldest) = snapshots
            .iter()
            .min_by_key(|entry| entry.value().created)
            .map(|entry| entry.key().clone())
        else {
            break;
        };
        snapshots.remove(&oldest);
    }
}

/// Añade un mensaje del launcher al anillo de logs de una instancia.
/// Sanitiza el contenido para evitar fugas de datos de la cuenta activa.
pub async fn push_launcher_message(id: &str, message: impl Into<String>) {
    let sanitized = sanitize_with_user(&message.into());
    get_log_ring(id)
        .push(Arc::from(sanitized), LogLevel::Launcher, 2)
        .await;
}
