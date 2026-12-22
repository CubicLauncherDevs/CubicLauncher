use std::collections::HashMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose};
use gpui::RenderImage;
use image::{DynamicImage, ImageDecoder};
use launchwerk::auth::{
    AccountType, MinecraftUser, microsoft::MicrosoftAuth, yggdrasil::YggdrasilAuth,
};
use reqwest::{StatusCode, header::CONTENT_TYPE};
use serde::Deserialize;

use super::{accounts, i18n};

const USER_AGENT: &str = "CubicLauncher/27.0.1";
const MSA_SKIN_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const MSA_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const MSA_CAPE_URL: &str = "https://api.minecraftservices.com/minecraft/profile/capes/active";
const TOKEN_REFRESH_MARGIN_SECS: i64 = 10 * 60;
const MAX_SKIN_DIMENSION: u32 = 1024;
const MAX_SKIN_BYTES: usize = 8 * 1024 * 1024;
const MAX_SKIN_DECODE_BYTES: u64 = 16 * 1024 * 1024;
const SKIN_URL_MAX_BYTES: usize = 1024 * 1024;
const MAX_CAPE_BYTES: usize = 1024 * 1024;
const MAX_CAPE_WIDTH: u32 = 1024;

#[derive(Clone, Debug, Deserialize)]
pub struct ProfileSkin {
    pub id: String,
    pub state: String,
    pub url: String,
    pub variant: String,
    #[serde(default)]
    pub alias: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProfileCape {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub state: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CubicAuthCapes {
    pub capes: Vec<ProfileCape>,
    pub selected: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MinecraftProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub skins: Vec<ProfileSkin>,
    #[serde(default)]
    pub capes: Vec<ProfileCape>,
    #[serde(default)]
    pub profile_actions: Vec<String>,
}

#[derive(Clone, Default)]
pub struct SkinTextureProfile {
    pub model: String,
    pub image: Option<Arc<RenderImage>>,
    pub skin_url: Option<String>,
}

pub type ElySkinProfile = SkinTextureProfile;
pub type YggdrasilSkinProfile = SkinTextureProfile;

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(8)
            .build()
            .expect("Failed to create HTTP client")
    })
}

fn yggdrasil_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(8)
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() > 10 {
                    return attempt.error("too many redirects");
                }
                if attempt.url().scheme() == "http"
                    && attempt
                        .previous()
                        .last()
                        .is_some_and(|url| url.scheme() == "https")
                {
                    return attempt.error("refusing HTTPS to HTTP redirect");
                }
                attempt.follow()
            }))
            .build()
            .expect("Failed to create HTTP client")
    })
}

enum DownloadFailure {
    Request(reqwest::Error),
    Status(StatusCode),
    TooLarge,
    Read(reqwest::Error),
}

async fn download_bounded(
    client: &reqwest::Client,
    url: &str,
    limit: usize,
) -> Result<(StatusCode, Option<Vec<u8>>), DownloadFailure> {
    let mut response = client
        .get(url)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await
        .map_err(DownloadFailure::Request)?;
    let status = response.status();
    if matches!(status, StatusCode::NO_CONTENT | StatusCode::NOT_FOUND) {
        return Ok((status, None));
    }
    if !status.is_success() {
        return Err(DownloadFailure::Status(status));
    }
    if response
        .content_length()
        .is_some_and(|len| len > limit as u64)
    {
        return Err(DownloadFailure::TooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(DownloadFailure::Read)? {
        if chunk.len() > limit - bytes.len() {
            return Err(DownloadFailure::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((status, Some(bytes)))
}

fn into_render_image(mut rgba: image::RgbaImage) -> Arc<RenderImage> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]))
}

fn decode_skin_rgba(
    bytes: &[u8],
    invalid_prefix: &str,
    dimensions_message: &str,
) -> Result<image::RgbaImage, String> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(64);
    limits.max_image_height = Some(64);
    limits.max_alloc = Some(1024 * 1024);
    let decoder = image::codecs::png::PngDecoder::with_limits(Cursor::new(bytes), limits)
        .map_err(|e| format!("{invalid_prefix}: {e}"))?;
    if !matches!(decoder.dimensions(), (64, 32) | (64, 64)) {
        return Err(dimensions_message.to_string());
    }
    DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("{invalid_prefix}: {e}"))
        .map(|image| image.to_rgba8())
}

