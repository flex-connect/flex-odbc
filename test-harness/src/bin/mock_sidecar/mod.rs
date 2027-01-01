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
//! fails with `HY008`, while a non-matching cancel is also acknowledged with
//! `success` and no SQLSTATE.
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
//! non-matching cancel is acknowledged with `success` in the mock's own handler.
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
//! `MOCK_SIDECAR_TRANSACTIONS=1` enables transaction mode (ADR 0036 decision 7) when the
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

use std::collections::{HashMap, HashSet};
use std::io::Write;
#[cfg(test)]
use std::sync::atomic::Ordering;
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
mod mode;

use handlers::attributes::*;
use handlers::auth::*;
use handlers::catalog::*;
use handlers::info::*;
use handlers::reply::*;
use handlers::statement::*;
use handlers::type_info::*;
use mode::*;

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
/// The seven-column descriptor-field IRD metadata probe, with no rows.
const DESCRIPTOR_COLUMNS_QUERY: &str = "select customer_id, name, country, credit_limit, active, created_at, rating from customers where 1 = 0";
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
    // no rows for the `where 1 = 0` execute. The dialect-neutral host leaves
    // the bracketed identifier unchanged (ADR 0043 decision 1).
    GoldenCase {
        sql: "select name as [café😀] from customers where 1 = 0",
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
        sql: "select name as [😀ab] from customers where 1 = 0",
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

/// Write `lines` as newline-terminated lines to `path` in one append while
/// holding the process-global report lock.
fn append_report_lines(path: &str, lines: &[String]) {
    let mut buffer = String::new();
    for line in lines {
        buffer.push_str(line);
        buffer.push('\n');
    }
    let _guard = REPORT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    drop(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| file.write_all(buffer.as_bytes())),
    );
}

/// Append one line to `path` while holding the process-global report lock.
pub(crate) fn append_report_line(path: &str, line: &str) {
    append_report_lines(path, &[line.to_owned()]);
}

/// Append one diagnostic line to the report file when one is configured.
pub(crate) fn report_line(line: &str) {
    report_lines(&[line.to_owned()]);
}

/// Append several diagnostic lines to the report file in one locked write.
pub(crate) fn report_lines(lines: &[String]) {
    if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
        append_report_lines(&report, lines);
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
    request_operation(body).wire_name()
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
    /// A request carrying `Parameter.values` without it is `HY000` (ADR 0029 decision 5).
    host_supports_parameter_arrays: bool,
    /// Whether the host advertised `HelloRequest.supports_transactions`
    /// (ADR 0036 decision 1). Transaction mode is active only when this and
    /// `MOCK_SIDECAR_TRANSACTIONS` are both set.
    host_supports_transactions: bool,
    /// `MOCK_SIDECAR_MODE=connect-fail-once`: whether this process lifetime has
    /// already returned its one failure reply.
    connect_fail_once_used: bool,
    /// Test-only per-connection statement tracker (MEM017-disconnect-frees-statements-contract): distinct statement
    /// ids seen since the connection's most recent successful `connect`, and
    /// those still open. It is never on the wire; a successful
    /// `disconnect`/`free_connect` reports its counts.
    statement_tracker: HashMap<u64, StatementTracker>,
}

/// Test-only statement population tracker for one connection (MEM017-disconnect-frees-statements-contract).
#[derive(Default)]
struct StatementTracker {
    opened: HashSet<u64>,
    open: HashSet<u64>,
}

