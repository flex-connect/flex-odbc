# 0030 — Driver-owned ODBC call trace log

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/trace.rs`, `sdk/src/config.rs`
- **Date:** 2026-12-21
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0007 (gRPC transport; decision 1a: the resolved
  `ODBCINST.INI` driver key is the sole production configuration source),
  ADR 0008 (TLS, token delivery, secret redaction, the environment as the
  weakest delivery channel), ADR 0014 (the host reads and writes no `.dsn`),
  ADR 0026 (sidecar launch stderr diagnostics; the host diagnostic line and
  `FLEX_ODBC_TRACE_FILE`), `docs/security-review.md`,
  `docs/deferred/open.md` `DEF-2026-12-20-driver-owned-call-trace-log`,
  `docs/deferred/archive/2026-12.md` (the entry's detail),
  `sdk/src/trace.rs`, `sdk/src/config.rs`, `sdk/src/odbc/ffi/`,
  `sdk/src/odbc/auth/echo.rs`, `sdk/src/odbc/handles/env.rs`,
  `sdk/abi-tests/exported-symbols.txt`, `docs/developer/odbc-support.md`,
  `docs/developer/grpc-deployment.md`, `docs/developer/sidecar-guide.md`
- **Wire impact:** none. No proto field, capability bit, or `PROTOCOL_VERSION`
  change; no sidecar, installer, or test-data change.
- **Grill:** required — [notes](grill-notes/0030-driver-owned-call-trace-log-grill-notes.md)

## Context

On 2026-12-20 the project owner tested ODBC Test Full Connect and found that
the host has no call-level diagnostic of its own. The only host diagnostic is
`crate::trace::warn` (`sdk/src/trace.rs`), a best-effort warning/error channel
that appends to `FLEX_ODBC_TRACE_FILE` when set to a non-empty path and writes
to stderr otherwise. It is undocumented for users, records no ODBC calls,
arguments, return codes, or SQLSTATEs, and is used for launch failures,
teardown-notice failures, `SQLAllocHandle(ENV)` failures, idle-timer start
failures, module-pin failures, setup-provider job failures, and the test-only
trust-root rejection. Sidecars log to stderr (mirrored by ADR 0026).
Call-level tracing today comes only from the Windows Driver Manager (`SQL.LOG`),
which shows the DM's view — including DM thunking and DM-screened calls — and
not the host's internal decisions, and is unavailable to direct-FFI callers
(the ABI tests and the harness call the DLL directly).

The ODBC reference defines no driver-owned trace; it is a driver-defined
diagnostic feature, and the DM trace is the standard tool. The open question
(`DEF-2026-12-20-driver-owned-call-trace-log`) is whether flex-odbc should ship
an opt-in driver-owned call trace (switch, credential redaction, bounded file)
or document `FLEX_ODBC_TRACE_FILE` and rely on the DM `SQL.LOG`.

## Decisions

### 1. Opt-in registry switch in the driver key

The call trace is enabled by two `REG_SZ` values in the resolved
`ODBCINST.INI` driver key (ADR 0007 decision 1a), read with the driver
configuration at `SQLAllocHandle(ENV)`:

| Value | Required | Shape |
|---|---|---|
| `TraceFile` | no | path to the call trace file; absent or empty disables the trace (the default) |
| `TraceMaxBytes` | no | positive decimal byte cap for the active file; absent, empty, invalid, or non-positive is the default 10 MiB (10,485,760); a value below 1024 is clamped to 1024 and a value above 1 GiB (1,073,741,824) is clamped to 1 GiB |

- **Registry-only, not DSN or connection string.** ADR 0007 decision 1a makes
  the resolved driver key the sole production configuration source, and ADR
  0014 keeps the host out of `.dsn` files. A DSN or connection-string switch
  would be a second source and an application-visible surface. The driver key
  is per-driver and operator-controlled, and needs no application change.
- **Path rule.** `TraceFile` is absolute, or relative to the DLL directory
  (`LoadedConfig.base`, the same base as other driver-key paths, ADR 0007
  decision 1a). The process CWD is never the base. When the DLL directory is
  unknown (empty base), a relative `TraceFile` disables tracing. The driver
  creates no directory and sets no ACL; the operator creates the directory and
  grants write access. The path is untrusted input: it is opened with
  create+append and never interpolated into a command line or a log line.
- **Read in both modes.** `TraceFile` and `TraceMaxBytes` are diagnostic
  values, not transport values: they are read in launch and non-launch modes
  alike (like `SqlDialect`).
- **Diagnostic-only and best-effort.** Trace values never make a driver key
  usable: `has_any_connection_value` ignores them, so a key carrying only
  trace values is `NotFound`/`IM002`. They never cause `IM001`: a malformed
  `TraceMaxBytes` falls back to the default, and a `TraceFile` that cannot be
  opened, written, or rotated disables tracing for that call without changing
  the return code, posting a diagnostic, or panicking. A trace setting must
  never break connectivity.
- **Per-environment switch.** The driver configuration is loaded at
  `SQLAllocHandle(ENV)` as today; the trace configuration is installed on the
  environment as soon as the configuration loads, before transport
  establishment. A `DriverConfig::load()` error (`IM002` or an `IM001`
  configuration defect) leaves no trace configuration, so that environment is
  not traced. A loaded configuration that fails `grpc_client_plan` (`IM001`
  material defect) or transport establishment (`08001`/`HY000`) keeps the trace
  configuration on the host-only environment. A launch failure or `alloc_env`
  rejection that rolls back the environment is not traced (a launch failure
  already emits the ADR 0026 diagnostic line). `SQLAllocHandle(ENV)` is traced
  when the environment is allocated: connected, or host-only after a loaded
  configuration (`IM001` material defect, `08001`, `HY000`). A call whose
  handle does not resolve to a live object of the expected type (a null, stale,
  bogus, or freed token, or a handle of the wrong type) is not traced. A call
  on a live handle that returns `SQL_INVALID_HANDLE` for an argument reason is
  traced with `rc=SQL_INVALID_HANDLE` and the diagnostic handle's SQLSTATE (or
  `-`).
- **Setup schema for redaction.** The trace configuration carries the resolved
  driver's setup schema parsed once at environment allocation from
  `DriverConfig.setup_schema` (the same schema the setup engine uses); a
  missing, unreadable, relative, or malformed schema falls back to the seven
  reserved secret keys (decision 3). This avoids a per-call registry read.

### 2. One line per exported ODBC call

Every exported entrypoint in `sdk/abi-tests/exported-symbols.txt` (all 92
symbols, including the ODBC 2.x wrappers `SQLAllocEnv`, `SQLFreeEnv`,
`SQLAllocConnect`, and `SQLFreeConnect`) writes one line after the call
returns, under its own exported name. An exported wrapper that delegates to
another exported entrypoint (`SQLCancel` → `SQLCancelHandle`, the 2.x wrappers
→ `SQLAllocHandle`/`SQLFreeHandle`) produces one line under the caller's name,
never two: the inner bodies are factored into private `*_impl` functions so
each exported entrypoint has exactly one trace wrapper.

```text
<UTC timestamp> tid=<thread id> <FunctionName> handle=<kind>:<token> args=[<args>] rc=<return code> sqlstate=<SQLSTATE or ->
```

- **Timestamp.** UTC ISO 8601 with milliseconds:
  `YYYY-MM-DDTHH:MM:SS.mmmZ`, computed from `SystemTime::now()` with a small
  pure civil-date conversion. No new dependency.
- **Thread id.** Decimal OS thread id (Windows `GetCurrentThreadId`; `0` on
  non-Windows).
- **Function name.** The exported symbol name, for example `SQLExecDirect`.
- **Handle.** `<kind>:<token>` where kind is `env`, `dbc`, `stmt`, `desc`, or
  `none`, and token is the decimal handle token or `null` for
  `SQL_NULL_HANDLE`. For `SQLAllocHandle`, the kind is the input handle's kind
  (`none` for `SQL_HANDLE_ENV`); for `SQLFreeHandle`, `SQLCancelHandle`, and
  `SQLEndTran`, the kind is the `HandleType` argument; `SQLCancel` logs
  `stmt:<token>`; `SQLAllocConnect` logs `env:<token>`; `SQLFreeConnect` logs
  `dbc:<token>`; `SQLFreeEnv` logs `env:<token>`; `SQLAllocEnv` logs `none`.
- **Arguments.** Space-separated `key=value` pairs in the entrypoint's
  argument order. Integers and enums are decimal. Pointers are `null` or
  `ptr` (never the address). Strings are `"<escaped>"`, bounded to 512 bytes
  of UTF-8 with `...` when truncated; `\\`, `\"`, `\n`, `\r`, `\t`, and other
  ASCII control characters are escaped (`\xNN`), and non-ASCII UTF-8 is kept.
  ANSI strings are decoded from the active code page with
  `platform::decode_ansi` (lossy on invalid) and wide strings from UTF-16LE
  before the 512-byte UTF-8 bound; the 512-byte scan counts bytes for ANSI and
  `SQLWCHAR` units for wide. A null string pointer is `null`; an invalid
  length is `invalid-length`.