fn skin_render_image(
    bytes: &[u8],
    invalid_prefix: &str,
    dimensions_message: &str,
) -> Result<Arc<RenderImage>, String> {
    Ok(into_render_image(decode_skin_rgba(
        bytes,
        invalid_prefix,
        dimensions_message,
    )?))
}

fn validate_skin_png(
    bytes: &[u8],
    invalid_prefix: &str,
    dimensions_message: &str,
) -> Result<(), String> {
    decode_skin_rgba(bytes, invalid_prefix, dimensions_message).map(|_| ())
}

pub fn decode_image_bytes(bytes: &[u8]) -> Result<Arc<RenderImage>, String> {
    if bytes.len() > MAX_SKIN_BYTES {
        return Err("La imagen de skin supera el límite de 8 MiB".to_string());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SKIN_DIMENSION);
    limits.max_image_height = Some(MAX_SKIN_DIMENSION);
    limits.max_alloc = Some(MAX_SKIN_DECODE_BYTES);
    let mut decoder =
        image::codecs::png::PngDecoder::with_limits(Cursor::new(bytes), limits.clone())
            .map_err(|e| format!("La imagen no es un PNG válido: {e}"))?;
    limits
        .reserve(decoder.total_bytes())
        .and_then(|()| decoder.set_limits(limits))
        .map_err(|e| format!("No se pudo limitar la imagen: {e}"))?;
    let image = DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("No se pudo decodificar la imagen: {e}"))?
        .to_rgba8();
    Ok(into_render_image(image))
}

