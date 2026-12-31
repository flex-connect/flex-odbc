# Mock default auth material (Phase 10)

Task: `mock-default-auth-material` (test-harness mock sidecar). Branch:
`feat/mock-default-auth-material`. Frozen test contract for the coder; the
architect owns this file and commits it as the fixture.

This is a test-harness task, not an ODBC function. There are **no SQL Server
baseline scenarios and no capture** for this task: `test-data/expected/*`,
`tools/sqlserver-baseline/`, `REQUIRED_SCENARIOS`,
`function-baselines.json`, and `query-baselines.json` are unchanged. No
scenario carries SQL, so the ANSI/ODBC captured-SQL rule does not apply. No
ODBC reference page is fetched and no new SQLSTATE is introduced; the oracle is
the task goal, the frozen shared mock auth contract in
`docs/test-specs/phase-8/README.md` ("Mock sidecar auth modes"), and
`docs/test-specs/phase-8/auth-wire.md`.

## Scope

- In scope: the mock sidecar default (non-auth) mode's hello auth bits and its
  connect-handler handling of `ConnectRequest.auth`, plus the tester-owned test
  updates and the coder-owned README auth table update.
- Out of scope: host behavior changes. The host enforcement (`Basic` requires
  `supports_auth_material`; always drop `PWD`/`ApiKey`/`AccessToken` from the
  wire string) lands in the follow-up `structured-auth-mandatory`; no host
  source changes in this task.
- The tester does not edit `test-harness/src/bin/mock_sidecar/`,
  `test-harness/README.md`, `sdk/`, `proto/`, `samples/`, scripts, or commits.

## Frozen contract

### 1. Hello auth bits (`handlers/auth.rs`, `auth_bits`)

- The default non-auth mode (`MOCK_SIDECAR_MODE` unset or `ok`) advertises
  `supports_auth_material: true` and `supports_auth_config: false`.
- `auth-none` remains the no-bits mode: both `false`. It is the mode the IM001
  tests use.
- Every `auth-*` mode keeps its current bits: `auth-material-only` →
  `(true, false)`, `auth-config-only` → `(false, true)`, `auth-both` and every
  other `auth-*` mode → `(true, true)`; `auth-refresh*` stays `(true, true)`.
- Certificate/integrated bits still require an `auth-*` mode as today, so non-auth
  modes advertise only material (plus the unchanged non-auth capabilities).

### 2. Connect handler (`mod.rs`, `request::Body::Connect`)

- When `connect.auth` is present, in **any** mode including the default:
  - Validate it with `validate_auth`. Malformed material keeps the existing
    `HY000` failure reply shape and message (for example Basic with an empty
    user → `Basic.user is empty`). Malformed material is not recorded by
    `record_auth` and does not mark the connection connected.
  - Record it with `record_auth` when valid (`auth anonymous`, `auth basic`,
    `auth uid_only`, `auth bearer`, `auth api_key <name>`, `auth oauth2`, plus
    the existing detail lines).
- When `connect.auth` is absent, keep the current `legacy_connect` path.
- Auth-mode-specific behavior (`auth_config`, `auth-reject`, integrated and
  certificate outcomes, refresh modes) is unchanged for `auth-*` modes.
- Non-auth modes (`ok`/unset, `fail`, `connect-fail-once`,
  `connect-success-with-info`, `die-after-connect`, `free-connect-fail`, etc.)
  preserve their existing connect outcome after validating and recording a
  valid material: success marks connected; `fail`/`FAIL` still fails;
  `connect-fail-once` still fails the first connect and succeeds the second;
  `connect-success-with-info` still warns; `die-after-connect` still exits
  after success. `cancel-hang`'s deliberate hold and `die-after-connect`
  bookkeeping are unchanged.
- A raw `ConnectRequest.auth` sent to `auth-none` is validated and recorded by
  the same rule; the host itself never sends it because `auth-none` advertises
  no material bit.
- The report still logs the received wire connection string followed by any
  auth record lines. Because the mock logs the host's wire string (not the raw
  application string), in default mode the wire string omits `PWD`: the host
  now sees `supports_auth_material` and sends Basic material for `UID`/`PWD`,
  and `wire_connection_string(...)` drops `PWD` unconditionally.
  For example `DSN=mock;UID=user;PWD=secret;` is reported as
  `DSN=mock;UID=user;` plus `auth basic`, with no `PWD=` and no secret.

### 3. README auth table (coder-owned)

`test-harness/README.md` Authentication keys table: change the `Basic` row's
`Required sidecar capability` from `none` to `supports_auth_material`. The
other rows are unchanged by this task (the host enforcement and the remaining
table alignment belong to `structured-auth-mandatory`). The tester does not
edit the README.

### 4. Browse handler (`handlers/browse.rs`)

