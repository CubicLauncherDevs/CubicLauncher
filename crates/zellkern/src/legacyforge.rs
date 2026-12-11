//! Typed metadata for the LegacyForge repository.
//!
//! The repository publishes normalized Forge manifests for Minecraft 1.1 to
//! 1.7.x. Manifests are external data: callers must validate them before using
//! any URL, coordinate or checksum.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::Loader;
use crate::forge::{maven_path_string, maven_to_path, parse_maven_coord};
use crate::version::{GameVersion, parse_version};

pub const LEGACYFORGE_FORMAT_VERSION: u32 = 1;
pub const LEGACYFORGE_COMPONENT: &str = "net.minecraftforge";

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LegacyForgeIndex {
    pub format_version: u32,
    pub components: Vec<LegacyForgeComponent>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct LegacyForgeComponent {
    pub index: String,
    pub name: String,
    pub uid: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LegacyForgeComponentIndex {
    pub format_version: u32,
    pub name: String,
    pub uid: String,
    #[serde(default)]
    pub versions: Vec<LegacyForgeVersionEntry>,
    #[serde(default)]
    pub discovered: Vec<LegacyForgeDiscovered>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LegacyForgeVersionEntry {
    pub maven_version: String,
    pub version: String,
    pub minecraft: String,
    #[serde(default)]
    pub branch: Option<String>,
    pub release_time: String,
    pub install_method: LegacyForgeInstallMethod,
    pub path: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default)]
    pub latest: bool,
    pub compatibility: LegacyForgeCompatibility,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LegacyForgeDiscovered {
    pub maven_version: String,
    pub version: String,
    pub minecraft: String,
    pub status: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LegacyForgeCompatibility {
    pub metadata: String,
    pub launch_tested: bool,
}

#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum LegacyForgeInstallMethod {
    Installer,
    JarMod,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct LegacyForgeRequirement {
    pub uid: String,
    pub equals: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct LegacyForgeManifest {
    #[serde(rename = "formatVersion")]
    pub format_version: u32,
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub name: String,
    pub version: String,
    #[serde(rename = "mavenVersion")]
    pub maven_version: String,
    pub minecraft: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(rename = "releaseTime", default)]
    pub release_time: String,
    #[serde(rename = "installMethod")]
    pub install_method: LegacyForgeInstallMethod,
    #[serde(default)]
    pub requires: Vec<LegacyForgeRequirement>,
    #[serde(rename = "mainClass", default)]
    pub main_class: Option<String>,
    #[serde(default)]
    pub tweakers: Vec<String>,
    #[serde(rename = "minecraftArguments", default)]
    pub minecraft_arguments: Option<String>,
    #[serde(rename = "jvmArguments", default)]
    pub jvm_arguments: Vec<String>,
    #[serde(rename = "minimumLauncherVersion", default)]
    pub minimum_launcher_version: Option<u32>,
    #[serde(rename = "inheritsFrom", default)]
    pub inherits_from: Option<String>,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(default)]
    pub libraries: Vec<LegacyForgeLibrary>,
    #[serde(rename = "fmlLibraries", default)]
    pub fml_libraries: Vec<LegacyForgeLibrary>,
    #[serde(default)]
    pub installer: Option<LegacyForgeArtifact>,
    #[serde(rename = "jarMods", default)]
    pub jar_mods: Vec<LegacyForgeJarMod>,
    #[serde(default)]
    pub java: Option<LegacyForgeJava>,
    pub compatibility: LegacyForgeCompatibility,
    #[serde(default)]
    pub provenance: Option<LegacyForgeProvenance>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct LegacyForgeLibrary {
    pub name: String,
    pub url: String,
    pub download: String,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct LegacyForgeArtifact {
    pub name: String,
    pub url: String,
    pub download: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub executable: bool,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct LegacyForgeJarMod {
    pub name: String,
    pub url: String,
    pub download: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    pub order: u32,
    pub install: LegacyForgeJarModInstall,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LegacyForgeJarModInstall {
    pub meta_inf: LegacyForgeMetaInf,
    pub duplicates: LegacyForgeDuplicates,
}

#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LegacyForgeMetaInf {
    Exclude,
    Preserve,
}

#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LegacyForgeDuplicates {
    Replace,
    Skip,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LegacyForgeJava {
    #[serde(default)]
    pub component: Option<String>,
    pub major_version: u8,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct LegacyForgeProvenance {
    #[serde(default)]
    pub sources: Vec<LegacyForgeSource>,
    #[serde(default)]
    pub overrides: Vec<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct LegacyForgeSource {
    pub kind: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

impl LegacyForgeIndex {
    pub fn validate(&self) -> Result<(), Error> {
        if self.format_version != LEGACYFORGE_FORMAT_VERSION {
            return Err(Error::Custom(format!(
                "LegacyForge index formatVersion {} is not supported",
                self.format_version
            )));
        }
        if self.components.is_empty() {
            return Err(Error::Custom("LegacyForge index has no components".into()));
        }
        for component in &self.components {
            if component.uid != LEGACYFORGE_COMPONENT {
                continue;
            }
            if !is_relative_json_path(&component.index) {
                return Err(Error::Custom(format!(
                    "Unsafe LegacyForge component path: {}",
                    component.index
                )));
            }
        }
        Ok(())
    }
}

impl LegacyForgeComponentIndex {
    pub fn validate(&self) -> Result<(), Error> {
        if self.format_version != LEGACYFORGE_FORMAT_VERSION {
            return Err(Error::Custom(format!(
                "LegacyForge component index formatVersion {} is not supported",
                self.format_version
            )));
        }
        if self.uid != LEGACYFORGE_COMPONENT {
            return Err(Error::Custom(format!(
                "Unexpected LegacyForge component uid: {}",
                self.uid
            )));
        }
        let mut maven_versions = HashSet::new();
        let mut version_ids = HashSet::new();
        for entry in &self.versions {
            entry.validate()?;
            if !maven_versions.insert(entry.maven_version.as_str())
                || !version_ids.insert(entry.version_id())
            {
                return Err(Error::Custom(format!(
                    "Duplicate LegacyForge build: {}",
                    entry.maven_version
                )));
            }
        }
        Ok(())
    }

    pub fn version(&self, version_id: &str) -> Option<&LegacyForgeVersionEntry> {
        self.versions
            .iter()
            .find(|entry| entry.version_id() == version_id)
    }
}

impl LegacyForgeVersionEntry {
    pub fn validate(&self) -> Result<(), Error> {
        if !is_legacy_minecraft(&self.minecraft) {
            return Err(Error::Custom(format!(
                "LegacyForge entry {} targets unsupported Minecraft {}",
                self.maven_version, self.minecraft
            )));
        }
        if !is_forge_maven_version(&self.maven_version) {
            return Err(Error::Custom(format!(
                "Invalid LegacyForge mavenVersion: {}",
                self.maven_version
            )));
        }
        if self.version.is_empty() || !self.version.bytes().all(is_version_byte) {
            return Err(Error::Custom(format!(
                "Invalid LegacyForge version: {}",
                self.version
            )));
        }
        if self.path != format!("versions/{}.json", self.maven_version) {
            return Err(Error::Custom(format!(
                "Unexpected LegacyForge manifest path: {}",
                self.path
            )));
        }
        if !is_sha256(&self.sha256) {
            return Err(Error::Custom(format!(
                "Invalid LegacyForge manifest sha256 for {}",
                self.maven_version
            )));
        }
        if self.size == 0 || self.size > 4 * 1024 * 1024 {
            return Err(Error::Custom(format!(
                "Unreasonable LegacyForge manifest size for {}",
                self.maven_version
            )));
        }
        if self.compatibility.metadata != "complete" {
            return Err(Error::Custom(format!(
                "LegacyForge entry {} has incomplete metadata",
                self.maven_version
            )));
        }
        Ok(())
    }

    /// Stable CubicLauncher version id used by instances and downloads.
    pub fn version_id(&self) -> String {
        let suffix = self
            .maven_version
            .strip_prefix(&format!("{}-", self.minecraft))
            .unwrap_or(&self.maven_version);
        format!("{}-forge-{}", self.minecraft, suffix)
    }
}

impl LegacyForgeManifest {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let manifest: Self = serde_json::from_slice(bytes)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.format_version != LEGACYFORGE_FORMAT_VERSION {
            return Err(Error::Custom(format!(
                "LegacyForge manifest formatVersion {} is not supported",
                self.format_version
            )));
        }
        if self.uid != LEGACYFORGE_COMPONENT {
            return Err(Error::Custom(format!(
                "Unexpected LegacyForge manifest uid: {}",
                self.uid
            )));
        }
        if !is_legacy_minecraft(&self.minecraft) {
            return Err(Error::Custom(format!(
                "LegacyForge manifest {} targets unsupported Minecraft {}",
                self.maven_version, self.minecraft
            )));
        }
        if !is_forge_maven_version(&self.maven_version) {
            return Err(Error::Custom(format!(
                "Invalid LegacyForge mavenVersion: {}",
                self.maven_version
            )));
        }
        if self.version.is_empty() || !self.version.bytes().all(is_version_byte) {
            return Err(Error::Custom(format!(
                "Invalid LegacyForge version: {}",
                self.version
            )));
        }
        if self.compatibility.metadata != "complete" {
            return Err(Error::Custom(
                "LegacyForge manifest has incomplete metadata".into(),
            ));
        }
        if !self
            .requires
            .iter()
            .any(|requirement| requirement.uid == "net.minecraft")
        {
            return Err(Error::Custom(
                "LegacyForge manifest does not require Minecraft".into(),
            ));
        }
        for requirement in &self.requires {
            if requirement.uid == "net.minecraft"
                && (requirement.equals != self.minecraft
                    || !is_legacy_minecraft(&requirement.equals))
            {
                return Err(Error::Custom(format!(
                    "Invalid LegacyForge Minecraft requirement: {}",
                    requirement.equals
                )));
            }
        }
        if !self.tweakers.is_empty() && self.minecraft_arguments.is_none() {
            return Err(Error::Custom(
                "LegacyForge manifest has tweakers without minecraftArguments".into(),
            ));
        }
        if let Some(main_class) = &self.main_class
            && !is_java_class_name(main_class)
        {
            return Err(Error::Custom(format!(
                "Invalid LegacyForge main class: {main_class}"
            )));
        }
        for tweaker in &self.tweakers {
            if !is_java_class_name(tweaker) {
                return Err(Error::Custom(format!(
                    "Invalid LegacyForge tweaker: {tweaker}"
                )));
            }
        }
        if let Some(inherits) = &self.inherits_from {
            if inherits != &self.minecraft {
                return Err(Error::Custom(format!(
                    "Unexpected LegacyForge inheritsFrom: {inherits}"
                )));
            }
            crate::path_security::validate_version(inherits)
                .map_err(|error| Error::Custom(error.to_string()))?;
        }
        validate_jvm_arguments(&self.jvm_arguments)?;
        if self.install_method == LegacyForgeInstallMethod::JarMod && self.jar_mods.is_empty() {
            return Err(Error::Custom(
                "LegacyForge jar-mod manifest has no jarMods".into(),
            ));
        }
        if self.install_method == LegacyForgeInstallMethod::Installer && self.installer.is_none() {
            return Err(Error::Custom(
                "LegacyForge installer manifest has no installer".into(),
            ));
        }
        for library in self.libraries.iter().chain(&self.fml_libraries) {
            library.validate()?;
        }
        if let Some(installer) = &self.installer {
            validate_artifact(
                &installer.url,
                &installer.download,
                installer.sha1.as_deref(),
                installer.sha256.as_deref(),
            )?;
            if installer.profile.as_deref() != Some("install_profile.json") {
                return Err(Error::Custom(
                    "LegacyForge installer has an unexpected profile".into(),
                ));
            }
            if installer.executable {
                return Err(Error::Custom(
                    "LegacyForge metadata must not request installer execution".into(),
                ));
            }
        }
        let mut orders = HashSet::new();
        for jar_mod in &self.jar_mods {
            jar_mod.validate()?;
            if !orders.insert(jar_mod.order) {
                return Err(Error::Custom(format!(
                    "Duplicate LegacyForge jar mod order {}",
                    jar_mod.order
                )));
            }
        }
        if let Some(java) = &self.java
            && java.major_version == 0
        {
            return Err(Error::Custom(
                "Invalid LegacyForge Java major version".into(),
            ));
        }
        Ok(())
    }

    /// Compose a Mojang-style version manifest from trusted LegacyForge data.
    /// The base Mojang manifest is never modified; this is a child version.
    pub fn to_version_json(&self, version_id: &str) -> Result<serde_json::Value, Error> {
        crate::path_security::validate_version(version_id)
            .map_err(|error| Error::Custom(error.to_string()))?;
        let libraries: Vec<serde_json::Value> = self
            .libraries
            .iter()
            .map(|library| {
                validate_maven_coordinate(&library.name)?;
                let path = maven_path_string(&library.name);
                Ok(serde_json::json!({
                    "name": library.name,
                    "downloads": {
                        "artifact": {
                            "path": path,
                            "url": library.download,
                            "sha1": library.sha1,
                            "size": library.size,
                        }
                    }
                }))
            })
            .collect::<Result<Vec<_>, Error>>()?;

        let mut minecraft_arguments = self.minecraft_arguments.clone();
        if !self.tweakers.is_empty() {
            let mut seen = HashSet::new();
            let mut arguments = minecraft_arguments.take().unwrap_or_default();
            for tweaker in &self.tweakers {
                if !seen.insert(tweaker) {
                    continue;
                }
                arguments.push_str(" --tweakClass ");
                arguments.push_str(tweaker);
            }
            minecraft_arguments = Some(arguments);
        }

        let mut manifest = serde_json::json!({
            "id": version_id,
            "inheritsFrom": self.inherits_from.as_deref().unwrap_or(&self.minecraft),
            "libraries": libraries,
        });
        if let Some(main_class) = &self.main_class {
            manifest["mainClass"] = serde_json::Value::String(main_class.clone());
        }
        if let Some(arguments) = &minecraft_arguments {
            manifest["minecraftArguments"] = serde_json::Value::String(arguments.clone());
        }
        if !self.jvm_arguments.is_empty() {
            manifest["arguments"] = serde_json::json!({ "jvm": self.jvm_arguments });
        }
        if let Some(java) = &self.java {
            manifest["javaVersion"] = serde_json::json!({
                "component": java.component.as_deref().unwrap_or("jre-legacy"),
                "majorVersion": java.major_version,
            });
        }
        Ok(manifest)
    }
}

impl LegacyForgeLibrary {
    pub fn validate(&self) -> Result<(), Error> {
        if self.name.contains(':') {
            validate_maven_coordinate(&self.name)?;
        } else {
            crate::path_security::validate_component(&self.name)
                .map_err(|error| Error::Custom(error.to_string()))?;
        }
        validate_artifact(
            &self.url,
            &self.download,
            self.sha1.as_deref(),
            self.sha256.as_deref(),
        )?;
        if let Some(filename) = &self.filename {
            crate::path_security::validate_component(filename)
                .map_err(|error| Error::Custom(error.to_string()))?;
        }
        Ok(())
    }

    /// Filename FML expects inside the game's `lib` directory.
    pub fn fml_filename(&self) -> Result<String, Error> {
        if let Some(filename) = &self.filename {
            return Ok(filename.clone());
        }
        if let Some(name) = self.name.rsplit('/').next()
            && !name.contains(':')
        {
            crate::path_security::validate_component(name)
                .map_err(|error| Error::Custom(error.to_string()))?;
            return Ok(name.to_string());
        }
        let path = maven_to_path(&self.name);
        path.file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .ok_or_else(|| Error::Custom(format!("Invalid FML library name: {}", self.name)))
    }
}

impl LegacyForgeJarMod {
    pub fn validate(&self) -> Result<(), Error> {
        validate_artifact_name(&self.name)?;
        validate_artifact(
            &self.url,
            &self.download,
            self.sha1.as_deref(),
            self.sha256.as_deref(),
        )
    }
}

const ALLOWED_ARTIFACT_HOSTS: &[&str] = &[
    "maven.minecraftforge.net",
    "libraries.minecraft.net",
    "files.prismlauncher.org",
];

fn validate_artifact(
    url: &str,
    download: &str,
    sha1: Option<&str>,
    sha256: Option<&str>,
) -> Result<(), Error> {
    for value in [url, download] {
        if !is_https_url(value) {
            return Err(Error::Custom(format!(
                "LegacyForge artifact URL is not HTTPS: {value}"
            )));
        }
        if !is_allowed_artifact_host(value) {
            return Err(Error::Custom(format!(
                "LegacyForge artifact host is not allowed: {value}"
            )));
        }
    }
    if let Some(sha1) = sha1
        && !is_sha1(sha1)
    {
        return Err(Error::Custom(format!("Invalid LegacyForge sha1: {sha1}")));
    }
    if let Some(sha256) = sha256
        && !is_sha256(sha256)
    {
        return Err(Error::Custom(format!(
            "Invalid LegacyForge sha256: {sha256}"
        )));
    }
    Ok(())
}

pub fn validate_maven_coordinate(coordinate: &str) -> Result<(), Error> {
    let (group, artifact, version, classifier, extension) = parse_maven_coord(coordinate);
    if !valid_maven_part(&group)
        || !valid_maven_part(&artifact)
        || !valid_maven_part(&version)
        || classifier
            .as_deref()
            .is_some_and(|value| !valid_maven_part(value))
        || !valid_maven_part(&extension)
    {
        return Err(Error::Custom(format!(
            "Invalid Maven coordinate: {coordinate}"
        )));
    }
    Ok(())
}

/// Jar mod names may carry the ZIP extension as a fifth Maven field.
fn validate_artifact_name(name: &str) -> Result<(), Error> {
    let parts: Vec<&str> = name.split(':').collect();
    if !(3..=5).contains(&parts.len()) || parts.iter().any(|part| !valid_maven_part(part)) {
        return Err(Error::Custom(format!(
            "Invalid Maven artifact name: {name}"
        )));
    }
    Ok(())
}

fn valid_maven_part(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'+' | b'.'))
        && !value.contains("..")
        && !value.starts_with('.')
}

fn is_java_class_name(value: &str) -> bool {
    !value.is_empty()
        && value.split('.').all(|segment| {
            let mut chars = segment.chars();
            chars
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic() || matches!(first, '_' | '$'))
                && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$'))
        })
}

fn validate_jvm_arguments(args: &[String]) -> Result<(), Error> {
    const BLOCKED_PROPERTIES: &[&str] = &[
        "java.class.path",
        "java.home",
        "java.library.path",
        "java.security.manager",
        "java.system.class.loader",
        "java.vm.name",
        "javax.net.ssl",
        "user.dir",
        "user.home",
    ];
    for argument in args {
        if argument.is_empty() || argument.chars().any(char::is_control) {
            return Err(Error::Custom("Invalid LegacyForge JVM argument".into()));
        }
        let lower = argument.to_ascii_lowercase();
        if lower.starts_with("-javaagent")
            || lower.starts_with("-agentlib")
            || lower.starts_with("-agentpath")
            || lower.starts_with("-xbootclasspath")
            || lower.starts_with("-xrun")
            || lower.starts_with("@")
            || lower.starts_with("-xms")
            || lower.starts_with("-xmx")
        {
            return Err(Error::Custom(format!(
                "Unsafe LegacyForge JVM argument: {argument}"
            )));
        }
        if let Some(property) = argument.strip_prefix("-D") {
            let name = property.split('=').next().unwrap_or(property);
            let name = name.to_ascii_lowercase();
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
                || BLOCKED_PROPERTIES.contains(&name.as_str())
            {
                return Err(Error::Custom(format!(
                    "Unsafe LegacyForge JVM property: {argument}"
                )));
            }
            continue;
        }
        if let Some(option) = lower.strip_prefix("-xx:") {
            if option.contains("onerror")
                || option.contains("onoutofmemory")
                || option.contains("errorfile")
                || option.contains("heapdumppath")
                || option.contains("startflightrecording")
            {
                return Err(Error::Custom(format!(
                    "Unsafe LegacyForge JVM argument: {argument}"
                )));
            }
            continue;
        }
        return Err(Error::Custom(format!(
            "Unsupported LegacyForge JVM argument: {argument}"
        )));
    }
    Ok(())
}

fn is_https_url(value: &str) -> bool {
    value.starts_with("https://")
        && value.len() > "https://".len()
        && !value.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn is_allowed_artifact_host(value: &str) -> bool {
    value
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .is_some_and(|host| ALLOWED_ARTIFACT_HOSTS.contains(&host))
}

fn is_sha1(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_relative_json_path(value: &str) -> bool {
    !value.is_empty()
        && value.ends_with(".json")
        && !value.starts_with('/')
        && !value.contains('\\')
        && value
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn is_version_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'+')
}

fn is_forge_maven_version(value: &str) -> bool {
    value.starts_with("1.") && value.contains('-') && value.bytes().all(is_version_byte)
}

/// Minecraft versions handled by LegacyForge. Numeric comparison, never
/// lexicographic: 1.10 is newer than 1.8 even though "1.10" < "1.8" as text.
pub fn is_legacy_minecraft(minecraft: &str) -> bool {
    matches!(
        parse_version(minecraft),
        Some(version) if version.major == 1 && (1..=7).contains(&version.minor)
    )
}

/// True when CubicLauncher must route a Forge version to LegacyForge.
pub fn is_legacy_forge_version(version_id: &str) -> bool {
    let game = GameVersion::from_version_id(version_id);
    matches!(game.loader, Loader::Forge(_)) && is_legacy_minecraft(&game.mc_version)
}

#[cfg(test)]
#[path = "tests/legacyforge.rs"]
mod tests;