pub fn load_local_image(path: &str) -> Result<Arc<RenderImage>, String> {
    let path = PathBuf::from(path);
    let metadata = std::fs::metadata(&path)
        .map_err(|_| format!("El archivo '{}' no existe", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("El archivo '{}' no es una imagen", path.display()));
    }
    if metadata.len() > MAX_SKIN_BYTES as u64 {
        return Err("La imagen de skin supera el límite de 8 MiB".to_string());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Error leyendo archivo: {e}"))?;
    if bytes.len() > MAX_SKIN_BYTES {
        return Err("La imagen de skin supera el límite de 8 MiB".to_string());
    }
    decode_image_bytes(&bytes)
}

fn secure_texture_url(url: &str) -> String {
    match url.strip_prefix("http://textures.minecraft.net/") {
        Some(path) => format!("https://textures.minecraft.net/{path}"),
        None => url.to_string(),
    }
}

fn mojang_error_message(status: StatusCode, body: String) -> String {
    if body.trim().is_empty() {
        return format!("Error de Mojang (HTTP {})", status.as_u16());
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&body)
        && let Some(msg) = value
            .get("errorMessage")
            .or_else(|| value.get("message"))
            .or_else(|| value.get("error"))
            .and_then(|value| value.as_str())
    {
        return format!("{} (HTTP {})", msg, status.as_u16());
    }
    format!("{} (HTTP {})", body, status.as_u16())
}

fn load_microsoft_user(uuid: &str) -> Result<MinecraftUser, String> {
    let user = accounts::find_user(uuid)
        .ok_or_else(|| format!("No se encontró el usuario con UUID {uuid}"))?;
    if user.user_type != AccountType::Microsoft {
        return Err("Solo los usuarios de Microsoft pueden gestionar skins/capes".to_string());
    }
    Ok(user)
}

async fn refresh_microsoft_token(
    mut user: MinecraftUser,
    force: bool,
) -> Result<MinecraftUser, String> {
    if user.user_type != AccountType::Microsoft {
        return Ok(user);
    }
    if user.refresh_token.is_none()
        && let Err(error) = user.load_tokens()
    {
        eprintln!("No se pudieron cargar tokens de Microsoft: {error}");
    }
    if !force && user.access_token_is_fresh(TOKEN_REFRESH_MARGIN_SECS) {
        return Ok(user);
    }
    let Some(refresh_token) = user.refresh_token.clone() else {
        return Err("No hay un token de refresco disponible. Vuelve a iniciar sesión.".to_string());
    };
    let result = tokio::task::spawn_blocking(move || {
        MicrosoftAuth::default()
            .refresh_token(&refresh_token)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| {
        format!("El token de Microsoft no pudo refrescarse: {e}. Vuelve a iniciar sesión.")
    })?;
    match result {
        Ok(new_user) => {
            if let Err(error) = new_user.save_tokens() {
                eprintln!("Error guardando tokens de Microsoft: {error}");
            }
            accounts::replace_user_by_uuid(&new_user)?;
            Ok(new_user)
        }
        Err(error) => Err(format!(
            "El token de Microsoft no pudo refrescarse: {error}. Vuelve a iniciar sesión."
        )),
    }
}

async fn send_msa_request(
    uuid: &str,
    build: impl Fn(String) -> reqwest::RequestBuilder,
) -> Result<(StatusCode, String), String> {
    let mut user = load_microsoft_user(uuid)?;
    user.load_tokens()
        .map_err(|e| format!("No se pudieron cargar los tokens del usuario: {e}"))?;

    let response = build(user.access_token.clone())
        .send()
        .await
        .map_err(|e| format!("Error de red: {e}"))?;
    if response.status() == StatusCode::UNAUTHORIZED {
        let refreshed = refresh_microsoft_token(user, true).await?;
        let response = build(refreshed.access_token)
            .send()
            .await
            .map_err(|e| format!("Error de red: {e}"))?;
        let status = response.status();
        let body = response.text().await.map_err(|e| e.to_string())?;
        return Ok((status, body));
    }

    let status = response.status();
    let body = response.text().await.map_err(|e| e.to_string())?;
    Ok((status, body))
}

pub async fn minecraft_profile(uuid: &str) -> Result<MinecraftProfile, String> {
    let (status, body) = send_msa_request(uuid, |token| {
        http_client().get(MSA_PROFILE_URL).bearer_auth(token)
    })
    .await?;
    if !status.is_success() {
        return Err(mojang_error_message(status, body));
    }
    let mut profile: MinecraftProfile =
        serde_json::from_str(&body).map_err(|e| format!("Respuesta inválida: {e}"))?;
    for skin in &mut profile.skins {
        skin.url = secure_texture_url(&skin.url);
    }
    for cape in &mut profile.capes {
        cape.url = secure_texture_url(&cape.url);
    }
    Ok(profile)
}

struct MultipartBody {
    boundary: String,
    body: Vec<u8>,
}

impl MultipartBody {
    fn new() -> Self {
        Self {
            boundary: format!("----CubicLauncher{}", uuid::Uuid::new_v4().simple()),
            body: Vec::new(),
        }
    }

    fn text(&mut self, name: &str, value: &str) {
        let header = format!(
            "--{}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{}\r\n",
            self.boundary, name, value
        );
        self.body.extend_from_slice(header.as_bytes());
    }

    fn file(&mut self, name: &str, filename: &str, content_type: &str, bytes: &[u8]) {
        let header = format!(
            "--{}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
            self.boundary, name, filename, content_type
        );
        self.body.extend_from_slice(header.as_bytes());
        self.body.extend_from_slice(bytes);
        self.body.extend_from_slice(b"\r\n");
    }

    fn finish(mut self) -> (String, Vec<u8>) {
        let closing = format!("--{}--\r\n", self.boundary);
        self.body.extend_from_slice(closing.as_bytes());
        (
            format!("multipart/form-data; boundary={}", self.boundary),
            self.body,
        )
    }
}

async fn upload_skin_bytes(uuid: &str, bytes: Vec<u8>, model: &str) -> Result<(), String> {
    let mut form = MultipartBody::new();
    form.text("variant", &model.to_uppercase());
    form.file("file", "skin.png", "image/png", &bytes);
    let (content_type, body) = form.finish();

    let (status, response_body) = send_msa_request(uuid, |token| {
        http_client()
            .post(MSA_SKIN_URL)
            .bearer_auth(token)
            .header(CONTENT_TYPE, content_type.as_str())
            .body(body.clone())
    })
    .await?;
    if !status.is_success() {
        return Err(mojang_error_message(status, response_body));
    }
    Ok(())
}

pub async fn upload_skin_file(uuid: &str, file_path: &str, model: &str) -> Result<(), String> {
    let path = PathBuf::from(file_path);
    if !path.exists() {
        return Err(format!("El archivo '{}' no existe", file_path));
    }
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|e| format!("Error leyendo archivo: {e}"))?;
    upload_skin_bytes(uuid, bytes, model).await
}

async fn download_skin(skin_url: &str) -> Result<Vec<u8>, String> {
    let url = reqwest::Url::parse(skin_url).map_err(|e| format!("URL de skin no válida: {e}"))?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err("La URL de la skin debe ser http o https".to_string());
    }
    let mut response = http_client()
        .get(url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("No se pudo descargar la skin: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "No se pudo descargar la skin (HTTP {})",
            response.status()
        ));
    }
    let too_large = || "la skin pesa demasiado".to_string();
    if response
        .content_length()
        .is_some_and(|length| length > SKIN_URL_MAX_BYTES as u64)
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("Error leyendo la skin: {e}"))?
    {
        if chunk.len() > SKIN_URL_MAX_BYTES - bytes.len() {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("la skin no es un PNG".to_string());
    }
    Ok(bytes)
}

