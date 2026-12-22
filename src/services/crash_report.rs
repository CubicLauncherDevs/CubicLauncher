use std::collections::VecDeque;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::instances::cubic_home;

pub const REPORT_DIR_NAME: &str = "crash-reports";
const MAX_LOG_LINES: usize = 200;
const MAX_LOG_LINE_CHARS: usize = 512;
const MAX_BACKTRACE_CHARS: usize = 40_000;
const KEEP_REPORTS: usize = 10;
const LOOP_WINDOW_SECS: u64 = 120;
const LOOP_THRESHOLD: usize = 3;
const GITHUB_BASE: &str = "https://github.com/CubicLauncherDevs/CubicLauncher/issues/new";
const GITHUB_URL_MAX: usize = 8_000;
pub const GITHUB_TITLE_MAX: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrashKind {
    Panic,
    Native,
    Gpu,
}

impl CrashKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Panic => "panic",
            Self::Native => "native",
            Self::Gpu => "gpu",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Incident {
    pub id: String,
    pub kind: CrashKind,
    pub message: String,
    pub location: Option<String>,
    pub thread: Option<String>,
    pub stage: String,
    pub backtrace: String,
    pub log_tail: Vec<String>,
    pub version: String,
    pub commit: String,
    pub os: String,
    pub arch: String,
    pub occurred_at: String,
    pub occurred_epoch: i64,
    pub uptime_secs: u64,
    pub pid: u32,
    pub exit_detail: Option<String>,
    pub gpu: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionInfo {
    pub pid: u32,
    pub started_epoch: i64,
    pub stage: String,
    pub version: String,
    pub commit: String,
    pub os: String,
    pub arch: String,
    pub supervisor_pid: Option<u32>,
    pub incident_path: Option<String>,
}

static START: OnceLock<Instant> = OnceLock::new();
static START_EPOCH: OnceLock<i64> = OnceLock::new();
static STAGE: LazyLock<Mutex<&'static str>> = LazyLock::new(|| Mutex::new("startup"));
static GPU_INFO: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));
static SUPERVISED: AtomicBool = AtomicBool::new(false);
static FIRED: AtomicBool = AtomicBool::new(false);
static HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
static LOG_RING: LazyLock<Arc<Mutex<VecDeque<String>>>> =
    LazyLock::new(|| Arc::new(Mutex::new(VecDeque::new())));

pub fn crash_dir() -> PathBuf {
    cubic_home().join(REPORT_DIR_NAME).join("launcher")
}

pub fn commit() -> &'static str {
    option_env!("CUBIC_COMMIT").unwrap_or("unknown")
}

fn os_string() -> String {
    let version = sysinfo::System::os_version().unwrap_or_default();
    let os = std::env::consts::OS;
    if version.is_empty() {
        os.to_string()
    } else {
        format!("{os} {version}")
    }
}

fn epoch_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn uptime_secs() -> u64 {
    START.get().map(|s| s.elapsed().as_secs()).unwrap_or(0)
}

pub fn current_stage() -> String {
    STAGE.lock().unwrap_or_else(|e| e.into_inner()).to_string()
}

pub fn set_stage(stage: &'static str) {
    *STAGE.lock().unwrap_or_else(|e| e.into_inner()) = stage;
    if START_EPOCH.get().is_some() {
        write_session(None);
    }
}

pub fn set_gpu_info(info: String) {
    *GPU_INFO.lock().unwrap_or_else(|e| e.into_inner()) = Some(info);
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max).collect();
        out.push_str("...");
        out
    }
}

fn username() -> Option<String> {
    std::env::var_os("USER")
        .or_else(|| std::env::var_os("USERNAME"))
        .and_then(|v| v.into_string().ok())
        .filter(|u| u.len() >= 2)
}

pub fn sanitize_text(text: &str) -> String {
    let stripped = super::logs::strip_ansi(text);
    let mut out = super::logs::sanitize_text(&stripped, username().as_deref());
    let mut homes: Vec<String> = Vec::new();
    if let Some(home) = dirs::home_dir() {
        homes.push(home.to_string_lossy().into_owned());
    }
    if let Some(home) = std::env::var_os("HOME") {
        homes.push(home.to_string_lossy().into_owned());
    }
    for home in homes {
        if home.len() > 1 {
            out = out.replace(&home, "~");
        }
    }
    out
}

