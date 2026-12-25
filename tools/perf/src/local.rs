//! The `--local` benchmark: an in-process mock setup driven through the real
//! ANSI FFI entrypoints.
//!
//! One environment and one connected connection are allocated for the run.
//! Each phase allocates its own statement, installs the prepared result, and
//! frees the statement when it finishes. The page carries four rows: row 0 is
//! the timed row, and rows 1-3 exist for the fixture sanity checks.

use std::sync::Arc;
use std::time::Instant;

use flex_odbc::odbc;
use flex_odbc::odbc::convert::types::{
    SQL_C_BIT, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_SBIGINT, SQL_C_SLONG, SQL_C_SSHORT,
    SQL_C_STINYINT, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP, SQL_C_UBIGINT,
    SQL_C_ULONG, SQL_C_USHORT, SQL_C_UTINYINT, SQL_C_WCHAR,
};
use flex_odbc::odbc::ffi::{
    SQLBindCol, SQLColAttribute, SQLCopyDesc, SQLDescribeCol, SQLFetch, SQLGetData,
    SQLGetDescField, SQLGetDiagField, SQLGetDiagRec, SQLGetFunctions, SQLGetInfo, SQLGetStmtAttr,
    SQLGetTypeInfo, SQLNumResultCols, SQLSetDescField,
};
use flex_odbc::odbc::handles::{self, Statement};
use flex_odbc::odbc::{
    SQL_ERROR, SQL_HANDLE_STMT, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLCHAR, SQLHDBC, SQLHDESC,
    SQLHSTMT, SQLINTEGER, SQLLEN, SQLPOINTER, SQLRETURN, SQLSMALLINT, SQLUINTEGER, SQLULEN,
    SQLUSMALLINT,
};
use flex_odbc_proto::{Page, Result as ResultMeta};

use crate::report::PhaseSamples;

/// `SQL_DIAG_SQLSTATE`; the diagnostic field identifiers are private to the
/// SDK's FFI module.
const SQL_DIAG_SQLSTATE: SQLSMALLINT = 4;

/// The 26 local phase names, in report order.
pub const PHASES: [&str; 26] = [
    "local.getdata.char",
    "local.getdata.wchar",
    "local.getdata.sint8",
    "local.getdata.uint8",
    "local.getdata.sint16",
    "local.getdata.uint16",
    "local.getdata.sint32",
    "local.getdata.uint32",
    "local.getdata.sint64",
    "local.getdata.uint64",
    "local.getdata.float",
    "local.getdata.double",
    "local.getdata.bit",
    "local.getdata.date",
    "local.getdata.time",
    "local.getdata.timestamp",
    "local.getdata.char_parts",
    "local.getdata.char_parts_probe",
    "local.bindcol.fetch",
    "local.descriptor.get",
    "local.descriptor.set",
    "local.descriptor.copy",
    "local.metadata.typeinfo",
    "local.metadata.describe",
    "local.info",
    "local.diagnostics",
];

