use super::*;
use crate::resolvers::natives::natives_subdir_for_id;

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
fn platform_library_variants_keep_their_own_classpath_entry() {
    let manifest = VersionManifest::from_bytes(
        br#"{
        "id":"1.21.8","mainClass":"net.minecraft.client.main.Main",
        "libraries":[
            {"name":"com.github.oshi:oshi-core:6.6.5","downloads":{"artifact":{
                "path":"com/github/oshi/oshi-core/6.6.5/oshi-core-6.6.5.jar",
                "url":"https://libraries.minecraft.net/com/github/oshi/oshi-core/6.6.5/oshi-core-6.6.5.jar"}}},
            {"name":"com.github.oshi:oshi-core:6.6.5:macos","rules":[{"action":"allow","os":{"name":"osx"}}],
             "downloads":{"artifact":{
                "path":"com/github/oshi/oshi-core/6.6.5/oshi-core-6.6.5-macos.jar",
                "url":"https://libraries.minecraft.net/com/github/oshi/oshi-core/6.6.5/oshi-core-6.6.5-macos.jar"}}}
        ]
    }"#,
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let variant = |suffix: &str| {
        let path = dir
            .path()
            .join("com")
            .join("github")
            .join("oshi")
            .join("oshi-core")
            .join("6.6.5")
            .join(format!("oshi-core-6.6.5{suffix}.jar"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"jar").unwrap();
        path
    };
    let plain = variant("");
    let macos = variant("-macos");

    let classpath =
        crate::resolvers::ClasspathResolver::new(&manifest, "1.21.8", dir.path()).build();
    // En Windows el classpath usa `;` y cada ruta empieza por `C:`.
    let separator = if cfg!(windows) { ';' } else { ':' };
    let has = |path: &std::path::Path| {
        classpath
            .split(separator)
            .any(|entry| std::path::Path::new(entry) == path)
    };
    if cfg!(target_os = "macos") {
        assert!(
            has(&macos),
            "falta la variante de la plataforma: {classpath}"
        );
        assert!(!has(&plain));
    } else {
        assert!(has(&plain), "falta el artefacto principal: {classpath}");
        assert!(!has(&macos));
    }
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
fn natives_subdir_uses_the_base_version_id() {
    assert_eq!(natives_subdir_for_id("26.3"), "java");
    assert_eq!(natives_subdir_for_id("26.2-snapshot-5"), "java");
    assert_eq!(natives_subdir_for_id("27.0"), "java");
    assert_eq!(natives_subdir_for_id("1.21.1"), "");
    // Los ids de loader no son versiones de Minecraft: el llamador debe pasar
    // el id base resuelto, que sí se traduce correctamente.
    assert_eq!(natives_subdir_for_id("fabric-loader-0.16.0-26.3"), "");
}
