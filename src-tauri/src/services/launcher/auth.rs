use crate::core::{AppError, AuthError};
use crate::services::SettingsManager;
use launchwerk::auth::{
    AccountType, MinecraftUser, microsoft::MicrosoftAuth, yggdrasil::YggdrasilAuth,
};
use tracing::{error, info, warn};

/// Margen de seguridad antes de la expiración del token de Minecraft: por
/// debajo de esto se refresca, para no arrancar el juego con una sesión que
/// caduque mientras carga.
const TOKEN_REFRESH_MARGIN_SECS: i64 = 10 * 60;

/// Refresca el token de Microsoft. Con `force = false` se salta el refresco
/// cuando el token guardado todavía es válido (el caso normal al lanzar).
pub(crate) async fn refresh_microsoft_token(
    mut user: MinecraftUser,
    force: bool,
) -> Result<MinecraftUser, AppError> {
    if user.user_type != AccountType::Microsoft {
        return Ok(user);
    }

    // Defensa: si el refresh_token no está cargado (p. ej. llamada desde otro
    // sitio), intentar recuperarlo desde el almacenamiento seguro.
    if user.refresh_token.is_none()
        && let Err(e) = user.load_tokens()
    {
        warn!("No se pudieron cargar tokens de Microsoft: {:?}", e);
    }

    // El token de Minecraft vale ~24 h. Si sigue vigente nos ahorramos las cinco
    // peticiones HTTP encadenadas del refresco (Microsoft → XBL → XSTS → MC),
    // que eran el mayor coste antes de arrancar el juego.
    if !force && user.access_token_is_fresh(TOKEN_REFRESH_MARGIN_SECS) {
        info!("Token de Microsoft vigente, se omite el refresco");
        return Ok(user);
    }

    let Some(refresh_token) = user.refresh_token.clone() else {
        warn!("No hay refresh token de Microsoft para {}.", user.username);
        return Err(AppError::Auth(AuthError::SessionExpired(
            "No hay un token de refresco disponible. Vuelve a iniciar sesión.".into(),
        )));
    };

    info!("Refrescando token de Microsoft...");
    let refresh_result = tokio::task::spawn_blocking(move || {
        MicrosoftAuth::default()
            .refresh_token(&refresh_token)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| AuthError::AuthFailed(e.to_string()))?;

    match refresh_result {
        Ok(new_user) => {
            info!("Token refrescado para {}", new_user.username);
            user = new_user;
            if let Err(e) = user.save_tokens() {
                warn!("Error guardando tokens: {:?}", e);
            }
            SettingsManager::write(|settings| {
                settings.set_user_by_uuid(&user);
            })?;
            SettingsManager::save().await?;
            Ok(user)
        }
        Err(e) => {
            error!("No se pudo refrescar el token de Microsoft: {}", e);
            Err(AppError::Auth(AuthError::SessionExpired(format!(
                "El token de Microsoft no pudo refrescarse: {}. Vuelve a iniciar sesión.",
                e
            ))))
        }
    }
}

pub(super) async fn refresh_yggdrasil_token(
    mut user: MinecraftUser,
) -> Result<MinecraftUser, AppError> {
    if user.user_type != AccountType::Yggdrasil {
        return Ok(user);
    }

    let server_url = match &user.yggdrasil_server_url {
        Some(url) => url.clone(),
        None => {
            warn!("URL del servidor Yggdrasil no configurada, no se puede refrescar token");
            return Err(AppError::Auth(AuthError::SessionExpired(
                "Falta la dirección del servidor de autenticación. Vuelve a iniciar sesión.".into(),
            )));
        }
    };

    // Load tokens from secure storage
    if let Err(e) = user.load_tokens() {
        warn!("Error cargando tokens Yggdrasil: {:?}", e);
        return Err(AppError::Auth(AuthError::SessionExpired(format!(
            "No se pudieron cargar los tokens Yggdrasil: {}. Vuelve a iniciar sesión.",
            e
        ))));
    }

    let client_token = user
        .client_token
        .clone()
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    info!("Validando token Yggdrasil...");
    let auth =
        YggdrasilAuth::new().map_err(|e| AppError::CoreError(crate::core::CoreError::Other(e)))?;
    let valid = auth
        .validate(&server_url, &user.access_token, &client_token)
        .await;

    if valid {
        info!("Token Yggdrasil válido");
        return Ok(user);
    }

    info!("Token Yggdrasil inválido, intentando refresh...");
    let refresh_result = auth
        .refresh(
            &server_url,
            &user.access_token,
            &client_token,
            &user.uuid,
            &user.username,
        )
        .await;

    match refresh_result {
        Ok(refreshed) => {
            info!("Token Yggdrasil refrescado para {}", refreshed.username);
            user = refreshed;
            user.yggdrasil_server_url = Some(server_url);
            if let Err(e) = user.save_tokens() {
                warn!("Error guardando tokens Yggdrasil: {:?}", e);
            }
            SettingsManager::write(|settings| {
                settings.set_user_by_uuid(&user);
            })?;
            SettingsManager::save().await?;
            Ok(user)
        }
        Err(e) => {
            error!("No se pudo refrescar token Yggdrasil: {}", e);
            Err(AppError::Auth(AuthError::SessionExpired(format!(
                "El token Yggdrasil no es válido y no pudo refrescarse: {}. Vuelve a iniciar sesión.",
                e
            ))))
        }
    }
}