const ALL_COLUMNS: [u16; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
const NARROW_COLUMNS: [u16; 3] = [3, 6, 4];
const WIDE_COLUMNS: [u16; 4] = [3, 6, 4, 5];
const FLOAT_COLUMNS: [u16; 5] = [3, 6, 4, 5, 7];
const BIT_COLUMNS: [u16; 2] = [3, 4];
const DATE_COLUMNS: [u16; 1] = [9];
const TEMPORAL_COLUMNS: [u16; 2] = [8, 9];

/// A `DATE_STRUCT`.
#[repr(C)]
#[derive(Default)]
pub struct DateStruct {
    pub year: u16,
    pub month: u16,
    pub day: u16,
}

/// A `TIME_STRUCT`.
#[repr(C)]
#[derive(Default)]
pub struct TimeStruct {
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// A `TIMESTAMP_STRUCT`.
#[repr(C)]
#[derive(Default)]
pub struct TimestampStruct {
    pub year: i16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub fraction: u32,
}

/// The local fixture: one environment, one connected connection, and the
/// pristine page clones.
pub struct Fixture {
    dbc_id: handles::DbcId,
    dbc: SQLHDBC,
    result: ResultMeta,
    page: Page,
}

impl Fixture {
    /// Allocate the environment and a connected connection without a sidecar.
    #[allow(clippy::expect_used)]
    // The fixture allocates handles through the SDK's own registry; a failure
    // is an internal invariant and aborts the benchmark.
    pub fn new() -> Self {
        let env_id = handles::alloc_env();
        let dbc_id =
            handles::alloc_dbc(env_id, handles::WireConnId::new(0)).expect("a connection handle");
        let dbc = handles::get_dbc(dbc_id).expect("the connection object");
        dbc.mark_connected();
        dbc.mark_ever_connected();
        let (result, page) = crate::page::build();
        Self {
            dbc_id,
            dbc: handles::to_handle(dbc_id.get()),
            result,
            page,
        }
    }

    /// The connection handle for the phases that use `SQLGetInfo`.
    pub fn dbc(&self) -> SQLHDBC {
        self.dbc
    }

    /// The pristine result metadata for the fixture sanity checks.
    pub fn result(&self) -> &ResultMeta {
        &self.result
    }

    /// The pristine page for the fixture sanity checks.
    pub fn page(&self) -> &Page {
        &self.page
    }

    /// Allocate a statement and install the prepared result.
    #[allow(clippy::expect_used)]
    // The fixture allocates handles through the SDK's own registry; a failure
    // is an internal invariant and aborts the benchmark.
    pub fn new_statement(&self) -> SQLHSTMT {
        let id = handles::alloc_stmt(self.dbc_id).expect("a statement handle");
        let handle = handles::to_handle(id.get());
        let statement = handles::get_stmt(id).expect("the statement object");
        assert_eq!(
            statement.install_catalog_result(self.result.clone(), self.page.clone(), false),
            SQL_SUCCESS,
            "install_catalog_result"
        );
        handle
    }

    /// Free a statement allocated by [`Fixture::new_statement`].
    pub fn release_statement(&self, handle: SQLHSTMT) {
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handle),
            SQL_SUCCESS,
            "free statement"
        );
    }

    /// Discard a statement's buffered cursor without a sidecar round trip.
    ///
    /// `SQLFreeStmt(SQL_CLOSE)` sends `free_cursor` and fails on a host-only
    /// environment. The local reset drops only the buffered result; the
    /// statement stays executed, which is what the type-info phase needs:
    /// `SQLGetTypeInfo` accepts a statement with no cursor and installs its
    /// own result.
    #[allow(clippy::expect_used)]
    // The handle was allocated by this fixture; a stale token is an internal
    // invariant and aborts the benchmark.
    pub fn clear_cursor(&self, handle: SQLHSTMT) {
        let id = handles::from_handle(handle).expect("a statement token");
        let statement = handles::get_stmt(handles::StmtId::from(id)).expect("the statement object");
        let _ = statement.take_cursor();
    }

    /// Run every phase in report order and collect the raw samples.
    pub fn run_all(&self, iterations: usize, warmup: usize) -> Vec<PhaseSamples> {
        let mut phases = Vec::with_capacity(PHASES.len());
        for spec in GETDATA_SPECS {
            phases.push(self.phase_getdata(spec, iterations, warmup));
        }
        phases.push(self.phase_char_parts(iterations, warmup));
        phases.push(self.phase_char_parts_probe(iterations, warmup));
        phases.push(self.phase_bindcol_fetch(iterations, warmup));
        phases.push(self.phase_descriptor_get(iterations, warmup));
        phases.push(self.phase_descriptor_set(iterations, warmup));
        phases.push(self.phase_descriptor_copy(iterations, warmup));
        phases.push(self.phase_typeinfo(iterations, warmup));
        phases.push(self.phase_describe(iterations, warmup));
        phases.push(self.phase_info(iterations, warmup));
        phases.push(self.phase_diagnostics(iterations, warmup));
        debug_assert_eq!(phases.len(), PHASES.len());
        for (phase, expected) in phases.iter().zip(PHASES) {
            debug_assert_eq!(phase.name, expected);
        }
        phases
    }

    /// Re-run the named phases in the given order on the same fixture and
    /// return their fresh samples.
    pub fn rerun(
        &self,
        names: &[&str],
        iterations: usize,
        warmup: usize,
    ) -> Result<Vec<PhaseSamples>, String> {
        let mut phases = Vec::with_capacity(names.len());
        for &name in names {
            let phase = if let Some(spec) = GETDATA_SPECS.iter().find(|spec| spec.name == name) {
                self.phase_getdata(spec, iterations, warmup)
            } else {
                match name {
                    "local.getdata.char_parts" => self.phase_char_parts(iterations, warmup),
                    "local.getdata.char_parts_probe" => {
                        self.phase_char_parts_probe(iterations, warmup)
                    }
                    "local.bindcol.fetch" => self.phase_bindcol_fetch(iterations, warmup),
                    "local.descriptor.get" => self.phase_descriptor_get(iterations, warmup),
                    "local.descriptor.set" => self.phase_descriptor_set(iterations, warmup),
                    "local.descriptor.copy" => self.phase_descriptor_copy(iterations, warmup),
                    "local.metadata.typeinfo" => self.phase_typeinfo(iterations, warmup),
                    "local.metadata.describe" => self.phase_describe(iterations, warmup),
                    "local.info" => self.phase_info(iterations, warmup),
                    "local.diagnostics" => self.phase_diagnostics(iterations, warmup),
                    other => return Err(format!("unknown local phase {other}")),
                }
            };
            phases.push(phase);
        }
        Ok(phases)
    }

    fn phase_getdata(&self, spec: &TargetSpec, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let mut state = GetDataState::new(spec.kind);
        let samples = measure(
            iterations,
            warmup,
            &mut state,
            |_| statement.reinstall(self),
            |state| {
                if fetch(statement.handle) != SQL_SUCCESS {
                    return false;
                }
                for &column in spec.columns {
                    let pointer = state.target_pointer();
                    let length = state.target_length();
                    let code = get_data(
                        statement.handle,
                        column,
                        spec.target,
                        pointer,
                        length,
                        &mut state.indicator,
                    );
                    if code != SQL_SUCCESS {
                        return false;
                    }
                }
                true
            },
            |ok| {
                assert!(
                    *ok,
                    "{}: a timed call did not return SQL_SUCCESS",
                    spec.name
                )
            },
        );
        PhaseSamples {
            name: spec.name,
            samples,
        }
    }

    fn phase_char_parts(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let mut state = CharPartsState::default();
        let samples = measure(
            iterations,
            warmup,
            &mut state,
            |_| {
                statement.reinstall(self);
                for row in 0..4 {
                    assert_eq!(fetch(statement.handle), SQL_SUCCESS, "position row {row}");
                }
            },
            |state| {
                let mut calls = 0usize;
                loop {
                    let code = get_data(
                        statement.handle,
                        1,
                        SQL_C_CHAR,
                        state.buffer.as_mut_ptr().cast(),
                        8,
                        &mut state.indicator,
                    );
                    calls += 1;
                    if code == SQL_SUCCESS || code != SQL_SUCCESS_WITH_INFO || calls > 1_000 {
                        break;
                    }
                }
                (calls, state.indicator)
            },
            |result| {
                assert_eq!(result.0, 43, "char_parts call count");
                assert_eq!(result.1, 6, "char_parts final indicator");
            },
        );
        PhaseSamples {
            name: "local.getdata.char_parts",
            samples,
        }
    }

    /// Probe the 300-byte character cell with an 8-byte buffer, then continue
    /// it once with a 512-byte buffer. The changed `BufferLength` must serve
    /// the cached bytes rather than re-decode the cell.
    fn phase_char_parts_probe(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let mut state = CharPartsProbeState::default();
        let samples = measure(
            iterations,
            warmup,
            &mut state,
            |_| {
                statement.reinstall(self);
                for row in 0..4 {
                    assert_eq!(fetch(statement.handle), SQL_SUCCESS, "position row {row}");
                }
            },
            |state| {
                let probe = get_data(
                    statement.handle,
                    1,
                    SQL_C_CHAR,
                    state.buffer.as_mut_ptr().cast(),
                    8,
                    &mut state.probe_indicator,
                );
                state.first_part.copy_from_slice(&state.buffer[..7]);
                let continuation = get_data(
                    statement.handle,
                    1,
                    SQL_C_CHAR,
                    state.buffer.as_mut_ptr().cast(),
                    512,
                    &mut state.continuation_indicator,
                );
                let first_matches = state.first_part.iter().all(|byte| *byte == b'x');
                let second_matches = state.buffer[..293].iter().all(|byte| *byte == b'x');
                (
                    probe,
                    continuation,
                    state.probe_indicator,
                    state.continuation_indicator,
                    first_matches && second_matches,
                )
            },
            |result| {
                assert_eq!(result.0, SQL_SUCCESS_WITH_INFO, "the probe part warns");
                assert_eq!(result.1, SQL_SUCCESS, "the larger continuation succeeds");
                assert_eq!(result.2, 300, "the probe indicator is the full length");
                assert_eq!(
                    result.3, 293,
                    "the continuation indicator is the remaining length"
                );
                assert!(result.4, "the two parts reassemble the value");
            },
        );
        PhaseSamples {
            name: "local.getdata.char_parts_probe",
            samples,
        }
    }

    fn phase_bindcol_fetch(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let _bindings = Bindings::new(statement.handle);
        let samples = measure(
            iterations,
            warmup,
            &mut (),
            |_| statement.reinstall(self),
            |_| fetch(statement.handle),
            |code| assert_eq!(*code, SQL_SUCCESS, "local.bindcol.fetch"),
        );
        PhaseSamples {
            name: "local.bindcol.fetch",
            samples,
        }
    }

    fn phase_descriptor_get(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let ird = statement_attr_descriptor(statement.handle, odbc::SQL_ATTR_IMP_ROW_DESC);
        let mut value: SQLLEN = 0;
        let samples = measure(
            iterations,
            warmup,
            &mut value,
            |_| {},
            |value| {
                get_desc_field(
                    ird,
                    1,
                    odbc::SQL_DESC_TYPE as SQLSMALLINT,
                    (value as *mut SQLLEN).cast(),
                    8,
                )
            },
            |code| assert_eq!(*code, SQL_SUCCESS, "local.descriptor.get"),
        );
        PhaseSamples {
            name: "local.descriptor.get",
            samples,
        }
    }

    fn phase_descriptor_set(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let ard = statement_attr_descriptor(statement.handle, odbc::SQL_ATTR_APP_ROW_DESC);
        let samples = measure(
            iterations,
            warmup,
            &mut (),
            |_| {},
            |_| {
                set_desc_field(
                    ard,
                    0,
                    odbc::SQL_DESC_ARRAY_SIZE as SQLSMALLINT,
                    1usize as SQLPOINTER,
                    0,
                )
            },
            |code| assert_eq!(*code, SQL_SUCCESS, "local.descriptor.set"),
        );
        PhaseSamples {
            name: "local.descriptor.set",
            samples,
        }
    }

    fn phase_descriptor_copy(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let ird = statement_attr_descriptor(statement.handle, odbc::SQL_ATTR_IMP_ROW_DESC);
        let ard = statement_attr_descriptor(statement.handle, odbc::SQL_ATTR_APP_ROW_DESC);
        let samples = measure(
            iterations,
            warmup,
            &mut (),
            |_| {},
            |_| copy_desc(ird, ard),
            |code| assert_eq!(*code, SQL_SUCCESS, "local.descriptor.copy"),
        );
        PhaseSamples {
            name: "local.descriptor.copy",
            samples,
        }
    }

    fn phase_typeinfo(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let samples = measure(
            iterations,
            warmup,
            &mut (),
            |_| {
                // A host-only environment has no sidecar to release the
                // cursor, so drop the buffered result locally. `SQLGetTypeInfo`
                // installs its own result and does not need the executed flag
                // cleared.
                statement.clear_cursor();
            },
            |_| {
                if get_type_info(statement.handle, odbc::type_info::SQL_ALL_TYPES) != SQL_SUCCESS {
                    return false;
                }
                (0..7).all(|_| fetch(statement.handle) == SQL_SUCCESS)
            },
            |ok| assert!(*ok, "local.metadata.typeinfo"),
        );
        PhaseSamples {
            name: "local.metadata.typeinfo",
            samples,
        }
    }

    fn phase_describe(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let mut state = DescribeState::default();
        let samples = measure(
            iterations,
            warmup,
            &mut state,
            |_| {},
            |state| {
                if num_result_cols(statement.handle, &mut state.count) != SQL_SUCCESS
                    || state.count != 10
                {
                    return false;
                }
                for column in 1..=10 {
                    if state.describe_into(statement.handle, column) != SQL_SUCCESS {
                        return false;
                    }
                    let code = col_attribute(
                        statement.handle,
                        column,
                        odbc::SQL_DESC_NAME,
                        state.attribute_text.as_mut_ptr().cast(),
                        256,
                        &mut state.attribute_text_length,
                        std::ptr::null_mut(),
                    );
                    if code != SQL_SUCCESS {
                        return false;
                    }
                    let code = col_attribute(
                        statement.handle,
                        column,
                        odbc::SQL_DESC_TYPE,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        &mut state.attribute_type,
                    );
                    if code != SQL_SUCCESS {
                        return false;
                    }
                }
                true
            },
            |ok| assert!(*ok, "local.metadata.describe"),
        );
        PhaseSamples {
            name: "local.metadata.describe",
            samples,
        }
    }

    fn phase_info(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let mut state = InfoState::default();
        let dbc = self.dbc;
        let samples = measure(
            iterations,
            warmup,
            &mut state,
            |_| {},
            |state| {
                for info_type in [
                    odbc::SQL_DRIVER_NAME,
                    odbc::SQL_DRIVER_VER,
                    odbc::SQL_DRIVER_ODBC_VER,
                ] {
                    let code = get_info(
                        dbc,
                        info_type,
                        state.text.as_mut_ptr().cast(),
                        256,
                        &mut state.text_length,
                    );
                    if code != SQL_SUCCESS {
                        return false;
                    }
                }
                for info_type in [
                    odbc::SQL_MAX_CONCURRENT_ACTIVITIES,
                    odbc::SQL_ACTIVE_STATEMENTS,
                ] {
                    let code = get_info(
                        dbc,
                        info_type,
                        (&mut state.small as *mut SQLUSMALLINT).cast(),
                        2,
                        std::ptr::null_mut(),
                    );
                    if code != SQL_SUCCESS {
                        return false;
                    }
                }
                let code = get_info(
                    dbc,
                    odbc::SQL_GETDATA_EXTENSIONS,
                    (&mut state.wide as *mut SQLUINTEGER).cast(),
                    4,
                    std::ptr::null_mut(),
                );
                if code != SQL_SUCCESS {
                    return false;
                }
                get_functions(
                    dbc,
                    odbc::SQL_API_ODBC3_ALL_FUNCTIONS,
                    state.bitmap.as_mut_ptr(),
                ) == SQL_SUCCESS
            },
            |ok| assert!(*ok, "local.info"),
        );
        PhaseSamples {
            name: "local.info",
            samples,
        }
    }

    fn phase_diagnostics(&self, iterations: usize, warmup: usize) -> PhaseSamples {
        let statement = PhaseStmt::new(self);
        let mut state = DiagnosticState::default();
        let samples = measure(
            iterations,
            warmup,
            &mut state,
            |_| {},
            |state| {
                let code = state.describe_into(statement.handle, 11);
                if code != SQL_ERROR {
                    return false;
                }
                let code = get_diag_rec(
                    SQL_HANDLE_STMT,
                    statement.handle,
                    1,
                    state.sql_state.as_mut_ptr(),
                    &mut state.native_error,
                    state.message.as_mut_ptr(),
                    256,
                    &mut state.message_length,
                );
                if code != SQL_SUCCESS {
                    return false;
                }
                let code = get_diag_field(
                    SQL_HANDLE_STMT,
                    statement.handle,
                    1,
                    SQL_DIAG_SQLSTATE,
                    state.field_sql_state.as_mut_ptr().cast(),
                    6,
                    &mut state.field_length,
                );
                if code != SQL_SUCCESS {
                    return false;
                }
                &state.sql_state[..5] == b"07009" && &state.field_sql_state[..5] == b"07009"
            },
            |ok| assert!(*ok, "local.diagnostics"),
        );
        PhaseSamples {
            name: "local.diagnostics",
            samples,
        }
    }
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}

