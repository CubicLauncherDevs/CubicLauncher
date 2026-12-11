pub mod error;
pub mod forge;
pub mod identity;
pub mod launch_config;
pub mod legacyforge;
pub mod loader;
pub mod manifest;
pub mod path_security;
pub mod resolvers;
pub mod version;

pub use error::Error;
pub use forge::{
    DataEntry, InstallProfile, LegacyInstallProfile, LegacyLibrary, LegacyVersionInfo, Processor,
    ProfileLibrary, maven_path_string, maven_to_path, parse_maven_coord,
};
pub use identity::offline_uuid;
pub use launch_config::{LaunchConfig, LaunchConfigBuilder, QuickPlay};
pub use legacyforge::{
    LegacyForgeCompatibility, LegacyForgeComponentIndex, LegacyForgeDuplicates, LegacyForgeIndex,
    LegacyForgeInstallMethod, LegacyForgeJarMod, LegacyForgeJarModInstall, LegacyForgeJava,
    LegacyForgeLibrary, LegacyForgeManifest, LegacyForgeMetaInf, LegacyForgeVersionEntry,
    is_legacy_forge_version, is_legacy_minecraft, validate_maven_coordinate,
};
pub use loader::Loader;
pub use manifest::{
    Argument, ArgumentValue, AssetIndex, DownloadEntry, JavaVersion, Library, LibraryArtifact,
    LibraryDownloads, Natives, OsRule, Rule, RuleAction, VersionArgType, VersionDownloads,
    VersionManifest, VersionRange,
};
pub use resolvers::{
    ClasspathResolver, CommandBuilder, extract_jar, extract_natives, is_native_file,
};
pub use version::{
    GameVersion, MCVersion, ResolvedVersion, is_pre_1_6, parse_version, resolve_dependencies,
};
