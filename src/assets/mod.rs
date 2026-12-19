use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{App, AssetSource, RenderImage, Result, SharedString};

pub struct Assets {
    root: PathBuf,
}

impl Assets {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let path = self.root.join(path.trim_start_matches('/'));
        if !path.is_file() {
            return Ok(None);
        }
        std::fs::read(path)
            .map(|bytes| Some(Cow::Owned(bytes)))
            .map_err(Into::into)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let path = self.root.join(path.trim_start_matches('/'));
        let mut names = Vec::new();
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    names.push(SharedString::from(name.to_string()));
                }
            }
        }
        names.sort();
        Ok(names)
    }
}

const MAX_BACKGROUND_DIMENSION: u32 = 1024;
const MAX_SOURCE_DIMENSION: u32 = 2048;

/// True when the encoded image header declares a side over `max_dimension`.
/// Reading dimensions costs parsing the header only; decoding a huge image
/// just to shrink it afterwards spikes hundreds of MB transiently.
pub(crate) fn exceeds_dimension(bytes: &[u8], max_dimension: u32) -> bool {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .is_some_and(|(width, height)| width.max(height) > max_dimension)
}

pub fn load_background(path: &Path, blur: f32, brightness: f32) -> Option<Arc<RenderImage>> {
    let bytes = std::fs::read(path).ok()?;
    if exceeds_dimension(&bytes, MAX_SOURCE_DIMENSION) {
        return None;
    }
    let decoded = image::load_from_memory(&bytes).ok()?.into_rgba8();
    let (width, height) = decoded.dimensions();
    let max_dimension = width.max(height);
    let (mut processed, blur_scale) = if max_dimension > MAX_BACKGROUND_DIMENSION {
        let scale = MAX_BACKGROUND_DIMENSION as f32 / max_dimension as f32;
        let target_width = ((width as f32 * scale).round() as u32).max(1);
        let target_height = ((height as f32 * scale).round() as u32).max(1);
        let resized = image::imageops::resize(
            &decoded,
            target_width,
            target_height,
            image::imageops::FilterType::Triangle,
        );
        (resized, scale)
    } else {
        (decoded, 1.0)
    };
    if blur > 0.0 {
        processed = image::imageops::fast_blur(&processed, blur * blur_scale);
    }
    if (brightness - 1.0).abs() > f32::EPSILON {
        for pixel in processed.as_chunks_mut::<4>().0 {
            pixel[0] = (pixel[0] as f32 * brightness).round().clamp(0.0, 255.0) as u8;
            pixel[1] = (pixel[1] as f32 * brightness).round().clamp(0.0, 255.0) as u8;
            pixel[2] = (pixel[2] as f32 * brightness).round().clamp(0.0, 255.0) as u8;
        }
    }
    for pixel in processed.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(
        processed,
    )])))
}

pub fn load_fonts(cx: &App) -> bool {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/Cantarell-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Cantarell-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Cantarell-Italic.ttf")),
        Cow::Borrowed(include_bytes!(
            "../../assets/fonts/Cantarell-BoldItalic.ttf"
        )),
    ];
    match cx.text_system().add_fonts(fonts) {
        Ok(()) => true,
        Err(error) => {
            tracing::error!("No se pudieron cargar las fuentes: {error:#}");
            false
        }
    }
}
