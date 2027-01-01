---
id: PRF018-capabilities-snapshot-clone
kind: issue
state: resolved
status_text: resolved (2026-12-28, task P18, PR #1055)
title: `Sidecar::capabilities()` clones the capability snapshot per call.
date: 2026-12-27
track: performance
priority: low
effort: M
rationale: `Sidecar::capabilities()` clones the capability snapshot per call.
evidence: `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/connection.rs`
action: make the clone cheap (e.g., `Arc<FunctionBitmap>` or return `Arc<SidecarCapabilities>`), plus call sites if the return type changes.
source: docs/performance/agreed-findings.md
plan: PT-15, PT-24
updated: 2026-12-31
---

- **Category:** handles, locks, and runtime; fetch and conversion allocations.
  **Owning area:** `sdk/src/sidecar.rs` and
  `sdk/src/odbc/handles/connection.rs`.
- **Measurement:** the six commands in the 2026-12-26 run header; reports
  `.local/perf/audit-mock-{1,2,3}.json`; tag above; commit `27cb6b59`;
  profile `debug`; phase `mock.execute` (mock, library) and
  `mock.execute.param` (mock, library).
  - `mock.execute` p50 808,200 / 784,300 / 825,500 ns → median **808,200 ns**;
    p95 1,429,000 / 1,353,800 / 1,436,700 ns → median **1,429,000 ns**, spread
    **1.06×**.
  - `mock.execute.param` p50 859,300 / 756,900 / 775,700 ns → median
    **775,700 ns**; p95 1,454,700 / 1,361,300 / 953,900 ns → median
    **1,361,300 ns**, spread **1.53×**.
- **Code evidence:** `Sidecar::capabilities()` clones `SidecarCapabilities`
  (`sdk/src/sidecar.rs:321-323`); `FunctionBitmap` (`:77-80`) holds
  `BTreeSet<u16>` and `Vec<String>`. `Connection::capabilities()`
  (`sdk/src/odbc/handles/connection.rs:188`) forwards to it; `exec.rs` calls
  `dbc.capabilities()` at `:47,199,212,430,444,1300,1313,1379,1561,1800` (and
  `:568` indirectly through `supports_raw_sql()` at `connection.rs:201-202`).
  On the mock the `unimplemented` list is empty
  (`tools/perf/src/mock/server.rs:376`), so the clone allocates nothing; it
  still takes the capabilities mutex (`sidecar.rs:322`). On a real sidecar with
  unimplemented names each call clones the set and strings.
- **Problem:** the capability snapshot is immutable after handshake
  (`sidecar.rs:111-113`), yet every call clones it. On a sidecar that declares
  unimplemented functions, the execute path pays a `BTreeSet`/`Vec<String>`
  clone per call.
- **Smallest fix:** make the clone cheap (e.g., `Arc<FunctionBitmap>` or return
  `Arc<SidecarCapabilities>`), plus call sites if the return type changes.
- **Expected effect:** zero allocation on the mock; on a real sidecar, remove
  the per-call `BTreeSet`/`Vec<String>` clone.
- **Acceptance metric:** a unit allocation-count test with a non-empty
  `unimplemented` list (e.g., 8 names) asserting `capabilities()` allocates 0
  times; or a release A/B `mock.execute` p95 with a sidecar that declares
  unimplemented names. After command (three consecutive runs on the same tag
  and profile):
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-after.json`
- **One-PR scope:** `sdk/src/sidecar.rs` (make the clone cheap), plus call
  sites if the return type changes.
- **Constraint:** capability bits are immutable after handshake
  (`SidecarCapabilities` built once at handshake, `sidecar.rs:111-113`; ADR
  0007). No wire change.
- PR: #1055
- Resolved (2026-12-28, task P18): shared the `FunctionBitmap` data behind an `Arc` so capability snapshots clone without allocating.
