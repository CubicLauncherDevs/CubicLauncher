use std::path::PathBuf;

use cubic_ui::{app, assets};

fn main() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let static_dir = manifest_dir
        .ancestors()
        .nth(2)
        .expect("crates/ui must live inside the repository")
        .join("static");

    app::run(static_dir, assets::load_fonts);
}
