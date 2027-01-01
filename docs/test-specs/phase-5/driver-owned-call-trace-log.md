# Driver-owned ODBC call trace log (Phase 5)

Task: `driver-owned-call-trace-log`. This is a non-entrypoint diagnostic
feature, not an ODBC entrypoint: there is no SQL Server capture, no ODBC
function reference page, and no scenario/baseline work. The normative sources
are ADR 0030 and its grill notes, the related ADRs quoted below, and the
architect's frozen design. This spec adds no `ScenarioDefinition`, changes no
`function-baselines.json` / `query-baselines.json`, adds no `REQUIRED_SCENARIOS`
name, and changes no `PENDING_REPLAY` entry. The oracle is the host unit and
ABI tests listed here. `sdk/`, `proto/`, `samples/`, `scripts/`, `test-data/`,
and the ADRs are the coder's or the architect's; this spec is the tester's only
artifact.

## Reference

- `docs/adr/0030-driver-owned-call-trace-log.md` (ADR 0030) and
  `docs/adr/grill-notes/0030-driver-owned-call-trace-log-grill-notes.md` (the grill notes;
  a review record, not normative; all 34 challenges are resolved and the
  amendments are in the ADR text quoted below).
- ADR 0007 decision 1a (`docs/adr/0007-grpc-transport.md`): the resolved
  `ODBCINST.INI` driver key is the sole production configuration source;
  relative paths resolve against the DLL directory; the process CWD is never
  the base.
- ADR 0008 (`docs/adr/0008-grpc-auth.md`): TLS, token delivery, secret
  redaction, and the environment as the weakest delivery channel.
- ADR 0014 (`docs/adr/0014-file-dsns-savefile.md`): the host reads and writes
  no `.dsn` file.
- ADR 0032 (`docs/adr/0032-sidecar-launch-stderr-diagnostics.md`): sidecar
  launch stderr diagnostics; the host diagnostic line and
  `FLEX_ODBC_TRACE_FILE`.
- `docs/developer/security-review.md`: the five-point reviewer checklist.
- `docs/archive/deferred/open.md` `DEF-2026-12-20-driver-owned-call-trace-log` and
  `docs/archive/deferred/archive/2026-12.md` (the reported gap).
- The ODBC Programmer's Reference
  (https://learn.microsoft.com/en-us/sql/odbc/reference/odbc-programmer-s-reference?view=sql-server-ver17):
  the reference defines no driver-owned trace; the Driver Manager `SQL.LOG`
  trace is the standard tool. The reference's return-code and SQLSTATE
  meanings are already digested in the per-function specs and
  `.claude/rules/odbc-behavior.md`; this feature changes no ODBC behavior and
  introduces no SQLSTATE. No reference page is fetched.

## Reference digest

Verbatim from the sources above. Do not paraphrase.

### ADR 0030 decision 1 (verbatim)

> ### 1. Opt-in registry switch in the driver key
>
> The call trace is enabled by two `REG_SZ` values in the resolved
> `ODBCINST.INI` driver key (ADR 0007 decision 1a), read with the driver
> configuration at `SQLAllocHandle(ENV)`:
>
> | Value | Required | Shape |
> |---|---|---|
> | `TraceFile` | no | path to the call trace file; absent or empty disables the trace (the default) |
> | `TraceMaxBytes` | no | positive decimal byte cap for the active file; absent, empty, invalid, or non-positive is the default 10 MiB (10,485,760); a value below 1024 is clamped to 1024 and a value above 1 GiB (1,073,741,824) is clamped to 1 GiB |
>
> - **Registry-only, not DSN or connection string.** ADR 0007 decision 1a makes
>   the resolved driver key the sole production configuration source, and ADR
>   0014 keeps the host out of `.dsn` files. A DSN or connection-string switch
>   would be a second source and an application-visible surface. The driver key
>   is per-driver and operator-controlled, and needs no application change.
> - **Path rule.** `TraceFile` is absolute, or relative to the DLL directory
>   (`LoadedConfig.base`, the same base as other driver-key paths, ADR 0007
>   decision 1a). The process CWD is never the base. When the DLL directory is
>   unknown (empty base), a relative `TraceFile` disables tracing. The driver
>   creates no directory and sets no ACL; the operator creates the directory and
>   grants write access. The path is untrusted input: it is opened with
>   create+append and never interpolated into a command line or a log line.
> - **Read in both modes.** `TraceFile` and `TraceMaxBytes` are diagnostic
>   values, not transport values: they are read in launch and non-launch modes
>   alike (like `SqlDialect`).
> - **Diagnostic-only and best-effort.** Trace values never make a driver key
>   usable: `has_any_connection_value` ignores them, so a key carrying only
>   trace values is `NotFound`/`IM002`. They never cause `IM001`: a malformed
>   `TraceMaxBytes` falls back to the default, and a `TraceFile` that cannot be
>   opened, written, or rotated disables tracing for that call without changing
>   the return code, posting a diagnostic, or panicking. A trace setting must
>   never break connectivity.
> - **Per-environment switch.** The driver configuration is loaded at
>   `SQLAllocHandle(ENV)` as today; the trace configuration is installed on the
>   environment as soon as the configuration loads, before transport
>   establishment. A `DriverConfig::load()` error (`IM002` or an `IM001`
>   configuration defect) leaves no trace configuration, so that environment is
>   not traced. A loaded configuration that fails `grpc_client_plan` (`IM001`
>   material defect) or transport establishment (`08001`/`HY000`) keeps the trace
>   configuration on the host-only environment. A launch failure or `alloc_env`
>   rejection that rolls back the environment is not traced (a launch failure
>   already emits the ADR 0026 diagnostic line). `SQLAllocHandle(ENV)` is traced
>   when the environment is allocated: connected, or host-only after a loaded
>   configuration (`IM001` material defect, `08001`, `HY000`). A call whose
>   handle does not resolve to a live object of the expected type (a null,
>   stale, bogus, or freed token, or a handle of the wrong type) is not traced.
>   A call on a live handle that returns `SQL_INVALID_HANDLE` for an argument
>   reason is traced with `rc=SQL_INVALID_HANDLE` and the diagnostic handle's
>   SQLSTATE (or `-`).
> - **Setup schema for redaction.** The trace configuration carries the resolved
>   driver's setup schema parsed once at environment allocation from
>   `DriverConfig.setup_schema` (the same schema the setup engine uses); a
>   missing, unreadable, relative, or malformed schema falls back to the seven
>   reserved secret keys (decision 3). This avoids a per-call registry read.

### ADR 0030 decision 2 (verbatim)

> ### 2. One line per exported ODBC call
>
> Every exported entrypoint in `sdk/abi-tests/exported-symbols.txt` (all 92
> symbols, including the ODBC 2.x wrappers `SQLAllocEnv`, `SQLFreeEnv`,
> `SQLAllocConnect`, and `SQLFreeConnect`) writes one line after the call
> returns, under its own exported name. An exported wrapper that delegates to
> another exported entrypoint (`SQLCancel` → `SQLCancelHandle`, the 2.x wrappers
> → `SQLAllocHandle`/`SQLFreeHandle`) produces one line under the caller's name,
> never two: the inner bodies are factored into private `*_impl` functions so
> each exported entrypoint has exactly one trace wrapper.
>
> ```text
> <UTC timestamp> tid=<thread id> <FunctionName> handle=<kind>:<token> args=[<args>] rc=<return code> sqlstate=<SQLSTATE or ->
> ```
>
> - **Timestamp.** UTC ISO 8601 with milliseconds:
>   `YYYY-MM-DDTHH:MM:SS.mmmZ`, computed from `SystemTime::now()` with a small
>   pure civil-date conversion. No new dependency.
> - **Thread id.** Decimal OS thread id (Windows `GetCurrentThreadId`; `0` on
>   non-Windows).
> - **Function name.** The exported symbol name, for example `SQLExecDirect`.
> - **Handle.** `<kind>:<token>` where kind is `env`, `dbc`, `stmt`, `desc`, or
>   `none`, and token is the decimal handle token or `null` for
>   `SQL_NULL_HANDLE`. For `SQLAllocHandle`, the kind is the input handle's kind
>   (`none` for `SQL_HANDLE_ENV`); for `SQLFreeHandle`, `SQLCancelHandle`, and
>   `SQLEndTran`, the kind is the `HandleType` argument; `SQLCancel` logs
>   `stmt:<token>`; `SQLAllocConnect` logs `env:<token>`; `SQLFreeConnect` logs
>   `dbc:<token>`; `SQLFreeEnv` logs `env:<token>`; `SQLAllocEnv` logs `none`.
> - **Arguments.** Space-separated `key=value` pairs in the entrypoint's
>   argument order. Integers and enums are decimal. Pointers are `null` or
>   `ptr` (never the address). Strings are `"<escaped>"`, bounded to 512 bytes
>   of UTF-8 with `...` when truncated; `\\`, `\"`, `\n`, `\r`, `\t`, and other
>   ASCII control characters are escaped (`\xNN`), and non-ASCII UTF-8 is kept.
>   ANSI strings are decoded from the active code page with
>   `platform::decode_ansi` (lossy on invalid) and wide strings from UTF-16LE
>   before the 512-byte UTF-8 bound; the 512-byte scan counts bytes for ANSI and
>   `SQLWCHAR` units for wide. A null string pointer is `null`; an invalid
>   length is `invalid-length`.
> - **No pointer dereference by the formatter.** The trace formatter never
>   dereferences application pointers. String arguments are recorded by the
>   entrypoint after it has read and validated them, through a per-call trace
>   context; a string the entrypoint did not read (for example because a handle,
>   state, or argument gate rejected the call first) is logged as `ptr`/`null`
>   or `not-read`, never read by the trace. The one exception is the wrapper
>   reading `*OutputHandle` after a successful `SQLAllocHandle(ENV)` or
>   `SQLAllocEnv` allocation (the entrypoint wrote it) to find the new
>   environment and its trace configuration.
> - **Return code.** `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`,
>   `SQL_ERROR`, `SQL_INVALID_HANDLE`, `SQL_NEED_DATA`, or `SQL_<decimal>` for
>   any other value.
> - **SQLSTATE.** The five-character SQLSTATE of the first diagnostic record on
>   the call's diagnostic handle after the call, or `-` when there is none. The
>   diagnostic handle is the handle the entrypoint posts diagnostics to: the
>   handle argument for most calls; the parent handle for
>   `SQLAllocHandle(DBC/STMT/DESC)` and `SQLAllocConnect`; the target descriptor
>   for `SQLCopyDesc`; none for `SQLAllocHandle(ENV)` and `SQLAllocEnv`. For
>   calls that clear diagnostics at entry (most entrypoints), this is the call's
>   own record; for calls that do not clear (`SQLGetDiagRec`, `SQLGetDiagField`,
>   `SQLCancelHandle` during a connect, and the free calls), it may be a
>   pre-existing record. The wrapper holds the handle object (an `Arc`) across
>   the call so a freed handle's diagnostics remain readable for the line; the
>   environment, trace configuration, and diagnostic sink are captured before a
>   free.
> - **After the call.** The line is written after the call returns, including a
>   panic caught by the firewall. The trace wrapper sits outside
>   `guard_with_handle` and runs its formatting and writing inside its own
>   `catch_unwind` (or a panic-free path), so a trace defect never unwinds into
>   the host. A panic caught by `guard_with_handle` yields `rc=SQL_ERROR` and the
>   panic diagnostic's `HY000` when the handle has a diagnostic sink;
>   `SQLAllocHandle(ENV)` (no parent diagnostic) and the 2.x wrappers (which use
>   `guard`) have `sqlstate=-` on a panic. The trace write never changes the
>   return code.
> - **Host view.** The trace records the host's view of the ODBC boundary:
>   host-local validation, normalization, capability gates, state errors, and
>   sidecar-mapped errors all appear with the host's return code and SQLSTATE.
>   It does not record wire frames or sidecar internals.

### ADR 0030 decision 3 (verbatim)

> ### 3. Redaction: never log connection-string secrets, authentication, or bound values
>
> The trace never logs a connection-string secret, the `SQLConnect`
> authentication argument, a bound parameter value, `SQLPutData` data, or an
> output buffer. Statement text is logged as supplied and may contain
> credentials (for example a DDL password literal); the operator docs and the
> risks below state this explicitly.
>
> - **`SQLConnect`/`SQLConnectW` `Authentication`.** The formatter does not read
>   the buffer. It logs `auth=***` when the pointer is non-null and `auth=null`
>   when it is null.
> - **`SQLDriverConnect`/`SQLDriverConnectW` connection string.** The entrypoint
>   reads the full connection string (bounded by the entrypoint's cap,
>   `MAX_STRING_BYTES` = 1 MiB), redacts it, and notes the redacted form; the
>   trace truncates the redacted output to 512 bytes. A partial secret value is
>   never logged. The redactor is fail-closed: if the strict parse fails, it
>   logs `<unparseable>`; for a parsed string, it replaces every secret-valued
>   keyword's value with `***`, keeping keys, separators, and non-secret values.
>   The secret set is the union of the six `SAVEFILE` reserved keys (`PWD`,
>   `OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`,
>   `AccessToken`) and the four `REDACTED_KEYS` (`OAuth2AccessToken`,
>   `OAuth2RefreshToken`, `OAuth2ClientSecret`, `CertificatePassword`) — seven
>   unique keys including `CertificatePassword` — plus any keyword the resolved
>   driver's setup schema marks secret. This is a new trace redactor, not the
>   `SAVEFILE` omission rule: it replaces values with `***` rather than omitting
>   segments. The `OutConnectionString` output buffer is never read.
> - **Bound values and data.** `SQLBindParameter` never reads the bound value or
>   the indicator pointee; `SQLPutData` never reads the data buffer;
>   `SQLParamData` never dereferences `ValuePtrPtr`. The trace logs pointer
>   presence (`ptr`/`null`) and numeric arguments only.
> - **Output buffers.** Every getter, describe, fetch, catalog, and diagnostic
>   call logs output pointers as `ptr`/`null` and never reads them.
>   `SQLSetDescField`/`SQLSetDescFieldW` logs `rec=<n> field=<id>
>   value=<ptr|null> length=<n>` and never dereferences `ValuePtr`; numeric
>   field values are not logged (an explicitly accepted omission). `SQLSetPos`
>   logs only its four numeric arguments and never reads bound rowset buffers.
> - **Diagnostic text.** Only the five-character SQLSTATE is logged, never the
>   diagnostic message text.
> - **Statement text.** `SQLExecDirect`/`SQLExecDirectW`, `SQLPrepare`/
>   `SQLPrepareW`, and `SQLNativeSql`/`SQLNativeSqlW` log the statement text
>   bounded to 512 bytes with control characters escaped, as the application
>   supplied it (decoded from the entrypoint's code page or UTF-16LE). The trace
>   does not parse SQL or redact literals; the trace file is a sensitive
>   diagnostic artifact the operator must protect.
> - **Non-secret strings.** DSN, user name, cursor name, catalog/schema/table/
>   column filters, and the `SQLSetConnectAttr`/`SQLSetConnectAttrW`
>   `SQL_ATTR_CURRENT_CATALOG` input string are logged bounded and escaped.
>   `SQLGetConnectAttr`/`SQLGetConnectAttrW` logs the output pointer only.
> - **Attribute setters.** `SQLSetEnvAttr` logs `attr=<id> value=<decimal>` (the
>   value is an integer for every accepted attribute; `SQL_ATTR_CP_MATCH` is
>   `HYC00` and the entrypoint does not read the value for validation, but the
>   trace logs the scalar argument as passed). `SQLSetConnectAttr`/`SQLSetConnectAttrW`
>   logs `attr=<id> value=<decimal>` for the host-owned integer attributes,
>   `attr=<id> value="<text>"` for `SQL_ATTR_CURRENT_CATALOG` (the entrypoint
>   notes the validated string), and `attr=<id> value=<ptr|null> length=<n>` for
>   every other attribute (never dereferenced). `SQLSetStmtAttr`/
>   `SQLSetStmtAttrW` logs `attr=<id> value=<decimal>` for the host-owned integer
>   attributes and `attr=<id> value=<ptr|null> length=<n>` for every other
>   attribute (never dereferenced).
> - **Safe reads.** The trace formatter never dereferences application pointers;
>   the entrypoint notes validated strings through the per-call trace context.
>   The formatter runs only when tracing is enabled.

### ADR 0030 decision 4 (verbatim)

> ### 4. Bounded file with single-backup rotation
>
> - **Line bound.** Each line is at most 4096 bytes including the newline, and
>   at most `TraceMaxBytes`. A longer line is truncated at a UTF-8 character
>   boundary and ends with `...` before the newline.
> - **Rotation.** The writer opens the file per line (create+append), writes the
>   line, and closes it. Before writing, if the active file is non-empty and
>   `size + line.len() > cap` (using saturating or checked arithmetic), the
>   writer rotates: it removes an existing `<path>.1` (ignoring not-found) and
>   renames `<path>` to `<path>.1`. If either step fails, the line is dropped
>   rather than exceeding the cap. The backup is not rotated further; the next
>   rotation replaces it. Total disk usage is at most `2 * cap` (active file plus
>   one backup).
> - **Concurrency.** A process-global mutex serializes the size check, rotation,
>   and append so concurrent calls do not interleave lines or race rotation. The
>   mutex is held only for the file write, never across an ODBC call or while
>   holding a handle or registry lock; a poisoned mutex is recovered. A file
>   error is ignored. The mutex is per process: two processes sharing one
>   `TraceFile` path are not coordinated (lines may interleave and rotation may
>   race); the operator gives each process its own file or accepts the risk.
> - **Lazy creation.** The file is created on the first traced call; no file is
>   created when tracing is off.

### ADR 0030 decision 5 (verbatim)

> ### 5. Interaction with `FLEX_ODBC_TRACE_FILE` and the DM `SQL.LOG`
>
> - **`FLEX_ODBC_TRACE_FILE` stays the host-warning channel.** It is the
>   environment-variable override for `crate::trace::warn` (launch,
>   teardown-notice, `SQLAllocHandle(ENV)`, idle-timer, module-pin,
>   setup-provider, and test-only trust-root failures): best-effort, append-only,
>   no rotation, stderr when unset. `docs/developer/odbc-support.md` documents it
>   for users; `docs/developer/grpc-deployment.md` already references it and
>   gains the registry table rows. It is independent of `TraceFile`: setting
>   `TraceFile` does not redirect warning lines, and setting
>   `FLEX_ODBC_TRACE_FILE` does not enable the call trace. If both name the same
>   file, both append and the call trace's rotation may rename the file under
>   the warning channel; use separate files.
> - **The DM `SQL.LOG` remains the standard DM-level trace.** It is enabled, for
>   example, through ODBC Administrator Tracing, the `[ODBC]` `Trace`/`TraceFile`
>   keys in `ODBC.INI`, `SQLSetConnectAttr` `SQL_ATTR_TRACE`, or
>   `ODBCSharedTraceFlag`; it shows the DM's view (including DM thunking and
>   DM-screened calls) and is unavailable to direct-FFI callers. The
>   driver-owned trace complements it: it records the host's view of every
>   exported entrypoint, including host-local calls that never reach the sidecar.
>   The driver does not read or write `SQL.LOG`; the two can be enabled together.
>   The driver-owned trace does not replace the DM trace and does not match its
>   format.
> - **Documentation.** `docs/developer/odbc-support.md` gains a "Diagnostics and
>   tracing" section (the two registry values, the line format, redaction,
>   rotation, `FLEX_ODBC_TRACE_FILE`, and the DM `SQL.LOG` relationship);
>   `docs/developer/grpc-deployment.md`'s registry value table gains `TraceFile`
>   and `TraceMaxBytes`; `docs/developer/sidecar-guide.md` notes the host call
>   trace alongside the sidecar stderr logs. `docs/archive/deferred/open.md` removes
>   `DEF-2026-12-20-driver-owned-call-trace-log` and the archive entry is marked
>   resolved.

