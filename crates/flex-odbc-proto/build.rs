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

    let mut config = prost_build::Config::new();
    config.skip_debug([
        ".dev.flexconnect.odbc.BasicAuth",
        ".dev.flexconnect.odbc.BearerAuth",
        ".dev.flexconnect.odbc.ApiKeyAuth",
        ".dev.flexconnect.odbc.OAuth2Auth",
        ".dev.flexconnect.odbc.FileCertificate",
        ".dev.flexconnect.odbc.ConnectRequest",
        ".dev.flexconnect.odbc.AuthConfigRequest",
    ]);
    config
        .compile_protos(&protos, std::slice::from_ref(&proto_dir))
        .expect("failed to compile proto/*.proto");

    // The gRPC service binding is generated into its own OUT_DIR subdirectory
    // so it cannot overwrite the message module above. `extern_path` maps the
    // contract package to this crate, so the generated stubs use the existing
    // message types and none are duplicated.
    let out_dir =
        PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR for build scripts"));
    let grpc_dir = out_dir.join("grpc");
    std::fs::create_dir_all(&grpc_dir)
        .unwrap_or_else(|error| panic!("could not create {}: {error}", grpc_dir.display()));

    let service = proto_dir.join("service.proto");
    println!("cargo:rerun-if-changed={}", service.display());

    tonic_prost_build::configure()
        .build_client(true)
        .build_server(true)
        .out_dir(&grpc_dir)
        .extern_path(".dev.flexconnect.odbc", "crate")
        .compile_protos(&[service], std::slice::from_ref(&proto_dir))
        .expect("failed to compile proto/service.proto");
}
