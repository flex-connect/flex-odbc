//! SDK conformance against sidecar implementations supplied by the environment.
//!
//! Set `FLEX_ODBC_CONFORMANCE_SIDECARS` to newline-separated command lines, for
//! example a Rust sample, a C# demo sidecar, and a Java jar. When the variable
//! is unset the test is skipped, so the normal workspace run does not require
//! .NET or Java.

use flex_odbc_test_support::*;

#[test]
fn conformance_external_sidecars() {
    let commands = configured_sidecar_commands();
    if commands.is_empty() {
        eprintln!("no external sidecars configured; set {SIDECAR_COMMANDS_ENV}");
        return;
    }

    for command in commands {
        eprintln!("testing sidecar: {command}");
        let config = SidecarConfig::from_command(&command);
        run_ok_path(
            &config,
            Expectations {
                report: false,
                pidfile: false,
            },
        );
    }
}
