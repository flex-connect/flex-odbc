#![no_main]

use flex_odbc::odbc::SQL_NTS;
use flex_odbc::setup_engine::dsn::ConnectionString;
use flex_odbc::setup_engine::schema::Schema;
use flex_odbc::transport::TransportEndpoint;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // The pure parsers that consume application- and administrator-supplied
    // text. The registry-backed ODBCINST.INI parser is not reachable without
    // the registry, so the fuzz surface is these three.
    let length = i16::try_from(data.len()).unwrap_or(i16::MAX);
    drop(ConnectionString::parse_bytes(data, length));
    drop(ConnectionString::parse_bytes(data, SQL_NTS));

    if let Ok(text) = std::str::from_utf8(data) {
        drop(TransportEndpoint::parse(text));
    }

    drop(Schema::parse_bytes(data));
});
