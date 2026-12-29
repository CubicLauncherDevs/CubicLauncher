use std::collections::HashMap;
use std::path::{Path, PathBuf};

use launchwerk::auth::MinecraftUser;
use launchwerk::auth::microsoft::MicrosoftAuth;
use launchwerk::auth::yggdrasil::{self, YggdrasilAuth};
use launchwerk::models::VersionManifest;
use launchwerk::{LaunchConfig, Launchwerk};
use serde::Deserialize;
use tokio::sync::{mpsc, oneshot};

use super::instances::cubic_home;
use super::{minecraft_jar, options_profiles};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchStatus {
    Idle,
    Starting,
    Started,
    Error(String),
}

#[derive(Debug)]
pub enum LaunchEvent {
    Started,
    Exited,
    Failed(String),
    JavaMissing { version: u8 },
    Log { line: String },
}

pub struct LaunchHandle {
    pub events: mpsc::UnboundedReceiver<LaunchEvent>,
    pub kill: oneshot::Sender<()>,
}

#[derive(Debug, Deserialize)]
struct RawSettings {
    #[serde(default = "default_min_memory")]
    min_memory: u32,
    #[serde(default = "default_max_memory")]
    max_memory: u32,
    #[serde(default)]
    jvm_args: String,
    #[serde(default)]
    env_vars: HashMap<String, String>,
    #[serde(default)]
    jre8_path: String,
    #[serde(default = "default_true")]
    jre8_managed: bool,
    #[serde(default)]
    jre17_path: String,
    #[serde(default = "default_true")]
    jre17_managed: bool,
    #[serde(default)]
    jre21_path: String,
    #[serde(default = "default_true")]
    jre21_managed: bool,
    #[serde(default)]
    jre25_path: String,
    #[serde(default = "default_true")]
    jre25_managed: bool,
    #[serde(default)]
    custom_shared_dir: String,
    #[serde(default)]
    user: Vec<RawUser>,
    #[serde(default)]
    active_user_idx: usize,
}

