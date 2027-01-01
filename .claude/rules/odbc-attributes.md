---
paths:
  - "sdk/src/odbc/descriptor/**"
  - "sdk/src/odbc/descriptor/**/*"
  - "sdk/src/odbc/attributes.rs"
  - "sdk/src/odbc/ffi/statement/attributes.rs"
  - "sdk/src/odbc/ffi/statement/descriptor.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/env.rs"
  - "sdk/abi-tests/tests/statement_attributes.rs"
  - "sdk/abi-tests/tests/statement_descriptor.rs"
  - "docs/test-specs/phase-1/**"
  - "docs/test-specs/phase-1/**/*"
  - "docs/test-specs/phase-3/**"
  - "docs/test-specs/phase-3/**/*"
  - "docs/test-specs/phase-5/**"
  - "docs/test-specs/phase-5/**/*"
  - "docs/test-specs/phase-9/**"
  - "docs/test-specs/phase-9/**/*"
  - "tools/sqlserver-baseline/Scenarios/DescriptorScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/BindScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/EnvironmentScenarios.cs"
---

## ODBC descriptors and attributes

- Descriptors: `SQLAllocHandle(SQL_HANDLE_DESC, dbc, &desc)` allocates an
  explicit connection-scoped descriptor and `SQLFreeHandle(SQL_HANDLE_DESC,
  desc)` frees it; the operations are host-local. Descriptors are connection
  children, so freeing the DBC while descriptors remain is
  `SQL_ERROR`/`HY010`. The four implicit statement descriptors (ARD/APD/IRD/
  IPD) are not registry handles; the IRD is materialized from result columns,
  the ARD holds column-wise `SQLBindCol` bindings, and the APD holds the
  `SQLBindParameter` bindings (C type, SQL type, kind, value/indicator
  pointers, buffer length, `ColumnSize`, and `DecimalDigits`). Descriptor field
  and record access is implemented host-local (ANSI and wide get/set, record
  get/set, `SQLCopyDesc`, and `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC`
  association); statement and connection attributes follow the ADR 0012 split
  (see below).
