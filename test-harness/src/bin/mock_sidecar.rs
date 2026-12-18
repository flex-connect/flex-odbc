//! A minimal sidecar used by the host's end-to-end and ABI tests.
//!
//! It speaks the versioned protocol: a [`flex_odbc_proto::Request`] /
//! [`flex_odbc_proto::Response`] envelope over the unary `Sidecar.Call` TLS
//! gRPC service, with all logging on stderr.
//!
//! Behaviour is driven by environment variables:
//! - `MOCK_SIDECAR_MODE=ok|bench|bench-floor|fail|exec-fail|exec-no-data|exec-success-with-info|exec-success-with-info-affected|exec-affected-rows-overflow|execute-fail|execute-no-data|execute-malformed-static-page|prepare-fail|tables-fail|columns-fail|primary-keys-fail|statistics-fail|procedures-fail|table-privileges-fail|column-privileges-fail|procedure-columns-fail|tables-no-result|tables-no-result-with-info|columns-no-result|columns-no-result-with-info|tables-no-page|columns-no-page|wrong-request-id|no-response-body|alloc-env-fail|bad-version|die-after-env|die-after-connect|die-after-prepare|die-after-execute|more-results-fail|more-results-wrong-body|more-results-empty|free-stmt-fail|free-cursor-fail|free-connect-fail|fetch-batches|exec-malformed-cell|columns-batches|get-info-fail|get-info-malformed|describe-param-malformed|exec-direct-wrong-body|fetch-wrong-body|fetch-success-no-page|disconnect-wrong-body|disconnect-fail|hang|hang-<operation>|slow|cancel-hang|cancel-exec-direct|cancel-execute|cancel-fetch|cancel-scan|no-output-parameters|connect-success-with-info|auth-none|auth-material-only|auth-config-only|auth-both|auth-config-empty|auth-config-fail|auth-config-malformed|auth-config-hang|auth-reject|auth-record|auth-refresh|auth-refresh-reject|auth-refresh-malformed|auth-refresh-closed|auth-refresh-hang|auth-refresh-cancel|auth-reject-no-refresh`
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
//!   `exec-direct-wrong-body`, `fetch-wrong-body`, and
//!   `disconnect-wrong-body` answer the named request with a well-formed
//!   envelope carrying an unrelated body so the host's protocol-error
//!   (`HY000`) path runs; `fetch-success-no-page` answers an execute with a
//!   batch that has more rows, then answers the follow-up fetch with a
//!   successful operation that carries no page; `die-after-prepare` exits
//!   after the successful prepare reply so the following `execute` fails
//!   on the transport, and `die-after-execute` does the same after a
//!   successful execute reply so the following `more_results` fails on the
//!   transport; `more-results-fail` rejects every `more_results` with
//!   `MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE`, `more-results-wrong-body`
//!   answers it with an unrelated body, and `more-results-empty` answers it
//!   with a successful operation carrying no result, page, or count
//! - `MOCK_SIDECAR_SQLSTATE`, `MOCK_SIDECAR_MESSAGE` (failure record for
//!   connect, exec_direct, execute, and prepare; an `exec_direct` query containing
//!   `FAIL` also fails with the connection-failure defaults)
//! - `MOCK_SIDECAR_REPORT=<file>` — append one `request <name>` line per frame,
//!   every connection string received, every `prepare` (as `prepare
//!   <connection_id> <statement_id> <query>`), and every `free_stmt` (as
//!   `free_stmt <connection_id> <statement_id>`)
//! - `MOCK_SIDECAR_PIDFILE=<file>` — write this process id at startup
//!
//! `set-pos` advertises `supports_set_pos` and mutates its static snapshot:
//! an update rewrites the target row's cells, a refresh returns the one-row
//! page at the target's absolute position, and a delete tombstones the row so
//! a later row operation on it is `HY109`.
//!
//! `exec_direct` returns a `Result` and a `Page`. The three golden query cases
//! carry the rows captured from SQL Server in
//! `test-data/expected/query-baselines.json`; the Power BI DirectQuery shapes
//! come from `test-data/power-bi/direct-query/direct-query-cases.json`; the
//! synthetic single-column shapes answer the function-replay scenarios. `fetch` returns
//! the next `Page`, or an empty one when nothing remains.
//!
//! The wide-decimal fixture is `select wide_decimal from wide_decimals`: one
//! DECIMAL(38,0) column carrying `10^38 - 1`. Its parameterized form
//! `select wide_decimal from wide_decimals where wide_decimal = ?` substitutes
//! the bound decimal literal and echoes it as the same column, so a 38-digit
//! `SQLBindParameter` value round-trips through the wire. The mock advertises
//! `HelloResponse.supports_wide_decimal` unless `MOCK_SIDECAR_WIDE_DECIMAL=0`.

use std::collections::HashMap;
use std::io::Write;
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;

use flex_odbc_proto::{
    AttributeResponse, AttributeScope, AuthConfigResponse, AuthMaterial, AuthMethod,
    CancelResponse, Cell, CertificateStore, Column, ConnectRequest, DateValue, DecimalValue,
    DescribeParamResponse, Diagnostic, EnumerateRequest, EnumerateResponse, EnumerateScope,
    ExecDirectRequest, GetAttributeRequest, GetInfoResponse, HelloResponse, OAuth2ClientAuth,
    OAuth2ExpiryMode, OAuth2Flow, OAuth2Provider, OAuth2TokenResponseFields, OperationResponse,
    OperationStatus, OutputParameter, Page, Parameter, ParameterMetadata, RefreshAuthRequest,
    RefreshAuthResponse, Request, Response, Result as ResultMeta, Row, SetAttributeRequest,
    SetPosOperation, SetPosRequest, TimeValue, TimestampValue, Value, attribute_response,
    auth_material, certificate_auth, get_info_response, request, response, set_attribute_request,
    value,
};
use prost::Message as _;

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
const SQL_ATTR_ROW_OPERATION_PTR: i32 = 24;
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

/// Rows the mock-only `many_rows` query returns, for bounded static pages.
const MANY_ROW_COUNT: usize = 1250;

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
            "../../../test-data/power-bi/direct-query/direct-query-cases.json"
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

fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Append one diagnostic line to the report file when one is configured.
fn report_line(line: &str) {
    if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
        drop(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(report)
                .and_then(|mut file| writeln!(file, "{line}")),
        );
    }
}

/// Append the received connection-string text to the test-only record file
/// named by `MOCK_SIDECAR_RECORD_CONNECTION_STRING`.
fn record_connection_string(kind: &str, text: &str) {
    if let Some(path) = env_var("MOCK_SIDECAR_RECORD_CONNECTION_STRING") {
        drop(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .and_then(|mut file| writeln!(file, "connection_string {kind} {text}")),
        );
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
        request::Body::Disconnect(_) => "disconnect",
        request::Body::FreeConnect(_) => "free_connect",
        request::Body::GetInfo(_) => "get_info",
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
        request::Body::Enumerate(_) => "enumerate",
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
}

/// The per-connection forwarded attribute store: integer/pointer values plus
/// the one character-valued attribute.
#[derive(Default)]
struct ConnectionAttributeStore {
    integers: HashMap<i32, u64>,
    catalog: Option<String>,
}

/// One static cursor's full materialized rows. A positioned delete tombstones
/// a row without removing it from the insensitive snapshot.
struct StaticSnapshot {
    rows: Vec<Row>,
    deleted: Vec<bool>,
}

/// One statement's filtered catalog rows and the index of the next page.
struct CatalogCursor {
    rows: Vec<Row>,
    next: usize,
}

impl CatalogCursor {
    fn take_page(&mut self, max_rows: u32, max_bytes: u32) -> Page {
        self.take_page_at(max_rows, max_bytes, 0)
    }

    /// Take a page starting at a 1-based absolute row (0 = the next page).
    /// `row_count` is the retained catalog list's total, so a static cursor's
    /// host can record the snapshot.
    fn take_page_at(&mut self, max_rows: u32, max_bytes: u32, start_row: u64) -> Page {
        let start = if start_row == 0 {
            self.next
        } else {
            usize::try_from(start_row - 1).unwrap_or(usize::MAX)
        };
        let first_row = if start_row > 0 {
            start_row
        } else if start >= self.rows.len() {
            0
        } else {
            (start + 1) as u64
        };
        let total = self.rows.len();
        let (rows, next) = bounded_rows(
            &self.rows,
            start,
            max_rows,
            max_bytes,
            first_row,
            total as u64,
        );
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
    (StaticSnapshot { rows, deleted }, page)
}

/// Serve one `set_pos` against the statement's static snapshot (ADR 0010
/// decision 13). `SQL_POSITION` never crosses the wire. A refresh replies with
/// the one-row page at the target's absolute position, an update rewrites the
/// snapshot cells, and a delete tombstones the row so later row operations on
/// it are `HY109`.
fn set_pos_reply(request_id: u64, session: &mut Session, set: SetPosRequest) -> Response {
    let connection_id = set.connection_id;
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
    let Some(snapshot) = session
        .static_snapshots
        .get_mut(&(connection_id, set.statement_id))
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
    if set.row_number == 0 {
        return operation(
            request_id,
            false,
            "HY109",
            "row number 0 is not a positioned row",
            connection_id,
            None,
        );
    }
    let index = usize::try_from(set.row_number - 1).unwrap_or(usize::MAX);
    if index >= snapshot.rows.len() {
        return operation(
            request_id,
            false,
            "HY109",
            "row number is beyond the snapshot",
            connection_id,
            None,
        );
    }
    if snapshot.deleted[index] {
        return operation(
            request_id,
            false,
            "HY109",
            "the target row was deleted",
            connection_id,
            None,
        );
    }
    match SetPosOperation::try_from(set.operation) {
        Ok(SetPosOperation::Refresh) => {
            let row = snapshot.rows[index].clone();
            operation(
                request_id,
                true,
                "",
                "",
                connection_id,
                Some(Page {
                    rows: vec![row],
                    has_more: false,
                    first_row: set.row_number,
                    row_count: snapshot.rows.len() as u64,
                }),
            )
        }
        Ok(SetPosOperation::Update) => {
            let row = &mut snapshot.rows[index];
            for value in set.values {
                let column = usize::try_from(value.column).unwrap_or(usize::MAX);
                if column == 0 || column > row.cells.len() {
                    return operation(
                        request_id,
                        false,
                        "HY090",
                        "invalid column number",
                        connection_id,
                        None,
                    );
                }
                row.cells[column - 1] = value.value.unwrap_or_default();
            }
            operation(request_id, true, "", "", connection_id, None)
        }
        Ok(SetPosOperation::Delete) => {
            snapshot.deleted[index] = true;
            operation(request_id, true, "", "", connection_id, None)
        }
        Ok(SetPosOperation::Position) | Ok(SetPosOperation::Unspecified) | Err(_) => operation(
            request_id,
            false,
            "HY092",
            "invalid SQLSetPos operation",
            connection_id,
            None,
        ),
    }
}

impl Session {
    fn new() -> Self {
        Self {
            next_connection_id: 1,
            connections: HashMap::new(),
            pending_fetch: HashMap::new(),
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
}

/// The five reference columns of a `SQLTables` result set.
fn tables_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable: true,
        nullability: known_nullability(true),
    };
    ResultMeta {
        columns: vec![
            column("TABLE_CAT", SQL_WVARCHAR, 128),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128),
            column("TABLE_NAME", SQL_WVARCHAR, 128),
            column("TABLE_TYPE", SQL_VARCHAR, 32),
            column("REMARKS", SQL_VARCHAR, 254),
        ],
    }
}

fn null_cell() -> Cell {
    Cell {
        null: true,
        ..Default::default()
    }
}

fn text_cell(text: &str) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Text(text.to_owned())),
        }),
    }
}

/// One table row: the sample catalog and schema, name, type, NULL remarks.
fn table_row(name: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            text_cell(SAMPLE_CATALOG),
            text_cell(SAMPLE_SCHEMA),
            text_cell(name),
            text_cell(TABLE_TYPE),
            null_cell(),
        ],
    }
}

/// SQL LIKE matching: `%` is zero or more characters and `_` is exactly one.
fn like(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut matches = vec![vec![false; text.len() + 1]; pattern.len() + 1];
    matches[0][0] = true;
    for index in 1..=pattern.len() {
        if pattern[index - 1] == '%' {
            matches[index][0] = matches[index - 1][0];
        }
    }
    for index in 1..=pattern.len() {
        for position in 1..=text.len() {
            matches[index][position] = match pattern[index - 1] {
                '%' => matches[index - 1][position] || matches[index][position - 1],
                '_' => matches[index - 1][position - 1],
                literal => matches[index - 1][position - 1] && literal == text[position - 1],
            };
        }
    }
    matches[pattern.len()][text.len()]
}

/// Whether a table name matches the table filter. A null filter is
/// unconstrained; a zero-length filter matches only the empty name.
fn table_name_matches(filter: &Option<String>, name: &str) -> bool {
    pattern_matches(filter, name)
}

/// Whether a name matches a string search pattern. A null filter is
/// unconstrained; a zero-length pattern matches only the empty name; `%` and
/// `_` are wildcards.
fn pattern_matches(filter: &Option<String>, name: &str) -> bool {
    match filter {
        None => true,
        Some(pattern) => like(pattern, name),
    }
}

/// Whether a name matches a literal value argument. A null filter is
/// unconstrained; `%` and `_` match themselves.
fn literal_matches(filter: &Option<String>, name: &str) -> bool {
    match filter {
        None => true,
        Some(value) => value == name,
    }
}

/// The mock's procedures have no catalog, so only a null catalog filter
/// matches.
fn catalog_or_schema_matches(filter: &Option<String>) -> bool {
    filter.is_none()
}

/// Whether a catalog filter selects the sample catalog. A null filter is
/// unconstrained; the captured catalog name matches the sample catalog; the
/// empty literal keeps its meaning (the sample has no empty-named catalog).
fn catalog_matches(filter: &Option<String>) -> bool {
    match filter {
        None => true,
        Some(value) => value == SAMPLE_CATALOG,
    }
}

/// Whether a schema filter selects the sample schema. A null filter is
/// unconstrained; the captured schema name matches the sample schema; the
/// empty literal keeps its meaning (the sample has no empty-named schema).
fn schema_matches(filter: &Option<String>) -> bool {
    match filter {
        None => true,
        Some(value) => value == SAMPLE_SCHEMA,
    }
}

/// The mock's procedures have no catalog, so a null catalog and the empty
/// literal (which denotes procedures without a catalog) match; any other
/// literal does not.
fn procedure_catalog_matches(filter: &Option<String>) -> bool {
    match filter {
        None => true,
        Some(value) => value.is_empty(),
    }
}

/// Whether a table type is selected by the value-list filter. A null filter is
/// unconstrained and an empty list applies no restriction; otherwise the list
/// is comma-separated and each item may be single-quoted.
fn table_type_matches(filter: &Option<String>, table_type: &str) -> bool {
    match filter {
        None => true,
        Some(list) => {
            list.is_empty()
                || list
                    .split(',')
                    .map(|item| item.trim().trim_matches('\''))
                    .any(|item| item.eq_ignore_ascii_case(table_type))
        }
    }
}

/// One catalog row for the `SQL_ALL_CATALOGS` enumeration: `TABLE_CAT` is the
/// sample catalog and every other column is NULL.
fn catalog_row() -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            text_cell(SAMPLE_CATALOG),
            null_cell(),
            null_cell(),
            null_cell(),
            null_cell(),
        ],
    }
}

/// One schema-enumeration row: the sample catalog, the schema, and NULLs in the
/// remaining columns.
fn schema_row(schema: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            text_cell(SAMPLE_CATALOG),
            text_cell(schema),
            null_cell(),
            null_cell(),
            null_cell(),
        ],
    }
}

/// Apply the four `SQLTables` filters to the sample catalog.
///
/// Precedence: the `SQL_ALL_CATALOGS` enumeration, then the Power BI
/// schema-level enumeration, then ordinary pattern/value-list filtering.
fn filtered_tables(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &Option<String>,
    table_type: &Option<String>,
) -> Vec<Row> {
    // `SQLTables("%", "", "")` is the SQL_ALL_CATALOGS enumeration.
    // `TableType` is not part of the reference's condition.
    if catalog.as_deref() == Some("%")
        && schema.as_deref() == Some("")
        && table.as_deref() == Some("")
    {
        return vec![catalog_row()];
    }
    // The Power BI schema level: an empty schema together with an empty table
    // name under a concrete (or unconstrained) catalog lists the matched
    // catalog's schemas. This is the sample backends' documented divergence.
    if schema.as_deref() == Some("")
        && table.as_deref() == Some("")
        && (catalog.is_none() || catalog.as_deref() == Some(SAMPLE_CATALOG))
    {
        return vec![schema_row(SAMPLE_SCHEMA)];
    }
    if !pattern_matches(catalog, SAMPLE_CATALOG) || !pattern_matches(schema, SAMPLE_SCHEMA) {
        return Vec::new();
    }
    SAMPLE_TABLES
        .iter()
        .filter(|name| table_name_matches(table, name))
        .filter(|_| table_type_matches(table_type, TABLE_TYPE))
        .map(|name| table_row(name))
        .collect()
}

