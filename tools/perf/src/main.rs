use std::process::ExitCode;

fn main() -> ExitCode {
    flex_odbc_perf::run(std::env::args_os())
}
