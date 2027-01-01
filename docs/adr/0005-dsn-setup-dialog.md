# ADR 0005: Setup dialog and SQLDriverConnect prompting

- **Status:** Accepted; the setup engine and the `ConfigDSN` headless and
  dialog paths (phases 1–2), `SQLDriverConnect` prompting (phase 3), and the
  dialog Test button plus the opt-in DM smoke (phase 4) are implemented.
  Amended 2026-12-08: §5's DSN Add name is read-only when the request supplies
  a DSN, per the `ConfigDSN` reference. Amended 2026-12-11: §2, §7, §8, §12,
  Alternatives considered, and Follow-ups point to ADR 0013 (save-password)
  and ADR 0014 (file DSNs and `SAVEFILE`); no other decision changes.
- **Implementation:** implemented — `sdk/src/setup_engine/`, `setup/src/config_dsn.rs`
- **Date:** 2026-12-05
- **Deciders:** project owner
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (IPC
  concurrency/cancellation), ADR 0003 (object model), ADR 0013 (protected
  credential storage), ADR 0014 (file DSNs and `SAVEFILE`), issue #3,
  `docs/archive/setup-dialog-plan.md`, `docs/roadmap.md`, `docs/deferred.md`,
  `docs/architecture/design-review.md`
- **Wire impact:** none in v1. Database/schema enumeration would add a future
  probe request (deferred).

## Context

`SQLDriverConnect` currently ignores `DriverCompletion` and `WindowHandle`
(`sdk/src/odbc/ffi/connection.rs`): it forwards the raw connection string to
the sidecar and echoes it back. `SQL_DRIVER_PROMPT`, `SQL_DRIVER_COMPLETE`, and
`SQL_DRIVER_COMPLETE_REQUIRED` behave like `SQL_DRIVER_NOPROMPT`. There is no
setup DLL, so the driver cannot be registered or configured through the Windows
ODBC Data Source Administrator, and no per-DSN `ODBC.INI` values are read.

flex-odbc is an SDK: implementers define their own connection properties and
must be able to ship a setup UI and a connect prompt without forking the driver
or writing Rust UI code. The design must also preserve the existing invariants:
64-bit Windows only; no `odbc32` (Driver Manager) import; hermetic, DM-free
tests by default; the driver's 55-export ABI surface unchanged; and the
captured baselines unchanged.

Three facts constrain the design:

1. The setup DLL runs inside `odbcad32.exe`. `SQLConfigDataSource` maps
   `ODBC_ADD_SYS_DSN`/`ODBC_CONFIG_SYS_DSN`/`ODBC_REMOVE_SYS_DSN` to the user
   request values before calling `ConfigDSN`, and sets an internal installer
   configuration mode for the duration. The scope is therefore not in
   `lpszAttributes`.
2. `SQLGetConfigMode` (installer DLL, `odbccp32`) reports that mode as
   `ODBC_USER_DSN`, `ODBC_SYSTEM_DSN`, or `ODBC_BOTH_DSN`. For `BOTH`, the
   documented lookup is `HKCU` first, then `HKLM`.
3. The setup DLL may call the installer DLL but must not import the Driver
   Manager (`odbc32`). `odbccp32` is a separate DLL and is already the component
   the Administrator uses to load a setup DLL.

## Decisions

### 1. One shared engine, two surfaces

A setup engine (schema, DSN resolution, registry persistence, provider
invocation, mode matrix) lives in the SDK rlib. It is compiled into:

- `flex_odbc_setup.dll`, a thin `cdylib` exporting `ConfigDSN` and
  `ConfigDSNW`, registered through `Setup=` in `ODBCINST.INI`; and
- `flex_odbc.dll`, which uses the same engine for `SQLDriverConnect` prompting.

There is no runtime dependency between the two DLLs, and the driver's
55-symbol export table is unchanged.

### 2. v1 scope and staging

v1 has two phases:

1. `ConfigDSN`/`ConfigDSNW` add, configure, and remove for user and system
   DSNs.
2. All four `DriverCompletion` modes for `SQLDriverConnect`.

Out of v1: `ConfigDriver` (driver installation), file DSNs /
`FILEDSN` / `SAVEFILE`, save-password/secret persistence, asynchronous
prompting, 32-bit, and Linux. ADR 0014 decides file DSNs and `SAVEFILE`: the
Driver Manager and the installer DLL own the `.dsn`, and the host neither
reads nor writes one. ADR 0013 decides save-password: no secret is persisted.
`ConfigDriver` stays deferred to its own ADR. Database/schema enumeration is
deferred to a future wire probe request.