### ADR 0030 decision 6 (verbatim)

> ### 6. Implementation boundaries and tests
>
> - `sdk/src/trace.rs`: `TraceConfig` (file, max bytes, parsed setup schema),
>   the writer mutex, line bounding and escaping, the UTC timestamp, rotation,
>   `write_call_line`, the per-call trace context (thread-local), and the
>   `note_text`/`note_connection_string` hooks; `warn` is unchanged.
> - `sdk/src/config.rs`: `TraceFile` and `TraceMaxBytes` registry values,
>   `DriverConfig` fields, relative path resolution against `base`, lenient
>   parsing; trace values do not count as connection values.
> - `sdk/src/odbc/handles/env.rs`: install the trace configuration at
>   `establish_sidecar` (including the parsed setup schema) and expose it.
> - `sdk/src/odbc/auth/echo.rs`: a trace connection-string redactor (fail-closed
>   strict parse; the seven reserved keys plus schema-marked secrets to `***`;
>   keys, separators, and non-secret values kept).
> - `sdk/src/odbc/ffi/`: the trace wrapper (outside `guard_with_handle`,
>   panic-safe) and per-entrypoint argument formatters; every exported entrypoint
>   traced under its own name; delegating wrappers call private `*_impl`
>   functions so each exported call emits exactly one line; entrypoints note
>   validated strings through the trace context.
> - `sdk/src/platform/`: `current_thread_id()` (Windows `GetCurrentThreadId`;
>   `0` elsewhere).
> - Tests: the tester authors `docs/test-specs/phase-5/driver-owned-call-trace-log.md`
>   before implementation; it lists the required unit and ABI tests (line format,
>   escaping, truncation, rotation, redaction sentinels including malformed
>   connection strings, return code and SQLSTATE, trace off by default,
>   configuration parsing, `FLEX_ODBC_TRACE_FILE` independence, the
>   invalid-handle limitation, the `SQLAllocHandle(ENV)`/`SQLFreeHandle(ENV)`
>   capture order, one line per delegating wrapper, and concurrency). No baseline
>   scenario, capture, `REQUIRED_SCENARIOS`, or replay change.
> - Out of scope: the wire protocol, `proto/`, sidecars, installer, test-data
>   baselines, and any ODBC behavior change. No new dependency.

### ADR 0030 Consequences, negative and risks (verbatim)

> **Negative and risks.**
>
> - When enabled, every call formats an argument string and appends a line under
>   a process-global mutex; the cost is opt-in and absent when `TraceFile` is
>   unset.
> - The trace file may contain SQL statement text (which can include credentials
>   in DDL or literals) and non-secret connection-string values; the operator
>   must protect it like any diagnostic log. The driver creates no directory and
>   sets no ACL.
> - Calls whose handle does not resolve to a live environment (stale or bogus
>   tokens, `SQL_INVALID_HANDLE`), `DriverConfig::load()` failures, and launch
>   failures that roll back the environment are not traced.
> - A relative `TraceFile` with an unknown DLL directory disables tracing.
> - Two processes sharing one `TraceFile` path are not coordinated.
> - A rotation failure drops a line; a line longer than the cap is truncated.
> - The trace is Windows-only, like the host, and records the ODBC boundary, not
>   wire frames or sidecar internals.

### ADR 0030 Alternatives considered (verbatim)

> - **Document `FLEX_ODBC_TRACE_FILE` and rely on the DM `SQL.LOG` only.**
>   Rejected: the DM trace shows the DM's view, not the host's internal
>   decisions, and direct-FFI callers have no DM trace; the reported gap is
>   host-level diagnosis.
> - **A DSN or connection-string switch.** Rejected: ADR 0007 decision 1a makes
>   the driver key the sole production configuration source, ADR 0014 keeps the
>   host out of `.dsn` files, and a connection-string key would be a second
>   source and an application-visible surface.
> - **An environment-variable switch.** Rejected: the driver key is the
>   operator-controlled source; environment variables are inherited by arbitrary
>   host processes and are the weakest delivery channel (ADR 0008 decision 3).
>   `FLEX_ODBC_TRACE_FILE` stays the warning channel.
> - **Trace to stderr.** Rejected: GUI hosts have no console, and the file is the
>   operator's artifact; `FLEX_ODBC_TRACE_FILE` already covers warnings.
> - **An unbounded file.** Rejected: a chatty application could fill the disk.
> - **Multiple rotated backups.** Rejected: one backup bounds disk at `2 * cap`;
>   more backups add complexity without a requirement.
> - **Log wire frames or sidecar traffic.** Rejected: the sidecar owns its logs;
>   the host trace is the ODBC boundary, and wire logging would duplicate and
>   risk secrets.
> - **Redact SQL literals.** Rejected: the statement text is the trace's primary
>   diagnostic value, the reference defines no literal redaction, and the file is
>   opt-in and operator-protected; the residual risk is documented.
> - **A new time dependency for timestamps.** Rejected: a small pure UTC
>   formatter avoids a dependency and `cargo deny` churn.

### ADR 0030 Context, ODBC reference points (verbatim)

> The ODBC reference defines no driver-owned trace; it is a driver-defined
> diagnostic feature, and the DM trace is the standard tool.

> Call-level tracing today comes only from the Windows Driver Manager (`SQL.LOG`),
> which shows the DM's view — including DM thunking and DM-screened calls — and
> not the host's internal decisions, and is unavailable to direct-FFI callers
> (the ABI tests and the harness call the DLL directly).

### ADR 0007 decision 1a (verbatim, relevant bullets)

> The resolved driver key is the sole production configuration source. There is
> no `driver.properties`, no `FLEX_ODBC_CONFIG`, and no property-file parser.
> Every former property key is a `REG_SZ` value under that key:
>
> - The base is `HKLM\SOFTWARE\ODBC\ODBCINST.INI` in the 64-bit view. A
>   test/deployment override, `FLEX_ODBC_ODBCINST_ROOT`, names a registry path
>   relative to `HKCU` and is used only by the test tiers; production never sets
>   it. It mirrors `FLEX_ODBC_ODBCINI_ROOT` and needs no elevation.
> - Relative `SidecarCommand` programs and TLS/token material paths resolve
>   against the DLL directory, since no property file supplies a directory.
>   The process CWD is never used.
> - Secret material stays in files: `TransportTokenFile` and the TLS values are
>   paths. A literal token or an environment-variable token name is not a
>   registry value (ADR 0008 decision 3).

### ADR 0008 decision 3 (verbatim, relevant paragraph)

> The former `transport.token` (a literal token string) and `transport.token.env`
> (the name of an environment variable) sources are removed. A literal secret
> does not belong in `ODBCINST.INI`, which is machine-readable and usually
> world-readable, and the environment is the weakest delivery channel (ADR 0007
> decision 4).

### ADR 0026, host-warning channel (verbatim, relevant sentence)

> the launcher emits one diagnostic through `crate::trace::warn` (the host's
> stderr by default; the `FLEX_ODBC_TRACE_FILE` host-warning file channel when
> set, an operator-settable override)

### Grill notes outcome (verbatim)

> 34 challenges: 34 resolved, 0 partial, 0 open.

