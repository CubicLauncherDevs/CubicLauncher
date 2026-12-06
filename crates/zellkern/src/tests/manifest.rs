use super::*;
use crate::resolvers::natives::natives_subdir_for_id;
use std::collections::HashMap;

#[test]
fn resolved_manifest_preserves_overrides_and_argument_order() {
    let parent = VersionManifest::from_bytes(
        br#"{
        "id":"1.21", "mainClass":"parent.Main",
        "minecraftArguments":"parent arguments",
        "arguments":{"jvm":["-Dparent=true"],"game":["--parent"]},
        "libraries":[{"name":"example:parent:1"}],
        "javaVersion":{"component":"java-runtime-delta","majorVersion":21}
    }"#,
    )
    .unwrap();
    let child = VersionManifest::from_bytes(
        br#"{
        "id":"1.21", "mainClass":"child.Main", "inheritsFrom":"1.21",
        "arguments":{"jvm":["-Dchild=true"],"game":["--child"]},
        "libraries":[{"name":"example:child:1"}]
    }"#,
    )
    .unwrap();

    let resolved = child.resolve(&parent);
    assert_eq!(resolved.main_class.as_deref(), Some("child.Main"));
    assert_eq!(
        resolved.minecraft_arguments.as_deref(),
        Some("parent arguments")
    );
    assert_eq!(resolved.java_major_version(), 21);
    assert_eq!(
        serde_json::to_value(resolved.arguments.unwrap()).unwrap(),
        serde_json::json!({
            "jvm":["-Dparent=true", "-Dchild=true"],
            "game":["--parent", "--child"],
            "default-user-jvm": null
        })
    );
    let libraries = resolved.libraries.unwrap();
    assert_eq!(libraries[0].name, "example:parent:1");
    assert_eq!(libraries[1].name, "example:child:1");
    assert_eq!(parent.libraries.unwrap().len(), 1);
    assert_eq!(child.libraries.unwrap().len(), 1);
}

#[test]
fn native_classifiers_map_to_the_architecture_they_target() {
    // El clasificador pelado es la build x86_64; ARM lleva sufijo explícito.
    assert_eq!(
        required_native_arch("org.lwjgl:lwjgl:3.4.3:natives-macos"),
        Some(NativeArch::X86_64)
    );
    assert_eq!(
        required_native_arch("org.lwjgl:lwjgl:3.4.3:natives-macos-arm64"),
        Some(NativeArch::Arm64)
    );
    assert_eq!(
        required_native_arch("org.lwjgl:lwjgl:3.4.3:natives-linux"),
        Some(NativeArch::X86_64)
    );
    assert_eq!(
        required_native_arch("org.lwjgl:lwjgl:3.4.3:natives-linux-aarch_64"),
        Some(NativeArch::Arm64)
    );
    assert_eq!(
        required_native_arch("org.lwjgl:lwjgl:3.4.3:natives-windows-x86"),
        Some(NativeArch::X86)
    );
    assert_eq!(
        required_native_arch("org.lwjgl:lwjgl:3.4.3:natives-windows-x86_64"),
        Some(NativeArch::X86_64)
    );
    // Sin clasificador reconocible no se restringe la arquitectura.
    assert_eq!(required_native_arch("cpw.mods:modlauncher:11.0.0"), None);
}

#[test]
fn plain_macos_native_is_not_selected_on_apple_silicon() {
    let lib: Library = serde_json::from_str(
        r#"{
            "name": "org.lwjgl:lwjgl:3.4.3:natives-macos",
            "downloads": {
                "artifact": {
                    "path": "org/lwjgl/lwjgl/3.4.3/lwjgl-3.4.3-natives-macos.jar"
                }
            },
            "rules": [{"action":"allow","os":{"name":"osx"}}]
        }"#,
    )
    .unwrap();
    assert_eq!(
        required_native_arch(&lib.name),
        Some(NativeArch::X86_64),
        "natives-macos debe clasificarse como x86_64, no como universal"
    );
    #[cfg(target_arch = "aarch64")]
    assert!(!lib.is_correct_arch());
}

