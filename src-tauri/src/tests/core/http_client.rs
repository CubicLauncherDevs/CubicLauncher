use super::*;

#[test]
fn upgrades_mojang_texture_urls_to_https() {
    assert_eq!(
        secure_texture_url("http://textures.minecraft.net/texture/abc?x=1"),
        "https://textures.minecraft.net/texture/abc?x=1"
    );
}

#[test]
fn leaves_other_urls_untouched() {
    for url in [
        "https://textures.minecraft.net/texture/abc",
        "http://example.com/skin.png",
        "data:image/png;base64,abc",
    ] {
        assert_eq!(secure_texture_url(url), url);
    }
}