Added by the structured browse wire change (`BrowseConnectRequest.auth = 3`):

- When `browse.auth` is present in any mode, validate it with `validate_auth`
  after the `browse-fail` mode check and the connection-open check, before the
  step logic. Malformed material replies `success = false`,
  `sql_state = "HY000"`, `error_message` equal to the validation message,
  `complete = false`, empty out string, and no diagnostics; it records no
  `auth` line and does not advance the step.
- Valid material records `record_auth` lines (including `auth basic`). Basic
  material supplies the completed string's `PWD` from `Basic.password` and its
  `UID` from `Basic.user` when the wire string did not already record them
  (first occurrence wins). `ApiKey` and `AccessToken` never enter the
  completed string.
- The report's redacted wire line omits all seven secret keys for
  host-originated browse requests (the host sends `wire_connection_string`);
  a direct raw frame still has its seven secret key values replaced with
  `***`.

## Existing-test updates (tester-owned)

All changed assertions are default-mode mock report assertions. `auth-*` mode
assertions are unchanged. Browse was later moved to structured auth as well
(see "Browse handler" below): the host drops `PWD` from
`BrowseConnectRequest.in_connection_string`, the mock browse handler records
Basic material and restores `PWD` in the completed string, and
`connection_browse_connect.rs` assertions are updated accordingly.

| File | Test | Old expectation | New expectation |
|---|---|---|---|
| `test-harness/src/lib.rs` (`run_ok_path`) | helper used by report-checking tests | `redact_connection_string(configured)` | `redact_connection_string(&wire_connection_string(&parsed, true))` |
| same helper callers | `process_lifecycle`; `mock_serves_the_lifecycle_with_report_and_pid`; `a_stale_transport_tls_ca_is_ignored`; `lifecycle_mock_gate_switches_between_mock_and_real_driver_modes` | consumed the old helper line | same, using the wire-redacted configured line |
| `test-harness/tests/grpc_fixture.rs` | `mock_serves_the_lifecycle_with_report_and_pid` | `DSN=mock;UID=user;PWD=***;` | `DSN=mock;UID=user;`, plus no `PWD=` in report |
| `test-harness/tests/harness_driver_options.rs` | `cli_setup_sql_executes_statements_before_query_tier` | `DSN=setupq;Server=sq;UID=su;PWD=***;` | `DSN=setupq;Server=sq;UID=su;` |
| same | `cli_sidecar_env_reaches_every_sidecar_process` | `DSN=mock;UID=user;PWD=***;` | `DSN=mock;UID=user;` |
| same | `cli_defaults_unchanged_with_no_new_flags` | `DSN=mock;UID=user;PWD=***;` | `DSN=mock;UID=user;` |
| `test-harness/tests/harness_real_driver_connection.rs` | `cli_connection_strings_and_user_dsn_end_to_end` | four PWD report lines; user-DSN line requires `PWD=***` | each line without PWD; user-DSN line asserts `!contains("PWD=")` |
| same | `cli_connection_precedence_merges_environment_and_flags` | four PWD report lines | each line without PWD |
| same | `cli_defaults_unchanged_with_no_new_flags` | `DSN=mock;UID=user;PWD=***;` | `DSN=mock;UID=user;` |
| `test-harness/tests/connection_driver_connect_prompt.rs` | `driver_connect_noprompt_explicit_driver_forwards_raw_and_echoes_raw` | `...;UID=u;PWD=***;` | `...;UID=u;`, plus no `PWD=` in report |
| same | `connect_resolution_unchanged_by_driver_suppression` | `DSN=Sales;DRIVER=flex-odbc;UID=u;PWD=***;Server=stored;` | `DSN=Sales;DRIVER=flex-odbc;UID=u;Server=stored;`, plus no `PWD=` |
| same | `connect_w_resolution_unchanged_by_driver_suppression` | same | same |
| same | `driver_connect_noprompt_resolves_a_known_dsn_and_echoes_the_completed_string` | `...;UID=u;PWD=***;Server=stored;` | `...;UID=u;Server=stored;`, plus no `PWD=` |
| same | `driver_connect_w_noprompt_resolves_a_known_dsn_and_echoes_the_completed_string` | same | same |
| same | `driver_connect_complete_28000_retry_prefill_blanks_password` | `report.lines().filter(contains("PWD=")).count() == 1` | `== 0`, plus `auth basic` and `auth uid_only` recorded |

The output/echo (`OutConnectionString`) assertions in these files are
unchanged; only the forwarded wire report line loses `PWD`.

## New mock tests

Added in `test-harness/tests/mock_default_auth.rs`:

