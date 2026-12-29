//! Shared catalog-call template.
//!
//! The ten sidecar-backed catalog entrypoints (`SQLTables` through
//! `SQLProcedureColumns`) share one validation and request/response shape. Each
//! entrypoint resolves the statement, clears diagnostics, applies the
//! open-cursor gate, reads its filters through [`CatalogCall::read`], and hands
//! the filters to [`run_catalog`]. The request body is built by
//! [`CatalogCall::body`], and the reply is installed through the same
//! `install_catalog_reply`/`handle_statement_operation` mapping every catalog
//! call used before the fold.

use std::sync::Arc;

use flex_odbc_proto::{
    GetColumnPrivilegesRequest, GetColumnsRequest, GetForeignKeysRequest, GetPrimaryKeysRequest,
    GetProcedureColumnsRequest, GetProceduresRequest, GetSpecialColumnsRequest,
    GetStatisticsRequest, GetTablePrivilegesRequest, GetTablesRequest, request, response,
};

use crate::error::DriverError;
use crate::odbc::diag::{INVALID_LENGTH_MESSAGE, SqlState};
use crate::odbc::error::OdbcError;
use crate::odbc::handles::{self, WireStmtId};
use crate::odbc::response::{operation_succeeded, request_failure};
use crate::odbc::*;

use super::common::{StmtCtx, finish_dbc, resolve_env};
use super::statement::{handle_statement_operation, install_catalog_reply};
use super::strings::{
    read_string, read_wide_string, write_desc_rec_name, write_desc_rec_name_wide,
    write_output_string, write_wide_output_string_bytes,
};

/// One catalog call's filter reader and wire request builder.
pub(super) trait CatalogCall {
    /// The request name used in diagnostics (for example `"get_tables"`).
    const NAME: &'static str;

    /// The filter struct forwarded to the sidecar.
    type Filters;

    /// Read the call's filters from the raw FFI arguments.
    ///
    /// # Safety
    ///
    /// Each non-null filter pointer in `raw` must be readable for its length
    /// (ANSI bytes or wide units), or NUL-terminated when its length is
    /// `SQL_NTS`.
    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError>;

    /// Build the wire request body for one catalog call.
    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body;
}

/// The raw filter pointers and scalar options of one catalog entrypoint.
pub(super) struct RawArgs {
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 6],
    identifier_type: SQLSMALLINT,
    scope: SQLSMALLINT,
    nullable: SQLSMALLINT,
    unique: SQLUSMALLINT,
    reserved: SQLUSMALLINT,
}

impl RawArgs {
    pub(super) fn new(filters: &[(*const std::ffi::c_void, SQLSMALLINT)]) -> Self {
        let mut args = [(std::ptr::null(), 0); 6];
        for (slot, &(pointer, length)) in args.iter_mut().zip(filters) {
            *slot = (pointer, length);
        }
        Self {
            filters: args,
            identifier_type: 0,
            scope: 0,
            nullable: 0,
            unique: 0,
            reserved: 0,
        }
    }

    pub(super) fn with_special_columns(
        mut self,
        identifier_type: SQLSMALLINT,
        scope: SQLSMALLINT,
        nullable: SQLSMALLINT,
    ) -> Self {
        self.identifier_type = identifier_type;
        self.scope = scope;
        self.nullable = nullable;
        self
    }

    pub(super) fn with_statistics(mut self, unique: SQLUSMALLINT, reserved: SQLUSMALLINT) -> Self {
        self.unique = unique;
        self.reserved = reserved;
        self
    }

    fn arg(&self, index: usize) -> (*const std::ffi::c_void, SQLSMALLINT) {
        self.filters[index]
    }
}

/// The text encoding of one ODBC entrypoint's character arguments.
pub(super) trait OdbcText {
    /// The C character unit: `SQLCHAR` for ANSI, `SQLWCHAR` for wide.
    type Unit;

    /// Whether this encoding is the wide (UTF-16LE) form.
    const WIDE: bool;

    /// Read one filter argument in this encoding.
    ///
    /// # Safety
    ///
    /// A non-null `pointer` must be readable for `length` units, or
    /// NUL-terminated when `length` is `SQL_NTS`.
    unsafe fn read(
        pointer: *const std::ffi::c_void,
        length: SQLSMALLINT,
    ) -> Result<Option<String>, DriverError>;

