use super::auth::{refresh_microsoft_token, refresh_yggdrasil_token};
use super::history::{
    clear_crash_log_snapshot, clear_crash_runs, push_launcher_message, remove_log_ring,
    save_crash_log_snapshot,
};
use super::io::{
    finish_io_forwarding, is_unexpected_exit, legacy_readiness_delay, spawn_io_forwarding,
    wait_for_game_readiness,
};
use super::logging::set_user_filter;
use crate::commands::log_window::{
    open_crash_log_window_for_instance, open_log_window_for_instance,
};
use crate::core::event_bus::{AppEvent, emit};
use crate::core::path_manager::PathManager;
use crate::core::{AppError, AuthError, DownloadError, FsError, InstanceError};
use crate::services::SettingsManager;
use crate::services::discord_presence;
use crate::services::download_queue::DownloadQueue;
use crate::services::instance_manager::{
    InstanceHandle, InstanceStatus, register_kill_sender, unregister_kill_sender,
};
use crate::services::java_resolution;
use crate::services::launch_window::LaunchSession;
use crate::services::legacyfix;
use aqua::JavaVersion;
use compact_str::{CompactString, ToCompactString};
use launchwerk::auth::{
    AccountType,
    yggdrasil::{self, YggdrasilAuth},
};
use launchwerk::models::VersionManifest;
use launchwerk::{LaunchConfig, Launchwerk};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use tauri::Manager;
use tokio::fs;
use tracing::{error, info, trace, warn};
use zellkern::GameVersion;

static LAUNCHER: OnceLock<Arc<Launcher>> = OnceLock::new();

pub struct Launcher {
    app_handle: std::sync::Mutex<Option<tauri::AppHandle>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchMode {
    Interactive,
    Shortcut,
}

pub(super) struct LaunchAttempt(pub(super) InstanceHandle);

impl LaunchAttempt {
    pub(super) fn finish(&self, result: &Result<(), AppError>) {
        if let Err(error) = result
            && matches!(self.0.get_status(), InstanceStatus::Starting)
        {
            self.0.set_status(InstanceStatus::Error(error.to_string()));
        }
    }
}

impl Drop for LaunchAttempt {
    fn drop(&mut self) {
        if matches!(self.0.get_status(), InstanceStatus::Starting) {
            self.0.set_status(InstanceStatus::Off);
        }
    }
}

impl Launcher {
    pub fn get() -> &'static Arc<Launcher> {
        LAUNCHER
            .get()
            .expect("BUG: Launcher usado antes de inicializar")
    }

    pub fn init() -> Arc<Self> {
        let launcher = Arc::new(Self {
            app_handle: std::sync::Mutex::new(None),
        });
        let _ = LAUNCHER.set(launcher.clone());
        launcher
    }

    pub fn set_handle(&self, handle: tauri::AppHandle) {
        *self.app_handle.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
    }

    pub async fn launch(
        self: &Arc<Self>,
        handle: InstanceHandle,
        server: Option<crate::services::server_status::ServerAddress>,
        mode: LaunchMode,
    ) -> Result<(), AppError> {
        trace!("=== CubicLaunchwerk ===");
        let shared_guard = crate::services::shared_storage::acquire().await;
        let files_guard = handle
            .try_lock_files()
            .map_err(|_| AppError::Instance(InstanceError::FileOperationInProgress))?;

        if handle.is_busy() {
            warn!("La instancia ya está corriendo o iniciando");
            return Err(AppError::Instance(InstanceError::AlreadyStarted));
        }
        clear_crash_log_snapshot(&handle.uuid);
        handle.set_status(InstanceStatus::Starting);
        drop(files_guard);

        let attempt = LaunchAttempt(handle.clone());
        let launcher = self.clone();
        // A confirmed launch owns preparation through the hand-off to its process
        // supervisor, even if the requesting WebView is destroyed meanwhile.
        tokio::spawn(async move {
            let result = launcher
                .launch_inner(handle, server, mode, shared_guard)
                .await;
            attempt.finish(&result);
            result
        })
        .await
        .map_err(|e| AppError::CoreError(crate::core::CoreError::Other(e.to_string())))?
    }

