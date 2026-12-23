use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=app.ico");
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    let build_dir = out_dir
        .ancestors()
        .find(|path| path.file_name().and_then(|name| name.to_str()) == Some("build"))
        .expect("Cargo build output has a build directory");
    let profile_dir = build_dir
        .parent()
        .expect("Cargo build directory has a profile directory");
    fs::copy(manifest_dir.join("app.ico"), profile_dir.join("app.ico"))
        .expect("copy application icon beside the executable");

    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest = manifest_dir.join("app.manifest");
        println!("cargo:rustc-link-arg-bin=OLEDSaver=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=OLEDSaver=/MANIFESTINPUT:{}",
            manifest.display()
        );
    }
}
