> **Archived 2026-12-31.** Historical plan for
> [ADR 0005](../adr/0005-dsn-setup-dialog.md); the `flex-odbc-setup/1` contract
> was extracted to ADR 0005 §4. Enumeration is in
> [ADR 0019](../adr/0019-schema-enumeration.md); the `28000` retry prompt is in
> [ADR 0039](../adr/0039-driver-connect-credential-prompt.md). This file keeps
> the dated phase plan and evidence.

# Setup dialog and SQLDriverConnect prompting — implementation plan

Status: design accepted (2026-12-05); all four phases are implemented: 1
(engine), 2 (`ConfigDSN` headless and dialog), 3 (`SQLDriverConnect`
prompting), and 4 (dialog Test button and the opt-in DM smoke). Contract: ADR
0005 and this file. Scope: `ConfigDSN`/`ConfigDSNW` add/configure/remove plus
all four `SQLDriverConnect` completion modes.

## Constraints (read first)

- The setup DLL runs inside `odbcad32.exe`; `SQLGetConfigMode` reports whether
  the Administrator is adding/removing a user or system DSN.
- No `odbc32` import. `odbccp32` is allowed in the setup DLL only; the driver
  DLL does not link it.
- No sidecar is spawned merely to render a dialog. Test is an explicit click.
- The driver's 55-export table is unchanged; the setup DLL exports
  `ConfigDSN`/`ConfigDSNW`.
- `NOPROMPT` with no DSN keeps the exact raw echo, so the captured baselines
  do not move.
- 64-bit Windows only; 64-bit registry view.

## Architecture

```
ConfigDSN/ConfigDSNW (setup DLL)          SQLDriverConnect (driver DLL)
            \                              /
             +---- shared setup engine ---+
             schema | dsn | registry | provider | mode matrix
```

- Setup engine lives in the SDK rlib (`sdk/src/setup_engine/`) so both surfaces run
  identical code.
- The setup DLL is a thin `cdylib` workspace member that re-exports
  `ConfigDSN` and `ConfigDSNW`.
- The host resolves DSN values at connect; the sidecar keeps receiving an
  opaque connection string.

## Phase 1 — Engine (no UI)

Deliverables:

- `sdk/src/setup_engine/schema.rs`: parse and validate the versioned JSON schema
  (types, required, defaults, choices, groups, secret, bounds); reject unknown
  versions, duplicate keys, and `secret` on `int`, `bool`, and `enum`
  properties.
- `sdk/src/setup_engine/dsn.rs`: DSN name validation; read/merge/normalize; the
  connection-string parser (case-insensitive keys, braces/`}}`, semicolons,
  `SQL_NTS`, first occurrence wins).
- `sdk/src/setup_engine/registry.rs`: user/system `ODBC.INI` read/write against an
  injectable root; `[ODBC Data Sources]` and `Driver=` bookkeeping; remove.
  Reuse `platform::registry` where possible.
- `sdk/src/setup_engine/provider.rs`: `SetupProvider` discovery (HKLM driver key),
  one-shot process spawn (no shell, absolute path), stdin/stdout JSON, bounded
  response, malformed/crash/timeout handling, job-object kill on host exit.
- `sdk/src/setup_engine/engine.rs`: mode matrix, completion logic, host validation,
  one retry on an invalid provider `ok`.
- `sdk/src/config.rs`: per-driver ODBCINST.INI key resolution (`lpszDriver`,
  `DRIVER`, DSN `Driver=`), `SetupSchema`/`SetupProvider` values, `flex-odbc`
  fallback.
- A headless scripted driver for the generic dialog.

Tests: unit tests for every module; a stub provider binary for the contract.

Acceptance: all unit and stub-provider tests pass without a window, a sidecar,
or a real registry DSN.

## Phase 2 — ConfigDSN

Deliverables:

- New workspace member `setup/` (cdylib) exporting `ConfigDSN` and
  `ConfigDSNW`; a setup ABI test loads both.
- `ConfigDSN` request handling: `ODBC_ADD_DSN`, `ODBC_CONFIG_DSN`,
  `ODBC_REMOVE_DSN`; doubly-null-terminated attributes; `DSN=` required for
  configure/remove; null `HWND` means no dialogs.
- Scope: `SQLGetConfigMode` (`ODBC_USER_DSN`/`ODBC_SYSTEM_DSN`/`ODBC_BOTH_DSN`);
  `FlexOdbcScope=User|System` fallback for headless/direct calls; user default
  for `BOTH`.
