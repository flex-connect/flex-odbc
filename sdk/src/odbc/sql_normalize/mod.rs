//! Host SQL normalization to ANSI (ADR 0017).
//!
//! The host normalizes SQL text before it is placed on the wire when the
//! connected sidecar advertises `supports_normalized_sql`. The engine is a
//! conservative scanner: it rewrites only the constructs it recognizes and
//! passes everything else through unchanged. It never validates or rejects a
//! statement.

pub mod engine;
pub mod mappings;
