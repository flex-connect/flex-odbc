# Connect module family `Result<_, OdbcError>` refactor (Phase 0, tooling)

Plan task: `refactor-dp9-connect-odbc-error` (DP9 connect module family).
Finding: accepted design finding DP9 (medium) in
`docs/audits/design-patterns/agreed-findings.md` (`:329-348`; Accepted summary row
`:50`; Grok-only findings row `:637`), tracked in
`docs/tracking/items/2026-12/DP9.md`.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
error-model refactor with no ODBC behavior, SQLSTATE, wire-protocol, or
diagnostic-text change. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change, and no
`docs/tracking` change. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `proto/`, `samples/`, `scripts/`, or `.claude/`
changes. The tester changes only this spec and
`test-harness/tests/dp9_connect_odbc_error.rs`; the coder implements the
refactor and updates the DP9 status in `docs/audits/design-patterns/agreed-findings.md`;
the architect closes `docs/tracking/items/2026-12/DP9.md` and regenerates
`docs/tracking/items.csv`.

## Base state (re-verified at `origin/main` `920d9e27`)

`sdk/src/odbc/connect.rs` is 5,403 lines. It has exactly eight production
`Result<_, SQLRETURN>` function signatures; all are private functions in the
connect module family:

| Function | Signature lines | Return type | Diagnostic-posting sites |
| --- | --- | --- | --- |
| `connect_forwarded_inner_result` | `:904-910` | `Result<ConnectAttemptState, SQLRETURN>` | `:919-920` (`diags().set` cancel), `:945-946` (`diags().set` dialect override), `:954` (`diags().set` `infer_family`), `:984-985` (`diags().set` post-auth cancel) |
| `session_for_connect` | `:1034-1038` | `Result<Arc<Session>, SQLRETURN>` | `:1042` (`diags().set` default session config failure), `:1050` (`diags().set` `SessionEstablishError::Config`), `:1065` (`diags().set` `SessionEstablishError::Establish`) |
| `bind_connection` | `:1075-1080` | `Result<(), SQLRETURN>` | `:1088-1093` (`diags().set` connection id 0), `:1116` (`handle_operation`), `:1124-1125` (`unexpected_reply`), `:1141` (`finish_session`) |
| `replay_pre_connect_attributes` | `:1158-1163` | `Result<(), SQLRETURN>` | `:1188` (`map_reply`), `:1191-1195` (`diags().set`), `:1201` (`handle_operation`), `:1207-1208` (`unexpected_reply`), `:1212` (`finish_session`) |
| `replay_autocommit_after_connect` | `:1248-1254` | `Result<bool, SQLRETURN>` | `:1278` (`map_reply`), `:1281-1285` (`diags().set`), `:1294` (`handle_operation`), `:1304-1305` (`unexpected_reply`), `:1310` (`finish_session`), `:1324` (`info::post_info_error`) |
| `ensure_connect_sidecar` | `:1331-1336` | `Result<(), SQLRETURN>` | `:1345` (`diags().set` stored config failure), `:1348` (`finish_session`) |
| `resolve_auth_selection` | `:1370-1377` | `Result<auth::Selection, SQLRETURN>` | `:1383-1384` (`diags().set` cancel), `:1398-1402` (`set_reply`), `:1408` (`diags().set` merge failure), `:1421` (`diags().set` `HY008`), `:1425-1426` (`unexpected_reply`), `:1431` (`finish_dbc`) |
| `build_connect_auth` | `:1455-1462` | `Result<ConnectAuth, SQLRETURN>` | `:1483-1490` (`diags().set` unsupported family), `:1504` (`diags().set` material validation), `:1515-1520` (`diags().set` unsupported OAuth2), `:1526` (`finish_dbc`) |

Callers of the eight functions (all in `sdk/src/odbc/connect.rs`):

- `connect_forwarded_inner` (`:885-902`) matches
  `connect_forwarded_inner_result` and turns `Err(return_code)` into
  `ConnectAttemptState::failed(return_code)`; it posts no diagnostic at the
  boundary because the eight functions post internally.
- `connect_forwarded_inner_result` propagates from `session_for_connect`
  (`:913`), `ensure_connect_sidecar` (`:917`), `bind_connection` (`:928`),
  `resolve_auth_selection` (`:965-966`), and `build_connect_auth` (`:972-979`)
  with `?`.
- `send_connect` (`:1542-1646`) calls `replay_autocommit_after_connect`
  (`:1582`); its `Err(code)` branch (`:1585-1591`) returns
  `SendConnectResult { return_code: code, .. }`.
- `browse_connect` (`:204-266`) calls `session_for_connect` (`:233`),
  `ensure_connect_sidecar` (`:237`), and `bind_connection` (`:259`), mapping
  `Err`/`is_err` to `BrowseConnectOutcome::Failed`.
- `send_browse_connect_request` (`:280-364`) calls
  `replay_autocommit_after_connect` (`:315-321`), mapping `Err` to
  `BrowseConnectOutcome::Failed`.