/// A statement allocated for one phase. Freeing the phase statement is local:
/// the host-only environment has no channel to notify.
struct PhaseStmt {
    handle: SQLHSTMT,
    statement: Arc<Statement>,
}

impl PhaseStmt {
    #[allow(clippy::expect_used)]
    // The fixture allocates handles through the SDK's own registry; a failure
    // is an internal invariant and aborts the benchmark.
    fn new(fixture: &Fixture) -> Self {
        let id = handles::alloc_stmt(fixture.dbc_id).expect("a statement handle");
        let handle = handles::to_handle(id.get());
        let statement = handles::get_stmt(id).expect("the statement object");
        assert_eq!(
            statement.install_catalog_result(fixture.result.clone(), fixture.page.clone(), false),
            SQL_SUCCESS,
            "install_catalog_result"
        );
        Self { handle, statement }
    }

    fn reinstall(&self, fixture: &Fixture) {
        assert_eq!(
            self.statement.install_catalog_result(
                fixture.result.clone(),
                fixture.page.clone(),
                false
            ),
            SQL_SUCCESS,
            "reinstall result+page"
        );
    }

    fn clear_cursor(&self) {
        let _ = self.statement.take_cursor();
    }
}

impl Drop for PhaseStmt {
    fn drop(&mut self) {
        let _ = handles::free(SQL_HANDLE_STMT, self.handle);
    }
}