- **No pointer dereference by the formatter.** The trace formatter never
  dereferences application pointers. String arguments are recorded by the
  entrypoint after it has read and validated them, through a per-call trace
  context; a string the entrypoint did not read (for example because a handle,
  state, or argument gate rejected the call first) is logged as `ptr`/`null`
  or `not-read`, never read by the trace. The one exception is the wrapper
  reading `*OutputHandle` after a successful `SQLAllocHandle(ENV)` or
  `SQLAllocEnv` allocation (the entrypoint wrote it) to find the new
  environment and its trace configuration.
- **Return code.** `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`,
  `SQL_ERROR`, `SQL_INVALID_HANDLE`, `SQL_NEED_DATA`, or `SQL_<decimal>` for
  any other value.
- **SQLSTATE.** The five-character SQLSTATE of the first diagnostic record on
  the call's diagnostic handle after the call, or `-` when there is none. The
  diagnostic handle is the handle the entrypoint posts diagnostics to: the
  handle argument for most calls; the parent handle for
  `SQLAllocHandle(DBC/STMT/DESC)` and `SQLAllocConnect`; the target descriptor
  for `SQLCopyDesc`; none for `SQLAllocHandle(ENV)` and `SQLAllocEnv`. For
  calls that clear diagnostics at entry (most entrypoints), this is the call's
  own record; for calls that do not clear (`SQLGetDiagRec`, `SQLGetDiagField`,
  `SQLCancelHandle` during a connect, and the free calls), it may be a
  pre-existing record. The wrapper holds the handle object (an `Arc`) across
  the call so a freed handle's diagnostics remain readable for the line; the
  environment, trace configuration, and diagnostic sink are captured before a
  free.
