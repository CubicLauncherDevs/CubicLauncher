use super::history::get_log_ring;
use super::logging::{LogLevel, sanitize_with_user, strip_ansi};
use crate::commands::log_window::wants_log_preview;
use regex::Regex;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, EventTarget, Manager};
use tokio::sync::broadcast;
use tracing::warn;
use zellkern::GameVersion;

#[derive(Clone, serde::Serialize)]
pub(super) struct LogEntryEvent {
    pub(super) id: u64,
    pub(super) line: Arc<str>,
    pub(super) stream: &'static str,
    pub(super) level: LogLevel,
    pub(super) timestamp: u64,
}

#[derive(Clone, serde::Serialize)]
struct LogBatchEvent<'a> {
    id: &'a str,
    lines: &'a [LogEntryEvent],
}

pub(super) fn is_unexpected_exit(
    exit_code: Option<i32>,
    kill_requested: bool,
    clean_shutdown: bool,
) -> bool {
    !kill_requested && !clean_shutdown && matches!(exit_code, Some(code) if code != 0)
}

/// Minecraft registra `Stopping!` cuando el usuario cierra el cliente por su
/// cuenta (o al salir del mundo). A partir de ahí el apagado es intencional:
/// aunque el watchdog de apagado del cliente termine el proceso con un código
/// distinto de cero, no es un crash. Formatos soportados:
/// `[Render thread/INFO]: Stopping!` y
/// `[Render thread/INFO] [net.minecraft.client.Minecraft/]: Stopping!`.
pub(super) fn is_clean_shutdown(line: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\]:\s*stopping!\s*$").unwrap())
        .is_match(line)
}

// PolyMC's LauncherPartLaunch uses this message to close its UI once Minecraft
// has reached client initialization, rather than merely after Java was spawned.
pub(super) fn is_game_ready(line: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bsetting user(?::|\s)\s*\S+").unwrap())
        .is_match(line)
}

/// Versiones anteriores a 1.6 pueden no imprimir nunca el marcador moderno de
/// cliente listo. Se mira la versión base (incluye perfiles heredados), no la
/// versión del launcher.
pub(super) fn legacy_readiness_delay(
    version: &str,
    parent: Option<&str>,
    hide_on_launch: bool,
) -> Option<std::time::Duration> {
    if !hide_on_launch {
        return None;
    }
    let base = GameVersion::from_version_id(parent.unwrap_or(version)).mc_version;
    zellkern::is_pre_1_6(&base).then_some(std::time::Duration::from_secs(2))
}

pub(super) async fn wait_for_game_readiness(
    mut marker: tokio::sync::oneshot::Receiver<()>,
    legacy_deadline: Option<tokio::time::Instant>,
) {
    let fallback = async {
        match legacy_deadline {
            Some(deadline) => tokio::time::sleep_until(deadline).await,
            None => std::future::pending::<()>().await,
        }
    };
    tokio::pin!(fallback);
    tokio::select! {
        result = &mut marker => {
            // Closing stdout/stderr is not a readiness signal. Legacy versions
            // may run without either stream; others still wait for a marker.
            if result.is_err() {
                fallback.await;
            }
        }
        _ = &mut fallback => {}
    }
    // The supervisor prioritizes kill/exit over this future and drops it on exit,
    // so the timer cannot hide the launcher after a failed/terminated session.
}

#[derive(Default)]
pub(super) struct PendingLogs {
    pub(super) lines: Vec<LogEntryEvent>,
    pub(super) preview: Option<LogEntryEvent>,
}

impl PendingLogs {
    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.preview.is_none()
    }

    pub(super) fn push(&mut self, entry: LogEntryEvent, console: bool, preview: bool) {
        if preview {
            self.preview = Some(entry.clone());
        } else {
            self.preview = None;
        }
        if console {
            self.lines.push(entry);
        } else {
            self.lines.clear();
        }
    }
}

fn log_consumers(app: Option<&tauri::AppHandle>, id: &str, log_label: &str) -> (bool, bool) {
    app.map_or((false, false), |app| {
        (
            app.get_webview_window(log_label).is_some(),
            wants_log_preview(id) && app.get_webview_window("main").is_some(),
        )
    })
}

pub(super) fn flush_log_batch(
    app: Option<&tauri::AppHandle>,
    id: &str,
    log_label: &str,
    batch: &mut Vec<LogEntryEvent>,
) {
    if !batch.is_empty()
        && let Some(app) = app
        && app.get_webview_window(log_label).is_some()
    {
        let _ = app.emit_to(
            EventTarget::webview_window(log_label),
            "instance-log-batch",
            LogBatchEvent { id, lines: batch },
        );
    }
    // Keep the allocation for the next batch.
    batch.clear();
}

