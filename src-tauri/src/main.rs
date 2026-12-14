// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if cubite::crash::is_launcher_child() {
        cubite::crash::prepare_launcher_child();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("no se pudo crear el runtime del launcher");
        runtime.block_on(async { cubite::run() });
    } else {
        cubite::crash::run_supervisor();
    }
}
