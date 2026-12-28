---
id: DEF-2026-12-16-part-5-page-retention-has-no-sdk-conform
kind: def
state: resolved
status_text: resolved (2026-12-20, page-retention-unit-test / #836)
title: Part 5 page retention has no SDK-conformance observation point
date: 2026-12-16
track: cross-cutting
order: 82
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: tester, while writing `docs/test-specs/phase-10/call-lifetime.md`
  (task `10-call-lifetime`, Part 5).
- Observed: the Part 5 decision is that a failed `free_cursor` retains the
  buffered page only when the transport applied the error's fate
  (`transport_applied_fate`), never merely because the error is not a server
  failure. Every error that drops the page (`Closed`, `Protocol`,
  `Unauthenticated`) is fatal and shuts the sidecar down, and every error that
  keeps the session (`Timeout`, `Aborted`, `Server`, `Reestablish`) retains the
  page by design. No non-fatal drop case exists, so the SDK conformance tier
  cannot observe a retained-versus-dropped page.
- Expected: the ODBC reference is silent on a driver's internal buffer
  lifetime; the host's fate predicate governs it.
- Needed: keep the page-retention truth table as the unit test in
  `sdk/src/odbc/ffi/statement.rs`
  (`a_release_failure_keeps_the_page_only_when_the_transport_applied_fate`).
  The Part 5 conformance tests observe the *teardown* release instead
  (`free_stmt`/`free_connect` failure: the local handle is freed, `08S01` is
  recorded on the environment, and a second connection is unaffected). If a
  non-fatal page-dropping error is ever added to the transport, add the SDK
  conformance case then; the architect decides whether to file this as an
  issue.
- Resolved: `page-retention-unit-test` (#836) added
  `a_release_failure_keeps_the_page_only_when_the_transport_applied_fate` next
  to `release_cursor` in `sdk/src/odbc/ffi/statement/mod.rs`, covering the
  `transport_applied_fate` predicate and the retained-versus-dropped page
  behavior for the fatal and non-fatal error classes.