The grill notes are a review record, not normative. The amendments G1-G34 are
incorporated in the ADR decisions quoted above; the durable decisions are the
ADR text.

## Behavior rule

**Diagnostic contract (ADR 0030).** The call trace is an opt-in, per-driver,
per-environment diagnostic of the host's ODBC boundary. It is enabled by two
`REG_SZ` values in the resolved `ODBCINST.INI` driver key, read with the driver
configuration at `SQLAllocHandle(ENV)`. It records one line per exported ODBC
call after the call returns, with the host's return code and SQLSTATE, and it
never changes ODBC behavior, posts a diagnostic, or panics. It is independent
of the `FLEX_ODBC_TRACE_FILE` host-warning channel and complements the Driver
Manager `SQL.LOG`; it does not replace or match the DM trace.

### Registry values and path rule

| Value | Required | Shape |
|---|---|---|
| `TraceFile` | no | path to the call trace file; absent or empty disables the trace (the default) |
| `TraceMaxBytes` | no | positive decimal byte cap for the active file; absent, empty, invalid, or non-positive is the default 10 MiB (10,485,760); a value below 1024 is clamped to 1024 and a value above 1 GiB (1,073,741,824) is clamped to 1 GiB |

- **Registry-only.** The values are read from the resolved `ODBCINST.INI`
  driver key (ADR 0007 decision 1a), not from a DSN, a connection string, or an
  environment variable. A DSN or connection-string `TraceFile`/`TraceMaxBytes`
  has no effect. `FLEX_ODBC_TRACE_FILE` does not enable the call trace.
- **Read in both modes.** `TraceFile` and `TraceMaxBytes` are diagnostic values,
  not transport values: they are read in launch and non-launch modes alike
  (like `SqlDialect`).
- **Path rule.** `TraceFile` is absolute, or relative to the DLL directory
  (`LoadedConfig.base`, the same base as other driver-key paths). The process
  CWD is never the base. When the DLL directory is unknown (empty base), a
  relative `TraceFile` disables tracing. The driver creates no directory and
  sets no ACL; the operator creates the directory and grants write access. The
  path is untrusted input: it is opened with create+append and never
  interpolated into a command line or a log line.
- **Diagnostic-only and best-effort.** Trace values never make a driver key
  usable: `has_any_connection_value` ignores them, so a key carrying only trace
  values is `NotFound`/`IM002`. They never cause `IM001`: a malformed
  `TraceMaxBytes` falls back to the default, and a `TraceFile` that cannot be
  opened, written, or rotated disables tracing for that call without changing
  the return code, posting a diagnostic, or panicking. A trace setting must
  never break connectivity.
- **Per-environment switch.** The driver configuration is loaded at
  `SQLAllocHandle(ENV)`; the trace configuration is installed on the environment
  as soon as the configuration loads, before transport establishment. A
  `DriverConfig::load()` error (`IM002` or an `IM001` configuration defect)
  leaves no trace configuration, so that environment is not traced. A loaded
  configuration that fails `grpc_client_plan` (`IM001` material defect) or
  transport establishment (`08001`/`HY000`) keeps the trace configuration on the
  host-only environment. A launch failure or `alloc_env` rejection that rolls
  back the environment is not traced (a launch failure already emits the ADR
  0026 diagnostic line). `SQLAllocHandle(ENV)` is traced when the environment is
  allocated: connected, or host-only after a loaded configuration (`IM001`
  material defect, `08001`, `HY000`). A call whose handle does not resolve to a
  live object of the expected type (a null, stale, bogus, or freed token, or a
  handle of the wrong type) is not traced. A call on a live handle that returns
  `SQL_INVALID_HANDLE` for an argument reason (for example
  `SQLAllocHandle(DBC)` with a live environment and a null output handle) is
  traced with `rc=SQL_INVALID_HANDLE` and the diagnostic handle's SQLSTATE (or
  `-`).
- **Setup schema for redaction.** The trace configuration carries the resolved
  driver's setup schema parsed once at environment allocation from
  `DriverConfig.setup_schema` (the same schema the setup engine uses); a
  missing, unreadable, relative, or malformed schema falls back to the seven
  reserved secret keys. This avoids a per-call registry read.

### Line format

```text
<UTC timestamp> tid=<thread id> <FunctionName> handle=<kind>:<token> args=[<args>] rc=<return code> sqlstate=<SQLSTATE or ->
```

- **Timestamp.** UTC ISO 8601 with milliseconds: `YYYY-MM-DDTHH:MM:SS.mmmZ`,
  computed from `SystemTime::now()` with a small pure civil-date conversion. No
  new dependency.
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
- **Arguments.** Space-separated `key=value` pairs in the entrypoint's argument
  order. Integers and enums are decimal. Pointers are `null` or `ptr` (never the
  address). Strings are `"<escaped>"`, bounded to 512 bytes of UTF-8 with `...`
  when truncated; `\\`, `\"`, `\n`, `\r`, `\t`, and other ASCII control
  characters are escaped (`\xNN`), and non-ASCII UTF-8 is kept. ANSI strings are
  decoded from the active code page with `platform::decode_ansi` (lossy on
  invalid) and wide strings from UTF-16LE before the 512-byte UTF-8 bound; the
  512-byte scan counts bytes for ANSI and `SQLWCHAR` units for wide. A null
  string pointer is `null`; an invalid length is `invalid-length`.
- **No pointer dereference by the formatter.** The trace formatter never
  dereferences application pointers. String arguments are recorded by the
  entrypoint after it has read and validated them, through a per-call trace
  context; a string the entrypoint did not read (for example because a handle,
  state, or argument gate rejected the call first) is logged as `ptr`/`null` or
  `not-read`, never read by the trace. The one exception is the wrapper reading
  `*OutputHandle` after a successful `SQLAllocHandle(ENV)` or `SQLAllocEnv`
  allocation (the entrypoint wrote it) to find the new environment and its trace
  configuration.
- **Return code.** `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`,
  `SQL_ERROR`, `SQL_INVALID_HANDLE`, `SQL_NEED_DATA`, or `SQL_<decimal>` for any
  other value (the decimal `i16`, including a negative sign).
- **SQLSTATE.** The five-character SQLSTATE of the first diagnostic record on
  the call's diagnostic handle after the call, or `-` when there is none. The
  diagnostic handle is the handle the entrypoint posts diagnostics to: the
  handle argument for most calls; the parent handle for
  `SQLAllocHandle(DBC/STMT/DESC)` and `SQLAllocConnect`; the target descriptor
  for `SQLCopyDesc`; none for `SQLAllocHandle(ENV)` and `SQLAllocEnv`. For calls
  that clear diagnostics at entry (most entrypoints), this is the call's own
  record; for calls that do not clear (`SQLGetDiagRec`, `SQLGetDiagField`,
  `SQLCancelHandle` during a connect, and the free calls), it may be a
  pre-existing record. The wrapper holds the handle object (an `Arc`) across the
  call so a freed handle's diagnostics remain readable for the line; the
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
  sidecar-mapped errors all appear with the host's return code and SQLSTATE. It
  does not record wire frames or sidecar internals.

### Argument formatting and redaction

- **`SQLConnect`/`SQLConnectW` `Authentication`.** The formatter does not read
  the buffer. It logs `auth=***` when the pointer is non-null and `auth=null`
  when it is null. The DSN and user name are logged bounded and escaped.
- **`SQLDriverConnect`/`SQLDriverConnectW` connection string.** The entrypoint
  reads the full connection string (bounded by `MAX_STRING_BYTES` = 1 MiB),
  redacts it, and notes the redacted form; the trace truncates the redacted
  output to 512 bytes. A partial secret value is never logged. The redactor is
  fail-closed: if the strict parse fails, it logs `<unparseable>`; for a parsed
  string, it replaces every secret-valued keyword's value with `***`, keeping
  keys, separators, and non-secret values. The secret set is the union of the
  six `SAVEFILE` reserved keys (`PWD`, `OAuth2ClientSecret`,
  `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`, `AccessToken`) and the
  four `REDACTED_KEYS` (`OAuth2AccessToken`, `OAuth2RefreshToken`,
  `OAuth2ClientSecret`, `CertificatePassword`) — seven unique keys including
  `CertificatePassword` — plus any keyword the resolved driver's setup schema
  marks secret. This is a new trace redactor, not the `SAVEFILE` omission rule:
  it replaces values with `***` rather than omitting segments. The
  `OutConnectionString` output buffer is never read.
- **Bound values and data.** `SQLBindParameter` never reads the bound value or
  the indicator pointee; `SQLPutData` never reads the data buffer;
  `SQLParamData` never dereferences `ValuePtrPtr`. The trace logs pointer
  presence (`ptr`/`null`) and numeric arguments only.
- **Output buffers.** Every getter, describe, fetch, catalog, and diagnostic
  call logs output pointers as `ptr`/`null` and never reads them.
  `SQLSetDescField`/`SQLSetDescFieldW` logs `rec=<n> field=<id>
  value=<ptr|null> length=<n>` and never dereferences `ValuePtr`; numeric field
  values are not logged (an explicitly accepted omission). `SQLSetPos` logs only
  its four numeric arguments and never reads bound rowset buffers.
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
  trace logs the scalar argument as passed). `SQLSetConnectAttr`/`SQLSetConnectAttrW` logs
  `attr=<id> value=<decimal>` for the host-owned integer attributes,
  `attr=<id> value="<text>"` for `SQL_ATTR_CURRENT_CATALOG` (the entrypoint
  notes the validated string), and `attr=<id> value=<ptr|null> length=<n>` for
  every other attribute (never dereferenced). `SQLSetStmtAttr`/
  `SQLSetStmtAttrW` logs `attr=<id> value=<decimal>` for the host-owned integer
  attributes and `attr=<id> value=<ptr|null> length=<n>` for every other
  attribute (never dereferenced).
- **Safe reads.** The trace formatter never dereferences application pointers;
  the entrypoint notes validated strings through the per-call trace context. The
  formatter runs only when tracing is enabled.

### Bounded file and rotation

- **Line bound.** Each line is at most 4096 bytes including the newline, and at
  most `TraceMaxBytes`. A longer line is truncated at a UTF-8 character boundary
  and ends with `...` before the newline.
- **Rotation.** The writer opens the file per line (create+append), writes the
  line, and closes it. Before writing, if the active file is non-empty and
  `size + line.len() > cap` (using saturating or checked arithmetic), the writer
  rotates: it removes an existing `<path>.1` (ignoring not-found) and renames
  `<path>` to `<path>.1`. If either step fails, the line is dropped rather than
  exceeding the cap. The backup is not rotated further; the next rotation
  replaces it. Total disk usage is at most `2 * cap` (active file plus one
  backup).
- **Concurrency.** A process-global mutex serializes the size check, rotation,
  and append so concurrent calls do not interleave lines or race rotation. The
  mutex is held only for the file write, never across an ODBC call or while
  holding a handle or registry lock; a poisoned mutex is recovered. A file error
  is ignored. The mutex is per process: two processes sharing one `TraceFile`
  path are not coordinated (lines may interleave and rotation may race); the
  operator gives each process its own file or accepts the risk.
- **Lazy creation.** The file is created on the first traced call; no file is
  created when tracing is off.

### `FLEX_ODBC_TRACE_FILE` and the DM `SQL.LOG`

- **`FLEX_ODBC_TRACE_FILE` stays the host-warning channel.** It is the
  environment-variable override for `crate::trace::warn` (launch,
  teardown-notice, `SQLAllocHandle(ENV)`, idle-timer, module-pin,
  setup-provider, and test-only trust-root failures): best-effort, append-only,
  no rotation, stderr when unset. It is independent of `TraceFile`: setting
  `TraceFile` does not redirect warning lines, and setting
  `FLEX_ODBC_TRACE_FILE` does not enable the call trace. If both name the same
  file, both append and the call trace's rotation may rename the file under the
  warning channel; use separate files.
- **The DM `SQL.LOG` remains the standard DM-level trace.** It is enabled, for
  example, through ODBC Administrator Tracing, the `[ODBC]` `Trace`/`TraceFile`
  keys in `ODBC.INI`, `SQLSetConnectAttr` `SQL_ATTR_TRACE`, or
  `ODBCSharedTraceFlag`; it shows the DM's view (including DM thunking and
  DM-screened calls) and is unavailable to direct-FFI callers. The driver-owned
  trace complements it: it records the host's view of every exported entrypoint,
  including host-local calls that never reach the sidecar. The driver does not
  read or write `SQL.LOG`; the two can be enabled together. The driver-owned
  trace does not replace the DM trace and does not match its format.

### Error and edge behavior

- **Best-effort.** A trace write never changes the return code, never posts a
  diagnostic, and never panics; a trace defect never unwinds into the host.
- **Malformed `TraceMaxBytes`.** Absent, empty, invalid, or non-positive falls
  back to the default 10 MiB; it never causes `IM001`.
- **Unopenable/unwritable/unrotatable `TraceFile`.** Tracing is disabled for
  that call; the return code, SQLSTATE, and diagnostics are unchanged; no panic.
- **Rotation failure.** The line is dropped rather than exceeding the cap.
- **Line longer than the cap.** Truncated at a UTF-8 character boundary and ends
  with `...` before the newline.
- **Two processes sharing one `TraceFile` path.** Not coordinated; lines may
  interleave and rotation may race.
- **Relative `TraceFile` with an unknown DLL directory.** Tracing is disabled.
- **Windows-only.** The trace is Windows-only, like the host.
- **No new dependency, no wire/proto/sidecar/installer/test-data change, no ODBC
  behavior change, no new SQLSTATE.**
