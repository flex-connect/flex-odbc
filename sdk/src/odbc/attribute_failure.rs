//! Attribute failure type shared by attributes and error mapping.

use crate::odbc_types::SQLINTEGER;

/// Why an attribute set or get failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeError {
    /// The identifier is not an attribute this driver defines (`HY092`).
    Unknown(SQLINTEGER),
    /// The attribute is defined and the value is legal, but the driver does not
    /// implement its behavior (`HYC00`).
    Unsupported(&'static str),
    /// The attribute is defined but the value is not legal (`HY024`).
    InvalidValue(String),
    /// The attribute is defined but read-only (`HY092`).
    ReadOnly(&'static str),
}

impl AttributeError {
    /// The SQLSTATE the reference assigns to this failure.
    pub fn sql_state(&self) -> &'static str {
        match self {
            Self::Unknown(_) | Self::ReadOnly(_) => "HY092",
            Self::Unsupported(_) => "HYC00",
            Self::InvalidValue(_) => "HY024",
        }
    }

    /// The diagnostic message for this failure.
    pub fn message(&self) -> String {
        match self {
            Self::Unknown(attribute) => {
                format!("Invalid attribute/option identifier: {attribute}")
            }
            Self::Unsupported(what) => {
                format!("Optional feature not implemented: {what}")
            }
            Self::InvalidValue(detail) => {
                format!("Invalid attribute value: {detail}")
            }
            Self::ReadOnly(detail) => {
                format!("Invalid attribute/option identifier: {detail}")
            }
        }
    }
}