/// The per-connection forwarded attribute store: integer/pointer values plus
/// the one character-valued attribute. In transaction mode it also carries the
/// open-transaction flag (ADR 0036 decision 3); the autocommit flag lives in `integers`.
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
            statement_tracker: HashMap::new(),
        }
    }

    /// Start an empty statement tracker for a newly allocated connection.
    fn init_statement_tracker(&mut self, connection_id: u64) {
        self.statement_tracker
            .insert(connection_id, StatementTracker::default());
    }

    /// A successful `connect` resets the connection's statement counts.
    fn reset_statement_tracker(&mut self, connection_id: u64) {
        if self.connections.contains_key(&connection_id) {
            self.statement_tracker
                .insert(connection_id, StatementTracker::default());
        }
    }

    /// Record a statement seen on an open connection (test-only counter).
    fn record_statement(&mut self, connection_id: u64, statement_id: u64) {
        if self.connections.get(&connection_id) != Some(&true) {
            return;
        }
        let tracker = self.statement_tracker.entry(connection_id).or_default();
        tracker.opened.insert(statement_id);
        tracker.open.insert(statement_id);
    }

    /// A `free_stmt` closes the statement; `opened` keeps it for the count.
    fn close_statement(&mut self, connection_id: u64, statement_id: u64) {
        if let Some(tracker) = self.statement_tracker.get_mut(&connection_id) {
            tracker.open.remove(&statement_id);
        }
    }

    /// A successful `disconnect` clears the open set but keeps `opened`, and
    /// returns `(opened, open)` counts for the report line.
    fn release_statements_on_disconnect(&mut self, connection_id: u64) -> (usize, usize) {
        match self.statement_tracker.get_mut(&connection_id) {
            Some(tracker) => {
                tracker.open.clear();
                (tracker.opened.len(), tracker.open.len())
            }
            None => (0, 0),
        }
    }

    /// A `free_connect` drops the connection's tracker and returns
    /// `(opened, 0)` counts for the report line.
    fn release_statements_on_free_connect(&mut self, connection_id: u64) -> (usize, usize) {
        self.statement_tracker
            .remove(&connection_id)
            .map_or((0, 0), |tracker| (tracker.opened.len(), 0))
    }

    /// Whether transaction mode is active for this session: the fixture mode
    /// is on and the host advertised the request bit (ADR 0036 decision 1).
    fn transactions_active(&self) -> bool {
        transactions_mode() && self.host_supports_transactions
    }

    /// A successful execute or exec-direct in manual-commit mode opens a
    /// transaction (ADR 0036 decision 3).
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

