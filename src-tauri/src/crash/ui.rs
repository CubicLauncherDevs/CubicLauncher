use super::report::CrashReport;
use super::{display_stamp, frontend_log_path, reports_dir, settings_language};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tauri::http::{Response, StatusCode, header};
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder};

const SCHEME: &str = "cubic-crash";
const MAX_FRONTEND_LOG: u64 = 512 * 1024;
const MAX_TECHNICAL_CHARS: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendError {
    pub kind: String,
    pub message: String,
    #[serde(default)]
    pub stack: Option<String>,
    #[serde(default)]
    pub fatal: bool,
}

pub(crate) fn append_frontend_error(
    path: &std::path::Path,
    error: &FrontendError,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::metadata(path).is_ok_and(|meta| meta.len() > MAX_FRONTEND_LOG) {
        let rotated = path.with_file_name("frontend-errors.1.log");
        let _ = std::fs::remove_file(&rotated);
        let _ = std::fs::rename(path, rotated);
    }
    let mut line = format!(
        "[{}] {} fatal={}\n{}\n",
        display_stamp(super::now_datetime()),
        truncate(&error.kind, 80),
        error.fatal,
        truncate(&error.message, 8 * 1024)
    );
    if let Some(stack) = &error.stack {
        line.push_str(&truncate(stack, 16 * 1024));
        line.push('\n');
    }
    let line = crate::core::sanitize::redact_log_line(&line);
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(line.as_bytes()))
}

#[tauri::command]
pub fn report_frontend_error(error: FrontendError) -> Result<(), String> {
    append_frontend_error(&frontend_log_path(), &error).map_err(|error| error.to_string())?;
    if error.fatal {
        super::session::mark_component("Frontend / WebView");
    }
    Ok(())
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_string();
    }
    value.chars().take(max).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiData {
    strings: serde_json::Value,
    reason: String,
    component: String,
    version: String,
    time: String,
    exit_code: String,
    incident: String,
    technical: String,
    report_path: Option<String>,
    report_available: bool,
    loop_warning: Option<String>,
    copy_text: String,
}

struct UiState {
    report_path: Option<PathBuf>,
    report_dir: PathBuf,
    args: Vec<OsString>,
    github_url: String,
}

fn strings_for(language: &str) -> serde_json::Value {
    let raw = if language.starts_with("en") {
        include_str!("../../../src/lib/i18n/en-US.json")
    } else {
        include_str!("../../../src/lib/i18n/es-ES.json")
    };
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|value| value.get("crashHandler").cloned())
        .unwrap_or_else(|| serde_json::json!({}))
}

fn string(strings: &serde_json::Value, key: &str) -> String {
    strings
        .get(key)
        .and_then(|value| value.as_str())
        .unwrap_or(key)
        .to_string()
}

fn data_script(data: &UiData) -> String {
    let json = serde_json::to_string(data)
        .unwrap_or_else(|_| "{\"strings\":{}}".into())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    format!("window.__CRASH_DATA__ = {json};")
}

fn body_for(path: &str, html: &str, css: &str, app: &str, data: &str) -> (Vec<u8>, &'static str) {
    match path {
        "/window.css" => (css.as_bytes().to_vec(), "text/css; charset=utf-8"),
        "/app.js" => (app.as_bytes().to_vec(), "text/javascript; charset=utf-8"),
        "/data.js" => (data.as_bytes().to_vec(), "text/javascript; charset=utf-8"),
        _ => (html.as_bytes().to_vec(), "text/html; charset=utf-8"),
    }
}

fn response(body: Vec<u8>, mime: &'static str) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "no-store")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn github_url(report: &CrashReport) -> String {
    let short = &report.incident_id[..report.incident_id.len().min(8)];
    let title = format!("Crash de CubicLauncher {} ({short})", report.version);
    let body = format!(
        "Motivo: {}\nComponente: {}\nSistema: {}\nCódigo de salida: {}\n\n\
         El reporte completo se generó localmente en el equipo. Adjúntalo manualmente si quieres compartirlo.",
        report.reason,
        report.component,
        std::env::consts::OS,
        report
            .exit_code
            .map(|code| code.to_string())
            .unwrap_or_else(|| "desconocido".into())
    );
    format!(
        "https://github.com/CubicLauncherDevs/CubicLauncher/issues/new?title={}&body={}",
        urlencoding::encode(&truncate(&title, 180)),
        urlencoding::encode(&truncate(&body, 1800))
    )
}

