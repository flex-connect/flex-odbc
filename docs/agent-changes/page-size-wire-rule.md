# Host page size wire rule — applyable proposal

- Target: `.claude/rules/wire-protocol.md` (the path-scoped wire-protocol rule)
- Status: proposed 2026-12-16 by the `perf-p6-page-size` coder. A lane may not
  write `.claude/` (`.claude/settings.json` denies it), so the main session
  applies this file.
- Scope: one word in one sentence. No other rule text changes; do not reflow or
  renumber the surrounding bullets.
- Provenance: `docs/test-specs/phase-0/perf-page-size.md` (perf finding P6) raises
  `sdk/src/odbc/mod.rs`'s `PAGE_SIZE` from 100 to 500.

## Apply step

In `.claude/rules/wire-protocol.md`, find the sentence that begins "Bulk reads
are host-driven:" and change the parenthetical `100 rows` to `500 rows`.

## Exact text after the change

```markdown
  typed value as text. Bulk reads are host-driven: `ExecDirectRequest.max_rows`
  and `FetchRequest.max_rows` carry the host's page size (`PAGE_SIZE`, 500 rows
  in `sdk/src/odbc/mod.rs`), and a page is requested only when the buffered one
  reports `has_more`.
```

## Before (verbatim, for context)

```markdown
  typed value as text. Bulk reads are host-driven: `ExecDirectRequest.max_rows`
  and `FetchRequest.max_rows` carry the host's page size (`PAGE_SIZE`, 100 rows
  in `sdk/src/odbc/mod.rs`), and a page is requested only when the buffered one
  reports `has_more`.
```

## Verification

- `sdk/src/odbc/mod.rs:329` is `pub const PAGE_SIZE: u32 = 500;` after the
  `perf-p6-page-size` implementation commit.
- The host sends `max_rows: PAGE_SIZE` in `ExecDirectRequest`/`ExecuteRequest`/
  `FetchRequest` and the catalog requests; the rule's `has_more` sentence is
  unchanged and still correct.
- `.claude/rules/odbc-behavior.md` has no literal page-size number; the only
  rule with `PAGE_SIZE, 100` is `.claude/rules/wire-protocol.md:87`.
