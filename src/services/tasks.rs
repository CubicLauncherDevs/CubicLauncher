use std::collections::HashMap;
use std::future::Future;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use serde_json::Value;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc;

use super::instances::cubic_home;

pub fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        let workers = std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(2)
            .clamp(2, 4);
        Builder::new_multi_thread()
            .worker_threads(workers)
            .thread_name("cubic-worker")
            .enable_all()
            .build()
            .expect("no se pudo iniciar el runtime de workers")
    })
}

pub fn spawn<F>(future: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    runtime().spawn(future)
}

pub fn spawn_blocking<F, T>(work: F) -> tokio::task::JoinHandle<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    runtime().spawn_blocking(work)
}

static SETTINGS_TX: OnceLock<mpsc::UnboundedSender<(String, Value)>> = OnceLock::new();
static SETTINGS_CACHE: LazyLock<Mutex<Value>> =
    LazyLock::new(|| Mutex::new(read_settings_document()));

fn read_settings_document() -> Value {
    let path = settings_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|content| serde_json::from_str::<Value>(&content).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(Default::default()))
}

/// Cached settings document. Every write goes through `queue_setting` /
/// `write_setting_now`, which update the cache alongside the disk write, so
/// readers never touch the file again after the first load.
pub fn settings_document() -> Value {
    SETTINGS_CACHE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

fn cache_setting(key: &str, value: &Value) {
    let mut cache = SETTINGS_CACHE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    apply_setting_update(&mut cache, key.to_string(), value.clone());
}

pub fn queue_setting(key: String, value: Value) {
    cache_setting(&key, &value);
    let _ = settings_sender().send((key, value));
}

/// Writes the cached document to disk synchronously. For process exits that
/// cannot wait for the coalesced writer (self-update hand-off).
pub fn flush_settings_now() {
    let document = settings_document();
    let path = settings_path();
    let Ok(serialized) = serde_json::to_string_pretty(&document) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let temp = path.with_extension("cub.tmp");
    if std::fs::write(&temp, serialized).is_ok() {
        let _ = std::fs::rename(temp, path);
    }
}

fn settings_sender() -> &'static mpsc::UnboundedSender<(String, Value)> {
    SETTINGS_TX.get_or_init(|| {
        let (tx, mut rx) = mpsc::unbounded_channel::<(String, Value)>();
        runtime().spawn(async move {
            let mut pending = HashMap::new();
            while let Some((key, value)) = rx.recv().await {
                pending.insert(key, value);
                loop {
                    match tokio::time::timeout(Duration::from_millis(150), rx.recv()).await {
                        Ok(Some((key, value))) => {
                            pending.insert(key, value);
                        }
                        Ok(None) => {
                            flush_settings(&mut pending).await;
                            return;
                        }
                        Err(_) => break,
                    }
                }
                flush_settings(&mut pending).await;
            }
        });
        tx
    })
}

fn settings_path() -> std::path::PathBuf {
    cubic_home().join("settings").join("settings.cub")
}

fn apply_setting_update(document: &mut Value, key: String, value: Value) {
    if let Some(object) = document.as_object_mut() {
        object.insert(key, value);
    }
}

async fn flush_settings(pending: &mut HashMap<String, Value>) {
    if pending.is_empty() {
        return;
    }
    let path = settings_path();
    let mut document = match tokio::fs::read_to_string(&path).await {
        Ok(content) => serde_json::from_str::<Value>(&content)
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| Value::Object(Default::default())),
        Err(_) => Value::Object(Default::default()),
    };
    for (key, value) in pending.drain() {
        apply_setting_update(&mut document, key, value);
    }
    if let Ok(serialized) = serde_json::to_string_pretty(&document) {
        let temp = path.with_extension("cub.tmp");
        if tokio::fs::write(&temp, serialized).await.is_ok() {
            let _ = tokio::fs::rename(temp, path).await;
        }
    }
}

/// Guarda un valor de forma inmediata, para que una migración quede
/// persistida antes de responderle a la UI.
pub fn write_setting_now(key: &str, value: Value) -> Result<(), String> {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut document = match std::fs::read_to_string(&path) {
        Ok(content) => serde_json::from_str::<Value>(&content)
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| Value::Object(Default::default())),
        Err(_) => Value::Object(Default::default()),
    };
    apply_setting_update(&mut document, key.to_string(), value.clone());
    let serialized = serde_json::to_string_pretty(&document).map_err(|error| error.to_string())?;
    let temp = path.with_extension("cub.tmp");
    std::fs::write(&temp, serialized).map_err(|error| error.to_string())?;
    std::fs::rename(&temp, &path).map_err(|error| error.to_string())?;
    cache_setting(key, &value);
    Ok(())
}