/// The eighteen reference columns of a `SQLColumns` result set.
fn columns_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
    };
    ResultMeta {
        columns: vec![
            column("TABLE_CAT", SQL_VARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_VARCHAR, 128, true),
            column("TABLE_NAME", SQL_VARCHAR, 128, false),
            column("COLUMN_NAME", SQL_VARCHAR, 128, false),
            column("DATA_TYPE", SQL_SMALLINT, 5, false),
            column("TYPE_NAME", SQL_VARCHAR, 128, false),
            column("COLUMN_SIZE", SQL_INTEGER, 10, true),
            column("BUFFER_LENGTH", SQL_INTEGER, 10, true),
            column("DECIMAL_DIGITS", SQL_SMALLINT, 5, true),
            column("NUM_PREC_RADIX", SQL_SMALLINT, 5, true),
            column("NULLABLE", SQL_SMALLINT, 5, false),
            column("REMARKS", SQL_VARCHAR, 254, true),
            column("COLUMN_DEF", SQL_VARCHAR, 4000, true),
            column("SQL_DATA_TYPE", SQL_SMALLINT, 5, false),
            column("SQL_DATETIME_SUB", SQL_SMALLINT, 5, true),
            column("CHAR_OCTET_LENGTH", SQL_INTEGER, 10, true),
            column("ORDINAL_POSITION", SQL_INTEGER, 10, false),
            column("IS_NULLABLE", SQL_VARCHAR, 254, true),
        ],
    }
}

fn integer_cell(value: i64) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Integer(value)),
        }),
    }
}

/// The data-source type name for a concise ODBC type code.
fn type_name(type_code: i32) -> &'static str {
    match type_code {
        SQL_INTEGER => "integer",
        SQL_SMALLINT => "smallint",
        SQL_WVARCHAR => "wvarchar",
        SQL_VARCHAR => "varchar",
        SQL_TYPE_TIMESTAMP => "timestamp",
        SQL_TYPE_DATE => "date",
        SQL_TYPE_TIME => "time",
        SQL_DECIMAL => "decimal",
        SQL_BIT => "bit",
        SQL_DOUBLE => "double precision",
        SQL_FLOAT => "float",
        _ => "unknown",
    }
}

fn is_character(type_code: i32) -> bool {
    matches!(type_code, SQL_VARCHAR | SQL_WVARCHAR)
}

/// `NUM_PREC_RADIX`: exact numeric types are decimal (10), approximate types
/// are binary (2), and character/datetime types report NULL.
fn num_prec_radix(type_code: i32) -> Option<i64> {
    match type_code {
        SQL_INTEGER | SQL_SMALLINT | SQL_DECIMAL | SQL_BIT => Some(10),
        SQL_DOUBLE | SQL_FLOAT => Some(2),
        _ => None,
    }
}

/// `BUFFER_LENGTH`: the bytes transferred for `SQL_C_DEFAULT`.
fn buffer_length(type_code: i32, column_size: u64) -> u64 {
    match type_code {
        SQL_INTEGER => 4,
        SQL_SMALLINT => 2,
        SQL_BIT => 1,
        SQL_DOUBLE => 8,
        SQL_FLOAT => 4,
        SQL_TYPE_TIMESTAMP => 16,
        SQL_TYPE_DATE => 6,
        SQL_TYPE_TIME => 6,
        SQL_DECIMAL => column_size + 2,
        SQL_WVARCHAR => column_size * 2,
        _ => column_size,
    }
}

/// `SQL_DATA_TYPE`: datetime and interval types report the nonconcise family
/// code, everything else reports its concise type.
fn sql_data_type(type_code: i32) -> i32 {
    match type_code {
        SQL_TYPE_TIMESTAMP | SQL_TYPE_DATE | SQL_TYPE_TIME => 9,
        other => other,
    }
}

/// `SQL_DATETIME_SUB`: the datetime subtype (`SQL_CODE_DATE` 1,
/// `SQL_CODE_TIME` 2, `SQL_CODE_TIMESTAMP` 3), otherwise NULL.
fn sql_datetime_sub(type_code: i32) -> Option<i64> {
    match type_code {
        SQL_TYPE_DATE => Some(1),
        SQL_TYPE_TIME => Some(2),
        SQL_TYPE_TIMESTAMP => Some(3),
        _ => None,
    }
}

/// `CHAR_OCTET_LENGTH`: the maximum byte length for character types.
fn char_octet_length(type_code: i32, column_size: u64) -> Option<u64> {
    match type_code {
        SQL_WVARCHAR => Some(column_size * 2),
        SQL_VARCHAR => Some(column_size),
        _ => None,
    }
}

fn optional_integer(value: Option<i64>) -> Cell {
    value.map_or_else(null_cell, integer_cell)
}

/// One `SQLColumns` row for a catalog column.
// Fixture column sizes and buffer lengths fit in an i64.
#[allow(clippy::expect_used)]
fn column_row(column: &SampleColumn, ordinal: i64) -> Row {
    let nullable = if column.nullable { 1 } else { 0 };
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell(column.table),
            text_cell(column.name),
            integer_cell(i64::from(column.type_code)),
            text_cell(type_name(column.type_code)),
            integer_cell(i64::try_from(column.column_size).expect("column size fits in an i64")),
            integer_cell(
                i64::try_from(buffer_length(column.type_code, column.column_size))
                    .expect("buffer length fits in an i64"),
            ),
            if is_character(column.type_code) {
                null_cell()
            } else {
                integer_cell(i64::from(column.decimal_digits))
            },
            optional_integer(num_prec_radix(column.type_code)),
            integer_cell(nullable),
            null_cell(),
            null_cell(),
            integer_cell(i64::from(sql_data_type(column.type_code))),
            optional_integer(sql_datetime_sub(column.type_code)),
            optional_integer(
                char_octet_length(column.type_code, column.column_size)
                    .and_then(|value| i64::try_from(value).ok()),
            ),
            integer_cell(ordinal),
            text_cell(if column.nullable { "YES" } else { "NO" }),
        ],
    }
}

/// Apply the four `SQLColumns` filters to the sample catalog. Rows are ordered
/// by catalog, schema, table, and ordinal position; the first two are always
/// NULL, so table order then column order is the reference order.
fn filtered_columns(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &Option<String>,
    column: &Option<String>,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !schema_matches(schema) {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let mut current_table = "";
    let mut ordinal = 0_i64;
    for sample in SAMPLE_COLUMNS {
        if sample.table != current_table {
            current_table = sample.table;
            ordinal = 0;
        }
        ordinal += 1;
        if !table_name_matches(table, sample.table) || !table_name_matches(column, sample.name) {
            continue;
        }
        rows.push(column_row(sample, ordinal));
    }
    rows
}

/// The six reference columns of a `SQLPrimaryKeys` result set. The character
/// columns are `SQL_WVARCHAR` and `KEY_SEQ` is `SQL_SMALLINT`.
fn primary_keys_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
    };
    ResultMeta {
        columns: vec![
            column("TABLE_CAT", SQL_WVARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("TABLE_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("KEY_SEQ", SQL_SMALLINT, 5, false),
            column("PK_NAME", SQL_WVARCHAR, 128, true),
        ],
    }
}

/// One `SQLPrimaryKeys` row: NULL catalog and schema, table, key column,
/// sequence 1, and the primary-key constraint name.
fn primary_key_row(table: &str, column: &str, pk_name: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell(table),
            text_cell(column),
            integer_cell(1),
            text_cell(pk_name),
        ],
    }
}

/// Apply the literal `SQLPrimaryKeys` filters to the sample catalog.
///
/// All three names are literal values, not search patterns. The sample has no
/// catalog or schema, so only a null filter matches there; a null table is
/// never forwarded (the host rejects it) and an empty name matches no table.
fn filtered_primary_keys(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &str,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !schema_matches(schema) {
        return Vec::new();
    }
    SAMPLE_PRIMARY_KEYS
        .iter()
        .filter(|key| key.table == table)
        .map(|key| primary_key_row(key.table, key.column, key.pk_name))
        .collect()
}

/// The thirteen reference columns of a `SQLStatistics` result set. The name
/// columns are `SQL_WVARCHAR`, the small integer columns are `SQL_SMALLINT`,
/// `ASC_OR_DESC` is `SQL_CHAR(1)`, and the counts are `SQL_INTEGER`.
fn statistics_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
    };
    ResultMeta {
        columns: vec![
            column("TABLE_CAT", SQL_WVARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("TABLE_NAME", SQL_WVARCHAR, 128, false),
            column("NON_UNIQUE", SQL_SMALLINT, 5, true),
            column("INDEX_QUALIFIER", SQL_WVARCHAR, 128, true),
            column("INDEX_NAME", SQL_WVARCHAR, 128, true),
            column("TYPE", SQL_SMALLINT, 5, false),
            column("ORDINAL_POSITION", SQL_SMALLINT, 5, true),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, true),
            column("ASC_OR_DESC", SQL_CHAR, 1, true),
            column("CARDINALITY", SQL_INTEGER, 10, true),
            column("PAGES", SQL_INTEGER, 10, true),
            column("FILTER_CONDITION", SQL_VARCHAR, 128, true),
        ],
    }
}

/// One table-statistic row: NULL catalog/schema and index columns,
/// `TYPE` `SQL_TABLE_STAT`, the table's cardinality, and one page.
fn statistics_table_row(statistics: &SampleStatistics) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell(statistics.table),
            null_cell(),
            null_cell(),
            null_cell(),
            integer_cell(SQL_TABLE_STAT),
            null_cell(),
            null_cell(),
            null_cell(),
            integer_cell(statistics.table_rows),
            integer_cell(1),
            null_cell(),
        ],
    }
}

/// One unique primary-key index row: a clustered B-tree index, ordinal 1,
/// ascending, with the table's cardinality and one page.
fn statistics_index_row(statistics: &SampleStatistics) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell(statistics.table),
            integer_cell(0),
            null_cell(),
            text_cell(statistics.index_name),
            integer_cell(SQL_INDEX_CLUSTERED),
            integer_cell(1),
            text_cell(statistics.column),
            text_cell("A"),
            integer_cell(statistics.table_rows),
            integer_cell(1),
            null_cell(),
        ],
    }
}

/// Apply the literal `SQLStatistics` filters to the sample catalog.
///
/// All three names are literal values, not search patterns. A null catalog or
/// schema filter is unconstrained, the captured catalog and schema names select
/// the sample catalog, and any other literal selects nothing; a null table is
/// never forwarded (the host rejects it) and an empty name matches no table.
/// The table statistic is returned for either `Unique` value; `SQL_INDEX_UNIQUE`
/// restricts the index rows to unique indexes.
fn filtered_statistics(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &str,
    unique: u32,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !schema_matches(schema) {
        return Vec::new();
    }
    SAMPLE_STATISTICS
        .iter()
        .filter(|statistics| statistics.table == table)
        .flat_map(|statistics| {
            let mut rows = vec![statistics_table_row(statistics)];
            // Every sample index is unique, so both `SQL_INDEX_ALL` and
            // `SQL_INDEX_UNIQUE` include it.
            if unique == SQL_INDEX_ALL || unique == SQL_INDEX_UNIQUE {
                rows.push(statistics_index_row(statistics));
            }
            rows
        })
        .collect()
}

/// The eight reference columns of a `SQLSpecialColumns` result set. `SCOPE`,
/// `DATA_TYPE`, `DECIMAL_DIGITS`, and `PSEUDO_COLUMN` are `SQL_SMALLINT`,
/// `COLUMN_NAME` and `TYPE_NAME` are `SQL_WVARCHAR`, and the sizes are
/// `SQL_INTEGER`.
fn special_columns_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
    };
    ResultMeta {
        columns: vec![
            column("SCOPE", SQL_SMALLINT, 5, true),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("DATA_TYPE", SQL_SMALLINT, 5, false),
            column("TYPE_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_SIZE", SQL_INTEGER, 10, true),
            column("BUFFER_LENGTH", SQL_INTEGER, 10, true),
            column("DECIMAL_DIGITS", SQL_SMALLINT, 5, true),
            column("PSEUDO_COLUMN", SQL_SMALLINT, 5, true),
        ],
    }
}

/// One `SQL_BEST_ROWID` row for a sample primary-key column: the current-row
/// scope, `SQL_INTEGER` type metadata, and a non-pseudo-column code.
fn special_column_row(column: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            integer_cell(i64::from(SQL_SCOPE_CURROW)),
            text_cell(column),
            integer_cell(i64::from(SQL_INTEGER)),
            text_cell("INTEGER"),
            integer_cell(10),
            integer_cell(4),
            integer_cell(0),
            integer_cell(SQL_PC_NOT_PSEUDO),
        ],
    }
}

/// Apply the `SQLSpecialColumns` arguments to the sample catalog.
///
/// All three names are literal values, not search patterns. A null catalog or
/// schema filter is unconstrained, the captured catalog and schema names select
/// the sample catalog, and any other literal selects nothing. Only
/// `SQL_BEST_ROWID` with `SQL_SCOPE_CURROW` returns rows; `SQL_ROWVER`, any
/// other scope, and a non-matching table are a successful, empty result set.
/// The sample's primary-key columns are non-null, so `SQL_NO_NULLS` does not
/// exclude them.
fn filtered_special_columns(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &str,
    identifier_type: u32,
    scope: u32,
) -> Vec<Row> {
    if identifier_type != SQL_BEST_ROWID || scope != SQL_SCOPE_CURROW {
        return Vec::new();
    }
    if !catalog_matches(catalog) || !schema_matches(schema) {
        return Vec::new();
    }
    SAMPLE_PRIMARY_KEYS
        .iter()
        .filter(|key| key.table == table)
        .map(|key| special_column_row(key.column))
        .collect()
}

/// The eight reference columns of a `SQLProcedures` result set. The three name
/// columns are `SQL_WVARCHAR`, the reserved `NUM_*` columns are `SQL_INTEGER`,
/// `REMARKS` is `SQL_VARCHAR`, and `PROCEDURE_TYPE` is `SQL_SMALLINT`.
fn procedures_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
    };
    ResultMeta {
        columns: vec![
            column("PROCEDURE_CAT", SQL_WVARCHAR, 128, true),
            column("PROCEDURE_SCHEM", SQL_WVARCHAR, 128, true),
            column("PROCEDURE_NAME", SQL_WVARCHAR, 134, false),
            column("NUM_INPUT_PARAMS", SQL_INTEGER, 10, true),
            column("NUM_OUTPUT_PARAMS", SQL_INTEGER, 10, true),
            column("NUM_RESULT_SETS", SQL_INTEGER, 10, true),
            column("REMARKS", SQL_VARCHAR, 254, true),
            column("PROCEDURE_TYPE", SQL_SMALLINT, 5, true),
        ],
    }
}

/// One procedure row: NULL catalog, the sample schema and name, the reserved
/// `-1` parameter counts, NULL remarks, and the procedure type.
fn procedure_row(procedure: &SampleProcedure) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            text_cell(procedure.schema),
            text_cell(procedure.name),
            integer_cell(-1),
            integer_cell(-1),
            integer_cell(-1),
            null_cell(),
            integer_cell(procedure.procedure_type),
        ],
    }
}

/// Apply the `SQLProcedures` filters to the sample catalog.
///
/// The catalog is a literal value; the sample has no catalog, so only a null
/// filter matches. The schema and procedure names are search patterns: a null
/// filter is unconstrained and an empty pattern matches only the empty name.
fn filtered_procedures(
    catalog: &Option<String>,
    schema: &Option<String>,
    proc: &Option<String>,
) -> Vec<Row> {
    if !catalog_or_schema_matches(catalog) {
        return Vec::new();
    }
    SAMPLE_PROCEDURES
        .iter()
        .filter(|procedure| table_name_matches(schema, procedure.schema))
        .filter(|procedure| table_name_matches(proc, procedure.name))
        .map(procedure_row)
        .collect()
}

/// The seven reference columns of a `SQLTablePrivileges` result set. The five
/// name columns are `SQL_WVARCHAR`, and `PRIVILEGE`/`IS_GRANTABLE` are
/// `SQL_VARCHAR`.
fn table_privileges_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
    };
    ResultMeta {
        columns: vec![
            column("TABLE_CAT", SQL_WVARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("TABLE_NAME", SQL_WVARCHAR, 128, false),
            column("GRANTOR", SQL_WVARCHAR, 128, true),
            column("GRANTEE", SQL_WVARCHAR, 128, false),
            column("PRIVILEGE", SQL_VARCHAR, 32, false),
            column("IS_GRANTABLE", SQL_VARCHAR, 3, true),
        ],
    }
}

