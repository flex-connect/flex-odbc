# Setup dialog: Test button, provider `flags.test`, and opt-in DM smoke (Phase 6, ADR 0005 phase 4)

Task: `6-setup-test-button`. Branch: `feat/setup-test-button`.

Scope: the generic Win32 setup dialog's **Test** button, the live
environment -> connect (`SQL_DRIVER_NOPROMPT`) -> free path behind it, the
provider-contract `flags.test` signal, and an opt-in `scripts/test-dm.ps1`
smoke. The button and its behavior live in the shared dialog model/adapters
from phases 2b and 3b; the provider contract shape is phase 1c's. No sidecar is
spawned merely to render a dialog; only an explicit Test click (or the existing
ConnectPrompt terminal Connect) spawns one.

This fixture is host-internal: there is no SQL Server oracle for a setup
dialog. It follows the phase-1a–2a convention: the architect writes the spec
from the reference and the ADR; no capture, no scenario, no
`REQUIRED_SCENARIOS`, baseline, `PENDING_REPLAY`, mock-sidecar, or
`tools/sqlserver-baseline` change. The ConfigDSN page does not define a Test
button; ADR 0005 §4 and the phase-4 plan govern the Test behavior, and the
reference supplies only the surrounding `ConfigDSN` contract.

Normative sources, in order: the ConfigDSN reference page (digested below),
ADR 0005 §§4 and 11 (digested below), `docs/archive/setup-dialog-plan.md` phase 4 and
the provider contract, then the frozen decisions below where those leave a
detail open.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17

## Reference digest

Verbatim from the ConfigDSN page. Do not paraphrase.

### Returns

> The function returns TRUE if it is successful, FALSE if it fails.

### Diagnostics / `*pfErrorCode`

> When **ConfigDSN** returns FALSE, an associated *\*pfErrorCode* value is
> posted to the installer error buffer by a call to **SQLPostInstallerError**
> and can be obtained by calling **SQLInstallerError**. The following table
> lists the *\*pfErrorCode* values that can be returned by **SQLInstallerError**
> and explains each one in the context of this function.

> | *\*pfErrorCode* | Error | Description |
> | --- | --- | --- |
> | ODBC\_ERROR\_INVALID\_HWND | Invalid window handle | The *hwndParent* argument was invalid. |
> | ODBC\_ERROR\_INVALID\_KEYWORD\_VALUE | Invalid keyword-value pairs | The *lpszAttributes* argument contained a syntax error. |
> | ODBC\_ERROR\_INVALID\_NAME | Invalid driver or translator name | The *lpszDriver* argument was invalid. It could not be found in the registry. |
> | ODBC\_ERROR\_INVALID\_REQUEST\_TYPE | Invalid type of request | The *fRequest* argument was not one of the following: ODBC\_ADD\_DSN ODBC\_CONFIG\_DSN ODBC\_REMOVE\_DSN |
> | ODBC\_ERROR\_REQUEST\_FAILED | *Request* failed | Could not perform the operation requested by the *fRequest* argument. |
> | ODBC\_ERROR\_DRIVER\_SPECIFIC | Driver- or translator-specific error | A driver-specific error for which there is no defined ODBC installer error. The *SzError* argument in a call to the **SQLPostInstallerError** function should contain the driver-specific error message. |

### Argument rules

> *hwndParent* [Input] Parent window handle. The function will not display any
> dialog boxes if the handle is null.

> *fRequest* [Input] Type of request. The *fRequest* argument must contain one
> of the following values: ODBC\_ADD\_DSN: Add a new data source.
> ODBC\_CONFIG\_DSN: Configure (modify) an existing data source.
> ODBC\_REMOVE\_DSN: Remove an existing data source.

> *lpszDriver* [Input] Driver description (usually the name of the associated
> DBMS) presented to users instead of the physical driver name.

> *lpszAttributes* [Input] A doubly null-terminated list of attributes in the
> form of keyword-value pairs.

> To display a dialog box, *hwndParent* must not be null.

> If **ConfigDSN** cannot get complete connection information for a data
> source, it returns FALSE.

