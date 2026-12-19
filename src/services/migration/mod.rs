mod copy;
mod discovery;
mod parser;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use zellkern::GameVersion;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Official,
    Multimc,
    Xmcl,
    Sklauncher,
}

impl Provider {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "official" => Some(Self::Official),
            "multimc" => Some(Self::Multimc),
            "xmcl" => Some(Self::Xmcl),
            "sklauncher" => Some(Self::Sklauncher),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub suggested_name: String,
    pub source: PathBuf,
    pub root: PathBuf,
    pub version: Option<GameVersion>,
    pub error: Option<String>,
    pub shared_directory: bool,
    pub reinstalls_components: bool,
    icon: Option<PathBuf>,
    memory: Option<(u32, u32)>,
}

pub struct Scan {
    pub token: String,
    pub candidates: Vec<Candidate>,
    pub issues: Vec<String>,
}

struct Session {
    candidates: Vec<Candidate>,
    created: Instant,
    cancelled: Arc<AtomicBool>,
    running: AtomicBool,
}

type SessionMap = Mutex<HashMap<String, Arc<Session>>>;

fn sessions() -> &'static SessionMap {
    static SESSIONS: OnceLock<SessionMap> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub struct Selection {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub id: String,
    pub index: usize,
    pub count: usize,
    pub copied: u64,
    pub total: u64,
    pub file: String,
    pub phase: &'static str,
}

pub struct MigrationResult {
    pub id: String,
    pub name: String,
    pub status: &'static str,
    pub error: Option<String>,
}