#[test]
fn rule_without_os_allows() {
    let r: Rule = serde_json::from_str(r#"{"action":"allow"}"#).unwrap();
    assert!(r.action_if_matches().is_some());
}

#[test]
fn native_detection_by_path() {
    let lib: Library = serde_json::from_str(
        r#"{
            "name": "org.lwjgl:lwjgl:3.4.1:natives-linux",
            "downloads": {
                "artifact": {
                    "path": "org/lwjgl/lwjgl/3.4.1/lwjgl-3.4.1-natives-linux.jar",
                    "url": "https://libraries.minecraft.net/org/lwjgl/lwjgl/3.4.1/lwjgl-3.4.1-natives-linux.jar",
                    "sha1": "abc123",
                    "size": 12345
                }
            },
            "rules": [{"action":"allow","os":{"name":"linux"}}]
        }"#,
    )
    .unwrap();
    assert!(lib.is_native());
}

#[test]
#[cfg(target_os = "linux")]
fn allow_linux() {
    let r: Rule = serde_json::from_str(r#"{"action":"allow","os":{"name":"linux"}}"#).unwrap();
    assert!(r.evaluate());
}

#[test]
#[cfg(not(target_os = "linux"))]
fn disallow_linux_on_non_linux() {
    let r: Rule = serde_json::from_str(r#"{"action":"allow","os":{"name":"linux"}}"#).unwrap();
    assert!(!r.evaluate());
}

#[test]
fn parses_kebab_case_default_user_jvm_with_entries_without_rules() {
    let manifest = VersionManifest::from_bytes(
        br#"{
            "id":"26.3",
            "arguments":{
                "jvm":["-Djava.library.path=${natives_directory}/java"],
                "default-user-jvm":[{"value":["-Xms2G","-Xmx4G","-XX:+UseCompactObjectHeaders"]}]
            }
        }"#,
    )
    .unwrap();

    let defaults = manifest
        .arguments
        .expect("arguments parsed")
        .default_user_jvm
        .expect("default-user-jvm parsed");
    assert_eq!(
        defaults[0].get_if_applies(),
        ["-Xms2G", "-Xmx4G", "-XX:+UseCompactObjectHeaders"]
    );
}

#[test]
fn accepts_default_user_jvm_camel_case_alias() {
    let manifest = VersionManifest::from_bytes(
        br#"{"id":"1.21.1","arguments":{"defaultUserJvm":[{"value":"-Xmx2G"}]}}"#,
    )
    .unwrap();
    let defaults = manifest.arguments.unwrap().default_user_jvm.unwrap();
    assert_eq!(defaults[0].get_if_applies(), ["-Xmx2G"]);
}

#[test]
fn arguments_without_rules_always_apply() {
    let arg: Argument = serde_json::from_str(r#"{"value":["--flag","value"]}"#).unwrap();
    assert_eq!(arg.get_if_applies(), ["--flag", "value"]);
}

#[test]
fn feature_rules_require_the_feature_to_be_enabled() {
    let arg: Argument = serde_json::from_str(
        r#"{"rules":[{"action":"allow","features":{"is_quick_play_multiplayer":true}}],"value":["--quickPlayMultiplayer","host"]}"#,
    )
    .unwrap();

    assert!(arg.get_if_applies().is_empty());
    assert_eq!(
        arg.get_if_applies_with(&std::collections::HashMap::from([(
            "is_quick_play_multiplayer".to_string(),
            true
        )])),
        ["--quickPlayMultiplayer", "host"]
    );
    assert!(
        arg.get_if_applies_with(&std::collections::HashMap::from([(
            "is_quick_play_multiplayer".to_string(),
            false
        )]))
        .is_empty()
    );
}

#[test]
fn rules_are_evaluated_sequentially_and_the_last_match_wins() {
    let allow_then_deny: Argument = serde_json::from_str(
        r#"{"rules":[{"action":"allow"},{"action":"disallow","os":{"name":"linux"}}],"value":"--x"}"#,
    )
    .unwrap();
    let deny_then_allow: Argument = serde_json::from_str(
        r#"{"rules":[{"action":"disallow","os":{"name":"linux"}},{"action":"allow"}],"value":"--x"}"#,
    )
    .unwrap();

    #[cfg(target_os = "linux")]
    {
        assert!(allow_then_deny.get_if_applies().is_empty());
        assert_eq!(deny_then_allow.get_if_applies(), ["--x"]);
    }
    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(allow_then_deny.get_if_applies(), ["--x"]);
        assert_eq!(deny_then_allow.get_if_applies(), ["--x"]);
    }
}

#[test]
fn os_version_range_requires_a_known_compatible_build() {
    let min_rule: Rule = serde_json::from_str(
        r#"{"action":"allow","os":{"name":"windows","versionRange":{"min":"10.0.17134"}}}"#,
    )
    .unwrap();
    assert!(min_rule.condition_matches_for(
        "windows",
        "x86_64",
        Some("10.0.22631"),
        &HashMap::new()
    ));
    assert!(min_rule.condition_matches_for(
        "windows",
        "x86_64",
        Some("10.0.17134"),
        &HashMap::new()
    ));
    assert!(!min_rule.condition_matches_for(
        "windows",
        "x86_64",
        Some("10.0.15063"),
        &HashMap::new()
    ));
    assert!(!min_rule.condition_matches_for("windows", "x86_64", None, &HashMap::new()));

    let max_rule: Rule = serde_json::from_str(
        r#"{"action":"allow","os":{"name":"windows","versionRange":{"max":"10.0.17134"}}}"#,
    )
    .unwrap();
    assert!(max_rule.condition_matches_for(
        "windows",
        "x86_64",
        Some("10.0.15063"),
        &HashMap::new()
    ));
    assert!(!max_rule.condition_matches_for(
        "windows",
        "x86_64",
        Some("10.0.22631"),
        &HashMap::new()
    ));
}

#[test]
fn windows_default_user_jvm_picks_one_collector_per_build() {
    let manifest = VersionManifest::from_bytes(
        br#"{
            "id":"26.3",
            "arguments":{"default-user-jvm":[
                {"value":["-Xms2G","-Xmx4G","-XX:+UseCompactObjectHeaders"]},
                {"rules":[
                    {"action":"allow","os":{"name":"osx"}},
                    {"action":"allow","os":{"name":"linux"}},
                    {"action":"allow","os":{"name":"windows","versionRange":{"min":"10.0.17134"}}}
                ],"value":["-XX:+UseZGC"]},
                {"rules":[
                    {"action":"allow","os":{"name":"windows","versionRange":{"max":"10.0.17134"}}}
                ],"value":["-XX:+UnlockExperimentalVMOptions","-XX:+UseG1GC"]}
            ]}
        }"#,
    )
    .unwrap();
    let defaults = manifest.arguments.unwrap().default_user_jvm.unwrap();

    let collect = |version: Option<&str>| -> Vec<String> {
        defaults
            .iter()
            .flat_map(|arg| arg.get_if_applies_for("windows", "x86_64", version, &HashMap::new()))
            .collect()
    };

    let modern = collect(Some("10.0.22631"));
    assert!(modern.contains(&"-XX:+UseZGC".to_string()));
    assert!(!modern.contains(&"-XX:+UseG1GC".to_string()));

    let legacy = collect(Some("10.0.15063"));
    assert!(legacy.contains(&"-XX:+UseG1GC".to_string()));
    assert!(!legacy.contains(&"-XX:+UseZGC".to_string()));

    let unknown = collect(None);
    assert!(!unknown.contains(&"-XX:+UseZGC".to_string()));
    assert!(!unknown.contains(&"-XX:+UseG1GC".to_string()));
}

#[test]
fn natives_subdir_uses_the_base_version_id() {
    assert_eq!(natives_subdir_for_id("26.3"), "java");
    assert_eq!(natives_subdir_for_id("26.2-snapshot-5"), "java");
    assert_eq!(natives_subdir_for_id("27.0"), "java");
    assert_eq!(natives_subdir_for_id("1.21.1"), "");
    // Los ids de loader no son versiones de Minecraft: el llamador debe pasar
    // el id base resuelto, que sí se traduce correctamente.
    assert_eq!(natives_subdir_for_id("fabric-loader-0.16.0-26.3"), "");
}
