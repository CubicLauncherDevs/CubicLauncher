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

pub fn load_background(path: &Path, blur: f32, brightness: f32) -> Option<Arc<RenderImage>> {
    let bytes = std::fs::read(path).ok()?;
    let decoded = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let blurred = if blur > 0.0 {
        image::imageops::fast_blur(&decoded, blur)
    } else {
        decoded
    };
    let mut processed = blurred;
    if (brightness - 1.0).abs() > f32::EPSILON {
        for pixel in processed.pixels_mut() {
            pixel.0[0] = (pixel.0[0] as f32 * brightness).round().clamp(0.0, 255.0) as u8;
            pixel.0[1] = (pixel.0[1] as f32 * brightness).round().clamp(0.0, 255.0) as u8;
            pixel.0[2] = (pixel.0[2] as f32 * brightness).round().clamp(0.0, 255.0) as u8;
        }
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(processed)])))
}

pub fn load_fonts(cx: &App) -> bool {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!(
            "../../../../src/lib/assets/fonts/Cantarell-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../../src/lib/assets/fonts/Cantarell-Bold.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../../src/lib/assets/fonts/Cantarell-Italic.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../../src/lib/assets/fonts/Cantarell-BoldItalic.ttf"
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
