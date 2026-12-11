use super::*;

#[test]
fn stores_content_addressed_images_once() {
    let dir = tempfile::tempdir().unwrap();
    let first = store_in(dir.path(), b"png bytes", "png").unwrap();
    let second = store_in(dir.path(), b"png bytes", "png").unwrap();

    assert_eq!(first, second);
    assert_eq!(std::fs::read(&first).unwrap(), b"png bytes");
    assert_eq!(first.extension().unwrap(), "png");
}

#[test]
fn different_content_gets_a_different_file() {
    let dir = tempfile::tempdir().unwrap();
    let first = store_in(dir.path(), b"first", "png").unwrap();
    let second = store_in(dir.path(), b"second", "png").unwrap();

    assert_ne!(first, second);
    assert_eq!(std::fs::read(&second).unwrap(), b"second");
}

#[test]
fn rejects_empty_images() {
    let dir = tempfile::tempdir().unwrap();
    assert!(store_in(dir.path(), b"", "png").is_err());
}

#[test]
fn concurrent_writes_are_stored_whole() {
    let dir = tempfile::tempdir().unwrap();
    let handles: Vec<_> = (0..8u8)
        .map(|seed| {
            let dir = dir.path().to_path_buf();
            std::thread::spawn(move || {
                let bytes = vec![seed; 1024];
                (store_in(&dir, &bytes, "png").unwrap(), bytes)
            })
        })
        .collect();

    for handle in handles {
        let (path, bytes) = handle.join().unwrap();
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}
