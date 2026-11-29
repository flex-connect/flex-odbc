use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let proto_dir = manifest.join("../../proto");
    let proto = proto_dir.join("driver.proto");

    println!("cargo:rerun-if-changed={}", proto.display());

    // Prefer a `PROTOC` supplied by the environment; otherwise use the vendored
    // binary so no machine-level protoc install is required.
    if std::env::var_os("PROTOC").is_none() {
        match protoc_bin_vendored::protoc_bin_path() {
            Ok(path) => {
                // SAFETY: build scripts run single-threaded before any other
                // thread can observe the environment.
                unsafe { std::env::set_var("PROTOC", path) };
            }
            Err(err) => panic!("could not locate a vendored protoc: {err}"),
        }
    }

    prost_build::Config::new()
        .compile_protos(&[proto], &[proto_dir])
        .expect("failed to compile proto/driver.proto");
}
