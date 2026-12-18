use std::sync::{Mutex, OnceLock};

use tokio::sync::watch;

#[derive(Clone, Debug)]
pub struct DownloadItem {
    pub key: String,
    pub label: String,
    pub progress: f32,
    pub status: Option<String>,
    pub done: bool,
    pub error: Option<String>,
}

static ITEMS: OnceLock<Mutex<Vec<DownloadItem>>> = OnceLock::new();
static VERSION: OnceLock<watch::Sender<u64>> = OnceLock::new();

fn items() -> &'static Mutex<Vec<DownloadItem>> {
    ITEMS.get_or_init(|| Mutex::new(Vec::new()))
}

fn sender() -> &'static watch::Sender<u64> {
    VERSION.get_or_init(|| watch::channel(0).0)
}

pub fn subscribe() -> watch::Receiver<u64> {
    sender().subscribe()
}

fn notify() {
    sender().send_modify(|version| *version = version.wrapping_add(1));
}

pub fn snapshot() -> Vec<DownloadItem> {
    items()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

pub fn active_count() -> usize {
    items()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .filter(|item| !item.done && item.error.is_none())
        .count()
}

pub fn start(key: String, label: String) {
    let mut items = items()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    items.retain(|item| item.key != key);
    items.push(DownloadItem {
        key,
        label,
        progress: 0.0,
        status: Some("Descargando".to_string()),
        done: false,
        error: None,
    });
    drop(items);
    notify();
}

pub fn progress(key: &str, percent: f32, status: Option<String>) {
    let mut items = items()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(item) = items.iter_mut().find(|item| item.key == key) {
        item.progress = percent.clamp(0.0, 100.0);
        item.status = status;
    }
    drop(items);
    notify();
}

pub fn finish(key: &str) {
    let mut completed = None;
    let mut items = items()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(item) = items.iter_mut().find(|item| item.key == key) {
        let already_completed = item.done;
        item.progress = 100.0;
        item.status = None;
        item.done = true;
        item.error = None;
        if !already_completed {
            completed = Some(item.label.clone());
        }
    }
    drop(items);
    if let Some(label) = completed {
        super::notifications::show_success("Descarga completada", label);
    }
    notify();
    remove_after(key.to_string(), 4);
}

pub fn fail(key: &str, error: String) {
    let mut failed = None;
    let mut items = items()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(item) = items.iter_mut().find(|item| item.key == key) {
        let already_failed = item.done;
        item.status = None;
        item.done = true;
        item.error = Some(error.clone());
        if !already_failed {
            failed = Some(error);
        }
    }
    drop(items);
    if let Some(error) = failed {
        super::notifications::show_error("Descarga fallida", error);
    }
    notify();
    remove_after(key.to_string(), 8);
}

fn remove_after(key: String, seconds: u64) {
    crate::services::tasks::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(seconds)).await;
        let mut items = items()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        items.retain(|item| item.key != key);
        drop(items);
        notify();
    });
}