- **Not traced.** `DriverConfig::load()` failures, launch failures that roll
  back the environment, `alloc_env` rejections that roll back the environment,
  and calls whose handle does not resolve to a live environment.
- **Statement text residual risk.** Statement text is logged as supplied and may
  contain credentials (for example a DDL password literal); the operator must
  protect the trace file. The driver creates no directory and sets no ACL.

## API contract

The coder implements the ADR 0030 decision 6 boundaries. The names below are the
contract the unit tests use; private helper names may be adjusted only if the
observable contract and the tests in this spec stay intact.

- `sdk/src/trace.rs`:
  - `TraceConfig` carrying the resolved trace file path (`Option<PathBuf>`), the
    effective max bytes (`usize`, default 10,485,760, clamped to
    `1024..=1_073_741_824`), and the parsed setup schema (`Option<Schema>`).
  - The process-global writer mutex, line bounding and escaping, the UTC
    timestamp formatter, rotation, and `write_call_line`.
  - The per-call trace context (thread-local) with `note_text` and
    `note_connection_string` hooks; the context is cleared between calls.
  - `warn` is unchanged: it reads `FLEX_ODBC_TRACE_FILE` (append, create, no
    rotation) or writes to stderr, and never reads `TraceConfig`.
- `sdk/src/config.rs`:
  - `TraceFile` and `TraceMaxBytes` registry values, `DriverConfig` fields,
    relative path resolution against `LoadedConfig.base`, lenient parsing;
    trace values do not count as connection values.
- `sdk/src/odbc/handles/env.rs`:
  - Install the trace configuration at `establish_sidecar` (including the parsed
    setup schema) and expose it on the environment.
- `sdk/src/odbc/auth/echo.rs`:
  - A trace connection-string redactor: fail-closed strict parse; the seven
    reserved keys plus schema-marked secrets to `***`; keys, separators, and
    non-secret values kept; the full string is redacted before the 512-byte
    trace truncation.
- `sdk/src/odbc/ffi/`:
  - The trace wrapper (outside `guard_with_handle`, panic-safe) and
    per-entrypoint argument formatters; every exported entrypoint traced under
    its own name; delegating wrappers call private `*_impl` functions so each
    exported call emits exactly one line; entrypoints note validated strings
    through the trace context.
- `sdk/src/platform/`:
  - `current_thread_id()` (Windows `GetCurrentThreadId`; `0` elsewhere).
- Tests: this spec; no baseline scenario, capture, `REQUIRED_SCENARIOS`, or
  replay change.

## Required test matrix

One line per test. Names are required intents; the coder may adjust names. All
tests are native Rust tests (Windows host); none is a baseline scenario or
replay case. Unit tests live inline in the domain module they test (D16); ABI
tests live in the new flat domain-named file `sdk/abi-tests/tests/call_trace.rs`.
Use `tempfile` for trace files and `DriverConfigFixture` / `EnvGuard` for the
ABI tests; restore `FLEX_ODBC_TRACE_FILE` and `FLEX_ODBC_ODBCINST_ROOT` on drop.
Never print a raw connection string, DSN, or secret sentinel in a failure
message.

### `sdk/src/trace.rs` (unit tests)

- `call_line_has_the_exact_field_order_and_separators` — a fixed timestamp,
  thread id, function name, handle, args, return code, and SQLSTATE produce the
  exact string `<ts> tid=<tid> SQLSetEnvAttr handle=env:7 args=[attr=200 value=3] rc=SQL_SUCCESS sqlstate=-`; one trailing `\n`, no `\r`.
- `timestamp_is_utc_iso8601_with_milliseconds` — `format_timestamp` for epoch 0
  is `1970-01-01T00:00:00.000Z`; a leap day, a post-2038 date, and a millisecond
  boundary are correct; `SystemTime::now()` matches
  `^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$`; no new dependency.
- `thread_id_is_decimal_and_windows_nonzero` — `current_thread_id()` is nonzero
  on Windows and equals `GetCurrentThreadId`; on non-Windows it is `0`
  (cfg-gated).
- `handle_kind_and_token_format` — `env:7`, `dbc:8`, `stmt:9`, `desc:10`,
  `none:null`, `stmt:null`; `SQL_NULL_HANDLE` is `null`; the token is decimal.
- `handle_kind_rules_for_alloc_free_cancel_and_endtran` — `SQLAllocHandle` uses
  the input handle kind (`none` for `SQL_HANDLE_ENV`, `env` for DBC, `dbc` for
  STMT/DESC); `SQLFreeHandle`, `SQLCancelHandle`, and `SQLEndTran` use the
  `HandleType` argument; `SQLCancel` logs `stmt:<token>`; `SQLAllocConnect` logs
  `env:<token>`; `SQLFreeConnect` logs `dbc:<token>`; `SQLFreeEnv` logs
  `env:<token>`; `SQLAllocEnv` logs `none`.
- `return_code_names_and_unknown_decimal` — `SQL_SUCCESS`,
  `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`, `SQL_ERROR`, `SQL_INVALID_HANDLE`,
  `SQL_NEED_DATA`; any other value is `SQL_<decimal>` (for example `SQL_42`,
  `SQL_-7`).
- `sqlstate_is_five_chars_or_dash` — a five-character SQLSTATE is logged; no
  record is `-`; only the first record is used; the message text is never
  logged.
- `string_escaping_covers_backslash_quote_newline_cr_tab_and_controls` — `\\`,
  `\"`, `\n`, `\r`, `\t`, `\x00`, `\x1b`, `\x7f`; non-ASCII UTF-8 (`é`,
  `日本語`, an emoji) is kept; no raw control character appears.
- `string_is_quoted_and_bounded_to_512_utf8_bytes` — a 600-byte ASCII string is
  truncated to 512 bytes plus `...` inside the quotes; a multi-byte string is
  truncated at a UTF-8 character boundary and never splits a character; the
  result is valid UTF-8.
- `ansi_string_is_decoded_lossily_before_bounding` — invalid ANSI bytes become
  U+FFFD via `platform::decode_ansi`; no panic; the decoded text is logged.
- `wide_string_is_decoded_from_utf16le_before_bounding` — UTF-16LE units decode
  to UTF-8; a surrogate pair is kept; a lone surrogate is handled without panic;
  the 512-unit bound counts `SQLWCHAR` units.
- `null_string_pointer_logs_null_and_invalid_length_logs_invalid_length` — a
  null pointer is `null`; a negative length other than `SQL_NTS` is
  `invalid-length`; `SQL_NTS` scans to NUL bounded.
- `unread_string_logs_ptr_null_or_not_read` — a string the entrypoint did not
  read (a gate rejected the call first) is logged `ptr`/`null` or `not-read`,
  never dereferenced.
- `formatter_never_dereferences_application_pointers` — a non-null invalid
  pointer (for example `0x1` or a dangling pointer) is logged `ptr` without
  being read; no crash.
- `per_call_trace_context_notes_validated_strings_and_clears_between_calls` —
  `note_text`/`note_connection_string` store the validated string for the
  current call; the formatter uses the noted value; the context is cleared after
  the call; two threads do not see each other's notes.
- `formatter_runs_only_when_tracing_is_enabled` — with no trace config, the
  formatter is not invoked and no file is created.
- `line_is_bounded_to_4096_bytes_including_newline` — a line longer than 4096
  bytes is truncated at a UTF-8 character boundary, ends with `...` before `\n`,
  and is at most 4096 bytes including the newline.
- `line_is_bounded_to_trace_max_bytes` — with `TraceMaxBytes` = 1024, a longer
  line is at most 1024 bytes including the newline and ends with `...` before
  `\n`; the effective cap is `min(4096, TraceMaxBytes)`.
- `line_truncation_never_splits_a_utf8_character` — a multi-byte character at
  the boundary is not split; the truncated line is valid UTF-8 and ends with
  `...`.
- `writer_creates_the_file_lazily_on_the_first_traced_call` — no file before the
  first `write_call_line`; the file exists after; a missing parent directory is
  not created and the write is ignored.
- `writer_opens_appends_and_closes_per_line` — two writes append two lines; the
  file is not held open between writes (it can be renamed or deleted on
  Windows); the writer opens with create+append.
- `rotation_removes_existing_backup_and_renames_active` — pre-create `<path>`
  and `<path>.1`; a line that would exceed the cap rotates: `<path>.1` holds the
  old active content, `<path>` holds the new line, and the old backup is gone.
- `rotation_ignores_a_missing_backup` — no `<path>.1`; rotation renames the
  active file to `.1` and writes the new line; no error.
- `rotation_failure_drops_the_line_rather_than_exceeding_the_cap` — make the
  rename fail (for example `<path>.1` is a directory); the line is dropped, the
  active file does not exceed the cap, and there is no panic.
- `rotation_does_not_rotate_an_empty_active_file` — an empty active file with a
  line larger than the cap does not create `.1`; the active file holds the
  truncated line.
- `rotation_uses_saturating_or_checked_arithmetic` — a huge size or line length
  (for example `usize::MAX`) does not overflow; the check treats it as exceeding
  the cap and rotates or drops; no panic.
- `total_disk_usage_is_at_most_twice_the_cap` — after many rotations, the active
  file and `.1` are each at most `cap`; total at most `2 * cap`.
- `backup_is_not_rotated_further_and_the_next_rotation_replaces_it` — after two
  rotations, `.1` is the previous active; no `.2` file exists.
- `file_error_is_ignored` — an unwritable path (a directory as the file path, or
  a read-only file) makes `write_call_line` return without panic or diagnostic.
- `poisoned_writer_mutex_is_recovered` — poison the process-global writer mutex
  (panic in a thread while holding it), then write a line; the write succeeds
  and the line is present.
- `concurrent_writes_do_not_interleave_lines` — N threads each write M lines;
  the file has N*M complete lines matching the format; no torn or interleaved
  lines.
- `concurrent_rotation_keeps_the_file_bounded` — N threads write lines with a
  small cap; after all writes, the active file and `.1` are each at most `cap`;
  every line is complete; no panic.
- `writer_mutex_is_not_held_across_the_odbc_call` — a test seam or a blocking
  mock call proves the writer mutex is acquired only inside `write_call_line`,
  after the entrypoint body returns: a traced call that blocks in its body does
  not prevent another thread from writing a trace line, and a trace write does
  not hold the handle or registry lock.
- `trace_config_absent_or_empty_disables_tracing` — no file or an empty path is
  disabled; `write_call_line` does nothing; no file is created.
- `trace_config_max_bytes_defaults_and_clamps` — absent/empty/invalid/non-positive
  is 10,485,760; below 1024 is 1024; above 1,073,741,824 is 1,073,741,824; a
  valid decimal is used.
- `trace_config_carries_the_parsed_setup_schema` — `TraceConfig` holds
  `Option<Schema>`; the redactor uses it; a missing schema falls back to the
  seven reserved keys.
- `warn_is_unchanged_and_independent_of_trace_config` — `warn` writes to
  `FLEX_ODBC_TRACE_FILE` when set (append, create, no rotation) and to stderr
  otherwise; it does not read `TraceConfig`; setting `TraceFile` does not
  redirect `warn`; setting `FLEX_ODBC_TRACE_FILE` does not enable the call
  trace.

### `sdk/src/config.rs` (unit tests)

- `registry_trace_file_is_read_in_launch_and_non_launch_modes` — a launch-mode
  key and a non-launch gRPC key both load `TraceFile`; the value is not ignored
  in launch mode.
- `registry_trace_file_absent_or_empty_disables_trace` — absent, empty, or
  whitespace-only is `None`.
- `registry_trace_file_absolute_is_kept` — an absolute path is kept as is.
- `registry_trace_file_relative_resolves_against_base` — a relative path
  resolves against `LoadedConfig.base` (the DLL directory), not the CWD.
- `registry_trace_file_relative_with_empty_base_disables_trace` — empty base
  plus a relative path is `None`; an absolute path with an empty base is kept.
- `registry_trace_max_bytes_absent_empty_invalid_or_non_positive_is_default` —
  absent, empty, `abc`, `-1`, and `0` are 10,485,760.
- `registry_trace_max_bytes_below_1024_is_clamped_to_1024` — `1` and `1023` are
  1024; `1024` is 1024.
- `registry_trace_max_bytes_above_1_gib_is_clamped_to_1_gib` — `1073741825` and
  `999999999999` are 1,073,741,824; `1073741824` is 1,073,741,824.
- `registry_trace_max_bytes_valid_value_is_used` — `4096` is 4096; `10485760` is
  10,485,760.
- `registry_trace_values_do_not_count_as_connection_values` — a key with only
  `TraceFile` and/or `TraceMaxBytes` is `NotFound`/`IM002`; a key with a
  connection value plus trace values loads.
- `registry_malformed_trace_max_bytes_never_causes_im001` — a complete
  connection config with `TraceMaxBytes=not-a-number` loads successfully; the
  trace config uses the default.
- `registry_trace_values_are_read_with_the_driver_config` — `DriverConfig`
  carries the trace values; a later registry edit affects only a later
  environment.
- `registry_trace_file_is_not_a_dsn_or_connection_string_value` — a DSN or
  connection string with `TraceFile=...` does not enable tracing; only the
  driver key does.
- `registry_trace_file_is_not_an_environment_variable` — `FLEX_ODBC_TRACE_FILE`
  does not populate `TraceFile`; only the registry value does.

### `sdk/src/odbc/auth/echo.rs` (unit tests)