> If a data source name is passed to **ConfigDSN** in *lpszAttributes*,
> **ConfigDSN** checks that the name is valid. If the data source name matches
> an existing data source name and *hwndParent* is null, **ConfigDSN**
> overwrites the existing name. If it matches an existing name and
> *hwndParent* is not null, **ConfigDSN** prompts the user to overwrite the
> existing name.

**The page defines no Test button, connection-test action, or live-connection
UI.** It defines only the surrounding add/configure/remove contract above. The
Test behavior is governed by ADR 0005 §4 and the frozen decisions in this
spec.

Verbatim from ADR 0005 §4 (generic dialog and optional provider):

> The built-in dialog renders the schema. An implementer may replace it with an
> out-of-process provider, discovered from the HKLM driver key value
> `SetupProvider` (an absolute command line).
>
> - One provider process per dialog invocation, launched directly (no shell, no
>   `PATH` lookup), JSON on stdin/stdout, stderr logged.
> - The request and response use the contract id `flex-odbc-setup/1`.
> - Modes are `add`, `configure`, and `connect_prompt`; remove is host-owned.
> - The host validates required fields and persists; the provider validates
>   first. If the host rejects a returned `ok`, it re-invokes once with a retry
>   reason, then fails.
> - The provider owns any live behavior for its own UI. The generic dialog's Test
>   button runs the real environment -> connect (`NOPROMPT`) -> free path against
>   the sidecar, only on an explicit click. Nothing spawns a sidecar merely to
>   render a dialog.

Verbatim from ADR 0005 §11 (testability):

> - The generic dialog keeps all logic outside the window procedure; a headless
>   scripted mode covers it in CI. No UI automation; one manual smoke through
>   the 64-bit `odbcad32.exe`.
> - `scripts/test.ps1` stays hermetic and DM-free; the DM/`odbcad32` smoke is an
>   opt-in tier.

Verbatim from `docs/archive/setup-dialog-plan.md` phase 4:

> - Generic dialog Test button: on click only, run environment -> connect
>   (`NOPROMPT`) -> free against the sidecar with the current values; show
>   success/failure inline.
> - Provider contract `flags.test` so a custom provider can request the same
>   behavior from its own UI (the provider owns the live call).
> - `scripts/test-dm.ps1` (opt-in): register the setup DLL, open the 64-bit
>   `odbcad32.exe`, create a user DSN, connect, and remove it; skip with a clear
>   message when not provisioned.
>
> Acceptance: no sidecar spawn on dialog open; Test spawns and reaps exactly one
> child; the opt-in smoke is documented and not in CI.

## Frozen decisions

The architect's phase-4 decisions are frozen as follows.

**A. Where Test appears.** The generic dialog shows a Test button in `Add`,
`Configure`, and `ConnectPrompt`. `Remove` has no dialog, so it has no Test.

**B. No sidecar on render.** Rendering/opening the dialog allocates no sidecar.
Only an explicit Test click — and the existing `ConnectPrompt` terminal
Connect — spawns.

**C. Validate first.** On Test, sync the controls into the headless model and
validate the current values with the same rules the engine persists
(`validate_values`, plus the DSN-name rule for `Add`). Invalid values show
those problems inline, spawn nothing, and leave the dialog open.

**D. One live test.** Valid values run exactly ONE environment allocation ->
`SQLDriverConnect` with `SQL_DRIVER_NOPROMPT` and a connection string built
from the current declared values -> free the environment whether the connect
succeeded or failed (reaps the sidecar). No registry write, no DSN creation, no
dialog submission. The result is shown inline in a multi-line, word-wrapped,
read-only status area sized to its content (scrollable when longer than the
maximum), not a modal: success text, or a failure text carrying the driver
SQLSTATE and message when available. The complete text is shown, including
multi-line launch-failure diagnostics and validation problems appended by
`show_test_status`. A configuration/discovery failure is an inline failure, not
a panic; allocated handles are still freed.

**E. Provider contract.** The host sets `SetupFlags.test = true` for every
provider request it sends (`add`, `configure`, `connect_prompt`). A provider
owns the live test in its own UI; the host runs no Test in the provider path.
`Remove` sends no request. `required_only` semantics are unchanged.