/// The per-session mock state.
struct MockState {
    mode: Mode,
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
    fn new(mode: Mode, hang: HangMode, get_info_values: Vec<GetInfoValue>) -> Self {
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
        GRPC_USAGE, GetInfoValue, HangMode, MockState, Mode, Request, env_flag, env_list, env_var,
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

        let mode = Mode::parse(&env_var("MOCK_SIDECAR_MODE").unwrap_or_else(|| "ok".to_owned()));
        let get_info_values = match get_info_values_fixture() {
            Ok(values) => values,
            Err(message) => usage_error(&message),
        };
        if mode.is_close() {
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
        mode: Mode,
        exit_on_free_env: bool,
        get_info_values: Vec<GetInfoValue>,
    }

    impl SessionFactory for MockFactory {
        type Session = MockSession;

        fn create(&self) -> Result<Self::Session, String> {
            Ok(MockSession {
                state: MockState::new(self.mode, HangMode::Bounded, self.get_info_values.clone()),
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
            if self.state.mode.is_cancel_scan()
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
            if dispatch.free_env && self.exit_on_free_env && !self.state.mode.is_hang_all() {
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
        assert!(!Mode::parse("ok").raw_sql_advertised());
        assert!(Mode::parse("raw-sql").raw_sql_advertised());
        assert!(!Mode::parse("bench").raw_sql_advertised());
        assert!(!Mode::parse("").raw_sql_advertised());
    }

    #[test]
    fn mode_parser_maps_every_documented_and_handled_string() {
        let cases = [
            ("ok", Mode::Ok),
            ("raw-sql", Mode::RawSql),
            ("bench", Mode::Bench),
            ("bench-floor", Mode::BenchFloor),
            ("fail", Mode::Fail),
            ("connect-fail-once", Mode::ConnectFailOnce),
            ("connect-success-with-info", Mode::ConnectSuccessWithInfo),
            ("exec-fail", Mode::ExecFail),
            ("exec-no-data", Mode::ExecNoData),
            ("exec-success-with-info", Mode::ExecSuccessWithInfo),
            (
                "exec-success-with-info-affected",
                Mode::ExecSuccessWithInfoAffected,
            ),
            (
                "exec-affected-rows-overflow",
                Mode::ExecAffectedRowsOverflow,
            ),
            ("execute-fail", Mode::ExecuteFail),
            ("execute-no-data", Mode::ExecuteNoData),
            (
                "execute-malformed-static-page",
                Mode::ExecuteMalformedStaticPage,
            ),
            ("prepare-fail", Mode::PrepareFail),
            ("static-malformed-row-count", Mode::StaticMalformedRowCount),
            ("static-malformed-first-row", Mode::StaticMalformedFirstRow),
            ("exec-malformed-cell", Mode::ExecMalformedCell),
            ("tables-fail", Mode::TablesFail),
            ("tables-no-result", Mode::TablesNoResult),
            ("tables-no-result-with-info", Mode::TablesNoResultWithInfo),
            ("tables-no-page", Mode::TablesNoPage),
            ("columns-fail", Mode::ColumnsFail),
            ("columns-no-result", Mode::ColumnsNoResult),
            ("columns-no-result-with-info", Mode::ColumnsNoResultWithInfo),
            ("columns-no-page", Mode::ColumnsNoPage),
            ("columns-batches", Mode::ColumnsBatches),
            ("primary-keys-fail", Mode::PrimaryKeysFail),
            ("foreign-keys-fail", Mode::ForeignKeysFail),
            ("statistics-fail", Mode::StatisticsFail),
            ("special-columns-fail", Mode::SpecialColumnsFail),
            ("procedures-fail", Mode::ProceduresFail),
            ("table-privileges-fail", Mode::TablePrivilegesFail),
            ("column-privileges-fail", Mode::ColumnPrivilegesFail),
            ("procedure-columns-fail", Mode::ProcedureColumnsFail),
            ("type-info-fail", Mode::TypeInfoFail),
            ("type-info-no-result", Mode::TypeInfoNoResult),
            ("type-info-no-page", Mode::TypeInfoNoPage),
            ("type-info-malformed-page", Mode::TypeInfoMalformedPage),
            (
                "type-info-malformed-static-page",
                Mode::TypeInfoMalformedStaticPage,
            ),
            ("type-info-wrong-body", Mode::TypeInfoWrongBody),
            ("type-info-distinct", Mode::TypeInfoDistinct),
            ("type-info-static", Mode::TypeInfoStatic),
            ("type-info-extra-column", Mode::TypeInfoExtraColumn),
            ("type-info-warn", Mode::TypeInfoWarn),
            ("get-info-fail", Mode::GetInfoFail),
            ("get-info-malformed", Mode::GetInfoMalformed),
            ("browse-fail", Mode::BrowseFail),
            ("browse-wrong-body", Mode::BrowseWrongBody),
            ("browse-die", Mode::BrowseDie),
            ("wrong-request-id", Mode::WrongRequestId),
            ("no-response-body", Mode::NoResponseBody),
            ("alloc-env-fail", Mode::AllocEnvFail),
            ("bad-version", Mode::BadVersion),
            ("die-after-env", Mode::DieAfterEnv),
            ("die-after-connect", Mode::DieAfterConnect),
            ("die-after-prepare", Mode::DieAfterPrepare),
            ("die-after-execute", Mode::DieAfterExecute),
            ("more-results-fail", Mode::MoreResultsFail),
            ("more-results-wrong-body", Mode::MoreResultsWrongBody),
            ("more-results-empty", Mode::MoreResultsEmpty),
            ("free-stmt-fail", Mode::FreeStmtFail),
            ("free-cursor-fail", Mode::FreeCursorFail),
            ("free-connect-fail", Mode::FreeConnectFail),
            (
                "disconnect-and-free-connect-fail",
                Mode::DisconnectAndFreeConnectFail,
            ),
            ("disconnect-wrong-body", Mode::DisconnectWrongBody),
            ("disconnect-fail", Mode::DisconnectFail),
            ("fetch-batches", Mode::FetchBatches),
            ("fetch-wrong-body", Mode::FetchWrongBody),
            ("fetch-success-no-page", Mode::FetchSuccessNoPage),
            ("exec-direct-wrong-body", Mode::ExecDirectWrongBody),
            ("describe-param-malformed", Mode::DescribeParamMalformed),
            ("slow", Mode::Slow),
            ("set-attribute-fail", Mode::SetAttributeFail),
            ("get-attribute-fail", Mode::GetAttributeFail),
            ("end-tran-fail", Mode::EndTranFail),
            ("no-static-cursor", Mode::NoStaticCursor),
            ("no-bookmarks", Mode::NoBookmarks),
            ("no-output-parameters", Mode::NoOutputParameters),
            ("set-pos", Mode::SetPos),
            ("bulk", Mode::Bulk),
            ("cancel-hang", Mode::CancelHang),
            ("cancel-scan", Mode::CancelScan),
            ("cancel-exec-direct", Mode::Cancel(Operation::ExecDirect)),
            ("cancel-execute", Mode::Cancel(Operation::Execute)),
            ("cancel-fetch", Mode::Cancel(Operation::Fetch)),
            ("hang", Mode::Hang(None)),
            ("async-hold", Mode::AsyncHold(None)),
            ("auth-none", Mode::AuthNone),
            ("auth-material-only", Mode::AuthMaterialOnly),
            ("auth-config-only", Mode::AuthConfigOnly),
            ("auth-both", Mode::AuthBoth),
            ("auth-config-empty", Mode::AuthConfigEmpty),
            ("auth-config-fail", Mode::AuthConfigFail),
            ("auth-config-malformed", Mode::AuthConfigMalformed),
            ("auth-config-hang", Mode::AuthConfigHang),
            ("auth-reject", Mode::AuthReject),
            ("auth-record", Mode::AuthRecord),
            ("auth-reject-no-refresh", Mode::AuthRejectNoRefresh),
            ("auth-refresh", Mode::AuthRefresh),
            ("auth-refresh-reject", Mode::AuthRefreshReject),
            ("auth-refresh-malformed", Mode::AuthRefreshMalformed),
            ("auth-refresh-closed", Mode::AuthRefreshClosed),
            ("auth-refresh-hang", Mode::AuthRefreshHang),
            ("auth-refresh-cancel", Mode::AuthRefreshCancel),
            ("close", Mode::Close),
        ];
        for (text, expected) in cases {
            assert_eq!(Mode::parse(text), expected, "mode {text}");
        }
    }

    #[test]
    fn mode_parser_keeps_parameterized_and_auth_prefix_semantics() {
        let hang = Mode::parse("hang-get-tables");
        assert!(hang.hang_matches(Operation::GetTables));
        assert!(!hang.hang_matches(Operation::GetColumns));

        let async_hold = Mode::parse("async-hold-exec-direct");
        assert!(async_hold.is_async_hold());
        assert!(async_hold.async_hold_matches(Operation::ExecDirect));

        let cancel = Mode::parse("cancel-get-columns");
        assert!(cancel.is_cancel_mode());
        assert_eq!(cancel.cancel_operation(), Some(Operation::GetColumns));

        let auth_unknown = Mode::parse("auth-custom");
        assert_eq!(auth_unknown, Mode::AuthUnknown { refresh: false });
        assert!(auth_unknown.is_auth_mode());
        assert!(!auth_unknown.is_refresh_mode());
        assert_eq!(auth_unknown.auth_bits(), (true, true));

        let refresh_unknown = Mode::parse("auth-refresh-custom");
        assert_eq!(refresh_unknown, Mode::AuthUnknown { refresh: true });
        assert!(refresh_unknown.is_auth_mode());
        assert!(refresh_unknown.is_refresh_mode());
        assert_eq!(refresh_unknown.auth_bits(), (true, true));

        // Unknown non-prefixed strings keep behaving like `ok`.
        assert_eq!(Mode::parse("nonsense"), Mode::Ok);
        assert_eq!(Mode::parse(""), Mode::Ok);
        assert_eq!(
            Mode::parse("hang-unknown"),
            Mode::Hang(Some(Operation::Unknown))
        );
        assert!(!Mode::parse("hang-unknown").hang_matches(Operation::ExecDirect));
        let cancel_unknown = Mode::parse("cancel-unknown");
        assert_eq!(cancel_unknown, Mode::Cancel(Operation::Unknown));
        assert!(cancel_unknown.is_cancel_mode());
        assert_eq!(cancel_unknown.cancel_operation(), Some(Operation::Unknown));
        let async_unknown = Mode::parse("async-hold-unknown");
        assert_eq!(async_unknown, Mode::AsyncHold(Some(Operation::Unknown)));
        assert!(async_unknown.is_async_hold());
        assert!(!async_unknown.async_hold_matches(Operation::ExecDirect));
    }

    #[test]
    fn async_hold_mode_parser_selects_only_async_capable_operations() {
        let all = Mode::parse("async-hold");
        for operation in ASYNC_HOLD_OPERATIONS {
            assert!(all.async_hold_matches(operation));
        }
        assert!(!all.async_hold_matches(Operation::GetInfo));
        assert!(!all.async_hold_matches(Operation::SetAttribute));
        assert!(!all.async_hold_matches(Operation::Connect));
        assert!(!all.async_hold_matches(Operation::GetTypeInfo));
        for operation in ASYNC_HOLD_OPERATIONS {
            let suffix = operation.wire_name().replace('_', "-");
            let mode = Mode::parse(&format!("async-hold-{suffix}"));
            assert!(mode.async_hold_matches(operation));
            assert!(mode.is_async_hold());
            for other in ASYNC_HOLD_OPERATIONS {
                if other != operation {
                    assert!(!mode.async_hold_matches(other));
                }
            }
        }
        assert!(Mode::parse("async-hold").is_async_hold());
        assert!(!Mode::parse("ok").is_async_hold());
        assert!(!Mode::parse("async").is_async_hold());
        assert!(!Mode::parse("async-hold-bogus").async_hold_matches(Operation::ExecDirect));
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
            Mode::parse("async-hold-exec-direct"),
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
        assert!(cancel.accepted);
        assert!(cancel.success);
        assert_eq!(cancel.sql_state, "");
        assert_eq!(cancel.error_message, "");

        let text = std::fs::read_to_string(&report).expect("read report");
        drop(std::fs::remove_file(&report));
        assert!(text.contains("request exec_direct"), "{text}");
        assert!(text.contains("async-hold entered exec_direct"), "{text}");
        assert!(text.contains("async-hold released exec_direct"), "{text}");

        // The default `ok` mode still refuses a direct cancel and advertises
        // `supports_cancel` through hello as before.
        state.mode = Mode::Ok;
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
    fn cancel_hang_accepts_not_in_flight_cancel_and_matching_cancel_releases_hold() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        guard.remove("MOCK_SIDECAR_REPORT");
        guard.remove("MOCK_SIDECAR_WITHHOLD_CANCEL");

        let mut state = MockState::new(Mode::CancelHang, HangMode::Bounded, Vec::new());
        let hello = transaction_hello(&mut state, false);
        assert!(hello.supports_cancel);
        let alloc_env = state.dispatch(transaction_request(
            1,
            request::Body::AllocEnv(Default::default()),
        ));
        assert!(operation_of(&alloc_env.reply).success);
        let connection_id = transaction_alloc_connect(&mut state, 2);

        let held = state.dispatch(transaction_request(
            3,
            request::Body::Connect(ConnectRequest {
                connection_id,
                connection_string: "DSN=mock;".to_owned(),
                auth: None,
            }),
        ));
        assert!(held.skip_reply);
        assert_eq!(state.held_connect, Some((3, connection_id)));

        let non_matching = state.dispatch(transaction_request(
            4,
            request::Body::Cancel(flex_odbc_proto::CancelRequest {
                target_request_id: 99,
            }),
        ));
        let Some(response::Body::Cancel(cancel)) = non_matching.reply.body else {
            panic!("expected a cancel reply");
        };
        assert!(cancel.accepted);
        assert!(cancel.success);
        assert_eq!(cancel.sql_state, "");
        assert_eq!(cancel.error_message, "");
        assert_eq!(state.held_connect, Some((3, connection_id)));

        let matching = state.dispatch(transaction_request(
            5,
            request::Body::Cancel(flex_odbc_proto::CancelRequest {
                target_request_id: 3,
            }),
        ));
        let Some(response::Body::Cancel(cancel)) = matching.reply.body else {
            panic!("expected a cancel reply");
        };
        assert!(cancel.accepted);
        assert!(cancel.success);
        assert_eq!(cancel.sql_state, "");
        assert_eq!(cancel.error_message, "");
        assert_eq!(state.held_connect, None);
        // The held connect's late reply is skipped; the gRPC server SDK
        // answers the held connect call with HY008 when the cancel trips it.
        assert!(held.skip_reply);

        // The session stays usable: a later connect is held again.
        let later = state.dispatch(transaction_request(
            6,
            request::Body::Connect(ConnectRequest {
                connection_id,
                connection_string: "DSN=mock;".to_owned(),
                auth: None,
            }),
        ));
        assert!(later.skip_reply);
        assert_eq!(state.held_connect, Some((6, connection_id)));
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
        assert_eq!(
            split_batch("select [a;b]; select 1"),
            vec!["select [a", "b]", "select 1"]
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
                    sum(convert(\"quantity\", sql_float)) as \"c2\"";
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

        // `TOP` stays in the normalized text, so the fragment routes.
        let top = "select top 501 \"country\" from \"flex_odbc_test\".\"dbo\".\"customers\" \
                   group by \"country\" order by \"country\"";
        assert_eq!(
            direct_query_case(top).map(|case| case.name.as_str()),
            Some("country-group")
        );

        // The ODBC escape unwraps but its function name and type stay as is.
        let convert = "select sum(convert(\"quantity\", sql_float)) as \"c1\" \
                       from \"flex_odbc_test\".\"dbo\".\"orders\"";
        assert_eq!(
            direct_query_case(convert).map(|case| case.name.as_str()),
            Some("join-quantity")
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

    fn transaction_state(mode: Mode) -> (MockState, u64) {
        let mut state = MockState::new(mode, HangMode::Bounded, Vec::new());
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
        let mut state = MockState::new(Mode::Ok, HangMode::Bounded, Vec::new());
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
        let mut state = MockState::new(Mode::Ok, HangMode::Bounded, Vec::new());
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
        let (mut state, connection_id) = transaction_state(Mode::Ok);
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
        state.mode = Mode::EndTranFail;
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
        let (mut state, connection_id) = transaction_state(Mode::Ok);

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
        state.mode = Mode::EndTranFail;
        guard.set("MOCK_SIDECAR_SQLSTATE", "HYC00");
        guard.set("MOCK_SIDECAR_MESSAGE", "rollback unsupported");
        let reply = transaction_end_tran(&mut state, 14, connection_id, 2);
        let operation = operation_of(&reply);
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "HYC00");
        assert_eq!(operation.error_message, "rollback unsupported");
        state.mode = Mode::Ok;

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
        let mut default_state = MockState::new(Mode::Ok, HangMode::Bounded, Vec::new());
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
        let (mut state, connection_id) = transaction_state(Mode::Ok);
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
        let mut state = MockState::new(Mode::Ok, HangMode::Bounded, Vec::new());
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

    /// A dispatch's `request <name>` report append must wait on the
    /// process-global report lock, so no report writer can interleave chunks
    /// with it or drop the line it is matching on.
    #[test]
    fn dispatch_request_report_is_serialized_by_report_lock() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let report = std::env::temp_dir().join(format!(
            "flex-odbc-dispatch-report-{}-{unique}.txt",
            std::process::id()
        ));
        drop(std::fs::remove_file(&report));
        guard.set("MOCK_SIDECAR_REPORT", &report);

        let (locked_tx, locked_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let holder = std::thread::spawn(move || {
            let _held = REPORT_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            locked_tx.send(()).expect("signal the report lock is held");
            let _released = release_rx.recv();
        });
        locked_rx.recv().expect("the report lock is held");

        let worker = std::thread::spawn(move || {
            let mut state = MockState::new(Mode::Ok, HangMode::Bounded, Vec::new());
            transaction_hello(&mut state, false);
        });

        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
        let mut appeared_while_locked = false;
        while std::time::Instant::now() < deadline {
            let text = std::fs::read_to_string(&report).unwrap_or_default();
            if text
                .split_inclusive('\n')
                .any(|entry| entry.strip_suffix('\n') == Some("request hello"))
            {
                appeared_while_locked = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        release_tx.send(()).expect("release the report lock");
        holder.join().expect("the report lock holder finishes");
        worker.join().expect("the dispatch worker finishes");
        let text = std::fs::read_to_string(&report).expect("read the report");
        drop(std::fs::remove_file(&report));
        assert!(
            !appeared_while_locked,
            "`request hello` was appended without holding REPORT_LOCK: {text:?}"
        );
        assert!(
            text.lines().any(|entry| entry == "request hello"),
            "the dispatch did not report `request hello`: {text:?}"
        );
    }

    /// `cancel-exec-direct` reports `request exec_direct` before it enters the
    /// cancel hold, so a test that reads the report can cancel the in-flight
    /// call; the matching `hold released` line comes after.
    #[test]
    fn cancel_exec_direct_reports_request_before_cancel_hold() {
        let guard = flex_odbc_test_support::EnvGuard::new();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let report = std::env::temp_dir().join(format!(
            "flex-odbc-cancel-report-{}-{unique}.txt",
            std::process::id()
        ));
        drop(std::fs::remove_file(&report));
        guard.set("MOCK_SIDECAR_REPORT", &report);
        guard.remove("MOCK_SIDECAR_WITHHOLD_CANCEL");

        let worker = std::thread::spawn(move || {
            let mut state = MockState::new(
                Mode::parse("cancel-exec-direct"),
                HangMode::Bounded,
                Vec::new(),
            );
            transaction_hello(&mut state, false);
            let alloc_env = state.dispatch(transaction_request(
                2,
                request::Body::AllocEnv(Default::default()),
            ));
            assert!(operation_of(&alloc_env.reply).success);
            let connection_id = transaction_alloc_connect(&mut state, 3);
            transaction_connect(&mut state, 4, connection_id);
            let exec = state.dispatch(transaction_request(
                5,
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
        });

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut seen_during_hold = false;
        while std::time::Instant::now() < deadline {
            let text = std::fs::read_to_string(&report).unwrap_or_default();
            let requested = text
                .split_inclusive('\n')
                .any(|entry| entry.strip_suffix('\n') == Some("request exec_direct"));
            let released = text
                .lines()
                .any(|entry| entry == "hold released exec_direct");
            if requested && !released {
                seen_during_hold = true;
                break;
            }
            if released {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        worker.join().expect("the cancel hold completes");
        let text = std::fs::read_to_string(&report).expect("read the report");
        drop(std::fs::remove_file(&report));
        assert!(
            seen_during_hold,
            "`request exec_direct` was not reported before the cancel hold released: {text:?}"
        );
        let request_at = text
            .lines()
            .position(|entry| entry == "request exec_direct")
            .expect("request exec_direct line");
        let released_at = text
            .lines()
            .position(|entry| entry == "hold released exec_direct")
            .expect("hold released line");
        assert!(
            request_at < released_at,
            "request exec_direct must precede hold released: {text:?}"
        );
    }
}
