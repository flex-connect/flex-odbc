---
paths:
  - "sdk/src/odbc/parameters.rs"
  - "sdk/src/odbc/sql_normalize/**"
  - "sdk/src/odbc/sql_normalize/**/*"
  - "sdk/src/odbc/ffi/statement/**"
  - "sdk/src/odbc/ffi/statement/**/*"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/env.rs"
  - "sdk/abi-tests/tests/statement_execution.rs"
  - "docs/test-specs/**"
  - "docs/test-specs/**/*"
  - "tools/sqlserver-baseline/**"
  - "tools/sqlserver-baseline/**/*"
---

## ODBC parameters, native SQL, and environment

- `SQLNumParams` is host-local and sends nothing to the sidecar. It is
  `SQL_ERROR`/`HY010` before a successful prepare; afterwards it reports the
  number of `?` markers in the prepared text, counted by
  `sdk/src/odbc/parameters.rs` with string literals, quoted and bracketed
  identifiers, and `--`/`/* */` comments skipped (an unterminated construct
  swallows the rest of the text). Bindings do not change the reported count. A
  null `ParameterCountPtr` is guarded. The wide entrypoint does not
  exist (no wide form is needed for this function).
- `SQLDescribeParam` is sidecar-backed. It is `SQL_ERROR`/`HY010` before a
  successful prepare (a directly executed statement is also `HY010`; describing
  after `SQLExecDirect` is deferred) and `07009` for a parameter number below 1,
  both checked
  before any request. It sends `DescribeParamRequest { connection_id,
  statement_id, parameter_number }`; the sidecar parses the prepared statement's
  markers and answers with one `ParameterMetadata` record or a failure. A
  successful reply reports the record's `data_type`, `column_size`,
  `decimal_digits`, and `nullable`; a failure is mapped from the reply's
  SQLSTATE (for example `07009` for a number past the markers, `08003`, or
  `HY010`), an empty or missing record is `HY000`, a malformed record (unknown
  SQL type, negative decimal digits, unrepresentable size, or an invalid
  nullability) is `HY000`, an unexpected response is `HY000`, and a transport
  failure is `08S01` with the sidecar shut down. Null output pointers are
  guarded. The mock and the three CSV samples parse the markers and report one
  `VARCHAR(10 * n)` nullable record each, so the SDK, ABI, and
  cross-implementation tiers all exercise the channel. The wide entrypoint does
  not exist (no wide form is needed for this function).
- `SQLNativeSql` and `SQLNativeSqlW` are host-local: they return the normalized
  ANSI text the host would put on the wire (ADR 0017 §2, §7), not the input
  unchanged. Validation order: handle (`SQL_INVALID_HANDLE`), open connection
  (`08003`), then arguments (null input `HY009`, negative `TextLength1` other
  than `SQL_NTS` `HY090`, negative `BufferLength` only with a non-null
  `OutStatementText` `HY090`). `SQL_NTS` uses the NUL-terminated length and an
  explicit non-negative `TextLength1` selects that prefix. ANSI input is
  decoded strictly from the active code page (`MB_ERR_INVALID_CHARS`); invalid
  input is `SQL_ERROR`/`22018` and writes neither `OutStatementText` nor
  `TextLength2Ptr`; the normalized text is re-encoded to the active code page.
  `SQLNativeSqlW` normalizes the `SQLWCHAR` units directly and preserves lone
  surrogates. A null `OutStatementText` writes no text and succeeds; otherwise
  at most `BufferLength - 1` bytes (ANSI) or units (wide) plus a NUL are
  copied, `TextLength2Ptr` is the untruncated byte/unit count (reported even
  for a null output or zero `BufferLength`), and a buffer too small for the
  text plus terminator warns `01004`. The wide form truncates at a unit
  boundary and can split a surrogate pair.
- `SQLEndTran` is the autocommit-only no-op: a connected DBC returns
  `SQL_SUCCESS` for `SQL_COMMIT` or `SQL_ROLLBACK`, and an ENV always returns
  `SQL_SUCCESS` for a valid completion type. An unconnected or disconnected DBC
  is `SQL_ERROR`/`08003`; a bad `CompletionType` is `SQL_ERROR`/`HY012`; a valid
  handle of any other type is `SQL_ERROR`/`HY092`; a null, freed, or
  `HandleType`-mismatched token is `SQL_INVALID_HANDLE`. Cursor and prepared
  state are preserved, and the call sends nothing to the sidecar.
- `SQLSetEnvAttr` / `SQLGetEnvAttr` are host-local. `SQLSetEnvAttr` returns
  `SQL_ERROR`/`HY010` on the environment handle while any live statement under
  any connection of the environment is in the streamed-output phase
  (`SQL_PARAM_DATA_AVAILABLE`) or in `SQL_NEED_DATA`; the gate runs after
  handle validation and diagnostic clear, before attribute/value validation
  and any request or state change, and applies to every attribute id
  (`SQL_ATTR_ODBC_VERSION`, `SQL_ATTR_OUTPUT_NTS`, `SQL_ATTR_CP_MATCH`,
  unknown); `SQLGetEnvAttr` stays allowed, and behavior returns after the
  phase ends. `SQL_ATTR_ODBC_VERSION`
  (`SQL_OV_ODBC2`/`SQL_OV_ODBC3`) is set before connections are allocated (a
  later set is `HY010`; an unknown version is `HY024`), and the getter
  defaults to `SQL_OV_ODBC3`. `SQL_ATTR_OUTPUT_NTS` accepts `SQL_TRUE` at any
  time with no request or stored state, `SQL_FALSE` is `HYC00`, and any other
  value is `HY024`; the getter always reports the fixed `SQL_TRUE`.
  `SQL_ATTR_CP_MATCH` is `HYC00` on both the getter and the setter
  (Driver-Manager-owned; the id is matched before the value and stores no
  state). Any
  other attribute id is `HY092`. Integer output ignores `BufferLength` and
  `StringLengthPtr`, and a null `ValuePtr` succeeds.
