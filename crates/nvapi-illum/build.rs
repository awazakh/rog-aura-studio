fn main() {
    println!("cargo:rerun-if-changed=nvapi_illum.c");
    cc::Build::new()
        .file("nvapi_illum.c")
        .compile("nvapi_illum");
}
