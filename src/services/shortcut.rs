use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShortcutTarget {
    Desktop,
    Applications,
}

#[derive(Clone, Debug)]
pub struct ShortcutEntry {
    pub target: ShortcutTarget,
    pub path: String,
    pub label: String,
}

pub fn create_instance_shortcuts(
    name: &str,
    uuid: &str,
    icon_png: Option<&[u8]>,
    targets: &[ShortcutTarget],
) -> Result<Vec<String>, String> {
    if targets.is_empty() {
        return Err("seleccioná al menos un destino".into());
    }
    let stem = shortcut_file_stem(name);
    let icon = materialize_icon(uuid, icon_png)?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let command = launcher_command()?;
    let mut created = Vec::with_capacity(targets.len());

    for target in targets {
        let dir = match target {
            ShortcutTarget::Desktop => desktop_dir()?,
            ShortcutTarget::Applications => applications_dir()?,
        };
        std::fs::create_dir_all(&dir)
            .map_err(|error| format!("No se pudo crear '{}': {error}", dir.display()))?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let path = write_shortcut(&dir, &stem, name, uuid, &icon, &command)?;
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let path = write_shortcut(&dir, &stem, name, uuid, &icon)?;
        created.push(path.to_string_lossy().to_string());
    }

    Ok(created)
}

pub fn list_instance_shortcuts(uuid: &str) -> Result<Vec<ShortcutEntry>, String> {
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

pub fn delete_instance_shortcut(uuid: &str, path: &str) -> Result<(), String> {
    let path = PathBuf::from(path);
    let Some(entry) = list_instance_shortcuts(uuid)?
        .into_iter()
        .find(|entry| Path::new(&entry.path) == path.as_path())
    else {
        return Err("El acceso directo ya no existe".to_string());
    };
    remove_shortcut(Path::new(&entry.path))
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

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn shortcut_matches(_path: &Path, _uuid: &str) -> bool {
    false
}

fn remove_shortcut(path: &Path) -> Result<(), String> {
    let result = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    result.map_err(|error| format!("No se pudo borrar '{}': {error}", path.display()))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct LaunchCommand {
    program: String,
    prefix_args: Vec<String>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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
    let dir = super::instances::cubic_home()
        .join("cache")
        .join("shortcuts");
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("No se pudo crear '{}': {error}", dir.display()))?;
    let path = dir.join(format!("{uuid}.{}", ICON_EXTENSION));
    std::fs::write(&path, convert_icon(png)).map_err(|error| format!("icono: {error}"))?;
    Ok(path)
}

#[cfg(target_os = "linux")]
const ICON_EXTENSION: &str = "png";
#[cfg(windows)]
const ICON_EXTENSION: &str = "ico";
#[cfg(target_os = "macos")]
const ICON_EXTENSION: &str = "icns";
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
const ICON_EXTENSION: &str = "png";

#[cfg(target_os = "linux")]
fn convert_icon(png: Option<&[u8]>) -> Vec<u8> {
    png.map(<[u8]>::to_vec)
        .unwrap_or_else(|| FALLBACK_ICON.to_vec())
}

#[cfg(not(target_os = "linux"))]
fn convert_icon(png: Option<&[u8]>) -> Vec<u8> {
    // Sin conversión a ico/icns en esta build: el bundle/enlace igual
    // funciona (icono genérico del sistema).
    let _ = png;
    FALLBACK_ICON.to_vec()
}

static FALLBACK_ICON: &[u8] = include_bytes!("../../assets/app-icons/128x128.png");

fn desktop_dir() -> Result<PathBuf, String> {
    let home =
        dirs::home_dir().ok_or_else(|| "No se pudo encontrar el directorio home".to_string())?;
    Ok(dirs::desktop_dir().unwrap_or_else(|| home.join("Desktop")))
}

#[cfg(target_os = "linux")]
fn applications_dir() -> Result<PathBuf, String> {
    let data_dir = dirs::data_dir().unwrap_or_else(|| {
        dirs::home_dir()
            .map(|home| home.join(".local/share"))
            .unwrap_or_default()
    });
    Ok(data_dir.join("applications"))
}

#[cfg(windows)]
fn applications_dir() -> Result<PathBuf, String> {
    let config_dir = dirs::config_dir()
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
    let home =
        dirs::home_dir().ok_or_else(|| "No se pudo encontrar el directorio home".to_string())?;
    Ok(home.join("Applications").join("CubicLauncher Instances"))
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn applications_dir() -> Result<PathBuf, String> {
    Err("Los accesos directos no están soportados en esta plataforma".into())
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
    _dir: &Path,
    _stem: &str,
    _name: &str,
    _uuid: &str,
    _icon: &Path,
) -> Result<PathBuf, String> {
    Err("Los accesos directos de Windows todavía no están soportados en esta build".into())
}

#[cfg(target_os = "macos")]
fn write_shortcut(
    dir: &Path,
    stem: &str,
    name: &str,
    uuid: &str,
    _icon: &Path,
    command: &LaunchCommand,
) -> Result<PathBuf, String> {
    let app = dir.join(format!("{stem}.app"));
    if app.exists() {
        std::fs::remove_dir_all(&app)
            .map_err(|error| format!("No se pudo reemplazar '{}': {error}", app.display()))?;
    }
    let contents = app.join("Contents");
    let macos = contents.join("MacOS");
    std::fs::create_dir_all(&macos)
        .map_err(|error| format!("No se pudo crear '{}': {error}", app.display()))?;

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

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn write_shortcut(
    _dir: &Path,
    _stem: &str,
    _name: &str,
    _uuid: &str,
    _icon: &Path,
) -> Result<PathBuf, String> {
    Err("Los accesos directos no están soportados en esta plataforma".into())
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
mod tests {
    #[cfg(target_os = "linux")]
    use super::quote_desktop_arg;
    use super::shortcut_file_stem;

    #[test]
    fn stem_sanitiza() {
        assert_eq!(
            shortcut_file_stem("Mi instancia: 1.21"),
            "Mi instancia_ 1.21"
        );
        assert_eq!(shortcut_file_stem("  ...  "), "CubicLauncher");
        assert_eq!(shortcut_file_stem("a/b\\c"), "a_b_c");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn quote_escapa() {
        assert_eq!(quote_desktop_arg("a b"), "\"a b\"");
        assert_eq!(quote_desktop_arg("50%"), "\"50%%\"");
        assert_eq!(quote_desktop_arg("$HOME"), "\"\\$HOME\"");
    }
}