- `trace_redactor_replaces_the_seven_reserved_secret_keys_with_stars` — for each
  of `PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`,
  `ApiKey`, `AccessToken`, `CertificatePassword`, the value is `***`; keys,
  `=`, separators, and non-secret values are kept; keys are case-insensitive.
- `trace_redactor_replaces_schema_marked_secret_keys_with_stars` — a setup
  schema marks a custom key secret; its value is `***`; a non-secret schema key
  keeps its value.
- `trace_redactor_keeps_keys_separators_and_non_secret_values` —
  `DRIVER={x};UID=u;PWD=s;DATABASE=d` becomes
  `DRIVER={x};UID=u;PWD=***;DATABASE=d`; braced values, semicolons inside
  braces, bare segments, and the original order and spelling are preserved.
- `trace_redactor_is_fail_closed_on_malformed_connection_strings` — a malformed
  string that fails strict `ConnectionString::parse` logs `<unparseable>`; a
  sentinel secret in the malformed string does not appear.
- `trace_redactor_never_logs_a_partial_secret` — a secret longer than 512 bytes
  is replaced with `***` before the 512-byte trace truncation; the output
  contains `***` and no prefix of the secret.
- `trace_redactor_redacts_the_full_string_up_to_max_string_bytes` — a connection
  string up to `MAX_STRING_BYTES` (1 MiB) is read, redacted, then truncated to
  512 bytes; a secret near the 1 MiB boundary is redacted; a string over the cap
  is rejected by the entrypoint and not read.
- `trace_redactor_does_not_use_the_savefile_omission_rule` — a `SAVEFILE`
  connection string keeps the secret keys with `***` values (not omitted).
- `trace_redactor_handles_duplicate_braced_empty_and_whitespace_secret_values` —
  duplicate secret keys redact both values; `PWD={a;b}` becomes `PWD=***`;
  `PWD=` becomes `PWD=***`; whitespace around keys and values is preserved and
  the value is `***`.
- `trace_redactor_does_not_redact_non_secret_values` — `UID=alice;DATABASE=db`
  is unchanged.
- `trace_redactor_does_not_read_out_connection_string` — the redactor takes only
  the input connection string; the `OutConnectionString` output buffer is never
  read by the trace.

### `sdk/src/odbc/handles/env.rs` (unit tests)

- `trace_config_is_installed_at_establish_sidecar_before_transport` — with a
  driver key carrying `TraceFile`, `establish_sidecar` installs the trace config
  on the environment before `grpc_client_plan`/transport; a failing transport
  (`08001`) still leaves the trace config on the host-only environment.
- `trace_config_carries_the_parsed_setup_schema` — a valid `SetupSchema` file is
  parsed once at environment allocation and carried in the trace config; a
  missing, unreadable, relative, or malformed schema falls back to the seven
  reserved keys.
- `driver_config_load_error_leaves_no_trace_config` — an empty driver key
  (`IM002`) or a config defect (`IM001`) leaves the environment with no trace
  config; `SQLAllocHandle(ENV)` is not traced.
- `loaded_config_failing_grpc_client_plan_keeps_trace_config_on_host_only_env` —
  a loaded config with a material defect (`IM001`) returns a host-only
  environment with the trace config; `SQLAllocHandle(ENV)` is traced.
- `transport_establish_failure_keeps_trace_config_on_host_only_env` — a
  TLS/transport failure (`08001`) or an `alloc_env` server failure (`HY000`)
  returns a host-only environment with the trace config; `SQLAllocHandle(ENV)`
  is traced.
- `launch_failure_or_alloc_env_rejection_rollback_is_not_traced` — a launch
  failure (`SQLAllocHandle(ENV)` returns `SQL_ERROR`, environment rolled back)
  or an `alloc_env` rejection (no handle) writes no trace line; the launch
  failure still emits the ADR 0026 diagnostic line to `FLEX_ODBC_TRACE_FILE` or
  stderr.
- `sql_alloc_handle_env_is_traced_when_connected_or_host_only_after_loaded_config`
  — a connected environment and a host-only environment after a loaded config
  both produce a `SQLAllocHandle` line with `handle=none:null`,
  `rc=SQL_SUCCESS`, `sqlstate=-`.
- `sql_free_handle_env_captures_env_trace_config_and_diag_sink_before_free` —
  `SQLFreeHandle(ENV)` writes a line after the free with `handle=env:<token>`,
  the environment's diagnostic sink SQLSTATE (for example `HY010` when
  connections remain, or `-`), and the trace config captured before the free;
  the line is written even though the handle is removed from the registry.
- `invalid_stale_or_bogus_handle_is_not_traced` — a call with a null, stale,
  bogus, freed, or wrong-type handle returns `SQL_INVALID_HANDLE` and writes no
  line.
- `live_handle_argument_error_is_traced` — a call on a live environment handle
  that returns `SQL_INVALID_HANDLE` for an argument reason (for example
  `SQLAllocHandle(DBC)` with a null output handle) is traced with
  `rc=SQL_INVALID_HANDLE` and the diagnostic handle's SQLSTATE (or `-`).

### `sdk/src/odbc/ffi/` (unit tests)

- `trace_wrapper_sits_outside_guard_with_handle_and_catches_its_own_panics` — a
  test-only panic in the trace formatter or writer does not unwind into the host
  and does not change the return code; the entrypoint returns its normal code.
- `panic_in_entrypoint_yields_sql_error_and_hy000_when_handle_has_diagnostic_sink`
  — a test-only panic in a handle-bearing entrypoint is caught by
  `guard_with_handle`; the line has `rc=SQL_ERROR` and `sqlstate=HY000`; the
  diagnostic sink has the panic record.
- `panic_in_sql_alloc_handle_env_or_2x_wrappers_has_sqlstate_dash` — a test-only
  panic in `SQLAllocHandle(ENV)` (no parent diagnostic) or a 2.x wrapper
  (`SQLAllocEnv`, `SQLFreeEnv`, `SQLAllocConnect`, `SQLFreeConnect`, which use
  `guard`) yields `rc=SQL_ERROR` and `sqlstate=-`; the line is written when the
  environment and trace config are available.
- `trace_write_never_changes_the_return_code_or_posts_a_diagnostic` — a trace
  write failure (unwritable path) does not change the entrypoint's return code
  or SQLSTATE and does not add a diagnostic record.
- `trace_formatter_runs_only_when_tracing_is_enabled` — with no trace config,
  the formatter is not called; a test-only counter or pointer sentinel proves no
  read; no file is created.
- `every_exported_entrypoint_writes_one_line_under_its_own_name` — iterate
  `sdk/abi-tests/exported-symbols.txt` (92 symbols); each exported entrypoint
  has exactly one trace wrapper under its own name; no symbol produces two lines
  for one call.
- `delegating_wrappers_emit_one_line_under_the_caller_name` — `SQLCancel` emits
  one `SQLCancel` line (not `SQLCancelHandle`); `SQLAllocEnv` emits one
  `SQLAllocEnv` line (not `SQLAllocHandle`); `SQLFreeEnv` emits one `SQLFreeEnv`
  line; `SQLAllocConnect` emits one `SQLAllocConnect` line; `SQLFreeConnect`
  emits one `SQLFreeConnect` line.
- `sql_cancel_and_cancel_handle_log_the_handle_kind` — `SQLCancel(stmt)` logs
  `handle=stmt:<token>`; `SQLCancelHandle(SQL_HANDLE_DBC, dbc)` logs
  `handle=dbc:<token>`; `SQLCancelHandle(SQL_HANDLE_STMT, stmt)` logs
  `handle=stmt:<token>`; `SQLCancelHandle(SQL_HANDLE_ENV, env)` logs
  `handle=env:<token>` with `rc=SQL_ERROR`/`HY092`; `SQLCancelHandle(SQL_HANDLE_DESC, desc)`
  logs `handle=desc:<token>` with `HY092`.
- `sql_end_tran_logs_the_handle_type` — `SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_COMMIT)`
  logs `handle=dbc:<token>`; `SQLEndTran(SQL_HANDLE_ENV, env, SQL_COMMIT)` logs
  `handle=env:<token>`; `SQLEndTran(SQL_HANDLE_STMT, stmt, ...)` logs
  `handle=stmt:<token>` with `HY092`.
- `sql_alloc_handle_and_free_handle_log_the_handle_kind` — `SQLAllocHandle`
  logs `none:null` for ENV, `env:<token>` for DBC, `dbc:<token>` for STMT/DESC;
  `SQLFreeHandle` logs `stmt:<token>`, `desc:<token>`, `dbc:<token>`, and
  `env:<token>` for the matching `HandleType`.
- `sql_alloc_connect_free_connect_alloc_env_free_env_log_the_handle_kind` —
  `SQLAllocConnect(env, &dbc)` logs `handle=env:<token>`; `SQLFreeConnect(dbc)`
  logs `handle=dbc:<token>`; `SQLAllocEnv(&env)` logs `handle=none:null`;
  `SQLFreeEnv(env)` logs `handle=env:<token>`.
- `sql_connect_logs_dsn_user_and_auth_sentinel` — `SQLConnect` logs the DSN and
  user name bounded and escaped; `auth=***` when the authentication pointer is
  non-null (a sentinel in the buffer does not appear); `auth=null` when null;
  `SQLConnectW` same.
- `sql_driver_connect_logs_the_redacted_connection_string_and_never_reads_the_output`
  — `SQLDriverConnect` logs the redacted input string bounded to 512 bytes after
  redaction; a secret sentinel does not appear; `***` appears; a sentinel in the
  `OutConnectionString` buffer does not appear; `SQLDriverConnectW` same.
- `sql_driver_connect_malformed_connection_string_logs_unparseable` — a
  malformed connection string logs `<unparseable>`; no secret sentinel appears.
- `sql_bind_parameter_never_reads_the_bound_value_or_indicator` —
  `SQLBindParameter` logs the numeric arguments and `value=ptr`/`null`,
  `indicator=ptr`/`null`; a sentinel in the bound value or indicator buffer does
  not appear; the formatter does not dereference the pointers.
- `sql_put_data_never_reads_the_data_buffer` — `SQLPutData` logs `data=ptr`/`null`
  and `length=<n>`; a sentinel in the data buffer does not appear.
- `sql_param_data_never_dereferences_value_ptr_ptr` — `SQLParamData` logs
  `value_ptr_ptr=ptr`/`null`; a sentinel in the pointee does not appear.
- `output_buffers_are_logged_as_ptr_or_null_and_never_read` — for
  `SQLGetInfo`/`SQLGetInfoW`, `SQLGetFunctions`, `SQLGetConnectAttr`/
  `SQLGetConnectAttrW`, `SQLGetStmtAttr`/`SQLGetStmtAttrW`, `SQLGetEnvAttr`,
  `SQLGetDiagRec`/`SQLGetDiagRecW`, `SQLGetDiagField`/`SQLGetDiagFieldW`,
  `SQLDescribeCol`/`SQLDescribeColW`, `SQLColAttribute`/`SQLColAttributeW`,
  `SQLGetData`, `SQLFetch`/`SQLFetchScroll`/`SQLExtendedFetch`,
  `SQLGetDescField`/`SQLGetDescFieldW`, `SQLGetDescRec`/`SQLGetDescRecW`,
  `SQLGetCursorName`/`SQLGetCursorNameW`, `SQLNativeSql`/`SQLNativeSqlW`,
  `SQLRowCount`, `SQLNumResultCols`, `SQLNumParams`, and `SQLDescribeParam`, the
  output pointer arguments are logged `ptr`/`null`; a sentinel in the output
  buffer does not appear in the trace line.
- `sql_set_desc_field_logs_rec_field_value_and_length_without_dereference` —
  `SQLSetDescField`/`SQLSetDescFieldW` logs `rec=<n> field=<id>
  value=<ptr|null> length=<n>`; a sentinel in `ValuePtr` does not appear;
  numeric field values are not logged (accepted omission); the formatter does
  not dereference `ValuePtr`.
- `sql_set_pos_logs_only_the_four_numeric_arguments` — `SQLSetPos` logs the
  statement handle and the four numeric arguments; no bound rowset buffer
  content appears; the formatter does not read bound buffers.
- `diagnostic_text_is_never_logged_only_the_sqlstate` — a diagnostic with a
  sentinel message text; the trace line contains the five-character SQLSTATE and
  not the message text; `SQLGetDiagRec`/`SQLGetDiagField` lines also do not log
  the message text.
- `statement_text_is_logged_as_supplied_bounded_and_escaped` —
  `SQLExecDirect`/`SQLExecDirectW`, `SQLPrepare`/`SQLPrepareW`, and
  `SQLNativeSql`/`SQLNativeSqlW` log the statement text bounded to 512 bytes
  with control characters escaped; a DDL password literal is logged as supplied
  (no SQL parsing or literal redaction); a 600-byte statement is truncated with
  `...`; `\n`, `\t`, and `"` are escaped.
- `non_secret_strings_are_logged_bounded_and_escaped` — DSN, user name, cursor
  name (`SQLSetCursorName`/`SQLSetCursorNameW`), catalog/schema/table/column
  filters (the catalog functions), and the `SQLSetConnectAttr`/
  `SQLSetConnectAttrW` `SQL_ATTR_CURRENT_CATALOG` input string are logged
  bounded and escaped; a null filter is `null`; an invalid length is
  `invalid-length`.
- `sql_set_env_attr_logs_attr_and_decimal_value` — `SQLSetEnvAttr` logs
  `attr=<id> value=<decimal>` for `SQL_ATTR_ODBC_VERSION` and
  `SQL_ATTR_OUTPUT_NTS`; `SQL_ATTR_CP_MATCH` logs `attr=202 value=<raw decimal>`
  with `rc=SQL_ERROR`/`HYC00` and no dereference.
