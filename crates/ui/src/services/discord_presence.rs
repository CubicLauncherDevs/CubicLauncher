use std::sync::{Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use communicator::{Activity, DiscordRpcClient};
use tokio::sync::{Mutex, watch};
use tracing::{error, info, warn};

const CLIENT_ID: &str = "1305247641252397059";
const INIT_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const MIN_UPDATE_INTERVAL: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, PartialEq, Eq)]
struct PresenceStrings {
    idle: String,
    playing: String,
}

impl Default for PresenceStrings {
    fn default() -> Self {
        Self {
            idle: "Navegando el launcher".to_string(),
            playing: "Jugando a {name}".to_string(),
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstancePresence {
    pub name: String,
    pub version: String,
    pub loader: String,
    pub modpack_name: Option<String>,
    pub modpack_icon: Option<String>,
}

impl InstancePresence {
    pub fn from_instance(instance: &super::instances::Instance) -> Self {
        let pack = super::modpack::load(std::path::Path::new(&instance.path))
            .ok()
            .flatten();
        Self {
            name: instance.name.clone(),
            version: instance.version.clone(),
            loader: instance.loader.clone(),
            modpack_name: pack.as_ref().map(|pack| pack.name.clone()),
            modpack_icon: pack.and_then(|pack| pack.icon_url),
        }
    }
}

struct RunningInstance {
    info: InstancePresence,
    started_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PresenceState {
    Idle,
    Playing {
        info: InstancePresence,
        others: usize,
        started_at: u64,
    },
}

impl PresenceState {
    fn resolve(running: &[RunningInstance]) -> Self {
        match running.last() {
            None => Self::Idle,
            Some(current) => Self::Playing {
                info: current.info.clone(),
                others: running.len() - 1,
                started_at: current.started_at,
            },
        }
    }

    fn to_activity(&self, strings: &PresenceStrings, session_start: u64) -> Activity {
        match self {
            Self::Idle => Activity::builder()
                .details(fit(strings.idle.clone(), 128))
                .state("CubicLauncher")
                .start_timestamp(session_start)
                .large_image("logo", "CubicLauncher")
                .build(),
            Self::Playing {
                info,
                others,
                started_at,
            } => {
                let mut state = format!("{} · {}", info.version, info.loader);
                if *others > 0 {
                    state.push_str(&format!(" · +{others}"));
                }
                let target = info
                    .modpack_name
                    .as_deref()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or(&info.name);
                let details = fit(strings.playing.replace("{name}", target), 128);
                let (image, text) = match info.modpack_icon.as_deref() {
                    Some(icon) if valid_icon(icon) => (
                        icon.to_string(),
                        fit(info.modpack_name.clone().unwrap_or_default(), 128),
                    ),
                    _ => ("mc".to_string(), "Minecraft".to_string()),
                };
                Activity::builder()
                    .details(details)
                    .state(fit(state, 128))
                    .start_timestamp(*started_at)
                    .large_image(image, text)
                    .build()
            }
        }
    }
}

fn fit(text: String, max: usize) -> String {
    let text: String = text.chars().take(max).collect();
    if text.trim().chars().count() < 2 {
        "CubicLauncher".to_string()
    } else {
        text
    }
}

fn valid_icon(url: &str) -> bool {
    url.starts_with("https://") && url.len() <= 300
}

struct DiscordPresence {
    client: Mutex<Option<DiscordRpcClient>>,
    worker: Mutex<Option<tokio::task::JoinHandle<()>>>,
    state_tx: watch::Sender<PresenceState>,
    running: StdMutex<Vec<RunningInstance>>,
    session_start: u64,
}

impl DiscordPresence {
    fn new() -> Self {
        let (state_tx, _) = watch::channel(PresenceState::Idle);
        Self {
            client: Mutex::new(None),
            worker: Mutex::new(None),
            state_tx,
            running: StdMutex::new(Vec::new()),
            session_start: now_secs(),
        }
    }
}

static DISCORD: OnceLock<DiscordPresence> = OnceLock::new();

pub async fn init() {
    let presence = DISCORD.get_or_init(DiscordPresence::new);
    {
        let guard = presence.client.lock().await;
        if guard.is_some() {
            return;
        }
    }

    let mut client = DiscordRpcClient::new(CLIENT_ID);
    match tokio::time::timeout(INIT_CONNECT_TIMEOUT, client.connect()).await {
        Ok(Ok(())) => info!("Conectado a Discord"),
        Ok(Err(error)) => warn!("Discord RPC no disponible, reintentando: {error}"),
        Err(_) => warn!("Handshake con Discord agotado, reintentando en segundo plano"),
    }

    *presence.client.lock().await = Some(client);
    let mut worker = presence.worker.lock().await;
    if worker.as_ref().is_none_or(|handle| handle.is_finished()) {
        *worker = Some(tokio::spawn(run_worker(presence.state_tx.subscribe())));
    }
    drop(worker);

    let current = presence.state_tx.borrow().clone();
    presence.state_tx.send_replace(current);
}

pub async fn shutdown() {
    let Some(presence) = DISCORD.get() else {
        return;
    };
    if let Some(handle) = presence.worker.lock().await.take() {
        handle.abort();
    }
    let mut guard = presence.client.lock().await;
    if let Some(client) = guard.take() {
        client.shutdown().await;
    }
}

pub fn on_instance_start(info: InstancePresence) {
    let Some(presence) = DISCORD.get() else {
        return;
    };
    let mut running = presence
        .running
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if running
        .iter()
        .any(|instance| instance.info.name == info.name)
    {
        return;
    }
    running.push(RunningInstance {
        info,
        started_at: now_secs(),
    });
    presence
        .state_tx
        .send_replace(PresenceState::resolve(&running));
}

pub fn on_instance_stop(name: &str) {
    let Some(presence) = DISCORD.get() else {
        return;
    };
    let mut running = presence
        .running
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let before = running.len();
    running.retain(|instance| instance.info.name != name);
    if running.len() == before {
        return;
    }
    presence
        .state_tx
        .send_replace(PresenceState::resolve(&running));
}

async fn run_worker(mut rx: watch::Receiver<PresenceState>) {
    let mut last_applied: Option<PresenceState> = None;
    let mut last_sent: Option<Instant> = None;

    loop {
        if rx.changed().await.is_err() {
            return;
        }
        if let Some(sent) = last_sent {
            let elapsed = sent.elapsed();
            if elapsed < MIN_UPDATE_INTERVAL {
                tokio::time::sleep(MIN_UPDATE_INTERVAL - elapsed).await;
            }
        }
        let state = rx.borrow_and_update().clone();
        if last_applied.as_ref() == Some(&state) {
            continue;
        }
        if apply(&state).await {
            last_applied = Some(state);
            last_sent = Some(Instant::now());
        }
    }
}

pub fn refresh_activity() {
    let Some(presence) = DISCORD.get() else {
        return;
    };
    let state = presence.state_tx.borrow().clone();
    crate::services::tasks::spawn(async move {
        apply(&state).await;
    });
}

async fn apply(state: &PresenceState) -> bool {
    let Some(presence) = DISCORD.get() else {
        return false;
    };
    let strings = PresenceStrings {
        idle: super::i18n::t("discord.presence.idle"),
        playing: super::i18n::t("discord.presence.playing"),
    };
    let activity = state.to_activity(&strings, presence.session_start);
    let guard = presence.client.lock().await;
    let Some(client) = guard.as_ref() else {
        return false;
    };
    match client.set_activity(activity).await {
        Ok(()) => true,
        Err(error) => {
            error!("No se pudo actualizar la presencia de Discord: {error}");
            false
        }
    }
}