/// One table-privilege row: NULL catalog, the sample schema and table, `dbo`
/// as both grantor and grantee, the privilege, and `IS_GRANTABLE` "YES".
fn table_privilege_row(table: &str, privilege: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            text_cell("dbo"),
            text_cell(table),
            text_cell(SAMPLE_GRANTEE),
            text_cell(SAMPLE_GRANTEE),
            text_cell(privilege),
            text_cell(SAMPLE_IS_GRANTABLE),
        ],
    }
}

/// The eight reference columns of a `SQLColumnPrivileges` result set. The six
/// name columns are `SQL_WVARCHAR`, and `PRIVILEGE`/`IS_GRANTABLE` are
/// `SQL_VARCHAR`.
fn column_privileges_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
    };
    ResultMeta {
        columns: vec![
            column("TABLE_CAT", SQL_WVARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("TABLE_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("GRANTOR", SQL_WVARCHAR, 128, true),
            column("GRANTEE", SQL_WVARCHAR, 128, false),
            column("PRIVILEGE", SQL_VARCHAR, 32, false),
            column("IS_GRANTABLE", SQL_VARCHAR, 3, true),
        ],
    }
}

/// One column-privilege row: NULL catalog, the sample schema, table, and
/// column, `dbo` as both grantor and grantee, the privilege, and
/// `IS_GRANTABLE` "YES".
fn column_privilege_row(table: &str, column: &str, privilege: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            text_cell("dbo"),
            text_cell(table),
            text_cell(column),
            text_cell(SAMPLE_GRANTEE),
            text_cell(SAMPLE_GRANTEE),
            text_cell(privilege),
            text_cell(SAMPLE_IS_GRANTABLE),
        ],
    }
}

/// Apply the `SQLTablePrivileges` filters to the sample catalog.
///
/// The catalog is a literal value: a null filter is unconstrained, the captured
/// catalog name selects the sample catalog, and any other literal selects
/// nothing. The schema and table names are search patterns: a null filter is
/// unconstrained and an empty pattern matches only the empty name. Rows are
/// ordered by table, then privilege.
fn filtered_table_privileges(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &Option<String>,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !table_name_matches(schema, "dbo") {
        return Vec::new();
    }
    SAMPLE_TABLE_PRIVILEGES
        .iter()
        .filter(|name| table_name_matches(table, name))
        .flat_map(|name| {
            SAMPLE_PRIVILEGES
                .iter()
                .map(move |privilege| table_privilege_row(name, privilege))
        })
        .collect()
}

/// Apply the `SQLColumnPrivileges` filters to the sample catalog.
///
/// The catalog is a literal value: a null filter is unconstrained, the captured
/// catalog name selects the sample catalog, and any other literal selects
/// nothing. The schema and table names are literal values, while the column
/// name is a search pattern: a null filter is unconstrained and an empty
/// pattern matches only the empty name. Rows are ordered by table, column, then
/// privilege.
fn filtered_column_privileges(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &Option<String>,
    column: &Option<String>,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !literal_matches(schema, "dbo") {
        return Vec::new();
    }
    // The reference orders the rows by TABLE_CAT, TABLE_SCHEM, TABLE_NAME,
    // COLUMN_NAME, PRIVILEGE. `TABLE_CAT` is NULL and `TABLE_SCHEM` is the
    // constant `dbo`; `SAMPLE_COLUMN_PRIVILEGES` is already in privilege order,
    // so sorting the selected columns by table and name gives the reference
    // order. Do not reorder `SAMPLE_COLUMNS`: `SQLColumns` needs its ordinal
    // order.
    let mut selected: Vec<&SampleColumn> = SAMPLE_COLUMNS
        .iter()
        .filter(|sample| literal_matches(table, sample.table))
        .filter(|sample| pattern_matches(column, sample.name))
        .collect();
    selected.sort_by(|left, right| {
        left.table
            .cmp(right.table)
            .then_with(|| left.name.cmp(right.name))
    });
    selected
        .into_iter()
        .flat_map(|sample| {
            SAMPLE_COLUMN_PRIVILEGES
                .iter()
                .map(move |privilege| column_privilege_row(sample.table, sample.name, privilege))
        })
        .collect()
}

/// The nineteen reference columns of a `SQLProcedureColumns` result set. The six
/// character columns are `SQL_WVARCHAR` except `REMARKS`/`IS_NULLABLE`
/// (`SQL_VARCHAR`), the size/position columns are `SQL_INTEGER`, and the
/// type/nullability columns are `SQL_SMALLINT`.
fn procedure_columns_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
    };
    ResultMeta {
        columns: vec![
            column("PROCEDURE_CAT", SQL_WVARCHAR, 128, true),
            column("PROCEDURE_SCHEM", SQL_WVARCHAR, 128, true),
            column("PROCEDURE_NAME", SQL_WVARCHAR, 134, false),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_TYPE", SQL_SMALLINT, 5, false),
            column("DATA_TYPE", SQL_SMALLINT, 5, false),
            column("TYPE_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_SIZE", SQL_INTEGER, 10, true),
            column("BUFFER_LENGTH", SQL_INTEGER, 10, true),
            column("DECIMAL_DIGITS", SQL_SMALLINT, 5, true),
            column("NUM_PREC_RADIX", SQL_SMALLINT, 5, true),
            column("NULLABLE", SQL_SMALLINT, 5, false),
            column("REMARKS", SQL_VARCHAR, 254, true),
            column("COLUMN_DEF", SQL_WVARCHAR, 4000, true),
            column("SQL_DATA_TYPE", SQL_SMALLINT, 5, false),
            column("SQL_DATETIME_SUB", SQL_SMALLINT, 5, true),
            column("CHAR_OCTET_LENGTH", SQL_INTEGER, 10, true),
            column("ORDINAL_POSITION", SQL_INTEGER, 10, false),
            column("IS_NULLABLE", SQL_VARCHAR, 254, true),
        ],
    }
}

/// One procedure-column row: NULL catalog, the sample schema and name, the
/// `@RETURN_VALUE` return-value column (`COLUMN_TYPE` 5), the `int` type
/// metadata, and `IS_NULLABLE` "NO".
fn procedure_column_row(procedure: &SampleProcedure) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            text_cell(procedure.schema),
            text_cell(procedure.name),
            text_cell("@RETURN_VALUE"),
            integer_cell(5),
            integer_cell(4),
            text_cell("int"),
            integer_cell(10),
            integer_cell(4),
            integer_cell(0),
            integer_cell(10),
            integer_cell(0),
            null_cell(),
            null_cell(),
            integer_cell(4),
            null_cell(),
            null_cell(),
            integer_cell(0),
            text_cell("NO"),
        ],
    }
}

/// Apply the `SQLProcedureColumns` filters to the sample catalog.
///
/// The catalog is a literal value; the sample has no catalog, so a null filter
/// is unconstrained and the empty literal (which denotes procedures without a
/// catalog) also matches, while any other literal does not. The schema,
/// procedure, and column names are search patterns: a null filter is
/// unconstrained and an empty pattern matches only the empty name. Each sample
/// procedure contributes one `@RETURN_VALUE` column.
fn filtered_procedure_columns(
    catalog: &Option<String>,
    schema: &Option<String>,
    proc: &Option<String>,
    column: &Option<String>,
) -> Vec<Row> {
    if !procedure_catalog_matches(catalog) {
        return Vec::new();
    }
    SAMPLE_PROCEDURES
        .iter()
        .filter(|procedure| table_name_matches(schema, procedure.schema))
        .filter(|procedure| table_name_matches(proc, procedure.name))
        .filter(|_| table_name_matches(column, "@RETURN_VALUE"))
        .map(procedure_column_row)
        .collect()
}

/// The fourteen reference columns of a `SQLForeignKeys` result set. The ten
/// character columns are `SQL_WVARCHAR` and `KEY_SEQ`, `UPDATE_RULE`,
/// `DELETE_RULE`, and `DEFERRABILITY` are `SQL_SMALLINT`.
fn foreign_keys_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
    };
    ResultMeta {
        columns: vec![
            column("PKTABLE_CAT", SQL_WVARCHAR, 128, true),
            column("PKTABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("PKTABLE_NAME", SQL_WVARCHAR, 128, false),
            column("PKCOLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("FKTABLE_CAT", SQL_WVARCHAR, 128, true),
            column("FKTABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("FKTABLE_NAME", SQL_WVARCHAR, 128, false),
            column("FKCOLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("KEY_SEQ", SQL_SMALLINT, 5, false),
            column("UPDATE_RULE", SQL_SMALLINT, 5, true),
            column("DELETE_RULE", SQL_SMALLINT, 5, true),
            column("FK_NAME", SQL_WVARCHAR, 128, true),
            column("PK_NAME", SQL_WVARCHAR, 128, true),
            column("DEFERRABILITY", SQL_SMALLINT, 5, true),
        ],
    }
}

/// One `SQLForeignKeys` row for the sample catalog: NULL catalog and schema on
/// both sides, `orders.customer_id` referring to `customers.customer_id`, and
/// the `FK_orders_customers`/`PK_customers` constraint names.
fn foreign_key_row() -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell("customers"),
            text_cell("customer_id"),
            null_cell(),
            null_cell(),
            text_cell("orders"),
            text_cell("customer_id"),
            integer_cell(1),
            integer_cell(1),
            integer_cell(1),
            text_cell("FK_orders_customers"),
            text_cell("PK_customers"),
            integer_cell(7),
        ],
    }
}

/// Apply the literal `SQLForeignKeys` filters to the sample catalog.
///
/// All six names are literal values, not search patterns. A null catalog or
/// schema filter is unconstrained, the captured catalog and schema names select
/// the sample catalog, and any other literal selects nothing. A null table
/// selects the mode; the host rejects both table names being null, so at least
/// one table name is present. The sample pair is the only relationship.
fn filtered_foreign_keys(
    pk_catalog: &Option<String>,
    pk_schema: &Option<String>,
    pk_table: &Option<String>,
    fk_catalog: &Option<String>,
    fk_schema: &Option<String>,
    fk_table: &Option<String>,
) -> Vec<Row> {
    if !catalog_matches(pk_catalog)
        || !schema_matches(pk_schema)
        || !catalog_matches(fk_catalog)
        || !schema_matches(fk_schema)
    {
        return Vec::new();
    }
    let matches = match (pk_table.as_deref(), fk_table.as_deref()) {
        (Some(pk), Some(fk)) => pk == "customers" && fk == "orders",
        (Some(pk), None) => pk == "customers",
        (None, Some(fk)) => fk == "orders",
        (None, None) => false,
    };
    if matches {
        vec![foreign_key_row()]
    } else {
        Vec::new()
    }
}
fn batched_columns(rows: Vec<Row>) -> Vec<Row> {
    let total = DEFAULT_PAGE_ROWS as usize + 2;
    let Some(template) = rows.first().cloned() else {
        return rows;
    };
    let mut rows = rows;
    while rows.len() < total {
        let index = rows.len();
        let mut row = template.clone();
        if let Some(cell) = row.cells.get_mut(3) {
            *cell = text_cell(&format!("column_{index}"));
        }
        rows.push(row);
    }
    rows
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
                })
                .collect(),
        };
    }

    if modeled_batch_select(query) {
        return batch_select_result(query);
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
    if normalize_sql(query) == UNKNOWN_NULLABILITY_QUERY {
        return page_from_typed(&["1"], SQL_INTEGER, 0);
    }
    if query.contains("select 'ab😀cd' as pair_text") {
        return page_from_typed(&["ab😀cd"], SQL_WVARCHAR, 0);
    }
    if query.contains("select '😀' as pair_text") {
        return page_from_typed(&["😀"], SQL_WVARCHAR, 0);
    }
    if let Some(case) = golden_case(query) {
        return page_from_rows(case.rows, case.columns);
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

fn page_from_rows(rows: &[&[Option<&str>]], columns: &[GoldenColumn]) -> Page {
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
    let full = page_from_rows(case.rows, case.columns);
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
    {
        if max_rows < minimum {
            return Some("MOCK_SIDECAR_REQUIRE_MAX_ROWS: max_rows is below the minimum");
        }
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
    let mut page = page_from_rows(case.rows, case.columns);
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
    let mut entries = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let key = (query.to_owned(), page_bound);
    if let Some(entry) = entries.get(&key) {
        return entry.clone();
    }
    #[cfg(test)]
    BENCH_BUILDS.fetch_add(1, Ordering::SeqCst);
    let entry = build_bench_entry(query, page_bound);
    report_line(&format!("bench_build {query} {page_bound}"));
    entries.insert(key, entry.clone());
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
        text.len() % 2 == 0,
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
        }),
    )
}

/// The searched-DML shapes the SQLRowCount scenarios use, matched on
/// normalized SQL. Anything else is not modeled here.
enum DmlReply {
    /// The statement affected this many rows.
    Affected(u64),
    /// The statement is a non-query with no affected-row count (DDL, whose
    /// count does not apply).
    NoCount,
    /// The statement matched no rows: `NO_DATA` with no diagnostic.
    NoData,
    /// The statement succeeded but the backend cannot report its count.
    Unavailable,
}

/// One remaining result of an executed batch. The immediate first result has
/// already been returned; a more_results reply serves these in order.
enum BatchResult {
    /// A result set's metadata and first bounded page.
    Result { result: ResultMeta, page: Page },
    /// A row-count-only result; `unavailable` is a suppressed count.
    Count { affected: u64, unavailable: bool },
}

/// Split an executed batch at semicolons. The fixture batches contain no
/// semicolon inside a literal, quoted identifier, or comment.
fn split_batch(query: &str) -> Vec<&str> {
    query
        .split(';')
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
        .collect()
}

fn dml_reply(normalized: &str) -> Option<DmlReply> {
    match normalized {
        "update customers set name = name where customer_id <= 2" => Some(DmlReply::Affected(2)),
        "update customers set name = name where customer_id <= 3" => Some(DmlReply::Affected(3)),
        "update customers set name = name where 1 = 0" => Some(DmlReply::NoData),
        "create table #row_count_temp (id int not null, name varchar(20) null)" => {
            Some(DmlReply::NoCount)
        }
        "insert into #row_count_temp (id, name) values (1, 'a')" => Some(DmlReply::Affected(1)),
        "insert into #row_count_temp (id, name) values (1, 'a'), (2, 'b')" => {
            Some(DmlReply::Affected(2))
        }
        "delete from #row_count_temp where id <= 2" => Some(DmlReply::Affected(2)),
        "update #row_count_temp set name = name where id = 99" => Some(DmlReply::NoData),
        "delete from #row_count_temp where id = 99" => Some(DmlReply::NoData),
        // The same modeled DML on an ANSI table name. The re-captured ANSI
        // scenarios and the host-local row-count tests use this forwarded
        // identifier; the `#` form above also passes through (ADR 0017 §2).
        "create table row_count_temp (id int not null, name varchar(20) null)" => {
            Some(DmlReply::NoCount)
        }
        "insert into row_count_temp (id, name) values (1, 'a')" => Some(DmlReply::Affected(1)),
        "insert into row_count_temp (id, name) values (1, 'a'), (2, 'b')" => {
            Some(DmlReply::Affected(2))
        }
        "delete from row_count_temp where id <= 2" => Some(DmlReply::Affected(2)),
        "update row_count_temp set name = name where id = 99" => Some(DmlReply::NoData),
        "delete from row_count_temp where id = 99" => Some(DmlReply::NoData),
        // A forwarded searched DML whose count the backend cannot report. The
        // separate table name marks the reply, not the result.
        "update row_count_unavailable set name = name where id = 99" => Some(DmlReply::Unavailable),
        _ => None,
    }
}

/// Build the reply for a modeled searched DML.
fn dml_operation(request_id: u64, connection_id: u64, reply: &DmlReply) -> Response {
    match reply {
        DmlReply::NoData => operation_with_status(
            request_id,
            OperationStatus::NoData,
            "",
            "",
            connection_id,
            None,
            None,
        ),
        DmlReply::NoCount => operation(request_id, true, "", "", connection_id, None),
        DmlReply::Affected(rows) => affected_rows_operation(request_id, connection_id, *rows),
        DmlReply::Unavailable => affected_rows_unavailable_operation(request_id, connection_id),
    }
}

/// A failed operation for a connection that already has results pending on
/// another statement (the captured SQL Server busy error).
fn busy_operation(request_id: u64, connection_id: u64) -> Response {
    operation(
        request_id,
        false,
        "HY000",
        "Connection is busy with results for another hstmt",
        connection_id,
        None,
    )
}