- `sql_set_connect_attr_logs_integer_catalog_text_or_pointer` —
  `SQLSetConnectAttr`/`SQLSetConnectAttrW` logs `attr=<id> value=<decimal>` for
  host-owned integer attributes, `attr=<id> value="<text>"` for
  `SQL_ATTR_CURRENT_CATALOG` (the validated string), and
  `attr=<id> value=<ptr|null> length=<n>` for every other attribute; a sentinel
  in a pointer's pointee does not appear.
- `sql_set_stmt_attr_logs_integer_or_pointer` — `SQLSetStmtAttr`/
  `SQLSetStmtAttrW` logs `attr=<id> value=<decimal>` for host-owned integer
  attributes and `attr=<id> value=<ptr|null> length=<n>` for every other
  attribute; a sentinel in a pointer's pointee does not appear.
- `sql_get_connect_attr_logs_output_pointer_only` —
  `SQLGetConnectAttr`/`SQLGetConnectAttrW` logs `value=<ptr|null> length=<n>`
  and `string_length=<ptr|null>`; a sentinel in the output buffer does not
  appear; the catalog text is not logged.
- `sql_get_stmt_attr_and_get_env_attr_log_output_pointers_only` —
  `SQLGetStmtAttr`/`SQLGetStmtAttrW` and `SQLGetEnvAttr` log output pointers
  `ptr`/`null`; a sentinel in the output buffer does not appear.
- `sql_get_info_and_get_functions_log_output_pointers_only` —
  `SQLGetInfo`/`SQLGetInfoW` and `SQLGetFunctions` log output pointers
  `ptr`/`null`; a sentinel in the output buffer does not appear.
- `sql_get_diag_rec_and_field_log_output_pointers_only` —
  `SQLGetDiagRec`/`SQLGetDiagRecW` and `SQLGetDiagField`/`SQLGetDiagFieldW` log
  output pointers `ptr`/`null`; the diagnostic message text is not logged; the
  SQLSTATE is the first record's SQLSTATE or `-`.
- `sql_describe_and_fetch_log_output_pointers_only` —
  `SQLDescribeCol`/`SQLDescribeColW`, `SQLColAttribute`/`SQLColAttributeW`,
  `SQLGetData`, `SQLFetch`/`SQLFetchScroll`/`SQLExtendedFetch`, `SQLRowCount`,
  `SQLNumResultCols`, `SQLNumParams`, and `SQLDescribeParam` log output pointers
  `ptr`/`null`; a sentinel in the output buffer does not appear.
- `sql_get_desc_field_and_rec_log_output_pointers_only` —
  `SQLGetDescField`/`SQLGetDescFieldW` and `SQLGetDescRec`/`SQLGetDescRecW` log
  output pointers `ptr`/`null`; a sentinel in the output buffer does not appear.
- `sql_catalog_functions_log_filters_bounded_and_escaped` — the catalog
  functions log their filter strings bounded and escaped; a null filter is
  `null`; an invalid length is `invalid-length`; the statement handle is
  `stmt:<token>`.
- `sql_set_cursor_name_and_get_cursor_name_log_strings_or_output_pointer` —
  `SQLSetCursorName`/`SQLSetCursorNameW` logs the cursor name bounded and
  escaped; `SQLGetCursorName`/`SQLGetCursorNameW` logs the output pointer only.
- `sql_native_sql_logs_input_text_and_output_pointer` —
  `SQLNativeSql`/`SQLNativeSqlW` logs the input statement text bounded and
  escaped and the output pointer `ptr`/`null`; the output buffer content is not
  logged.
- `sql_bind_col_and_set_desc_rec_log_pointers_and_numeric_args` — `SQLBindCol`
  and `SQLSetDescRec` log the numeric arguments and pointer arguments
  `ptr`/`null`; a sentinel in the target/data/indicator/length buffers does not
  appear; the formatter does not dereference.
- `sql_copy_desc_logs_source_and_target_handles` — `SQLCopyDesc` logs
  `source=desc:<token>` and `target=desc:<token>`; the diagnostic handle is the
  target descriptor; the SQLSTATE is the target's first record or `-`.
- `sql_wide_entrypoints_log_decoded_utf16le_strings` — the wide entrypoints
  (`SQLConnectW`, `SQLDriverConnectW`, `SQLExecDirectW`, `SQLPrepareW`,
  `SQLNativeSqlW`, `SQLSetCursorNameW`, `SQLSetConnectAttrW`, `SQLSetStmtAttrW`,
  `SQLSetDescFieldW`, `SQLTablesW`, `SQLColumnsW`, and the other wide catalog
  forms) log the decoded UTF-16LE strings bounded and escaped; a lone surrogate
  is handled without panic.
- `return_code_and_sqlstate_are_logged_for_success_warning_error_no_data_need_data`
  — `SQL_SUCCESS` with no record logs `rc=SQL_SUCCESS sqlstate=-`; a truncation
  warning logs `rc=SQL_SUCCESS_WITH_INFO sqlstate=01004`; a host-local error
  logs `rc=SQL_ERROR` and its SQLSTATE; `SQL_NO_DATA` logs `rc=SQL_NO_DATA`;
  `SQL_NEED_DATA` logs `rc=SQL_NEED_DATA`.
- `diagnostic_handle_rules_for_alloc_copy_and_env` — `SQLAllocHandle(DBC/STMT/DESC)`
  and `SQLAllocConnect` use the parent handle's diagnostic sink; `SQLCopyDesc`
  uses the target descriptor; `SQLAllocHandle(ENV)` and `SQLAllocEnv` have no
  diagnostic handle (`sqlstate=-`); most calls use the handle argument.
- `non_clearing_calls_may_log_a_pre_existing_record` — `SQLGetDiagRec`,
  `SQLGetDiagField`, `SQLCancelHandle` during a connect, and the free calls do
  not clear diagnostics at entry; a pre-existing record's SQLSTATE is logged; a
  clearing call logs its own record or `-`.
- `host_local_validation_normalization_capability_and_state_errors_are_traced` —
  a host-local validation error (`HY009`, `HY024`), a normalization error
  (`22018`), a capability gate (`HYC00`), a state error (`HY010`, `24000`), and
  a sidecar-mapped error are traced with the host's return code and SQLSTATE.
- `trace_does_not_record_wire_frames_or_sidecar_internals` — the trace line
  contains only the ODBC boundary fields; no proto field names, sidecar stderr
  text, or request/response payloads appear.

### `sdk/src/platform.rs` (unit tests)

- `current_thread_id_is_nonzero_on_windows_and_matches_get_current_thread_id` —
  Windows: `current_thread_id()` equals `GetCurrentThreadId()` and is nonzero;
  non-Windows: `0` (cfg-gated).
- `current_thread_id_is_stable_within_a_thread_and_differs_across_threads` — two
  calls in one thread are equal; a spawned thread has a different id on Windows
  (both `0` on non-Windows).

### `sdk/abi-tests/tests/call_trace.rs` (ABI tests)

These tests load the real DLL, use `DriverConfigFixture` and `EnvGuard`, and the
mock sidecar. They prove the C ABI and the end-to-end trace file.

- `trace_is_off_by_default_and_creates_no_file` — a fixture with
  `SidecarCommand`/`ProtocolType` and no `TraceFile`; call `SQLAllocHandle(ENV)`,
  `SQLSetEnvAttr`, `SQLAllocHandle(DBC)`, `SQLConnect`, `SQLExecDirect`, and
  `SQLFreeHandle`; assert no trace file is created in the fixture directory or
  the DLL directory.
- `trace_file_enables_one_line_per_call` — a fixture with `TraceFile=<temp
  path>`; call a sequence of entrypoints; assert the file exists and has one
  line per call, each matching the line format with the function names, handle
  kinds/tokens, arguments, return codes, and SQLSTATEs.
- `trace_file_relative_path_resolves_against_the_dll_directory` — a fixture with
  a relative `TraceFile`; set the CWD to a temp directory; assert no trace file
  appears in the CWD; if the DLL directory is writable, the file appears there;
  if the DLL directory is unknown or unwritable, tracing is disabled and no file
  appears in the CWD.
- `trace_max_bytes_caps_and_rotates_the_file` — a fixture with `TraceFile` and
  `TraceMaxBytes=1024`; write enough calls to exceed 1024; assert the active
  file is at most 1024 bytes, `<path>.1` exists and is at most 1024 bytes, total
  at most 2048, lines are complete, and no `.2` file exists.
- `trace_max_bytes_defaults_and_clamps` — a fixture with `TraceMaxBytes=1` clamps
  to 1024 (a line longer than 1024 is capped at 1024); a fixture with
  `TraceMaxBytes=not-a-number` loads without `IM001` and traces with the default
  (the unit test covers the exact default and the 1 GiB clamp).
- `trace_redacts_connection_string_secrets_and_malformed_strings` — a fixture
  with `TraceFile`; `SQLDriverConnect` with `DRIVER=...;UID=u;PWD=SENTINEL_PWD;OAuth2ClientSecret=SENTINEL_SECRET;CertificatePassword=SENTINEL_CERT;DATABASE=db`;
  assert the trace contains `PWD=***`, `OAuth2ClientSecret=***`,
  `CertificatePassword=***`, `UID=u`, and `DATABASE=db`, and none of the
  sentinels; a malformed connection string with a sentinel logs `<unparseable>`
  and no sentinel; `SQLDriverConnectW` same.
- `trace_redacts_sql_connect_authentication` — `SQLConnect` with a non-null
  authentication buffer containing a sentinel; assert the trace contains
  `auth=***` and not the sentinel; with a null authentication pointer,
  `auth=null`.
- `trace_never_logs_bound_values_put_data_or_output_buffers` —
  `SQLBindParameter` with a sentinel value and indicator; `SQLPutData` with a
  sentinel data buffer; `SQLGetInfo`/`SQLGetData`/`SQLDescribeCol` with
  sentinel-filled output buffers; assert none of the sentinels appear in the
  trace; the pointers are logged `ptr`/`null`.
- `trace_never_logs_diagnostic_message_text` — trigger an error whose diagnostic
  message contains a sentinel (for example a mock sidecar error); assert the
  trace contains the SQLSTATE and not the message text.
- `trace_logs_statement_text_as_supplied` — `SQLExecDirect` with a statement
  containing a DDL password literal and control characters; assert the trace
  contains the statement text (bounded and escaped) and the literal (documented
  residual risk); a 600-byte statement is truncated with `...`.
- `trace_logs_return_code_and_sqlstate_for_success_warning_error_no_data_need_data`
  — exercise `SQL_SUCCESS` (`SQLSetEnvAttr`), `SQL_SUCCESS_WITH_INFO`/`01004`
  (a truncated `SQLGetInfo` or `SQLDescribeCol`), `SQL_ERROR`/`HY009`
  (`SQLExecDirect` null text), `SQL_NO_DATA` (`SQLFetch` at the end), and
  `SQL_NEED_DATA` (`SQLExecDirect` with a data-at-execution binding); assert the
  lines have the expected `rc=` and `sqlstate=`.
- `trace_alloc_handle_env_and_free_handle_env_capture_order` — a fixture with
  `TraceFile`; `SQLAllocHandle(ENV)` produces a line with `handle=none:null`,
  `rc=SQL_SUCCESS`, `sqlstate=-`; `SQLFreeHandle(ENV)` produces a line with
  `handle=env:<token>` after the free; the `SQLAllocHandle` line precedes the
  `SQLFreeHandle` line; a subsequent call with the freed token is not traced;
  `SQLFreeHandle(ENV)` with a live connection returns `SQL_ERROR`/`HY010` and
  logs `rc=SQL_ERROR sqlstate=HY010`; then free the connection and the
  environment.
- `trace_alloc_handle_env_host_only_after_loaded_config_is_traced` — a fixture
  with a loaded config that fails `grpc_client_plan` (`IM001` material defect)
  or transport (`08001`, an unreachable endpoint); `SQLAllocHandle(ENV)` returns
  `SQL_SUCCESS` with a host-only environment; the trace has the `SQLAllocHandle`
  line with `rc=SQL_SUCCESS sqlstate=-`; a connect on the host-only environment
  returns `IM001`/`08001` and is traced with that SQLSTATE.
- `trace_driver_config_load_failure_is_not_traced` — a fixture with an empty
  base (`IM002`) or a config defect (`IM001`); `SQLAllocHandle(ENV)` returns
  `SQL_SUCCESS` with a host-only environment; no trace file is created; a
  connect returns `IM002`/`IM001` and is not traced.
- `trace_launch_failure_rollback_is_not_traced` — a launch-mode fixture with a
  missing or failing executable; `SQLAllocHandle(ENV)` returns `SQL_ERROR` with a
  null handle; no trace file is created; the ADR 0026 diagnostic line goes to
  `FLEX_ODBC_TRACE_FILE` or stderr, not the call trace.
- `trace_invalid_handle_calls_are_not_traced` — a fixture with `TraceFile`; call
  `SQLSetEnvAttr`, `SQLExecDirect`, and `SQLFreeHandle` with a null handle, a
  bogus token, and a freed handle; each returns `SQL_INVALID_HANDLE`; the trace
  file has no line for those calls.
