fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=assets/windows/cubiclauncher.rc");
    println!("cargo:rerun-if-changed=assets/app-icons/icon.ico");
    embed_resource::compile(
        "assets/windows/cubiclauncher.rc",
        embed_resource::ParamsIncludeDirs(["assets"]),
    )
    .manifest_optional()
    .unwrap();
}
