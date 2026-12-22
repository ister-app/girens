//! libmpv2-sys links `-lmpv` without telling the linker where to look. In the
//! Flatpak, libmpv lives in /app/lib, so ask pkg-config for the search path.

fn main() {
    // For Android there is no pkg-config: whoever builds it says where the
    // library is (see `android/build-core.sh`).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        return;
    }
    // Nor for Windows, where libmpv comes ready-made (see
    // `windows/build-core.ps1`).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        return;
    }
    // A browser plays by itself.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        return;
    }
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
    match pkg_config::Config::new()
        .atleast_version("2.0")
        .probe("mpv")
    {
        Ok(_) => {}
        Err(err) => println!("cargo:warning=libmpv was not found through pkg-config: {err}"),
    }
}
