pub mod error;
pub mod forge;
pub mod identity;
pub mod launch_config;
pub mod loader;
pub mod manifest;
pub mod path_security;
pub mod resolvers;
pub mod version;

pub use error::Error;
pub use forge::{
    DataEntry, InstallProfile, LegacyInstallProfile, LegacyLibrary, LegacyVersionInfo, Processor,
    ProfileLibrary, maven_to_path, parse_maven_coord,
};
pub use identity::offline_uuid;
pub use launch_config::{LaunchConfig, LaunchConfigBuilder, QuickPlay};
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
