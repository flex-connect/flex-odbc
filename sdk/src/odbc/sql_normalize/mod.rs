//! Host SQL normalization to ANSI (ADR 0017).
//!
//! The host normalizes SQL text unconditionally before it is placed on the wire
//! (ADR 0017 §7). [`mappings::normalize_units`] and [`mappings::normalize_ansi`]
//! are the one entry point per width: they compose the [`engine`] scanner with
//! the section 3 mappings, rewrite only the constructs they recognize, and pass
//! everything else through code unit for code unit. The ANSI entry point
//! decodes the active code page strictly and returns `None` on invalid input;
//! the FFI maps that to `SQL_ERROR`/`22018`.

pub mod engine;
pub mod mappings;
