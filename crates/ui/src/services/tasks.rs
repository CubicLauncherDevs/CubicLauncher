use std::collections::HashMap;
use std::future::Future;
use std::sync::OnceLock;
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

pub fn queue_setting(key: String, value: Value) {
    let _ = settings_sender().send((key, value));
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

async fn flush_settings(pending: &mut HashMap<String, Value>) {
    if pending.is_empty() {
        return;
    }
    let path = cubic_home().join("settings").join("settings.cub");
    let mut document = match tokio::fs::read_to_string(&path).await {
        Ok(content) => serde_json::from_str::<Value>(&content)
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| Value::Object(Default::default())),
        Err(_) => Value::Object(Default::default()),
    };
    if let Some(object) = document.as_object_mut() {
        for (key, value) in pending.drain() {
            object.insert(key, value);
        }
    }
    if let Ok(serialized) = serde_json::to_string_pretty(&document) {
        let temp = path.with_extension("cub.tmp");
        if tokio::fs::write(&temp, serialized).await.is_ok() {
            let _ = tokio::fs::rename(temp, path).await;
        }
    }
}