fn sanitize_incident(incident: &mut Incident) {
    incident.message = sanitize_text(&incident.message);
    if let Some(location) = &incident.location {
        incident.location = Some(sanitize_text(location));
    }
    incident.backtrace = truncate_chars(&sanitize_text(&incident.backtrace), MAX_BACKTRACE_CHARS);
    for line in &mut incident.log_tail {
        *line = sanitize_text(line);
    }
    if let Some(gpu) = &incident.gpu {
        incident.gpu = Some(sanitize_text(gpu));
    }
}

pub fn render_txt(incident: &Incident) -> String {
    let mut out = String::new();
    out.push_str("CubicLauncher crash report\n");
    out.push_str("==========================\n");
    out.push_str(&format!("Version: {}\n", incident.version));
    out.push_str(&format!("Commit: {}\n", incident.commit));
    out.push_str(&format!("OS: {}\n", incident.os));
    out.push_str(&format!("Arch: {}\n", incident.arch));
    out.push_str(&format!("Date: {}\n", incident.occurred_at));
    out.push_str(&format!("Uptime: {}s\n", incident.uptime_secs));
    out.push_str(&format!("PID: {}\n", incident.pid));
    out.push_str(&format!("Kind: {}\n", incident.kind.key()));
    out.push_str(&format!("Stage: {}\n", incident.stage));
    if let Some(thread) = &incident.thread {
        out.push_str(&format!("Thread: {thread}\n"));
    }
    if let Some(location) = &incident.location {
        out.push_str(&format!("Location: {location}\n"));
    }
    if let Some(exit_detail) = &incident.exit_detail {
        out.push_str(&format!("Exit: {exit_detail}\n"));
    }
    if let Some(gpu) = &incident.gpu {
        out.push_str(&format!("GPU: {gpu}\n"));
    }
    out.push_str(&format!("Incident: {}\n", incident.id));
    out.push_str("\nMessage:\n");
    out.push_str(&incident.message);
    out.push('\n');
    if !incident.backtrace.trim().is_empty() {
        out.push_str("\nBacktrace:\n");
        out.push_str(&incident.backtrace);
        if !incident.backtrace.ends_with('\n') {
            out.push('\n');
        }
    }
    if !incident.log_tail.is_empty() {
        out.push_str("\nRecent launcher log:\n");
        for line in &incident.log_tail {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn write_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, path)
}

pub fn write_incident(dir: &Path, incident: &Incident) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let stamp = chrono::DateTime::from_timestamp(incident.occurred_epoch, 0)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d_%H-%M-%S")
                .to_string()
        })
        .unwrap_or_else(|| incident.occurred_at.replace(' ', "_").replace(':', "-"));
    let stem = format!("crash-{stamp}-{}", incident.pid);
    let json_path = dir.join(format!("{stem}.json"));
    let txt_path = dir.join(format!("{stem}.txt"));
    let json = serde_json::to_string_pretty(incident).ok()?;
    write_atomic(&json_path, &json).ok()?;
    write_atomic(&txt_path, &render_txt(incident)).ok()?;
    rotate_reports(dir, KEEP_REPORTS);
    Some(json_path)
}

pub fn rotate_reports(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "json")
                && p.file_stem()
                    .is_some_and(|s| s.to_string_lossy().starts_with("crash-"))
        })
        .filter_map(|p| {
            std::fs::metadata(&p)
                .ok()
                .and_then(|m| m.modified().ok())
                .map(|t| (t, p))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, path) in files.into_iter().skip(keep) {
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("txt"));
        let _ = std::fs::remove_file(path.with_extension("zip"));
    }
}

pub fn read_incident(path: &Path) -> Option<Incident> {
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn claim_incident(dir: &Path, id: &str) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(format!(".active-{id}")))
        .is_ok()
}

pub fn loop_count(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let now = SystemTime::now();
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "json")
                && p.file_stem()
                    .is_some_and(|s| s.to_string_lossy().starts_with("crash-"))
        })
        .filter(|p| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|d| d.as_secs() <= LOOP_WINDOW_SECS)
        })
        .count()
}

pub fn is_loop(count: usize) -> bool {
    count >= LOOP_THRESHOLD
}