### 3. Declarative property schema

Connection properties are declared in a versioned JSON schema. Its path comes
from the `ODBCINST.INI` driver key value `SetupSchema`; there is no
property-file fallback (ADR 0007 decision 1a). Each property has:

`key`, `label`, `type` (`string`, `int`, `bool`, `path`, `password`, `enum`),
`required`, `default`, `choices`, `secret`, `group`, `help`.

Properties are grouped; each `group` becomes a tab (pagination is by tab, with
vertical scrolling inside a tab). The schema is read and validated without
spawning a sidecar, so the dialog works even when the implementation command is
broken.

### 4. Generic dialog and optional out-of-process provider

The built-in dialog renders the schema. An implementer may replace it with an
out-of-process provider, discovered from the HKLM driver key value
`SetupProvider` (an absolute command line).

- One provider process per dialog invocation, launched directly (no shell, no
  `PATH` lookup), JSON on stdin/stdout, stderr logged.
- The request and response use the contract id `flex-odbc-setup/1`.
- Modes are `add`, `configure`, and `connect_prompt`; remove is host-owned.
- The host validates required fields and persists; the provider validates
  first. If the host rejects a returned `ok`, it re-invokes once with a retry
  reason, then fails.
- The provider owns any live behavior for its own UI. The generic dialog's Test
  button runs the real environment -> connect (`NOPROMPT`) -> free path against
  the sidecar, only on an explicit click. Nothing spawns a sidecar merely to
  render a dialog.

#### Provider contract (`flex-odbc-setup/1`)

Request (stdin, UTF-8 JSON):

```json
{
  "contract": "flex-odbc-setup/1",
  "mode": "add",
  "driver": "flex-odbc",
  "dsn": "Sales",
  "scope": "user",
  "hwnd": "123456",
  "schema": { "version": 1, "groups": [ { "name": "Connection", "properties": [ ] } ] },
  "values": { "Server": "localhost" },
  "secret_keys": ["PWD"],
  "flags": { "test": true, "required_only": false, "editable_keys": ["PWD"] },
  "retry": { "reason": "missing_required", "keys": ["Server"] }
}
```

Response (stdout, UTF-8 JSON):

```json
{
  "contract": "flex-odbc-setup/1",
  "action": "ok",
  "dsn": "Sales",
  "values": { "Server": "localhost", "PWD": "secret" },
  "diagnostics": [ { "severity": "error", "message": "..." } ]
}
```

Rules:

- One process per invocation; stdin is the request; stdout is the response and
  nothing else; stderr is logged; exit 0 means a response was written.
- Nonzero exit, malformed JSON, a wrong contract id, or a timeout is a dialog
  failure (`IM008` for prompt, installer error for `ConfigDSN`).
- `action` is `ok` or `cancel`; remove is host-owned and never sent. The
  `enumerate` action is defined in ADR 0019 §5.
- `flags.required_only` is true for `SQL_DRIVER_COMPLETE_REQUIRED`: the
  provider's UI keeps required controls enabled and disables the rest, except
  properties named in `flags.editable_keys`. It is false in every other mode.
- `flags.editable_keys` is an additive, defaulted JSON array of schema property
  keys that stay editable even when `required_only` is true. It is `["PWD"]`
  on the missing-password prompt and `["PWD", "UID"]` (the schema user property
  key when declared) on the sidecar `28000` retry prompt (ADR 0039); it is
  empty for every other prompt. The
  contract id `flex-odbc-setup/1` and the schema version 1 are unchanged.
  **Compatibility rule:** a provider ignores unknown flag fields, and an absent
  `editable_keys` defaults to an empty array, so older providers keep working
  without the field.
- The provider validates first; the host re-validates and may re-invoke once
  with `retry`, then fails.
- Properties and secrets never appear in argv or the command line.

### 5. Mode matrix

The same pages and code run in every mode; the mode toggles chrome only:

| Mode | Name field | Prefill | Terminal action |
|---|---|---|---|
| DSN add | editable, validated when no DSN is supplied; read-only when the request supplies one | schema defaults | Save writes the DSN |
| DSN configure | read-only | registry values | Save writes changes |
| DSN remove | read-only | registry values | Confirm, then delete |
| Connect prompt | read-only when the connection string supplies a DSN; absent otherwise | connection string + resolved DSN + defaults | Connect; never persists |
| Driver install (`ConfigDriver`) | out of v1 | | |

