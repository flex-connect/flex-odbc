//! Statement-text size caps shared by the statement-text readers and
//! `SQL_MAX_STATEMENT_LEN`.
//!
//! The caps derive from the 64 MiB gRPC message bound minus envelope headroom,
//! so the domain does not depend on an `ffi/` module (ADR 0003 §4).

/// Headroom reserved inside the 64 MiB gRPC message bound for the envelope,
/// request fields, and the query field's tag/length varint.
pub(crate) const STATEMENT_HEADROOM: usize = 64 * 1024;

/// Upper bound for statement text in bytes: the gRPC message bound minus the
/// envelope headroom. A host limit, not an ODBC rule.
pub(crate) const MAX_STATEMENT_BYTES: usize =
    crate::ipc::grpc::MAX_MESSAGE_SIZE - STATEMENT_HEADROOM;

/// Upper bound for wide statement text in `SQLWCHAR` (16-bit unit) counts.
/// A wide unit is two bytes, so this is the encoding-independent maximum in
/// characters.
pub(crate) const MAX_STATEMENT_UNITS: usize = MAX_STATEMENT_BYTES / 2;