    /// Write a string into an ODBC output buffer with the byte-counted shape.
    ///
    /// # Safety
    ///
    /// `destination` must be null or writable for `buffer_length` bytes.
    unsafe fn write(
        destination: *mut Self::Unit,
        buffer_length: SQLINTEGER,
        source: &str,
        length_pointer: *mut SQLSMALLINT,
    ) -> SQLRETURN;

    /// Write a `SQLGetDescRec` name into an ODBC output buffer.
    ///
    /// # Safety
    ///
    /// `destination` must be null or writable for `buffer_length` units.
    unsafe fn write_desc_name(
        destination: *mut Self::Unit,
        buffer_length: SQLSMALLINT,
        source: &str,
        length_pointer: *mut SQLSMALLINT,
    ) -> SQLRETURN;

    /// Read a connection-attribute string value.
    ///
    /// # Safety
    ///
    /// A non-null `pointer` must be readable for `length` units, or
    /// NUL-terminated when `length` is `SQL_NTS`.
    unsafe fn read_value(
        pointer: *const std::ffi::c_void,
        length: SQLINTEGER,
    ) -> Result<String, DriverError>;
}

/// ANSI (`SQLCHAR`) arguments in the active code page.
pub(super) struct Ansi;

/// Wide (`SQLWCHAR`) arguments as UTF-16LE.
pub(super) struct Wide;

impl OdbcText for Ansi {
    type Unit = SQLCHAR;
    const WIDE: bool = false;

    unsafe fn read(
        pointer: *const std::ffi::c_void,
        length: SQLSMALLINT,
    ) -> Result<Option<String>, DriverError> {
        // SAFETY: forwarded from the caller.
        unsafe { read_filter(pointer.cast::<SQLCHAR>(), length) }
    }

    unsafe fn write(
        destination: *mut SQLCHAR,
        buffer_length: SQLINTEGER,
        source: &str,
        length_pointer: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        if buffer_length < 0 {
            return SQL_ERROR;
        }
        let buffer_length = buffer_length.min(SQLSMALLINT::MAX as SQLINTEGER) as SQLSMALLINT;
        // SAFETY: forwarded from the caller.
        unsafe { write_output_string(destination, buffer_length, source, length_pointer) }
    }

    unsafe fn write_desc_name(
        destination: *mut SQLCHAR,
        buffer_length: SQLSMALLINT,
        source: &str,
        length_pointer: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: forwarded from the caller.
        unsafe { write_desc_rec_name(destination, buffer_length, source, length_pointer) }
    }

    unsafe fn read_value(
        pointer: *const std::ffi::c_void,
        length: SQLINTEGER,
    ) -> Result<String, DriverError> {
        // SAFETY: forwarded from the caller.
        unsafe { read_string(pointer.cast::<SQLCHAR>(), length) }
    }
}

impl OdbcText for Wide {
    type Unit = SQLWCHAR;
    const WIDE: bool = true;

    unsafe fn read(
        pointer: *const std::ffi::c_void,
        length: SQLSMALLINT,
    ) -> Result<Option<String>, DriverError> {
        // SAFETY: forwarded from the caller.
        unsafe { read_wide_filter(pointer.cast::<SQLWCHAR>(), length) }
    }

    unsafe fn write(
        destination: *mut SQLWCHAR,
        buffer_length: SQLINTEGER,
        source: &str,
        length_pointer: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        if buffer_length < 0 || buffer_length % 2 != 0 {
            return SQL_ERROR;
        }
        let buffer_length = buffer_length.min(SQLSMALLINT::MAX as SQLINTEGER - 1) as SQLSMALLINT;
        // SAFETY: forwarded from the caller.
        unsafe {
            write_wide_output_string_bytes(destination, buffer_length, source, length_pointer)
        }
    }

    unsafe fn write_desc_name(
        destination: *mut SQLWCHAR,
        buffer_length: SQLSMALLINT,
        source: &str,
        length_pointer: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: forwarded from the caller.
        unsafe { write_desc_rec_name_wide(destination, buffer_length, source, length_pointer) }
    }