pub(crate) fn run_crash_window(
    report: CrashReport,
    args: Vec<OsString>,
    loop_count: u32,
) -> Result<(), String> {
    let language = settings_language();
    let strings = strings_for(&language);
    let title = string(&strings, "title");
    let unknown = string(&strings, "unknown");
    let loop_warning = (loop_count >= 3)
        .then(|| string(&strings, "loopWarning").replace("{count}", &loop_count.to_string()));
    let exit_code = report
        .exit_code
        .map(|code| code.to_string())
        .or_else(|| report.signal.clone())
        .unwrap_or_else(|| unknown.clone());
    let version = if report.commit == "desconocido" {
        report.version.clone()
    } else {
        format!("{} ({})", report.version, report.commit)
    };
    let technical = report.to_text();
    let technical = truncate(&technical, MAX_TECHNICAL_CHARS);
    let data = UiData {
        strings: strings.clone(),
        reason: report.reason.clone(),
        component: report.component.clone(),
        version,
        time: display_stamp(report.created_at),
        exit_code,
        incident: report.incident_id.clone(),
        technical,
        report_path: report
            .report_path
            .as_ref()
            .map(|path| path.display().to_string()),
        report_available: report.report_path.is_some(),
        loop_warning,
        copy_text: report.summary(),
    };
    let data = Arc::new(data_script(&data));
    let state = UiState {
        report_path: report.report_path.clone(),
        report_dir: reports_dir(),
        args,
        github_url: github_url(&report),
    };

    let html = Arc::new(include_str!("window.html"));
    let css = Arc::new(include_str!("window.css"));
    let app = Arc::new(include_str!("window.js"));
    let html_handler = html.clone();
    let css_handler = css.clone();
    let app_handler = app.clone();
    let data_handler = data.clone();

    let mut context = crate::core::webview::generate_context();
    context.config_mut().app.with_global_tauri = true;
    let app = tauri::Builder::default()
        .manage(state)
        .register_uri_scheme_protocol(SCHEME, move |_ctx, request| {
            let path = request.uri().path();
            let (body, mime) = body_for(
                path,
                &html_handler,
                &css_handler,
                &app_handler,
                &data_handler,
            );
            response(body, mime)
        })
        .invoke_handler(tauri::generate_handler![
            crash_restart,
            crash_open_report,
            crash_open_folder,
            crash_open_github,
            crash_close
        ])
        .setup(move |app| {
            let url = tauri::Url::parse(&format!("{SCHEME}://localhost/"))
                .map_err(|error| error.to_string())?;
            WebviewWindowBuilder::new(app, "crash", WebviewUrl::CustomProtocol(url))
                .title(title.clone())
                .inner_size(780.0, 640.0)
                .min_inner_size(560.0, 480.0)
                .resizable(true)
                .center()
                .build()
                .map_err(|error| error.to_string())?;
            Ok(())
        })
        .build(context)
        .map_err(|error| error.to_string())?;

    app.run(|app, event| {
        if let tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } = event
            && label == "crash"
        {
            app.exit(0);
        }
    });
    Ok(())
}

#[tauri::command]
fn crash_restart(app: AppHandle, state: tauri::State<'_, UiState>) -> Result<(), String> {
    let exe = tauri::process::current_binary(&tauri::Env::default())
        .or_else(|_| std::env::current_exe())
        .map_err(|error| error.to_string())?;
    Command::new(exe)
        .args(state.args.iter().skip(1))
        .spawn()
        .map_err(|error| error.to_string())?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn crash_open_report(state: tauri::State<'_, UiState>) -> Result<(), String> {
    let path = state
        .report_path
        .as_ref()
        .ok_or_else(|| "No hay un reporte escrito en disco".to_string())?;
    crate::commands::others::open_target(&path.display().to_string())
}

#[tauri::command]
fn crash_open_folder(state: tauri::State<'_, UiState>) -> Result<(), String> {
    crate::commands::others::open_target(&state.report_dir.display().to_string())
}

#[tauri::command]
fn crash_open_github(state: tauri::State<'_, UiState>) -> Result<(), String> {
    crate::commands::others::open_target(&state.github_url)
}

#[tauri::command]
fn crash_close(app: AppHandle) {
    app.exit(0);
}

pub(crate) fn fallback_notify(report: &CrashReport, open_folder: bool) {
    let title = "CubicLauncher ha dejado de funcionar";
    let path = report
        .report_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "No se pudo escribir el reporte".into());
    let text = format!(
        "{title}\n\nMotivo: {}\nComponente: {}\nReporte: {path}",
        report.reason, report.component
    );

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        use windows::core::HSTRING;
        let title = HSTRING::from(title);
        let text = HSTRING::from(text.as_str());
        unsafe {
            MessageBoxW(None, &text, &title, MB_OK | MB_ICONERROR);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "display dialog \"{}\" with title \"{}\" buttons {{\"OK\"}} default button 1 with icon stop",
            escape_applescript(&text),
            escape_applescript(title)
        );
        let _ = Command::new("osascript").args(["-e", &script]).status();
    }
    #[cfg(target_os = "linux")]
    {
        let zenity = Command::new("zenity")
            .args(["--error", "--title", title, "--text", &text])
            .status()
            .is_ok_and(|status| status.success());
        if !zenity {
            let kdialog = Command::new("kdialog")
                .args(["--title", title, "--error", &text])
                .status()
                .is_ok_and(|status| status.success());
            if !kdialog {
                let notify = Command::new("notify-send")
                    .args([title, &text])
                    .status()
                    .is_ok_and(|status| status.success());
                if !notify {
                    eprintln!("{text}");
                }
            }
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        eprintln!("{text}");
    }

    if open_folder {
        let dir = reports_dir();
        let _ = crate::commands::others::open_target(&dir.display().to_string());
    }
}

#[cfg(target_os = "macos")]
fn escape_applescript(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}
