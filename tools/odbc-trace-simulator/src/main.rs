//! Replay a captured application ODBC trace against flex-odbc.

fn main() {
    if let Err(error) = odbc_trace_simulator::cli::run(std::env::args().skip(1)) {
        eprintln!("odbc-trace-simulator: {error}");
        std::process::exit(1);
    }
}