/// A successful operation that carries column metadata and its first page.
fn result_operation(
    request_id: u64,
    connection_id: u64,
    result: ResultMeta,
    page: Page,
) -> Response {
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: Some(result),
            page: Some(page),
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful catalog reply that omits the `Result` metadata, which the host
/// must reject as malformed (`HY000`) instead of opening a zero-column cursor.
/// `with_info` makes the reply a `SUCCESS_WITH_INFO` warning.
fn catalog_no_result(request_id: u64, connection_id: u64, with_info: bool) -> Response {
    let (status, sql_state, error_message) = if with_info {
        (
            OperationStatus::SuccessWithInfo,
            "01000",
            "mock catalog warning without a result",
        )
    } else {
        (OperationStatus::Success, "", "")
    };
    operation_with_status(
        request_id,
        status,
        sql_state,
        error_message,
        connection_id,
        None,
        None,
    )
}

/// A successful catalog reply with column metadata but no first page, which the
/// host installs as an empty cursor.
fn catalog_no_page(request_id: u64, connection_id: u64, result: ResultMeta) -> Response {
    operation_with_status(
        request_id,
        OperationStatus::Success,
        "",
        "",
        connection_id,
        Some(result),
        None,
    )
}

/// The result metadata a known golden query returns, or `None` when the mock
/// does not model the SQL. A prepared unknown statement still succeeds, with
/// no metadata, to mirror deferred server-side validation.
fn known_result(query: &str) -> Option<ResultMeta> {
    // A prepared batch reports the first statement's metadata; the remaining
    // statements run when SQLMoreResults advances.
    let query = split_batch(query).first().copied().unwrap_or(query);
    if let Some(case) = golden_case(query) {
        return Some(ResultMeta {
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
                })
                .collect(),
        });
    }
    if modeled_batch_select(query) {
        return Some(demo_result(query));
    }
    // A prepare of the descriptor-field IRD probe still reports its column even
    // though the empty `where 1 = 0` page is not a golden query case.
    if normalize_sql(query).contains("select name from customers where 1 = 0") {
        return Some(demo_result(query));
    }
    None
}

/// The batch statements the SQLMoreResults scenarios execute. Each shape is a
/// single result set the mock can materialize as metadata plus a page.
fn modeled_batch_select(query: &str) -> bool {
    let normalized = normalize_sql(query);
    [
        "select customer_id, name from customers where customer_id <= 2 order by customer_id",
        "select customer_id from customers where customer_id <= 2 order by customer_id",
        "select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id",
        "select order_id from orders where order_id <= 1003 order by order_id",
    ]
    .contains(&normalized.as_str())
}

/// Whether the mock models the SQL well enough to execute it. The fallback
/// shapes `demo_result`/`demo_page` synthesize count as modeled; anything else
/// is an unknown statement whose error the real driver defers to execute.
fn modeled_query(query: &str) -> bool {
    let normalized = normalize_sql(query);
    wide_decimal_value(query).is_some()
        || modeled_batch_select(query)
        || golden_case(query).is_some()
        || normalized.contains("where 1 = 0")
        || normalized.contains("select cast(null as int) as nullable_value")
        || normalized.contains("select 'ab😀cd' as pair_text")
        || normalized.contains("select '😀' as pair_text")
        || normalized.contains("select name from customers order by customer_id")
        || normalized.contains("select customer_id from customers order by customer_id")
        || normalized.contains("select name from customers where customer_id = ")
        || normalized
            .contains("select name from customers where cast(customer_id as varchar(10)) = cast(")
        || normalized == "select n from many_rows"
        || normalized == UNKNOWN_NULLABILITY_QUERY
}

/// Answer an `exec_direct` request after parameter substitution. Kept beside
/// the execute path so both routes see the same substituted SQL.
fn exec_direct_response(
    session: &mut Session,
    request_id: u64,
    exec: &ExecDirectRequest,
    query: &str,
    mode: &str,
) -> Response {
    let statements = split_batch(query);
    if statements.len() > 1 {
        return batch_response(
            session,
            request_id,
            exec.connection_id,
            exec.statement_id,
            &statements,
        );
    }
    if env_var("MOCK_SIDECAR_DIAGNOSTIC_MULTI").as_deref() == Some("1") {
        // A warning reply carrying three diagnostic records; the host posts
        // them in order instead of the single fallback.
        return operation_with_status(
            request_id,
            OperationStatus::SuccessWithInfo,
            "01000",
            "",
            exec.connection_id,
            Some(demo_result(query)),
            Some(demo_page(query)),
        );
    }
    if env_var("MOCK_SIDECAR_DIAGNOSTIC_ERROR_WITH_WARNING").as_deref() == Some("1") {
        // An error reply that also carries a warning record: the host reports
        // SQL_ERROR and keeps the record.
        return operation(
            request_id,
            false,
            "42000",
            "mock diagnostic failure",
            exec.connection_id,
            None,
        );
    }
    if mode == "exec-no-data" {
        // A searched statement that affected no rows: no payload and no
        // diagnostic, expressed through the explicit status.
        operation_with_status(
            request_id,
            OperationStatus::NoData,
            "",
            "",
            exec.connection_id,
            None,
            None,
        )
    } else if mode == "exec-success-with-info" {
        // A successful statement with an informational SQLSTATE, carrying the
        // same modeled Result/Page as a plain success.
        operation_with_status(
            request_id,
            OperationStatus::SuccessWithInfo,
            "01S02",
            "Option value changed",
            exec.connection_id,
            Some(demo_result(query)),
            Some(demo_page(query)),
        )
    } else if mode == "exec-success-with-info-affected" {
        // A searched DML that warns: the affected count is cached and the
        // warning SQLSTATE is posted. No result or page is carried.
        response(
            request_id,
            response::Body::Operation(OperationResponse {
                success: true,
                sql_state: "01S02".to_owned(),
                error_message: "Option value changed".to_owned(),
                connection_id: exec.connection_id,
                result: None,
                page: None,
                status: OperationStatus::SuccessWithInfo as i32,
                affected_rows: Some(2),
                affected_rows_unavailable: None,
                output_parameters: Vec::new(),
                diagnostics: Vec::new(),
            }),
        )
    } else if mode == "exec-affected-rows-overflow" {
        // A success reply whose affected-row count does not fit SQLLEN, so the
        // host rejects the malformed count with HY000.
        affected_rows_operation(request_id, exec.connection_id, u64::MAX)
    } else if query.contains("FAIL") {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock execute failure".to_owned());
        operation(
            request_id,
            false,
            &state,
            &message,
            exec.connection_id,
            None,
        )
    } else if mode == "exec-fail" {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock execute failure".to_owned());
        operation(
            request_id,
            false,
            &state,
            &message,
            exec.connection_id,
            None,
        )
    } else if let Some(reply) = dml_reply(&normalize_sql(query)) {
        // A searched DML is a non-query: it replaces the statement's cursor
        // with no result and carries only its affected-row outcome.
        session.clear_catalog_cursor(exec.connection_id, exec.statement_id);
        session
            .pending_fetch
            .remove(&(exec.connection_id, exec.statement_id));
        session
            .static_snapshots
            .remove(&(exec.connection_id, exec.statement_id));
        session.deactivate(exec.connection_id, exec.statement_id);
        dml_operation(request_id, exec.connection_id, &reply)
    } else if session.is_busy(exec.connection_id, exec.statement_id) {
        // SQL_MAX_CONCURRENT_ACTIVITIES is 1: another statement already has
        // results pending. Leave every piece of state unchanged.
        busy_operation(request_id, exec.connection_id)
    } else {
        session.activate(exec.connection_id, exec.statement_id);
        session.clear_catalog_cursor(exec.connection_id, exec.statement_id);
        session
            .pending_fetch
            .remove(&(exec.connection_id, exec.statement_id));
        session
            .static_snapshots
            .remove(&(exec.connection_id, exec.statement_id));
        report_line(&format!(
            "exec_direct {} {} static_cursor={} row_limit={} {}",
            exec.connection_id,
            exec.statement_id,
            u8::from(exec.static_cursor),
            exec.row_limit,
            query
        ));
        if env_var("MOCK_SIDECAR_OVERSIZE_REPLY").as_deref() == Some("1")
            && query.contains("customer_id")
        {
            // Ignore `max_bytes` and answer with a page over the 64 MiB
            // transport bound: the host must report one per-request failure
            // and keep the session usable for the next connection.
            return result_operation(
                request_id,
                exec.connection_id,
                demo_result(query),
                oversize_page(),
            );
        }
        if exec.static_cursor {
            let (snapshot, mut page) =
                static_snapshot(query, exec.row_limit, exec.max_rows, exec.max_bytes);
            if mode == "static-malformed-row-count" {
                // A non-empty page that claims a smaller snapshot than the
                // rows it returned.
                page.row_count = 1;
                page.has_more = false;
            } else if mode == "static-malformed-first-row" {
                // A non-empty page that does not report its first row.
                page.first_row = 0;
            } else {
                report_line(&format!(
                    "static_snapshot {} {} row_count={}",
                    exec.connection_id,
                    exec.statement_id,
                    snapshot.rows.len()
                ));
                session
                    .static_snapshots
                    .insert((exec.connection_id, exec.statement_id), snapshot);
            }
            result_operation(request_id, exec.connection_id, demo_result(query), page)
        } else if mode == "exec-malformed-cell" {
            let mut page = demo_page(query);
            // Replace the first cell with a value from the wrong type family;
            // the fetch succeeds and the host rejects the read.
            if let Some(cell) = page.rows.first_mut().and_then(|row| row.cells.first_mut()) {
                *cell = text_cell("not-an-integer");
            }
            result_operation(request_id, exec.connection_id, demo_result(query), page)
        } else if matches!(
            mode,
            "fetch-batches" | "fetch-wrong-body" | "fetch-success-no-page" | "cancel-fetch"
        ) && !query.contains("where 1 = 0")
        {
            let mut full = demo_page(query);
            let first = if full.rows.is_empty() {
                Page::default()
            } else {
                let first_row = full.rows.remove(0);
                session
                    .pending_fetch
                    .insert((exec.connection_id, exec.statement_id), full);
                Page {
                    rows: vec![first_row],
                    has_more: true,
                    ..Default::default()
                }
            };
            result_operation(request_id, exec.connection_id, demo_result(query), first)
        } else if mode == "bench" {
            let entry = bench_entry(query, effective_page_bound(exec.max_rows));
            if let Some(remainder) = entry.remainder {
                session
                    .pending_fetch
                    .insert((exec.connection_id, exec.statement_id), remainder);
            }
            result_operation(request_id, exec.connection_id, entry.result, entry.page)
        } else if mode == "bench-floor" {
            // The null-result control: a success with no columns and no cursor.
            session.deactivate(exec.connection_id, exec.statement_id);
            operation(request_id, true, "", "", exec.connection_id, None)
        } else {
            let page = golden_page(
                session,
                exec.connection_id,
                exec.statement_id,
                query,
                exec.max_rows,
                exec.max_bytes,
            )
            .unwrap_or_else(|| demo_page(query));
            result_operation(request_id, exec.connection_id, demo_result(query), page)
        }
    }
}

/// Classify one non-first batch statement into the result a later
/// `SQLMoreResults` serves: a result set with its page, or a row count. A
/// searched DML that affects no rows still advances with SQL_SUCCESS in a
/// batch, so it becomes a zero count rather than `NO_DATA`.
fn batch_result_item(statement: &str) -> Option<BatchResult> {
    let normalized = normalize_sql(statement);
    if let Some(reply) = dml_reply(&normalized) {
        return Some(match reply {
            DmlReply::Affected(rows) => BatchResult::Count {
                affected: rows,
                unavailable: false,
            },
            DmlReply::NoData => BatchResult::Count {
                affected: 0,
                unavailable: false,
            },
            DmlReply::NoCount => BatchResult::Count {
                affected: 0,
                unavailable: true,
            },
            DmlReply::Unavailable => BatchResult::Count {
                affected: 0,
                unavailable: true,
            },
        });
    }
    if modeled_query(statement) {
        return Some(BatchResult::Result {
            result: demo_result(statement),
            page: demo_page(statement),
        });
    }
    None
}

/// Execute a multi-statement batch: return the first result set or count and
/// retain the rest for `SQLMoreResults`.
fn batch_response(
    session: &mut Session,
    request_id: u64,
    connection_id: u64,
    statement_id: u64,
    statements: &[&str],
) -> Response {
    if session.is_busy(connection_id, statement_id) {
        return busy_operation(request_id, connection_id);
    }
    let mut remaining = Vec::new();
    for statement in &statements[1..] {
        let Some(item) = batch_result_item(statement) else {
            return operation(
                request_id,
                false,
                "HY000",
                "unknown query",
                connection_id,
                None,
            );
        };
        remaining.push(item);
    }

    session.clear_catalog_cursor(connection_id, statement_id);
    session.pending_fetch.remove(&(connection_id, statement_id));
    session
        .static_snapshots
        .remove(&(connection_id, statement_id));

    let first = statements[0];
    let normalized = normalize_sql(first);
    let key = (connection_id, statement_id);
    if let Some(reply) = dml_reply(&normalized) {
        // A batch whose first statement is a DML reports it directly and keeps
        // the rest queued.
        session.activate(connection_id, statement_id);
        session.batch_results.insert(key, remaining);
        return dml_operation(request_id, connection_id, &reply);
    }
    if !modeled_query(first) {
        return operation(
            request_id,
            false,
            "HY000",
            "unknown query",
            connection_id,
            None,
        );
    }
    report_line(&format!(
        "exec_direct {connection_id} {statement_id} batch={}",
        statements.len()
    ));
    session.activate(connection_id, statement_id);
    session.batch_results.insert(key, remaining);
    result_operation(
        request_id,
        connection_id,
        demo_result(first),
        demo_page(first),
    )
}

/// A successful reply for a row-count-only more_results result. A suppressed
/// count is `affected_rows_unavailable`.
fn count_operation(
    request_id: u64,
    connection_id: u64,
    affected: u64,
    unavailable: bool,
) -> Response {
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
            affected_rows: if unavailable { None } else { Some(affected) },
            affected_rows_unavailable: unavailable.then_some(true),
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
        }),
    )
}

/// Byte offsets of `?` markers outside SQL literals, quoted or bracketed
/// identifiers, and `--`/`/* */` comments, matching the host's scan.
fn marker_positions(query: &str) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        Plain,
        Single,
        Double,
        Bracket,
        LineComment,
        BlockComment,
    }

    let bytes = query.as_bytes();
    let mut state = State::Plain;
    let mut positions = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        match state {
            State::Plain => match byte {
                b'\'' => state = State::Single,
                b'"' => state = State::Double,
                b'[' => state = State::Bracket,
                b'-' if bytes.get(index + 1) == Some(&b'-') => {
                    state = State::LineComment;
                    index += 1;
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    state = State::BlockComment;
                    index += 1;
                }
                b'?' => positions.push(index),
                _ => {}
            },
            State::Single => {
                if byte == b'\'' {
                    if bytes.get(index + 1) == Some(&b'\'') {
                        index += 1;
                    } else {
                        state = State::Plain;
                    }
                }
            }
            State::Double => {
                if byte == b'"' {
                    if bytes.get(index + 1) == Some(&b'"') {
                        index += 1;
                    } else {
                        state = State::Plain;
                    }
                }
            }
            State::Bracket => {
                if byte == b']' {
                    state = State::Plain;
                }
            }
            State::LineComment => {
                if byte == b'\n' {
                    state = State::Plain;
                }
            }
            State::BlockComment => {
                if byte == b'*' && bytes.get(index + 1) == Some(&b'/') {
                    state = State::Plain;
                    index += 1;
                }
            }
        }
        index += 1;
    }
    positions
}

/// Replace each `?` marker with the corresponding parameter's SQL literal.
///
/// The mock models the simple convention the samples use: markers appear in
/// parameter-number order, every marker is bound, and the substituted text is
/// what the query router matches. A count or number mismatch is `07002`.
fn substitute_parameters(
    query: &str,
    parameters: &[Parameter],
) -> Result<String, (&'static str, String)> {
    // Only input-capable parameters supply a value or take part in the marker
    // count; an output-only binding carries no input value (ADR 0004).
    let input_parameters: Vec<&Parameter> = parameters
        .iter()
        .filter(|parameter| is_input_capable(parameter))
        .collect();
    let markers = marker_positions(query);
    if markers.len() != input_parameters.len() {
        return Err((
            "07002",
            format!(
                "wrong number of parameters: {} markers, {} bound",
                markers.len(),
                input_parameters.len()
            ),
        ));
    }

    let mut substituted = String::with_capacity(query.len());
    let mut start = 0usize;
    for (next, position) in markers.iter().enumerate() {
        let parameter = input_parameters[next];
        if parameter.number != (next + 1) as u32 {
            return Err((
                "07002",
                format!(
                    "parameter {} is out of order; expected {}",
                    parameter.number,
                    next + 1
                ),
            ));
        }
        substituted.push_str(&query[start..*position]);
        substituted.push_str(&parameter_literal(parameter)?);
        start = position + 1;
    }
    substituted.push_str(&query[start..]);
    Ok(substituted)
}