Cancel in any mode writes nothing. In a connect prompt, cancel returns
`SQL_NO_DATA`.

The Add rule follows the `ConfigDSN` reference: if a DSN is passed in
`lpszAttributes`, the dialog displays it but does not let the user change it.
An add that starts without a DSN (only the generic-dialog path) collects the
name in the dialog. The host pins the final name to a supplied DSN, so neither
the dialog nor an out-of-process provider can rename it. A supplied name that
is present but blank-only is invalid (`ODBC_ERROR_INVALID_DSN`); it is never
normalized to "no name", because a caller that sent `DSN=` meant to name a
source. A connect prompt shows a supplied DSN read-only so the user can see
which source is being completed; with no supplied DSN the row is absent.

The DSN description shown by the Driver Manager in `[ODBC Data Sources]` is
registry metadata written by the setup registry layer. It is not a schema
property and has no dialog field; the only property schema is the connection
configuration.

### 6. Connect-time DSN resolution

The host, not the sidecar, resolves `DSN=` at `SQLConnect` and
`SQLDriverConnect`:

1. Read the user DSN (`HKCU\Software\ODBC\ODBC.INI\<DSN>`), then the system DSN
   (`HKLM\...`), matching `SQLGetConfigMode`'s `BOTH` order.
2. Merge: explicit connection-string/argument values win; the first occurrence
   of a repeated keyword wins; `Driver=` comes from the DSN entry.
3. Forward the merged keyword set to the sidecar.

`OutConnectionString` returns the merged/completed string only when a dialog
completed or a DSN was resolved; truncation is `01004` +
`SQL_SUCCESS_WITH_INFO`. A `NOPROMPT` connection with no `DSN` keeps today's
exact raw echo, preserving the captured baselines. A `DSN` not present in the
registry is forwarded unchanged; the Driver Manager owns `IM002`.

The connection-string parser is host code: case-insensitive keys,
case-sensitive values, braces `{}` with `}}` escaping, semicolons, trailing
semicolons, and `SQL_NTS` lengths.

### 7. DriverCompletion semantics

| Mode | Dialog | Condition |
|---|---|---|
| `SQL_DRIVER_NOPROMPT` | never | missing schema-required values -> `SQL_ERROR`/`08001` naming them |
| `SQL_DRIVER_COMPLETE` | only when required values are missing | otherwise connect |
| `SQL_DRIVER_PROMPT` | always | prefilled even when complete |
| `SQL_DRIVER_COMPLETE_REQUIRED` | only when required values are missing | non-required controls disabled |

- Cancel in a prompting mode returns `SQL_NO_DATA`.
- A null `WindowHandle` in any mode other than `NOPROMPT` returns
  `SQL_ERROR`/`IM008`. `HY092` is the Driver Manager's own check.
- "Incorrect" means schema-invalid, not sidecar-rejected. A sidecar rejection
  returns its error (`08001` or mapped) and does not re-open the dialog.
- `UID`/`PWD` are returned in `OutConnectionString` only when supplied or
  entered; they are never synthesized and never persisted. When the input
  carries `SAVEFILE`, the secret-valued keywords (`PWD`, the OAuth2
  secret/token keywords, `ApiKey`, `AccessToken`, and any schema property
  marked `secret`) are omitted from `OutConnectionString` so the Driver
  Manager cannot write them into the `.dsn` (ADR 0014 decision 5).

### 8. Persistence and scope

Persistence uses our own registry layer with an injectable root, mirroring
`SQLWriteDSNToIni`:

- `SQLGetConfigMode` at `ConfigDSN` entry: `ODBC_USER_DSN` -> `HKCU`,
  `ODBC_SYSTEM_DSN` -> `HKLM` (fail cleanly when not elevated),
  `ODBC_BOTH_DSN` -> user by default.
- A headless/direct caller may pass `FlexOdbcScope=User|System` in
  `lpszAttributes`; this keyword is accepted by `ConfigDSN` only.
- Validate the DSN name before writing (non-empty, not blank-only, no
  backslash, within the ODBC DSN-length limit).
- Maintain the `[ODBC Data Sources]` list and the section's `Driver=` value;
  remove both on delete.
