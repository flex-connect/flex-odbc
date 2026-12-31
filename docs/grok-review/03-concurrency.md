# Concurrency audit

Date: 2026-12-31
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/concurrency-audit/SKILL.md`
Tracked ledger (read only): `docs/concurrency/agreed-findings.md`

## Method

Deep re-run. The cartographer step mapped locks, atomics, threads, and channels in `sdk/src/session.rs`, `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/registry.rs`, `sdk/src/odbc/handles/channel.rs`, `sdk/src/odbc/async_exec.rs`, `sdk/src/launcher.rs`, `sdk/src/trace.rs`, and `crates/flex-odbc-server/src/{session,service,server,router}.rs`. The evaluator read the request slot, cancel path, registry insert, idle thread, async worker, and server cancel path in those files. The ledger was used only to set tracking status.

Read in full or in large ranges: `session.rs` slot and cancel, `sidecar.rs` `request_as` / `cancel` / `flush_deferred`, registry alloc, `async_exec.rs`, server `service.rs` dispatch, `channel.rs` idle stop.

Ran on Linux: `cargo check` and `cargo clippy -D warnings` for `flex-odbc-proto`, `flex-odbc-server`, and `flex-odbc-rust-sample`; `cargo test` for those crates. `flex-odbc` did not compile on Linux (`SDK_CHECK_EXIT:101`, missing Windows `PinSite`, registry, and setup modules). No host race test ran. Miri did not run: the nightly toolchain has no `miri` component.

## Findings

No Critical or High finding was proven from the code.

The host data slot checks the cancel flag under the slot lock and wakes waiters under that same lock (`sdk/src/session.rs:460-476`, `sdk/src/session.rs:656-670`). Cancel takes the writer lock, trips the queued marker, then reads the in-flight record (`sdk/src/sidecar.rs:805-809`). That path matches the earlier T2/T3 fixes. It was re-read, not re-tested.

### Low

#### CN-L1 — Java idle-close future is still published without sync

- Severity: Low
- Tracking: ALREADY TRACKED `T7`
- Evidence (verified): `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcServer.java:249-265`. The scheduler task reads `future[0]` with no lock. The assignment `future[0] = idleWatcher.scheduleWithFixedDelay(...)` happens after the task is scheduled.
- Impact: if the task runs before the assignment, it can miss the cancel and keep waking. This is still a timing claim. The race was not reproduced.
- Fix: publish the future through `AtomicReference`.
- Effort: S

#### CN-L2 — the async worker handle is dropped, so the thread is never joined

- Severity: Low
- Tracking: ALREADY TRACKED `M8`, update. The ledger marks M8 fixed because the worker is now pinned. The dropped `JoinHandle` is still in the code.
- Evidence (verified): `sdk/src/odbc/async_exec.rs:98-124` pins the module, spawns `flex-odbc-async`, and drops the join handle. `SQLFreeHandle` goes through `guard_with_handle` (`sdk/src/odbc/ffi/common.rs:45-55`), and `gate_and_poll` blocks a free while `async_op` is set (`sdk/src/odbc/async_exec.rs:213-228`). So a normal free does not race the worker. The thread is still not joined on environment free.
- Impact: the worker can outlive the statement call. The pin keeps the DLL loaded. No use-after-free was shown.
- Fix: keep the join handle and join it on statement or environment free, after the worker finishes.
- Effort: M

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 1 | 1 |

First run: 0 Critical, 0 High, 0 Medium, 1 Low.
This run: 0 Critical, 0 High, 0 Medium, 2 Low.

Low findings listed: 2. None cut.
