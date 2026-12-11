use super::*;

#[test]
fn strips_path_separators_and_control_characters_from_shortcut_names() {
    assert_eq!(shortcut_file_stem("My/Pack:1"), "My_Pack_1");
    assert_eq!(shortcut_file_stem("a\tb"), "a_b");
    assert_eq!(shortcut_file_stem("  ...  "), "CubicLauncher");
}

#[test]
fn shortcut_arguments_reference_the_instance_uuid() {
    assert_eq!(shortcut_args("1234"), vec!["--launch", "1234"]);
}

#[cfg(target_os = "macos")]
#[test]
fn encodes_a_preset_icon_to_icns() {
    let png = preset_icon("vanilla.png").expect("preset icon");
    let bytes = encode_icns(png).expect("encode icns");
    assert_eq!(&bytes[..4], b"icns");
}

#[cfg(target_os = "linux")]
#[test]
fn desktop_arguments_are_quoted_for_the_exec_key() {
    assert_eq!(
        quote_desktop_arg("/opt/My Game/launcher"),
        "\"/opt/My Game/launcher\""
    );
    assert_eq!(quote_desktop_arg("a\"b$c"), "\"a\\\"b\\$c\"");
}

#[cfg(target_os = "linux")]
#[test]
fn writes_a_desktop_entry_with_the_instance_uuid() {
    let dir = tempfile::tempdir().unwrap();
    let icon = dir.path().join("icon.png");
    std::fs::write(&icon, b"icon").unwrap();
    let command = LaunchCommand {
        program: "/opt/My Game/launcher".into(),
        prefix_args: vec!["run".into(), "com.example.Game".into()],
    };

    let path = write_shortcut(dir.path(), "My Pack", "My Pack", "uuid-1", &icon, &command).unwrap();
    let content = std::fs::read_to_string(path).unwrap();

    assert!(content.contains("Name=My Pack"));
    assert!(content.contains(
        "Exec=\"/opt/My Game/launcher\" \"run\" \"com.example.Game\" \"--launch\" \"uuid-1\""
    ));
}