The FFI-edge error model already exists:

- `sdk/src/odbc/error.rs` defines `OdbcError` (`:28`: `state`, `native`,
  `message`, `source`, `fate`), `Fate` (`:19`: `None`, `ShutdownTransport`),
  and `SqlOk` (`:91`: `Success`, `WithInfo(Vec<DiagRecord>)`, `NoData`,
  `NeedData`, `Recorded(SQLRETURN)`).
- `sdk/src/odbc/handles/finish.rs` defines `finish` (`:11`),
  `finish_session` (`:24`), and `finish_dbc` (`:37`), which post the error's
  diagnostic and apply `Fate::ShutdownTransport`.

DP9 status is `open` at `docs/audits/design-patterns/agreed-findings.md:347`
(`- **Status.** open.`) and in the Grok-only findings table row at `:637`.

## Scope

In scope (behavior-preserving error-model refactor in the connect module
family only; no wire, proto, SQLSTATE, diagnostic-text, return-code, or
fate/shutdown change):

1. **Convert the eight connect-family functions.** Each of
   `connect_forwarded_inner_result`, `session_for_connect`, `bind_connection`,
   `replay_pre_connect_attributes`, `replay_autocommit_after_connect`,
   `ensure_connect_sidecar`, `resolve_auth_selection`, and `build_connect_auth`
   returns `Result<_, OdbcError>`. The Ok type is not pinned (for example
   `replay_autocommit_after_connect` may keep `bool` or change its Ok type).
   No `Result<..., SQLRETURN>` function signature remains in
   `sdk/src/odbc/connect.rs` non-test code.
2. **Move diagnostic posting out of the eight functions.** None of their
   bodies contains any of: `diags().set(`, `set_reply(`, `unexpected_reply(`,
   `push_reply(`, `push(`, `set_warning(`, `record_return(`, `clear(`,
   `handle_operation(`, `map_reply(`, or `post_info_error(`.
3. **Post at the caller boundary.** Callers post the converted errors through
   `finish`/`finish_dbc`/`finish_session` (`connect_forwarded_inner` posts the
   error from `connect_forwarded_inner_result`; `send_connect` posts the error
   from `replay_autocommit_after_connect`; `browse_connect` and
   `send_browse_connect_request` post the errors from `bind_connection`/
   `replay_autocommit_after_connect`/the session and sidecar helpers), keeping
   the exact `SQLRETURN`, SQLSTATE, diagnostic records, and
   `Fate::ShutdownTransport` shutdown routing.
4. **Behavior preservation.** All existing unit, ABI, SDK conformance, and
   golden tests stay green.
5. **Docs.** The coder updates the DP9 status in
   `docs/audits/design-patterns/agreed-findings.md` only: the `### DP9`
   `- **Status.**` line (`:347`) must no longer start with `open` and must
   mention fixed/partly fixed, and the Grok-only findings DP9 table row
   (`:637`) must no longer say `open`. The architect closes the tracking item
   and regenerates `docs/tracking/items.csv`.

Out of scope:

- The `fetch`/`exec`/`common`/`array`/`bulk`/`descriptor`/`result_set` families
  (follow-up tasks); do not change their signatures or posting behavior.
- No behavior, SQLSTATE, diagnostic text, wire-protocol, proto, baseline,
  test-data, conformance, or sample change.
- No new dependency and no `Cargo.toml`/`Cargo.lock` change.
- No `tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`, `samples/`,
  `scripts/`, `docs/archive/deferred/open.md`, `.claude/`, or `docs/tracking/` edit by
  the tester or coder.
- No pin on helper names, the Ok type of `replay_autocommit_after_connect`,
  the exact `finish` variant per call site, or tracking-item closure.

## Target contract

- Every one of the eight named functions is defined in
  `sdk/src/odbc/connect.rs` non-test code and returns `Result<..., OdbcError>`
  (Ok type not pinned).
- No function signature in `sdk/src/odbc/connect.rs` non-test code returns
  `Result<..., SQLRETURN>`.
- None of the eight function bodies contains `diags().set(`, `set_reply(`,
  `unexpected_reply(`, `push_reply(`, `push(`, `set_warning(`,
  `record_return(`, `clear(`, `handle_operation(`, `map_reply(`, or
  `post_info_error(`, and none posts through `finish`/`finish_dbc`/
  `finish_session` in its own body.
- `sdk/src/odbc/connect.rs` non-test code calls `finish`/`finish_dbc`/
  `finish_session` with an `Err(...)` argument (the converted errors are posted
  at the caller boundary).
- The DP9 `- **Status.**` line no longer starts with `open` and mentions
  fixed/partly fixed; the Grok-only findings DP9 table row no longer says
  `open`.
- No behavior change: the existing diagnostic, connect, browse, auth, ABI, SDK
  conformance, and golden tests stay green. The wire frames, SQLSTATEs,
  diagnostic text, return codes, and shutdown fate are unchanged.

## Required coder tests

