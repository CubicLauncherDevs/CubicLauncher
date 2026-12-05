use std::collections::HashMap;
use std::path::{Path, PathBuf};

use log::{debug, warn};

use crate::{Loader, VersionManifest};

pub struct ClasspathResolver<'a> {
    manifest: &'a VersionManifest,
    base_id: &'a str,
    lib_dir: PathBuf,
    minecraft_jar: Option<PathBuf>,
}

impl<'a> ClasspathResolver<'a> {
    pub fn new(manifest: &'a VersionManifest, base_id: &'a str, lib_dir: &Path) -> Self {
        Self {
            manifest,
            base_id,
            lib_dir: lib_dir.to_path_buf(),
            minecraft_jar: None,
        }
    }

    pub fn build(&self) -> String {
        debug!(
            "Building classpath for version '{}' (base_id={})",
            self.manifest.id_raw, self.base_id
        );
        let mut paths: Vec<String> = Vec::new();
        let mut seen: HashMap<String, String> = HashMap::new();

        self.collect_libraries(&mut paths, &mut seen);
        self.add_version_jars(&mut paths);

        debug!(
            "Classpath: {} entries, {} bytes total",
            paths.len(),
            paths.iter().map(|s| s.len()).sum::<usize>() + paths.len().saturating_sub(1) // separators
        );

        #[cfg(target_os = "windows")]
        return paths.join(";");
        #[cfg(not(target_os = "windows"))]
        return paths.join(":");
    }

    pub fn with_minecraft_jar(mut self, path: Option<&Path>) -> Self {
        self.minecraft_jar = path.map(Path::to_path_buf);
        self
    }

    pub fn minecraft_jar_path(&self) -> PathBuf {
        if let Some(path) = &self.minecraft_jar {
            return path.clone();
        }
        let versions = self
            .lib_dir
            .parent()
            .unwrap_or(Path::new("."))
            .join("versions");
        if matches!(
            Loader::from_version_id(&self.manifest.id_raw),
            Loader::Forge(_) | Loader::NeoForge(_)
        ) {
            let patched = versions
                .join(&self.manifest.id_raw)
                .join(format!("{}.jar", self.manifest.id_raw));
            if patched.exists() {
                return patched;
            }
        }
        versions
            .join(self.base_id)
            .join(format!("{}.jar", self.base_id))
    }

    fn collect_libraries(&self, paths: &mut Vec<String>, seen: &mut HashMap<String, String>) {
        let libs = match &self.manifest.libraries {
            Some(libs) => libs,
            None => return,
        };

        for lib in libs {
            if !lib.should_include() {
                continue;
            }
            if lib.is_native() {
                debug!("Skipping native JAR: {}", lib.name);
                continue;
            }
            if !lib.is_correct_arch() {
                debug!("Skipping library for another architecture: {}", lib.name);
                continue;
            }
            // El clasificador es parte de la coordenada Maven: `oshi-core:6.6.5`
            // y `oshi-core:6.6.5:macos` conviven. Deducir el archivo del nombre
            // los fundiría en `oshi-core-6.6.5.jar`.
            let rel_path = lib
                .downloads
                .as_ref()
                .and_then(|downloads| downloads.artifact.as_ref())
                .map_or_else(|| lib.get_path(), |artifact| PathBuf::from(&artifact.path));

            let full_path = self.lib_dir.join(&rel_path);

            if !full_path.exists() {
                warn!("Library not found: {}", full_path.display());
                continue;
            }

            let path_str = full_path.to_string_lossy().to_string();
            let key = maven_key(&lib.name);

            if let Some(existing) = seen.get(&key) {
                debug!("Conflict resolved (last wins): {key}");
                paths.retain(|p| p != existing);
                paths.push(path_str.clone());
                seen.insert(key, path_str);
            } else {
                debug!("  cp[{}] {} -> {}", paths.len(), lib.name, path_str);
                seen.insert(key, path_str.clone());
                paths.push(path_str);
            }
        }
    }

    fn add_version_jars(&self, paths: &mut Vec<String>) {
        let loader = Loader::from_version_id(&self.manifest.id_raw);
        debug!("add_version_jars: detected loader={:?}", loader);
        if matches!(loader, Loader::Forge(_) | Loader::NeoForge(_)) {
            if let Some(forge_jar) = self.find_forge_universal() {
                debug!("  Forge universal jar found: {}", forge_jar.display());
                self.push_if_exists(paths, &forge_jar);
            } else {
                warn!("  Forge universal jar NOT found in libraries");
            }
        }
        self.push_if_exists(paths, &self.minecraft_jar_path());
    }

    fn push_if_exists(&self, paths: &mut Vec<String>, p: &Path) {
        if p.exists() {
            let s = p.to_string_lossy().to_string();
            if !paths.contains(&s) {
                debug!("Adding JAR: {s}");
                paths.push(s);
            }
        } else {
            debug!("Version JAR not found: {}", p.display());
        }
    }

    fn find_forge_universal(&self) -> Option<PathBuf> {
        let libs = self.manifest.libraries.as_ref()?;
        for lib in libs {
            let name = &lib.name;
            if name.contains("net.minecraftforge:forge:")
                || name.contains("net.minecraftforge:minecraftforge:")
            {
                debug!("  Searching for forge jar in library: {name}");
                let parts: Vec<&str> = name.splitn(4, ':').collect();
                if parts.len() < 3 {
                    continue;
                }
                let group_path = parts[0].replace('.', "/");
                let artifact = parts[1];
                let version = parts[2];
                let classifier = parts.get(3);

                let base = self.lib_dir.join(&group_path).join(artifact).join(version);

                if let Some(cls) = classifier {
                    let jar = base.join(format!("{artifact}-{version}-{cls}.jar"));
                    debug!("    Trying classified: {}", jar.display());
                    if jar.exists() {
                        return Some(jar);
                    }
                }

                let universal = base.join(format!("{artifact}-{version}-universal.jar"));
                debug!("    Trying universal: {}", universal.display());
                if universal.exists() {
                    return Some(universal);
                }
                let normal = base.join(format!("{artifact}-{version}.jar"));
                debug!("    Trying normal: {}", normal.display());
                if normal.exists() {
                    return Some(normal);
                }
            }
        }
        None
    }
}

/// Identidad de la dependencia sin variante de plataforma ni de nativos:
/// `oshi-core:6.6.5:macos` y `lwjgl:3.4.3:natives-macos-arm64` comparten clave
/// con su artefacto principal, y solo se carga el último que aparece.
fn maven_key(name: &str) -> String {
    let parts: Vec<&str> = name.splitn(4, ':').collect();
    match parts.as_slice() {
        [group, artifact, version, classifier]
            if classifier.starts_with("natives-")
                || matches!(*classifier, "macos" | "windows" | "linux" | "unix") =>
        {
            format!("{group}:{artifact}:{version}")
        }
        [group, artifact, version, classifier] => {
            format!("{group}:{artifact}:{version}:{classifier}")
        }
        [group, artifact, version] => format!("{group}:{artifact}:{version}"),
        _ => name.to_string(),
    }
}