- `trace_delegating_wrappers_emit_one_line_under_the_caller_name` — a fixture
  with `TraceFile`; call `SQLCancel(stmt)`, `SQLAllocEnv(&env)`,
  `SQLFreeEnv(env)`, `SQLAllocConnect(env, &dbc)`, and `SQLFreeConnect(dbc)`;
  assert exactly one line per call with the wrapper's name (`SQLCancel`,
  `SQLAllocEnv`, `SQLFreeEnv`, `SQLAllocConnect`, `SQLFreeConnect`), never the
  inner name (`SQLCancelHandle`, `SQLAllocHandle`, `SQLFreeHandle`).
- `trace_every_exported_entrypoint_writes_one_line_under_its_own_name` — iterate
  `sdk/abi-tests/exported-symbols.txt` (92 symbols); for each, call the
  entrypoint with a live handle and minimal arguments; assert exactly one line
  with that function name; no symbol produces two lines for one call.
- `trace_flex_odbc_trace_file_is_independent` — a fixture with
  `TraceFile=<trace path>` and `EnvGuard` `FLEX_ODBC_TRACE_FILE=<warning path>`;
  trigger a warning (for example a launch failure or a teardown-notice failure)
  and a traced call; assert the warning line is in the warning file and the call
  line is in the trace file; neither file contains the other's line; setting
  only `FLEX_ODBC_TRACE_FILE` does not enable the call trace (no trace file is
  created); setting only `TraceFile` does not redirect warnings (the warning
  goes to stderr, not the trace file).
- `trace_does_not_read_or_write_sql_log` — a fixture with `TraceFile`; set the
  CWD to a temp directory; run calls; assert no `SQL.LOG` is created in the CWD
  or the DLL directory; the trace file does not contain `[ODBC]` DM trace
  markers; the driver does not read or write `SQL.LOG`.
- `trace_concurrent_calls_write_complete_lines` — a fixture with `TraceFile`;
  spawn N threads each calling a traced entrypoint (for example `SQLGetEnvAttr`
  on a shared environment, or `SQLAllocHandle(ENV)`/`SQLFreeHandle(ENV)` per
  thread); join; assert the file has N*M complete lines matching the format, no
  interleaving, no torn lines; with a small `TraceMaxBytes`, assert the active
  file and `.1` are bounded and every line is complete.
- `trace_write_failure_does_not_change_return_code_or_post_diagnostic` — a
  fixture with `TraceFile` pointing to an unwritable path (a directory or a
  read-only file); call `SQLSetEnvAttr` and `SQLExecDirect`; assert the return
  code and SQLSTATE are the same as with tracing off; no diagnostic is posted by
  the trace; no panic.
- `trace_does_not_change_odbc_behavior` — run a representative sequence with
  tracing off and on; assert the return codes and SQLSTATEs are identical; the
  trace is diagnostic-only.

## Expected outcomes

No capture exists; the expectation column is the ADR 0030 mapping. The trace is
diagnostic-only: no ODBC return code or SQLSTATE changes.

| Case | Condition | Expected | Source |
| --- | --- | --- | --- |
| Trace off | `TraceFile` absent or empty | no trace file created; no call lines | ADR 0030 decision 1 |
| Trace on | `TraceFile` set | one line per traced call after the call returns | ADR 0030 decision 2 |
| `TraceMaxBytes` absent/empty/invalid/non-positive | — | default 10 MiB (10,485,760); never `IM001` | ADR 0030 decision 1 |
| `TraceMaxBytes` below 1024 | — | clamped to 1024 | ADR 0030 decision 1 |
| `TraceMaxBytes` above 1 GiB | — | clamped to 1,073,741,824 | ADR 0030 decision 1 |
| `TraceFile` absolute | — | used as is | ADR 0030 decision 1 |
| `TraceFile` relative, known base | — | resolved against the DLL directory (`LoadedConfig.base`), never the CWD | ADR 0030 decision 1 |
| `TraceFile` relative, empty base | — | tracing disabled | ADR 0030 decision 1 |
| `TraceFile` unopenable/unwritable/unrotatable | — | tracing disabled for that call; return code, SQLSTATE, diagnostics unchanged; no panic | ADR 0030 decision 1 |
| Driver key with only trace values | — | `NotFound`/`IM002`; trace values do not count as connection values | ADR 0030 decision 1 |
| `DriverConfig::load()` error | `IM002` or `IM001` config defect | no trace config; environment not traced | ADR 0030 decision 1 |
| Loaded config fails `grpc_client_plan` | `IM001` material defect | trace config on host-only environment; `SQLAllocHandle(ENV)` traced | ADR 0030 decision 1 |
| Transport establishment fails | `08001` or `HY000` | trace config on host-only environment; `SQLAllocHandle(ENV)` traced | ADR 0030 decision 1 |
| Launch failure or `alloc_env` rejection | environment rolled back | not traced; launch failure still emits the ADR 0026 diagnostic line | ADR 0030 decision 1 |
| `SQLAllocHandle(ENV)` | connected or host-only after loaded config | traced with `handle=none:null`, `rc=SQL_SUCCESS`, `sqlstate=-` | ADR 0030 decision 1 |
| `SQLFreeHandle(ENV)` | — | traced after the free with `handle=env:<token>` and the captured diagnostic state | ADR 0030 decision 2 |
| Invalid/stale/bogus/freed/wrong-type handle | — | not traced; `SQL_INVALID_HANDLE` | ADR 0030 decision 1 |
| Live handle, argument error | returns `SQL_INVALID_HANDLE` | traced with `rc=SQL_INVALID_HANDLE` and the diagnostic handle's SQLSTATE (or `-`) | ADR 0030 decision 1 |
| `SQLConnect`/`SQLConnectW` authentication | non-null pointer | `auth=***`; buffer not read by the formatter | ADR 0030 decision 3 |
| `SQLConnect`/`SQLConnectW` authentication | null pointer | `auth=null` | ADR 0030 decision 3 |
| `SQLDriverConnect`/`SQLDriverConnectW` connection string | parsed | secret values replaced with `***`; keys, separators, non-secret values kept; redacted output truncated to 512 bytes | ADR 0030 decision 3 |
| `SQLDriverConnect`/`SQLDriverConnectW` connection string | malformed | `<unparseable>`; no partial secret | ADR 0030 decision 3 |
| `SQLDriverConnect`/`SQLDriverConnectW` output buffer | — | `OutConnectionString` never read | ADR 0030 decision 3 |
| `SQLBindParameter` | — | bound value and indicator pointee never read; pointers `ptr`/`null` | ADR 0030 decision 3 |
| `SQLPutData` | — | data buffer never read; pointer `ptr`/`null` | ADR 0030 decision 3 |
| `SQLParamData` | — | `ValuePtrPtr` never dereferenced; pointer `ptr`/`null` | ADR 0030 decision 3 |
| Output buffers | getters, describe, fetch, catalog, diagnostics | pointers `ptr`/`null`; never read | ADR 0030 decision 3 |
| `SQLSetDescField`/`SQLSetDescFieldW` | — | `rec=<n> field=<id> value=<ptr|null> length=<n>`; `ValuePtr` never dereferenced; numeric field values not logged | ADR 0030 decision 3 |
| `SQLSetPos` | — | four numeric arguments only; bound rowset buffers never read | ADR 0030 decision 3 |
| Diagnostic text | — | only the five-character SQLSTATE; never the message text | ADR 0030 decision 3 |
| Statement text | `SQLExecDirect`/`W`, `SQLPrepare`/`W`, `SQLNativeSql`/`W` | logged as supplied, bounded to 512 bytes, control characters escaped; no SQL parsing or literal redaction | ADR 0030 decision 3 |
| Non-secret strings | DSN, user, cursor name, catalog filters, `SQL_ATTR_CURRENT_CATALOG` input | logged bounded and escaped | ADR 0030 decision 3 |
| `SQLGetConnectAttr`/`SQLGetConnectAttrW` | — | output pointer only | ADR 0030 decision 3 |
| `SQLSetEnvAttr` | — | `attr=<id> value=<decimal>`; `SQL_ATTR_CP_MATCH` is `HYC00` and the entrypoint does not read the value for validation, but the trace logs the scalar argument as passed | ADR 0030 decision 3 |
| `SQLSetConnectAttr`/`SQLSetConnectAttrW` | host-owned integer | `attr=<id> value=<decimal>` | ADR 0030 decision 3 |
| `SQLSetConnectAttr`/`SQLSetConnectAttrW` | `SQL_ATTR_CURRENT_CATALOG` | `attr=<id> value="<text>"` (validated string) | ADR 0030 decision 3 |
| `SQLSetConnectAttr`/`SQLSetConnectAttrW` | other attribute | `attr=<id> value=<ptr|null> length=<n>`; never dereferenced | ADR 0030 decision 3 |
| `SQLSetStmtAttr`/`SQLSetStmtAttrW` | host-owned integer | `attr=<id> value=<decimal>` | ADR 0030 decision 3 |
| `SQLSetStmtAttr`/`SQLSetStmtAttrW` | other attribute | `attr=<id> value=<ptr|null> length=<n>`; never dereferenced | ADR 0030 decision 3 |
| Return code | known | `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`, `SQL_ERROR`, `SQL_INVALID_HANDLE`, `SQL_NEED_DATA` | ADR 0030 decision 2 |
| Return code | other | `SQL_<decimal>` | ADR 0030 decision 2 |
| SQLSTATE | first diagnostic record | five-character SQLSTATE; `-` when none | ADR 0030 decision 2 |
| Diagnostic handle | most calls | the handle argument | ADR 0030 decision 2 |
| Diagnostic handle | `SQLAllocHandle(DBC/STMT/DESC)`, `SQLAllocConnect` | the parent handle | ADR 0030 decision 2 |
| Diagnostic handle | `SQLCopyDesc` | the target descriptor | ADR 0030 decision 2 |
| Diagnostic handle | `SQLAllocHandle(ENV)`, `SQLAllocEnv` | none (`sqlstate=-`) | ADR 0030 decision 2 |
| Non-clearing calls | `SQLGetDiagRec`, `SQLGetDiagField`, `SQLCancelHandle` during connect, free calls | may log a pre-existing record | ADR 0030 decision 2 |
| Panic in a handle-bearing entrypoint | caught by `guard_with_handle` | `rc=SQL_ERROR`, `sqlstate=HY000` | ADR 0030 decision 2 |
| Panic in `SQLAllocHandle(ENV)` or a 2.x wrapper | caught by `guard` | `rc=SQL_ERROR`, `sqlstate=-` | ADR 0030 decision 2 |
| Trace defect | formatter/writer panic or error | swallowed; return code unchanged; no diagnostic; no unwind | ADR 0030 decision 2 |
| Line bound | — | at most 4096 bytes including newline and at most `TraceMaxBytes`; longer line truncated at a UTF-8 boundary ending `...` before newline | ADR 0030 decision 4 |
| Rotation | active file non-empty and `size + line.len() > cap` | remove `<path>.1` (ignore not-found), rename active to `.1`; failure drops the line; backup not rotated further; total at most `2 * cap` | ADR 0030 decision 4 |
| Concurrency | — | process-global mutex serializes size check, rotation, append; no interleaving; poisoned mutex recovered; mutex not held across the ODBC call or handle/registry lock; file error ignored; per-process only | ADR 0030 decision 4 |
| Lazy creation | — | file created on the first traced call; no file when tracing is off | ADR 0030 decision 4 |
| `FLEX_ODBC_TRACE_FILE` | — | warning channel unchanged; setting `TraceFile` does not redirect warnings; setting `FLEX_ODBC_TRACE_FILE` does not enable the call trace; both same file risk | ADR 0030 decision 5 |
| DM `SQL.LOG` | — | driver does not read or write `SQL.LOG`; both can be enabled together; driver trace does not replace or match the DM format | ADR 0030 decision 5 |
| Host view | — | host-local validation, normalization, capability gates, state errors, sidecar-mapped errors; no wire frames or sidecar internals | ADR 0030 decision 2 |
| Windows-only | — | trace is Windows-only, like the host | ADR 0030 Consequences |

## Replay plan

- `DriverApi` methods needed: none. This task adds no ODBC behavior, no baseline
  scenario, no query case, and no `REQUIRED_SCENARIOS` entry.
- Replay test location and scenario filter: unchanged. All tests are native Rust
  tests:
  - `cargo test -q -p flex-odbc --lib -- --test-threads=1` (unit tests in
    `sdk/src/trace.rs`, `sdk/src/config.rs`, `sdk/src/odbc/auth/echo.rs`,
    `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/ffi/`, and
    `sdk/src/platform.rs`);
  - ABI tier: build the test-trust DLL and the mock, set `FLEX_ODBC_DLL`, then
    `cargo test -q -p flex-odbc-abi-tests --test call_trace -- --test-threads=1`:
    ```powershell
    cargo build -q -p flex-odbc --features test-trust-roots --target-dir target\test-dll
    cargo build -q -p flex-odbc-test-harness
    $env:FLEX_ODBC_DLL = "$PWD\target\test-dll\debug\flex_odbc.dll"
    cargo test -q -p flex-odbc-abi-tests --test call_trace -- --test-threads=1
    ```
  - full gate: `.\scripts\gate.ps1`.
- `PENDING_REPLAY` entries this spec adds or removes (with reasons): none.
- Scenario outcomes: none. There is no `ScenarioDefinition`, no
  `REQUIRED_SCENARIOS` name, no query case, no baseline entry, and no
  export-table entry, so `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`, and
  `replayable_scenarios_are_the_expected_set` stay green.
- Assertions: `step_matches` not applicable (no scenarios); native Rust unit and
  ABI tests only.
