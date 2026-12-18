use std::borrow::Cow;
use std::path::PathBuf;

use gpui::{App, AssetSource, Result, SharedString};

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

pub fn load_fonts(cx: &App) -> bool {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!(
            "../../../../src/lib/assets/fonts/Cantarell-Regular.woff2"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../../src/lib/assets/fonts/Cantarell-Bold.woff2"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../../src/lib/assets/fonts/Cantarell-Italic.woff2"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../../src/lib/assets/fonts/Cantarell-BoldItalic.woff2"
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