/// One `SQLGetData` target and its source columns.
struct TargetSpec {
    name: &'static str,
    target: SQLSMALLINT,
    columns: &'static [u16],
    kind: BufferKind,
}

#[derive(Clone, Copy)]
enum BufferKind {
    Character,
    Fixed(SQLLEN),
    Date,
    Time,
    Timestamp,
}

static GETDATA_SPECS: &[TargetSpec] = &[
    TargetSpec {
        name: "local.getdata.char",
        target: SQL_C_CHAR,
        columns: &ALL_COLUMNS,
        kind: BufferKind::Character,
    },
    TargetSpec {
        name: "local.getdata.wchar",
        target: SQL_C_WCHAR,
        columns: &ALL_COLUMNS,
        kind: BufferKind::Character,
    },
    TargetSpec {
        name: "local.getdata.sint8",
        target: SQL_C_STINYINT,
        columns: &NARROW_COLUMNS,
        kind: BufferKind::Fixed(1),
    },
    TargetSpec {
        name: "local.getdata.uint8",
        target: SQL_C_UTINYINT,
        columns: &NARROW_COLUMNS,
        kind: BufferKind::Fixed(1),
    },
    TargetSpec {
        name: "local.getdata.sint16",
        target: SQL_C_SSHORT,
        columns: &WIDE_COLUMNS,
        kind: BufferKind::Fixed(2),
    },
    TargetSpec {
        name: "local.getdata.uint16",
        target: SQL_C_USHORT,
        columns: &WIDE_COLUMNS,
        kind: BufferKind::Fixed(2),
    },
    TargetSpec {
        name: "local.getdata.sint32",
        target: SQL_C_SLONG,
        columns: &WIDE_COLUMNS,
        kind: BufferKind::Fixed(4),
    },
    TargetSpec {
        name: "local.getdata.uint32",
        target: SQL_C_ULONG,
        columns: &WIDE_COLUMNS,
        kind: BufferKind::Fixed(4),
    },
    TargetSpec {
        name: "local.getdata.sint64",
        target: SQL_C_SBIGINT,
        columns: &WIDE_COLUMNS,
        kind: BufferKind::Fixed(8),
    },
    TargetSpec {
        name: "local.getdata.uint64",
        target: SQL_C_UBIGINT,
        columns: &WIDE_COLUMNS,
        kind: BufferKind::Fixed(8),
    },
    TargetSpec {
        name: "local.getdata.float",
        target: SQL_C_FLOAT,
        columns: &FLOAT_COLUMNS,
        kind: BufferKind::Fixed(4),
    },
    TargetSpec {
        name: "local.getdata.double",
        target: SQL_C_DOUBLE,
        columns: &FLOAT_COLUMNS,
        kind: BufferKind::Fixed(8),
    },
    TargetSpec {
        name: "local.getdata.bit",
        target: SQL_C_BIT,
        columns: &BIT_COLUMNS,
        kind: BufferKind::Fixed(1),
    },
    TargetSpec {
        name: "local.getdata.date",
        target: SQL_C_TYPE_DATE,
        columns: &DATE_COLUMNS,
        kind: BufferKind::Date,
    },
    TargetSpec {
        name: "local.getdata.time",
        target: SQL_C_TYPE_TIME,
        columns: &TEMPORAL_COLUMNS,
        kind: BufferKind::Time,
    },
    TargetSpec {
        name: "local.getdata.timestamp",
        target: SQL_C_TYPE_TIMESTAMP,
        columns: &TEMPORAL_COLUMNS,
        kind: BufferKind::Timestamp,
    },
];