pub fn write_zip_to(path: &Path, incident: &Incident, txt: &str) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("crash.txt", options)
        .map_err(|e| e.to_string())?;
    zip.write_all(txt.as_bytes()).map_err(|e| e.to_string())?;
    zip.start_file("incident.json", options)
        .map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(incident).map_err(|e| e.to_string())?;
    zip.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
    zip.start_file("launcher-log.txt", options)
        .map_err(|e| e.to_string())?;
    zip.write_all(incident.log_tail.join("\n").as_bytes())
        .map_err(|e| e.to_string())?;
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn ensure_zip(json_path: &Path, incident: &Incident, txt: &str) -> Option<PathBuf> {
    let zip_path = json_path.with_extension("zip");
    if zip_path.is_file() {
        return Some(zip_path);
    }
    write_zip_to(&zip_path, incident, txt).ok()?;
    Some(zip_path)
}

pub fn github_title(kind_label: &str, stage_label: &str) -> String {
    let title = format!("[Crash] CubicLauncher {kind_label} {stage_label}")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    truncate_chars(&title, GITHUB_TITLE_MAX)
}

pub fn build_github_url(title: &str, body: &str, truncated_note: &str) -> (String, bool) {
    let make = |b: &str| {
        format!(
            "{GITHUB_BASE}?title={}&body={}",
            urlencoding::encode(title),
            urlencoding::encode(b)
        )
    };
    let url = make(body);
    if url.len() <= GITHUB_URL_MAX {
        return (url, false);
    }
    let mut count = body.chars().count();
    loop {
        count = count.saturating_sub(200).max(200);
        let cut: String = body.chars().take(count).collect();
        let candidate = format!("{cut}\n\n{truncated_note}");
        let url = make(&candidate);
        if url.len() <= GITHUB_URL_MAX || count <= 200 {
            return (url, true);
        }
    }
}

pub fn read_session(dir: &Path) -> Option<SessionInfo> {
    let content = std::fs::read_to_string(dir.join("session.json")).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn write_session(incident_path: Option<&str>) {
    let dir = crash_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let previous = read_session(&dir);
    let session = SessionInfo {
        pid: std::process::id(),
        started_epoch: START_EPOCH.get().copied().unwrap_or_else(epoch_now),
        stage: current_stage(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        commit: commit().to_string(),
        os: os_string(),
        arch: std::env::consts::ARCH.to_string(),
        supervisor_pid: std::env::var("CUBIC_SUPERVISOR_PID")
            .ok()
            .and_then(|v| v.parse().ok()),
        incident_path: incident_path
            .map(str::to_string)
            .or_else(|| previous.and_then(|s| s.incident_path)),
    };
    if let Ok(json) = serde_json::to_string_pretty(&session) {
        let _ = write_atomic(&dir.join("session.json"), &json);
    }
}

pub struct TeeWriter {
    ring: Arc<Mutex<VecDeque<String>>>,
    buf: String,
    echo: bool,
}

impl TeeWriter {
    pub fn new(ring: Arc<Mutex<VecDeque<String>>>) -> Self {
        Self {
            ring,
            buf: String::new(),
            echo: true,
        }
    }

    fn push_line(&self, line: &str) {
        let line = truncate_chars(line.trim_end_matches(['\r', '\n']), MAX_LOG_LINE_CHARS);
        if line.is_empty() {
            return;
        }
        let mut ring = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        ring.push_back(line);
        while ring.len() > MAX_LOG_LINES {
            ring.pop_front();
        }
    }
}

impl std::io::Write for TeeWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.echo {
            let _ = std::io::stdout().write_all(data);
        }
        self.buf.push_str(&String::from_utf8_lossy(data));
        while let Some(pos) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=pos).collect();
            self.push_line(&line);
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if !self.buf.is_empty() {
            let line = std::mem::take(&mut self.buf);
            self.push_line(&line);
        }
        if self.echo {
            std::io::stdout().flush()
        } else {
            Ok(())
        }
    }
}

pub fn log_ring() -> Arc<Mutex<VecDeque<String>>> {
    LOG_RING.clone()
}

fn log_tail_snapshot() -> Vec<String> {
    LOG_RING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .cloned()
        .collect()
}

fn base_incident(kind: CrashKind, message: String) -> Incident {
    let now = epoch_now();
    Incident {
        id: format!("{}-{now}", uuid::Uuid::new_v4().simple()),
        kind,
        message,
        location: None,
        thread: None,
        stage: current_stage(),
        backtrace: String::new(),
        log_tail: log_tail_snapshot(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        commit: commit().to_string(),
        os: os_string(),
        arch: std::env::consts::ARCH.to_string(),
        occurred_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        occurred_epoch: now,
        uptime_secs: uptime_secs(),
        pid: std::process::id(),
        exit_detail: None,
        gpu: GPU_INFO.lock().unwrap_or_else(|e| e.into_inner()).clone(),
    }
}

pub fn executable_path() -> Option<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE")
        && !appimage.is_empty()
    {
        let path = PathBuf::from(&appimage);
        if path.is_file() {
            return Some(path);
        }
    }
    std::env::current_exe().ok()
}

