//! Host SQL normalization to ANSI (ADR 0017).
//!
//! The host normalizes SQL text unconditionally before it is placed on the wire
//! (ADR 0017 §7). The engine is a conservative scanner: it rewrites only the
//! constructs it recognizes and passes everything else through unchanged. While
//! the normalized-SQL epic is in flight the mapping layer is map-or-reject: a
//! recognized T-SQL-only construct is rejected host-locally, and text it does
//! not recognize still passes through.

pub mod engine;
pub mod mappings;
