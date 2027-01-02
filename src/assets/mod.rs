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
            tracing::warn!("Asset no encontrado en disco: {}", path.display());
            return Ok(None);
        }
        std::fs::read(path)
            .map(|bytes| Some(Cow::Owned(bytes)))
            .map_err(Into::into)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let path = self.root.join(path.trim_start_matches('/'));
        let mut names = Vec::new();
        match std::fs::read_dir(&path) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    if let Some(name) = entry.file_name().to_str() {
                        names.push(SharedString::from(name.to_string()));
                    }
                }
            }
            Err(error) => {
                tracing::warn!("No se pudo listar assets en {}: {error}", path.display());
            }
        }
        names.sort();
        Ok(names)
    }
}

const MAX_BACKGROUND_DIMENSION: u32 = 1024;
// El pico de memoria al decodificar lo acotan los píxeles totales, no el lado
// mayor: una foto común de 2560px no debe descartarse por su ancho.
const MAX_SOURCE_PIXELS: u64 = 40_000_000;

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

pub(crate) fn source_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
}

pub(crate) fn exceeds_pixel_limit(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS
}

pub fn load_background(path: &Path, blur: f32, brightness: f32) -> Option<Arc<RenderImage>> {
    let bytes = std::fs::read(path).ok()?;
    if let Some((width, height)) = source_dimensions(&bytes)
        && exceeds_pixel_limit(width, height)
    {
        tracing::warn!("fondo de tema omitido por tamaño: {path:?} ({width}x{height} píxeles)");
        return None;
    }
    let decoded = match image::load_from_memory(&bytes) {
        Ok(decoded) => decoded.into_rgba8(),
        Err(error) => {
            tracing::warn!("no se pudo decodificar el fondo de tema {path:?}: {error}");
            return None;
        }
    };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_limit_allows_common_wallpapers_and_rejects_huge_images() {
        assert!(!exceeds_pixel_limit(2560, 1440));
        assert!(!exceeds_pixel_limit(1920, 1080));
        assert!(exceeds_pixel_limit(8000, 8000));
        assert!(exceeds_pixel_limit(u32::MAX, u32::MAX));
    }

    #[test]
    fn source_dimensions_reads_the_header_without_decoding() {
        let image = image::DynamicImage::ImageRgba8(image::RgbaImage::new(3, 2));
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        assert_eq!(source_dimensions(bytes.get_ref()), Some((3, 2)));
        assert_eq!(source_dimensions(b"no es imagen"), None);
    }
}
