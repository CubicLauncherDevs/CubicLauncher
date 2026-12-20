use std::cmp::Ordering;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use futures::StreamExt as _;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt as _;

const MANIFEST_URL: &str = "https://updates.cubiclauncher.org/native";
const USER_AGENT: &str = "CubicLauncher updater";
// Misma clave que firmaba los instaladores de Tauri: la pública ya está
// embebida en las instalaciones viejas y es la que verifica el puente.
const UPDATE_PUBKEY_B64: &str = "RWSd31Ynv7y7xku5mmbdMVscHKAuJuJXuIezdPbmKQGpKGw9gInBbigL";
const MAX_MANIFEST_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, Deserialize)]
pub struct ManifestAsset {
    pub os: String,
    pub arch: String,
    pub kind: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    pub signature: String,
}

#[derive(Clone, Debug, Deserialize)]
struct NativeManifest {
    version: String,
    #[serde(default)]
    channel: String,
    #[serde(default)]
    notes: String,
    assets: Vec<ManifestAsset>,
}

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub channel: String,
    pub notes: String,
    pub asset: ManifestAsset,
}

type ParsedVersion = ((u64, u64, u64), Option<(String, u64)>);

fn parse_version(version: &str) -> Option<ParsedVersion> {
    let version = version.trim().strip_prefix('v').unwrap_or(version.trim());
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    let mut parts = core.split('.');
    let major: u64 = parts.next()?.parse().ok()?;
    let minor: u64 = parts.next()?.parse().ok()?;
    let patch: u64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let pre = pre.map(|pre| {
        let (label, num) = pre.rsplit_once('.').unwrap_or((pre, "0"));
        (label.to_string(), num.parse().unwrap_or(0))
    });
    Some(((major, minor, patch), pre))
}

/// Same ordering the update Worker applies: core triple, stable above any
/// prerelease, prerelease label lexicographic then numeric (`beta.10 > beta.9`).
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (core_a, pre_a) = parse_version(a).unwrap_or(((0, 0, 0), None));
    let (core_b, pre_b) = parse_version(b).unwrap_or(((0, 0, 0), None));
    match core_a.cmp(&core_b) {
        Ordering::Equal => {}
        other => return other,
    }
    match (&pre_a, &pre_b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some((label_a, num_a)), Some((label_b, num_b))) => {
            label_a.cmp(label_b).then(num_a.cmp(num_b))
        }
    }
}

fn is_valid_version(version: &str) -> bool {
    parse_version(version).is_some()
}

pub fn linux_kind() -> &'static str {
    if std::env::var_os("APPIMAGE").is_some_and(|value| !value.is_empty()) {
        return "appimage";
    }
    let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let os_release = os_release.to_lowercase();
    if ["debian", "ubuntu", "deepin", "mint"]
        .iter()
        .any(|id| os_release.contains(id))
    {
        "deb"
    } else if ["fedora", "rhel", "centos", "rocky", "almalinux"]
        .iter()
        .any(|id| os_release.contains(id))
    {
        "rpm"
    } else {
        "appimage"
    }
}

pub fn select_asset<'a>(
    assets: &'a [ManifestAsset],
    os: &str,
    arch: &str,
    linux_kind: &str,
) -> Option<&'a ManifestAsset> {
    assets.iter().find(|asset| {
        if asset.os != os {
            return false;
        }
        if asset.arch != arch && asset.arch != "universal" {
            return false;
        }
        match os {
            "windows" => asset.kind == "setup",
            "macos" => asset.kind == "dmg",
            "linux" => asset.kind == linux_kind,
            _ => false,
        }
    })
}

async fn fetch_manifest(channel: &str) -> Result<NativeManifest, String> {
    let url = format!("{MANIFEST_URL}?channel={channel}");
    let bytes = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?
        .get(&url)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .bytes()
        .await
        .map_err(|error| error.to_string())?;
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err("manifiesto demasiado grande".to_string());
    }
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

/// Checks the update manifest for `channel` (`stable` / `prerelease`, the
/// values settings already used under Tauri). Returns the update only when
/// it is strictly newer than `current`.
pub async fn check(current: &str, channel: &str) -> Option<UpdateInfo> {
    let manifest = match fetch_manifest(channel).await {
        Ok(manifest) => manifest,
        Err(error) => {
            tracing::warn!("No se pudo leer el manifiesto de updates: {error}");
            return None;
        }
    };
    if !is_valid_version(&manifest.version)
        || compare_versions(&manifest.version, current) != Ordering::Greater
    {
        return None;
    }
    let asset = select_asset(
        &manifest.assets,
        std::env::consts::OS,
        std::env::consts::ARCH,
        linux_kind(),
    )?
    .clone();
    Some(UpdateInfo {
        version: manifest.version,
        channel: manifest.channel,
        notes: manifest.notes,
        asset,
    })
}