- Confirm overwrite/remove when a window handle is present.
- Never write `PWD` or any schema property marked `secret`.
- A file DSN is never written here: the Driver Manager saves a `.dsn` from
  `OutConnectionString` on `SAVEFILE`, and §7 keeps the secret keywords out of
  it (ADR 0014). File-DSN create/read/write is `odbccp32`, not this layer.

### 9. Driver identity and lookup

The ODBCINST.INI key follows the driver, not a fixed constant:
`ConfigDSN` uses `lpszDriver`; a connection uses the `DRIVER` keyword or the
resolved DSN's `Driver=` value. If that value is a DLL path, match the
ODBCINST.INI entry whose `Driver` value is that path. Fall back to
`flex-odbc`. `SetupSchema` and `SetupProvider` are read from HKLM only, never
from a DSN or HKCU.

### 10. Packaging

- New workspace member (for example `setup/`) built as a `cdylib` producing
  `flex_odbc_setup.dll`; it depends on the SDK rlib and exports `ConfigDSN`
  and `ConfigDSNW` only.
- `scripts/build-sdk.ps1` builds and stages it beside `flex_odbc.dll`;
  `ODBCINST.INI` `Setup=` points at it.
- The driver DLL continues to export exactly the 55 ODBC entrypoints.

### 11. Testability

- Unit tests for schema parsing/validation, DSN registry IO against an
  injected root, merge/normalize, the mode matrix, and completion logic.
- A stub provider test binary drives the contract (ok/cancel/crash/malformed/
  timeout).
- The generic dialog keeps all logic outside the window procedure; a headless
  scripted mode covers it in CI. No UI automation; one manual smoke through
  the 64-bit `odbcad32.exe`.
- Prompt tests use the mock sidecar plus the stub provider.
- Setup conformance tests use a test-only `FLEX_ODBC_ODBCINI_ROOT` override so
  they never touch real DSNs.
- `scripts/test.ps1` stays hermetic and DM-free; the DM/`odbcad32` smoke is an
  opt-in tier.

### 12. Deferrals

Recorded in `docs/deferred.md`:

- Database/schema enumeration: needs a wire probe request and a host-side
  service for out-of-process providers.
- `ConfigDriver`, file DSNs/`FILEDSN`/`SAVEFILE`, and save-password.
  `ConfigDriver` remains deferred; ADR 0014 decides file DSNs and `SAVEFILE`,
  and ADR 0013 decides save-password.
- The `.claude/rules/odbc-behavior.md` update lands with implementation, not
  with this design.

### 13. Win32 adapter placement

The host-core rule that OS-specific code lives in `sdk/src/platform.rs` and
`sdk/src/ipc/` applies to the driver core. The setup surfaces keep their Win32
adapters beside the setup engine instead of moving them into `platform.rs`:

- `sdk/src/setup_engine/dialog.rs` — `Win32Dialog` and its `win32` submodule (window
  class registration, `CreateWindowExW`, the message loop, controls, owner-draw),
  beside the OS-independent `DialogModel` they render.
- `setup/src/confirm.rs` — `Win32Confirm`, the `MessageBoxW` Yes/No adapter.
- `setup/src/installer.rs` — the dynamically resolved `odbccp32.dll` loader and
  installer error posting.

`sdk/src/platform.rs` stays the home for OS abstractions the host core uses
directly: the registry root, the process Job Object, ANSI/UTF-16 conversion, and
the module path. This is an explicit exception, not a second convention: the
setup engine is linked into both DLLs, the UI adapters are reached only from a
prompting surface, and the dialog's window procedure holds no behavior beyond
moving controls and forwarding edits to `DialogModel`.

Rationale: the generic dialog is a UI adapter, not host-core platform code, and
`Win32Confirm` and the installer loader already live in the `setup` crate. A
mechanical move into `sdk/src/platform/win32/` would separate the adapter from
the model it mirrors without changing behavior. This decision resolves finding
G9 in `docs/architecture/design-review.md`; `CLAUDE.md` states the exception.

## Security

- Provider command and schema path are HKLM-only (administrator-controlled),
  absolute, with no shell or `PATH` lookup. They are never read from a DSN or
  HKCU, so a user-writable DSN cannot redirect the dialog to an executable.
- Properties and secrets travel in stdin JSON, never in argv or the command
  line; secrets are never logged, and secret fields are masked in the UI.
