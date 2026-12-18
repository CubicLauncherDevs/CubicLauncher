use std::sync::Arc;

use gpui::RenderImage;

const USER_AGENT: &str = "CubicLauncher/27.0.1";

pub async fn fetch_image(url: &str) -> Option<Arc<RenderImage>> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    let bytes = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .ok()?
        .get(url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .await
        .ok()?;
    if bytes.is_empty() || bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    let mut decoded = image::load_from_memory(&bytes).ok()?.into_rgba8();
    for pixel in decoded.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(decoded)])))
}
