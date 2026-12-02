//! Descriptor domain objects.
//!
//! ODBC keeps four implicit descriptors on every statement (ARD, APD, IRD,
//! IPD) and lets an application allocate explicit connection-scoped
//! descriptors. This foundation stores descriptor records and their
//! per-descriptor diagnostics; the field, binding, and attribute APIs arrive
//! later.
//!
//! The records own the wire `Column` payload rather than duplicating its
//! fields. The IRD is materialized from the result metadata when a result set
//! is installed; ARD, APD, and IPD start empty.

use std::sync::Mutex;

use flex_odbc_proto::Column;

use crate::odbc::SQLUSMALLINT;
use crate::odbc::diag::DiagSink;
use crate::odbc::handles::lock;

/// The role a descriptor plays. Only the four implicit statement descriptors
/// have a role; an explicitly allocated descriptor is assigned one when it is
/// bound to a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorKind {
    /// Application row descriptor.
    Ard,
    /// Application parameter descriptor.
    Apd,
    /// Implementation row descriptor.
    Ird,
    /// Implementation parameter descriptor.
    Ipd,
}

/// One descriptor record. The wire `Column` payload is the metadata source;
/// derived descriptor fields are added when the metadata functions read it.
#[derive(Debug, Clone)]
pub struct DescriptorRecord {
    pub column: Column,
}

/// A descriptor object with its own diagnostics and parent token.
pub struct Descriptor {
    kind: Option<DescriptorKind>,
    parent: usize,
    records: Mutex<Vec<DescriptorRecord>>,
    pub diags: DiagSink,
}

impl Descriptor {
    /// One of the four implicit descriptors owned by a statement.
    pub fn implicit(kind: DescriptorKind, statement: usize) -> Self {
        Self {
            kind: Some(kind),
            parent: statement,
            records: Mutex::new(Vec::new()),
            diags: DiagSink::new(),
        }
    }

    /// An explicitly allocated descriptor owned by a connection. Its ARD/APD
    /// role is assigned when it is bound to a statement.
    pub fn explicit(connection: usize) -> Self {
        Self {
            kind: None,
            parent: connection,
            records: Mutex::new(Vec::new()),
            diags: DiagSink::new(),
        }
    }

    pub fn kind(&self) -> Option<DescriptorKind> {
        self.kind
    }

    /// The parent handle token: the statement for an implicit descriptor, the
    /// connection for an explicit one.
    pub fn parent(&self) -> usize {
        self.parent
    }

    pub fn records(&self) -> Vec<DescriptorRecord> {
        lock(&self.records).clone()
    }

    /// The record for an ODBC 1-based column number. Descriptor column 0 (the
    /// bookmark) and numbers past the end have no record.
    pub fn record(&self, column_number: SQLUSMALLINT) -> Option<DescriptorRecord> {
        let index = usize::from(column_number).checked_sub(1)?;
        lock(&self.records).get(index).cloned()
    }

    pub fn clear_records(&self) {
        lock(&self.records).clear();
    }

    /// Replace the records with one per result column. The IRD uses this when
    /// a result set is installed; a new result replaces the previous columns.
    pub fn materialize(&self, columns: &[Column]) {
        let mut records = lock(&self.records);
        records.clear();
        records.extend(
            columns
                .iter()
                .cloned()
                .map(|column| DescriptorRecord { column }),
        );
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::Column;

    use super::{Descriptor, DescriptorKind};

    #[test]
    fn implicit_descriptors_carry_their_kind_and_statement_parent() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, 7);
        assert_eq!(ard.kind(), Some(DescriptorKind::Ard));
        assert_eq!(ard.parent(), 7);
        assert!(ard.records().is_empty());
    }

    #[test]
    fn an_explicit_descriptor_has_no_role_until_it_is_bound() {
        let descriptor = Descriptor::explicit(3);
        assert_eq!(descriptor.kind(), None);
        assert_eq!(descriptor.parent(), 3);
    }

    #[test]
    fn records_are_addressed_by_one_based_column_number() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        ird.materialize(&[
            Column {
                name: "first".to_owned(),
                ..Default::default()
            },
            Column {
                name: "second".to_owned(),
                ..Default::default()
            },
        ]);

        assert_eq!(ird.record(1).expect("first").column.name, "first");
        assert_eq!(ird.record(2).expect("second").column.name, "second");
        assert!(ird.record(0).is_none());
        assert!(ird.record(3).is_none());
    }

    #[test]
    fn materializing_replaces_records_with_one_per_column() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        let first = Column {
            name: "customer_id".to_owned(),
            ..Default::default()
        };
        let second = Column {
            name: "name".to_owned(),
            ..Default::default()
        };

        ird.materialize(std::slice::from_ref(&first));
        assert_eq!(ird.records().len(), 1);
        assert_eq!(ird.records()[0].column.name, "customer_id");

        ird.materialize(&[second.clone(), first]);
        let records = ird.records();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].column.name, "name");
        assert_eq!(records[1].column.name, "customer_id");

        ird.clear_records();
        assert!(ird.records().is_empty());
    }
}