| Test | Scenario | Pre-coder | Post-coder |
|---|---|---|---|
| `default_mode_hello_advertises_auth_material_only` | `MOCK_SIDECAR_MODE` unset and `ok`: hello advertises `supports_auth_material=true`, `supports_auth_config=false` (via the SDK environment capabilities). | fails (currently `(false,false)`) | passes |
| `auth_none_hello_advertises_neither_auth_bit` | `auth-none`: both bits false. | passes | passes |
| `default_mode_connect_with_uid_and_pwd_records_basic_and_omits_pwd` | Default-mode SDK connect with `DSN=mock;UID=user;PWD=secret`: success, report has `auth basic`, wire line `DSN=mock;UID=user;`, no `PWD=`, no `secret`, no `auth_config` request. | fails | passes |
| `default_mode_rejects_malformed_basic_material_with_hy000` | Raw gRPC `ConnectRequest.auth = Basic { user: "", password: "secret" }` in default mode: `success=false`, `sql_state=HY000`, `error_message="Basic.user is empty"`; report logs `request connect` and `DSN=mock;UID=user;`, no `auth basic`, no secret. | fails (hello assertion first) | passes |
| `default_mode_browse_connect_with_basic_material_records_basic_and_completes_with_pwd` | Raw gRPC three-level `BrowseConnect` in default mode; final request `in_connection_string = "SERVER=db1;UID=alice;DATABASE=app;"` with `auth = Basic { alice, secret }`: `complete=true`, completed string `SERVER=db1;UID=alice;PWD=secret;DATABASE=app;`, report has `auth basic`, no `PWD=` and no secret. | fails (proto lacks `auth`) | passes |
| `default_mode_rejects_malformed_basic_browse_material_with_hy000` | Raw gRPC `BrowseConnectRequest.auth = Basic { user: "", password: "secret" }` in default mode: `success=false`, `sql_state=HY000`, `error_message="Basic.user is empty"`, `complete=false`, empty out string, no diagnostics; a follow-up request returns level one (step not advanced); report has no `auth ` line and no secret. | fails (proto lacks `auth`) | passes |

The raw test uses `GrpcCommandServer::start`, `SidecarClient`, `call_sidecar`,
and `envelope` following `test-harness/tests/grpc_conformance.rs`, with the
default mode forced by removing `MOCK_SIDECAR_MODE` and other control variables
through `EnvGuard`. All waits are bounded (`10 s`), and the server child is
killed by `Drop`.

## Coder-owned test update outside `test-harness/tests` (tester cannot edit `sdk/`)

`test-harness/src/bin/mock_sidecar` now records `auth <kind>` after the wire
line, so the ABI test `sdk/abi-tests/tests/connect.rs::connect_w_through_the_dll`
is affected:

- Its `last_report_line` helper currently returns the last report line, which
  becomes `auth anonymous` / `auth basic` after a default-mode connect. The
  coder must make it return the last non-auth line (skip lines starting with
  `"auth "`), or otherwise compare the wire line.
- Its case 3 expectation (currently `"DSN=mock;UID=user;PWD=***;"` at line
  1163) must become `"DSN=mock;UID=user;"`.

No other `sdk/abi-tests` test asserts a default-mode report line; the remaining
report readers query `request ...` lines or snapshots taken after connect.

## Stale docs

`docs/test-specs/phase-8/README.md` line 228 is updated in this fixture: the
default (`MOCK_SIDECAR_MODE` unset or `ok`) advertises `supports_auth_material`
without `supports_auth_config`, and `auth-none` is the no-bits mode for IM001
tests. The historical phase-8 task specs (`auth-wire.md`,
`auth-refresh-wire.md`, `certificate-auth.md`, `integrated-auth.md`) still quote
the old default sentence; they are frozen historical contracts and are not
amended — this spec and the shared README supersede them for default mode.

## Test / replay plan

- No SQL Server scenarios, no capture, no replay rows, no `REQUIRED_SCENARIOS`
  update, and no baseline edits.
- Harness tests run with `--test-threads=1` (the mock controls are
  process-global):
  - `cargo test -p flex-odbc-test-harness --test mock_default_auth -- --test-threads=1`
    covers the six new tests above (including the two raw browse tests).
  - `cargo test -p flex-odbc-test-harness --test grpc_fixture --test harness_driver_options --test harness_real_driver_connection --test connection_driver_connect_prompt -- --test-threads=1`
    covers every updated assertion.
  - `cargo test -p flex-odbc-test-harness --test process_lifecycle -- --test-threads=1`
    covers the `run_ok_path` report path.
  - The coder additionally runs the `sdk/abi-tests` connect test and the full
    gate after implementation; before the coder change the new and updated
    harness tests above are expected to fail, while every `auth-*` and
    `browse_connect` test stays green.
- The coder updates `test-harness/README.md` (Basic row) and the ABI test noted
  above as part of the implementation commit.