- **After the call.** The line is written after the call returns, including a
  panic caught by the firewall. The trace wrapper sits outside
  `guard_with_handle` and runs its formatting and writing inside its own
  `catch_unwind` (or a panic-free path), so a trace defect never unwinds into
  the host. A panic caught by `guard_with_handle` yields `rc=SQL_ERROR` and the
  panic diagnostic's `HY000` when the handle has a diagnostic sink;
  `SQLAllocHandle(ENV)` (no parent diagnostic) and the 2.x wrappers (which use
  `guard`) have `sqlstate=-` on a panic. The trace write never changes the
  return code.
- **Host view.** The trace records the host's view of the ODBC boundary:
  host-local validation, normalization, capability gates, state errors, and
  sidecar-mapped errors all appear with the host's return code and SQLSTATE.
  It does not record wire frames or sidecar internals.

### 3. Redaction: never log connection-string secrets, authentication, or bound values

The trace never logs a connection-string secret, the `SQLConnect`
authentication argument, a bound parameter value, `SQLPutData` data, or an
output buffer. Statement text is logged as supplied and may contain
credentials (for example a DDL password literal); the operator docs and the
risks below state this explicitly.

- **`SQLConnect`/`SQLConnectW` `Authentication`.** The formatter does not read
  the buffer. It logs `auth=***` when the pointer is non-null and `auth=null`
  when it is null.