/// One parameter's SQL literal for substitution.
fn parameter_literal(parameter: &Parameter) -> Result<String, (&'static str, String)> {
    let Some(cell) = parameter.value.as_ref() else {
        return Err(("HY000", "a parameter has no value".to_owned()));
    };
    if cell.null {
        return Ok("NULL".to_owned());
    }
    let Some(value) = cell.value.as_ref() else {
        return Err(("HY000", "a non-NULL parameter has no value".to_owned()));
    };
    match value.kind.as_ref() {
        Some(value::Kind::Integer(integer)) => Ok(integer.to_string()),
        Some(value::Kind::DecimalValue(decimal)) => Ok(decimal_literal(decimal)),
        Some(value::Kind::DoubleValue(double)) => Ok(double.to_string()),
        Some(value::Kind::Bit(bit)) => Ok(if *bit { "1" } else { "0" }.to_owned()),
        Some(value::Kind::Text(text)) => Ok(format!("'{}'", text.replace('\'', "''"))),
        Some(value::Kind::Timestamp(timestamp)) => {
            let fraction = if timestamp.nanosecond == 0 {
                String::new()
            } else {
                format!(".{:09}", timestamp.nanosecond)
            };
            Ok(format!(
                "'{:04}-{:02}-{:02} {:02}:{:02}:{:02}{fraction}'",
                timestamp.year,
                timestamp.month,
                timestamp.day,
                timestamp.hour,
                timestamp.minute,
                timestamp.second
            ))
        }
        Some(value::Kind::Date(date)) => Ok(format!(
            "'{:04}-{:02}-{:02}'",
            date.year, date.month, date.day
        )),
        Some(value::Kind::Time(time)) => {
            let fraction = if time.nanosecond == 0 {
                String::new()
            } else {
                format!(".{:09}", time.nanosecond)
            };
            Ok(format!(
                "'{:02}:{:02}:{:02}{fraction}'",
                time.hour, time.minute, time.second
            ))
        }
        Some(value::Kind::Binary(_)) => Err((
            "HYC00",
            "binary parameter literals are not modeled".to_owned(),
        )),
        None => Err(("HY000", "a non-NULL parameter has no value kind".to_owned())),
    }
}

fn decimal_literal(decimal: &DecimalValue) -> String {
    // A non-empty `unscaled_be` is authoritative.
    let unscaled = if decimal.unscaled_be.is_empty() {
        i128::from(decimal.unscaled)
    } else {
        decode_unscaled_be(&decimal.unscaled_be)
    };
    let scale = usize::try_from(decimal.scale).unwrap_or(0);
    let sign = if unscaled < 0 { "-" } else { "" };
    let digits = unscaled.unsigned_abs().to_string();
    if scale == 0 {
        return format!("{sign}{digits}");
    }
    let digits = if digits.len() <= scale {
        format!("{}{}", "0".repeat(scale + 1 - digits.len()), digits)
    } else {
        digits
    };
    let split = digits.len() - scale;
    format!("{sign}{}.{}", &digits[..split], &digits[split..])
}

/// Whether a bound parameter supplies an input value.
fn is_input_capable(parameter: &Parameter) -> bool {
    matches!(parameter.input_output_type, 0 | 2)
}

/// Whether a bound parameter can return an output value.
fn is_output_capable(parameter: &Parameter) -> bool {
    matches!(parameter.input_output_type, 2 | 4)
}

/// The deterministic output records the mock returns for one execution: one
/// `OutputParameter` per output-capable binding, in ascending number order.
/// The `OUTPUT_NULL` token makes every record a NULL cell; a type the mock does
/// not model is omitted.
fn output_parameters(query: &str, parameters: &[Parameter]) -> Vec<OutputParameter> {
    let null = query.contains("OUTPUT_NULL");
    let mut capable: Vec<&Parameter> = parameters
        .iter()
        .filter(|parameter| is_output_capable(parameter))
        .collect();
    capable.sort_by_key(|parameter| parameter.number);

    let mut outputs = Vec::with_capacity(capable.len());
    for parameter in capable {
        let cell = if null {
            null_cell()
        } else {
            let Some(cell) = output_cell(parameter.sql_type, parameter.number) else {
                continue;
            };
            cell
        };
        outputs.push(OutputParameter {
            number: parameter.number,
            value: Some(cell),
        });
    }
    outputs
}

/// One deterministic typed output value for an SQL type.
fn output_cell(sql_type: i32, number: u32) -> Option<Cell> {
    Some(match sql_type {
        1 | 12 | -1 | -8 | -9 | -10 => text_cell(&format!("output-{number}")),
        -6 | 5 | 4 | -5 => integer_cell(i64::from(40 + number)),
        SQL_BIT => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Bit(true)),
            }),
        },
        6..=8 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::DoubleValue(2.5)),
            }),
        },
        2 | 3 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::DecimalValue(DecimalValue {
                    unscaled: 125,
                    scale: 1,
                    unscaled_be: Vec::new(),
                })),
            }),
        },
        11 | 93 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Timestamp(TimestampValue {
                    year: 2024,
                    month: 1,
                    day: 2,
                    hour: 3,
                    minute: 4,
                    second: 5,
                    nanosecond: 0,
                })),
            }),
        },
        -4..=-2 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Binary(vec![0x01, 0x02])),
            }),
        },
        _ => return None,
    })
}

/// Attach the mock's output records to a successful execute reply.
fn attach_output_parameters(
    mut reply: Response,
    query: &str,
    parameters: &[Parameter],
) -> Response {
    let records = output_parameters(query, parameters);
    if records.is_empty() {
        return reply;
    }
    if let Some(response::Body::Operation(operation)) = reply.body.as_mut()
        && operation.success
    {
        operation.output_parameters = records;
    }
    reply
}

/// Answer an `execute` request with the query a successful `prepare` stored.
/// An empty statement and a non-query succeed without a result or page; a
/// modeled statement returns the same `Result` and first `Page` as
/// `exec_direct`; anything else returns the deferred error.
#[allow(clippy::too_many_arguments)]
fn execute_prepared(
    session: &mut Session,
    request_id: u64,
    connection_id: u64,
    statement_id: u64,
    query: &str,
    static_cursor: bool,
    row_limit: u64,
    max_rows: u32,
    max_bytes: u32,
    mode: &str,
) -> Response {
    let statements = split_batch(query);
    if statements.len() > 1 {
        return batch_response(
            session,
            request_id,
            connection_id,
            statement_id,
            &statements,
        );
    }
    session.clear_batch_results(connection_id, statement_id);
    let normalized = normalize_sql(query);
    let non_query = normalized.is_empty();
    if !non_query && session.is_busy(connection_id, statement_id) {
        // SQL_MAX_CONCURRENT_ACTIVITIES is 1: another statement already has
        // results pending. Leave every piece of state unchanged.
        return busy_operation(request_id, connection_id);
    }
    session.clear_catalog_cursor(connection_id, statement_id);
    session.pending_fetch.remove(&(connection_id, statement_id));
    session
        .static_snapshots
        .remove(&(connection_id, statement_id));
    report_line(&format!(
        "execute {connection_id} {statement_id} static_cursor={} row_limit={row_limit}",
        u8::from(static_cursor)
    ));
    if non_query {
        // A non-query replaces the statement's cursor with no result, so it
        // releases the connection's slot.
        session.deactivate(connection_id, statement_id);
        return operation(request_id, true, "", "", connection_id, None);
    }
    if let Some(reply) = dml_reply(&normalized) {
        session.deactivate(connection_id, statement_id);
        return dml_operation(request_id, connection_id, &reply);
    }
    if modeled_query(query) {
        session.activate(connection_id, statement_id);
        if static_cursor {
            let (snapshot, mut page) = static_snapshot(query, row_limit, max_rows, max_bytes);
            if mode == "execute-malformed-static-page" {
                // A rejected static page whose reply also names an extra
                // column. The host must not install the rejected result's
                // metadata on the statement.
                let mut result = demo_result(query);
                result.columns.push(Column {
                    name: "rejected".to_owned(),
                    ..Default::default()
                });
                page.first_row = 0;
                return result_operation(request_id, connection_id, result, page);
            }
            report_line(&format!(
                "static_snapshot {connection_id} {statement_id} row_count={}",
                snapshot.rows.len()
            ));
            session
                .static_snapshots
                .insert((connection_id, statement_id), snapshot);
            return result_operation(request_id, connection_id, demo_result(query), page);
        }
        if mode == "bench" {
            let entry = bench_entry(query, effective_page_bound(max_rows));
            if let Some(remainder) = entry.remainder {
                session
                    .pending_fetch
                    .insert((connection_id, statement_id), remainder);
            }
            return result_operation(request_id, connection_id, entry.result, entry.page);
        }
        if mode == "bench-floor" {
            // The null-result control: a success with no columns and no cursor.
            session.deactivate(connection_id, statement_id);
            return operation(request_id, true, "", "", connection_id, None);
        }
        let page = golden_page(
            session,
            connection_id,
            statement_id,
            query,
            max_rows,
            max_bytes,
        )
        .unwrap_or_else(|| demo_page(query));
        return result_operation(request_id, connection_id, demo_result(query), page);
    }
    operation(
        request_id,
        false,
        "HY000",
        "unknown query",
        connection_id,
        None,
    )
}

/// A successful operation that carries optional column metadata and no page,
/// as a prepare reply does.
fn prepared_operation(request_id: u64, connection_id: u64, result: Option<ResultMeta>) -> Response {
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
        }),
    )
}

/// Count `?` parameter markers with the same literal/comment scan the
/// substitution uses.
fn parameter_marker_count(query: &str) -> usize {
    marker_positions(query).len()
}

/// A successful `describe_param` reply carrying one parameter's metadata. The
/// shape is deterministic so the host's indexing is observable: parameter `n`
/// is a VARCHAR whose column size is `10 * n`.
fn describe_param_success(request_id: u64, parameter_number: u32) -> Response {
    response(
        request_id,
        response::Body::DescribeParam(DescribeParamResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            parameter: Some(ParameterMetadata {
                data_type: SQL_VARCHAR,
                column_size: 10 * u64::from(parameter_number),
                decimal_digits: 0,
                nullable: SQL_NULLABLE,
            }),
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful `describe_param` reply the host must reject as malformed: the
/// SQL type identifier is not a valid ODBC SQL type.
fn describe_param_malformed(request_id: u64) -> Response {
    response(
        request_id,
        response::Body::DescribeParam(DescribeParamResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            parameter: Some(ParameterMetadata {
                data_type: 9999,
                column_size: 1,
                decimal_digits: 0,
                nullable: SQL_NULLABLE,
            }),
            diagnostics: Vec::new(),
        }),
    )
}

/// A failed `describe_param` reply.
fn describe_param_failure(request_id: u64, sql_state: &str, error_message: &str) -> Response {
    response(
        request_id,
        response::Body::DescribeParam(DescribeParamResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: error_message.to_owned(),
            parameter: None,
            diagnostics: Vec::new(),
        }),
    )
}

/// The sidecar's forwarded-attribute policy outcome (ADR 0012 decision 3).
enum AttributeOutcome {
    /// The set was stored or the get was read; the option carries a get value.
    Ok(Option<u64>),
    /// A set whose value was substituted; the call warns `01S02`.
    Substituted(u64),
    /// The set or get failed with a SQLSTATE and message.
    Failed(&'static str, &'static str),
}

/// Apply the forwarded set policy to one stored statement attribute.
fn set_attribute_value(
    store: &mut HashMap<i32, u64>,
    attribute: i32,
    value: u64,
) -> AttributeOutcome {
    match attribute {
        SQL_ATTR_NOSCAN => match value {
            SQL_NOSCAN_OFF | SQL_NOSCAN_ON => {
                store.insert(attribute, value);
                AttributeOutcome::Ok(None)
            }
            _ => AttributeOutcome::Failed("HY024", "invalid SQL_ATTR_NOSCAN value"),
        },
        SQL_ATTR_USE_BOOKMARKS => match value {
            SQL_UB_OFF | SQL_UB_ON | SQL_UB_VARIABLE => {
                store.insert(attribute, value);
                AttributeOutcome::Ok(None)
            }
            _ => AttributeOutcome::Failed("HY024", "invalid SQL_ATTR_USE_BOOKMARKS value"),
        },
        SQL_ATTR_ASYNC_ENABLE => match value {
            SQL_ASYNC_ENABLE_OFF => {
                store.insert(attribute, value);
                AttributeOutcome::Ok(None)
            }
            SQL_ASYNC_ENABLE_ON => {
                AttributeOutcome::Failed("HYC00", "asynchronous execution is not implemented")
            }
            _ => AttributeOutcome::Failed("HY024", "invalid SQL_ATTR_ASYNC_ENABLE value"),
        },
        SQL_ATTR_KEYSET_SIZE => {
            let signed = value as i64;
            if signed < 0 {
                AttributeOutcome::Failed("HY024", "SQL_ATTR_KEYSET_SIZE must not be negative")
            } else {
                // A positive keyset size is substituted with 0 (the only
                // supported value) and warns `01S02`.
                store.insert(attribute, 0);
                if signed == 0 {
                    AttributeOutcome::Ok(None)
                } else {
                    AttributeOutcome::Substituted(0)
                }
            }
        }
        SQL_ATTR_ENABLE_AUTO_IPD => match value {
            0 => {
                store.insert(attribute, value);
                AttributeOutcome::Ok(None)
            }
            1 => AttributeOutcome::Failed("HYC00", "automatic IPD population is not implemented"),
            _ => AttributeOutcome::Failed("HY024", "invalid SQL_ATTR_ENABLE_AUTO_IPD value"),
        },
        SQL_ATTR_METADATA_ID => {
            AttributeOutcome::Failed("HYC00", "metadata identifiers are not implemented")
        }
        SQL_ATTR_MAX_LENGTH => {
            AttributeOutcome::Failed("HYC00", "SQL_ATTR_MAX_LENGTH is not implemented")
        }
        SQL_ATTR_SIMULATE_CURSOR => {
            AttributeOutcome::Failed("HYC00", "cursor simulation is not implemented")
        }
        SQL_ATTR_FETCH_BOOKMARK_PTR
        | SQL_ATTR_PARAM_BIND_OFFSET_PTR
        | SQL_ATTR_PARAM_BIND_TYPE
        | SQL_ATTR_PARAM_OPERATION_PTR
        | SQL_ATTR_PARAM_STATUS_PTR
        | SQL_ATTR_PARAMS_PROCESSED_PTR
        | SQL_ATTR_PARAMSET_SIZE
        | SQL_ATTR_ROW_OPERATION_PTR => AttributeOutcome::Failed(
            "HYC00",
            "parameter arrays and bookmark pointers are not implemented",
        ),
        _ => AttributeOutcome::Failed("HY092", "invalid attribute/option identifier"),
    }
}

/// Apply the forwarded get policy to one stored statement attribute.
fn get_attribute_value(store: &HashMap<i32, u64>, attribute: i32) -> AttributeOutcome {
    match attribute {
        SQL_ATTR_NOSCAN => AttributeOutcome::Ok(Some(
            store.get(&attribute).copied().unwrap_or(SQL_NOSCAN_OFF),
        )),
        SQL_ATTR_USE_BOOKMARKS => {
            AttributeOutcome::Ok(Some(store.get(&attribute).copied().unwrap_or(SQL_UB_OFF)))
        }
        SQL_ATTR_ASYNC_ENABLE => AttributeOutcome::Ok(Some(SQL_ASYNC_ENABLE_OFF)),
        SQL_ATTR_KEYSET_SIZE | SQL_ATTR_ENABLE_AUTO_IPD => AttributeOutcome::Ok(Some(0)),
        SQL_ATTR_METADATA_ID => {
            AttributeOutcome::Failed("HYC00", "metadata identifiers are not implemented")
        }
        SQL_ATTR_MAX_LENGTH => {
            AttributeOutcome::Failed("HYC00", "SQL_ATTR_MAX_LENGTH is not implemented")
        }
        SQL_ATTR_SIMULATE_CURSOR => {
            AttributeOutcome::Failed("HYC00", "cursor simulation is not implemented")
        }
        SQL_ATTR_FETCH_BOOKMARK_PTR
        | SQL_ATTR_PARAM_BIND_OFFSET_PTR
        | SQL_ATTR_PARAM_BIND_TYPE
        | SQL_ATTR_PARAM_OPERATION_PTR
        | SQL_ATTR_PARAM_STATUS_PTR
        | SQL_ATTR_PARAMS_PROCESSED_PTR
        | SQL_ATTR_PARAMSET_SIZE
        | SQL_ATTR_ROW_OPERATION_PTR => AttributeOutcome::Failed(
            "HYC00",
            "parameter arrays and bookmark pointers are not implemented",
        ),
        _ => AttributeOutcome::Failed("HY092", "invalid attribute/option identifier"),
    }
}

/// A successful `attribute` reply, carrying a get value when there is one.
fn attribute_success(request_id: u64, value: Option<u64>) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            status: OperationStatus::Success as i32,
            value: value.map(attribute_response::Value::Integer),
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful `attribute` reply carrying any get value oneof.
fn attribute_value_success(request_id: u64, value: Option<attribute_response::Value>) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            status: OperationStatus::Success as i32,
            value,
            diagnostics: Vec::new(),
        }),
    )
}

