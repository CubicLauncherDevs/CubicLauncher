use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use gpui::RenderImage;
use image::AnimationDecoder;
use sha1::{Digest, Sha1};

const USER_AGENT: &str = "CubicLauncher/27.0.1";
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_PACK_ICON_BYTES: usize = 8 * 1024 * 1024;
const MAX_PACK_ICON_DIMENSION: u32 = 8192;
const PACK_ICON_DIMENSION: u32 = 256;
const MAX_CACHED_IMAGES: usize = 32;
// Los iconos se muestran a <=112px y las imágenes de README a <=600px; decodificar
// a resolución completa (p. ej. 2000x2000 = 16MB por imagen) era el pico al abrir modales.
const MAX_DECODE_DIMENSION: u32 = 512;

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
    for pixel in frame.buffer_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

fn fit_frame(frame: image::Frame) -> image::Frame {
    let (width, height) = frame.buffer().dimensions();
    let longest = width.max(height);
    if longest <= MAX_DECODE_DIMENSION || frame.left() != 0 || frame.top() != 0 {
        return frame;
    }
    let scale = MAX_DECODE_DIMENSION as f32 / longest as f32;
    let target_width = ((width as f32 * scale).round() as u32).max(1);
    let target_height = ((height as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(
        frame.buffer(),
        target_width,
        target_height,
        image::imageops::FilterType::Triangle,
    );
    image::Frame::from_parts(resized, 0, 0, frame.delay())
}

fn decode_image(bytes: &[u8]) -> Option<Vec<image::Frame>> {
    if crate::assets::exceeds_dimension(bytes, 2048) {
        return None;
    }
    let format = image::guess_format(bytes).ok()?;
    match format {
        image::ImageFormat::Gif => {
            let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).ok()?;
            let frames: Vec<image::Frame> = decoder
                .into_frames()
                .filter_map(Result::ok)
                .map(|mut frame| {
                    swap_red_blue(&mut frame);
                    fit_frame(frame)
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
            for pixel in decoded.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            Some(vec![fit_frame(image::Frame::new(decoded))])
        }
        _ => {
            let mut decoded = image::load_from_memory_with_format(bytes, format)
                .ok()?
                .into_rgba8();
            for pixel in decoded.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            Some(vec![fit_frame(image::Frame::new(decoded))])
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

/// Descarga en grupos chicos: lanzar todas las URLs a la vez (página completa de
/// iconos o README) dispara el pico de red y de memoria al abrir el modal.
pub async fn fetch_images(urls: Vec<String>) -> Vec<(String, Option<Arc<RenderImage>>)> {
    let mut out = Vec::with_capacity(urls.len());
    for chunk in urls.chunks(4) {
        let fetched = futures::future::join_all(chunk.iter().cloned().map(|url| async move {
            let image = fetch_image(&url).await;
            (url, image)
        }))
        .await;
        out.extend(fetched);
    }
    out
}

pub async fn download_instance_icon(url: &str, instance_dir: &Path) -> Option<String> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let response = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .ok()?
        .get(url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    if response
        .content_length()
        .is_some_and(|size| size as usize > MAX_PACK_ICON_BYTES)
    {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_PACK_ICON_BYTES {
        return None;
    }
    let instance_dir = instance_dir.to_path_buf();
    crate::services::tasks::spawn_blocking(move || {
        normalize_and_store_pack_icon(&instance_dir, &bytes)
    })
    .await
    .ok()
    .flatten()
}

fn normalize_and_store_pack_icon(instance_dir: &Path, bytes: &[u8]) -> Option<String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PACK_ICON_DIMENSION);
    limits.max_image_height = Some(MAX_PACK_ICON_DIMENSION);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let (width, height) = reader.into_dimensions().ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    let image = image::load_from_memory(bytes).ok()?;
    let fitted = if width > PACK_ICON_DIMENSION || height > PACK_ICON_DIMENSION {
        let scale = PACK_ICON_DIMENSION as f32 / width.max(height) as f32;
        let target_width = ((width as f32 * scale).round() as u32).max(1);
        let target_height = ((height as f32 * scale).round() as u32).max(1);
        image::DynamicImage::ImageRgba8(image::imageops::resize(
            &image.to_rgba8(),
            target_width,
            target_height,
            image::imageops::FilterType::Lanczos3,
        ))
    } else {
        image
    };
    let mut png = Vec::new();
    fitted
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    let digest = Sha1::digest(&png);
    let hash = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let icons_dir = instance_dir.join("icons");
    std::fs::create_dir_all(&icons_dir).ok()?;
    let file_name = format!("icon_{hash}.png");
    let destination = icons_dir.join(&file_name);
    if !destination.is_file() {
        let mut temporary = tempfile::NamedTempFile::new_in(&icons_dir).ok()?;
        temporary.write_all(&png).ok()?;
        temporary.as_file().sync_all().ok()?;
        temporary.persist(&destination).ok()?;
    }
    if let Ok(entries) = std::fs::read_dir(&icons_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("icon_") && name != file_name {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    Some(format!("icons/{file_name}"))
}
