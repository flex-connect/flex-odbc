//! CSV ingestion: fixture directory discovery, file/header/field validation,
//! and value parsing.

mod csv_data_source;
mod csv_reader;
mod csv_row;
mod value_parsers;

pub use csv_data_source::CsvDataSource;
pub(crate) use csv_reader::CsvReader;
pub(crate) use csv_row::CsvRow;
pub(crate) use value_parsers::{
    parse_bool_field, parse_f64, parse_i64, parse_timestamp, parse_u64,
};