**F. Headless seam.** All Test behavior lives in the dialog model, with a
scriptable connection-tester seam. Unit tests must cover: zero calls on open;
exactly one call per click; invalid values make zero calls; the exact current
values (including secrets) reach the tester; success and failure status text;
failures leave the dialog open; a second click runs again; freeing/reaping on
failure. The production tester is the in-process host
environment -> connect (`NOPROMPT`) -> free path; no `odbc32` import, no new
driver export, and not the setup provider.

**G. DM smoke.** New opt-in `scripts/test-dm.ps1`, never referenced by
`scripts/test.ps1` or CI. It exits 0 with a clear skip message when the DLLs,
registry driver key, or DSN provisioning are absent; it may offer an explicit
install/provision switch that writes HKCU user-scope keys only. It uses the
staged `flex_odbc.dll` and `flex_odbc_setup.dll`, registers a user DSN, opens
64-bit `%SystemRoot%\System32\odbcad32.exe` (reject 32-bit), instructs the human
to add the DSN, click Test (success), and remove it, then verifies/cleans the
DSN and driver keys. No UI automation.

**H. No wire change.** No proto, mock, golden replay, or query-tier change.
Gate is `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`.\scripts\test.ps1`; all tests run with `--test-threads=1`.

## Expected file surface

- `sdk/src/setup_engine/dialog.rs` — the model's Test state, the
  `ConnectionTester` seam and scripted tester, the Test button, the inline
  status area, and the Win32 adapter. `Win32Dialog::new` takes the tester as a
  `Box<dyn ConnectionTester>` (plus the owner handle), stores it in
  `DialogState`, and the window's Test handler calls
  `DialogModel::test_connection` with that injected tester instead of
  constructing `HostConnectionTester` inside the window procedure.
- `sdk/src/odbc/connect.rs` — the moved production tester: `HostConnectionTester`
  and its `test_connection_string` / allocation / connect / free helpers, and
  `run_prompt`, which constructs `HostConnectionTester` and passes it as
  `Box<dyn ConnectionTester>` to `Win32Dialog::new`. In this location it
  reuses the handles allocation and the existing `release_connection` +
  `Environment::dissolve` teardown instead of keeping a second copy of the
  alloc/free policy.
- `sdk/src/setup_engine/engine.rs` — `provider_request` sets `flags.test = true`.
- `sdk/src/setup_engine/provider.rs` — `SetupFlags` serialization/unit test.
- `setup/src/config_dsn.rs` — constructs `HostConnectionTester` and passes it
  as `Box<dyn ConnectionTester>` to `Win32Dialog::new`.
- `sdk/src/odbc/ffi/mod.rs` — drop the `crate::odbc::ffi::HostConnectionTester`
  re-export; the tester now lives in `sdk/src/odbc/connect.rs`.
- `test-harness/tests/setup_config_dsn.rs` and/or
  `test-harness/tests/connection_driver_connect_prompt.rs` — `flags.test`
  observation and the production tester against the mock sidecar.
- `scripts/test-dm.ps1` — new opt-in smoke.
- `DEVELOPMENT.md` — Test button, `flags.test`, `test-dm.ps1`, test counts and
  manual smoke. `BUILD.md` only if a command changes.

No baseline scenario, `REQUIRED_SCENARIOS`, `function-baselines.json`,
`query-baselines.json`, `test-data/expected/*`, `PENDING_REPLAY`, mock sidecar,
proto, sample, or export-table change. Replay classification does not apply to
this host-internal fixture.

## Behavior matrix

| Mode | Test button | Terminal action | Sidecar on open | Sidecar on Test | Test result |
|---|---|---|---|---|---|
| `Add` | yes | Save | no | one env -> connect (`NOPROMPT`) -> free | inline, dialog open |
| `Configure` | yes | Save | no | one env -> connect (`NOPROMPT`) -> free | inline, dialog open |
| `ConnectPrompt` | yes | Connect (existing; spawns) | no | one env -> connect (`NOPROMPT`) -> free | inline, dialog open |
| `Remove` | no dialog | Remove (host-owned) | n/a | n/a | n/a |

| Provider request | Sent | `flags.test` | `flags.required_only` | Host runs Test |
|---|---|---|---|---|
| `add` | yes | `true` | per `COMPLETE_REQUIRED` | no; provider owns it |
| `configure` | yes | `true` | per `COMPLETE_REQUIRED` | no; provider owns it |
| `connect_prompt` | yes | `true` | per `COMPLETE_REQUIRED` | no; provider owns it |
| remove | no | n/a | n/a | n/a |

## Frozen API surface

Names are frozen; private layout and exact pixel geometry are the coder's
choice. The shapes mirror the existing `ScriptedDialog`/`ScriptedConfirm` seams.

### Dialog model (`sdk/src/setup_engine/dialog.rs`)

```rust
/// The current inline Test state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestStatus {
    /// No Test has run in this dialog.
    Idle,
    /// The last Test click had invalid values; `problems()` carries them.
    Invalid,
    /// The last live test connected.
    Success,
    /// The last live test failed; the driver's details when available.
    Failed {
        sql_state: Option<String>,
        message: String,
    },
}

/// One live test request: the dialog's current values, secrets included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRequest {
    pub mode: Mode,
    pub driver: String,
    pub dsn: Option<String>,
    pub values: BTreeMap<String, String>,
    pub secret_keys: Vec<String>,
}

/// A live environment -> connect (`NOPROMPT`) -> free.
pub trait ConnectionTester {
    /// Never panics; a discovery/spawn/connect failure is `TestOutcome::Failed`.
    fn test(&mut self, request: &TestRequest) -> TestOutcome;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestOutcome {
    Success,
    Failed {
        sql_state: Option<String>,
        message: String,
    },
}

/// Headless tester: one outcome per call; an empty script fails.
pub struct ScriptedConnectionTester { /* private */ }