    async fn launch_inner(
        &self,
        handle: InstanceHandle,
        server: Option<crate::services::server_status::ServerAddress>,
        mode: LaunchMode,
        shared_guard: crate::services::shared_storage::SharedGuard,
    ) -> Result<(), AppError> {
        let settings_m = SettingsManager::launch_snapshot();
        let headless = mode == LaunchMode::Shortcut;
        let hide_on_launch = SettingsManager::read().hide_on_launch;

        let version = handle.get_version().await;
        let name = handle.get_name().await;
        let shared_dir = PathManager::get().get_shared_dir();
        let instance_dir = PathManager::get().get_instance_dir().join(name.as_ref());

        if !instance_dir.exists() {
            fs::create_dir(&instance_dir)
                .await
                .map_err(|e| FsError::CreateDir {
                    path: instance_dir.to_string_lossy().to_string(),
                    source: e,
                })?;
        }

        // Las versiones anteriores a 1.6 leen `texturepacks`, no `resourcepacks`.
        if let Err(e) =
            crate::services::pack_dir::migrate_legacy_packs(&instance_dir, &version).await
        {
            warn!(
                "No se pudieron migrar los texturepacks de '{}': {}",
                name, e
            );
        }

        // Si la versión o alguna de sus dependencias no está descargada,
        // encolar la descarga y salir con error descriptivo.
        // El frontend puede escuchar "download-finished" y reintentar el launch
        let check_shared = shared_dir.clone();
        let check_version = version.clone();
        let check_guard = shared_guard.clone();
        let missing = tokio::task::spawn_blocking(move || {
            let _shared_guard = check_guard;
            crate::services::version_installation::missing_dependencies(
                &check_shared,
                &check_version,
            )
        })
        .await
        .map_err(|e| crate::core::CoreError::Other(e.to_string()))?;
        if !missing.is_empty() {
            info!(
                "Faltan dependencias para {}: {:?}, encolando descarga automática...",
                version, missing
            );
            DownloadQueue::get().enqueue(version.clone()).await;
            handle.set_status(InstanceStatus::Off);
            return Err(AppError::Instance(InstanceError::VersionNotFound(
                version.to_string(),
            )));
        }

        let fml_shared = shared_dir.clone();
        let fml_instance = instance_dir.clone();
        let fml_version = version.clone();
        if let Err(message) = tokio::task::spawn_blocking(move || {
            crate::services::legacyforge::prepare_instance(&fml_shared, &fml_instance, &fml_version)
        })
        .await
        .map_err(|error| error.to_string())
        .and_then(|result| result)
        {
            push_launcher_message(
                &handle.uuid,
                format!("Error preparando las librerías de Forge Legacy: {message}"),
            )
            .await;
            handle.set_status(InstanceStatus::Error(launch_error(&handle, &message)));
            return Err(AppError::Instance(InstanceError::LegacyForge(message)));
        }

        let version_json = shared_dir.join(format!("versions/{}/{}.json", version, version));

        let manifest = VersionManifest::from_file(version_json)
            .map_err(|e| DownloadError::ParseJson(e.to_string()))?;
        let mut user = SettingsManager::read().get_user();

        // Recuperar los tokens desde el almacenamiento seguro. Sin esto los
        // campos #[serde(skip)] llegan vacíos tras cargar settings.cub y el
        // refresco de Microsoft nunca se ejecuta.
        if let Err(e) = user.load_tokens() {
            error!("No se pudieron cargar los tokens del usuario: {:?}", e);
            return Err(AppError::Auth(AuthError::SessionExpired(format!(
                "No se pudieron cargar los tokens: {}",
                e
            ))));
        }
        set_user_filter(&user);

        let legacy_assets = {
            let manifest = manifest.clone();
            let shared = shared_dir.clone();
            let instance = instance_dir.clone();
            tokio::task::spawn_blocking(move || legacyfix::prepare(&manifest, &shared, &instance))
                .await
                .map_err(|e| crate::core::CoreError::Other(e.to_string()))?
        };
        let legacy_assets = match legacy_assets {
            Ok(paths) => paths,
            Err(message) => {
                push_launcher_message(
                    &handle.uuid,
                    format!("Error preparando los assets legacy: {message}"),
                )
                .await;
                handle.set_status(InstanceStatus::Error(launch_error(&handle, &message)));
                return Err(AppError::Instance(InstanceError::LegacyAssets(message)));
            }
        };

        // Forge version.json may omit javaVersion; declared_java also checks
        // inheritsFrom. The manifest's value is bumped for Forge/NeoForge, but
        // only that: an inferred value is used as is.
        let overrides = handle.get_overrides().await;
        let java_version_req = match java_resolution::declared_java(&shared_dir, &manifest) {
            Some(major) => Some(java_resolution::bump_forge_java(&manifest.id_raw, major)),
            None => {
                let game_version = GameVersion::from_version_id(&manifest.id_raw);
                let inferred = aqua::infer_java_version(&game_version.mc_version);
                info!(
                    "No explicit java_version for {}; inferred Java {}",
                    manifest.id_raw, inferred
                );
                Some(inferred)
            }
        };
        let java_version_req = java_version_req.map(|major_version| JavaVersion {
            component: String::new(),
            major_version,
        });
        let (java_version, java_path) = if let Some(ref overrides) = overrides {
            if let Some(java_meta) = overrides.java_version {
                java_resolution::resolve_java_path(
                    &settings_m,
                    Some(&JavaVersion {
                        component: String::new(),
                        major_version: java_meta,
                    }),
                )
            } else {
                java_resolution::resolve_java_path(&settings_m, java_version_req.as_ref())
            }
        } else {
            java_resolution::resolve_java_path(&settings_m, java_version_req.as_ref())
        };

        if !java_path.exists() {
            handle.set_status(InstanceStatus::Error(launch_error(
                &handle,
                &InstanceError::JreNotFound(java_version.to_string()).to_string(),
            )));
            Err(AppError::Instance(InstanceError::JreNotFound(
                java_version.to_string(),
            )))?;
        }
        info!("Starting with {}", java_path.display());
        // Auto-refresh del token Microsoft — el lock de settings se toma y suelta rápido
        user = refresh_microsoft_token(user, false).await?;

        // Auto-refresh del token Yggdrasil
        user = refresh_yggdrasil_token(user).await?;

        // let min_mem = format!("{}G", settings_m.min_memory);
        // let max_mem = format!("{}G", settings_m.max_memory);

        let (max_mem, min_mem) =
            if let Some(ram_overrides) = overrides.as_ref().and_then(|o| o.memory) {
                let max_memf = format!("{}M", ram_overrides.max_mem);
                let min_memf = format!("{}M", ram_overrides.min_mem);
                (max_memf, min_memf)
            } else {
                let min_memf = format!("{}M", settings_m.min_memory);
                let max_memf = format!("{}M", settings_m.max_memory);
                (max_memf, min_memf)
            };

        // Datos que necesitamos mostrar en el log antes de mover los originales.
        let java_path_str = java_path.display().to_string();
        let min_mem_str = min_mem.clone();
        let max_mem_str = max_mem.clone();

        let mut builder = LaunchConfig::builder()
            .java_path(java_path)
            .username(user.username)
            .auth_uuid(user.uuid)
            .ram(min_mem, max_mem)
            .cracked(user.user_type == AccountType::Cracked);

        if let Some(path) = legacy_assets {
            builder = builder.game_assets(path);
        }

        if let Some(server) = server {
            let target = crate::services::server_status::resolve_target(&server).await;
            builder = builder
                .quick_play(launchwerk::QuickPlay::Multiplayer(server.authority()))
                .legacy_server(target.host, target.port);
        }

        let mut extra_jvm_args: Vec<String> = Vec::new();

        match user.user_type {
            AccountType::Microsoft => {
                builder = builder.access_token(user.access_token).user_type("msa");
            }
            AccountType::Yggdrasil => {
                builder = builder.access_token(user.access_token).user_type("mojang");

                // Download authlib-injector and fetch metadata for prefetch
                if let Some(ref server_url) = user.yggdrasil_server_url {
                    match yggdrasil::download_authlib_injector(&shared_dir).await {
                        Ok(jar_path) => {
                            // Fetch metadata and base64 encode for prefetch
                            match YggdrasilAuth::new() {
                                Ok(ygg_auth) => match ygg_auth.resolve_api_url(server_url).await {
                                    Ok(api_root) => {
                                        match yggdrasil::fetch_metadata_prefetch(&api_root).await {
                                            Ok(metadata_b64) => {
                                                let agent_arg = format!(
                                                    "-javaagent:{}={}",
                                                    jar_path.display(),
                                                    api_root
                                                );
                                                builder = builder
                                                    .authlib_injector_path(jar_path)
                                                    .yggdrasil_metadata_b64(metadata_b64);
                                                extra_jvm_args.push(agent_arg);
                                            }
                                            Err(e) => {
                                                warn!(
                                                    "Failed to fetch Yggdrasil metadata for prefetch: {}. Launching without prefetch.",
                                                    e
                                                );
                                                let agent_arg = format!(
                                                    "-javaagent:{}={}",
                                                    jar_path.display(),
                                                    api_root
                                                );
                                                builder = builder.authlib_injector_path(jar_path);
                                                extra_jvm_args.push(agent_arg);
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        warn!(
                                            "Failed to resolve Yggdrasil server URL: {}. Launching without authlib-injector.",
                                            e
                                        );
                                    }
                                },
                                Err(e) => {
                                    warn!(
                                        "Failed to create Yggdrasil HTTP client: {}. Launching without authlib-injector.",
                                        e
                                    );
                                }
                            }
                        }
                        Err(e) => {
                            warn!(
                                "Failed to download authlib-injector: {}. Launching without it.",
                                e
                            );
                        }
                    }
                }
            }
            AccountType::Cracked => {}
        }

        for (k, v) in &settings_m.env_vars {
            if !k.is_empty() {
                builder = builder.env(k.as_str(), v);
            }
        }

        let parsed_jvm_args: Vec<String> = settings_m
            .jvm_args
            .split_whitespace()
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        extra_jvm_args.extend(parsed_jvm_args);

        // Argumentos JVM propios de la instancia (estilo MultiMC/Prism).
        if let Some(instance_jvm_args) = overrides.as_ref().and_then(|o| o.jvm_args.as_ref()) {
            extra_jvm_args.extend(
                instance_jvm_args
                    .iter()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(String::from),
            );
        }

        if crate::services::legacyforge::needs_certificate_override(&version)
            && !extra_jvm_args
                .iter()
                .any(|arg| arg.starts_with("-Dfml.ignoreInvalidMinecraftCertificates="))
        {
            extra_jvm_args.push(crate::services::legacyforge::LEGACY_CERTIFICATE_FLAG.into());
        }

        builder = builder.extra_jvm_args(extra_jvm_args);

        let instance_name = name.clone();
        let instance_version = version.clone();
        push_launcher_message(
            &handle.uuid,
            format!(
                "Iniciando instancia \"{}\" ({})",
                instance_name, instance_version
            ),
        )
        .await;
        push_launcher_message(
            &handle.uuid,
            format!("Java: {} (versión {})", java_path_str, java_version),
        )
        .await;
        push_launcher_message(
            &handle.uuid,
            format!("Memoria: {} / {}", min_mem_str, max_mem_str),
        )
        .await;

        let mut options = builder.build();
        let jar_config = handle.get_minecraft_jar().await;
        if jar_config.is_active() {
            let jar_manifest = manifest.clone();
            let jar_shared = shared_dir.clone();
            let jar_instance = instance_dir.clone();
            let jar_options = options.clone();
            let jar_guard = handle.try_lock_files();
            let jar_shared_guard = shared_guard.clone();
            let result = tokio::task::spawn_blocking(move || {
                let _shared_guard = jar_shared_guard;
                // Keep filesystem admission even if launch is cancelled while patching.
                let _jar_guard = jar_guard?;
                let original = zellkern::CommandBuilder::new(
                    &jar_manifest,
                    &jar_shared,
                    &jar_instance,
                    &jar_options,
                )
                .original_minecraft_jar()
                .map_err(|e| e.to_string())?;
                crate::services::minecraft_jar::prepare(&jar_instance, &original, &jar_config)
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|result| result);
            match result {
                Ok(path) => options.minecraft_jar = path,
                Err(message) => {
                    push_launcher_message(
                        &handle.uuid,
                        format!("Error preparando minecraft.jar: {message}"),
                    )
                    .await;
                    handle.set_status(InstanceStatus::Error(launch_error(&handle, &message)));
                    return Err(AppError::Instance(InstanceError::MinecraftJar(message)));
                }
            }
        }

        // Auto-aplicar el perfil global de options.txt antes de lanzar. Un fallo
        // aquí no impide el arranque del juego: se avisa y se continúa.
        if handle.get_auto_apply_options().await
            && let Some(profile_id) = handle.get_options_profile_id().await
        {
            match crate::services::options_profiles::get(profile_id.as_ref()) {
                Some(profile) => {
                    let opt_instance = instance_dir.clone();
                    let opt_key = handle.uuid.to_string();
                    let opt_backup_root = crate::services::options_profiles::backup_root();
                    let opt_guard = handle.try_lock_files();
                    let result = tokio::task::spawn_blocking(move || {
                        let _guard = opt_guard.map_err(crate::core::CoreError::Other)?;
                        crate::services::options_profiles::apply_to_instance(
                            &opt_instance,
                            &opt_key,
                            &profile.content,
                            crate::services::options_profiles::BackupMode::Rolling,
                            &opt_backup_root,
                        )
                    })
                    .await;
                    match result {
                        Ok(Ok(outcome)) => {
                            if outcome.changed {
                                info!("options.txt auto-aplicado desde el perfil {}", profile_id);
                            }
                        }
                        Ok(Err(e)) => {
                            warn!("No se pudo auto-aplicar options.txt: {}", e);
                            push_launcher_message(
                                &handle.uuid,
                                format!("No se pudo aplicar el perfil de options.txt: {e}"),
                            )
                            .await;
                        }
                        Err(e) => {
                            warn!("Tarea de auto-apply de options.txt falló: {}", e);
                        }
                    }
                }
                None => {
                    warn!(
                        "Perfil de options.txt {} no encontrado, se omite el auto-apply",
                        profile_id
                    );
                }
            }
        }

        let app_handle = self
            .app_handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        // A shortcut launched while the launcher is already open must not hide it,
        // but a cold shortcut start leaves the main window hidden from the start.
        let hidden_main = app_handle
            .as_ref()
            .and_then(|app| app.get_webview_window("main"))
            .and_then(|window| window.is_visible().ok())
            .map(|visible| !visible)
            .unwrap_or(true);
        let hide_on_launch = hide_on_launch || (headless && hidden_main);

        // Resolve the root per launch, after storage admission, rather than
        // retaining the directory that was active when the launcher started.
        let legacy_hide_delay = legacy_readiness_delay(
            &manifest.id_raw,
            manifest.inherits_from.as_deref(),
            hide_on_launch,
        );
        let lw = Arc::new(Launchwerk::new(shared_dir));
        let lw_handle = lw.prepare(manifest, options, instance_dir);
        handle.update_last_played().await;

        let session = LaunchSession::new(
            app_handle.clone(),
            hide_on_launch,
            headless,
            headless && hidden_main,
        );
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        // Se activa cuando el cliente registra su cierre normal (`Stopping!`).
        // Un apagado lento puede disparar el watchdog de Minecraft y terminar el
        // proceso con un código distinto de cero: eso no es un crash.
        let clean_shutdown = Arc::new(AtomicBool::new(false));
        // Subscribe before spawning Java: the first messages can arrive immediately.
        let io_task = spawn_io_forwarding(
            app_handle.clone(),
            handle.uuid.clone(),
            lw_handle.subscribe_stdout(),
            lw_handle.subscribe_stderr(),
            hide_on_launch.then_some(ready_tx),
            clean_shutdown.clone(),
        );

        match lw_handle.launch().await {
            Ok(_) => {
                // Start the grace period only after Java was successfully spawned.
                let legacy_hide_deadline =
                    legacy_hide_delay.map(|delay| tokio::time::Instant::now() + delay);
                info!("Handle {} lanzado", lw_handle.id().to_string());
                let (kill_tx, mut kill_rx) = tokio::sync::oneshot::channel::<()>();
                let kill_requested = register_kill_sender(&handle.uuid, kill_tx);
                handle.begin_play_session();
                handle.set_status(InstanceStatus::Started);

                let loader = handle.to_dto().await.loader;
                let (modpack_name, modpack_icon) =
                    match crate::services::modpack::read_state(&handle.get_instance_dir().await)
                        .await
                    {
                        Ok(Some(pack)) => (
                            Some(pack.name.clone()),
                            crate::services::modpack::resolve_icon_url(&pack).await,
                        ),
                        _ => (None, None),
                    };
                discord_presence::on_instance_start(
                    instance_name.to_string(),
                    instance_version.to_string(),
                    loader.into_owned(),
                    modpack_name,
                    modpack_icon,
                )
                .await;

                if app_handle.is_some() {
                    let id = handle.uuid.clone();
                    if settings_m.open_console_on_launch && !headless {
                        spawn_open_log_window(
                            app_handle.clone(),
                            id.to_string(),
                            instance_name.to_string(),
                        );
                    }
                    push_launcher_message(&id, "Proceso iniciado").await;
                }

                let uuid = handle.uuid.clone();
                // Desde aquí cuentan los crashes de esta sesión: uno anterior
                // ya no explica la próxima muerte del proceso. También queda
                // anotado el arranque por si muere antes de crear la sesión.
                clear_crash_runs(&uuid);
                handle.mark_launch().await;
                let h = handle.clone();
                let inst_name = instance_name.clone();
                let app_for_show = app_handle.clone();
                tokio::spawn(async move {
                    let _shared_guard = shared_guard;
                    let readiness = wait_for_game_readiness(ready_rx, legacy_hide_deadline);
                    tokio::pin!(readiness);
                    let mut ready_seen = false;
                    let result = loop {
                        tokio::select! {
                            biased;
                            Ok(()) = &mut kill_rx => {
                                info!("Kill signal received for {}", uuid);
                                if let Err(e) = lw_handle.kill().await {
                                    warn!("Error al matar proceso {}: {:?}", uuid, e);
                                }
                                break lw_handle.wait().await;
                            }
                            result = lw_handle.wait() => {
                                info!("Instance {} exited: {:?}", uuid, result);
                                break result;
                            }
                            _ = &mut readiness, if hide_on_launch && !ready_seen => {
                                ready_seen = true;
                                session.game_ready();
                            }
                        }
                    };
                    session.process_exited();
                    unregister_kill_sender(&uuid);
                    // Release the manager's strong reference and drain the last logs.
                    // Otherwise its broadcast senders (and forwarding tasks) live forever.
                    lw.remove(lw_handle.id());
                    drop(lw_handle);
                    // Persist the final state before the recreated UI can read it.
                    h.end_play_session().await;
                    h.set_status(InstanceStatus::Off);
                    emit(AppEvent::InstanceStatusChanged {
                        id: uuid.to_compact_string(),
                        status: InstanceStatus::Off,
                    });
                    // Reopen immediately: log draining can take up to two seconds and
                    // must not delay the launcher. Crash detection still waits for the
                    // logs below, so `clean_shutdown` is observed before deciding.
                    session.request_restore();
                    finish_io_forwarding(io_task).await;
                    push_launcher_message(&uuid, format!("El proceso terminó: {:?}", result)).await;

                    let crashed = is_unexpected_exit(
                        result,
                        kill_requested.load(Ordering::Acquire),
                        clean_shutdown.load(Ordering::Acquire),
                    );
                    if crashed {
                        let code = result.unwrap_or(-1);
                        push_launcher_message(&uuid, format!("Crash detectado (código {})", code))
                            .await;
                        save_crash_log_snapshot(&uuid, result).await;
                        emit(AppEvent::InstanceCrashed {
                            id: uuid.to_compact_string(),
                            name: inst_name.to_compact_string(),
                            exit_code: result,
                            reason: Some(CompactString::new(format!(
                                "El proceso terminó con código {}",
                                code
                            ))),
                        });
                        if let Some(app) = app_for_show
                            && let Err(err) = open_crash_log_window_for_instance(
                                app,
                                uuid.to_string(),
                                inst_name.to_string(),
                            )
                            .await
                        {
                            warn!("No se pudo abrir ventana de logs: {err}");
                        }
                    }

                    discord_presence::on_instance_stop(&inst_name).await;
                    remove_log_ring(&uuid);
                    drop(session);
                });
            }
            Err(e) => {
                session.keep_main_window();
                lw.remove(lw_handle.id());
                drop(lw_handle);
                finish_io_forwarding(io_task).await;
                let msg = e.to_string();
                error!("{}", msg);
                push_launcher_message(&handle.uuid, format!("Error al iniciar: {}", msg)).await;
                handle.set_status(InstanceStatus::Error(launch_error(&handle, &msg)));
                return Err(AppError::CoreError(crate::core::CoreError::Other(msg)));
            }
        }
        Ok(())
    }
}

/// Marca el mensaje con la hora del arranque: el diagnóstico solo lo cuenta
/// como error actual, no como un estado de error de días atrás.
fn launch_error(handle: &InstanceHandle, message: &str) -> String {
    format!("[launch {}] {message}", handle.last_launch_ms_sync())
}

fn spawn_open_log_window(
    app: Option<tauri::AppHandle>,
    instance_id: String,
    instance_name: String,
) {
    if let Some(app) = app {
        tokio::spawn(async move {
            if let Err(err) = open_log_window_for_instance(app, instance_id, instance_name).await {
                warn!("No se pudo abrir ventana de logs: {}", err);
            }
        });
    }
}
