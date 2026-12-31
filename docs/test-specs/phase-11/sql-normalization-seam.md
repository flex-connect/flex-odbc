# SQL normalization seam and sidecar opt-out (Phase 11)

> **Superseded for bracket handling by ADR 0043:** `ScanRules` and the
> bracket-identifier scanner are removed; `[` is ordinary text for every
> profile. The `ScanRules`/`bracket_identifiers` design below records the
> original ADR 0022 stage-1 seam.

This spec covers task `sql-normalization-seam`, the ADR 0022 stage 1
implementation task. It is not an ODBC entrypoint: it adds the crate-internal
normalization seam, the `SqlDialect` input-dialect key, the `tsql` profile as
one `Rewrite`, the `SqlTranslator` interface (no implementation), the raw
opt-out branch selected by `HelloResponse.supports_raw_sql` (field 17), the
mock raw mode, the sample hello literals, and the `docs/developer/sidecar-guide.md`
§5b update. The existing `SQLNativeSql`/`SQLNativeSqlW`, `SQLExecDirect`/`W`,
`SQLPrepare`/`W`, and `SQLNumParams` behavior changes only in the text they
return or forward (normalized by the connection's profile, or raw when the
sidecar opted out).

This task has **no SQL Server capture**. Do not add scenarios to
`tools/sqlserver-baseline/Scenarios/`, do not touch `REQUIRED_SCENARIOS`,
`PENDING_REPLAY`, `function-baselines.json`, `query-baselines.json`, or
`test-data/expected/*`. The golden table lives in this spec; the coder
implements the tests. Nothing in `test-data/expected/sql-normalization.json`
changes: it is the pre-seam oracle the `tsql` profile must match byte for byte.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17

`SQLNativeSql`/`SQLNativeSqlW` are the reference surface whose returned text
changes in both modes (normalized strict ANSI in the default mode, raw in the
sidecar opt-out mode). The reference describes `SQLNativeSql` as returning "the
SQL string as modified by the driver"; the host-local return (not the sidecar's
final target-dialect SQL) remains the documented deviation ADR 0017 §4
recorded. No ODBC entrypoint SQLSTATE changes in this task; the digest below is
copied for the entrypoints that consume the seam.

## Reference digest

Verbatim from the page above. Do not paraphrase.

**Summary.** SQLNativeSql returns the SQL string as modified by the driver.
SQLNativeSql does not execute the SQL statement.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE

| SQLSTATE | Error | Description |
|---|---|---|
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer *OutStatementText was not large enough to return the entire SQL string, so the SQL string was truncated. The length of the untruncated SQL string is returned in *TextLength2Ptr. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08003 | Connection not open | The ConnectionHandle was not in a connected state. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22007 | Invalid datetime format | *InStatementText contained an escape clause with an invalid date, time, or timestamp value. |
| 24000 | Invalid cursor state | The cursor referred to in the statement was positioned before the start of the result set or after the end of the result set. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by SQLGetDiagRec in the *MessageText buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | (DM) *InStatementText was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the ConnectionHandle and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument TextLength1 was less than 0, but not equal to SQL_NTS. |
|  |  | (DM) The argument BufferLength was less than 0 and the argument OutStatementText was not a null pointer. |
| HY109 | Invalid cursor position | The current row of the cursor had been deleted or had not been fetched. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through SQLSetConnectAttr, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the ConnectionHandle does not support the function. |

### Argument rules

- *ConnectionHandle* [Input] Connection handle.
- *InStatementText* [Input] SQL text string to be translated.
- *TextLength1* [Input] Length in characters of *InStatementText* text string.
- *OutStatementText* [Output] Pointer to a buffer in which to return the translated SQL string.
- If *OutStatementText* is NULL, *TextLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutStatementText*.
- *BufferLength* [Input] Number of characters in the *OutStatementText* buffer. Past versions of this documentation mistakenly implied that this count of characters must be even if the value returned in *InStatementText* is a Unicode string (when calling **SQLNativeSqlW**). There is no such a restriction. For optimal interoperability, driver writers should expect any count of characters to be passed to this function, while application writers are recommended to always use an even count.
- *TextLength2Ptr* [Output] Pointer to a buffer in which to return the total number of characters (excluding null-termination) available to return in *OutStatementText*. If the number of characters available to return is greater than or equal to *BufferLength*, the translated SQL string in *OutStatementText* is truncated to *BufferLength* minus the length of a null-termination character.

## Stage 1 scope and deferred items

Implemented in stage 1 (this task):

- The `Mode`, `Rewrite`, `SqlText`, `SqlTranslator`, `ScanRules`,
  `DialectProfile`, and `Normalizer` seam in `sdk/src/odbc/sql_normalize/`
  (crate-internal, `pub(crate)`), with the existing public
  `mappings::normalize_units`/`mappings::normalize_ansi` kept as thin wrappers
  over `Normalizer::for_dialect(SqlDialect::Tsql)` with `Mode::Normalized`.
- `SqlDialect` (`tsql` default, `postgres`, `ansi`), the driver-key value, the
  connection-string/DSN override, validation at configuration load, and the
  new `ConfigError` variant mapped to `IM001`.
- The `tsql` profile as one `Rewrite` (`TsqlOdbcRewrite`) whose output is
  byte-identical to today's normalizer; the shared scanner becomes
  dialect-neutral (`ScanRules { bracket_identifiers }`).
- `postgres` and `ansi` profiles registered with **no rewrites** (pass-through)
  and `ScanRules { bracket_identifiers: false }`. The shared ODBC escape
  rewrite and dialect-specific rewrites are follow-up tasks
  (`sql-normalization-ansi-profile`). This is a stage-1 narrowing of the ADR
  0022 §2 table, which lists the shared ODBC escape rewrite for those profiles;
  the follow-up task adds it. Recorded in "Conflicts and pending" below.
- The `SqlTranslator` interface with no implementation; the pipeline runs
  rewrites in registration order, re-scanning after a rewrite that changes the
  text, then calls the translator when present and the text is valid UTF-16.
- `HelloResponse.supports_raw_sql = 17`; field 12 stays reserved; no
  `PROTOCOL_VERSION` bump; no `HelloRequest` mirror; proto3 default false means
  normalized.
- The raw branch: `Mode::Raw` skips rewrites and translator but keeps the
  `CP_ACP` strict decode (`SQL_ERROR`/`22018`, no request) and the wide
  lone-surrogate `22018` validation (no request); `SQLNativeSqlW` still
  preserves lone surrogates.
- FFI call sites use the connection's `Normalizer` and the environment's
  `supports_raw_sql` capability; the environment owns the default `Normalizer`
  from the resolved driver key's `SqlDialect`; a connection with an override
  resolves its own `Normalizer`.
- `sdk/src/odbc/parameters.rs` marker scanner uses the same `DialectProfile`
  preserved-construct rules as the normalizer.
- Exhaustive Rust `HelloResponse` literals add `supports_raw_sql: false`; the
  mock advertises `supports_raw_sql: false` by default and `true` in the new
  `raw-sql` mode; the Rust sample hello literal adds `supports_raw_sql: false`;
  C#/Java generated bindings default false with no code change.
- `docs/developer/sidecar-guide.md` §5b updated to the new contract.

