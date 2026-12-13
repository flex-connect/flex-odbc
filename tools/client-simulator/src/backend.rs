//! The replay's backend surface.
//!
//! `replay` owns the captured call sequence, the symbolic handle table, and
//! classification. A backend only performs calls: the linked/DLL driver in
//! `direct.rs`, or the Windows Driver Manager in `dm.rs`.

use flex_odbc_test_harness::parameter_baselines::ParameterBinding;
use flex_odbc_test_harness::{FilterArg, SQLHANDLE, SQLRETURN};

/// An ODBC handle: the driver's opaque token, never dereferenced.
pub type Handle = SQLHANDLE;

/// The first diagnostic record after a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticRecord {
    pub sql_state: String,
    pub message: String,
}

/// A successful return code is `SQL_SUCCESS` or `SQL_SUCCESS_WITH_INFO`.
pub fn success(return_code: SQLRETURN) -> bool {
    return_code == 0 || return_code == 1
}

/// The operations the client simulator can replay.
///
/// A backend answers `supports` before any call; an unsupported call is
/// classified PENDING and never dispatched. `direct.rs` implements the ANSI
/// subset flex-odbc exports today; `dm.rs` implements the DM entrypoints the
/// capture uses.
pub trait Backend {
    /// A short label for the report (`library`, `dll`, `dm`).
    fn label(&self) -> &str;

    /// Whether this backend can execute `call` (the captured name, possibly a
    /// wide `SQL...W` entrypoint).
    fn supports(&mut self, call: &str) -> bool;

    /// A reason the session must stop, such as an unregistered DM DSN.
    fn skip_reason(&self) -> Option<&str> {
        None
    }

    fn alloc_handle(&mut self, handle_type: i32, input: Handle) -> (SQLRETURN, Handle);

    fn set_env_attr(&mut self, env: Handle, attribute: i32, value: i64) -> SQLRETURN;

    fn driver_connect(&mut self, dbc: Handle, connection_string: &str) -> SQLRETURN;

    fn exec_direct(&mut self, stmt: Handle, sql: &str) -> SQLRETURN;

    /// `SQLBindParameter(SQL_PARAM_INPUT)` with the fixture's synthesized typed
    /// value. The backend retains the value buffer for the binding's lifetime.
    fn bind_parameter(&mut self, _stmt: Handle, _binding: &ParameterBinding) -> SQLRETURN {
        unreachable!("this backend does not dispatch SQLBindParameter")
    }

    fn num_result_cols(&mut self, stmt: Handle) -> (SQLRETURN, i32);

    fn col_attribute_numeric(&mut self, stmt: Handle, column: u16, field: u16) -> (SQLRETURN, i64);

    fn col_attribute_character(
        &mut self,
        stmt: Handle,
        column: u16,
        field: u16,
        buffer_length: i16,
    ) -> (SQLRETURN, Option<String>, i32);

    fn fetch(&mut self, stmt: Handle) -> SQLRETURN;

    fn get_data_bytes(
        &mut self,
        stmt: Handle,
        column: u16,
        target_type: i16,
        buffer_length: i64,
    ) -> (SQLRETURN, i64, Vec<u8>);

    fn disconnect(&mut self, dbc: Handle) -> SQLRETURN;

    fn free_handle(&mut self, handle_type: i32, handle: Handle) -> SQLRETURN;

    fn diagnostic(&mut self, handle_type: i32, handle: Handle) -> Option<DiagnosticRecord>;

    // The Driver Manager forwards these to the driver. Direct replay never
    // dispatches them (it classifies the call PENDING first); DM mode does.

    fn set_connect_attr(
        &mut self,
        dbc: Handle,
        attribute: i32,
        value: i64,
        string_length: i32,
    ) -> SQLRETURN;

    fn set_stmt_attr(
        &mut self,
        stmt: Handle,
        attribute: i32,
        value: i64,
        string_length: i32,
    ) -> SQLRETURN;

    fn get_info(
        &mut self,
        dbc: Handle,
        info_type: i32,
        buffer_length: i16,
    ) -> (SQLRETURN, Option<String>, i64);

    fn get_functions(&mut self, dbc: Handle, function_id: i32) -> (SQLRETURN, i64);

    fn more_results(&mut self, stmt: Handle) -> SQLRETURN;

    // The captured catalog calls. Each filter keeps its null/NTS/explicit
    // shape; the catalog result set is read with the metadata and fetch
    // methods above.

    fn get_type_info(&mut self, _stmt: Handle, _data_type: i32) -> SQLRETURN {
        unreachable!("this backend does not dispatch SQLGetTypeInfo")
    }

    fn tables(
        &mut self,
        _stmt: Handle,
        _catalog: FilterArg,
        _schema: FilterArg,
        _table: FilterArg,
        _table_type: FilterArg,
    ) -> SQLRETURN {
        unreachable!("this backend does not dispatch SQLTables")
    }

    fn columns(
        &mut self,
        _stmt: Handle,
        _catalog: FilterArg,
        _schema: FilterArg,
        _table: FilterArg,
        _column: FilterArg,
    ) -> SQLRETURN {
        unreachable!("this backend does not dispatch SQLColumns")
    }

    fn primary_keys(
        &mut self,
        _stmt: Handle,
        _catalog: FilterArg,
        _schema: FilterArg,
        _table: FilterArg,
    ) -> SQLRETURN {
        unreachable!("this backend does not dispatch SQLPrimaryKeys")
    }

    #[allow(clippy::too_many_arguments)]
    fn foreign_keys(
        &mut self,
        _stmt: Handle,
        _pk_catalog: FilterArg,
        _pk_schema: FilterArg,
        _pk_table: FilterArg,
        _fk_catalog: FilterArg,
        _fk_schema: FilterArg,
        _fk_table: FilterArg,
    ) -> SQLRETURN {
        unreachable!("this backend does not dispatch SQLForeignKeys")
    }

    fn get_diag_rec(
        &mut self,
        _handle_type: i32,
        _handle: Handle,
        _record: i32,
    ) -> (SQLRETURN, Option<String>) {
        unreachable!("this backend does not dispatch SQLGetDiagRec")
    }
}

/// Constants the fixture uses that the host crate does not define (they are
/// Driver Manager / attribute values, not host behavior).
pub mod constants {
    pub const SQL_NTS: i32 = -3;
    pub const SQL_DRIVER_NOPROMPT: u16 = 0;
}
