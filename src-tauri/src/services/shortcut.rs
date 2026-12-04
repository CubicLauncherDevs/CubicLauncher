use crate::core::PathManager;
use crate::services::instance_manager::InstanceHandle;
use crate::services::launcher::LaunchMode;
use crate::services::{InstanceManager, Launcher};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ShortcutTarget {
    Desktop,
    Applications,
}

#[derive(Clone, Debug, Serialize)]
pub struct ShortcutEntry {
    pub target: ShortcutTarget,
    pub path: String,
    pub label: String,
}

pub async fn launch_instance_from_shortcut(uuid: &str) -> Result<(), String> {
    if uuid::Uuid::parse_str(uuid).is_err() {
        return Err(format!("UUID inválido: '{uuid}'"));
    }
    let manager = InstanceManager::try_get()
        .ok_or_else(|| "CubicLauncher todavía se está iniciando".to_string())?;
    let handle = manager
        .get_handle(uuid)
        .await
        .ok_or_else(|| "Instancia no encontrada".to_string())?;
    Launcher::get()
        .launch(handle, None, LaunchMode::Shortcut)
        .await
        .map_err(|error| error.to_string())
}

pub async fn create_instance_shortcuts(
    handle: &InstanceHandle,
    targets: &[ShortcutTarget],
) -> Result<Vec<String>, String> {
    if targets.is_empty() {
        return Err("seleccioná al menos un destino".into());
    }
    let name = handle.get_name().await.to_string();
    let uuid = handle.uuid.to_string();
    let icon_png = instance_icon_png(handle).await;
    let targets = targets.to_vec();
    tokio::task::spawn_blocking(move || create_shortcut_files(&name, &uuid, icon_png, &targets))
        .await
        .map_err(|error| error.to_string())?
}

pub async fn list_instance_shortcuts(uuid: &str) -> Result<Vec<ShortcutEntry>, String> {
    if uuid::Uuid::parse_str(uuid).is_err() {
        return Err(format!("UUID inválido: '{uuid}'"));
    }
    let uuid = uuid.to_string();
    tokio::task::spawn_blocking(move || discover_shortcuts(&uuid))
        .await
        .map_err(|error| error.to_string())?
}

pub async fn delete_instance_shortcut(uuid: &str, path: &str) -> Result<(), String> {
    if uuid::Uuid::parse_str(uuid).is_err() {
        return Err(format!("UUID inválido: '{uuid}'"));
    }
    let uuid = uuid.to_string();
    let path = PathBuf::from(path);
    tokio::task::spawn_blocking(move || {
        let Some(entry) = discover_shortcuts(&uuid)?
            .into_iter()
            .find(|entry| Path::new(&entry.path) == path.as_path())
        else {
            return Err("El acceso directo ya no existe".to_string());
        };
        remove_shortcut(Path::new(&entry.path))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn discover_shortcuts(uuid: &str) -> Result<Vec<ShortcutEntry>, String> {
    let mut found = Vec::new();
    for (target, dir) in [
        (ShortcutTarget::Desktop, desktop_dir()?),
        (ShortcutTarget::Applications, applications_dir()?),
    ] {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if shortcut_matches(&path, uuid) {
                found.push(ShortcutEntry {
                    target,
                    label: shortcut_label(&path),
                    path: path.to_string_lossy().to_string(),
                });
            }
        }
    }
    found.sort_by(|left, right| (left.target, &left.label).cmp(&(right.target, &right.label)));
    Ok(found)
}

fn shortcut_label(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

#[cfg(target_os = "linux")]
fn shortcut_matches(path: &Path, uuid: &str) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "desktop")
        && std::fs::read_to_string(path).is_ok_and(|content| content.contains(uuid))
}

#[cfg(windows)]
fn shortcut_matches(path: &Path, uuid: &str) -> bool {
    if path.extension().is_none_or(|extension| extension != "lnk") {
        return false;
    }
    std::fs::read(path).is_ok_and(|bytes| {
        let utf16: Vec<u8> = uuid.encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes
            .windows(uuid.len())
            .any(|window| window == uuid.as_bytes())
            || bytes.windows(utf16.len()).any(|window| window == utf16)
    })
}

#[cfg(target_os = "macos")]
fn shortcut_matches(path: &Path, uuid: &str) -> bool {
    path.extension().is_some_and(|extension| extension == "app")
        && std::fs::read_to_string(path.join("Contents/MacOS/Run.command"))
            .is_ok_and(|script| script.contains(uuid))
}

fn remove_shortcut(path: &Path) -> Result<(), String> {
    let result = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    result.map_err(|error| format!("No se pudo borrar '{}': {error}", path.display()))
}

async fn instance_icon_png(handle: &InstanceHandle) -> Option<Vec<u8>> {
    let icon = handle.get_icon_absolute().await?;
    let icon = icon.as_ref();
    if let Some(file) = icon.strip_prefix("/images/instances/") {
        return preset_icon(file).map(<[u8]>::to_vec);
    }
    tokio::fs::read(icon).await.ok()
}

fn create_shortcut_files(
    name: &str,
    uuid: &str,
    icon_png: Option<Vec<u8>>,
    targets: &[ShortcutTarget],
) -> Result<Vec<String>, String> {
    let stem = shortcut_file_stem(name);
    let icon = materialize_icon(uuid, icon_png.as_deref())?;
    let command = launcher_command()?;
    let mut created = Vec::with_capacity(targets.len());

    for target in targets {
        let dir = match target {
            ShortcutTarget::Desktop => desktop_dir()?,
            ShortcutTarget::Applications => applications_dir()?,
        };
        std::fs::create_dir_all(&dir)
            .map_err(|error| format!("No se pudo crear '{}': {error}", dir.display()))?;
        let path = write_shortcut(&dir, &stem, name, uuid, &icon, &command)?;
        created.push(path.to_string_lossy().to_string());
    }

    Ok(created)
}

struct LaunchCommand {
    program: String,
    prefix_args: Vec<String>,
}

fn launcher_command() -> Result<LaunchCommand, String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(appimage) = std::env::var("APPIMAGE")
            && !appimage.is_empty()
        {
            return Ok(LaunchCommand {
                program: appimage,
                prefix_args: Vec::new(),
            });
        }
        if let Ok(flatpak_id) = std::env::var("FLATPAK_ID")
            && !flatpak_id.is_empty()
        {
            return Ok(LaunchCommand {
                program: "flatpak".into(),
                prefix_args: vec!["run".into(), flatpak_id],
            });
        }
    }

    let executable =
        std::env::current_exe().map_err(|error| format!("ejecutable del launcher: {error}"))?;
    let program = executable.to_string_lossy().to_string();

    #[cfg(target_os = "macos")]
    if program.contains("/AppTranslocation/") {
        return Err("Ejecutá CubicLauncher desde Aplicaciones para crear accesos directos".into());
    }

    Ok(LaunchCommand {
        program,
        prefix_args: Vec::new(),
    })
}