Deferred to follow-up tasks (not implemented here):

- The shared ODBC escape rewrite for `postgres`/`ansi` and PostgreSQL-specific
  rewrites (`sql-normalization-ansi-profile`).
- An injected parser/translator implementation (the interface and the fake
  translator test land here).
- `.claude/rules/wire-protocol.md` update: the lane cannot edit `.claude/`;
  the operator applies the rule draft (the SQL-text bullet currently says
  normalization is unconditional with no capability negotiation). Recorded in
  "Conflicts and pending".
- Removal of the raw branch and field 17 (ADR 0022 §6 removal criterion).

## Seam contract (`sdk/src/odbc/sql_normalize/`)

All seam types are `pub(crate)`; none is a C ABI export or a stability promise.
The existing `pub mod engine; pub mod mappings;` stay; `mappings::normalize_units`
and `mappings::normalize_ansi` keep their exact public signatures and become
thin wrappers over `Normalizer::for_dialect(SqlDialect::Tsql)` with
`Mode::Normalized`.

```rust
/// Whether the host normalizes or forwards raw text (sidecar opt-out).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode { Normalized, Raw }

/// One conservative rewrite pass over a scanned SQL text.
pub(crate) trait Rewrite: Send + Sync {
    fn name(&self) -> &'static str;
    fn rewrite(&self, text: &SqlText<'_>) -> Vec<u16>;
}

/// The scanned view shared by rewrites: code units, preserved-construct
/// tokens, and the brace/paren match table.
pub(crate) struct SqlText<'a> {
    pub units: &'a [u16],
    pub tokens: &'a [Token],
    pub table: &'a [usize],
}

/// An injected parser/translator for a dialect that needs more than
/// conservative rewrites.
pub(crate) trait SqlTranslator: Send + Sync {
    fn name(&self) -> &'static str;
    /// Translate one statement to strict ANSI/non-ODBC. `None` means the
    /// translator does not recognize the text; the host passes it through
    /// unchanged (never rejects).
    fn translate(&self, text: &str) -> Option<String>;
}

/// The scanner's dialect-specific preserved constructs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScanRules { pub bracket_identifiers: bool }

/// A dialect profile: ordered rewrites, an optional translator, and the
/// scanner rules.
pub(crate) struct DialectProfile {
    pub(crate) name: &'static str,
    pub(crate) rewrites: Vec<Box<dyn Rewrite>>,
    pub(crate) translator: Option<Box<dyn SqlTranslator>>,
    pub(crate) scan_rules: ScanRules,
}

/// The host's single normalization entry point.
pub(crate) struct Normalizer { /* DialectProfile */ }

impl Normalizer {
    pub(crate) fn for_dialect(dialect: SqlDialect) -> Self;
    pub(crate) fn from_profile(profile: DialectProfile) -> Self;
    pub(crate) fn normalize_units(&self, units: &[u16], mode: Mode) -> Vec<u16>;
    pub(crate) fn normalize_ansi(&self, bytes: &[u8], mode: Mode) -> Option<String>;
    pub(crate) fn scan_rules(&self) -> ScanRules;
    pub(crate) fn name(&self) -> &'static str;
}
```

`Normalizer` is `Send + Sync` (the profile's boxed rewrites and translator are
`Send + Sync`). `DialectProfile` fields are `pub(crate)` so the in-crate fake
translator test can construct one. `SqlDialect` lives in
`sdk/src/odbc/sql_normalize/mod.rs` (re-exported where `config.rs` needs it):

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SqlDialect {
    #[default]
    Tsql,
    Postgres,
    Ansi,
}