pub async fn upload_skin_url(uuid: &str, skin_url: &str, variant: &str) -> Result<(), String> {
    let bytes = download_skin(skin_url).await?;
    upload_skin_bytes(uuid, bytes, variant).await
}

pub async fn equip_cape(uuid: &str, cape_id: &str) -> Result<(), String> {
    let body = serde_json::json!({ "capeId": cape_id });
    let (status, response_body) = send_msa_request(uuid, |token| {
        http_client()
            .put(MSA_CAPE_URL)
            .bearer_auth(token)
            .json(&body)
    })
    .await?;
    if !status.is_success() {
        return Err(mojang_error_message(status, response_body));
    }
    Ok(())
}

pub async fn unequip_cape(uuid: &str) -> Result<(), String> {
    let (status, response_body) = send_msa_request(uuid, |token| {
        http_client().delete(MSA_CAPE_URL).bearer_auth(token)
    })
    .await?;
    if !status.is_success() {
        return Err(mojang_error_message(status, response_body));
    }
    Ok(())
}

fn avatar_from_skin_bytes(bytes: &[u8]) -> Result<Arc<RenderImage>, String> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SKIN_DIMENSION);
    limits.max_image_height = Some(MAX_SKIN_DIMENSION);
    limits.max_alloc = Some(MAX_SKIN_DECODE_BYTES);
    let mut decoder =
        image::codecs::png::PngDecoder::with_limits(Cursor::new(bytes), limits.clone())
            .map_err(|e| format!("Error decodificando imagen de skin: {e}"))?;
    let (width, height) = decoder.dimensions();
    if width == 0 || width % 64 != 0 || (height != width && height != width / 2) {
        return Err("La imagen de skin tiene dimensiones inesperadas".to_string());
    }
    limits
        .reserve(decoder.total_bytes())
        .and_then(|()| decoder.set_limits(limits))
        .map_err(|e| format!("Error limitando imagen de skin: {e}"))?;
    let image = DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("Error decodificando imagen de skin: {e}"))?
        .to_rgba8();

    let scale = width / 64;
    let head_size = 8 * scale;
    let head_x = 8 * scale;
    let head_y = 8 * scale;
    let hat_x = 40 * scale;
    let hat_y = 8 * scale;

    let mut head = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::new(head_size, head_size);
    for y in 0..head_size {
        for x in 0..head_size {
            let pixel = image.get_pixel(head_x + x, head_y + y);
            head.put_pixel(x, y, *pixel);
        }
    }
    for y in 0..head_size {
        for x in 0..head_size {
            let pixel = image.get_pixel(hat_x + x, hat_y + y);
            if pixel[3] > 0 {
                head.put_pixel(x, y, *pixel);
            }
        }
    }

    let output_size = 128u32;
    let scaled = image::imageops::resize(
        &head,
        output_size,
        output_size,
        image::imageops::FilterType::Nearest,
    );
    Ok(into_render_image(scaled))
}