- `SQLSetStmtAttr` and `SQLGetStmtAttr` answer the attributes the host's own
  machinery needs and forward every other identifier by raw `SQL_ATTR_*` id and
  value to the sidecar as `set_attribute`/`get_attribute`, which owns the
  forwarded validation and read-back (ADR 0012; `sdk/src/odbc/attributes.rs`).
  Host-owned: `SQL_ATTR_MAX_ROWS` is stored and honored (0 is unlimited and a
  positive value caps the rows a result set returns, trimmed across `Page`
  boundaries and reported as `SQL_NO_DATA` once reached);
  `SQL_ATTR_QUERY_TIMEOUT` stores any non-negative value (0 means no deadline)
  and bounds the statement's query requests; `SQL_ATTR_RETRIEVE_DATA` accepts
  `SQL_RD_OFF`/`SQL_RD_ON`; the cursor family follows ADR 0010 decisions 2 and
  13: a static request the sidecar does not support, and a keyset/dynamic
  request, substitute static when the sidecar supports it and forward-only
  otherwise, with `SQL_SUCCESS_WITH_INFO`/`01S02`; `SQL_CONCUR_LOCK` is
  accepted when the sidecar supports both static cursors and positioned
  updates, `SQL_CONCUR_VALUES`/`SQL_CONCUR_ROWVER` substitute
  `SQL_CONCUR_LOCK` with `01S02` under that capability and
  `SQL_CONCUR_READ_ONLY` otherwise, and a substituted cursor or concurrency
  value is restored on cursor close; `SQL_ATTR_CURSOR_SCROLLABLE` accepts
  `SQL_NONSCROLLABLE` and, with static support, `SQL_SCROLLABLE` (else
  `HYC00`); `SQL_ATTR_CURSOR_SENSITIVITY` accepts `SQL_SENSITIVITY_UNSPECIFIED`
  and, with static support, `SQL_SENSITIVITY_INSENSITIVE` (else `HYC00`);
  `SQL_ATTR_KEYSET_SIZE` is host-owned (0 is accepted, a positive value stores
  the request and substitutes the effective 0 with `01S02`, and a negative
  value is `HY024`); `SQL_ATTR_USE_BOOKMARKS` accepts `SQL_UB_OFF`,
  `SQL_UB_ON`/`SQL_UB_FIXED` (both 1, fixed mode), and `SQL_UB_VARIABLE`, with
  a non-OFF value `HYC00` when the sidecar does not advertise
  `supports_bookmarks` and any other value `HY024`;
  `SQL_ATTR_FETCH_BOOKMARK_PTR` stores the address;
  `SQL_ATTR_ROW_BIND_TYPE` accepts `SQL_BIND_BY_COLUMN` or a non-negative row
  size; `SQL_ATTR_ROW_ARRAY_SIZE` (with the `SQL_ROWSET_SIZE` alias) accepts
  `1..=65535` and rejects a larger value with `HY024`, leaving the stored value
  unchanged; the ARD header `SQL_DESC_ARRAY_SIZE` shares the cap (`HY092` on
  `SQLSetDescField`); the row binding offset, row status, and rows-fetched
  pointers are stored in the descriptor headers; `SQL_ATTR_ROW_OPERATION_PTR`
  is stored in the effective ARD header `SQL_DESC_ARRAY_STATUS_PTR` (any
  address including null; shared with ARD `SQLSetDescField`/`SQLGetDescField`;
  never forwarded; read at call time for multirow `SQLSetPos`, ignored by
  `SQLBulkOperations` and `SQL_POSITION`).
  `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` accept an explicitly
  allocated descriptor on the statement's connection (a null handle or the
  statement's own implicit handle reverts to the implicit descriptor; another
  implicit descriptor is `HY017`; a descriptor from another connection is
  `HY024`); setting `SQL_ATTR_IMP_ROW_DESC`/`SQL_ATTR_IMP_PARAM_DESC` is
  `HY017`. `SQL_ATTR_ROW_NUMBER` is read-only (`HY092` on set) and reports the
  positioned row with `SQL_SUCCESS`; with no cursor open, or before the first
  row or past the end, it is `SQL_ERROR`/`24000`. Setting `SQL_ATTR_CONCURRENCY`,
  `SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS`
  while a cursor is open is `24000`, and on a prepared statement is `HY011`,
  both before the value check (only `SQL_ATTR_SIMULATE_CURSOR` is forwarded
  after that gate). Setting `SQL_ATTR_MAX_ROWS` while a cursor is open is
  `SQL_SUCCESS_WITH_INFO`/`01S02`: the open cursor keeps its limit and the new
  value applies to later result sets. `SQL_ATTR_MAX_LENGTH` is host-owned: any
  `SQLULEN` value is stored (default 0, no `01S02`/`HY024`) and caps
  character/binary source bytes before conversion on the first `SQLGetData`
  call per column and every `SQLFetch`/`SQLFetchScroll` bound column, returning
  `SQL_SUCCESS` with the attribute value as the indicator and no `01004`/`01S07`
  (a too-small `BufferLength` still warns `01004` and keeps that indicator).
  `SQL_ATTR_ASYNC_ENABLE` is host-owned at statement and connection scope
  (`SQL_ASYNC_ENABLE_OFF`/`ON` stored, `HY024` otherwise; statement override
  else connection value; effective get at 4 bytes); with an effective ON the
  async-capable wire operations run on a host worker through the single
  per-environment data round-trip slot and return `SQL_STILL_EXECUTING` (2),
  completing through polling the original function (arguments ignored after the
  handle check) or `SQLCompleteAsync`; `SQLCancel`/`SQLCancelHandle` stay out
  of band and complete the worker `HY008`, and other statement/connection calls
  not in the reference allowed list are `HY010` while an operation is in
  flight. The sidecar owns the forwarded policy:
  `SQL_ATTR_NOSCAN` stores off/on, `SQL_ATTR_AUTO_IPD`,
  `SQL_ATTR_METADATA_ID`, `SQL_ATTR_SIMULATE_CURSOR`,
  and the parameter-array/bookmark-pointer group are `HYC00`, an out-of-set
  discrete value is `HY024`, and an unknown identifier is `HY092`. A forward
  rejection is mapped from the reply, a transport failure is `08S01` with the
  sidecar shut down, a missed deadline is `HYT01`, and an unexpected reply is
  `HY000`.
  Integer output uses `SQLULEN`
  for `MAX_ROWS`/`ROW_ARRAY_SIZE`/`ROW_NUMBER` and `SQLUINTEGER` otherwise; a
  null output pointer writes nothing and succeeds. A stale or disconnected
  statement is `SQL_INVALID_HANDLE`.
