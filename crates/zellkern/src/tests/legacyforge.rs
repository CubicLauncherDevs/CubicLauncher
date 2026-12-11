use super::*;

fn fixture(name: &str) -> LegacyForgeManifest {
    let text = match name {
        "1.1" => include_str!("fixtures/legacyforge/1.1-1.3.4.29.json"),
        "1.2.5" => include_str!("fixtures/legacyforge/1.2.5-3.4.9.171.json"),
        "1.3.1" => include_str!("fixtures/legacyforge/1.3.2-4.0.0.187.json"),
        "1.3.2" => include_str!("fixtures/legacyforge/1.3.2-4.0.0.188.json"),
        "1.4.7" => include_str!("fixtures/legacyforge/1.4.7-6.6.2.534.json"),
        "1.5.2" => include_str!("fixtures/legacyforge/1.5.2-7.8.1.738.json"),
        "1.6.4" => include_str!("fixtures/legacyforge/1.6.4-9.11.1.1345.json"),
        "1.7.2" => include_str!("fixtures/legacyforge/1.7.2-10.12.2.1161-mc172.json"),
        "1.7.10" => include_str!("fixtures/legacyforge/1.7.10-10.13.4.1614-1.7.10.json"),
        other => panic!("unknown fixture {other}"),
    };
    LegacyForgeManifest::from_bytes(text.as_bytes()).unwrap()
}

#[test]
fn real_manifests_deserialize_across_generations() {
    for name in [
        "1.1", "1.2.5", "1.3.1", "1.3.2", "1.4.7", "1.5.2", "1.6.4", "1.7.2", "1.7.10",
    ] {
        let manifest = fixture(name);
        assert_eq!(manifest.format_version, 1);
        assert_eq!(manifest.uid, "net.minecraftforge");
    }
}

#[test]
fn maven_version_identifies_early_131_builds() {
    let manifest = fixture("1.3.1");
    assert_eq!(manifest.minecraft, "1.3.1");
    assert_eq!(manifest.maven_version, "1.3.2-4.0.0.187");
    let entry = LegacyForgeVersionEntry {
        maven_version: manifest.maven_version.clone(),
        version: manifest.version.clone(),
        minecraft: manifest.minecraft.clone(),
        branch: manifest.branch.clone(),
        release_time: manifest.release_time.clone(),
        install_method: manifest.install_method,
        path: format!("versions/{}.json", manifest.maven_version),
        sha256: "0".repeat(64),
        size: 1,
        recommended: false,
        latest: false,
        compatibility: manifest.compatibility.clone(),
    };
    assert_eq!(entry.version_id(), "1.3.1-forge-1.3.2-4.0.0.187");
}

#[test]
fn branch_builds_keep_the_maven_suffix() {
    let manifest = fixture("1.7.2");
    assert_eq!(manifest.branch.as_deref(), Some("mc172"));
    let entry = LegacyForgeVersionEntry {
        maven_version: manifest.maven_version.clone(),
        version: manifest.version.clone(),
        minecraft: manifest.minecraft.clone(),
        branch: manifest.branch.clone(),
        release_time: manifest.release_time.clone(),
        install_method: manifest.install_method,
        path: format!("versions/{}.json", manifest.maven_version),
        sha256: "0".repeat(64),
        size: 1,
        recommended: true,
        latest: true,
        compatibility: manifest.compatibility.clone(),
    };
    assert_eq!(entry.version_id(), "1.7.2-forge-10.12.2.1161-mc172");
}

#[test]
fn early_jar_mods_keep_vanilla_main_class() {
    let manifest = fixture("1.3.2");
    assert!(manifest.main_class.is_none());
    assert!(manifest.tweakers.is_empty());
    let version = manifest.to_version_json("1.3.2-forge-4.0.0.188").unwrap();
    assert!(version.get("mainClass").is_none());
    assert_eq!(version["inheritsFrom"], "1.3.2");
}

#[test]
fn launchwrapper_builds_inject_declared_tweakers_once() {
    let manifest = fixture("1.5.2");
    let version = manifest.to_version_json("1.5.2-forge-7.8.1.738").unwrap();
    assert_eq!(version["mainClass"], "net.minecraft.launchwrapper.Launch");
    let arguments = version["minecraftArguments"].as_str().unwrap();
    assert_eq!(arguments.matches("--tweakClass").count(), 1, "{arguments}");
    assert!(arguments.contains("net.minecraftforge.legacy._1_5_2.LibraryFixerTweaker"));
    assert_eq!(version["javaVersion"]["majorVersion"], 8);
}

