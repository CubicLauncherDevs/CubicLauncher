mod auth;
mod history;
mod io;
mod launch;
mod logging;

pub(crate) use auth::refresh_microsoft_token;
pub use history::{
    LogLine, crash_log_snapshot_exit_code, crash_log_snapshot_time, crash_run_history,
    get_log_history, remove_log_ring,
};
pub use launch::{LaunchMode, Launcher};
pub use logging::crash_log_snapshot_text;
pub(crate) use logging::{sanitize_log_line, sanitize_log_lines};

#[cfg(test)]
#[path = "../../tests/services/launcher.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/services/java_resolution.rs"]
mod java_resolution_tests;
