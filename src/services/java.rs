use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use aqua::{
    DownloadManager, DownloadProgress, DownloadStage, JreBatch, JreProviderChain, JreVendor,
    parse_java_major_version,
};

use super::i18n;
use super::instances::load_settings_document;

pub const JRE_VERSIONS: [u8; 4] = [8, 17, 21, 25];
pub const DEFAULT_JRE_VENDORS: [&str; 4] = ["zulu", "temurin", "liberica", "graalvm"];

#[derive(Debug, Clone)]
pub struct JreInfo {
    pub version: u8,
    pub installed: bool,
    pub java_version: Option<String>,
    pub vendor: Option<String>,
    pub vulnerable: bool,
}

pub fn vendor_label(id: &str) -> String {
    match id {
        "zulu" | "temurin" | "liberica" | "graalvm" => {
            i18n::t(&format!("settings.java.vendors.{id}"))
        }
        _ => i18n::t("settings.java.providerAuto"),
    }
}

pub fn vendor_hint(id: &str) -> String {
    match id {
        "zulu" | "temurin" | "liberica" | "graalvm" => {
            i18n::t(&format!("settings.java.vendors.{id}Hint"))
        }
        _ => i18n::t("settings.java.providerAutoHint"),
    }
}

pub fn shared_dir() -> PathBuf {
    let doc = load_settings_document();
    if let Some(custom) = doc
        .get("custom_shared_dir")
        .and_then(serde_json::Value::as_str)
        .filter(|path| !path.is_empty())
    {
        let path = PathBuf::from(custom);
        if path.is_absolute() {
            return path;
        }
    }
    super::instances::cubic_home().join("shared")
}

pub fn runtime_dir(version: u8) -> PathBuf {
    shared_dir().join("runtimes").join(format!("jre{version}"))
}

pub fn runtime_binary(version: u8) -> PathBuf {
    runtime_dir(version).join("bin").join(java_binary_name())
}

fn java_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "java.exe"
    } else {
        "java"
    }
}

pub fn detect_statuses() -> Vec<JreInfo> {
    JRE_VERSIONS.into_iter().map(detect_status).collect()
}

pub fn detect_status(version: u8) -> JreInfo {
    let binary = runtime_binary(version);
    if !binary.is_file() {
        return JreInfo {
            version,
            installed: false,
            java_version: None,
            vendor: None,
            vulnerable: false,
        };
    }
    let version_output = java_version_output(&binary);
    let java_version = version_output.as_deref().and_then(parse_java_version);
    let vendor = version_output
        .as_deref()
        .and_then(JreVendor::detect)
        .map(|vendor| vendor.id().to_string());
    let vulnerable = java_version
        .as_deref()
        .is_some_and(is_java_known_vulnerable);
    JreInfo {
        version,
        installed: true,
        java_version,
        vendor,
        vulnerable,
    }
}

pub async fn available_vendors() -> HashMap<u8, Vec<String>> {
    let mut vendors = HashMap::new();
    for version in JRE_VERSIONS {
        let available = JreProviderChain::available_vendors(version)
            .await
            .map(|list| list.iter().map(|vendor| vendor.id().to_string()).collect())
            .unwrap_or_default();
        vendors.insert(version, available);
    }
    vendors
}

pub async fn install(version: u8, vendor: Option<String>) -> Result<(), String> {
    let key = format!("jre-{version}");
    super::downloads::start(key.clone(), format!("Java {version}"));
    let result = install_inner(version, vendor, &key).await;
    match &result {
        Ok(()) => super::downloads::finish(&key),
        Err(error) => super::downloads::fail(&key, error.clone()),
    }
    result
}

async fn install_inner(version: u8, vendor: Option<String>, key: &str) -> Result<(), String> {
    let preferred = vendor.as_deref().and_then(JreVendor::from_id);
    let package = JreProviderChain::get_package(version, preferred)
        .await
        .map_err(|error| error.to_string())?;
    let shared = shared_dir();
    let dest_dir = shared.join("runtimes").join(format!("jre{version}"));
    let batch = JreBatch::new(version, package, dest_dir);
    let manager = DownloadManager::new(shared);
    let handle = manager
        .prepare_batch(Box::new(batch))
        .await
        .map_err(|error| error.to_string())?;
    let (progress_tx, mut progress_rx) = tokio::sync::watch::channel(DownloadProgress::empty(0));
    let progress_key = key.to_string();
    let progress_task = tokio::spawn(async move {
        while progress_rx.changed().await.is_ok() {
            let progress = progress_rx.borrow().clone();
            let percent = download_percent(&progress);
            super::downloads::progress(
                &progress_key,
                percent,
                Some(stage_label(&progress.stage).to_string()),
            );
        }
    });
    let result = handle
        .download_all(Some(progress_tx))
        .await
        .map_err(|error| error.to_string());
    progress_task.abort();
    result
}

fn download_percent(progress: &DownloadProgress) -> f32 {
    if matches!(
        progress.stage,
        DownloadStage::Extracting | DownloadStage::Processing
    ) {
        return 99.0;
    }
    if progress.bytes_total > 0 {
        return (progress.bytes_current as f32 / progress.bytes_total as f32 * 100.0)
            .clamp(0.0, 100.0);
    }
    if progress.item_total > 0 {
        return (progress.item_current as f32 / progress.item_total as f32 * 100.0)
            .clamp(0.0, 100.0);
    }
    0.0
}

