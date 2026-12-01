use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let proto_dir = manifest.join("../../proto");

    // Watch the whole contract directory so adding or editing a domain file
    // always reruns codegen.
    println!("cargo:rerun-if-changed={}", proto_dir.display());

    let mut protos: Vec<PathBuf> = std::fs::read_dir(&proto_dir)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", proto_dir.display()))
        .map(|entry| entry.expect("proto directory entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == std::ffi::OsStr::new("proto"))
        })
        .collect();
    protos.sort();
    assert!(
        !protos.is_empty(),
        "no .proto files found in {}",
        proto_dir.display()
    );
    for proto in &protos {
        println!("cargo:rerun-if-changed={}", proto.display());
    }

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
        .compile_protos(&protos, std::slice::from_ref(&proto_dir))
        .expect("failed to compile proto/*.proto");
}
