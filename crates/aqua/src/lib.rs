mod downloaders;
pub(crate) mod errors;
pub(crate) mod jre;
pub(crate) mod manifest;
pub mod optifine;
pub mod path_security;
pub mod progress;
pub mod provider;
pub(crate) mod types;
pub(crate) mod utilities;

pub use downloaders::{
    DownloadBatch, DownloadHandle, DownloadItemSpec, DownloadManager, FML_DIR, FabricBatch,
    ForgeBatch, ForgeVersionInfo, GenericBatch, JAR_MOD_DIR, JreBatch, LegacyForgeBatch,
    LegacyForgeJarInput, MinecraftBatch, NeoForgeBatch, NeoForgeVersionInfo, OptiFineBatch,
    QuiltBatch, SIDECAR, apply_jar_mods,
};
pub use errors::AquaError;
pub use jre::{ArchiveFormat, JrePackage, JreProviderChain, JreStatus, JreVendor};
pub use manifest::{resolve_version_data, resolve_version_data_official};
pub use progress::{DownloadProgress, DownloadReporter, DownloadStage, ProgressSender};
pub use provider::{DownloadProvider, download_provider, set_download_provider};
pub use types::*;
pub use utilities::{
    infer_java_version, java_runtime_preferences, parse_java_major_version, sha1_reader,
};
