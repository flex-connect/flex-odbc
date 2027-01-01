---
id: CMP028-getfunctions-browse-connect-support
kind: issue
state: resolved
status_text: resolved (2026-12-29, task C8, PR #1093)
title: SQLGetFunctions reports SQLBrowseConnect as supported even when the sidecar cannot do it.
date: 2026-12-27
track: compliance
priority: medium
effort: M
rationale: SQLGetFunctions reports SQLBrowseConnect as supported even when the sidecar cannot do it.
evidence: `sdk/src/odbc/functions.rs`, `sdk/src/odbc/connect.rs`
action: Report `SQL_FALSE` for `SQLBrowseConnect` when the connected sidecar does not advertise `supports_browse_connect`, the same way `SQLGetTypeInfo` follows its capability (`sdk/src/odbc/functions.rs:231-233`).
source: docs/compliance/agreed-findings.md
plan: PT-10
updated: 2026-12-31
---

- **Defect.** `SQL_API_SQLBROWSECONNECT = 55` is marked supported
  (`sdk/src/odbc/functions.rs:125`), and the test pins `SQL_TRUE` (`:407-416`).
  `SIDECAR_BACKED` does not list `SQL_API_SQLBROWSECONNECT` (`:207-226`), so the
  sidecar's `unimplemented_functions` cannot turn it off. `SQLBrowseConnect`
  returns `HYC00` when the sidecar did not advertise `supports_browse_connect`
  (`sdk/src/odbc/connect.rs:236-242`); the server SDK router default is
  `supports_browse_connect: false` (`crates/flex-odbc-server/src/router.rs:304`).
- **Impact.** A client that checks `SQLGetFunctions(SQL_API_SQLBROWSECONNECT)`
  first is told the function works, then gets `HYC00`.
- **Authority.** SQLGetFunctions: the driver reports whether it supports a
  function; SQLBrowseConnect's `HYC00` row.
- **Fix shape.** Report `SQL_FALSE` for `SQLBrowseConnect` when the connected
  sidecar does not advertise `supports_browse_connect`, the same way
  `SQLGetTypeInfo` follows its capability (`sdk/src/odbc/functions.rs:231-233`).
- **Status (2026-12-27).** Open (Medium). From the Grok review reconciliation
  (Grok 2026-12-24 M3); re-verified at HEAD `b1dc7d0c`.
- PR: #1093
- Resolved (2026-12-29, task C8): `SQLGetFunctions` reports `SQL_FALSE` for
  `SQL_API_SQLBROWSECONNECT` (55) in the individual selector, the ODBC 2.x
  array, and the ODBC 3.x bitmap unless the connected sidecar advertises
  `HelloResponse.supports_browse_connect` and does not list `SQLBrowseConnect`
  in `unimplemented_functions`; the export and static table entry stay
  supported.
