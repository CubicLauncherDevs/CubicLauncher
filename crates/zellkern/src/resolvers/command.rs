use std::collections::HashMap;
use std::path::Path;

use log::{debug, info};
use uuid::Uuid;

use crate::Error;
use crate::launch_config::LaunchConfig;
use crate::manifest::{Argument, ArgumentValue, VersionManifest};
use crate::resolvers::ClasspathResolver;
use crate::resolvers::natives::natives_subdir_for_id;

pub struct CommandBuilder<'a> {
    manifest: &'a VersionManifest,
    shared_dir: &'a Path,
    instance_dir: &'a Path,
    config: &'a LaunchConfig,
}

impl<'a> CommandBuilder<'a> {
    pub fn new(
        manifest: &'a VersionManifest,
        shared_dir: &'a Path,
        instance_dir: &'a Path,
        config: &'a LaunchConfig,
    ) -> Self {
        Self {
            manifest,
            shared_dir,
            instance_dir,
            config,
        }
    }

    fn resolve_manifest(&self) -> Result<(VersionManifest, String), Error> {
        VersionManifest::resolve_chain(self.manifest, self.shared_dir)
    }

    /// Resolve the same client JAR that the launch classpath would normally use.
    pub fn original_minecraft_jar(&self) -> Result<std::path::PathBuf, Error> {
        let (manifest, base_id) = self.resolve_manifest()?;
        Self::verify_jar_override_support(&manifest)?;
        Ok(
            ClasspathResolver::new(&manifest, &base_id, &self.shared_dir.join("libraries"))
                .minecraft_jar_path(),
        )
    }

    fn verify_jar_override_support(manifest: &VersionManifest) -> Result<(), Error> {
        // ModLauncher builds its own module/client paths and can ignore -cp.
        // Do not silently launch the original client when an override was requested.
        if manifest.libraries.as_ref().is_some_and(|libraries| {
            libraries.iter().any(|lib| {
                lib.name.starts_with("cpw.mods:modlauncher:")
                    || lib.name.starts_with("cpw.mods:bootstraplauncher:")
            })
        }) {
            return Err(Error::VersionLoad(
                "Minecraft.jar personalizado no es compatible con Forge/NeoForge ModLauncher. Restaura el JAR original y desactiva los mods de JAR para iniciar esta versión.".into(),
            ));
        }
        Ok(())
    }

    pub fn verify_requirements(
        &self,
        final_manifest: &VersionManifest,
        base_id: &str,
    ) -> Result<(), Error> {
        let java_path = &self.config.java_path;
        if !java_path.exists() {
            return Err(Error::JavaNotFound(format!(
                "Java binary not found: {}",
                java_path.display()
            )));
        }
        if !Self::is_executable(java_path) {
            return Err(Error::JavaNotFound(format!(
                "Java binary not executable: {}",
                java_path.display()
            )));
        }

        let version_jar =
            ClasspathResolver::new(final_manifest, base_id, &self.shared_dir.join("libraries"))
                .with_minecraft_jar(self.config.minecraft_jar.as_deref())
                .minecraft_jar_path();
        if !version_jar.is_file() {
            return Err(Error::MissingFile(format!(
                "Version JAR not found: {}",
                version_jar.display()
            )));
        }

        if !self.instance_dir.exists() {
            return Err(Error::MissingFile(format!(
                "Instance directory does not exist: {}",
                self.instance_dir.display()
            )));
        }

        let sub = natives_subdir_for_id(base_id);
        let natives_dir = self.shared_dir.join("natives").join(base_id).join(sub);
        if !natives_dir.exists() {
            std::fs::create_dir_all(&natives_dir)?;
        }

        Ok(())
    }

    #[cfg(unix)]
    fn is_executable(path: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }

    #[cfg(windows)]
    fn is_executable(path: &Path) -> bool {
        path.exists() && path.extension().is_some_and(|ext| ext == "exe")
    }