struct GetDataState {
    kind: BufferKind,
    buffer: [u8; 512],
    date: DateStruct,
    time: TimeStruct,
    timestamp: TimestampStruct,
    indicator: SQLLEN,
}

impl GetDataState {
    fn new(kind: BufferKind) -> Self {
        Self {
            kind,
            buffer: [0; 512],
            date: DateStruct::default(),
            time: TimeStruct::default(),
            timestamp: TimestampStruct::default(),
            indicator: 0,
        }
    }

    fn target_pointer(&mut self) -> SQLPOINTER {
        match self.kind {
            BufferKind::Character | BufferKind::Fixed(_) => self.buffer.as_mut_ptr().cast(),
            BufferKind::Date => (std::ptr::addr_of_mut!(self.date)).cast(),
            BufferKind::Time => (std::ptr::addr_of_mut!(self.time)).cast(),
            BufferKind::Timestamp => (std::ptr::addr_of_mut!(self.timestamp)).cast(),
        }
    }

    fn target_length(&self) -> SQLLEN {
        match self.kind {
            BufferKind::Character => 512,
            BufferKind::Fixed(length) => length,
            BufferKind::Date => 6,
            BufferKind::Time => 6,
            BufferKind::Timestamp => 16,
        }
    }
}

#[derive(Default)]
struct CharPartsState {
    buffer: [u8; 8],
    indicator: SQLLEN,
}

