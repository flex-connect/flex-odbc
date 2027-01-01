---
id: PRF019-cell-copy-page-app-buffer
kind: issue
state: resolved
status_text: resolved (2026-12-29, task P19, PR #1079)
title: Each cell is copied 2–3 times between the page and the application buffer.
date: 2026-12-27
track: performance
priority: high
effort: L
rationale: Each cell is copied 2–3 times between the page and the application buffer.
evidence: `sdk/src/odbc/convert`, `sdk/src/odbc/result_set.rs`, `sdk/src/platform/windows.rs`
action: return a borrowed view from `value_from_cell` (for example `SqlValueRef<'a>` with `Text(&'a str)` and `Binary(&'a [u8])`); make `render_character_text` return `Cow<'a, str>`; replace `TargetData::Fixed(Vec<u8>)` with an inline array of at least 28 bytes (`SQL_C_NUMERIC` is 19 and every `SQL_C_INTERVAL_*` is 28, `sdk/src/odbc/convert/types.rs:218-231`; the G2 intake 3.2 correction supersedes Grok's `[u8; 19]`); write UTF-16 straight into the app buffer in one pass and compute the full length for the indicator in the same pass; for `SQL_C_CHAR`, copy ASCII bytes directly and call `encode_ansi` only for non-ASCII text; keep the `SQLGetData` cache (`ReadState.encoded`).
source: docs/performance/agreed-findings.md
plan: PT-07
updated: 2026-12-31
---

- **Category:** fetch and conversion allocations. **Owning area:**
  `sdk/src/odbc/convert`, `sdk/src/odbc/result_set.rs`, and
  `sdk/src/platform/windows.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok H1. Previously
  tracked under G2 intake 3.2 and P13/P5; P13 and P5 are fixed, and the
  remaining per-cell copy chain is open.
- **Measurement:** unmeasured / operator-run. No phase isolates the per-cell
  copy chain; the P15 `mock.convert.*` phases and `mock.scan.*` phases are the
  benchmark. Grok ran no benchmark; its gain is an estimate from the code.
- **Code evidence:** `value_from_cell` always returns an owned `SqlValue`
  (`sdk/src/odbc/convert/value.rs:35`), cloning text at `:102` and binary at
  `:127`; `render_sql_c_char` clones text at
  `sdk/src/odbc/convert/text.rs:49` and `render_character_text` at `:135`;
  `to_c.rs:181` clones binary into `TargetData::Binary(bytes.clone())`;
  `TargetData::Fixed(Vec<u8>)` (`sdk/src/odbc/convert/to_c.rs:45-47`) makes
  fixed targets allocate (`sdk/src/odbc/convert/numeric.rs:34-41`, `:79-80`
  `to_le_bytes().to_vec()`); bound `SQL_C_CHAR` encodes through `encode_ansi`
  (`sdk/src/odbc/result_set.rs:2102`) and bound `SQL_C_WCHAR` builds a new
  UTF-16LE `Vec<u8>` (`:2132-2135`); `SQLGetData` does the same into its cache
  (`:2530`, `:2552-2555`); `encode_ansi` builds a `Vec<u16>` and calls
  `WideCharToMultiByte` twice (`sdk/src/platform/windows.rs:269-296`, `:272`,
  `:281`, `:299`). Grok's cites at `1b7ff536` were `result_set.rs:1956`,
  `:1984-1987`, `:2356`, `:2378-2383`; the lines shifted.
- **Problem:** text to `SQL_C_WCHAR` is cell → `SqlValue::Text` clone →
  `render_character_text` clone → UTF-16 `Vec` → copy to the app buffer (3
  copies, 3 allocations after the row is in hand); text to `SQL_C_CHAR` adds
  `encode_ansi` (a `Vec<u16>`, two Win32 calls, a `Vec<u8>`) even for ASCII;
  binary to `SQL_C_BINARY` is two clones; a 4-byte `SQL_C_LONG` or 8-byte
  `SQL_C_DOUBLE` allocates a heap `Vec`. For a text-heavy scan this is the
  largest host-side cost per cell.
- **Smallest fix:** return a borrowed view from `value_from_cell` (for example
  `SqlValueRef<'a>` with `Text(&'a str)` and `Binary(&'a [u8])`); make
  `render_character_text` return `Cow<'a, str>`; replace
  `TargetData::Fixed(Vec<u8>)` with an inline array of at least 28 bytes
  (`SQL_C_NUMERIC` is 19 and every `SQL_C_INTERVAL_*` is 28,
  `sdk/src/odbc/convert/types.rs:218-231`; the G2 intake 3.2 correction
  supersedes Grok's `[u8; 19]`); write UTF-16 straight into the app buffer in
  one pass and compute the full length for the indicator in the same pass; for
  `SQL_C_CHAR`, copy ASCII bytes directly and call `encode_ansi` only for
  non-ASCII text; keep the `SQLGetData` cache (`ReadState.encoded`).
- **Expected effect:** remove the per-cell clones and fixed-target heap
  allocations; the largest host-side read-path win. No wire change.
- **Acceptance metric:** a unit allocation-count test (like
  `sdk/src/odbc/convert/text.rs:572-581`) proving the per-cell copy chain
  allocates O(1), or a same-tag release A/B on `mock.scan.bindcol.page`,
  `mock.scan.getdata.page`, `mock.scan.getdata.call`, and the P15
  `mock.convert.*` phases with an allocation count. After command (three
  consecutive runs on the same tag and profile):
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-after.json`
- **One-PR scope:** `sdk/src/odbc/convert/{value,text,to_c,numeric}.rs`,
  `sdk/src/odbc/result_set.rs`, `sdk/src/platform/windows.rs`.
- **Constraint:** ODBC conversion matrix (`docs/conversion-matrix.md` Matrix 1)
  and the `SQLGetData` part-read contract (`.claude/rules/odbc-get-data.md`):
  indicators, `01004`, and consumed state must not change. No wire change.
- PR: #1079
- Resolved (2026-12-29, task P19): returned a borrowed `SqlValueRef` view, inline 28-byte fixed targets, direct UTF-16 and ASCII writes, and proto-ref bound/GetData paths without per-cell clones.