/// An `attribute` reply reporting that the attribute holds no value.
fn attribute_no_data(request_id: u64) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: false,
            sql_state: String::new(),
            error_message: String::new(),
            status: OperationStatus::NoData as i32,
            value: None,
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful `attribute` reply that substituted a value (`01S02`).
fn attribute_warning(request_id: u64, value: u64) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: true,
            sql_state: "01S02".to_owned(),
            error_message: "Option value changed: the keyset size is substituted with 0".to_owned(),
            status: OperationStatus::SuccessWithInfo as i32,
            value: Some(attribute_response::Value::Integer(value)),
            diagnostics: Vec::new(),
        }),
    )
}

/// A failed `attribute` reply.
fn attribute_failure(request_id: u64, sql_state: &str, error_message: &str) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: error_message.to_owned(),
            status: OperationStatus::Error as i32,
            value: None,
            diagnostics: Vec::new(),
        }),
    )
}

/// The sidecar's forwarded-connection-attribute policy outcome (ADR 0012
/// decision 3). Connection scope does not require the `connected` flag; the
/// store lives from `alloc_connect` to `free_connect`.
enum ConnectionAttributeOutcome {
    /// The set was stored or the get was read.
    Ok(Option<attribute_response::Value>),
    /// The catalog was never set; the get is `SQL_NO_DATA`.
    NoData,
    /// The set or get failed with a SQLSTATE and message.
    Failed(&'static str, &'static str),
}

/// Apply the forwarded set policy to one stored connection attribute.
fn set_connection_attribute_value(
    store: &mut ConnectionAttributeStore,
    attribute: i32,
    value: set_attribute_request::Value,
) -> ConnectionAttributeOutcome {
    if attribute == SQL_ATTR_CURRENT_CATALOG {
        return match value {
            set_attribute_request::Value::Text(text) => {
                store.catalog = Some(text);
                ConnectionAttributeOutcome::Ok(None)
            }
            set_attribute_request::Value::Null(_) => {
                ConnectionAttributeOutcome::Failed("HY009", "Invalid use of null pointer")
            }
            set_attribute_request::Value::Integer(_) => {
                ConnectionAttributeOutcome::Failed("HY024", "invalid attribute value")
            }
        };
    }
    let integer = match value {
        set_attribute_request::Value::Integer(value) => value,
        _ => return ConnectionAttributeOutcome::Failed("HY024", "invalid attribute value"),
    };
    let signed = integer as i64;
    match attribute {
        SQL_ATTR_ACCESS_MODE => match integer {
            SQL_MODE_READ_WRITE | SQL_MODE_READ_ONLY => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            _ => ConnectionAttributeOutcome::Failed("HY024", "invalid SQL_ATTR_ACCESS_MODE value"),
        },
        SQL_ATTR_AUTOCOMMIT => match integer {
            SQL_AUTOCOMMIT_ON => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            SQL_AUTOCOMMIT_OFF => ConnectionAttributeOutcome::Failed(
                "HYC00",
                "transaction support is not implemented",
            ),
            _ => ConnectionAttributeOutcome::Failed("HY024", "invalid SQL_ATTR_AUTOCOMMIT value"),
        },
        SQL_ATTR_LOGIN_TIMEOUT | SQL_ATTR_CONNECTION_TIMEOUT | SQL_ATTR_PACKET_SIZE => {
            if signed < 0 {
                ConnectionAttributeOutcome::Failed("HY024", "the attribute must not be negative")
            } else {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
        }
        SQL_ATTR_QUIET_MODE => {
            store.integers.insert(attribute, integer);
            ConnectionAttributeOutcome::Ok(None)
        }
        SQL_ATTR_TXN_ISOLATION => match integer {
            SQL_TXN_READ_COMMITTED => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            SQL_TXN_READ_UNCOMMITTED | SQL_TXN_REPEATABLE_READ | SQL_TXN_SERIALIZABLE => {
                ConnectionAttributeOutcome::Failed(
                    "HYC00",
                    "transaction isolation levels are not implemented",
                )
            }
            _ => {
                ConnectionAttributeOutcome::Failed("HY024", "invalid SQL_ATTR_TXN_ISOLATION value")
            }
        },
        SQL_ATTR_ASYNC_ENABLE => match integer {
            SQL_ASYNC_ENABLE_OFF => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            SQL_ASYNC_ENABLE_ON => ConnectionAttributeOutcome::Failed(
                "HYC00",
                "asynchronous execution is not implemented",
            ),
            _ => ConnectionAttributeOutcome::Failed("HY024", "invalid SQL_ATTR_ASYNC_ENABLE value"),
        },
        SQL_ATTR_DISCONNECT_BEHAVIOR => match integer {
            SQL_DRIVER_NOPROMPT => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            SQL_DRIVER_COMPLETE | SQL_DRIVER_PROMPT | SQL_DRIVER_COMPLETE_REQUIRED => {
                ConnectionAttributeOutcome::Failed(
                    "HYC00",
                    "disconnect prompting is not implemented",
                )
            }
            _ => ConnectionAttributeOutcome::Failed(
                "HY024",
                "invalid SQL_ATTR_DISCONNECT_BEHAVIOR value",
            ),
        },
        SQL_ATTR_AUTO_IPD => ConnectionAttributeOutcome::Failed(
            "HY092",
            "invalid attribute/option identifier: the attribute is read-only",
        ),
        SQL_ATTR_METADATA_ID => {
            ConnectionAttributeOutcome::Failed("HYC00", "metadata identifiers are not implemented")
        }
        SQL_ATTR_TRACE
        | SQL_ATTR_TRACEFILE
        | SQL_ATTR_TRANSLATE_LIB
        | SQL_ATTR_TRANSLATE_OPTION
        | SQL_ATTR_ODBC_CURSORS
        | SQL_ATTR_ENLIST_IN_DTC
        | SQL_ATTR_ENLIST_IN_XA => ConnectionAttributeOutcome::Failed(
            "HYC00",
            "this attribute is managed by the Driver Manager or the environment",
        ),
        _ => ConnectionAttributeOutcome::Failed("HY092", "invalid attribute/option identifier"),
    }
}

/// Apply the forwarded get policy to one stored connection attribute.
fn get_connection_attribute_value(
    store: &ConnectionAttributeStore,
    attribute: i32,
) -> ConnectionAttributeOutcome {
    let integer = |value: u64| {
        ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(value)))
    };
    match attribute {
        SQL_ATTR_ACCESS_MODE => integer(
            store
                .integers
                .get(&attribute)
                .copied()
                .unwrap_or(SQL_MODE_READ_WRITE),
        ),
        SQL_ATTR_LOGIN_TIMEOUT
        | SQL_ATTR_CONNECTION_TIMEOUT
        | SQL_ATTR_PACKET_SIZE
        | SQL_ATTR_QUIET_MODE => integer(store.integers.get(&attribute).copied().unwrap_or(0)),
        SQL_ATTR_CURRENT_CATALOG => match &store.catalog {
            Some(text) => {
                ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Text(text.clone())))
            }
            None => ConnectionAttributeOutcome::NoData,
        },
        SQL_ATTR_AUTOCOMMIT => integer(SQL_AUTOCOMMIT_ON),
        SQL_ATTR_TXN_ISOLATION => integer(SQL_TXN_READ_COMMITTED),
        SQL_ATTR_ASYNC_ENABLE => integer(SQL_ASYNC_ENABLE_OFF),
        SQL_ATTR_DISCONNECT_BEHAVIOR => integer(SQL_DRIVER_NOPROMPT),
        SQL_ATTR_AUTO_IPD => integer(0),
        SQL_ATTR_METADATA_ID => {
            ConnectionAttributeOutcome::Failed("HYC00", "metadata identifiers are not implemented")
        }
        SQL_ATTR_TRACE
        | SQL_ATTR_TRACEFILE
        | SQL_ATTR_TRANSLATE_LIB
        | SQL_ATTR_TRANSLATE_OPTION
        | SQL_ATTR_ODBC_CURSORS
        | SQL_ATTR_ENLIST_IN_DTC
        | SQL_ATTR_ENLIST_IN_XA => ConnectionAttributeOutcome::Failed(
            "HYC00",
            "this attribute is managed by the Driver Manager or the environment",
        ),
        _ => ConnectionAttributeOutcome::Failed("HY092", "invalid attribute/option identifier"),
    }
}

/// Answer one `set_attribute` request under the forwarded policy.
fn set_attribute_reply(
    request_id: u64,
    mode: &str,
    session: &mut Session,
    set: SetAttributeRequest,
) -> Response {
    if set.scope == AttributeScope::Connection as i32 {
        let Some(store) = session.connection_attributes.get_mut(&set.connection_id) else {
            return attribute_failure(request_id, "HY000", "unknown connection id");
        };
        if mode == "set-attribute-fail" {
            let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
            let message = env_var("MOCK_SIDECAR_MESSAGE")
                .unwrap_or_else(|| "mock set_attribute failure".to_owned());
            return attribute_failure(request_id, &state, &message);
        }
        let value = set
            .value
            .unwrap_or(set_attribute_request::Value::Null(true));
        return match set_connection_attribute_value(store, set.attribute, value) {
            ConnectionAttributeOutcome::Ok(_) => attribute_success(request_id, None),
            ConnectionAttributeOutcome::NoData => attribute_no_data(request_id),
            ConnectionAttributeOutcome::Failed(state, message) => {
                attribute_failure(request_id, state, message)
            }
        };
    }
    if set.scope != AttributeScope::Statement as i32 {
        return attribute_failure(request_id, "HY092", "unsupported attribute scope");
    }
    match session.connections.get(&set.connection_id) {
        None => return attribute_failure(request_id, "HY000", "unknown connection id"),
        Some(false) => return attribute_failure(request_id, "08003", "connection not open"),
        Some(true) => {}
    }
    if mode == "set-attribute-fail" {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message = env_var("MOCK_SIDECAR_MESSAGE")
            .unwrap_or_else(|| "mock set_attribute failure".to_owned());
        return attribute_failure(request_id, &state, &message);
    }
    let value = match set.value {
        Some(set_attribute_request::Value::Integer(value)) => value,
        Some(set_attribute_request::Value::Text(_))
        | Some(set_attribute_request::Value::Null(_))
        | None => return attribute_failure(request_id, "HY024", "invalid attribute value"),
    };
    let store = session
        .statement_attributes
        .entry((set.connection_id, set.statement_id))
        .or_default();
    match set_attribute_value(store, set.attribute, value) {
        AttributeOutcome::Ok(_) => attribute_success(request_id, None),
        AttributeOutcome::Substituted(value) => attribute_warning(request_id, value),
        AttributeOutcome::Failed(state, message) => attribute_failure(request_id, state, message),
    }
}

/// Answer one `get_attribute` request under the forwarded policy.
fn get_attribute_reply(
    request_id: u64,
    mode: &str,
    session: &Session,
    get: GetAttributeRequest,
) -> Response {
    if get.scope == AttributeScope::Connection as i32 {
        let Some(store) = session.connection_attributes.get(&get.connection_id) else {
            return attribute_failure(request_id, "HY000", "unknown connection id");
        };
        if mode == "get-attribute-fail" {
            let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
            let message = env_var("MOCK_SIDECAR_MESSAGE")
                .unwrap_or_else(|| "mock get_attribute failure".to_owned());
            return attribute_failure(request_id, &state, &message);
        }
        return match get_connection_attribute_value(store, get.attribute) {
            ConnectionAttributeOutcome::Ok(value) => attribute_value_success(request_id, value),
            ConnectionAttributeOutcome::NoData => attribute_no_data(request_id),
            ConnectionAttributeOutcome::Failed(state, message) => {
                attribute_failure(request_id, state, message)
            }
        };
    }
    if get.scope != AttributeScope::Statement as i32 {
        return attribute_failure(request_id, "HY092", "unsupported attribute scope");
    }
    match session.connections.get(&get.connection_id) {
        None => return attribute_failure(request_id, "HY000", "unknown connection id"),
        Some(false) => return attribute_failure(request_id, "08003", "connection not open"),
        Some(true) => {}
    }
    if mode == "get-attribute-fail" {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message = env_var("MOCK_SIDECAR_MESSAGE")
            .unwrap_or_else(|| "mock get_attribute failure".to_owned());
        return attribute_failure(request_id, &state, &message);
    }
    let store = session
        .statement_attributes
        .get(&(get.connection_id, get.statement_id));
    let empty = HashMap::new();
    let store = store.unwrap_or(&empty);
    match get_attribute_value(store, get.attribute) {
        AttributeOutcome::Ok(value) => attribute_success(request_id, value),
        AttributeOutcome::Substituted(value) => attribute_warning(request_id, value),
        AttributeOutcome::Failed(state, message) => attribute_failure(request_id, state, message),
    }
}

/// A successful `get_info` reply carrying a character value.
fn info_text(request_id: u64, text: &str) -> Response {
    response(
        request_id,
        response::Body::GetInfo(GetInfoResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            value: Some(get_info_response::Value::Text(text.to_owned())),
            diagnostics: Vec::new(),
        }),
    )
}

/// A failed `get_info` reply.
fn info_failure(request_id: u64, sql_state: &str, error_message: &str) -> Response {
    response(
        request_id,
        response::Body::GetInfo(GetInfoResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: error_message.to_owned(),
            value: None,
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful `get_info` reply with no value: a protocol mismatch the host
/// must reject rather than treat as an empty string.
fn info_malformed(request_id: u64) -> Response {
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

fn is_auth_mode(mode: &str) -> bool {
    mode.starts_with("auth-")
}

/// Whether the mode advertises and answers mid-session `refresh_auth`.
fn is_refresh_mode(mode: &str) -> bool {
    mode.starts_with("auth-refresh")
}

/// The hello capability bits each auth mode advertises (README auth modes).
fn auth_bits(mode: &str) -> (bool, bool) {
    match mode {
        "auth-material-only" => (true, false),
        "auth-config-only" => (false, true),
        "auth-both"
        | "auth-config-empty"
        | "auth-config-fail"
        | "auth-config-malformed"
        | "auth-config-hang"
        | "auth-reject"
        | "auth-record"
        | "auth-reject-no-refresh" => (true, true),
        mode if is_refresh_mode(mode) => (true, true),
        _ => (false, false),
    }
}

/// Whether the mock advertises `HelloResponse.supports_wide_decimal`. On by
/// default; `MOCK_SIDECAR_WIDE_DECIMAL=0` disables it so the missing-capability
/// path is testable.
fn wide_decimal_advertised() -> bool {
    env_var("MOCK_SIDECAR_WIDE_DECIMAL").is_none_or(|value| value != "0")
}

/// Whether any enumeration fixture variable opts the mock into advertising
/// `HelloResponse.supports_enumeration` (ADR 0019).
fn enumeration_advertised() -> bool {
    [
        "MOCK_SIDECAR_ENUMERATE",
        "MOCK_SIDECAR_ENUMERATE_SCHEMAS",
        "MOCK_SIDECAR_ENUMERATE_UNSUPPORTED_SCOPES",
        "MOCK_SIDECAR_ENUMERATE_FAIL_SQLSTATE",
        "MOCK_SIDECAR_ENUMERATE_FAIL_MESSAGE",
        "MOCK_SIDECAR_ENUMERATE_HANG_MS",
    ]
    .iter()
    .any(|name| env_var(name).is_some())
}

/// The scope names the fixture recognizes in a comma-separated list.
fn enumeration_scope(name: &str) -> Option<EnumerateScope> {
    match name {
        "databases" => Some(EnumerateScope::Databases),
        "schemas" => Some(EnumerateScope::Schemas),
        _ => None,
    }
}

/// Answer an `EnumerateRequest` from the fixture environment (ADR 0019).
///
/// Unconfigured frames answer defensively; the no-probe tests never send one.
fn enumerate_reply(request_id: u64, request: &EnumerateRequest) -> Response {
    if let Some(hang) =
        env_var("MOCK_SIDECAR_ENUMERATE_HANG_MS").and_then(|value| value.trim().parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(hang));
    }

    let reply = if !enumeration_advertised() {
        EnumerateResponse {
            supported: false,
            success: false,
            sql_state: "HYC00".to_owned(),
            error_message: "enumeration is not configured".to_owned(),
            ..Default::default()
        }
    } else if env_list("MOCK_SIDECAR_ENUMERATE_UNSUPPORTED_SCOPES")
        .iter()
        .filter_map(|name| enumeration_scope(name))
        .any(|scope| scope as i32 == request.scope)
    {
        EnumerateResponse {
            supported: false,
            success: false,
            ..Default::default()
        }
    } else if env_var("MOCK_SIDECAR_ENUMERATE_FAIL_SQLSTATE").is_some()
        || env_var("MOCK_SIDECAR_ENUMERATE_FAIL_MESSAGE").is_some()
    {
        EnumerateResponse {
            supported: true,
            success: false,
            sql_state: env_var("MOCK_SIDECAR_ENUMERATE_FAIL_SQLSTATE").unwrap_or_default(),
            error_message: env_var("MOCK_SIDECAR_ENUMERATE_FAIL_MESSAGE").unwrap_or_default(),
            ..Default::default()
        }
    } else if request.scope == EnumerateScope::Databases as i32 {
        enumeration_success(env_list("MOCK_SIDECAR_ENUMERATE"), request.max_items)
    } else if request.scope == EnumerateScope::Schemas as i32 {
        enumeration_success(
            env_list("MOCK_SIDECAR_ENUMERATE_SCHEMAS"),
            request.max_items,
        )
    } else {
        // The host never sends UNSPECIFIED; treat any unknown scope as not
        // offered rather than panicking on an unexpected frame.
        EnumerateResponse {
            supported: false,
            success: false,
            ..Default::default()
        }
    };

    response(request_id, response::Body::Enumerate(reply))
}

/// A successful enumeration reply bounded by `max_items` (0 means 1,024).
fn enumeration_success(mut names: Vec<String>, max_items: u32) -> EnumerateResponse {
    let limit = if max_items == 0 {
        1_024
    } else {
        max_items as usize
    };
    let truncated = names.len() > limit;
    names.truncate(limit);
    EnumerateResponse {
        supported: true,
        success: true,
        names,
        truncated,
        ..Default::default()
    }
}

/// A comma-separated `MOCK_SIDECAR_*` list: each entry trimmed, empty entries
/// dropped, and an unset or empty variable yields an empty list.
fn env_list(name: &str) -> Vec<String> {
    env_var(name)
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// A truthy `MOCK_SIDECAR_*` switch (`1`, `true`, or `yes`).
fn env_flag(name: &str) -> bool {
    env_var(name).is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes"
        )
    })
}

/// The scripted integrated connect outcome.
fn integrated_outcome() -> String {
    env_var("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME")
        .unwrap_or_else(|| "ok".to_owned())
        .trim()
        .to_ascii_lowercase()
}

/// The scripted certificate connect outcome.
fn certificate_outcome() -> String {
    env_var("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME")
        .unwrap_or_else(|| "ok".to_owned())
        .trim()
        .to_ascii_lowercase()
}

/// The `IM001` outcomes the mock scripts for certificate loading (ADR 0011 §6).
fn certificate_load_failure(outcome: &str) -> bool {
    matches!(
        outcome,
        "store_missing"
            | "store_ambiguous"
            | "store_no_key"
            | "file_unreadable"
            | "file_malformed"
            | "file_missing_key"
            | "file_key_mismatch"
            | "file_bad_password"
            | "file_insecure_dacl"
    )
}

/// A Windows absolute path: drive-letter, UNC, or rooted (CLAUDE.md).
fn wire_path_is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    drive || path.starts_with("\\\\") || path.starts_with('\\') || path.starts_with('/')
}