pub fn download_destination(asset: &ManifestAsset) -> PathBuf {
    let extension = Path::new(&asset.url)
        .extension()
        .map(|ext| ext.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = if extension.is_empty() {
        format!("cubiclauncher-update-{}", asset.kind)
    } else {
        format!("cubiclauncher-update-{}.{}", asset.kind, extension)
    };
    std::env::temp_dir().join(name)
}

/// Downloads `url` to `dest`, reporting downloaded bytes on the channel.
pub async fn download_asset(
    url: &str,
    dest: &Path,
    progress: futures::channel::mpsc::UnboundedSender<u64>,
) -> Result<(), String> {
    let response = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .build()
        .map_err(|error| error.to_string())?
        .get(url)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?;
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|error| error.to_string())?;
    let mut stream = response.bytes_stream();
    let mut downloaded: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| error.to_string())?;
        file.write_all(&chunk)
            .await
            .map_err(|error| error.to_string())?;
        downloaded += chunk.len() as u64;
        let _ = progress.unbounded_send(downloaded);
    }
    file.flush().await.map_err(|error| error.to_string())?;
    Ok(())
}

/// Verifies a downloaded asset against the manifest: SHA-256 and the
/// minisign signature made with the update key. Blocking work.
pub fn verify_asset(path: &Path, asset: &ManifestAsset) -> Result<(), String> {
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = format!("{:x}", hasher.finalize());
    if digest != asset.sha256.to_lowercase() {
        return Err("el hash del instalador no coincide con el manifiesto".to_string());
    }

    let signature_bytes = base64::engine::general_purpose::STANDARD
        .decode(&asset.signature)
        .map_err(|error| error.to_string())?;
    let signature_text = String::from_utf8(signature_bytes).map_err(|error| error.to_string())?;
    let signature =
        minisign_verify::Signature::decode(&signature_text).map_err(|error| error.to_string())?;
    let public_key = minisign_verify::PublicKey::from_base64(UPDATE_PUBKEY_B64)
        .map_err(|error| error.to_string())?;
    let mut verifier = public_key
        .verify_stream(&signature)
        .map_err(|error| error.to_string())?;
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        verifier.update(&buffer[..read]);
    }
    verifier.finalize().map_err(|error| error.to_string())
}

/// Replaces the running AppImage with `downloaded` and returns its path.
/// Blocking work; the caller relaunches it.
#[cfg(unix)]
pub fn install_appimage(downloaded: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt as _;

    let target = PathBuf::from(
        std::env::var_os("APPIMAGE").ok_or_else(|| "APPIMAGE no definido".to_string())?,
    );
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cubiclauncher.AppImage".to_string());
    let sibling = target.with_file_name(format!(".cubic-update-{file_name}"));
    std::fs::copy(downloaded, &sibling).map_err(|error| error.to_string())?;
    std::fs::set_permissions(&sibling, std::fs::Permissions::from_mode(0o755))
        .map_err(|error| error.to_string())?;
    std::fs::rename(&sibling, &target).map_err(|error| error.to_string())?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(os: &str, arch: &str, kind: &str) -> ManifestAsset {
        ManifestAsset {
            os: os.to_string(),
            arch: arch.to_string(),
            kind: kind.to_string(),
            url: "https://example.invalid/x".to_string(),
            size: 1,
            sha256: String::new(),
            signature: String::new(),
        }
    }

    #[test]
    fn compares_core_and_prerelease() {
        assert_eq!(compare_versions("1.2.4", "1.2.3"), Ordering::Greater);
        assert_eq!(compare_versions("1.2.3", "1.2.3"), Ordering::Equal);
        assert_eq!(
            compare_versions("40.0.0", "40.0.0-beta.1"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("40.0.0-beta.10", "40.0.0-beta.9"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("v40.0.0-beta.1", "40.0.0-beta.2"),
            Ordering::Less
        );
    }

    #[test]
    fn rejects_dev_tags() {
        assert!(!is_valid_version("123-dev"));
        assert!(!is_valid_version("40.0"));
        assert!(is_valid_version("v40.0.0-beta.1"));
    }

    #[test]
    fn selects_asset_by_platform() {
        let assets = vec![
            asset("windows", "x86_64", "setup"),
            asset("linux", "x86_64", "deb"),
            asset("linux", "x86_64", "appimage"),
            asset("macos", "universal", "dmg"),
        ];
        assert_eq!(
            select_asset(&assets, "windows", "x86_64", "deb").map(|a| a.kind.as_str()),
            Some("setup")
        );
        assert_eq!(
            select_asset(&assets, "linux", "x86_64", "appimage").map(|a| a.kind.as_str()),
            Some("appimage")
        );
        assert_eq!(
            select_asset(&assets, "macos", "aarch64", "deb").map(|a| a.os.as_str()),
            Some("macos")
        );
        assert!(select_asset(&assets, "linux", "aarch64", "deb").is_none());
    }
}