pub fn spawn_handler(report_path: Option<&Path>, loops: usize) -> std::io::Result<()> {
    let exe = executable_path()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "sin ejecutable"))?;
    let mut command = std::process::Command::new(exe);
    command.arg("--crash-handler");
    if let Some(path) = report_path {
        command.arg("--report").arg(path);
    }
    command
        .arg("--loop-count")
        .arg(loops.to_string())
        .env("CUBIC_CRASH_HANDLER", "1")
        .env_remove("CUBIC_CRASH_TEST")
        .spawn()?;
    Ok(())
}

pub fn spawn_launcher() -> std::io::Result<()> {
    let exe = executable_path()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "sin ejecutable"))?;
    std::process::Command::new(exe)
        .env_remove("CUBIC_CRASH_HANDLER")
        .env_remove("CUBIC_CRASH_TEST")
        .spawn()?;
    Ok(())
}

pub fn install_panic_hook(supervised: bool) {
    let _ = START.set(Instant::now());
    let _ = START_EPOCH.set(epoch_now());
    SUPERVISED.store(supervised, Ordering::Release);
    if HOOK_INSTALLED.swap(true, Ordering::AcqRel) {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !FIRED.swap(true, Ordering::AcqRel) {
            let mut incident = {
                let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
                    (*s).to_string()
                } else if let Some(s) = info.payload().downcast_ref::<String>() {
                    s.clone()
                } else {
                    "panic sin mensaje".to_string()
                };
                let mut incident = base_incident(CrashKind::Panic, message);
                incident.location = info
                    .location()
                    .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
                incident.thread = std::thread::current()
                    .name()
                    .map(str::to_string)
                    .or_else(|| Some("<unnamed>".to_string()));
                incident.backtrace = std::backtrace::Backtrace::force_capture().to_string();
                incident
            };
            sanitize_incident(&mut incident);
            let dir = crash_dir();
            if let Some(path) = write_incident(&dir, &incident) {
                write_session(Some(&path.to_string_lossy()));
                if !SUPERVISED.load(Ordering::Acquire) && cfg!(not(debug_assertions)) {
                    let _ = spawn_handler(Some(&path), loop_count(&dir));
                }
            }
        }
        previous(info);
    }));
}

pub fn generic_incident() -> Incident {
    let mut incident = base_incident(CrashKind::Native, "unknown".to_string());
    incident.log_tail.clear();
    incident
}