- Classification and outcome for every test:
  - `sdk/src/trace.rs`: `call_line_has_the_exact_field_order_and_separators`,
    `timestamp_is_utc_iso8601_with_milliseconds`,
    `thread_id_is_decimal_and_windows_nonzero`,
    `handle_kind_and_token_format`,
    `handle_kind_rules_for_alloc_free_cancel_and_endtran`,
    `return_code_names_and_unknown_decimal`,
    `sqlstate_is_five_chars_or_dash`,
    `string_escaping_covers_backslash_quote_newline_cr_tab_and_controls`,
    `string_is_quoted_and_bounded_to_512_utf8_bytes`,
    `ansi_string_is_decoded_lossily_before_bounding`,
    `wide_string_is_decoded_from_utf16le_before_bounding`,
    `null_string_pointer_logs_null_and_invalid_length_logs_invalid_length`,
    `unread_string_logs_ptr_null_or_not_read`,
    `formatter_never_dereferences_application_pointers`,
    `per_call_trace_context_notes_validated_strings_and_clears_between_calls`,
    `formatter_runs_only_when_tracing_is_enabled`,
    `line_is_bounded_to_4096_bytes_including_newline`,
    `line_is_bounded_to_trace_max_bytes`,
    `line_truncation_never_splits_a_utf8_character`,
    `writer_creates_the_file_lazily_on_the_first_traced_call`,
    `writer_opens_appends_and_closes_per_line`,
    `rotation_removes_existing_backup_and_renames_active`,
    `rotation_ignores_a_missing_backup`,
    `rotation_failure_drops_the_line_rather_than_exceeding_the_cap`,
    `rotation_does_not_rotate_an_empty_active_file`,
    `rotation_uses_saturating_or_checked_arithmetic`,
    `total_disk_usage_is_at_most_twice_the_cap`,
    `backup_is_not_rotated_further_and_the_next_rotation_replaces_it`,
    `file_error_is_ignored`, `poisoned_writer_mutex_is_recovered`,
    `concurrent_writes_do_not_interleave_lines`,
    `concurrent_rotation_keeps_the_file_bounded`,
    `writer_mutex_is_not_held_across_the_odbc_call`,
    `trace_config_absent_or_empty_disables_tracing`,
    `trace_config_max_bytes_defaults_and_clamps`,
    `trace_config_carries_the_parsed_setup_schema`,
    `warn_is_unchanged_and_independent_of_trace_config` — native unit (Windows
    host); expected pass after implementation; no replay.
  - `sdk/src/config.rs`: `registry_trace_file_is_read_in_launch_and_non_launch_modes`,
    `registry_trace_file_absent_or_empty_disables_trace`,
    `registry_trace_file_absolute_is_kept`,
    `registry_trace_file_relative_resolves_against_base`,
    `registry_trace_file_relative_with_empty_base_disables_trace`,
    `registry_trace_max_bytes_absent_empty_invalid_or_non_positive_is_default`,
    `registry_trace_max_bytes_below_1024_is_clamped_to_1024`,
    `registry_trace_max_bytes_above_1_gib_is_clamped_to_1_gib`,
    `registry_trace_max_bytes_valid_value_is_used`,
    `registry_trace_values_do_not_count_as_connection_values`,
    `registry_malformed_trace_max_bytes_never_causes_im001`,
    `registry_trace_values_are_read_with_the_driver_config`,
    `registry_trace_file_is_not_a_dsn_or_connection_string_value`,
    `registry_trace_file_is_not_an_environment_variable` — native unit (Windows
    host); expected pass after implementation; no replay.
  - `sdk/src/odbc/auth/echo.rs`:
    `trace_redactor_replaces_the_seven_reserved_secret_keys_with_stars`,
    `trace_redactor_replaces_schema_marked_secret_keys_with_stars`,
    `trace_redactor_keeps_keys_separators_and_non_secret_values`,
    `trace_redactor_is_fail_closed_on_malformed_connection_strings`,
    `trace_redactor_never_logs_a_partial_secret`,
    `trace_redactor_redacts_the_full_string_up_to_max_string_bytes`,
    `trace_redactor_does_not_use_the_savefile_omission_rule`,
    `trace_redactor_handles_duplicate_braced_empty_and_whitespace_secret_values`,
    `trace_redactor_does_not_redact_non_secret_values`,
    `trace_redactor_does_not_read_out_connection_string` — native unit (Windows
    host); expected pass after implementation; no replay.
  - `sdk/src/odbc/handles/env.rs`:
    `trace_config_is_installed_at_establish_sidecar_before_transport`,
    `trace_config_carries_the_parsed_setup_schema`,
    `driver_config_load_error_leaves_no_trace_config`,
    `loaded_config_failing_grpc_client_plan_keeps_trace_config_on_host_only_env`,
    `transport_establish_failure_keeps_trace_config_on_host_only_env`,
    `launch_failure_or_alloc_env_rejection_rollback_is_not_traced`,
    `sql_alloc_handle_env_is_traced_when_connected_or_host_only_after_loaded_config`,
    `sql_free_handle_env_captures_env_trace_config_and_diag_sink_before_free`,
    `invalid_stale_or_bogus_handle_is_not_traced`,
    `live_handle_argument_error_is_traced` — native unit (Windows host); expected
    pass after implementation; no replay.
  - `sdk/src/odbc/ffi/`:
    `trace_wrapper_sits_outside_guard_with_handle_and_catches_its_own_panics`,
    `panic_in_entrypoint_yields_sql_error_and_hy000_when_handle_has_diagnostic_sink`,
    `panic_in_sql_alloc_handle_env_or_2x_wrappers_has_sqlstate_dash`,
    `trace_write_never_changes_the_return_code_or_posts_a_diagnostic`,
    `trace_formatter_runs_only_when_tracing_is_enabled`,
    `every_exported_entrypoint_writes_one_line_under_its_own_name`,
    `delegating_wrappers_emit_one_line_under_the_caller_name`,
    `sql_cancel_and_cancel_handle_log_the_handle_kind`,
    `sql_end_tran_logs_the_handle_type`,
    `sql_alloc_handle_and_free_handle_log_the_handle_kind`,
    `sql_alloc_connect_free_connect_alloc_env_free_env_log_the_handle_kind`,
    `sql_connect_logs_dsn_user_and_auth_sentinel`,
    `sql_driver_connect_logs_the_redacted_connection_string_and_never_reads_the_output`,
    `sql_driver_connect_malformed_connection_string_logs_unparseable`,
    `sql_bind_parameter_never_reads_the_bound_value_or_indicator`,
    `sql_put_data_never_reads_the_data_buffer`,
    `sql_param_data_never_dereferences_value_ptr_ptr`,
    `output_buffers_are_logged_as_ptr_or_null_and_never_read`,
    `sql_set_desc_field_logs_rec_field_value_and_length_without_dereference`,
    `sql_set_pos_logs_only_the_four_numeric_arguments`,
    `diagnostic_text_is_never_logged_only_the_sqlstate`,
    `statement_text_is_logged_as_supplied_bounded_and_escaped`,
    `non_secret_strings_are_logged_bounded_and_escaped`,
    `sql_set_env_attr_logs_attr_and_decimal_value`,
    `sql_set_connect_attr_logs_integer_catalog_text_or_pointer`,
    `sql_set_stmt_attr_logs_integer_or_pointer`,
    `sql_get_connect_attr_logs_output_pointer_only`,
    `sql_get_stmt_attr_and_get_env_attr_log_output_pointers_only`,
    `sql_get_info_and_get_functions_log_output_pointers_only`,
    `sql_get_diag_rec_and_field_log_output_pointers_only`,
    `sql_describe_and_fetch_log_output_pointers_only`,
    `sql_get_desc_field_and_rec_log_output_pointers_only`,
    `sql_catalog_functions_log_filters_bounded_and_escaped`,
    `sql_set_cursor_name_and_get_cursor_name_log_strings_or_output_pointer`,
    `sql_native_sql_logs_input_text_and_output_pointer`,
    `sql_bind_col_and_set_desc_rec_log_pointers_and_numeric_args`,
    `sql_copy_desc_logs_source_and_target_handles`,
    `sql_wide_entrypoints_log_decoded_utf16le_strings`,
    `return_code_and_sqlstate_are_logged_for_success_warning_error_no_data_need_data`,
    `diagnostic_handle_rules_for_alloc_copy_and_env`,
    `non_clearing_calls_may_log_a_pre_existing_record`,
    `host_local_validation_normalization_capability_and_state_errors_are_traced`,
    `trace_does_not_record_wire_frames_or_sidecar_internals` — native unit
    (Windows host); expected pass after implementation; no replay.
  - `sdk/src/platform.rs`:
    `current_thread_id_is_nonzero_on_windows_and_matches_get_current_thread_id`,
    `current_thread_id_is_stable_within_a_thread_and_differs_across_threads` —
    native Windows platform tests; expected pass after implementation; no
    replay.
  - `sdk/abi-tests/tests/call_trace.rs`:
    `trace_is_off_by_default_and_creates_no_file`,
    `trace_file_enables_one_line_per_call`,
    `trace_file_relative_path_resolves_against_the_dll_directory`,
    `trace_max_bytes_caps_and_rotates_the_file`,
    `trace_max_bytes_defaults_and_clamps`,
    `trace_redacts_connection_string_secrets_and_malformed_strings`,
    `trace_redacts_sql_connect_authentication`,
    `trace_never_logs_bound_values_put_data_or_output_buffers`,
    `trace_never_logs_diagnostic_message_text`,
    `trace_logs_statement_text_as_supplied`,
    `trace_logs_return_code_and_sqlstate_for_success_warning_error_no_data_need_data`,
    `trace_alloc_handle_env_and_free_handle_env_capture_order`,
    `trace_alloc_handle_env_host_only_after_loaded_config_is_traced`,
    `trace_driver_config_load_failure_is_not_traced`,
    `trace_launch_failure_rollback_is_not_traced`,
    `trace_invalid_handle_calls_are_not_traced`,
    `trace_delegating_wrappers_emit_one_line_under_the_caller_name`,
    `trace_every_exported_entrypoint_writes_one_line_under_its_own_name`,
    `trace_flex_odbc_trace_file_is_independent`,
    `trace_does_not_read_or_write_sql_log`,
    `trace_concurrent_calls_write_complete_lines`,
    `trace_write_failure_does_not_change_return_code_or_post_diagnostic`,
    `trace_does_not_change_odbc_behavior` — ABI tests against the test-trust DLL
    and the mock sidecar; expected pass after implementation; no replay.
  - No test is pending, skipped, or `PENDING_REPLAY`.

## Docs and superseded statements

The coder updates (not this tester):

- `docs/developer/odbc-support.md`: add a "Diagnostics and tracing" section
  covering the two registry values, the line format, redaction, rotation,
  `FLEX_ODBC_TRACE_FILE`, and the DM `SQL.LOG` relationship.
- `docs/developer/grpc-deployment.md`: the registry value table gains
  `TraceFile` and `TraceMaxBytes` rows; note they are read in launch and
  non-launch modes and are diagnostic-only.
- `docs/developer/sidecar-guide.md`: note the host call trace alongside the
  sidecar stderr logs.
- `docs/archive/deferred/open.md`: remove `DEF-2026-12-20-driver-owned-call-trace-log`.
- `docs/archive/deferred/archive/2026-12.md`: mark the entry resolved.
- `sdk/src/trace.rs`, `sdk/src/config.rs`, `sdk/src/odbc/auth/echo.rs`,
  `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/ffi/`, and `sdk/src/platform/`
  module and function doc comments for the new trace configuration, redactor,
  wrapper, and `current_thread_id`.

The architect owns ADR 0030 (Proposed; owner approval pending) and its grill
notes. No existing phase-5 spec statement is superseded; this spec is the
tester's only artifact.

## Conflicts / pending

- **No ODBC reference or capture conflict.** The ODBC reference defines no
  driver-owned trace; this is a driver-defined diagnostic feature. No
  `docs/archive/deferred/open.md` entry is added; the existing
  `DEF-2026-12-20-driver-owned-call-trace-log` is removed by the coder per ADR
  0030 decision 5.
- **ADR 0030 is Proposed.** The spec is authored against the accepted design
  text; if the owner changes the ADR, the spec is revised.
- **Invalid-handle rule (confirmed).** A call whose handle does not resolve to
  a live object of the expected type (a null, stale, bogus, or freed token, or
  a handle of the wrong type) is not traced. A call on a live handle that
  returns `SQL_INVALID_HANDLE` for an argument reason (for example
  `SQLAllocHandle(DBC)` with a live environment and a null output handle) is
  traced with `rc=SQL_INVALID_HANDLE` and the diagnostic handle's SQLSTATE (or
  `-`). ADR 0030 decision 1 was amended to this wording.
- **`SQLSetEnvAttr` `SQL_ATTR_CP_MATCH` value (confirmed).** The entrypoint
  does not read the value for validation, but the trace logs the scalar
  argument as passed: `attr=202 value=<raw decimal>` with
  `rc=SQL_ERROR`/`HYC00` (the scalar is passed by value, not dereferenced).
  ADR 0030 decision 3 was amended to this wording.
- **Statement text residual risk.** Statement text is logged as supplied and may
  contain credentials; the operator must protect the trace file. The driver
  creates no directory and sets no ACL. This is documented, not a conflict.
- **Two processes sharing one `TraceFile` path** are not coordinated; the
  operator gives each process its own file or accepts the risk.
- **A rotation failure drops a line; a line longer than the cap is truncated.**
- **A relative `TraceFile` with an unknown DLL directory disables tracing.**
- **The trace is Windows-only, like the host.**
- **No new dependency.** The UTC timestamp uses a small pure civil-date
  conversion; no time crate is added.