fn shortcut_args(uuid: &str) -> Vec<String> {
    vec!["--launch".into(), uuid.into()]
}

fn shortcut_file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let stem = stem.trim_matches([' ', '.']);
    if stem.is_empty() {
        "CubicLauncher".into()
    } else {
        stem.to_string()
    }
}

fn materialize_icon(uuid: &str, png: Option<&[u8]>) -> Result<PathBuf, String> {
    let dir = PathManager::get().cache_subdir("shortcuts");
    let path = dir.join(format!("{uuid}.{ICON_EXTENSION}"));
    std::fs::write(&path, convert_icon(png)).map_err(|error| format!("icono: {error}"))?;
    Ok(path)
}

#[cfg(target_os = "linux")]
const ICON_EXTENSION: &str = "png";
#[cfg(windows)]
const ICON_EXTENSION: &str = "ico";
#[cfg(target_os = "macos")]
const ICON_EXTENSION: &str = "icns";

#[cfg(target_os = "linux")]
fn convert_icon(png: Option<&[u8]>) -> Vec<u8> {
    png.map(<[u8]>::to_vec)
        .unwrap_or_else(|| FALLBACK_ICON.to_vec())
}

#[cfg(windows)]
fn convert_icon(png: Option<&[u8]>) -> Vec<u8> {
    png.and_then(encode_ico)
        .unwrap_or_else(|| FALLBACK_ICON.to_vec())
}

#[cfg(target_os = "macos")]
fn convert_icon(png: Option<&[u8]>) -> Vec<u8> {
    png.and_then(encode_icns)
        .unwrap_or_else(|| FALLBACK_ICON.to_vec())
}

#[cfg(target_os = "linux")]
static FALLBACK_ICON: &[u8] = include_bytes!("../../icons/128x128.png");
#[cfg(windows)]
static FALLBACK_ICON: &[u8] = include_bytes!("../../icons/icon.ico");
#[cfg(target_os = "macos")]
static FALLBACK_ICON: &[u8] = include_bytes!("../../icons/icon.icns");

#[cfg(windows)]
fn encode_ico(png: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let mut out = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Ico)
        .ok()?;
    Some(out)
}

