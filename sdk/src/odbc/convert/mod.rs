//! SQL/C data-type identifiers, typed-cell decoding, and SQL-to-C conversion.
//!
//! The wire carries a typed `Cell`; this module turns it into [`SqlValue`],
//! validating it against the column's SQL type, and converts it to the C
//! target the application requests. The canonical matrix lives in `to_c.rs`
//! with the per-family helpers in `numeric.rs`, `temporal.rs`, `text.rs`,
//! `guid.rs`, and `interval.rs`.

#[cfg(test)]
pub(crate) mod alloc_counter;

pub mod decimal;
pub mod guid;
pub mod interval;
pub mod numeric;
pub mod parameter;
pub mod temporal;
pub mod text;
pub mod to_c;
pub mod types;
pub mod value;

pub use text::{cell_text, render_sql_c_char};
pub use to_c::{Conversion, TargetData, convert};
pub use types::SQL_C_CHAR;
pub use value::{SqlValue, SqlValueRef, value_from_cell};

/// The warning SQLSTATE for a conversion that discarded a fractional part.
pub const SQL_STATE_FRACTIONAL_TRUNCATION: &str = "01S07";
/// The warning SQLSTATE for character data right-truncated in a part read.
pub const SQL_STATE_STRING_TRUNCATION: &str = "01004";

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

    /// An identifier that is not a known C data type: `HY003`.
    pub fn invalid_target(c_type: super::SQLSMALLINT) -> Self {
        Self {
            sql_state: "HY003",
            message: format!("Invalid application buffer type: C type {c_type}"),
        }
    }

    /// The value cannot be represented in the target: `22003`.
    pub fn out_of_range(message: impl Into<String>) -> Self {
        Self {
            sql_state: "22003",
            message: message.into(),
        }
    }

    /// The source and target families have no defined conversion: `07006`.
    pub fn restricted(message: impl Into<String>) -> Self {
        Self {
            sql_state: "07006",
            message: message.into(),
        }
    }

    /// A streamed input/output parameter bound with an input buffer: `07007`.
    pub fn restricted_parameter_value(message: impl Into<String>) -> Self {
        Self {
            sql_state: "07007",
            message: message.into(),
        }
    }

    /// A length or indicator that the binding cannot describe: `HY090`.
    pub fn invalid_length(message: impl Into<String>) -> Self {
        Self {
            sql_state: "HY090",
            message: message.into(),
        }
    }

    /// Character data that does not parse as the target type: `22018`.
    pub fn invalid_character(message: impl Into<String>) -> Self {
        Self {
            sql_state: "22018",
            message: message.into(),
        }
    }

    /// Character data that the target cannot hold: `22001`.
    pub fn right_truncation(message: impl Into<String>) -> Self {
        Self {
            sql_state: "22001",
            message: message.into(),
        }
    }

    /// A datetime component outside its calendar range: `22007`.
    pub fn invalid_datetime(message: impl Into<String>) -> Self {
        Self {
            sql_state: "22007",
            message: message.into(),
        }
    }

    /// A `SQL_DEFAULT_PARAM` value with no procedure default: `07S01`.
    pub fn invalid_default(message: impl Into<String>) -> Self {
        Self {
            sql_state: "07S01",
            message: message.into(),
        }
    }

    /// A NULL value had no indicator buffer to receive `SQL_NULL_DATA`: `22002`.
    pub fn indicator_required(message: impl Into<String>) -> Self {
        Self {
            sql_state: "22002",
            message: message.into(),
        }
    }

    /// A required pointer argument is null: `HY009`.
    pub fn null_pointer(message: impl Into<String>) -> Self {
        Self {
            sql_state: "HY009",
            message: message.into(),
        }
    }

    /// The call is outside the data-at-execution sequence: `HY010`.
    pub fn function_sequence(message: impl Into<String>) -> Self {
        Self {
            sql_state: "HY010",
            message: message.into(),
        }
    }

    /// A fixed-width C value was sent in more than one piece: `HY019`.
    pub fn non_character_pieces(message: impl Into<String>) -> Self {
        Self {
            sql_state: "HY019",
            message: message.into(),
        }
    }

    /// A NULL chunk was concatenated with other data: `HY020`.
    pub fn concatenate_null(message: impl Into<String>) -> Self {
        Self {
            sql_state: "HY020",
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::types::{
        CType, SQL_DECIMAL, SQL_INTEGER, SQL_TYPE_TIMESTAMP, SQL_VARCHAR, SQL_WVARCHAR,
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
        let size = |c_type| CType::try_from(c_type).unwrap().size();
        assert_eq!(size(super::types::SQL_C_BIT), Some(1));
        assert_eq!(size(super::types::SQL_C_SBIGINT), Some(8));
        assert_eq!(size(super::types::SQL_C_DOUBLE), Some(8));
        assert_eq!(size(super::types::SQL_C_TYPE_DATE), Some(6));
        assert_eq!(size(super::types::SQL_C_TYPE_TIME), Some(6));
        assert_eq!(size(super::types::SQL_C_TYPE_TIMESTAMP), Some(16));
        assert_eq!(size(super::types::SQL_C_CHAR), None);
        assert_eq!(size(super::types::SQL_C_WCHAR), None);
    }
}
