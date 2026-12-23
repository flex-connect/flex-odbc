//! Shared helpers for the sample's unit tests.

use std::path::{Path, PathBuf};

use flex_odbc_server::{ConnectionBackend, Router};

use crate::backend::CsvBackend;

pub(crate) fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-data")
}

pub(crate) fn backend() -> CsvBackend {
    CsvBackend::load_from(&data_dir()).expect("fixture data loads")
}

pub(crate) fn router() -> Router {
    crate::backend::router(backend()).expect("the sample router builds")
}

pub(crate) fn connected() -> (CsvBackend, u64) {
    let mut backend = backend();
    let id = backend.alloc_connect().connection_id;
    assert!(
        ConnectionBackend::connect(
            &mut backend,
            flex_odbc_proto::ConnectRequest {
                connection_string: "DSN=mock".to_owned(),
                connection_id: id,
                auth: None,
            }
        )
        .success
    );
    (backend, id)
}