- Generic Win32 dialog: tabs by group, scrolling, validation, masked secrets.
- Provider invocation for add/configure; host-owned remove confirmation.
- Persistence: `[ODBC Data Sources]`, `Driver=`, schema values; no secrets;
  overwrite/remove confirmations when `HWND` is present.
- `scripts/build-sdk.ps1` builds and stages `flex_odbc_setup.dll`.

Tests: direct `ConfigDSN`/`ConfigDSNW` calls with a null `HWND`, an injected
`FLEX_ODBC_ODBCINI_ROOT`, a scripted scope, and the stub provider. Assert the
exact registry layout, overwrite behavior, remove behavior, and the absence of
`PWD`/secret values.

Acceptance: add/configure/remove work for user and system scope; a null-`HWND`
call with complete attributes writes without a dialog; a missing DSN fails
cleanly; no secret is written.

## Phase 3 — SQLDriverConnect prompting

Deliverables:

- `sdk/src/odbc/ffi/connection.rs`: use `DriverCompletion` and `WindowHandle`;
  route through the engine; resolve DSNs for `SQLConnect` and
  `SQLDriverConnect`.
- `OutConnectionString`: merged/completed string when a dialog ran or a DSN was
  resolved; `01004` + `SQL_SUCCESS_WITH_INFO` on truncation; raw echo otherwise.
- Diagnostics: `08001` for missing required values under `NOPROMPT`; `IM008`
  for a null `HWND` in a prompting mode; `SQL_NO_DATA` on cancel; no re-prompt
  on sidecar rejection.
- `SQL_DRIVER_COMPLETE_REQUIRED` disables non-required controls.

Tests: mock sidecar plus stub provider; one test per mode; null-`HWND`;
cancel; truncation; unknown DSN; missing required values; no re-prompt; and a
regression test that the no-DSN `NOPROMPT` echo is unchanged.

Acceptance: all four modes match the matrix; the existing captures are
unchanged; the new tests pass.

## Phase 4 — Test button and DM smoke

Deliverables:

- Generic dialog Test button: on click only, run environment -> connect
  (`NOPROMPT`) -> free against the sidecar with the current values; show
  success/failure inline.
- Provider contract `flags.test` so a custom provider can request the same
  behavior from its own UI (the provider owns the live call).
- `scripts/test-dm.ps1` (opt-in): register the setup DLL, open the 64-bit
  `odbcad32.exe`, create a user DSN, connect, and remove it; skip with a clear
  message when not provisioned.

Acceptance: no sidecar spawn on dialog open; Test spawns and reaps exactly one
child; the opt-in smoke is documented and not in CI.

## Provider contract (`flex-odbc-setup/1`)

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
- `action` is `ok` or `cancel`; remove is host-owned and never sent.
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

## Enumeration (ADR 0019)

Database and schema enumeration is an optional setup aid, not part of the v1
connect path. ADR 0019 records the design (accepted 2026-12-15): a
`supports_enumeration` hello capability, a connection-scoped `enumerate`
request/reply in the v1 envelope, a host-side service in
`sdk/src/setup_engine/enumerate.rs` that runs a transient
environment → connect → probe → free session, the `flex-odbc-setup/1`
provider exchange, and the rule that an unsupported or failed probe is a
non-fatal fallback to free text. Rendering, saving, and connecting never depend
on it. The capability is implemented in five slices: proto plus mock, the host
service, the dialog seam, the provider exchange, and sample adoption with the
cross-implementation probe.

The provider contract above gains one optional response action, `enumerate`,
and the request gains an `enumeration` result on re-invocation. The exact JSON,
the frozen wire and provider contract, the capability-absent and failure
outcomes, and the named host and setup-engine tests are in
`docs/test-specs/phase-6/schema-enumeration.md`; the sample split and the
cross-implementation coverage are in
`docs/test-specs/phase-6/schema-enumeration-samples.md`; ADR 0019 is the design
record.

## Registration and configuration

ODBCINST.INI driver key (HKLM, 64-bit view):

