#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;

use cubiclauncher::{app, assets, services::crash_report};

fn assets_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("CUBIC_ASSETS_DIR") {
        return PathBuf::from(path);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for candidate in [
            dir.join("resources").join("assets"),
            dir.join("..").join("Resources").join("assets"),
            dir.join("..")
                .join("share")
                .join("cubiclauncher")
                .join("assets"),
            dir.join("assets"),
        ] {
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--crash-handler") {
        let report = flag_value(&args, "--report").map(PathBuf::from);
        let loop_count = flag_value(&args, "--loop-count")
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        app::run_crash_handler(assets_dir(), assets::load_fonts, report, loop_count);
        return;
    }
    let supervised = args.iter().any(|arg| arg == "--crash-supervised");
    if supervised {
        crash_report::install_panic_hook(true);
    } else if let Some(code) = crash_report::run_supervisor() {
        std::process::exit(code);
    } else {
        crash_report::install_panic_hook(false);
    }
    crash_report::write_session(None);
    if crash_report::dev_crash_trigger().as_deref() == Some("early") {
        panic!("cubic crash test: early panic");
    }
    let launch_instance = flag_value(&args, "--launch");
    app::run(assets_dir(), assets::load_fonts, launch_instance);
}
