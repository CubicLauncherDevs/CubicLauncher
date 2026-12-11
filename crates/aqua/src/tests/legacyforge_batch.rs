use super::*;
use std::io::Write;

fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

fn read_zip(path: &Path) -> HashMap<String, Vec<u8>> {
    let file = std::fs::File::open(path).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut result = HashMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().to_string();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        result.insert(name, data);
    }
    result
}

fn input(
    path: &Path,
    order: u32,
    meta_inf: LegacyForgeMetaInf,
    duplicates: LegacyForgeDuplicates,
) -> LegacyForgeJarInput {
    LegacyForgeJarInput {
        path: path.to_path_buf(),
        order,
        meta_inf,
        duplicates,
    }
}

#[test]
fn applies_jar_mods_in_order_and_respects_policies() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base.jar");
    let mod1 = temp.path().join("mod1.zip");
    let mod2 = temp.path().join("mod2.zip");
    let output = temp.path().join("out.jar");
    write_zip(
        &base,
        &[
            ("a.txt", b"base"),
            ("dup.txt", b"base"),
            ("META-INF/MANIFEST.MF", b"base"),
        ],
    );
    write_zip(
        &mod1,
        &[
            ("a.txt", b"mod1"),
            ("dup.txt", b"mod1"),
            ("new.txt", b"one"),
            ("META-INF/MANIFEST.MF", b"mod1"),
        ],
    );
    write_zip(
        &mod2,
        &[
            ("a.txt", b"mod2"),
            ("new.txt", b"mod2"),
            ("added.txt", b"two"),
            ("META-INF/SIGNATURE.SF", b"sig"),
        ],
    );

    apply_jar_mods(
        &base,
        &[
            input(
                &mod1,
                0,
                LegacyForgeMetaInf::Preserve,
                LegacyForgeDuplicates::Replace,
            ),
            input(
                &mod2,
                1,
                LegacyForgeMetaInf::Exclude,
                LegacyForgeDuplicates::Skip,
            ),
        ],
        &output,
    )
    .unwrap();

    let entries = read_zip(&output);
    assert_eq!(entries["a.txt"], b"mod1");
    assert_eq!(entries["dup.txt"], b"mod1");
    assert_eq!(entries["new.txt"], b"one");
    assert_eq!(entries["added.txt"], b"two");
    assert_eq!(entries["META-INF/MANIFEST.MF"], b"mod1");
    assert!(!entries.contains_key("META-INF/SIGNATURE.SF"));
}

#[test]
fn output_is_deterministic() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base.jar");
    let mod1 = temp.path().join("mod1.zip");
    write_zip(&base, &[("a.txt", b"base")]);
    write_zip(&mod1, &[("b.txt", b"mod")]);
    let first = temp.path().join("first.jar");
    let second = temp.path().join("second.jar");
    let input = input(
        &mod1,
        0,
        LegacyForgeMetaInf::Preserve,
        LegacyForgeDuplicates::Replace,
    );
    apply_jar_mods(&base, std::slice::from_ref(&input), &first).unwrap();
    apply_jar_mods(&base, std::slice::from_ref(&input), &second).unwrap();
    assert_eq!(
        std::fs::read(&first).unwrap(),
        std::fs::read(&second).unwrap()
    );
}

#[test]
fn rejects_traversal_and_malformed_archives() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base.jar");
    write_zip(&base, &[("a.txt", b"base")]);

    let traversal = temp.path().join("traversal.zip");
    write_zip(&traversal, &[("../escape.txt", b"bad")]);
    let output = temp.path().join("out.jar");
    let result = apply_jar_mods(
        &base,
        &[input(
            &traversal,
            0,
            LegacyForgeMetaInf::Preserve,
            LegacyForgeDuplicates::Replace,
        )],
        &output,
    );
    assert!(result.is_err());
    assert!(!output.exists());

    let malformed = temp.path().join("malformed.zip");
    std::fs::write(&malformed, b"not a zip").unwrap();
    let result = apply_jar_mods(
        &base,
        &[input(
            &malformed,
            0,
            LegacyForgeMetaInf::Preserve,
            LegacyForgeDuplicates::Replace,
        )],
        &output,
    );
    assert!(result.is_err());
}

#[test]
fn batch_rejects_unsafe_version_ids() {
    let temp = tempfile::tempdir().unwrap();
    let manifest: LegacyForgeManifest = serde_json::from_value(serde_json::json!({
        "formatVersion": 1,
        "uid": "net.minecraftforge",
        "name": "Forge",
        "version": "7.8.1.738",
        "mavenVersion": "1.5.2-7.8.1.738",
        "minecraft": "1.5.2",
        "releaseTime": "2013-06-17T09:35:38+00:00",
        "installMethod": "jar-mod",
        "requires": [{"uid": "net.minecraft", "equals": "1.5.2"}],
        "tweakers": [],
        "libraries": [],
        "jarMods": [{
            "name": "net.minecraftforge:forge:1.5.2-7.8.1.738:universal:zip",
            "url": "https://maven.minecraftforge.net/",
            "download": "https://maven.minecraftforge.net/forge.zip",
            "order": 0,
            "install": {"metaInf": "exclude", "duplicates": "replace"}
        }],
        "compatibility": {"metadata": "complete", "launchTested": false}
    }))
    .unwrap();
    assert!(LegacyForgeBatch::new(temp.path(), "../escape", manifest).is_err());
}