- **`SQLDriverConnect`/`SQLDriverConnectW` connection string.** The entrypoint
  reads the full connection string (bounded by the entrypoint's cap,
  `MAX_STRING_BYTES` = 1 MiB), redacts it, and notes the redacted form; the
  trace truncates the redacted output to 512 bytes. A partial secret value is
  never logged. The redactor is fail-closed: if the strict parse fails, it
  logs `<unparseable>`; for a parsed string, it replaces every secret-valued
  keyword's value with `***`, keeping keys, separators, and non-secret values.
  The secret set is the union of the six `SAVEFILE` reserved keys (`PWD`,
  `OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`,
  `AccessToken`) and the four `REDACTED_KEYS` (`OAuth2AccessToken`,
  `OAuth2RefreshToken`, `OAuth2ClientSecret`, `CertificatePassword`) — seven
  unique keys including `CertificatePassword` — plus any keyword the resolved
  driver's setup schema marks secret. This is a new trace redactor, not the
  `SAVEFILE` omission rule: it replaces values with `***` rather than omitting
  segments. The `OutConnectionString` output buffer is never read.
- **Bound values and data.** `SQLBindParameter` never reads the bound value or
  the indicator pointee; `SQLPutData` never reads the data buffer;
  `SQLParamData` never dereferences `ValuePtrPtr`. The trace logs pointer
  presence (`ptr`/`null`) and numeric arguments only.
- **Output buffers.** Every getter, describe, fetch, catalog, and diagnostic
  call logs output pointers as `ptr`/`null` and never reads them.
  `SQLSetDescField`/`SQLSetDescFieldW` logs `rec=<n> field=<id>
  value=<ptr|null> length=<n>` and never dereferences `ValuePtr`; numeric
  field values are not logged (an explicitly accepted omission). `SQLSetPos`
  logs only its four numeric arguments and never reads bound rowset buffers.
- **Diagnostic text.** Only the five-character SQLSTATE is logged, never the
  diagnostic message text.
- **Statement text.** `SQLExecDirect`/`SQLExecDirectW`, `SQLPrepare`/
  `SQLPrepareW`, and `SQLNativeSql`/`SQLNativeSqlW` log the statement text
  bounded to 512 bytes with control characters escaped, as the application
  supplied it (decoded from the entrypoint's code page or UTF-16LE). The trace
  does not parse SQL or redact literals; the trace file is a sensitive
  diagnostic artifact the operator must protect.
- **Non-secret strings.** DSN, user name, cursor name, catalog/schema/table/
  column filters, and the `SQLSetConnectAttr`/`SQLSetConnectAttrW`
  `SQL_ATTR_CURRENT_CATALOG` input string are logged bounded and escaped.
  `SQLGetConnectAttr`/`SQLGetConnectAttrW` logs the output pointer only.
- **Attribute setters.** `SQLSetEnvAttr` logs `attr=<id> value=<decimal>` (the
  value is an integer for every accepted attribute; `SQL_ATTR_CP_MATCH` is
  `HYC00` and the entrypoint does not read the value for validation, but the
  trace logs the scalar argument as passed). `SQLSetConnectAttr`/`SQLSetConnectAttrW`
  logs `attr=<id> value=<decimal>` for the host-owned integer attributes,
  `attr=<id> value="<text>"` for `SQL_ATTR_CURRENT_CATALOG` (the entrypoint
  notes the validated string), and `attr=<id> value=<ptr|null> length=<n>` for
  every other attribute (never dereferenced). `SQLSetStmtAttr`/
  `SQLSetStmtAttrW` logs `attr=<id> value=<decimal>` for the host-owned integer
  attributes and `attr=<id> value=<ptr|null> length=<n>` for every other
  attribute (never dereferenced).
- **Safe reads.** The trace formatter never dereferences application pointers;
  the entrypoint notes validated strings through the per-call trace context.
  The formatter runs only when tracing is enabled.

### 4. Bounded file with single-backup rotation

- **Line bound.** Each line is at most 4096 bytes including the newline, and
  at most `TraceMaxBytes`. A longer line is truncated at a UTF-8 character
  boundary and ends with `...` before the newline.
- **Rotation.** The writer opens the file per line (create+append), writes the
  line, and closes it. Before writing, if the active file is non-empty and
  `size + line.len() > cap` (using saturating or checked arithmetic), the
  writer rotates: it removes an existing `<path>.1` (ignoring not-found) and
  renames `<path>` to `<path>.1`. If either step fails, the line is dropped
  rather than exceeding the cap. The backup is not rotated further; the next
  rotation replaces it. Total disk usage is at most `2 * cap` (active file plus
  one backup).
- **Concurrency.** A process-global mutex serializes the size check, rotation,
  and append so concurrent calls do not interleave lines or race rotation. The
  mutex is held only for the file write, never across an ODBC call or while
  holding a handle or registry lock; a poisoned mutex is recovered. A file
  error is ignored. The mutex is per process: two processes sharing one
  `TraceFile` path are not coordinated (lines may interleave and rotation may
  race); the operator gives each process its own file or accepts the risk.
- **Lazy creation.** The file is created on the first traced call; no file is
  created when tracing is off.

### 5. Interaction with `FLEX_ODBC_TRACE_FILE` and the DM `SQL.LOG`

- **`FLEX_ODBC_TRACE_FILE` stays the host-warning channel.** It is the
  environment-variable override for `crate::trace::warn` (launch,
  teardown-notice, `SQLAllocHandle(ENV)`, idle-timer, module-pin,
  setup-provider, and test-only trust-root failures): best-effort, append-only,
  no rotation, stderr when unset. `docs/developer/odbc-support.md` documents it
  for users; `docs/developer/grpc-deployment.md` already references it and
  gains the registry table rows. It is independent of `TraceFile`: setting
  `TraceFile` does not redirect warning lines, and setting
  `FLEX_ODBC_TRACE_FILE` does not enable the call trace. If both name the same
  file, both append and the call trace's rotation may rename the file under
  the warning channel; use separate files.
- **The DM `SQL.LOG` remains the standard DM-level trace.** It is enabled, for
  example, through ODBC Administrator Tracing, the `[ODBC]` `Trace`/`TraceFile`
  keys in `ODBC.INI`, `SQLSetConnectAttr` `SQL_ATTR_TRACE`, or
  `ODBCSharedTraceFlag`; it shows the DM's view (including DM thunking and
  DM-screened calls) and is unavailable to direct-FFI callers. The
  driver-owned trace complements it: it records the host's view of every
  exported entrypoint, including host-local calls that never reach the sidecar.
  The driver does not read or write `SQL.LOG`; the two can be enabled together.
  The driver-owned trace does not replace the DM trace and does not match its
  format.
