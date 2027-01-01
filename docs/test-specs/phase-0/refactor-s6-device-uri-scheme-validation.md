# Device-code verification URI scheme validation (Phase 0, host-local)

Plan task: `S6`. Finding: accepted security finding S6 (medium) in
`docs/audits/security/agreed-findings.md` ("OAuth device-code
`verification_uri_complete` opened without scheme validation").

This is a **host-local tooling** fixture, not an ODBC function capture. There
is no ODBC reference URL and no Reference digest is needed. There is no SQL
Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
baseline JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred/open.md`
change. Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`,
`proto/`, `samples/`, `scripts/`, or `.claude/` changes. The tester changes
only this spec; the coder implements the fix and its unit tests in
`sdk/src/oauth/device.rs` and updates the S6 status in
`docs/audits/security/agreed-findings.md`. The existing `ScriptedTransport` has no
non-https device-authorization mode, so the fixture commit is the spec only
and the coder's unit tests in `sdk/src/oauth/device.rs` are the behavior
oracle.

## Scope

In scope (host-local validation before the device-flow browser launch; no
wire, server, config, or ODBC behavior change):

1. **Validate both URIs before launch.** In `sdk/src/oauth/device.rs` `poll`
   (around `:220-224`), validate `prompt.verification_uri` and
   `prompt.verification_uri_complete` before calling
   `runner.browser.launch`. Today only `verification_uri_complete` is handed
   to `ShellExecuteW("open", url)` with no scheme check.
2. **Minimal validity rule.** A URI is valid iff it starts with `https://`
   (ASCII case-insensitive, so `HTTPS://` is accepted) and contains no
   whitespace or control characters. Do not add any other URL parsing rules
   (non-empty host, userinfo, fragment, port, query, or path checks) beyond
   the finding; the rule is exactly the scheme prefix plus the
   whitespace/control-character check. Do not reject an otherwise-unparsed
   `https://` string for any other reason.
3. **Launch gate.** Launch the browser only when
   `verification_uri_complete` is present AND both `verification_uri` and
   `verification_uri_complete` are valid. If either URI is invalid, skip the
   launch. If `verification_uri_complete` is absent, do not launch (unchanged
   Minimal behavior).
4. **No error, prompt, or SQLSTATE change.** An invalid URI is skipped
   silently. The presenter still shows the prompt (base URI and code), no new
   error path is added, the connect still succeeds, and polling continues
   normally. A skipped launch (like a failed launch) is not fatal
   (ADR 0009 decision 7). No URI value is echoed in errors or diagnostics.
5. **`parse_authorization_response` unchanged.** Response parsing still
   accepts any non-empty string for `verification_uri` and
   `verification_uri_complete` (validation happens at launch time in `poll`).
   Missing-field, empty-field, redirect, JSON, and HTTP error handling stay
   unchanged.
6. **Implementation surface.** `sdk/src/oauth/device.rs` (launch-time check
   and unit tests), plus the S6 status update in
   `docs/audits/security/agreed-findings.md` (cumulative status table, S6 section,
   Suggested order entry, Grok cross-reference row, and any other S6 mentions).
   No public API change, no new dependency, no `ScriptedTransport` mode
   change, no wire/proto/mock/sample/baseline change, no
   `docs/archive/deferred/open.md` change, no `.claude/` writes.

Out of scope:

- No URL parser, host check, userinfo rejection, fragment rejection, port
  check, or query validation for the device URIs.
- No change to `parse_authorization_response`, the prompt contents, the
  device-authorization request, polling, token parsing, expiry, or
  cancellation.
- No change to `ScriptedTransport` or any test seam; unit tests construct
  `DeviceAuthorization` directly or use a local `HttpTransport` responding
  with non-https URIs.
- No change to `sdk/src/platform/windows.rs`, `browser.rs`, or
  `SystemBrowser`.

## Target contract

- A URI is valid iff it starts with `https://` ASCII case-insensitively and
  contains no whitespace or control characters (`.is_whitespace() ||
  .is_control()` per `char`, matching the existing endpoint check in
  `sdk/src/oauth/config.rs:477-484`). No other rule.
- `poll` calls `runner.browser.launch(complete.expose())` only when
  `verification_uri_complete` is `Some(complete)`, `verification_uri` is
  valid, and `complete` is valid.
- A non-https `verification_uri_complete` (`file://`, `javascript:`,
  `http://`, executable/UNC path, etc.) causes no browser launch; the prompt
  is presented and the poll still runs and succeeds.
- A non-https `verification_uri` with a valid `https://`
  `verification_uri_complete` causes no browser launch.
- Whitespace or a control character in either URI causes no browser launch.
- A valid `https://` pair still launches `verification_uri_complete` once
  (the existing `verification_uri_complete_launches_the_browser` stays green).
- An ASCII-case-insensitive `HTTPS://` scheme is accepted.
- `verification_uri_complete` absent causes no launch (existing Minimal
  behavior unchanged).
- Skipping the launch is silent: no new `AuthError`, no connect failure, no
  diagnostic, and no URI value appended to any message or debug output.
- `parse_authorization_response` still accepts `file://`, `javascript:`, and
  `http://` values as non-empty strings; only `poll` decides whether to
  launch.
- The validation helper name and message wording (if any internal helper has
  one) are not pinned; the observable launch/prompt/poll contract is.

## Required coder unit tests

The coder adds unit tests in the existing `#[cfg(test)] mod tests` in
`sdk/src/oauth/device.rs` (the module already has `poll`, `runner`,
`presenter`, `ScriptedDeviceCodePresenter`, `ScriptedBrowser`, and helpers;
tests may build a `DeviceAuthorization` directly or use a local
`HttpTransport` returning a JSON body with non-https URIs):

- **Non-https `verification_uri_complete`.** At least `file://`,
  `javascript:`, and `http://` values (with a valid `https://`
  `verification_uri`) → `browser.launched()` is empty, the prompt is
  presented once with the base URI and code, and polling still succeeds (one
  poll, token returned).
- **Non-https `verification_uri` with a valid `verification_uri_complete`.**
  `http://` (and/or `file://`) base URI plus a valid `https://` complete URI
  → no browser launch; prompt presented; poll succeeds.
- **Whitespace or control character in either URI.** Values such as
  `"https://verify.example/device?user_code=AB CD"` (space/tab) or a
  control character (`\n`, `\r`, `\0`, `\x1f`) in
  `verification_uri_complete` and/or `verification_uri` → no browser launch;
  prompt presented; poll succeeds. Cover both the complete URI and the base
  URI.
- **Valid `https://` pair still launches.** Existing
  `verification_uri_complete_launches_the_browser` stays green (and
  `verification_uri_complete_launch_failure_falls_back_to_the_base_uri` stays
  green).
- **Case-insensitive scheme.** `HTTPS://verify.example/device?user_code=...`
  (and mixed case) with a valid `https://` base URI → launch still happens
  with the complete URI unchanged.
- **Absent `verification_uri_complete`.** A response with no
  `verification_uri_complete` (existing `DeviceAuthorizationMode::Minimal`)
  → no launch; prompt present; poll succeeds.
- **No URI value echoed.** For an invalid URI (and/or a flow that ends with
  an error such as `DeviceMalformedError`), assert no error message,
  diagnostic, or `Debug` rendering contains the invalid URI value; the
  skipped launch adds no error path (`acquire` returns `Ok` when the token
  poll succeeds).
- **Response parsing unchanged.** Existing
  `parsed_device_authorization_secrets_stay_secret_and_redacted` and
  `device_authorization_response_requires_device_code_user_code_verification_uri_and_expires_in`
  stay green; a check that `parse_authorization_response` still accepts a
  non-https `verification_uri_complete` (for example `file://...`) as a
  non-empty string, for example by driving `poll` with it, is required to
  preserve acceptance at parse time.

## Acceptance commands

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib oauth::device -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green,
including `test-harness/tests/oauth_device_code.rs`
(`verification_uri_complete_is_opened_in_the_browser` and the rest of the
device-code conformance suite).

## Test contract

| Test | Assertion |
| --- | --- |
| `non_https_verification_uri_complete_skips_the_browser_launch` (new, `device.rs` tests) | `file://`, `javascript:`, and `http://` complete URIs: `browser.launched()` is empty, presenter called once with base URI and code, token poll succeeds and returns the token; no error path |
| `non_https_verification_uri_skips_the_browser_launch` (new) | `http://`/`file://` base URI with valid `https://` complete URI: no launch, prompt presented, poll succeeds |
| `verification_uri_with_whitespace_or_control_skips_the_browser_launch` (new) | Whitespace and control characters in `verification_uri_complete` and/or `verification_uri` (space, tab, newline, NUL, control byte): no launch, prompt presented, poll succeeds |
| `verification_uri_complete_launches_the_browser` (existing) | Valid `https://` pair still launches the complete URI once; stays green unchanged |
| `verification_uri_complete_launch_failure_falls_back_to_the_base_uri` (existing) | Failed launch is still non-fatal; stays green unchanged |
| `uppercase_https_verification_uri_is_accepted` (new) | `HTTPS://` (and mixed case) scheme launches the complete URI; prompt presented, poll succeeds |
| `minimal_response_without_complete_uri_does_not_launch` (new) | Minimal response (no `verification_uri_complete`): `browser.launched()` is empty, prompt presented, poll succeeds |
| `invalid_verification_uri_is_not_echoed_in_errors_or_diagnostics` (new) | Skipped launch is silent: `acquire` returns `Ok`; with a malformed token error, the error message and debug output never contain the invalid URI value; no new error path |
| `parse_authorization_response` acceptance (existing tests plus check) | `parse_authorization_response` still accepts non-empty non-https strings; existing missing-field/secret tests stay green |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only
  tooling fixture (`replay: none`, `portability: host`). All run green in
  `cargo test -p flex-odbc --lib oauth::device` after implementation; no SQL
  Server capture, no baseline JSON, no deviation entry in
  `docs/archive/deferred/open.md`.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `non_https_verification_uri_complete_skips_the_browser_launch` | host-only tooling | n/a (spec-only fixture; no red test in this commit) | **green** after coder adds it; currently red because `poll` launches any complete URI |
| `non_https_verification_uri_skips_the_browser_launch` | host-only tooling | n/a | **green** |
| `verification_uri_with_whitespace_or_control_skips_the_browser_launch` | host-only tooling | n/a | **green** |
| `verification_uri_complete_launches_the_browser` | host-only tooling | n/a (existing) | **green** unchanged |
| `verification_uri_complete_launch_failure_falls_back_to_the_base_uri` | host-only tooling | n/a (existing) | **green** unchanged |
| `uppercase_https_verification_uri_is_accepted` | host-only tooling | n/a | **green** |
| `minimal_response_without_complete_uri_does_not_launch` | host-only tooling | n/a | **green** |
| `invalid_verification_uri_is_not_echoed_in_errors_or_diagnostics` | host-only tooling | n/a | **green** |
| Existing `oauth_device_code` conformance suite | host-only tooling | n/a (existing) | **green** unchanged |

## Conflicts / pending

- None. The S6 fix is a single-file host-local validation change with no
  reference conflict and no capture dependency.
- The validation is deliberately minimal (`https://` ASCII case-insensitive
  plus no whitespace/control characters); it does not add other URL parsing
  rules, and the skipped launch is silent with no new error or SQLSTATE.
- `parse_authorization_response` keeps accepting any non-empty string; the
  acceptance check and launch validation are separated by design.