fn is_thumbprint_wire_value(value: &str) -> bool {
    let compact: String = value.chars().filter(|ch| *ch != ' ').collect();
    compact.len() == 40 && compact.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Validate the certificate wire shape: exactly one source, a 40-hex
/// thumbprint or an absolute sidecar-local path (ADR 0011 §3, §8).
fn validate_certificate(certificate: &flex_odbc_proto::CertificateAuth) -> Result<(), String> {
    match &certificate.source {
        None => Err("CertificateAuth carries no source".to_owned()),
        Some(certificate_auth::Source::Store(store)) => {
            if !is_thumbprint_wire_value(&store.thumbprint) {
                return Err("StoreCertificate.thumbprint is not 40 hex digits".to_owned());
            }
            if !matches!(
                CertificateStore::try_from(store.store),
                Ok(CertificateStore::Unspecified
                    | CertificateStore::CurrentUser
                    | CertificateStore::LocalMachine)
            ) {
                return Err("StoreCertificate.store is not a known value".to_owned());
            }
            Ok(())
        }
        Some(certificate_auth::Source::File(file)) => {
            if !wire_path_is_absolute(&file.certificate_file) {
                return Err("FileCertificate.certificate_file is not absolute".to_owned());
            }
            if !file.key_file.is_empty() && !wire_path_is_absolute(&file.key_file) {
                return Err("FileCertificate.key_file is not absolute".to_owned());
            }
            Ok(())
        }
    }
}

/// The state and message a rejected post-connect data operation reports.
fn late_rejection() -> (String, String) {
    let state =
        env_var("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE").unwrap_or_else(|| "28000".to_owned());
    let message = env_var("MOCK_SIDECAR_MESSAGE")
        .unwrap_or_else(|| "the data source rejected the token".to_owned());
    (state, message)
}

fn auth_config_reply(mode: &str) -> AuthConfigResponse {
    if mode == "auth-config-fail" {
        return AuthConfigResponse {
            success: false,
            sql_state: env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "28000".to_owned()),
            error_message: env_var("MOCK_SIDECAR_MESSAGE")
                .unwrap_or_else(|| "mock auth config failure".to_owned()),
            ..Default::default()
        };
    }
    if mode == "auth-config-empty" {
        return AuthConfigResponse {
            success: true,
            ..Default::default()
        };
    }
    if matches!(
        mode,
        "auth-both" | "auth-reject" | "auth-record" | "auth-reject-no-refresh"
    ) || is_refresh_mode(mode)
    {
        return AuthConfigResponse {
            success: true,
            methods: auth_methods_from_env(),
            required: auth_required_from_env(),
            oauth2: auth_provider_from_env(),
            ..Default::default()
        };
    }
    AuthConfigResponse {
        success: true,
        ..Default::default()
    }
}

/// An out-of-enum auth method value, so the host rejects the reply with HY000.
const UNKNOWN_AUTH_METHOD: i32 = 99;

fn auth_methods_from_env() -> Vec<i32> {
    let Some(list) = env_var("MOCK_SIDECAR_AUTH_METHODS") else {
        return [
            AuthMethod::Anonymous,
            AuthMethod::Basic,
            AuthMethod::UidOnly,
            AuthMethod::Bearer,
            AuthMethod::ApiKey,
            AuthMethod::Oauth2,
        ]
        .into_iter()
        .map(|method| method as i32)
        .collect();
    };
    list.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| match parse_auth_method(name) {
            Some(method) => method as i32,
            None => UNKNOWN_AUTH_METHOD,
        })
        .collect()
}

fn parse_auth_method(name: &str) -> Option<AuthMethod> {
    match name.to_ascii_lowercase().as_str() {
        "" => None,
        "anonymous" => Some(AuthMethod::Anonymous),
        "basic" => Some(AuthMethod::Basic),
        "uid_only" | "uid-only" => Some(AuthMethod::UidOnly),
        "bearer" => Some(AuthMethod::Bearer),
        "api_key" | "api-key" => Some(AuthMethod::ApiKey),
        "oauth2" => Some(AuthMethod::Oauth2),
        "integrated" => Some(AuthMethod::Integrated),
        "certificate" => Some(AuthMethod::Certificate),
        _ => None,
    }
}

fn auth_required_from_env() -> i32 {
    match env_var("MOCK_SIDECAR_AUTH_REQUIRED") {
        None => AuthMethod::Unspecified as i32,
        Some(name) => match parse_auth_method(name.trim()) {
            Some(method) => method as i32,
            None => UNKNOWN_AUTH_METHOD,
        },
    }
}

/// An out-of-enum OAuth2 flow value, so the host rejects the provider with IM001.
const UNKNOWN_FLOW: i32 = 99;
/// An out-of-enum OAuth2 client-auth value, so the host rejects the provider
/// with IM001.
const UNKNOWN_CLIENT_AUTH: i32 = 99;

fn auth_provider_from_env() -> Option<OAuth2Provider> {
    // The provider message is present iff at least one `MOCK_SIDECAR_AUTH_OAUTH2_*`
    // variable is set; an empty value counts as unset.
    let present = std::env::vars()
        .any(|(name, value)| name.starts_with("MOCK_SIDECAR_AUTH_OAUTH2_") && !value.is_empty());
    if !present {
        return None;
    }
    let issuer = env_var("MOCK_SIDECAR_AUTH_OAUTH2_ISSUER").unwrap_or_default();
    let authorization_endpoint =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT").unwrap_or_default();
    let token_endpoint = env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT").unwrap_or_default();
    let default_scope = env_var("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE").unwrap_or_default();
    let default_client_id = env_var("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID").unwrap_or_default();
    let discovery_url = env_var("MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL").unwrap_or_default();
    let device_authorization_endpoint =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT").unwrap_or_default();
    let token_response_fields = token_response_fields_from_env();
    let default_flow = match env_var("MOCK_SIDECAR_AUTH_OAUTH2_FLOW").as_deref() {
        None | Some("authorization_code") => OAuth2Flow::Oauth2FlowAuthorizationCode as i32,
        Some("client_credentials") => OAuth2Flow::Oauth2FlowClientCredentials as i32,
        Some("device_code") => OAuth2Flow::Oauth2FlowDeviceCode as i32,
        Some("unspecified") => OAuth2Flow::Oauth2FlowUnspecified as i32,
        Some(_) => UNKNOWN_FLOW,
    };
    let flows = env_var("MOCK_SIDECAR_AUTH_OAUTH2_FLOWS")
        .map(|list| {
            list.split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(|name| match name {
                    "authorization_code" => OAuth2Flow::Oauth2FlowAuthorizationCode as i32,
                    "client_credentials" => OAuth2Flow::Oauth2FlowClientCredentials as i32,
                    "device_code" => OAuth2Flow::Oauth2FlowDeviceCode as i32,
                    // `unspecified` and any unrecognized token are emitted
                    // out-of-enum so the host rejects the list with IM001.
                    _ => UNKNOWN_FLOW,
                })
                .collect()
        })
        .unwrap_or_default();
    let client_auth = match env_var("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH").as_deref() {
        None | Some("basic") => OAuth2ClientAuth::Oauth2ClientAuthBasic as i32,
        Some("post") => OAuth2ClientAuth::Oauth2ClientAuthPost as i32,
        Some("unspecified") => OAuth2ClientAuth::Oauth2ClientAuthUnspecified as i32,
        Some(_) => UNKNOWN_CLIENT_AUTH,
    };
    let redirect_uri = env_var("MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI").unwrap_or_default();
    let http_timeout_ms = env_var("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let interactive_timeout_ms = env_var("MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0);
    Some(OAuth2Provider {
        issuer,
        authorization_endpoint,
        token_endpoint,
        default_scope,
        default_client_id,
        flows,
        discovery_url,
        device_authorization_endpoint,
        token_response_fields,
        default_flow,
        client_auth,
        redirect_uri,
        http_timeout_ms,
        interactive_timeout_ms,
    })
}

/// An out-of-enum expiry mode value, so the host rejects the map with `IM001`.
const UNKNOWN_EXPIRY_MODE: i32 = 99;

fn token_response_fields_from_env() -> Option<OAuth2TokenResponseFields> {
    let access_token =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN").unwrap_or_default();
    let token_type =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_TOKEN_TYPE").unwrap_or_default();
    let expires_in =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_EXPIRES_IN").unwrap_or_default();
    let refresh_token =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_REFRESH_TOKEN").unwrap_or_default();
    let scope = env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_SCOPE").unwrap_or_default();
    let expiry_mode = env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_EXPIRY_MODE");
    if access_token.is_empty()
        && token_type.is_empty()
        && expires_in.is_empty()
        && refresh_token.is_empty()
        && scope.is_empty()
        && expiry_mode.is_none()
    {
        return None;
    }
    let expiry_mode = match expiry_mode.as_deref() {
        None => OAuth2ExpiryMode::Oauth2ExpiryModeUnspecified as i32,
        Some("relative_seconds") => OAuth2ExpiryMode::Oauth2ExpiryModeRelativeSeconds as i32,
        Some("absolute_unix_seconds") => {
            OAuth2ExpiryMode::Oauth2ExpiryModeAbsoluteUnixSeconds as i32
        }
        // Any other value is emitted outside the enum so the host rejects it.
        Some(_) => UNKNOWN_EXPIRY_MODE,
    };
    Some(OAuth2TokenResponseFields {
        access_token,
        token_type,
        expires_in,
        refresh_token,
        scope,
        expiry_mode,
    })
}

/// Validate a received material exactly as the spec's wire-shape rules do.
fn validate_auth(material: &AuthMaterial) -> Result<&'static str, String> {
    let Some(kind) = &material.kind else {
        return Err("auth material carries no kind".to_owned());
    };
    match kind {
        auth_material::Kind::Anonymous(_) => Ok("anonymous"),
        auth_material::Kind::Basic(basic) if !basic.user.is_empty() => Ok("basic"),
        auth_material::Kind::Basic(_) => Err("Basic.user is empty".to_owned()),
        auth_material::Kind::UidOnly(uid_only) if !uid_only.user.is_empty() => Ok("uid_only"),
        auth_material::Kind::UidOnly(_) => Err("UidOnly.user is empty".to_owned()),
        auth_material::Kind::Bearer(bearer) if !bearer.token.is_empty() => Ok("bearer"),
        auth_material::Kind::Bearer(_) => Err("Bearer.token is empty".to_owned()),
        auth_material::Kind::ApiKey(api_key) => {
            if api_key.value.is_empty() {
                return Err("ApiKey.value is empty".to_owned());
            }
            Ok("api_key")
        }
        auth_material::Kind::Oauth2(oauth2) => {
            if oauth2.access_token.is_empty() {
                return Err("OAuth2.access_token is empty".to_owned());
            }
            if oauth2.token_type.is_empty() {
                return Err("OAuth2.token_type is empty".to_owned());
            }
            if !oauth2.token_type.eq_ignore_ascii_case("Bearer") {
                return Err("OAuth2.token_type is not Bearer".to_owned());
            }
            Ok("oauth2")
        }
        auth_material::Kind::Integrated(_) => Ok("integrated"),
        auth_material::Kind::Certificate(certificate) => {
            validate_certificate(certificate)?;
            Ok("certificate")
        }
    }
}

/// The mock's configured default API-key name when the material supplies none.
const DEFAULT_API_KEY_NAME: &str = "X-Api-Key";

/// Record the non-secret material fields the report exposes.
fn record_auth(material: &AuthMaterial) {
    let Some(report) = env_var("MOCK_SIDECAR_REPORT") else {
        return;
    };
    let mut lines: Vec<String> = Vec::new();
    match material.kind.as_ref() {
        Some(auth_material::Kind::Anonymous(_)) => lines.push("auth anonymous".to_owned()),
        Some(auth_material::Kind::Basic(_)) => lines.push("auth basic".to_owned()),
        Some(auth_material::Kind::UidOnly(_)) => lines.push("auth uid_only".to_owned()),
        Some(auth_material::Kind::Bearer(_)) => lines.push("auth bearer".to_owned()),
        Some(auth_material::Kind::Oauth2(oauth2)) => {
            lines.push("auth oauth2".to_owned());
            // Non-secret material fields the report exposes for the
            // sidecar-authoritative provider tests.
            lines.push(format!("oauth2 scope={}", oauth2.scope));
            lines.push(format!("oauth2 issuer={}", oauth2.issuer));
            lines.push(format!("oauth2 token_type={}", oauth2.token_type));
            lines.push(format!(
                "oauth2 expires_at={}",
                oauth2.expires_at_unix_seconds
            ));
        }
        Some(auth_material::Kind::Integrated(integrated)) => {
            lines.push(format!("auth integrated allow_ui={}", integrated.allow_ui))
        }
        Some(auth_material::Kind::ApiKey(api_key)) => {
            let name = if api_key.name.is_empty() {
                DEFAULT_API_KEY_NAME
            } else {
                api_key.name.as_str()
            };
            lines.push(format!("auth api_key {name}"));
        }
        Some(auth_material::Kind::Certificate(certificate)) => {
            // Only the source kind, the enum value, and presence booleans:
            // never a path, a thumbprint value, a password, or key material.
            match certificate.source.as_ref() {
                Some(certificate_auth::Source::Store(store)) => {
                    lines.push("auth certificate source=store".to_owned());
                    let store_name = match CertificateStore::try_from(store.store) {
                        Ok(CertificateStore::CurrentUser) => "current_user",
                        Ok(CertificateStore::LocalMachine) => "local_machine",
                        _ => "unspecified",
                    };
                    lines.push(format!("auth certificate store={store_name}"));
                    lines.push(format!(
                        "auth certificate thumbprint={}",
                        if store.thumbprint.is_empty() {
                            "absent"
                        } else {
                            "present"
                        }
                    ));
                }
                Some(certificate_auth::Source::File(file)) => {
                    lines.push("auth certificate source=file".to_owned());
                    lines.push(format!(
                        "auth certificate key_file={}",
                        if file.key_file.is_empty() {
                            "absent"
                        } else {
                            "present"
                        }
                    ));
                    lines.push(format!(
                        "auth certificate password={}",
                        if file.password.is_empty() {
                            "absent"
                        } else {
                            "present"
                        }
                    ));
                }
                None => return,
            }
        }
        None => return,
    }
    drop(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(report)
            .and_then(|mut file| {
                for line in &lines {
                    writeln!(file, "{line}")?;
                }
                Ok::<(), std::io::Error>(())
            }),
    );
}