#[cfg(target_os = "macos")]
fn encode_icns(png: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let resized = image::imageops::resize(
        &image.to_rgba8(),
        512,
        512,
        image::imageops::FilterType::Lanczos3,
    );
    let icon =
        icns::Image::from_data(icns::PixelFormat::RGBA, 512, 512, resized.into_raw()).ok()?;
    let mut family = icns::IconFamily::new();
    family
        .add_icon_with_type(&icon, icns::IconType::RGBA32_512x512)
        .ok()?;
    let mut out = Vec::new();
    family.write(&mut out).ok()?;
    Some(out)
}

static PRESET_ICONS: &[(&str, &[u8])] = &[
    (
        "vanilla.png",
        include_bytes!("../../../static/images/instances/vanilla.png"),
    ),
    (
        "fabric.png",
        include_bytes!("../../../static/images/instances/fabric.png"),
    ),
    (
        "forge.png",
        include_bytes!("../../../static/images/instances/forge.png"),
    ),
    (
        "neoforged.png",
        include_bytes!("../../../static/images/instances/neoforged.png"),
    ),
    (
        "quilt.png",
        include_bytes!("../../../static/images/instances/quilt.png"),
    ),
    (
        "optifine.png",
        include_bytes!("../../../static/images/instances/optifine.png"),
    ),
    (
        "curseforge.png",
        include_bytes!("../../../static/images/instances/curseforge.png"),
    ),
    (
        "modth.png",
        include_bytes!("../../../static/images/instances/modth.png"),
    ),
];

fn preset_icon(file: &str) -> Option<&'static [u8]> {
    PRESET_ICONS
        .iter()
        .find(|(name, _)| *name == file)
        .map(|(_, bytes)| *bytes)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn home_dir() -> Result<PathBuf, String> {
    directories::UserDirs::new()
        .map(|dirs| dirs.home_dir().to_path_buf())
        .ok_or_else(|| "No se pudo encontrar el directorio home".to_string())
}

fn desktop_dir() -> Result<PathBuf, String> {
    let dirs = directories::UserDirs::new()
        .ok_or_else(|| "No se pudo encontrar el directorio home".to_string())?;
    Ok(dirs
        .desktop_dir()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dirs.home_dir().join("Desktop")))
}

#[cfg(target_os = "linux")]
fn applications_dir() -> Result<PathBuf, String> {
    let data_dir = match directories::BaseDirs::new() {
        Some(dirs) => dirs.data_dir().to_path_buf(),
        None => home_dir()?.join(".local/share"),
    };
    Ok(data_dir.join("applications"))
}

#[cfg(windows)]
fn applications_dir() -> Result<PathBuf, String> {
    let config_dir = directories::BaseDirs::new()
        .map(|dirs| dirs.config_dir().to_path_buf())
        .ok_or_else(|| "No se pudo encontrar el directorio de configuración".to_string())?;
    Ok(config_dir
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("CubicLauncher Instances"))
}

#[cfg(target_os = "macos")]
fn applications_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?
        .join("Applications")
        .join("CubicLauncher Instances"))
}

#[cfg(target_os = "linux")]
fn write_shortcut(
    dir: &Path,
    stem: &str,
    name: &str,
    uuid: &str,
    icon: &Path,
    command: &LaunchCommand,
) -> Result<PathBuf, String> {
    let path = dir.join(format!("{stem}.desktop"));
    let mut args = Vec::with_capacity(command.prefix_args.len() + 3);
    args.push(command.program.as_str());
    args.extend(command.prefix_args.iter().map(String::as_str));
    let launch_args = shortcut_args(uuid);
    args.extend(launch_args.iter().map(String::as_str));
    let exec = args
        .iter()
        .map(|arg| quote_desktop_arg(arg))
        .collect::<Vec<_>>()
        .join(" ");
    let content = format!(
        "[Desktop Entry]\nType=Application\nCategories=Game;\nTerminal=false\nName={}\nComment={}\nExec={exec}\nIcon={}\n",
        desktop_value(name),
        desktop_value(&format!("Abrir {name}")),
        icon.to_string_lossy()
    );
    std::fs::write(&path, content)
        .map_err(|error| format!("No se pudo escribir '{}': {error}", path.display()))?;
    set_executable(&path)?;
    Ok(path)
}

#[cfg(windows)]
fn write_shortcut(
    dir: &Path,
    stem: &str,
    name: &str,
    uuid: &str,
    icon: &Path,
    command: &LaunchCommand,
) -> Result<PathBuf, String> {
    let path = dir.join(format!("{stem}.lnk"));
    let target = PathBuf::from(&command.program);
    let working_dir = target.parent().unwrap_or_else(|| Path::new("."));
    let mut args = command.prefix_args.clone();
    args.extend(shortcut_args(uuid));
    let args = args
        .iter()
        .map(|arg| format!("\"{arg}\""))
        .collect::<Vec<_>>()
        .join(" ");
    create_windows_shortcut(
        &path,
        &target,
        &args,
        working_dir,
        icon,
        &format!("Abrir {name}"),
    )?;
    Ok(path)
}

