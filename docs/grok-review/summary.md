# Grok review summary

Date: 2026-12-31
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Branch: `grok-review/audits-2026-12-30`

The first pass ran all 13 audits. On 2026-12-31, five audits were re-run in depth: concurrency, FFI, memory, security, and wire protocol. Those five files now rest on source reads. The other eight files are unchanged from the first pass. Tracked ledgers and code were not edited.

Linux runs for the deep pass: `cargo check`, `cargo clippy --tests -- -D warnings`, and `cargo test -- --test-threads=1` for `flex-odbc-proto`, `flex-odbc-server`, and `flex-odbc-rust-sample`, all passed. `cargo deny check advisories licenses sources` passed. `cargo audit` exited 0 after scanning 207 crates. `cargo check -p flex-odbc` failed on Linux. ABI tests, the Windows DLL, C# and Java builds, CodeQL alert listing, miri, and sanitizers did not run.

Counts below are finding records in each audit file. A record can cover more than one tracked ID.

| Audit | Critical | High | Medium | Low | New | Tracked or update |
|---|---:|---:|---:|---:|---:|---:|
| 01 architecture | 0 | 1 | 3 | 5 | 3 | 6 |
| 02 compliance | 0 | 0 | 1 | 2 | 0 | 3 |
| 03 concurrency | 0 | 0 | 0 | 2 | 0 | 2 |
| 04 design patterns | 0 | 0 | 3 | 0 | 0 | 3 |
| 05 FFI | 0 | 0 | 0 | 2 | 0 | 2 |
| 06 memory | 0 | 0 | 0 | 1 | 0 | 1 |
| 07 performance | 0 | 0 | 0 | 1 | 0 | 1 |
| 08 security | 0 | 0 | 1 | 4 | 2 | 3 |
| 09 test quality | 0 | 0 | 0 | 3 | 0 | 3 |
| 10 wire protocol | 0 | 0 | 0 | 1 | 0 | 1 |
| 11 workflow | 0 | 0 | 1 | 3 | 0 | 4 |
| 12 backlog | 0 | 1 | 1 | 2 | 0 | 4 |
| 13 document | 0 | 2 | 2 | 2 | 0 | 6 |
| Total | 0 | 4 | 12 | 28 | 5 | 39 |

New findings from the first pass are architecture AR-L3, AR-L4, and AR-L5. The deep pass added security SE-M1 and SE-L3. Document DO-L1 also notes the new `PAGE_SIZE` path, and is counted with the tracked F28 update.

Deep-pass counts versus the first run:

| Audit | First run | Deep run |
|---|---|---|
| 03 concurrency | 0/0/0/1 | 0/0/0/2 |
| 05 FFI | 0/0/0/2 | 0/0/0/2 |
| 06 memory | 0/0/0/1 | 0/0/0/1 |
| 08 security | 0/0/0/3 | 0/0/1/4 |
| 10 wire protocol | 0/0/0/2 | 0/0/0/1 |

## Top issues

1. **D89 and D90** (document, High, tracked, disputed). `SQLEndTran` and some `SQLGetInfo` calls disagree between the rules and the code. ADR 0036, ADR 0027, and ADR 0029 are still Proposed. A human must choose.
2. **G8-7** (architecture and backlog, High, update). The statement now has a `StmtState` enum, but side flags remain, and the tracking item still describes the old nine-field shape.
3. **C7** (compliance, Medium, update). Escape handling is now dialect-neutral by owner decision, but the compliance ledger still describes the old `tsql` / `postgres` split. Clients still depend on the sidecar for ODBC function names.
4. **DP4 residual** (architecture and design patterns, Medium, tracked). `sidecar` still calls `odbc::functions::id`, and `connect` still depends on `setup_glue`.
5. **DP8 and G8-30** (design patterns and architecture, Medium, tracked). Exec, set-pos, and bulk logic still sit in the FFI modules, so core flows still need the ABI to test.
6. **G7-22** (workflow, Medium, tracked). Read-only roles still have write-capable shells. This was not re-read in code.
7. **F27, D83, D86, and the matrix count** (architecture and document, Low, tracked). The export list has 96 symbols and 31 wide forms. The guard still misses "exported symbols", and several docs still say 95, 93, or 30.
8. **SE-M1** (security, Medium, new). The launch pin verifier accepts a leaf by SPKI hash and ignores certificate time (`sdk/src/ipc/grpc.rs:304-318`).

## What this run did not prove

- No new Critical bug was found.
- The deep pass did not re-open every fixed ledger ID. A finding needed a code cite.
- `flex-odbc` did not compile on Linux, so host tests, ABI tests, miri, and sanitizers did not run.
- C# and Java samples were read, not built.
- CodeQL alerts were not listed.
- Performance numbers were not measured.
- The backlog scan did not run, and no item state was changed.
