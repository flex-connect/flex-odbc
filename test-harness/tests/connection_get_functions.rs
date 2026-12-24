// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the host's `SQLGetFunctions` surface and array shapes.
//!
//! The captured `get_functions_*` scenarios replay through the golden suite and
//! assert only the return code and SQLSTATE. This file pins the host-owned
//! answers the SQL Server capture cannot portably assert: which defined ids are
//! supported, the two array encodings, and the direct-FFI error paths the Driver
//! Manager screens (before connect, after disconnect, invalid id, null handle).

use flex_odbc_test_harness::*;

fn connect(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
}

/// Call `SQLGetFunctions` for an individual id and return its one-word answer.
fn individual(dbc: SQLHDBC, function_id: SQLUSMALLINT) -> (SQLRETURN, SQLUSMALLINT) {
    let (return_code, words) = get_functions(dbc, function_id);
    (return_code, words.first().copied().unwrap_or(SQL_FALSE))
}

fn expect_individual(dbc: SQLHDBC, function_id: SQLUSMALLINT, expected: SQLUSMALLINT) {
    let (return_code, supported) = individual(dbc, function_id);
    assert_eq!(
        (return_code, supported),
        (SQL_SUCCESS, expected),
        "SQLGetFunctions({function_id})"
    );
}

#[test]
fn connection_get_functions() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);

    // --- A sequence error before the connection is opened ---
    assert_eq!(individual(dbc, SQL_API_SQLFETCH).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY010", "get_functions before connect");

    connect(dbc);

    // --- Individual selector: exported TRUE, defined-but-unimplemented FALSE ---
    for supported in [
        SQL_API_SQLALLOCCONNECT,
        SQL_API_SQLALLOCENV,
        SQL_API_SQLBINDCOL,
        SQL_API_SQLCANCEL,
        SQL_API_SQLCANCELHANDLE,
        SQL_API_SQLCOLATTRIBUTE,
        SQL_API_SQLCONNECT,
        SQL_API_SQLDESCRIBECOL,
        SQL_API_SQLDISCONNECT,
        SQL_API_SQLDRIVERCONNECT,
        SQL_API_SQLENDTRAN,
        SQL_API_SQLEXECDIRECT,
        SQL_API_SQLEXECUTE,
        SQL_API_SQLFETCH,
        SQL_API_SQLFETCHSCROLL,
        SQL_API_SQLEXTENDEDFETCH,
        SQL_API_SQLFREECONNECT,
        SQL_API_SQLFREEENV,
        SQL_API_SQLFREESTMT,
        SQL_API_SQLGETDATA,
        SQL_API_SQLGETFUNCTIONS,
        SQL_API_SQLGETINFO,
        SQL_API_SQLGETTYPEINFO,
        SQL_API_SQLCOLUMNS,
        SQL_API_SQLCOLUMNPRIVILEGES,
        SQL_API_SQLTABLES,
        SQL_API_SQLNUMRESULTCOLS,
        SQL_API_SQLNUMPARAMS,
        SQL_API_SQLDESCRIBEPARAM,
        SQL_API_SQLBINDPARAMETER,
        SQL_API_SQLPREPARE,
        SQL_API_SQLROWCOUNT,
        SQL_API_SQLALLOCHANDLE,
        SQL_API_SQLCLOSECURSOR,
        SQL_API_SQLFREEHANDLE,
        SQL_API_SQLGETDIAGFIELD,
        SQL_API_SQLGETDIAGREC,
        SQL_API_SQLSETDESCFIELD,
        SQL_API_SQLGETDESCREC,
        SQL_API_SQLCOPYDESC,
        SQL_API_SQLSETENVATTR,
        SQL_API_SQLGETENVATTR,
        SQL_API_SQLGETCONNECTATTR,
        SQL_API_SQLSETCONNECTATTR,
        SQL_API_SQLGETSTMTATTR,
        SQL_API_SQLSETSTMTATTR,
        SQL_API_SQLSETCURSORNAME,
        SQL_API_SQLGETCURSORNAME,
        SQL_API_SQLNATIVESQL,
        SQL_API_SQLTABLEPRIVILEGES,
        SQL_API_SQLCOMPLETEASYNC,
        // The Driver Manager implements these, so the driver reports them.
        SQL_API_SQLDATASOURCES,
        SQL_API_SQLDRIVERS,
    ] {
        expect_individual(dbc, supported, SQL_TRUE);
    }

    for unsupported in [SQL_API_SQLALLOCHANDLESTD, SQL_API_SQLPRIVATEDRIVERS] {
        expect_individual(dbc, unsupported, SQL_FALSE);
    }

    // --- An undefined FunctionId is HY095 (the DM answer, enforced directly) ---
    assert_eq!(get_functions(dbc, 9999).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY095", "invalid function id");

    // --- The ODBC3 250-word bitmap ---
    let (return_code, bitmap) = get_functions(dbc, SQL_API_ODBC3_ALL_FUNCTIONS);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(bitmap.len(), SQL_API_ODBC3_ALL_FUNCTIONS_SIZE);
    for supported in [
        SQL_API_SQLFETCH,
        SQL_API_SQLFETCHSCROLL,
        SQL_API_SQLEXTENDEDFETCH,
        SQL_API_SQLGETFUNCTIONS,
        SQL_API_SQLDATASOURCES,
        SQL_API_SQLDRIVERS,
        SQL_API_SQLALLOCHANDLE,
        SQL_API_SQLSETENVATTR,
        SQL_API_SQLGETENVATTR,
        SQL_API_SQLGETCONNECTATTR,
        SQL_API_SQLSETSTMTATTR,
        SQL_API_SQLCANCEL,
        SQL_API_SQLCANCELHANDLE,
        SQL_API_SQLSTATISTICS,
        SQL_API_SQLSPECIALCOLUMNS,
        SQL_API_SQLPROCEDURES,
        SQL_API_SQLPROCEDURECOLUMNS,
        SQL_API_SQLGETDESCREC,
        SQL_API_SQLSETDESCREC,
        SQL_API_SQLTABLEPRIVILEGES,
        SQL_API_SQLCOLUMNPRIVILEGES,
        SQL_API_SQLENDTRAN,
        SQL_API_SQLMORERESULTS,
        SQL_API_SQLPARAMDATA,
        SQL_API_SQLPUTDATA,
        SQL_API_SQLCOMPLETEASYNC,
    ] {
        assert!(
            sql_func_exists(&bitmap, supported),
            "SQL_FUNC_EXISTS failed for {supported}"
        );
    }
    // The whole bitmap pins the host surface: the supported ids of the 96
    // exported symbols (the wide symbols share their ANSI ids), plus the two
    // Driver Manager functions SQLDataSources and SQLDrivers.
    let set_bits: usize = bitmap.iter().map(|word| word.count_ones() as usize).sum();
    assert_eq!(set_bits, 67, "the supported-function surface drifted");
    // SQL_API_SQLCANCELHANDLE (1550) is word 96, bit 14, which must be set.
    assert_eq!(bitmap[96] & (1 << 14), 1 << 14);
    // SQL_API_SQLCOMPLETEASYNC (1551) is word 96, bit 15, which must be set.
    assert_eq!(bitmap[96] & (1 << 15), 1 << 15);

    // --- The ODBC2 100-element array, indexed by id ---
    let (return_code, array) = get_functions(dbc, SQL_API_ALL_FUNCTIONS);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(array.len(), SQL_API_ALL_FUNCTIONS_SIZE);
    for supported in [
        SQL_API_SQLFETCH,
        SQL_API_SQLGETFUNCTIONS,
        SQL_API_SQLDATASOURCES,
        SQL_API_SQLDRIVERS,
        SQL_API_SQLALLOCCONNECT,
        SQL_API_SQLBINDCOL,
        SQL_API_SQLCANCEL,
        SQL_API_SQLCOLUMNPRIVILEGES,
        SQL_API_SQLMORERESULTS,
        SQL_API_SQLBULKOPERATIONS,
    ] {
        assert_eq!(
            array[usize::from(supported)],
            SQL_TRUE,
            "ODBC2 array[{supported}]"
        );
    }
    for unsupported in [SQL_API_SQLALLOCHANDLESTD, SQL_API_SQLPRIVATEDRIVERS] {
        assert_eq!(
            array[usize::from(unsupported)],
            SQL_FALSE,
            "ODBC2 array[{unsupported}]"
        );
    }
    // Only the supported ids below 100 are representable in this array.
    let represented = array.iter().filter(|value| **value == SQL_TRUE).count();
    assert_eq!(represented, 47, "the ODBC2 array surface drifted");

    // --- A null output pointer writes nothing and succeeds ---
    // SAFETY: the connection handle is live and the null output pointer is the
    // guarded case this call is testing.
    assert_eq!(
        unsafe { SQLGetFunctions(dbc, SQL_API_SQLFETCH, std::ptr::null_mut()) },
        SQL_SUCCESS
    );
    // SAFETY: as above; the selector is irrelevant when the pointer is null.
    assert_eq!(
        unsafe { SQLGetFunctions(dbc, 9999, std::ptr::null_mut()) },
        SQL_SUCCESS
    );

    // --- After disconnect the connection is back in the allocated state ---
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(individual(dbc, SQL_API_SQLFETCH).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY010",
        "get_functions after disconnect",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");

    // --- A null handle is rejected before touching the output buffer ---
    let mut supported: SQLUSMALLINT = SQL_TRUE;
    // SAFETY: the null handle is the case under test; the output cell is live.
    assert_eq!(
        unsafe { SQLGetFunctions(std::ptr::null_mut(), SQL_API_SQLFETCH, &mut supported) },
        SQL_INVALID_HANDLE
    );
    assert_eq!(supported, SQL_TRUE, "a null handle must not write output");
}
