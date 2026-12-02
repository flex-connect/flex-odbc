//! SQL/C data-type identifiers and the typed-cell decode path.
//!
//! The wire carries a typed `Cell`; this module turns it into [`SqlValue`]
//! (validating it against the column's SQL type) and, for now, renders it as
//! the text `SQL_C_CHAR` returned before the wire became typed. The full
//! SQL-to-C conversion matrix builds on these types in a later change.

pub mod text;
pub mod types;
pub mod value;

pub use text::{cell_text, render_sql_c_char};
pub use types::SQL_C_CHAR;
pub use value::{SqlValue, value_from_cell};

/// A conversion or protocol failure with the SQLSTATE the entrypoint reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertError {
    pub sql_state: &'static str,
    pub message: String,
}

impl ConvertError {
    /// A malformed or type-mismatched wire value: `HY000`.
    pub fn protocol(message: impl Into<String>) -> Self {
        Self {
            sql_state: "HY000",
            message: message.into(),
        }
    }

    /// A valid value that this driver cannot convert yet: `HYC00`.
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self {
            sql_state: "HYC00",
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::types::{
        SQL_DECIMAL, SQL_INTEGER, SQL_TYPE_TIMESTAMP, SQL_VARCHAR, SQL_WVARCHAR, c_type_size,
    };

    #[test]
    fn type_identifiers_match_the_windows_sdk() {
        assert_eq!(SQL_INTEGER, 4);
        assert_eq!(SQL_DECIMAL, 3);
        assert_eq!(SQL_VARCHAR, 12);
        assert_eq!(SQL_WVARCHAR, -9);
        assert_eq!(SQL_TYPE_TIMESTAMP, 93);
    }

    #[test]
    fn fixed_c_targets_have_their_odbc_sizes() {
        assert_eq!(c_type_size(super::types::SQL_C_BIT), Some(1));
        assert_eq!(c_type_size(super::types::SQL_C_SBIGINT), Some(8));
        assert_eq!(c_type_size(super::types::SQL_C_DOUBLE), Some(8));
        assert_eq!(c_type_size(super::types::SQL_C_TYPE_DATE), Some(6));
        assert_eq!(c_type_size(super::types::SQL_C_TYPE_TIME), Some(6));
        assert_eq!(c_type_size(super::types::SQL_C_TYPE_TIMESTAMP), Some(16));
        assert_eq!(c_type_size(super::types::SQL_C_CHAR), None);
        assert_eq!(c_type_size(super::types::SQL_C_WCHAR), None);
    }
}
