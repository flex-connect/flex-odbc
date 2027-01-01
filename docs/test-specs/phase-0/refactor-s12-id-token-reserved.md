# Reserved token-response name `id_token` (Phase 0, tooling)

Plan task: `refactor-s12-id-token-reserved`. Finding: accepted security finding
S12 (low) in `docs/audits/security/agreed-findings.md` ("Reserved-name check omits
`id_token`, so a sidecar can map `access_token` to `id_token`").

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/` (by the tester),
`proto/`, `samples/`, or `scripts/` changes from the tester. The tester changes
only this spec and two existing validation matrices in
`test-harness/tests/oauth_flows.rs` and `test-harness/tests/auth_wire.rs`; the
coder implements the reserved-name fix in `sdk/src/oauth/config.rs`, extends
its unit matrix, and updates the S12 status in
`docs/audits/security/agreed-findings.md` only.

## Scope

In scope (behavior-preserving for valid configs; no wire, server, or ODBC
behavior change):

1. **Reserve `id_token`.** `TokenResponseFields::validate`
   (`sdk/src/oauth/config.rs:122-161`) checks the five effective names against
   `DEFAULT_NAMES` at `:134-140` (`access_token`, `token_type`, `expires_in`,
   `refresh_token`, `scope`) but not `id_token`. `parse_token_response` reads
   the JSON key named by `fields.access_token`
   (`sdk/src/oauth/token.rs:276-280`), so a sidecar that maps `access_token`
   to `"id_token"` makes the host parse the ID token from the token response
   and send it to the sidecar as the access token.
2. **Smallest fix.** Add `id_token` to the reserved token-response names in
   `TokenResponseFields::validate`, so no slot (`access_token`, `token_type`,
   `expires_in`, `refresh_token`, `scope`) can be mapped to `id_token`.
3. **Error mapping unchanged.** A rejected map is still `AuthError::config`
   validated fail-closed as `SQL_ERROR`/`IM001` on the DBC before `connect`;
   the diagnostic names the field category (`access-token`, `token-type`,
   `expires-in`, `refresh-token`, `scope`) and never echoes the supplied name
   value.
4. **Valid configs unchanged.** Every currently accepted map that does not use
   `id_token` (the RFC 6749 default names, absent/empty names resolving to the
   defaults, and non-reserved renamed keys) is still accepted with the same
   parsing, expiry mode, and connect behavior. The existing reserved (`error`),
   duplicate, length, control-character, and expiry-mode checks keep their
   behavior and `IM001` mapping.
5. **Implementation surface.** `sdk/src/oauth/config.rs` (implementation and
   unit tests), plus the S12 status update in
   `docs/audits/security/agreed-findings.md`. No public API change is required, no
   new dependency, no wire/proto change, no ODBC behavior change.

Out of scope:

- No change to token parsing, `parse_token_response`, or the OAuth flow engine.
- No change to accepted non-`id_token` field names, defaults, expiry modes, or
  the `IM001` classification.
- No wire-protocol, sidecar, mock, baseline, capture, or conformance change.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`.
- No change to `docs/archive/deferred/open.md` (no DEF entries).
- No `.claude/` writes.

## Target contract

- `id_token` is a reserved token-response field name: any of the five slots
  mapped to `"id_token"` returns `AuthError` with `sql_state` `IM001`.
- The diagnostic message names the field category and never contains the
  supplied name value (`id_token` or any other offending value).
- A map that maps `access_token` (or any slot) to `id_token` can no longer
  pass validation, even when a literal `OAuth2AccessToken` means no token
  request is made.
- Every valid map accepted today (no `id_token` value) yields the same
  `TokenResponseFields`, `Ok` result, and connect behavior.
- Existing `error`-reserved, duplicate, empty, over-length (>128 UTF-8 bytes),
  control-character, and unknown expiry-mode rejections keep returning
  `IM001`.
- The diagnostic wording for the `id_token` rejection is not pinned; the
  existing category/`IM001`/no-name-echo contract is.

## Required coder unit tests

The coder extends the existing unit tests in `sdk/src/oauth/config.rs`:

- **Extend the reserved cross-name matrix.**
  `reserved_cross_name_token_response_field_name_is_im001` adds `id_token`
  cases: at least `("access_token", "id_token")` and another slot mapped to
  `"id_token"` (for example `("refresh_token", "id_token")` or
  `("token_type", "id_token")`); each returns `IM001` and the message does not
  echo the name value.
- **Existing reserved/duplicate tests stay green.**
  `reserved_or_duplicate_token_response_field_name_is_im001`,
  `invalid_token_response_field_name_is_im001`,
  `unknown_token_response_expiry_mode_is_im001`, and
  `token_response_field_map_is_validated_without_a_token_request` keep passing
  unchanged (the no-token-request test may also add an `id_token` map).
- **Behavior-preserving guard.** Existing tests that accept valid default and
  renamed maps (including the end-to-end renamed-field tests) stay green
  without expectation changes.

The behavioral fixture in `test-harness/tests/oauth_flows.rs` and
`test-harness/tests/auth_wire.rs` is the red fixture; the coder's unit tests
are the in-crate behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib oauth::config -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test oauth_flows provider_validation_failures_are_im001_end_to_end -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test auth_wire provider_validation_failures_are_im001_end_to_end -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

The red fixture lives in the two existing validation matrices:
`provider_validation_failures_are_im001_end_to_end` in
`test-harness/tests/oauth_flows.rs` and
`test-harness/tests/auth_wire.rs`. Each drives the mock sidecar through
`MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN` /
`MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_REFRESH_TOKEN` with a literal
`OAuth2AccessToken`, connects, and asserts `SQL_ERROR` with `SQLSTATE` `IM001`
before any token request. The fixture adds two cases per matrix
(`access_token mapped to id_token` and `refresh_token mapped to id_token`) and
bumps the case array from 8 to 10; it adds no dependencies and pins no internal
helper name or diagnostic wording.

| Test | Assertion |
| --- | --- |
| `oauth_flows::provider_validation_failures_are_im001_end_to_end` (cases `access_token mapped to id_token`, `refresh_token mapped to id_token`) | `access_token = "id_token"` and `refresh_token = "id_token"` each make connect return `SQL_ERROR`/`IM001` with no HTTP request; red on current tree: connect returns `SQL_SUCCESS` because `id_token` is accepted (first failing case `access_token mapped to id_token`) |
| `auth_wire::provider_validation_failures_are_im001_end_to_end` (same two cases) | Same DSN-mode assertion: `access_token = "id_token"` and `refresh_token = "id_token"` each make connect return `SQL_ERROR`/`IM001`; red on current tree: connect returns `SQL_SUCCESS` (first failing case `access_token mapped to id_token`) |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the existing oauth config unit tests, the
  unchanged matrix cases, and the full suite in the acceptance commands, which
  must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `oauth_flows::provider_validation_failures_are_im001_end_to_end` | host-only tooling | red: `access_token = "id_token"` is accepted and connect returns `SQL_SUCCESS` instead of `SQL_ERROR`/`IM001` | **green** |
| `auth_wire::provider_validation_failures_are_im001_end_to_end` | host-only tooling | red: `access_token = "id_token"` is accepted and connect returns `SQL_SUCCESS` instead of `SQL_ERROR`/`IM001` | **green** |

## Conflicts / pending

- None. The S12 fix is a single-file behavior-preserving refactor with no
  reference conflict and no capture dependency.
- The `id_token` rejection is a new fail-closed check: a previously accepted
  map using `id_token` becomes `IM001` by design, while every map accepted
  today without `id_token` is unchanged.