struct CharPartsProbeState {
    buffer: [u8; 512],
    first_part: [u8; 7],
    probe_indicator: SQLLEN,
    continuation_indicator: SQLLEN,
}

impl Default for CharPartsProbeState {
    fn default() -> Self {
        Self {
            buffer: [0; 512],
            first_part: [0; 7],
            probe_indicator: 0,
            continuation_indicator: 0,
        }
    }
}

struct DescribeState {
    count: SQLSMALLINT,
    name: [u8; 256],
    name_length: SQLSMALLINT,
    data_type: SQLSMALLINT,
    column_size: SQLULEN,
    decimal_digits: SQLSMALLINT,
    nullable: SQLSMALLINT,
    attribute_text: [u8; 256],
    attribute_text_length: SQLSMALLINT,
    attribute_type: SQLLEN,
}

impl Default for DescribeState {
    fn default() -> Self {
        Self {
            count: 0,
            name: [0; 256],
            name_length: 0,
            data_type: 0,
            column_size: 0,
            decimal_digits: 0,
            nullable: 0,
            attribute_text: [0; 256],
            attribute_text_length: 0,
            attribute_type: 0,
        }
    }
}

impl DescribeState {
    fn describe_into(&mut self, statement: SQLHSTMT, column: SQLUSMALLINT) -> SQLRETURN {
        // SAFETY: the name buffer is 256 bytes and every output pointer refers
        // to a live field of `self`.
        unsafe {
            SQLDescribeCol(
                statement,
                column,
                self.name.as_mut_ptr(),
                256,
                &mut self.name_length,
                &mut self.data_type,
                &mut self.column_size,
                &mut self.decimal_digits,
                &mut self.nullable,
            )
        }
    }
}

struct InfoState {
    text: [u8; 256],
    text_length: SQLSMALLINT,
    small: SQLUSMALLINT,
    wide: SQLUINTEGER,
    bitmap: [SQLUSMALLINT; 250],
}

impl Default for InfoState {
    fn default() -> Self {
        Self {
            text: [0; 256],
            text_length: 0,
            small: 0,
            wide: 0,
            bitmap: [0; 250],
        }
    }
}

struct DiagnosticState {
    name: [u8; 256],
    name_length: SQLSMALLINT,
    data_type: SQLSMALLINT,
    column_size: SQLULEN,
    decimal_digits: SQLSMALLINT,
    nullable: SQLSMALLINT,
    sql_state: [u8; 6],
    native_error: SQLINTEGER,
    message: [u8; 256],
    message_length: SQLSMALLINT,
    field_sql_state: [u8; 6],
    field_length: SQLSMALLINT,
}