async fn render_head_image(skin_url: &str) -> Result<Arc<RenderImage>, String> {
    let url = reqwest::Url::parse(skin_url)
        .map_err(|e| format!("Error descargando skin: URL inválida: {e}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("La URL de la skin debe ser http o https".to_string());
    }
    let mut response = http_client()
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Error descargando skin: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Error descargando skin: HTTP {}",
            response.status()
        ));
    }
    if response
        .content_length()
        .is_some_and(|len| len > MAX_SKIN_BYTES as u64)
    {
        return Err("La descarga de skin supera el limite de 8 MiB".to_string());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("Error leyendo skin: {e}"))?
    {
        if chunk.len() > MAX_SKIN_BYTES - bytes.len() {
            return Err("La descarga de skin supera el limite de 8 MiB".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    avatar_from_skin_bytes(&bytes)
}

#[derive(Deserialize)]
struct YggdrasilProfileResponse {
    #[serde(default)]
    properties: Vec<YggdrasilProfileProperty>,
}

#[derive(Deserialize)]
struct YggdrasilProfileProperty {
    name: String,
    value: String,
}

#[derive(Default, Deserialize)]
struct YggdrasilTexturesPayload {
    #[serde(default)]
    textures: HashMap<String, YggdrasilTexture>,
}

#[derive(Deserialize)]
struct YggdrasilTexture {
    url: String,
    #[serde(default)]
    metadata: YggdrasilTextureMetadata,
}

#[derive(Default, Deserialize)]
struct YggdrasilTextureMetadata {
    model: Option<String>,
}

fn parse_yggdrasil_skin(body: &[u8]) -> Result<Option<(String, &'static str)>, String> {
    let profile: YggdrasilProfileResponse = serde_json::from_slice(body)
        .map_err(|e| format!("Respuesta de perfil Yggdrasil inválida: {e}"))?;
    let Some(encoded) = profile
        .properties
        .iter()
        .find(|property| property.name == "textures")
        .map(|property| property.value.as_str())
    else {
        return Ok(None);
    };
    let decoded = general_purpose::STANDARD
        .decode(encoded)
        .map_err(|e| format!("Texturas Yggdrasil inválidas: {e}"))?;
    let payload: YggdrasilTexturesPayload = serde_json::from_slice(&decoded)
        .map_err(|e| format!("Texturas Yggdrasil inválidas: {e}"))?;
    let Some(skin) = payload.textures.get("SKIN") else {
        return Ok(None);
    };
    let model = if skin.metadata.model.as_deref() == Some("slim") {
        "slim"
    } else {
        "classic"
    };
    Ok(Some((skin.url.clone(), model)))
}

async fn ely_download(url: &str, limit: usize) -> Result<Option<Vec<u8>>, String> {
    match download_bounded(http_client(), url, limit).await {
        Ok((_, bytes)) => Ok(bytes),
        Err(DownloadFailure::Request(e)) => Err(format!("Error de conexión con Ely.by: {e}")),
        Err(DownloadFailure::Status(status)) => Err(format!("Error de Ely.by (HTTP {status})")),
        Err(DownloadFailure::TooLarge) => {
            Err("La respuesta de Ely.by supera el tamaño permitido".to_string())
        }
        Err(DownloadFailure::Read(e)) => Err(e.to_string()),
    }
}

async fn ygg_download(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    match download_bounded(http_client(), url, limit).await {
        Ok((_, Some(bytes))) => Ok(bytes),
        Ok((status, None)) => Err(format!(
            "El servidor respondió HTTP {status} al pedir la textura"
        )),
        Err(DownloadFailure::Request(e)) => Err(format!("Error de conexión con el servidor: {e}")),
        Err(DownloadFailure::Status(status)) => Err(format!(
            "El servidor respondió HTTP {status} al pedir la textura"
        )),
        Err(DownloadFailure::TooLarge) => Err("La textura supera el tamaño permitido".to_string()),
        Err(DownloadFailure::Read(e)) => Err(e.to_string()),
    }
}

#[derive(Default, Deserialize)]
struct ElyTextures {
    #[serde(rename = "SKIN")]
    skin: Option<ElySkinTexture>,
}

#[derive(Deserialize)]
struct ElySkinTexture {
    #[serde(default)]
    metadata: ElySkinMetadata,
}

#[derive(Default, Deserialize)]
struct ElySkinMetadata {
    model: Option<String>,
}

pub async fn ely_skin_profile(uuid: &str) -> Result<ElySkinProfile, String> {
    let user = accounts::find_user(uuid).ok_or_else(|| "No se encontró la cuenta".to_string())?;
    if !accounts::is_ely_account(&accounts::view_of(&user)) {
        return Err("Esta cuenta no pertenece a Ely.by".to_string());
    }

    let name = urlencoding::encode(&user.username);
    let textures = ely_download(
        &format!("https://skinsystem.ely.by/textures/{name}"),
        64 * 1024,
    )
    .await?;
    let textures: ElyTextures = match textures {
        Some(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("Respuesta de Ely.by inválida: {e}"))?,
        None => ElyTextures::default(),
    };
    let model = if textures
        .skin
        .as_ref()
        .and_then(|skin| skin.metadata.model.as_deref())
        == Some("slim")
    {
        "slim"
    } else {
        "classic"
    };
    if textures.skin.is_none() {
        return Ok(SkinTextureProfile {
            model: model.to_string(),
            image: None,
            skin_url: None,
        });
    }

    let skin_url = format!("https://skinsystem.ely.by/skins/{name}.png");
    let image = match ely_download(&skin_url, MAX_SKIN_BYTES).await? {
        Some(bytes) => Some(skin_render_image(
            &bytes,
            "Skin de Ely.by inválida",
            "La skin de Ely.by debe medir 64x32 o 64x64",
        )?),
        None => None,
    };
    Ok(SkinTextureProfile {
        model: model.to_string(),
        skin_url: image.as_ref().map(|_| skin_url),
        image,
    })
}

fn load_yggdrasil_user(uuid: &str) -> Result<MinecraftUser, String> {
    let user = accounts::find_user(uuid).ok_or_else(|| "No se encontró la cuenta".to_string())?;
    if user.user_type != AccountType::Yggdrasil {
        return Err("Esta cuenta no usa un servidor Yggdrasil".to_string());
    }
    if user.yggdrasil_server_url.is_none() {
        return Err("La cuenta no tiene un servidor configurado".to_string());
    }
    Ok(user)
}

async fn api_root_for(user: &MinecraftUser) -> Result<String, String> {
    let server = user
        .yggdrasil_server_url
        .as_deref()
        .ok_or_else(|| "La cuenta no tiene un servidor configurado".to_string())?;
    let auth = YggdrasilAuth::new()?;
    let api_root = auth
        .resolve_api_url(server)
        .await
        .map_err(|e| format!("No se pudo conectar con el servidor: {e}"))?;
    if api_root.ends_with('/') {
        Ok(api_root)
    } else {
        Ok(format!("{api_root}/"))
    }
}

async fn fetch_yggdrasil_profile_body(
    api_root: &str,
    uuid: &str,
) -> Result<Option<Vec<u8>>, String> {
    let profile_url = format!(
        "{api_root}sessionserver/session/minecraft/profile/{}",
        uuid.replace('-', "")
    );
    let response = yggdrasil_client()
        .get(&profile_url)
        .send()
        .await
        .map_err(|e| format!("Error de red al obtener el perfil: {e}"))?;
    if matches!(
        response.status(),
        StatusCode::NO_CONTENT | StatusCode::NOT_FOUND
    ) {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!(
            "El servidor respondió HTTP {} al pedir el perfil",
            response.status()
        ));
    }
    let body = response
        .bytes()
        .await
        .map_err(|e| format!("Error leyendo el perfil: {e}"))?;
    Ok(Some(body.to_vec()))
}

async fn yggdrasil_skin_profile_for_user(
    user: MinecraftUser,
) -> Result<YggdrasilSkinProfile, String> {
    let api_root = api_root_for(&user).await?;
    let Some(body) = fetch_yggdrasil_profile_body(&api_root, &user.uuid).await? else {
        return Ok(SkinTextureProfile {
            model: "classic".to_string(),
            image: None,
            skin_url: None,
        });
    };
    let Some((skin_url, model)) = parse_yggdrasil_skin(&body)? else {
        return Ok(SkinTextureProfile {
            model: "classic".to_string(),
            image: None,
            skin_url: None,
        });
    };
    let bytes = ygg_download(&skin_url, MAX_SKIN_BYTES).await?;
    let image = skin_render_image(&bytes, "Skin inválida", "La skin debe medir 64x32 o 64x64")?;
    Ok(SkinTextureProfile {
        model: model.to_string(),
        image: Some(image),
        skin_url: Some(skin_url),
    })
}

pub async fn yggdrasil_skin_profile(uuid: &str) -> Result<YggdrasilSkinProfile, String> {
    let user = load_yggdrasil_user(uuid)?;
    yggdrasil_skin_profile_for_user(user).await
}

pub async fn cubic_auth_skin_profile(uuid: &str) -> Result<YggdrasilSkinProfile, String> {
    let user = accounts::find_user(uuid).ok_or_else(|| "No se encontró la cuenta".to_string())?;
    if accounts::account_provider(&accounts::view_of(&user)) != "cubicAuth" {
        return Err("Esta cuenta no pertenece a CubicAuth".to_string());
    }
    yggdrasil_skin_profile_for_user(user).await
}

async fn refresh_user_tokens(
    mut user: MinecraftUser,
    api_root: &str,
) -> Result<MinecraftUser, String> {
    let client_token = user
        .client_token
        .clone()
        .ok_or_else(|| "Tu sesión caducó. Volvé a iniciar sesión.".to_string())?;
    let access_token = user.access_token.clone();
    let profile_id = user.uuid.clone();
    let profile_name = user.username.clone();
    let auth = YggdrasilAuth::new()?;
    let refreshed = auth
        .refresh(
            api_root,
            &access_token,
            &client_token,
            &profile_id,
            &profile_name,
        )
        .await
        .map_err(|_| "Tu sesión caducó. Volvé a iniciar sesión.".to_string())?;
    if let Err(error) = refreshed.save_tokens() {
        eprintln!("No se pudieron guardar los tokens Yggdrasil: {error}");
    }
    user.access_token = refreshed.access_token;
    user.client_token = refreshed.client_token;
    Ok(user)
}

fn model_field(model: &str) -> &'static str {
    if model == "slim" { "slim" } else { "" }
}

