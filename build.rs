use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let obj = out_dir.join("app_icon.o");
    let status = Command::new("windres")
        .args([
            "-I",
            "assets",
            "assets/app.rc",
            "-O",
            "coff",
            "-o",
            obj.to_str().expect("valid utf-8 path"),
        ])
        .status()
        .expect("failed to invoke windres");
    assert!(status.success(), "windres failed with status {status}");

    println!(
        "cargo:rustc-link-arg-bin=rog-aura-studio={}",
        obj.display()
    );
}