/// Validate a received `RefreshAuthRequest` exactly as the spec's wire-shape
/// rules do.
fn validate_refresh_auth(request: &RefreshAuthRequest) -> Result<(), String> {
    let Some(auth) = &request.auth else {
        return Err("refresh_auth carries no OAuth2 material".to_owned());
    };
    if auth.access_token.is_empty() {
        return Err("OAuth2.access_token is empty".to_owned());
    }
    if !auth.token_type.eq_ignore_ascii_case("Bearer") {
        return Err("OAuth2.token_type is not Bearer".to_owned());
    }
    Ok(())
}

fn refresh_failure(sql_state: &str, message: &str) -> RefreshAuthResponse {
    RefreshAuthResponse {
        success: false,
        sql_state: sql_state.to_owned(),
        error_message: message.to_owned(),
        diagnostics: Vec::new(),
    }
}

/// Answer one `refresh_auth` frame according to the mode.
fn refresh_reply(
    mode: &str,
    request: &RefreshAuthRequest,
    session: &Session,
    hang: HangMode,
) -> RefreshAuthResponse {
    if !is_refresh_mode(mode) {
        // A peer that did not negotiate the capability must not send this.
        return refresh_failure("HY000", "refresh_auth is not supported");
    }
    if let Err(message) = validate_refresh_auth(request) {
        return refresh_failure("HY000", &message);
    }
    if mode == "auth-refresh-closed"
        || session.connections.get(&request.connection_id) != Some(&true)
    {
        return refresh_failure("08003", "connection not open");
    }
    match mode {
        "auth-refresh-reject" => {
            refresh_failure("28000", "the sidecar rejected the refreshed access token")
        }
        "auth-refresh-hang" => {
            hold(hang);
            refresh_failure("08003", "the refresh was abandoned")
        }
        "auth-refresh-cancel" => {
            hold(HangMode::Cancel);
            refresh_failure("08003", "the refresh was canceled")
        }
        _ => {
            report_line("refresh_auth replaced");
            RefreshAuthResponse {
                success: true,
                ..Default::default()
            }
        }
    }
}

/// The legacy connection-string path (no structured material).
fn legacy_connect(
    request_id: u64,
    connect: &ConnectRequest,
    mode: &str,
    session: &mut Session,
) -> Response {
    let should_fail = mode == "fail" || connect.connection_string.contains("FAIL");
    if should_fail {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock connection failure".to_owned());
        return operation(
            request_id,
            false,
            &state,
            &message,
            connect.connection_id,
            None,
        );
    }
    if mode == "connect-success-with-info" {
        // A warning connect still opened the data source; the host must report
        // SQL_SUCCESS_WITH_INFO and still echo the connection string.
        return match session.connections.get_mut(&connect.connection_id) {
            Some(connected) => {
                *connected = true;
                operation_with_status(
                    request_id,
                    OperationStatus::SuccessWithInfo,
                    "01000",
                    "mock connection warning",
                    connect.connection_id,
                    None,
                    None,
                )
            }
            None => operation(
                request_id,
                false,
                "HY000",
                "unknown connection id",
                connect.connection_id,
                None,
            ),
        };
    }
    match session.connections.get_mut(&connect.connection_id) {
        Some(connected) => {
            *connected = true;
            operation(request_id, true, "", "", connect.connection_id, None)
        }
        None => operation(
            request_id,
            false,
            "HY000",
            "unknown connection id",
            connect.connection_id,
            None,
        ),
    }
}

/// Redact the literal secret values of a connection string before it reaches
/// the report. Paths and environment-variable names are not secrets.
fn redact_connection_string(text: &str) -> String {
    let mut out = String::new();
    let mut segment = String::new();
    let mut depth = 0_u32;
    for character in text.chars() {
        match character {
            '{' => {
                depth += 1;
                segment.push(character);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                segment.push(character);
            }
            ';' if depth == 0 => {
                out.push_str(&redact_segment(&segment));
                out.push(';');
                segment.clear();
            }
            _ => segment.push(character),
        }
    }
    out.push_str(&redact_segment(&segment));
    out
}

fn redact_segment(segment: &str) -> String {
    let Some((key, _)) = segment.split_once('=') else {
        return segment.to_owned();
    };
    let key = key.trim();
    const SECRET_KEYS: [&str; 7] = [
        "PWD",
        "OAuth2ClientSecret",
        "OAuth2AccessToken",
        "OAuth2RefreshToken",
        "AccessToken",
        "ApiKey",
        "CertificatePassword",
    ];
    if SECRET_KEYS
        .iter()
        .any(|secret| key.eq_ignore_ascii_case(secret))
    {
        format!("{key}=***")
    } else {
        segment.to_owned()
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
    mode: String,
    session: Session,
    env_live: bool,
    held_connect: Option<(u64, u64)>,
    /// The request id a `cancel-*` mode last held, so a direct-frame cancel can
    /// be matched. The gRPC server SDK intercepts cancels first.
    held_operation: Option<u64>,
    hang: HangMode,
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
    skip_reply: bool,
}

impl Dispatch {
    fn new(reply: Response) -> Self {
        Self {
            reply,
            free_env: false,
            die_after: false,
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
    fn new(mode: String, hang: HangMode) -> Self {
        Self {
            mode,
            session: Session::new(),
            env_live: false,
            held_connect: None,
            held_operation: None,
            hang,
        }
    }

    fn dispatch(&mut self, request: Request) -> Dispatch {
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

        let Some(body) = request.body else {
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
        if !declared_functions.is_empty() {
            if let Some(reply) = unimplemented_reply(request_id, &body, &declared_functions) {
                self.session = session;
                self.env_live = env_live;
                self.held_connect = held_connect;
                self.held_operation = held_operation;
                return Dispatch::new(reply);
            }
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
        let mut skip_reply = false;
        let mut reply = match body {
            request::Body::Hello(_) => {
                let version = if mode == "bad-version" {
                    PROTOCOL_VERSION + 1
                } else {
                    PROTOCOL_VERSION
                };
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
                        // Only the `set-pos` mode mutates its static snapshot.
                        supports_set_pos: mode == "set-pos",
                        // Advertised only when a fixture variable opts in.
                        supports_enumeration: enumeration_advertised(),
                        supports_wide_decimal: wide_decimal_advertised(),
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

                    // Auth modes validate the received material and, when
                    // present, it is authoritative (ADR 0009 decision 3).
                    if is_auth_mode(&mode) && mode != "auth-none" {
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
                                }
                            }
                        } else {
                            legacy_connect(request_id, &connect, &mode, &mut session)
                        }
                    } else {
                        legacy_connect(request_id, &connect, &mode, &mut session)
                    }
                }
            }
            request::Body::Disconnect(disconnect) => {
                if mode == "disconnect-wrong-body" {
                    unexpected_body(request_id)
                } else if mode == "disconnect-fail" {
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
                    match session.connections.get_mut(&disconnect.connection_id) {
                        Some(connected) => {
                            *connected = false;
                            session.clear_prepared_connection(disconnect.connection_id);
                            session.clear_direct_executed_connection(disconnect.connection_id);
                            session.clear_batch_results_connection(disconnect.connection_id);
                            session.clear_catalog_cursors_connection(disconnect.connection_id);
                            session.clear_static_snapshots_connection(disconnect.connection_id);
                            session.clear_active_connection(disconnect.connection_id);
                            session.clear_statement_attributes_connection(disconnect.connection_id);
                            operation(request_id, true, "", "", disconnect.connection_id, None)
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
                if mode == "free-connect-fail" {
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
                match session.connections.get(&get_info.connection_id) {
                    Some(true) if mode == "get-info-fail" => {
                        info_failure(request_id, "HY000", "mock get_info failure")
                    }
                    Some(true) if mode == "get-info-malformed" => info_malformed(request_id),
                    Some(true) => match get_info.info_type {
                        // Mirror the captured backend identity.
                        17 => info_text(request_id, "Microsoft SQL Server"),
                        18 => info_text(request_id, "16.00.4245"),
                        _ => info_failure(request_id, "HYC00", "unsupported information type"),
                    },
                    _ => info_failure(request_id, "08003", "connection not open"),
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
                        // A catalog call replaces the statement's query state.
                        let key = (tables.connection_id, tables.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_tables(
                            &tables.catalog,
                            &tables.schema,
                            &tables.table,
                            &tables.table_type,
                        );
                        let mut cursor = CatalogCursor { rows, next: 0 };
                        let page = cursor.take_page(tables.max_rows, tables.max_bytes);
                        session.catalog_cursors.insert(key, cursor);
                        session.activate(tables.connection_id, tables.statement_id);
                        result_operation(request_id, tables.connection_id, tables_result(), page)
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
                        // A catalog call replaces the statement's query and
                        // table-catalog state.
                        let key = (columns.connection_id, columns.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_columns(
                            &columns.catalog,
                            &columns.schema,
                            &columns.table,
                            &columns.column,
                        );
                        let rows = if mode == "columns-batches" {
                            batched_columns(rows)
                        } else {
                            rows
                        };
                        let mut cursor = CatalogCursor { rows, next: 0 };
                        let page = cursor.take_page(columns.max_rows, columns.max_bytes);
                        session.catalog_cursors.insert(key, cursor);
                        session.activate(columns.connection_id, columns.statement_id);
                        result_operation(request_id, columns.connection_id, columns_result(), page)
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
                        // A catalog call replaces the statement's query state.
                        let key = (primary_keys.connection_id, primary_keys.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_primary_keys(
                            &primary_keys.catalog,
                            &primary_keys.schema,
                            &primary_keys.table,
                        );
                        let mut cursor = CatalogCursor { rows, next: 0 };
                        let page = cursor.take_page(primary_keys.max_rows, primary_keys.max_bytes);
                        session.catalog_cursors.insert(key, cursor);
                        session.activate(primary_keys.connection_id, primary_keys.statement_id);
                        result_operation(
                            request_id,
                            primary_keys.connection_id,
                            primary_keys_result(),
                            page,
                        )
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
                        // A catalog call replaces the statement's query state.
                        let key = (foreign_keys.connection_id, foreign_keys.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_foreign_keys(
                            &foreign_keys.pk_catalog,
                            &foreign_keys.pk_schema,
                            &foreign_keys.pk_table,
                            &foreign_keys.fk_catalog,
                            &foreign_keys.fk_schema,
                            &foreign_keys.fk_table,
                        );
                        let mut cursor = CatalogCursor { rows, next: 0 };
                        let page = cursor.take_page(foreign_keys.max_rows, foreign_keys.max_bytes);
                        session.catalog_cursors.insert(key, cursor);
                        session.activate(foreign_keys.connection_id, foreign_keys.statement_id);
                        result_operation(
                            request_id,
                            foreign_keys.connection_id,
                            foreign_keys_result(),
                            page,
                        )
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
                        // A catalog call replaces the statement's query state.
                        let key = (statistics.connection_id, statistics.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_statistics(
                            &statistics.catalog,
                            &statistics.schema,
                            &statistics.table,
                            statistics.unique,
                        );
                        let mut cursor = CatalogCursor { rows, next: 0 };
                        let page = cursor.take_page(statistics.max_rows, statistics.max_bytes);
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
                        // A catalog call replaces the statement's query state.
                        let key = (columns.connection_id, columns.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_special_columns(
                            &columns.catalog,
                            &columns.schema,
                            &columns.table,
                            columns.identifier_type,
                            columns.scope,
                        );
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
                        // A catalog call replaces the statement's query state.
                        let key = (procedures.connection_id, procedures.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_procedures(
                            &procedures.catalog,
                            &procedures.schema,
                            &procedures.proc,
                        );
                        let mut cursor = CatalogCursor { rows, next: 0 };
                        let page = cursor.take_page(procedures.max_rows, procedures.max_bytes);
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
                        // A catalog call replaces the statement's query state.
                        let key = (privileges.connection_id, privileges.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_table_privileges(
                            &privileges.catalog,
                            &privileges.schema,
                            &privileges.table,
                        );
                        let mut cursor = CatalogCursor { rows, next: 0 };
                        let page = cursor.take_page(privileges.max_rows, privileges.max_bytes);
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
                        // A catalog call replaces the statement's query state.
                        let key = (privileges.connection_id, privileges.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_column_privileges(
                            &privileges.catalog,
                            &privileges.schema,
                            &privileges.table,
                            &privileges.column,
                        );
                        let mut cursor = CatalogCursor { rows, next: 0 };
                        let page = cursor.take_page(privileges.max_rows, privileges.max_bytes);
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
                        // A catalog call replaces the statement's query state.
                        let key = (columns.connection_id, columns.statement_id);
                        session.pending_fetch.remove(&key);
                        session.prepared.remove(&key);
                        let rows = filtered_procedure_columns(
                            &columns.catalog,
                            &columns.schema,
                            &columns.proc,
                            &columns.column,
                        );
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
                Some(true) => match substitute_parameters(&exec.query, &exec.parameters) {
                    Err((state, message)) => {
                        operation(request_id, false, state, &message, exec.connection_id, None)
                    }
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
                        let reply =
                            exec_direct_response(&mut session, request_id, &exec, &query, &mode);
                        let reply = attach_output_parameters(reply, &exec.query, &exec.parameters);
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
                },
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
                        match query {
                            // The prepared query is kept, so the statement can be
                            // executed again after its cursor is closed.
                            Some(query) => match substitute_parameters(&query, &execute.parameters)
                            {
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
                                    if mode == "die-after-execute" {
                                        die_after = true;
                                    }
                                    reply
                                }
                            },
                            None => operation(
                                request_id,
                                false,
                                "HY010",
                                "statement is not prepared",
                                execute.connection_id,
                                None,
                            ),
                        }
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
                        cursor.take_page_at(fetch.max_rows, fetch.max_bytes, fetch.start_row)
                    } else if let Some(snapshot) = session.static_snapshots.get(&key) {
                        let total = snapshot.rows.len() as u64;
                        if fetch.bookmark != 0 {
                            // A bookmark names a snapshot row; the offset
                            // moves the rowset start relative to it.
                            if fetch.bookmark > total {
                                return Dispatch::new(operation(
                                    request_id,
                                    false,
                                    "HY111",
                                    "invalid bookmark value",
                                    fetch.connection_id,
                                    None,
                                ));
                            }
                            let target = i64::try_from(fetch.bookmark)
                                .unwrap_or(i64::MAX)
                                .saturating_add(fetch.bookmark_offset);
                            if target < 1 {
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
                            }
                        } else {
                            static_page_from_rows(
                                &snapshot.rows,
                                fetch.start_row,
                                fetch.max_rows,
                                fetch.max_bytes,
                            )
                        }
                    } else {
                        take_pending_page(&mut session, key, fetch.max_rows, fetch.max_bytes)
                    };
                    operation(request_id, true, "", "", fetch.connection_id, Some(page))
                }
            },
            request::Body::SetPos(set) => {
                if mode == "set-pos" {
                    set_pos_reply(request_id, &mut session, set)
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
                } else if mode.starts_with("cancel-") {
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
        GRPC_USAGE, HangMode, MockState, Request, env_flag, env_list, env_var, hold, operation,
        report_line, request,
    };

    /// Every governed operation name the authorization policy can deny.
    const GOVERNED_OPERATIONS: [&str; 23] = [
        "connect",
        "prepare",
        "execute",
        "exec_direct",
        "fetch",
        "get_info",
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
    ];

    /// A test policy denying exactly the named governed operations.
    struct DenyPolicy {
        denied: Vec<String>,
    }

    impl AuthorizationPolicy for DenyPolicy {
        fn decide(&self, context: &RequestContext<'_>) -> Decision {
            if self.denied.iter().any(|name| name == context.operation) {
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
        if mode == "close" {
            return;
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
    }

    impl SessionFactory for MockFactory {
        type Session = MockSession;

        fn create(&self) -> Result<Self::Session, String> {
            Ok(MockSession {
                state: MockState::new(self.mode.clone(), HangMode::Bounded),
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
            if self.state.mode == "cancel-scan" {
                if let Some(request::Body::ExecDirect(exec)) = &request.body {
                    if exec.query.contains(CANCEL_SCAN_QUERY) {
                        let connection_id = exec.connection_id;
                        return Self::cancel_scan(&request, &token, connection_id);
                    }
                }
            }
            // A `die-after-*` reply is already on its way; the next request
            // finds a dead transport.
            if self.die_after {
                std::process::exit(0);
            }
            let dispatch = self.state.dispatch(request);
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
    use flex_odbc::odbc::sql_normalize::mappings::normalize_units;
    use std::collections::HashSet;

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
                    "../../../test-data/expected/sql-normalization.json"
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
        assert_eq!(count("golden."), 8, "golden pair count");
        assert_eq!(count("replay."), 23, "replay pair count");
        assert_eq!(count("direct-query."), 12, "direct-query pair count");
        assert_eq!(pairs.len(), 43, "total pair count");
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
}