pub(super) fn flush_log_preview(
    app: Option<&tauri::AppHandle>,
    id: &str,
    preview: &mut Option<LogEntryEvent>,
) {
    #[derive(Clone, serde::Serialize)]
    struct Preview<'a> {
        id: &'a str,
        line: &'a str,
    }
    if let Some(line) = preview.take()
        && let Some(app) = app
        && wants_log_preview(id)
        && let Some(window) = app.get_webview_window("main")
        && window.is_visible().unwrap_or(false)
        && !window.is_minimized().unwrap_or(false)
    {
        let _ = app.emit_to(
            EventTarget::webview_window("main"),
            "instance-log-preview",
            Preview {
                id,
                line: &line.line,
            },
        );
    }
}

pub(super) fn spawn_io_forwarding(
    app: Option<tauri::AppHandle>,
    id: Arc<str>,
    mut stdout: broadcast::Receiver<String>,
    mut stderr: broadcast::Receiver<String>,
    mut ready: Option<tokio::sync::oneshot::Sender<()>>,
    clean_shutdown: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let ring = get_log_ring(&id);
        let log_label = format!("log-{id}");
        let mut pending = PendingLogs::default();
        let mut stdout_closed = false;
        let mut stderr_closed = false;
        let delay = std::time::Duration::from_millis(80);
        let timer = tokio::time::sleep(delay);
        tokio::pin!(timer);

        while !stdout_closed || !stderr_closed {
            let (line_result, is_stderr) = tokio::select! {
                line = stdout.recv(), if !stdout_closed => (line, false),
                line = stderr.recv(), if !stderr_closed => (line, true),
                _ = &mut timer, if !pending.is_empty() => {
                    flush_log_batch(app.as_ref(), &id, &log_label, &mut pending.lines);
                    flush_log_preview(app.as_ref(), &id, &mut pending.preview);
                    continue;
                }
            };
            let line = match line_result {
                Ok(line) => line,
                Err(broadcast::error::RecvError::Lagged(count)) => {
                    warn!("Se perdieron {count} líneas de logs de {id}");
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => {
                    if is_stderr {
                        stderr_closed = true;
                    } else {
                        stdout_closed = true;
                    }
                    continue;
                }
            };
            let stripped = strip_ansi(&line);
            if ready.is_some()
                && is_game_ready(&stripped)
                && let Some(tx) = ready.take()
            {
                let _ = tx.send(());
            }
            let cleaned = sanitize_with_user(&stripped);
            if cleaned.is_empty() {
                continue;
            }
            if is_clean_shutdown(&cleaned) {
                clean_shutdown.store(true, Ordering::Release);
            }
            let level = LogLevel::from_line(&cleaned, is_stderr);
            let text: Arc<str> = Arc::from(cleaned);
            let (line_id, timestamp) = ring.push(text.clone(), level, u8::from(is_stderr)).await;
            // Retain sanitized history while the WebView is gone, without building
            // IPC payloads or waking an interval timer for an absent frontend.
            let (console, preview) = log_consumers(app.as_ref(), &id, &log_label);
            if console || preview {
                if pending.is_empty() {
                    timer.as_mut().reset(tokio::time::Instant::now() + delay);
                }
                pending.push(
                    LogEntryEvent {
                        id: line_id,
                        line: text,
                        stream: if is_stderr { "stderr" } else { "stdout" },
                        level,
                        timestamp,
                    },
                    console,
                    preview,
                );
                if pending.lines.len() >= 64 {
                    // Console throughput must not increase header updates above
                    // one preview per 80 ms. Its last line waits for the timer.
                    flush_log_batch(app.as_ref(), &id, &log_label, &mut pending.lines);
                }
            } else {
                pending.lines.clear();
                pending.preview = None;
            }
        }
        flush_log_batch(app.as_ref(), &id, &log_label, &mut pending.lines);
        flush_log_preview(app.as_ref(), &id, &mut pending.preview);
    })
}

pub(super) async fn finish_io_forwarding(mut task: tokio::task::JoinHandle<()>) {
    // A mod can leave a child process holding stdout/stderr open after Java exits.
    // Bound the drain time so that it cannot prevent the launcher from returning.
    match tokio::time::timeout(std::time::Duration::from_secs(2), &mut task).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => warn!("Error procesando logs del juego: {err}"),
        Err(_) => {
            task.abort();
            let _ = task.await;
            warn!("Tiempo agotado esperando el cierre de los logs del juego");
        }
    }
}