impl Default for RawSettings {
    fn default() -> Self {
        Self {
            min_memory: default_min_memory(),
            max_memory: default_max_memory(),
            jvm_args: String::new(),
            env_vars: HashMap::new(),
            jre8_path: String::new(),
            jre8_managed: true,
            jre17_path: String::new(),
            jre17_managed: true,
            jre21_path: String::new(),
            jre21_managed: true,
            jre25_path: String::new(),
            jre25_managed: true,
            custom_shared_dir: String::new(),
            user: Vec::new(),
            active_user_idx: 0,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_min_memory() -> u32 {
    1024
}

fn default_max_memory() -> u32 {
    2048
}

#[derive(Debug, Deserialize)]
struct RawUser {
    #[serde(default)]
    username: String,
    #[serde(default)]
    uuid: String,
    #[serde(default)]
    user_type: String,
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    yggdrasil_server_url: Option<String>,
}

pub const YGGDRASIL_TOKEN_INVALID_PREFIX: &str = "El token Yggdrasil no es válido";

/// Errores de launch cuyo remedio es volver a iniciar sesión en la cuenta
/// Yggdrasil: token vencido que no se pudo refrescar, o sin sesión guardada.
pub fn is_yggdrasil_auth_error(message: &str) -> bool {
    message.starts_with(YGGDRASIL_TOKEN_INVALID_PREFIX)
        || message == "La cuenta Yggdrasil no tiene sesión iniciada"
}

struct LaunchAccount {
    username: String,
    uuid: String,
    access_token: String,
    user_type: &'static str,
    cracked: bool,
    yggdrasil_server_url: Option<String>,
}

struct AuthlibInjector {
    jar: PathBuf,
    agent: String,
    metadata: Option<String>,
}

/// Sin el agente, el juego consulta a Mojang y no ve skins, capas ni sesión de la cuenta.
async fn resolve_authlib_injector(
    shared_dir: &Path,
    server_url: &str,
) -> Result<AuthlibInjector, String> {
    let api_root = YggdrasilAuth::new()?.resolve_api_url(server_url).await?;
    let jar = yggdrasil::download_authlib_injector(shared_dir).await?;
    let metadata = yggdrasil::fetch_metadata_prefetch(&api_root)
        .await
        .inspect_err(|error| {
            tracing::warn!("No se pudieron precargar los metadatos de Yggdrasil: {error}")
        })
        .ok();
    Ok(AuthlibInjector {
        agent: format!("-javaagent:{}={api_root}", jar.display()),
        jar,
        metadata,
    })
}

async fn resolve_launch_account(settings: &RawSettings) -> Result<LaunchAccount, String> {
    let user = settings
        .user
        .get(settings.active_user_idx)
        .or_else(|| settings.user.first());
    let username = user
        .map(|user| user.username.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Steve".to_string());
    let uuid = user
        .map(|user| user.uuid.clone())
        .filter(|uuid| !uuid.is_empty())
        .unwrap_or_else(|| "00000000-0000-0000-0000-000000000000".to_string());
    let user_type = user
        .map(|user| user.user_type.as_str())
        .unwrap_or("Cracked");
    let raw_token = user
        .map(|user| user.access_token.clone())
        .unwrap_or_default();
    match user_type {
        "Microsoft" => {
            let mut account =
                MinecraftUser::premium(username.clone(), uuid.clone(), raw_token.clone(), None);
            let _ = account.load_tokens();
            if account.access_token.is_empty() || !account.access_token_is_fresh(600) {
                if let Some(refresh) = account.refresh_token.clone() {
                    let refreshed = tokio::task::spawn_blocking(move || {
                        MicrosoftAuth::default().refresh_token(&refresh)
                    })
                    .await
                    .map_err(|error| error.to_string())?
                    .map_err(|error| error.to_string())?;
                    let _ = refreshed.save_tokens();
                    account = refreshed;
                } else if account.access_token.is_empty() {
                    return Err("La cuenta Microsoft no tiene sesión iniciada".to_string());
                }
            }
            if account.access_token.is_empty() {
                return Err("La cuenta Microsoft no tiene sesión iniciada".to_string());
            }
            Ok(LaunchAccount {
                username: account.username,
                uuid: account.uuid,
                access_token: account.access_token,
                user_type: "msa",
                cracked: false,
                yggdrasil_server_url: None,
            })
        }
        "Yggdrasil" => {
            let server_url = user
                .and_then(|user| user.yggdrasil_server_url.clone())
                .unwrap_or_default();
            let mut account = MinecraftUser::yggdrasil(
                username.clone(),
                uuid.clone(),
                raw_token,
                String::new(),
                server_url.clone(),
            );
            let _ = account.load_tokens();
            if !server_url.trim().is_empty()
                && let Ok(auth) = YggdrasilAuth::new()
                && let Ok(api_root) = auth.resolve_api_url(&server_url).await
            {
                let client_token = account.client_token.clone().unwrap_or_default();
                let valid = !account.access_token.is_empty()
                    && auth
                        .validate(&api_root, &account.access_token, &client_token)
                        .await;
                if !valid {
                    let access_token = account.access_token.clone();
                    let refreshed = auth
                        .refresh(
                            &api_root,
                            &access_token,
                            &client_token,
                            &uuid,
                            &username,
                        )
                        .await
                        .map_err(|error| {
                            format!(
                                "{YGGDRASIL_TOKEN_INVALID_PREFIX} y no pudo refrescarse: {error}. Volvé a iniciar sesión."
                            )
                        })?;
                    let _ = refreshed.save_tokens();
                    account = refreshed;
                }
            }
            if account.access_token.is_empty() {
                return Err("La cuenta Yggdrasil no tiene sesión iniciada".to_string());
            }
            Ok(LaunchAccount {
                username: account.username,
                uuid: account.uuid,
                access_token: account.access_token,
                user_type: "mojang",
                cracked: false,
                yggdrasil_server_url: Some(server_url).filter(|url| !url.trim().is_empty()),
            })
        }
        _ => Ok(LaunchAccount {
            username,
            uuid,
            access_token: String::new(),
            user_type: "msa",
            cracked: true,
            yggdrasil_server_url: None,
        }),
    }
}

#[derive(Debug, Default, Deserialize)]
struct RawOverrides {
    #[serde(default)]
    memory: Option<RawMemory>,
    #[serde(default, rename = "jvmArgs")]
    jvm_args: Option<Vec<String>>,
    #[serde(default, rename = "javaVersion")]
    java_version: Option<u8>,
}

#[derive(Debug, Deserialize)]
struct RawMemory {
    #[serde(rename = "minMem")]
    min_mem: u32,
    #[serde(rename = "maxMem")]
    max_mem: u32,
}

#[derive(Debug, Default, Deserialize)]
struct RawInstance {
    #[serde(default)]
    version: String,
    #[serde(default)]
    uuid: String,
    #[serde(default)]
    overrides: Option<RawOverrides>,
    #[serde(default)]
    options_profile_id: Option<String>,
    #[serde(default)]
    auto_apply_options: bool,
    #[serde(default)]
    minecraft_jar: minecraft_jar::MinecraftJarConfig,
}

static RUNNING_INSTANCE: std::sync::LazyLock<std::sync::Mutex<Option<String>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

pub fn running_instance() -> Option<String> {
    RUNNING_INSTANCE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

struct RunningGuard;

impl Drop for RunningGuard {
    fn drop(&mut self) {
        *RUNNING_INSTANCE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

pub fn start_launch(
    instance_name: String,
    instance_dir: PathBuf,
    server_address: Option<String>,
) -> Result<LaunchHandle, String> {
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    let (kill_tx, kill_rx) = oneshot::channel();
    let instance_path = instance_dir.clone();
    *RUNNING_INSTANCE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(instance_name.clone());
    crate::services::tasks::spawn(async move {
        let _guard = RunningGuard;
        let result = launch_async(
            instance_name,
            instance_path,
            server_address,
            event_tx.clone(),
            Some(kill_rx),
        )
        .await;
        if let Err(message) = result {
            let _ = event_tx.send(LaunchEvent::Failed(message));
        }
    });
    Ok(LaunchHandle {
        events: event_rx,
        kill: kill_tx,
    })
}

async fn launch_async(
    instance_name: String,
    instance_dir: PathBuf,
    server_address: Option<String>,
    event_tx: mpsc::UnboundedSender<LaunchEvent>,
    kill_rx: Option<oneshot::Receiver<()>>,
) -> Result<(), String> {
    let raw_instance = std::fs::read(instance_dir.join("instance.cub"))
        .ok()
        .and_then(|content| serde_json::from_slice::<RawInstance>(&content).ok())
        .unwrap_or_default();
    if raw_instance.version.is_empty() {
        return Err("No se pudo leer la versión de la instancia".to_string());
    }

    let settings_file = cubic_home().join("settings").join("settings.cub");
    let settings: RawSettings = std::fs::read_to_string(&settings_file)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_default();

    let shared_dir = if !settings.custom_shared_dir.is_empty()
        && Path::new(&settings.custom_shared_dir).is_absolute()
    {
        PathBuf::from(&settings.custom_shared_dir)
    } else {
        cubic_home().join("shared")
    };

    let missing_version = {
        let check_shared = shared_dir.clone();
        let check_version = raw_instance.version.clone();
        crate::services::tasks::spawn_blocking(move || {
            crate::services::versions::missing_version_dependencies(&check_shared, &check_version)
        })
        .await
        .unwrap_or_else(|_| vec![raw_instance.version.clone()])
    };
    if !missing_version.is_empty() {
        let _ = event_tx.send(LaunchEvent::Log {
            line: format!(
                "Descargando la versión {} antes de iniciar…",
                raw_instance.version
            ),
        });
        let (loader, mc_version, loader_version) =
            crate::services::versions::parse_version_id(&raw_instance.version);
        let loader_version = (loader != "vanilla").then_some(loader_version);
        crate::services::versions::install_version(loader, mc_version, loader_version)
            .await
            .map_err(|error| {
                format!(
                    "No se pudo descargar la versión {}: {error}",
                    raw_instance.version
                )
            })?;
    }

    let manifest_path = shared_dir
        .join("versions")
        .join(&raw_instance.version)
        .join(format!("{}.json", raw_instance.version));
    let manifest = VersionManifest::from_file(&manifest_path)
        .map_err(|error| format!("No se encontró la versión instalada: {error}"))?;

    let overrides = raw_instance.overrides.unwrap_or_default();
    let requested_major = resolve_java_major(&shared_dir, &manifest, overrides.java_version);
    let java_major = if [8, 17, 21, 25].contains(&requested_major) {
        requested_major
    } else {
        21
    };
    let Some(java_path) = resolve_java(&shared_dir, &settings, java_major) else {
        let _ = event_tx.send(LaunchEvent::JavaMissing {
            version: java_major,
        });
        return Ok(());
    };

    let (min_memory, max_memory) = match overrides.memory.as_ref() {
        Some(memory) => (memory.min_mem, memory.max_mem),
        None => (settings.min_memory, settings.max_memory),
    };

    let account = resolve_launch_account(&settings).await?;
    let mut builder = LaunchConfig::builder()
        .java_path(java_path)
        .username(account.username)
        .auth_uuid(account.uuid)
        .ram(format!("{min_memory}M"), format!("{max_memory}M"));
    if account.cracked {
        builder = builder.cracked(true);
    } else {
        builder = builder
            .cracked(false)
            .access_token(account.access_token)
            .user_type(account.user_type);
    }

    let mut extra_args: Vec<String> = settings
        .jvm_args
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if let Some(instance_args) = overrides.jvm_args {
        extra_args.extend(
            instance_args
                .into_iter()
                .map(|arg| arg.trim().to_string())
                .filter(|arg| !arg.is_empty()),
        );
    }
    if let Some(server_url) = account.yggdrasil_server_url {
        match resolve_authlib_injector(&shared_dir, &server_url).await {
            Ok(injector) => {
                extra_args.push(injector.agent);
                builder = builder.authlib_injector_path(injector.jar);
                if let Some(metadata) = injector.metadata {
                    builder = builder.yggdrasil_metadata_b64(metadata);
                }
            }
            Err(error) => {
                tracing::warn!("Se inicia sin authlib-injector: {error}");
                let _ = event_tx.send(LaunchEvent::Log {
                    line: format!("Se inicia sin authlib-injector: {error}"),
                });
            }
        }
    }
    builder = builder.extra_jvm_args(extra_args);
    if let Some(address) = server_address {
        let (authority, host, port) =
            crate::services::servers::resolve_launch_target(&address).await?;
        builder = builder
            .quick_play(launchwerk::QuickPlay::Multiplayer(authority))
            .legacy_server(host, port);
    }
    for (key, value) in settings.env_vars {
        if !key.is_empty() {
            builder = builder.env(key, value);
        }
    }

    let mut config = builder.build();
    if raw_instance.minecraft_jar.is_active() {
        let jar_manifest = manifest.clone();
        let jar_shared = shared_dir.clone();
        let jar_instance = instance_dir.clone();
        let jar_options = config.clone();
        let jar_config = raw_instance.minecraft_jar.clone();
        let result = crate::services::tasks::spawn_blocking(move || {
            let original = zellkern::CommandBuilder::new(
                &jar_manifest,
                &jar_shared,
                &jar_instance,
                &jar_options,
            )
            .original_minecraft_jar()
            .map_err(|error| error.to_string())?;
            minecraft_jar::prepare(&jar_instance, &original, &jar_config)
        })
        .await
        .map_err(|error| error.to_string())?;
        match result {
            Ok(path) => config.minecraft_jar = path,
            Err(message) => {
                let line = format!("Error preparando minecraft.jar: {message}");
                let _ = event_tx.send(LaunchEvent::Log { line: line.clone() });
                return Err(line);
            }
        }
    }

    if raw_instance.auto_apply_options
        && let Some(profile_id) = raw_instance.options_profile_id.as_deref()
    {
        match options_profiles::get_options_profile(profile_id) {
            Some(profile) => {
                let opt_instance = instance_dir.clone();
                let opt_key = if raw_instance.uuid.is_empty() {
                    instance_name.clone()
                } else {
                    raw_instance.uuid.clone()
                };
                let backup_root = options_profiles::backup_root();
                let content = profile.content;
                let result = crate::services::tasks::spawn_blocking(move || {
                    options_profiles::apply_to_instance(
                        &opt_instance,
                        &opt_key,
                        &content,
                        options_profiles::BackupMode::Rolling,
                        &backup_root,
                    )
                })
                .await;
                match result {
                    Ok(Ok(outcome)) => {
                        if outcome.changed {
                            eprintln!("options.txt auto-aplicado desde el perfil {profile_id}");
                        }
                    }
                    Ok(Err(error)) => {
                        let line = format!("No se pudo aplicar el perfil de options.txt: {error}");
                        eprintln!("{line}");
                        let _ = event_tx.send(LaunchEvent::Log { line });
                    }
                    Err(error) => {
                        eprintln!("Tarea de auto-apply de options.txt falló: {error}");
                    }
                }
            }
            None => {
                let line = format!(
                    "Perfil de options.txt {profile_id} no encontrado, se omite el auto-apply"
                );
                eprintln!("{line}");
                let _ = event_tx.send(LaunchEvent::Log { line });
            }
        }
    }

    let lw = Launchwerk::new(shared_dir);
    let handle = lw.prepare(manifest, config, instance_dir);
    let instance_id = handle.id();
    let mut stdout = handle.subscribe_stdout();
    let mut stderr = handle.subscribe_stderr();
    let log_tx = event_tx.clone();
    let logs_dir = cubic_home().join("logs");
    let _ = std::fs::create_dir_all(&logs_dir);
    let log_path = logs_dir.join(format!("{instance_name}.log"));
    let logs_task = tokio::spawn(async move {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .ok();
        use std::io::Write;
        let mut stdout_closed = false;
        let mut stderr_closed = false;
        while !stdout_closed || !stderr_closed {
            let next = tokio::select! {
                line = stdout.recv(), if !stdout_closed => match line {
                    Ok(line) => Some(("stdout", line)),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        stdout_closed = true;
                        continue;
                    }
                },
                line = stderr.recv(), if !stderr_closed => match line {
                    Ok(line) => Some(("stderr", line)),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        stderr_closed = true;
                        continue;
                    }
                },
            };
            let Some((stream, line)) = next else {
                continue;
            };
            let line = crate::services::logs::sanitize_line(&line);
            if line.trim().is_empty() {
                continue;
            }
            eprintln!("[{stream}] {line}");
            if let Some(file) = file.as_mut() {
                let _ = writeln!(file, "{line}");
            }
            if log_tx
                .send(LaunchEvent::Log { line: line.clone() })
                .is_err()
            {
                break;
            }
        }
    });

    match handle.launch().await {
        Ok(()) => {
            let _ = event_tx.send(LaunchEvent::Started);
            if let Some(kill_rx) = kill_rx {
                tokio::select! {
                    _ = kill_rx => {
                        let _ = handle.kill().await;
                        let _ = handle.wait().await;
                    }
                    _ = handle.wait() => {}
                }
            } else {
                let _ = handle.wait().await;
            }
            let _ = event_tx.send(LaunchEvent::Exited);
            drop(handle);
            lw.remove(instance_id);
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), logs_task).await;
            Ok(())
        }
        Err(error) => {
            drop(handle);
            lw.remove(instance_id);
            let _ = tokio::time::timeout(std::time::Duration::from_secs(1), logs_task).await;
            Err(error.to_string())
        }
    }
}

fn resolve_java_major(shared: &Path, manifest: &VersionManifest, override_major: Option<u8>) -> u8 {
    if let Some(major) = override_major {
        return major;
    }
    let resolved = VersionManifest::resolve_chain(manifest, shared)
        .map(|(merged, _)| merged)
        .unwrap_or_else(|_| manifest.clone());
    let requested = match resolved.java_version.as_ref() {
        Some(java) => java.major_version,
        None => {
            let game_version = zellkern::GameVersion::from_version_id(&resolved.id_raw);
            aqua::infer_java_version(&game_version.mc_version)
        }
    };
    bump_forge_java(&resolved.id_raw, requested)
}

fn bump_forge_java(version_id: &str, java: u8) -> u8 {
    let loader = zellkern::Loader::from_version_id(version_id);
    if !matches!(
        loader,
        zellkern::Loader::Forge(_) | zellkern::Loader::NeoForge(_)
    ) || java >= 16
    {
        return java;
    }
    let should_bump = match &loader {
        zellkern::Loader::Forge(id) => {
            let parts: Vec<u32> = id.split('.').filter_map(|p| p.parse().ok()).collect();
            matches!(parts.as_slice(), [major, minor, patch, ..] if (*major, *minor, *patch) >= (36, 2, 26))
        }
        zellkern::Loader::NeoForge(_) => true,
        _ => false,
    };
    if should_bump { 17 } else { java }
}

fn resolve_java(shared: &Path, settings: &RawSettings, major: u8) -> Option<PathBuf> {
    let managed = match major {
        8 => settings.jre8_managed,
        17 => settings.jre17_managed,
        21 => settings.jre21_managed,
        25 => settings.jre25_managed,
        _ => true,
    };
    if managed {
        let runtime = shared
            .join("runtimes")
            .join(format!("jre{major}"))
            .join("bin")
            .join(java_binary_name());
        if runtime.is_file() {
            return Some(runtime);
        }
    }
    let raw = match major {
        8 => &settings.jre8_path,
        17 => &settings.jre17_path,
        21 => &settings.jre21_path,
        25 => &settings.jre25_path,
        _ => &settings.jre25_path,
    };
    let path = PathBuf::from(raw);
    let external = if path.is_dir() {
        path.join("bin").join(java_binary_name())
    } else {
        path
    };
    (external.is_file() && !external.as_os_str().is_empty()).then_some(external)
}

fn java_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "java.exe"
    } else {
        "java"
    }
}

#[cfg(test)]
mod tests {
    use super::is_yggdrasil_auth_error;

    #[test]
    fn detecta_errores_de_token_yggdrasil() {
        assert!(is_yggdrasil_auth_error(
            "El token Yggdrasil no es válido y no pudo refrescarse: ForbiddenOperation. Volvé a iniciar sesión."
        ));
        assert!(is_yggdrasil_auth_error(
            "La cuenta Yggdrasil no tiene sesión iniciada"
        ));
        assert!(!is_yggdrasil_auth_error(
            "No se pudo leer la versión de la instancia"
        ));
        assert!(!is_yggdrasil_auth_error(
            "La cuenta Microsoft no tiene sesión iniciada"
        ));
    }
}