#[test]
fn installer_libraries_resolve_forge_artifacts() {
    let manifest = fixture("1.7.10");
    let version = manifest
        .to_version_json("1.7.10-forge-10.13.4.1614-1.7.10")
        .unwrap();
    assert_eq!(version["inheritsFrom"], "1.7.10");
    let libraries = version["libraries"].as_array().unwrap();
    let forge = libraries
        .iter()
        .find(|library| {
            library["name"] == "net.minecraftforge:forge:1.7.10-10.13.4.1614-1.7.10:universal"
        })
        .unwrap();
    assert_eq!(
        forge["downloads"]["artifact"]["path"],
        "net/minecraftforge/forge/1.7.10-10.13.4.1614-1.7.10/forge-1.7.10-10.13.4.1614-1.7.10-universal.jar"
    );
}

#[test]
fn selection_is_numeric_not_lexicographic() {
    for version in ["1.1", "1.2.5", "1.3.1", "1.7.10", "1.7"] {
        assert!(is_legacy_minecraft(version), "{version}");
    }
    for version in ["1.0", "1.8", "1.8.9", "1.10", "1.20.1", "26.2"] {
        assert!(!is_legacy_minecraft(version), "{version}");
    }
    assert!(is_legacy_forge_version("1.7.10-forge-10.13.4.1614-1.7.10"));
    assert!(!is_legacy_forge_version("1.8.9-forge-11.15.1.2318"));
}

#[test]
fn rejects_untrusted_manifests() {
    let mut manifest = fixture("1.5.2");
    manifest.format_version = 2;
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.5.2");
    manifest.libraries[0].download = "http://maven.minecraftforge.net/file.jar".into();
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.5.2");
    manifest.libraries[0].name = "org.example:bad/../../escape:1".into();
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.5.2");
    manifest.libraries[0].download = "https://evil.example/forge.jar".into();
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.5.2");
    manifest.minecraft_arguments = None;
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.6.4");
    manifest.installer.as_mut().unwrap().executable = true;
    assert!(manifest.validate().is_err());
}

#[test]
fn rejects_traversal_in_fml_filenames() {
    let mut manifest = fixture("1.3.2");
    manifest.fml_libraries[0].filename = Some("../escape.jar".into());
    assert!(manifest.validate().is_err());
}

#[test]
fn component_index_never_offers_discovered_builds() {
    let index = LegacyForgeComponentIndex {
        format_version: 1,
        name: "Forge".into(),
        uid: "net.minecraftforge".into(),
        versions: vec![],
        discovered: vec![LegacyForgeDiscovered {
            maven_version: "1.6.4-9.11.1.960".into(),
            version: "9.11.1.960".into(),
            minecraft: "1.6.4".into(),
            status: "artifact-missing".into(),
            reason: None,
        }],
    };
    index.validate().unwrap();
    assert!(index.version("1.6.4-forge-9.11.1.960").is_none());
}

#[test]
fn rejects_unsafe_jvm_arguments_and_class_names() {
    let mut manifest = fixture("1.5.2");
    manifest.jvm_arguments = vec!["-javaagent:/tmp/agent.jar".into()];
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.5.2");
    manifest.jvm_arguments = vec!["-XX:OnError=/bin/sh".into()];
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.5.2");
    manifest.jvm_arguments = vec!["-Djava.library.path=/tmp".into()];
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.5.2");
    manifest.jvm_arguments = vec!["-Dfml.ignoreInvalidMinecraftCertificates=true".into()];
    manifest.validate().unwrap();

    let mut manifest = fixture("1.5.2");
    manifest.main_class = Some("net.minecraft.launchwrapper.Launch --evil".into());
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.5.2");
    manifest.tweakers = vec!["cpw.mods.fml.common.launcher.FMLTweaker --evil".into()];
    assert!(manifest.validate().is_err());

    let mut manifest = fixture("1.7.10");
    manifest.inherits_from = Some("../escape".into());
    assert!(manifest.validate().is_err());
}

#[test]
fn component_index_rejects_duplicate_builds() {
    let manifest = fixture("1.6.4");
    let entry = LegacyForgeVersionEntry {
        maven_version: manifest.maven_version.clone(),
        version: manifest.version.clone(),
        minecraft: manifest.minecraft.clone(),
        branch: manifest.branch.clone(),
        release_time: manifest.release_time.clone(),
        install_method: manifest.install_method,
        path: format!("versions/{}.json", manifest.maven_version),
        sha256: "0".repeat(64),
        size: 1,
        recommended: false,
        latest: false,
        compatibility: manifest.compatibility.clone(),
    };
    let index = LegacyForgeComponentIndex {
        format_version: 1,
        name: "Forge".into(),
        uid: "net.minecraftforge".into(),
        versions: vec![entry.clone(), entry],
        discovered: vec![],
    };
    assert!(index.validate().is_err());
}