    unsafe fn read_value(
        pointer: *const std::ffi::c_void,
        length: SQLINTEGER,
    ) -> Result<String, DriverError> {
        let units = if length == SQL_NTS as SQLINTEGER {
            length
        } else {
            length / 2
        };
        // SAFETY: forwarded from the caller.
        unsafe { read_wide_string(pointer.cast::<SQLWCHAR>(), units) }
    }
}

/// Read one catalog filter argument.
///
/// A null pointer is the unconstrained (null) filter, distinct from a valid
/// zero-length filter. `SQL_NTS` and non-negative lengths are read in the
/// active code page; any other negative length is an invalid buffer length.
///
/// # Safety
///
/// The caller guarantees a non-null `pointer` is readable for `length` bytes,
/// or NUL-terminated when `length` is `SQL_NTS`.
unsafe fn read_filter(
    pointer: *const SQLCHAR,
    length: SQLSMALLINT,
) -> Result<Option<String>, DriverError> {
    if pointer.is_null() {
        return Ok(None);
    }
    // SAFETY: forwarded from the caller.
    unsafe { read_string(pointer, SQLINTEGER::from(length)) }.map(Some)
}

/// Read one wide catalog filter argument.
///
/// A null pointer is the unconstrained (null) filter and its length is
/// ignored, distinct from a valid zero-length filter. `SQL_NTS` and
/// non-negative lengths read that many `SQLWCHAR` units; any other negative
/// length is an invalid buffer length, and a lone surrogate is an invalid
/// character value.
///
/// # Safety
///
/// The caller guarantees a non-null `pointer` is readable for `length` units,
/// or NUL-terminated when `length` is `SQL_NTS`.
unsafe fn read_wide_filter(
    pointer: *const SQLWCHAR,
    length: SQLSMALLINT,
) -> Result<Option<String>, DriverError> {
    if pointer.is_null() {
        return Ok(None);
    }
    // SAFETY: forwarded from the caller.
    unsafe { read_wide_string(pointer, SQLINTEGER::from(length)) }.map(Some)
}

/// Map a filter read error to its ODBC diagnostic: a lone surrogate is `22018`,
/// and an invalid length is `HY090`.
fn filter_read_error(error: &DriverError) -> OdbcError {
    match error {
        DriverError::InvalidUtf16 => OdbcError::new(
            SqlState::InvalidCharacterValueForCast,
            0,
            "Invalid character value for cast specification",
        ),
        _ => OdbcError::new(
            SqlState::InvalidStringOrBufferLength,
            0,
            INVALID_LENGTH_MESSAGE,
        ),
    }
}

/// Read one optional filter, posting `HY090` on an invalid length and `22018`
/// on a lone surrogate.
///
/// # Safety
///
/// Forwarded from [`CatalogCall::read`].
unsafe fn read_optional<E: OdbcText>(
    raw: &RawArgs,
    index: usize,
    key: &'static str,
) -> Result<Option<String>, OdbcError> {
    let (pointer, length) = raw.arg(index);
    // SAFETY: forwarded from the caller.
    match unsafe { E::read(pointer, length) } {
        Ok(value) => {
            if let Some(text) = &value {
                crate::trace::note_text(key, text);
            }
            Ok(value)
        }
        Err(error) => Err(filter_read_error(&error)),
    }
}

/// Read one required filter, posting `HY009` for a null pointer, `HY090` for
/// an invalid length, and `22018` for a lone surrogate.
///
/// # Safety
///
/// Forwarded from [`CatalogCall::read`].
unsafe fn read_required<E: OdbcText>(
    raw: &RawArgs,
    index: usize,
    name: &str,
    key: &'static str,
) -> Result<String, OdbcError> {
    let (pointer, length) = raw.arg(index);
    if pointer.is_null() {
        return Err(OdbcError::new(
            SqlState::InvalidUseOfNullPointer,
            0,
            format!("Invalid use of null pointer: {name} is required"),
        ));
    }
    // SAFETY: forwarded from the caller.
    match unsafe { E::read(pointer, length) } {
        Ok(Some(value)) => {
            crate::trace::note_text(key, &value);
            Ok(value)
        }
        Ok(None) => Err(OdbcError::new(
            SqlState::InvalidStringOrBufferLength,
            0,
            INVALID_LENGTH_MESSAGE,
        )),
        Err(error) => Err(filter_read_error(&error)),
    }
}

