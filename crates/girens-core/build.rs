//! libmpv2-sys links `-lmpv` without telling the linker where to look. In the
//! Flatpak, libmpv lives in /app/lib, so ask pkg-config for the search path.

fn main() {
    // `page_player`: the interface plays and stands in for mpv, as the
    // page of a browser does and the application on iOS and macOS.
    println!("cargo:rustc-check-cfg=cfg(page_player)");
    // `chosen_player`: both are there, and which plays is chosen for every
    // item: mpv or the player of the interface, as on Android. On a
    // desktop the other one is only ever a Chromecast.
    println!("cargo:rustc-check-cfg=cfg(chosen_player)");
    let os = std::env::var("CARGO_CFG_TARGET_OS");
    let vendor = std::env::var("CARGO_CFG_TARGET_VENDOR");
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH");
    if arch.as_deref() == Ok("wasm32") || vendor.as_deref() == Ok("apple") {
        println!("cargo:rustc-cfg=page_player");
        return;
    }
    // For Android there is no pkg-config: whoever builds it says where the
    // library is (see `android/build-core.sh`).
    if os.as_deref() == Ok("android") {
        println!("cargo:rustc-cfg=chosen_player");
        return;
    }
    // Nor for Windows, where libmpv comes ready-made (see
    // `windows/build-core.ps1`).
    println!("cargo:rustc-cfg=chosen_player");
    if os.as_deref() == Ok("windows") {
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