impl Default for DiagnosticState {
    fn default() -> Self {
        Self {
            name: [0; 256],
            name_length: 0,
            data_type: 0,
            column_size: 0,
            decimal_digits: 0,
            nullable: 0,
            sql_state: [0; 6],
            native_error: 0,
            message: [0; 256],
            message_length: 0,
            field_sql_state: [0; 6],
            field_length: 0,
        }
    }
}

impl DiagnosticState {
    fn describe_into(&mut self, statement: SQLHSTMT, column: SQLUSMALLINT) -> SQLRETURN {
        // SAFETY: the name buffer is 256 bytes and every output pointer refers
        // to a live field of `self`.
        unsafe {
            SQLDescribeCol(
                statement,
                column,
                self.name.as_mut_ptr(),
                256,
                &mut self.name_length,
                &mut self.data_type,
                &mut self.column_size,
                &mut self.decimal_digits,
                &mut self.nullable,
            )
        }
    }
}

/// Bind one buffer per column of the page. The buffers live as long as the
/// bindings the driver holds.
struct Bindings {
    varchar: Vec<u8>,
    wvarchar: Vec<u8>,
    numeric_text: Vec<u8>,
    bit: Vec<u8>,
    decimal: Vec<u8>,
    integer: Vec<u8>,
    double: Vec<u8>,
    timestamp: Box<TimestampStruct>,
    date: Box<DateStruct>,
    binary: Vec<u8>,
    indicators: Vec<SQLLEN>,
}

impl Bindings {
    fn new(statement: SQLHSTMT) -> Self {
        let mut bindings = Self {
            varchar: vec![0; 64],
            wvarchar: vec![0; 64],
            numeric_text: vec![0; 16],
            bit: vec![0; 1],
            decimal: vec![0; 8],
            integer: vec![0; 4],
            double: vec![0; 8],
            timestamp: Box::new(TimestampStruct::default()),
            date: Box::new(DateStruct::default()),
            binary: vec![0; 16],
            indicators: vec![0; 10],
        };

        let pointer = bindings.varchar.as_mut_ptr().cast();
        let indicator = &mut bindings.indicators[0] as *mut SQLLEN;
        bind_col(statement, 1, SQL_C_CHAR, pointer, 64, indicator);

        let pointer = bindings.wvarchar.as_mut_ptr().cast();
        let indicator = &mut bindings.indicators[1] as *mut SQLLEN;
        bind_col(statement, 2, SQL_C_WCHAR, pointer, 64, indicator);

        let pointer = bindings.numeric_text.as_mut_ptr().cast();
        let indicator = &mut bindings.indicators[2] as *mut SQLLEN;
        bind_col(statement, 3, SQL_C_CHAR, pointer, 16, indicator);

        let pointer = bindings.bit.as_mut_ptr().cast();
        let indicator = &mut bindings.indicators[3] as *mut SQLLEN;
        bind_col(statement, 4, SQL_C_BIT, pointer, 1, indicator);

        let pointer = bindings.decimal.as_mut_ptr().cast();
        let indicator = &mut bindings.indicators[4] as *mut SQLLEN;
        bind_col(statement, 5, SQL_C_DOUBLE, pointer, 8, indicator);

        let pointer = bindings.integer.as_mut_ptr().cast();
        let indicator = &mut bindings.indicators[5] as *mut SQLLEN;
        bind_col(statement, 6, SQL_C_SLONG, pointer, 4, indicator);

        let pointer = bindings.double.as_mut_ptr().cast();
        let indicator = &mut bindings.indicators[6] as *mut SQLLEN;
        bind_col(statement, 7, SQL_C_DOUBLE, pointer, 8, indicator);

        let pointer = (std::ptr::addr_of_mut!(*bindings.timestamp)).cast();
        let indicator = &mut bindings.indicators[7] as *mut SQLLEN;
        bind_col(statement, 8, SQL_C_TYPE_TIMESTAMP, pointer, 16, indicator);

        let pointer = (std::ptr::addr_of_mut!(*bindings.date)).cast();
        let indicator = &mut bindings.indicators[8] as *mut SQLLEN;
        bind_col(statement, 9, SQL_C_TYPE_DATE, pointer, 6, indicator);

        let pointer = bindings.binary.as_mut_ptr().cast();
        let indicator = &mut bindings.indicators[9] as *mut SQLLEN;
        bind_col(statement, 10, SQL_C_CHAR, pointer, 16, indicator);

        bindings
    }
}

/// Run the warm-up and recorded iterations of one phase.
///
/// `reset` runs before every timed sequence, outside the clock. `verify` sees
/// the sequence's result after its elapsed time has been captured.
fn measure<S, T>(
    iterations: usize,
    warmup: usize,
    state: &mut S,
    mut reset: impl FnMut(&mut S),
    mut timed: impl FnMut(&mut S) -> T,
    mut verify: impl FnMut(&T),
) -> Vec<u64> {
    for _ in 0..warmup {
        reset(state);
        let result = timed(state);
        verify(&result);
    }
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        reset(state);
        let start = Instant::now();
        let result = timed(state);
        let elapsed = start.elapsed().as_nanos() as u64;
        verify(&result);
        samples.push(elapsed);
    }
    samples
}

