use std::io::Write as _;
use std::path::PathBuf;

use launchwerk::auth::{
    AccountType, MinecraftUser, microsoft::MicrosoftAuth, yggdrasil::YggdrasilAuth,
};
use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountView {
    pub username: String,
    pub uuid: String,
    pub user_type: String,
    pub yggdrasil_server_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountsSnapshot {
    pub users: Vec<AccountView>,
    pub active_idx: usize,
}

impl AccountsSnapshot {
    pub fn active(&self) -> Option<&AccountView> {
        self.users.get(self.active_idx)
    }
}

#[derive(Clone, Debug)]
pub struct DeviceCode {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Clone, Debug)]
pub struct YggdrasilServerInfo {
    pub server_name: String,
    pub skin_domains: Vec<String>,
    pub non_email_login: bool,
}

pub fn account_provider(user: &AccountView) -> &'static str {
    match user.user_type.as_str() {
        "Microsoft" => "premium",
        "Yggdrasil" => {
            if is_ely_account(user) {
                "ely"
            } else if is_cubic_auth_account(user) {
                "cubicAuth"
            } else {
                "authinject"
            }
        }
        _ => "offline",
    }
}

pub fn is_ely_account(user: &AccountView) -> bool {
    if user.user_type != "Yggdrasil" {
        return false;
    }
    let Some(server) = user.yggdrasil_server_url.as_deref() else {
        return false;
    };
    parse_server_url(server).is_some_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.port().is_none()
            && matches!(
                url.host_str(),
                Some("ely.by" | "www.ely.by" | "authserver.ely.by" | "account.ely.by")
            )
    })
}

fn is_cubic_auth_account(user: &AccountView) -> bool {
    if user.user_type != "Yggdrasil" {
        return false;
    }
    let Some(server) = user.yggdrasil_server_url.as_deref() else {
        return false;
    };
    parse_server_url(server).is_some_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.port().is_none()
            && url.host_str() == Some("auth.cubiclauncher.org")
    })
}

fn parse_server_url(server: &str) -> Option<url::Url> {
    let server = server.trim();
    if server.is_empty() {
        return None;
    }
    let normalized = if server.contains("://") {
        server.to_string()
    } else {
        format!("https://{server}")
    };
    url::Url::parse(&normalized).ok()
}

fn settings_path() -> PathBuf {
    crate::services::instances::cubic_home()
        .join("settings")
        .join("settings.cub")
}

fn read_settings_map() -> Map<String, Value> {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|content| serde_json::from_str::<Value>(&content).ok())
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default()
}

fn parse_users(document: &Map<String, Value>) -> Vec<MinecraftUser> {
    let mut users = document
        .get("user")
        .cloned()
        .and_then(|value| serde_json::from_value::<Vec<MinecraftUser>>(value).ok())
        .filter(|users| !users.is_empty())
        .unwrap_or_else(|| vec![MinecraftUser::cracked("Steve")]);
    for user in &mut users {
        user.ensure_offline_uuid();
    }
    users
}

fn parse_active_idx(document: &Map<String, Value>, user_count: usize) -> usize {
    let idx = document
        .get("active_user_idx")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(0);
    if user_count == 0 {
        0
    } else {
        idx.min(user_count - 1)
    }
}

fn load_users() -> (Map<String, Value>, Vec<MinecraftUser>, usize) {
    let document = read_settings_map();
    let users = parse_users(&document);
    let active_idx = parse_active_idx(&document, users.len());
    (document, users, active_idx)
}