- **Documentation.** `docs/developer/odbc-support.md` gains a "Diagnostics and
  tracing" section (the two registry values, the line format, redaction,
  rotation, `FLEX_ODBC_TRACE_FILE`, and the DM `SQL.LOG` relationship);
  `docs/developer/grpc-deployment.md`'s registry value table gains `TraceFile`
  and `TraceMaxBytes`; `docs/developer/sidecar-guide.md` notes the host call
  trace alongside the sidecar stderr logs. `docs/deferred/open.md` removes
  `DEF-2026-12-20-driver-owned-call-trace-log` and the archive entry is marked
  resolved.

### 6. Implementation boundaries and tests

- `sdk/src/trace.rs`: `TraceConfig` (file, max bytes, parsed setup schema),
  the writer mutex, line bounding and escaping, the UTC timestamp, rotation,
  `write_call_line`, the per-call trace context (thread-local), and the
  `note_text`/`note_connection_string` hooks; `warn` is unchanged.
- `sdk/src/config.rs`: `TraceFile` and `TraceMaxBytes` registry values,
  `DriverConfig` fields, relative path resolution against `base`, lenient
  parsing; trace values do not count as connection values.
- `sdk/src/odbc/handles/env.rs`: install the trace configuration at
  `establish_sidecar` (including the parsed setup schema) and expose it.
- `sdk/src/odbc/auth/echo.rs`: a trace connection-string redactor (fail-closed
  strict parse; the seven reserved keys plus schema-marked secrets to `***`;
  keys, separators, and non-secret values kept).
- `sdk/src/odbc/ffi/`: the trace wrapper (outside `guard_with_handle`,
  panic-safe) and per-entrypoint argument formatters; every exported entrypoint
  traced under its own name; delegating wrappers call private `*_impl`
  functions so each exported call emits exactly one line; entrypoints note
  validated strings through the trace context.
- `sdk/src/platform/`: `current_thread_id()` (Windows `GetCurrentThreadId`;
  `0` elsewhere).
- Tests: the tester authors `docs/test-specs/phase-5/driver-owned-call-trace-log.md`
  before implementation; it lists the required unit and ABI tests (line format,
  escaping, truncation, rotation, redaction sentinels including malformed
  connection strings, return code and SQLSTATE, trace off by default,
  configuration parsing, `FLEX_ODBC_TRACE_FILE` independence, the
  invalid-handle limitation, the `SQLAllocHandle(ENV)`/`SQLFreeHandle(ENV)`
  capture order, one line per delegating wrapper, and concurrency). No baseline
  scenario, capture, `REQUIRED_SCENARIOS`, or replay change.
