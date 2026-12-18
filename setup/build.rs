//! Link the setup DLL against its `.def` export list so `flex_odbc_setup.dll`
//! exports exactly `ConfigDSN` and `ConfigDSNW`.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=flex_odbc_setup.def");
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")?;
    let def = std::path::Path::new(&manifest_dir).join("flex_odbc_setup.def");
    println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def.display());
    Ok(())
}