- No secret persistence. `PWD` and `secret` properties are not written to the
  registry.
- Nothing spawns a sidecar merely to render a dialog; Test is an explicit
  click.
- The provider inherits the integrity level of `odbcad32.exe` (elevated for
  system DSNs). The registered executable must be trusted and in a protected
  location; this is documented as an installer responsibility.
- Bound the schema and provider response sizes, set a job object on the
  provider process so it cannot outlive the host, and treat malformed output as
  a dialog failure.
- 64-bit only; 64-bit registry view, consistent with #107.

## Consequences

### Positive

- SDK implementers get a generic setup dialog and prompt with no UI code, or a
  full custom UI in any language, without forking the driver.
- No wire change and no sidecar-spawn lifecycle change; driver-level values
  stay in the `ODBCINST.INI` driver key.
- `NOPROMPT` with no DSN keeps the existing raw echo, so the captured baselines
  do not move.
- The setup DLL is a separate artifact; the driver ABI and its export test are
  untouched.

### Risks and mitigations

- The provider is a new trusted component and inherits elevation. Mitigation:
  HKLM-only discovery, absolute path, no shell, documented trust boundary.
- `SQLGetConfigMode` adds `odbccp32` to the setup DLL. Mitigation: the setup
  DLL already exists to work with the installer; the driver does not link it.
- The generic dialog is only as rich as the schema types. Mitigation: the
  provider escape hatch.
- Host-side DSN resolution could diverge from the Driver Manager. Mitigation:
  the documented order (`HKCU` then `HKLM`), first-occurrence-wins, and explicit
  values winning; unknown DSNs are forwarded unchanged.
- Schema drift between the JSON and sidecar expectations. Mitigation: validate
  required fields only; the sidecar remains authoritative for acceptance.

### Compatibility

`SQLConnect`/`SQLDriverConnect` behavior changes only when a real DSN is
resolved or a dialog runs. The no-DSN `NOPROMPT` path is byte-for-byte
unchanged. The 55 driver exports are unchanged; the new exports live in the
setup DLL.

## Alternatives considered

- **Export `ConfigDSN` from the driver DLL.** Rejected: changes the pinned
  driver export table and loads UI/setup code into every application process.
- **Persist through `SQLWriteDSNToIni`/`SQLWritePrivateProfileString`.**
  Rejected for v1: it honors the installer scope automatically but makes
  registry tests non-hermetic. `SQLGetConfigMode` gives the same scope
  information while keeping our injectable layer.
- **Provider-only UI.** Rejected: no zero-code path for SDK implementers.
- **In-process plugin DLL or CLR hosting.** Rejected: architecture coupling,
  trust, and language lock-in.
- **Elevation-based scope detection.** Rejected: an elevated Administrator on
  the User tab still reports a user DSN; `SQLGetConfigMode` is exact.
- **Sidecar-declared schema.** Rejected for v1: the setup dialog must render
  when the sidecar cannot start; a protocol addition would be needed.
- **Database/schema enumeration in v1.** Rejected: needs a wire probe and a
  provider callback channel; deferred.
- **File DSNs in v1.** Rejected: separate surface (`.dsn`, `FILEDSN`,
  `SAVEFILE`); ADR 0014 decides the Driver Manager owns it and the host reads
  and writes no `.dsn`.

## Follow-ups

- Wire probe for database/schema enumeration, and a host-side probe service for
  out-of-process providers.
- `ConfigDriver` for driver installation (its own ADR).
- File DSNs: `FILEDSN`, `SAVEFILE`, `.dsn` read/write — decided by ADR 0014
  (Driver Manager / `odbccp32` owned; no host surface).
- Save-password — decided out of scope by ADR 0013; no further design unless a
  named consumer appears.
- Update `.claude/rules/odbc-behavior.md` with the implemented prompt behavior
  in the implementation PR.
- Extend the opt-in DM tier to register the setup DLL and exercise
  `odbcad32.exe`.

## References

- SQLDriverConnect: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- ConfigDSN: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17
- SQLConfigDataSource: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconfigdatasource-function?view=sql-server-ver17
- SQLGetConfigMode: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconfigmode-function?view=sql-server-ver17
- SQLSetConfigMode: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconfigmode-function?view=sql-server-ver17
- SQLWriteDSNToIni: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlwritedsntoini-function?view=sql-server-ver17
