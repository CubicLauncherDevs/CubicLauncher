use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, LazyLock, Mutex};

use gpui::RenderImage;
use image::AnimationDecoder;

const USER_AGENT: &str = "CubicLauncher/27.0.1";
const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const MAX_CACHED_IMAGES: usize = 128;

static IMAGE_CACHE: LazyLock<Mutex<HashMap<String, Arc<RenderImage>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn cached_image(url: &str) -> Option<Arc<RenderImage>> {
    IMAGE_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(url)
        .cloned()
}

fn cache_image(url: String, image: Arc<RenderImage>) {
    let mut cache = IMAGE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= MAX_CACHED_IMAGES
        && let Some(key) = cache.keys().next().cloned()
    {
        cache.remove(&key);
    }
    cache.insert(url, image);
}

pub fn clear_memory_cache() {
    IMAGE_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

fn swap_red_blue(frame: &mut image::Frame) {
    for pixel in frame.buffer_mut().chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
}

fn decode_image(bytes: &[u8]) -> Option<Vec<image::Frame>> {
    let format = image::guess_format(bytes).ok()?;
    match format {
        image::ImageFormat::Gif => {
            let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).ok()?;
            let frames: Vec<image::Frame> = decoder
                .into_frames()
                .filter_map(Result::ok)
                .map(|mut frame| {
                    swap_red_blue(&mut frame);
                    frame
                })
                .collect();
            if frames.is_empty() {
                return None;
            }
            Some(frames)
        }
        image::ImageFormat::WebP => {
            let decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes)).ok()?;
            if decoder.has_animation() {
                let frames: Vec<image::Frame> = decoder
                    .into_frames()
                    .filter_map(Result::ok)
                    .map(|mut frame| {
                        swap_red_blue(&mut frame);
                        frame
                    })
                    .collect();
                if !frames.is_empty() {
                    return Some(frames);
                }
            }
            let mut decoded = image::load_from_memory_with_format(bytes, format)
                .ok()?
                .into_rgba8();
            for pixel in decoded.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
            Some(vec![image::Frame::new(decoded)])
        }
        _ => {
            let mut decoded = image::load_from_memory_with_format(bytes, format)
                .ok()?
                .into_rgba8();
            for pixel in decoded.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
            Some(vec![image::Frame::new(decoded)])
        }
    }
}

pub async fn fetch_image(url: &str) -> Option<Arc<RenderImage>> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    if let Some(image) = cached_image(url) {
        return Some(image);
    }
    let bytes = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(30))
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
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let frames = decode_image(&bytes)?;
    let image = Arc::new(RenderImage::new(frames));
    cache_image(url.to_string(), image.clone());
    Some(image)
}
