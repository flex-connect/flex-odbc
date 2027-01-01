---
id: PRF017-guid-render-per-byte-alloc
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-p17-guid-render-alloc, PR #1027)
title: GUID→character rendering allocates per byte.
date: 2026-12-27
track: performance
priority: medium
effort: M
rationale: GUID→character rendering allocates per byte.
evidence: `sdk/src/odbc/convert/guid.rs`
action: write hex from a nibble table into a pre-sized `String` (like `render_hex`), no per-byte `format!`.
source: docs/performance/agreed-findings.md
plan: PT-15, PT-24
updated: 2026-12-28
---

- **Category:** serialization and decode; fetch and conversion allocations.
  **Owning area:** `sdk/src/odbc/convert/guid.rs`.
- **Measurement:** the six commands in the 2026-12-26 run header; reports
  `.local/perf/audit-mock-{1,2,3}.json` and
  `.local/perf/audit-local-{1,2,3}.json`; tag above; commit `27cb6b59`;
  profile `debug`. No phase reads a GUID as `SQL_C_CHAR`; the measured effect
  is **unmeasured / operator-run**. The canonical mock command above is the
  operator run after a GUID column is added to `mock.convert.*`.
- **Code evidence:** `render_text` (`sdk/src/odbc/convert/guid.rs:22-34`) calls
  `format!("{byte:02X}")` once per byte at `:31` — 16 temporary heap
  allocations per 36-character cell, plus the result `String` at `:26`. Same
  class as PRF032's `render_hex`, fixed at `text.rs:158-166`. Reachable from the
  character conversion path at `sdk/src/odbc/convert/text.rs:145-150` (binary
  cell with `SQL_GUID` column) and `sdk/src/odbc/convert/parameter/binary.rs:98`.
- **Problem:** a GUID→`SQL_C_CHAR` cell is 36 bytes; the 16 temporary
  allocations dominate the conversion. The path is reached by `SQLGetData`
  and bound `SQL_C_CHAR` on a GUID column.
- **Smallest fix:** write hex from a nibble table into a pre-sized `String`
  (like `render_hex`), no per-byte `format!`.
- **Expected effect:** 16 temporary allocations → 0 per cell (O(1) total, like
  `render_hex`).
- **Acceptance metric:** a unit allocation-count test (like
  `text.rs:572-581`) asserting `render_text` allocates ≤ 2 times per cell;
  optionally add a GUID column to `mock.convert.*` and run the canonical mock
  command:
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-after.json`
- **One-PR scope:** `sdk/src/odbc/convert/guid.rs` plus the unit
  allocation-count test.
- **Constraint:** canonical 36-character uppercase GUID text
  (`.claude/rules/odbc-get-data.md`; `docs/conversion-matrix.md` Matrix 1). No
  wire change.
- Resolved (2026-12-28, task refactor-p17-guid-render-alloc, PR #1027): rendered GUID text without per-byte allocation.
