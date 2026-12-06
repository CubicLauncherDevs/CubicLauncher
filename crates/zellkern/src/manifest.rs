use std::cmp::Ordering;
use std::collections::HashMap;
use std::env::consts::{ARCH, OS};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::version::MCVersion;

// ─── OS / arch rules ──────────────────────────────────────────────────────────

// `RtlGetVersion` no miente aunque el manifiesto de la app declare
// compatibilidad con una versión anterior de Windows.
fn host_os_version() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Wdk::System::SystemServices::RtlGetVersion;
        use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

        let mut info = OSVERSIONINFOW {
            dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
            ..Default::default()
        };
        let status = unsafe { RtlGetVersion(&mut info) };
        if status.0 == 0 {
            return Some(format!(
                "{}.{}.{}",
                info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
            ));
        }
    }
    None
}

/// Evalúa una lista de reglas en orden: gana la última regla cuyo predicado
/// coincida. Sin reglas (campo ausente o lista vacía) la entrada aplica.
fn rules_allow(rules: &[Rule], features: &HashMap<String, bool>) -> bool {
    let os_version = host_os_version();
    rules_allow_for(rules, features, OS, ARCH, os_version.as_deref())
}

fn rules_allow_for(
    rules: &[Rule],
    features: &HashMap<String, bool>,
    os: &str,
    arch: &str,
    os_version: Option<&str>,
) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut result = false;
    for rule in rules {
        if let Some(action) = rule.action_if_matches_for(features, os, arch, os_version) {
            result = matches!(action, RuleAction::Allow);
        }
    }
    result
}

trait Evaluable {
    fn rules(&self) -> Option<&Vec<Rule>>;

    fn evaluate(&self) -> bool {
        self.evaluate_with(&HashMap::new())
    }

    fn evaluate_with(&self, features: &HashMap<String, bool>) -> bool {
        match self.rules() {
            Some(rules) => rules_allow(rules, features),
            None => true,
        }
    }
}

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum RuleAction {
    Allow,
    Disallow,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_range: Option<VersionRange>,
}

/// Rango de builds de Windows del manifiesto (`10.0.17134` y similares).
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct VersionRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<String>,
}

impl VersionRange {
    fn contains(&self, version: &str) -> bool {
        let within_min = self.min.as_deref().is_none_or(|min| {
            compare_versions(version, min).is_some_and(|ordering| ordering != Ordering::Less)
        });
        let within_max = self.max.as_deref().is_none_or(|max| {
            compare_versions(version, max).is_some_and(|ordering| ordering != Ordering::Greater)
        });
        within_min && within_max
    }
}