pub async fn scan(provider: Provider, root: Option<String>) -> Result<Scan, String> {
    // Cached Mojang metadata resolves latest-release/snapshot and uninstalled vanilla profiles.
    let latest = if provider == Provider::Official {
        tokio::time::timeout(
            Duration::from_secs(10),
            crate::services::versions::fetch_vanilla_versions(),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default()
        .into_iter()
        .map(|v| (v.id, v.version_type))
        .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let (candidates, issues) = tokio::task::spawn_blocking(move || {
        let roots = root
            .map(|p| vec![PathBuf::from(p)])
            .unwrap_or_else(|| discovery::default_roots(provider));
        let mut candidates = Vec::new();
        let mut issues = Vec::new();
        let mut seen = HashSet::new();
        for root in roots {
            let canonical = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
            if !seen.insert(canonical) {
                continue;
            }
            match discovery::scan_root(provider, &root, &latest) {
                Ok(mut found) => candidates.append(&mut found),
                Err(e) => issues.push(format!("{}: {e}", root.display())),
            }
        }
        (candidates, issues)
    })
    .await
    .map_err(|e| e.to_string())?;
    let token = uuid::Uuid::new_v4().to_string();
    let mut map = sessions().lock().unwrap_or_else(|e| e.into_inner());
    map.retain(|_, s| {
        s.running.load(Ordering::Relaxed) || s.created.elapsed() < Duration::from_secs(900)
    });
    if map.len() >= 16 {
        return Err("Too many migration previews; close an existing preview".into());
    }
    map.insert(
        token.clone(),
        Arc::new(Session {
            candidates: candidates.clone(),
            created: Instant::now(),
            cancelled: Arc::new(AtomicBool::new(false)),
            running: AtomicBool::new(false),
        }),
    );
    Ok(Scan {
        token,
        candidates,
        issues,
    })
}

pub fn cancel(token: &str) {
    let mut map = sessions().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(session) = map.get(token) {
        session.cancelled.store(true, Ordering::Relaxed);
        if !session.running.load(Ordering::Relaxed) {
            map.remove(token);
        }
    }
}

struct SessionGuard(String);
impl Drop for SessionGuard {
    fn drop(&mut self) {
        sessions()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}

pub async fn migrate(
    token: String,
    selections: Vec<Selection>,
    progress: impl Fn(Progress) + Send + Sync + 'static,
) -> Result<Vec<MigrationResult>, String> {
    let notify: Arc<dyn Fn(Progress) + Send + Sync> = Arc::new(progress);
    let session = {
        let map = sessions().lock().unwrap_or_else(|e| e.into_inner());
        let session = map
            .get(&token)
            .ok_or("Migration preview expired; scan again")?
            .clone();
        if session.created.elapsed() >= Duration::from_secs(900)
            || session.cancelled.load(Ordering::Relaxed)
        {
            return Err("Migration preview expired; scan again".into());
        }
        let mut names = HashSet::new();
        let mut ids = HashSet::new();
        if selections.is_empty() {
            return Err("No instances selected".into());
        }
        for selection in &selections {
            crate::services::instances::validate_instance_name(&selection.name)
                .map_err(str::to_string)?;
            if !names.insert(&selection.name) || !ids.insert(&selection.id) {
                return Err("Duplicate instance selection or name".into());
            }
            if !session
                .candidates
                .iter()
                .any(|c| c.id == selection.id && c.error.is_none() && c.version.is_some())
            {
                return Err("Invalid or unsupported instance selection".into());
            }
        }
        if session.running.swap(true, Ordering::Relaxed) {
            return Err("Migration already running".into());
        }
        session
    };
    let _guard = SessionGuard(token);
    let mut results = Vec::new();
    for (index, selection) in selections.iter().enumerate() {
        let candidate = session
            .candidates
            .iter()
            .find(|c| c.id == selection.id)
            .unwrap()
            .clone();
        let progress = Progress {
            id: candidate.id.clone(),
            index: index + 1,
            count: selections.len(),
            copied: 0,
            total: 0,
            file: String::new(),
            phase: "preparing",
        };
        let result = migrate_one(
            candidate,
            selection.name.clone(),
            session.cancelled.clone(),
            notify.clone(),
            progress,
        )
        .await;
        let (status, error) = match result {
            Ok(()) => ("success", None),
            Err(e) if e == "Migration cancelled" => ("cancelled", Some(e)),
            Err(e) => ("error", Some(e)),
        };
        results.push(MigrationResult {
            id: selection.id.clone(),
            name: selection.name.clone(),
            status,
            error,
        });
    }
    Ok(results)
}

async fn migrate_one(
    candidate: Candidate,
    name: String,
    cancelled: Arc<AtomicBool>,
    notify: Arc<dyn Fn(Progress) + Send + Sync>,
    mut progress: Progress,
) -> Result<(), String> {
    copy::check_cancel(&cancelled)?;
    notify(progress.clone());
    let version = candidate
        .version
        .as_ref()
        .ok_or("Missing Minecraft version")?
        .to_version_id();
    if crate::services::instances::load_all_instances()
        .iter()
        .any(|instance| instance.name == name)
    {
        return Err("An instance with that name already exists".into());
    }
    let source = candidate.source.clone();
    let icon = candidate.icon.clone();
    let cancel_copy = cancelled.clone();
    let notify_copy = notify.clone();
    let mut copy_progress = progress.clone();
    let stage = tokio::task::spawn_blocking(move || {
        let root = crate::services::instances::instance_root();
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let stage = tempfile::Builder::new()
            .prefix(".migration-")
            .tempdir_in(&root)
            .map_err(|e| e.to_string())?;
        copy::copy_game(
            &source,
            stage.path(),
            icon.as_deref(),
            &cancel_copy,
            |copied, total, file| {
                copy_progress.phase = "copying";
                copy_progress.copied = copied;
                copy_progress.total = total;
                copy_progress.file = file.to_string();
                notify_copy(copy_progress.clone());
            },
        )?;
        Ok::<_, String>(stage)
    })
    .await
    .map_err(|e| e.to_string())??;
    copy::check_cancel(&cancelled)?;
    progress.phase = "installing";
    notify(progress);
    let instance = crate::services::versions::create_instance(name, version.clone(), None)
        .await
        .map_err(|e| e.to_string())?;
    let result = async {
        let target = PathBuf::from(&instance.path);
        let mut entries = tokio::fs::read_dir(stage.path())
            .await
            .map_err(|e| e.to_string())?;
        while let Some(entry) = entries.next_entry().await.map_err(|e| e.to_string())? {
            copy::check_cancel(&cancelled)?;
            tokio::fs::rename(entry.path(), target.join(entry.file_name()))
                .await
                .map_err(|e| e.to_string())?;
        }
        let icon_target = candidate
            .icon
            .as_ref()
            .map(|_| target.join("icon.png").to_string_lossy().to_string())
            .map(Some);
        let overrides =
            candidate.memory.map(
                |(min_mem, max_mem)| crate::services::instances::InstOverrides {
                    java_version: None,
                    memory: Some(crate::services::instances::RamOverrides { min_mem, max_mem }),
                    jvm_args: None,
                },
            );
        if icon_target.is_some() || overrides.is_some() {
            crate::services::instances::update_instance(
                &instance.path,
                None,
                None,
                icon_target,
                overrides,
            )
            .map_err(|e| e.to_string())?;
        }
        copy::check_cancel(&cancelled)?;
        Ok::<_, String>(())
    }
    .await;
    if let Err(error) = result {
        return match crate::services::instances::delete_instance(instance.path.clone()).await {
            Ok(()) => Err(error),
            Err(cleanup) => Err(format!("{error}; cleanup failed: {cleanup}")),
        };
    }
    let _ = crate::services::versions::enqueue_version_install(
        version,
        candidate.reinstalls_components,
    );
    Ok(())
}
