use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tokio::sync::watch;

const MAX_NOTIFICATIONS: usize = 5;
const POSITIONS: [&str; 6] = [
    "top-left",
    "top-center",
    "top-right",
    "bottom-left",
    "bottom-center",
    "bottom-right",
];
const SIZES: [&str; 3] = ["compact", "normal", "wide"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub id: String,
    pub title: String,
    pub message: String,
    pub kind: NotificationKind,
    pub timeout: Option<u64>,
    pub progress: Option<f32>,
    pub total_mb: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotificationPreferences {
    pub enabled: bool,
    pub position: String,
    pub size: String,
    pub title_size: f32,
    pub message_size: f32,
    pub uppercase_title: bool,
    pub bold_title: bool,
    pub duration_seconds: f32,
}

impl Default for NotificationPreferences {
    fn default() -> Self {
        Self {
            enabled: false,
            position: "top-right".to_string(),
            size: "compact".to_string(),
            title_size: 13.0,
            message_size: 11.0,
            uppercase_title: false,
            bold_title: false,
            duration_seconds: 5.0,
        }
    }
}

fn legacy_preferences() -> NotificationPreferences {
    NotificationPreferences {
        enabled: false,
        position: "top-center".to_string(),
        size: "wide".to_string(),
        title_size: 18.0,
        message_size: 16.0,
        uppercase_title: true,
        bold_title: true,
        duration_seconds: 8.0,
    }
}

static NOTIFICATIONS: LazyLock<Mutex<Vec<Notification>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static VERSION: OnceLock<watch::Sender<u64>> = OnceLock::new();
static PREFERENCES_OVERRIDE: OnceLock<Mutex<Option<NotificationPreferences>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn set_preferences_override(preferences: Option<NotificationPreferences>) {
    *PREFERENCES_OVERRIDE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = preferences;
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

fn next_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let counter = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    format!("{millis:x}-{counter:x}")
}

pub fn preferences_from_document(document: &Value) -> NotificationPreferences {
    if let Some(object) = document
        .get("notification_preferences")
        .and_then(Value::as_object)
    {
        let defaults = NotificationPreferences::default();
        let position = object
            .get("position")
            .and_then(Value::as_str)
            .filter(|value| POSITIONS.contains(value))
            .unwrap_or(&defaults.position)
            .to_string();
        let size = object
            .get("size")
            .and_then(Value::as_str)
            .filter(|value| SIZES.contains(value))
            .unwrap_or(&defaults.size)
            .to_string();
        return NotificationPreferences {
            enabled: object
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.enabled),
            position,
            size,
            title_size: object
                .get("title_size")
                .and_then(Value::as_f64)
                .map(|value| value as f32)
                .unwrap_or(defaults.title_size),
            message_size: object
                .get("message_size")
                .and_then(Value::as_f64)
                .map(|value| value as f32)
                .unwrap_or(defaults.message_size),
            uppercase_title: object
                .get("uppercase_title")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.uppercase_title),
            bold_title: object
                .get("bold_title")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.bold_title),
            duration_seconds: object
                .get("duration_seconds")
                .and_then(Value::as_f64)
                .map(|value| value as f32)
                .unwrap_or(defaults.duration_seconds),
        };
    }
    if document
        .get("prominent_notifications")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        legacy_preferences()
    } else {
        NotificationPreferences::default()
    }
}

pub fn preferences() -> NotificationPreferences {
    if let Some(preferences) = PREFERENCES_OVERRIDE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
    {
        return preferences;
    }
    preferences_from_document(&crate::services::instances::load_settings_document())
}

pub fn preferences_to_value(preferences: &NotificationPreferences) -> Value {
    serde_json::json!({
        "enabled": preferences.enabled,
        "position": preferences.position,
        "size": preferences.size,
        "title_size": preferences.title_size,
        "message_size": preferences.message_size,
        "uppercase_title": preferences.uppercase_title,
        "bold_title": preferences.bold_title,
        "duration_seconds": preferences.duration_seconds,
    })
}

pub fn save_preferences(preferences: &NotificationPreferences) {
    set_preferences_override(Some(preferences.clone()));
    crate::services::instances::save_setting_value(
        "notification_preferences",
        preferences_to_value(preferences),
    );
    notify();
}

pub fn reset_preferences() {
    set_preferences_override(Some(NotificationPreferences::default()));
    crate::services::instances::save_setting_value(
        "notification_preferences",
        preferences_to_value(&NotificationPreferences::default()),
    );
    crate::services::instances::save_setting_bool("prominent_notifications", false);
    notify();
}

pub fn add(
    title: impl Into<String>,
    message: impl Into<String>,
    kind: NotificationKind,
    timeout: Option<u64>,
) -> String {
    let id = next_id();
    let notification = Notification {
        id: id.clone(),
        title: title.into(),
        message: message.into(),
        kind,
        timeout,
        progress: None,
        total_mb: None,
    };
    let mut notifications = NOTIFICATIONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    notifications.push(notification);
    if notifications.len() > MAX_NOTIFICATIONS {
        let excess = notifications.len() - MAX_NOTIFICATIONS;
        notifications.drain(0..excess);
    }
    drop(notifications);
    notify();
    id
}

pub fn remove(id: &str) -> bool {
    let mut notifications = NOTIFICATIONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let before = notifications.len();
    notifications.retain(|notification| notification.id != id);
    let removed = notifications.len() != before;
    drop(notifications);
    if removed {
        notify();
    }
    removed
}

pub fn update(id: &str, apply: impl FnOnce(&mut Notification)) -> bool {
    let mut notifications = NOTIFICATIONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(notification) = notifications
        .iter_mut()
        .find(|notification| notification.id == id)
    else {
        return false;
    };
    apply(notification);
    drop(notifications);
    notify();
    true
}

pub fn snapshot() -> (Vec<Notification>, NotificationPreferences) {
    let notifications = NOTIFICATIONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    (notifications, preferences())
}

pub fn effective_timeout(
    notification: &Notification,
    preferences: &NotificationPreferences,
) -> Option<u64> {
    match notification.timeout {
        Some(timeout) if preferences.enabled && timeout > 0 => {
            Some((preferences.duration_seconds * 1000.0).max(0.0) as u64)
        }
        timeout => timeout,
    }
}

pub fn show_error(title: impl Into<String>, message: impl Into<String>) -> String {
    add(title, message, NotificationKind::Error, Some(8000))
}

pub fn show_success(title: impl Into<String>, message: impl Into<String>) -> String {
    add(title, message, NotificationKind::Success, Some(4000))
}

pub fn show_warning(title: impl Into<String>, message: impl Into<String>) -> String {
    add(title, message, NotificationKind::Warning, Some(6000))
}

pub fn show_info(title: impl Into<String>, message: impl Into<String>) -> String {
    add(title, message, NotificationKind::Info, Some(4000))
}
