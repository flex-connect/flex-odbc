# ODBC support matrix

flex-odbc targets **ODBC 3.5** conformance (the Microsoft ODBC 3.5
Programmer's Reference). The host DLL exports 96 entrypoints; a sidecar
supplies the database-specific work over the configured transport. This page
groups the entrypoints by use case and records what is supported, partial, or
not supported. The per-function SQLSTATE rules and test of record are in
[`conformance-matrix.md`](conformance-matrix.md); the export list
itself is
[`sdk/abi-tests/exported-symbols.txt`](../../sdk/abi-tests/exported-symbols.txt).
The wire contract behind these calls — `Result`/`Column` metadata and
`Page`/`Row`/`Cell` batches — is defined in `proto/*.proto` and described in
[`DEVELOPMENT.md`](../../DEVELOPMENT.md).

## Legend

- **Supported** — implemented and covered by ABI, SDK conformance, replay, or
  sample tests.
- **Partial** — implemented with a documented limit: a subset of arguments or
  types, advisory semantics, or a state that is deferred to a later phase.
- **Not supported** — not exported, or rejected with `HYC00`/`IM001`.

## Environment and connection lifecycle

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLAllocHandle` | Supported | `SQL_HANDLE_ENV` opens the gRPC channel and runs the handshake; DBC, STMT, and DESC are children. A configuration failure returns a host-only ENV whose stored failure surfaces at connect. |
| `SQLFreeHandle` | Supported | ENV sends `free_env` when the channel is open and closes it (an idle-closed ENV sends nothing and frees cleanly); STMT sends the notification-only `free_stmt` and records a failed notice as `08S01` on the environment; a statement in `SQL_NEED_DATA` is `HY010` and the handle stays valid; freeing a parent with live children is `HY010`; a stale token is `SQL_INVALID_HANDLE`. |
| `SQLAllocEnv`, `SQLAllocConnect` | Supported | ODBC 2.x wrappers mapped to `SQLAllocHandle`. |
| `SQLFreeEnv`, `SQLFreeConnect` | Supported | ODBC 2.x wrappers mapped to `SQLFreeHandle`. |
| `SQLSetEnvAttr` | Supported | While any live statement under any connection of the environment is in the streamed-output phase (`SQL_PARAM_DATA_AVAILABLE`) or in `SQL_NEED_DATA`, `SQLSetEnvAttr` returns `HY010` for every attribute id before attribute/value validation or any request; `SQLGetEnvAttr` stays allowed. `SQL_ATTR_ODBC_VERSION` (`SQL_OV_ODBC2`/`SQL_OV_ODBC3`) is set before connections are allocated. `SQL_ATTR_OUTPUT_NTS` accepts `SQL_TRUE` host-locally (no request, no stored state, allowed at any time), `SQL_FALSE` is `HYC00`, and any other value is `HY024`. `SQL_ATTR_CP_MATCH` is `HYC00` (valid ODBC 3.0 attribute implemented by the Driver Manager, no request or stored state); any other attribute is `HY092`. |
| `SQLGetEnvAttr` | Supported | Host-local. Reads `SQL_ATTR_ODBC_VERSION` (default `SQL_OV_ODBC3`) and the fixed `SQL_ATTR_OUTPUT_NTS` = `SQL_TRUE`; `SQL_ATTR_CP_MATCH` is `HYC00`, matching the setter, and other attributes are `HY092`. Integer output ignores `BufferLength` and `StringLengthPtr`; a null `ValuePtr` succeeds. |

## Connect and diagnostics

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLConnect`, `SQLConnectW` | Supported | Empty DSN is `IM002`; a registered `DSN` is resolved from HKCU then HKLM ODBC.INI and explicit `UID`/`PWD` values win. |
| `SQLDriverConnect`, `SQLDriverConnectW` | Supported | Full connection string, DSN merge, `OutConnectionString` echo, and prompting. `COMPLETE`/`COMPLETE_REQUIRED` prompt when required schema values or a missing password are needed, when a configured schema declares a user property keyed `UID` and the forwarded merged string has `PWD` without `UID` (the password is prefilled masked and `editable_keys = [schema_user_key, "PWD"]`), or once on a `28000` retry; other inference errors stay non-prompt `IM001`. The Driver Manager tier runs in the CI `abi-test` job (`scripts/test-dm.ps1`), and the `E2E tests` job replays the Power BI fixture over the DM. |
| `SQLBrowseConnect`, `SQLBrowseConnectW` | Supported | Capability-gated iterative browse sequence over `browse_connect` (`HelloResponse.supports_browse_connect`); exported and reported supported regardless of the capability, and without it returns `HYC00` with no browse-side request. The first call validates and merges the DSN/explicit string, binds a sidecar connection, and sends `browse_connect`; continuations reuse the binding; other connect entrypoints are `HY010` during a sequence and `SQLDisconnect` terminates it with `SQL_SUCCESS`. `complete = false` returns `SQL_NEED_DATA`, `complete = true` connects, failure maps diagnostics and frees the binding, and the shared ANSI/wide output and truncation rules apply (the wide form counts `SQLWCHAR` units and truncates pair-safely). Reference-derived; no full browse capture exists. |
| `SQLDisconnect` | Supported | Closes the connection and invalidates its statements and explicit descriptors; the session stays up. A statement in `SQL_NEED_DATA` is `HY010` before any request. When the autocommit mirror is ON the notification path never decides host state: a sent or failed notice tears down locally (`01002` on failure). When the mirror is OFF or Unknown the observing connection-scoped path is used: an incomplete transaction's `25000` keeps the connection open, and other sidecar failures tear down with `01002`. A `SQL_ATTR_CONNECTION_TIMEOUT` expiry posts `HYT01` and leaves the connection active: the DBC stays connected and its statements and explicit descriptors survive so the application can retry. |
| `SQLEndTran` | Partial | The host checks the sidecar's `SQL_TXN_CAPABLE` (ADR 0036). With autocommit ON, `SQL_TC_NONE`, or an unconnected/mirror-ON DBC it is a host-local no-op with no request; with manual commit and capability `1`–`4` it forwards `end_tran` for `SQL_COMMIT`/`SQL_ROLLBACK` (a transport failure posts `08007`). ENV scope fans out per connected connection, skips mirror-ON/`SQL_TC_NONE` connections, and records the first failure; `HY010` for `SQL_NEED_DATA`, `HYT01` on timeout, `HY008` on cancel, and `08007` on transport failure. |
| `SQLGetDiagRec`, `SQLGetDiagRecW` | Supported | Per-handle records starting at 1; `SQL_NO_DATA` past the end; truncation is `SQL_SUCCESS_WITH_INFO`. |
| `SQLGetDiagField`, `SQLGetDiagFieldW` | Supported | `NUMBER`, `RETURNCODE`, `SQLSTATE`, `NATIVE`, `MESSAGE_TEXT`, `CLASS_ORIGIN` (a reply-supplied value, else derived per ADR 0035 from the SQLSTATE class: `ODBC 3.0` for class `IM` only, `ISO 9075` for every other class including `HY`/`HYTxx`), `COLUMN_NUMBER` and `ROW_NUMBER` (the record's value, else `SQL_NO_COLUMN_NUMBER`/`SQL_NO_ROW_NUMBER` `-1`), and the `SQL_DIAG_CURSOR_ROW_COUNT` header field (a static cursor's exact effective count; `-1` for a forward-only cursor, before execute, and after close). The wide form's `BufferLength`/`StringLengthPtr` count bytes. |

## Data-source authentication

The family is inferred from the completed connection string; there is no
`Authentication`/`AuthType` selector (ADR 0009, ADR 0011). The highest
precedence family whose keys are present wins, and a selected family with a
missing, invalid, or contradictory key is `IM001` (it never falls through to a
weaker family). The connection string is forwarded redacted (ADR 0009 decision
9) and never logged; secrets are held behind `Secret`, named in diagnostics but
never echoed, and redacted in `OutConnectionString`.

| Family | Keys | Status | Notes |
|---|---|---|---|
| Integrated | `Trusted_Connection`, `Integrated Security` | Supported | Highest precedence. Truthy `yes`/`true`/`sspi`/`1` (case-insensitive, trimmed); the two keys must agree. The host sends `IntegratedAuth { allow_ui }` and the sidecar owns the SSPI exchange and the identity; the host never sees a token. `allow_ui` is `false` for `SQLConnect`/`SQLDriverConnect` `SQL_DRIVER_NOPROMPT` and `true` for the prompting modes; a cancelled prompt is `SQL_NO_DATA`, an insufficient ambient identity or rejected identity is `28000` (ADR 0011). |
| Certificate | `CertificateStore`, `CertificateThumbprint`, `CertificateFile`, `CertificateKeyFile`, `CertificatePassword` | Supported | Second precedence. Exactly one of `CertificateThumbprint` (SHA-1, 40 hex digits ignoring spaces, `CurrentUser`/`LocalMachine` store) or `CertificateFile` (absolute sidecar-local PKCS#12 or PEM chain, optional absolute `CertificateKeyFile` and secret `CertificatePassword`). The host validates grammar only and sends the reference; the sidecar loads the store entry or file and performs the TLS client handshake, so the private key never crosses the wire. Integrated plus a certificate key is `IM001`; an incomplete or contradictory selector is `IM001` and never falls through. The sidecar's load failure is `IM001`, a handshake rejection `08001`, and a rejected principal `28000`. |
| OAuth2 | any `OAuth2*` key | Supported | ADR 0009: interactive, device, and client-credentials flows, discovery, PKCE, refresh, and the protected token cache. |
| API key | `ApiKey`, `ApiKeyName` | Supported | The sidecar owns header/query placement. |
| Bearer | `AccessToken` | Supported | |
| Basic | `UID` and `PWD` | Supported | `PWD` without `UID` is `IM001`. Requires `supports_auth_material`; without it the connect is `IM001` before `auth_config` or `connect`. |
| UID-only | `UID` without `PWD` | Supported | Carries no secret; sends `UidOnlyAuth` when `supports_auth_material` is advertised, otherwise the sidecar may read `UID` from the redacted string. |
| Anonymous | no credential key | Supported | Carries no credential. |

Structured authentication is mandatory (owner decision 2026-12-24): the host
sends `ConnectRequest.auth` or `BrowseConnectRequest.auth` only when the
sidecar advertises `supports_auth_material`, and a sidecar without it is
`IM001` before `auth_config`, `connect`, or `browse_connect` for Basic
(`UID`/`PWD`), bearer, API key, OAuth2, integrated, and certificate.
`IntegratedAuth` also requires `supports_integrated_auth` while
`CertificateAuth` also requires `supports_certificate_auth`; a missing bit is
`IM001` (ADR 0011 decision 4). `SQLBrowseConnect` uses the same inference and
gates as connect, with `allow_ui = true` for integrated and OAuth2 built only
from a literal `OAuth2AccessToken` with no `auth_config` exchange.
`OAuth2ClientSecret`, `OAuth2RefreshToken`, `OAuth2AccessToken`,
`CertificatePassword`, `PWD`, `ApiKey`, and `AccessToken` never cross the
wire in any connection string (`auth_config`, `connect`, or `browse_connect`);
the browse residual `DEF-2026-12-24-browse-connect-pwd-residual` is closed.

## Execute, fetch, and data retrieval

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLExecDirect`, `SQLExecDirectW` | Supported | Validates the text, snapshots the APD bindings, and installs the `Result` and first `Page`. |
| `SQLExecute` | Supported | Re-runs a successful prepare with the current APD bindings; the statement stays re-executable after its cursor closes. |
| `SQLFetch` | Supported | `SQLFetchScroll(SQL_FETCH_NEXT)` for an open cursor; forward-only paging over the buffered `Page`, and absolute-position paging over a static snapshot. Writes column-wise, row-wise, and array bindings. Forward-only is the default cursor type; a static/insensitive cursor is available when the sidecar advertises `supports_static_cursor`. `SQL_GD_BLOCK` is advertised; a forward-only block rowset keeps `SQLGetData` `HY109`, while a scrollable block rowset reads the positioned row. |
| `SQLFetchScroll` | Supported | Positions and fetches a rowset with `NEXT`, `PRIOR`, `FIRST`, `LAST`, `ABSOLUTE`, and `RELATIVE`; forward-only and non-scrollable cursors reject every non-NEXT orientation with `HY106`. Resolves the reference's positioning rules in the host and requests an absolute page from the sidecar's static snapshot, writes the row status and rows-fetched arrays, and reports `01S06` when a rowset overlaps the start. `SQL_FETCH_BOOKMARK` on a static cursor with `SQL_ATTR_USE_BOOKMARKS` on starts the rowset at the bookmark read from `SQL_ATTR_FETCH_BOOKMARK_PTR` plus the call's offset; a null pointer, a zero bookmark, or one outside the snapshot is `HY111`, while bookmarks off or a forward-only/non-scrollable cursor is `HY106`. `SQL_FETCH_RESUME` and an undefined orientation are `HY106`; an executed statement with no result set is `24000`. |
| `SQLSetPos` | Supported | `SQL_POSITION` (host-local), `SQL_REFRESH`, `SQL_UPDATE`, and `SQL_DELETE` over an open static snapshot, capability-gated on `supports_set_pos` (ADR 0010 decision 13); `SQL_ADD` is the alias for the bulk-add path (ADR 0040). `RowNumber` 0 addresses the whole rowset for `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` when the sidecar advertises `supports_bulk_operations` and a positioned static rowset exists, honoring `SQL_ATTR_ROW_OPERATION_PTR` (`SQL_ROW_IGNORE` skips a row); `SQL_ADD` uses the 1-based element convention (`n = rowset_size + 1` is the extra element) and writes bookmarks like `SQLBulkOperations(SQL_ADD)`. After any wire-reaching bulk call, positioned `SQLSetPos` returns `HY109` until a fetch, cursor close, execute, or prepare clears the undefined position. `SQL_CONCUR_LOCK` is accepted with the capability; `SQL_UPDATE`/`SQL_DELETE` at `SQL_CONCUR_READ_ONLY` is `HY092`. Validation: not executed `HY010`; before-start/after-end `24000`; forward-only `HY109`; `RowNumber` 0 with `SQL_POSITION` `HY109`; `RowNumber` past the rowset `HY107`; deleted/not-fetched target `HY109`; `SQL_LOCK_EXCLUSIVE`/`SQL_LOCK_UNLOCK`, and a capability-less sidecar `HYC00`; invalid operation/lock `HY092`; `SQL_UPDATE` value rules (`SQL_NULL_DATA` null, `SQL_COLUMN_IGNORE` omitted, a data-at-execution indicator enters the column data-at-execution flow: `SQL_NEED_DATA`, row-major `SQLParamData` cell addresses, `SQLPutData` chunking, and `SQLCancel` ends it, ADR 0040 decision 8, `SQL_NTS` NUL-terminated on `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY`, any other negative length `HY090`, a null data pointer with length 0 `HY009` and with any other non-NULL/non-ignore/non-data-at-execution length `HY090`; `SQL_COLUMN_IGNORE` is `-6` per `sqlext.h`, corrected from the phase-9 `-3`); no updatable column `21S02`. Optimistic concurrency stays deferred. |
| `SQLBulkOperations` | Supported | ANSI only (the reference defines no wide form). `SQL_ADD`, `SQL_UPDATE_BY_BOOKMARK`, `SQL_DELETE_BY_BOOKMARK`, and `SQL_FETCH_BY_BOOKMARK` over an open static snapshot, effective when the sidecar advertises `supports_bulk_operations` with `supports_static_cursor` (writes also need `supports_set_pos`; by-bookmark operations also need `supports_bookmarks`). The host reads the ARD bindings per rowset element, applies the per-row value rules (`SQL_NULL_DATA` null, `SQL_COLUMN_IGNORE` omitted, a data-at-execution indicator enters the column data-at-execution flow: `SQL_NEED_DATA`, row-major `SQLParamData` cell addresses, `SQLPutData` chunking, and `SQLCancel` ends it, ADR 0040 decision 8, `SQL_NTS` NUL-terminated on `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY`, any other negative length `HY090`, a null data pointer on a non-NULL/non-ignore column `HY009`; `SQL_COLUMN_IGNORE` is `-6` per `sqlext.h`, corrected from the phase-9 `-3`), builds one budgeted `BulkRequest`, posts per-row diagnostics, writes row status (`SQL_ROW_ADDED`/`UPDATED`/`DELETED`/`SUCCESS`/`SUCCESS_WITH_INFO`/`ERROR`), rows-fetched, and variable-mode bookmarks for inserted rows, and returns `SQL_SUCCESS_WITH_INFO` for row warnings or partial failures and `SQL_ERROR` when every row fails. It sets the cursor to position-undefined (`SQLSetPos` returns `HY109`) after a wire-reaching call. |
| `SQLExtendedFetch` | Supported | The ODBC 2.x rowset entrypoint shares the `SQLFetchScroll` positioning engine. `SQL_ROWSET_SIZE` and `SQL_ATTR_ROW_ARRAY_SIZE` both set the rowset size; the call's `RowCountPtr` and `RowStatusArray` replace the 3.x statement attributes, which are left untouched. A per-row warning is `SQL_ROW_SUCCESS` and an all-error rowset is `SQL_SUCCESS_WITH_INFO`; each warning or failed row opens its diagnostic group with `01S01`. `SQL_ATTR_ROW_BIND_OFFSET_PTR` is ignored. `SQL_FETCH_BOOKMARK` takes `FetchOffset` itself as the 4-byte fixed bookmark and ignores `SQL_ATTR_FETCH_BOOKMARK_PTR`; a zero or out-of-range bookmark is `HY111`. Mixing with `SQLFetch`/`SQLFetchScroll` on one cursor is `HY010`. |
| `SQLBindCol` | Supported | Host-local ARD binding written by `SQLFetch` with the full SQL-to-C conversion matrix; a null target unbinds. The ODBC 2.x numeric C identifiers `SQL_C_LONG`/`SHORT`/`TINYINT` (4/5/-6) are accepted and normalized to the signed 3.x layouts while the descriptor keeps the application's value; a separate `SQL_DESC_INDICATOR_PTR`/`SQL_DESC_OCTET_LENGTH_PTR` pair splits the NULL report from the converted length. Column 0 binds the bookmark column when `SQL_ATTR_USE_BOOKMARKS` is on: `SQL_C_VARBOOKMARK` (`SQL_C_BINARY`) in VARIABLE mode and `SQL_C_BOOKMARK` (`SQL_C_ULONG`) in FIXED mode; a mismatched target is `07006`, a VARIABLE buffer other than 8 bytes is `HY090`, bookmarks off is `07009`, and the fetch writes the bookmark at the mode's width (a forward-only row has none: `SQL_NULL_DATA`). |
| `SQLGetData` | Supported | The full SQL-to-C target matrix: `SQL_C_DEFAULT`, `SQL_C_CHAR`/`SQL_C_WCHAR`, the integer family including the ODBC 2.x `SQL_C_LONG`/`SHORT`/`TINYINT` (normalized to the signed 3.x layouts), float/double, bit, date/time/timestamp, `SQL_C_NUMERIC`/`SQL_NUMERIC_STRUCT`, `SQL_C_BINARY`, `SQL_C_GUID`/`SQLGUID`, every `SQL_C_INTERVAL_*`/`SQL_INTERVAL_STRUCT`, character-to-numeric/temporal parsing, and binary/GUID-to-character rendering. `SQL_ARD_TYPE` resolves the column's ARD `SQL_DESC_CONCISE_TYPE` (missing or zero is `HY003`); `SQL_APD_TYPE` resolves the APD parameter binding's `SQL_DESC_CONCISE_TYPE` during a streamed-output phase and is `HY003` outside it. Character and binary part reads continue, fixed targets are consumed after one read. Column 0 reads the positioned row's bookmark in the mode's C target (bookmarks off `07009`, a non-bookmark target `HY003`). During a streamed-output phase, `ColumnNumber` names the parameter in ascending `SQLParamData` order: before the token is `HY010`, a wrong ordinal is `07009`, a consumed parameter is `SQL_NO_DATA`, and a null target is `HY009`; a NULL cell reports `SQL_NULL_DATA`. |
| `SQLMoreResults` | Supported | Steps through a multi-statement batch: `SQL_SUCCESS` positions on the next result set or row-count-only DML result, `SQL_NO_DATA` when none remain. The sidecar keeps the remaining sets from one execute; a host-local `SQL_NO_DATA` (no request) is returned for a never-executed, prepared-but-not-executed, or cursor-closed statement. Advancing discards the current set even with unfetched rows; the reply installs the next set's `Result`/first `Page` and IRD or its affected-row count. When an execute returned `SQL_PARAM_DATA_AVAILABLE` after a batch, `SQLMoreResults` reports the streamed phase and then returns `SQL_NO_DATA` at the end; a pending streamed phase becomes active after the batch drains; during an active streamed phase it advances parameter-array sets host-locally and discards the outputs at the end. `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)` discard every remaining set. `SQLRowCount` after a zero-row intermediate searched DML reports the reference's `SQL_NO_DATA` (the captured `SQL_SUCCESS`/0 is a documented deviation). |
| `SQLRowCount` | Supported | A searched UPDATE/INSERT/DELETE caches its affected-row count (`0` after a `SQL_NO_DATA` zero-row DML); a DML whose count the backend suppresses (`SET NOCOUNT ON`) reports `-1` for both direct and prepared execution through `OperationResponse.affected_rows_unavailable`; `-1` for a non-empty SELECT and a direct non-query, `0` for an empty initial page and a prepared non-query. |
| `SQLFreeStmt` | Supported | `SQL_CLOSE`, `SQL_UNBIND`, `SQL_RESET_PARAMS`, and `SQL_DROP`; `SQL_CLOSE` with an open cursor sends `free_cursor` and releases the sidecar cursor state, and `SQL_DROP` frees the handle. |
| `SQLCloseCursor` | Supported | An open cursor sends `free_cursor` to release the sidecar cursor state; no open cursor is `24000`; closing an executed prepared statement restores its prepared IRD. |

## Prepared statements and parameters

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLPrepare`, `SQLPrepareW` | Supported | Installs the IRD and keeps the ARD; an open cursor is `24000`; server-side validation is deferred to `SQLExecute`. |
| `SQLBindParameter` | Supported | Input, input/output, and output parameters. The ODBC 3.8 streamed kinds (`SQL_PARAM_INPUT_OUTPUT_STREAM` 8 and `SQL_PARAM_OUTPUT_STREAM` 16) map to wire `input_output_type` 2 and 4; kind 16 sends no input value and ignores the indicator, and a kind-16 binding with both pointers null discards the output. A kind-8 binding's indicator must be `SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`, `SQL_DATA_AT_EXEC`, or `SQL_LEN_DATA_AT_EXEC(len)` (else `07007` at execute before any request); a data-at-execution marker enters the `SQL_NEED_DATA` path and the final data-at-execution `SQLParamData` returns the execute code. Streamed kinds are output-capable: a sidecar that does not advertise `supports_output_parameters` answers `HYC00` before any request, after the kind-8 `07007` check. A reply carrying pending streamed outputs installs the streamed-output phase: execute returns `SQL_PARAM_DATA_AVAILABLE` (101) when it has no result set and no warning, otherwise `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`, with the output parameters in ascending parameter order (an explicit NULL cell is available; an absent record is skipped). Bound output/output-input write-back for kinds 2/4 is deferred to the final streamed `SQLParamData` when a streamed-kind binding is present and unchanged at execute; without streamed kinds it is written immediately; nothing is written on failure, cancel, close, drop, or discard. With a parameter array (`SQL_DESC_ARRAY_SIZE` above 1), each set's streamed outputs form its own phase advanced by `SQLMoreResults` and deferred bound outputs are written per set. `SQL_APD_TYPE` resolves the APD record's `SQL_DESC_CONCISE_TYPE` as the `ValueType` (missing or zero is `HY003`). Execution snapshots the APD and writes outputs through the `SQLGetData` conversion matrix. The input conversion matrix implements every C-to-SQL pair the reference defines except `SQL_C_NUMERIC`, `SQL_C_GUID`, the interval types, character-to-binary, and `SQL_C_DEFAULT`, which are `HYC00`; an undefined pair is `07006`. |
| `SQLParamData`, `SQLPutData` | Supported | ANSI only (the reference defines no wide form). A bound input parameter with `SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC` makes `SQLExecDirect`/`SQLExecute` return `SQL_NEED_DATA` with no request; a targeted bound column with the same indicator makes `SQLBulkOperations` (`SQL_ADD`, `SQL_UPDATE_BY_BOOKMARK`) and `SQLSetPos` (`SQL_UPDATE` single-row and multirow, and the `SQL_ADD` alias) return `SQL_NEED_DATA` with no request and no status/buffer/cursor change (ADR 0040 decision 8). `SQLParamData` reports the bound `ParameterValuePtr` token in ascending parameter order, or each cell's bound `TargetValuePtr` address row-major over targeted rows then ascending bound column for the column flow, and the call after the last value assembles the chunks host-side and executes the statement or bulk/setpos operation once. Character C data may be chunked; a fixed-width C value is one chunk (`HY019`), `SQL_NULL_DATA` supplies NULL (`HY020` for data after it), `SQL_DEFAULT_PARAM` is `07S01`, an invalid length is `HY090`, and a null `DataPtr` with a non-zero length is `HY009`. During a streamed-output phase, `SQLParamData` reports each streamed parameter's bound `ParameterValuePtr` token (`SQL_PARAM_DATA_AVAILABLE`), discards an unread parameter's read state on the next token, and the call after the last parameter completes the phase (`SQL_SUCCESS` or `SQL_SUCCESS_WITH_INFO`, writing deferred bound outputs); a null `ValuePtrPtr` is `HY009`, and a second `SQLParamData` without an intervening token advance is `HY010`. While a statement is in `SQL_NEED_DATA`, every other statement, catalog, and descriptor entrypoint, `SQLSetConnectAttr`/`SQLSetConnectAttrW`, `SQLSetEnvAttr`, `SQLDisconnect`, and `SQLFreeHandle(SQL_HANDLE_STMT)` are `HY010`. While a streamed-output phase is active, every function outside the reference's allowed list is `HY010` before any request; `SQLGetData` remains the parameter reader, `SQLCancel`/`SQLCancelHandle` end the phase with `SQL_SUCCESS` and no request, and `SQLCloseCursor`, `SQLFreeStmt` (`SQL_CLOSE`/`SQL_DROP`/`SQL_UNBIND`), `SQLFreeHandle(SQL_HANDLE_STMT)`, and `SQLDisconnect` are allowed and discard pending outputs (closing/freeing/disconnecting writes no bound buffers). |
| `SQLNumParams` | Supported | Counts `?` markers in the prepared text, skipping literals, delimited identifiers, and comments. |
| `SQLDescribeParam` | Supported | Sidecar-backed; `HY010` before a successful prepare or direct execute; a live direct-execute cursor is describable, and closing it or a failed execute returns to `HY010`. |

## Column metadata

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLNumResultCols` | Supported | Host-local IRD count; `HY010` when neither prepared nor executed; the prepared IRD is restored when an executed cursor closes. A failed execute installs neither the rejected result set nor its IRD, so a prepared statement keeps its prepare-time count. |
| `SQLDescribeCol`, `SQLDescribeColW` | Supported | Name, concise type, size, decimal digits, and nullability from the IRD; `07005` for a non-query and `07009` for a bad column. |
| `SQLColAttribute`, `SQLColAttributeW` | Supported | Numeric and character descriptor fields, including the `SQL_COLUMN_*` aliases and derived `TYPE_NAME`/`DISPLAY_SIZE`/`OCTET_LENGTH`. |

## Catalog functions and driver information

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLGetInfo`, `SQLGetInfoW` | Partial | Driver identity, concurrency limit, and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN`, `SQL_GD_ANY_ORDER`, `SQL_GD_BLOCK`, and `SQL_GD_OUTPUT_PARAMS`, value 23) are host-local; the cursor surface (`SQL_SCROLL_OPTIONS`, `SQL_SCROLL_CONCURRENCY`, `SQL_FETCH_DIRECTION`, `SQL_STATIC_SENSITIVITY`, `SQL_ROW_UPDATES`, the cursor-attribute bitmasks including `SQL_CA2_CRC_EXACT` on the static pair, `SQL_CA1_BOOKMARK` when the sidecar also advertises bookmarks, and the bulk `SQL_CA1_BULK_*` bits when the sidecar advertises `supports_bulk_operations`, `SQL_FD_FETCH_BOOKMARK` in `SQL_FETCH_DIRECTION`, `SQL_BOOKMARK_PERSISTENCE` (0), and the commit/rollback behaviors) is gated by the connected sidecar's static-cursor capability; `SQL_DBMS_NAME`/`SQL_DBMS_VER` come from the sidecar. The capability group (`SQL_GROUP_BY`, the max-column and max-name limits, `SQL_OJ_CAPABILITIES`, `SQL_COLUMN_ALIAS`, `SQL_IDENTIFIER_QUOTE_CHAR`, `SQL_SQL92_*`, `SQL_CONVERT_*`, the function/interval groups, `SQL_ORDER_BY_COLUMNS_IN_SELECT`, `SQL_SQL_CONFORMANCE`, `SQL_ODBC_INTERFACE_CONFORMANCE`, and the catalog/name/term identities) reports host-designed ANSI-sidecar capability defaults instead of the inapplicable zero; the concrete values are in `docs/test-specs/phase-4/sql-get-info.md`. `SQL_ODBC_VER` is host-local and answerable without an open connection (the reference default empty string, both before connect and after a later disconnect), while the other host-local values, including the capability group, are available only on an allocated-but-never-connected DBC and are `08003` after a later disconnect. Every other ODBC 3.5-defined InfoType returns the reference default at its named width; ODBC-reserved-undefined values are `HY096` and unsupported driver-specific values are `HYC00`. A host-owned value may be overridden per driver by a `SqlGetInfo.<InfoTypeName>` string value on the resolved ODBCINST.INI driver key (for example `SqlGetInfo.SQL_GROUP_BY`); the name matches ASCII case-insensitively, the payload is decoded at the InfoType's format, and a malformed, ambiguous, or non-host-owned entry silently falls back to the built-in default. The override changes only the value, not the connection rule or output format. |
| `SQLGetFunctions` | Supported | Reports the DLL's supported surface (67 supported ids, 96 exported symbols, 31 wide forms), including the Driver Manager's `SQLDataSources`/`SQLDrivers`, `SQLBulkOperations` (id 24), `SQLBrowseConnect` (id 55), and `SQLCompleteAsync` (id 1551); individual, ODBC 3.x bitmap, and ODBC 2.x array forms. |
| `SQLGetTypeInfo`, `SQLGetTypeInfoW` | Supported | The 19 reference columns and eighteen ANSI-named basic types in `DATA_TYPE` order (`-9` wvarchar, `-8` wchar, `-7` bit, `-5` bigint, `-3` varbinary, `1` char, `3` decimal, `4` integer, `5` smallint, `7` real, `8` double precision, `9`/`10`/`11` date/time/timestamp, `12` varchar, `91`/`92`/`93` date/time/timestamp). `SQLGetTypeInfoW` has no character argument; read text through `SQL_C_WCHAR`. |
| `SQLTables`, `SQLTablesW` | Supported | Sidecar-backed; four filters forwarded verbatim; five reference columns. With effective `SQL_ATTR_METADATA_ID = SQL_FALSE` (default) catalog/schema/table are patterns and `TableType` a value list; with `SQL_TRUE` they are identifiers (null pointer `HY009`, `%`/`_` literal) and `TableType` is unaffected. |
| `SQLColumns`, `SQLColumnsW` | Supported | Sidecar-backed; literal catalog plus pattern schema/table/column under `SQL_FALSE` (all four identifiers under `SQL_TRUE`); eighteen reference columns. |
| `SQLColumnPrivileges`, `SQLColumnPrivilegesW` | Supported | Sidecar-backed; `TableName` required (`HY009`); literal catalog/schema/table and pattern column under `SQL_FALSE` (all four identifiers under `SQL_TRUE`); eight reference columns in reference order. |
| `SQLPrimaryKeys`, `SQLPrimaryKeysW` | Supported | Sidecar-backed; literal names under `SQL_FALSE`; `TableName` required and under `SQL_TRUE` all three identifiers (null `HY009`); six reference columns. |
| `SQLForeignKeys`, `SQLForeignKeysW` | Supported | Sidecar-backed; literal names under `SQL_FALSE`; both table names null always `HY009`, a single null table is the mode selector only under `SQL_FALSE` (`SQL_TRUE` makes any null identifier `HY009`); fourteen reference columns. |
| `SQLStatistics`, `SQLStatisticsW` | Supported | Sidecar-backed; `TableName` required; literal names under `SQL_FALSE` and identifiers under `SQL_TRUE` (null catalog/schema `HY009`); `Unique`/`Reserved` forwarded; thirteen reference columns. |
| `SQLSpecialColumns`, `SQLSpecialColumnsW` | Supported | Sidecar-backed; literal names and required `TableName` under `SQL_FALSE`, identifiers under `SQL_TRUE` (null catalog/schema `HY009`); `IdentifierType` validated; `Scope`/`Nullable` forwarded; eight reference columns. The wide form takes UTF-16LE filters with `SQLWCHAR`-counted lengths. |
| `SQLProcedures`, `SQLProceduresW` | Supported | Sidecar-backed; literal catalog and pattern schema/procedure under `SQL_FALSE` (all three identifiers with null `HY009` under `SQL_TRUE`); eight reference columns. |
| `SQLProcedureColumns`, `SQLProcedureColumnsW` | Supported | Sidecar-backed; literal catalog and pattern schema/procedure/column under `SQL_FALSE` (all four identifiers with null `HY009` under `SQL_TRUE`); nineteen reference columns. |
| `SQLTablePrivileges`, `SQLTablePrivilegesW` | Supported | Sidecar-backed; literal catalog and pattern schema/table under `SQL_FALSE` (all three identifiers with null `HY009` under `SQL_TRUE`); seven reference columns. |

## Cursor names and native SQL

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLSetCursorName`, `SQLSetCursorNameW` | Supported | Host-local; 128-unit maximum, reserved `SQLCUR`/`SQL_CUR` prefixes, and connection-wide duplicate detection (`3C000`; a quoted name compares case-sensitively, bare names ASCII case-insensitively). |
| `SQLGetCursorName`, `SQLGetCursorNameW` | Supported | Reports the set name or the generated `SQL_CUR`-prefixed default; truncation is `01004`. |
| `SQLNativeSql`, `SQLNativeSqlW` | Supported | Host-local: returns the text the host would put on the wire — the normalized ANSI text (ADR 0017). ANSI `TextLength1`/`BufferLength`/`TextLength2Ptr` are byte counts — the reference's ANSI count-of-characters (Unicode Function Arguments) — and the wide form counts `SQLWCHAR` units. |

## Descriptors

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLAllocHandle(SQL_HANDLE_DESC)`, `SQLFreeHandle(SQL_HANDLE_DESC)` | Supported | Explicit connection-scoped descriptors; host-local; freeing the DBC with live descriptors is `HY010`. |
| `SQLGetDescField`, `SQLGetDescFieldW` | Supported | Header, IRD metadata, ARD/APD binding, and IPD parameter fields over explicit and implicit descriptors. A few captured deviation scenarios remain `PENDING_REPLAY`. |
| `SQLGetDescRec`, `SQLGetDescRecW` | Supported | Record reads over explicit and implicit descriptors; the captured IRD deviations remain `PENDING_REPLAY`. |
| `SQLSetDescField`, `SQLSetDescFieldW` | Supported | Header and record writes; the IPD `SQL_DESC_NAME` is read/write per the reference; the ARD `SQL_DESC_CONCISE_TYPE` accepts the ODBC 2.x numeric identifiers 4/5/-6 and stores the application's value; a `SQL_DESC_DATA_PTR` write on an ARD, APD, explicit application descriptor, or IPD runs the reference consistency check (`HY021`), and an IPD write forces the check without storing the pointer. |
| `SQLSetDescRec` | Partial | ANSI only (the reference defines no wide form). Every call runs the `SQL_DESC_DATA_PTR` consistency check on the incoming type and length (`HY021`); a passing IPD write does not store the pointer. For a `SQL_DATETIME` or `SQL_INTERVAL` type, `SubType` becomes `SQL_DESC_DATETIME_INTERVAL_CODE` and `SQL_DESC_CONCISE_TYPE` derives from the pair; the record reads `SQL_DESC_TYPE` as 9/10. An IRD target is `HY016`. |
| `SQLCopyDesc` | Supported | Copies every field except `SQL_DESC_ALLOC_TYPE`; copying a record with `SQL_DESC_DATA_PTR` runs the target's consistency check (`HY021`). An APD target also materializes each copied record that presents both `SQL_DESC_DATA_PTR` and `SQL_DESC_INDICATOR_PTR` as an executable `SQL_PARAM_INPUT` binding (the copied C type/pointers/length; the retained or copied-SQL-type SQL side), so an ARD-to-APD copy is usable by `SQLExecute`. |

## Statement and connection attributes

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLSetStmtAttr`, `SQLSetStmtAttrW` | Partial | The host answers the attributes its own machinery needs — `SQL_ATTR_MAX_ROWS`, `SQL_ATTR_KEYSET_SIZE` (host-owned so its `01S02` substitute is restored on the host-observed cursor close), `SQL_ATTR_QUERY_TIMEOUT`, `SQL_ATTR_RETRIEVE_DATA`, the cursor attributes (`SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_CURSOR_SCROLLABLE`, `SQL_ATTR_CURSOR_SENSITIVITY`, `SQL_ATTR_CONCURRENCY` — read-only, plus `SQL_CONCUR_LOCK` when the sidecar advertises `supports_set_pos`; `VALUES`/`ROWVER` substitute `SQL_CONCUR_LOCK` with `01S02` under the capability and read-only otherwise), the row-wise/array binding headers and output pointers, the application/implementation descriptor attributes, `SQL_ATTR_USE_BOOKMARKS` (`SQL_UB_OFF`/`SQL_UB_FIXED`/`SQL_UB_VARIABLE`; another value `HY024`, a non-OFF mode without sidecar bookmark support `HYC00`), `SQL_ATTR_FETCH_BOOKMARK_PTR`, `SQL_ATTR_ROW_OPERATION_PTR` (host-owned in the effective ARD header `SQL_DESC_ARRAY_STATUS_PTR` and never forwarded), and the read-only `SQL_ATTR_ROW_NUMBER` — and forwards every other identifier to the sidecar by raw `SQL_ATTR_*` id and value (ADR 0012). The sidecar owns the forwarded policy (`SQL_ATTR_NOSCAN`, `SQL_ATTR_ASYNC_ENABLE`, `SQL_ATTR_ENABLE_AUTO_IPD`, `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR`, and the parameter-array group are `HYC00`; `SQL_ATTR_METADATA_ID` stores `SQL_FALSE`/`SQL_TRUE`, `HY024` for any other value, as the statement override), and its reply is mapped to `HYC00`/`HY024`/`HY092`/`01S02`. Cursor-open `24000` and prepared `HY011` gates stay host-side; `SQL_ROWSET_SIZE` aliases `SQL_ATTR_ROW_ARRAY_SIZE`. `SQL_ATTR_QUERY_TIMEOUT` bounds the whole statement call — the wait for the environment's round-trip slot, the channel reopen, and the response — not only the response wait; `0` means no deadline. A statement in `SQL_NEED_DATA` is `HY010` before the attribute value is read. |
| `SQLGetStmtAttr`, `SQLGetStmtAttrW` | Partial | Reads the host-owned stored or substituted value, including the bookmark mode and `SQL_ATTR_FETCH_BOOKMARK_PTR`; implicit descriptor tokens at `SQLULEN` width; `SQL_ATTR_ROW_NUMBER` is live. A forwarded identifier reads the sidecar's stored value under the same policy (ADR 0012); `SQL_ATTR_METADATA_ID` returns the effective value (statement override, else connection value, else `SQL_FALSE`) at 4 bytes. |
| `SQLSetConnectAttr`, `SQLSetConnectAttrW` | Partial | The host keeps the handle and state gates — the pending-result `SQL_ATTR_CURRENT_CATALOG` `24000`, the post-connect `SQL_ATTR_PACKET_SIZE` `HY011`, and the read-only `SQL_ATTR_CONNECTION_DEAD` `HY092` — and forwards every other identifier to the sidecar by raw `SQL_ATTR_*` id and value (ADR 0012). `SQL_ATTR_AUTOCOMMIT` is gated by `SQL_TXN_CAPABLE` (ADR 0036): a value other than `SQL_AUTOCOMMIT_ON`/`SQL_AUTOCOMMIT_OFF` is `HY024`; before connect it is recorded with no frame and replayed after a successful connect only if recorded; connected on a sidecar reporting `SQL_TC_NONE` (or withholding bit 19) `OFF` answers `SQL_SUCCESS_WITH_INFO`/`01S02` and keeps ON with no 102 frame, and `ON` succeeds locally; `1`–`4` forwards the raw value and updates the mirror. `SQL_ATTR_CURRENT_CATALOG` crosses as text with a host `HY090` for a bad length and `HY009` for a null pointer. The sidecar owns the forwarded policy (access mode, the timeouts, quiet mode, packet size, transaction isolation, async enable, disconnect behavior, auto IPD, `SQL_ATTR_METADATA_ID` — stores `SQL_FALSE`/`SQL_TRUE`, `HY024` otherwise, default `SQL_FALSE` — and the Driver Manager attributes), and its reply is mapped to `HYC00`/`HY024`/`HY092`. Only a successful forwarded `SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT` set updates the host deadline mirror. |
| `SQLGetConnectAttr`, `SQLGetConnectAttrW` | Partial | `SQL_ATTR_CONNECTION_DEAD` is answered by the host (open/closed). `SQL_ATTR_AUTOCOMMIT` with a sidecar session is answered locally as ON before connect and when the sidecar reports `SQL_TC_NONE` (or withholds bit 19), and forwarded only for capability `1`–`4`; the host mirror is never read back. Every other identifier is forwarded and the reply is written with `value_width`. An unset catalog is the sidecar's `SQL_NO_DATA`; auto IPD reports 0; `SQL_ATTR_METADATA_ID` reads the stored connection value (default 0) at 4 bytes; a malformed success reply is `HY000`. |

The two statement attribute wide forms are behaviorally identical to their ANSI
forms because no accepted statement attribute is character-valued.

## Row-wise and array binding

| Surface | Status | Notes |
|---|---|---|
| `SQL_ATTR_ROW_BIND_TYPE`, `SQL_ATTR_ROW_BIND_OFFSET_PTR` | Supported | Store the ARD bind type and offset; `SQLFetch` and `SQLFetchScroll` apply the row-wise stride and offset to every rowset row. |
| `SQL_ATTR_ROW_ARRAY_SIZE`, `SQL_ATTR_ROW_STATUS_PTR`, `SQL_ATTR_ROWS_FETCHED_PTR` | Supported | Store the ARD array size and IRD output pointers; `SQLFetch`/`SQLFetchScroll` write a block rowset with per-row statuses, mark the elements past the end `SQL_ROW_NOROW`, and set the rows-fetched count (0 on `SQL_NO_DATA`). A partial rowset leaves the remaining bound buffers untouched. |
| `SQLGetData` while a block rowset is positioned | Supported | `SQL_GD_BLOCK` is advertised. `HY109` for a forward-only rowset; a scrollable rowset reads the positioned row (the first row of the rowset after a fetch, or the row named by `SQLSetPos(SQL_POSITION)`). |

## Wide (`SQL...W`) entrypoints

All 31 wide entrypoints are exported. The count is the host DLL export table
(`sdk/abi-tests/exported-symbols.txt`) restricted to symbol names ending in
`W`; a `direct` annotation on a line does not change the count, and the setup
DLL's `ConfigDSNW` is separate. `SQLSetDescRec` has no wide form because the
reference defines only the ANSI function. The character-bearing wide forms count
`SQLWCHAR` (16-bit) units except where the reference counts bytes:
`SQLColAttributeW`, `SQLGetInfoW`, `SQLGetDiagFieldW`,
`SQLGetConnectAttrW`, `SQLGetDescFieldW`, `SQLSetDescFieldW`, and
`SQLSetConnectAttrW.StringLength` use byte counts. `SQLGetTypeInfoW` has no
character argument.

| Family | Entrypoints | Status |
|---|---|---|
| Connect | `SQLConnectW`, `SQLDriverConnectW`, `SQLBrowseConnectW` | Supported |
| Execute and prepare | `SQLExecDirectW`, `SQLPrepareW` | Supported |
| Diagnostics | `SQLGetDiagRecW`, `SQLGetDiagFieldW` | Supported |
| Cursor names and native SQL | `SQLSetCursorNameW`, `SQLGetCursorNameW`, `SQLNativeSqlW` | Supported |
| Metadata | `SQLDescribeColW`, `SQLColAttributeW`, `SQLGetTypeInfoW` | Supported |
| Metadata (InfoTypes) | `SQLGetInfoW` | Partial (same InfoType classification as the ANSI form; numeric output uses the ANSI width) |
| Catalog | `SQLTablesW`, `SQLColumnsW`, `SQLColumnPrivilegesW`, `SQLPrimaryKeysW`, `SQLForeignKeysW`, `SQLSpecialColumnsW`, `SQLStatisticsW`, `SQLProceduresW`, `SQLProcedureColumnsW`, `SQLTablePrivilegesW` | Supported |
| Descriptors | `SQLGetDescFieldW`, `SQLGetDescRecW`, `SQLSetDescFieldW` | Supported |
| Attributes | `SQLSetStmtAttrW`, `SQLGetStmtAttrW`, `SQLSetConnectAttrW`, `SQLGetConnectAttrW` | Partial (same subset as the ANSI forms) |

## Transport

| Transport | Status | Notes |
|---|---|---|
| gRPC over TLS client | Supported (mandatory) | The only transport, built into the default driver with no feature gate. One channel per (environment, driver key) session; the version-1 `Request`/`Response` envelope over the unary `Sidecar.Call` RPC. Requires `ProtocolType=protobuf` and `TransportEndpoint=https://host[:port]`, plus mutual TLS (remote) or a loopback client certificate/token (`ODBCINST.INI`; ADR 0007, ADR 0008). |
| gRPC server SDK, Rust | Supported | The reference server SDK and end-to-end conformance. |
| gRPC server SDK, C# and Java | Supported | The full protocol-v1 request matrix: handshake/`alloc_env`/`free_env`, connect/disconnect, statement lifecycle, fetch, catalog and `get_info`/`describe_param`, `auth_config`/`refresh_auth`, and out-of-band cancel, with token and mutual-TLS auth, the 64 MiB bound, and the bounded idle close. The harness runs the lifecycle, function-replay, and query tiers against both sample servers with the shared oracles; the C# and Java suites assert every request body and the bounds/auth/cancel behavior. Both servers load the configured certificate chain (leaf first) from the PEM and present its intermediates. |
| Server-side authorization policy, Rust/C#/Java | Supported (server SDKs) | After transport authentication, a policy decides each governed request over the listener identity and request context. A deny answers the ordinary reply shape with `42000`; lifecycle, teardown, and cancel stay exempt. Every decision is audited to stderr without tokens, credentials, or the connection string. The host never authorizes and forwards `42000` unchanged (ADR 0007 §4a). No policy configured means allow all. |

The host keeps one channel per (environment, driver key) session and applies an
idle lifecycle to it. With no request in flight and no connection bound to that
session connected, the channel closes after `TransportIdleTimeoutMs` (driver-key
`REG_SZ` or `REG_EXPAND_SZ` decimal milliseconds; absent or empty is 300000, `0`
disables the close; an unusable value makes the default session's environment
present-but-unusable so a connect entrypoint reports `IM001`, while a
non-default session reports the defect on the connecting DBC; ADR 0034
decision 2). An idle close sends no `free_env`; the next sidecar-backed call
reopens the channel, reruns `hello`/`alloc_env` with the retained configuration,
and re-allocates each disconnected connection bound to that session, so
environment and connection handles stay valid. A server-side close or transport
failure is not reopened (ADR 0007 §5 as amended by ADR 0034 decision 2). A zero ODBC timeout means
"no deadline": the host applies no transport backstop, and keepalive detects
a dead peer (ADR 0044). A stale `TransportMaxCallMs` value is ignored. Expiry
of an ODBC deadline reports the operation's existing timeout SQLSTATE
(`HYT00`, `HYT01`, or `08001` on the establish path) (ADR 0007 §7).

The SDK conformance, function-replay, query, and cross-implementation harness
tiers all run over TLS gRPC.

## Diagnostics and tracing

The host has an opt-in, driver-owned ODBC call trace (ADR 0030). It is
configured only in the resolved `ODBCINST.INI` driver key, in both launch and
non-launch modes, and is diagnostic-only: it never changes a return code,
SQLSTATE, or diagnostic record.

| Value | Shape |
|---|---|
| `TraceFile` | Path to the trace file. Absolute, or relative to the DLL directory (the CWD is never the base); absent, empty, or whitespace-only disables tracing. A relative path with an unknown DLL directory disables tracing. |
| `TraceMaxBytes` | Decimal bytes. Absent, empty, malformed, or non-positive is 10,485,760; values below 1024 clamp to 1024 and values above 1,073,741,824 clamp to 1,073,741,824. A malformed value never causes `IM001`. |

Each exported ODBC call writes one line after it returns:

```
<UTC ISO-8601 with milliseconds> tid=<decimal> <FunctionName> handle=<kind>:<token> args=[<args>] rc=<return code> sqlstate=<five-character SQLSTATE or ->
```

`handle` is `env`, `dbc`, `stmt`, `desc`, or `none` with the decimal token (or
`null`). A call whose handle does not resolve to a live object of the expected
type (null, stale, bogus, freed, or wrong type) is not traced; a live handle
whose arguments fail is traced with its return code and SQLSTATE. Delegating
wrappers (`SQLCancel`, `SQLAllocEnv`, `SQLFreeEnv`, `SQLAllocConnect`,
`SQLFreeConnect`) log one line under the caller's name. The trace is written
outside the entrypoint's panic guard, so a trace defect is swallowed and never
unwinds into the host.

Redaction is fail-closed. Connection strings are parsed strictly and a
malformed string logs `<unparseable>`; the seven reserved secret keys (`PWD`,
`OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`,
`AccessToken`, `CertificatePassword`) and any key the setup schema marks secret
have their values replaced with `***`, while keys, separators, and non-secret
values are kept. `SQLConnect`/`SQLConnectW` log `auth=***` for a non-null
authentication buffer and `auth=null` for a null one. Bound parameter values,
`SQLPutData` buffers, output buffers, and diagnostic message text are never
logged; pointers log `ptr` or `null`. Statement text is logged as supplied
(bounded and escaped) and may contain credentials, so the operator must protect
the trace file. The driver creates no directory and sets no ACL.

A line is bounded to `min(4096, TraceMaxBytes)` bytes including the trailing
newline, truncated at a UTF-8 character boundary and ending with `...` before
the newline. The file is created lazily on the first traced call and opened,
appended, and closed per line. When a line would exceed `TraceMaxBytes`, the
active file is renamed to a single backup `<path>.1` (replacing any earlier
backup; no `.2` is created) and the new line starts a fresh active file, so the
active file and the backup are each at most `TraceMaxBytes`. A rotation failure
drops the line rather than exceeding the cap; write errors are ignored. Two
processes sharing one `TraceFile` path are not coordinated.

`FLEX_ODBC_TRACE_FILE` is a separate host-warning channel (`crate::trace::warn`):
it appends warnings and errors to the named file (create, append, no rotation)
or writes to stderr when unset. Setting it does not enable the call trace, and
setting `TraceFile` does not redirect warnings. The Windows Driver Manager's
`SQL.LOG` trace is independent: the driver neither reads nor writes `SQL.LOG`,
and the call trace contains no `[ODBC]` DM markers. Use `SQL.LOG` for the
Driver Manager's view of calls and `TraceFile` for the host's view.

## Installation

The Windows installer (`.\scripts\build-installer.ps1`) produces a per-machine
64-bit MSI that installs `flex_odbc.dll`, `flex_odbc_setup.dll`,
`config\setup-schema.json`, and `LICENSE` under `%ProgramFiles%\flex-odbc` and
registers the driver key and `ODBC Drivers` entry. It installs no sidecar, DSN,
or 32-bit binary. Remote and launch modes are selected with the public MSI
properties described in [BUILD.md](../../BUILD.md#windows-installer); the
installer validates them before writing the registry and removes stale pre-gRPC
and other-mode values. `.\scripts\test-installer.ps1 -Msi <msi>` verifies the
installer on an elevated shell, including a Driver Manager smoke through
`odbc32.dll`.

## Cancellation

| Entrypoint | Status | Notes |
|---|---|---|
| `SQLCancel`, `SQLCancelHandle` | Partial | Out-of-band cancellation with capability negotiation. A matching connection or statement cancel sends `CancelRequest` and waits for the acknowledgement; the cancelled execute, fetch, or connect reports `HY008`. A cancel that targets a statement queued for the environment's round-trip slot trips the queued request before its frame is written, so the queued call returns `HY008` without sending. A statement cancel that matches no in-flight operation is `SQL_SUCCESS` and sends nothing; when the statement is in `SQL_NEED_DATA` it ends the sequence host-side; a target that already finished is `SQL_SUCCESS`. Neither branch clears the original operation's diagnostics. An unadvertised in-flight operation is `HYC00`. The Rust and C# CSV sample backends and the Java H2 backend observe the server SDK's per-call token between rows and return `HY008` themselves, so their scan stops promptly; a backend that ignores the token keeps the same observable `HY008`. |
| `SQLCompleteAsync` | Supported | ANSI export (the reference defines no wide form) for statement-level asynchronous polling: returns `SQL_SUCCESS` with `SQL_STILL_EXECUTING` while the worker runs and with the operation's final code once it finishes, `SQL_NO_DATA` when no operation is in progress, and `SQL_ERROR` for a null result pointer, a DBC handle, or async-disabled statements; no diagnostic of its own. |

## Not supported

These functions are not exported by `flex_odbc.dll`. The Windows Driver Manager
maps several ODBC 2.x forms to their 3.x equivalents before reaching the
driver.

| Function | Note |
|---|---|
| `SQLColAttributes`, `SQLAllocStmt`, `SQLGetStmtOption`, `SQLSetStmtOption`, `SQLGetConnectOption`, `SQLSetConnectOption`, `SQLTransact`, `SQLSetParam` | ODBC 2.x forms; not exported (the Driver Manager maps several to the 3.x entrypoints). |
| `SQLCreateDataSource`, `SQLReadFileDSN`, `SQLWriteFileDSN` | Installer-DLL (`odbccp32`) functions, not driver entrypoints. File-DSN create/read/write is not a flex-odbc surface (ADR 0014). |

Also out of scope: file DSNs. The Driver Manager resolves `FILEDSN` and writes
a `.dsn` on `SAVEFILE`; the host reads and writes no `.dsn`, and a direct-FFI
`FILEDSN` resolves nothing (supply `DRIVER`/`DSN` instead). When `SAVEFILE` is
present the host omits secret-valued keywords from `OutConnectionString` so the
Driver Manager cannot persist one (ADR 0014 decision 5; implemented
2026-12-12). Statement-level asynchronous execution is implemented host-locally
(ADR 0045 D15; `SQL_ATTR_ASYNC_ENABLE`, `SQL_STILL_EXECUTING`,
`SQLCompleteAsync`).
`SQL_ATTR_METADATA_ID` is supported at statement and connection scope (stores
`SQL_FALSE`/`SQL_TRUE`, other values `HY024`, effective value statement else
connection else `SQL_FALSE`) and drives the catalog identifier rules in
`docs/test-specs/phase-5/sql-attributes.md`. The ODBC 3.8 streamed parameter kinds and the streaming
slice (`SQL_PARAM_DATA_AVAILABLE`, `SQLGetData` on parameters, the
`SQLParamData` token, `SQLMoreResults` for streamed output, and deferred bound
output write-back) are implemented; the SQL Server capture
`bind_parameter_streamed_output_kinds` stays `PENDING_REPLAY` because the
legacy Driver Manager rejects the kinds with `HY105` before the driver sees the
call. Credential
persistence is out of scope: there is no save-password, no DSN or `.dsn` secret
persistence, no encrypted client-secret or Credential Manager store, and no
passphrase-protected transport private key. Secrets are supplied per connect
and the DSN, `.dsn`, and registry store none (ADR 0013; ADR 0014; ADR 0005 §8;
ADR 0008 decision 10).
