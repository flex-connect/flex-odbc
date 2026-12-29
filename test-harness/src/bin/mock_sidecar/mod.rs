//! A minimal sidecar used by the host's end-to-end and ABI tests.
//!
//! It speaks the versioned protocol: a [`flex_odbc_proto::Request`] /
//! [`flex_odbc_proto::Response`] envelope over the unary `Sidecar.Call` TLS
//! gRPC service, with all logging on stderr.
//!
//! Behaviour is driven by environment variables:
//! - `MOCK_SIDECAR_MODE=ok|raw-sql|bench|bench-floor|fail|exec-fail|exec-no-data|exec-success-with-info|exec-success-with-info-affected|exec-affected-rows-overflow|execute-fail|execute-no-data|execute-malformed-static-page|prepare-fail|tables-fail|columns-fail|primary-keys-fail|statistics-fail|procedures-fail|table-privileges-fail|column-privileges-fail|procedure-columns-fail|tables-no-result|tables-no-result-with-info|columns-no-result|columns-no-result-with-info|tables-no-page|columns-no-page|type-info-fail|type-info-no-result|type-info-no-page|type-info-malformed-page|type-info-malformed-static-page|type-info-wrong-body|type-info-distinct|type-info-static|type-info-extra-column|type-info-warn|wrong-request-id|no-response-body|alloc-env-fail|bad-version|die-after-env|die-after-connect|die-after-prepare|die-after-execute|more-results-fail|more-results-wrong-body|more-results-empty|free-stmt-fail|free-cursor-fail|free-connect-fail|disconnect-and-free-connect-fail|fetch-batches|exec-malformed-cell|columns-batches|get-info-fail|get-info-malformed|describe-param-malformed|exec-direct-wrong-body|fetch-wrong-body|fetch-success-no-page|disconnect-wrong-body|disconnect-fail|hang|hang-<operation>|slow|async-hold|async-hold-<operation>|cancel-hang|cancel-exec-direct|cancel-execute|cancel-fetch|cancel-scan|no-output-parameters|connect-success-with-info|auth-none|auth-material-only|auth-config-only|auth-both|auth-config-empty|auth-config-fail|auth-config-malformed|auth-config-hang|auth-reject|auth-record|auth-refresh|auth-refresh-reject|auth-refresh-malformed|auth-refresh-closed|auth-refresh-hang|auth-refresh-cancel|auth-reject-no-refresh`
//!
//! The default is `ok`. `bench` clones a prebuilt `Result` and first `Page`
//! (and the multi-page remainder) from a process cache keyed by the exact raw
//! query text and effective page bound, instead of constructing them per
//! request; the first request for each key builds the entry once. The cache
//! covers only the single-statement, non-static query path: static-cursor,
//! batch, DML, catalog, `get_info`, lifecycle, attribute, auth, cancel, and
//! fault-mode replies keep the `ok` path. `bench-floor` is the null-result
//! control: query-execution replies succeed with no result and no page.
//!
//! The `auth-refresh*` modes advertise `supports_auth_refresh` and reject the
//! first post-connect data operation with `28000` (`MOCK_SIDECAR_AUTH_REJECT_COUNT`
//! bounds the rejections), then answer `refresh_auth`; `auth-refresh-cancel`
//! also advertises `supports_cancel`, and `auth-reject-no-refresh` rejects every
//! data operation without the refresh bit. The report records only the request
//! name and whether the token was replaced, never the token.
//!
//! `hang` serves the handshake, `alloc_env`, `set_env_attr`, `alloc_connect`,
//! and `free_env`, then holds each later request; `hang-<operation>` (for
//! example `hang-get-tables` or `hang-exec-direct`) holds only that operation
//! after the handshake; `slow` delays every reply by 100 ms.
//! `cancel-hang`
//! advertises `supports_cancel`, serves the pre-connect requests normally, and
//! holds a `connect` request without replying while it keeps reading: a
//! matching `cancel` is acknowledged with `success` and the held connect then
//! fails with `HY008`, while a non-matching cancel is rejected with `HY010`.
//! A second connect while one is held is `HY010` rather than queued.
//! `async-hold` holds every async-capable operation (`exec_direct`, `prepare`,
//! `execute`, `more_results`, `fetch`, `describe_param`, and the ten catalog
//! requests) and `async-hold-<operation>` (for example
//! `async-hold-exec-direct` or `async-hold-get-tables`) holds only that
//! operation. A held operation appends `async-hold entered <request-name>` and
//! `async-hold released <request-name>` to the report; it waits for the path
//! named by `MOCK_SIDECAR_ASYNC_RELEASE` to exist (5 ms poll) or, when no
//! release path is set, for `MOCK_SIDECAR_ASYNC_DELAY_MS` (default 500 ms),
//! with a 10 s safety cap, and a cancel trips the per-call token so the slot
//! releases promptly. The mode advertises `supports_cancel` like every other
//! mode.
//! `cancel-exec-direct`, `cancel-execute`, and `cancel-fetch` advertise
//! `supports_cancel` and hold the named operation (a direct execute, an execute
//! of a prepared statement, or a `fetch` after a `has_more` first page). The
//! gRPC server SDK intercepts a matching cancel and answers the held call with
//! `HY008`, so the mock only has to keep the operation in flight; a
//! non-matching cancel is rejected in the mock's own handler.
//! `cancel-scan` advertises `supports_cancel` and, through the per-call
//! `CancelToken`, holds the fixture customer-id scan while observing the
//! token once per 1 ms step. It appends `cancel-scan started` and
//! `cancel-scan stopped` to the report and touches no session state, so a
//! follow-up `select 1` succeeds.
//!   (default `ok`); `exec-fail` rejects every `exec_direct`,
//!   `exec-no-data` answers an `exec_direct` with status `NO_DATA` and
//!   `success = false`, `exec-success-with-info` answers it with status
//!   `SUCCESS_WITH_INFO`, `success = true`, `01S02`, and a modeled
//!   `Result`/`Page`, `exec-success-with-info-affected` answers it with status
//!   `SUCCESS_WITH_INFO`, `success = true`, `01S02`, and an `affected_rows`
//!   count of 2 with no result or page, `exec-affected-rows-overflow` answers
//!   it with a successful operation whose `affected_rows` is `u64::MAX`, which
//!   the host rejects as a malformed count, `execute-fail`
//!   rejects every `execute`, `execute-no-data` answers an `execute` with
//!   status `NO_DATA` and `success = false`, `prepare-fail` rejects every
//!   `prepare`,
//!   `tables-fail` rejects every `get_tables`, `columns-fail` rejects every
//!   `get_columns`, `primary-keys-fail` rejects every `get_primary_keys`,
//!   `statistics-fail` rejects every `get_statistics`,
//!   `special-columns-fail` rejects every `get_special_columns`,
//!   `procedures-fail`
//!   rejects every `get_procedures`, `table-privileges-fail` rejects every
//!   `get_table_privileges`, `column-privileges-fail` rejects every
//!   `get_column_privileges`, `procedure-columns-fail` rejects every
//!   `get_procedure_columns`, `fetch-batches` splits a result
//!   set across an `exec_direct` batch and a `fetch` batch so the host's
//!   `FetchRequest` path is exercised, `exec-malformed-cell` answers a modeled
//!   query with a text cell where an integer is expected so the host's
//!   type-mismatch `HY000` path runs, `columns-batches` returns more
//!   `SQLColumns` rows than one page holds so the host's catalog `fetch`
//!   continuation is exercised, `tables-no-result` and `columns-no-result`
//!   answer the named catalog request with a successful operation that omits
//!   `Result` (the `-with-info` variants use `SUCCESS_WITH_INFO`), which the
//!   host rejects as malformed `HY000`; `tables-no-page` and `columns-no-page`
//!   carry a `Result` but omit the first `Page`, so the host opens an empty
//!   cursor, `wrong-request-id` echoes a different id,
//!   `no-response-body` sends an envelope with no body, `alloc-env-fail`
//!   rejects `alloc_env`, and `get-info-fail` rejects every `get_info`
//!   request, `get-info-malformed` returns a successful reply with no
//!   value, and `describe-param-malformed` returns a successful
//!   `describe_param` reply whose SQL type the host cannot accept;
//!   `exec-direct-wrong-body`, `fetch-wrong-body`,
//!   `disconnect-wrong-body`, and `browse-wrong-body` answer the named
//!   request with a well-formed envelope carrying an unrelated body so the
//!   host's protocol-error (`HY000`) path runs; `browse-die` exits before
//!   replying to a `browse_connect` request so the host sees a transport
//!   failure; `fetch-success-no-page` answers an execute with a
//!   batch that has more rows, then answers the follow-up fetch with a
//!   successful operation that carries no page; `die-after-prepare` exits
//!   after the successful prepare reply so the following `execute` fails
//!   on the transport, and `die-after-execute` does the same after a
//!   successful execute reply so the following `more_results` fails on the
//!   transport; `more-results-fail` rejects every `more_results` with
//!   `MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE`, `more-results-wrong-body`
//!   answers it with an unrelated body, and `more-results-empty` answers it
//!   with a successful operation carrying no result, page, or count
//! `disconnect-and-free-connect-fail` makes both the `disconnect` and
//! `free_connect` teardown notices return a failure operation reply so the
//! host's orphan-resend order can be observed in one sidecar process.
//! - `MOCK_SIDECAR_SQLSTATE`, `MOCK_SIDECAR_MESSAGE` (failure record for
//!   connect, exec_direct, execute, and prepare; an `exec_direct` query containing
//!   `FAIL` also fails with the connection-failure defaults)
//! - `MOCK_SIDECAR_REPORT=<file>` — append one `request <name>` line per frame,
//!   every connection string received, every `prepare` (as `prepare
//!   <connection_id> <statement_id> <query>`), and every `free_stmt` (as
//!   `free_stmt <connection_id> <statement_id>`)
//! - `MOCK_SIDECAR_PIDFILE=<file>` — write this process id at startup
//! - `MOCK_SIDECAR_BIND_DELAY_MS=<ms>` — sleep this long after reading the
//!   launch material and before binding, so a launch-readiness deadline can
//!   expire with a live child
//!
//! `set-pos` advertises `supports_set_pos` and mutates its static snapshot:
//! an update rewrites the target row's cells, a refresh returns the one-row
//! page at the target's absolute position, a delete tombstones the row so a
//! later row operation on it is `HY109`, and `SQL_POSITION` with a lock type
//! crosses the wire and applies the lock. `SQL_LOCK_EXCLUSIVE`/`UNLOCK` set
//! or clear a per-row lock in the snapshot (repeating either is idempotent;
//! an invalid lock type is `HY092`); the report logs `set_pos row=<n>
//! operation=<op> lock_type=<lock>` and, after a success, `set_pos_state
//! row=<n> locked=<bool> deleted=<bool>`. Deletion clears a row's lock.
//! `MOCK_SIDECAR_SET_POS_REFRESH_FAIL` fails the follow-up REFRESH after an
//! earlier set_pos on the snapshot: `empty-page` (a successful empty page),
//! `no-data` (`NO_DATA`), `error` (`MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE`,
//! default `HY000`), `unexpected` (an unrelated response body),
//! `cursor-closed` (`HY010` "statement has no static snapshot"), `hang`
//! (holds past the query deadline, then answers normally), or `transport` (the
//! first set_pos succeeds and the mock exits on the next request).
//!
//! `exec_direct` returns a `Result` and a `Page`. The three golden query cases
//! carry the rows captured from SQL Server in
//! `test-data/expected/query-baselines.json`; the Power BI DirectQuery shapes
//! come from `tools/client-simulator/power-bi/direct-query/direct-query-cases.json`; the
//! synthetic single-column shapes answer the function-replay scenarios. `fetch` returns
//! the next `Page`, or an empty one when nothing remains.
//!
//! The wide-decimal fixture is `select wide_decimal from wide_decimals`: one
//! DECIMAL(38,0) column carrying `10^38 - 1`. Its parameterized form
//! `select wide_decimal from wide_decimals where wide_decimal = ?` substitutes
//! the bound decimal literal and echoes it as the same column, so a 38-digit
//! `SQLBindParameter` value round-trips through the wire. The mock advertises
//! `HelloResponse.supports_wide_decimal` unless `MOCK_SIDECAR_WIDE_DECIMAL=0`.
//!
//! The type-info catalog is served by `get_type_info` and advertises
//! `HelloResponse.supports_type_info` unless `MOCK_SIDECAR_TYPE_INFO=0`. The
//! default table has 15 rows for the effective ODBC version (ODBC 3.x reports
//! datetime codes 91/92/93; ODBC 2.x reports 9/10/11 and approximate-numeric
//! `COLUMN_SIZE` 24/53). `type-info-fail` rejects the request,
//! `type-info-no-result` and `type-info-no-page` omit the result or first page,
//! `type-info-malformed-page` returns a malformed page, `type-info-malformed-static-page`
//! returns valid columns with a malformed static-cursor page,
//! `type-info-wrong-body` answers with an unrelated response body,
//! `type-info-distinct` serves a multi-page table of distinct types,
//! `type-info-static` serves a static/bookmark snapshot,
//! `type-info-extra-column` appends a column after column 19, and
//! `type-info-warn` answers `SUCCESS_WITH_INFO`.
//!
//! `SQL_TXN_CAPABLE` (InfoType 46) is answered with a numeric value and
//! advertises `HelloResponse.supports_txn_capable` unless
//! `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1`. `MOCK_SIDECAR_TXN_CAPABLE=<0-4>`
//! sets the value (default 0), `MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE` with
//! optional `MOCK_SIDECAR_TXN_CAPABLE_FAIL_MESSAGE` returns a failure, and
//! `MOCK_SIDECAR_TXN_CAPABLE_MALFORMED=<text|missing|out-of-range>` returns a
//! malformed success reply.
//!
//! `MOCK_SIDECAR_TRANSACTIONS=1` enables transaction mode (ADR 0036) when the
//! host also advertised `HelloRequest.supports_transactions`: the hello reply
//! sets `supports_transactions`, `SQL_TXN_CAPABLE` defaults to 1
//! (`SQL_TC_DML`), `SQL_AUTOCOMMIT_OFF` is accepted and stored, a successful
//! execute/exec-direct in manual-commit mode opens a transaction, `end_tran`
//! commit/rollback clears it, and `disconnect` with an incomplete transaction
//! answers `25000` while keeping the connection and its attribute store.
//! `MOCK_SIDECAR_MODE=end-tran-fail` with `MOCK_SIDECAR_SQLSTATE`/`MESSAGE`
//! rejects `end_tran`; `MOCK_SIDECAR_END_TRAN_NO_DATA=1` answers `NO_DATA`;
//! `MOCK_SIDECAR_END_TRAN_UNEXPECTED=1` answers a non-operation reply;
//! `hang-end-tran` and `cancel-end-tran` use the generic hold modes.

#![allow(clippy::too_many_lines)]

use std::collections::HashMap;
use std::io::Write;
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};

use serde::Deserialize;

use flex_odbc_proto::{
    AttributeResponse, AttributeScope, AuthConfigResponse, AuthMaterial, AuthMethod,
    BrowseConnectResponse, BulkOperation, BulkRequest, BulkRowResult, CancelResponse, Cell,
    CertificateStore, Column, ConnectRequest, DateValue, DecimalValue, DescribeParamResponse,
    Diagnostic, EndTranOperation, EndTranRequest, EnumerateRequest, EnumerateResponse,
    EnumerateScope, ExecDirectRequest, GetAttributeRequest, GetInfoResponse, GetInfoValue,
    HelloResponse, OAuth2ClientAuth, OAuth2ExpiryMode, OAuth2Flow, OAuth2Provider,
    OAuth2TokenResponseFields, OperationResponse, OperationStatus, OutputParameter, Page,
    Parameter, ParameterMetadata, ParameterRowResult, RefreshAuthRequest, RefreshAuthResponse,
    Request, Response, Result as ResultMeta, Row, SetAttributeRequest, SetPosOperation,
    SetPosRequest, SetPosValue, TimeValue, TimestampValue, Value, attribute_response,
    auth_material, certificate_auth, get_info_response, get_info_value, request, response,
    set_attribute_request, value,
};
use flex_odbc_server::{CancelToken, MAX_MESSAGE_SIZE};
use prost::Message as _;

mod handlers;

use handlers::attributes::*;
use handlers::auth::*;
use handlers::catalog::*;
use handlers::info::*;
use handlers::statement::*;
use handlers::type_info::*;

const PROTOCOL_VERSION: u32 = 1;
const SQL_ATTR_ODBC_VERSION: i32 = 200;
const DEMO_ROW_COUNT: usize = 6;

/// The forwarded statement attribute identifiers and the discrete values the
/// sidecar policy recognizes (ADR 0012 decision 3).
const SQL_ATTR_NOSCAN: i32 = 2;
const SQL_ATTR_MAX_LENGTH: i32 = 3;
const SQL_ATTR_ASYNC_ENABLE: i32 = 4;
const SQL_ATTR_KEYSET_SIZE: i32 = 8;
const SQL_ATTR_SIMULATE_CURSOR: i32 = 10;
const SQL_ATTR_USE_BOOKMARKS: i32 = 12;
const SQL_ATTR_ENABLE_AUTO_IPD: i32 = 15;
const SQL_ATTR_FETCH_BOOKMARK_PTR: i32 = 16;
const SQL_ATTR_PARAM_BIND_OFFSET_PTR: i32 = 17;
const SQL_ATTR_PARAM_BIND_TYPE: i32 = 18;
const SQL_ATTR_PARAM_OPERATION_PTR: i32 = 19;
const SQL_ATTR_PARAM_STATUS_PTR: i32 = 20;
const SQL_ATTR_PARAMS_PROCESSED_PTR: i32 = 21;
const SQL_ATTR_PARAMSET_SIZE: i32 = 22;
const SQL_ATTR_METADATA_ID: i32 = 10014;

/// The forwarded connection attribute identifiers and the discrete values the
/// sidecar policy recognizes (ADR 0012 decision 3).
const SQL_ATTR_ACCESS_MODE: i32 = 101;
const SQL_ATTR_AUTOCOMMIT: i32 = 102;
const SQL_ATTR_LOGIN_TIMEOUT: i32 = 103;
const SQL_ATTR_TRACE: i32 = 104;
const SQL_ATTR_TRACEFILE: i32 = 105;
const SQL_ATTR_TRANSLATE_LIB: i32 = 106;
const SQL_ATTR_TRANSLATE_OPTION: i32 = 107;
const SQL_ATTR_TXN_ISOLATION: i32 = 108;
const SQL_ATTR_CURRENT_CATALOG: i32 = 109;
const SQL_ATTR_ODBC_CURSORS: i32 = 110;
const SQL_ATTR_QUIET_MODE: i32 = 111;
const SQL_ATTR_PACKET_SIZE: i32 = 112;
const SQL_ATTR_CONNECTION_TIMEOUT: i32 = 113;
const SQL_ATTR_DISCONNECT_BEHAVIOR: i32 = 114;
const SQL_ATTR_ENLIST_IN_DTC: i32 = 1207;
const SQL_ATTR_ENLIST_IN_XA: i32 = 1208;
const SQL_ATTR_AUTO_IPD: i32 = 10001;

const SQL_MODE_READ_WRITE: u64 = 0;
const SQL_MODE_READ_ONLY: u64 = 1;
const SQL_AUTOCOMMIT_OFF: u64 = 0;
const SQL_AUTOCOMMIT_ON: u64 = 1;
const SQL_TXN_READ_UNCOMMITTED: u64 = 1;
const SQL_TXN_READ_COMMITTED: u64 = 2;
const SQL_TXN_REPEATABLE_READ: u64 = 4;
const SQL_TXN_SERIALIZABLE: u64 = 8;
const SQL_DRIVER_NOPROMPT: u64 = 0;
const SQL_DRIVER_COMPLETE: u64 = 1;
const SQL_DRIVER_PROMPT: u64 = 2;
const SQL_DRIVER_COMPLETE_REQUIRED: u64 = 3;

const SQL_NOSCAN_OFF: u64 = 0;
const SQL_NOSCAN_ON: u64 = 1;
const SQL_ASYNC_ENABLE_OFF: u64 = 0;
const SQL_ASYNC_ENABLE_ON: u64 = 1;
const SQL_UB_OFF: u64 = 0;
const SQL_UB_ON: u64 = 1;
const SQL_UB_VARIABLE: u64 = 2;
const SQL_METADATA_ID_OFF: u64 = 0;
const SQL_METADATA_ID_ON: u64 = 1;

/// Rows the mock-only `many_rows` query returns, for bounded static pages.
const MANY_ROW_COUNT: usize = 1250;
/// A single row of 20 approximate-number columns for the per-row scratch cap.
const WIDE_ROW_QUERY: &str = "select c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12, c13, c14, c15, c16, c17, c18, c19, c20 from wide_row";
const WIDE_ROW_COLUMNS: usize = 20;

const SQL_CHAR: i32 = 1;
const SQL_INTEGER: i32 = 4;
const SQL_SMALLINT: i32 = 5;
/// `SQLStatistics.TYPE` values for the table statistic and the sample's
/// clustered primary-key index.
const SQL_TABLE_STAT: i64 = 0;
const SQL_INDEX_CLUSTERED: i64 = 1;
const SQL_INDEX_UNIQUE: u32 = 0;
const SQL_INDEX_ALL: u32 = 1;
/// `SQLSpecialColumns.IdentifierType` and `Scope` values, plus the sample
/// primary-key columns' `PSEUDO_COLUMN` code.
const SQL_BEST_ROWID: u32 = 1;
const SQL_SCOPE_CURROW: u32 = 0;
const SQL_PC_NOT_PSEUDO: i64 = 1;
const SQL_WVARCHAR: i32 = -9;
const SQL_LONGVARCHAR: i32 = -1;
const SQL_TYPE_TIMESTAMP: i32 = 93;
const SQL_TYPE_DATE: i32 = 91;
const SQL_TYPE_TIME: i32 = 92;
const SQL_DECIMAL: i32 = 3;
const SQL_FLOAT: i32 = 6;
const SQL_VARCHAR: i32 = 12;
const SQL_BIT: i32 = -7;
const SQL_NO_NULLS: i32 = 0;
const SQL_NULLABLE: i32 = 1;
const SQL_NULLABLE_UNKNOWN: i32 = 2;
const SQL_DOUBLE: i32 = 8;
const SQL_BINARY: i32 = -2;
/// SQL_GUID. The wire has no GUID variant, so a GUID cell carries the canonical
/// 16 bytes as the binary family.
const SQL_GUID: i32 = -11;
/// `SQL_INTERVAL_YEAR` and `SQL_INTERVAL_SECOND`; the wire carries their text
/// literal form (D2).
const SQL_INTERVAL_YEAR: i32 = 101;
const SQL_INTERVAL_SECOND: i32 = 106;

/// The sample catalog's tables, in the reference's `TABLE_TYPE`, `TABLE_CAT`,
/// `TABLE_SCHEM`, `TABLE_NAME` order. Every table reports the sample catalog
/// and schema; `REMARKS` is NULL.
const SAMPLE_TABLES: [&str; 2] = ["customers", "orders"];
const TABLE_TYPE: &str = "TABLE";
const SAMPLE_CATALOG: &str = "flex_odbc_test";
const SAMPLE_SCHEMA: &str = "dbo";

/// The sample catalog's primary keys, one row per key column. The mock mirrors
/// the CSV samples: the first column of each table, sequence 1.
struct SamplePrimaryKey {
    table: &'static str,
    column: &'static str,
    pk_name: &'static str,
}

const SAMPLE_PRIMARY_KEYS: &[SamplePrimaryKey] = &[
    SamplePrimaryKey {
        table: "customers",
        column: "customer_id",
        pk_name: "PK_customers",
    },
    SamplePrimaryKey {
        table: "orders",
        column: "order_id",
        pk_name: "PK_orders",
    },
];

/// The sample catalog's statistics: one table statistic and one unique
/// primary-key index per table. `table_rows` is the table's cardinality; the
/// mock's customers fixture has six rows and orders seven.
struct SampleStatistics {
    table: &'static str,
    column: &'static str,
    index_name: &'static str,
    table_rows: i64,
}

const SAMPLE_STATISTICS: &[SampleStatistics] = &[
    SampleStatistics {
        table: "customers",
        column: "customer_id",
        index_name: "PK_customers",
        table_rows: 6,
    },
    SampleStatistics {
        table: "orders",
        column: "order_id",
        index_name: "PK_orders",
        table_rows: 7,
    },
];

/// The sample catalog's procedures: the two `dbo` procedures with an
/// `SQL_PT_FUNCTION` type, mirroring the CSV samples' procedure catalog.
struct SampleProcedure {
    schema: &'static str,
    name: &'static str,
    procedure_type: i64,
}

const SAMPLE_PROCEDURES: &[SampleProcedure] = &[
    SampleProcedure {
        schema: "dbo",
        name: "usp_customers",
        procedure_type: 2,
    },
    SampleProcedure {
        schema: "dbo",
        name: "usp_orders",
        procedure_type: 2,
    },
];

/// The sample catalog's table privileges: each table is granted the five
/// reference privileges by and to `dbo`, grantable.
const SAMPLE_TABLE_PRIVILEGES: [&str; 2] = ["customers", "orders"];
const SAMPLE_PRIVILEGES: [&str; 5] = ["DELETE", "INSERT", "REFERENCES", "SELECT", "UPDATE"];
const SAMPLE_GRANTEE: &str = "dbo";
const SAMPLE_IS_GRANTABLE: &str = "YES";

/// The sample catalog's column privileges: each column of the two sample
/// tables is granted the four reference column privileges by and to `dbo`,
/// grantable. Rows are ordered by table, column, then privilege.
const SAMPLE_COLUMN_PRIVILEGES: [&str; 4] = ["INSERT", "REFERENCES", "SELECT", "UPDATE"];

/// The default page size when a request leaves `max_rows` at zero.
const DEFAULT_PAGE_ROWS: u32 = 500;

/// A modeled query whose column nullability the backend cannot determine. It
/// is the `SQL_NULLABLE_UNKNOWN` (2) carriage the host must pass through.
const UNKNOWN_NULLABILITY_QUERY: &str = "select unknown_nullability from unknowns";
/// Interval SQL columns carried as canonical literal text (D2); these exercise
/// `SQL_C_DEFAULT`'s interval C target and ARD precision overrides.
const INTERVAL_SQL_YEAR_QUERY: &str = "select 'interval ''123'' year(3)' as iv_col";
const INTERVAL_SQL_SECOND_QUERY: &str = "select 'interval ''59.163'' second(3)' as iv_sec";

/// The DECIMAL(38,0) fixture: one column at the maximum advertised precision
/// carrying `10^38 - 1`, so the SDK conformance tier exercises the wide wire
/// form. The parameterized form substitutes the bound decimal literal and
/// echoes it back as the same DECIMAL(38,0) value.
const WIDE_DECIMAL_QUERY: &str = "select wide_decimal from wide_decimals";
const WIDE_DECIMAL_PARAMETER_PREFIX: &str =
    "select wide_decimal from wide_decimals where wide_decimal = ";
const WIDE_DECIMAL_VALUE: &str = "99999999999999999999999999999999999999";

/// The wire nullability of a mock column whose nullability is known. Field 6
/// and the legacy `nullable` bool stay consistent: `true` is
/// `SQL_NULLABLE` (1) and `false` is `SQL_NO_NULLS` (0).
fn known_nullability(nullable: bool) -> Option<i32> {
    Some(if nullable { SQL_NULLABLE } else { SQL_NO_NULLS })
}

/// One column of the mock's sample catalog, with the metadata its SQL type
/// implies. The mock has no catalog or schema, so `TABLE_CAT`/`TABLE_SCHEM`
/// are NULL.
struct SampleColumn {
    table: &'static str,
    name: &'static str,
    type_code: i32,
    column_size: u64,
    decimal_digits: i32,
    nullable: bool,
}

/// The `customers` and `orders` columns in table order, mirroring the CSV
/// samples' model metadata.
const SAMPLE_COLUMNS: &[SampleColumn] = &[
    SampleColumn {
        table: "customers",
        name: "customer_id",
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "name",
        type_code: SQL_WVARCHAR,
        column_size: 64,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "country",
        type_code: SQL_VARCHAR,
        column_size: 2,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "created_at",
        type_code: SQL_TYPE_TIMESTAMP,
        column_size: 23,
        decimal_digits: 3,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "credit_limit",
        type_code: SQL_DECIMAL,
        column_size: 10,
        decimal_digits: 2,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "active",
        type_code: SQL_BIT,
        column_size: 1,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "rating",
        type_code: SQL_DOUBLE,
        column_size: 53,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "order_id",
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "customer_id",
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "revenue",
        type_code: SQL_DECIMAL,
        column_size: 10,
        decimal_digits: 2,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "order_ts",
        type_code: SQL_TYPE_TIMESTAMP,
        column_size: 23,
        decimal_digits: 3,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "discount_rate",
        type_code: SQL_DOUBLE,
        column_size: 53,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "quantity",
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "paid",
        type_code: SQL_BIT,
        column_size: 1,
        decimal_digits: 0,
        nullable: false,
    },
];

struct GoldenColumn {
    name: &'static str,
    type_code: i32,
    column_size: u64,
    decimal_digits: i32,
    nullable: bool,
}

struct GoldenCase {
    sql: &'static str,
    columns: &'static [GoldenColumn],
    /// One cell per column; `None` is an explicit SQL_NULL_DATA cell.
    rows: &'static [&'static [Option<&'static str>]],
}

/// The 20 KB LONGVARCHAR fixture query: pure ANSI SQL over the fixture table.
const LONGVARCHAR_20KB_SQL: &str = "select long_text from longvarchar_fixture";

/// The 20,000-byte cell `longvarchar_20kb` returns, computed rather than
/// carried as a source literal.
static LONGVARCHAR_20KB_TEXT: LazyLock<String> = LazyLock::new(|| "a".repeat(20_000));

impl GoldenCase {
    /// The case's rows. Only `longvarchar_20kb` computes its cell.
    fn rows(&self) -> Vec<Vec<Option<&'static str>>> {
        if self.sql == LONGVARCHAR_20KB_SQL {
            return vec![vec![Some(LONGVARCHAR_20KB_TEXT.as_str())]];
        }
        self.rows.iter().map(|row| row.to_vec()).collect()
    }
}

/// The captured query cases. These mirror
/// `test-data/expected/query-baselines.json`; the SDK conformance
/// query tier fails if the two drift.
const GOLDEN_CASES: &[GoldenCase] = &[
    GoldenCase {
        sql: "select c.country, sum(o.revenue) as revenue from customers c \
              join orders o on c.customer_id = o.customer_id \
              group by c.country order by c.country",
        columns: &[
            GoldenColumn {
                name: "country",
                type_code: SQL_VARCHAR,
                column_size: 2,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "revenue",
                type_code: SQL_DECIMAL,
                column_size: 38,
                decimal_digits: 2,
                nullable: true,
            },
        ],
        rows: &[
            &[Some("CA"), Some("50.25")],
            &[Some("DE"), Some("300.00")],
            &[Some("FR"), Some("100.00")],
            &[Some("US"), Some("400.00")],
        ],
    },
    GoldenCase {
        sql: "select customer_id, name, country, created_at, credit_limit, active, \
              rating from customers order by customer_id",
        columns: &[
            GoldenColumn {
                name: "customer_id",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "name",
                type_code: SQL_WVARCHAR,
                column_size: 64,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "country",
                type_code: SQL_VARCHAR,
                column_size: 2,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "created_at",
                type_code: SQL_TYPE_TIMESTAMP,
                column_size: 23,
                decimal_digits: 3,
                nullable: false,
            },
            GoldenColumn {
                name: "credit_limit",
                type_code: SQL_DECIMAL,
                column_size: 10,
                decimal_digits: 2,
                nullable: false,
            },
            GoldenColumn {
                name: "active",
                type_code: SQL_BIT,
                column_size: 1,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "rating",
                type_code: SQL_FLOAT,
                column_size: 53,
                decimal_digits: 0,
                nullable: false,
            },
        ],
        rows: &[
            &[
                Some("1"),
                Some("Alice"),
                Some("US"),
                Some("2023-01-15T10:30:00Z"),
                Some("5000.00"),
                Some("true"),
                Some("4.5"),
            ],
            &[
                Some("2"),
                Some("Bob"),
                Some("US"),
                Some("2023-02-20T08:00:00Z"),
                Some("2500.50"),
                Some("true"),
                Some("3.8"),
            ],
            &[
                Some("3"),
                Some("Carol"),
                Some("CA"),
                Some("2023-03-05T12:15:30Z"),
                Some("7500.00"),
                Some("false"),
                Some("4.9"),
            ],
            &[
                Some("4"),
                Some("Dan"),
                Some("DE"),
                Some("2023-04-10T16:45:00Z"),
                Some("1000.00"),
                Some("true"),
                Some("2.5"),
            ],
            &[
                Some("5"),
                Some("Eve"),
                Some("FR"),
                Some("2023-05-25T09:05:10Z"),
                Some("3000.75"),
                Some("true"),
                Some("4.2"),
            ],
            &[
                Some("6"),
                Some("Frank"),
                Some("US"),
                Some("2023-06-30T23:59:59Z"),
                Some("0.00"),
                Some("false"),
                Some("1.0"),
            ],
        ],
    },
    GoldenCase {
        sql: "select order_id, customer_id, revenue, order_ts, discount_rate, \
              quantity, paid from orders order by order_id",
        columns: &[
            GoldenColumn {
                name: "order_id",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "customer_id",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "revenue",
                type_code: SQL_DECIMAL,
                column_size: 10,
                decimal_digits: 2,
                nullable: false,
            },
            GoldenColumn {
                name: "order_ts",
                type_code: SQL_TYPE_TIMESTAMP,
                column_size: 23,
                decimal_digits: 3,
                nullable: false,
            },
            GoldenColumn {
                name: "discount_rate",
                type_code: SQL_FLOAT,
                column_size: 53,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "quantity",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "paid",
                type_code: SQL_BIT,
                column_size: 1,
                decimal_digits: 0,
                nullable: false,
            },
        ],
        rows: &[
            &[
                Some("1001"),
                Some("1"),
                Some("120.50"),
                Some("2024-01-02T13:00:00Z"),
                Some("0.05"),
                Some("3"),
                Some("true"),
            ],
            &[
                Some("1002"),
                Some("1"),
                Some("79.50"),
                Some("2024-01-03T14:30:00Z"),
                Some("0.0"),
                Some("1"),
                Some("true"),
            ],
            &[
                Some("1003"),
                Some("2"),
                Some("200.00"),
                Some("2024-01-05T09:15:00Z"),
                Some("0.1"),
                Some("2"),
                Some("false"),
            ],
            &[
                Some("1004"),
                Some("3"),
                Some("50.25"),
                Some("2024-01-07T18:45:00Z"),
                Some("0.025"),
                Some("5"),
                Some("true"),
            ],
            &[
                Some("1005"),
                Some("4"),
                Some("300.00"),
                Some("2024-01-10T11:20:00Z"),
                Some("0.0"),
                Some("10"),
                Some("true"),
            ],
            &[
                Some("1006"),
                Some("5"),
                Some("99.99"),
                Some("2024-01-12T20:00:00Z"),
                Some("0.15"),
                Some("1"),
                Some("false"),
            ],
            &[
                Some("1007"),
                Some("5"),
                Some("0.01"),
                Some("2024-01-13T07:05:00Z"),
                Some("0.0"),
                Some("1"),
                Some("true"),
            ],
        ],
    },
    GoldenCase {
        sql: "select customer_id, name, country from customers where 1 = 0",
        columns: &[
            GoldenColumn {
                name: "customer_id",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "name",
                type_code: SQL_WVARCHAR,
                column_size: 64,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "country",
                type_code: SQL_VARCHAR,
                column_size: 2,
                decimal_digits: 0,
                nullable: false,
            },
        ],
        rows: &[],
    },
    GoldenCase {
        sql: "select c.customer_id as customer_ref, o1.order_id as order_ref, o2.order_id as pair_ref from customers c cross join orders o1 cross join orders o2 where c.customer_id <= 3 order by customer_ref, order_ref, pair_ref",
        columns: &[
            GoldenColumn {
                name: "customer_ref",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "order_ref",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "pair_ref",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
            },
        ],
        rows: &[
            &[Some("1"), Some("1001"), Some("1001")],
            &[Some("1"), Some("1001"), Some("1002")],
            &[Some("1"), Some("1001"), Some("1003")],
            &[Some("1"), Some("1001"), Some("1004")],
            &[Some("1"), Some("1001"), Some("1005")],
            &[Some("1"), Some("1001"), Some("1006")],
            &[Some("1"), Some("1001"), Some("1007")],
            &[Some("1"), Some("1002"), Some("1001")],
            &[Some("1"), Some("1002"), Some("1002")],
            &[Some("1"), Some("1002"), Some("1003")],
            &[Some("1"), Some("1002"), Some("1004")],
            &[Some("1"), Some("1002"), Some("1005")],
            &[Some("1"), Some("1002"), Some("1006")],
            &[Some("1"), Some("1002"), Some("1007")],
            &[Some("1"), Some("1003"), Some("1001")],
            &[Some("1"), Some("1003"), Some("1002")],
            &[Some("1"), Some("1003"), Some("1003")],
            &[Some("1"), Some("1003"), Some("1004")],
            &[Some("1"), Some("1003"), Some("1005")],
            &[Some("1"), Some("1003"), Some("1006")],
            &[Some("1"), Some("1003"), Some("1007")],
            &[Some("1"), Some("1004"), Some("1001")],
            &[Some("1"), Some("1004"), Some("1002")],
            &[Some("1"), Some("1004"), Some("1003")],
            &[Some("1"), Some("1004"), Some("1004")],
            &[Some("1"), Some("1004"), Some("1005")],
            &[Some("1"), Some("1004"), Some("1006")],
            &[Some("1"), Some("1004"), Some("1007")],
            &[Some("1"), Some("1005"), Some("1001")],
            &[Some("1"), Some("1005"), Some("1002")],
            &[Some("1"), Some("1005"), Some("1003")],
            &[Some("1"), Some("1005"), Some("1004")],
            &[Some("1"), Some("1005"), Some("1005")],
            &[Some("1"), Some("1005"), Some("1006")],
            &[Some("1"), Some("1005"), Some("1007")],
            &[Some("1"), Some("1006"), Some("1001")],
            &[Some("1"), Some("1006"), Some("1002")],
            &[Some("1"), Some("1006"), Some("1003")],
            &[Some("1"), Some("1006"), Some("1004")],
            &[Some("1"), Some("1006"), Some("1005")],
            &[Some("1"), Some("1006"), Some("1006")],
            &[Some("1"), Some("1006"), Some("1007")],
            &[Some("1"), Some("1007"), Some("1001")],
            &[Some("1"), Some("1007"), Some("1002")],
            &[Some("1"), Some("1007"), Some("1003")],
            &[Some("1"), Some("1007"), Some("1004")],
            &[Some("1"), Some("1007"), Some("1005")],
            &[Some("1"), Some("1007"), Some("1006")],
            &[Some("1"), Some("1007"), Some("1007")],
            &[Some("2"), Some("1001"), Some("1001")],
            &[Some("2"), Some("1001"), Some("1002")],
            &[Some("2"), Some("1001"), Some("1003")],
            &[Some("2"), Some("1001"), Some("1004")],
            &[Some("2"), Some("1001"), Some("1005")],
            &[Some("2"), Some("1001"), Some("1006")],
            &[Some("2"), Some("1001"), Some("1007")],
            &[Some("2"), Some("1002"), Some("1001")],
            &[Some("2"), Some("1002"), Some("1002")],
            &[Some("2"), Some("1002"), Some("1003")],
            &[Some("2"), Some("1002"), Some("1004")],
            &[Some("2"), Some("1002"), Some("1005")],
            &[Some("2"), Some("1002"), Some("1006")],
            &[Some("2"), Some("1002"), Some("1007")],
            &[Some("2"), Some("1003"), Some("1001")],
            &[Some("2"), Some("1003"), Some("1002")],
            &[Some("2"), Some("1003"), Some("1003")],
            &[Some("2"), Some("1003"), Some("1004")],
            &[Some("2"), Some("1003"), Some("1005")],
            &[Some("2"), Some("1003"), Some("1006")],
            &[Some("2"), Some("1003"), Some("1007")],
            &[Some("2"), Some("1004"), Some("1001")],
            &[Some("2"), Some("1004"), Some("1002")],
            &[Some("2"), Some("1004"), Some("1003")],
            &[Some("2"), Some("1004"), Some("1004")],
            &[Some("2"), Some("1004"), Some("1005")],
            &[Some("2"), Some("1004"), Some("1006")],
            &[Some("2"), Some("1004"), Some("1007")],
            &[Some("2"), Some("1005"), Some("1001")],
            &[Some("2"), Some("1005"), Some("1002")],
            &[Some("2"), Some("1005"), Some("1003")],
            &[Some("2"), Some("1005"), Some("1004")],
            &[Some("2"), Some("1005"), Some("1005")],
            &[Some("2"), Some("1005"), Some("1006")],
            &[Some("2"), Some("1005"), Some("1007")],
            &[Some("2"), Some("1006"), Some("1001")],
            &[Some("2"), Some("1006"), Some("1002")],
            &[Some("2"), Some("1006"), Some("1003")],
            &[Some("2"), Some("1006"), Some("1004")],
            &[Some("2"), Some("1006"), Some("1005")],
            &[Some("2"), Some("1006"), Some("1006")],
            &[Some("2"), Some("1006"), Some("1007")],
            &[Some("2"), Some("1007"), Some("1001")],
            &[Some("2"), Some("1007"), Some("1002")],
            &[Some("2"), Some("1007"), Some("1003")],
            &[Some("2"), Some("1007"), Some("1004")],
            &[Some("2"), Some("1007"), Some("1005")],
            &[Some("2"), Some("1007"), Some("1006")],
            &[Some("2"), Some("1007"), Some("1007")],
            &[Some("3"), Some("1001"), Some("1001")],
            &[Some("3"), Some("1001"), Some("1002")],
            &[Some("3"), Some("1001"), Some("1003")],
            &[Some("3"), Some("1001"), Some("1004")],
            &[Some("3"), Some("1001"), Some("1005")],
            &[Some("3"), Some("1001"), Some("1006")],
            &[Some("3"), Some("1001"), Some("1007")],
            &[Some("3"), Some("1002"), Some("1001")],
            &[Some("3"), Some("1002"), Some("1002")],
            &[Some("3"), Some("1002"), Some("1003")],
            &[Some("3"), Some("1002"), Some("1004")],
            &[Some("3"), Some("1002"), Some("1005")],
            &[Some("3"), Some("1002"), Some("1006")],
            &[Some("3"), Some("1002"), Some("1007")],
            &[Some("3"), Some("1003"), Some("1001")],
            &[Some("3"), Some("1003"), Some("1002")],
            &[Some("3"), Some("1003"), Some("1003")],
            &[Some("3"), Some("1003"), Some("1004")],
            &[Some("3"), Some("1003"), Some("1005")],
            &[Some("3"), Some("1003"), Some("1006")],
            &[Some("3"), Some("1003"), Some("1007")],
            &[Some("3"), Some("1004"), Some("1001")],
            &[Some("3"), Some("1004"), Some("1002")],
            &[Some("3"), Some("1004"), Some("1003")],
            &[Some("3"), Some("1004"), Some("1004")],
            &[Some("3"), Some("1004"), Some("1005")],
            &[Some("3"), Some("1004"), Some("1006")],
            &[Some("3"), Some("1004"), Some("1007")],
            &[Some("3"), Some("1005"), Some("1001")],
            &[Some("3"), Some("1005"), Some("1002")],
            &[Some("3"), Some("1005"), Some("1003")],
            &[Some("3"), Some("1005"), Some("1004")],
            &[Some("3"), Some("1005"), Some("1005")],
            &[Some("3"), Some("1005"), Some("1006")],
            &[Some("3"), Some("1005"), Some("1007")],
            &[Some("3"), Some("1006"), Some("1001")],
            &[Some("3"), Some("1006"), Some("1002")],
            &[Some("3"), Some("1006"), Some("1003")],
            &[Some("3"), Some("1006"), Some("1004")],
            &[Some("3"), Some("1006"), Some("1005")],
            &[Some("3"), Some("1006"), Some("1006")],
            &[Some("3"), Some("1006"), Some("1007")],
            &[Some("3"), Some("1007"), Some("1001")],
            &[Some("3"), Some("1007"), Some("1002")],
            &[Some("3"), Some("1007"), Some("1003")],
            &[Some("3"), Some("1007"), Some("1004")],
            &[Some("3"), Some("1007"), Some("1005")],
            &[Some("3"), Some("1007"), Some("1006")],
            &[Some("3"), Some("1007"), Some("1007")],
        ],
    },
    GoldenCase {
        sql: "select cast(-2147483648 as int) as int_min, cast(2147483647 as int) as int_max, cast(0 as int) as int_zero, cast(null as int) as int_null, cast('' as varchar(10)) as text_empty, cast(null as varchar(10)) as text_null, cast(12345.67 as decimal(10,2)) as decimal_value, cast(null as decimal(10,2)) as decimal_null, cast(0.0 as double precision) as double_zero, cast(null as double precision) as double_null, cast(1 as bit) as bit_true, cast(null as bit) as bit_null, TIMESTAMP '2024-01-02 03:04:05.123' as ts_value, case when 1 = 0 then TIMESTAMP '2024-01-02 03:04:05.123' end as ts_null",
        columns: &[
            GoldenColumn {
                name: "int_min",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "int_max",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "int_zero",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "int_null",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "text_empty",
                type_code: SQL_VARCHAR,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "text_null",
                type_code: SQL_VARCHAR,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "decimal_value",
                type_code: SQL_DECIMAL,
                column_size: 10,
                decimal_digits: 2,
                nullable: true,
            },
            GoldenColumn {
                name: "decimal_null",
                type_code: SQL_DECIMAL,
                column_size: 10,
                decimal_digits: 2,
                nullable: true,
            },
            GoldenColumn {
                name: "double_zero",
                type_code: SQL_FLOAT,
                column_size: 53,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "double_null",
                type_code: SQL_FLOAT,
                column_size: 53,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "bit_true",
                type_code: SQL_BIT,
                column_size: 1,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "bit_null",
                type_code: SQL_BIT,
                column_size: 1,
                decimal_digits: 0,
                nullable: true,
            },
            GoldenColumn {
                name: "ts_value",
                type_code: SQL_TYPE_TIMESTAMP,
                column_size: 23,
                decimal_digits: 3,
                nullable: false,
            },
            GoldenColumn {
                name: "ts_null",
                type_code: SQL_TYPE_TIMESTAMP,
                column_size: 23,
                decimal_digits: 3,
                nullable: true,
            },
        ],
        rows: &[&[
            Some("-2147483648"),
            Some("2147483647"),
            Some("0"),
            None,
            Some(""),
            None,
            Some("12345.67"),
            None,
            Some("0.0"),
            None,
            Some("1"),
            None,
            Some("2024-01-02T03:04:05.123Z"),
            None,
        ]],
    },
    GoldenCase {
        sql: "select N'café' as accented_text, N'😀' as emoji_text",
        columns: &[
            GoldenColumn {
                name: "accented_text",
                type_code: SQL_WVARCHAR,
                column_size: 4,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "emoji_text",
                type_code: SQL_WVARCHAR,
                column_size: 2,
                decimal_digits: 0,
                nullable: false,
            },
        ],
        rows: &[&[Some("café"), Some("😀")]],
    },
    GoldenCase {
        sql: "select 'abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghij' as long_text, N'café' as accented_text",
        columns: &[
            GoldenColumn {
                name: "long_text",
                type_code: SQL_VARCHAR,
                column_size: 300,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "accented_text",
                type_code: SQL_WVARCHAR,
                column_size: 4,
                decimal_digits: 0,
                nullable: false,
            },
        ],
        rows: &[&[
            Some(
                "abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghij",
            ),
            Some("café"),
        ]],
    },
    GoldenCase {
        sql: LONGVARCHAR_20KB_SQL,
        columns: &[GoldenColumn {
            name: "long_text",
            type_code: SQL_LONGVARCHAR,
            column_size: 2_147_483_647,
            decimal_digits: 0,
            nullable: true,
        }],
        // The 20,000-byte cell is computed by `GoldenCase::rows`.
        rows: &[],
    },
];

/// The one-column and metadata queries the function replay reads. They mirror
/// the fixture schema captured for the `SQLGetData` C-target scenarios; the
/// remaining rows match the fixture CSVs.
const REPLAY_CASES: &[GoldenCase] = &[
    GoldenCase {
        sql: "select customer_id, name from customers order by customer_id",
        columns: &[
            GoldenColumn {
                name: "customer_id",
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "name",
                type_code: SQL_WVARCHAR,
                column_size: 64,
                decimal_digits: 0,
                nullable: false,
            },
        ],
        rows: &[
            &[Some("1"), Some("Alice")],
            &[Some("2"), Some("Bob")],
            &[Some("3"), Some("Carol")],
            &[Some("4"), Some("Dan")],
            &[Some("5"), Some("Eve")],
            &[Some("6"), Some("Frank")],
        ],
    },
    GoldenCase {
        sql: "select credit_limit from customers order by customer_id",
        columns: &[GoldenColumn {
            name: "credit_limit",
            type_code: SQL_DECIMAL,
            column_size: 10,
            decimal_digits: 2,
            nullable: false,
        }],
        rows: &[
            &[Some("5000.00")],
            &[Some("2500.50")],
            &[Some("7500.00")],
            &[Some("1000.00")],
            &[Some("3000.75")],
            &[Some("0.00")],
        ],
    },
    GoldenCase {
        sql: "select rating from customers order by customer_id",
        columns: &[GoldenColumn {
            name: "rating",
            type_code: SQL_FLOAT,
            column_size: 53,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[
            &[Some("4.5")],
            &[Some("3.8")],
            &[Some("4.9")],
            &[Some("2.5")],
            &[Some("4.2")],
            &[Some("1.0")],
        ],
    },
    GoldenCase {
        sql: "select active from customers order by customer_id",
        columns: &[GoldenColumn {
            name: "active",
            type_code: SQL_BIT,
            column_size: 1,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[
            &[Some("true")],
            &[Some("true")],
            &[Some("false")],
            &[Some("true")],
            &[Some("true")],
            &[Some("false")],
        ],
    },
    GoldenCase {
        sql: "select created_at from customers order by customer_id",
        columns: &[GoldenColumn {
            name: "created_at",
            type_code: SQL_TYPE_TIMESTAMP,
            column_size: 23,
            decimal_digits: 3,
            nullable: false,
        }],
        rows: &[
            &[Some("2023-01-15T10:30:00Z")],
            &[Some("2023-02-20T08:00:00Z")],
            &[Some("2023-03-05T12:15:30Z")],
            &[Some("2023-04-10T16:45:00Z")],
            &[Some("2023-05-25T09:05:10Z")],
            &[Some("2023-06-30T23:59:59Z")],
        ],
    },
    GoldenCase {
        sql: "select country from customers order by customer_id",
        columns: &[GoldenColumn {
            name: "country",
            type_code: SQL_VARCHAR,
            column_size: 2,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[
            &[Some("US")],
            &[Some("US")],
            &[Some("CA")],
            &[Some("DE")],
            &[Some("FR")],
            &[Some("US")],
        ],
    },
    GoldenCase {
        sql: "select revenue from orders order by order_id",
        columns: &[GoldenColumn {
            name: "revenue",
            type_code: SQL_DECIMAL,
            column_size: 10,
            decimal_digits: 2,
            nullable: false,
        }],
        rows: &[
            &[Some("120.50")],
            &[Some("79.50")],
            &[Some("200.00")],
            &[Some("50.25")],
            &[Some("300.00")],
            &[Some("99.99")],
            &[Some("0.01")],
        ],
    },
    GoldenCase {
        sql: "select created_at, active, rating from customers order by customer_id",
        columns: &[
            GoldenColumn {
                name: "created_at",
                type_code: SQL_TYPE_TIMESTAMP,
                column_size: 23,
                decimal_digits: 3,
                nullable: false,
            },
            GoldenColumn {
                name: "active",
                type_code: SQL_BIT,
                column_size: 1,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "rating",
                type_code: SQL_FLOAT,
                column_size: 53,
                decimal_digits: 0,
                nullable: false,
            },
        ],
        rows: &[
            &[Some("2023-01-15T10:30:00Z"), Some("true"), Some("4.5")],
            &[Some("2023-02-20T08:00:00Z"), Some("true"), Some("3.8")],
            &[Some("2023-03-05T12:15:30Z"), Some("false"), Some("4.9")],
            &[Some("2023-04-10T16:45:00Z"), Some("true"), Some("2.5")],
            &[Some("2023-05-25T09:05:10Z"), Some("true"), Some("4.2")],
            &[Some("2023-06-30T23:59:59Z"), Some("false"), Some("1.0")],
        ],
    },
    // The two aliased IRD-name reads in the descriptor replay. The projection is
    // the fixture `name` column (SQL_WVARCHAR, 64, not null); the capture records
    // no rows for the `where 1 = 0` execute.
    GoldenCase {
        sql: "select name as \"café😀\" from customers where 1 = 0",
        columns: &[GoldenColumn {
            name: "café😀",
            type_code: SQL_WVARCHAR,
            column_size: 64,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[],
    },
    GoldenCase {
        sql: "select name as \"😀ab\" from customers where 1 = 0",
        columns: &[GoldenColumn {
            name: "😀ab",
            type_code: SQL_WVARCHAR,
            column_size: 64,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[],
    },
    // New source families for the remaining SQL-to-C targets. A binary or GUID
    // cell carries the canonical bytes; the character cells carry the numeric,
    // temporal, and interval text the conversion parses. The vendor spellings
    // (`0x` literal, `uniqueidentifier`) reach the mock unchanged because the
    // host normalizer forwards unrecognized text (ADR 0017 §2).
    GoldenCase {
        sql: "select cast(0x0001ff as varbinary(3)) as bin_value",
        columns: &[GoldenColumn {
            name: "bin_value",
            type_code: SQL_BINARY,
            column_size: 3,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("0001ff")]],
    },
    GoldenCase {
        sql: "select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value",
        columns: &[GoldenColumn {
            name: "guid_value",
            type_code: SQL_GUID,
            column_size: 36,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("6f9619ff8b86d011b42d00c04fc964ff")]],
    },
    GoldenCase {
        sql: "select cast('1234.56' as varchar(20)) as num_text",
        columns: &[GoldenColumn {
            name: "num_text",
            type_code: SQL_VARCHAR,
            column_size: 20,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("1234.56")]],
    },
    GoldenCase {
        sql: "select cast('12x' as varchar(20)) as num_text",
        columns: &[GoldenColumn {
            name: "num_text",
            type_code: SQL_VARCHAR,
            column_size: 20,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("12x")]],
    },
    GoldenCase {
        sql: "select cast('2023-01-15' as varchar(20)) as date_text",
        columns: &[GoldenColumn {
            name: "date_text",
            type_code: SQL_VARCHAR,
            column_size: 20,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("2023-01-15")]],
    },
    GoldenCase {
        sql: "select cast('10:30:00' as varchar(20)) as time_text",
        columns: &[GoldenColumn {
            name: "time_text",
            type_code: SQL_VARCHAR,
            column_size: 20,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("10:30:00")]],
    },
    GoldenCase {
        sql: "select cast('2023-01-15 10:30:00' as varchar(30)) as ts_text",
        columns: &[GoldenColumn {
            name: "ts_text",
            type_code: SQL_VARCHAR,
            column_size: 30,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("2023-01-15 10:30:00")]],
    },
    GoldenCase {
        sql: "select cast('2023-13-45' as varchar(20)) as bad_text",
        columns: &[GoldenColumn {
            name: "bad_text",
            type_code: SQL_VARCHAR,
            column_size: 20,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("2023-13-45")]],
    },
    GoldenCase {
        sql: "select 'INTERVAL ''163'' YEAR' as iv_text",
        columns: &[GoldenColumn {
            name: "iv_text",
            type_code: SQL_VARCHAR,
            column_size: 22,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("INTERVAL '163' YEAR")]],
    },
    GoldenCase {
        sql: "select 'INTERVAL ''abc'' YEAR' as iv_text",
        columns: &[GoldenColumn {
            name: "iv_text",
            type_code: SQL_VARCHAR,
            column_size: 22,
            decimal_digits: 0,
            nullable: false,
        }],
        rows: &[&[Some("INTERVAL 'abc' YEAR")]],
    },
    GoldenCase {
        sql: "select 'INTERVAL ''63'' YEAR' as c1, \
              'INTERVAL ''11'' MONTH' as c2, \
              'INTERVAL ''63'' DAY' as c3, \
              'INTERVAL ''12'' HOUR' as c4, \
              'INTERVAL ''39'' MINUTE' as c5, \
              'INTERVAL ''59.163'' SECOND(3)' as c6, \
              'INTERVAL ''63-11'' YEAR TO MONTH' as c7, \
              'INTERVAL ''63 12'' DAY TO HOUR' as c8, \
              'INTERVAL ''63 12:39'' DAY TO MINUTE' as c9, \
              'INTERVAL ''63 12:39:59.163'' DAY TO SECOND(3)' as c10, \
              'INTERVAL ''12:39'' HOUR TO MINUTE' as c11, \
              'INTERVAL ''12:39:59.163'' HOUR TO SECOND(3)' as c12, \
              'INTERVAL ''39:59.163'' MINUTE TO SECOND(3)' as c13",
        columns: &[
            GoldenColumn {
                name: "c1",
                type_code: SQL_VARCHAR,
                column_size: 22,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c2",
                type_code: SQL_VARCHAR,
                column_size: 24,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c3",
                type_code: SQL_VARCHAR,
                column_size: 21,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c4",
                type_code: SQL_VARCHAR,
                column_size: 22,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c5",
                type_code: SQL_VARCHAR,
                column_size: 24,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c6",
                type_code: SQL_VARCHAR,
                column_size: 30,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c7",
                type_code: SQL_VARCHAR,
                column_size: 32,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c8",
                type_code: SQL_VARCHAR,
                column_size: 30,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c9",
                type_code: SQL_VARCHAR,
                column_size: 33,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c10",
                type_code: SQL_VARCHAR,
                column_size: 42,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c11",
                type_code: SQL_VARCHAR,
                column_size: 33,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c12",
                type_code: SQL_VARCHAR,
                column_size: 39,
                decimal_digits: 0,
                nullable: false,
            },
            GoldenColumn {
                name: "c13",
                type_code: SQL_VARCHAR,
                column_size: 37,
                decimal_digits: 0,
                nullable: false,
            },
        ],
        rows: &[&[
            Some("INTERVAL '63' YEAR"),
            Some("INTERVAL '11' MONTH"),
            Some("INTERVAL '63' DAY"),
            Some("INTERVAL '12' HOUR"),
            Some("INTERVAL '39' MINUTE"),
            Some("INTERVAL '59.163' SECOND(3)"),
            Some("INTERVAL '63-11' YEAR TO MONTH"),
            Some("INTERVAL '63 12' DAY TO HOUR"),
            Some("INTERVAL '63 12:39' DAY TO MINUTE"),
            Some("INTERVAL '63 12:39:59.163' DAY TO SECOND(3)"),
            Some("INTERVAL '12:39' HOUR TO MINUTE"),
            Some("INTERVAL '12:39:59.163' HOUR TO SECOND(3)"),
            Some("INTERVAL '39:59.163' MINUTE TO SECOND(3)"),
        ]],
    },
    // The unnamed expression: SQL Server reports no column name or alias, so
    // the IRD carries an empty name (SQL_DESC_UNNAMED 1). The expression is
    // nullable and its value is the INTEGER 2.
    GoldenCase {
        sql: "select 1 + 1",
        columns: &[GoldenColumn {
            name: "",
            type_code: SQL_INTEGER,
            column_size: 10,
            decimal_digits: 0,
            nullable: true,
        }],
        rows: &[&[Some("2")]],
    },
    // The ANSI date/time sources the host normalizer forwards unchanged.
    GoldenCase {
        sql: "select cast('2023-01-15' as date) as d",
        columns: &[GoldenColumn {
            name: "d",
            type_code: SQL_TYPE_DATE,
            column_size: 10,
            decimal_digits: 0,
            nullable: true,
        }],
        rows: &[&[Some("2023-01-15")]],
    },
    GoldenCase {
        sql: "select cast('10:30:00' as time(0)) as t",
        columns: &[GoldenColumn {
            name: "t",
            type_code: SQL_TYPE_TIME,
            column_size: 8,
            decimal_digits: 0,
            nullable: true,
        }],
        rows: &[&[Some("10:30:00")]],
    },
    GoldenCase {
        sql: "select cast('10:30:00.1234567' as time(7)) as t",
        columns: &[GoldenColumn {
            name: "t",
            type_code: SQL_TYPE_TIME,
            column_size: 16,
            decimal_digits: 7,
            nullable: true,
        }],
        rows: &[&[Some("10:30:00.1234567")]],
    },
];

fn normalize_sql(sql: &str) -> String {
    sql.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// The checked-in Power BI DirectQuery workload: the query shapes, their column
/// metadata, and their rows.
#[derive(Deserialize)]
struct DirectQueryCases {
    queries: Vec<DirectQueryCase>,
}

/// One DirectQuery shape. `contains` fragments are matched against the
/// normalized, parameter-substituted SQL; the first case whose fragments all
/// appear wins, so the list is ordered most-specific first.
#[derive(Deserialize)]
struct DirectQueryCase {
    /// The model's name, used by the unit tests to identify a route.
    #[allow(dead_code)]
    name: String,
    contains: Vec<String>,
    columns: Vec<DirectQueryColumn>,
    rows: Vec<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DirectQueryColumn {
    name: String,
    type_code: i32,
    column_size: u64,
    decimal_digits: i32,
    nullable: bool,
}

static DIRECT_QUERY_CASES: OnceLock<DirectQueryCases> = OnceLock::new();

/// Parse the checked-in cases file once.
// The checked-in fixture is valid JSON; a parse failure means the repository
// fixture is broken, so panicking is the intended report.
#[allow(clippy::expect_used)]
fn direct_query_cases() -> &'static DirectQueryCases {
    DIRECT_QUERY_CASES.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../tools/client-simulator/power-bi/direct-query/direct-query-cases.json"
        ))
        .expect("the DirectQuery cases file parses")
    })
}

/// The DirectQuery case that models `query`, or `None` when no case's
/// fragments all appear in the normalized text.
fn direct_query_case(query: &str) -> Option<&'static DirectQueryCase> {
    let normalized = normalize_sql(query);
    direct_query_cases().queries.iter().find(|case| {
        case.contains
            .iter()
            .all(|fragment| normalized.contains(&normalize_sql(fragment)))
    })
}

/// The result metadata of a DirectQuery case.
fn direct_query_result(case: &DirectQueryCase) -> ResultMeta {
    ResultMeta {
        columns: case
            .columns
            .iter()
            .map(|column| Column {
                name: column.name.clone(),
                type_code: column.type_code,
                column_size: column.column_size,
                decimal_digits: column.decimal_digits,
                nullable: column.nullable,
                nullability: known_nullability(column.nullable),
                detail: None,
            })
            .collect(),
    }
}

/// The one page of a DirectQuery case. The modeled result sets fit in a single
/// page, so `has_more` is false.
fn direct_query_page(case: &DirectQueryCase) -> Page {
    let row_count = case.rows.len() as u64;
    Page {
        rows: case
            .rows
            .iter()
            .map(|values| Row {
                bookmark: 0,
                cells: values
                    .iter()
                    .zip(&case.columns)
                    .map(|(text, column)| typed_cell(column.type_code, column.decimal_digits, text))
                    .collect(),
            })
            .collect(),
        has_more: false,
        first_row: if row_count == 0 { 0 } else { 1 },
        row_count,
    }
}

fn golden_case(query: &str) -> Option<&'static GoldenCase> {
    let query = normalize_sql(query);
    GOLDEN_CASES
        .iter()
        .chain(REPLAY_CASES)
        .find(|case| normalize_sql(case.sql) == query)
}

/// The literal after `where customer_id = ` in the mock's parameterized
/// lookup shape (`select name from customers where customer_id = ?`).
fn customer_id_literal(query: &str) -> Option<String> {
    let normalized = normalize_sql(query);
    let (_, literal) = normalized.rsplit_once("where customer_id = ")?;
    Some(literal.trim().to_owned())
}

/// The `customers` fixture rows: name and `created_at` timestamp.
const CUSTOMERS: [(&str, &str); 6] = [
    ("Alice", "2023-01-15 10:30:00"),
    ("Bob", "2023-02-20 08:00:00"),
    ("Carol", "2023-03-05 12:15:30"),
    ("Dan", "2023-04-10 16:45:00"),
    ("Eve", "2023-05-25 09:05:10"),
    ("Frank", "2023-06-30 23:59:59"),
];

/// The literal after a case-insensitive predicate in the query, preserving the
/// literal's original case.
fn predicate_literal(query: &str, predicate: &str) -> Option<String> {
    let lower = query.to_ascii_lowercase();
    let index = lower.find(predicate)?;
    Some(query[index + predicate.len()..].trim().to_owned())
}

/// Parse a single-quoted SQL string literal, or `None` for any other literal.
fn sql_text_literal(literal: &str) -> Option<String> {
    let inner = literal.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(inner.replace("''", "'"))
}

/// Serializes the report-file appends so concurrent lines stay whole.
static REPORT_LOCK: Mutex<()> = Mutex::new(());

/// The customer whose `name` matches, if any.
fn customer_by_name(name: &str) -> Option<&'static str> {
    CUSTOMERS
        .iter()
        .find(|entry| entry.0 == name)
        .map(|entry| entry.0)
}

/// The customer whose `created_at` timestamp matches, if any.
fn customer_by_created_at(timestamp: &str) -> Option<&'static str> {
    CUSTOMERS
        .iter()
        .find(|entry| entry.1 == timestamp)
        .map(|entry| entry.0)
}

/// The customer whose `created_at` date part matches, if any.
fn customer_by_created_date(date: &str) -> Option<&'static str> {
    CUSTOMERS
        .iter()
        .find(|entry| entry.1.get(..10) == Some(date))
        .map(|entry| entry.0)
}

fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Append one line to `path` while holding the process-global report lock.
fn append_report_line(path: &str, line: &str) {
    let _guard = REPORT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    drop(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| writeln!(file, "{line}")),
    );
}

/// Append one diagnostic line to the report file when one is configured.
fn report_line(line: &str) {
    if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
        append_report_line(&report, line);
    }
}

/// Append the received connection-string text to the test-only record file
/// named by `MOCK_SIDECAR_RECORD_CONNECTION_STRING`.
fn record_connection_string(kind: &str, text: &str) {
    if let Some(path) = env_var("MOCK_SIDECAR_RECORD_CONNECTION_STRING") {
        append_report_line(&path, &format!("connection_string {kind} {text}"));
    }
}

/// The operation name of a request body, logged as `request <name>` in the
/// report file so a host-local test can observe every frame that reached the
/// sidecar.
fn request_name(body: &request::Body) -> &'static str {
    match body {
        request::Body::Hello(_) => "hello",
        request::Body::AllocEnv(_) => "alloc_env",
        request::Body::FreeEnv(_) => "free_env",
        request::Body::SetEnvAttr(_) => "set_env_attr",
        request::Body::AllocConnect(_) => "alloc_connect",
        request::Body::Connect(_) => "connect",
        request::Body::BrowseConnect(_) => "browse_connect",
        request::Body::Disconnect(_) => "disconnect",
        request::Body::FreeConnect(_) => "free_connect",
        request::Body::GetInfo(_) => "get_info",
        request::Body::GetTypeInfo(_) => "get_type_info",
        request::Body::GetTables(_) => "get_tables",
        request::Body::GetColumns(_) => "get_columns",
        request::Body::GetPrimaryKeys(_) => "get_primary_keys",
        request::Body::GetForeignKeys(_) => "get_foreign_keys",
        request::Body::GetStatistics(_) => "get_statistics",
        request::Body::GetSpecialColumns(_) => "get_special_columns",
        request::Body::GetProcedures(_) => "get_procedures",
        request::Body::GetProcedureColumns(_) => "get_procedure_columns",
        request::Body::GetTablePrivileges(_) => "get_table_privileges",
        request::Body::GetColumnPrivileges(_) => "get_column_privileges",
        request::Body::AuthConfig(_) => "auth_config",
        request::Body::RefreshAuth(_) => "refresh_auth",
        request::Body::DescribeParam(_) => "describe_param",
        request::Body::SetAttribute(_) => "set_attribute",
        request::Body::GetAttribute(_) => "get_attribute",
        request::Body::ExecDirect(_) => "exec_direct",
        request::Body::Prepare(_) => "prepare",
        request::Body::Execute(_) => "execute",
        request::Body::Fetch(_) => "fetch",
        request::Body::FreeStmt(_) => "free_stmt",
        request::Body::FreeCursor(_) => "free_cursor",
        request::Body::MoreResults(_) => "more_results",
        request::Body::SetPos(_) => "set_pos",
        request::Body::Bulk(_) => "bulk",
        request::Body::Enumerate(_) => "enumerate",
        request::Body::EndTran(_) => "end_tran",
        request::Body::Cancel(_) => "cancel",
    }
}

/// Answer a request whose ODBC function the mock advertises as unimplemented.
///
/// The declared list is the same `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS` the
/// hello reply carries. A name with no mapped request (for example
/// `SQLGetData`) is advertised only and returns `None` here.
fn unimplemented_reply(
    request_id: u64,
    body: &request::Body,
    declared: &[String],
) -> Option<Response> {
    let declared = |function: &str| declared.iter().any(|name| name == function);
    let operation_failure = || {
        operation(
            request_id,
            false,
            "HYC00",
            "mock unimplemented function",
            0,
            None,
        )
    };
    let message = "mock unimplemented function".to_owned();
    match body {
        request::Body::GetTypeInfo(_) if declared("SQLGetTypeInfo") => Some(operation_failure()),
        request::Body::GetTables(_) if declared("SQLTables") => Some(operation_failure()),
        request::Body::GetColumns(_) if declared("SQLColumns") => Some(operation_failure()),
        request::Body::GetPrimaryKeys(_) if declared("SQLPrimaryKeys") => Some(operation_failure()),
        request::Body::GetForeignKeys(_) if declared("SQLForeignKeys") => Some(operation_failure()),
        request::Body::GetStatistics(_) if declared("SQLStatistics") => Some(operation_failure()),
        request::Body::GetSpecialColumns(_) if declared("SQLSpecialColumns") => {
            Some(operation_failure())
        }
        request::Body::GetProcedures(_) if declared("SQLProcedures") => Some(operation_failure()),
        request::Body::GetProcedureColumns(_) if declared("SQLProcedureColumns") => {
            Some(operation_failure())
        }
        request::Body::GetTablePrivileges(_) if declared("SQLTablePrivileges") => {
            Some(operation_failure())
        }
        request::Body::GetColumnPrivileges(_) if declared("SQLColumnPrivileges") => {
            Some(operation_failure())
        }
        request::Body::DescribeParam(_) if declared("SQLDescribeParam") => Some(response(
            request_id,
            response::Body::DescribeParam(DescribeParamResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: message,
                parameter: None,
                diagnostics: Vec::new(),
            }),
        )),
        request::Body::Prepare(_) if declared("SQLPrepare") => Some(operation_failure()),
        request::Body::ExecDirect(_) if declared("SQLExecDirect") || declared("SQLExecDirectW") => {
            Some(operation_failure())
        }
        request::Body::Execute(_) if declared("SQLExecute") => Some(operation_failure()),
        request::Body::Fetch(_) if declared("SQLFetch") => Some(operation_failure()),
        request::Body::MoreResults(_) if declared("SQLMoreResults") => Some(operation_failure()),
        request::Body::FreeCursor(_) if declared("SQLCloseCursor") => Some(operation_failure()),
        request::Body::EndTran(_) if declared("SQLEndTran") => Some(operation_failure()),
        request::Body::GetInfo(_) if declared("SQLGetInfo") => Some(response(
            request_id,
            response::Body::GetInfo(GetInfoResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: message,
                value: None,
                diagnostics: Vec::new(),
            }),
        )),
        request::Body::SetAttribute(set) => {
            let function = match set.scope {
                scope if scope == AttributeScope::Connection as i32 => "SQLSetConnectAttr",
                scope if scope == AttributeScope::Statement as i32 => "SQLSetStmtAttr",
                _ => return None,
            };
            declared(function).then(|| {
                response(
                    request_id,
                    response::Body::Attribute(AttributeResponse {
                        success: false,
                        sql_state: "HYC00".to_owned(),
                        error_message: message,
                        status: OperationStatus::Error as i32,
                        value: None,
                        diagnostics: Vec::new(),
                    }),
                )
            })
        }
        request::Body::GetAttribute(get) => {
            let function = match get.scope {
                scope if scope == AttributeScope::Connection as i32 => "SQLGetConnectAttr",
                scope if scope == AttributeScope::Statement as i32 => "SQLGetStmtAttr",
                _ => return None,
            };
            declared(function).then(|| {
                response(
                    request_id,
                    response::Body::Attribute(AttributeResponse {
                        success: false,
                        sql_state: "HYC00".to_owned(),
                        error_message: message,
                        status: OperationStatus::Error as i32,
                        value: None,
                        diagnostics: Vec::new(),
                    }),
                )
            })
        }
        _ => None,
    }
}

struct Session {
    next_connection_id: u64,
    connections: HashMap<u64, bool>,
    /// Rows a `fetch-batches` execution still owes on its next `fetch`.
    pending_fetch: HashMap<(u64, u64), Page>,
    /// Per-connection browse sequence state.
    browse: HashMap<u64, handlers::browse::BrowseState>,
    /// The remaining catalog rows an initial `get_tables` page did not return.
    catalog_cursors: HashMap<(u64, u64), CatalogCursor>,
    /// A static cursor's full materialized snapshot, retained for the
    /// statement's lifetime (ADR 0010 decision 3).
    static_snapshots: HashMap<(u64, u64), StaticSnapshot>,
    /// The SQL text a successful `prepare` stored, keyed by statement.
    prepared: HashMap<(u64, u64), String>,
    /// The original text of a successful `exec_direct`, keyed by statement,
    /// before parameter substitution. It answers `describe_param` while the
    /// cursor is live and is cleared like the prepared text.
    direct_executed: HashMap<(u64, u64), String>,
    /// The remaining result sets and row counts of an executed batch, in
    /// order. The first result was returned by the execute itself.
    batch_results: HashMap<(u64, u64), Vec<BatchResult>>,
    /// The one statement on a connection that currently has results pending.
    /// SQL_MAX_CONCURRENT_ACTIVITIES is 1, so a second statement's cursor
    /// operation is busy until this one is freed.
    active_statement: HashMap<u64, u64>,
    /// After an auth mode accepts `connect`, the next data operation fails with
    /// this SQLSTATE and message (a token rejected after connect).
    late_reject: Option<(String, String)>,
    /// Remaining post-connect data operations an `auth-refresh*` mode rejects
    /// before it accepts a refreshed token (`MOCK_SIDECAR_AUTH_REJECT_COUNT`).
    reject_remaining: u32,
    /// Forwarded statement attribute values stored by the sidecar policy,
    /// keyed by statement and raw `SQL_ATTR_*` identifier.
    statement_attributes: HashMap<(u64, u64), HashMap<i32, u64>>,
    /// Forwarded connection attribute values stored by the sidecar policy,
    /// keyed by `connection_id`; created by `alloc_connect` and cleared by
    /// `free_connect`, so it survives connect and disconnect.
    connection_attributes: HashMap<u64, ConnectionAttributeStore>,
    /// The effective `SQL_ATTR_ODBC_VERSION` (2 for `SQL_OV_ODBC2`, otherwise
    /// 3 for the host default `SQL_OV_ODBC3`). `get_type_info` uses it to pick
    /// the datetime code family (ADR 0026 decision 4).
    odbc_version: i32,
    /// Whether the host advertised `HelloRequest.supports_parameter_arrays`.
    /// A request carrying `Parameter.values` without it is `HY000` (ADR 0029).
    host_supports_parameter_arrays: bool,
    /// Whether the host advertised `HelloRequest.supports_transactions`
    /// (ADR 0036). Transaction mode is active only when this and
    /// `MOCK_SIDECAR_TRANSACTIONS` are both set.
    host_supports_transactions: bool,
    /// `MOCK_SIDECAR_MODE=connect-fail-once`: whether this process lifetime has
    /// already returned its one failure reply.
    connect_fail_once_used: bool,
}

/// The per-connection forwarded attribute store: integer/pointer values plus
/// the one character-valued attribute. In transaction mode it also carries the
/// open-transaction flag (ADR 0036); the autocommit flag lives in `integers`.
#[derive(Default)]
struct ConnectionAttributeStore {
    integers: HashMap<i32, u64>,
    catalog: Option<String>,
    in_transaction: bool,
}

impl ConnectionAttributeStore {
    /// The stored autocommit flag; ON until a successful OFF set.
    fn autocommit(&self) -> u64 {
        self.integers
            .get(&SQL_ATTR_AUTOCOMMIT)
            .copied()
            .unwrap_or(SQL_AUTOCOMMIT_ON)
    }

    /// Whether a transaction is open in manual-commit mode.
    fn in_incomplete_transaction(&self) -> bool {
        self.in_transaction && self.autocommit() == SQL_AUTOCOMMIT_OFF
    }

    /// A successful disconnect ends the connection's transaction and returns
    /// autocommit to its ON default.
    fn reset_transaction(&mut self) {
        self.in_transaction = false;
        self.integers.remove(&SQL_ATTR_AUTOCOMMIT);
    }
}

/// One inserted row in a static snapshot, addressable only by bookmark.
struct StaticInsertedRow {
    bookmark: u64,
    row: Row,
    deleted: bool,
}

/// One static cursor's full materialized rows. A positioned or by-bookmark
/// delete tombstones a row without removing it from the insensitive snapshot.
/// Inserted rows sit beyond the static fetch-order range and do not join a
/// page; `next_bookmark` assigns each new inserted row its bookmark.
struct StaticSnapshot {
    rows: Vec<Row>,
    deleted: Vec<bool>,
    /// Per fetch-order row exclusive-lock state set by `SQLSetPos` LockType.
    locked: Vec<bool>,
    /// How many `set_pos` requests this snapshot has received, so the
    /// `MOCK_SIDECAR_SET_POS_REFRESH_FAIL` hook can fail the follow-up REFRESH
    /// after an earlier positioned operation.
    set_pos_calls: u64,
    columns: Vec<Column>,
    inserted: Vec<StaticInsertedRow>,
    next_bookmark: u64,
}

/// One statement's filtered catalog rows and the index of the next page.
struct CatalogCursor {
    rows: Vec<Row>,
    next: usize,
}

impl CatalogCursor {
    fn take_page(&mut self, max_rows: u32, max_bytes: u32) -> Page {
        self.take_page_request(max_rows, max_bytes, 0, 0, 0)
    }

    fn total(&self) -> u64 {
        self.rows.len() as u64
    }

    /// Take a page starting at a 1-based absolute row (0 = the next page), or
    /// at `bookmark + bookmark_offset` when a bookmark fetch names one.
    /// `row_count` is the retained catalog list's total, so a static cursor's
    /// host can record the snapshot, and each returned row carries its 1-based
    /// snapshot position in `Row.bookmark` (ADR 0026 decision 3).
    fn take_page_request(
        &mut self,
        max_rows: u32,
        max_bytes: u32,
        start_row: u64,
        bookmark: u64,
        bookmark_offset: i64,
    ) -> Page {
        let total = self.rows.len();
        let requested_start = if bookmark != 0 {
            let target = i64::try_from(bookmark)
                .unwrap_or(i64::MAX)
                .saturating_add(bookmark_offset);
            if target < 1 {
                return Page {
                    first_row: 0,
                    row_count: total as u64,
                    ..Default::default()
                };
            }
            if target > total as i64 {
                return Page {
                    first_row: target as u64,
                    row_count: total as u64,
                    ..Default::default()
                };
            }
            target as u64
        } else {
            start_row
        };
        let start = if requested_start == 0 {
            self.next
        } else {
            usize::try_from(requested_start - 1).unwrap_or(usize::MAX)
        };
        let first_row = if requested_start > 0 {
            requested_start
        } else if start >= total {
            0
        } else {
            (start + 1) as u64
        };
        let (mut rows, next) = bounded_rows(
            &self.rows,
            start,
            max_rows,
            max_bytes,
            first_row,
            total as u64,
        );
        for (offset, row) in rows.iter_mut().enumerate() {
            row.bookmark = (start + offset) as u64 + 1;
        }
        self.next = next;
        Page {
            rows,
            has_more: next < total,
            first_row,
            row_count: total as u64,
        }
    }
}

/// One bounded page of a static snapshot, addressed by a 1-based absolute
/// start row. `start_row` 0 is the initial page. An empty page echoes the
/// requested start; `row_count` repeats the snapshot's total.
fn static_page_from_rows(rows: &[Row], start_row: u64, max_rows: u32, max_bytes: u32) -> Page {
    let total = rows.len();
    let start = if start_row == 0 {
        0
    } else {
        usize::try_from(start_row - 1).unwrap_or(usize::MAX)
    };
    let first_row = if start_row > 0 {
        start_row
    } else if start >= total {
        0
    } else {
        (start + 1) as u64
    };
    // A static snapshot keeps the historical 500-row page cap.
    let rows_per_page = max_rows.min(DEFAULT_PAGE_ROWS);
    let (page_rows, next) = bounded_rows(
        rows,
        start,
        rows_per_page,
        max_bytes,
        first_row,
        total as u64,
    );
    Page {
        rows: page_rows,
        has_more: next < total,
        first_row,
        row_count: total as u64,
    }
}

/// Materialize a query's rows into a static snapshot, bounded by `row_limit`
/// when it is nonzero, and take the initial page.
fn static_snapshot(
    query: &str,
    row_limit: u64,
    max_rows: u32,
    max_bytes: u32,
) -> (StaticSnapshot, Page) {
    let mut rows = demo_page(query).rows;
    if row_limit > 0 {
        let limit = usize::try_from(row_limit).unwrap_or(usize::MAX);
        rows.truncate(limit);
    }
    // A bookmark is the row's 1-based position in the bounded snapshot
    // (ADR 0010 decision 12).
    for (index, row) in rows.iter_mut().enumerate() {
        row.bookmark = index as u64 + 1;
    }
    let page = static_page_from_rows(&rows, 0, max_rows, max_bytes);
    let deleted = vec![false; rows.len()];
    let locked = vec![false; rows.len()];
    let next_bookmark = rows.len() as u64 + 1;
    let columns = demo_result(query).columns;
    (
        StaticSnapshot {
            rows,
            deleted,
            locked,
            set_pos_calls: 0,
            columns,
            inserted: Vec::new(),
            next_bookmark,
        },
        page,
    )
}

/// A static-row bookmark target: a fetch-order row or an inserted row.
#[derive(Clone, Copy)]
enum BulkTarget {
    Static(usize),
    Inserted(usize),
}

fn null_cell() -> Cell {
    Cell {
        null: true,
        value: None,
    }
}

/// The width of a snapshot's rows: its result columns, or the first static
/// row's cells when the metadata is empty.
fn snapshot_column_count(snapshot: &StaticSnapshot) -> usize {
    snapshot
        .columns
        .len()
        .max(snapshot.rows.first().map_or(0, |row| row.cells.len()))
}

/// Locate a 1-based bookmark in the snapshot: a fetch-order row or an inserted
/// row. Zero, missing, and out-of-range bookmarks are `HY111`; a tombstoned
/// row, static or inserted, is `HY109`.
fn locate_bookmark(
    snapshot: &StaticSnapshot,
    bookmark: u64,
) -> Result<BulkTarget, (&'static str, &'static str)> {
    if bookmark == 0 {
        return Err(("HY111", "invalid bookmark value"));
    }
    if bookmark <= snapshot.rows.len() as u64 {
        let index = usize::try_from(bookmark - 1).unwrap_or(usize::MAX);
        if snapshot.deleted[index] {
            Err(("HY109", "the target row was deleted"))
        } else {
            Ok(BulkTarget::Static(index))
        }
    } else if let Some(index) = snapshot
        .inserted
        .iter()
        .position(|row| row.bookmark == bookmark)
    {
        if snapshot.inserted[index].deleted {
            Err(("HY109", "the target row was deleted"))
        } else {
            Ok(BulkTarget::Inserted(index))
        }
    } else {
        Err(("HY111", "invalid bookmark value"))
    }
}

/// Locate a 1-based absolute static row for multirow `SQLSetPos`.
fn locate_absolute_row(
    snapshot: &StaticSnapshot,
    row_number: u64,
) -> Result<usize, (&'static str, &'static str)> {
    let index = usize::try_from(row_number.saturating_sub(1)).unwrap_or(usize::MAX);
    if row_number == 0 || index >= snapshot.rows.len() {
        return Err(("HY109", "row number is beyond the snapshot"));
    }
    if snapshot.deleted[index] {
        return Err(("HY109", "the target row was deleted"));
    }
    Ok(index)
}

/// Validate and apply bulk column values to one row, validating every column
/// before mutating so a rejected row keeps its previous cells.
fn apply_bulk_values(
    row: &mut Row,
    values: &[SetPosValue],
) -> Result<(), (&'static str, &'static str)> {
    let mut updates = Vec::with_capacity(values.len());
    for value in values {
        let column = usize::try_from(value.column).unwrap_or(usize::MAX);
        if column == 0 || column > row.cells.len() {
            return Err(("HY090", "invalid column number"));
        }
        updates.push((column - 1, value.value.clone().unwrap_or_else(null_cell)));
    }
    for (index, cell) in updates {
        row.cells[index] = cell;
    }
    Ok(())
}

/// Whether a 1-based request row matches a `MOCK_SIDECAR_BULK_*_ROW` knob.
/// The value is a comma/semicolon-separated row list; `0` or `all` matches
/// every row.
fn bulk_knob_matches(name: &str, row_number: usize) -> bool {
    let Some(value) = env_var(name) else {
        return false;
    };
    value
        .split([',', ';'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .any(|part| {
            part.eq_ignore_ascii_case("all")
                || part
                    .parse::<usize>()
                    .is_ok_and(|number| number == 0 || number == row_number)
        })
}

fn bulk_row_success(bookmark: u64, row: Option<Row>) -> BulkRowResult {
    BulkRowResult {
        success: true,
        sql_state: String::new(),
        error_message: String::new(),
        diagnostics: Vec::new(),
        row,
        bookmark,
    }
}

fn bulk_row_failure(state: &str, message: &str) -> BulkRowResult {
    BulkRowResult {
        success: false,
        sql_state: state.to_owned(),
        error_message: message.to_owned(),
        diagnostics: Vec::new(),
        row: None,
        bookmark: 0,
    }
}

fn bulk_row_warning(result: &mut BulkRowResult) {
    let state = env_var("MOCK_SIDECAR_BULK_WARN_SQLSTATE").unwrap_or_else(|| "01004".to_owned());
    result.diagnostics.push(Diagnostic {
        sql_state: state,
        native_error: 0,
        message: "mock bulk row warning".to_owned(),
        row_number: 0,
        column_number: 0,
        class_origin: String::new(),
    });
}

/// Serve one `bulk` request against the statement's static snapshot (ADR
/// 0040). The handler mutates the snapshot rows and inserted-row set; there is
/// no separate base table. A whole-request failure is the top-level
/// `OperationResponse`; per-row outcomes fill `bulk_rows` in request order.
fn bulk_reply(request_id: u64, session: &mut Session, bulk: BulkRequest) -> Response {
    let connection_id = bulk.connection_id;
    match session.connections.get(&connection_id) {
        None => {
            return operation(
                request_id,
                false,
                "HY000",
                "unknown connection id",
                connection_id,
                None,
            );
        }
        Some(false) => {
            return operation(
                request_id,
                false,
                "08003",
                "connection not open",
                connection_id,
                None,
            );
        }
        Some(true) => {}
    }
    if env_flag("MOCK_SIDECAR_BULK_WHOLE_FAIL") {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock bulk failure".to_owned());
        return operation(request_id, false, &state, &message, connection_id, None);
    }
    let bulk_operation = match BulkOperation::try_from(bulk.operation) {
        Ok(
            operation @ (BulkOperation::Add
            | BulkOperation::UpdateByBookmark
            | BulkOperation::DeleteByBookmark
            | BulkOperation::FetchByBookmark
            | BulkOperation::RefreshRows
            | BulkOperation::UpdateRows
            | BulkOperation::DeleteRows),
        ) => operation,
        Ok(BulkOperation::Unspecified) | Err(_) => {
            return operation(
                request_id,
                false,
                "HY092",
                "invalid bulk operation",
                connection_id,
                None,
            );
        }
    };
    let is_write = matches!(
        bulk_operation,
        BulkOperation::Add
            | BulkOperation::UpdateByBookmark
            | BulkOperation::DeleteByBookmark
            | BulkOperation::UpdateRows
            | BulkOperation::DeleteRows
    );
    if is_write && env_flag("MOCK_SIDECAR_BULK_NO_SET_POS") {
        return operation(
            request_id,
            false,
            "HYC00",
            "bulk writes require positioned-update support",
            connection_id,
            None,
        );
    }
    let Some(snapshot) = session
        .static_snapshots
        .get_mut(&(connection_id, bulk.statement_id))
    else {
        return operation(
            request_id,
            false,
            "HY010",
            "statement has no static snapshot",
            connection_id,
            None,
        );
    };
    let mut results = Vec::with_capacity(bulk.rows.len());
    for (index, row) in bulk.rows.into_iter().enumerate() {
        let row_number = index + 1;
        if bulk_knob_matches("MOCK_SIDECAR_BULK_FAIL_ROW", row_number) {
            let state =
                env_var("MOCK_SIDECAR_BULK_FAIL_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
            results.push(bulk_row_failure(&state, "mock bulk row failure"));
            continue;
        }
        let warn = bulk_knob_matches("MOCK_SIDECAR_BULK_WARN_ROW", row_number);
        let mut result = match bulk_operation {
            BulkOperation::Add => {
                let mut inserted = Row {
                    bookmark: 0,
                    cells: (0..snapshot_column_count(snapshot))
                        .map(|_| null_cell())
                        .collect(),
                };
                match apply_bulk_values(&mut inserted, &row.values) {
                    Err((state, message)) => bulk_row_failure(state, message),
                    Ok(()) => {
                        let bookmark = snapshot.next_bookmark;
                        snapshot.next_bookmark += 1;
                        inserted.bookmark = bookmark;
                        snapshot.inserted.push(StaticInsertedRow {
                            bookmark,
                            row: inserted,
                            deleted: false,
                        });
                        bulk_row_success(bookmark, None)
                    }
                }
            }
            BulkOperation::UpdateByBookmark => match locate_bookmark(snapshot, row.bookmark) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(BulkTarget::Static(index)) => {
                    match apply_bulk_values(&mut snapshot.rows[index], &row.values) {
                        Err((state, message)) => bulk_row_failure(state, message),
                        Ok(()) => bulk_row_success(row.bookmark, None),
                    }
                }
                Ok(BulkTarget::Inserted(index)) => {
                    match apply_bulk_values(&mut snapshot.inserted[index].row, &row.values) {
                        Err((state, message)) => bulk_row_failure(state, message),
                        Ok(()) => bulk_row_success(row.bookmark, None),
                    }
                }
            },
            BulkOperation::DeleteByBookmark => match locate_bookmark(snapshot, row.bookmark) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(BulkTarget::Static(index)) => {
                    snapshot.deleted[index] = true;
                    bulk_row_success(row.bookmark, None)
                }
                Ok(BulkTarget::Inserted(index)) => {
                    snapshot.inserted[index].deleted = true;
                    bulk_row_success(row.bookmark, None)
                }
            },
            BulkOperation::FetchByBookmark => match locate_bookmark(snapshot, row.bookmark) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(BulkTarget::Static(index)) => {
                    let mut fetched = snapshot.rows[index].clone();
                    fetched.bookmark = row.bookmark;
                    bulk_row_success(row.bookmark, Some(fetched))
                }
                Ok(BulkTarget::Inserted(index)) => {
                    let mut fetched = snapshot.inserted[index].row.clone();
                    fetched.bookmark = row.bookmark;
                    bulk_row_success(row.bookmark, Some(fetched))
                }
            },
            BulkOperation::RefreshRows => match locate_absolute_row(snapshot, row.row_number) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(index) => {
                    let mut refreshed = snapshot.rows[index].clone();
                    refreshed.bookmark = row.row_number;
                    bulk_row_success(row.row_number, Some(refreshed))
                }
            },
            BulkOperation::UpdateRows => match locate_absolute_row(snapshot, row.row_number) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(index) => match apply_bulk_values(&mut snapshot.rows[index], &row.values) {
                    Err((state, message)) => bulk_row_failure(state, message),
                    Ok(()) => bulk_row_success(row.row_number, None),
                },
            },
            BulkOperation::DeleteRows => match locate_absolute_row(snapshot, row.row_number) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(index) => {
                    snapshot.deleted[index] = true;
                    bulk_row_success(row.row_number, None)
                }
            },
            BulkOperation::Unspecified => unreachable!("unspecified bulk operation rejected above"),
        };
        if warn && result.success {
            bulk_row_warning(&mut result);
        }
        results.push(result);
    }
    let reply = response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: None,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
            bulk_rows: results,
        }),
    );
    let reply_limit = env_var("MOCK_SIDECAR_BULK_REPLY_LIMIT")
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|limit| *limit > 0)
        .unwrap_or(MAX_MESSAGE_SIZE);
    if reply.encoded_len() > reply_limit {
        return operation(
            request_id,
            false,
            "HY000",
            "the bulk reply exceeds the 64 MiB message bound",
            connection_id,
            None,
        );
    }
    reply
}

/// Serve one `set_pos` against the statement's static snapshot (ADR 0010
/// decision 13). `SQL_POSITION` reaches the wire only when it carries a
/// LockType other than `SQL_LOCK_NO_CHANGE`. A refresh replies with the
/// one-row page at the target's absolute position, an update rewrites the
/// snapshot cells, a delete tombstones the row so later row operations on it
/// are `HY109`, and a Position does no data work. The lock type applies after
/// the operation: `EXCLUSIVE`/`UNLOCK` set or clear the row's exclusive lock
/// in the snapshot (repeating either is idempotent), and a delete clears the
/// lock so a tombstoned row is never reported locked. The report records
/// `set_pos row=<n> operation=<op> lock_type=<lock>` for every call and
/// `set_pos_state row=<n> locked=<bool> deleted=<bool>` after a success.
///
/// `MOCK_SIDECAR_SET_POS_REFRESH_FAIL` fails the follow-up REFRESH (any
/// REFRESH after an earlier set_pos on the same snapshot): `empty-page`,
/// `no-data`, `error` (`MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE`),
/// `unexpected`, `cursor-closed`, `hang` (holds past the query deadline), or
/// `transport` (the first set_pos succeeds and the mock exits on the next
/// request, so the follow-up REFRESH fails on the transport). The second
/// return value asks dispatch to set `die_after`.
fn set_pos_reply(request_id: u64, session: &mut Session, set: SetPosRequest) -> (Response, bool) {
    let connection_id = set.connection_id;
    match session.connections.get(&connection_id) {
        None => {
            return (
                operation(
                    request_id,
                    false,
                    "HY000",
                    "unknown connection id",
                    connection_id,
                    None,
                ),
                false,
            );
        }
        Some(false) => {
            return (
                operation(
                    request_id,
                    false,
                    "08003",
                    "connection not open",
                    connection_id,
                    None,
                ),
                false,
            );
        }
        Some(true) => {}
    }
    let Some(snapshot) = session
        .static_snapshots
        .get_mut(&(connection_id, set.statement_id))
    else {
        return (
            operation(
                request_id,
                false,
                "HY010",
                "statement has no static snapshot",
                connection_id,
                None,
            ),
            false,
        );
    };
    report_line(&format!(
        "set_pos row={} operation={} lock_type={}",
        set.row_number, set.operation, set.lock_type
    ));
    let call_number = snapshot.set_pos_calls;
    snapshot.set_pos_calls += 1;
    let operation_code = SetPosOperation::try_from(set.operation);
    let follow_up_refresh = operation_code == Ok(SetPosOperation::Refresh) && call_number > 0;
    let refresh_fail = env_var("MOCK_SIDECAR_SET_POS_REFRESH_FAIL");
    if follow_up_refresh {
        match refresh_fail.as_deref() {
            Some("empty-page") => {
                return (
                    operation(
                        request_id,
                        true,
                        "",
                        "",
                        connection_id,
                        Some(Page {
                            rows: Vec::new(),
                            has_more: false,
                            first_row: set.row_number,
                            row_count: snapshot.rows.len() as u64,
                        }),
                    ),
                    false,
                );
            }
            Some("no-data") => {
                return (
                    operation_with_status(
                        request_id,
                        OperationStatus::NoData,
                        "",
                        "",
                        connection_id,
                        None,
                        None,
                    ),
                    false,
                );
            }
            Some("error") => {
                let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                let message = env_var("MOCK_SIDECAR_MESSAGE")
                    .unwrap_or_else(|| "set_pos refresh failed".to_owned());
                return (
                    operation_with_status(
                        request_id,
                        OperationStatus::Error,
                        &state,
                        &message,
                        connection_id,
                        None,
                        None,
                    ),
                    false,
                );
            }
            Some("unexpected") => return (unexpected_body(request_id), false),
            Some("hang") => hold(HangMode::Bounded),
            Some("cursor-closed") => {
                return (
                    operation(
                        request_id,
                        false,
                        "HY010",
                        "statement has no static snapshot",
                        connection_id,
                        None,
                    ),
                    false,
                );
            }
            _ => {}
        }
    }
    if set.row_number == 0 {
        return (
            operation(
                request_id,
                false,
                "HY109",
                "row number 0 is not a positioned row",
                connection_id,
                None,
            ),
            false,
        );
    }
    let index = usize::try_from(set.row_number - 1).unwrap_or(usize::MAX);
    if index >= snapshot.rows.len() {
        return (
            operation(
                request_id,
                false,
                "HY109",
                "row number is beyond the snapshot",
                connection_id,
                None,
            ),
            false,
        );
    }
    if snapshot.deleted[index] {
        return (
            operation(
                request_id,
                false,
                "HY109",
                "the target row was deleted",
                connection_id,
                None,
            ),
            false,
        );
    }
    if set.lock_type > 2 {
        return (
            operation(
                request_id,
                false,
                "HY092",
                "invalid SQLSetPos lock type",
                connection_id,
                None,
            ),
            false,
        );
    }
    let mut page = None;
    match operation_code {
        Ok(SetPosOperation::Refresh) => {
            let row = snapshot.rows[index].clone();
            page = Some(Page {
                rows: vec![row],
                has_more: false,
                first_row: set.row_number,
                row_count: snapshot.rows.len() as u64,
            });
        }
        Ok(SetPosOperation::Update) => {
            let row = &mut snapshot.rows[index];
            for value in set.values {
                let column = usize::try_from(value.column).unwrap_or(usize::MAX);
                if column == 0 || column > row.cells.len() {
                    return (
                        operation(
                            request_id,
                            false,
                            "HY090",
                            "invalid column number",
                            connection_id,
                            None,
                        ),
                        false,
                    );
                }
                row.cells[column - 1] = value.value.unwrap_or_default();
            }
        }
        Ok(SetPosOperation::Delete) => {
            snapshot.deleted[index] = true;
            snapshot.locked[index] = false;
        }
        Ok(SetPosOperation::Position) => {}
        Ok(SetPosOperation::Unspecified) | Err(_) => {
            return (
                operation(
                    request_id,
                    false,
                    "HY092",
                    "invalid SQLSetPos operation",
                    connection_id,
                    None,
                ),
                false,
            );
        }
    }
    match set.lock_type {
        0 => {}
        1 => {
            if !snapshot.deleted[index] {
                snapshot.locked[index] = true;
            }
        }
        2 => snapshot.locked[index] = false,
        _ => unreachable!("validated lock_type above"),
    }
    report_line(&format!(
        "set_pos_state row={} locked={} deleted={}",
        set.row_number, snapshot.locked[index], snapshot.deleted[index]
    ));
    let die_after = refresh_fail.as_deref() == Some("transport") && call_number == 0;
    (
        operation(request_id, true, "", "", connection_id, page),
        die_after,
    )
}

impl Session {
    fn new() -> Self {
        Self {
            next_connection_id: 1,
            connections: HashMap::new(),
            pending_fetch: HashMap::new(),
            browse: HashMap::new(),
            catalog_cursors: HashMap::new(),
            static_snapshots: HashMap::new(),
            prepared: HashMap::new(),
            direct_executed: HashMap::new(),
            batch_results: HashMap::new(),
            active_statement: HashMap::new(),
            late_reject: None,
            reject_remaining: 0,
            statement_attributes: HashMap::new(),
            connection_attributes: HashMap::new(),
            odbc_version: 3,
            host_supports_parameter_arrays: false,
            host_supports_transactions: false,
            connect_fail_once_used: false,
        }
    }

    /// Whether transaction mode is active for this session: the fixture mode
    /// is on and the host advertised the request bit (ADR 0036).
    fn transactions_active(&self) -> bool {
        transactions_mode() && self.host_supports_transactions
    }

    /// A successful execute or exec-direct in manual-commit mode opens a
    /// transaction (ADR 0036).
    fn note_execution(&mut self, connection_id: u64, reply: &Response) {
        if !self.transactions_active() {
            return;
        }
        let success = matches!(
            reply.body.as_ref(),
            Some(response::Body::Operation(operation)) if operation.success
        );
        if !success {
            return;
        }
        if let Some(store) = self.connection_attributes.get_mut(&connection_id)
            && store.autocommit() == SQL_AUTOCOMMIT_OFF
        {
            store.in_transaction = true;
        }
    }

    /// Whether another statement on the connection already has results
    /// pending, so this one may not open a cursor.
    fn is_busy(&self, connection_id: u64, statement_id: u64) -> bool {
        matches!(
            self.active_statement.get(&connection_id),
            Some(active) if *active != statement_id
        )
    }

    /// Record that this statement now has results pending.
    fn activate(&mut self, connection_id: u64, statement_id: u64) {
        self.active_statement.insert(connection_id, statement_id);
    }

    /// Release the slot when this statement is the one holding it.
    fn deactivate(&mut self, connection_id: u64, statement_id: u64) {
        if self.active_statement.get(&connection_id) == Some(&statement_id) {
            self.active_statement.remove(&connection_id);
        }
    }

    /// Drop the active statement on a connection (disconnect/free_connect).
    fn clear_active_connection(&mut self, connection_id: u64) {
        self.active_statement.remove(&connection_id);
    }

    /// Drop one statement's catalog cursor when a new statement operation
    /// replaces it (execute, prepare, or execute-prepared).
    fn clear_catalog_cursor(&mut self, connection_id: u64, statement_id: u64) {
        self.catalog_cursors.remove(&(connection_id, statement_id));
    }

    /// Drop every prepared statement on one connection.
    fn clear_prepared_connection(&mut self, connection_id: u64) {
        self.prepared
            .retain(|(prepared_connection, _), _| *prepared_connection != connection_id);
    }

    /// Drop every retained direct-execute text on one connection.
    fn clear_direct_executed_connection(&mut self, connection_id: u64) {
        self.direct_executed
            .retain(|(executed_connection, _), _| *executed_connection != connection_id);
    }

    /// Drop the remaining batch results of one statement.
    fn clear_batch_results(&mut self, connection_id: u64, statement_id: u64) {
        self.batch_results.remove(&(connection_id, statement_id));
    }

    /// Drop every retained batch result on one connection.
    fn clear_batch_results_connection(&mut self, connection_id: u64) {
        self.batch_results
            .retain(|(batch_connection, _), _| *batch_connection != connection_id);
    }

    /// Drop every catalog cursor on one connection.
    fn clear_catalog_cursors_connection(&mut self, connection_id: u64) {
        self.catalog_cursors
            .retain(|(cursor_connection, _), _| *cursor_connection != connection_id);
    }

    /// Drop every forwarded statement attribute on one connection.
    fn clear_statement_attributes_connection(&mut self, connection_id: u64) {
        self.statement_attributes
            .retain(|(attribute_connection, _), _| *attribute_connection != connection_id);
    }

    /// Drop the forwarded connection attribute store when the connection is
    /// freed. It intentionally survives `disconnect`.
    fn clear_connection_attributes(&mut self, connection_id: u64) {
        self.connection_attributes.remove(&connection_id);
    }

    /// Drop every static snapshot on one connection.
    fn clear_static_snapshots_connection(&mut self, connection_id: u64) {
        self.static_snapshots
            .retain(|(snapshot_connection, _), _| *snapshot_connection != connection_id);
    }

    /// The connection's stored `SQL_ATTR_METADATA_ID` value (default false).
    fn connection_metadata_id(&self, connection_id: u64) -> u64 {
        self.connection_attributes
            .get(&connection_id)
            .and_then(|store| store.integers.get(&SQL_ATTR_METADATA_ID).copied())
            .unwrap_or(SQL_METADATA_ID_OFF)
    }

    /// The statement's effective `SQL_ATTR_METADATA_ID`: a statement-level
    /// override, else the connection value, else `SQL_FALSE`.
    fn effective_metadata_id(&self, connection_id: u64, statement_id: u64) -> bool {
        let value = self
            .statement_attributes
            .get(&(connection_id, statement_id))
            .and_then(|store| store.get(&SQL_ATTR_METADATA_ID).copied())
            .unwrap_or_else(|| self.connection_metadata_id(connection_id));
        value == SQL_METADATA_ID_ON
    }
}

/// The wide-decimal fixture's value: `10^38 - 1` for the plain query, or the
/// substituted bound literal for the parameterized echo.
fn wide_decimal_value(query: &str) -> Option<String> {
    let normalized = normalize_sql(query);
    if normalized == WIDE_DECIMAL_QUERY {
        return Some(WIDE_DECIMAL_VALUE.to_owned());
    }
    normalized
        .strip_prefix(WIDE_DECIMAL_PARAMETER_PREFIX)
        .map(str::trim)
        .filter(|literal| {
            !literal.is_empty()
                && literal
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'-')
        })
        .map(str::to_owned)
}

/// The result metadata the mock returns for a query.
fn demo_result(query: &str) -> ResultMeta {
    if wide_decimal_value(query).is_some() {
        return ResultMeta {
            columns: vec![Column {
                name: "wide_decimal".to_owned(),
                type_code: SQL_DECIMAL,
                column_size: 38,
                decimal_digits: 0,
                nullable: false,
                nullability: known_nullability(false),
                detail: None,
            }],
        };
    }
    if let Some(case) = direct_query_case(query) {
        return direct_query_result(case);
    }
    if let Some(case) = golden_case(query) {
        return ResultMeta {
            columns: case
                .columns
                .iter()
                .map(|column| Column {
                    name: column.name.to_owned(),
                    type_code: column.type_code,
                    column_size: column.column_size,
                    decimal_digits: column.decimal_digits,
                    nullable: column.nullable,
                    nullability: known_nullability(column.nullable),
                    detail: None,
                })
                .collect(),
        };
    }

    if modeled_batch_select(query) {
        return batch_select_result(query);
    }

    if normalize_sql(query) == WIDE_ROW_QUERY {
        return ResultMeta {
            columns: (1..=WIDE_ROW_COLUMNS)
                .map(|number| Column {
                    name: format!("c{number}"),
                    type_code: SQL_DOUBLE,
                    column_size: 15,
                    decimal_digits: 0,
                    nullable: false,
                    nullability: known_nullability(false),
                    detail: None,
                })
                .collect(),
        };
    }

    if normalize_sql(query) == UNKNOWN_NULLABILITY_QUERY {
        return ResultMeta {
            columns: vec![Column {
                name: "unknown_nullability".to_owned(),
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
                nullability: Some(SQL_NULLABLE_UNKNOWN),
                detail: None,
            }],
        };
    }

    let normalized = normalize_sql(query);
    if normalized == INTERVAL_SQL_YEAR_QUERY || normalized == INTERVAL_SQL_SECOND_QUERY {
        let (name, type_code, column_size) = if normalized == INTERVAL_SQL_YEAR_QUERY {
            ("iv_col", SQL_INTERVAL_YEAR, 18)
        } else {
            ("iv_sec", SQL_INTERVAL_SECOND, 22)
        };
        return ResultMeta {
            columns: vec![Column {
                name: name.to_owned(),
                type_code,
                column_size,
                decimal_digits: 0,
                nullable: false,
                nullability: known_nullability(false),
                detail: None,
            }],
        };
    }

    let (name, type_code, column_size, nullable) =
        if normalize_sql(query) == "select n from many_rows" {
            ("n", 4, 10, false)
        } else if query.contains("select cast(null as int) as nullable_value") {
            ("nullable_value", 4, 10, true)
        } else if query.contains("select 'ab😀cd' as pair_text") {
            ("pair_text", -9, 6, false)
        } else if query.contains("select '😀' as pair_text") {
            ("pair_text", -9, 2, false)
        } else if query.contains("select name from customers where customer_id = ")
            || query.contains("select name from customers where name = ")
            || query.contains("select name from customers where created_at = ")
            || query.contains("select name from customers where cast(created_at as date) = ")
            || query.contains("select name from customers order by customer_id")
            || normalize_sql(query).ends_with("select name from customers where 1 = 0")
        {
            ("name", -9, 64, false)
        } else {
            ("customer_id", 4, 10, false)
        };
    ResultMeta {
        columns: vec![Column {
            name: name.to_owned(),
            type_code,
            column_size,
            decimal_digits: 0,
            nullable,
            nullability: known_nullability(nullable),
            detail: None,
        }],
    }
}

/// The metadata of the modeled batch result sets, matching the SQL Server
/// capture's column list for the SQLMoreResults scenarios.
fn batch_select_result(query: &str) -> ResultMeta {
    let integer = |name: &str| Column {
        name: name.to_owned(),
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
        nullability: known_nullability(false),
        detail: None,
    };
    let columns = match normalize_sql(query).as_str() {
        "select customer_id, name from customers where customer_id <= 2 order by customer_id" => {
            vec![
                integer("customer_id"),
                Column {
                    name: "name".to_owned(),
                    type_code: SQL_WVARCHAR,
                    column_size: 64,
                    decimal_digits: 0,
                    nullable: false,
                    nullability: known_nullability(false),
                    detail: None,
                },
            ]
        }
        "select customer_id from customers where customer_id <= 2 order by customer_id" => {
            vec![integer("customer_id")]
        }
        "select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id" =>
        {
            vec![
                integer("order_id"),
                integer("customer_id"),
                Column {
                    name: "revenue".to_owned(),
                    type_code: SQL_DECIMAL,
                    column_size: 10,
                    decimal_digits: 2,
                    nullable: false,
                    nullability: known_nullability(false),
                    detail: None,
                },
            ]
        }
        "select order_id from orders where order_id <= 1003 order by order_id" => {
            vec![integer("order_id")]
        }
        _ => Vec::new(),
    };
    ResultMeta { columns }
}

/// The first page of a modeled batch result set. The fixture's sets are small
/// enough that one page holds every row.
fn batch_select_page(query: &str) -> Page {
    let rows = match normalize_sql(query).as_str() {
        "select customer_id, name from customers where customer_id <= 2 order by customer_id" => {
            vec![
                Row {
                    bookmark: 0,
                    cells: vec![integer_cell(1), text_cell("Alice")],
                },
                Row {
                    bookmark: 0,
                    cells: vec![integer_cell(2), text_cell("Bob")],
                },
            ]
        }
        "select customer_id from customers where customer_id <= 2 order by customer_id" => {
            vec![
                Row {
                    bookmark: 0,
                    cells: vec![integer_cell(1)],
                },
                Row {
                    bookmark: 0,
                    cells: vec![integer_cell(2)],
                },
            ]
        }
        "select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id" =>
        {
            vec![
                Row {
                    bookmark: 0,
                    cells: vec![
                        integer_cell(1001),
                        integer_cell(1),
                        typed_cell(SQL_DECIMAL, 2, "100.00"),
                    ],
                },
                Row {
                    bookmark: 0,
                    cells: vec![
                        integer_cell(1002),
                        integer_cell(2),
                        typed_cell(SQL_DECIMAL, 2, "200.50"),
                    ],
                },
                Row {
                    bookmark: 0,
                    cells: vec![
                        integer_cell(1003),
                        integer_cell(3),
                        typed_cell(SQL_DECIMAL, 2, "50.25"),
                    ],
                },
            ]
        }
        "select order_id from orders where order_id <= 1003 order by order_id" => vec![
            Row {
                bookmark: 0,
                cells: vec![integer_cell(1001)],
            },
            Row {
                bookmark: 0,
                cells: vec![integer_cell(1002)],
            },
            Row {
                bookmark: 0,
                cells: vec![integer_cell(1003)],
            },
        ],
        _ => Vec::new(),
    };
    Page {
        rows,
        has_more: false,
        ..Default::default()
    }
}

/// The first page the mock returns for a query.
fn demo_page(query: &str) -> Page {
    if let Some(value) = wide_decimal_value(query) {
        return page_from_typed(&[&value], SQL_DECIMAL, 0);
    }
    if let Some(case) = direct_query_case(query) {
        return direct_query_page(case);
    }
    if modeled_batch_select(query) {
        return batch_select_page(query);
    }
    // The match is exact so a numeric prefix such as `where 1 = 0.5` is not
    // treated as the empty-result query.
    if normalize_sql(query).ends_with("where 1 = 0") {
        return Page::default();
    }
    if normalize_sql(query) == "select n from many_rows" {
        return Page {
            rows: (1..=MANY_ROW_COUNT as i64)
                .map(|value| Row {
                    bookmark: 0,
                    cells: vec![integer_cell(value)],
                })
                .collect(),
            has_more: false,
            ..Default::default()
        };
    }
    if normalize_sql(query) == WIDE_ROW_QUERY {
        return Page {
            rows: vec![Row {
                bookmark: 0,
                cells: (0..WIDE_ROW_COLUMNS)
                    .map(|_| typed_cell(SQL_DOUBLE, 0, "1.5"))
                    .collect(),
            }],
            has_more: false,
            ..Default::default()
        };
    }
    if normalize_sql(query) == UNKNOWN_NULLABILITY_QUERY {
        return page_from_typed(&["1"], SQL_INTEGER, 0);
    }
    if normalize_sql(query) == INTERVAL_SQL_YEAR_QUERY {
        return page_from_typed(&["INTERVAL '123' YEAR(3)"], SQL_INTERVAL_YEAR, 0);
    }
    if normalize_sql(query) == INTERVAL_SQL_SECOND_QUERY {
        return page_from_typed(&["INTERVAL '59.163' SECOND(3)"], SQL_INTERVAL_SECOND, 0);
    }
    if query.contains("select 'ab😀cd' as pair_text") {
        return page_from_typed(&["ab😀cd"], SQL_WVARCHAR, 0);
    }
    if query.contains("select '😀' as pair_text") {
        return page_from_typed(&["😀"], SQL_WVARCHAR, 0);
    }
    if let Some(case) = golden_case(query) {
        return page_from_rows(&case.rows(), case.columns);
    }
    if query
        .contains("select cast(null as int) as nullable_value from customers order by customer_id")
    {
        // One NULL per customer, as the SQL Server capture returns; the plain
        // literal below has no FROM and is a single row.
        return Page {
            rows: (0..DEMO_ROW_COUNT)
                .map(|_| Row {
                    bookmark: 0,
                    cells: vec![Cell {
                        null: true,
                        ..Default::default()
                    }],
                })
                .collect(),
            has_more: false,
            ..Default::default()
        };
    }
    if query.contains("select cast(null as int) as nullable_value") {
        return Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: true,
                    ..Default::default()
                }],
            }],
            has_more: false,
            ..Default::default()
        };
    }
    if query.contains("select name from customers order by customer_id") {
        return page_from_typed(
            &["Alice", "Bob", "Carol", "Dan", "Eve", "Frank"],
            SQL_WVARCHAR,
            0,
        );
    }
    if let Some(id) = customer_id_literal(query) {
        // The substituted literal is what a parameterized lookup filters on; a
        // NULL or non-integer literal matches no row.
        let names = ["Alice", "Bob", "Carol", "Dan", "Eve", "Frank"];
        return match id.parse::<usize>() {
            Ok(id) if (1..=names.len()).contains(&id) => {
                page_from_typed(&[names[id - 1]], SQL_WVARCHAR, 0)
            }
            _ => Page::default(),
        };
    }
    if let Some(literal) = predicate_literal(query, "where name = ") {
        let name = sql_text_literal(&literal);
        return match name.as_deref().and_then(customer_by_name) {
            Some(customer) => page_from_typed(&[customer], SQL_WVARCHAR, 0),
            None => Page::default(),
        };
    }
    if let Some(literal) = predicate_literal(query, "where created_at = ") {
        let timestamp = sql_text_literal(&literal);
        return match timestamp.as_deref().and_then(customer_by_created_at) {
            Some(customer) => page_from_typed(&[customer], SQL_WVARCHAR, 0),
            None => Page::default(),
        };
    }
    if let Some(literal) = predicate_literal(query, "where cast(created_at as date) = ") {
        let timestamp = sql_text_literal(&literal);
        return match timestamp
            .as_deref()
            .and_then(|timestamp| timestamp.get(..10))
            .and_then(customer_by_created_date)
        {
            Some(customer) => page_from_typed(&[customer], SQL_WVARCHAR, 0),
            None => Page::default(),
        };
    }
    if query.contains("select customer_id from customers order by customer_id") {
        return page_from_typed(&["1", "2", "3", "4", "5", "6"], SQL_INTEGER, 0);
    }
    Page {
        rows: (0..DEMO_ROW_COUNT).map(|_| Row::default()).collect(),
        has_more: false,
        ..Default::default()
    }
}

fn page_from_typed(values: &[&str], type_code: i32, decimal_digits: i32) -> Page {
    Page {
        rows: values
            .iter()
            .map(|value| Row {
                bookmark: 0,
                cells: vec![typed_cell(type_code, decimal_digits, value)],
            })
            .collect(),
        has_more: false,
        ..Default::default()
    }
}

fn page_from_rows(rows: &[Vec<Option<&'static str>>], columns: &[GoldenColumn]) -> Page {
    for values in rows {
        assert_eq!(
            values.len(),
            columns.len(),
            "a golden row must have one value per column"
        );
    }
    Page {
        rows: rows
            .iter()
            .map(|values| Row {
                bookmark: 0,
                cells: values
                    .iter()
                    .zip(columns)
                    .map(|(value, column)| golden_cell(column, *value))
                    .collect(),
            })
            .collect(),
        has_more: false,
        ..Default::default()
    }
}

/// Parse one golden text literal into the typed value its column describes; a
/// missing literal is a NULL cell.
fn golden_cell(column: &GoldenColumn, value: Option<&str>) -> Cell {
    match value {
        Some(text) => typed_cell(column.type_code, column.decimal_digits, text),
        None => Cell {
            null: true,
            ..Default::default()
        },
    }
}

/// The first page of a golden case, bounded by the execute request's
/// `max_rows`; any remainder is retained for the statement's next fetch.
/// Returns `None` when the SQL is not a golden case.
fn golden_page(
    session: &mut Session,
    connection_id: u64,
    statement_id: u64,
    query: &str,
    max_rows: u32,
    max_bytes: u32,
) -> Option<Page> {
    let case = golden_case(query)?;
    let full = page_from_rows(&case.rows(), case.columns);
    let total = full.rows.len();
    let (rows, next) = bounded_rows(
        &full.rows,
        0,
        max_rows,
        max_bytes,
        full.first_row,
        full.row_count,
    );
    let has_more = next < total;
    if has_more {
        session.pending_fetch.insert(
            (connection_id, statement_id),
            Page {
                rows: full.rows[next..].to_vec(),
                has_more: false,
                ..Default::default()
            },
        );
        report_line(&format!(
            "golden_page {connection_id} {statement_id} rows={} has_more={} remaining={}",
            rows.len(),
            has_more,
            total - next,
        ));
    }
    Some(Page {
        rows,
        has_more,
        ..full
    })
}

/// The effective page bound `golden_page` uses: the request's `max_rows`, or
/// the default when the request left it at zero, clamped to the protocol
/// maximum.
fn effective_page_bound(max_rows: u32) -> u32 {
    let requested = if max_rows == 0 {
        DEFAULT_PAGE_ROWS
    } else {
        max_rows
    };
    requested.min(flex_odbc_proto::PROTOCOL_MAX_ROWS)
}

/// The number of bytes a varint needs.
fn varint_len(value: u64) -> usize {
    let mut value = value;
    let mut len = 1;
    while value >= 0x80 {
        value >>= 7;
        len += 1;
    }
    len
}

/// The encoded length of a `Page` carrying `row_lens`, without building it.
///
/// Repeated message fields cost a one-byte tag, the length varint, and the
/// row; proto3 omits zero-valued scalars.
fn page_len(row_lens: &[usize], has_more: bool, first_row: u64, row_count: u64) -> usize {
    let mut len = 0;
    for &row in row_lens {
        len += 1 + varint_len(row as u64) + row;
    }
    if has_more {
        len += 2;
    }
    if first_row != 0 {
        len += 1 + varint_len(first_row);
    }
    if row_count != 0 {
        len += 1 + varint_len(row_count);
    }
    len
}

/// Take the rows for one page from `rows[start..]`, stopping at the row count
/// or the encoded `Page` length, whichever comes first.
///
/// At least one row is taken when the source has one, so a row larger than the
/// byte budget becomes a one-row page. `max_bytes = 0` disables the byte stop.
/// Returns the page rows and the index of the next unconsumed row.
fn bounded_rows(
    rows: &[Row],
    start: usize,
    max_rows: u32,
    max_bytes: u32,
    first_row: u64,
    row_count: u64,
) -> (Vec<Row>, usize) {
    let end = start
        .saturating_add(effective_page_bound(max_rows) as usize)
        .min(rows.len());
    if max_bytes == 0 {
        return (rows[start..end].to_vec(), end);
    }

    let budget = max_bytes as usize;
    let mut row_lens = Vec::with_capacity(end - start);
    let mut taken = Vec::with_capacity(end - start);
    let mut next = start;
    for (offset, row) in rows[start..end].iter().enumerate() {
        row_lens.push(row.encoded_len());
        let has_more = start + offset + 1 < rows.len();
        if page_len(&row_lens, has_more, first_row, row_count) > budget && !taken.is_empty() {
            break;
        }
        taken.push(row.clone());
        next = start + offset + 1;
    }
    (taken, next)
}

/// Take one bounded page from the statement's retained remainder, keeping any
/// rows that do not fit for the next fetch.
fn take_pending_page(
    session: &mut Session,
    key: (u64, u64),
    max_rows: u32,
    max_bytes: u32,
) -> Page {
    let Some(page) = session.pending_fetch.remove(&key) else {
        return Page::default();
    };
    let total = page.rows.len();
    let (rows, next) = bounded_rows(
        &page.rows,
        0,
        max_rows,
        max_bytes,
        page.first_row,
        page.row_count,
    );
    let has_more = next < total;
    if has_more {
        session.pending_fetch.insert(
            key,
            Page {
                rows: page.rows[next..].to_vec(),
                has_more: false,
                first_row: page.first_row,
                row_count: page.row_count,
            },
        );
    }
    Page {
        rows,
        has_more,
        first_row: page.first_row,
        row_count: page.row_count,
    }
}

/// A one-row page whose encoded reply exceeds the 64 MiB transport bound.
fn oversize_page() -> Page {
    let text = "x".repeat(64 * 1024 * 1024 + 1);
    Page {
        rows: vec![Row {
            cells: vec![text_cell(&text)],
            bookmark: 0,
        }],
        ..Default::default()
    }
}

/// The mock's `MOCK_SIDECAR_REQUIRE_MAX_BYTES`/`MOCK_SIDECAR_REQUIRE_MAX_ROWS`/// assertions: every page-carrying request must carry the host's page bounds.
fn page_bounds_violation(body: &request::Body) -> Option<&'static str> {
    let (max_rows, max_bytes) = match body {
        request::Body::Execute(r) => (r.max_rows, r.max_bytes),
        request::Body::ExecDirect(r) => (r.max_rows, r.max_bytes),
        request::Body::Fetch(r) => (r.max_rows, r.max_bytes),
        request::Body::MoreResults(r) => (r.max_rows, r.max_bytes),
        request::Body::GetTypeInfo(r) => (r.max_rows, r.max_bytes),
        request::Body::GetTables(r) => (r.max_rows, r.max_bytes),
        request::Body::GetColumns(r) => (r.max_rows, r.max_bytes),
        request::Body::GetPrimaryKeys(r) => (r.max_rows, r.max_bytes),
        request::Body::GetStatistics(r) => (r.max_rows, r.max_bytes),
        request::Body::GetSpecialColumns(r) => (r.max_rows, r.max_bytes),
        request::Body::GetProcedures(r) => (r.max_rows, r.max_bytes),
        request::Body::GetProcedureColumns(r) => (r.max_rows, r.max_bytes),
        request::Body::GetTablePrivileges(r) => (r.max_rows, r.max_bytes),
        request::Body::GetColumnPrivileges(r) => (r.max_rows, r.max_bytes),
        request::Body::GetForeignKeys(r) => (r.max_rows, r.max_bytes),
        _ => return None,
    };
    if env_var("MOCK_SIDECAR_REQUIRE_MAX_BYTES").as_deref() == Some("1") && max_bytes == 0 {
        return Some("MOCK_SIDECAR_REQUIRE_MAX_BYTES: the request carried no max_bytes");
    }
    if let Some(minimum) =
        env_var("MOCK_SIDECAR_REQUIRE_MAX_ROWS").and_then(|value| value.parse::<u32>().ok())
        && max_rows < minimum
    {
        return Some("MOCK_SIDECAR_REQUIRE_MAX_ROWS: max_rows is below the minimum");
    }
    None
}

/// One prebuilt `bench` reply: the result metadata, the first page, and the
/// remainder the fetch handler serves later, if the result spans more pages.
#[derive(Clone)]
struct BenchEntry {
    result: ResultMeta,
    page: Page,
    remainder: Option<Page>,
}

/// Build the `bench` entry for one raw query text and effective page bound with
/// the same `ok` builders: `demo_result` for the metadata, and the
/// `golden_page` split plus `demo_page` fallback for the pages. Pure, so it
/// never touches a session.
fn build_bench_entry(query: &str, page_bound: u32) -> BenchEntry {
    let result = demo_result(query);
    let Some(case) = golden_case(query) else {
        return BenchEntry {
            result,
            page: demo_page(query),
            remainder: None,
        };
    };
    let mut page = page_from_rows(&case.rows(), case.columns);
    let size = usize::try_from(page_bound).unwrap_or(usize::MAX);
    let remainder = if page.rows.len() > size {
        let remaining = page.rows.split_off(size);
        page.has_more = true;
        Some(Page {
            rows: remaining,
            has_more: false,
            ..Default::default()
        })
    } else {
        None
    };
    BenchEntry {
        result,
        page,
        remainder,
    }
}

/// The process-wide `bench` cache, keyed by the exact raw query text and the
/// effective page bound, so the two raw spellings the `ok` builders route
/// differently never share an entry.
static BENCH_CACHE: OnceLock<Mutex<HashMap<(String, u32), BenchEntry>>> = OnceLock::new();

/// Counts `bench` cache builds so a unit test can prove a repeated key clones
/// instead of building again.
#[cfg(test)]
static BENCH_BUILDS: AtomicUsize = AtomicUsize::new(0);

/// The `bench` entry for one raw query text, built once per key and cloned
/// afterwards.
fn bench_entry(query: &str, page_bound: u32) -> BenchEntry {
    let cache = BENCH_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (query.to_owned(), page_bound);
    let entry = {
        let mut entries = cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = entries.get(&key) {
            return entry.clone();
        }
        #[cfg(test)]
        BENCH_BUILDS.fetch_add(1, Ordering::SeqCst);
        let entry = build_bench_entry(query, page_bound);
        entries.insert(key, entry.clone());
        entry
    };
    report_line(&format!("bench_build {query} {page_bound}"));
    entry
}

// Fixture cell text is valid for its declared type; a malformed fixture
// panics with the offending value.
#[allow(clippy::panic)]
fn typed_cell(type_code: i32, decimal_digits: i32, text: &str) -> Cell {
    let kind = match type_code {
        SQL_INTEGER => value::Kind::Integer(
            text.parse()
                .unwrap_or_else(|error| panic!("invalid integer {text:?}: {error}")),
        ),
        SQL_DECIMAL => value::Kind::DecimalValue(wire_decimal(
            parse_decimal_unscaled(text, decimal_digits),
            decimal_digits,
        )),
        SQL_FLOAT | SQL_DOUBLE => value::Kind::DoubleValue(
            text.parse()
                .unwrap_or_else(|error| panic!("invalid double {text:?}: {error}")),
        ),
        SQL_BIT => value::Kind::Bit(matches!(text.to_ascii_lowercase().as_str(), "true" | "1")),
        SQL_TYPE_TIMESTAMP => value::Kind::Timestamp(parse_timestamp(text)),
        SQL_TYPE_DATE => value::Kind::Date(parse_date(text)),
        SQL_TYPE_TIME => value::Kind::Time(parse_time(text)),
        SQL_BINARY | SQL_GUID => value::Kind::Binary(parse_hex_bytes(text)),
        _ => value::Kind::Text(text.to_owned()),
    };
    Cell {
        null: false,
        value: Some(Value { kind: Some(kind) }),
    }
}

/// Decode a lowercase hex literal into the raw bytes a binary or GUID cell
/// carries. A GUID is the canonical 16 bytes (the host reorders them into the
/// SQLGUID layout); a binary value is the byte string itself.
// Fixture hex literals are valid; a malformed fixture panics with the value.
#[allow(clippy::panic)]
fn parse_hex_bytes(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "hex literal {text:?} must have an even number of digits"
    );
    (0..text.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&text[index..index + 2], 16)
                .unwrap_or_else(|error| panic!("invalid hex literal {text:?}: {error}"))
        })
        .collect()
}

// Fixture decimals are valid; a malformed fixture panics with the value.
#[allow(clippy::expect_used, clippy::panic)]
fn parse_decimal_unscaled(text: &str, scale: i32) -> i128 {
    let text = text.trim();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1i128, rest),
        None => (1i128, text),
    };
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let scale = usize::try_from(scale).expect("decimal scale is non-negative");
    assert!(
        fraction.len() <= scale,
        "decimal {text:?} has more than {scale} fraction digits"
    );
    let whole: i128 = whole
        .parse()
        .unwrap_or_else(|error| panic!("invalid decimal whole part {whole:?}: {error}"));
    let fraction = format!("{fraction:0<scale$}");
    let fraction: i128 = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse()
            .unwrap_or_else(|error| panic!("invalid decimal fraction {fraction:?}: {error}"))
    };
    sign * (whole * 10_i128.pow(scale as u32) + fraction)
}

/// The minimal two's-complement big-endian encoding of a decimal magnitude.
fn minimal_unscaled_be(value: i128) -> Vec<u8> {
    if value == 0 {
        return Vec::new();
    }
    let bytes = value.to_be_bytes();
    let fill = if value < 0 { 0xFF } else { 0x00 };
    let mut start = 0;
    while start < bytes.len() - 1 {
        let next_sign = bytes[start + 1] & 0x80 != 0;
        if bytes[start] == fill && next_sign == (fill == 0xFF) {
            start += 1;
        } else {
            break;
        }
    }
    bytes[start..].to_vec()
}

/// Decode a signed two's-complement big-endian value, accepting redundant sign
/// extension.
fn decode_unscaled_be(bytes: &[u8]) -> i128 {
    if bytes.is_empty() {
        return 0;
    }
    let mut start = 0;
    while start + 1 < bytes.len() {
        let next_sign = bytes[start + 1] & 0x80 != 0;
        if (bytes[start] == 0x00 && !next_sign) || (bytes[start] == 0xFF && next_sign) {
            start += 1;
        } else {
            break;
        }
    }
    let significant = &bytes[start..];
    assert!(
        significant.len() <= 16,
        "unscaled_be exceeds the i128 range"
    );
    let mut value: i128 = if significant[0] & 0x80 != 0 { -1 } else { 0 };
    for &byte in significant {
        value = (value << 8) | i128::from(byte);
    }
    value
}

/// The wire decimal for a value: the legacy `unscaled` field when it fits
/// `i64`, else the minimal `unscaled_be`.
fn wire_decimal(unscaled: i128, scale: i32) -> DecimalValue {
    match i64::try_from(unscaled) {
        Ok(unscaled) => DecimalValue {
            unscaled,
            scale,
            unscaled_be: Vec::new(),
        },
        Err(_) => DecimalValue {
            unscaled: 0,
            scale,
            unscaled_be: minimal_unscaled_be(unscaled),
        },
    }
}

// Fixture timestamps are valid; a malformed fixture panics with the value.
#[allow(clippy::panic)]
fn parse_timestamp(text: &str) -> TimestampValue {
    let rest = text
        .strip_suffix('Z')
        .unwrap_or_else(|| panic!("timestamp {text:?} must end with Z"));
    let (date, time) = rest
        .split_once('T')
        .unwrap_or_else(|| panic!("timestamp {text:?} must contain T"));
    let mut date = date.split('-');
    let mut time = time.split(':');
    let year: i32 = parse_field(date.next(), "year");
    let month: u32 = parse_field(date.next(), "month");
    let day: u32 = parse_field(date.next(), "day");
    let hour: u32 = parse_field(time.next(), "hour");
    let minute: u32 = parse_field(time.next(), "minute");
    let second_field = time.next().unwrap_or_default();
    let (second, fraction) = second_field.split_once('.').unwrap_or((second_field, ""));
    let second: u32 = parse_field(Some(second), "second");
    let digits = format!("{fraction:0<9}");
    let nanosecond: u32 = parse_field(Some(digits.get(..9).unwrap_or_default()), "nanosecond");
    TimestampValue {
        year,
        month,
        day,
        hour,
        minute,
        second,
        nanosecond,
    }
}

// Fixture timestamp fields are valid; a malformed fixture panics with the
// offending field.
#[allow(clippy::panic)]
fn parse_field<T: std::str::FromStr>(field: Option<&str>, what: &str) -> T
where
    <T as std::str::FromStr>::Err: std::fmt::Display,
{
    let field = field.unwrap_or_else(|| panic!("timestamp is missing {what}"));
    field
        .parse()
        .unwrap_or_else(|error| panic!("invalid timestamp {what} {field:?}: {error}"))
}

fn parse_date(text: &str) -> DateValue {
    let mut date = text.split('-');
    DateValue {
        year: parse_field(date.next(), "year"),
        month: parse_field(date.next(), "month"),
        day: parse_field(date.next(), "day"),
    }
}

fn parse_time(text: &str) -> TimeValue {
    let mut time = text.split(':');
    let hour: u32 = parse_field(time.next(), "hour");
    let minute: u32 = parse_field(time.next(), "minute");
    let second_field = time.next().unwrap_or_default();
    let (second, fraction) = second_field.split_once('.').unwrap_or((second_field, ""));
    let second: u32 = parse_field(Some(second), "second");
    let digits = format!("{fraction:0<9}");
    let nanosecond: u32 = parse_field(Some(digits.get(..9).unwrap_or_default()), "nanosecond");
    TimeValue {
        hour,
        minute,
        second,
        nanosecond,
    }
}

fn response(request_id: u64, body: response::Body) -> Response {
    Response {
        protocol_version: PROTOCOL_VERSION,
        request_id,
        body: Some(body),
    }
}

/// A well-formed envelope carrying a body the outstanding request cannot
/// expect; the host must report a protocol error (`HY000`).
fn unexpected_body(request_id: u64) -> Response {
    response(
        request_id,
        response::Body::GetInfo(GetInfoResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            value: None,
            diagnostics: Vec::new(),
        }),
    )
}

fn operation(
    request_id: u64,
    success: bool,
    sql_state: &str,
    error_message: &str,
    connection_id: u64,
    page: Option<Page>,
) -> Response {
    // Every reply carries an explicit status; a success reply is SUCCESS and a
    // failed one is ERROR.
    let status = if success {
        OperationStatus::Success
    } else {
        OperationStatus::Error
    };
    operation_with_status(
        request_id,
        status,
        sql_state,
        error_message,
        connection_id,
        None,
        page,
    )
}

/// An operation reply with an explicit status, including the warning and
/// no-data outcomes that `success` alone cannot express. `success` follows the
/// status, as a protocol-v1-compatible sidecar sets it.
fn operation_with_status(
    request_id: u64,
    status: OperationStatus,
    sql_state: &str,
    error_message: &str,
    connection_id: u64,
    result: Option<ResultMeta>,
    page: Option<Page>,
) -> Response {
    let success = matches!(
        status,
        OperationStatus::Success | OperationStatus::SuccessWithInfo
    );
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success,
            sql_state: sql_state.to_owned(),
            error_message: error_message.to_owned(),
            connection_id,
            result,
            page,
            status: status as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: mode_diagnostics(status),
            parameter_rows: Vec::new(),
            bulk_rows: Vec::new(),
        }),
    )
}

/// The multi-record diagnostics the `MOCK_SIDECAR_DIAGNOSTIC_*` modes attach.
fn mode_diagnostics(status: OperationStatus) -> Vec<Diagnostic> {
    if status == OperationStatus::SuccessWithInfo
        && env_var("MOCK_SIDECAR_DIAGNOSTIC_MULTI").as_deref() == Some("1")
    {
        return vec![
            Diagnostic {
                sql_state: "01004".to_owned(),
                native_error: 0,
                message: "String data, right truncated".to_owned(),
                row_number: 1,
                column_number: 2,
                class_origin: "ISO 9075".to_owned(),
            },
            Diagnostic {
                sql_state: "01S07".to_owned(),
                native_error: 0,
                message: "Fractional truncation".to_owned(),
                row_number: 2,
                column_number: 1,
                class_origin: "ISO 9075".to_owned(),
            },
            Diagnostic {
                sql_state: "01S02".to_owned(),
                native_error: 0,
                message: "Option value changed".to_owned(),
                row_number: 3,
                column_number: 0,
                class_origin: "ISO 9075".to_owned(),
            },
        ];
    }
    if status == OperationStatus::Error
        && env_var("MOCK_SIDECAR_DIAGNOSTIC_ERROR_WITH_WARNING").as_deref() == Some("1")
    {
        return vec![Diagnostic {
            sql_state: "01004".to_owned(),
            native_error: 42,
            message: "warning attached to the failure".to_owned(),
            row_number: 4,
            column_number: 3,
            class_origin: "ISO 9075".to_owned(),
        }];
    }
    Vec::new()
}

/// A successful searched DML that affected `affected_rows` rows.
fn affected_rows_operation(request_id: u64, connection_id: u64, affected_rows: u64) -> Response {
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: None,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: Some(affected_rows),
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
            bulk_rows: Vec::new(),
        }),
    )
}

/// A successful searched DML whose affected-row count the backend cannot
/// report. The host caches "not available" (`-1`) instead of the page fallback.
fn affected_rows_unavailable_operation(request_id: u64, connection_id: u64) -> Response {
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: None,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: Some(true),
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
            bulk_rows: Vec::new(),
        }),
    )
}

const GRPC_USAGE: &str = "\
usage: flex-odbc-mock-sidecar --tls-cert <PEM> --tls-key <PEM>
           [--bind <ADDR>] (--token-file <PATH> | --client-ca <PEM>)
           [--idle-timeout-ms <N>] [--bind-port-file <PATH>] [--exit-on-free-env]
       flex-odbc-mock-sidecar --launch-material-stdin
           [--bind <ADDR>] [--idle-timeout-ms <N>] [--bind-port-file <PATH>] [--exit-on-free-env]";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    grpc_mode::run(&args);
}

/// The request names an `async-hold` mode may hold: the async-capable
/// operations from the host specification, using wire names.
const ASYNC_HOLD_OPERATIONS: [&str; 16] = [
    "exec_direct",
    "prepare",
    "execute",
    "more_results",
    "fetch",
    "describe_param",
    "get_tables",
    "get_columns",
    "get_primary_keys",
    "get_foreign_keys",
    "get_statistics",
    "get_special_columns",
    "get_procedures",
    "get_procedure_columns",
    "get_table_privileges",
    "get_column_privileges",
];

/// How often `async-hold` polls for the release file or cancellation.
const ASYNC_HOLD_POLL: std::time::Duration = std::time::Duration::from_millis(5);
/// The longest an `async-hold` operation is withheld so teardown cannot hang.
const ASYNC_HOLD_CAP: std::time::Duration = std::time::Duration::from_secs(10);
/// The default `async-hold` hold when no release path is configured.
const ASYNC_HOLD_DEFAULT_DELAY: std::time::Duration = std::time::Duration::from_millis(500);

/// Whether `mode` is `async-hold` or `async-hold-<operation>`. A malformed
/// suffix still names a mode, but matches no operation.
fn is_async_hold_mode(mode: &str) -> bool {
    mode == "async-hold" || mode.starts_with("async-hold-")
}

/// Whether an `async-hold` mode holds the named wire operation. The mode uses
/// hyphens (`async-hold-exec-direct`); requests use underscores
/// (`exec_direct`). Non-async-capable requests are never held.
fn async_hold_matches(mode: &str, operation: &str) -> bool {
    if !ASYNC_HOLD_OPERATIONS.contains(&operation) {
        return false;
    }
    if mode == "async-hold" {
        return true;
    }
    mode.strip_prefix("async-hold-")
        .is_some_and(|named| named.replace('-', "_") == operation)
}

/// The report line appended when an `async-hold` operation is entered.
fn async_hold_entered_line(operation: &str) -> String {
    format!("async-hold entered {operation}")
}

/// The report line appended when an `async-hold` operation is released.
fn async_hold_released_line(operation: &str) -> String {
    format!("async-hold released {operation}")
}

/// Parse `MOCK_SIDECAR_ASYNC_DELAY_MS`; absent, empty, or invalid uses the
/// 500 ms default.
fn async_hold_delay(configured: Option<&str>) -> std::time::Duration {
    configured
        .and_then(|value| value.parse::<u64>().ok())
        .map(std::time::Duration::from_millis)
        .unwrap_or(ASYNC_HOLD_DEFAULT_DELAY)
}

/// Wait for an `async-hold` release: the release file when one is configured
/// (the delay is then ignored), otherwise the delay, bounded by `cap` and
/// stopped as soon as `cancelled` reports true.
fn wait_async_hold(
    release_path: Option<&std::path::Path>,
    delay: std::time::Duration,
    cap: std::time::Duration,
    cancelled: &dyn Fn() -> bool,
) {
    let started = std::time::Instant::now();
    loop {
        if cancelled() {
            return;
        }
        let released = match release_path {
            Some(path) => path.exists(),
            None => started.elapsed() >= delay,
        };
        if released || started.elapsed() >= cap {
            return;
        }
        std::thread::sleep(ASYNC_HOLD_POLL);
    }
}

/// The per-session mock state.
struct MockState {
    mode: String,
    session: Session,
    env_live: bool,
    held_connect: Option<(u64, u64)>,
    /// The request id a `cancel-*` or `async-hold*` mode last held, so a
    /// direct-frame cancel can be matched. The gRPC server SDK intercepts
    /// cancels first.
    held_operation: Option<u64>,
    /// The in-flight call's cancellation token, set by the gRPC session while
    /// dispatching so `async-hold` can release promptly on cancel.
    cancel_token: Option<CancelToken>,
    hang: HangMode,
    get_info_values: Vec<GetInfoValue>,
}

/// How long a `hang` mode withholds its reply: past the tested deadlines, then
/// the session mutex is released so teardown can proceed. A cancel hold only
/// has to outlast the cancel call, so it releases sooner for the follow-up.
#[derive(Clone, Copy)]
enum HangMode {
    Bounded,
    Cancel,
}

/// One dispatch result.
struct Dispatch {
    reply: Response,
    free_env: bool,
    die_after: bool,
    die_now: bool,
    skip_reply: bool,
}

impl Dispatch {
    fn new(reply: Response) -> Self {
        Self {
            reply,
            free_env: false,
            die_after: false,
            die_now: false,
            skip_reply: false,
        }
    }

    fn exit_after(reply: Response) -> Self {
        Self {
            die_after: true,
            ..Self::new(reply)
        }
    }
}

impl MockState {
    fn new(mode: String, hang: HangMode, get_info_values: Vec<GetInfoValue>) -> Self {
        Self {
            mode,
            session: Session::new(),
            env_live: false,
            held_connect: None,
            held_operation: None,
            cancel_token: None,
            hang,
            get_info_values,
        }
    }

    fn dispatch(&mut self, mut request: Request) -> Dispatch {
        let request_id = request.request_id;

        if request.protocol_version != PROTOCOL_VERSION {
            return Dispatch::exit_after(operation(
                request_id,
                false,
                "08001",
                "unsupported protocol version",
                0,
                None,
            ));
        }

        let Some(body) = request.body.take() else {
            return Dispatch::exit_after(operation(
                request_id,
                false,
                "08001",
                "request had no body",
                0,
                None,
            ));
        };

        // A conformance run can require the host's page bounds so a missing
        // `max_rows`/`max_bytes` fails the test instead of silently passing.
        if let Some(message) = page_bounds_violation(&body) {
            return Dispatch::new(operation(request_id, false, "HY000", message, 0, None));
        }

        // Take the mutable state out so the shared match can keep using the
        // same local names.
        let mode = self.mode.clone();
        let mut session = std::mem::replace(&mut self.session, Session::new());
        let mut env_live = self.env_live;
        let mut held_connect = self.held_connect;
        let mut held_operation = self.held_operation;

        if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
            drop(
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(report)
                    .and_then(|mut file| writeln!(file, "request {}", request_name(&body))),
            );
        }

        // A function the mock advertises as unimplemented answers its mapped
        // request with SQL_ERROR/HYC00 before the normal handling (ADR 0015).
        let declared_functions = env_list("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS");
        if !declared_functions.is_empty()
            && let Some(reply) = unimplemented_reply(request_id, &body, &declared_functions)
        {
            self.session = session;
            self.env_live = env_live;
            self.held_connect = held_connect;
            self.held_operation = held_operation;
            return Dispatch::new(reply);
        }

        if env_live && !matches!(&body, request::Body::AllocConnect(_)) {
            // `hang` holds every post-handshake request except `alloc_connect`
            // (the host must be able to set a connection attribute before
            // `connect`) and `free_env` (served so the host's shutdown can reap
            // the process). `hang-<operation>` holds only that operation, so a
            // test can reach a catalog or statement call before it stalls.
            let hang_here = if mode == "hang" {
                !matches!(
                    &body,
                    request::Body::AllocConnect(_)
                        | request::Body::SetEnvAttr(_)
                        | request::Body::FreeEnv(_)
                )
            } else {
                // The mode names use hyphens (`hang-get-tables`); the request
                // names use underscores.
                mode.strip_prefix("hang-")
                    .is_some_and(|operation| operation.replace('-', "_") == request_name(&body))
            };
            if hang_here {
                hold(self.hang);
            } else if is_async_hold_mode(&mode) {
                // Hold an async-capable operation until the release file
                // appears or the bounded fallback elapses, observing the
                // call's cancellation token so a cancelled hold frees the
                // session promptly.
                let operation = request_name(&body);
                if async_hold_matches(&mode, operation) {
                    held_operation = Some(request_id);
                    report_line(&async_hold_entered_line(operation));
                    let release_path =
                        env_var("MOCK_SIDECAR_ASYNC_RELEASE").map(std::path::PathBuf::from);
                    let configured_delay = env_var("MOCK_SIDECAR_ASYNC_DELAY_MS");
                    let delay = async_hold_delay(configured_delay.as_deref());
                    let cancelled = || {
                        self.cancel_token
                            .as_ref()
                            .is_some_and(CancelToken::is_cancelled)
                    };
                    wait_async_hold(release_path.as_deref(), delay, ASYNC_HOLD_CAP, &cancelled);
                    report_line(&async_hold_released_line(operation));
                }
            } else if let Some(operation) = mode.strip_prefix("cancel-") {
                // Hold the named operation so its cancel can arrive while it is
                // in flight. The server SDK acknowledges the cancel and answers
                // the held call with HY008; the mock only keeps it running.
                if operation.replace('-', "_") == request_name(&body) {
                    held_operation = Some(request_id);
                    hold(HangMode::Cancel);
                }
            }
        }
        if mode == "slow" {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }

        // A token rejected after connect fails the next data operation. The
        // refresh modes reject a bounded number of operations so a correct host
        // retries once and succeeds.
        let data_operation = matches!(
            &body,
            request::Body::ExecDirect(_)
                | request::Body::Execute(_)
                | request::Body::Prepare(_)
                | request::Body::Fetch(_)
        );
        let rejection = if !data_operation {
            None
        } else if is_refresh_mode(&mode) {
            if session.reject_remaining > 0 {
                session.reject_remaining -= 1;
                Some(late_rejection())
            } else {
                None
            }
        } else if mode == "auth-reject-no-refresh" {
            Some(late_rejection())
        } else {
            session.late_reject.take()
        };
        if let Some((state, message)) = rejection {
            self.session = session;
            self.env_live = env_live;
            self.held_connect = held_connect;
            return Dispatch::new(operation(request_id, false, &state, &message, 0, None));
        }

        let mut free_env = false;
        let mut die_after = false;
        let mut die_now = false;
        let mut skip_reply = false;
        let mut reply = match body {
            request::Body::Hello(hello_request) => {
                session.host_supports_parameter_arrays = hello_request.supports_parameter_arrays;
                session.host_supports_transactions = hello_request.supports_transactions;
                let version = if mode == "bad-version" {
                    PROTOCOL_VERSION + 1
                } else {
                    PROTOCOL_VERSION
                };
                let advertise_get_info =
                    hello_request.supports_get_info_advertisement && get_info_advertised();
                let (mut supports_auth_material, supports_auth_config) = auth_bits(&mode);
                // Every material-advertising auth mode advertises certificate
                // support unless a test withholds it (the same rule as the
                // integrated bit). The bit-without-material switch proves the
                // certificate bit alone changes nothing.
                let mut supports_certificate_auth = supports_auth_material
                    && is_auth_mode(&mode)
                    && !env_flag("MOCK_SIDECAR_AUTH_WITHHOLD_CERTIFICATE_BIT");
                if env_flag("MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL") {
                    supports_auth_material = false;
                    supports_certificate_auth = true;
                }
                let supports_integrated_auth = supports_auth_material
                    && is_auth_mode(&mode)
                    && !env_flag("MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT");
                response(
                    request_id,
                    response::Body::Hello(HelloResponse {
                        version,
                        implementation: "mock-sidecar".to_owned(),
                        // Cancel is advertised by default in every mode; the
                        // server SDK overwrites this field from
                        // `ServerConfig.advertise_cancel`, which
                        // `MOCK_SIDECAR_WITHHOLD_CANCEL` maps to `false`.
                        supports_cancel: !env_flag("MOCK_SIDECAR_WITHHOLD_CANCEL"),
                        supports_auth_material,
                        supports_auth_config,
                        supports_integrated_auth,
                        supports_certificate_auth,
                        // `no-static-cursor` omits the capability so the
                        // unsupported path is testable.
                        supports_static_cursor: mode != "no-static-cursor",
                        // Bookmarks ride on the static snapshot; both
                        // `no-static-cursor` and `no-bookmarks` omit them.
                        supports_bookmarks: mode != "no-static-cursor" && mode != "no-bookmarks",
                        supports_auth_refresh: is_refresh_mode(&mode),
                        // `no-output-parameters` omits the capability so the
                        // unsupported write-back path is testable.
                        supports_output_parameters: mode != "no-output-parameters",
                        // Both `set-pos` and `bulk` mutate the static snapshot;
                        // `bulk` can withhold set-pos to test the read-only
                        // effective-bulk-write path (ADR 0040).
                        supports_set_pos: mode == "set-pos"
                            || (mode == "bulk" && !env_flag("MOCK_SIDECAR_BULK_NO_SET_POS")),
                        supports_bulk_operations: mode == "bulk",
                        // Advertised by default; `MOCK_SIDECAR_BROWSE_CONNECT=0`
                        // withholds it so the HYC00 gate stays testable.
                        supports_browse_connect: handlers::browse::browse_connect_advertised(),
                        // Advertised only when a fixture variable opts in.
                        supports_enumeration: enumeration_advertised(),
                        supports_wide_decimal: wide_decimal_advertised(),
                        // Only the `raw-sql` mode opts out of host
                        // normalization (ADR 0022 §4).
                        supports_raw_sql: raw_sql_advertised(&mode),
                        // Advertised by default; `MOCK_SIDECAR_TYPE_INFO=0`
                        // withholds it so the host-local fallback stays
                        // testable (ADR 0026).
                        supports_type_info: type_info_advertised(),
                        // Advertised by default; `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1`
                        // withholds it so the host fallback stays testable
                        // (ADR 0027).
                        supports_txn_capable: txn_capable_advertised(),
                        // Transaction execution is advertised only when the
                        // fixture mode is on and the host advertised the
                        // request bit (ADR 0036).
                        supports_transactions: transactions_mode()
                            && hello_request.supports_transactions,
                        // Advertised by default with an empty list; the
                        // request bit and the withhold switch gate the list
                        // (ADR 0028).
                        supports_get_info_advertisement: advertise_get_info,
                        get_info_values: if advertise_get_info {
                            self.get_info_values.clone()
                        } else {
                            Vec::new()
                        },
                        // Advertised by default; `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`
                        // withholds it so the host's HYC00 gate stays testable
                        // (ADR 0029).
                        supports_parameter_arrays: parameter_arrays_advertised(),
                        // Advertised by default; `MOCK_SIDECAR_WITHHOLD_USER_NAME=1`
                        // withholds it so the host fallback stays testable
                        // (ADR 0037).
                        supports_user_name: user_name_advertised(),
                        // Advertised only when a test opts in (ADR 0015).
                        unimplemented_functions: env_list("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS"),
                    }),
                )
            }
            request::Body::AllocEnv(_) => {
                if mode == "alloc-env-fail" {
                    operation(
                        request_id,
                        false,
                        "HY001",
                        "mock alloc_env failure",
                        0,
                        None,
                    )
                } else {
                    if mode == "die-after-env" {
                        die_after = true;
                    }
                    env_live = true;
                    operation(request_id, true, "", "", 0, None)
                }
            }
            request::Body::FreeEnv(_) => {
                free_env = true;
                operation(request_id, true, "", "", 0, None)
            }
            request::Body::SetEnvAttr(attribute) => {
                if attribute.attribute != SQL_ATTR_ODBC_VERSION {
                    operation(
                        request_id,
                        false,
                        "HY092",
                        "unsupported environment attribute",
                        0,
                        None,
                    )
                } else if attribute.value != 2 && attribute.value != 3 {
                    operation(
                        request_id,
                        false,
                        "HY024",
                        "invalid SQL_ATTR_ODBC_VERSION value",
                        0,
                        None,
                    )
                } else {
                    session.odbc_version = attribute.value as i32;
                    operation(request_id, true, "", "", 0, None)
                }
            }
            request::Body::AllocConnect(_) => {
                let connection_id = session.next_connection_id;
                session.next_connection_id += 1;
                session.connections.insert(connection_id, false);
                session
                    .connection_attributes
                    .insert(connection_id, ConnectionAttributeStore::default());
                operation(request_id, true, "", "", connection_id, None)
            }
            request::Body::AuthConfig(auth_config) => {
                record_connection_string("auth_config", &auth_config.connection_string);
                if mode == "auth-config-hang" {
                    // The pipe's deadline kills the process; a gRPC session is
                    // kept, so bound the hold and answer the abandoned call.
                    hold(self.hang);
                    response(
                        request_id,
                        response::Body::AuthConfig(auth_config_reply(&mode)),
                    )
                } else if mode == "auth-config-malformed" {
                    unexpected_body(request_id)
                } else {
                    response(
                        request_id,
                        response::Body::AuthConfig(auth_config_reply(&mode)),
                    )
                }
            }
            request::Body::RefreshAuth(refresh) => {
                if mode == "auth-refresh-malformed" {
                    unexpected_body(request_id)
                } else {
                    response(
                        request_id,
                        response::Body::RefreshAuth(refresh_reply(
                            &mode, &refresh, &session, self.hang,
                        )),
                    )
                }
            }
            request::Body::Connect(connect) => {
                record_connection_string("connect", &connect.connection_string);
                if mode == "cancel-hang" {
                    // Hold one connect without replying so the read loop stays
                    // free to take its cancel. A second connect is an
                    // in-flight conflict, not something to queue. The host
                    // serializes data requests, so this branch is defensive:
                    // only a direct-frame client can reach it.
                    if held_connect.is_some() {
                        operation(
                            request_id,
                            false,
                            "HY010",
                            "a data operation is already in flight",
                            connect.connection_id,
                            None,
                        )
                    } else {
                        held_connect = Some((request_id, connect.connection_id));
                        skip_reply = true;
                        operation(request_id, true, "", "", connect.connection_id, None)
                    }
                } else {
                    if mode == "die-after-connect" {
                        die_after = true;
                    }
                    if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                        // Never record a password or token, whatever the mode.
                        let logged = redact_connection_string(&connect.connection_string);
                        drop(
                            std::fs::OpenOptions::new()
                                .create(true)
                                .append(true)
                                .open(report)
                                .and_then(|mut file| writeln!(file, "{logged}")),
                        );
                    }

                    // Every mode validates and records received material. In
                    // auth modes it is authoritative (ADR 0009 decision 3);
                    // the default and other non-auth modes keep their existing
                    // connect behavior after recording it.
                    if let Some(material) = &connect.auth {
                        match validate_auth(material) {
                            Err(message) => operation(
                                request_id,
                                false,
                                "HY000",
                                &message,
                                connect.connection_id,
                                None,
                            ),
                            Ok(kind) => {
                                record_auth(material);
                                if is_auth_mode(&mode) && mode != "auth-none" {
                                    let reject = env_var("MOCK_SIDECAR_AUTH_REJECT_FAMILY")
                                        .unwrap_or_else(|| "*".to_owned());
                                    let outcome = match kind {
                                        "integrated" => integrated_outcome(),
                                        "certificate" => certificate_outcome(),
                                        _ => String::new(),
                                    };
                                    if mode == "auth-reject"
                                        && (reject == "*" || reject.eq_ignore_ascii_case(kind))
                                    {
                                        operation(
                                            request_id,
                                            false,
                                            "28000",
                                            "the sidecar rejected the authentication material",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate"
                                        && certificate_load_failure(&outcome)
                                    {
                                        // A store/file the sidecar cannot load is
                                        // a configuration defect (ADR 0011 §6).
                                        operation(
                                            request_id,
                                            false,
                                            "IM001",
                                            "the sidecar could not load the client certificate",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate" && outcome == "malformed" {
                                        // A well-formed failure with no SQLSTATE:
                                        // the host maps it to HY000, the documented
                                        // state for a malformed certificate reply.
                                        operation(
                                            request_id,
                                            false,
                                            "",
                                            "malformed certificate reply",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate" && outcome == "reject_28000" {
                                        operation(
                                            request_id,
                                            false,
                                            "28000",
                                            "the data source rejected the certificate principal",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate" && outcome == "handshake_08001"
                                    {
                                        operation(
                                            request_id,
                                            false,
                                            "08001",
                                            "the data source rejected the client certificate",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate" && outcome == "hold" {
                                        if held_connect.is_none() {
                                            held_connect =
                                                Some((request_id, connect.connection_id));
                                            skip_reply = true;
                                        }
                                        operation(
                                            request_id,
                                            true,
                                            "",
                                            "",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "integrated" && outcome == "prompt_cancel" {
                                        // The user cancelled the scripted credential
                                        // prompt; the host maps NO_DATA to SQL_NO_DATA.
                                        operation_with_status(
                                            request_id,
                                            OperationStatus::NoData,
                                            "",
                                            "",
                                            connect.connection_id,
                                            None,
                                            None,
                                        )
                                    } else if kind == "integrated" && outcome == "cannot_prompt" {
                                        operation(
                                            request_id,
                                            false,
                                            "HY000",
                                            "the sidecar cannot display the allowed credential prompt",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "integrated" && outcome == "malformed" {
                                        // A well-formed failure with no SQLSTATE:
                                        // the host maps it to HY000, the documented
                                        // state for a malformed integrated reply.
                                        operation(
                                            request_id,
                                            false,
                                            "",
                                            "malformed integrated reply",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "integrated" && outcome == "hold" {
                                        if held_connect.is_none() {
                                            held_connect =
                                                Some((request_id, connect.connection_id));
                                            skip_reply = true;
                                        }
                                        operation(
                                            request_id,
                                            true,
                                            "",
                                            "",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if let Some(connected) =
                                        session.connections.get_mut(&connect.connection_id)
                                    {
                                        *connected = true;
                                        if kind == "integrated" {
                                            // The mock owns the scripted identity exchange;
                                            // the host never sends or sees this fixture.
                                            report_line(
                                                "integrated identity flex-test-integrated-identity",
                                            );
                                        }
                                        if kind == "certificate" {
                                            // The mock owns the scripted certificate
                                            // application; the host sends no identity.
                                            report_line(
                                                "certificate identity flex-test-certificate-identity",
                                            );
                                        }
                                        if is_refresh_mode(&mode) {
                                            session.reject_remaining =
                                                env_var("MOCK_SIDECAR_AUTH_REJECT_COUNT")
                                                    .and_then(|value| value.parse().ok())
                                                    .unwrap_or(1);
                                        }
                                        if let Some(state) =
                                            env_var("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE")
                                        {
                                            let message = env_var("MOCK_SIDECAR_MESSAGE")
                                                .unwrap_or_else(|| {
                                                    "the data source rejected the token".to_owned()
                                                });
                                            session.late_reject = Some((state, message));
                                        }
                                        operation(
                                            request_id,
                                            true,
                                            "",
                                            "",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else {
                                        operation(
                                            request_id,
                                            false,
                                            "HY000",
                                            "unknown connection id",
                                            connect.connection_id,
                                            None,
                                        )
                                    }
                                } else {
                                    legacy_connect(request_id, &connect, &mode, &mut session)
                                }
                            }
                        }
                    } else {
                        legacy_connect(request_id, &connect, &mode, &mut session)
                    }
                }
            }
            request::Body::BrowseConnect(browse) => {
                record_connection_string("browse_connect", &browse.in_connection_string);
                if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                    let logged = redact_connection_string(&browse.in_connection_string);
                    drop(
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(report)
                            .and_then(|mut file| writeln!(file, "{logged}")),
                    );
                }
                if mode == "browse-wrong-body" {
                    unexpected_body(request_id)
                } else if mode == "browse-die" {
                    die_now = true;
                    unexpected_body(request_id)
                } else {
                    handlers::browse::browse_connect_reply(
                        request_id,
                        browse.connection_id,
                        &browse.in_connection_string,
                        &mode,
                        &session.connections,
                        &mut session.browse,
                    )
                }
            }
            request::Body::Disconnect(disconnect) => {
                if mode == "disconnect-wrong-body" {
                    unexpected_body(request_id)
                } else if mode == "disconnect-fail" || mode == "disconnect-and-free-connect-fail" {
                    // A sidecar failure reply: the host still tears the
                    // connection down locally and reports 01002.
                    operation(
                        request_id,
                        false,
                        "HY000",
                        "mock disconnect failure",
                        disconnect.connection_id,
                        None,
                    )
                } else {
                    match session.connections.get(&disconnect.connection_id).copied() {
                        Some(_) => {
                            // In transaction mode an incomplete transaction
                            // with autocommit OFF keeps the connection and its
                            // attribute store intact (ADR 0036). The
                            // `hang-disconnect` fixture is a slow normal
                            // disconnect: it holds the reply and then applies
                            // this same contract.
                            let incomplete = session.transactions_active()
                                && session
                                    .connection_attributes
                                    .get(&disconnect.connection_id)
                                    .is_some_and(
                                        ConnectionAttributeStore::in_incomplete_transaction,
                                    );
                            if incomplete {
                                operation(
                                    request_id,
                                    false,
                                    "25000",
                                    "An incomplete transaction is active",
                                    disconnect.connection_id,
                                    None,
                                )
                            } else {
                                session.connections.insert(disconnect.connection_id, false);
                                session.browse.remove(&disconnect.connection_id);
                                session.clear_prepared_connection(disconnect.connection_id);
                                session.clear_direct_executed_connection(disconnect.connection_id);
                                session.clear_batch_results_connection(disconnect.connection_id);
                                session.clear_catalog_cursors_connection(disconnect.connection_id);
                                session.clear_static_snapshots_connection(disconnect.connection_id);
                                session.clear_active_connection(disconnect.connection_id);
                                session.clear_statement_attributes_connection(
                                    disconnect.connection_id,
                                );
                                if let Some(store) = session
                                    .connection_attributes
                                    .get_mut(&disconnect.connection_id)
                                {
                                    store.reset_transaction();
                                }
                                operation(request_id, true, "", "", disconnect.connection_id, None)
                            }
                        }
                        None => operation(
                            request_id,
                            false,
                            "08003",
                            "connection not open",
                            disconnect.connection_id,
                            None,
                        ),
                    }
                }
            }
            request::Body::FreeConnect(free) => {
                session.connections.remove(&free.connection_id);
                session.browse.remove(&free.connection_id);
                session
                    .pending_fetch
                    .retain(|(connection_id, _), _| *connection_id != free.connection_id);
                session.clear_prepared_connection(free.connection_id);
                session.clear_direct_executed_connection(free.connection_id);
                session.clear_batch_results_connection(free.connection_id);
                session.clear_catalog_cursors_connection(free.connection_id);
                session.clear_static_snapshots_connection(free.connection_id);
                session.clear_active_connection(free.connection_id);
                session.clear_statement_attributes_connection(free.connection_id);
                session.clear_connection_attributes(free.connection_id);
                if mode == "free-connect-fail" || mode == "disconnect-and-free-connect-fail" {
                    // A failed notification-only release: the host frees the
                    // DBC locally and leaves the environment usable.
                    operation(
                        request_id,
                        false,
                        "HY000",
                        "mock free_connect failure",
                        free.connection_id,
                        None,
                    )
                } else {
                    operation(request_id, true, "", "", free.connection_id, None)
                }
            }
            request::Body::GetInfo(get_info) => {
                let txn_default = if session.transactions_active() { 1 } else { 0 };
                match session.connections.get(&get_info.connection_id) {
                    Some(true) if get_info.info_type == 46 && txn_capable_configured() => {
                        txn_capable_reply(request_id, txn_default)
                    }
                    Some(true) if get_info.info_type == 47 && user_name_configured() => {
                        user_name_reply(request_id)
                    }
                    Some(true) if mode == "get-info-fail" => {
                        info_failure(request_id, "HY000", "mock get_info failure")
                    }
                    Some(true) if mode == "get-info-malformed" => info_malformed(request_id),
                    Some(true) => match get_info.info_type {
                        // Mirror the captured backend identity.
                        17 => info_text(request_id, "Microsoft SQL Server"),
                        18 => info_text(request_id, "16.00.4245"),
                        46 => txn_capable_reply(request_id, txn_default),
                        47 => user_name_reply(request_id),
                        _ => info_failure(request_id, "HYC00", "unsupported information type"),
                    },
                    _ => info_failure(request_id, "08003", "connection not open"),
                }
            }
            request::Body::GetTypeInfo(type_info) => {
                match session.connections.get(&type_info.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        type_info.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        type_info.connection_id,
                        None,
                    ),
                    Some(true) if mode == "type-info-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_type_info failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            type_info.connection_id,
                            None,
                        )
                    }
                    Some(true) if mode == "type-info-no-result" => {
                        catalog_no_result(request_id, type_info.connection_id, false)
                    }
                    Some(true) if mode == "type-info-no-page" => {
                        catalog_no_page(request_id, type_info.connection_id, type_info_result())
                    }
                    Some(true) if mode == "type-info-malformed-page" => {
                        type_info_malformed_reply(request_id, type_info.connection_id)
                    }
                    Some(true) if mode == "type-info-malformed-static-page" => {
                        type_info_malformed_static_reply(request_id, type_info.connection_id)
                    }
                    Some(true) if mode == "type-info-wrong-body" => unexpected_body(request_id),
                    Some(true)
                        if session.is_busy(type_info.connection_id, type_info.statement_id) =>
                    {
                        busy_operation(request_id, type_info.connection_id)
                    }
                    Some(true) => {
                        let distinct = mode == "type-info-distinct";
                        // `type-info-static` uses the same static/bookmark
                        // catalog cursor as the default; the mode name records
                        // the test's intent.
                        let extra_column = mode == "type-info-extra-column";
                        match filtered_type_info(
                            type_info.data_type,
                            session.odbc_version,
                            distinct,
                        ) {
                            Err(()) => operation(
                                request_id,
                                false,
                                "HY004",
                                "Invalid SQL data type",
                                type_info.connection_id,
                                None,
                            ),
                            Ok(mut rows) => {
                                let mut result = type_info_result();
                                if extra_column {
                                    // ADR 0026 decision 3: a driver may add
                                    // columns beyond column 19; the host passes
                                    // them through verbatim.
                                    result.columns.push(Column {
                                        name: "USERTYPE".to_owned(),
                                        type_code: SQL_INTEGER,
                                        column_size: 10,
                                        decimal_digits: 0,
                                        nullable: true,
                                        nullability: known_nullability(true),
                                        detail: None,
                                    });
                                    for row in &mut rows {
                                        row.cells.push(integer_cell(7));
                                    }
                                }
                                // A valid success replaces the statement's
                                // query state; a rejected request above leaves
                                // it unchanged.
                                let key = (type_info.connection_id, type_info.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(type_info.max_rows, type_info.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(type_info.connection_id, type_info.statement_id);
                                if mode == "type-info-warn" {
                                    operation_with_status(
                                        request_id,
                                        OperationStatus::SuccessWithInfo,
                                        "01000",
                                        "mock get_type_info warning",
                                        type_info.connection_id,
                                        Some(result),
                                        Some(page),
                                    )
                                } else {
                                    result_operation(
                                        request_id,
                                        type_info.connection_id,
                                        result,
                                        page,
                                    )
                                }
                            }
                        }
                    }
                }
            }
            request::Body::GetTables(tables) => {
                match session.connections.get(&tables.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        tables.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        tables.connection_id,
                        None,
                    ),
                    Some(true) if mode == "tables-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_tables failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            tables.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if mode == "tables-no-result" || mode == "tables-no-result-with-info" =>
                    {
                        catalog_no_result(
                            request_id,
                            tables.connection_id,
                            mode == "tables-no-result-with-info",
                        )
                    }
                    Some(true) if mode == "tables-no-page" => {
                        catalog_no_page(request_id, tables.connection_id, tables_result())
                    }
                    Some(true) if session.is_busy(tables.connection_id, tables.statement_id) => {
                        busy_operation(request_id, tables.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session
                            .effective_metadata_id(tables.connection_id, tables.statement_id);
                        match filtered_tables_mode(
                            &tables.catalog,
                            &tables.schema,
                            &tables.table,
                            &tables.table_type,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                tables.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (tables.connection_id, tables.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page = cursor.take_page(tables.max_rows, tables.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(tables.connection_id, tables.statement_id);
                                result_operation(
                                    request_id,
                                    tables.connection_id,
                                    tables_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetColumns(columns) => {
                match session.connections.get(&columns.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        columns.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        columns.connection_id,
                        None,
                    ),
                    Some(true) if mode == "columns-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_columns failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            columns.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if mode == "columns-no-result" || mode == "columns-no-result-with-info" =>
                    {
                        catalog_no_result(
                            request_id,
                            columns.connection_id,
                            mode == "columns-no-result-with-info",
                        )
                    }
                    Some(true) if mode == "columns-no-page" => {
                        catalog_no_page(request_id, columns.connection_id, columns_result())
                    }
                    Some(true) if session.is_busy(columns.connection_id, columns.statement_id) => {
                        busy_operation(request_id, columns.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session
                            .effective_metadata_id(columns.connection_id, columns.statement_id);
                        match filtered_columns_mode(
                            &columns.catalog,
                            &columns.schema,
                            &columns.table,
                            &columns.column,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                columns.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query and
                                // table-catalog state.
                                let key = (columns.connection_id, columns.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let rows = if mode == "columns-batches" {
                                    batched_columns(rows)
                                } else {
                                    rows
                                };
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page = cursor.take_page(columns.max_rows, columns.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(columns.connection_id, columns.statement_id);
                                result_operation(
                                    request_id,
                                    columns.connection_id,
                                    columns_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetPrimaryKeys(primary_keys) => {
                match session.connections.get(&primary_keys.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        primary_keys.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        primary_keys.connection_id,
                        None,
                    ),
                    Some(true) if mode == "primary-keys-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_primary_keys failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            primary_keys.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session
                            .is_busy(primary_keys.connection_id, primary_keys.statement_id) =>
                    {
                        busy_operation(request_id, primary_keys.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            primary_keys.connection_id,
                            primary_keys.statement_id,
                        );
                        match filtered_primary_keys_mode(
                            &primary_keys.catalog,
                            &primary_keys.schema,
                            &primary_keys.table,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                primary_keys.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (primary_keys.connection_id, primary_keys.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(primary_keys.max_rows, primary_keys.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(
                                    primary_keys.connection_id,
                                    primary_keys.statement_id,
                                );
                                result_operation(
                                    request_id,
                                    primary_keys.connection_id,
                                    primary_keys_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetForeignKeys(foreign_keys) => {
                match session.connections.get(&foreign_keys.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        foreign_keys.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        foreign_keys.connection_id,
                        None,
                    ),
                    Some(true) if mode == "foreign-keys-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_foreign_keys failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            foreign_keys.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session
                            .is_busy(foreign_keys.connection_id, foreign_keys.statement_id) =>
                    {
                        busy_operation(request_id, foreign_keys.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            foreign_keys.connection_id,
                            foreign_keys.statement_id,
                        );
                        match filtered_foreign_keys_mode(
                            &foreign_keys.pk_catalog,
                            &foreign_keys.pk_schema,
                            &foreign_keys.pk_table,
                            &foreign_keys.fk_catalog,
                            &foreign_keys.fk_schema,
                            &foreign_keys.fk_table,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                foreign_keys.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (foreign_keys.connection_id, foreign_keys.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(foreign_keys.max_rows, foreign_keys.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(
                                    foreign_keys.connection_id,
                                    foreign_keys.statement_id,
                                );
                                result_operation(
                                    request_id,
                                    foreign_keys.connection_id,
                                    foreign_keys_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetStatistics(statistics) => {
                match session.connections.get(&statistics.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        statistics.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        statistics.connection_id,
                        None,
                    ),
                    Some(true) if mode == "statistics-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_statistics failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            statistics.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session.is_busy(statistics.connection_id, statistics.statement_id) =>
                    {
                        busy_operation(request_id, statistics.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            statistics.connection_id,
                            statistics.statement_id,
                        );
                        match filtered_statistics_mode(
                            &statistics.catalog,
                            &statistics.schema,
                            &statistics.table,
                            statistics.unique,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                statistics.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (statistics.connection_id, statistics.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(statistics.max_rows, statistics.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(statistics.connection_id, statistics.statement_id);
                                result_operation(
                                    request_id,
                                    statistics.connection_id,
                                    statistics_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetSpecialColumns(columns) => {
                match session.connections.get(&columns.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        columns.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        columns.connection_id,
                        None,
                    ),
                    Some(true) if mode == "special-columns-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_special_columns failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            columns.connection_id,
                            None,
                        )
                    }
                    Some(true) if session.is_busy(columns.connection_id, columns.statement_id) => {
                        busy_operation(request_id, columns.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session
                            .effective_metadata_id(columns.connection_id, columns.statement_id);
                        match filtered_special_columns_mode(
                            &columns.catalog,
                            &columns.schema,
                            &columns.table,
                            columns.identifier_type,
                            columns.scope,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                columns.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (columns.connection_id, columns.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page = cursor.take_page(columns.max_rows, columns.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(columns.connection_id, columns.statement_id);
                                result_operation(
                                    request_id,
                                    columns.connection_id,
                                    special_columns_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetProcedures(procedures) => {
                match session.connections.get(&procedures.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        procedures.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        procedures.connection_id,
                        None,
                    ),
                    Some(true) if mode == "procedures-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_procedures failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            procedures.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session.is_busy(procedures.connection_id, procedures.statement_id) =>
                    {
                        busy_operation(request_id, procedures.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            procedures.connection_id,
                            procedures.statement_id,
                        );
                        match filtered_procedures_mode(
                            &procedures.catalog,
                            &procedures.schema,
                            &procedures.proc,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                procedures.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (procedures.connection_id, procedures.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(procedures.max_rows, procedures.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(procedures.connection_id, procedures.statement_id);
                                result_operation(
                                    request_id,
                                    procedures.connection_id,
                                    procedures_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetTablePrivileges(privileges) => {
                match session.connections.get(&privileges.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        privileges.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        privileges.connection_id,
                        None,
                    ),
                    Some(true) if mode == "table-privileges-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_table_privileges failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            privileges.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session.is_busy(privileges.connection_id, privileges.statement_id) =>
                    {
                        busy_operation(request_id, privileges.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            privileges.connection_id,
                            privileges.statement_id,
                        );
                        match filtered_table_privileges_mode(
                            &privileges.catalog,
                            &privileges.schema,
                            &privileges.table,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                privileges.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (privileges.connection_id, privileges.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(privileges.max_rows, privileges.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(privileges.connection_id, privileges.statement_id);
                                result_operation(
                                    request_id,
                                    privileges.connection_id,
                                    table_privileges_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetColumnPrivileges(privileges) => {
                match session.connections.get(&privileges.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        privileges.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        privileges.connection_id,
                        None,
                    ),
                    Some(true) if mode == "column-privileges-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_column_privileges failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            privileges.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session.is_busy(privileges.connection_id, privileges.statement_id) =>
                    {
                        busy_operation(request_id, privileges.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            privileges.connection_id,
                            privileges.statement_id,
                        );
                        match filtered_column_privileges_mode(
                            &privileges.catalog,
                            &privileges.schema,
                            &privileges.table,
                            &privileges.column,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                privileges.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (privileges.connection_id, privileges.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(privileges.max_rows, privileges.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(privileges.connection_id, privileges.statement_id);
                                result_operation(
                                    request_id,
                                    privileges.connection_id,
                                    column_privileges_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetProcedureColumns(columns) => {
                match session.connections.get(&columns.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        columns.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        columns.connection_id,
                        None,
                    ),
                    Some(true) if mode == "procedure-columns-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_procedure_columns failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            columns.connection_id,
                            None,
                        )
                    }
                    Some(true) if session.is_busy(columns.connection_id, columns.statement_id) => {
                        busy_operation(request_id, columns.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session
                            .effective_metadata_id(columns.connection_id, columns.statement_id);
                        match filtered_procedure_columns_mode(
                            &columns.catalog,
                            &columns.schema,
                            &columns.proc,
                            &columns.column,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                columns.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (columns.connection_id, columns.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page = cursor.take_page(columns.max_rows, columns.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(columns.connection_id, columns.statement_id);
                                result_operation(
                                    request_id,
                                    columns.connection_id,
                                    procedure_columns_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::ExecDirect(exec) => match session.connections.get(&exec.connection_id) {
                None => operation(
                    request_id,
                    false,
                    "HY000",
                    "unknown connection id",
                    exec.connection_id,
                    None,
                ),
                Some(false) => operation(
                    request_id,
                    false,
                    "08003",
                    "connection not open",
                    exec.connection_id,
                    None,
                ),
                Some(true) if mode == "exec-direct-wrong-body" => unexpected_body(request_id),
                Some(true) => {
                    let reply = if let Some(reply) = parameter_array_response(
                        &mut session,
                        request_id,
                        exec.connection_id,
                        exec.statement_id,
                        &exec.query,
                        &exec.parameters,
                        MAX_MESSAGE_SIZE,
                        true,
                    ) {
                        let pre_execution = matches!(
                            reply.body.as_ref(),
                            Some(response::Body::Operation(operation))
                                if !operation.success && operation.parameter_rows.is_empty()
                        );
                        if !pre_execution {
                            session
                                .prepared
                                .remove(&(exec.connection_id, exec.statement_id));
                            session
                                .direct_executed
                                .remove(&(exec.connection_id, exec.statement_id));
                        }
                        if matches!(
                            reply.body.as_ref(),
                            Some(response::Body::Operation(operation)) if operation.success
                        ) {
                            session.direct_executed.insert(
                                (exec.connection_id, exec.statement_id),
                                exec.query.clone(),
                            );
                        }
                        reply
                    } else {
                        match substitute_parameters(&exec.query, &exec.parameters) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                &message,
                                exec.connection_id,
                                None,
                            ),
                            Ok(query) => {
                                // A new direct execution replaces the statement's
                                // prepared and retained text; only a successful reply
                                // retains the original query (before substitution).
                                session
                                    .prepared
                                    .remove(&(exec.connection_id, exec.statement_id));
                                session
                                    .direct_executed
                                    .remove(&(exec.connection_id, exec.statement_id));
                                session.clear_batch_results(exec.connection_id, exec.statement_id);
                                let reply = exec_direct_response(
                                    &mut session,
                                    request_id,
                                    &exec,
                                    &query,
                                    &mode,
                                );
                                let reply =
                                    attach_output_parameters(reply, &exec.query, &exec.parameters);
                                let reply = attach_malformed_non_array_rows(reply);
                                if matches!(
                                    reply.body.as_ref(),
                                    Some(response::Body::Operation(operation)) if operation.success
                                ) {
                                    session.direct_executed.insert(
                                        (exec.connection_id, exec.statement_id),
                                        exec.query.clone(),
                                    );
                                }
                                reply
                            }
                        }
                    };
                    session.note_execution(exec.connection_id, &reply);
                    reply
                }
            },
            request::Body::Prepare(prepare) => {
                match session.connections.get(&prepare.connection_id) {
                    None | Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        prepare.connection_id,
                        None,
                    ),
                    Some(true) if mode == "prepare-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock prepare failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            prepare.connection_id,
                            None,
                        )
                    }
                    Some(true) => {
                        if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                            drop(
                                std::fs::OpenOptions::new()
                                    .create(true)
                                    .append(true)
                                    .open(report)
                                    .and_then(|mut file| {
                                        writeln!(
                                            file,
                                            "prepare {} {} {}",
                                            prepare.connection_id,
                                            prepare.statement_id,
                                            prepare.query
                                        )
                                    }),
                            );
                        }
                        // `bench` returns the same metadata the cache holds; the
                        // null-result control carries none.
                        let result = if mode == "bench-floor" {
                            None
                        } else {
                            known_result(&prepare.query)
                        };
                        session.clear_catalog_cursor(prepare.connection_id, prepare.statement_id);
                        session.clear_batch_results(prepare.connection_id, prepare.statement_id);
                        session
                            .static_snapshots
                            .remove(&(prepare.connection_id, prepare.statement_id));
                        session
                            .prepared
                            .insert((prepare.connection_id, prepare.statement_id), prepare.query);
                        if mode == "die-after-prepare" {
                            die_after = true;
                        }
                        prepared_operation(request_id, prepare.connection_id, result)
                    }
                }
            }
            request::Body::Execute(execute) => {
                match session.connections.get(&execute.connection_id) {
                    None | Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        execute.connection_id,
                        None,
                    ),
                    Some(true) if mode == "execute-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock execute failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            execute.connection_id,
                            None,
                        )
                    }
                    Some(true) if mode == "execute-no-data" => operation_with_status(
                        request_id,
                        OperationStatus::NoData,
                        "",
                        "",
                        execute.connection_id,
                        None,
                        None,
                    ),
                    Some(true) => {
                        let query = session
                            .prepared
                            .get(&(execute.connection_id, execute.statement_id))
                            .cloned();
                        let reply = match query {
                            // The prepared query is kept, so the statement can be
                            // executed again after its cursor is closed.
                            Some(query) => {
                                if let Some(reply) = parameter_array_response(
                                    &mut session,
                                    request_id,
                                    execute.connection_id,
                                    execute.statement_id,
                                    &query,
                                    &execute.parameters,
                                    MAX_MESSAGE_SIZE,
                                    false,
                                ) {
                                    if mode == "die-after-execute" {
                                        die_after = true;
                                    }
                                    reply
                                } else {
                                    match substitute_parameters(&query, &execute.parameters) {
                                        Err((state, message)) => operation(
                                            request_id,
                                            false,
                                            state,
                                            &message,
                                            execute.connection_id,
                                            None,
                                        ),
                                        Ok(query) => {
                                            let reply = execute_prepared(
                                                &mut session,
                                                request_id,
                                                execute.connection_id,
                                                execute.statement_id,
                                                &query,
                                                execute.static_cursor,
                                                execute.row_limit,
                                                execute.max_rows,
                                                execute.max_bytes,
                                                &mode,
                                            );
                                            let reply = attach_output_parameters(
                                                reply,
                                                &query,
                                                &execute.parameters,
                                            );
                                            let reply = attach_malformed_non_array_rows(reply);
                                            if mode == "die-after-execute" {
                                                die_after = true;
                                            }
                                            reply
                                        }
                                    }
                                }
                            }
                            None => operation(
                                request_id,
                                false,
                                "HY010",
                                "statement is not prepared",
                                execute.connection_id,
                                None,
                            ),
                        };
                        session.note_execution(execute.connection_id, &reply);
                        reply
                    }
                }
            }
            request::Body::Fetch(fetch) => match session.connections.get(&fetch.connection_id) {
                None => operation(
                    request_id,
                    false,
                    "HY000",
                    "unknown connection id",
                    fetch.connection_id,
                    None,
                ),
                Some(false) => operation(
                    request_id,
                    false,
                    "08003",
                    "connection not open",
                    fetch.connection_id,
                    None,
                ),
                Some(true) if mode == "bench-floor" => {
                    // The null-result control has no cursor, so a fetch is the
                    // same empty success.
                    operation(request_id, true, "", "", fetch.connection_id, None)
                }
                Some(true) if mode == "fetch-wrong-body" => unexpected_body(request_id),
                Some(true) if mode == "fetch-success-no-page" => {
                    operation(request_id, true, "", "", fetch.connection_id, None)
                }
                Some(true) => {
                    let key = (fetch.connection_id, fetch.statement_id);
                    report_line(&format!(
                        "fetch {} {} start_row={}",
                        fetch.connection_id, fetch.statement_id, fetch.start_row
                    ));
                    if env_var("MOCK_SIDECAR_OVERSIZE_REPLY").as_deref() == Some("1") {
                        // Ignore `max_bytes` and answer with a page over the
                        // 64 MiB transport bound: the host must report one
                        // per-request failure and keep the session usable.
                        return Dispatch::new(operation(
                            request_id,
                            true,
                            "",
                            "",
                            fetch.connection_id,
                            Some(oversize_page()),
                        ));
                    }
                    let page = if let Some(cursor) = session.catalog_cursors.get_mut(&key) {
                        if fetch.bookmark != 0 && fetch.bookmark > cursor.total() {
                            Err("invalid bookmark value")
                        } else {
                            Ok(cursor.take_page_request(
                                fetch.max_rows,
                                fetch.max_bytes,
                                fetch.start_row,
                                fetch.bookmark,
                                fetch.bookmark_offset,
                            ))
                        }
                    } else if let Some(snapshot) = session.static_snapshots.get(&key) {
                        let total = snapshot.rows.len() as u64;
                        if fetch.bookmark != 0 {
                            // A bookmark names a snapshot row; the offset
                            // moves the rowset start relative to it.
                            if fetch.bookmark > total {
                                Err("invalid bookmark value")
                            } else {
                                let target = i64::try_from(fetch.bookmark)
                                    .unwrap_or(i64::MAX)
                                    .saturating_add(fetch.bookmark_offset);
                                Ok(if target < 1 {
                                    Page {
                                        first_row: 0,
                                        row_count: total,
                                        ..Default::default()
                                    }
                                } else if target > total as i64 {
                                    Page {
                                        first_row: target as u64,
                                        row_count: total,
                                        ..Default::default()
                                    }
                                } else {
                                    static_page_from_rows(
                                        &snapshot.rows,
                                        target as u64,
                                        fetch.max_rows,
                                        fetch.max_bytes,
                                    )
                                })
                            }
                        } else {
                            Ok(static_page_from_rows(
                                &snapshot.rows,
                                fetch.start_row,
                                fetch.max_rows,
                                fetch.max_bytes,
                            ))
                        }
                    } else {
                        Ok(take_pending_page(
                            &mut session,
                            key,
                            fetch.max_rows,
                            fetch.max_bytes,
                        ))
                    };
                    match page {
                        Ok(page) => {
                            operation(request_id, true, "", "", fetch.connection_id, Some(page))
                        }
                        Err(message) => operation(
                            request_id,
                            false,
                            "HY111",
                            message,
                            fetch.connection_id,
                            None,
                        ),
                    }
                }
            },
            request::Body::SetPos(set) => {
                if mode == "set-pos" || mode == "bulk" {
                    let (reply, set_pos_die) = set_pos_reply(request_id, &mut session, set);
                    if set_pos_die {
                        die_after = true;
                    }
                    reply
                } else {
                    operation(
                        request_id,
                        false,
                        "HYC00",
                        "SQLSetPos is not supported in this mode",
                        set.connection_id,
                        None,
                    )
                }
            }
            request::Body::Bulk(bulk) => {
                if mode == "bulk" {
                    bulk_reply(request_id, &mut session, bulk)
                } else {
                    operation(
                        request_id,
                        false,
                        "HYC00",
                        "SQLBulkOperations is not supported in this mode",
                        bulk.connection_id,
                        None,
                    )
                }
            }
            request::Body::Enumerate(enumerate) => enumerate_reply(request_id, &enumerate),
            request::Body::DescribeParam(describe) => {
                if mode == "describe-param-malformed" {
                    describe_param_malformed(request_id)
                } else if session.connections.get(&describe.connection_id) != Some(&true) {
                    describe_param_failure(request_id, "08003", "connection not open")
                } else if let Some(query) = session
                    .prepared
                    .get(&(describe.connection_id, describe.statement_id))
                    .or_else(|| {
                        session
                            .direct_executed
                            .get(&(describe.connection_id, describe.statement_id))
                    })
                {
                    // The mock parses markers so the host's SQLDescribeParam
                    // path is exercised without a real data source. The
                    // prepared text wins; otherwise the retained direct
                    // execute text answers while its cursor is live.
                    let count = parameter_marker_count(query) as u32;
                    if describe.parameter_number == 0 || describe.parameter_number > count {
                        describe_param_failure(request_id, "07009", "invalid parameter number")
                    } else {
                        describe_param_success(request_id, describe.parameter_number)
                    }
                } else {
                    describe_param_failure(request_id, "HY010", "statement is not prepared")
                }
            }
            request::Body::EndTran(end_tran) => {
                end_tran_reply(request_id, &mode, &mut session, end_tran)
            }
            request::Body::SetAttribute(set) => {
                set_attribute_reply(request_id, &mode, &mut session, set)
            }
            request::Body::GetAttribute(get) => {
                get_attribute_reply(request_id, &mode, &session, get)
            }
            request::Body::FreeStmt(free) => {
                session
                    .pending_fetch
                    .remove(&(free.connection_id, free.statement_id));
                session.clear_batch_results(free.connection_id, free.statement_id);
                session
                    .catalog_cursors
                    .remove(&(free.connection_id, free.statement_id));
                session
                    .static_snapshots
                    .remove(&(free.connection_id, free.statement_id));
                session
                    .prepared
                    .remove(&(free.connection_id, free.statement_id));
                session
                    .direct_executed
                    .remove(&(free.connection_id, free.statement_id));
                session
                    .statement_attributes
                    .remove(&(free.connection_id, free.statement_id));
                session.deactivate(free.connection_id, free.statement_id);
                if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                    drop(
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(report)
                            .and_then(|mut file| {
                                writeln!(
                                    file,
                                    "free_stmt {} {}",
                                    free.connection_id, free.statement_id
                                )
                            }),
                    );
                }
                if mode == "free-stmt-fail" {
                    operation(
                        request_id,
                        false,
                        "HY000",
                        "mock free_stmt failure",
                        free.connection_id,
                        None,
                    )
                } else {
                    operation(request_id, true, "", "", free.connection_id, None)
                }
            }
            request::Body::FreeCursor(free) => {
                if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                    drop(
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(report)
                            .and_then(|mut file| {
                                writeln!(
                                    file,
                                    "free_cursor {} {}",
                                    free.connection_id, free.statement_id
                                )
                            }),
                    );
                }
                if mode == "free-cursor-fail" {
                    operation(
                        request_id,
                        false,
                        "HY000",
                        "mock free_cursor failure",
                        free.connection_id,
                        None,
                    )
                } else {
                    // A cursor close releases the active-cursor state (the
                    // slot, pending page, catalog cursor, and static snapshot)
                    // but keeps the prepared text, retained direct-execute
                    // text, and statement attributes. It is idempotent.
                    let key = (free.connection_id, free.statement_id);
                    session.pending_fetch.remove(&key);
                    session.catalog_cursors.remove(&key);
                    session.static_snapshots.remove(&key);
                    session.clear_batch_results(free.connection_id, free.statement_id);
                    session.deactivate(free.connection_id, free.statement_id);
                    operation(request_id, true, "", "", free.connection_id, None)
                }
            }
            request::Body::MoreResults(more) => {
                match session.connections.get(&more.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        more.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        more.connection_id,
                        None,
                    ),
                    Some(true) if mode == "more-results-fail" => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock more_results failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            more.connection_id,
                            None,
                        )
                    }
                    Some(true) if mode == "more-results-wrong-body" => unexpected_body(request_id),
                    Some(true) if mode == "more-results-empty" => {
                        operation(request_id, true, "", "", more.connection_id, None)
                    }
                    Some(true) => {
                        let key = (more.connection_id, more.statement_id);
                        report_line(&format!(
                            "more_results {} {}",
                            more.connection_id, more.statement_id
                        ));
                        let item = match session.batch_results.get_mut(&key) {
                            Some(items) if !items.is_empty() => Some(items.remove(0)),
                            _ => None,
                        };
                        match item {
                            None => {
                                // No batch remains (a single-statement execute
                                // or an exhausted batch): NO_DATA. The
                                // statement no longer holds the connection slot.
                                session.batch_results.remove(&key);
                                session.pending_fetch.remove(&key);
                                session.deactivate(more.connection_id, more.statement_id);
                                operation_with_status(
                                    request_id,
                                    OperationStatus::NoData,
                                    "",
                                    "",
                                    more.connection_id,
                                    None,
                                    None,
                                )
                            }
                            Some(BatchResult::Result { result, page }) => {
                                // The next result set replaces the current
                                // cursor and its pending page.
                                session.pending_fetch.remove(&key);
                                if session.batch_results.get(&key).is_some_and(Vec::is_empty) {
                                    session.batch_results.remove(&key);
                                    session.deactivate(more.connection_id, more.statement_id);
                                }
                                result_operation(request_id, more.connection_id, result, page)
                            }
                            Some(BatchResult::Count {
                                affected,
                                unavailable,
                            }) => {
                                session.pending_fetch.remove(&key);
                                if session.batch_results.get(&key).is_some_and(Vec::is_empty) {
                                    session.batch_results.remove(&key);
                                    session.deactivate(more.connection_id, more.statement_id);
                                }
                                count_operation(
                                    request_id,
                                    more.connection_id,
                                    affected,
                                    unavailable,
                                )
                            }
                            Some(BatchResult::Error {
                                sql_state,
                                error_message,
                                diagnostics,
                            }) => {
                                session.pending_fetch.remove(&key);
                                if session.batch_results.get(&key).is_some_and(Vec::is_empty) {
                                    session.batch_results.remove(&key);
                                    session.deactivate(more.connection_id, more.statement_id);
                                }
                                error_operation(
                                    request_id,
                                    more.connection_id,
                                    &sql_state,
                                    &error_message,
                                    diagnostics,
                                )
                            }
                        }
                    }
                }
            }
            // The server SDK intercepts a matching cancel before this handler
            // and answers the held call with HY008. These branches cover a
            // direct-frame client: a matching cancel is acknowledged, and one
            // with no held operation is rejected.
            request::Body::Cancel(cancel) => {
                if mode == "cancel-hang" {
                    match held_connect {
                        Some((held_id, _)) if held_id == cancel.target_request_id => {
                            held_connect = None;
                            response(
                                request_id,
                                response::Body::Cancel(CancelResponse {
                                    target_request_id: cancel.target_request_id,
                                    accepted: true,
                                    success: true,
                                    sql_state: String::new(),
                                    error_message: String::new(),
                                    diagnostics: Vec::new(),
                                }),
                            )
                        }
                        // Defensive: the host validates the cancel target
                        // against its in-flight record before writing a frame.
                        _ => response(
                            request_id,
                            response::Body::Cancel(CancelResponse {
                                target_request_id: cancel.target_request_id,
                                accepted: false,
                                success: false,
                                sql_state: "HY010".to_owned(),
                                error_message: "no matching operation in flight".to_owned(),
                                diagnostics: Vec::new(),
                            }),
                        ),
                    }
                } else if mode.starts_with("cancel-") || is_async_hold_mode(&mode) {
                    if held_operation == Some(cancel.target_request_id) {
                        response(
                            request_id,
                            response::Body::Cancel(CancelResponse {
                                target_request_id: cancel.target_request_id,
                                accepted: true,
                                success: true,
                                sql_state: String::new(),
                                error_message: String::new(),
                                diagnostics: Vec::new(),
                            }),
                        )
                    } else {
                        response(
                            request_id,
                            response::Body::Cancel(CancelResponse {
                                target_request_id: cancel.target_request_id,
                                accepted: false,
                                success: false,
                                sql_state: "HY010".to_owned(),
                                error_message: "no matching operation in flight".to_owned(),
                                diagnostics: Vec::new(),
                            }),
                        )
                    }
                } else {
                    response(
                        request_id,
                        response::Body::Cancel(CancelResponse {
                            target_request_id: cancel.target_request_id,
                            accepted: false,
                            success: false,
                            sql_state: "HYC00".to_owned(),
                            error_message: "mock sidecar does not support cancellation".to_owned(),
                            diagnostics: Vec::new(),
                        }),
                    )
                }
            }
        };

        self.session = session;
        self.env_live = env_live;
        self.held_connect = held_connect;
        self.held_operation = held_operation;

        // Reply-level faults live in the transport-neutral dispatch.
        if mode == "wrong-request-id" {
            reply.request_id = reply.request_id.wrapping_add(1);
        } else if mode == "no-response-body" {
            reply.body = None;
        }

        Dispatch {
            reply,
            free_env,
            die_after,
            die_now,
            skip_reply,
        }
    }
}

/// Withhold a reply past the tested deadlines, then answer the abandoned call
/// so the session can be torn down.
fn hold(hang: HangMode) {
    match hang {
        HangMode::Bounded => std::thread::sleep(std::time::Duration::from_secs(2)),
        HangMode::Cancel => std::thread::sleep(std::time::Duration::from_millis(750)),
    }
}

mod grpc_mode {
    use std::net::SocketAddr;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    use flex_odbc_server::{
        AuthToken, AuthorizationPolicy, CancelToken, DEFAULT_CALL_TIMEOUT,
        DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION, DEFAULT_CONNECTED_IDLE_TIMEOUT,
        DEFAULT_HTTP2_KEEPALIVE_INTERVAL, DEFAULT_HTTP2_KEEPALIVE_TIMEOUT, DEFAULT_IDLE_TIMEOUT,
        DEFAULT_MAX_CONCURRENT_STREAMS, DEFAULT_MAX_CONNECTIONS, DEFAULT_TCP_KEEPALIVE, Decision,
        RequestContext, ServerConfig, SessionFactory, SessionHandler, SessionReply, TlsIdentity,
    };

    use super::{
        GRPC_USAGE, GetInfoValue, HangMode, MockState, Request, env_flag, env_list, env_var,
        get_info_values_fixture, hold, operation, report_line, request,
    };

    /// Every governed operation name the authorization policy can deny.
    const GOVERNED_OPERATIONS: [&str; 27] = [
        "connect",
        "browse_connect",
        "prepare",
        "execute",
        "exec_direct",
        "fetch",
        "get_info",
        "get_type_info",
        "get_tables",
        "get_columns",
        "get_primary_keys",
        "get_foreign_keys",
        "get_statistics",
        "get_procedures",
        "get_procedure_columns",
        "get_table_privileges",
        "get_column_privileges",
        "get_special_columns",
        "describe_param",
        "set_attribute",
        "get_attribute",
        "refresh_auth",
        "set_pos",
        "more_results",
        "enumerate",
        "end_tran",
        "bulk",
    ];

    /// A test policy denying exactly the named governed operations.
    struct DenyPolicy {
        denied: Vec<String>,
    }

    impl AuthorizationPolicy for DenyPolicy {
        fn decide(&self, context: &RequestContext<'_>) -> Decision {
            if self
                .denied
                .iter()
                .any(|name| name == context.operation.as_str())
            {
                Decision::deny("test")
            } else {
                Decision::allow()
            }
        }
    }

    pub(super) fn run(args: &[String]) {
        let options = match Options::parse(args) {
            Ok(options) => options,
            Err(message) => usage_error(&message),
        };

        if let Some(pidfile) = env_var("MOCK_SIDECAR_PIDFILE") {
            drop(std::fs::write(pidfile, std::process::id().to_string()));
        }

        // The host writes the launch material to the child's stdin and closes
        // it; read it before the mode handling so the write completes even for
        // a child that exits before binding.
        let launch = if options.launch_material_stdin {
            match flex_odbc_server::LaunchMaterial::read_stdin() {
                Ok(material) => Some(material),
                Err(error) => {
                    eprintln!("mock-sidecar: launch material: {error}");
                    std::process::exit(2);
                }
            }
        } else {
            None
        };

        let mode = env_var("MOCK_SIDECAR_MODE").unwrap_or_else(|| "ok".to_owned());
        let get_info_values = match get_info_values_fixture() {
            Ok(values) => values,
            Err(message) => usage_error(&message),
        };
        if mode == "close" {
            return;
        }
        if let Some(value) = env_var("MOCK_SIDECAR_BIND_DELAY_MS") {
            match value.parse::<u64>() {
                Ok(millis) => std::thread::sleep(Duration::from_millis(millis)),
                Err(error) => {
                    usage_error(&format!("MOCK_SIDECAR_BIND_DELAY_MS {value:?}: {error}"))
                }
            }
        }

        let (tls, token) = match launch {
            Some(material) => {
                // The host's token is always required. The impostor mode keeps
                // it but serves a freshly minted certificate, so the host's pin
                // rejects the handshake.
                let token = Some(material.token);
                let tls = if env_flag("MOCK_SIDECAR_IGNORE_LAUNCH_MATERIAL") {
                    impostor_identity()
                } else {
                    material.tls
                };
                (tls, token)
            }
            None => {
                let cert_pem = match &options.tls_cert {
                    Some(path) => match std::fs::read(path) {
                        Ok(pem) => pem,
                        Err(error) => usage_error(&format!(
                            "could not read --tls-cert {}: {error}",
                            path.display()
                        )),
                    },
                    None => unreachable!("a file-mode listener requires --tls-cert"),
                };
                let key_pem = match &options.tls_key {
                    Some(path) => match std::fs::read(path) {
                        Ok(pem) => pem,
                        Err(error) => usage_error(&format!(
                            "could not read --tls-key {}: {error}",
                            path.display()
                        )),
                    },
                    None => unreachable!("a file-mode listener requires --tls-key"),
                };
                let token = match &options.token_file {
                    Some(path) => {
                        let bytes = match std::fs::read(path) {
                            Ok(bytes) => bytes,
                            Err(error) => usage_error(&format!(
                                "could not read --token-file {}: {error}",
                                path.display()
                            )),
                        };
                        match AuthToken::from_first_line(&bytes) {
                            Ok(token) => Some(token),
                            Err(error) => {
                                usage_error(&format!("--token-file {}: {error}", path.display()))
                            }
                        }
                    }
                    None => None,
                };
                let client_ca_pem = match &options.client_ca {
                    Some(path) => match std::fs::read(path) {
                        Ok(pem) => Some(pem),
                        Err(error) => usage_error(&format!(
                            "could not read --client-ca {}: {error}",
                            path.display()
                        )),
                    },
                    None => None,
                };
                (
                    TlsIdentity {
                        cert_pem,
                        key_pem,
                        client_ca_pem,
                    },
                    token,
                )
            }
        };

        let call_timeout = match env_var("MOCK_SIDECAR_CALL_TIMEOUT_MS") {
            Some(value) => match value.parse::<u64>() {
                Ok(millis) => Duration::from_millis(millis),
                Err(error) => {
                    usage_error(&format!("MOCK_SIDECAR_CALL_TIMEOUT_MS {value:?}: {error}"))
                }
            },
            None => DEFAULT_CALL_TIMEOUT,
        };
        let denied = env_list("MOCK_SIDECAR_AUTHZ_DENY");
        for name in &denied {
            if !GOVERNED_OPERATIONS.contains(&name.as_str()) {
                usage_error(&format!(
                    "MOCK_SIDECAR_AUTHZ_DENY names an unknown governed operation {name:?}"
                ));
            }
        }
        let policy: Option<Arc<dyn AuthorizationPolicy>> = if denied.is_empty() {
            None
        } else {
            Some(Arc::new(DenyPolicy { denied }))
        };
        let config = ServerConfig {
            bind: options.bind,
            tls,
            token,
            idle_timeout: options.idle_timeout,
            principal: "sidecar".to_owned(),
            policy,
            advertise_cancel: !env_flag("MOCK_SIDECAR_WITHHOLD_CANCEL"),
            max_connections: DEFAULT_MAX_CONNECTIONS,
            max_concurrent_streams: DEFAULT_MAX_CONCURRENT_STREAMS,
            concurrency_limit_per_connection: DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION,
            tcp_keepalive: DEFAULT_TCP_KEEPALIVE,
            http2_keepalive_interval: DEFAULT_HTTP2_KEEPALIVE_INTERVAL,
            http2_keepalive_timeout: DEFAULT_HTTP2_KEEPALIVE_TIMEOUT,
            connected_idle_timeout: DEFAULT_CONNECTED_IDLE_TIMEOUT,
            call_timeout,
        };
        let bound = match flex_odbc_server::bind(
            config,
            MockFactory {
                mode,
                exit_on_free_env: options.exit_on_free_env,
                get_info_values,
            },
        ) {
            Ok(bound) => bound,
            Err(error) => {
                eprintln!("mock-sidecar: {error}");
                std::process::exit(1);
            }
        };
        // Test-only observation: append the bound port before serving, so a
        // launch-mode test learns the host-chosen port.
        if let Some(path) = &options.bind_port_file {
            let line = format!("{}\n", bound.local_addr().port());
            let written = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .and_then(|mut file| {
                    use std::io::Write;
                    file.write_all(line.as_bytes())?;
                    file.flush()
                });
            if let Err(error) = written {
                eprintln!(
                    "mock-sidecar: could not write --bind-port-file {}: {error}",
                    path.display()
                );
                std::process::exit(1);
            }
        }
        // Exactly one line carries this marker; the fixtures parse the address
        // from it and require it before the first request is served.
        eprintln!("mock-sidecar: grpc listening on {}", bound.local_addr());
        if let Err(error) = bound.serve_blocking() {
            eprintln!("mock-sidecar: {error}");
            std::process::exit(1);
        }
    }

    fn usage_error(message: &str) -> ! {
        eprintln!("mock-sidecar: {message}\n{GRPC_USAGE}");
        std::process::exit(2);
    }

    /// A freshly minted self-signed identity for the impostor listener. The
    /// host's pin rejects it; the payload token still guards the calls.
    // Test-only impostor identity: a certificate failure means the test
    // environment is broken, so panicking is the intended report.
    #[allow(clippy::expect_used)]
    fn impostor_identity() -> TlsIdentity {
        use std::net::{IpAddr, Ipv4Addr};

        let mut params = rcgen::CertificateParams::new(Vec::new())
            .expect("prepare the impostor certificate parameters");
        params
            .subject_alt_names
            .push(rcgen::SanType::IpAddress(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        let signing_key = rcgen::KeyPair::generate().expect("generate an impostor key");
        let cert = params
            .self_signed(&signing_key)
            .expect("generate an impostor certificate");
        TlsIdentity {
            cert_pem: cert.pem().into_bytes(),
            key_pem: signing_key.serialize_pem().into_bytes(),
            client_ca_pem: None,
        }
    }

    /// The parsed server arguments.
    struct Options {
        tls_cert: Option<PathBuf>,
        tls_key: Option<PathBuf>,
        bind: SocketAddr,
        token_file: Option<PathBuf>,
        client_ca: Option<PathBuf>,
        idle_timeout: Duration,
        bind_port_file: Option<PathBuf>,
        exit_on_free_env: bool,
        launch_material_stdin: bool,
    }

    impl Options {
        fn parse(args: &[String]) -> Result<Self, String> {
            let mut tls_cert = None;
            let mut tls_key = None;
            let mut bind = None;
            let mut token_file = None;
            let mut client_ca = None;
            let mut idle_timeout = DEFAULT_IDLE_TIMEOUT;
            let mut bind_port_file = None;
            let mut exit_on_free_env = false;
            let mut launch_material_stdin = false;

            let mut index = 0;
            while index < args.len() {
                let flag = args[index].as_str();
                if flag == "--exit-on-free-env" {
                    exit_on_free_env = true;
                    index += 1;
                    continue;
                }
                if flag == "--launch-material-stdin" {
                    launch_material_stdin = true;
                    index += 1;
                    continue;
                }
                if !matches!(
                    flag,
                    "--tls-cert"
                        | "--tls-key"
                        | "--bind"
                        | "--token-file"
                        | "--client-ca"
                        | "--idle-timeout-ms"
                        | "--bind-port-file"
                ) {
                    return Err(format!("unknown argument {flag:?}"));
                }
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| format!("{flag} needs a value"))?;
                index += 2;
                match flag {
                    "--tls-cert" => tls_cert = Some(PathBuf::from(value)),
                    "--tls-key" => tls_key = Some(PathBuf::from(value)),
                    "--bind" => {
                        bind = Some(
                            value
                                .parse()
                                .map_err(|error| format!("--bind {value:?}: {error}"))?,
                        )
                    }
                    "--token-file" => token_file = Some(PathBuf::from(value)),
                    "--client-ca" => client_ca = Some(PathBuf::from(value)),
                    "--idle-timeout-ms" => {
                        let millis: u64 = value
                            .parse()
                            .map_err(|error| format!("--idle-timeout-ms {value:?}: {error}"))?;
                        idle_timeout = Duration::from_millis(millis);
                    }
                    "--bind-port-file" => bind_port_file = Some(PathBuf::from(value)),
                    _ => unreachable!("the flag was matched above"),
                }
            }

            if launch_material_stdin {
                if tls_cert.is_some()
                    || tls_key.is_some()
                    || token_file.is_some()
                    || client_ca.is_some()
                {
                    return Err(
                        "--launch-material-stdin cannot be combined with --tls-cert, --tls-key, --token-file, or --client-ca"
                            .to_owned(),
                    );
                }
            } else {
                if tls_cert.is_none() {
                    return Err("--tls-cert <PEM> is required".to_owned());
                }
                if tls_key.is_none() {
                    return Err("--tls-key <PEM> is required".to_owned());
                }
                if token_file.is_none() && client_ca.is_none() {
                    return Err(
                        "a credential is required: --token-file <PATH> or --client-ca <PEM>"
                            .to_owned(),
                    );
                }
            }
            Ok(Self {
                tls_cert,
                tls_key,
                bind: bind.unwrap_or_else(|| std::net::SocketAddr::from(([127, 0, 0, 1], 0))),
                token_file,
                client_ca,
                idle_timeout,
                bind_port_file,
                exit_on_free_env,
                launch_material_stdin,
            })
        }
    }

    struct MockFactory {
        mode: String,
        exit_on_free_env: bool,
        get_info_values: Vec<GetInfoValue>,
    }

    impl SessionFactory for MockFactory {
        type Session = MockSession;

        fn create(&self) -> Result<Self::Session, String> {
            Ok(MockSession {
                state: MockState::new(
                    self.mode.clone(),
                    HangMode::Bounded,
                    self.get_info_values.clone(),
                ),
                die_after: false,
                exit_on_free_env: self.exit_on_free_env,
            })
        }
    }

    /// One channel's mock session. The server SDK serializes calls, so the
    /// state needs no lock of its own.
    struct MockSession {
        state: MockState,
        die_after: bool,
        exit_on_free_env: bool,
    }

    /// The query `cancel-scan` holds open until its per-call token trips.
    const CANCEL_SCAN_QUERY: &str = "select customer_id from customers";
    /// Bounds the hold when no cancel arrives; each step sleeps 1 ms.
    const CANCEL_SCAN_MAX_STEPS: usize = 5_000;
    const CANCEL_SCAN_STEP: Duration = Duration::from_millis(1);

    impl MockSession {
        /// Hold a direct scan, observing the token once per step. Appends one
        /// report line when it starts and one when the token trips, and touches
        /// no session state so the follow-up query is unaffected.
        fn cancel_scan(request: &Request, token: &CancelToken, connection_id: u64) -> SessionReply {
            report_line("cancel-scan started");
            for _ in 0..CANCEL_SCAN_MAX_STEPS {
                if token.is_cancelled() {
                    report_line("cancel-scan stopped");
                    return SessionReply {
                        response: operation(
                            request.request_id,
                            false,
                            "HY008",
                            "the operation was cancelled",
                            connection_id,
                            None,
                        ),
                        close: false,
                    };
                }
                std::thread::sleep(CANCEL_SCAN_STEP);
            }
            // The cap bounds the hold; if no cancel arrived the call completes.
            SessionReply {
                response: operation(request.request_id, true, "", "", connection_id, None),
                close: false,
            }
        }
    }

    impl SessionHandler for MockSession {
        fn call(&mut self, request: Request, token: CancelToken) -> SessionReply {
            if self.state.mode == "cancel-scan"
                && let Some(request::Body::ExecDirect(exec)) = &request.body
                && exec.query.contains(CANCEL_SCAN_QUERY)
            {
                let connection_id = exec.connection_id;
                return Self::cancel_scan(&request, &token, connection_id);
            }
            // A `die-after-*` reply is already on its way; the next request
            // finds a dead transport.
            if self.die_after {
                std::process::exit(0);
            }
            self.state.cancel_token = Some(token);
            let dispatch = self.state.dispatch(request);
            if dispatch.die_now {
                std::process::exit(0);
            }
            self.state.cancel_token = None;
            if dispatch.skip_reply {
                // `cancel-hang` holds the connect. The server SDK intercepts
                // the cancel, so bound the hold and let teardown proceed.
                hold(self.state.hang);
            }
            if dispatch.die_after {
                self.die_after = true;
            }
            if dispatch.free_env && self.exit_on_free_env && self.state.mode != "hang" {
                // The host ignores the `free_env` reply; exiting here makes
                // the environment free observable as process death.
                std::process::exit(0);
            }
            SessionReply {
                response: dispatch.reply,
                close: false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handlers::statement::{split_batch, substitute_parameters};
    use flex_odbc::odbc::sql_normalize::mappings::normalize_units;
    use std::collections::HashSet;

    fn integer_parameter(number: u32, integer: i64) -> Parameter {
        Parameter {
            number,
            sql_type: SQL_INTEGER,
            value: Some(Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Integer(integer)),
                }),
            }),
            input_output_type: 0,
            values: Vec::new(),
        }
    }

    #[test]
    fn redacted_connection_string_treats_inner_braces_and_escapes_as_literal() {
        assert_eq!(
            redact_connection_string("Server={a{b}}};PWD=secret;"),
            "Server={a{b}}};PWD=***;"
        );
        assert_eq!(
            redact_connection_string("PWD={a}}b{c};UID=u;"),
            "PWD=***;UID=u;"
        );
    }

    #[test]
    fn mock_raw_sql_advertised() {
        assert!(!raw_sql_advertised("ok"));
        assert!(raw_sql_advertised("raw-sql"));
        assert!(!raw_sql_advertised("bench"));
        assert!(!raw_sql_advertised(""));
    }

    #[test]
    fn async_hold_mode_parser_selects_only_async_capable_operations() {
        for operation in ASYNC_HOLD_OPERATIONS {
            assert!(async_hold_matches("async-hold", operation));
        }
        assert!(!async_hold_matches("async-hold", "get_info"));
        assert!(!async_hold_matches("async-hold", "set_attribute"));
        assert!(!async_hold_matches("async-hold", "connect"));
        assert!(!async_hold_matches("async-hold", "get_type_info"));
        for operation in ASYNC_HOLD_OPERATIONS {
            let mode = format!("async-hold-{}", operation.replace('_', "-"));
            assert!(async_hold_matches(&mode, operation));
            assert!(is_async_hold_mode(&mode));
            for other in ASYNC_HOLD_OPERATIONS {
                if other != operation {
                    assert!(!async_hold_matches(&mode, other));
                }
            }
        }
        assert!(is_async_hold_mode("async-hold"));
        assert!(!is_async_hold_mode("ok"));
        assert!(!is_async_hold_mode("async"));
        assert!(!async_hold_matches("async-hold-bogus", "exec_direct"));
        assert_eq!(
            async_hold_entered_line("exec_direct"),
            "async-hold entered exec_direct"
        );
        assert_eq!(
            async_hold_released_line("get_tables"),
            "async-hold released get_tables"
        );
    }

    #[test]
    fn async_hold_delay_defaults_to_500_ms() {
        assert_eq!(
            async_hold_delay(None),
            std::time::Duration::from_millis(500)
        );
        assert_eq!(
            async_hold_delay(Some("")),
            std::time::Duration::from_millis(500)
        );
        assert_eq!(
            async_hold_delay(Some("bogus")),
            std::time::Duration::from_millis(500)
        );
        assert_eq!(
            async_hold_delay(Some("25")),
            std::time::Duration::from_millis(25)
        );
        assert_eq!(ASYNC_HOLD_CAP, std::time::Duration::from_secs(10));
        assert_eq!(
            ASYNC_HOLD_DEFAULT_DELAY,
            std::time::Duration::from_millis(500)
        );
    }

    #[test]
    fn async_hold_waits_for_delay_fallback_and_cap() {
        let started = std::time::Instant::now();
        wait_async_hold(
            None,
            std::time::Duration::from_millis(30),
            std::time::Duration::from_secs(10),
            &|| false,
        );
        let elapsed = started.elapsed();
        assert!(
            elapsed >= std::time::Duration::from_millis(20),
            "{elapsed:?}"
        );
        assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");

        let started = std::time::Instant::now();
        let missing = std::env::temp_dir().join(format!(
            "flex-odbc-missing-release-{}.marker",
            std::process::id()
        ));
        drop(std::fs::remove_file(&missing));
        wait_async_hold(
            Some(&missing),
            std::time::Duration::from_secs(60),
            std::time::Duration::from_millis(30),
            &|| false,
        );
        let elapsed = started.elapsed();
        assert!(
            elapsed >= std::time::Duration::from_millis(20),
            "{elapsed:?}"
        );
        assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");
    }

    #[test]
    fn async_hold_release_file_releases_before_delay() {
        let marker = std::env::temp_dir().join(format!(
            "flex-odbc-async-release-{}-{}.marker",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |value| value.as_nanos())
        ));
        drop(std::fs::remove_file(&marker));
        let writer_marker = marker.clone();
        let writer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(25));
            std::fs::write(&writer_marker, b"release").expect("write release marker");
        });
        let started = std::time::Instant::now();
        wait_async_hold(
            Some(&marker),
            std::time::Duration::from_secs(60),
            std::time::Duration::from_secs(10),
            &|| false,
        );
        let elapsed = started.elapsed();
        writer.join().expect("release writer");
        drop(std::fs::remove_file(&marker));
        assert!(
            elapsed >= std::time::Duration::from_millis(15),
            "{elapsed:?}"
        );
        assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");
    }

    #[test]
    fn async_hold_wait_stops_promptly_on_cancel() {
        let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let tripper = std::sync::Arc::clone(&cancelled);
        let thread = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            tripper.store(true, Ordering::SeqCst);
        });
        let started = std::time::Instant::now();
        wait_async_hold(
            None,
            std::time::Duration::from_secs(60),
            std::time::Duration::from_secs(10),
            &|| cancelled.load(Ordering::SeqCst),
        );
        thread.join().expect("cancel tripper");
        let elapsed = started.elapsed();
        assert!(
            elapsed >= std::time::Duration::from_millis(10),
            "{elapsed:?}"
        );
        assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");
    }

    #[test]
    fn async_hold_dispatch_reports_and_matches_cancel() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        let report = std::env::temp_dir().join(format!(
            "flex-odbc-async-report-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |value| value.as_nanos())
        ));
        drop(std::fs::remove_file(&report));
        guard.set("MOCK_SIDECAR_REPORT", &report);
        guard.set("MOCK_SIDECAR_ASYNC_DELAY_MS", "0");
        guard.remove("MOCK_SIDECAR_ASYNC_RELEASE");
        guard.remove("MOCK_SIDECAR_WITHHOLD_CANCEL");

        let mut state = MockState::new(
            "async-hold-exec-direct".to_owned(),
            HangMode::Bounded,
            Vec::new(),
        );
        let hello = transaction_hello(&mut state, false);
        assert!(hello.supports_cancel);
        let alloc_env = state.dispatch(transaction_request(
            1,
            request::Body::AllocEnv(Default::default()),
        ));
        assert!(operation_of(&alloc_env.reply).success);
        let connection_id = transaction_alloc_connect(&mut state, 2);
        transaction_connect(&mut state, 3, connection_id);

        let exec = state.dispatch(transaction_request(
            10,
            request::Body::ExecDirect(ExecDirectRequest {
                connection_id,
                statement_id: 2,
                query: "select 1".to_owned(),
                parameters: Vec::new(),
                static_cursor: false,
                row_limit: 0,
                max_rows: 0,
                max_bytes: 0,
            }),
        ));
        assert!(operation_of(&exec.reply).success);
        assert_eq!(state.held_operation, Some(10));

        let matching = state.dispatch(transaction_request(
            11,
            request::Body::Cancel(flex_odbc_proto::CancelRequest {
                target_request_id: 10,
            }),
        ));
        let Some(response::Body::Cancel(cancel)) = matching.reply.body else {
            panic!("expected a cancel reply");
        };
        assert!(cancel.accepted);
        assert!(cancel.success);

        let non_matching = state.dispatch(transaction_request(
            12,
            request::Body::Cancel(flex_odbc_proto::CancelRequest {
                target_request_id: 99,
            }),
        ));
        let Some(response::Body::Cancel(cancel)) = non_matching.reply.body else {
            panic!("expected a cancel reply");
        };
        assert!(!cancel.accepted);
        assert!(!cancel.success);
        assert_eq!(cancel.sql_state, "HY010");

        let text = std::fs::read_to_string(&report).expect("read report");
        drop(std::fs::remove_file(&report));
        assert!(text.contains("request exec_direct"), "{text}");
        assert!(text.contains("async-hold entered exec_direct"), "{text}");
        assert!(text.contains("async-hold released exec_direct"), "{text}");

        // The default `ok` mode still refuses a direct cancel and advertises
        // `supports_cancel` through hello as before.
        state.mode = "ok".to_owned();
        let hello = transaction_hello(&mut state, false);
        assert!(hello.supports_cancel);
        let cancel = state.dispatch(transaction_request(
            13,
            request::Body::Cancel(flex_odbc_proto::CancelRequest {
                target_request_id: 99,
            }),
        ));
        let Some(response::Body::Cancel(cancel)) = cancel.reply.body else {
            panic!("expected a cancel reply");
        };
        assert_eq!(cancel.sql_state, "HYC00");
        guard.remove("MOCK_SIDECAR_ASYNC_DELAY_MS");
    }

    #[test]
    fn split_batch_ignores_semicolons_in_literals_and_comments() {
        assert_eq!(
            split_batch("select ';' as x; select 1"),
            vec!["select ';' as x", "select 1"]
        );
        assert_eq!(
            split_batch("select 1 -- ;\n; select 2"),
            vec!["select 1 -- ;", "select 2"]
        );
        assert_eq!(
            split_batch("select 1 /* ; */; select 2"),
            vec!["select 1 /* ; */", "select 2"]
        );
        assert_eq!(
            split_batch("create procedure p as begin set nocount on; set @x = 1; end; select 1"),
            vec![
                "create procedure p as begin set nocount on; set @x = 1; end",
                "select 1"
            ]
        );
    }

    #[test]
    fn substitute_parameters_rejects_non_contiguous_bindings() {
        let error = substitute_parameters(
            "select ?, ?",
            &[integer_parameter(1, 1), integer_parameter(3, 2)],
        )
        .expect_err("non-contiguous bindings are 07002");
        assert_eq!(error.0, "07002");
    }

    /// The many_rows golden case is executed here with an explicit 100-row
    /// page, so the first page stops at 100 rows and the remaining 47 wait for
    /// a fetch request.
    #[test]
    fn golden_many_rows_paginates_at_the_requested_bound() {
        let mut session = Session::new();
        let query = GOLDEN_CASES
            .iter()
            .find(|case| case.sql.starts_with("select c.customer_id as customer_ref"))
            .expect("many_rows golden case")
            .sql;

        let first = golden_page(&mut session, 1, 1, query, 100, 0).expect("golden page");
        assert_eq!(first.rows.len(), 100);
        assert!(first.has_more);

        let pending = session
            .pending_fetch
            .remove(&(1, 1))
            .expect("the remaining page");
        assert_eq!(pending.rows.len(), 47);
        assert!(!pending.has_more);
    }

    /// A repeated `bench` key clones the cached entry instead of building it
    /// again, and the cached pages match the `golden_page` split.
    #[test]
    fn bench_builds_one_entry_per_key() {
        let query = GOLDEN_CASES
            .iter()
            .find(|case| case.sql.starts_with("select c.customer_id as customer_ref"))
            .expect("many_rows golden case")
            .sql;
        let before = BENCH_BUILDS.load(Ordering::SeqCst);
        let first = bench_entry(query, 100);
        let second = bench_entry(query, 100);
        assert_eq!(BENCH_BUILDS.load(Ordering::SeqCst) - before, 1);
        assert_eq!(first.result, second.result);
        assert_eq!(first.page, second.page);
        assert_eq!(first.page.rows.len(), 100);
        assert!(first.page.has_more);
        assert_eq!(
            first.remainder.as_ref().map(|page| page.rows.len()),
            Some(47)
        );
    }

    /// Concurrent report-line and connection-string appends stay whole.
    #[test]
    fn concurrent_report_lines_are_whole() {
        const THREADS: usize = 8;
        const LINES_PER_THREAD: usize = 64;
        let guard = flex_odbc_test_support::EnvGuard::new();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let report = std::env::temp_dir().join(format!(
            "flex-odbc-report-race-{}-{unique}.txt",
            std::process::id()
        ));
        let record = std::env::temp_dir().join(format!(
            "flex-odbc-record-race-{}-{unique}.txt",
            std::process::id()
        ));
        drop(std::fs::remove_file(&report));
        drop(std::fs::remove_file(&record));
        guard.set("MOCK_SIDECAR_REPORT", &report);
        guard.set("MOCK_SIDECAR_RECORD_CONNECTION_STRING", &record);

        let mut handles = Vec::with_capacity(THREADS);
        for thread in 0..THREADS {
            handles.push(std::thread::spawn(move || {
                let payload = format!("{thread:02}-{}", "x".repeat(2048));
                for _ in 0..LINES_PER_THREAD {
                    if thread % 2 == 0 {
                        report_line(&format!("report {payload}"));
                    } else {
                        record_connection_string("connect", &payload);
                    }
                }
            }));
        }
        for handle in handles {
            handle.join().expect("report writer thread");
        }

        let payload = |thread: usize| format!("{thread:02}-{}", "x".repeat(2048));
        let mut expected_report = std::collections::HashMap::new();
        let mut expected_record = std::collections::HashMap::new();
        for thread in (0..THREADS).step_by(2) {
            expected_report.insert(format!("report {}", payload(thread)), LINES_PER_THREAD);
        }
        for thread in (1..THREADS).step_by(2) {
            expected_record.insert(
                format!("connection_string connect {}", payload(thread)),
                LINES_PER_THREAD,
            );
        }

        let report_text = std::fs::read_to_string(&report).expect("report file");
        let report_lines: Vec<&str> = report_text.lines().collect();
        assert_eq!(report_lines.len(), THREADS / 2 * LINES_PER_THREAD);
        for line in report_lines {
            match expected_report.get_mut(line) {
                Some(remaining) if *remaining > 0 => *remaining -= 1,
                _ => panic!("fragmented or unexpected report line: {line:?}"),
            }
        }
        assert!(expected_report.values().all(|remaining| *remaining == 0));

        let record_text = std::fs::read_to_string(&record).expect("record file");
        let record_lines: Vec<&str> = record_text.lines().collect();
        assert_eq!(record_lines.len(), THREADS / 2 * LINES_PER_THREAD);
        for line in record_lines {
            match expected_record.get_mut(line) {
                Some(remaining) if *remaining > 0 => *remaining -= 1,
                _ => panic!("fragmented or unexpected record line: {line:?}"),
            }
        }
        assert!(expected_record.values().all(|remaining| *remaining == 0));

        drop(std::fs::remove_file(&report));
        drop(std::fs::remove_file(&record));
    }

    /// One raw/normalized fixture pair from the shared pair table.
    #[derive(serde::Deserialize)]
    struct FixturePair {
        name: String,
        raw: String,
        normalized: String,
    }

    #[derive(serde::Deserialize)]
    struct FixtureTable {
        fixtures: FixtureGroup,
    }

    #[derive(serde::Deserialize)]
    struct FixtureGroup {
        pairs: Vec<FixturePair>,
    }

    static FIXTURE_PAIRS: OnceLock<Vec<FixturePair>> = OnceLock::new();

    /// The shared raw/normalized pair table the mock fixtures are rekeyed from.
    fn fixture_pairs() -> &'static [FixturePair] {
        FIXTURE_PAIRS
            .get_or_init(|| {
                let table: FixtureTable = serde_json::from_str(include_str!(
                    "../../../../test-data/expected/sql-normalization.json"
                ))
                .expect("the sql-normalization fixture parses");
                table.fixtures.pairs
            })
            .as_slice()
    }

    /// The UTF-16 code units of `text`, the host normalizer's input and output.
    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn column(type_code: i32, decimal_digits: i32) -> GoldenColumn {
        GoldenColumn {
            name: "c",
            type_code,
            column_size: 10,
            decimal_digits,
            nullable: false,
        }
    }

    fn kind(cell: Cell) -> value::Kind {
        assert!(!cell.null);
        cell.value.expect("value").kind.expect("kind")
    }

    #[test]
    fn golden_cells_parse_by_column_type() {
        assert_eq!(
            kind(golden_cell(&column(SQL_INTEGER, 0), Some("42"))),
            value::Kind::Integer(42)
        );
        assert_eq!(
            kind(golden_cell(&column(SQL_DECIMAL, 2), Some("5000.00"))),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 500_000,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );
        assert_eq!(
            kind(golden_cell(&column(SQL_DOUBLE, 0), Some("4.5"))),
            value::Kind::DoubleValue(4.5)
        );
        assert_eq!(
            kind(golden_cell(&column(SQL_BIT, 0), Some("true"))),
            value::Kind::Bit(true)
        );
        assert_eq!(
            kind(golden_cell(&column(SQL_BIT, 0), Some("false"))),
            value::Kind::Bit(false)
        );
        assert_eq!(
            kind(golden_cell(
                &column(SQL_TYPE_TIMESTAMP, 0),
                Some("2023-01-15T10:30:00Z")
            )),
            value::Kind::Timestamp(TimestampValue {
                year: 2023,
                month: 1,
                day: 15,
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            })
        );
        assert_eq!(
            kind(golden_cell(&column(SQL_WVARCHAR, 0), Some("Alice"))),
            value::Kind::Text("Alice".to_owned())
        );
        assert_eq!(
            kind(golden_cell(&column(SQL_TYPE_DATE, 0), Some("2023-01-15"))),
            value::Kind::Date(DateValue {
                year: 2023,
                month: 1,
                day: 15,
            })
        );
        assert_eq!(
            kind(golden_cell(
                &column(SQL_TYPE_TIME, 7),
                Some("10:30:00.1234567")
            )),
            value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 123_456_700,
            })
        );
        assert!(golden_cell(&column(SQL_INTEGER, 0), None).null);
    }

    #[test]
    fn decimal_parsing_is_exact_at_scale() {
        assert_eq!(parse_decimal_unscaled("0.01", 2), 1);
        assert_eq!(parse_decimal_unscaled("-1.5", 2), -150);
        assert_eq!(parse_decimal_unscaled("7", 2), 700);
        assert_eq!(parse_decimal_unscaled("300.00", 2), 30_000);
    }

    #[test]
    fn nullable_demo_row_is_a_null_cell() {
        let page = demo_page("select cast(null as int) as nullable_value");
        let cell = &page.rows[0].cells[0];
        assert!(cell.null);
        assert!(cell.value.is_none());
    }

    #[test]
    fn like_supports_percent_and_underscore() {
        assert!(like("%", "anything"));
        assert!(like("c%", "customers"));
        assert!(like("c%", "c"));
        assert!(like("_ustomers", "customers"));
        assert!(!like("_ustomers", "customersx"));
        assert!(like("customers", "customers"));
        assert!(!like("customers", "orders"));
        assert!(!like("", "customers"));
        assert!(like("", ""));
        assert!(like("c_stomers", "customers"));
        assert!(!like("c_stomers", "customersx"));
    }

    #[test]
    fn table_type_is_a_value_list() {
        assert!(table_type_matches(&None, "TABLE"));
        assert!(table_type_matches(&Some(String::new()), "TABLE"));
        assert!(table_type_matches(&Some("TABLE".to_owned()), "TABLE"));
        assert!(table_type_matches(&Some("'TABLE'".to_owned()), "TABLE"));
        assert!(table_type_matches(&Some("VIEW, TABLE".to_owned()), "TABLE"));
        assert!(!table_type_matches(&Some("VIEW".to_owned()), "TABLE"));
    }

    #[test]
    fn filters_select_the_sample_catalog() {
        let names = |rows: &[Row]| -> Vec<String> {
            rows.iter()
                .map(
                    |row| match row.cells[2].value.as_ref().and_then(|v| v.kind.as_ref()) {
                        Some(value::Kind::Text(name)) => name.clone(),
                        other => panic!("unexpected table name cell: {other:?}"),
                    },
                )
                .collect()
        };

        assert_eq!(
            names(&filtered_tables(&None, &None, &None, &None)),
            ["customers", "orders"]
        );
        assert_eq!(
            names(&filtered_tables(
                &None,
                &None,
                &Some("customers".to_owned()),
                &None
            )),
            ["customers"]
        );
        assert_eq!(
            names(&filtered_tables(
                &None,
                &None,
                &Some("c%".to_owned()),
                &None
            )),
            ["customers"]
        );
        assert!(filtered_tables(&None, &None, &Some("zzz".to_owned()), &None).is_empty());
        assert!(filtered_tables(&None, &None, &Some(String::new()), &None).is_empty());
        assert_eq!(
            names(&filtered_tables(
                &Some("flex_odbc_test".to_owned()),
                &Some("dbo".to_owned()),
                &None,
                &None
            )),
            ["customers", "orders"],
            "the captured catalog and schema select the sample catalog"
        );
        let catalogs = filtered_tables(
            &Some("%".to_owned()),
            &Some(String::new()),
            &Some(String::new()),
            &Some(String::new()),
        );
        assert_eq!(catalogs.len(), 1, "SQL_ALL_CATALOGS returns one catalog");
        assert_eq!(
            text_cell_value(&catalogs[0].cells[0]),
            Some("flex_odbc_test")
        );
        assert!(
            catalogs[0].cells[1..].iter().all(|cell| cell.null),
            "every non-TABLE_CAT column is NULL"
        );
        assert!(
            filtered_tables(&Some(String::new()), &None, &None, &None).is_empty(),
            "the sample catalog has no empty catalog name"
        );
        assert_eq!(
            names(&filtered_tables(&None, &Some("%".to_owned()), &None, &None)),
            ["customers", "orders"],
            "a schema pattern matches the sample schema"
        );
        assert_eq!(
            names(&filtered_tables(&Some("%".to_owned()), &None, &None, &None)),
            ["customers", "orders"],
            "a catalog pattern matches the sample catalog"
        );
        assert_eq!(
            names(&filtered_tables(
                &None,
                &None,
                &None,
                &Some("VIEW".to_owned())
            )),
            Vec::<String>::new()
        );

        let rows = filtered_tables(&None, &None, &None, &None);
        assert_eq!(text_cell_value(&rows[0].cells[0]), Some(SAMPLE_CATALOG));
        assert_eq!(text_cell_value(&rows[0].cells[1]), Some(SAMPLE_SCHEMA));
        assert_eq!(text_cell_value(&rows[0].cells[2]), Some("customers"));
    }

    #[test]
    fn schema_enumeration_lists_the_sample_schema() {
        let enumerated = filtered_tables(
            &Some(SAMPLE_CATALOG.to_owned()),
            &Some(String::new()),
            &Some(String::new()),
            &None,
        );
        assert_eq!(enumerated.len(), 1);
        assert_eq!(
            text_cell_value(&enumerated[0].cells[0]),
            Some(SAMPLE_CATALOG)
        );
        assert_eq!(
            text_cell_value(&enumerated[0].cells[1]),
            Some(SAMPLE_SCHEMA)
        );
        assert!(
            enumerated[0].cells[2..].iter().all(|cell| cell.null),
            "TABLE_NAME, TABLE_TYPE, and REMARKS are NULL"
        );

        assert_eq!(
            filtered_tables(&None, &Some(String::new()), &Some(String::new()), &None).len(),
            1,
            "a null catalog is unconstrained"
        );
        assert!(
            filtered_tables(
                &Some("other_catalog".to_owned()),
                &Some(String::new()),
                &Some(String::new()),
                &None
            )
            .is_empty(),
            "a non-matching catalog returns no rows"
        );
        assert!(
            filtered_tables(
                &Some(SAMPLE_CATALOG.to_owned()),
                &Some(String::new()),
                &None,
                &None
            )
            .is_empty(),
            "an empty schema with a null table keeps the literal rule"
        );

        let catalogs = filtered_tables(
            &Some("%".to_owned()),
            &Some(String::new()),
            &Some(String::new()),
            &None,
        );
        assert_eq!(catalogs.len(), 1);
        assert!(
            catalogs[0].cells[1..].iter().all(|cell| cell.null),
            "SQL_ALL_CATALOGS keeps precedence with a null table type"
        );
    }

    #[test]
    fn table_cursor_pages_and_reports_has_more() {
        let rows = filtered_tables(&None, &None, &None, &None);
        let mut cursor = CatalogCursor { rows, next: 0 };

        let first = cursor.take_page(1, 0);
        assert_eq!(first.rows.len(), 1);
        assert!(first.has_more);
        assert_eq!((first.first_row, first.row_count), (1, 2));
        let second = cursor.take_page(1, 0);
        assert_eq!(second.rows.len(), 1);
        assert!(!second.has_more);
        assert_eq!((second.first_row, second.row_count), (2, 2));
        assert!(cursor.take_page(1, 0).rows.is_empty());
    }

    #[test]
    fn effective_page_bound_clamps_to_the_protocol_maximum() {
        assert_eq!(effective_page_bound(0), 500);
        assert_eq!(
            effective_page_bound(20_000),
            flex_odbc_proto::PROTOCOL_MAX_ROWS
        );
    }

    fn large_row() -> Row {
        Row {
            cells: vec![text_cell(&"x".repeat(200_000))],
            bookmark: 0,
        }
    }

    #[test]
    fn a_page_stops_at_the_byte_budget_before_the_row_count() {
        let rows = vec![large_row(), large_row(), large_row()];
        let (taken, next) = bounded_rows(&rows, 0, 500, 250_000, 1, 3);
        assert_eq!(taken.len(), 1);
        assert_eq!(next, 1);
    }

    #[test]
    fn one_row_larger_than_the_budget_is_a_one_row_page() {
        let rows = vec![large_row()];
        let (taken, next) = bounded_rows(&rows, 0, 500, 100, 1, 1);
        assert_eq!(taken.len(), 1);
        assert_eq!(next, 1);
    }

    fn text_cell_value(cell: &Cell) -> Option<&str> {
        match cell.value.as_ref().and_then(|value| value.kind.as_ref()) {
            Some(value::Kind::Text(text)) => Some(text),
            None if cell.null => None,
            other => panic!("unexpected text cell: {other:?}"),
        }
    }

    fn integer_cell_value(cell: &Cell) -> Option<i64> {
        match cell.value.as_ref().and_then(|value| value.kind.as_ref()) {
            Some(value::Kind::Integer(value)) => Some(*value),
            None if cell.null => None,
            other => panic!("unexpected integer cell: {other:?}"),
        }
    }

    fn column_names(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| {
                text_cell_value(&row.cells[3])
                    .expect("COLUMN_NAME is not NULL")
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn columns_result_has_the_eighteen_reference_columns() {
        let columns = columns_result().columns;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "COLUMN_NAME",
                "DATA_TYPE",
                "TYPE_NAME",
                "COLUMN_SIZE",
                "BUFFER_LENGTH",
                "DECIMAL_DIGITS",
                "NUM_PREC_RADIX",
                "NULLABLE",
                "REMARKS",
                "COLUMN_DEF",
                "SQL_DATA_TYPE",
                "SQL_DATETIME_SUB",
                "CHAR_OCTET_LENGTH",
                "ORDINAL_POSITION",
                "IS_NULLABLE",
            ]
        );
    }

    #[test]
    fn column_filters_select_the_sample_catalog() {
        assert_eq!(
            column_names(&filtered_columns(&None, &None, &None, &None)),
            [
                "customer_id",
                "name",
                "country",
                "created_at",
                "credit_limit",
                "active",
                "rating",
                "order_id",
                "customer_id",
                "revenue",
                "order_ts",
                "discount_rate",
                "quantity",
                "paid",
            ],
            "ordered by table then ordinal position"
        );
        assert_eq!(
            column_names(&filtered_columns(
                &None,
                &None,
                &Some("customers".to_owned()),
                &None
            )),
            [
                "customer_id",
                "name",
                "country",
                "created_at",
                "credit_limit",
                "active",
                "rating",
            ]
        );
        assert_eq!(
            column_names(&filtered_columns(
                &None,
                &None,
                &Some("c%".to_owned()),
                &None
            )),
            [
                "customer_id",
                "name",
                "country",
                "created_at",
                "credit_limit",
                "active",
                "rating",
            ]
        );
        assert_eq!(
            column_names(&filtered_columns(
                &None,
                &None,
                &Some("customers".to_owned()),
                &Some("name".to_owned())
            )),
            ["name"]
        );
        assert_eq!(
            column_names(&filtered_columns(
                &None,
                &None,
                &Some("customers".to_owned()),
                &Some("%e%".to_owned())
            )),
            [
                "customer_id",
                "name",
                "created_at",
                "credit_limit",
                "active"
            ]
        );
        assert!(filtered_columns(&None, &None, &Some("zzz".to_owned()), &None).is_empty());
        assert!(
            filtered_columns(&None, &None, &Some(String::new()), &None).is_empty(),
            "a zero-length table pattern matches only the empty name"
        );
        assert!(
            filtered_columns(
                &None,
                &None,
                &Some("customers".to_owned()),
                &Some(String::new())
            )
            .is_empty(),
            "a zero-length column pattern matches only the empty name"
        );
        assert!(
            filtered_columns(&Some(String::new()), &None, &None, &None).is_empty(),
            "the sample catalog has no empty catalog name"
        );
        assert!(
            filtered_columns(&None, &Some("%".to_owned()), &None, &None).is_empty(),
            "the sample catalog has no pattern schema"
        );
        assert_eq!(
            column_names(&filtered_columns(
                &Some("flex_odbc_test".to_owned()),
                &Some("dbo".to_owned()),
                &Some("orders".to_owned()),
                &None
            )),
            [
                "order_id",
                "customer_id",
                "revenue",
                "order_ts",
                "discount_rate",
                "quantity",
                "paid",
            ],
            "the captured catalog and schema select the sample catalog"
        );
    }

    #[test]
    fn column_rows_carry_the_reference_metadata() {
        let rows = filtered_columns(
            &None,
            &None,
            &Some("customers".to_owned()),
            &Some("created_at".to_owned()),
        );
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert!(
            cells[0].null && cells[1].null,
            "catalog and schema are NULL"
        );
        assert_eq!(text_cell_value(&cells[2]), Some("customers"));
        assert_eq!(text_cell_value(&cells[3]), Some("created_at"));
        assert_eq!(integer_cell_value(&cells[4]), Some(93));
        assert_eq!(text_cell_value(&cells[5]), Some("timestamp"));
        assert_eq!(integer_cell_value(&cells[6]), Some(23));
        assert_eq!(integer_cell_value(&cells[7]), Some(16));
        assert_eq!(integer_cell_value(&cells[8]), Some(3));
        assert_eq!(integer_cell_value(&cells[9]), None);
        assert_eq!(integer_cell_value(&cells[10]), Some(0));
        assert!(cells[11].null && cells[12].null);
        assert_eq!(integer_cell_value(&cells[13]), Some(9));
        assert_eq!(integer_cell_value(&cells[14]), Some(3));
        assert_eq!(integer_cell_value(&cells[15]), None);
        assert_eq!(integer_cell_value(&cells[16]), Some(4));
        assert_eq!(text_cell_value(&cells[17]), Some("NO"));
    }

    #[test]
    fn primary_keys_result_has_the_six_reference_columns() {
        let columns = primary_keys_result().columns;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "COLUMN_NAME",
                "KEY_SEQ",
                "PK_NAME",
            ]
        );
    }

    #[test]
    fn primary_key_filters_are_literal() {
        let columns = |rows: &[Row]| -> Vec<String> {
            rows.iter()
                .map(|row| {
                    text_cell_value(&row.cells[3])
                        .expect("COLUMN_NAME is not NULL")
                        .to_owned()
                })
                .collect()
        };

        assert_eq!(
            columns(&filtered_primary_keys(&None, &None, "customers")),
            ["customer_id"]
        );
        assert_eq!(
            columns(&filtered_primary_keys(&None, &None, "orders")),
            ["order_id"]
        );
        assert!(
            filtered_primary_keys(&None, &None, "c%").is_empty(),
            "TableName is literal, not a search pattern"
        );
        assert!(filtered_primary_keys(&None, &None, "").is_empty());
        assert!(filtered_primary_keys(&None, &None, "no_such_table_xyz").is_empty());
        assert_eq!(
            filtered_primary_keys(&Some("flex_odbc_test".to_owned()), &None, "customers").len(),
            1,
            "the captured catalog name selects the sample catalog"
        );
        assert_eq!(
            filtered_primary_keys(&None, &Some("dbo".to_owned()), "customers").len(),
            1,
            "the captured schema name selects the sample schema"
        );
        assert!(
            filtered_primary_keys(&Some("no_such_catalog_xyz".to_owned()), &None, "customers")
                .is_empty(),
            "an unknown catalog selects nothing"
        );
    }

    #[test]
    fn primary_key_rows_carry_the_key_metadata() {
        let rows = filtered_primary_keys(&None, &None, "customers");
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert!(cells[0].null && cells[1].null);
        assert_eq!(text_cell_value(&cells[2]), Some("customers"));
        assert_eq!(text_cell_value(&cells[3]), Some("customer_id"));
        assert_eq!(integer_cell_value(&cells[4]), Some(1));
        assert_eq!(text_cell_value(&cells[5]), Some("PK_customers"));
    }

    #[test]
    fn statistics_result_has_the_thirteen_reference_columns() {
        let columns = statistics_result().columns;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "NON_UNIQUE",
                "INDEX_QUALIFIER",
                "INDEX_NAME",
                "TYPE",
                "ORDINAL_POSITION",
                "COLUMN_NAME",
                "ASC_OR_DESC",
                "CARDINALITY",
                "PAGES",
                "FILTER_CONDITION",
            ]
        );
    }

    #[test]
    fn statistics_filters_are_literal_and_keep_the_table_statistic() {
        let type_codes = |rows: &[Row]| -> Vec<i64> {
            rows.iter()
                .map(|row| integer_cell_value(&row.cells[6]).expect("TYPE is not NULL"))
                .collect()
        };

        // Both `Unique` values return the table statistic and the sample's
        // unique index.
        assert_eq!(
            type_codes(&filtered_statistics(
                &None,
                &None,
                "customers",
                SQL_INDEX_ALL
            )),
            [SQL_TABLE_STAT, SQL_INDEX_CLUSTERED]
        );
        assert_eq!(
            type_codes(&filtered_statistics(
                &None,
                &None,
                "customers",
                SQL_INDEX_UNIQUE
            )),
            [SQL_TABLE_STAT, SQL_INDEX_CLUSTERED]
        );
        assert!(filtered_statistics(&None, &None, "c%", SQL_INDEX_ALL).is_empty());
        assert!(filtered_statistics(&None, &None, "order_", SQL_INDEX_ALL).is_empty());
        assert!(filtered_statistics(&None, &None, "", SQL_INDEX_ALL).is_empty());
        assert!(filtered_statistics(&None, &None, "no_such_table_xyz", SQL_INDEX_ALL).is_empty());
        assert_eq!(
            filtered_statistics(
                &Some("flex_odbc_test".to_owned()),
                &None,
                "customers",
                SQL_INDEX_ALL
            )
            .len(),
            2,
            "the captured catalog name selects the sample catalog"
        );
        assert_eq!(
            filtered_statistics(&None, &Some("dbo".to_owned()), "customers", SQL_INDEX_ALL).len(),
            2,
            "the captured schema name selects the sample schema"
        );
        assert!(
            filtered_statistics(
                &Some("no_such_catalog_xyz".to_owned()),
                &None,
                "customers",
                SQL_INDEX_ALL
            )
            .is_empty(),
            "an unknown catalog selects nothing"
        );
        assert!(
            filtered_statistics(
                &None,
                &Some("no_such_schema_xyz".to_owned()),
                "customers",
                SQL_INDEX_ALL
            )
            .is_empty(),
            "an unknown schema selects nothing"
        );
    }

    #[test]
    fn statistics_rows_carry_the_table_statistic_and_index() {
        let rows = filtered_statistics(&None, &None, "customers", SQL_INDEX_ALL);
        assert_eq!(rows.len(), 2);

        let table_stat = &rows[0].cells;
        assert!(table_stat[0].null && table_stat[1].null);
        assert_eq!(text_cell_value(&table_stat[2]), Some("customers"));
        assert!(table_stat[3].null && table_stat[4].null && table_stat[5].null);
        assert_eq!(integer_cell_value(&table_stat[6]), Some(SQL_TABLE_STAT));
        assert!(
            table_stat[7].null && table_stat[8].null && table_stat[9].null,
            "the table statistic has no index columns"
        );
        assert_eq!(integer_cell_value(&table_stat[10]), Some(6));
        assert_eq!(integer_cell_value(&table_stat[11]), Some(1));

        let index = &rows[1].cells;
        assert_eq!(text_cell_value(&index[2]), Some("customers"));
        assert_eq!(integer_cell_value(&index[3]), Some(0));
        assert!(index[4].null);
        assert_eq!(text_cell_value(&index[5]), Some("PK_customers"));
        assert_eq!(integer_cell_value(&index[6]), Some(SQL_INDEX_CLUSTERED));
        assert_eq!(integer_cell_value(&index[7]), Some(1));
        assert_eq!(text_cell_value(&index[8]), Some("customer_id"));
        assert_eq!(text_cell_value(&index[9]), Some("A"));
        assert!(index[12].null);
    }

    #[test]
    fn special_columns_result_has_the_eight_reference_columns() {
        let columns = special_columns_result().columns;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "SCOPE",
                "COLUMN_NAME",
                "DATA_TYPE",
                "TYPE_NAME",
                "COLUMN_SIZE",
                "BUFFER_LENGTH",
                "DECIMAL_DIGITS",
                "PSEUDO_COLUMN",
            ]
        );
        let type_codes: Vec<i32> = columns.iter().map(|column| column.type_code).collect();
        assert_eq!(
            type_codes,
            [
                SQL_SMALLINT,
                SQL_WVARCHAR,
                SQL_SMALLINT,
                SQL_WVARCHAR,
                SQL_INTEGER,
                SQL_INTEGER,
                SQL_SMALLINT,
                SQL_SMALLINT,
            ]
        );
    }

    #[test]
    fn special_columns_filters_are_literal_and_scope_bound() {
        let names = |rows: &[Row]| -> Vec<String> {
            rows.iter()
                .map(|row| {
                    text_cell_value(&row.cells[1])
                        .expect("COLUMN_NAME is not NULL")
                        .to_owned()
                })
                .collect()
        };

        assert_eq!(
            names(&filtered_special_columns(
                &None,
                &None,
                "customers",
                SQL_BEST_ROWID,
                SQL_SCOPE_CURROW,
            )),
            ["customer_id"]
        );
        assert_eq!(
            names(&filtered_special_columns(
                &None,
                &None,
                "orders",
                SQL_BEST_ROWID,
                SQL_SCOPE_CURROW,
            )),
            ["order_id"]
        );
        // SQL_ROWVER and any other scope are a successful, empty result set.
        assert!(
            filtered_special_columns(&None, &None, "customers", 2, SQL_SCOPE_CURROW).is_empty()
        );
        assert!(filtered_special_columns(&None, &None, "customers", SQL_BEST_ROWID, 1).is_empty());
        assert!(filtered_special_columns(&None, &None, "customers", SQL_BEST_ROWID, 2).is_empty());
        // The table is literal, not a search pattern.
        assert!(
            filtered_special_columns(&None, &None, "c%", SQL_BEST_ROWID, SQL_SCOPE_CURROW)
                .is_empty()
        );
        assert!(
            filtered_special_columns(&None, &None, "order_", SQL_BEST_ROWID, SQL_SCOPE_CURROW)
                .is_empty()
        );
        assert!(
            filtered_special_columns(&None, &None, "", SQL_BEST_ROWID, SQL_SCOPE_CURROW).is_empty()
        );
        // The captured catalog and schema names select the sample catalog.
        assert_eq!(
            names(&filtered_special_columns(
                &Some("flex_odbc_test".to_owned()),
                &None,
                "customers",
                SQL_BEST_ROWID,
                SQL_SCOPE_CURROW,
            )),
            ["customer_id"]
        );
        assert_eq!(
            names(&filtered_special_columns(
                &None,
                &Some("dbo".to_owned()),
                "customers",
                SQL_BEST_ROWID,
                SQL_SCOPE_CURROW,
            )),
            ["customer_id"]
        );
        assert!(
            filtered_special_columns(
                &Some("no_such_catalog_xyz".to_owned()),
                &None,
                "customers",
                SQL_BEST_ROWID,
                SQL_SCOPE_CURROW,
            )
            .is_empty(),
            "an unknown catalog selects nothing"
        );
        assert!(
            filtered_special_columns(
                &None,
                &Some("no_such_schema_xyz".to_owned()),
                "customers",
                SQL_BEST_ROWID,
                SQL_SCOPE_CURROW,
            )
            .is_empty(),
            "an unknown schema selects nothing"
        );
    }

    #[test]
    fn special_column_rows_carry_the_primary_key_metadata() {
        let rows =
            filtered_special_columns(&None, &None, "customers", SQL_BEST_ROWID, SQL_SCOPE_CURROW);
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert_eq!(integer_cell_value(&cells[0]), Some(0));
        assert_eq!(text_cell_value(&cells[1]), Some("customer_id"));
        assert_eq!(integer_cell_value(&cells[2]), Some(4));
        assert_eq!(text_cell_value(&cells[3]), Some("INTEGER"));
        assert_eq!(integer_cell_value(&cells[4]), Some(10));
        assert_eq!(integer_cell_value(&cells[5]), Some(4));
        assert_eq!(integer_cell_value(&cells[6]), Some(0));
        assert_eq!(integer_cell_value(&cells[7]), Some(SQL_PC_NOT_PSEUDO));
    }

    #[test]
    fn procedures_result_has_the_eight_reference_columns() {
        let columns = procedures_result().columns;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "PROCEDURE_CAT",
                "PROCEDURE_SCHEM",
                "PROCEDURE_NAME",
                "NUM_INPUT_PARAMS",
                "NUM_OUTPUT_PARAMS",
                "NUM_RESULT_SETS",
                "REMARKS",
                "PROCEDURE_TYPE",
            ]
        );
    }

    fn procedure_names(rows: &[Row]) -> Vec<&str> {
        rows.iter()
            .map(|row| text_cell_value(&row.cells[2]).expect("PROCEDURE_NAME is not NULL"))
            .collect()
    }

    #[test]
    fn procedures_filters_are_literal_and_pattern_values() {
        let names = procedure_names;

        // The catalog is literal; the sample has no catalog, so only a null
        // filter matches.
        assert_eq!(
            names(&filtered_procedures(&None, &None, &None)),
            ["usp_customers", "usp_orders"]
        );
        assert!(filtered_procedures(&Some("flex_odbc_test".to_owned()), &None, &None).is_empty());
        assert!(filtered_procedures(&Some("fl%".to_owned()), &None, &None).is_empty());
        assert!(filtered_procedures(&Some(String::new()), &None, &None).is_empty());

        // The schema and procedure names are search patterns.
        assert_eq!(
            names(&filtered_procedures(&None, &Some("dbo".to_owned()), &None)),
            ["usp_customers", "usp_orders"]
        );
        assert_eq!(
            names(&filtered_procedures(&None, &Some("d%".to_owned()), &None)),
            ["usp_customers", "usp_orders"]
        );
        assert_eq!(
            names(&filtered_procedures(
                &None,
                &None,
                &Some("usp_%".to_owned())
            )),
            ["usp_customers", "usp_orders"]
        );
        assert_eq!(
            names(&filtered_procedures(
                &None,
                &None,
                &Some("usp_customer_".to_owned())
            )),
            ["usp_customers"]
        );
        assert!(filtered_procedures(&None, &None, &Some("no_such_proc_xyz".to_owned())).is_empty());
        assert!(
            filtered_procedures(&None, &None, &Some(String::new())).is_empty(),
            "an empty pattern matches only the empty name"
        );
    }

    #[test]
    fn procedure_rows_carry_the_reference_shape() {
        let rows = filtered_procedures(&None, &None, &Some("usp_customers".to_owned()));
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert!(cells[0].null, "PROCEDURE_CAT is NULL");
        assert_eq!(text_cell_value(&cells[1]), Some("dbo"));
        assert_eq!(text_cell_value(&cells[2]), Some("usp_customers"));
        assert_eq!(integer_cell_value(&cells[3]), Some(-1));
        assert_eq!(integer_cell_value(&cells[4]), Some(-1));
        assert_eq!(integer_cell_value(&cells[5]), Some(-1));
        assert!(cells[6].null, "REMARKS is NULL");
        assert_eq!(integer_cell_value(&cells[7]), Some(2));
    }

    #[test]
    fn table_privileges_result_has_the_seven_reference_columns() {
        let columns = table_privileges_result().columns;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "GRANTOR",
                "GRANTEE",
                "PRIVILEGE",
                "IS_GRANTABLE",
            ]
        );
    }

    fn table_privilege_names(rows: &[Row]) -> Vec<&str> {
        rows.iter()
            .map(|row| text_cell_value(&row.cells[2]).expect("TABLE_NAME is not NULL"))
            .collect()
    }

    #[test]
    fn table_privileges_filters_are_literal_and_pattern_values() {
        let names = table_privilege_names;

        // A null catalog filter is unconstrained: every sample table privilege.
        assert_eq!(
            names(&filtered_table_privileges(&None, &None, &None)),
            [
                "customers",
                "customers",
                "customers",
                "customers",
                "customers",
                "orders",
                "orders",
                "orders",
                "orders",
                "orders",
            ]
        );
        // The catalog is literal: the captured name selects the sample catalog,
        // a pattern and the empty literal select nothing.
        assert_eq!(
            names(&filtered_table_privileges(
                &Some("flex_odbc_test".to_owned()),
                &None,
                &None
            ))
            .len(),
            10
        );
        assert!(filtered_table_privileges(&Some("fl%".to_owned()), &None, &None).is_empty());
        assert!(filtered_table_privileges(&Some(String::new()), &None, &None).is_empty());

        // The schema and table names are search patterns.
        assert_eq!(
            names(&filtered_table_privileges(
                &None,
                &Some("d%".to_owned()),
                &None
            )),
            [
                "customers",
                "customers",
                "customers",
                "customers",
                "customers",
                "orders",
                "orders",
                "orders",
                "orders",
                "orders",
            ]
        );
        assert_eq!(
            names(&filtered_table_privileges(
                &None,
                &None,
                &Some("customer_".to_owned())
            )),
            [
                "customers",
                "customers",
                "customers",
                "customers",
                "customers",
            ]
        );
        assert_eq!(
            names(&filtered_table_privileges(
                &None,
                &None,
                &Some("custom%".to_owned())
            ))
            .len(),
            5
        );
        assert!(
            filtered_table_privileges(&None, &None, &Some("no_such_table_xyz".to_owned()))
                .is_empty()
        );
        assert!(filtered_table_privileges(&None, &None, &Some(String::new())).is_empty());
    }

    #[test]
    fn column_privileges_result_has_the_eight_reference_columns() {
        let columns = column_privileges_result().columns;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "COLUMN_NAME",
                "GRANTOR",
                "GRANTEE",
                "PRIVILEGE",
                "IS_GRANTABLE",
            ]
        );
    }

    fn column_privilege_cells(rows: &[Row]) -> Vec<(&str, &str, &str)> {
        rows.iter()
            .map(|row| {
                (
                    text_cell_value(&row.cells[2]).expect("TABLE_NAME is not NULL"),
                    text_cell_value(&row.cells[3]).expect("COLUMN_NAME is not NULL"),
                    text_cell_value(&row.cells[6]).expect("PRIVILEGE is not NULL"),
                )
            })
            .collect()
    }

    #[test]
    fn column_privileges_filters_are_literal_and_pattern_values() {
        // Each of the sample's fourteen columns carries the four column
        // privileges.
        assert_eq!(
            filtered_column_privileges(&None, &None, &None, &None).len(),
            56
        );

        // The catalog, schema, and table names are literal values; the captured
        // catalog name selects the sample catalog and `%` matches itself.
        assert_eq!(
            filtered_column_privileges(&Some("flex_odbc_test".to_owned()), &None, &None, &None)
                .len(),
            56
        );
        assert!(
            filtered_column_privileges(&Some("fl%".to_owned()), &None, &None, &None).is_empty()
        );
        assert!(filtered_column_privileges(&None, &Some("d%".to_owned()), &None, &None).is_empty());
        assert!(
            filtered_column_privileges(&None, &None, &Some("custom%".to_owned()), &None).is_empty()
        );
        let customers = filtered_column_privileges(
            &None,
            &Some("dbo".to_owned()),
            &Some("customers".to_owned()),
            &None,
        );
        assert_eq!(customers.len(), 28);
        assert_eq!(
            column_privilege_cells(&customers)[0],
            ("customers", "active", "INSERT")
        );
        assert_eq!(
            column_privilege_cells(&customers)[27],
            ("customers", "rating", "UPDATE")
        );

        // The column name is a search pattern.
        assert_eq!(
            column_privilege_cells(&filtered_column_privileges(
                &None,
                &None,
                &Some("customers".to_owned()),
                &Some("name".to_owned()),
            )),
            [
                ("customers", "name", "INSERT"),
                ("customers", "name", "REFERENCES"),
                ("customers", "name", "SELECT"),
                ("customers", "name", "UPDATE"),
            ]
        );
        assert_eq!(
            filtered_column_privileges(&None, &None, &None, &Some("cust%".to_owned())).len(),
            8
        );
        assert_eq!(
            filtered_column_privileges(&None, &None, &None, &Some("ratin_".to_owned())).len(),
            4
        );
        assert!(
            filtered_column_privileges(&None, &None, &None, &Some("no_such_column_xyz".to_owned()))
                .is_empty()
        );
        assert!(filtered_column_privileges(&None, &None, &None, &Some(String::new())).is_empty());
    }

    #[test]
    fn procedure_columns_result_has_the_nineteen_reference_columns() {
        let columns = procedure_columns_result().columns;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "PROCEDURE_CAT",
                "PROCEDURE_SCHEM",
                "PROCEDURE_NAME",
                "COLUMN_NAME",
                "COLUMN_TYPE",
                "DATA_TYPE",
                "TYPE_NAME",
                "COLUMN_SIZE",
                "BUFFER_LENGTH",
                "DECIMAL_DIGITS",
                "NUM_PREC_RADIX",
                "NULLABLE",
                "REMARKS",
                "COLUMN_DEF",
                "SQL_DATA_TYPE",
                "SQL_DATETIME_SUB",
                "CHAR_OCTET_LENGTH",
                "ORDINAL_POSITION",
                "IS_NULLABLE",
            ]
        );
    }

    #[test]
    fn procedure_columns_filters_are_literal_and_pattern_values() {
        let names = procedure_names;

        // The catalog is literal; the sample has no catalog.
        assert_eq!(
            names(&filtered_procedure_columns(&None, &None, &None, &None)),
            ["usp_customers", "usp_orders"]
        );
        assert!(
            filtered_procedure_columns(&Some("flex_odbc_test".to_owned()), &None, &None, &None)
                .is_empty()
        );
        assert!(
            filtered_procedure_columns(&Some("fl%".to_owned()), &None, &None, &None).is_empty()
        );

        // The schema, procedure, and column names are search patterns.
        assert_eq!(
            names(&filtered_procedure_columns(
                &None,
                &Some("d%".to_owned()),
                &None,
                &None
            )),
            ["usp_customers", "usp_orders"]
        );
        assert_eq!(
            names(&filtered_procedure_columns(
                &None,
                &None,
                &Some("usp_customer_".to_owned()),
                &None
            )),
            ["usp_customers"]
        );
        assert_eq!(
            names(&filtered_procedure_columns(
                &None,
                &None,
                &None,
                &Some("@RETURN%".to_owned())
            )),
            ["usp_customers", "usp_orders"]
        );
        assert_eq!(
            names(&filtered_procedure_columns(
                &None,
                &None,
                &None,
                &Some("@RETURN_VALU_".to_owned())
            )),
            ["usp_customers", "usp_orders"]
        );
        assert!(
            filtered_procedure_columns(&None, &None, &None, &Some("no_such_column_xyz".to_owned()))
                .is_empty()
        );
        assert!(
            filtered_procedure_columns(&None, &None, &Some(String::new()), &None).is_empty(),
            "an empty pattern matches only the empty name"
        );
    }

    #[test]
    fn procedure_columns_rows_carry_the_reference_shape() {
        let rows =
            filtered_procedure_columns(&None, &None, &Some("usp_customers".to_owned()), &None);
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert!(cells[0].null, "PROCEDURE_CAT is NULL");
        assert_eq!(text_cell_value(&cells[1]), Some("dbo"));
        assert_eq!(text_cell_value(&cells[2]), Some("usp_customers"));
        assert_eq!(text_cell_value(&cells[3]), Some("@RETURN_VALUE"));
        assert_eq!(integer_cell_value(&cells[4]), Some(5));
        assert_eq!(integer_cell_value(&cells[5]), Some(4));
        assert_eq!(text_cell_value(&cells[6]), Some("int"));
        assert_eq!(integer_cell_value(&cells[7]), Some(10));
        assert_eq!(integer_cell_value(&cells[8]), Some(4));
        assert_eq!(integer_cell_value(&cells[17]), Some(0));
        assert_eq!(text_cell_value(&cells[18]), Some("NO"));
    }

    #[test]
    fn foreign_keys_result_has_the_fourteen_reference_columns() {
        let columns = foreign_keys_result().columns;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "PKTABLE_CAT",
                "PKTABLE_SCHEM",
                "PKTABLE_NAME",
                "PKCOLUMN_NAME",
                "FKTABLE_CAT",
                "FKTABLE_SCHEM",
                "FKTABLE_NAME",
                "FKCOLUMN_NAME",
                "KEY_SEQ",
                "UPDATE_RULE",
                "DELETE_RULE",
                "FK_NAME",
                "PK_NAME",
                "DEFERRABILITY",
            ]
        );
    }

    #[test]
    fn foreign_key_filters_are_literal_and_select_the_sample_pair() {
        assert_eq!(
            filtered_foreign_keys(
                &None,
                &None,
                &Some("customers".to_owned()),
                &None,
                &None,
                &None
            )
            .len(),
            1,
            "the PK-specified mode returns the pair"
        );
        assert_eq!(
            filtered_foreign_keys(
                &None,
                &None,
                &None,
                &None,
                &None,
                &Some("orders".to_owned())
            )
            .len(),
            1,
            "the FK-specified mode returns the pair"
        );
        assert!(
            filtered_foreign_keys(
                &None,
                &None,
                &Some("customers".to_owned()),
                &None,
                &None,
                &Some("orders".to_owned())
            )
            .len()
                == 1
        );
        assert!(
            filtered_foreign_keys(&None, &None, &Some("c%".to_owned()), &None, &None, &None)
                .is_empty(),
            "table names are literal, not search patterns"
        );
        assert!(
            filtered_foreign_keys(
                &None,
                &None,
                &None,
                &None,
                &Some("no_such_schema_xyz".to_owned()),
                &Some("orders".to_owned())
            )
            .is_empty()
        );
        assert!(
            filtered_foreign_keys(
                &None,
                &None,
                &None,
                &Some("no_such_catalog_xyz".to_owned()),
                &None,
                &Some("orders".to_owned())
            )
            .is_empty()
        );
        assert!(
            filtered_foreign_keys(
                &None,
                &None,
                &None,
                &None,
                &None,
                &Some("no_such_table_xyz".to_owned())
            )
            .is_empty()
        );
        assert!(
            filtered_foreign_keys(&None, &None, &None, &None, &None, &Some(String::new()))
                .is_empty()
        );
    }

    #[test]
    fn foreign_key_rows_carry_the_sample_pair() {
        let rows = filtered_foreign_keys(
            &None,
            &None,
            &Some("customers".to_owned()),
            &None,
            &None,
            &None,
        );
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert!(cells[0].null && cells[1].null);
        assert_eq!(text_cell_value(&cells[2]), Some("customers"));
        assert_eq!(text_cell_value(&cells[3]), Some("customer_id"));
        assert!(cells[4].null && cells[5].null);
        assert_eq!(text_cell_value(&cells[6]), Some("orders"));
        assert_eq!(text_cell_value(&cells[7]), Some("customer_id"));
        assert_eq!(integer_cell_value(&cells[8]), Some(1));
        assert_eq!(integer_cell_value(&cells[9]), Some(1));
        assert_eq!(integer_cell_value(&cells[10]), Some(1));
        assert_eq!(text_cell_value(&cells[11]), Some("FK_orders_customers"));
        assert_eq!(text_cell_value(&cells[12]), Some("PK_customers"));
        assert_eq!(integer_cell_value(&cells[13]), Some(7));
    }

    #[test]
    fn static_snapshot_rows_carry_one_based_bookmarks() {
        let (snapshot, page) = static_snapshot(
            "select customer_id from customers order by customer_id",
            3,
            2,
            0,
        );
        assert_eq!(snapshot.rows.len(), 3);
        assert_eq!(page.rows[0].bookmark, 1);
        assert_eq!(page.rows[1].bookmark, 2);
        assert!(page.has_more);

        // A later page keeps the snapshot positions rather than restarting.
        let page = static_page_from_rows(&snapshot.rows, 3, 2, 0);
        assert_eq!(page.first_row, 3);
        assert_eq!(page.rows[0].bookmark, 3);
        assert!(!page.has_more);
    }

    #[test]
    fn direct_query_cases_parse_with_unique_names() {
        let cases = direct_query_cases();
        assert!(!cases.queries.is_empty(), "the cases file has no queries");
        let mut names = HashSet::new();
        for case in &cases.queries {
            assert!(
                names.insert(case.name.as_str()),
                "duplicate DirectQuery case {}",
                case.name
            );
            assert!(
                !case.contains.is_empty(),
                "{} has no matching fragments",
                case.name
            );
            for row in &case.rows {
                assert_eq!(
                    row.len(),
                    case.columns.len(),
                    "{} row width does not match its columns",
                    case.name
                );
            }
        }
    }

    #[test]
    fn direct_query_cases_carry_the_modeled_columns_and_rows() {
        let expected = [
            ("join-revenue-quantity-rating-filtered", 3, 2),
            ("join-revenue-quantity-created-at-filtered", 3, 4),
            ("join-revenue-quantity", 3, 4),
            ("join-quantity", 2, 4),
            ("country-group", 1, 4),
            ("created-at-count", 2, 6),
            ("created-at-group", 1, 6),
            ("count-case-customers", 2, 1),
            ("count-case-orders", 2, 1),
        ];
        let cases = direct_query_cases();
        assert_eq!(cases.queries.len(), expected.len());
        for (case, (name, columns, rows)) in cases.queries.iter().zip(expected) {
            assert_eq!(case.name, name);
            let result = direct_query_result(case);
            assert_eq!(result.columns.len(), columns, "{name} column count");
            let page = direct_query_page(case);
            assert_eq!(page.rows.len(), rows, "{name} row count");
            assert!(!page.has_more, "{name} must fit one page");
            assert_eq!(page.row_count, rows as u64, "{name} row_count");
            assert_eq!(
                page.first_row,
                if rows == 0 { 0 } else { 1 },
                "{name} first_row"
            );
            for row in &page.rows {
                assert_eq!(row.cells.len(), columns, "{name} page row width");
            }
        }
    }

    #[test]
    fn fixture_pairs_are_unique_and_referenced() {
        let pairs = fixture_pairs();
        let mut names = HashSet::new();
        for pair in pairs {
            assert!(
                names.insert(pair.name.as_str()),
                "duplicate pair {}",
                pair.name
            );
            assert!(!pair.raw.is_empty(), "{} has an empty raw", pair.name);
            assert!(
                !pair.normalized.is_empty(),
                "{} has an empty normalized",
                pair.name
            );
        }
        let count = |prefix: &str| {
            pairs
                .iter()
                .filter(|pair| pair.name.starts_with(prefix))
                .count()
        };
        assert_eq!(count("golden."), 9, "golden pair count");
        assert_eq!(count("replay."), 23, "replay pair count");
        assert_eq!(count("direct-query."), 12, "direct-query pair count");
        assert_eq!(pairs.len(), 44, "total pair count");
    }

    #[test]
    fn fixture_pairs_are_host_normalizer_output() {
        for pair in fixture_pairs() {
            if pair.name == "direct-query.created_at_count_projection" {
                // The host moves this region's `TOP` operand to the whole
                // statement's trailing fetch clause, outside the fragment.
                assert_eq!(
                    pair.raw.replacen("select top 1000001 ", "select ", 1),
                    pair.normalized,
                    "{} TOP-removal relation",
                    pair.name
                );
                continue;
            }
            assert_eq!(
                normalize_units(&units(&pair.raw)),
                units(&pair.normalized),
                "{} is not the host normalizer output",
                pair.name
            );
        }
    }

    /// Catalog shapes with no `fixtures.pairs` entry. Their captured scenarios
    /// were dropped, but the mock keeps them so binary and GUID conversion stays
    /// exercised end to end. They use vendor constructs the host forwards, so
    /// they are normalizer fixed points (ADR 0017 §2).
    const PASSTHROUGH_CATALOG: [&str; 2] = [
        "select cast(0x0001ff as varbinary(3)) as bin_value",
        "select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value",
    ];

    #[test]
    fn mock_catalog_matches_the_pair_normalized_text() {
        let pairs = fixture_pairs();
        for (prefix, cases) in [("golden.", GOLDEN_CASES), ("replay.", REPLAY_CASES)] {
            let group: Vec<&FixturePair> = pairs
                .iter()
                .filter(|pair| pair.name.starts_with(prefix))
                .collect();
            let paired = cases
                .iter()
                .filter(|case| !PASSTHROUGH_CATALOG.contains(&case.sql))
                .count();
            assert_eq!(group.len(), paired, "{prefix} pair count");
            for case in cases {
                if PASSTHROUGH_CATALOG.contains(&case.sql) {
                    assert_eq!(
                        normalize_units(&units(case.sql)),
                        units(case.sql),
                        "{} pass-through shape is a normalizer fixed point",
                        case.sql
                    );
                    continue;
                }
                let matching: Vec<&FixturePair> = group
                    .iter()
                    .copied()
                    .filter(|pair| pair.normalized == case.sql)
                    .collect();
                assert_eq!(
                    matching.len(),
                    1,
                    "{} must name exactly one {prefix} pair",
                    case.sql
                );
                assert_eq!(
                    normalize_units(&units(case.sql)),
                    units(case.sql),
                    "{} is not host-normalizer output",
                    case.sql
                );
            }
        }
    }

    #[test]
    fn direct_query_fragments_match_the_pair_normalized_text() {
        let pairs: Vec<&FixturePair> = fixture_pairs()
            .iter()
            .filter(|pair| pair.name.starts_with("direct-query."))
            .collect();
        assert_eq!(pairs.len(), 12, "direct-query pair count");
        let mut fragments = HashSet::new();
        let mut referenced = HashSet::new();
        for case in &direct_query_cases().queries {
            for fragment in &case.contains {
                fragments.insert(fragment.as_str());
                let matching: Vec<&FixturePair> = pairs
                    .iter()
                    .copied()
                    .filter(|pair| pair.normalized == *fragment)
                    .collect();
                assert_eq!(
                    matching.len(),
                    1,
                    "fragment {fragment} must name exactly one pair"
                );
                referenced.insert(matching[0].name.as_str());
                assert_eq!(
                    normalize_units(&units(fragment)),
                    units(fragment),
                    "fragment {fragment} is not host-normalizer output"
                );
            }
        }
        assert_eq!(fragments.len(), 12, "distinct fragment count");
        assert_eq!(referenced.len(), 12, "referenced pair count");
    }

    #[test]
    fn direct_query_cases_route_normalized_text() {
        let sums = "select sum(\"revenue\") as \"c1\", \
                    sum(CAST(\"quantity\" AS DOUBLE PRECISION)) as \"c2\"";
        assert_eq!(
            direct_query_case(&format!(
                "{sums} where \"itbl\".\"created_at\" >= '2023-01-01 00:00:00' \
                 and \"itbl\".\"rating\" >= 0"
            ))
            .map(|case| case.name.as_str()),
            Some("join-revenue-quantity-rating-filtered")
        );
        assert_eq!(
            direct_query_case(&format!(
                "{sums} where \"itbl\".\"created_at\" >= '2023-01-01 00:00:00'"
            ))
            .map(|case| case.name.as_str()),
            Some("join-revenue-quantity-created-at-filtered")
        );
        assert_eq!(
            direct_query_case(&format!("{sums} group by \"country\""))
                .map(|case| case.name.as_str()),
            Some("join-revenue-quantity")
        );

        // There is no raw fallback: a `TOP` or `{ fn convert ... }` shape is
        // not in the normalized catalog.
        let raw_top = "select top 501 \"country\" from \"flex_odbc_test\".\"dbo\".\"customers\" \
                       group by \"country\" order by \"country\"";
        assert_eq!(
            direct_query_case(raw_top).map(|case| case.name.as_str()),
            None
        );
        let raw_convert = "select sum({ fn convert(\"quantity\", sql_float) }) as \"c1\" \
                           from \"flex_odbc_test\".\"dbo\".\"orders\"";
        assert_eq!(
            direct_query_case(raw_convert).map(|case| case.name.as_str()),
            None
        );
    }

    fn array_parameter(number: u32, values: Vec<i64>) -> Parameter {
        Parameter {
            number,
            sql_type: SQL_INTEGER,
            value: None,
            input_output_type: 0,
            values: values
                .into_iter()
                .map(|integer| Cell {
                    null: false,
                    value: Some(Value {
                        kind: Some(value::Kind::Integer(integer)),
                    }),
                })
                .collect(),
        }
    }

    fn text_array_parameter(number: u32, values: &[&str]) -> Parameter {
        Parameter {
            number,
            sql_type: SQL_VARCHAR,
            value: None,
            input_output_type: 0,
            values: values
                .iter()
                .map(|text| Cell {
                    null: false,
                    value: Some(Value {
                        kind: Some(value::Kind::Text((*text).to_owned())),
                    }),
                })
                .collect(),
        }
    }

    fn array_session() -> Session {
        let mut session = Session::new();
        session.host_supports_parameter_arrays = true;
        session
    }

    fn operation_of(reply: &Response) -> &OperationResponse {
        match reply.body.as_ref() {
            Some(response::Body::Operation(operation)) => operation,
            _ => panic!("expected an operation reply"),
        }
    }

    fn cell_text(cell: &Cell) -> Option<&str> {
        match cell.value.as_ref()?.kind.as_ref()? {
            value::Kind::Text(text) => Some(text.as_str()),
            _ => None,
        }
    }

    fn cell_integer(cell: &Cell) -> Option<i64> {
        if cell.null {
            return None;
        }
        match cell.value.as_ref()?.kind.as_ref()? {
            value::Kind::Integer(integer) => Some(*integer),
            _ => None,
        }
    }

    #[test]
    fn parameter_array_substitution_executes_each_set() {
        let mut session = array_session();
        let query = "select name from customers where customer_id = ?";
        let parameters = vec![array_parameter(1, vec![1, 2, 3])];
        let reply = parameter_array_response(
            &mut session,
            1,
            1,
            1,
            query,
            &parameters,
            MAX_MESSAGE_SIZE,
            true,
        )
        .expect("array reply");
        let operation = operation_of(&reply);
        assert!(operation.success);
        assert_eq!(operation.parameter_rows.len(), 3);
        assert_eq!(
            operation
                .parameter_rows
                .iter()
                .map(|row| row.row_number)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!(operation.parameter_rows.iter().all(|row| row.success));
        let page = operation.page.as_ref().expect("first page");
        assert_eq!(page.rows.len(), 1);
        assert_eq!(cell_text(&page.rows[0].cells[0]), Some("Alice"));
        let batch = session.batch_results.get(&(1, 1)).expect("batch queue");
        assert_eq!(batch.len(), 2);
        assert!(matches!(batch[0], BatchResult::Result { .. }));
        assert!(matches!(batch[1], BatchResult::Result { .. }));
    }

    #[test]
    fn parameter_array_rejects_malformed_requests_with_hy000() {
        let query = "select name from customers where customer_id = ?";
        let mut both = array_parameter(1, vec![1, 2]);
        both.value = Some(Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Integer(1)),
            }),
        });
        let ragged = vec![array_parameter(1, vec![1, 2]), array_parameter(2, vec![3])];
        let mut output_only = array_parameter(2, vec![1, 2]);
        output_only.input_output_type = 4;
        let cases: Vec<(Session, Vec<Parameter>)> = vec![
            (array_session(), vec![both]),
            (Session::new(), vec![array_parameter(1, vec![1, 2])]),
            (array_session(), ragged),
            (
                array_session(),
                vec![array_parameter(1, vec![1, 2]), output_only],
            ),
        ];
        for (mut session, parameters) in cases {
            let reply = parameter_array_response(
                &mut session,
                1,
                1,
                1,
                query,
                &parameters,
                MAX_MESSAGE_SIZE,
                true,
            )
            .expect("array reply");
            let operation = operation_of(&reply);
            assert!(!operation.success);
            assert_eq!(operation.sql_state, "HY000");
            assert!(operation.parameter_rows.is_empty());
            assert!(session.batch_results.is_empty());
        }
        // An empty `values` list is indistinguishable from no value on the
        // wire; the single-row substitution rejects it with HY000.
        let empty = Parameter {
            number: 1,
            sql_type: SQL_INTEGER,
            value: None,
            input_output_type: 0,
            values: Vec::new(),
        };
        assert!(!is_parameter_array(std::slice::from_ref(&empty)));
        let error = substitute_parameters(query, &[empty]).expect_err("empty values is HY000");
        assert_eq!(error.0, "HY000");
    }

    #[test]
    fn parameter_array_rejects_a_marker_count_mismatch_with_07002() {
        let mut session = array_session();
        let query = "select name from customers where customer_id = ? and name = ?";
        let parameters = vec![array_parameter(1, vec![1, 2, 3])];
        let reply = parameter_array_response(
            &mut session,
            1,
            1,
            1,
            query,
            &parameters,
            MAX_MESSAGE_SIZE,
            true,
        )
        .expect("array reply");
        let operation = operation_of(&reply);
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "07002");
        assert!(operation.parameter_rows.is_empty());
        assert!(session.batch_results.is_empty());
    }

    #[test]
    fn parameter_array_output_parameters_are_per_set() {
        let mut session = array_session();
        let query = "{call usp_parameter_echo(?, ?)}";
        let parameters = vec![
            array_parameter(1, vec![3, 5]),
            Parameter {
                number: 2,
                sql_type: SQL_INTEGER,
                value: None,
                input_output_type: 4,
                values: Vec::new(),
            },
        ];
        let reply = parameter_array_response(
            &mut session,
            1,
            1,
            1,
            query,
            &parameters,
            MAX_MESSAGE_SIZE,
            true,
        )
        .expect("array reply");
        let operation = operation_of(&reply);
        assert!(operation.success);
        assert_eq!(operation.parameter_rows.len(), 2);
        assert_eq!(operation.output_parameters.len(), 1);
        assert_eq!(operation.output_parameters[0].number, 2);
        assert_eq!(
            operation.output_parameters[0]
                .value
                .as_ref()
                .and_then(cell_integer),
            Some(4)
        );
        let second = &operation.parameter_rows[1];
        assert_eq!(second.output_parameters.len(), 1);
        assert_eq!(
            second.output_parameters[0]
                .value
                .as_ref()
                .and_then(cell_integer),
            Some(6)
        );
        let batch = session.batch_results.get(&(1, 1)).expect("batch queue");
        assert_eq!(batch.len(), 1);
        assert!(matches!(
            batch[0],
            BatchResult::Count {
                affected: 0,
                unavailable: true
            }
        ));
    }

    #[test]
    fn parameter_array_batch_queue_holds_one_item_per_set() {
        let mut session = array_session();
        let query = "select name from customers where customer_id = ?";
        let parameters = vec![array_parameter(1, vec![1, 2, 3, 4])];
        let reply = parameter_array_response(
            &mut session,
            1,
            1,
            1,
            query,
            &parameters,
            MAX_MESSAGE_SIZE,
            true,
        )
        .expect("array reply");
        let operation = operation_of(&reply);
        assert_eq!(operation.parameter_rows.len(), 4);
        let batch = session.batch_results.get(&(1, 1)).expect("batch queue");
        assert_eq!(batch.len(), 3);
        // The queue is capped at 65,535 sets; a larger request is HY000.
        let mut too_many = array_session();
        let parameters = vec![array_parameter(1, (1..=65_536).collect())];
        let reply = parameter_array_response(
            &mut too_many,
            1,
            1,
            1,
            query,
            &parameters,
            MAX_MESSAGE_SIZE,
            true,
        )
        .expect("array reply");
        let operation = operation_of(&reply);
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "HY000");
        assert!(operation.parameter_rows.is_empty());
    }

    #[test]
    fn parameter_array_reply_size_bound_returns_a_partial_array() {
        let query = "select name from customers where customer_id = ?";
        let parameters = vec![text_array_parameter(1, &["WARN", "WARN", "WARN", "WARN"])];
        let full = parameter_array_response(
            &mut array_session(),
            1,
            1,
            1,
            query,
            &parameters,
            MAX_MESSAGE_SIZE,
            true,
        )
        .expect("array reply");
        let full_operation = operation_of(&full);
        assert_eq!(full_operation.parameter_rows.len(), 4);
        assert_eq!(full_operation.parameter_rows[0].diagnostics.len(), 16);
        let bound = full.encoded_len() / 2;
        let mut session = array_session();
        let reply =
            parameter_array_response(&mut session, 1, 1, 1, query, &parameters, bound, true)
                .expect("array reply");
        let operation = operation_of(&reply);
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "HY000");
        assert!(!operation.parameter_rows.is_empty());
        assert!(operation.parameter_rows.len() < 4);
        assert!(
            operation
                .parameter_rows
                .iter()
                .all(|row| row.diagnostics.len() == 16)
        );
        let batch_len = session.batch_results.get(&(1, 1)).map_or(0, Vec::len);
        assert_eq!(batch_len, operation.parameter_rows.len() - 1);
    }

    #[test]
    fn parameter_array_withhold_switch_withholds_the_response_bit() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        guard.remove("MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS");
        assert!(parameter_arrays_advertised());
        guard.set("MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS", "1");
        assert!(!parameter_arrays_advertised());
    }

    #[test]
    fn parameter_array_forwarded_attribute_group_stays_hyc00() {
        let ids = [
            SQL_ATTR_PARAM_BIND_OFFSET_PTR,
            SQL_ATTR_PARAM_BIND_TYPE,
            SQL_ATTR_PARAM_OPERATION_PTR,
            SQL_ATTR_PARAM_STATUS_PTR,
            SQL_ATTR_PARAMS_PROCESSED_PTR,
            SQL_ATTR_PARAMSET_SIZE,
        ];
        let mut store = HashMap::new();
        for id in ids {
            assert!(matches!(
                set_attribute_value(&mut store, id, 2),
                AttributeOutcome::Failed("HYC00", _)
            ));
            assert!(matches!(
                get_attribute_value(&store, id, SQL_METADATA_ID_OFF),
                AttributeOutcome::Failed("HYC00", _)
            ));
        }
    }

    fn transaction_request(request_id: u64, body: request::Body) -> Request {
        Request {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        }
    }

    fn transaction_hello(state: &mut MockState, supports_transactions: bool) -> HelloResponse {
        let dispatch = state.dispatch(transaction_request(
            1,
            request::Body::Hello(flex_odbc_proto::HelloRequest {
                supports_transactions,
                ..Default::default()
            }),
        ));
        match dispatch.reply.body {
            Some(response::Body::Hello(hello)) => hello,
            None => panic!("expected a hello reply, got no reply"),
            Some(_) => panic!("expected a hello reply, got a different reply"),
        }
    }

    fn transaction_alloc_connect(state: &mut MockState, request_id: u64) -> u64 {
        let dispatch = state.dispatch(transaction_request(
            request_id,
            request::Body::AllocConnect(flex_odbc_proto::AllocConnectRequest {}),
        ));
        operation_of(&dispatch.reply).connection_id
    }

    fn transaction_connect(state: &mut MockState, request_id: u64, connection_id: u64) {
        let dispatch = state.dispatch(transaction_request(
            request_id,
            request::Body::Connect(ConnectRequest {
                connection_id,
                connection_string: "DSN=mock;".to_owned(),
                auth: None,
            }),
        ));
        assert!(operation_of(&dispatch.reply).success);
    }

    fn attribute_of(reply: &Response) -> &AttributeResponse {
        match reply.body.as_ref() {
            Some(response::Body::Attribute(attribute)) => attribute,
            _ => panic!("expected an attribute reply"),
        }
    }

    fn transaction_set_attribute(
        state: &mut MockState,
        request_id: u64,
        connection_id: u64,
        attribute: i32,
        value: u64,
    ) -> Response {
        state
            .dispatch(transaction_request(
                request_id,
                request::Body::SetAttribute(SetAttributeRequest {
                    scope: AttributeScope::Connection as i32,
                    connection_id,
                    statement_id: 0,
                    attribute,
                    value: Some(set_attribute_request::Value::Integer(value)),
                }),
            ))
            .reply
    }

    fn transaction_get_attribute(
        state: &mut MockState,
        request_id: u64,
        connection_id: u64,
        attribute: i32,
    ) -> Response {
        state
            .dispatch(transaction_request(
                request_id,
                request::Body::GetAttribute(GetAttributeRequest {
                    scope: AttributeScope::Connection as i32,
                    connection_id,
                    statement_id: 0,
                    attribute,
                }),
            ))
            .reply
    }

    fn transaction_end_tran(
        state: &mut MockState,
        request_id: u64,
        connection_id: u64,
        operation: i32,
    ) -> Response {
        state
            .dispatch(transaction_request(
                request_id,
                request::Body::EndTran(EndTranRequest {
                    connection_id,
                    operation,
                }),
            ))
            .reply
    }

    fn transaction_exec_direct(
        state: &mut MockState,
        request_id: u64,
        connection_id: u64,
        statement_id: u64,
        query: &str,
    ) -> Response {
        state
            .dispatch(transaction_request(
                request_id,
                request::Body::ExecDirect(ExecDirectRequest {
                    connection_id,
                    statement_id,
                    query: query.to_owned(),
                    parameters: Vec::new(),
                    static_cursor: false,
                    row_limit: 0,
                    max_rows: 0,
                    max_bytes: 0,
                }),
            ))
            .reply
    }

    fn transaction_disconnect(
        state: &mut MockState,
        request_id: u64,
        connection_id: u64,
    ) -> Response {
        state
            .dispatch(transaction_request(
                request_id,
                request::Body::Disconnect(flex_odbc_proto::DisconnectRequest { connection_id }),
            ))
            .reply
    }

    fn transaction_state(mode: &str) -> (MockState, u64) {
        let mut state = MockState::new(mode.to_owned(), HangMode::Bounded, Vec::new());
        let hello = transaction_hello(&mut state, true);
        assert!(hello.supports_transactions);
        let connection_id = transaction_alloc_connect(&mut state, 2);
        transaction_connect(&mut state, 3, connection_id);
        (state, connection_id)
    }

    #[test]
    fn transaction_hello_advertises_bit_23_only_with_mode_and_host_bit() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        guard.remove("MOCK_SIDECAR_TRANSACTIONS");
        guard.remove("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE");
        let mut state = MockState::new("ok".to_owned(), HangMode::Bounded, Vec::new());
        let hello = transaction_hello(&mut state, true);
        assert!(!hello.supports_transactions);
        assert!(hello.supports_txn_capable);

        guard.set("MOCK_SIDECAR_TRANSACTIONS", "1");
        let hello = transaction_hello(&mut state, false);
        assert!(!hello.supports_transactions);
        assert!(hello.supports_txn_capable);
        let hello = transaction_hello(&mut state, true);
        assert!(hello.supports_transactions);
        assert!(hello.supports_txn_capable);

        guard.set("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE", "1");
        let hello = transaction_hello(&mut state, true);
        assert!(hello.supports_transactions);
        assert!(!hello.supports_txn_capable);
    }

    #[test]
    fn transaction_mode_without_host_bit_behaves_as_default() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        guard.set("MOCK_SIDECAR_TRANSACTIONS", "1");
        guard.remove("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE");
        let mut state = MockState::new("ok".to_owned(), HangMode::Bounded, Vec::new());
        let hello = transaction_hello(&mut state, false);
        assert!(!hello.supports_transactions);
        let connection_id = transaction_alloc_connect(&mut state, 2);
        transaction_connect(&mut state, 3, connection_id);
        let info = state
            .dispatch(transaction_request(
                4,
                request::Body::GetInfo(flex_odbc_proto::GetInfoRequest {
                    connection_id,
                    info_type: 46,
                }),
            ))
            .reply;
        match info.body {
            Some(response::Body::GetInfo(reply)) => {
                assert_eq!(reply.value, Some(get_info_response::Value::Number(0)));
            }
            None => panic!("expected a get_info reply, got no reply"),
            Some(_) => panic!("expected a get_info reply, got a different reply"),
        }
        let off = transaction_set_attribute(&mut state, 5, connection_id, SQL_ATTR_AUTOCOMMIT, 0);
        assert_eq!(attribute_of(&off).sql_state, "HYC00");
        let get = transaction_get_attribute(&mut state, 6, connection_id, SQL_ATTR_AUTOCOMMIT);
        assert_eq!(
            attribute_of(&get).value,
            Some(attribute_response::Value::Integer(SQL_AUTOCOMMIT_ON))
        );
        let end_tran = transaction_end_tran(&mut state, 7, connection_id, 1);
        assert_eq!(operation_of(&end_tran).sql_state, "HYC00");
    }

    #[test]
    fn transaction_request_name_and_unimplemented_mapping() {
        let body = request::Body::EndTran(EndTranRequest {
            connection_id: 1,
            operation: 1,
        });
        assert_eq!(request_name(&body), "end_tran");
        let reply = unimplemented_reply(7, &body, &["SQLEndTran".to_owned()])
            .expect("SQLEndTran is mapped");
        assert_eq!(operation_of(&reply).sql_state, "HYC00");
        assert!(unimplemented_reply(7, &body, &[]).is_none());
    }

    #[test]
    fn transaction_attribute_policy_in_and_out_of_mode() {
        let mut store = ConnectionAttributeStore::default();
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_AUTOCOMMIT,
                set_attribute_request::Value::Integer(SQL_AUTOCOMMIT_OFF),
                false,
            ),
            ConnectionAttributeOutcome::Failed("HYC00", _)
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_AUTOCOMMIT,
                set_attribute_request::Value::Integer(SQL_AUTOCOMMIT_ON),
                false,
            ),
            ConnectionAttributeOutcome::Ok(None)
        ));
        assert!(matches!(
            get_connection_attribute_value(&store, SQL_ATTR_AUTOCOMMIT),
            ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(
                SQL_AUTOCOMMIT_ON
            )))
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_TXN_ISOLATION,
                set_attribute_request::Value::Integer(SQL_TXN_SERIALIZABLE),
                false,
            ),
            ConnectionAttributeOutcome::Failed("HYC00", _)
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_TXN_ISOLATION,
                set_attribute_request::Value::Integer(99),
                false,
            ),
            ConnectionAttributeOutcome::Failed("HY024", _)
        ));

        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_AUTOCOMMIT,
                set_attribute_request::Value::Integer(SQL_AUTOCOMMIT_OFF),
                true,
            ),
            ConnectionAttributeOutcome::Ok(None)
        ));
        assert!(matches!(
            get_connection_attribute_value(&store, SQL_ATTR_AUTOCOMMIT),
            ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(
                SQL_AUTOCOMMIT_OFF
            )))
        ));
        store.in_transaction = true;
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_TXN_ISOLATION,
                set_attribute_request::Value::Integer(SQL_TXN_READ_COMMITTED),
                true,
            ),
            ConnectionAttributeOutcome::Failed("HY011", _)
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_AUTOCOMMIT,
                set_attribute_request::Value::Integer(SQL_AUTOCOMMIT_ON),
                true,
            ),
            ConnectionAttributeOutcome::Ok(None)
        ));
        assert!(!store.in_transaction);
        assert!(matches!(
            get_connection_attribute_value(&store, SQL_ATTR_AUTOCOMMIT),
            ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(
                SQL_AUTOCOMMIT_ON
            )))
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_TXN_ISOLATION,
                set_attribute_request::Value::Integer(SQL_TXN_READ_COMMITTED),
                true,
            ),
            ConnectionAttributeOutcome::Ok(None)
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_TXN_ISOLATION,
                set_attribute_request::Value::Integer(SQL_TXN_READ_UNCOMMITTED),
                true,
            ),
            ConnectionAttributeOutcome::Failed("HYC00", _)
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_TXN_ISOLATION,
                set_attribute_request::Value::Integer(99),
                true,
            ),
            ConnectionAttributeOutcome::Failed("HY024", _)
        ));
        assert!(matches!(
            get_connection_attribute_value(&store, SQL_ATTR_TXN_ISOLATION),
            ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(
                SQL_TXN_READ_COMMITTED
            )))
        ));
    }

    #[test]
    fn transaction_in_transaction_transitions() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        guard.set("MOCK_SIDECAR_TRANSACTIONS", "1");
        guard.remove("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE");
        guard.remove("MOCK_SIDECAR_MODE");
        guard.remove("MOCK_SIDECAR_SQLSTATE");
        guard.remove("MOCK_SIDECAR_MESSAGE");
        guard.remove("MOCK_SIDECAR_END_TRAN_NO_DATA");
        guard.remove("MOCK_SIDECAR_END_TRAN_UNEXPECTED");
        let (mut state, connection_id) = transaction_state("ok");
        let query = "select customer_id, name from customers order by customer_id";

        // Autocommit ON: a successful execute does not open a transaction.
        let reply = transaction_exec_direct(&mut state, 10, connection_id, 1, query);
        assert!(operation_of(&reply).success);
        assert!(
            !state
                .session
                .connection_attributes
                .get(&connection_id)
                .expect("store")
                .in_transaction
        );

        let reply = transaction_set_attribute(
            &mut state,
            11,
            connection_id,
            SQL_ATTR_AUTOCOMMIT,
            SQL_AUTOCOMMIT_OFF,
        );
        assert!(attribute_of(&reply).success);
        let reply = transaction_exec_direct(&mut state, 12, connection_id, 1, query);
        assert!(operation_of(&reply).success);
        assert!(
            state
                .session
                .connection_attributes
                .get(&connection_id)
                .expect("store")
                .in_transaction
        );
        let reply = transaction_end_tran(&mut state, 13, connection_id, 1);
        assert!(operation_of(&reply).success);
        assert!(
            !state
                .session
                .connection_attributes
                .get(&connection_id)
                .expect("store")
                .in_transaction
        );

        // A prepared execute opens a transaction; rollback clears it.
        let prepare = state
            .dispatch(transaction_request(
                14,
                request::Body::Prepare(flex_odbc_proto::PrepareRequest {
                    connection_id,
                    statement_id: 1,
                    query: query.to_owned(),
                }),
            ))
            .reply;
        assert!(operation_of(&prepare).success);
        let execute = state
            .dispatch(transaction_request(
                15,
                request::Body::Execute(flex_odbc_proto::ExecuteRequest {
                    connection_id,
                    statement_id: 1,
                    parameters: Vec::new(),
                    static_cursor: false,
                    row_limit: 0,
                    max_rows: 0,
                    max_bytes: 0,
                }),
            ))
            .reply;
        assert!(operation_of(&execute).success);
        assert!(
            state
                .session
                .connection_attributes
                .get(&connection_id)
                .expect("store")
                .in_transaction
        );
        let reply = transaction_end_tran(&mut state, 16, connection_id, 2);
        assert!(operation_of(&reply).success);
        assert!(
            !state
                .session
                .connection_attributes
                .get(&connection_id)
                .expect("store")
                .in_transaction
        );

        // A failure fixture leaves the open transaction unchanged.
        state.mode = "end-tran-fail".to_owned();
        guard.set("MOCK_SIDECAR_SQLSTATE", "40001");
        guard.set("MOCK_SIDECAR_MESSAGE", "serialization failure");
        let reply = transaction_exec_direct(&mut state, 17, connection_id, 1, query);
        assert!(operation_of(&reply).success);
        let reply = transaction_end_tran(&mut state, 18, connection_id, 1);
        let operation = operation_of(&reply);
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "40001");
        assert_eq!(operation.error_message, "serialization failure");
        assert!(
            state
                .session
                .connection_attributes
                .get(&connection_id)
                .expect("store")
                .in_transaction
        );
    }

    #[test]
    fn transaction_end_tran_fixtures() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        guard.set("MOCK_SIDECAR_TRANSACTIONS", "1");
        guard.remove("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE");
        guard.remove("MOCK_SIDECAR_MODE");
        guard.remove("MOCK_SIDECAR_SQLSTATE");
        guard.remove("MOCK_SIDECAR_MESSAGE");
        guard.remove("MOCK_SIDECAR_END_TRAN_NO_DATA");
        guard.remove("MOCK_SIDECAR_END_TRAN_UNEXPECTED");
        let (mut state, connection_id) = transaction_state("ok");

        let reply = transaction_end_tran(&mut state, 10, connection_id, 0);
        assert_eq!(operation_of(&reply).sql_state, "HY012");
        let reply = transaction_end_tran(&mut state, 11, connection_id, 99);
        assert_eq!(operation_of(&reply).sql_state, "HY012");
        let reply = transaction_end_tran(&mut state, 12, 999, 1);
        assert_eq!(operation_of(&reply).sql_state, "HY000");

        // A successful commit with no transaction open is a no-op success.
        let reply = transaction_end_tran(&mut state, 13, connection_id, 1);
        assert!(operation_of(&reply).success);

        // The failure fixture uses the shared SQLSTATE/MESSAGE switches.
        state.mode = "end-tran-fail".to_owned();
        guard.set("MOCK_SIDECAR_SQLSTATE", "HYC00");
        guard.set("MOCK_SIDECAR_MESSAGE", "rollback unsupported");
        let reply = transaction_end_tran(&mut state, 14, connection_id, 2);
        let operation = operation_of(&reply);
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "HYC00");
        assert_eq!(operation.error_message, "rollback unsupported");
        state.mode = "ok".to_owned();

        guard.set("MOCK_SIDECAR_END_TRAN_NO_DATA", "1");
        let reply = transaction_end_tran(&mut state, 15, connection_id, 1);
        let operation = operation_of(&reply);
        assert!(!operation.success);
        assert_eq!(operation.status, OperationStatus::NoData as i32);
        guard.remove("MOCK_SIDECAR_END_TRAN_NO_DATA");

        guard.set("MOCK_SIDECAR_END_TRAN_UNEXPECTED", "1");
        let reply = transaction_end_tran(&mut state, 16, connection_id, 1);
        assert!(matches!(reply.body, Some(response::Body::GetInfo(_))));
        guard.remove("MOCK_SIDECAR_END_TRAN_UNEXPECTED");

        // A closed connection is 08003.
        let reply = transaction_disconnect(&mut state, 17, connection_id);
        assert!(operation_of(&reply).success);
        let reply = transaction_end_tran(&mut state, 18, connection_id, 1);
        assert_eq!(operation_of(&reply).sql_state, "08003");

        // Without transaction support active the request is HYC00.
        guard.remove("MOCK_SIDECAR_TRANSACTIONS");
        let mut default_state = MockState::new("ok".to_owned(), HangMode::Bounded, Vec::new());
        let hello = transaction_hello(&mut default_state, true);
        assert!(!hello.supports_transactions);
        let default_connection = transaction_alloc_connect(&mut default_state, 2);
        transaction_connect(&mut default_state, 3, default_connection);
        let reply = transaction_end_tran(&mut default_state, 4, default_connection, 1);
        assert_eq!(operation_of(&reply).sql_state, "HYC00");
    }

    #[test]
    fn transaction_disconnect_25000_keeps_connection_and_store() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        guard.set("MOCK_SIDECAR_TRANSACTIONS", "1");
        guard.remove("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE");
        guard.remove("MOCK_SIDECAR_MODE");
        let (mut state, connection_id) = transaction_state("ok");
        let query = "select customer_id, name from customers order by customer_id";

        // Autocommit OFF with no transaction open disconnects normally.
        let reply = transaction_set_attribute(
            &mut state,
            10,
            connection_id,
            SQL_ATTR_AUTOCOMMIT,
            SQL_AUTOCOMMIT_OFF,
        );
        assert!(attribute_of(&reply).success);
        let reply = transaction_disconnect(&mut state, 11, connection_id);
        assert!(operation_of(&reply).success);
        assert_eq!(state.session.connections.get(&connection_id), Some(&false));
        let store = state
            .session
            .connection_attributes
            .get(&connection_id)
            .expect("store survives disconnect");
        assert_eq!(store.autocommit(), SQL_AUTOCOMMIT_ON);
        assert!(!store.in_transaction);

        // Reconnect and open a transaction: disconnect answers 25000 and keeps
        // the connection and its store intact.
        transaction_connect(&mut state, 12, connection_id);
        let reply = transaction_set_attribute(
            &mut state,
            13,
            connection_id,
            SQL_ATTR_AUTOCOMMIT,
            SQL_AUTOCOMMIT_OFF,
        );
        assert!(attribute_of(&reply).success);
        let reply = transaction_exec_direct(&mut state, 14, connection_id, 1, query);
        assert!(operation_of(&reply).success);
        let reply = transaction_disconnect(&mut state, 15, connection_id);
        let operation = operation_of(&reply);
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "25000");
        assert_eq!(state.session.connections.get(&connection_id), Some(&true));
        let store = state
            .session
            .connection_attributes
            .get(&connection_id)
            .expect("store");
        assert_eq!(store.autocommit(), SQL_AUTOCOMMIT_OFF);
        assert!(store.in_transaction);

        // A repeated disconnect is still 25000.
        let reply = transaction_disconnect(&mut state, 16, connection_id);
        assert_eq!(operation_of(&reply).sql_state, "25000");

        // Commit clears the transaction; disconnect then succeeds and resets
        // the store.
        let reply = transaction_end_tran(&mut state, 17, connection_id, 1);
        assert!(operation_of(&reply).success);
        let reply = transaction_disconnect(&mut state, 18, connection_id);
        assert!(operation_of(&reply).success);
        assert_eq!(state.session.connections.get(&connection_id), Some(&false));
        let store = state
            .session
            .connection_attributes
            .get(&connection_id)
            .expect("store");
        assert_eq!(store.autocommit(), SQL_AUTOCOMMIT_ON);
        assert!(!store.in_transaction);
    }

    fn metadata_set_attribute(
        state: &mut MockState,
        request_id: u64,
        scope: AttributeScope,
        connection_id: u64,
        statement_id: u64,
        value: u64,
    ) -> Response {
        state
            .dispatch(transaction_request(
                request_id,
                request::Body::SetAttribute(SetAttributeRequest {
                    scope: scope as i32,
                    connection_id,
                    statement_id,
                    attribute: SQL_ATTR_METADATA_ID,
                    value: Some(set_attribute_request::Value::Integer(value)),
                }),
            ))
            .reply
    }

    fn metadata_get_attribute(
        state: &mut MockState,
        request_id: u64,
        scope: AttributeScope,
        connection_id: u64,
        statement_id: u64,
    ) -> Response {
        state
            .dispatch(transaction_request(
                request_id,
                request::Body::GetAttribute(GetAttributeRequest {
                    scope: scope as i32,
                    connection_id,
                    statement_id,
                    attribute: SQL_ATTR_METADATA_ID,
                }),
            ))
            .reply
    }

    fn metadata_get_tables(
        state: &mut MockState,
        request_id: u64,
        connection_id: u64,
        statement_id: u64,
        catalog: Option<&str>,
        schema: Option<&str>,
        table: Option<&str>,
    ) -> Response {
        state
            .dispatch(transaction_request(
                request_id,
                request::Body::GetTables(flex_odbc_proto::GetTablesRequest {
                    connection_id,
                    statement_id,
                    catalog: catalog.map(str::to_owned),
                    schema: schema.map(str::to_owned),
                    table: table.map(str::to_owned),
                    table_type: None,
                    max_rows: 500,
                    max_bytes: 4_194_304,
                }),
            ))
            .reply
    }

    fn metadata_attribute_integer(reply: &Response) -> u64 {
        match reply.body.as_ref() {
            Some(response::Body::Attribute(attribute)) if attribute.success => {
                match &attribute.value {
                    Some(attribute_response::Value::Integer(value)) => *value,
                    _ => panic!("expected an integer attribute value"),
                }
            }
            _ => panic!("expected a successful attribute reply"),
        }
    }

    fn metadata_tables_rows(reply: &Response) -> usize {
        let operation = operation_of(reply);
        assert!(
            operation.success,
            "tables reply failed: {} {}",
            operation.sql_state, operation.error_message
        );
        operation.page.as_ref().map_or(0, |page| page.rows.len())
    }

    #[test]
    fn metadata_id_scope_resolution_and_catalog_dispatch() {
        let mut state = MockState::new("ok".to_owned(), HangMode::Bounded, Vec::new());
        let connection_id = transaction_alloc_connect(&mut state, 1);
        transaction_connect(&mut state, 2, connection_id);

        // Defaults to SQL_FALSE at both scopes.
        let reply =
            metadata_get_attribute(&mut state, 3, AttributeScope::Connection, connection_id, 0);
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_OFF);
        let reply =
            metadata_get_attribute(&mut state, 4, AttributeScope::Statement, connection_id, 1);
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_OFF);

        // Connection SQL_TRUE applies to a statement with no override.
        let reply = metadata_set_attribute(
            &mut state,
            5,
            AttributeScope::Connection,
            connection_id,
            0,
            SQL_METADATA_ID_ON,
        );
        assert!(matches!(
            reply.body.as_ref(),
            Some(response::Body::Attribute(attribute)) if attribute.success
        ));
        let reply =
            metadata_get_attribute(&mut state, 6, AttributeScope::Statement, connection_id, 1);
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_ON);
        let reply = metadata_get_tables(
            &mut state,
            7,
            connection_id,
            1,
            Some("FLEX_ODBC_TEST"),
            Some("DBO"),
            Some("CUSTOMERS"),
        );
        assert_eq!(metadata_tables_rows(&reply), 1);

        // Statement SQL_FALSE overrides the connection value.
        let reply = metadata_set_attribute(
            &mut state,
            8,
            AttributeScope::Statement,
            connection_id,
            1,
            SQL_METADATA_ID_OFF,
        );
        assert!(matches!(
            reply.body.as_ref(),
            Some(response::Body::Attribute(attribute)) if attribute.success
        ));
        let reply =
            metadata_get_attribute(&mut state, 9, AttributeScope::Statement, connection_id, 1);
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_OFF);
        let reply = metadata_get_tables(
            &mut state,
            10,
            connection_id,
            1,
            Some("flex_odbc_test"),
            Some("dbo"),
            Some("order_"),
        );
        assert_eq!(metadata_tables_rows(&reply), 1);
        state.dispatch(transaction_request(
            30,
            request::Body::FreeCursor(flex_odbc_proto::FreeCursorRequest {
                connection_id,
                statement_id: 1,
            }),
        ));

        // A separate statement-level SQL_TRUE overrides a connection SQL_FALSE.
        let reply = metadata_set_attribute(
            &mut state,
            11,
            AttributeScope::Connection,
            connection_id,
            0,
            SQL_METADATA_ID_OFF,
        );
        assert!(matches!(
            reply.body.as_ref(),
            Some(response::Body::Attribute(attribute)) if attribute.success
        ));
        let reply = metadata_set_attribute(
            &mut state,
            12,
            AttributeScope::Statement,
            connection_id,
            2,
            SQL_METADATA_ID_ON,
        );
        assert!(matches!(
            reply.body.as_ref(),
            Some(response::Body::Attribute(attribute)) if attribute.success
        ));
        let reply =
            metadata_get_attribute(&mut state, 13, AttributeScope::Statement, connection_id, 2);
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_ON);
        let reply = metadata_get_tables(
            &mut state,
            14,
            connection_id,
            2,
            Some("FLEX_ODBC_TEST"),
            Some("OTHER"),
            Some("CUSTOMERS"),
        );
        assert_eq!(metadata_tables_rows(&reply), 0);
        let reply = metadata_get_tables(
            &mut state,
            15,
            connection_id,
            2,
            Some("FLEX_ODBC_TEST"),
            Some("DBO"),
            Some("CUSTOMERS"),
        );
        assert_eq!(metadata_tables_rows(&reply), 1);

        // A null identifier while effective SQL_TRUE is HY009 from the sidecar.
        let reply = metadata_get_tables(
            &mut state,
            16,
            connection_id,
            2,
            None,
            Some("DBO"),
            Some("CUSTOMERS"),
        );
        let operation = operation_of(&reply);
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "HY009");

        // An invalid value is HY024 and leaves the stored value unchanged.
        let reply = metadata_set_attribute(
            &mut state,
            17,
            AttributeScope::Statement,
            connection_id,
            2,
            2,
        );
        assert!(matches!(
            reply.body.as_ref(),
            Some(response::Body::Attribute(attribute))
                if !attribute.success && attribute.sql_state == "HY024"
        ));
        let reply =
            metadata_get_attribute(&mut state, 18, AttributeScope::Statement, connection_id, 2);
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_ON);

        // Connection scope survives disconnect; statement overrides are cleared.
        let reply = metadata_set_attribute(
            &mut state,
            19,
            AttributeScope::Connection,
            connection_id,
            0,
            SQL_METADATA_ID_ON,
        );
        assert!(matches!(
            reply.body.as_ref(),
            Some(response::Body::Attribute(attribute)) if attribute.success
        ));
        let reply = transaction_disconnect(&mut state, 20, connection_id);
        assert!(operation_of(&reply).success);
        let reply =
            metadata_get_attribute(&mut state, 21, AttributeScope::Connection, connection_id, 0);
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_ON);
        transaction_connect(&mut state, 22, connection_id);
        let reply =
            metadata_get_attribute(&mut state, 23, AttributeScope::Statement, connection_id, 2);
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_ON);

        // Freeing the statement discards its override.
        let reply = metadata_set_attribute(
            &mut state,
            24,
            AttributeScope::Statement,
            connection_id,
            2,
            SQL_METADATA_ID_OFF,
        );
        assert!(matches!(
            reply.body.as_ref(),
            Some(response::Body::Attribute(attribute)) if attribute.success
        ));
        state.dispatch(transaction_request(
            25,
            request::Body::FreeStmt(flex_odbc_proto::FreeStmtRequest {
                connection_id,
                statement_id: 2,
            }),
        ));
        let reply =
            metadata_get_attribute(&mut state, 26, AttributeScope::Statement, connection_id, 2);
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_ON);

        // Freeing the connection discards the connection store.
        state.dispatch(transaction_request(
            27,
            request::Body::FreeConnect(flex_odbc_proto::FreeConnectRequest { connection_id }),
        ));
        let next_connection_id = transaction_alloc_connect(&mut state, 28);
        let reply = metadata_get_attribute(
            &mut state,
            29,
            AttributeScope::Connection,
            next_connection_id,
            0,
        );
        assert_eq!(metadata_attribute_integer(&reply), SQL_METADATA_ID_OFF);
    }
}