fn write_users(
    mut document: Map<String, Value>,
    users: &[MinecraftUser],
    active_idx: usize,
) -> Result<(), String> {
    let users_value = serde_json::to_value(users)
        .map_err(|e| format!("No se pudo serializar el usuario: {e}"))?;
    document.insert("user".to_string(), users_value);
    document.insert("active_user_idx".to_string(), Value::from(active_idx));
    let bytes = serde_json::to_vec_pretty(&Value::Object(document))
        .map_err(|e| format!("No se pudo serializar la configuración: {e}"))?;

    let path = settings_path();
    let parent = path
        .parent()
        .ok_or_else(|| "Ruta de configuración inválida".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("No se pudo crear el directorio de configuración: {e}"))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("No se pudo escribir la configuración: {e}"))?;
    file.write_all(&bytes)
        .and_then(|()| file.as_file().sync_all())
        .map_err(|e| format!("No se pudo escribir la configuración: {e}"))?;
    file.persist(&path)
        .map_err(|e| format!("No se pudo guardar la configuración: {}", e.error))?;
    Ok(())
}

fn user_type_name(user_type: AccountType) -> &'static str {
    match user_type {
        AccountType::Cracked => "Cracked",
        AccountType::Microsoft => "Microsoft",
        AccountType::Yggdrasil => "Yggdrasil",
    }
}

fn account_view(user: &MinecraftUser) -> AccountView {
    AccountView {
        username: user.username.clone(),
        uuid: user.uuid.clone(),
        user_type: user_type_name(user.user_type).to_string(),
        yggdrasil_server_url: user.yggdrasil_server_url.clone(),
    }
}

fn snapshot_from(users: &[MinecraftUser], active_idx: usize) -> AccountsSnapshot {
    AccountsSnapshot {
        users: users.iter().map(account_view).collect(),
        active_idx,
    }
}

fn validate_username(name: &str) -> Result<(), String> {
    let valid = (3..=16).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    if valid {
        Ok(())
    } else {
        Err(
            "El nombre debe tener entre 3 y 16 caracteres y solo contener letras, números y guiones bajos (_)."
                .to_string(),
        )
    }
}

fn persist_authenticated_user(user: MinecraftUser) -> Result<AccountsSnapshot, String> {
    user.save_tokens()
        .map_err(|e| format!("No se pudieron guardar los tokens: {e}"))?;
    let (document, mut users, _) = load_users();
    let active_idx = if let Some(idx) = users.iter().position(|existing| existing.uuid == user.uuid)
    {
        users[idx] = user;
        idx
    } else {
        users.push(user);
        users.len() - 1
    };
    write_users(document, &users, active_idx)?;
    Ok(snapshot_from(&users, active_idx))
}

pub(crate) fn view_of(user: &MinecraftUser) -> AccountView {
    account_view(user)
}

pub(crate) fn find_user(uuid: &str) -> Option<MinecraftUser> {
    let (_, users, _) = load_users();
    users.into_iter().find(|user| user.uuid == uuid)
}

pub(crate) fn replace_user_by_uuid(user: &MinecraftUser) -> Result<(), String> {
    let (document, mut users, active_idx) = load_users();
    let Some(existing) = users.iter_mut().find(|existing| existing.uuid == user.uuid) else {
        return Ok(());
    };
    *existing = user.clone();
    write_users(document, &users, active_idx)
}

pub fn snapshot() -> AccountsSnapshot {
    let (_, users, active_idx) = load_users();
    snapshot_from(&users, active_idx)
}

pub fn add_offline(username: &str) -> Result<AccountsSnapshot, String> {
    validate_username(username)?;
    let (document, mut users, _) = load_users();
    let active_idx = if let Some(idx) = users
        .iter()
        .position(|user| user.user_type == AccountType::Cracked && user.username == username)
    {
        idx
    } else {
        users.push(MinecraftUser::cracked(username));
        users.len() - 1
    };
    write_users(document, &users, active_idx)?;
    Ok(snapshot_from(&users, active_idx))
}

pub fn switch_account(idx: usize) -> Result<AccountsSnapshot, String> {
    let (document, mut users, _) = load_users();
    if idx >= users.len() {
        return Err(format!(
            "Índice {} fuera de rango ({} usuarios)",
            idx,
            users.len()
        ));
    }
    if let Err(error) = users[idx].load_tokens() {
        eprintln!("Error cargando tokens: {error}");
    }
    write_users(document, &users, idx)?;
    Ok(snapshot_from(&users, idx))
}