    pub fn build(&self) -> Result<Vec<String>, Error> {
        let (final_manifest, base_id) = self.resolve_manifest()?;
        if self.config.minecraft_jar.is_some() {
            Self::verify_jar_override_support(&final_manifest)?;
        }

        debug!(
            "CommandBuilder: resolved manifest id='{}', inherits_from='{:?}', base_id='{}'",
            final_manifest.id_raw, final_manifest.inherits_from, base_id
        );

        let lib_dir = self.shared_dir.join("libraries");
        let assets_dir = self.shared_dir.join("assets");
        let sub = natives_subdir_for_id(&base_id);
        let natives_dir = self.shared_dir.join("natives").join(&base_id).join(sub);
        let natives_base = self.shared_dir.join("natives").join(&base_id);

        debug!(
            "CommandBuilder: lib_dir={}, assets_dir={}, natives_dir={}",
            lib_dir.display(),
            assets_dir.display(),
            natives_dir.display()
        );

        let classpath = ClasspathResolver::new(&final_manifest, &base_id, &lib_dir)
            .with_minecraft_jar(self.config.minecraft_jar.as_deref())
            .build();
        if classpath.is_empty() {
            return Err(Error::EmptyClasspath);
        }
        self.verify_requirements(&final_manifest, &base_id)?;

        let main_class = final_manifest
            .main_class
            .as_ref()
            .ok_or(Error::MainClassNotFound)?
            .clone();
        debug!("CommandBuilder: main_class='{main_class}'");

        let uuid = self
            .config
            .auth_uuid
            .as_deref()
            .filter(|value| {
                !self.config.cracked || Uuid::try_parse(value).is_ok_and(|uuid| !uuid.is_nil())
            })
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if self.config.cracked {
                    crate::offline_uuid(&self.config.username).to_string()
                } else {
                    Uuid::new_v4().to_string()
                }
            });
        let game_assets = self
            .config
            .game_assets
            .clone()
            .unwrap_or_else(|| assets_dir.clone());
        let vars = self.build_vars(
            &assets_dir,
            &game_assets,
            &natives_base,
            &uuid,
            &classpath,
            &final_manifest,
        );

        let mut cmd: Vec<String> = Vec::new();
        let java = self.config.java_path.to_string_lossy().to_string();
        debug!("CommandBuilder: java_path='{java}'");
        cmd.push(java);

        self.add_jvm_flags(&mut cmd, &natives_dir, &vars, &final_manifest);
        cmd.push("-cp".to_string());
        cmd.push(classpath.clone());
        debug!("CommandBuilder: -cp length={} chars", classpath.len());
        cmd.push(main_class.clone());

        self.add_game_args(&mut cmd, &vars, &final_manifest);
        self.add_default_game_args(&mut cmd, &game_assets, &final_manifest);

        if main_class == "net.minecraft.launchwrapper.Launch"
            && !cmd.iter().any(|a| a == "--tweakClass")
        {
            let loader = crate::Loader::from_version_id(&final_manifest.id_raw);
            // FML for 1.3-1.5 relaunches from the patched client JAR and does
            // not expose an FMLTweaker class on LaunchWrapper.
            if !crate::is_pre_1_6(&final_manifest.id_raw) {
                match loader {
                    crate::Loader::Forge(_) | crate::Loader::NeoForge(_) => {
                        debug!(
                            "Injecting --tweakClass cpw.mods.fml.relauncher.FMLTweaker for legacy Forge"
                        );
                        cmd.push("--tweakClass".into());
                        cmd.push("cpw.mods.fml.relauncher.FMLTweaker".into());
                    }
                    _ => {}
                }
            }
        }

        self.cleanup_unresolved(&mut cmd);
        self.add_optional_args(&mut cmd, &final_manifest);

        debug!("CommandBuilder: {} total args", cmd.len());
        Ok(cmd)
    }

    fn add_jvm_flags(
        &self,
        cmd: &mut Vec<String>,
        natives_dir: &Path,
        vars: &HashMap<String, String>,
        manifest: &VersionManifest,
    ) {
        debug!("JVM flags: java.library.path={}", natives_dir.display());
        cmd.push(format!("-Djava.library.path={}", natives_dir.display()));
        cmd.push("-Dminecraft.launcher.brand=CubicLauncher".to_string());
        cmd.push("-Dminecraft.launcher.version=2.0".to_string());

        if self.config.cracked {
            info!("Offline (cracked) mode enabled");
            cmd.push("-Dminecraft.api.env=custom".to_string());
            for host in &["auth.host", "account.host", "session.host", "services.host"] {
                cmd.push(format!("-Dminecraft.api.{}=https://invalid.invalid", host));
            }
        } else if let Some(jar_path) = &self.config.authlib_injector_path {
            info!("Authlib-injector mode enabled, jar: {}", jar_path.display());
            // Prefetch metadata
            if let Some(metadata) = &self.config.yggdrasil_metadata_b64 {
                cmd.push(format!(
                    "-Dauthlibinjector.yggdrasil.prefetched={}",
                    metadata
                ));
            }
        }

        cmd.push(format!("-Xms{}", self.config.min_ram));
        cmd.push(format!("-Xmx{}", self.config.max_ram));

        let features = self.config.active_features();
        let user_selects_gc = self
            .config
            .extra_jvm_args
            .iter()
            .any(|arg| is_gc_selection_flag(arg));
        if let Some(args) = manifest.arguments.as_ref() {
            if let Some(jvm) = &args.jvm {
                self.append_manifest_jvm_args(cmd, jvm, vars, &features, true, user_selects_gc);
            }
            // 26.2+ separates launcher-safe defaults from the version's JVM
            // args. Add them, but never let them override the launcher's heap
            // or select a second garbage collector.
            if let Some(defaults) = &args.default_user_jvm {
                let skip_gc = user_selects_gc || cmd.iter().any(|arg| is_gc_selection_flag(arg));
                self.append_manifest_jvm_args(cmd, defaults, vars, &features, false, skip_gc);
            }
        }

        if !self.config.extra_jvm_args.is_empty() {
            debug!("extra_jvm_args ({}):", self.config.extra_jvm_args.len());
            for arg in &self.config.extra_jvm_args {
                debug!("  extra: {arg}");
                cmd.push(arg.clone());
            }
        }
    }

    fn append_manifest_jvm_args(
        &self,
        cmd: &mut Vec<String>,
        args: &[Argument],
        vars: &HashMap<String, String>,
        features: &HashMap<String, bool>,
        skip_classpath: bool,
        skip_gc: bool,
    ) {
        let mut skip_next_cp_value = false;
        for arg in args {
            let tokens = arg.get_if_applies_with(features);
            if tokens.is_empty() {
                continue;
            }
            if skip_classpath && tokens[0] == "-cp" {
                skip_next_cp_value = true;
                continue;
            }
            if skip_next_cp_value {
                skip_next_cp_value = false;
                continue;
            }
            if skip_classpath && tokens.iter().any(|t| t.contains("${classpath}")) {
                continue;
            }
            for token in tokens {
                if skip_gc && is_gc_selection_flag(&token) {
                    debug!("Ignoring manifest GC flag: {token}");
                    continue;
                }
                // Requires JDK 24+; manifests include it even when the selected
                // runtime is older, which makes the JVM refuse to start.
                if token.contains("UseCompactObjectHeaders") {
                    debug!("Ignoring unsupported manifest flag: {token}");
                    continue;
                }
                // El launcher controla la RAM; los defaults no pueden pisarla.
                if !skip_classpath && is_heap_flag(&token) {
                    debug!("Ignoring default-user-jvm heap flag: {token}");
                    continue;
                }
                let resolved = replace_vars(&token, vars);
                if skip_classpath && resolved.contains("${classpath}") {
                    continue;
                }
                cmd.push(resolved);
            }
        }
    }

    fn add_game_args(
        &self,
        cmd: &mut Vec<String>,
        vars: &HashMap<String, String>,
        manifest: &VersionManifest,
    ) {
        // Quick Play is supplied by the launcher. Remove manifest flag/value
        // pairs together so unresolved placeholders cannot shadow our target.
        let mut skip_value = false;
        let mut append = |token: &str| {
            if skip_value {
                skip_value = false;
                return;
            }
            if token.starts_with("--quickPlay") {
                skip_value = !token.contains('=');
                return;
            }
            if !self.should_skip_arg(token) {
                cmd.push(replace_vars(token, vars));
            }
        };
        if let Some(args) = manifest.arguments.as_ref().and_then(|a| a.game.as_ref()) {
            let features = self.config.active_features();
            for arg in args {
                for s in arg.get_if_applies_with(&features) {
                    append(&s);
                }
            }
            return;
        }
        if let Some(legacy) = &manifest.minecraft_arguments {
            for token in legacy.split_whitespace() {
                append(token);
            }
        }
    }

    fn should_skip_arg(&self, arg: &str) -> bool {
        const DEMO_ARGS: &[&str] = &["--demo"];
        const QP_ARGS: &[&str] = &[
            "--quickPlaySingleplayer",
            "--quickPlayMultiplayer",
            "--quickPlayRealms",
            "--quickPlayPath",
        ];
        if DEMO_ARGS.contains(&arg) && !self.config.demo_mode {
            return true;
        }
        if QP_ARGS.contains(&arg) && self.config.quick_play.is_none() {
            return true;
        }
        false
    }

    fn add_default_game_args(
        &self,
        cmd: &mut Vec<String>,
        game_assets: &Path,
        manifest: &VersionManifest,
    ) {
        // Legacy manifests already carry every argument their client parses;
        // newer flags such as --assetIndex or --width are simply ignored there.
        if manifest.minecraft_arguments.is_some() {
            return;
        }
        let defaults: Vec<(&str, String)> = vec![
            ("--width", self.config.width.to_string()),
            ("--height", self.config.height.to_string()),
            ("--username", self.config.username.clone()),
            ("--version", manifest.id_raw.clone()),
            ("--assetsDir", game_assets.display().to_string()),
            (
                "--assetIndex",
                manifest
                    .asset_index
                    .as_ref()
                    .map(|a| a.id.clone())
                    .unwrap_or_default(),
            ),
            ("--gameDir", self.instance_dir.display().to_string()),
            (
                "--accessToken",
                self.config
                    .access_token
                    .clone()
                    .unwrap_or_else(|| "0".to_string()),
            ),
            (
                "--userType",
                self.config
                    .user_type
                    .clone()
                    .unwrap_or_else(|| "legacy".to_string()),
            ),
        ];

        for (flag, val) in defaults {
            if !cmd.contains(&flag.to_string()) && !val.is_empty() {
                cmd.push(flag.to_string());
                cmd.push(val);
            }
        }
    }

    fn add_optional_args(&self, cmd: &mut Vec<String>, manifest: &VersionManifest) {
        if self.config.demo_mode && !cmd.contains(&"--demo".to_string()) {
            cmd.push("--demo".to_string());
        }
        if let Some(qp) = &self.config.quick_play {
            if matches!(qp, crate::QuickPlay::Multiplayer(_))
                && !supports_multiplayer_quick_play(manifest)
            {
                if let Some((host, port)) = &self.config.legacy_server {
                    cmd.extend([
                        "--server".into(),
                        host.clone(),
                        "--port".into(),
                        port.to_string(),
                    ]);
                }
                return;
            }
            let (flag, value) = match qp {
                crate::QuickPlay::Singleplayer(v) => ("--quickPlaySingleplayer", v),
                crate::QuickPlay::Multiplayer(v) => ("--quickPlayMultiplayer", v),
                crate::QuickPlay::Realms(v) => ("--quickPlayRealms", v),
            };
            if !cmd.contains(&flag.to_string()) {
                cmd.push(flag.to_string());
                cmd.push(value.clone());
            }
        }
    }

    fn build_vars(
        &self,
        assets_dir: &Path,
        game_assets: &Path,
        natives_base: &Path,
        uuid: &str,
        classpath: &str,
        manifest: &VersionManifest,
    ) -> HashMap<String, String> {
        let mut vars = HashMap::new();
        vars.insert("auth_player_name".into(), self.config.username.clone());
        vars.insert("version_name".into(), manifest.id_raw.clone());
        vars.insert(
            "game_directory".into(),
            self.instance_dir.display().to_string(),
        );
        vars.insert("assets_root".into(), assets_dir.display().to_string());
        vars.insert(
            "assets_index_name".into(),
            manifest
                .asset_index
                .as_ref()
                .map(|a| a.id.clone())
                .unwrap_or_default(),
        );
        vars.insert("auth_uuid".into(), uuid.to_string());
        vars.insert(
            "auth_access_token".into(),
            self.config
                .access_token
                .clone()
                .unwrap_or_else(|| "0".into()),
        );
        vars.insert(
            "user_type".into(),
            self.config
                .user_type
                .clone()
                .unwrap_or_else(|| "legacy".into()),
        );
        vars.insert("user_properties".into(), "{}".into());
        vars.insert("version_type".into(), "release".into());
        vars.insert(
            "natives_directory".into(),
            natives_base.display().to_string(),
        );
        vars.insert(
            "library_directory".into(),
            self.shared_dir.join("libraries").display().to_string(),
        );
        vars.insert("classpath".into(), classpath.to_string());
        vars.insert("game_assets".into(), game_assets.display().to_string());
        vars.insert(
            "auth_session".into(),
            format!(
                "token:{}:{}",
                self.config.access_token.as_deref().unwrap_or("0"),
                uuid
            ),
        );

        #[cfg(windows)]
        vars.insert("classpath_separator".into(), ";".into());
        #[cfg(not(windows))]
        vars.insert("classpath_separator".into(), ":".into());

        vars
    }

    fn cleanup_unresolved(&self, cmd: &mut Vec<String>) {
        let mut remove: Vec<usize> = Vec::new();
        for (i, arg) in cmd.iter().enumerate() {
            if arg.contains("${") {
                remove.push(i);
                if i > 0 && cmd[i - 1].starts_with("--") && !cmd[i - 1].contains("${") {
                    remove.push(i - 1);
                }
            }
        }
        remove.sort_unstable();
        remove.dedup();
        remove.reverse();
        for idx in remove {
            info!("Removing unresolved placeholder: {}", cmd[idx]);
            cmd.remove(idx);
        }
    }
}