fn server_error(status: StatusCode, body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body)
        && let Some(message) = value
            .get("errorMessage")
            .or_else(|| value.get("message"))
            .and_then(|value| value.as_str())
    {
        return format!("{message} (HTTP {})", status.as_u16());
    }
    format!("El servidor respondió HTTP {}", status.as_u16())
}

async fn send_profile_request(
    uuid: &str,
    method: reqwest::Method,
    form: Option<(String, Vec<u8>)>,
    path: &str,
) -> Result<String, String> {
    let mut user = load_yggdrasil_user(uuid)?;
    user.load_tokens()
        .map_err(|e| format!("No se pudieron cargar los tokens de la cuenta: {e}"))?;
    let api_root = api_root_for(&user).await?;
    let url = format!(
        "{api_root}api/user/profile/{}/{path}",
        uuid.replace('-', "")
    );

    for attempt in 0..2 {
        let mut request = yggdrasil_client()
            .request(method.clone(), &url)
            .bearer_auth(&user.access_token);
        if let Some((content_type, body)) = &form {
            request = request
                .header(CONTENT_TYPE, content_type.as_str())
                .body(body.clone());
        }
        let response = request
            .send()
            .await
            .map_err(|e| format!("Error de red: {e}"))?;
        let status = response.status();
        if status.is_success() {
            return response
                .text()
                .await
                .map_err(|e| format!("Error de red: {e}"));
        }
        let body = response.text().await.unwrap_or_default();
        if status == StatusCode::UNAUTHORIZED {
            if attempt == 0 {
                user = refresh_user_tokens(user, &api_root).await?;
                continue;
            }
            return Err("Tu sesión caducó. Volvé a iniciar sesión.".to_string());
        }
        if status == StatusCode::NOT_FOUND {
            return Err(
                "El servidor no permite cambiar la skin desde el launcher. Hacelo desde la web."
                    .to_string(),
            );
        }
        return Err(server_error(status, &body));
    }
    Err("No se pudo completar la operación".to_string())
}