- `Driver` (DLL path), `Setup` (`flex_odbc_setup.dll` path), and the connection
  values `ProtocolType`, the transport values (`TransportEndpoint` outside
  launch mode, `TransportTls*`, `TransportTokenFile`), and the launch values
  (`SidecarLaunchExecutable`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`,
  `SidecarIdleTimeoutMs`). Launch mode reads only `ProtocolType` and the four
  launch values: the host mints its own token and certificate, so a present
  transport value is ignored.
- `SetupSchema` (absolute JSON path) and `SetupProvider` (absolute command
  line) are setup-only. There is no property-file equivalent.
- Launch values are driver-key (administrator) configuration only. A DSN never
  overrides them: they select a process to execute, so they stay out of the
  DSN and connection-string surfaces.

`ODBC.INI` (HKCU or HKLM): `[ODBC Data Sources]` name -> driver description;
`[<DSN>]` `Driver=` plus schema values. No `PWD`, no `secret` fields.

At connect: resolve the driver key from `DRIVER` (or the DSN's `Driver=`), read
the DSN from HKCU then HKLM, merge (explicit values win), forward.

## Testing

- Unit: `sdk/src/setup_engine/**`; counts land with implementation.
- Setup conformance: `test-harness/tests/setup_config_dsn.rs`.
- Prompt conformance:
  `test-harness/tests/connection_driver_connect_prompt.rs`.
- Setup ABI: load `flex_odbc_setup.dll` and resolve `ConfigDSN`/`ConfigDSNW`.
- Overrides: `FLEX_ODBC_ODBCINI_ROOT` for ODBC.INI and
  `FLEX_ODBC_ODBCINST_ROOT` for the driver key, in tests. Run with
  `--test-threads=1`.
- No UI automation in CI; one documented manual `odbcad32.exe` smoke.

## Out of scope / deferred

- `ConfigDriver` (driver installation) — designed in ADR 0020: decision 1
  declines the setup-DLL export, so install and uninstall stay with
  `odbccp32` and the driver key. The no-export contract, its export-table
  guard, and the conditional contract are frozen in
  `docs/test-specs/phase-6/config-driver.md`; owner sign-off on ADR 0020 §1
  remains pending and the implementation stays deferred in `docs/deferred.md`.
- File DSNs: `FILEDSN`, `SAVEFILE`, `.dsn` — decided by ADR 0014. The Driver
  Manager resolves and writes the file; the installer DLL (`odbccp32`) owns
  create/read/write. flex-odbc reads and writes no `.dsn` and adds no export.
- Save-password and any secret persistence — out of scope per ADR 0013. When
  `SAVEFILE` is present the host omits secret keywords from
  `OutConnectionString` (ADR 0014 decision 5; the omission is pending
  implementation, tracked in `docs/deferred.md`).
- Async prompting, 32-bit, Linux/unixODBC.

## Files (anticipated)

- `sdk/src/setup_engine/` (new module: schema, dsn, registry, provider, engine).
- `sdk/src/config.rs` (driver-key resolution, `SetupSchema`/`SetupProvider`).
- `sdk/src/platform.rs` (registry root, provider process, job object).
- `sdk/src/odbc/ffi/connection.rs` (`SQLDriverConnect`/`SQLConnect` prompt and
  DSN resolution).
- `sdk/src/odbc/connection_string.rs` (parser/builder).
- `setup/` (new cdylib workspace member; `ConfigDSN`/`ConfigDSNW`).
- `Cargo.toml`, `scripts/build-sdk.ps1`, `scripts/test.ps1`,
  `scripts/test-dm.ps1` (opt-in).
- `test-harness/tests/setup_config_dsn.rs`,
  `test-harness/tests/connection_driver_connect_prompt.rs`,
  `test-harness/src/bin/stub_setup_provider.rs`.
- `sdk/abi-tests/tests/setup_exports.rs` (or a `setup/abi-tests` crate).
- Docs: ADR 0005, this plan, `docs/roadmap.md`, `docs/deferred.md`,
  `BUILD.md`, `DEVELOPMENT.md`.

## Docs updates

- `docs/roadmap.md`: the prompting/setup bullet points at ADR 0005 and this
  plan; the follow-up table gains a row.
- `docs/deferred.md`: DSN overrides point at this plan; new entries for
  enumeration, `ConfigDriver`, file DSNs, and save-password; the prompting
  entry points at this plan.
- `BUILD.md`: the `Setup=`/`SetupSchema`/`SetupProvider` registration and the
  removal of "no setup DLL yet".
- `DEVELOPMENT.md`: the setup module, connect-time DSN resolution,
  `FLEX_ODBC_ODBCINI_ROOT`, and the new test tiers.
- `.claude/rules/odbc-behavior.md`: updated in the implementation PR, not here.
