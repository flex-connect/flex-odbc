//! Thin composition root for the Rust sidecar sample.

use std::process::ExitCode;

fn main() -> ExitCode {
    match flex_odbc_rust_sample::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rust-sidecar: {error}");
            ExitCode::FAILURE
        }
    }
}
