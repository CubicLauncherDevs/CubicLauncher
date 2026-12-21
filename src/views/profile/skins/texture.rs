use std::sync::{Arc, OnceLock};

use gpui::RenderImage;

use crate::services::i18n;

const USER_AGENT: &str = "CubicLauncher/27.0.1";
const MAX_TEXTURE_BYTES: usize = 8 * 1024 * 1024;
const MAX_TEXTURE_DIMENSION: u32 = 1024;
const CLEAR_ALPHA: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinModel {
    Classic,
    Slim,
}

impl SkinModel {
    pub fn from_variant(value: &str) -> Self {
        if value.eq_ignore_ascii_case("slim") {
            Self::Slim
        } else {
            Self::Classic
        }
    }

    pub fn from_model(value: &str) -> Self {
        if value.eq_ignore_ascii_case("slim") {
            Self::Slim
        } else {
            Self::Classic
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Slim => "slim",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum TextureSource {
    Url(String),
    File(String),
    Image(Arc<RenderImage>),
}

impl TextureSource {
    pub fn label(&self) -> String {
        match self {
            Self::Url(url) => url.clone(),
            Self::File(path) => path.clone(),
            Self::Image(_) => "data:".to_string(),
        }
    }

    pub fn is_embedded(&self) -> bool {
        match self {
            Self::Url(url) => url.starts_with("data:"),
            Self::File(_) => false,
            Self::Image(_) => true,
        }
    }
}

#[derive(Clone)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Texture {
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let image = image::load_from_memory(bytes)
            .map_err(|error| {
                i18n::t_params(
                    "userMenu.skinCape.imageDecodeError",
                    &[("error", &error.to_string())],
                )
            })?
            .to_rgba8();
        let (width, height) = image.dimensions();
        if width == 0 || height == 0 {
            return Err(i18n::t("userMenu.skinCape.imageEmpty"));
        }
        if width > MAX_TEXTURE_DIMENSION || height > MAX_TEXTURE_DIMENSION {
            return Err(i18n::t("userMenu.skinCape.imageTooLarge"));
        }
        Ok(Self {
            width,
            height,
            rgba: image.into_raw(),
        })
    }

    pub fn from_render_image(image: &RenderImage) -> Option<Self> {
        let size = image.size(0);
        let width = size.width.0.max(0) as u32;
        let height = size.height.0.max(0) as u32;
        if width == 0 || height == 0 {
            return None;
        }
        let bytes = image.as_bytes(0)?;
        if bytes.len() != (width * height * 4) as usize {
            return None;
        }
        let mut rgba = bytes.to_vec();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Some(Self {
            width,
            height,
            rgba,
        })
    }
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .expect("no se pudo crear el cliente HTTP de texturas")
    })
}

pub async fn load_url(url: &str) -> Result<Arc<Texture>, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err(i18n::t("userMenu.skinCape.textureUrlEmpty"));
    }
    let response = client()
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Error de red: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_TEXTURE_BYTES as u64)
    {
        return Err(i18n::t("userMenu.skinCape.textureTooLarge"));
    }
    let bytes = response.bytes().await.map_err(|error| {
        i18n::t_params(
            "userMenu.skinCape.textureReadError",
            &[("error", &error.to_string())],
        )
    })?;
    if bytes.is_empty() || bytes.len() > MAX_TEXTURE_BYTES {
        return Err(i18n::t("userMenu.skinCape.textureTooLarge"));
    }
    Texture::decode(&bytes).map(Arc::new)
}

pub fn load_file(path: &str) -> Result<Arc<Texture>, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|_| i18n::t_params("userMenu.skinCape.fileNotExists", &[("name", path)]))?;
    if !metadata.is_file() {
        return Err(i18n::t_params(
            "userMenu.skinCape.fileNotImage",
            &[("name", path)],
        ));
    }
    if metadata.len() > MAX_TEXTURE_BYTES as u64 {
        return Err(i18n::t("userMenu.skinCape.textureTooLarge"));
    }
    let bytes = std::fs::read(path).map_err(|error| {
        i18n::t_params(
            "userMenu.skinCape.fileReadError",
            &[("error", &error.to_string())],
        )
    })?;
    Texture::decode(&bytes).map(Arc::new)
}

pub fn render_image_from_rgba(mut rgba: Vec<u8>, width: u32, height: u32) -> Arc<RenderImage> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(width, height, rgba)
        .expect("el búfer RGBA coincide con sus dimensiones");
    Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))
}

struct Zone {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

struct ArmFace {
    shared: Zone,
    classic_only: Zone,
}

const ARM_FACES: [ArmFace; 4] = [
    ArmFace {
        shared: Zone {
            x: 52,
            y: 20,
            w: 2,
            h: 12,
        },
        classic_only: Zone {
            x: 54,
            y: 20,
            w: 2,
            h: 12,
        },
    },
    ArmFace {
        shared: Zone {
            x: 48,
            y: 16,
            w: 2,
            h: 4,
        },
        classic_only: Zone {
            x: 50,
            y: 16,
            w: 2,
            h: 4,
        },
    },
    ArmFace {
        shared: Zone {
            x: 44,
            y: 52,
            w: 2,
            h: 12,
        },
        classic_only: Zone {
            x: 46,
            y: 52,
            w: 2,
            h: 12,
        },
    },
    ArmFace {
        shared: Zone {
            x: 40,
            y: 48,
            w: 2,
            h: 4,
        },
        classic_only: Zone {
            x: 42,
            y: 48,
            w: 2,
            h: 4,
        },
    },
];

pub fn detect_skin_model(texture: &Texture) -> Option<SkinModel> {
    let width = texture.width as i32;
    let height = texture.height as i32;
    if width <= 0 || height <= 0 {
        return None;
    }
    let scale = ((width as f32 / 64.0).round() as i32).max(1);
    if ((height as f32 / scale as f32).round() as i32) < 64 {
        return Some(SkinModel::Classic);
    }
    let alpha_at = |x: i32, y: i32| -> u8 {
        let px = (x * scale + (scale >> 1)).clamp(0, width - 1);
        let py = (y * scale + (scale >> 1)).clamp(0, height - 1);
        let index = ((py * width + px) * 4 + 3) as usize;
        texture.rgba.get(index).copied().unwrap_or(0)
    };
    let has_pixels = |zone: &Zone| -> bool {
        for y in zone.y..zone.y + zone.h {
            for x in zone.x..zone.x + zone.w {
                if alpha_at(x, y) >= CLEAR_ALPHA {
                    return true;
                }
            }
        }
        false
    };
    if ARM_FACES.iter().any(|face| has_pixels(&face.classic_only)) {
        return Some(SkinModel::Classic);
    }
    if ARM_FACES.iter().any(|face| has_pixels(&face.shared)) {
        return Some(SkinModel::Slim);
    }
    None
}

pub fn can_use_skin_model(detected: Option<SkinModel>, target: SkinModel) -> bool {
    !(detected == Some(SkinModel::Slim) && target == SkinModel::Classic)
}