/// Read a catalog call's filters in the encoding `E`.
///
/// # Safety
///
/// Forwarded from the FFI entrypoint: each non-null filter pointer must be
/// readable for its length, or NUL-terminated when its length is `SQL_NTS`.
pub(super) unsafe fn read_filters<C: CatalogCall, E: OdbcText>(
    raw: &RawArgs,
) -> Result<C::Filters, OdbcError> {
    // SAFETY: forwarded from the caller.
    unsafe { C::read::<E>(raw) }
}

/// Run the shared catalog template for one resolved statement and its filters.
///
/// The caller has already cleared diagnostics, applied the open-cursor gate,
/// and read the filters. This resolves the environment, begins the catalog
/// call, sends the request built by `C::body`, and maps the reply through
/// `install_catalog_reply`/`handle_statement_operation`.
pub(super) fn run_catalog<C: CatalogCall + 'static>(cx: StmtCtx, filters: C::Filters) -> SQLRETURN
where
    C::Filters: Send + 'static,
{
    let StmtCtx { stmt_id, stmt, dbc } = cx;
    let env = match resolve_env(&dbc) {
        Ok(env) => env,
        Err(return_code) => return return_code,
    };
    if crate::odbc::async_exec::should_start(&stmt, &dbc) {
        let tag = crate::odbc::async_exec::current_function()
            .unwrap_or(crate::odbc::async_exec::EntryFunction::Other);
        // Keep the catalog trait identity referenced in this template body.
        let _ = C::NAME;
        let worker_stmt = Arc::clone(&stmt);
        let worker_dbc = Arc::clone(&dbc);
        let worker_env = Arc::clone(&env);
        return crate::odbc::async_exec::start_worker(&stmt, tag, move || {
            run_catalog_request::<C>(stmt_id, &worker_stmt, &worker_dbc, &worker_env, filters)
        });
    }
    run_catalog_request::<C>(stmt_id, &stmt, &dbc, &env, filters)
}

fn run_catalog_request<C: CatalogCall>(
    stmt_id: handles::StmtId,
    stmt: &Arc<handles::Statement>,
    dbc: &Arc<handles::Connection>,
    env: &Arc<handles::Environment>,
    filters: C::Filters,
) -> SQLRETURN {
    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        dbc,
        |connection_id| {
            C::body(
                filters,
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            )
        },
        stmt.attributes().query_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(stmt, env, operation, C::NAME)
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(stmt, &operation),
        Ok(_) => {
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, C::NAME);
            SQL_ERROR
        }
        Err(error) => finish_dbc(
            stmt.diags(),
            env,
            dbc,
            Err(request_failure(
                error,
                SqlState::TimeoutExpired,
                SqlState::CommunicationLinkFailure,
                "",
            )),
        ),
    }
}

/// `SQLTables` request builder.
pub(super) struct TablesCall;

