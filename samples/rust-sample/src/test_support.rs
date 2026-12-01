//! Shared helpers for the sample's unit tests.

use std::path::{Path, PathBuf};

use crate::backend::{Backend, CsvBackend};

pub(crate) fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-harness/data")
}

pub(crate) fn backend() -> CsvBackend {
    CsvBackend::load_from(&data_dir()).expect("fixture data loads")
}

pub(crate) fn connected() -> (CsvBackend, u64) {
    let mut backend = backend();
    let id = backend.alloc_connect().connection_id;
    assert!(backend.connect(id, "DSN=mock").success);
    (backend, id)
}