fn compare_versions(left: &str, right: &str) -> Option<Ordering> {
    let parse = |value: &str| -> Option<Vec<u64>> {
        value.split('.').map(|part| part.parse().ok()).collect()
    };
    let left = parse(left)?;
    let right = parse(right)?;
    for index in 0..left.len().max(right.len()) {
        let left = left.get(index).copied().unwrap_or(0);
        let right = right.get(index).copied().unwrap_or(0);
        match left.cmp(&right) {
            Ordering::Equal => {}
            ordering => return Some(ordering),
        }
    }
    Some(Ordering::Equal)
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Rule {
    pub action: RuleAction,
    pub os: Option<OsRule>,
    /// Condiciones sobre funcionalidades del lanzamiento (`is_demo_user`,
    /// `has_custom_resolution`, `is_quick_play_*`, ...). Todas deben cumplirse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features: Option<HashMap<String, bool>>,
}

impl Rule {
    pub fn condition_matches(&self) -> bool {
        self.condition_matches_with(&HashMap::new())
    }

    pub fn condition_matches_with(&self, features: &HashMap<String, bool>) -> bool {
        let os_version = host_os_version();
        self.condition_matches_for(OS, ARCH, os_version.as_deref(), features)
    }

    fn condition_matches_for(
        &self,
        os: &str,
        arch: &str,
        os_version: Option<&str>,
        features: &HashMap<String, bool>,
    ) -> bool {
        let os_matches = match &self.os {
            Some(os_rule) => {
                let name_matches = match os_rule.name.as_deref() {
                    Some("osx") => os == "macos",
                    Some(name) => os == name,
                    None => true,
                };
                let arch_matches = match os_rule.arch.as_deref() {
                    Some("x86") => arch == "x86" || arch == "x86_64",
                    Some(expected) => arch == expected,
                    None => true,
                };
                // Sin build de host no se puede afirmar que cumple el rango:
                // no aplicar la regla deja el GC por defecto del JVM.
                let version_matches = os_rule
                    .version_range
                    .as_ref()
                    .is_none_or(|range| os_version.is_some_and(|version| range.contains(version)));
                name_matches && arch_matches && version_matches
            }
            None => true,
        };

        let features_match = self.features.as_ref().is_none_or(|required| {
            required.iter().all(|(feature, expected)| {
                features.get(feature).copied().unwrap_or(false) == *expected
            })
        });

        os_matches && features_match
    }

    pub fn evaluate(&self) -> bool {
        self.evaluate_with(&HashMap::new())
    }

    pub fn evaluate_with(&self, features: &HashMap<String, bool>) -> bool {
        matches!(
            self.action_if_matches_with(features),
            Some(RuleAction::Allow)
        )
    }

    pub fn action_if_matches(&self) -> Option<RuleAction> {
        self.action_if_matches_with(&HashMap::new())
    }

    pub fn action_if_matches_with(&self, features: &HashMap<String, bool>) -> Option<RuleAction> {
        let os_version = host_os_version();
        self.action_if_matches_for(features, OS, ARCH, os_version.as_deref())
    }

    fn action_if_matches_for(
        &self,
        features: &HashMap<String, bool>,
        os: &str,
        arch: &str,
        os_version: Option<&str>,
    ) -> Option<RuleAction> {
        if self.condition_matches_for(os, arch, os_version, features) {
            Some(self.action.clone())
        } else {
            None
        }
    }
}

// ─── Arguments ────────────────────────────────────────────────────────────────

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(untagged)]
pub enum ArgumentValue {
    Single(String),
    Many(Vec<String>),
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(untagged)]
pub enum Argument {
    WithRule {
        /// Opcional: las entradas `{"value": [...]}` aplican siempre.
        #[serde(default)]
        rules: Vec<Rule>,
        value: ArgumentValue,
    },
    Plain(String),
}

impl Argument {
    pub fn get_if_applies(&self) -> Vec<String> {
        self.get_if_applies_with(&HashMap::new())
    }

    pub fn get_if_applies_with(&self, features: &HashMap<String, bool>) -> Vec<String> {
        let os_version = host_os_version();
        self.get_if_applies_for(OS, ARCH, os_version.as_deref(), features)
    }

    fn get_if_applies_for(
        &self,
        os: &str,
        arch: &str,
        os_version: Option<&str>,
        features: &HashMap<String, bool>,
    ) -> Vec<String> {
        match self {
            Argument::WithRule { rules, value } => {
                if rules_allow_for(rules, features, os, arch, os_version) {
                    match value {
                        ArgumentValue::Single(s) => vec![s.clone()],
                        ArgumentValue::Many(v) => v.clone(),
                    }
                } else {
                    vec![]
                }
            }
            Argument::Plain(s) => vec![s.clone()],
        }
    }
}

impl Evaluable for Argument {
    fn rules(&self) -> Option<&Vec<Rule>> {
        match self {
            Argument::WithRule { rules, .. } => Some(rules),
            Argument::Plain(_) => None,
        }
    }
}

// ─── Libraries ────────────────────────────────────────────────────────────────