impl ScriptedConnectionTester {
    pub fn new(outcomes: impl IntoIterator<Item = TestOutcome>) -> Self;
    /// The requests passed to `test`, in order.
    pub fn observed(&self) -> &[TestRequest];
}
impl ConnectionTester for ScriptedConnectionTester { /* ... */ }

impl DialogModel {
    /// Whether this mode shows the Test button (`Add`/`Configure`/
    /// `ConnectPrompt`; never `Remove`).
    pub fn test_visible(&self) -> bool;
    pub fn test_status(&self) -> &TestStatus;
    /// Human-readable status line; never contains a secret value.
    pub fn test_status_text(&self) -> String;
    /// Sync is the adapter's job; this validates the model's current values
    /// with `try_submit`'s rules and, when valid, calls `tester` exactly once.
    /// It never returns a `DialogOutcome`, so the dialog stays open.
    pub fn test_connection(&mut self, tester: &mut dyn ConnectionTester) -> &TestStatus;
}
```

`test_connection` first applies the existing DSN-name rule when
`name_editable()` and then `engine::validate_values`, storing any problems in
`problems()` and returning `TestStatus::Invalid` **without** calling the
tester. When valid it clears `problems()` and calls the tester once with the
model's current `dsn`, `values` (including secrets), `secret_keys`, mode, and
driver. The status is `Success`/`Failed` from the outcome. The exact status
text is not contractual; tests assert the variant and, for a failure, that the
text carries the SQLSTATE and message when present.

### Production tester

`HostConnectionTester` (name frozen; `sdk/src/odbc/connect.rs`) implements
`ConnectionTester` using the host's own in-process path. It reuses the handles
allocation and the existing `release_connection` + `Environment::dissolve`
teardown instead of keeping a second copy of the alloc/free policy:

1. Allocate one environment (`SQLAllocHandle(ENV)`); this spawns one sidecar.
2. Allocate one DBC under it.
3. Build a connection string from the current declared values (canonical
   `quote_value` rules, secrets included) and call the shared connect path with
   `SQL_DRIVER_NOPROMPT`.
4. Free the DBC, then the ENV, in every path — success, connect failure,
   discovery/spawn failure, and early return. Freeing the ENV reaps the
   sidecar; the DBC is freed first because a live child blocks the ENV free.
5. Map the connect return/SQLSTATE/message to `TestOutcome`; map a discovery or
   spawn failure to `Failed` with whatever SQLSTATE/message the host recorded,
   never a panic.

It imports no `odbc32`, adds no exported symbol, and never invokes the setup
provider.

### Win32 adapter

- One `BUTTON` labeled `Test` when `test_visible()`, placed with the terminal
  and Cancel buttons. Exact layout is the coder's choice.
- On click: read every control back into the model (`set_text`,
  `set_checked`, `set_choice`, `set_dsn`) and call
  `model.test_connection` with the `Box<dyn ConnectionTester>` injected through
  `Win32Dialog::new` and stored in `DialogState`; the window procedure does not
  construct `HostConnectionTester`. The two production callers,
  `sdk/src/odbc/connect.rs` (`run_prompt`) and `setup/src/config_dsn.rs`
  (`config_dsn`), construct and pass `HostConnectionTester`.
- Render `test_status_text()` and any `problems()` in a multi-line,
  word-wrapped, read-only status area inline (the complete text; each problem
  on its own line; sized to its content up to a maximum height and vertically
  scrollable past it). No `MessageBoxW` for Test success, failure, or validation
  problems. The window stays open and the same button remains enabled. The
  status area is a full-width row above the button row and does not overlap the
  enumeration band or the buttons. The exact display rules are frozen in
  `docs/test-specs/phase-6/setup-dialog-layout-polish.md` §6.
- Do not change the existing terminal-button or Cancel behavior; the terminal
  button still calls `try_submit` and shows submission problems as before.

## Required tests

### Unit: dialog model (`sdk/src/setup_engine/dialog.rs`)

1. `DialogModel::new` starts `Idle` and calls the tester zero times.
2. `test_visible()` is true for `Add`/`Configure`/`ConnectPrompt` and false for
   `Remove` (which has `policy.dialog == false`).
3. One click on valid values calls the scripted tester exactly once and sets
   `Success`.
4. Invalid values set `Invalid`, store `problems()` with the same keys/kinds
   `try_submit` would, and call the tester zero times.
5. `Add` with a blank or SQLValidDSN-invalid name sets `Invalid`, spawns
   nothing (zero tester calls), and reports the `DSN` problem.
6. The exact current values reach the tester: edits through `set_text`,
   `set_checked`, `set_choice`, and `set_dsn`, including `PWD` and a
   `secret: true` property, appear unchanged in `TestRequest.values`/`dsn`.
7. A `Failed` outcome sets `Failed { sql_state, message }`; the dialog remains
   open (no `DialogOutcome`), and `test_status_text()` carries the SQLSTATE and
   message when present and never a secret value.
8. A second click calls the tester again (two observed requests) and replaces
   the status.
9. A discovery/spawn failure returned as `TestOutcome::Failed` is `Failed`, not
   a panic.
10. `Success` text is non-empty and contains no secret value.

### Unit: provider contract (`sdk/src/setup_engine/provider.rs`)

11. `SetupFlags` serializes `test` and `required_only`; the default remains
    `test: false` for a directly constructed `SetupRequest` (the engine sets
    the flag).

### Conformance: `flags.test` (`test-harness/tests/setup_config_dsn.rs`,
`test-harness/tests/connection_driver_connect_prompt.rs`)

12. `SetupEngine::provider_request` returns `flags.test == true` for `Add`,
    `Configure`, and `ConnectPrompt`, with `required_only` preserved in each.
13. `provider_request` for `Remove` returns `None` (no request, no flag).
14. The existing provider-path tests still pass: the provider runs and the
    generic dialog is not run (`flags.test` does not cause a host-side Test).

### Conformance: production tester against the mock sidecar

15. Success: `HostConnectionTester` against the mock spawns exactly one child,
    connects with `NOPROMPT`, frees the ENV, and reaps the child (mock
    `MOCK_SIDECAR_PIDFILE` PID is gone); status `Success`.
16. Connect failure: `MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE` produce
    `Failed` carrying both; the child is still freed and reaped (PID gone); no
    panic.
17. Configuration/discovery failure: an unusable `implementation.cmd` or
    missing config yields inline `Failed`, no panic, and no lingering child.
18. One click, one spawn: `MOCK_SIDECAR_REPORT` (or a per-click PID file)
    shows one environment/child per Test click; two clicks produce two, never
    zero or more than one per click.
19. Test writes nothing: with an injected `FLEX_ODBC_ODBCINI_ROOT`, a Test that
    succeeds in `Add` mode creates no DSN, writes no registry value, and
    returns no `DialogOutcome`.
20. Regression: `ConnectPrompt` terminal Connect still spawns the sidecar and
    returns `Connected` unchanged.

### Unit: injected tester (`sdk/src/setup_engine/dialog.rs`)

21. The dialog uses the injected tester: the `Box<dyn ConnectionTester>` passed
    to `Win32Dialog::new` is the one `DialogModel::test_connection` receives (a
    scripted tester observes the request), and the window does not construct
    its own `HostConnectionTester` (the coder adds a testable seam for this).

Tests 1–14 and 21 run without a window. Tests 15–20 use the mock sidecar and
`--test-threads=1`. The Win32 control layout/status rendering is covered by the
headless seam tests in `docs/test-specs/phase-6/setup-dialog-layout-polish.md`
(`status_area_shows_the_complete_long_failure_text`,
`status_area_shows_validation_problems_inline`,
`status_area_grows_for_long_text_and_scrolls_past_the_max`); the model tests,
the injected-tester test, and the manual smoke cover the button.

## Opt-in DM smoke (`scripts/test-dm.ps1`)

Not referenced by `scripts/test.ps1` and not in CI.

- Preconditions: staged `flex_odbc.dll` and `flex_odbc_setup.dll` (from
  `.\scripts\build-sdk.ps1`), a registry driver key, and DSN provisioning. If
  any is absent, print a clear skip message and exit 0.
- An explicit provision/install switch may create the driver key and a user DSN
  under **HKCU user scope only**; it never writes HKLM and needs no elevation.
  Without the switch it uses an already-provisioned setup.
- Resolve `%SystemRoot%\System32\odbcad32.exe` (64-bit) and reject the 32-bit
  `SysWOW64` binary or a 32-bit host with a clear nonzero error.
- Instruct the human to add the DSN in the opened dialog, click **Test** and
  see the inline success, then remove the DSN. No UI automation; the script
  waits for the process to exit.
- Afterwards verify the DSN is gone and clean up only the driver/DSN keys the
  script created. Exit nonzero only on a failed verification of what it
  provisioned; a skip is exit 0.

## ABI, build, and gate

- No new DLL exports; the driver and setup export tables are unchanged.
- No proto, sample, mock-sidecar, replay, or query-tier change. The replay
  counts stay as they are.
- `scripts/build-sdk.ps1` already stages both DLLs; `scripts/test.ps1` is
  untouched and stays DM-free.
- Gate: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `.\scripts\test.ps1`; all tests `--test-threads=1`.

## Docs

- This spec. `sdk/src/setup_engine/dialog.rs` module docs state the Test seam, the
  no-sidecar-on-render invariant, and the one-env-per-click/free-on-failure
  rule.
- `DEVELOPMENT.md`: the Test button, `flags.test`, the production/scripted
  tester seam, the new test counts, `.\scripts\test-dm.ps1`, and the expanded
  manual smoke (add DSN, click Test, remove).
- `BUILD.md`: only if a build/run command changes (none expected).
- `docs/archive/deferred.md` (architect, review stage): the Test button and the DM
  smoke are resolved; keep database/schema enumeration open.
- `docs/adr/0005-dsn-setup-dialog.md` status and `docs/archive/roadmap.md` ledger
  (architect, review stage).
- `.claude/rules/odbc-behavior.md`: no change; the setup dialog is not an ODBC
  entrypoint.

## Out of scope

- Database/schema enumeration (the wire probe) and any live-probe UI.
- The host invoking a Test through the setup provider; the provider owns its
  own live test.
- Async execution, cancellation of a Test, 32-bit, Linux/unixODBC.
- Save-password, `ConfigDriver`, file DSNs, and any secret persistence.
- CI wiring for the DM smoke and any UI automation.
- Any new export, proto message, mock mode, capture, baseline, or
  `PENDING_REPLAY` entry.

## Conflicts / pending

- No reference/capture conflict: the ConfigDSN page defines no Test button, so
  ADR 0005 §4 and the frozen decisions govern the Test behavior while the
  reference governs the surrounding `ConfigDSN` contract.
- The provider `flags.test` field exists in `SetupFlags` today but is not set
  by `provider_request`; this slice sets it for every dialog-mode request.
- The DM smoke depends on a provisioned 64-bit ODBC setup and is intentionally
  skipped, not failed, when unprovisioned.
