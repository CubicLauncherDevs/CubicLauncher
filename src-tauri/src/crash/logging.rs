use super::launcher_log_path;
use parking_lot::Mutex;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing_subscriber::fmt::MakeWriter;

const MAX_LOG_BYTES: u64 = 8 * 1024 * 1024;
const ROTATED_LOGS: usize = 3;

struct LogInner {
    path: PathBuf,
    file: Option<File>,
    written: u64,
}

impl LogInner {
    fn open(path: PathBuf) -> Self {
        let file = open_append(&path);
        let written = file
            .as_ref()
            .and_then(|file| file.metadata().ok())
            .map_or(0, |m| m.len());
        Self {
            path,
            file,
            written,
        }
    }

    fn rotate(&mut self) {
        self.file.take();
        for index in (1..ROTATED_LOGS).rev() {
            let from = rotated_path(&self.path, index);
            let to = rotated_path(&self.path, index + 1);
            let _ = std::fs::rename(from, to);
        }
        let _ = std::fs::rename(&self.path, rotated_path(&self.path, 1));
        self.file = open_append(&self.path);
        self.written = 0;
    }

    fn write(&mut self, bytes: &[u8]) {
        if self.written.saturating_add(bytes.len() as u64) > MAX_LOG_BYTES {
            self.rotate();
        }
        if let Some(file) = &mut self.file {
            let _ = file.write_all(bytes);
            self.written = self.written.saturating_add(bytes.len() as u64);
        }
    }
}

fn rotated_path(path: &Path, index: usize) -> PathBuf {
    path.with_file_name(format!("launcher.{index}.log"))
}

fn open_append(path: &Path) -> Option<File> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    OpenOptions::new().create(true).append(true).open(path).ok()
}

struct SessionLogWriter {
    inner: Arc<Mutex<LogInner>>,
}

struct SessionLog<'a> {
    inner: &'a Mutex<LogInner>,
}

impl Write for SessionLog<'_> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buffer);
        let redacted = crate::core::sanitize::redact_log_line(&text);
        self.inner.lock().write(redacted.as_bytes());
        let _ = io::stderr().write_all(redacted.as_bytes());
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(file) = &mut self.inner.lock().file {
            let _ = file.flush();
        }
        io::stderr().flush()
    }
}

impl<'a> MakeWriter<'a> for SessionLogWriter {
    type Writer = SessionLog<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        SessionLog { inner: &self.inner }
    }
}

pub fn prepare_launcher_child() {
    super::session::init_child();
    // Tauri relaunches inherit the environment. The supervisor markers must not
    // leak into the replacement process, which has to start a new supervisor.
    unsafe {
        std::env::remove_var(super::CHILD_ENV);
        std::env::remove_var(super::SESSION_ENV);
        std::env::remove_var(super::CRASH_DIR_ENV);
    }
    let writer = SessionLogWriter {
        inner: Arc::new(Mutex::new(LogInner::open(launcher_log_path()))),
    };
    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_target(true)
        .with_writer(writer)
        .try_init();
    super::session::install_panic_hook();
}