- `SQLSetConnectAttr` and `SQLGetConnectAttr` keep the host's handle and state
  gates and forward every other identifier by raw id and value to the sidecar
  as `set_attribute`/`get_attribute`, which owns the per-connection policy and
  read-back (ADR 0012); they work before connect and after disconnect except
  where the value is live. The host owns the `SQL_ATTR_CONNECTION_DEAD` report
  (`SQL_CD_FALSE` while open, `SQL_CD_TRUE` after disconnect; `HY092` on set),
  the pending-result `24000`, the post-connect `SQL_ATTR_PACKET_SIZE` `HY011`,
  and the `SQL_ATTR_CURRENT_CATALOG` character ABI:
  a null pointer is `HY009`, a negative `BufferLength` is `HY090`, a set while
  a result set is pending is `24000`, a read before it was set is
  `SQL_NO_DATA`, truncation is `SQL_SUCCESS_WITH_INFO`/`01004`, and
  `StringLengthPtr` gets the untruncated byte count. `SQL_ATTR_ASYNC_ENABLE` is
  host-owned at connection scope (`SQL_ASYNC_ENABLE_OFF`/`ON` stored, `HY024`
  otherwise, default OFF, 4-byte `SQLUINTEGER` get, works before connect and
  after disconnect, no frame) and is the default for statements with no
  statement-level override. The sidecar owns the
  forwarded policy (access mode, timeouts, quiet mode, packet size,
  autocommit, transaction isolation, disconnect behavior,
  automatic IPD, `SQL_ATTR_METADATA_ID`, and the Driver Manager attributes —
  `HYC00`/`HY024`/`HY092`); a failed forward leaves the host unchanged, and
  only a successful `SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT` set
  updates the deadline mirror the host's own requests use.
  `SQL_AUTOCOMMIT_OFF` is refused locally with `HYC00` when the effective
  session has a sidecar that did not advertise `supports_transactions` (bit
  23), and a host-only config-failed DBC skips that gate and keeps its existing
  `08S01`; a successful forwarded set updates the tri-state autocommit mirror
  (`On`/`Off`/`Unknown`, default `On`), a rejection leaves it unchanged, and a
  timeout/cancel/transport/malformed outcome sets it `Unknown` (ADR 0036).
  A forward rejection is mapped from the reply, a transport failure is `08S01`
  with the sidecar shut down, a missed deadline is `HYT01`, and an unexpected
  reply is `HY000`; an illegal value is `HY024`, and a null handle is
  `SQL_INVALID_HANDLE`. The wide forms share this policy: only
  `SQL_ATTR_CURRENT_CATALOG` is character-valued, and its Set `StringLength` and
  Get `BufferLength`/`StringLengthPtr` are **byte** counts (reference), so a Get
  `BufferLength` must be even (negative or odd is `HY090`) and an odd
  non-`SQL_NTS` Set length is `HY090` (a documented reference gap).
  `SQLSetStmtAttrW`/`SQLGetStmtAttrW` are behaviorally ANSI because no accepted
  statement attribute is character-valued.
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
