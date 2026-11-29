//! Per-handle diagnostic records.
//!
//! ODBC keeps diagnostics on the handle that was used, not on the environment.
//! A new operation on a handle replaces its previous records, which is what
//! [`DiagSink::set`] does; [`DiagSink::push`] is available for multi-record
//! operations.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

/// Upper bound on retained records, matching the ODBC minimum guaranteed depth.
pub const MAX_RECORDS: usize = 16;

/// Length of an ODBC SQLSTATE in bytes (`"HY000"`).
pub const SQL_STATE_LEN: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagRecord {
    /// Five bytes, not NUL-terminated in storage; use [`Self::state_str`].
    pub sql_state: [u8; SQL_STATE_LEN],
    pub native_error: i32,
    pub message: String,
}

impl DiagRecord {
    pub fn state_str(&self) -> &str {
        std::str::from_utf8(&self.sql_state)
            .unwrap_or("HY000")
            .trim_end_matches('\0')
    }
}

pub struct DiagSink {
    records: Mutex<VecDeque<DiagRecord>>,
}

impl DiagSink {
    pub fn new() -> Self {
        Self {
            records: Mutex::new(VecDeque::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<DiagRecord>> {
        self.records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Drop every record, as at the start of a new ODBC operation.
    pub fn clear(&self) {
        self.lock().clear();
    }

    /// Replace all records with a single one.
    pub fn set(&self, sql_state: &str, native_error: i32, message: impl Into<String>) {
        let mut records = self.lock();
        records.clear();
        records.push_back(DiagRecord {
            sql_state: state_bytes(sql_state),
            native_error,
            message: message.into(),
        });
    }

    /// Append a record, evicting the oldest when the sink is full.
    pub fn push(&self, sql_state: &str, native_error: i32, message: impl Into<String>) {
        let mut records = self.lock();
        if records.len() == MAX_RECORDS {
            records.pop_front();
        }
        records.push_back(DiagRecord {
            sql_state: state_bytes(sql_state),
            native_error,
            message: message.into(),
        });
    }

    /// Snapshot of the current records, oldest first.
    pub fn records(&self) -> Vec<DiagRecord> {
        self.lock().iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for DiagSink {
    fn default() -> Self {
        Self::new()
    }
}

/// Normalise a SQLSTATE to exactly five bytes, padding with NUL and truncating
/// anything longer.
pub fn state_bytes(sql_state: &str) -> [u8; SQL_STATE_LEN] {
    let bytes = sql_state.as_bytes();
    let mut out = [0u8; SQL_STATE_LEN];
    let n = bytes.len().min(SQL_STATE_LEN);
    out[..n].copy_from_slice(&bytes[..n]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_is_padded_and_truncated() {
        assert_eq!(state_bytes("HY"), [b'H', b'Y', 0, 0, 0]);
        assert_eq!(state_bytes("HY000"), [b'H', b'Y', b'0', b'0', b'0']);
        assert_eq!(state_bytes("0123456789"), [b'0', b'1', b'2', b'3', b'4']);
    }

    #[test]
    fn set_replaces_and_push_appends() {
        let sink = DiagSink::new();
        sink.set("HY000", 1, "first");
        assert_eq!(sink.records().len(), 1);
        sink.push("08001", 2, "second");
        let records = sink.records();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(records[1].state_str(), "08001");
        sink.set("42000", 3, "replaced");
        let records = sink.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].message, "replaced");
    }

    #[test]
    fn sink_is_bounded() {
        let sink = DiagSink::new();
        for i in 0..(MAX_RECORDS + 5) {
            sink.push("HY000", i as i32, format!("message {i}"));
        }
        assert_eq!(sink.len(), MAX_RECORDS);
        assert_eq!(sink.records()[0].message, "message 5");
    }
}