pub fn write_manual_incident(kind: CrashKind, message: String) -> Option<PathBuf> {
    if FIRED.swap(true, Ordering::AcqRel) {
        return None;
    }
    let mut incident = base_incident(kind, message);
    sanitize_incident(&mut incident);
    let dir = crash_dir();
    let path = write_incident(&dir, &incident)?;
    write_session(Some(&path.to_string_lossy()));
    Some(path)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExitOutcome {
    Code(i32),
    Signal(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExitClass {
    Clean,
    Intentional,
    Crash(String),
}

pub fn outcome_of(status: &std::process::ExitStatus) -> ExitOutcome {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        if let Some(sig) = status.signal() {
            return ExitOutcome::Signal(sig);
        }
    }
    ExitOutcome::Code(status.code().unwrap_or(-1))
}

pub fn signal_name(sig: i32) -> &'static str {
    match sig {
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        7 => "SIGBUS",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        31 => "SIGSYS",
        _ => "signal",
    }
}

pub fn classify(outcome: &ExitOutcome) -> ExitClass {
    match outcome {
        ExitOutcome::Code(0) => ExitClass::Clean,
        ExitOutcome::Code(code) => ExitClass::Crash(format!("exit code {code}")),
        ExitOutcome::Signal(1 | 2 | 3 | 15) => ExitClass::Intentional,
        ExitOutcome::Signal(sig) => {
            ExitClass::Crash(format!("signal {sig} ({})", signal_name(*sig)))
        }
    }
}

fn synth_incident(session: Option<&SessionInfo>, detail: &str) -> Incident {
    let mut incident = base_incident(CrashKind::Native, detail.to_string());
    if let Some(session) = session {
        incident.stage = session.stage.clone();
        incident.version = session.version.clone();
        incident.commit = session.commit.clone();
        incident.os = session.os.clone();
        incident.arch = session.arch.clone();
        incident.uptime_secs = (epoch_now() - session.started_epoch).max(0) as u64;
        incident.pid = session.pid;
    }
    incident.exit_detail = Some(detail.to_string());
    incident.log_tail.clear();
    sanitize_incident(&mut incident);
    incident
}

/// Devuelve `None` solo si ni siquiera pudo spawnear el hijo: el caller debe
/// seguir en proceso (fallback sin supervisor).
pub fn run_supervisor() -> Option<i32> {
    let exe = executable_path()?;
    let mut child = std::process::Command::new(&exe)
        .arg("--crash-supervised")
        .env("CUBIC_SUPERVISOR_PID", std::process::id().to_string())
        .spawn()
        .ok()?;
    let status = child.wait().ok()?;
    let child_pid = child.id();
    let outcome = outcome_of(&status);
    let dir = crash_dir();
    let session = read_session(&dir);
    let child_session = session.as_ref().filter(|s| s.pid == child_pid).cloned();
    let incident_path = child_session
        .as_ref()
        .and_then(|s| s.incident_path.clone())
        .map(PathBuf::from);
    let hooked = incident_path
        .as_ref()
        .and_then(|p| read_incident(p))
        .filter(|i| i.pid == child_pid);
    match classify(&outcome) {
        ExitClass::Clean | ExitClass::Intentional => {
            cleanup_session(&dir, child_pid);
            if let (Some(path), Some(_)) = (&incident_path, &hooked) {
                let _ = std::fs::remove_file(path);
            }
            Some(match outcome {
                ExitOutcome::Code(code) => code,
                ExitOutcome::Signal(sig) => 128 + sig,
            })
        }
        ExitClass::Crash(detail) => {
            let path = match (&hooked, &incident_path) {
                (Some(_), Some(p)) if p.is_file() => Some(p.clone()),
                _ => {
                    let incident = synth_incident(child_session.as_ref(), &detail);
                    write_incident(&dir, &incident)
                }
            };
            let loops = loop_count(&dir);
            if spawn_handler(path.as_deref(), loops).is_err() {
                eprintln!("no se pudo iniciar el CrashHandler");
            }
            cleanup_session(&dir, child_pid);
            Some(match outcome {
                ExitOutcome::Code(code) => code,
                ExitOutcome::Signal(sig) => 128 + sig,
            })
        }
    }
}

fn cleanup_session(dir: &Path, pid: u32) {
    if read_session(dir).is_some_and(|s| s.pid == pid) {
        let _ = std::fs::remove_file(dir.join("session.json"));
    }
}

pub fn dev_crash_trigger() -> Option<String> {
    #[cfg(debug_assertions)]
    {
        std::env::var("CUBIC_CRASH_TEST")
            .ok()
            .filter(|v| !v.is_empty())
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_incident() -> Incident {
        Incident {
            id: "test-1".to_string(),
            kind: CrashKind::Panic,
            message: "boom".to_string(),
            location: Some("src/main.rs:1:1".to_string()),
            thread: Some("main".to_string()),
            stage: "startup".to_string(),
            backtrace: "frame0".to_string(),
            log_tail: vec!["hola".to_string()],
            version: "1.0.0".to_string(),
            commit: "unknown".to_string(),
            os: "linux".to_string(),
            arch: "x86_64".to_string(),
            occurred_at: "2026-12-22 14:32:08".to_string(),
            occurred_epoch: 1_700_000_000,
            uptime_secs: 3,
            pid: 42,
            exit_detail: None,
            gpu: None,
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cubic-crash-test-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitizes_secrets_home_and_username() {
        unsafe { std::env::set_var("USER", "testeruser") };
        let home = dirs::home_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = format!(
            "token=abc12345 a@b.com testeruser {home}/.cubic Authorization: Bearer secrettoken123"
        );
        let cleaned = sanitize_text(&text);
        assert!(!cleaned.contains("abc12345"), "{cleaned}");
        assert!(!cleaned.contains("a@b.com"), "{cleaned}");
        assert!(!cleaned.contains("testeruser"), "{cleaned}");
        assert!(!cleaned.contains("secrettoken123"), "{cleaned}");
        if !home.is_empty() {
            assert!(!cleaned.contains(&home), "{cleaned}");
        }
    }

    #[test]
    fn writes_and_reads_incident_roundtrip() {
        let dir = temp_dir("roundtrip");
        let incident = sample_incident();
        let path = write_incident(&dir, &incident).unwrap();
        assert!(path.with_extension("txt").is_file());
        let read = read_incident(&path).unwrap();
        assert_eq!(read.id, incident.id);
        assert_eq!(read.kind, CrashKind::Panic);
        let txt = render_txt(&incident);
        assert!(txt.contains("Message:\nboom"));
        assert!(txt.contains("Recent launcher log:"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rotation_keeps_newest() {
        let dir = temp_dir("rotate");
        for n in 1..=5 {
            std::fs::write(dir.join(format!("crash-0{n}.json")), "{}").unwrap();
            std::fs::write(dir.join(format!("crash-0{n}.txt")), "x").unwrap();
        }
        rotate_reports(&dir, 2);
        let remaining: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            remaining.iter().any(|f| f == "crash-05.json"),
            "{remaining:?}"
        );
        assert!(
            remaining.iter().any(|f| f == "crash-04.json"),
            "{remaining:?}"
        );
        assert!(
            !remaining.iter().any(|f| f.starts_with("crash-01")),
            "{remaining:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn claim_allows_only_once() {
        let dir = temp_dir("claim");
        assert!(claim_incident(&dir, "inc1"));
        assert!(!claim_incident(&dir, "inc1"));
        assert!(claim_incident(&dir, "inc2"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn classifies_outcomes() {
        assert_eq!(classify(&ExitOutcome::Code(0)), ExitClass::Clean);
        assert_eq!(
            classify(&ExitOutcome::Code(101)),
            ExitClass::Crash("exit code 101".to_string())
        );
        assert_eq!(classify(&ExitOutcome::Signal(15)), ExitClass::Intentional);
        assert_eq!(classify(&ExitOutcome::Signal(2)), ExitClass::Intentional);
        assert_eq!(
            classify(&ExitOutcome::Signal(11)),
            ExitClass::Crash("signal 11 (SIGSEGV)".to_string())
        );
        assert_eq!(
            classify(&ExitOutcome::Signal(9)),
            ExitClass::Crash("signal 9 (SIGKILL)".to_string())
        );
    }

    #[test]
    fn github_url_encodes_and_truncates() {
        let (url, truncated) = build_github_url("título con espacios", "cuerpo corto", "nota");
        assert!(!truncated);
        assert!(url.starts_with(GITHUB_BASE));
        assert!(
            url.contains("t%C3%ADtulo%20con%20espacios")
                || url.contains("t%C3%ADtulo+con+espacios"),
            "{url}"
        );
        let huge = "a".repeat(20_000);
        let (url, truncated) = build_github_url("t", &huge, "TRUNCATED_NOTE");
        assert!(truncated);
        assert!(url.len() <= GITHUB_URL_MAX, "{}", url.len());
        assert!(
            url.contains("TRUNCATED_NOTE")
                || url.contains("TRUNCATED%5FNOTE")
                || url.contains("TRUNCATED"),
            "{url}"
        );
        let title = github_title(
            "se cerró inesperadamente durante la inicialización con un mensaje larguísimo "
                .repeat(4)
                .as_str(),
            "startup",
        );
        assert!(title.chars().count() <= GITHUB_TITLE_MAX + 3);
    }

    #[test]
    fn tee_writer_rings_lines() {
        let ring = Arc::new(Mutex::new(VecDeque::new()));
        let mut writer = TeeWriter {
            ring: ring.clone(),
            buf: String::new(),
            echo: false,
        };
        writer.write_all(b"uno\ndos\ntres").unwrap();
        writer.flush().unwrap();
        let lines: Vec<String> = ring.lock().unwrap().iter().cloned().collect();
        assert_eq!(lines, vec!["uno", "dos", "tres"]);
    }

    #[test]
    fn zip_contains_report_files() {
        let dir = temp_dir("zip");
        let incident = sample_incident();
        let zip_path = dir.join("r.zip");
        write_zip_to(&zip_path, &incident, &render_txt(&incident)).unwrap();
        let file = std::fs::File::open(&zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        assert_eq!(archive.len(), 3);
        assert!(archive.by_name("crash.txt").is_ok());
        assert!(archive.by_name("incident.json").is_ok());
        assert!(archive.by_name("launcher-log.txt").is_ok());
        std::fs::remove_dir_all(&dir).ok();
    }
}
