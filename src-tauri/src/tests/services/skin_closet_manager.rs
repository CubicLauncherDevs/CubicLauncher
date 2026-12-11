use super::*;

fn entry(url: &str) -> SkinClosetEntry {
    SkinClosetEntry {
        id: "skin".into(),
        url: url.into(),
        local_path: String::new(),
        variant: "classic".into(),
        alias: String::new(),
        saved_at: 0,
    }
}

#[test]
fn upgrades_saved_mojang_texture_urls() {
    let mut data = SkinClosetData::default();
    data.entries.insert(
        "uuid".into(),
        vec![
            entry("http://textures.minecraft.net/texture/abc"),
            entry("https://textures.minecraft.net/texture/def"),
            entry("data:image/png;base64,abc"),
        ],
    );

    data.secure_texture_urls();

    let urls: Vec<&str> = data.entries["uuid"]
        .iter()
        .map(|entry| entry.url.as_str())
        .collect();
    assert_eq!(
        urls,
        [
            "https://textures.minecraft.net/texture/abc",
            "https://textures.minecraft.net/texture/def",
            "data:image/png;base64,abc",
        ]
    );
}