fn is_catalog_url(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|url| {
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && matches!(url.host_str(), Some("mosaicary.com" | "www.mosaicary.com"))
    })
}

async fn put_skin(uuid: &str, bytes: Vec<u8>, model: &str) -> Result<(), String> {
    let model = model_field(model);
    let mut form = MultipartBody::new();
    form.text("model", model);
    form.file("file", "skin.png", "image/png", &bytes);
    let (content_type, body) = form.finish();
    send_profile_request(
        uuid,
        reqwest::Method::PUT,
        Some((content_type, body)),
        "skin",
    )
    .await
    .map(|_| ())
}

pub async fn upload_yggdrasil_skin(uuid: &str, file_path: &str, model: &str) -> Result<(), String> {
    let bytes = tokio::fs::read(file_path)
        .await
        .map_err(|e| format!("No se pudo leer la skin: {e}"))?;
    if bytes.len() > MAX_SKIN_BYTES {
        return Err("La skin supera el tamaño permitido".to_string());
    }
    validate_skin_png(&bytes, "Skin inválida", "La skin debe medir 64x32 o 64x64")?;
    put_skin(uuid, bytes, model).await
}

pub async fn upload_yggdrasil_skin_url(
    uuid: &str,
    skin_url: &str,
    model: &str,
) -> Result<(), String> {
    if !is_catalog_url(skin_url) {
        return Err("La skin del catálogo no es válida".to_string());
    }
    let bytes = ygg_download(skin_url, MAX_SKIN_BYTES).await?;
    validate_skin_png(&bytes, "Skin inválida", "La skin debe medir 64x32 o 64x64")?;
    put_skin(uuid, bytes, model).await
}

pub async fn delete_yggdrasil_skin(uuid: &str) -> Result<(), String> {
    send_profile_request(uuid, reqwest::Method::DELETE, None, "skin")
        .await
        .map(|_| ())
}

