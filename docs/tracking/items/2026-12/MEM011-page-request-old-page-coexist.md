---
id: MEM011-page-request-old-page-coexist
kind: issue
state: resolved
status_text: resolved (2026-12-29, task M11, PR #1060)
title: A page request is sent while the old page is still installed; the old page, wire buffer, and new page coexist until install.
date: 2026-12-27
track: memory
priority: low
effort: M
rationale: A page request is sent while the old page is still installed; the old page, wire buffer, and new page coexist until install.
evidence: `odbc/result_set.rs`, `odbc/ffi/statement/fetch.rs`
action: Clear consumed rows before a forward-only page request, or drop the old page before decoding the new one where scroll-back does not need it. One file.
source: docs/memory/agreed-findings.md
plan: PT-14, PT-25
updated: 2026-12-31
---

**Provenance.** Grok review reconciliation (2026-12-27), Grok Minor 1 ("Old
and new page overlap during a fetch"). Residual of MEM023 (fixed).

**Evidence (allocation/retention edge).** `install_page` and
`install_static_page` replace `self.page` only after the new page is decoded
(`sdk/src/odbc/result_set.rs:753-779`, `:782-806`). The fetch request is sent
while the old page is still installed
(`sdk/src/odbc/ffi/statement/fetch.rs:1703-1726`, `:1767-1791`);
`page.rows.clear()` runs only in `finish` (`result_set.rs:695-702`).
Forward-only rows are moved out by `advance` (`:713-723`), so the overlap is
mostly static cursors.

**Release edges.** The old page drops when `self.page = page` replaces it; the
wire buffer drops after decode.

**Proof status.** `code-path` — the request/install ordering and the single
`rows.clear()` site are read from control flow.

**Problem.** The old page, the wire buffer, and the new page can coexist for
the duration of a page fetch.

**Smallest fix (one PR).** Clear consumed rows before a forward-only page
request, or drop the old page before decoding the new one where scroll-back
does not need it. One file.

**Scope.** One reviewable PR. **Status:** open.

- PR: #1060
- Resolved (2026-12-29, task M11, PR #1060): `Cursor::release_consumed_page` clears and shrinks the consumed forward-only page row buffer before `fetch_forward_only` requests the next page, keeping page metadata, `has_more`, and the current row.
