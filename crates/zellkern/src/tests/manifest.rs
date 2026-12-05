use super::*;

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
            "defaultUserJvm": null
        })
    );
    let libraries = resolved.libraries.unwrap();
    assert_eq!(libraries[0].name, "example:parent:1");
    assert_eq!(libraries[1].name, "example:child:1");
    assert_eq!(parent.libraries.unwrap().len(), 1);
    assert_eq!(child.libraries.unwrap().len(), 1);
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
