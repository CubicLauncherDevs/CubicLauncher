#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;

use cubiclauncher::{app, assets};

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

fn main() {
    app::run(assets_dir(), assets::load_fonts);
}