pub async fn cubic_auth_capes(uuid: &str) -> Result<CubicAuthCapes, String> {
    let body = send_profile_request(uuid, reqwest::Method::GET, None, "capes").await?;
    serde_json::from_str(&body).map_err(|e| format!("Respuesta de capas inválida: {e}"))
}

pub async fn select_cubic_auth_cape(uuid: &str, cape_id: Option<&str>) -> Result<(), String> {
    let body = serde_json::json!({ "capeId": cape_id }).to_string();
    send_profile_request(
        uuid,
        reqwest::Method::PUT,
        Some(("application/json".to_string(), body.into_bytes())),
        "cape",
    )
    .await
    .map(|_| ())
}

pub async fn delete_cubic_auth_cape(uuid: &str, cape_id: &str) -> Result<(), String> {
    send_profile_request(
        uuid,
        reqwest::Method::DELETE,
        None,
        &format!("capes/{cape_id}"),
    )
    .await
    .map(|_| ())
}

fn is_cape_size(width: u32, height: u32) -> bool {
    width > 0 && width <= MAX_CAPE_WIDTH && width.is_multiple_of(64) && height * 2 == width
}

fn validate_cape_png(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_CAPE_BYTES {
        return Err(i18n::t("userMenu.skinCape.capeTooLarge"));
    }
    let decoder = image::codecs::png::PngDecoder::new(Cursor::new(bytes)).map_err(|e| {
        i18n::t_params(
            "userMenu.skinCape.imageDecodeError",
            &[("error", &e.to_string())],
        )
    })?;
    let (width, height) = decoder.dimensions();
    if !is_cape_size(width, height) {
        return Err(i18n::t("userMenu.skinCape.capeSize"));
    }
    Ok(())
}

/// CubicAuth deja activa la capa recién subida, no hace falta seleccionarla después.
async fn post_cape(uuid: &str, bytes: Vec<u8>) -> Result<(), String> {
    validate_cape_png(&bytes)?;
    let mut form = MultipartBody::new();
    form.file("file", "cape.png", "image/png", &bytes);
    send_profile_request(uuid, reqwest::Method::POST, Some(form.finish()), "capes")
        .await
        .map(|_| ())
}

pub async fn upload_cubic_auth_cape(uuid: &str, file_path: &str) -> Result<(), String> {
    let bytes = tokio::fs::read(file_path).await.map_err(|e| {
        i18n::t_params(
            "userMenu.skinCape.fileReadError",
            &[("error", &e.to_string())],
        )
    })?;
    post_cape(uuid, bytes).await
}

pub async fn upload_cubic_auth_cape_url(uuid: &str, cape_url: &str) -> Result<(), String> {
    if !is_catalog_url(cape_url) {
        return Err(i18n::t("userMenu.skinCape.capeNotFromCatalog"));
    }
    post_cape(uuid, ygg_download(cape_url, MAX_CAPE_BYTES).await?).await
}

pub async fn avatar_image(uuid: &str) -> Option<Arc<RenderImage>> {
    let user = accounts::find_user(uuid)?;
    match user.user_type {
        AccountType::Microsoft => {
            let profile = minecraft_profile(uuid).await.ok()?;
            let active_skin = profile
                .skins
                .into_iter()
                .find(|skin| skin.state == "ACTIVE")?;
            render_head_image(&active_skin.url).await.ok()
        }
        AccountType::Yggdrasil => {
            let api_root = api_root_for(&user).await.ok()?;
            let body = fetch_yggdrasil_profile_body(&api_root, &user.uuid)
                .await
                .ok()??;
            let (skin_url, _) = parse_yggdrasil_skin(&body).ok()??;
            render_head_image(&skin_url).await.ok()
        }
        AccountType::Cracked => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acepta_solo_capas_multiplo_de_64x32() {
        assert!(is_cape_size(64, 32));
        assert!(is_cape_size(1024, 512));
        assert!(!is_cape_size(0, 0));
        assert!(!is_cape_size(64, 64));
        assert!(!is_cape_size(46, 22));
        assert!(!is_cape_size(2048, 1024));
    }

    #[test]
    fn lee_las_capas_de_cubic_auth() {
        let body = r#"{"capes":[{"id":"a","url":"https://auth.cubiclauncher.org/textures/1","createdAt":"2026-12-18T00:00:00.000Z"}],"selected":"a"}"#;
        let capes: CubicAuthCapes = serde_json::from_str(body).unwrap();
        assert_eq!(capes.capes[0].id, "a");
        assert_eq!(capes.selected.as_deref(), Some("a"));
    }
}