impl CatalogCall for TablesCall {
    const NAME: &'static str = "get_tables";
    type Filters = handles::TableFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // SAFETY: forwarded from the caller.
        unsafe {
            Ok(handles::TableFilters {
                catalog: read_optional::<E>(raw, 0, "catalog_name")?,
                schema: read_optional::<E>(raw, 1, "schema_name")?,
                table: read_optional::<E>(raw, 2, "table_name")?,
                table_type: read_optional::<E>(raw, 3, "table_type")?,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetTables(GetTablesRequest {
            connection_id,
            statement_id,
            catalog: filters.catalog,
            schema: filters.schema,
            table: filters.table,
            table_type: filters.table_type,
            max_rows,
            max_bytes,
        })
    }
}

/// `SQLColumns` request builder.
pub(super) struct ColumnsCall;

impl CatalogCall for ColumnsCall {
    const NAME: &'static str = "get_columns";
    type Filters = handles::ColumnFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // SAFETY: forwarded from the caller.
        unsafe {
            Ok(handles::ColumnFilters {
                catalog: read_optional::<E>(raw, 0, "catalog_name")?,
                schema: read_optional::<E>(raw, 1, "schema_name")?,
                table: read_optional::<E>(raw, 2, "table_name")?,
                column: read_optional::<E>(raw, 3, "column_name")?,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetColumns(GetColumnsRequest {
            connection_id,
            statement_id,
            catalog: filters.catalog,
            schema: filters.schema,
            table: filters.table,
            column: filters.column,
            max_rows,
            max_bytes,
        })
    }
}

/// `SQLPrimaryKeys` request builder.
pub(super) struct PrimaryKeysCall;

impl CatalogCall for PrimaryKeysCall {
    const NAME: &'static str = "get_primary_keys";
    type Filters = handles::PrimaryKeyFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // SAFETY: forwarded from the caller.
        unsafe {
            Ok(handles::PrimaryKeyFilters {
                catalog: read_optional::<E>(raw, 0, "catalog_name")?,
                schema: read_optional::<E>(raw, 1, "schema_name")?,
                table: read_required::<E>(raw, 2, "TableName", "table_name")?,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetPrimaryKeys(GetPrimaryKeysRequest {
            connection_id,
            statement_id,
            catalog: filters.catalog,
            schema: filters.schema,
            table: filters.table,
            max_rows,
            max_bytes,
        })
    }
}

/// `SQLStatistics` request builder.
pub(super) struct StatisticsCall;

impl CatalogCall for StatisticsCall {
    const NAME: &'static str = "get_statistics";
    type Filters = handles::StatisticsFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // SAFETY: forwarded from the caller.
        unsafe {
            Ok(handles::StatisticsFilters {
                catalog: read_optional::<E>(raw, 0, "catalog_name")?,
                schema: read_optional::<E>(raw, 1, "schema_name")?,
                table: read_required::<E>(raw, 2, "TableName", "table_name")?,
                unique: raw.unique,
                reserved: raw.reserved,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetStatistics(GetStatisticsRequest {
            connection_id,
            statement_id,
            catalog: filters.catalog,
            schema: filters.schema,
            table: filters.table,
            unique: u32::from(filters.unique),
            reserved_option: u32::from(filters.reserved),
            max_rows,
            max_bytes,
        })
    }
}

/// `SQLSpecialColumns` request builder.
pub(super) struct SpecialColumnsCall;

impl CatalogCall for SpecialColumnsCall {
    const NAME: &'static str = "get_special_columns";
    type Filters = handles::SpecialColumnFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // The reference makes IdentifierType one of two values; the Driver
        // Manager screens the rest with HY097, which a direct-FFI caller also
        // sees here.
        if !matches!(raw.identifier_type, SQL_BEST_ROWID | SQL_ROWVER) {
            return Err(OdbcError::new(
                SqlState::ColumnTypeOutOfRange,
                0,
                "Column type out of range: IdentifierType must be SQL_BEST_ROWID or SQL_ROWVER",
            ));
        }
        // SAFETY: forwarded from the caller.
        unsafe {
            Ok(handles::SpecialColumnFilters {
                catalog: read_optional::<E>(raw, 0, "catalog_name")?,
                schema: read_optional::<E>(raw, 1, "schema_name")?,
                table: read_required::<E>(raw, 2, "TableName", "table_name")?,
                identifier_type: raw.identifier_type as u16,
                scope: raw.scope as u16,
                nullable: raw.nullable as u16,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetSpecialColumns(GetSpecialColumnsRequest {
            connection_id,
            statement_id,
            identifier_type: u32::from(filters.identifier_type),
            catalog: filters.catalog,
            schema: filters.schema,
            table: filters.table,
            scope: u32::from(filters.scope),
            nullable: u32::from(filters.nullable),
            max_rows,
            max_bytes,
        })
    }
}

/// `SQLForeignKeys` request builder.
pub(super) struct ForeignKeysCall;

impl CatalogCall for ForeignKeysCall {
    const NAME: &'static str = "get_foreign_keys";
    type Filters = handles::ForeignKeyFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // SAFETY: forwarded from the caller.
        unsafe {
            let pk_catalog = read_optional::<E>(raw, 0, "pk_catalog_name")?;
            let pk_schema = read_optional::<E>(raw, 1, "pk_schema_name")?;
            let pk_table = read_optional::<E>(raw, 2, "pk_table_name")?;
            let fk_catalog = read_optional::<E>(raw, 3, "fk_catalog_name")?;
            let fk_schema = read_optional::<E>(raw, 4, "fk_schema_name")?;
            let fk_table = read_optional::<E>(raw, 5, "fk_table_name")?;
            // The reference makes at least one table name required: two null
            // pointers are HY009, while a single null table selects a mode.
            if pk_table.is_none() && fk_table.is_none() {
                return Err(OdbcError::new(
                    SqlState::InvalidUseOfNullPointer,
                    0,
                    "Invalid use of null pointer: PKTableName and FKTableName cannot both be null",
                ));
            }
            Ok(handles::ForeignKeyFilters {
                pk_catalog,
                pk_schema,
                pk_table,
                fk_catalog,
                fk_schema,
                fk_table,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetForeignKeys(GetForeignKeysRequest {
            connection_id,
            statement_id,
            pk_catalog: filters.pk_catalog,
            pk_schema: filters.pk_schema,
            pk_table: filters.pk_table,
            fk_catalog: filters.fk_catalog,
            fk_schema: filters.fk_schema,
            fk_table: filters.fk_table,
            max_rows,
            max_bytes,
        })
    }
}

/// `SQLProcedures` request builder.
pub(super) struct ProceduresCall;

impl CatalogCall for ProceduresCall {
    const NAME: &'static str = "get_procedures";
    type Filters = handles::ProceduresFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // SAFETY: forwarded from the caller.
        unsafe {
            Ok(handles::ProceduresFilters {
                catalog: read_optional::<E>(raw, 0, "catalog_name")?,
                schema: read_optional::<E>(raw, 1, "schema_name")?,
                proc: read_optional::<E>(raw, 2, "procedure_name")?,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetProcedures(GetProceduresRequest {
            connection_id,
            statement_id,
            catalog: filters.catalog,
            schema: filters.schema,
            proc: filters.proc,
            max_rows,
            max_bytes,
        })
    }
}

/// `SQLTablePrivileges` request builder.
pub(super) struct TablePrivilegesCall;

impl CatalogCall for TablePrivilegesCall {
    const NAME: &'static str = "get_table_privileges";
    type Filters = handles::TablePrivilegeFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // SAFETY: forwarded from the caller.
        unsafe {
            Ok(handles::TablePrivilegeFilters {
                catalog: read_optional::<E>(raw, 0, "catalog_name")?,
                schema: read_optional::<E>(raw, 1, "schema_name")?,
                table: read_optional::<E>(raw, 2, "table_name")?,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetTablePrivileges(GetTablePrivilegesRequest {
            connection_id,
            statement_id,
            catalog: filters.catalog,
            schema: filters.schema,
            table: filters.table,
            max_rows,
            max_bytes,
        })
    }
}

/// `SQLColumnPrivileges` request builder.
pub(super) struct ColumnPrivilegesCall;

impl CatalogCall for ColumnPrivilegesCall {
    const NAME: &'static str = "get_column_privileges";
    type Filters = handles::ColumnPrivilegeFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // SAFETY: forwarded from the caller.
        unsafe {
            Ok(handles::ColumnPrivilegeFilters {
                catalog: read_optional::<E>(raw, 0, "catalog_name")?,
                schema: read_optional::<E>(raw, 1, "schema_name")?,
                table: read_required::<E>(raw, 2, "TableName", "table_name")?,
                column: read_optional::<E>(raw, 3, "column_name")?,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetColumnPrivileges(GetColumnPrivilegesRequest {
            connection_id,
            statement_id,
            catalog: filters.catalog,
            schema: filters.schema,
            table: Some(filters.table),
            column: filters.column,
            max_rows,
            max_bytes,
        })
    }
}

/// `SQLProcedureColumns` request builder.
pub(super) struct ProcedureColumnsCall;

impl CatalogCall for ProcedureColumnsCall {
    const NAME: &'static str = "get_procedure_columns";
    type Filters = handles::ProcedureColumnFilters;

    unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError> {
        // SAFETY: forwarded from the caller.
        unsafe {
            Ok(handles::ProcedureColumnFilters {
                catalog: read_optional::<E>(raw, 0, "catalog_name")?,
                schema: read_optional::<E>(raw, 1, "schema_name")?,
                proc: read_optional::<E>(raw, 2, "procedure_name")?,
                column: read_optional::<E>(raw, 3, "column_name")?,
            })
        }
    }

    fn body(
        filters: Self::Filters,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        max_bytes: u32,
    ) -> request::Body {
        request::Body::GetProcedureColumns(GetProcedureColumnsRequest {
            connection_id,
            statement_id,
            catalog: filters.catalog,
            schema: filters.schema,
            proc: filters.proc,
            column: filters.column,
            max_rows,
            max_bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::GetTypeInfoRequest;

    use super::*;

    #[test]
    fn wide_filter_lone_surrogate_is_22018() {
        let units: [SQLWCHAR; 2] = [0xD800, b'a' as SQLWCHAR];
        let args = [(
            units.as_ptr().cast::<std::ffi::c_void>(),
            units.len() as SQLSMALLINT,
        )];
        let raw = RawArgs::new(&args);
        // SAFETY: `units` outlives the call and carries the declared count.
        let error = unsafe { read_optional::<Wide>(&raw, 0, "table_name") }
            .expect_err("a lone surrogate must be rejected");
        assert_eq!(error.state.as_str(), "22018");
    }

    #[test]
    fn required_wide_filter_lone_surrogate_is_22018() {
        let units: [SQLWCHAR; 2] = [0xD800, b'a' as SQLWCHAR];
        let args = [(
            units.as_ptr().cast::<std::ffi::c_void>(),
            units.len() as SQLSMALLINT,
        )];
        let raw = RawArgs::new(&args);
        // SAFETY: `units` outlives the call and carries the declared count.
        let error = unsafe { read_required::<Wide>(&raw, 0, "TableName", "table_name") }
            .expect_err("a lone surrogate must be rejected");
        assert_eq!(error.state.as_str(), "22018");
    }

    fn max_bytes(body: request::Body) -> u32 {
        match body {
            request::Body::GetTables(request) => request.max_bytes,
            request::Body::GetColumns(request) => request.max_bytes,
            request::Body::GetPrimaryKeys(request) => request.max_bytes,
            request::Body::GetStatistics(request) => request.max_bytes,
            request::Body::GetSpecialColumns(request) => request.max_bytes,
            request::Body::GetForeignKeys(request) => request.max_bytes,
            request::Body::GetProcedures(request) => request.max_bytes,
            request::Body::GetTablePrivileges(request) => request.max_bytes,
            request::Body::GetColumnPrivileges(request) => request.max_bytes,
            request::Body::GetProcedureColumns(request) => request.max_bytes,
            request::Body::GetTypeInfo(request) => request.max_bytes,
            _ => panic!("unexpected catalog request"),
        }
    }

    #[test]
    fn every_catalog_request_carries_the_page_budget() {
        let rows = 500;
        let bytes = HOST_PAGE_BYTES;
        assert_eq!(
            max_bytes(TablesCall::body(
                handles::TableFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(ColumnsCall::body(
                handles::ColumnFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(PrimaryKeysCall::body(
                handles::PrimaryKeyFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(StatisticsCall::body(
                handles::StatisticsFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(SpecialColumnsCall::body(
                handles::SpecialColumnFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(ProceduresCall::body(
                handles::ProceduresFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(ProcedureColumnsCall::body(
                handles::ProcedureColumnFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(TablePrivilegesCall::body(
                handles::TablePrivilegeFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(ColumnPrivilegesCall::body(
                handles::ColumnPrivilegeFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(ForeignKeysCall::body(
                handles::ForeignKeyFilters::default(),
                7,
                8,
                rows,
                bytes
            )),
            bytes
        );
        assert_eq!(
            max_bytes(request::Body::GetTypeInfo(GetTypeInfoRequest {
                connection_id: 7,
                statement_id: 8,
                data_type: 0,
                max_rows: rows,
                max_bytes: bytes,
            })),
            bytes
        );
    }
}