fn fetch(statement: SQLHSTMT) -> SQLRETURN {
    // SAFETY: `statement` is a live statement handle owned by the phase.
    unsafe { SQLFetch(statement) }
}

fn get_data(
    statement: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target: SQLPOINTER,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the caller passes a buffer of at least `buffer_length` bytes and
    // a writable indicator that both live through the call.
    unsafe {
        SQLGetData(
            statement,
            column,
            target_type,
            target,
            buffer_length,
            indicator,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn bind_col(
    statement: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target: SQLPOINTER,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) {
    // SAFETY: the caller passes buffers that live as long as the statement.
    let code = unsafe {
        SQLBindCol(
            statement,
            column,
            target_type,
            target,
            buffer_length,
            indicator,
        )
    };
    assert_eq!(code, SQL_SUCCESS, "SQLBindCol column {column}");
}

fn get_type_info(statement: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
    // SAFETY: `statement` is a live statement handle owned by the phase.
    unsafe { SQLGetTypeInfo(statement, data_type) }
}

fn num_result_cols(statement: SQLHSTMT, count: *mut SQLSMALLINT) -> SQLRETURN {
    // SAFETY: `count` points to a live SQLSMALLINT.
    unsafe { SQLNumResultCols(statement, count) }
}

#[allow(clippy::too_many_arguments)]
fn col_attribute(
    statement: SQLHSTMT,
    column: SQLUSMALLINT,
    field: SQLUSMALLINT,
    character: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
    numeric: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the caller passes output buffers that are writable for the sizes
    // supplied (or null, which the SDK guards).
    unsafe {
        SQLColAttribute(
            statement,
            column,
            field,
            character,
            buffer_length,
            string_length,
            numeric,
        )
    }
}

fn get_info(
    handle: SQLHDBC,
    info_type: SQLUSMALLINT,
    value: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: the caller passes output buffers writable for the size supplied.
    unsafe { SQLGetInfo(handle, info_type, value, buffer_length, string_length) }
}

fn get_functions(
    handle: SQLHDBC,
    function_id: SQLUSMALLINT,
    supported: *mut SQLUSMALLINT,
) -> SQLRETURN {
    // SAFETY: `supported` points to at least 250 writable words.
    unsafe { SQLGetFunctions(handle, function_id, supported) }
}

fn statement_attr_descriptor(statement: SQLHSTMT, attribute: SQLINTEGER) -> SQLHDESC {
    let mut handle: SQLULEN = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: `handle` is an 8-byte output buffer and `length` is a writable
    // SQLINTEGER.
    let code = unsafe {
        SQLGetStmtAttr(
            statement,
            attribute,
            (&mut handle as *mut SQLULEN).cast(),
            8,
            &mut length,
        )
    };
    assert_eq!(code, SQL_SUCCESS, "SQLGetStmtAttr({attribute})");
    assert_ne!(handle, 0, "SQLGetStmtAttr({attribute}) returned no handle");
    handle as SQLHDESC
}

fn get_desc_field(
    descriptor: SQLHDESC,
    record: SQLSMALLINT,
    field: SQLSMALLINT,
    value: SQLPOINTER,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: `descriptor` is a live descriptor handle and `value` is writable
    // for `buffer_length` bytes.
    unsafe {
        SQLGetDescField(
            descriptor,
            record,
            field,
            value,
            buffer_length,
            std::ptr::null_mut(),
        )
    }
}

fn set_desc_field(
    descriptor: SQLHDESC,
    record: SQLSMALLINT,
    field: SQLSMALLINT,
    value: SQLPOINTER,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: an integer field carries its value inside the pointer argument.
    unsafe { SQLSetDescField(descriptor, record, field, value, buffer_length) }
}

fn copy_desc(source: SQLHDESC, target: SQLHDESC) -> SQLRETURN {
    // SAFETY: both handles are live descriptor handles from `SQLGetStmtAttr`.
    unsafe { SQLCopyDesc(source, target) }
}

#[allow(clippy::too_many_arguments)]
fn get_diag_rec(
    handle_type: SQLSMALLINT,
    handle: odbc::SQLHANDLE,
    record: SQLSMALLINT,
    sql_state: *mut SQLCHAR,
    native_error: *mut SQLINTEGER,
    message: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    text_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: every output pointer refers to a live buffer writable for the
    // size supplied.
    unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            record,
            sql_state,
            native_error,
            message,
            buffer_length,
            text_length,
        )
    }
}

fn get_diag_field(
    handle_type: SQLSMALLINT,
    handle: odbc::SQLHANDLE,
    record: SQLSMALLINT,
    field: SQLSMALLINT,
    info: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: `info` is writable for `buffer_length` bytes and `string_length`
    // is a writable SQLSMALLINT.
    unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            record,
            field,
            info,
            buffer_length,
            string_length,
        )
    }
}