fn supports_multiplayer_quick_play(manifest: &VersionManifest) -> bool {
    manifest
        .arguments
        .as_ref()
        .and_then(|a| a.game.as_ref())
        .is_some_and(|args| {
            args.iter().any(|arg| match arg {
                Argument::Plain(s) => s == "--quickPlayMultiplayer",
                Argument::WithRule { value, .. } => match value {
                    ArgumentValue::Single(s) => s == "--quickPlayMultiplayer",
                    ArgumentValue::Many(values) => {
                        values.iter().any(|s| s == "--quickPlayMultiplayer")
                    }
                },
            })
        })
}

fn is_heap_flag(token: &str) -> bool {
    token.starts_with("-Xms") || token.starts_with("-Xmx")
}

fn is_gc_selection_flag(token: &str) -> bool {
    token
        .strip_prefix("-XX:+")
        .or_else(|| token.strip_prefix("-XX:-"))
        .is_some_and(|name| name.starts_with("Use") && name.ends_with("GC"))
}

fn replace_vars(s: &str, vars: &HashMap<String, String>) -> String {
    let mut out = s.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out.replace("${launcher_name}", "CubicLauncher")
        .replace("${launcher_version}", "2.0")
}

#[cfg(test)]
#[path = "../tests/resolvers/command.rs"]
mod server_launch_tests;
