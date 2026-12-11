use std::sync::LazyLock;
use std::time::Duration;

pub const USER_AGENT: &str = "CubicLauncher/27.0.1";

/// Mojang entrega las texturas por HTTP y WKWebView bloquea subrecursos inseguros en macOS.
/// El mismo host sirve la textura por HTTPS.
pub fn secure_texture_url(url: &str) -> String {
    match url.strip_prefix("http://textures.minecraft.net/") {
        Some(path) => format!("https://textures.minecraft.net/{path}"),
        None => url.to_string(),
    }
}

pub static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(8)
        .build()
        .expect("Failed to create HTTP client")
});

#[derive(Debug)]
pub(crate) enum DownloadError {
    Request(reqwest::Error),
    Status(reqwest::StatusCode),
    TooLarge,
    Read(reqwest::Error),
}

/// Descarga acotada a `limit` bytes. `Ok((status, None))` corresponde a
/// 204/404, que cada caller interpreta según su protocolo.
pub(crate) async fn download_bytes(
    client: &reqwest::Client,
    url: &str,
    limit: usize,
) -> Result<(reqwest::StatusCode, Option<Vec<u8>>), DownloadError> {
    let mut response = client
        .get(url)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await
        .map_err(DownloadError::Request)?;
    let status = response.status();
    if matches!(
        status,
        reqwest::StatusCode::NO_CONTENT | reqwest::StatusCode::NOT_FOUND
    ) {
        return Ok((status, None));
    }
    if !status.is_success() {
        return Err(DownloadError::Status(status));
    }
    if response
        .content_length()
        .is_some_and(|len| len > limit as u64)
    {
        return Err(DownloadError::TooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(DownloadError::Read)? {
        if chunk.len() > limit - bytes.len() {
            return Err(DownloadError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((status, Some(bytes)))
}

pub static YGGDRASIL_HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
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
});

#[cfg(test)]
#[path = "../tests/core/http_client.rs"]
mod tests;
