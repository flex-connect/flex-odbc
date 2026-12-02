//! Statement handle.

use std::sync::Mutex;

use crate::odbc::descriptor::{Descriptor, DescriptorKind};
use crate::odbc::diag::DiagSink;
use crate::odbc::result_set::ResultSet;

pub struct Statement {
    pub connection: usize,
    /// The most recent result set. `None` means nothing has been executed or
    /// the statement has no result set.
    pub result: Mutex<Option<ResultSet>>,
    /// Application row descriptor.
    pub ard: Descriptor,
    /// Application parameter descriptor.
    pub apd: Descriptor,
    /// Implementation row descriptor.
    pub ird: Descriptor,
    /// Implementation parameter descriptor.
    pub ipd: Descriptor,
    pub diags: DiagSink,
}

impl Statement {
    pub(super) fn new(handle: usize, connection: usize) -> Self {
        Self {
            connection,
            result: Mutex::new(None),
            ard: Descriptor::implicit(DescriptorKind::Ard, handle),
            apd: Descriptor::implicit(DescriptorKind::Apd, handle),
            ird: Descriptor::implicit(DescriptorKind::Ird, handle),
            ipd: Descriptor::implicit(DescriptorKind::Ipd, handle),
            diags: DiagSink::new(),
        }
    }
}