pub fn remove_account(uuid: &str) -> Result<AccountsSnapshot, String> {
    let (document, mut users, mut active_idx) = load_users();
    let removed_idx = users.iter().position(|user| user.uuid == uuid);
    if let Some(idx) = removed_idx {
        if let Err(error) = users[idx].delete_tokens() {
            eprintln!("Error eliminando tokens: {error}");
        }
        users.retain(|user| user.uuid != uuid);
    }
    if let Some(idx) = removed_idx {
        if users.is_empty() {
            users.push(MinecraftUser::cracked("Steve"));
            active_idx = 0;
        } else if idx < active_idx || active_idx >= users.len() {
            active_idx = active_idx.saturating_sub(1);
        }
    }
    write_users(document, &users, active_idx)?;
    Ok(snapshot_from(&users, active_idx))
}

pub fn rename_account(idx: usize, name: &str) -> Result<AccountsSnapshot, String> {
    validate_username(name)?;
    let (document, mut users, active_idx) = load_users();
    let user_count = users.len();
    let Some(user) = users.get_mut(idx) else {
        return Err(format!(
            "Índice {} fuera de rango ({} usuarios)",
            idx, user_count
        ));
    };
    if user.user_type != AccountType::Cracked {
        return Err("Solo las cuentas sin conexión pueden cambiar de nombre".to_string());
    }
    user.username = name.to_string();
    write_users(document, &users, active_idx)?;
    Ok(snapshot_from(&users, active_idx))
}

pub fn logout_active() -> Result<AccountsSnapshot, String> {
    let (document, mut users, active_idx) = load_users();
    if let Some(user) = users.get(active_idx) {
        if let Err(error) = user.delete_tokens() {
            eprintln!("Error eliminando tokens: {error}");
        }
        let username = user.username.clone();
        users[active_idx] = MinecraftUser::cracked(username);
    }
    write_users(document, &users, active_idx)?;
    Ok(snapshot_from(&users, active_idx))
}

pub fn get_device_code() -> Result<DeviceCode, String> {
    let code = MicrosoftAuth::default()
        .get_device_code()
        .map_err(|e| format!("No se pudo obtener el código de dispositivo: {e}"))?;
    Ok(DeviceCode {
        user_code: code.user_code,
        device_code: code.device_code,
        verification_uri: code.verification_uri,
        expires_in: code.expires_in,
        interval: code.interval,
    })
}

pub async fn authenticate_with_device_code(
    device_code: String,
    interval: u64,
    expires_in: u64,
) -> Result<AccountsSnapshot, String> {
    open::that_detached("https://www.microsoft.com/link")
        .map_err(|e| format!("No se pudo abrir el navegador: {e}"))?;
    let user = tokio::task::spawn_blocking(move || {
        MicrosoftAuth::default()
            .authenticate_with_device_code(&device_code, interval, expires_in)
            .map_err(|e| format!("No se pudo iniciar sesión con Microsoft: {e}"))
    })
    .await
    .map_err(|e| format!("Error interno de autenticación: {e}"))??;
    persist_authenticated_user(user)
}

pub async fn yggdrasil_server_info(url: String) -> Result<YggdrasilServerInfo, String> {
    let auth = YggdrasilAuth::new()?;
    let api_root = auth.resolve_api_url(&url).await?;
    let metadata = auth.fetch_metadata(&api_root).await?;
    Ok(YggdrasilServerInfo {
        server_name: metadata.server_name,
        skin_domains: metadata.skin_domains,
        non_email_login: metadata.non_email_login,
    })
}

pub async fn yggdrasil_authenticate(
    server_url: String,
    username: String,
    password: String,
) -> Result<AccountsSnapshot, String> {
    let auth = YggdrasilAuth::new()?;
    let api_root = auth.resolve_api_url(&server_url).await?;
    let user = auth.authenticate(&api_root, &username, &password).await?;
    persist_authenticated_user(user)
}