fn stage_label(stage: &DownloadStage) -> &'static str {
    match stage {
        DownloadStage::Resolving => "Resolviendo",
        DownloadStage::Library => "Descargando librerías",
        DownloadStage::Asset => "Descargando assets",
        DownloadStage::Native => "Descargando nativos",
        DownloadStage::Client => "Descargando cliente",
        DownloadStage::Verifying => "Verificando archivos",
        DownloadStage::Extracting => "Extrayendo",
        DownloadStage::Processing => "Procesando",
        DownloadStage::Jre => "Descargando Java",
        DownloadStage::Generic => "Descargando",
    }
}

pub async fn uninstall(version: u8) -> Result<(), String> {
    let dir = runtime_dir(version);
    if dir.exists() {
        tokio::fs::remove_dir_all(&dir)
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn detect_system_paths() -> HashMap<u8, String> {
    let mut paths = HashMap::new();
    let mut seen = HashSet::new();
    for candidate in java_candidates() {
        let canonical = std::fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
        if !canonical.is_file() || !seen.insert(canonical.clone()) {
            continue;
        }
        let Some(major) = detect_major(&canonical) else {
            continue;
        };
        if JRE_VERSIONS.contains(&major) && !paths.contains_key(&major) {
            paths.insert(major, canonical.to_string_lossy().to_string());
        }
    }
    paths
}

fn java_command(binary: &Path) -> Command {
    let command = Command::new(binary);
    // La app release es subsistema GUI: sin esto Windows abre una consola por
    // cada `java -version`.
    #[cfg(windows)]
    let mut command = command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn detect_major(binary: &Path) -> Option<u8> {
    let output = java_command(binary)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(if output.stderr.is_empty() {
        &output.stdout
    } else {
        &output.stderr
    });
    parse_java_major_version(&text)
}

fn java_version_output(binary: &Path) -> Option<String> {
    let output = java_command(binary)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    Some(
        String::from_utf8_lossy(if output.stderr.is_empty() {
            &output.stdout
        } else {
            &output.stderr
        })
        .to_string(),
    )
}

fn parse_java_version(version_output: &str) -> Option<String> {
    let version_line = version_output.lines().next()?;
    version_line
        .split('"')
        .nth(1)
        .or_else(|| {
            version_line
                .split_whitespace()
                .find(|s| s.chars().next().is_some_and(|c| c.is_ascii_digit()))
        })
        .map(|s| s.to_string())
}

fn java_candidates() -> Vec<PathBuf> {
    let binary = java_binary_name();
    let mut candidates = Vec::new();
    if let Some(java_home) = std::env::var_os("JAVA_HOME") {
        candidates.push(PathBuf::from(java_home).join("bin").join(binary));
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(binary);
            if candidate.is_file() {
                candidates.push(candidate);
            }
        }
    }
    candidates.push(PathBuf::from("/usr/bin/java"));
    candidates.push(PathBuf::from("/usr/local/bin/java"));
    candidates.push(PathBuf::from("/run/current-system/sw/bin/java"));
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(dirs::home_dir);
    if let Some(home) = home {
        push_subdirectory_bins(&home.join(".jdks"), &mut candidates);
        push_subdirectory_bins(&home.join(".sdkman/candidates/java"), &mut candidates);
    }
    push_subdirectory_bins(Path::new("/usr/lib/jvm"), &mut candidates);
    push_subdirectory_bins(Path::new("/opt"), &mut candidates);
    candidates
}

fn push_subdirectory_bins(base: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let candidate = entry.path().join("bin").join(java_binary_name());
        if candidate.is_file() {
            out.push(candidate);
        }
    }
}

const VULNERABLE_MAX: &[(u8, &[u32])] = &[
    (8, &[8, 0, 512]),
    (11, &[11, 0, 33, 0, 3]),
    (17, &[17, 0, 21, 0, 3]),
    (21, &[21, 0, 13, 0, 3]),
    (25, &[25, 0, 5, 0, 3]),
    (27, &[27, 0, 1, 0, 3]),
];

fn java_version_components(java_version: &str) -> Option<Vec<u32>> {
    let token = java_version
        .trim()
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '_' || c == 'u'))
        .find(|segment| !segment.is_empty())?;
    if let Some(update) = token.strip_prefix("1.8.0_") {
        return Some(vec![8, 0, update.parse().ok()?]);
    }
    if token == "1.8.0" {
        return Some(vec![8, 0, 0]);
    }
    if let Some((major, update)) = token.split_once('u')
        && !major.contains('.')
    {
        return Some(vec![major.parse().ok()?, 0, update.parse().ok()?]);
    }
    let components: Vec<u32> = token
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let major = *components.first()?;
    (8..=99).contains(&major).then_some(components)
}

fn version_is_at_most(components: &[u32], max: &[u32]) -> bool {
    let len = components.len().max(max.len());
    for index in 0..len {
        let left = components.get(index).copied().unwrap_or(0);
        let right = max.get(index).copied().unwrap_or(0);
        if left != right {
            return left < right;
        }
    }
    true
}

fn is_java_known_vulnerable(java_version: &str) -> bool {
    let Some(components) = java_version_components(java_version) else {
        return false;
    };
    let major = components[0] as u8;
    if (22..=24).contains(&major) {
        return true;
    }
    VULNERABLE_MAX
        .iter()
        .find(|(series, _)| *series == major)
        .is_some_and(|(_, max)| version_is_at_most(&components, max))
}
