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
