//! Replay a captured application ODBC trace against flex-odbc.

fn main() {
    if let Err(error) = client_simulator::cli::run(std::env::args().skip(1)) {
        eprintln!("client-simulator: {error}");
        std::process::exit(1);
    }
}
