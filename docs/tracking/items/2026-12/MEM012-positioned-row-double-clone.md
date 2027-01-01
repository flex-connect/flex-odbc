---
id: MEM012-positioned-row-double-clone
kind: issue
state: resolved
status_text: resolved (2026-12-29, task M12, PR #1062)
title: `take_positioned_row` clones the page row and then clones it again into `current`.
date: 2026-12-27
track: memory
priority: low
effort: M
rationale: `take_positioned_row` clones the page row and then clones it again into `current`.
evidence: `odbc/result_set.rs`
action: Clone once and store the other copy by move, or share the row via `Arc`/borrow. One file.
source: docs/memory/agreed-findings.md
plan: PT-14, PT-25
updated: 2026-12-31
---

**Provenance.** Grok review reconciliation (2026-12-27), Grok Minor 2 ("Static
cursor rows are cloned twice").

**Evidence (allocation edge).** `take_positioned_row` clones the page row
(`sdk/src/odbc/result_set.rs:678`) and then clones that row again into
`self.current` (`:684`). The returned row and `current` are two copies.

**Release edges.** Both copies drop with the returned row and the next
`current` replacement or cursor close.

**Proof status.** `code-path` — the two clone sites are read from code.

**Problem.** Each positioned static-cursor row allocates two short-lived
copies.

**Smallest fix (one PR).** Clone once and store the other copy by move, or
share the row via `Arc`/borrow. One file.

**Scope.** One reviewable PR. **Status:** open.

- PR: #1062
- Resolved (2026-12-29, task M12, PR #1062): `Cursor::take_positioned_row` clones the page row at most once and shares it between the returned `Arc<Row>` and `current`; the current-row branch shares the existing `Arc` without re-cloning, and `RowsetStep::Row`/`fetch.rs` carry the shared row without another clone.
