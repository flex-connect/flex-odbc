---
id: WIR008-wire-capabilities-auth-drift
kind: issue
state: resolved
status_text: resolved (2026-12-31, task V8, PR #1180)
title: `wire-capabilities.md` auth_config gate and redaction rule drift from code
date: 2026-12-27
track: wire
priority: low
effort: M
rationale: `wire-capabilities.md` auth_config gate and redaction rule drift from code
evidence: `.claude/rules/wire-capabilities.md`
action: State the material+config gate and the unconditional connect redaction; note the browse four-key residual.
source: docs/wire/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- **Evidence.** `.claude/rules/wire-capabilities.md:55,73-87`;
  `sdk/src/sidecar.rs:51-53`; `sdk/src/odbc/connect.rs:1255-1257`;
  `sdk/src/odbc/auth/echo.rs:39-63`.
- **Compatibility direction.** Docs vs code.
- **Failure mode.** The rule says the host sends `auth_config = 35` only when
  the sidecar advertised config support; the code requires
  `supports_auth_material && supports_auth_config` (`sends_auth_config`). The
  rule says `wire_connection_string` drops `PWD`, `ApiKey`, and `AccessToken`
  only when `ConnectRequest.auth` is present; the code drops all seven
  unconditionally, and `browse_wire_connection_string` drops only four
  (retaining `PWD`/`ApiKey`/`AccessToken`).
- **Problem.** The wire-capabilities rule drifts from the code. The underlying
  redaction behavior and browse residual are owned by security SEC049; this
  finding is the rule text.
- **Smallest proposed fix.** State the material+config gate and the
  unconditional connect redaction; note the browse four-key residual.
- **Scope.** One reviewable PR (docs only).
- **Status.** resolved (2026-12-31, task V8).
- PR: #1180
- Resolved (2026-12-31, task V8):
  `docs/agent-changes/wire-capabilities-rule-drift.md` carries the exact
  operator-applied wording for `.claude/rules/wire-capabilities.md:55,73-87,129,135-138`:
  `auth_config = 35` is gated on `supports_auth_material && supports_auth_config`,
  `wire_connection_string` drops all seven secret keys unconditionally
  (`auth_config`, `connect`, and `browse_connect`), and the browse bullet names
  `BrowseConnectRequest.auth = 3` with the same capability gates. The browse
  four-key residual was resolved on 2026-12-30
  (`SEC046-browse-connect-pwd-residual`); the rule text states the
  current seven-key browse redaction instead of a residual.