#[derive(Deserialize, Debug, Clone, Default)]
pub struct LibraryArtifact {
    pub path: String,
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct LibraryDownloads {
    pub artifact: Option<LibraryArtifact>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, LibraryArtifact>>,
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct Natives {
    pub linux: Option<String>,
    pub windows: Option<String>,
    pub osx: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Library {
    pub name: String,
    pub downloads: Option<LibraryDownloads>,
    pub rules: Option<Vec<Rule>>,
    #[serde(default)]
    pub natives: Option<Natives>,
}

impl Evaluable for Library {
    fn rules(&self) -> Option<&Vec<Rule>> {
        self.rules.as_ref()
    }
}

/// Arquitectura a la que apunta un clasificador `natives-*`.
///
/// Los manifiestos no filtran por arquitectura en `rules` (solo por sistema
/// operativo), así que la decisión recae en el clasificador. El clasificador
/// "pelado" (`natives-macos`, `natives-linux`, `natives-windows`) es la build
/// de 64 bits; las variantes ARM llevan sufijo explícito.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeArch {
    X86,
    X86_64,
    Arm,
    Arm64,
}

fn required_native_arch(name: &str) -> Option<NativeArch> {
    let name = name.to_ascii_lowercase();

    // ARM64 primero: "natives-macos-arm64" también contiene "natives-macos".
    if name.contains("natives-windows-arm64")
        || name.contains("natives-macos-arm64")
        || name.contains("natives-linux-arm64")
        || name.contains("natives-linux-aarch_64")
        || name.contains("natives-linux-aarch64")
    {
        return Some(NativeArch::Arm64);
    }
    if name.contains("natives-linux-arm32") || name.contains("natives-windows-arm32") {
        return Some(NativeArch::Arm);
    }
    // x86_64 explícito antes que el x86 de 32 bits (que es su prefijo).
    if name.contains("natives-windows-x86_64")
        || name.contains("natives-macos-x86_64")
        || name.contains("natives-linux-x86_64")
    {
        return Some(NativeArch::X86_64);
    }
    if name.contains("natives-windows-x86")
        || name.contains("natives-macos-x86")
        || name.contains("natives-linux-x86")
    {
        return Some(NativeArch::X86);
    }
    // Clasificador pelado = build de 64 bits en escritorio.
    if name.contains("natives-windows")
        || name.contains("natives-macos")
        || name.contains("natives-linux")
    {
        return Some(NativeArch::X86_64);
    }
    None
}

impl Library {
    pub fn should_include(&self) -> bool {
        self.evaluate()
    }

    pub fn is_correct_arch(&self) -> bool {
        match required_native_arch(&self.name) {
            None => true,
            // En x86 de 32 bits se permite el clasificador pelado para no
            // romper versiones legacy; en ARM queda excluido.
            Some(NativeArch::X86_64) => matches!(ARCH, "x86_64" | "x86"),
            Some(NativeArch::X86) => ARCH == "x86",
            Some(NativeArch::Arm64) => ARCH == "aarch64",
            Some(NativeArch::Arm) => ARCH == "arm",
        }
    }

    pub fn get_path(&self) -> PathBuf {
        if let Some(path) = self
            .downloads
            .as_ref()
            .and_then(|d| d.artifact.as_ref())
            .map(|a| a.path.as_str())
        {
            return PathBuf::from(path);
        }

        let parts: Vec<&str> = self.name.splitn(4, ':').collect();
        if parts.len() < 3 {
            return PathBuf::from(&self.name);
        }
        let group_path = parts[0].replace('.', "/");
        let artifact = parts[1];
        let version = parts[2];

        match parts.get(3) {
            Some(classifier) => PathBuf::new()
                .join(&group_path)
                .join(artifact)
                .join(version)
                .join(format!("{artifact}-{version}-{classifier}.jar")),
            None => PathBuf::new()
                .join(&group_path)
                .join(artifact)
                .join(version)
                .join(format!("{artifact}-{version}.jar")),
        }
    }

    pub fn native_artifact(&self) -> Option<&LibraryArtifact> {
        let natives = self.natives.as_ref()?;
        let classifier = match OS {
            "linux" => natives.linux.as_deref(),
            "windows" => natives.windows.as_deref(),
            "macos" => natives.osx.as_deref(),
            _ => return None,
        }?;
        self.downloads
            .as_ref()
            .and_then(|d| d.classifiers.as_ref())
            .and_then(|c| c.get(classifier))
    }

    pub fn is_native(&self) -> bool {
        if self.native_artifact().is_some() {
            return true;
        }
        if self.rules.is_some() {
            let parts: Vec<&str> = self.name.splitn(4, ':').collect();
            if parts.len() == 4 && parts[3].starts_with("natives-") {
                return true;
            }
        }
        let path_str = self
            .downloads
            .as_ref()
            .and_then(|d| d.artifact.as_ref())
            .map(|a| a.path.as_str())
            .unwrap_or(&self.name)
            .to_lowercase();
        path_str.contains("natives-")
            || path_str.contains("/natives/")
            || path_str.ends_with("-natives.jar")
    }

    pub fn url(&self) -> Option<&str> {
        self.downloads
            .as_ref()
            .and_then(|d| d.artifact.as_ref())
            .and_then(|a| a.url.as_deref())
    }

    pub fn sha1(&self) -> Option<&str> {
        self.downloads
            .as_ref()
            .and_then(|d| d.artifact.as_ref())
            .and_then(|a| a.sha1.as_deref())
    }
}

// ─── Misc manifest types ─────────────────────────────────────────────────────

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
    pub major_version: u8,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndex {
    pub id: String,
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub total_size: Option<u64>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct VersionArgType {
    pub game: Option<Vec<Argument>>,
    pub jvm: Option<Vec<Argument>>,
    /// 26.2+ usa la clave kebab-case `default-user-jvm`; se acepta también la
    /// variante camelCase por compatibilidad.
    #[serde(
        default,
        rename = "default-user-jvm",
        alias = "defaultUserJvm",
        alias = "default_user_jvm"
    )]
    pub default_user_jvm: Option<Vec<Argument>>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct VersionDownloads {
    pub client: DownloadEntry,
    pub server: Option<DownloadEntry>,
    pub client_mappings: Option<DownloadEntry>,
    pub server_mappings: Option<DownloadEntry>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEntry {
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

// ─── VersionManifest ──────────────────────────────────────────────────────────

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct VersionManifest {
    pub id: MCVersion,
    pub id_raw: String,
    pub main_class: Option<String>,
    pub arguments: Option<VersionArgType>,
    pub minecraft_arguments: Option<String>,
    pub downloads: Option<VersionDownloads>,
    pub libraries: Option<Vec<Library>>,
    pub asset_index: Option<AssetIndex>,
    pub java_version: Option<JavaVersion>,
    pub inherits_from: Option<String>,
}

impl VersionManifest {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let raw: serde_json::Value = serde_json::from_slice(bytes)?;
        let id_raw = raw["id"].as_str().unwrap_or("0.0").to_string();
        let id: MCVersion = serde_json::from_value(raw["id"].clone())?;

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Inner {
            main_class: Option<String>,
            arguments: Option<VersionArgType>,
            minecraft_arguments: Option<String>,
            downloads: Option<VersionDownloads>,
            libraries: Option<Vec<Library>>,
            asset_index: Option<AssetIndex>,
            java_version: Option<JavaVersion>,
            inherits_from: Option<String>,
        }

        let inner: Inner = serde_json::from_value(raw)?;
        Ok(Self {
            id,
            id_raw,
            main_class: inner.main_class,
            arguments: inner.arguments,
            minecraft_arguments: inner.minecraft_arguments,
            downloads: inner.downloads,
            libraries: inner.libraries,
            asset_index: inner.asset_index,
            java_version: inner.java_version,
            inherits_from: inner.inherits_from,
        })
    }

    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, Error> {
        let bytes = std::fs::read(path.as_ref())?;
        Self::from_bytes(&bytes)
    }

    /// Merge every `inheritsFrom` parent found in `<shared>/versions`.
    /// Returns the merged manifest and the id of the base it inherits from.
    pub fn resolve_chain(
        manifest: &VersionManifest,
        shared_dir: &Path,
    ) -> Result<(Self, String), Error> {
        let mut current = manifest.clone();
        let mut seen = std::collections::HashSet::new();
        seen.insert(current.id_raw.clone());
        let mut base_id = current.id_raw.clone();

        while let Some(parent_id) = current.inherits_from.clone() {
            if !seen.insert(parent_id.clone()) {
                return Err(Error::VersionLoad(format!(
                    "Circular inheritance detected: {parent_id}"
                )));
            }
            let parent = Self::from_file(
                shared_dir
                    .join("versions")
                    .join(&parent_id)
                    .join(format!("{parent_id}.json")),
            )?;
            current = current.resolve(&parent);
            base_id = parent_id;
        }
        Ok((current, base_id))
    }

    pub fn resolve(&self, parent: &VersionManifest) -> VersionManifest {
        VersionManifest {
            id: self.id,
            id_raw: self.id_raw.clone(),
            main_class: self
                .main_class
                .as_ref()
                .or(parent.main_class.as_ref())
                .cloned(),
            arguments: {
                let p_args = parent.arguments.as_ref();
                let c_args = self.arguments.as_ref();
                match (p_args, c_args) {
                    (None, None) => None,
                    (Some(p), None) => Some(p.clone()),
                    (None, Some(c)) => Some(c.clone()),
                    (Some(p), Some(c)) => {
                        let mut jvm = p.jvm.clone().unwrap_or_default();
                        if let Some(cj) = &c.jvm {
                            jvm.extend_from_slice(cj);
                        }
                        let mut game = p.game.clone().unwrap_or_default();
                        if let Some(cg) = &c.game {
                            game.extend_from_slice(cg);
                        }
                        Some(VersionArgType {
                            jvm: Some(jvm),
                            game: Some(game),
                            default_user_jvm: c
                                .default_user_jvm
                                .as_ref()
                                .or(p.default_user_jvm.as_ref())
                                .cloned(),
                        })
                    }
                }
            },
            minecraft_arguments: self
                .minecraft_arguments
                .as_ref()
                .or(parent.minecraft_arguments.as_ref())
                .cloned(),
            downloads: self
                .downloads
                .as_ref()
                .or(parent.downloads.as_ref())
                .cloned(),
            libraries: {
                let mut libs = parent.libraries.clone().unwrap_or_default();
                if let Some(child_libs) = &self.libraries {
                    libs.extend_from_slice(child_libs);
                }
                Some(libs)
            },
            asset_index: self
                .asset_index
                .as_ref()
                .or(parent.asset_index.as_ref())
                .cloned(),
            java_version: self
                .java_version
                .as_ref()
                .or(parent.java_version.as_ref())
                .cloned(),
            inherits_from: parent.inherits_from.clone(),
        }
    }

    pub fn java_major_version(&self) -> u8 {
        self.java_version
            .as_ref()
            .map(|j| j.major_version)
            .unwrap_or(8)
    }

    pub fn get_classpath(&self, lib_dir: &Path) -> String {
        let libs = self.libraries.as_deref().unwrap_or_default();
        let paths: Vec<String> = libs
            .iter()
            .filter(|lib| lib.should_include() && !lib.is_native())
            .map(|lib| lib_dir.join(lib.get_path()).to_string_lossy().to_string())
            .collect();
        #[cfg(target_os = "windows")]
        return paths.join(";");
        #[cfg(not(target_os = "windows"))]
        return paths.join(":");
    }
}

#[cfg(test)]
#[path = "tests/manifest.rs"]
mod tests;