- The red fixture is `test-harness/tests/dp9_connect_odbc_error.rs` (below); it
  compiles on the current tree and fails until the eight functions return
  `Result<_, OdbcError>`, stop posting diagnostics (including through
  `finish*`), callers post the converted errors, no `Result<_, SQLRETURN>`
  signature remains in `connect.rs`, and the DP9 status changes.
- No new behavior test is required: this is a behavior-preserving refactor.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  regression oracle and must stay green. Existing `connect.rs` unit tests stay
  green (adjusting only their call-site plumbing if an internal helper's
  signature changes).

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc-test-harness --test dp9_connect_odbc_error -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/dp9_connect_odbc_error.rs` is the executable form of this
spec. It compiles on the current tree and is a red structural assertion
fixture. It reads `sdk/src/odbc/connect.rs` and
`docs/audits/design-patterns/agreed-findings.md` relative to `CARGO_MANIFEST_DIR`'s
parent, normalizes CRLF to LF, strips Rust comments and string-literal
contents, removes `#[cfg(test)]` items for production scans, and tokenizes the
cleaned source so formatting and line breaks do not matter. It parses `fn`
items (name, return type, brace-balanced body) and checks return-type grammar
including nested generics and qualified paths. It does not pin helper names,
the Ok type of `replay_autocommit_after_connect`, the exact `finish` variant
per call site, or tracking-item closure.

| Test | Assertion | Base |
| --- | --- | --- |
| `connect_rs_has_no_sqlreturn_result_signatures` | No production `fn` signature in `sdk/src/odbc/connect.rs` returns `Result<..., SQLRETURN>` | red: all eight connect-family functions return `Result<_, SQLRETURN>` |
| `connect_family_functions_return_odbc_error` | Each of the eight named functions is defined in non-test code and returns `Result<..., OdbcError>` | red: all eight return `Result<_, SQLRETURN>` |
| `connect_family_functions_do_not_post_diagnostics` | None of the eight function bodies contains the banned diagnostic-posting calls | red: all eight call `diags().set(` and/or `set_reply(`, `unexpected_reply(`, `handle_operation(`, `map_reply(`, `post_info_error(` |
| `connect_callers_post_through_finish` | `sdk/src/odbc/connect.rs` non-test code calls `finish`/`finish_dbc`/`finish_session` with an `Err(...)` argument at callers, and no such call remains inside the eight function bodies | red: six of the eight still post through `finish_session`/`finish_dbc` in their own bodies (`bind_connection`, `replay_pre_connect_attributes`, `replay_autocommit_after_connect`, `ensure_connect_sidecar`, `resolve_auth_selection`, `build_connect_auth`) |
| `dp9_status_updated` | The `### DP9` `- **Status.**` line does not start with `open` and mentions fixed/partly fixed; the Grok-only findings DP9 table row no longer says `open` | red: both say `open` |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY`
  entry, no golden-list change, and no baseline JSON change: there is no
  captured ODBC behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `connect_rs_has_no_sqlreturn_result_signatures` | host-only tooling (`replay: none`, `portability: host`) | red: eight `Result<_, SQLRETURN>` signatures | **green** |
| `connect_family_functions_return_odbc_error` | host-only tooling (`replay: none`, `portability: host`) | red: eight `Result<_, SQLRETURN>` returns | **green** |
| `connect_family_functions_do_not_post_diagnostics` | host-only tooling (`replay: none`, `portability: host`) | red: eight bodies post diagnostics | **green** |
| `connect_callers_post_through_finish` | host-only tooling (`replay: none`, `portability: host`) | red: six of the eight post through `finish_session`/`finish_dbc` inside their bodies | **green** |
| `dp9_status_updated` | host-only tooling (`replay: none`, `portability: host`) | red: `- **Status.** open.` and table row `open` | **green** |

## Conflicts / pending

- None. DP9 is a behavior-preserving error-model refactor with no ODBC
  reference conflict and no capture dependency. No `docs/archive/deferred/open.md`
  entry is needed.
- Base-state note: the `### DP9` evidence line in `agreed-findings.md` says
  `connect.rs` has 6 `Result<_, SQLRETURN>` signatures; at `920d9e27` there
  are 8, exactly the eight named in this spec. The Grok count is historical.
- The `Ok` type of `replay_autocommit_after_connect` (`bool` at base) is not
  pinned; callers adapt to the chosen representation as long as the
  `SQL_SUCCESS_WITH_INFO` warning outcome is preserved.
- The exact `finish`/`finish_dbc`/`finish_session` variant and the session used
  at each caller are not pinned; the coder must preserve `Fate::ShutdownTransport`
  routing and all diagnostics.
- The fixture's `connect_callers_post_through_finish` also requires that no
  `finish*` call with an `Err(...)` argument remains inside the eight function
  bodies; that is how the converted errors are pushed to the caller boundary
  rather than posted mid-family.
- Tracking-item closure (`docs/tracking/items/2026-12/DP9.md` and
  `docs/tracking/items.csv`) is the architect's commit after the coder's
  implementation and status update; it is not asserted by the structural test.
