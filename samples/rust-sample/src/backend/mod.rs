//! The sidecar implementer surface. The backend owns connection and cursor
//! state and answers each protocol operation.

mod csv_backend;
mod customer_snapshot;
mod customer_types_provider;
mod held_token;
mod longvarchar_200kb_provider;
mod type_info;

use flex_odbc_server::{Capabilities, Router, RouterBuilder, RouterError, Shared};

use crate::view::UNIMPLEMENTED_FUNCTIONS;

pub use csv_backend::{CUSTOMER_TYPES_SQL, CsvBackend, LONGVARCHAR_200KB_SQL};

/// Build the sample's capability-split router around one loaded backend.
pub fn router(backend: CsvBackend) -> Result<Router, RouterError> {
    let shared = Shared::new(backend);
    RouterBuilder::new(Capabilities {
        implementation: "rust-sidecar".to_owned(),
        unimplemented_functions: UNIMPLEMENTED_FUNCTIONS
            .iter()
            .map(|function| (*function).to_owned())
            .collect(),
        supports_cancel: true,
        supports_auth_material: true,
        supports_static_cursor: true,
        supports_bookmarks: true,
        supports_output_parameters: true,
        supports_integrated_auth: true,
        supports_certificate_auth: true,
        supports_wide_decimal: true,
        supports_raw_sql: false,
        supports_txn_capable: false,
        supports_get_info_advertisement: false,
        get_info_values: Vec::new(),
        supports_parameter_arrays: false,
        supports_user_name: false,
    })
    .environment(shared.clone())
    .connection(shared.clone())
    .statement(shared.clone())
    .catalog(shared.clone())
    .attributes(shared.clone())
    .info(shared.clone())
    .auth_refresh(shared.clone())
    .auth_config(shared.clone())
    .set_pos(shared.clone())
    .bulk(shared.clone())
    .type_info(shared)
    .build()
}
