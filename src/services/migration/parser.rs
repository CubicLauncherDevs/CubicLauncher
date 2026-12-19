use std::{collections::HashMap, path::Path};

use serde::Deserialize;
use zellkern::{GameVersion, Loader};

#[derive(Debug, Deserialize)]
pub struct MmcPack {
    pub components: Vec<MmcComponent>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct MmcComponent {
    pub uid: String,
    #[serde(default)]
    pub version: String,
    #[serde(alias = "cachedVersion", default)]
    pub cached_version: Option<String>,
}

impl MmcComponent {
    pub fn effective_version(&self) -> Option<&str> {
        if !self.version.is_empty() {
            return Some(&self.version);
        }
        self.cached_version.as_deref().filter(|v| !v.is_empty())
    }
}

pub struct MultiMcInstanceMeta {
    pub original_name: String,
    pub icon_key: Option<String>,
    pub min_memory: Option<u32>,
    pub max_memory: Option<u32>,
}

pub fn parse_multimc_instance(path: &Path) -> Result<MultiMcInstanceMeta, String> {
    let cfg_content = std::fs::read_to_string(path.join("instance.cfg"))
        .map_err(|e| format!("No se pudo leer instance.cfg: {e}"))?;
    let cfg = parse_ini(&cfg_content);
    let original_name = cfg
        .general
        .get("name")
        .cloned()
        .unwrap_or_else(|| "Imported".to_string());
    let icon_key = cfg.general.get("iconKey").cloned();
    let min_memory = cfg
        .general
        .get("MinMemAlloc")
        .and_then(|v| v.parse::<u32>().ok());
    let max_memory = cfg
        .general
        .get("MaxMemAlloc")
        .and_then(|v| v.parse::<u32>().ok());
    Ok(MultiMcInstanceMeta {
        original_name,
        icon_key,
        min_memory,
        max_memory,
    })
}

pub fn read_mmc_pack(path: &Path) -> Option<MmcPack> {
    let content = std::fs::read_to_string(path.join("mmc-pack.json")).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn resolve_game_version(pack: &MmcPack) -> Option<GameVersion> {
    let mut mc_version: Option<String> = None;
    let mut loader: Option<Loader> = None;
    for component in &pack.components {
        let Some(version) = component.effective_version() else {
            continue;
        };
        match component.uid.as_str() {
            "net.minecraft" => mc_version = Some(version.to_string()),
            "net.fabricmc.fabric-loader" => {
                loader = Some(Loader::Fabric(version.to_string()));
            }
            "org.quiltmc.quilt-loader" => {
                loader = Some(Loader::Quilt(version.to_string()));
            }
            "net.minecraftforge" => {
                loader = Some(Loader::Forge(version.to_string()));
            }
            "net.neoforged" => {
                loader = Some(Loader::NeoForge(version.to_string()));
            }
            "org.lwjgl" | "org.lwjgl3" => {}
            _ => {}
        }
    }
    mc_version.map(|mc_version| GameVersion {
        mc_version,
        loader: loader.unwrap_or(Loader::Vanilla),
    })
}

#[derive(Debug, Default)]
pub struct IniFile {
    pub general: HashMap<String, String>,
}

pub fn parse_ini(content: &str) -> IniFile {
    let mut ini = IniFile::default();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            ini.general
                .insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    ini
}