#[cfg(windows)]
fn create_windows_shortcut(
    path: &Path,
    target: &Path,
    args: &str,
    working_dir: &Path,
    icon: &Path,
    description: &str,
) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize, IPersistFile,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{Interface, PCWSTR};

    fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
        value.encode_wide().chain(Some(0)).collect()
    }

    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|error| error.to_string())?;
        let result = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(
                &ShellLink,
                None::<&windows::core::IUnknown>,
                CLSCTX_INPROC_SERVER,
            )?;
            link.SetPath(PCWSTR(wide(target.as_os_str()).as_ptr()))?;
            link.SetArguments(PCWSTR(wide(std::ffi::OsStr::new(args)).as_ptr()))?;
            link.SetWorkingDirectory(PCWSTR(wide(working_dir.as_os_str()).as_ptr()))?;
            link.SetIconLocation(PCWSTR(wide(icon.as_os_str()).as_ptr()), 0)?;
            link.SetDescription(PCWSTR(wide(std::ffi::OsStr::new(description)).as_ptr()))?;
            let persist: IPersistFile = link.cast()?;
            persist.Save(PCWSTR(wide(path.as_os_str()).as_ptr()), true)
        })();
        CoUninitialize();
        result.map_err(|error| format!("No se pudo crear '{}': {error}", path.display()))
    }
}

#[cfg(target_os = "macos")]
fn write_shortcut(
    dir: &Path,
    stem: &str,
    name: &str,
    uuid: &str,
    icon: &Path,
    command: &LaunchCommand,
) -> Result<PathBuf, String> {
    let app = dir.join(format!("{stem}.app"));
    if app.exists() {
        std::fs::remove_dir_all(&app)
            .map_err(|error| format!("No se pudo reemplazar '{}': {error}", app.display()))?;
    }
    let contents = app.join("Contents");
    let macos = contents.join("MacOS");
    let resources = contents.join("Resources");
    std::fs::create_dir_all(&macos)
        .and_then(|_| std::fs::create_dir_all(&resources))
        .map_err(|error| format!("No se pudo crear '{}': {error}", app.display()))?;

    std::fs::copy(icon, resources.join("Icon.icns"))
        .map_err(|error| format!("No se pudo copiar el icono: {error}"))?;

    let mut args = command.prefix_args.clone();
    args.extend(shortcut_args(uuid));
    let script = format!(
        "#!/bin/bash\nexec {} {}\n",
        shell_quote(&command.program),
        args.iter()
            .map(|arg| shell_quote(arg))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let run = macos.join("Run.command");
    std::fs::write(&run, script)
        .map_err(|error| format!("No se pudo escribir '{}': {error}", run.display()))?;
    set_executable(&run)?;

    let plist = info_plist(name, uuid);
    std::fs::write(contents.join("Info.plist"), plist)
        .map_err(|error| format!("No se pudo escribir Info.plist: {error}"))?;
    Ok(app)
}

#[cfg(target_os = "macos")]
fn info_plist(name: &str, uuid: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
         <key>CFBundleDisplayName</key><string>{}</string>\n\
         <key>CFBundleName</key><string>{}</string>\n\
         <key>CFBundleExecutable</key><string>Run.command</string>\n\
         <key>CFBundleIdentifier</key><string>com.cubiclauncher.instance.{}</string>\n\
         <key>CFBundleIconFile</key><string>Icon</string>\n\
         <key>CFBundlePackageType</key><string>APPL</string>\n\
         <key>CFBundleShortVersionString</key><string>1.0</string>\n\
         </dict></plist>\n",
        xml_escape(name),
        xml_escape(name),
        uuid
    )
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = std::fs::metadata(path)
        .map_err(|error| format!("No se pudo leer '{}': {error}", path.display()))?
        .permissions();
    permissions.set_mode(permissions.mode() | 0o755);
    std::fs::set_permissions(path, permissions).map_err(|error| {
        format!(
            "No se pudo marcar '{}' como ejecutable: {error}",
            path.display()
        )
    })
}

#[cfg(target_os = "linux")]
fn quote_desktop_arg(arg: &str) -> String {
    let escaped = arg
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
        .replace('%', "%%");
    format!("\"{escaped}\"")
}

#[cfg(target_os = "linux")]
fn desktop_value(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

#[cfg(target_os = "macos")]
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(target_os = "macos")]
fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
#[path = "../tests/services/shortcut.rs"]
mod tests;
