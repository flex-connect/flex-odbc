//! Descriptor-field write failure type.

/// Why a `SQLSetDescField` write was rejected, with the SQLSTATE it reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorSetError {
    /// `07009`: a negative record index, record 0 on an APD or IPD, or a
    /// negative `SQL_DESC_COUNT`.
    InvalidIndex,
    /// `HY091`: a read-only ODBC-defined field or a field undefined for the
    /// descriptor.
    ReadOnly,
    /// `HY091`: an unknown field identifier.
    InvalidIdentifier,
    /// `HY016`: any field of an implementation row descriptor other than its
    /// two pointer headers.
    ImplementationRow,
    /// `22001`: an ANSI `SQL_DESC_NAME` write whose explicit `BufferLength`
    /// exceeds `MAX_IDENTIFIER_LEN`.
    StringRightTruncated,
    /// `HY021`: a `SQL_DESC_DATA_PTR` write whose record's declared type or
    /// length is invalid or inconsistent.
    InconsistentData,
    /// `HY092`: an IPD `SQL_DESC_UNNAMED` write of `SQL_NAMED`.
    InvalidAttribute,
    /// `HY092`: a `SQL_DESC_ARRAY_SIZE` write above the host cap
    /// `MAX_ROW_ARRAY_SIZE`; the value was not valid for the field identifier.
    InvalidValue,
}

impl DescriptorSetError {
    pub fn sql_state(self) -> &'static str {
        match self {
            Self::InvalidIndex => "07009",
            Self::ReadOnly | Self::InvalidIdentifier => "HY091",
            Self::ImplementationRow => "HY016",
            Self::StringRightTruncated => "22001",
            Self::InconsistentData => "HY021",
            Self::InvalidAttribute | Self::InvalidValue => "HY092",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidIndex => "Invalid descriptor index",
            Self::ReadOnly | Self::InvalidIdentifier => "Invalid descriptor field identifier",
            Self::ImplementationRow => "Cannot modify an implementation row descriptor",
            Self::StringRightTruncated => crate::odbc::diag::STRING_TRUNCATED_MESSAGE,
            Self::InconsistentData => "Inconsistent descriptor information",
            Self::InvalidAttribute => "Invalid attribute/option identifier",
            Self::InvalidValue => "The value was not valid for the field identifier",
        }
    }
}
