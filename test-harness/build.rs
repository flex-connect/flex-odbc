fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    // The UTF-8 active-code-page manifest applies only to the harness CLI
    // binary. Test binaries keep the system code page (CP1252) so ANSI
    // replacement behavior stays exercised.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("app.manifest");
    println!("cargo:rustc-link-arg-bin=flex-odbc-test-harness=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bin=flex-odbc-test-harness=/MANIFESTINPUT:{}",
        manifest.display()
    );
}