- Out of scope: the wire protocol, `proto/`, sidecars, installer, test-data
  baselines, and any ODBC behavior change. No new dependency.

## Consequences

**Positive.** An operator can opt in to a host-level call trace that records
every exported ODBC call with its arguments, return code, and SQLSTATE,
including host-local decisions the DM trace cannot show. Secrets are redacted,
the file is bounded and rotated, the switch is per-driver and needs no
application change, and there is no wire, SQLSTATE, or behavior change.

**Negative and risks.**

- When enabled, every call formats an argument string and appends a line under
  a process-global mutex; the cost is opt-in and absent when `TraceFile` is
  unset.
- The trace file may contain SQL statement text (which can include credentials
  in DDL or literals) and non-secret connection-string values; the operator
  must protect it like any diagnostic log. The driver creates no directory and
  sets no ACL.
- Calls whose handle does not resolve to a live environment (stale or bogus
  tokens, `SQL_INVALID_HANDLE`), `DriverConfig::load()` failures, and launch
  failures that roll back the environment are not traced.
- A relative `TraceFile` with an unknown DLL directory disables tracing.
- Two processes sharing one `TraceFile` path are not coordinated.
- A rotation failure drops a line; a line longer than the cap is truncated.
- The trace is Windows-only, like the host, and records the ODBC boundary, not
  wire frames or sidecar internals.

## Alternatives considered

- **Document `FLEX_ODBC_TRACE_FILE` and rely on the DM `SQL.LOG` only.**
  Rejected: the DM trace shows the DM's view, not the host's internal
  decisions, and direct-FFI callers have no DM trace; the reported gap is
  host-level diagnosis.
- **A DSN or connection-string switch.** Rejected: ADR 0007 decision 1a makes
  the driver key the sole production configuration source, ADR 0014 keeps the
  host out of `.dsn` files, and a connection-string key would be a second
  source and an application-visible surface.
- **An environment-variable switch.** Rejected: the driver key is the
  operator-controlled source; environment variables are inherited by arbitrary
  host processes and are the weakest delivery channel (ADR 0008 decision 3).
  `FLEX_ODBC_TRACE_FILE` stays the warning channel.
- **Trace to stderr.** Rejected: GUI hosts have no console, and the file is the
  operator's artifact; `FLEX_ODBC_TRACE_FILE` already covers warnings.
- **An unbounded file.** Rejected: a chatty application could fill the disk.
- **Multiple rotated backups.** Rejected: one backup bounds disk at `2 * cap`;
  more backups add complexity without a requirement.
- **Log wire frames or sidecar traffic.** Rejected: the sidecar owns its logs;
  the host trace is the ODBC boundary, and wire logging would duplicate and
  risk secrets.
- **Redact SQL literals.** Rejected: the statement text is the trace's primary
  diagnostic value, the reference defines no literal redaction, and the file is
  opt-in and operator-protected; the residual risk is documented.
- **A new time dependency for timestamps.** Rejected: a small pure UTC
  formatter avoids a dependency and `cargo deny` churn.

## References

- ADR 0007 — gRPC transport; decision 1a (registry-only configuration).
- ADR 0008 — TLS, token delivery, secret redaction, environment weakness.
- ADR 0014 — the host reads and writes no `.dsn`.
- ADR 0026 — sidecar launch stderr diagnostics; the host diagnostic line and
  `FLEX_ODBC_TRACE_FILE`.
- `docs/security-review.md` — the five-point reviewer checklist.
- `docs/deferred/open.md` `DEF-2026-12-20-driver-owned-call-trace-log` and
  `docs/deferred/archive/2026-12.md` — the reported gap.
- `sdk/src/trace.rs`, `sdk/src/config.rs`, `sdk/src/odbc/ffi/`,
  `sdk/src/odbc/auth/echo.rs`, `sdk/src/odbc/handles/env.rs` — the host code.
- `docs/developer/odbc-support.md`, `docs/developer/grpc-deployment.md`,
  `docs/developer/sidecar-guide.md` — the operator and developer docs.
