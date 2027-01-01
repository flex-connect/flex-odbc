---
id: DP005-too-many-lines-ratchet-scope
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp5-server-ratchet, PR #1011)
title: `too_many_lines` ratchet scans only `sdk/src`; server crate allows are unratcheted
date: 2026-12-27
track: design-patterns
priority: low
effort: L
rationale: `too_many_lines` ratchet scans only `sdk/src`; server crate allows are unratcheted
evidence: `test-harness/tests/ffi_hot_path.rs`, `crates/flex-odbc-server/src/`
action: Extend `lint_config_and_ratchet` to `crates/flex-odbc-server/src` (and `crates/flex-odbc-proto/src`) with a bound, and extract the ten catalog arms in `Router::call` into a helper.
source: docs/design-patterns/agreed-findings.md
plan: PT-23
updated: 2026-12-28
---

- **Evidence.** `Router::call` `crates/flex-odbc-server/src/router.rs:380-643`
  (264 lines, `#[allow(clippy::too_many_lines)]` at `:379`); `Service::dispatch`
  `crates/flex-odbc-server/src/service.rs:62-227` (166 lines, allow at `:61`);
  `test-harness/tests/ffi_hot_path.rs:1399` scans only `sdk/src`; server test
  allows at `router.rs:1554,1818,2366,3047` and
  `crates/flex-odbc-server/tests/server_sdk_router.rs:10`.
- **Pattern / anti-pattern.** `too_many_lines` allow outside the ratchet.
- **Problem.** The `too_many_lines` ratchet (`ffi_hot_path.rs:1349`) only scans
  `sdk/src`, so the server crate's production allows are unratcheted.
  `Router::call` is a 264-line dispatch match; `Service::dispatch` is a 166-line
  pipeline. The lint is `warn` and the gate runs `-D warnings`, so the allows
  are the only thing keeping the gate green; there is no bound on new server
  allows.
- **Smallest proposed fix.** Extend `lint_config_and_ratchet` to
  `crates/flex-odbc-server/src` (and `crates/flex-odbc-proto/src`) with a
  bound, and extract the ten catalog arms in `Router::call` into a helper.
- **Scope.** One reviewable PR.
- **Status.** open.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M9 is related but
  distinct: M9 reports long functions and `too_many_lines` allows in `sdk/src`
  (added as DP10); DP5 is the server-crate ratchet coverage gap. Grok does not
  mention the server crate.
- Resolved (2026-12-28, task refactor-dp5-server-ratchet, PR #1011): extended the `too_many_lines` ratchet to the server crate.
