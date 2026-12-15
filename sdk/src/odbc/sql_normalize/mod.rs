//! Host SQL normalization to ANSI (ADR 0017).
//!
//! The host normalizes SQL text unconditionally before it is placed on the wire
//! (ADR 0017 §7). [`mappings::normalize_units`] and [`mappings::normalize_ansi`]
//! are the one entry point per width: they compose the [`engine`] scanner with
//! the section 3 mappings, rewrite only the constructs they recognize, and pass
//! everything else through byte for byte. There is no rejection path.

pub mod engine;
pub mod mappings;
