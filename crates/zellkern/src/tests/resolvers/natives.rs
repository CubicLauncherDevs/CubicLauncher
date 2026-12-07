use super::*;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

fn native_jar(name: &str, contents: &[u8]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(name, SimpleFileOptions::default()).unwrap();
    zip.write_all(contents).unwrap();
    zip.finish().unwrap().into_inner()
}

fn fixtures(contents: &[u8]) -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let jar = dir.path().join("natives.jar");
    std::fs::write(&jar, native_jar("windows/x64/glfw.dll", contents)).unwrap();
    let dest = dir.path().join("natives");
    std::fs::create_dir_all(&dest).unwrap();
    (dir, jar, dest)
}

#[test]
fn extraction_replaces_a_truncated_native() {
    let contents = b"MZ-lwjgl-glfw-native".repeat(64);
    let (_dir, jar, dest) = fixtures(&contents);
    std::fs::write(dest.join("glfw.dll"), &contents[..16]).unwrap();

    extract_jar(&jar, &dest).unwrap();

    assert_eq!(std::fs::read(dest.join("glfw.dll")).unwrap(), contents);
    let leftovers: Vec<_> = std::fs::read_dir(&dest)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".cubic-tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn extraction_replaces_a_native_with_the_same_size_but_wrong_content() {
    let contents = b"MZ-lwjgl-glfw-native".repeat(64);
    let (_dir, jar, dest) = fixtures(&contents);
    std::fs::write(dest.join("glfw.dll"), vec![0u8; contents.len()]).unwrap();

    extract_jar(&jar, &dest).unwrap();

    assert_eq!(std::fs::read(dest.join("glfw.dll")).unwrap(), contents);
}