impl SqlDialect {
    /// Trim ASCII whitespace and match `tsql`, `postgres`, or `ansi`
    /// ASCII case-insensitively; `None` for any other value.
    pub fn parse(raw: &str) -> Option<Self>;
    pub fn as_str(self) -> &'static str; // "tsql" | "postgres" | "ansi"
}
```

### Pipeline

`normalize_units(&self, units: &[u16], mode: Mode) -> Vec<u16>`:

- `Mode::Raw`: return `units.to_vec()` unchanged. No scan, no rewrite, no
  translator. A lone surrogate survives unchanged.
- `Mode::Normalized`:
  1. Scan `units` once with the profile's `ScanRules` into `tokens`; build the
     brace/paren match table `table` (`build_match_table`).
  2. For each `Rewrite` in registration order: build `SqlText { units: &current,
     tokens: &tokens, table: &table }` and call `rewrite`. If the returned
     `Vec<u16>` differs from `current`, replace `current` and re-scan
     `current` (tokens and table) before the next rewrite. If it is equal,
     keep the scan.
  3. If the profile has a `SqlTranslator` and `String::from_utf16(&current)`
     succeeds, call `translate(&text)`. `Some(translated)` replaces `current`
     with `translated.encode_utf16().collect()`; `None` keeps `current`. If
     `current` contains a lone surrogate, skip the translator and keep the
     rewrite output.
  4. Return `current`.

`normalize_ansi(&self, bytes: &[u8], mode: Mode) -> Option<String>`:

- Decode `bytes` strictly from `CP_ACP` (`platform::decode_ansi_strict`);
  invalid bytes return `None` in **both** modes (the FFI maps `None` to
  `SQL_ERROR`/`22018` with no request).
- Convert the decoded `String` to UTF-16 units, call
  `normalize_units(&units, mode)`, and return `String::from_utf16(&normalized).ok()`.
- In `Mode::Raw` the decoded text is returned unchanged (no rewrites, no
  translator).

Invariants (carried from ADR 0017 §2, ADR 0022 §3): string literals,
double-quoted identifiers, comments, and `?` markers are preserved; the
profile may add preserved constructs (`tsql` sets `bracket_identifiers: true`
and adds bracketed identifiers with the `bracket_starts_identifier` rule); no
rejection; idempotent; recursive rewrites are capped at `MAX_ESCAPE_DEPTH`
(64); rewrites in a profile are disjoint and idempotent.

### Profiles

| `SqlDialect` | Profile name | Rewrites | Translator | `ScanRules` |
|---|---|---|---|---|
| `Tsql` (default) | `"tsql"` | `[TsqlOdbcRewrite]` | none | `{ bracket_identifiers: true }` |
| `Postgres` | `"postgres"` | none (pass-through) | none | `{ bracket_identifiers: false }` |
| `Ansi` | `"ansi"` | none (pass-through) | none | `{ bracket_identifiers: false }` |

- `TsqlOdbcRewrite` (`name() == "tsql-odbc"`) is one `Rewrite` that composes
  today's `top_rewrite`, `normalize_core` (ODBC escapes, bracketed identifiers,
  `COUNT_BIG`), and `CONVERT_TYPES` map. Its output is byte-identical to
  today's `mappings::normalize_units` for every input (golden test below). The
  T-SQL/ODBC mappings are not hard-coded branches in the shared scanner.
- The shared scanner (`engine.rs`) becomes dialect-neutral:
  `scan_units(units: &[u16], rules: &ScanRules) -> Vec<Token>`. A `[` produces
  `TokenKind::BracketIdentifier` only when `rules.bracket_identifiers` is true
  and `bracket_starts_identifier(units, index)` holds; otherwise `[` is
  ordinary text. `starts_construct` takes `rules` too. `push_bracket_identifier`
  stays available to `TsqlOdbcRewrite` (it is the bracket decode/re-encode
  helper). The `bracket_starts_identifier` rule is unchanged: `[` starts a
  bracketed identifier only when the immediately preceding code unit is
  start-of-input, whitespace, or one of
  `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript.
- `postgres` and `ansi` profiles have no rewrites in stage 1, so
  `normalize_units(units, Mode::Normalized)` returns `units` unchanged and
  `[...]` is left unchanged (G1-9). The shared ODBC escape rewrite is the
  follow-up `sql-normalization-ansi-profile` task.

## `SqlDialect` configuration key

- **Driver key value name:** `SqlDialect` (constant
  `REGISTRY_SQL_DIALECT: &str = "SqlDialect"` in `sdk/src/config.rs`; diagnostic
  property name `PROPERTY_SQL_DIALECT: &str = "sql.dialect"`).
- **Connection-string/DSN key:** `SqlDialect` (ASCII case-insensitive key per
  `ConnectionString::get`; values are case-sensitive in the parser, so the
  dialect parser trims and matches ASCII case-insensitively).
- **Accepted values:** `tsql`, `postgres`, `ansi`, matched after trimming ASCII
  whitespace and ASCII case-insensitively (`TSQL`, `Postgres`, ` ansi ` are
  accepted).
- **Absent/empty:** an absent, empty, or whitespace-only driver-key value means
  `tsql` (the default). An absent, empty, or whitespace-only connection-string
  or DSN override means "no override" (use the driver-key default).
- **Unknown value:** a new `ConfigError` variant
  `InvalidSqlDialect { value: String }` with Display
  `invalid SqlDialect '{value}': expected tsql, postgres, or ansi`; its `Debug`
  renders the value (not a secret); `ConfigError::sql_state()` returns `"IM001"`
  for it (the exhaustive match must classify it explicitly). The `IM001`
  mapping is the repository's configuration convention, recorded as a
  documented host deviation from the reference's `IM001` definition.
- **Driver-key validation at configuration load:** `RegistryValues` gains
  `sql_dialect: Option<String>`; `read_registry` reads `SqlDialect` (outside
  launch mode and in launch mode alike — it is not a transport value);
  `DriverConfig::resolve` parses it with `SqlDialect::parse` and returns
  `InvalidSqlDialect` on an unknown non-empty value. `DriverConfig` gains
  `pub sql_dialect: SqlDialect`. `has_any_connection_value` does not count
  `SqlDialect` alone (a key with only `SqlDialect` is still `NotFound`/`IM002`,
  matching the existing rule that setup values do not make an empty key
  usable). Because `DriverConfig::load()` runs in
  `Environment::establish_sidecar`, an invalid driver-key value makes the
  environment host-only with the stored `IM001`; every connect entrypoint
  reports `SQL_ERROR`/`IM001` on the DBC with no request.
- **Connection-string/DSN override:** read in `connect_forwarded`
  (`sdk/src/odbc/connect.rs`) from the parsed forwarded connection string
  (`ConnectionString::parse(forwarded).ok()`), after DSN resolution in
  `connect()` (`setup_glue::resolved_connection_string` merges the DSN values
  and explicit keywords, explicit wins). The override is validated before
  `send_connect`: an unknown non-empty value posts `SQL_ERROR`/`IM001` on the
  DBC and sends no `connect` request. An unparseable connection string keeps
  the legacy path and applies no override (driver-key default). On a successful
  connect, the connection stores its effective `SqlDialect` and resolves its
  own `Normalizer` from it; without an override it uses the environment's
  default `Normalizer`. When the sidecar advertises `supports_raw_sql`, the
  host forwards raw text and the profile is not applied, but the `SqlDialect`
  value is still validated at configuration load and at connect.
- **Environment/connection plumbing:** `Environment` owns the default
  `Normalizer` built from the resolved driver key's `SqlDialect` at
  `establish_sidecar` (after `DriverConfig::load()`; `Normalizer::for_dialect(SqlDialect::Tsql)`
  when configuration discovery failed or the environment is host-only).
  `Environment::normalizer(&self) -> Arc<Normalizer>` returns it;
  `Environment::supports_raw_sql(&self) -> bool` returns
  `self.capabilities().supports_raw_sql` (false when host-only or idle-closed).
  `Connection` stores `normalizer: Mutex<Option<Arc<Normalizer>>>` set at
  connect when an override is present; `Connection::normalizer(&self) -> Arc<Normalizer>`
  returns the override, else the environment's default, else
  `Normalizer::for_dialect(SqlDialect::Tsql)`. `SidecarCapabilities` gains
  `pub supports_raw_sql: bool`; `From<&HelloResponse>` copies
  `hello.supports_raw_sql`.

## Capability-bit wire shape

- `proto/driver.proto` `HelloResponse` adds `bool supports_raw_sql = 17;`
  after field 16 (`supports_wide_decimal`). Field 12 stays `reserved 12;` and
  is never reused. No `PROTOCOL_VERSION` bump. No `HelloRequest` mirror: the
  sidecar's preference is a response-only bit, like `supports_wide_decimal`.
- proto3 default false means an existing sidecar that does not set field 17
  gets the normalized default. True means the sidecar accepts the
  application's raw SQL text and owns dialect handling.
- Pinned wire test in `crates/flex-odbc-proto/tests/wire.rs`:
  `hello_response_supports_raw_sql_bytes_are_pinned`:
  - `HelloResponse { supports_raw_sql: true, ..Default::default() }.encode_to_vec()`
    equals `[0x88, 0x01, 0x01]` (field 17, varint: tag `(17 << 3) | 0 = 136`,
    varint `0x88 0x01`, value `0x01`).
  - The encoding does not contain `0x60` (field 12 reserved), `0x70` (field
    14 certificate auth), or `0x78` (field 15 enumeration).
  - `HelloResponse::decode(encoded)` has `supports_raw_sql == true`.
  - An absent field 17 (`HelloResponse::decode(&[0x08, 0x01])`) decodes
    `supports_raw_sql == false`; `HelloResponse::default().encode_to_vec()` is
    empty (a false bit adds no bytes).
  - The existing pinned tests (`hello_response_supports_wide_decimal_bytes_are_pinned`,
    `hello_response_supports_enumeration_bytes_are_pinned`,
    `hello_response_capability_bytes_are_pinned`,
    `hello_response_absent_capability_fields_decode_defaults`) keep passing and
    keep asserting field 12 is absent.
- Exhaustive Rust `HelloResponse` struct literals add `supports_raw_sql: false`
  (or the mock's mode-derived value). Verified in the current tree:
  - `sdk/src/odbc/connect.rs` (test literal, ~line 845)
  - `sdk/src/odbc/ffi/env.rs` (three literals: ~594, ~651, ~846)
  - `sdk/src/odbc/ffi/cancel.rs` (~453)
  - `sdk/src/ipc/grpc.rs` (~1361)
  - `crates/flex-odbc-server/src/tests.rs` (~169)
  - `test-harness/src/grpc_conformance.rs` (two literals: ~616, ~675)
  - `test-harness/src/bin/mock_sidecar/mod.rs` (~3661; sets
    `supports_raw_sql: raw_sql_advertised(&mode)`)
  - `tools/perf/src/mock/server.rs` (~343)
  - `samples/rust-sample/src/view/response_factory.rs` (~218)
  - Literals using `..Default::default()` are unaffected:
    `sdk/src/odbc/auth/material.rs` tests, `sdk/src/odbc/ffi/statement/mod.rs`
    test, `sdk/src/setup_engine/enumerate.rs` test, `sdk/src/sidecar.rs` test.
- C# and Java generated bindings default the new field to false; no code change
  in `samples/csharp-sample/src/View/ResponseFactory.cs` or
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/view/ResponseFactory.java`
  (ADR 0022 §8). Verify both samples build and their hello replies leave
  `supports_raw_sql` false.

## FFI call sites and mode selection

- `sdk/src/odbc/ffi/statement/exec.rs`:
  - `normalize_ansi_statement(dbc, bytes)` and
    `normalize_wide_statement(dbc, units)` take the connection (or the
    connection's `Normalizer` and the mode) and call
    `normalizer.normalize_ansi(bytes, mode)` / `normalizer.normalize_units(units, mode)`.
    `normalize_ansi_statement` returns `22018` on `None` (invalid `CP_ACP`);
    `normalize_wide_statement` converts the normalized units with
    `String::from_utf16` and returns `22018` on a lone surrogate. Both
    validations run in `Mode::Raw` too.
  - `SQLExecDirect` (line 361), `SQLExecDirectW` (414), `SQLPrepare` (558), and
    `SQLPrepareW` (619) call the helpers with the connection's normalizer and
    `mode = if env.supports_raw_sql() { Mode::Raw } else { Mode::Normalized }`.
  - `SQLNumParams` (line 1930) calls
    `parameters::prepared_parameter_count(stmt.prepared_query().as_deref(), &dbc.normalizer().scan_rules())`.
- `sdk/src/odbc/ffi/connection.rs`:
  - `SQLNativeSql` (line 1316) calls
    `dbc.normalizer().normalize_ansi(&text, mode)`; `SQLNativeSqlW` (line 1430)
    calls `dbc.normalizer().normalize_units(&units, mode)`. Both stay
    host-local with no round trip; `mode` is selected from
    `env.supports_raw_sql()` (the environment's current capability; an
    idle-closed or host-only environment reports the default false, so
    normalized). `SQLNativeSqlW` still preserves lone surrogates in both modes.
  - Remove the `use crate::odbc::sql_normalize::mappings;` import (line 19) and
    the `use crate::odbc::sql_normalize::mappings;` import in
    `sdk/src/odbc/ffi/statement/mod.rs` (line 36) when no longer used.
- `sdk/src/odbc/ffi/statement/mod.rs` test
  `invalid_statement_encoding_posts_22018` (line 1802) updates the
  `normalize_wide_statement` call to pass a `Normalizer` and `Mode`; keep the
  `22018` assertion and add a `Mode::Raw` case proving a lone surrogate is
  still `22018` in raw mode.
- `SQLNativeSql`/`SQLNativeSqlW` validation order, truncation (`01004`),
  `TextLength2Ptr`, null output, and `SQL_NTS` behavior are unchanged; only the
  returned text changes (normalized by the connection's profile, or raw when
  the sidecar opted out).

## `SQLNumParams` marker scanner

`sdk/src/odbc/parameters.rs` uses the same `DialectProfile` preserved-construct
rules as the normalizer, so `SQLNumParams` and normalization agree:

- `pub fn parameter_marker_count(sql: &str) -> usize` stays as the T-SQL
  default wrapper (`ScanRules { bracket_identifiers: true }`).
- Add `pub fn parameter_marker_count_with_rules(sql: &str, rules: &ScanRules) -> usize`
  (or `pub(crate)` if only `prepared_parameter_count` and tests need it) and
  change `prepared_parameter_count(prepared_query: Option<&str>, rules: &ScanRules) -> SQLSMALLINT`.
- The scanner skips `'...'` (with `''`), `"..."` (with `""`), `--` line
  comments, and nested `/* */` comments as today. For `[`, it skips a bracketed
  identifier (with `]]`) only when `rules.bracket_identifiers` is true **and**
  the same `bracket_starts_identifier` predicate holds on the preceding code
  unit; otherwise `[` is ordinary text and a `?` after it counts. The scan
  operates on UTF-16 code units (or equivalent char logic) so a non-ASCII
  preceding character is not a bracket start. An unterminated construct
  swallows the rest of the text.
- Consequence: for the default `tsql` profile, `select [?] from t` counts 0
  (bracketed identifier) and `select ARRAY[?] from t` counts 1 (subscript);
  for `postgres`/`ansi`, `select [?] from t` counts 1 (`[` is not a preserved
  construct). This is a behavior change for subscript `?` under `tsql`
  (previously `[` always skipped to `]`); it is the consistency the ADR
  requires.

## Mock, samples, and docs

- **Mock** (`test-harness/src/bin/mock_sidecar/mod.rs`):
  - Hello response sets `supports_raw_sql: raw_sql_advertised(&mode)` where
    `fn raw_sql_advertised(mode: &str) -> bool { mode == "raw-sql" }`. Default
    `ok` mode advertises false (proto3 omits field 17 on the wire); the new
    `raw-sql` mode advertises true. Add `raw-sql` to the `MOCK_SIDECAR_MODE`
    doc list; `raw-sql` otherwise behaves like `ok` (same golden/replay cases,
    same report lines).
  - `REPLAY_CASES` and `GOLDEN_CASES` stay keyed on normalized text. The
    `normalize_units` tests (`fixture_pairs_are_host_normalizer_output`,
    `mock_catalog_matches_the_pair_normalized_text`,
    `direct_query_fragments_match_the_pair_normalized_text`, and the
    `PASSTHROUGH_CATALOG` fixed-point assertions) stay on the public
    `mappings::normalize_units` wrapper (the mock is a separate crate and
    cannot name the `pub(crate)` `Normalizer`).
  - Add a mock unit test for `raw_sql_advertised`: `"ok"` → false, `"raw-sql"`
    → true, any other mode → false.
- **Harness** (`test-harness/src/lib.rs`): `SidecarConfig` gains
  `pub fn set_driver_value(&self, name: &str, value: &str)` (delegating to
  `DriverConfigFixture::set`) so a test can set `SqlDialect` on the driver key.
  No new `MOCK_SIDECAR_*` env var is needed for raw mode (`set_mode("raw-sql")`
  uses the existing `MOCK_SIDECAR_MODE`, already removed in `with_config`).
- **Rust sample**: `samples/rust-sample/src/view/response_factory.rs` hello
  literal adds `supports_raw_sql: false`. The catalog references
  (`backend/csv_backend.rs`, `model/query_normalizer.rs`) stay keyed on
  normalized text and are unchanged.
- **C# sample**: no code change; the generated binding defaults false. The
  catalog (`Backend/CsvBackend.cs`, `Model/QueryNormalizer.cs`) stays keyed on
  normalized text.
- **Java sample**: no code change; the generated binding defaults false. The
  catalog (`model/QueryNormalizer.java`, `backend/H2Backend.java`,
  `model/EscapeCatalog.java`, `backend/WireBackend.java`, `model/QueryCatalog.java`)
  stays keyed on normalized text; H2 executes the host-normalized strict ANSI
  text.
- **Docs**: `docs/developer/sidecar-guide.md` §5b is updated to the new
  contract: strict ANSI/non-ODBC target, the `supports_raw_sql` opt-out
  (field 17, default normalized, raw mode skips rewrites/translator but keeps
  encoding validation), the dialect profiles (`tsql` default, `postgres`,
  `ansi`; stage 1 pass-through for non-T-SQL), the `SqlDialect` key (driver key
  plus connection-string/DSN override, `IM001` on unknown), and the
  `SQLNumParams` profile rule. `.claude/rules/wire-protocol.md` is out of scope
  (lane cannot edit `.claude/`); the operator applies the rule draft.

## Scenarios

One line per scenario. Each names the test the coder implements and its
expected outcome. Unit tests live in `sdk/src/odbc/sql_normalize/`,
`sdk/src/config.rs`, `sdk/src/odbc/connect.rs`, `sdk/src/odbc/parameters.rs`,
`crates/flex-odbc-proto/tests/wire.rs`, and the mock's `mod.rs` tests; harness
tests live in `test-harness/tests/sql_normalization_seam.rs` (run with
`--test-threads=1`, because `MOCK_SIDECAR_MODE` is process-global) and the
existing `test-harness/tests/sql_normalization_passthrough.rs` /
`sidecar_capabilities.rs`.

### Seam and pipeline (unit, `sdk/src/odbc/sql_normalize/`)

- `tsql_profile_matches_golden_json` - for every case in
  `test-data/expected/sql-normalization.json` (`engine.cases`,
  `engine.ansi_cases`, `engine.wide_cases`, `mappings.cases`,
  `mappings.ansi_cases`, `mappings.wide_cases`, `passthrough.cases`,
  and `fixtures.pairs`), `Normalizer::for_dialect(SqlDialect::Tsql).normalize_units(input, Mode::Normalized)`
  equals the golden expected output (for `fixtures.pairs`, the `normalized`
  text, with the documented `direct-query.created_at_count_projection`
  TOP-removal relation). This proves the `tsql` profile is byte-identical to
  today's normalizer.
- `tsql_profile_equals_public_wrapper` - for every golden input,
  `Normalizer::for_dialect(SqlDialect::Tsql).normalize_units(units, Mode::Normalized)`
  equals `mappings::normalize_units(units)`, and
  `Normalizer::for_dialect(SqlDialect::Tsql).normalize_ansi(bytes, Mode::Normalized)`
  equals `mappings::normalize_ansi(bytes)`.
- `postgres_profile_passes_through` - `Normalizer::for_dialect(SqlDialect::Postgres).normalize_units(units, Mode::Normalized)`
  returns the input unchanged for every golden input, including `[col]`,
  `SELECT TOP 5 a FROM t`, `COUNT_BIG(*)`, and `{fn CONVERT(a, SQL_INTEGER)}`;
  `scan_rules().bracket_identifiers` is false.
- `ansi_profile_passes_through` - same for `SqlDialect::Ansi`.
- `raw_mode_skips_rewrites_and_translator` - `Mode::Raw` returns the input
  unchanged for every golden input under every profile, including a profile
  with a fake translator that would return `Some(...)`.
- `rewrite_order_rescans_after_change` - a profile with two fake rewrites
  (`A` turns `a` into `b`, `B` turns `b` into `c`) produces `c` from `a`
  (the second rewrite sees the re-scanned output of the first); a profile with
  `B` then `A` produces `b` (registration order).
- `translator_replaces_on_some` - a fake `SqlTranslator` returning
  `Some("TRANSLATED")` for text containing `x` replaces the rewrite output
  through `Normalizer::from_profile`; `normalize_units` returns the UTF-16 of
  `TRANSLATED`.
- `translator_passes_through_on_none` - the same fake translator returning
  `None` leaves the rewrite output unchanged (never rejects).
- `translator_skipped_on_lone_surrogate` - a profile with a fake translator
  and input containing a lone `0xD800` skips the translator and keeps the
  rewrite output (the lone surrogate survives).
- `translator_skipped_in_raw_mode` - `Mode::Raw` never calls the translator.
- `normalize_ansi_strict_decode_both_modes` - invalid `CP_ACP` bytes return
  `None` from `normalize_ansi` in both `Mode::Normalized` and `Mode::Raw`.
- `normalize_ansi_raw_returns_decoded_text` - valid non-ASCII `CP_ACP` bytes
  (`café`) return the decoded text unchanged in `Mode::Raw`.
- `depth_cap_64` - 64 nested `{fn ...}` escapes rewrite; the 65th and deeper
  pass through verbatim as their whole original span, through the `Normalizer`
  API in `Mode::Normalized`; `Mode::Raw` rewrites none.
- `idempotence_golden` - for every golden expected output,
  `normalize_units(expected, Mode::Normalized)` equals `expected` (the
  profile's output is a fixed point).
- `bracket_context_g1_9` - `tsql` rewrites `[col]` at start-of-input, after
  whitespace, and after each punctuation unit in the rule; leaves
  `ARRAY[1,2]`, `arr[1]`, `m['k']`, `ARRAY[arr[1]]`, and `[` after a
  non-ASCII unit unchanged; `postgres` and `ansi` leave `[col]` unchanged.
- `negative_cases` - unterminated string/quoted identifier/bracketed
  identifier/block comment pass the rest through unchanged; unrecognized
  constructs (`ISNULL`, `GETDATE()`, `SET NOCOUNT`, `GO`, `#temp`, `0x`,
  `uniqueidentifier`, `OPTION`, `+`, vendor functions) pass through; `?`
  inside `[...]` is identifier content for `tsql` and a marker for
  `postgres`/`ansi`; non-plain `TOP` (`PERCENT`, `WITH TIES`, parameter,
  expression, nested, `UPDATE`/`DELETE`, `UNION`, `;`, `OPTION`, `FOR`,
  `OFFSET`, `FETCH`, `LIMIT`, second `TOP`, trailing line comment) passes
  through; schema-qualified and `OVER`-windowed `COUNT_BIG` pass through;
  empty `COUNT_BIG()` passes through; words inside literals, comments, and
  identifiers are not rewritten.
- `pass_through_cases` - `{call}`, `{escape 'c'}`, `{guid}`, unknown escapes,
  `{fn CONVERT}` with an unknown type, `SQL_TINYINT`, `SQL_GUID`, interval
  types, and signed interval `{interval -'1' DAY}` pass through unchanged in
  the `tsql` profile.
- `wide_lone_surrogate_preserved` - a lone `0xD800` in ordinary text and
  inside `[...]` survives `normalize_units` in both modes; the bracket
  rewrite still applies around it in `Mode::Normalized`.
- `power_bi_corpus_replay` - replay the captured Power BI Import and
  DirectQuery corpus through the `tsql` profile: every `fixtures.pairs` entry
  (the `golden.*`, `replay.*`, and `direct-query.*` raw/normalized pairs from
  `test-data/expected/sql-normalization.json`) normalizes to its `normalized`
  text (with the `direct-query.created_at_count_projection` TOP-removal
  relation); every `GOLDEN_CASES`/`REPLAY_CASES` normalized text and every
  `direct-query` `contains` fragment is a fixed point; the
  `test-data/power-bi/import/power-bi-import.json` and
  `test-data/power-bi/direct-query/direct-query-cases.json` corpus stays
  ANSI/ODBC (no capture changes; only the host output target changes).

### `SqlDialect` configuration (unit, `sdk/src/config.rs`, `sdk/src/odbc/connect.rs`)

- `sql_dialect_parse_accepts_known_values` - `SqlDialect::parse` accepts
  `tsql`, `postgres`, `ansi` in any ASCII case and with surrounding ASCII
  whitespace; `as_str` returns the lowercase spelling.
- `sql_dialect_parse_rejects_unknown` - `SqlDialect::parse` returns `None`
  for `oracle`, `mssql`, `tsql2`, `""`, and whitespace-only.
- `driver_key_absent_defaults_tsql` - `DriverConfig::resolve` with no
  `SqlDialect` value yields `sql_dialect == SqlDialect::Tsql`.
- `driver_key_empty_defaults_tsql` - an empty or whitespace-only `SqlDialect`
  value yields `SqlDialect::Tsql`.
- `driver_key_unknown_is_invalid_sql_dialect_im001` - `DriverConfig::resolve`
  with `SqlDialect=oracle` returns `ConfigError::InvalidSqlDialect { value: "oracle" }`;
  `sql_state()` is `"IM001"`; Display names the value and the accepted values.
- `driver_key_postgres_selects_postgres` - `DriverConfig::resolve` with
  `SqlDialect=postgres` yields `SqlDialect::Postgres`; `ansi` yields `Ansi`.
- `config_error_sql_state_im001` - `ConfigError::InvalidSqlDialect` is
  classified `IM001` in the exhaustive `sql_state()` match; `Debug` renders
  the value.
- `connection_override_unknown_is_im001_no_request` - `connect_forwarded`
  with `SqlDialect=oracle` posts `SQL_ERROR`/`IM001` on the DBC and sends no
  `connect` request.
- `connection_override_empty_uses_driver_default` - `SqlDialect=` (empty) or
  whitespace-only uses the driver-key default and connects.
- `connection_override_explicit_beats_dsn` - a DSN with `SqlDialect=postgres`
  and an explicit `SqlDialect=tsql` connects with `Tsql`; the reverse
  (DSN `tsql`, explicit `postgres`) connects with `Postgres`.
- `dsn_override_applies` - a DSN with `SqlDialect=postgres` and no explicit
  key connects with `Postgres`.
- `unparseable_connection_string_uses_driver_default` - an unparseable
  connection string keeps the legacy path and applies no override.

### Wire shape and capability (proto, sdk)

- `hello_response_supports_raw_sql_bytes_are_pinned` - field 17 true encodes
  as `[0x88, 0x01, 0x01]`; field 12 (`0x60`), field 14 (`0x70`), and field 15
  (`0x78`) are absent; decode round-trips true.
- `hello_response_absent_field_17_decodes_false` - `[0x08, 0x01]` decodes
  `supports_raw_sql == false`; `HelloResponse::default().encode_to_vec()` is
  empty.
- `field_12_stays_reserved` - `proto/driver.proto` keeps `reserved 12;` and
  the existing pinned tests keep asserting `0x60` is absent.
- `sidecar_capabilities_copies_supports_raw_sql` - `SidecarCapabilities::from(&HelloResponse)`
  copies `supports_raw_sql`; `Environment::supports_raw_sql()` returns it
  (false when host-only or idle-closed).
- `exhaustive_hello_literals_compile` - every exhaustive Rust `HelloResponse`
  literal listed above compiles with `supports_raw_sql`; `..Default::default()`
  literals are unaffected.

### FFI and harness (dual path, handshake-negative, `SQLNativeSql`, `SQLNumParams`)

- `dual_path_normalized_default` - default mock (`ok`, field 17 absent):
  `SQLExecDirect`/`SQLPrepare` with `SELECT [col] FROM [t]` reach the mock as
  `SELECT "col" FROM "t"`; `SQLExecDirectW`/`SQLPrepareW` do the same;
  `SQLNativeSql`/`SQLNativeSqlW` return the normalized text host-locally with
  no request.
- `dual_path_raw_opt_out` - mock mode `raw-sql` (field 17 true):
  `SQLExecDirect`/`SQLPrepare` with `SELECT [col] FROM [t]` reach the mock
  unchanged; `SQLExecDirectW`/`SQLPrepareW` unchanged; `SQLNativeSql`/
  `SQLNativeSqlW` return the raw text host-locally with no request; `TOP`,
  `COUNT_BIG`, and ODBC escapes are not rewritten.
- `handshake_negative_absent_selects_normalized` - the default mock's hello
  omits field 17 and `env.capabilities().supports_raw_sql` is false, so the
  host normalizes; the `raw-sql` mock's hello sets field 17 true and
  `supports_raw_sql` is true, so the host forwards raw. The test asserts both
  the capability value and the wire text.
- `raw_mode_still_validates_encoding` - with `raw-sql`: invalid `CP_ACP` in
  `SQLExecDirect`/`SQLPrepare`/`SQLNativeSql` is `SQL_ERROR`/`22018` with no
  request; a lone surrogate in `SQLExecDirectW`/`SQLPrepareW` is
  `SQL_ERROR`/`22018` with no request; `SQLNativeSqlW` preserves a lone
  surrogate in raw mode.
- `native_sql_both_modes` - `SQLNativeSql` returns normalized text in the
  default mode and raw text in `raw-sql`; truncation (`01004`), null output,
  `TextLength2Ptr`, and `SQL_NTS` behavior are unchanged in both modes.
- `native_sql_w_both_modes` - `SQLNativeSqlW` returns normalized units in the
  default mode and raw units in `raw-sql`; a lone surrogate is preserved in
  both modes; truncation is unit-boundary and `01004`.
- `sql_dialect_connection_override_postgres` - connect with
  `SqlDialect=postgres` against the default mock: `SQLExecDirect` with
  `SELECT [col] FROM [t]` reaches the mock unchanged; `SQLNativeSql` returns
  it unchanged; `SQLNumParams` on `select [?] from t` reports 1.
- `sql_dialect_connection_override_ansi` - same with `SqlDialect=ansi`.
- `sql_dialect_connection_override_tsql` - explicit `SqlDialect=tsql`
  normalizes `[col]` to `"col"`.
- `sql_dialect_unknown_override_is_im001_no_request` - connect with
  `SqlDialect=oracle` returns `SQL_ERROR`/`IM001` and the report has no
  `connect` request.
- `sql_dialect_driver_key_validation` - driver key `SqlDialect=oracle`:
  `SQLAllocHandle(ENV)` succeeds (host-only), connect returns
  `SQL_ERROR`/`IM001` with no request; driver key `SqlDialect=postgres`:
  default connection uses the postgres profile; absent: `tsql`.
- `sql_dialect_dsn_override` - a temporary user DSN with `SqlDialect=postgres`
  connects with the postgres profile; an explicit `SqlDialect=tsql` overrides
  it. Use the `ODBCINI_ROOT_ENV` fixture pattern from
  `test-harness/src/function_baseline_replay.rs` (`dsn_fixture`).
- `sql_num_params_matches_profile` - default `tsql`: prepare
  `select [?] from t` → `SQLNumParams` 0; prepare `select ARRAY[?] from t` →
  1; `postgres` override: prepare `select [?] from t` → 1; `select '?'`,
  `select "?"`, and comments → 0 in both profiles.
- `sql_num_params_tsql_subscript_marker` - the `parameters.rs` unit tests
  cover `[?]` (0 tsql, 1 postgres/ansi), `ARRAY[?]` (1 tsql), `[a]]?]` (0
  tsql), unterminated `[` (0 tsql, counts `?` after `[` for postgres), and
  non-ASCII preceding unit (not a bracket start).
- `capability_bit_reported` - extend `test-harness/tests/sidecar_capabilities.rs`
  (single test) to assert `env.capabilities().supports_raw_sql` is false by
  default, true after `set_mode("raw-sql")`, and false after `clear_mode()`.
- `mock_and_sample_catalogs_keyed_on_normalized_text` - the mock's
  `fixture_pairs_are_host_normalizer_output`,
  `mock_catalog_matches_the_pair_normalized_text`, and
  `direct_query_fragments_match_the_pair_normalized_text` tests stay on
  `mappings::normalize_units` and pass unchanged; the Rust, C#, and Java
  sample catalog tests stay keyed on normalized text and pass unchanged.
- `sample_hello_defaults_false` - the Rust sample hello literal sets
  `supports_raw_sql: false`; the C# and Java samples build unchanged and
  their hello replies leave `supports_raw_sql` false (proto3 default).

### Mock and docs

- `mock_raw_sql_advertised` - mock unit test: `raw_sql_advertised("ok")` is
  false, `raw_sql_advertised("raw-sql")` is true, any other mode is false.
- `sidecar_guide_5b_updated` - `docs/developer/sidecar-guide.md` §5b states
  the strict ANSI/non-ODBC target, the `supports_raw_sql` opt-out (field 17,
  default normalized, raw mode keeps encoding validation), the dialect
  profiles (`tsql` default, `postgres`, `ansi`; stage 1 pass-through for
  non-T-SQL), the `SqlDialect` key (driver key plus connection-string/DSN
  override, `IM001` on unknown), and the `SQLNumParams` profile rule.

## Golden table

The golden table is the existing `test-data/expected/sql-normalization.json`
(the pre-seam oracle) plus the new stage-1 cases below. The coder implements
the tests; no JSON file changes. `↦` separates input and expected output.

### Existing groups (must stay byte-identical under the `tsql` profile)

| Group | Count | Key cases |
|---|---|---|
| `engine.cases` | 22 | `SELECT [col] FROM [t]` ↦ `SELECT "col" FROM "t"`; `[a]]b]` ↦ `"a""b"`; `[a"b]` ↦ `"a""b"`; literals/comments/`?` preserved; unterminated constructs pass through; `SELECT [a?b] FROM [t]` ↦ `SELECT "a?b" FROM "t"` |
| `engine.ansi_cases` | 3 | already-normalized ANSI fixed point; bracket rewrite output fixed point |
| `engine.wide_cases` | 3 | wide bracket rewrite; lone `0xD800` in text and in `[<D800>a]` preserved |
| `mappings.cases` | 99 | `SELECT TOP 5 a FROM t` ↦ `SELECT a FROM t FETCH FIRST 5 ROWS ONLY`; `TOP (5)`; `TOP` disqualifiers pass through; `COUNT_BIG(*)` ↦ `CAST(COUNT(*) AS BIGINT)`; qualified/`OVER`/empty `COUNT_BIG` pass through; `{d}`/`{t}`/`{ts}`/`{fn CONVERT}`/`{oj}`/`{interval}`; `{call}`/`{escape}`/`{guid}`/unknown pass through; depth cap 64 |
| `mappings.ansi_cases` | 8 | ANSI escape removal and fixed points |
| `mappings.wide_cases` | 4 | wide escape/`COUNT_BIG`/lone surrogate |
| `passthrough.cases` | 30 | `ISNULL`, `GETDATE()`, `SET NOCOUNT`, `GO`, `#temp`, `0x`, `uniqueidentifier`, `+`, vendor functions, `OPTION` pass through |
| `fixtures.pairs` | 43 | `golden.*` (8), `replay.*` (23), `direct-query.*` (12) raw → normalized; `direct-query.created_at_count_projection` uses the TOP-removal relation |

### New stage-1 golden cases

| Group | Case | Input ↦ Expected |
|---|---|---|
| profile `tsql` | bracket | `SELECT [col] FROM [t]` ↦ `SELECT "col" FROM "t"` |
| profile `tsql` | subscript | `SELECT ARRAY[1,2] FROM t` ↦ same |
| profile `postgres` | bracket pass-through | `SELECT [col] FROM [t]` ↦ same |
| profile `postgres` | TOP pass-through | `SELECT TOP 5 a FROM t` ↦ same |
| profile `postgres` | escape pass-through (stage 1) | `SELECT {fn CONVERT(a, SQL_INTEGER)}` ↦ same |
| profile `ansi` | bracket pass-through | `SELECT [col] FROM [t]` ↦ same |
| profile `ansi` | escape pass-through (stage 1) | `SELECT {d '2024-01-02'}` ↦ same |
| raw mode | all profiles | every golden input ↦ same |
| translator | `Some` | `select x` ↦ `TRANSLATED` (fake translator) |
| translator | `None` | `select y` ↦ `select y` |
| translator | lone surrogate | `select x <D800>` ↦ `select x <D800>` (translator skipped) |
| rewrite order | A then B | `a` ↦ `c`; B then A ↦ `b` |
| `SqlDialect` | parse | `tsql`/`TSQL`/` postgres `/`Ansi` ↦ `Tsql`/`Tsql`/`Postgres`/`Ansi`; `oracle` ↦ `None` |
| `SQLNumParams` | tsql bracket | `select [?] from t` ↦ 0 |
| `SQLNumParams` | tsql subscript | `select ARRAY[?] from t` ↦ 1 |
| `SQLNumParams` | postgres bracket | `select [?] from t` ↦ 1 |
| wire | field 17 | `HelloResponse { supports_raw_sql: true }` ↦ `[0x88, 0x01, 0x01]` |
| wire | field 17 absent | `HelloResponse::default()` ↦ `[]`; decode `[0x08, 0x01]` ↦ false |

`<D800>` denotes the single code unit `0xD800` (decimal 55296); it is not a
character and never appears in a JSON string.

## Expected outcomes

| Area | Scenario | Expected |
|---|---|---|
| Seam | `tsql_profile_matches_golden_json` | every golden case matches; `tsql` output byte-identical to today's normalizer |
| Seam | `tsql_profile_equals_public_wrapper` | `Normalizer` output equals `mappings::normalize_units`/`normalize_ansi` for every golden input |
| Seam | `postgres_profile_passes_through`, `ansi_profile_passes_through` | input returned unchanged; `bracket_identifiers` false |
| Seam | `raw_mode_skips_rewrites_and_translator` | input returned unchanged in every profile |
| Seam | `rewrite_order_rescans_after_change` | A→B yields `c`; B→A yields `b` |
| Seam | `translator_replaces_on_some`, `translator_passes_through_on_none` | `Some` replaces; `None` passes through; never rejects |
| Seam | `translator_skipped_on_lone_surrogate`, `translator_skipped_in_raw_mode` | translator not called; rewrite output kept |
| Seam | `normalize_ansi_strict_decode_both_modes` | invalid `CP_ACP` → `None` in both modes |
| Seam | `normalize_ansi_raw_returns_decoded_text` | decoded text unchanged in raw mode |
| Seam | `depth_cap_64` | 64 nested rewrite; 65th+ verbatim; raw rewrites none |
| Seam | `idempotence_golden` | every golden expected output is a fixed point |
| Seam | `bracket_context_g1_9` | `tsql` rewrites identifiers, leaves subscripts; `postgres`/`ansi` leave `[...]` unchanged |
| Seam | `negative_cases`, `pass_through_cases` | pass through unchanged; no rejection |
| Seam | `wide_lone_surrogate_preserved` | lone surrogate survives both modes |
| Seam | `power_bi_corpus_replay` | every pair/fragment matches; corpus stays ANSI/ODBC |
| Config | `sql_dialect_parse_*` | known values accepted (trim/case-insensitive); unknown → `None` |
| Config | `driver_key_*` | absent/empty → `Tsql`; `postgres`/`ansi` selected; unknown → `InvalidSqlDialect`/`IM001` |
| Config | `config_error_sql_state_im001` | `sql_state()` `"IM001"`; Display/Debug name the value |
| Config | `connection_override_*`, `dsn_override_applies` | explicit beats DSN; DSN applies; empty uses driver default; unknown → `IM001`, no request; unparseable → driver default |
| Wire | `hello_response_supports_raw_sql_bytes_are_pinned` | `[0x88, 0x01, 0x01]`; fields 12/14/15 absent; decode true |
| Wire | `hello_response_absent_field_17_decodes_false` | absent → false; default encodes empty |
| Wire | `field_12_stays_reserved` | `reserved 12;`; `0x60` absent in pinned tests |
| Wire | `sidecar_capabilities_copies_supports_raw_sql` | capability copied; false when host-only/idle-closed |
| Wire | `exhaustive_hello_literals_compile` | all listed literals compile with the field |
| FFI | `dual_path_normalized_default` | normalized text on the wire and from `SQLNativeSql`/`W` |
| FFI | `dual_path_raw_opt_out` | raw text on the wire and from `SQLNativeSql`/`W` |
| FFI | `handshake_negative_absent_selects_normalized` | absent → false → normalized; true → raw |
| FFI | `raw_mode_still_validates_encoding` | `22018` with no request; `SQLNativeSqlW` preserves lone surrogate |
| FFI | `native_sql_both_modes`, `native_sql_w_both_modes` | normalized/raw text; truncation `01004`; null output; `TextLength2Ptr` unchanged |
| FFI | `sql_dialect_connection_override_postgres`, `_ansi`, `_tsql` | profile selected per connection; `SQLNumParams` agrees |
| FFI | `sql_dialect_unknown_override_is_im001_no_request` | `SQL_ERROR`/`IM001`; no `connect` request |
| FFI | `sql_dialect_driver_key_validation` | host-only ENV; connect `IM001` no request; `postgres` profile; absent `tsql` |
| FFI | `sql_dialect_dsn_override` | DSN applies; explicit overrides |
| FFI | `sql_num_params_matches_profile`, `sql_num_params_tsql_subscript_marker` | counts match the profile's preserved constructs |
| FFI | `capability_bit_reported` | false default, true `raw-sql`, false after clear |
| FFI | `mock_and_sample_catalogs_keyed_on_normalized_text` | mock and three-sample catalog tests pass unchanged |
| FFI | `sample_hello_defaults_false` | Rust literal false; C#/Java default false |
| Mock | `mock_raw_sql_advertised` | `ok` false, `raw-sql` true, other false |
| Docs | `sidecar_guide_5b_updated` | §5b states the new contract |

## Replay plan

This task has **no replay plan**: it is a host-local seam plus a capability
bit, not an ODBC entrypoint. There is no `ScenarioDefinition`, no SQL Server
capture, no `REQUIRED_SCENARIOS` or `PENDING_REPLAY` change, and no
`test-data/expected/*` change. Replay/portability classification does not
apply to the unit, proto, and harness tests; every scenario is a host-local
unit test, a proto wire test, or a harness test against the mock sidecar, and
each is expected to pass in the normal test tiers:

- `cargo test -q -p flex-odbc --lib sql_normalize -- --test-threads=1`
- `cargo test -q -p flex-odbc --lib config -- --test-threads=1`
- `cargo test -q -p flex-odbc --lib parameters -- --test-threads=1`
- `cargo test -q -p flex-odbc-proto --test wire -- --test-threads=1`
- `cargo test -q -p flex-odbc-test-harness --test sql_normalization_seam -- --test-threads=1`
- `cargo test -q -p flex-odbc-test-harness --test sql_normalization_passthrough -- --test-threads=1`
- `cargo test -q -p flex-odbc-test-harness --test sidecar_capabilities -- --test-threads=1`
- the mock's own `cargo test -q -p flex-odbc-test-harness --bin flex-odbc-mock-sidecar -- --test-threads=1`
- the Rust, C#, and Java sample test suites (unchanged catalogs).

No scenario is `PENDING_REPLAY`. The `raw-sql` mock mode and the
`SqlDialect` override are exercised by the harness tests above; the three
samples keep advertising `supports_raw_sql: false` and stay on the normalized
path.

## Conflicts and pending

- **ADR 0022 §2 table vs stage 1 scope:** the ADR table lists the shared ODBC
  escape rewrite for `postgres` and `ansi`; this task registers those profiles
  with no rewrites (pass-through) and `bracket_identifiers: false`, and defers
  the shared escape rewrite to `sql-normalization-ansi-profile`. The spec
  follows the task plan; the ADR text is not edited (Status stays `Proposed`).
- **`.claude/rules/wire-protocol.md`:** the SQL-text bullet still says
  normalization is unconditional with no capability negotiation and field 12
  reserved. The lane cannot edit `.claude/`; the operator applies the rule
  draft (field 17 `supports_raw_sql`, default normalized, raw opt-out,
  `SqlDialect` profiles). Recorded as a deferred/operator item.
- **`SQLNumParams` subscript behavior:** the profile-aware scanner changes
  `select ARRAY[?] from t` from 0 to 1 marker under the default `tsql` profile
  (the `[` is a subscript, not a preserved construct). This is the consistency
  ADR 0022 §3 requires; the existing `parameters.rs` tests that assert `[?]`
  is skipped stay valid for `tsql` (`[?]` at start/after space is a bracketed
  identifier), and new tests cover the subscript and non-T-SQL cases.
- **`SQLNativeSql` mode when the channel is idle-closed:** `SQLNativeSql`/
  `SQLNativeSqlW` are host-local and do not reopen the channel; they read
  `env.capabilities().supports_raw_sql`, which is the default false when the
  channel is idle-closed or host-only, so they return normalized text. This
  matches the existing `capabilities()` contract; no test forces an idle close
  for this task.
- **No capture conflict:** the capture corpus stays ANSI/ODBC; no SQL Server
  capture is added or changed.
