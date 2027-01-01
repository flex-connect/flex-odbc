# Memory audit — agreed findings

Current state (2026-12-27): second memory audit run complete and reconciled
with the 2026-12-23 Grok review. Counts: **0 carried open, 5 closed this run
(MEM001–MEM005), 4 new (MEM006–MEM009), 5 Grok-only added (MEM010–MEM014), 0 disputed, 0
needs-measurement, 0 rejected, 0 withdrawn.** Cumulative: 14 MEM findings
(MEM001–MEM014) — 9 open (MEM006–MEM014), 5 fixed (MEM001–MEM005). Header form: **14 accepted, 0
rejected, 0 disputed, 0 withdrawn.** The 2026-12-16 Grok intake
entries are re-verified separately: 10 fixed (MEM023, MEM015, MEM016, MEM017, MEM024,
MEM025, MEM026, MEM018, MEM027, MEM028), 0 still open.

- Audit date: 2026-12-26. Base commit: `64fbc701` (HEAD `d33128b0`, branch
  `chore/audit-2026-12-26`; the five commits between are audit-doc commits
  only — `git diff --stat 64fbc701 HEAD -- sdk proto crates` is empty).
- Inputs: `docs/memory/memory-map.md` (memory-cartographer refresh) and
  `docs/memory/memory-review.md` (memory-evaluator, findings MEM006–MEM009 and the
  prior-finding re-verification). Both are git-ignored snapshots; this file is
  the tracked deliverable.
- Grok reconciliation (2026-12-27): `.local/grok-reviews/03-memory-review.md`
  (Grok Pass 3 re-run, reviewed `main` `1b7ff536`, 2026-12-23) diffed by
  substance against this deliverable. 15 ledger findings matched (MEM001–MEM005,
  MEM015–MEM018, MEM023–MEM028), 5 Grok-only findings added as MEM010–MEM014, 4
  ours-only findings (MEM006–MEM009). See "Grok review reconciliation (2026-12-27)".
- Reconciliation: one cartographer counter-round re-verified MEM006–MEM009 and the
  prior-finding statuses in code (`file:line`). It accepted all four new
  findings and corrected one MEM006 citation: the `connect.rs:3738-3774` test never
  connects, so no test covers post-connect retention. No finding was disputed,
  withdrawn, or rejected; the optional second counter-round was not used.
- Method: `.claude/skills/memory-audit/SKILL.md`. Run it interactively with
  `/memory-audit`, or unattended with `.\scripts\audit.ps1 -Kind memory`, which
  snapshots the ledger, runs the audit, guards it against a lost prior ID, and
  commits the result after a pass; it never pushes.
- Evidence: every accepted finding carries one proof status — `code-path`,
  `existing-instrumentation`, or `needs-measurement`. A runtime claim is a
  measurement task with an exact command and threshold, never a proven leak
  until the measurement runs. All fourteen findings here are `code-path` (a
  control-flow/ownership mechanism, no measured byte count).
- Scope: the host `flex_odbc.dll` and its edges — `sdk/src` (handles, FFI,
  transport/session, result buffering, conversion, statics), the wire types in
  `crates/flex-odbc-proto`, the setup engine, and the instrumentation surfaces
  in `sdk/abi-tests`, `test-harness`, `scripts`, and `.github/workflows`.
- Out of scope: third-party crate internals, Windows heap/allocator internals,
  caller-owned ODBC buffers, the C#/Java/Rust sidecar sample servers, secret
  zeroization (security ledger), ownership-layer design shape (architecture
  ledger), and performance tuning.
- Line numbers below are at base `64fbc701` / HEAD `d33128b0` unless noted.
  The 2026-12-15 MEM001–MEM005 sections keep their original line numbers as the
  historical record and carry a 2026-12-26 status line; the 2026-12-16 Grok
  intake sections keep their 2026-12-16 line numbers and carry a 2026-12-26
  status line. MEM010–MEM014 line numbers are at the 2026-12-27 reconciliation tree
  (`c2f79ff1`).

## Prior findings status (2026-12-26)

| ID | Prior | Current | Evidence | Grok ref (2026-12-27) |
|----|-------|---------|----------|------------------------|
| MEM001 | low, open | **fixed** | `sdk/src/odbc/ffi/statement/exec.rs:2053-2057` rejects a chunk past `MAX_PARAMETER_BYTES`; `:2061-2071` rejects the running total past `MAX_MESSAGE_SIZE` before `append_chunk` (`:2076`); counters in `sdk/src/odbc/handles/statement.rs:494-514`. | progress MEM001–MEM005: fixed |
| MEM002 | low, open | **fixed** | `MAX_ROW_ARRAY_SIZE = 65_535` (`sdk/src/odbc/attributes.rs:174`); `set_row_array_size` rejects above it (`:191-196`), paramset too (`:279-289`); `SQL_DESC_ARRAY_SIZE` rejects above it (`sdk/src/odbc/descriptor/mod.rs:1508-1510`); test `attributes.rs:1890`. | progress MEM001–MEM005: fixed |
| MEM003 | low, open | **fixed** | `bind_column` rejects `> SQLSMALLINT::MAX` before growing (`sdk/src/odbc/descriptor/mod.rs:713-715`); `bind_parameter` same (`:966-968`); tests `:3198,3280`. Residual `set_field`/`set_desc_rec` growth is bounded by the ABI `SQLSMALLINT` (`sdk/src/odbc/ffi/statement/descriptor.rs:1188,893`), not a host cap. | progress MEM001–MEM005: fixed |
| MEM004 | low, open | **fixed** | `impl Drop for Presenter` calls `dismiss` (`sdk/src/platform/windows.rs:856-860`); thread is module-pinned (`:774`). | progress MEM001–MEM005: fixed |
| MEM005 | low, open | **fixed** | `std::fs::metadata(&path).ok()?.len()` checked against `MAX_ENTRY_BYTES` before `std::fs::read` (`sdk/src/platform/token_store.rs:56-60`, read at `:65`); test `:725-751`. | progress MEM001–MEM005: fixed |
| MEM023 | medium, open | **fixed** | `Cursor::finish` clears `page.rows`, shrinks, and clears `read_state` (`sdk/src/odbc/result_set.rs:695-702`); test `:2822`. | progress 1.1: fixed; residual overlap MEM011 |
| MEM015 | medium, open | **fixed** | Fatal `free_cursor` transport failure drops and closes the buffered cursor (`sdk/src/odbc/ffi/statement/mod.rs:317-336`); retryable failures keep it; unit test `sdk/src/odbc/ffi/statement/mod.rs:3350`. | task MEM015: fixed |
| MEM016 | medium-high, open | **fixed** | Failed `free_stmt` notices are recorded on `Connection` (`sdk/src/odbc/handles/connection.rs:442-467`) and resent before the connection's next request by both helpers via `flush_teardown_orphans` (`sdk/src/odbc/handles/env.rs:1264-1348`); deferred failures record too (`sdk/src/odbc/ffi/statement/mod.rs:197-222`); unit tests `sdk/src/odbc/ffi/statement/mod.rs:3476,3533,3606,3672`, `sdk/src/odbc/handles/env.rs:3952-4301`; fixture `test-harness/tests/teardown_orphan_resend.rs` (9 tests). | task MEM016: fixed |
| MEM017 | low, open | **fixed** | Contract comment on `DisconnectRequest`/`FreeConnectRequest` (`proto/connection.proto:24-37`); `docs/developer/sidecar-guide.md:111-127,860-861` states the host sends no per-statement `free_stmt` on disconnect and that `disconnect`/`free_connect` release all statement state; mock test-only counter (`test-harness/src/bin/mock_sidecar/mod.rs:1966-1978,2147-2197`; `handlers/dispatch.rs:163,686-695,723-746,2430-2437`) reports `statements <conn> opened=<N> open=<M>`; fixture `test-harness/tests/disconnect_frees_statements.rs` (2 tests, task MEM017). | Minor 7: fixed (task MEM017) |
| MEM024 | medium, open | **fixed** | Consumed check precedes `value_from_cell` (`sdk/src/odbc/result_set.rs:1228-1238`); `advance` `mem::take`s the row (`:716`); block fetch moves `first_row` (`sdk/src/odbc/ffi/statement/fetch.rs:1647`); tests `result_set.rs:4787,4830`. | MEM003: partly fixed; residual in Measurement gap |
| MEM025 | medium, open | **fixed** | `max_connections` (`crates/flex-odbc-server/src/server.rs:58`), stream/concurrency/keepalive limits (`:75-82`), TCP keepalive (`:96-101,137`), connected-session reaper (`:201-206`, `config.rs:243`); test `crates/flex-odbc-server/src/tests.rs:2699`. | progress 4.4: mostly fixed; residual MEM014 |
| MEM026 | low, open | **fixed** | `RowCursor` is provider-backed with one buffered page and releases on exhaustion (`samples/rust-sample/src/model/row_cursor.rs:24-33,66-93,162-176`). | progress 2.5: fixed |
| MEM018 | medium-high, open | **fixed** | `Connection::release` records failed `disconnect`/`free_connect` orphans on the session keyed by connection id in failure order (`sdk/src/odbc/handles/connection.rs:540-620`; `sdk/src/odbc/handles/env.rs:157-221`) and `flush_teardown_orphans` resends them before the session's next request (`sdk/src/odbc/handles/env.rs:1264-1315`); unit tests `sdk/src/odbc/handles/connection.rs:1195-1768`, `sdk/src/odbc/handles/env.rs:3952-4301`; fixture `test-harness/tests/teardown_orphan_resend.rs` (9 tests). | task MEM016: fixed |
| MEM027 | medium, open | **fixed** | `hello` is gated by `begin_hello` (`crates/flex-odbc-server/src/service.rs:100-101`; `session.rs:293`). | progress MEM027: fixed |
| MEM028 | medium, open | **fixed** | Accept creates a lazy slot, not a session (`crates/flex-odbc-server/src/server.rs:144`); config is `Arc::clone`d (`:148`); session created on first authorized call (`:110-114`). | progress MEM028: fixed |

## Accepted

| ID | Sev | Category | Proof | One line | Owning area |
|----|-----|----------|-------|----------|-------------|
| MEM001 | low | M-FFI | code-path | Data-at-execution chunks are bounded only per parameter (1 MiB); the 64 MiB total is checked only after every chunk is resident. | `odbc/handles/statement.rs`, `odbc/ffi/statement.rs`, `odbc/convert/parameter.rs` |
| MEM002 | low | M-RESULT | code-path | The rowset size is unvalidated; the fetch path resizes a status array proportional to an app-supplied value, and an allocation failure aborts. | `odbc/attributes.rs`, `odbc/descriptor.rs`, `odbc/result_set.rs`, `odbc/ffi/statement.rs` |
| MEM003 | low | M-HANDLE | code-path | A descriptor's record list grows to the app-supplied record index; `SQL_DESC_COUNT` is capped at `SQLSMALLINT::MAX` but the index-growth paths are not. | `odbc/descriptor.rs`, `odbc/ffi/statement.rs` |
| MEM004 | low | M-HANDLE | code-path | The device-code prompt thread's `JoinHandle` is dropped without joining; there is no `Drop for Presenter`, so an unwind leaks the box and thread. | `platform.rs`, `oauth/device.rs` |
| MEM005 | low | M-STATIC | code-path | The DPAPI token-store load reads a whole entry file with no byte cap before the bounds-checked parser rejects an oversized one. | `platform.rs`, `oauth/protected_store.rs` |
| MEM006 | low | M-HANDLE | code-path | `Connection.pre_connect_attributes` grows per successful pre-connect forwarded set with no dedup or cap and is not cleared on connect. | `odbc/handles/connection.rs`, `odbc/ffi/connection.rs`, `odbc/connect.rs` |
| MEM007 | low | M-TRANSPORT | code-path | `Sidecar.deferred` is an unbounded `VecDeque<DeferredNotice>`; teardowns racing one long query queue without a cap. | `sidecar.rs` |
| MEM008 | low | M-HANDLE | code-path | The async worker thread is detached, never joined, and not module-pinned; it holds `Arc<Statement>` after the handle is freed. | `odbc/async_exec.rs`, `platform/windows.rs` |
| MEM009 | low | M-STATIC | code-path | `read_material` reads a token/PEM file whole with no size cap before the parser rejects an oversized one. | `transport.rs` |
| MEM010 | medium | M-RESULT | code-path | A fetch raises the statement diagnostic cap to `fetch_record_cap`, up to 262,140 records; they stay until the next statement call. | `odbc/diag.rs`, `odbc/ffi/statement/fetch.rs` |
| MEM011 | low | M-RESULT | code-path | A page request is sent while the old page is still installed; the old page, wire buffer, and new page coexist until install. | `odbc/result_set.rs`, `odbc/ffi/statement/fetch.rs` |
| MEM012 | low | M-RESULT | code-path | `take_positioned_row` clones the page row and then clones it again into `current`. | `odbc/result_set.rs` |
| MEM013 | low | M-TRANSPORT | code-path | The server accept loop's `JoinSet` keeps finished connection tasks until shutdown because `join_next` runs only after the accept loop ends. | `crates/flex-odbc-server/src/server.rs` |
| MEM014 | low | M-TRANSPORT | code-path | Pre-auth TCP connections are not capped by `max_connections`; the cap applies only when the first authorized call creates a session. | `crates/flex-odbc-server/src/server.rs`, `session.rs`, `service.rs` |

## Accepted findings

### MEM001 — low — M-FFI — `code-path`

**Evidence (allocation/retention edge).** `DataAtExecutionState` holds
`assembled: Vec<Option<Vec<u8>>>` (one slot per data-at-execution parameter) and
`chunks: Vec<u8>` (`sdk/src/odbc/handles/statement.rs:420,427`); `new` sizes
`assembled` to the parameter count (`:456`), `append_chunk` extends the current
parameter's buffer (`:522-525`), and `advance` moves that buffer into `assembled`
with `std::mem::take` (`:461-482`). The only bound during accumulation is **per
parameter**: `SQLPutData` rejects a chunk that would push the current parameter
past `MAX_PARAMETER_BYTES = 1 MiB` (`sdk/src/odbc/ffi/statement.rs:1355-1359`,
with the chunk read bounded at `:1377-1381` and `:1397-1408`). The **total**
check lives only in the final request build,
`parameter_values_with_data_at_execution` (`sdk/src/odbc/convert/parameter.rs:551-612`,
check at `:596-605`), which runs from `finish_data_at_execution` after every
chunk is already resident (`sdk/src/odbc/ffi/statement.rs:1227-1238`). The
parameter count is the APD/IPD record count, grown by `bind_parameter` to the
application's 1-based `ParameterNumber` (`sdk/src/odbc/descriptor.rs:1469-1476`;
the bind writes both descriptors at `sdk/src/odbc/ffi/statement.rs:1785-1801`).
So the host can hold one 1 MiB buffer per bound data-at-execution parameter
before the 64 MiB total rejects the request.

**Release edges (every one).** The final `SQLParamData` takes the state out of
the slot before building the request (`sdk/src/odbc/ffi/statement.rs:1193-1201`),
and `finish_data_at_execution` owns it by value, so the buffers drop on both the
build-error return (`:1230-1238`) and the execution return (`:1239-1258`).
`reset_execution` clears the state (`sdk/src/odbc/handles/statement.rs:741-747`
→ `:769-771`), and the statement's last `Arc` drop frees whatever remains.

**Proof status.** `code-path` — a high-water mark, not a leak; the mechanism is
the deferred total check, stated without a measured byte count.

**Problem.** The documented 64 MiB request cap is applied only after all
data-at-execution chunks have accumulated in `assembled`.

**Smallest fix (one PR).** Track a running total of assembled bytes in
`DataAtExecutionState` and have the `SQLPutData` path reject a chunk that would
exceed `MAX_MESSAGE_SIZE`, with the same `22001`/invalid-length state the final
build already returns. No wire or behavior change for a legal request.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-26) — `SQLPutData`
rejects a chunk past `MAX_PARAMETER_BYTES` and a running total past
`MAX_MESSAGE_SIZE` before `append_chunk`
(`sdk/src/odbc/ffi/statement/exec.rs:2053-2076`; counters
`sdk/src/odbc/handles/statement.rs:494-514`; PR #711).

### MEM002 — low — M-RESULT — `code-path`

**Evidence (allocation edge).** The rowset size is not validated against any
host cap, and the fetch path allocates a status array proportional to it.
`SQL_ATTR_ROW_ARRAY_SIZE` accepts any value ≥ 1
(`sdk/src/odbc/attributes.rs:152-163`) and `SQL_DESC_ARRAY_SIZE` accepts any
`SQLLEN` at all (`sdk/src/odbc/descriptor.rs:1866-1876`). The fetch paths read it
back as `usize::try_from(ard.array_size())` (`sdk/src/odbc/ffi/statement.rs:2856`,
`:3380`), loop until the rowset fills or the result ends (`:2909`, page-fetch
loop `:2955-2971`; extended fetch `:3469-3606`), and then `rowset_statuses`
builds a `Vec<SQLUSMALLINT>` and calls `statuses.resize(rowset_size,
SQL_ROW_NOROW)` (`sdk/src/odbc/result_set.rs:1364-1379`, resize at `:1378`)
before copying it into the caller's `SQL_ATTR_ROW_STATUS_PTR` array
(`sdk/src/odbc/ffi/statement.rs:3094-3105`, `:3682-3691`). `outcomes` itself is
grown correctly (`Vec::with_capacity(rowset_size.min(64))`, `:2886`, `:3469`), so
the unbounded term is the status array, not the row outcome list. The host
allocation is proportional to an unvalidated application value, and a value
whose `2 × N` exceeds available memory reaches an allocation whose failure is a
process abort (`Vec::resize`), not an ODBC error.

**Release/skip edges.** `outcomes` and `statuses` are call-local and drop on
every return, including `?`-early-return and unwinding; the `SQL_NO_DATA` path
returns before any status allocation (`sdk/src/odbc/ffi/statement.rs:3066-3075`),
and the status array is built only when `status_pointer != 0` (`:3094`). The
state retained on the statement is only `previous_rowset_size: usize`
(`sdk/src/odbc/result_set.rs:328,402-409`), not a buffer.

**Proof status.** `code-path` — the allocation edge and the release edges are
read from control flow; no byte count is asserted.

**Problem.** One application attribute drives a host allocation that can abort
the process rather than return an ODBC error.

**Smallest fix (one PR).** Validate the rowset size in `set_row_array_size` and
in the `SQL_DESC_ARRAY_SIZE` descriptor write against one documented host cap
(reject above it with `HY024`, which the reference permits for an unsupported
size), or write the trailing `SQL_ROW_NOROW` entries directly into the caller's
array instead of resizing a temporary. Either is a single-file change.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-26) —
`MAX_ROW_ARRAY_SIZE = 65_535` (`sdk/src/odbc/attributes.rs:174`) rejects a
larger rowset/paramset size (`:191-196,279-289`) and `SQL_DESC_ARRAY_SIZE`
rejects above it (`sdk/src/odbc/descriptor/mod.rs:1508-1510`); test
`attributes.rs:1890`.

### MEM003 — low — M-HANDLE — `code-path`

**Evidence (allocation edge).** A descriptor's record list grows to the highest
record index an application names, with no host cap beyond the ABI argument
width. `bind_column` pushes default records up to `ColumnNumber`
(`sdk/src/odbc/descriptor.rs:1256-1263`), `bind_parameter` does the same for
`ParameterNumber` (`:1469-1476`), `set_field` indexes `rec_number - 1` (`:1827`)
and the record writers call `grow_records` (`:1915-2005`, `:2147-2151`). A single
pre-execute `SQLBindCol` at a high column number allocates the whole list,
because the column check is deferred until a result exists
(`sdk/src/odbc/ffi/statement.rs:2166-2171`, bind at `:2189-2197`); a
`SQLBindParameter` grows **both** the APD and the IPD (`:1785-1801`). The bound
is the ODBC argument type, not a host policy: `ColumnNumber`/`ParameterNumber`
are `SQLUSMALLINT` (up to 65535 records) and `SQLSetDescField`'s `RecNumber` is
`SQLSMALLINT` (`:8568` passes `i32::from(rec_number)`). The header
`SQL_DESC_COUNT` write is already capped at `SQLSMALLINT::MAX`
(`sdk/src/odbc/descriptor.rs:1859-1863`); the record-index growth paths are not
capped at that same value.

**Release edges.** `unbind_record` clears a record and trims every trailing
record without application state (`sdk/src/odbc/descriptor.rs:2129-2141`),
`clear_records` empties the list (`:1228-1230`), `materialize` replaces it
(`:1238-1249`), statement free removes the statement and its four implicit
descriptor tokens (`sdk/src/odbc/handles/registry.rs:239-255`), and descriptor
free removes an explicit descriptor and reverts its associations
(`registry.rs:256-287`). Nothing is retained after the owning handle is freed.

**Proof status.** `code-path` — the growth edge and every free edge are cited;
the bound is the ABI width, not a byte count.

**Problem.** A single bind call amplifies to a list sized by an unvalidated
application index.

**Smallest fix (one PR).** Cap the record index in `bind_column` and
`bind_parameter` at the same `SQLSMALLINT::MAX` value `SQL_DESC_COUNT` already
enforces, returning `HY090`/`07009` above it. One file, no wire change.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-26) — `bind_column`
and `bind_parameter` reject an index above `SQLSMALLINT::MAX` before growing
(`sdk/src/odbc/descriptor/mod.rs:713-715,966-968`; tests `:3198,3280`). The
residual `set_field`/`set_desc_rec` growth is bounded by the ABI
`SQLSMALLINT` (`sdk/src/odbc/ffi/statement/descriptor.rs:1188,893`).

### MEM004 — low — M-HANDLE — `code-path`

**Evidence (retention edge).** The device-code prompt thread is neither joined
nor closed on every path. `Presenter::present` spawns a `flex-odbc-device-code`
thread that blocks in `MessageBoxW` and stores its `JoinHandle`
(`sdk/src/platform.rs:1669-1694`, spawn at `:1677-1692`, store at `:1689-1692`).
`dismiss` takes the handle, posts `WM_CLOSE` to the thread's windows
(`:1697-1714`, `:1717-1725`), and **drops the handle without joining** — the
thread detaches (`:1703` destructures `(thread_id, _handle)`). There is no `Drop
for Presenter` (grep of `impl Drop for` over `sdk/src` finds none for it). The
flow calls `present` then `dismiss` (`sdk/src/oauth/device.rs:217`, `:244`), but
an unwind or early return between those two lines drops the
`SystemDeviceCodePresenter` (`sdk/src/oauth/device.rs:95-126`) and with it the
handle, leaving the message box open and the thread alive until the user
dismisses it. A second `present` on the same presenter would overwrite the
stored handle without closing the first box (`platform.rs:1689-1692`).

**Release edges.** `dismiss` is the only close path and is not reachable from
`Drop`; the thread itself exits only after `MessageBoxW` returns. The retained
state is the thread stack and the two prompt `Vec<u16>` buffers
(`platform.rs:1670-1671`), both bounded by the prompt text.

**Proof status.** `code-path` — the spawn/store edge, the missing join, and the
absent `Drop` are read from code.

**Problem.** A UI thread and its message box can outlive the connect on an
unwinding or early-return path.

**Smallest fix (one PR).** Add `impl Drop for Presenter` that calls `dismiss`,
so every path including unwinding posts `WM_CLOSE` and the thread can exit. One
file, no behavior change on the normal path.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-26) — `impl Drop for
Presenter` calls `dismiss` (`sdk/src/platform/windows.rs:856-860`); the thread
is module-pinned (`:774`).

### MEM005 — low — M-STATIC — `code-path`

**Evidence (allocation edge).** The DPAPI token-store load reads an entry file
whole with no byte cap. `DpapiTokenStore::load` calls `std::fs::read(&path)`
(`sdk/src/platform.rs:63-82`, read at `:67`) and then decrypts the whole buffer
into a `Plaintext` (`:68-74`). The cache is bounded by **entry count and age**
(`MAX_ENTRIES = 64`, `MAX_AGE_SECONDS = 30 days`,
`sdk/src/oauth/protected_store.rs:30,33`; eviction `sdk/src/oauth/cache.rs:422`;
prune `sdk/src/platform.rs:336-374`), but a single entry's size is not. The
payload parser is bounds-checked **after** the read — `parse` uses a checked
`Cursor` and rejects a field length past the remaining bytes
(`protected_store.rs:162-205`, `:218-224`) — so a corrupt or oversized file at
the cache path is fully resident before it is rejected.

**Release edges.** On a decrypt or parse failure the file is deleted and the
buffer drops (`sdk/src/platform.rs:68-81`); the decrypted `Plaintext` zeroizes
and drops (`protected_store.rs:81`, security ledger). Nothing is retained after
`load` returns.

**Proof status.** `code-path` — the read edge, the post-read parse bound, and
the failure-path release are cited.

**Problem.** A single oversized or corrupt token-store entry is read whole
before the parser rejects it.

**Smallest fix (one PR).** Check `std::fs::metadata(&path)?.len()` against a
documented cap (for example 64 KiB, far above a real token entry) before
`std::fs::read`; on excess, delete the file and return `None`, matching the
existing corruption path. One file.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-26) —
`std::fs::metadata(&path).ok()?.len()` is checked against `MAX_ENTRY_BYTES`
before `std::fs::read` (`sdk/src/platform/token_store.rs:56-60,65`); test
`:725-751`.

### MEM006 — low — M-HANDLE — `code-path`

**Evidence (allocation/retention edge).** `Connection.pre_connect_attributes:
Mutex<Vec<(SQLINTEGER, set_attribute_request::Value)>>`
(`sdk/src/odbc/handles/connection.rs:72`); `record_pre_connect_attribute`
pushes without dedup or cap (`:165-173`). Every successful forwarded
`SQLSetConnectAttr` while `!dbc.is_connected()` records one entry
(`sdk/src/odbc/ffi/connection.rs:1767-1769`), including a text value up to
`MAX_STRING_BYTES` (1 MiB). `replay_pre_connect_attributes` iterates a clone
(`sdk/src/odbc/connect.rs:1064,1110-1116`) and does not clear the record; the
only clear is `Connection::release` (`connection.rs:398`). The test
`connect.rs:3738-3774` never connects, so it confirms only that
`SQLFreeHandle(DBC)` clears the record; no test covers post-connect retention.

**Release edges.** Cleared on `SQLFreeHandle(DBC)` via `release`
(`connection.rs:398`); dropped with the connection `Arc` on registry free.
Not cleared on connect, disconnect, or reconnect.

**Proof status.** `code-path` — the push edge, the missing clear on connect,
and the free edge are read from control flow; no byte count asserted.

**Problem.** Repeated pre-connect sets accumulate duplicate entries and the
whole record is retained for the connection lifetime after connect.

**Smallest fix (one PR).** Clear the record after a successful replay in
`connect.rs` (or dedup by attribute in `record_pre_connect_attribute`). One
file, no wire change.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-28) —
`record_pre_connect_attribute` deduplicates by attribute id: a repeated set
replaces the recorded value in place and keeps the entry's first-set position,
and a first-time attribute appends (`sdk/src/odbc/handles/connection.rs:256-271`);
replay still sends one frame per recorded entry and the record is not cleared on
connect (`sdk/src/odbc/connect.rs:1112-1118`); unit tests
`sdk/src/odbc/handles/connection.rs:992-1029`, `sdk/src/odbc/connect.rs:3538-3715`;
fixture `test-harness/tests/preconnect_attr_cap.rs` (3 tests).

### MEM007 — low — M-TRANSPORT — `code-path`

**Evidence (allocation/retention edge).** `Sidecar.deferred:
Mutex<VecDeque<DeferredNotice>>` (`sdk/src/sidecar.rs:226`). `notify` pushes a
`DeferredNotice` (a `Request` plus a boxed reporter) whenever the single data
slot is busy (`:556-566`); there is no cap or drop policy. `flush_deferred`
pops and writes in order, dropping the notice and invoking its reporter on a
write error (`:579-597`); a failed flush drops the current notice and returns,
leaving the rest queued. `Drop for Sidecar` drops the deque (`:1122-1126`).

**Release edges.** Flushed on the next slot acquisition (`:569`), dropped on
sidecar shutdown/drop (`:1122-1126`). A failed flush drops the notice.

**Proof status.** `code-path` — the push edge, the flush/drop edges, and the
absence of a cap are read from control flow.

**Problem.** Teardowns racing one long query queue without bound; each entry
holds a request body and a boxed closure.

**Smallest fix (one PR).** Cap the deque (for example drop the oldest or
coalesce per connection/statement) and report the dropped notice. One file.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-30) —
`MAX_DEFERRED_NOTICES = 64` (`sdk/src/sidecar.rs:263`); a busy-slot notice at
cap pops the oldest, pushes the new one, releases the `deferred` mutex, and
reports the dropped notice as `IpcError::Protocol` naming the cap
(`sdk/src/sidecar.rs:661-692`); unit tests `deferred_queue_cap_drops_oldest_and_reports_it`
(`:2810-2909`) and `dropped_deferred_notice_records_08s01_on_the_environment`
(`:2914-2964`); fixture `test-harness/tests/deferred_queue_cap.rs` (2 tests).

### MEM008 — low — M-HANDLE — `code-path`

**Evidence (lifetime edge).** `start_worker` spawns a `flex-odbc-async` thread
and drops the `JoinHandle` (`sdk/src/odbc/async_exec.rs:107-124`); the worker
holds `Arc<Statement>` (`:107`) and calls `finish_async` (`:123`). No
`pin_module` call exists in `async_exec.rs`; the module is pinned only for
Transport (`sdk/src/ipc/grpc.rs:185`), Launcher
(`sdk/src/launcher.rs:720,1245`), and Presenter
(`sdk/src/platform/windows.rs:774`). The worker is not joined on
`SQLFreeHandle(ENV)`, `SQLDisconnect`, or statement free.

**Release edges.** The worker ends when its body returns, bounded by the
request deadline/backstop; the `Arc<Statement>` (and through it the
connection/environment) drops then. No join or pin on any free path.

**Proof status.** `code-path` — the spawn edge, the dropped handle, and the
missing pin are read from code.

**Problem.** An in-flight async operation keeps the statement (and its
buffered page) alive after the handle is freed, and the detached thread can
outlive a module unload because it is not pinned.

**Smallest fix (one PR).** Pin the module before spawning the worker (add a
`PinSite` variant and call `platform::pin_module`), matching the other
long-lived threads. One file plus the `PinSite` enum.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-28) —
`start_worker` calls `pin_module(PinSite::AsyncWorker)` after `begin_async`
succeeds and before spawning the `flex-odbc-async` thread, clearing the
in-flight state and reporting the existing spawn-failure diagnostic when the
pin fails (`sdk/src/odbc/async_exec.rs:107-116`); the variant is
`sdk/src/platform/windows.rs:112-117`; unit tests
`sdk/src/odbc/async_exec.rs:276-315` (`start_worker_pins_the_module_before_spawning`,
`start_worker_keeps_the_in_flight_gate_before_pinning`); fixture
`test-harness/tests/async_worker_pin.rs` (2 tests).

### MEM009 — low — M-STATIC — `code-path`

**Evidence (allocation edge).** `read_material` calls `std::fs::read(path)`
with no size check (`sdk/src/transport.rs:622-629`). Callers: token file
(`:541-542`), PEM certs (`:631-651`), PEM key (`:653-666`). The token file is
read whole and only its first line is used (`:711-725`); the PEM parsers run
after the whole file is resident.

**Release edges.** The `Zeroizing<Vec<u8>>`/`Secret` buffers drop on every
error and success return; nothing is retained after the plan is built.

**Proof status.** `code-path` — the read edge and the callers are cited; no
byte count asserted.

**Problem.** A corrupt or oversized token/PEM file is read whole before the
parser rejects it, the same class as MEM005 at a different site.

**Smallest fix (one PR).** Check `std::fs::metadata(path)?.len()` against a
documented cap (for example 64 KiB for the token file, 1 MiB for PEM) before
`read_material` reads; on excess return the existing config error. One file.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-28) —
`read_material_capped` checks `std::fs::metadata(path)?.len()` against the
per-material cap (token 64 KiB, PEM cert/key 1 MiB) with a strict `>` before
`std::fs::read` (`sdk/src/transport.rs:623-651`), returning
`ConfigError::UnreadableMaterial` on excess; token caller `:736`; unit tests
`sdk/src/transport.rs:1316-1472`; fixture
`test-harness/tests/read_material_cap.rs` (6 tests).

### MEM010 — medium — M-RESULT — `code-path`

**Provenance.** Grok review reconciliation (2026-12-27), Grok M4 ("One fetch
can keep up to 262,140 diagnostic records on a statement"). Not present in the
2026-12-26 audit deliverable.

**Evidence (allocation/retention edge).** `MAX_FETCH_RECORDS =
MAX_ROW_ARRAY_SIZE * 4` = 262,140 (`sdk/src/odbc/diag.rs:22`);
`fetch_record_cap` clamps `rowset_size * (2 * bound_columns + 2)` to
`MAX_RECORDS..=MAX_FETCH_RECORDS` (`:26-30`). `SQLFetch`/`SQLFetchScroll`/
`SQLExtendedFetch` raise the statement sink cap to that value before the fetch
(`sdk/src/odbc/ffi/statement/fetch.rs:2141-2145`). `DiagSink::clear` resets
the cap to `MAX_RECORDS = 16` and drops records only at the start of the next
non-diagnostic statement call (`sdk/src/odbc/diag.rs:537-548`;
`sdk/src/odbc/ffi/statement/mod.rs:211-214`). Each message is capped at 4 KiB
(test `oversized_message_is_truncated_to_4_kib`, `diag.rs:1403`).

**Release edges.** Records drop on the next statement call's `clear`, on
statement free, and with the statement `Arc`; they are retained between the
fetch return and the next call.

**Proof status.** `code-path` — the cap raise, the retention window, and the
clear edge are read from control flow; no byte count asserted.

**Problem.** A 65,535-row rowset with a warning or error per row can retain up
to 262,140 diagnostic records on one statement until the next call.

**Smallest fix (one PR).** Lower `MAX_FETCH_RECORDS` to a fixed cap (for
example 1,024) and keep per-row status in the row status array, or reset the
cap and drop records when the fetch returns. One file plus the fetch call.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-29) —
`MAX_FETCH_RECORDS` is the fixed constant `1_024`
(`sdk/src/odbc/diag.rs:22`), `fetch_record_cap` still clamps
`rowset_size * (2 * bound_columns + 2)` to `16..=1_024` (`:26-30`), and the
fetch path still calls `set_record_cap(fetch_record_cap(...))` with the
unchanged eviction rule and row-status array; unit tests
`sdk/src/odbc/diag.rs` `fetch_record_cap_clamps_to_16_and_1024` and
`fetch_cap_sink_retains_1024_and_evicts_by_rule`; fixture
`test-harness/tests/fetch_diag_cap.rs` (4 tests).

### MEM011 — low — M-RESULT — `code-path`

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

**Scope.** One reviewable PR. **Status:** fixed (2026-12-28) —
`Cursor::release_consumed_page` clears `page.rows` and shrinks its capacity to
0 while keeping `page.has_more`, the page's position metadata, the current
row, the delivered count, and partial `SQLGetData` read state
(`sdk/src/odbc/result_set.rs:705-713`); `fetch_forward_only` calls it after
`needs_page` returns `Some(start)` and before `request_forward_page`
(`sdk/src/odbc/ffi/statement/fetch.rs:1525-1546`); unit tests
`sdk/src/odbc/result_set.rs:2987-3032`,
`sdk/src/odbc/ffi/statement/mod.rs:1745-1984`,
`sdk/src/odbc/ffi/statement/mod.rs:1989-2055`; fixture
`test-harness/tests/forward_page_release.rs` (4 tests).

### MEM012 — low — M-RESULT — `code-path`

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

**Scope.** One reviewable PR. **Status:** fixed (2026-12-28) —
`Cursor::take_positioned_row` clones the page row at most once and shares it
between the returned `Arc<Row>` and `current`
(`sdk/src/odbc/result_set.rs:677-696`); `Cursor::current` and
`RowsetStep::Row` carry the shared row, and `fetch.rs` installs the first row
through `install_rowset_current_shared` without another clone; unit tests
`sdk/src/odbc/result_set.rs:4772-4967`
(`positioning_a_page_row_clones_the_row_at_most_once` plus six
behavior-preservation tests); fixture
`test-harness/tests/positioned_row_clone.rs` (6 tests).

### MEM013 — low — M-TRANSPORT — `code-path`

**Provenance.** Grok review reconciliation (2026-12-27), Grok Minor 4 ("The
server accept loop keeps finished connection tasks").

**Evidence (retention edge).** `Server::serve` creates `let mut tasks =
JoinSet::new()` (`crates/flex-odbc-server/src/server.rs:127`), spawns each
connection into it (`:145`), and calls `join_next` only after the accept loop
ends (`:162`). Tokio's `JoinSet` keeps a finished task until it is joined, so
each closed connection leaves an entry until shutdown.

**Release edges.** Entries drop when `join_next` drains the set at shutdown.

**Proof status.** `code-path` — the spawn and single join site are read from
code.

**Problem.** A long-running server retains one small task entry per closed
connection until it stops.

**Smallest fix (one PR).** Reap finished tasks in the accept loop with a
non-blocking `try_join_next` or a periodic `join_next`. One file.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-28) — the accept
loop reaps finished connection tasks with `reap_finished_tasks`
(`try_join_next`, `crates/flex-odbc-server/src/server.rs:131,179-181`) and a
`join_next` select arm (`:134`) before the post-loop drain (`:163-164`); tests
`crates/flex-odbc-server/src/tests.rs:992,1029`.

### MEM014 — low — M-TRANSPORT — `code-path`

**Provenance.** Grok review reconciliation (2026-12-27), Grok Minor 5
("Connections before auth are not capped by `max_connections`"). Residual of
MEM025 (fixed).

**Evidence (allocation edge).** The accept loop spawns a task for every TCP
connection (`crates/flex-odbc-server/src/server.rs:133-151`) and creates a
lazy `SessionSlot` (`:144`). `max_connections` is checked only when the first
authorized call creates the session
(`crates/flex-odbc-server/src/session.rs:141-159`, `:244-245`); `authorize`
runs after tonic decodes the request body
(`crates/flex-odbc-server/src/service.rs:255`; decode limit
`server.rs:209-211`). Unauthenticated connections are closed by the idle
timeout (default 300 s, `config.rs:19`); stream (16) and per-connection
concurrency (8) limits bound each connection (`config.rs:26,29`).

**Release edges.** The connection task ends on idle timeout, shutdown, or
channel close; the lazy slot holds no session until auth.

**Proof status.** `code-path` — the accept/spawn path, the cap site, and the
auth-after-decode order are read from code.

**Problem.** A flood of pre-auth TCP connections can hold tasks and decoded
request bodies for up to the idle timeout without counting against
`max_connections`.

**Smallest fix (one PR).** Cap concurrent accepted connections (or pre-auth
tasks) at the listener, or check the cap before spawning. One file.

**Scope.** One reviewable PR. **Status:** fixed (2026-12-28) — the accept loop
reserves a listener-wide pre-auth slot with cap `max_connections` before
spawning (`crates/flex-odbc-server/src/server.rs:146`) and drops the accepted
stream over the cap; the slot is released once on the first authorized call at
`ensure_session` or on close (`crates/flex-odbc-server/src/session.rs:280,478,484-490`,
launcher cap `:146-168`); tests
`crates/flex-odbc-server/src/tests.rs:2588,2618,2651,2671`.

## Needs measurement

None. Every candidate the map left open settled to a code-path release edge or a
documented bound; no finding rests on residency, growth rate, peak bytes, queue
depth, or a race, so none is a measurement task. The 2026-12-26 run added no
measurement entry either: MEM006–MEM009 are control-flow/ownership mechanisms with
cited allocation and release edges. The 2026-12-27 Grok reconciliation added
MEM010–MEM014, also `code-path`; the remaining borrowed-view / UTF-16 cache work is
still the Measurement gap item under the 2026-12-16 Grok intake. The absence of
allocator/soak instrumentation is recorded under "Accepted by design /
instrumentation gap" below, not as a finding.

## Disputed — human decision required

None. Every candidate settled from code; the stage-3 counter-round produced no
dispute. The 2026-12-27 Grok reconciliation produced no dispute; the MEM024
status difference is a scope difference (safe subset fixed, residual in the
Measurement gap), not a dispute.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

None.

## Accepted by design (not findings)

Deliberate choices and candidates that a rule makes safe, recorded so a later
run does not re-chase them.

- **Pending waiter on a panic between `Session::register` and the write** (map
  open question 1). `request_as` registers the waiter, re-checks `is_dead`, then
  enqueues under the writer lock (`sdk/src/sidecar.rs:255-276`). `write_after`
  takes a poison-recovering lock and calls `mpsc::Sender::send`, which returns
  `Err` and never panics (`sdk/src/sidecar.rs:880-885`,
  `sdk/src/odbc/handles/mod.rs:43-47`). If one occurred, the entry is cleared by
  the reply (`sdk/src/session.rs:356-360`), by `dispatch_failure` (`:368-376`),
  or by `wake_waiters`/`clear_in_flight` on transport stop (`:382-403`,
  `sdk/src/sidecar.rs:902-912`). The same reasoning covers the cancel path
  (`sdk/src/sidecar.rs:484-503`).
- **Unbounded transport request/results channels** (map open question 5,
  `sdk/src/ipc/grpc.rs:96-97`). The channels are unbounded *mechanisms*, but
  every request except cancel takes the one data slot inside `request_as`
  (`sdk/src/sidecar.rs:244`), including teardown `notify`
  (`sdk/src/odbc/handles/env.rs:441-454`) and reconnect (`env.rs:465-481`).
  Cancel is bounded to one outstanding by `try_cancel_slot`
  (`sdk/src/sidecar.rs:459-462`) and writes through `TransportRuntime::write`
  (`:490`). The writer and reader drain FIFO (`:945-987`); `GrpcAbort::close`
  cancels in-flight tokens, queues one `Closed` sentinel, and shuts the runtime
  down (`sdk/src/ipc/grpc.rs:355-375`). A timed-out request is abandoned and its
  RPC cancelled (`sdk/src/sidecar.rs:280-295`).
- **No `Drop` for `Connection`/`Statement`/`Descriptor`** (map open question 6).
  The registry is the sole long-lived `Arc` owner
  (`sdk/src/odbc/handles/registry.rs:19-25,212-287`); `get_*` clones and the
  channel `Active` guard (`sdk/src/odbc/handles/channel.rs:37-46`) are
  call-scoped, and every free path removes the entry and drops the `Arc`
  (`registry.rs:151-188,203-287`). `Active`'s `Drop` decrements the in-flight
  counter even on unwinding (`channel.rs:42-46,204-209`). No path clones an
  `Arc<Statement|Connection|Descriptor>` into a long-lived task (grep).
- **Test-seam statics compiled into production** (map open question 7). Each
  `SCRIPTED_*` seam has a symmetric install/`take_*` pair and holds `None` in
  production: `sdk/src/oauth/browser.rs:277-295`,
  `sdk/src/oauth/device.rs:604-646`, `sdk/src/oauth/scheme.rs:338`,
  `sdk/src/oauth/http.rs:941`, `sdk/src/oauth/discovery.rs:467`,
  `sdk/src/odbc/auth.rs:2024`, `sdk/src/setup_engine/engine.rs:214-229`. They are
  Rust `pub fn` seams, not `#[unsafe(no_mangle)] extern "system"` exports, so the
  C ABI cannot install one. The injected trust-root bundle is capped at 1 MiB
  before the read and cleared by `clear`/the guard
  (`sdk/src/ipc/trust_roots.rs:53,90-104,141-145`; the export is feature-gated,
  `sdk/src/odbc/ffi/test_trust.rs:1-40`).
- **`SQLDisconnect` server-side statement release** (map open question 8). The
  host frees the memory: `free_statements` drains the statement set and removes
  the statement plus its four implicit descriptor tokens, and `free_descriptors`
  drains the explicit set (`sdk/src/odbc/handles/registry.rs:151-188`), called
  after the notification-only `disconnect` notice in every disconnect arm
  (`sdk/src/odbc/ffi/connection.rs`). The notice is deferred behind a busy data
  slot, and a failed notice is recorded as `08S01` on the environment; the
  sidecar's release obligation is documented in `docs/sidecar-guide.md`.
- **Idle-close skips `free_env`** (map item 11). Intentional: an idle-closed
  channel has no server session (`sdk/src/odbc/handles/env.rs:524-527`,
  `channel.rs:232-243`).
- **One page per cursor.** `ResultSet` retains one `Page` of at most
  `PAGE_SIZE = 500` rows (`sdk/src/odbc/mod.rs:329`), replaced on the next page
  (`sdk/src/odbc/result_set.rs:550-556`) and dropped on result replacement,
  cursor close, and statement free (`sdk/src/odbc/ffi/statement.rs:198-232`,
  `:1509`, `:160`; `sdk/src/odbc/handles/statement.rs:904,918`). The page's
  total size is bounded by the 64 MiB gRPC decode limit
  (`sdk/src/ipc/grpc.rs:45,92-94`), which also bounds a sidecar that ignores
  `max_rows`; `validate_static_page` checks row/first-row/has_more consistency,
  not a row count (`result_set.rs:575-611`). A finished cursor (`Cursor::finish`
  at `SQL_NO_DATA`, the row limit, or the page end with `has_more = false`)
  releases the page rows and `read_state` (including the encoded cell) while
  keeping the exhausted flag, counters, and page metadata, so a fetch after the
  end stays `SQL_NO_DATA` (`result_set.rs`). A failed `free_cursor` retains the
  page only when the transport applied the error's fate; a fatal failure drops
  it (`sdk/src/odbc/ffi/statement.rs`).
- **Diagnostics ring.** 16 records (`sdk/src/odbc/diag.rs:14`), replaced by `set`
  per operation; messages are host-formatted or one server message per reply, so
  the retained size is bounded by the reply cap. A fetch raises the cap to
  `fetch_record_cap` (MEM010).
- **Setup provider threads.** On the no-job failure path the writer/reader
  detach after the child is reaped (`sdk/src/setup_engine/provider.rs:438-456`);
  they exit once the pipes close, and the response is capped at 1 MiB with a 30 s
  timeout (`:26,28`). The success path joins both (`:393-397`).
- **WinHTTP response body.** `MAX_BODY = 1 MiB` is checked on every read
  (`sdk/src/platform/winhttp.rs:36-37,400-426`).
- **Module path buffer.** The `GetModuleFileNameW` retry is capped at 32,768
  units (`sdk/src/platform.rs:1254-1257`).
- **OAuth callback request.** `MAX_REQUEST_BYTES = 16 KiB`
  (`sdk/src/oauth/interactive.rs:29,320`); the callback server thread is joined
  by `Server::drop` (`sdk/src/platform/oauth_pipe.rs:160-169`).
- **Raw-pointer handoff: none.** No `into_raw`/`from_raw` reconstruction,
  `ManuallyDrop`, `mem::forget`, `Box::leak`, or `Vec::from_raw_parts` in
  `sdk/src` (grep). The only raw reads are borrowing `slice::from_raw_parts`
  copies (`sdk/src/odbc/ffi/strings.rs:37,49,87,99`,
  `sdk/src/odbc/convert/parameter.rs:934,961,1014,1041`,
  `sdk/src/odbc/ffi/statement.rs:1383,1402`, `sdk/src/platform.rs:199,282,292,1192`,
  `sdk/src/ipc/trust_roots.rs:102`). Win32 allocations are paired:
  `LocalFree(argv)` after `CommandLineToArgvW` on every return
  (`sdk/src/platform.rs:1174-1201`, null early return at `:1175-1177`), and
  `LocalFree` of the DPAPI output (`sdk/src/platform.rs:202,297,299`).
- **Instrumentation gap (recorded, not a finding).** `live_handles()` exists
  (`sdk/src/odbc/handles/registry.rs:294-296`) but has no caller; there is no
  allocator override, `dhat`, `GetProcessMemoryInfo`/working-set read, soak test,
  or thread-count assertion anywhere in the repo. Closing this means adding a
  test, which this audit does not propose; the code-path findings above stand
  without it. Grok Minor 9 / progress 3.5 records the same gap.

### 2026-12-26 additions

- **`Environment.sessions`** (`sdk/src/odbc/handles/env.rs:338-371`) is keyed by
  resolved driver key and bounded by the installed driver keys (Grok Minor 6).
- **`launcher::REGISTRY`** (`sdk/src/launcher.rs:35-40`) is keyed by driver key
  only; entries are process-lifetime and the idle thread holds `Weak<Entry>`.
- **`TokenCache`/`DiscoveryCache`** 64 entries; **`DiagSink`** 16 records
  default, a fetch raises the cap to `fetch_record_cap` (up to 262,140 records,
  MEM010); **`handles::REGISTRY`** bounded by live handles;
  **`Session.pending`** bounded by concurrent callers; `ipc/grpc.rs` `in_flight`
  removed by `CallGuard`.
- **`Cursor.deleted_rows`/`updated_rows`** bounded by snapshot rows;
  **`ReadState.encoded`** bounded by the column value and `SQL_ATTR_MAX_LENGTH`;
  **`fetch_scratch`** bounded by `MAX_ROW_ARRAY_SIZE`; **`Page`** bounded by the
  64 MiB decode limit.
- **`StreamedState`** cleared on cancel/free/close/finish; **`array_batch`**
  cleared on `reset_execution`; **`describe_param_cache`** bounded by parameter
  number.
- **`trace` notes** bounded by input caps and released by `CallContextGuard`
  (`sdk/src/odbc/ffi/trace.rs:70-76,115`); **`StderrCapture::finish`** detaches
  only after the 2 s drain timeout (`sdk/src/launcher.rs:564-581`).
- **`set_field`/`set_desc_rec` record growth** bounded by the ABI `SQLSMALLINT`
  (`sdk/src/odbc/ffi/statement/descriptor.rs:1188,893`).
- **`TransportRuntime::join`** unblocks because `GrpcSender::send` is
  non-blocking and `close` cancels in-flight tokens and queues `Closed`
  (`sdk/src/ipc/grpc.rs:539-563,620-633`).
- **WinHTTP watchdog** joined by its scope (`sdk/src/platform/winhttp.rs:188-193`);
  setup provider threads accepted by design in the prior ledger; OAuth
  interactive thread joined; device presenter pinned and dropped (MEM004 fixed).
- **`read_setup_schema_file`/`read_bounded`** are capped
  (`sdk/src/config.rs:1153-1160`, `sdk/src/setup_engine/engine.rs:1086-1099`).

### Cross-references owned by other ledgers

- **Bearer-token `AsciiMetadataValue` copy** (map open question 4,
  `sdk/src/ipc/grpc.rs:245-252`) — **Owned by security SEC003**; the memory audit
  adds no release-path or bound proof, so no `MEM` ID is minted.
- **Secret copies into protobuf `String`s** (Grok Minor 8,
  `sdk/src/odbc/auth/material.rs:145-164`) — **Owned by the security ledger**;
  the memory audit excludes secret zeroization, so no `MEM` ID is minted.
- **Notification-only teardown timeout** — **Owned by architecture ARC001** (fixed,
  PR #307).
- **Token/discovery cache caps** — **Owned by architecture ARC008** (fixed, PR #403);
  the 64-entry/300 s and 64-entry/30-day bounds are re-verified at
  `sdk/src/oauth/cache.rs:422`, `sdk/src/oauth/discovery.rs:23,26,223`,
  `sdk/src/oauth/protected_store.rs:30,33`.
- **Aggregate parameter request cap** — **Owned by architecture ARC013** (fixed,
  `sdk/src/odbc/convert/parameter.rs:595-606`). MEM001 does **not** duplicate ARC013:
  ARC013 proves the cap exists at request build; MEM001 proves the cap is applied only
  after the data-at-execution chunks have accumulated.
- **Test-seam / dead-code shape** — the unconditional `SCRIPTED_*` statics are
  the architecture ledger's dead-code concern (ARC009, ARC022), not a memory concern.

## Suggested order

Ranked by leak and growth impact at 2026-12-26. MEM001–MEM005 are fixed and drop out
of the order.

1. **MEM016 / MEM018** (medium-high, fixed 2026-12-28, task MEM016) — fire-and-forget `free_stmt`,
   `disconnect`, and `free_connect` leak a server cursor or a whole server
   connection until the channel closes; the orphan-list/resend fix is the
   largest leak in the ledger.
2. **MEM015** (medium, fixed 2026-12-29, task MEM015) — `release_cursor`'s `Err`
   arm drops a buffered page (≤64 MiB) after a fatal transport failure; one
   arm, one file.
3. **MEM017** (low, fixed 2026-12-30, task MEM017) — document the
   disconnect-frees-statements contract and add a conformance case.
4. **MEM007** — the only unbounded host queue in the ledger; a cap and drop policy
   is one file.
5. **MEM006** — pre-connect attribute retention grows per set and survives connect;
   clearing after replay is one line.
6. **MEM008** — a detached async worker holds `Arc<Statement>` and is not
   module-pinned; one `PinSite` variant.
7. **MEM009** — a metadata size check before `read_material`; lowest impact because
   the files are operator-configured TLS/token material.
8. **MEM010** (medium, fixed 2026-12-29, task MEM010) — lower the fetch diagnostic
   record cap; one file.
9. **MEM011** — clear consumed rows before a forward-only page request; one file.
10. **MEM012** — remove the double clone in `take_positioned_row`; one file.
11. **MEM013** — reap finished connection tasks in the server accept loop; one
    file.
12. **MEM014** — cap pre-auth connections at the listener; one file.

## Grok review intake (2026-12-16)

**Provenance.** Third-party (Grok) memory/lifetime review at
`target/grok-reviews/03-memory-review.md`, written against `main` `9c9444dd`.
Every claim below was re-verified on `de3260f6`, the tree this intake was
reconciled on. Three independent verifier reports —
`target/grok-reviews/verified/03-a.md` (1.1–1.3, 2.1–2.3), `03-b.md`
(2.4–2.5, 3.1–3.5), `03-c.md` (§4, §5, §6) — checked the review against code;
this section adjudicates their disagreements. Reconciliation date: 2026-12-16.
Line numbers are current-tree. This section only appends; the MEM001–MEM005 sections
above are untouched (see Ledger staleness).

### Verdict table

| Grok | Verdict | Covered by |
|------|---------|-----------|
| 1.1 | ACCEPT (partial) — retained page after `SQL_NO_DATA` is real; the byte budget is already scoped | both → `10-wire-evolution` (extend) |
| 1.2 | BY-DESIGN — bounded per handle by one reply | "Diagnostics ring" (lines 320–322) |
| 1.3 | CONFIRMED sound | — |
| 2.1 | CONFIRMED sound | — |
| 2.2 | ACCEPT (medium) — reply-retention/spike sub-claim refuted | `10-call-lifetime` (already Part 2) |
| 2.3 | ACCEPT (medium) — fix condition corrected | `10-call-lifetime` (extend) |
| 2.4 | REFUTED as a leak — bounded by `Channel::stop` join | — |
| 2.5 | ACCEPT (low, reference guidance) — sample servers are out of ledger scope | `10-wire-evolution` (optional extend; it already edits the sample cursors) |
| 3.1 | CONFIRMED sound | — |
| 3.2 | ACCEPT (medium-high) — failure mode 2 refuted | `10-call-lifetime` (extend) |
| 3.3 | ACCEPT (low) — sidecar contract gap | `10-call-lifetime` (extend) |
| 3.4 | CONFIRMED sound | — |
| 3.5 | ALREADY-TRACKED — instrumentation gap; the proposed design is rejected | lines 344–349; `docs/agent-changes/memory-audit-tool.md:157-184` |
| 4.1 | ACCEPT (medium-high) — copy count corrected, OOM number refuted | safe subset → `10-read-path-cost` (extend); borrowed/UTF-16 → Measurement gap |
| 4.2 | ACCEPT (partial) — `body.clone` already covered; residual low | `10-transport-runtime` (partial) |
| 4.3 | ALREADY-TRACKED — one process-wide runtime | `10-transport-runtime` |
| 4.4 | ACCEPT (medium) | `10-server-resource-bounds` (new) |
| 4.5 | REFUTED — fix #1 is already implemented | — |

### MEM023 — medium — `Cursor` keeps its page and encoded cell after `SQL_NO_DATA`

**Defect.** `Cursor::finish` sets `exhausted`/`current = None` but leaves
`self.page` (≤64 MiB) and `self.cursor.read_state.encoded` (≤2× one cell)
resident until the next `install_*`, cursor close, re-execute, or statement
free.

**Evidence.** `sdk/src/odbc/result_set.rs:468-471` (`finish` clears only
`current`); `:532`/`:555` (`install_page`/`install_static_page` overwrite
`page`); `:946-964` (`Wchar` caches the whole UTF-16 value in
`read_state.encoded`); release on close/free `sdk/src/odbc/ffi/statement.rs:160-162`,
`:1041`; `sdk/src/odbc/handles/statement.rs:901`.

**Scope expansion.** Same retained-after-end class: `read_state.encoded`
(verifier A cross-cutting 1). Bounded: one page per open statement, hard-capped
by the 64 MiB decode limit (`sdk/src/ipc/grpc.rs:50,98-99`), released on
close/free/re-execute; a peak-residency issue, not unbounded growth.

**Correction to the review.** Severity is medium, not high (verifier A): the
app controls statement count and each page is ≤64 MiB. The "3× page during
fetch" is bounded (~192 MB), not GB. The retained page is already an
"Accepted by design / One page per cursor" entry (lines 311–319); what is not
recorded is that `finish()` keeps it after the result set ends.

**Fix shape.** In `finish()`, drop `page` and `read_state` for forward-only
cursors (a forward-only cursor never reads rows behind it); for static cursors
confirm every scroll-back path reloads through `load_page_at` before dropping,
or leave the page. Before a forward-only page request, clear the consumed rows
so the old page and the decode buffer never coexist. Host-only; no wire change.

**Status (2026-12-26):** fixed — `Cursor::finish` clears `page.rows`, shrinks,
and clears `read_state` (`sdk/src/odbc/result_set.rs:695-702`); test `:2822`.

**Grok cross-reference (2026-12-27):** Grok progress table 1.1 marks this
fixed; the residual old/new page overlap is MEM011.

### MEM015 — medium — `release_cursor` keeps the dead cursor's page after a fatal transport failure

**Defect.** On the `Err` arm of `release_cursor`, the statement's buffered page
(≤64 MiB) is never taken; on a fatal transport failure the channel is already
dead, so a retry can never release it, yet the page survives until
`SQLFreeHandle(STMT)`, `SQLDisconnect`, or a re-execute.

**Evidence.** `sdk/src/odbc/ffi/statement.rs:160-162` (success arm takes
`stmt.result`); `:174-181` (`Err` arm routes to `handle_request_failure`, never
takes it); `sdk/src/odbc/response.rs:39-59` (fatal arm calls `env.shutdown()`);
`sdk/src/error.rs:234-245` (`transport_applied_fate`).

**Scope expansion.** Only the fatal-transport arm is defective;
`Timeout`/`Aborted`/`Reestablish`/`Server` keep the session, so "retain for
retry" is correct there (`ffi/connection.rs:709-779` uses the same pattern
correctly). No deferred or ledger entry.

**Correction to the review.** The review's proposed test
`!error.is_server_failure()` is wrong: it is also true for retryable
`Timeout`/`Aborted`/`Reestablish`, which must keep the page. The correct fatal
test is `!error.transport_applied_fate()` (verifier A).

**Fix shape.** In the `Err` arm, when `!error.transport_applied_fate()`, take
`stmt.result` and `close_cursor()` before returning the diagnostic. One arm,
one file; a dead-channel unit test pins it.

**Status (2026-12-29):** fixed (task MEM015) — `release_cursor`'s `Err` arm
drops and closes the buffered cursor when `!error.transport_applied_fate()`
(`sdk/src/odbc/ffi/statement/mod.rs:317-336`); retryable failures keep it for
retry; unit test `a_fatal_release_failure_drops_the_dead_cursor`
(`sdk/src/odbc/ffi/statement/mod.rs:3350`).

**Grok cross-reference (2026-12-27):** Grok M1 (same finding; fixed 2026-12-29,
task MEM015).

### MEM016 — medium-high — `SQLFreeHandle(STMT)` teardown is fire-and-forget, so server cursors leak

**Defect.** `notify_free_stmt` sends `FreeStmt` under a fixed 1 s deadline and
discards the reply/error; the host then removes the token unconditionally.
Nothing retries; the server keeps the cursor (a sample-style sidecar keeps the
whole result) until disconnect/session close.

**Evidence.** `sdk/src/odbc/ffi/statement.rs:109-129` (`notify_free_stmt`,
`let _`); `sdk/src/odbc/handles/mod.rs:41` (`TEARDOWN_TIMEOUT = 1 s`);
`sdk/src/odbc/ffi/allocation.rs:148-152` (token removed regardless);
`sdk/src/odbc/ffi/statement.rs:7325-7329` (`SQLFreeStmt(SQL_DROP)` takes the
same path).

**Scope expansion.** `Connection::release` (MEM018) is the same class and
larger. Host memory is clean; the leak is server-side and ends at channel
close.

**Correction to the review.** Failure mode 2 (server answers
`HY010 "another data request is in flight"`) is refuted (verifier B):
`SessionSlot::cancel` removes the in-flight entry
(`crates/flex-odbc-server/src/session.rs:181-190`) and the host serializes data
calls through one slot (`sdk/src/sidecar.rs:244`), so a cancelled call cannot
cause `Busy`; the real failure is the handler-lock wait
(`session.rs:194-205`). Mode 1 (handler-lock timeout) and mode 3 (aborted
before delivery) hold. Severity medium-high, not high.

**Fix shape.** Record failed statement frees on `Connection` and resend them
before the connection's next request (or ride them on the next envelope); make
`SQLDisconnect`/`FreeConnect` explicitly drop all statements (MEM017). Files:
`sdk/src/odbc/handles/connection.rs`, `ffi/statement.rs`, `handles/env.rs`.

**Status (2026-12-28):** fixed (task MEM016) — `notify_free_stmt` records a
failed or failed-deferred `free_stmt` on its connection
(`sdk/src/odbc/ffi/statement/mod.rs:197-222`;
`sdk/src/odbc/handles/connection.rs:442-467`); both request helpers resend
pending statement frees before the connection's next request under
`TEARDOWN_TIMEOUT` (`sdk/src/odbc/handles/env.rs:1264-1348`); unit tests
`sdk/src/odbc/ffi/statement/mod.rs:3476,3533,3606,3672`;
`sdk/src/odbc/handles/env.rs:3952-4301`; fixture
`test-harness/tests/teardown_orphan_resend.rs` (9 tests).

**Grok cross-reference (2026-12-27):** Grok M2 (partly fixed; busy-slot
deferral fixed, failed/timed-out notice still recorded only).

### MEM017 — low — the "disconnect frees all statements" sidecar contract is implicit and untested

**Defect.** The host drops statements and descriptors locally on disconnect and
sends no per-statement `FreeStmt`; a third-party sidecar that frees statements
only on `FreeStmt` leaks every statement open at disconnect. The obligation is
not stated in the proto and is only implied in the guide.

**Evidence.** `proto/connection.proto:23-26` (`DisconnectRequest` has no
contract comment); the `docs/sidecar-guide.md` disconnect row says only "the
session stays open"; host free `sdk/src/odbc/handles/registry.rs:151-188`,
`sdk/src/odbc/ffi/connection.rs:709-779`.

**Scope expansion.** The host cannot repair a non-conforming sidecar because
the tokens are already removed, so only a conformance case can detect it
(verifier B cross-cutting 3). Low, third-party sidecar authors only.

**Fix shape.** Document the obligation in `proto/connection.proto` and
`docs/sidecar-guide.md`; add a conformance case (open N statements, disconnect,
assert the sidecar's statement count is 0 via a test-only counter).

**Status (2026-12-30):** fixed (task MEM017) — `proto/connection.proto:24-37`
carries the `DisconnectRequest`/`FreeConnectRequest` statement-release
contract; `docs/developer/sidecar-guide.md:111-127,860-861` states the host
sends no per-statement `free_stmt` on disconnect and that `disconnect` and
`free_connect` release every statement under the connection; the mock
test-only counter (`test-harness/src/bin/mock_sidecar/mod.rs:1966-1978,2147-2197`;
`handlers/dispatch.rs:163,686-695,723-746,2430-2437`) reports
`statements <connection_id> opened=<N> open=<M>` on a successful
`disconnect`/`free_connect`; fixture
`test-harness/tests/disconnect_frees_statements.rs` (2 tests).

**Grok cross-reference (2026-12-27):** Grok Minor 7 (fixed 2026-12-30, task
MEM017).

### MEM024 — medium-high — the read path holds several copies of a text/LOB cell and decodes a consumed column

**Defect.** One wide cell read through `SQLGetData(SQL_C_WCHAR)` is alive as
page + `current` clone + `SqlValue::Text` clone + character-form clone + full
UTF-16 `read_state.encoded`, and `get_data` decodes a cell even when the column
is already consumed (to return `SQL_NO_DATA`).

**Evidence.** `sdk/src/odbc/result_set.rs:483` (`advance` row clone),
`:458-460` (`take_positioned_row` double clone), `:844` (decode) vs `:856`
(consumed check), `:946-964` (UTF-16 cache), `:1351,1365` (bound-row path);
`sdk/src/odbc/convert/value.rs:90` (`Text` clone);
`sdk/src/odbc/convert/text.rs:135` (character-form clone);
`sdk/src/odbc/ffi/statement.rs:3003-3005` (`first_row` clone);
`sdk/src/platform.rs:1398-1422` (`encode_ansi` builds a UTF-16 `Vec` and an
ANSI `Vec`).

**Scope expansion.** Verifier C counts ~5–6 copies (not 4–6): ANSI targets pay
6, and the bound-row path repeats the chain per cell; `encode_ansi` doubles
every character conversion. `prepared_query()` clones ≤1 MiB per read
(`handles/statement.rs:1013-1014`), bounded.

**Correction to the review.** The 2.5 GB-per-connection OOM number is
impossible under the 64 MiB decode bound: a page is ≤64 MiB, so a fetch holds
~3 × 64 MiB ≈ 192 MB, not GB. Fix #4 (`prost Config::bytes` for `Value`) is
invalid for `text`, a proto `string`; only `binary` could become `Bytes`.

**Fix shape (safe subset).** `mem::take` the delivered row in `advance`/
`first_row` for forward-only cursors; move the consumed check before
`value_from_cell` so a consumed column allocates nothing. The
borrowed-`SqlValue`/`Cow` refactor and replacing the whole-value UTF-16 cache
are a measurement task, not this intake (see Measurement gap).

**Status (2026-12-26):** fixed — the consumed check precedes `value_from_cell`
(`sdk/src/odbc/result_set.rs:1228-1238`); `advance` `mem::take`s the row
(`:716`); block fetch moves `first_row`
(`sdk/src/odbc/ffi/statement/fetch.rs:1647`); tests `result_set.rs:4787,4830`.

**Grok cross-reference (2026-12-27):** Grok M3 (partly fixed; the safe subset
is fixed, the remaining cell clones are the Measurement gap item).

### MEM025 — medium — the server has no connection/stream cap, no keepalive, and never reaps a connected session

**Defect.** Any TCP+TLS peer gets a session, each HTTP/2 stream can buffer a
64 MiB message before the bearer token is checked, and a connected session
whose peer vanished (laptop sleep, partition) is never closed because
`idle_watch` skips the close while `connected_count() > 0`; there is no
keepalive to detect the dead peer.

**Evidence.** `crates/flex-odbc-server/src/server.rs:88,97` (accept loop
creates a session and increments `live`, no cap), `:192-201`
(`Server::builder().tls_config(tls)` only — no
`concurrency_limit_per_connection`, `max_concurrent_streams`,
`http2_keepalive_*`, `tcp_keepalive`), `:307` (`idle_watch` skips while
connected), `:174-176` (64 MiB decode); `service.rs:180` (auth after decode);
`config.rs:230-242` (`validate` checks credentials only, no `max_connections`).

**Scope expansion.** `hello` bypasses the one-data-call gate (MEM027); the
session is created on TCP accept before TLS/auth and `config.clone()`
duplicates the cert chain, key, CA, and token per connection (MEM028);
`idle_watch` busy-polls every 10 ms per connected session (CPU, not memory).

**Severity.** Medium for a local sidecar; high for a remote deployment exposed
to untrusted peers. The half-open scenario is in scope because ADR 0007
supports remote endpoints (a crashed local peer sends FIN/RST and self-heals).

**Fix shape.** Add `tcp_keepalive`, `http2_keepalive_interval`/`timeout`,
`concurrency_limit_per_connection`, and `max_concurrent_streams` to the tonic
builder; add a `ServerConfig::max_connections` checked before `create_session`;
add a connected-session reaper bounded by a hard idle cap even when connected;
gate `hello` behind the same one-call rule.

**Status (2026-12-26):** fixed — `max_connections`
(`crates/flex-odbc-server/src/server.rs:58`), stream/concurrency/keepalive
limits (`:75-82`), TCP keepalive (`:96-101,137`), connected-session reaper
(`:201-206`, `config.rs:243`); test `crates/flex-odbc-server/src/tests.rs:2699`.

**Grok cross-reference (2026-12-27):** Grok progress table 4.4 marks this
mostly fixed; the residual pre-auth connection cap is MEM014.

### MEM026 — low — the Rust sample cursor materializes the whole result and never releases consumed rows

**Defect.** `RowCursor { rows: Vec<DataRow>, next }` holds the whole result and
`try_take_page` deep-clones each row into the page, so a sent page exists twice
and consumed rows are never freed until the cursor closes.

**Evidence.** `samples/rust-sample/src/model/row_cursor.rs:5-8,18-27` (clone at
`:26`); cleanup only on `free_cursor`/`free_stmt`/`disconnect`/`free_connect`
(`samples/rust-sample/src/backend/csv_backend.rs:634-645,327-352`). The C# and
Java samples retain the full list too (reference copies, not deep clones).

**Scope.** Sample servers are out of this ledger's scope (lines 31–34); in-repo
impact is nil (fixtures are small). Medium as reference-code guidance for
sidecar authors. No task here; the fix (a `VecDeque` + `drain` for forward-only,
plus a "stream, do not materialize" sidecar-guide note) belongs with sample
work.

**Status (2026-12-26):** fixed — `RowCursor` is provider-backed with one
buffered page and releases on exhaustion
(`samples/rust-sample/src/model/row_cursor.rs:24-33,66-93,162-176`).

**Grok cross-reference (2026-12-27):** Grok progress table 2.5 marks this
fixed.

### MEM018 — medium-high — `Connection::release` is a second fire-and-forget teardown that leaks a whole server connection

**Defect.** `Connection::release` sends `Disconnect` and `FreeConnect` under the
same fixed 1 s deadline and ignores both; the token is then freed. A lost pair
leaks the whole server connection and every statement under it until the
channel closes.

**Evidence.** `sdk/src/odbc/handles/connection.rs:83-104` (both sends `let _`,
`teardown_deadline`); called from `sdk/src/odbc/ffi/allocation.rs:129`. Same
class as MEM016 and arguably worse; the review missed it (verifier B
cross-cutting 1).

**Fix shape.** Same orphan list/resend as MEM016; `Disconnect` frees all
statements server-side (MEM017). Files: `handles/connection.rs`,
`handles/env.rs`.

**Status (2026-12-28):** fixed (task MEM016) — `Connection::release` keeps
disconnect-then-free_connect sequence and records failed or failed-deferred
notices on the session keyed by the released connection id
(`sdk/src/odbc/handles/connection.rs:540-620`;
`sdk/src/odbc/handles/env.rs:157-221`); `flush_teardown_orphans` resends
pending teardown orphans before the session's next request under
`TEARDOWN_TIMEOUT` (`sdk/src/odbc/handles/env.rs:1264-1315`); unit tests
`sdk/src/odbc/handles/connection.rs:1195-1768`;
`sdk/src/odbc/handles/env.rs:3952-4301`; fixture
`test-harness/tests/teardown_orphan_resend.rs` (9 tests).

**Grok cross-reference (2026-12-27):** Grok M2 (partly fixed; same
lost-teardown class).

### MEM027 — medium — the server `hello` call bypasses the one-data-call gate

**Defect.** `begin_call(request_id, !is_hello)` marks only non-`hello` calls as
data, and the `Busy` check applies only to data calls, so an authenticated
client can issue unlimited concurrent `hello` RPCs; each holds a decoded
`Request` and queues on the handler mutex.

**Evidence.** `crates/flex-odbc-server/src/service.rs:91`
(`begin_call(id, !is_hello)`); `crates/flex-odbc-server/src/session.rs:158`
(`data && ... Busy`). No hung backend is required (verifier C cross-cutting 1).

**Fix shape.** Bound `hello` the same way (one in flight, or a small separate
limit); fold into the MEM025 server-bounds change.

**Status (2026-12-26):** fixed — `hello` is gated by `begin_hello`
(`crates/flex-odbc-server/src/service.rs:100-101`; `session.rs:293`).

**Grok cross-reference (2026-12-27):** Grok progress table MEM027 marks this
fixed.

### MEM028 — medium — the server creates a session on TCP accept, before TLS and auth, and clones the config per connection

**Defect.** The accept loop creates a session and increments `live` before the
TLS handshake and the bearer check, so a connection flood (including failed TLS
handshakes) allocates unbounded sessions; `config.clone()` duplicates the cert
chain, key, CA, and token per live connection.

**Evidence.** `crates/flex-odbc-server/src/server.rs:88` (session created on
accept), `:102` (`config.clone()`), `:192-201` (TLS handshake in
`serve_connection`); `service.rs:180` (auth after decode). Verifier C
cross-cutting 2 and 3.

**Fix shape.** Gate session creation behind the TLS handshake and the bearer
check (or cap concurrent sessions); share the TLS/config by `Arc` instead of
cloning. Fold into MEM025.

**Status (2026-12-26):** fixed — accept creates a lazy slot, not a session
(`crates/flex-odbc-server/src/server.rs:144`); config is `Arc::clone`d
(`:148`); session created on first authorized call (`:110-114`).

**Grok cross-reference (2026-12-27):** Grok progress table MEM028 marks this
fixed.

### Accepted by design

- **1.2 — diagnostics message length is bounded by the reply cap.** 16 records
  per handle (`sdk/src/odbc/diag.rs:14`), one server message per reply, so the
  retained size is one reply's message per handle (ledger "Diagnostics ring",
  lines 320–322). Same class and bound: `Sidecar.unimplemented_functions`
  (`sdk/src/sidecar.rs:63,175-181`) and `Column.name` in the IRD +
  `prepared_columns` (`handles/statement.rs:601,876`) — bounded by the reply
  cap, no task.

### Already tracked

- **1.1 (byte budget)** — `10-wire-evolution` Part 1 adds `max_bytes` to every
  page-carrying request and bounds the aggregate request.
- **2.2** — `10-call-lifetime` Part 2 keeps the data slot until the blocking
  handler returns (move the guard into the closure); Part 1 covers the cancel
  path.
- **3.5** — the instrumentation gap is already recorded (lines 344–349); the
  `dhat` + 10,000-cycle soak it proposes is an explicitly rejected design
  (`docs/agent-changes/memory-audit-tool.md:157-184`).
- **4.2 (partial)** — `body.clone` at `sdk/src/sidecar.rs:332` is covered by
  `10-transport-runtime` (clone only when a refresh retry is possible). The
  residual `request.clone()` (`sdk/src/ipc/grpc.rs:377`) and
  `assembled_values` clone (`handles/statement.rs:563-569`) are bounded
  transient copies in the same files `10-transport-runtime` restructures; no
  new task. Grok Minor 3 (data-at-execution values cloned when assembled) is
  the same bounded transient copy.
- **4.3** — `10-transport-runtime` introduces one process-wide runtime and
  carries the ADR 0007 amendment.
- **Doc drift** — `.claude/rules/wire-protocol.md` and `docs/deferred.md:3992`
  say `PAGE_SIZE` is 100; the code is 500 (`sdk/src/odbc/mod.rs:329`).
  Operator-applied doc edit (the lane cannot write `.claude/`), not a queue
  task.

### Refuted / withdrawn

- **2.4** — the idle thread's strong `Arc<Channel>` across an unbounded wait is
  not a leak: every free/drop path calls `Channel::stop`, which joins the
  thread, and the unbounded wait only occurs while an owner exists
  (`sdk/src/odbc/handles/channel.rs:366-378,406-417`;
  `env.rs:542-546,600-608`). The "defeats the Weak" framing is wrong: the
  `Weak` avoids a self-referential `Arc`, not orphan collection.
- **4.5** — fix #1 is already implemented: `direct_executed_query` is cleared
  by `reset_execution`, called from `close_cursor`
  (`sdk/src/odbc/handles/statement.rs:769,901`). `prepared_query` retention is
  required for re-execute and bounded at 1 MiB; the per-read clone is low and
  bounded. Normalization copies are bounded by the 1 MiB string cap.
- **2.2 (sub-claim)** — abandoned calls do not retain "their full reply too":
  the oneshot receiver is dropped when the dispatch future ends, so
  `result_tx.send` returns `Err(CallOutcome)` and the reply is dropped
  (`service.rs:112`); queued calls run serially under the handler mutex, so the
  "480 × 64 MiB spike" cannot occur.
- **3.2 (failure mode 2)** — refuted, see MEM016.
- **4.1 (OOM number) and 4.2 (BLOB scenario)** — a 2.5 GB page and a 50 MB
  parameter are impossible: pages are capped by the 64 MiB decode limit and
  every parameter input by `MAX_PARAMETER_BYTES = 1 MiB`
  (`sdk/src/odbc/convert/parameter.rs:54`).

### Measurement gap

- **4.1 borrowed/UTF-16 refactor.** The borrowed-`SqlValue`/`Cow` refactor and
  the incremental-UTF-16 `SQLGetData` path (replacing the whole-value
  `read_state.encoded` cache) reverse a deliberate cache landed in PR #720
  (`379d6e15`); they need before/after measurement the tooling lacks. The perf
  crate reports p50/p95/p99 and throughput only; `ram_bytes` is machine RAM,
  not process RSS (`tools/perf/src/report.rs:37-40`;
  `tools/perf/src/machine.rs:128-142`), and the instrumentation gap (lines
  344–349) stands. The safe subset (`mem::take`, skip-consumed decode) needs no
  measurement and is added to `10-read-path-cost` as an extend.
- **3.5 soak/leak job.** A measurement design the project rejected
  (`docs/agent-changes/memory-audit-tool.md:157-184`); re-proposing it would
  need an owner decision, not this intake.

### Needs an ADR

- None new. The one wire change in this set (1.1 `max_bytes`) is already scoped
  by `10-wire-evolution`; the shared-runtime fix (4.3) reverses ADR 0007's
  landed transport-owned runtime and is already scoped by
  `10-transport-runtime`, which carries the ADR 0007 amendment.

### Ledger staleness

The header says "5 findings (MEM001–MEM005), all low, all open," but verifier B found
MEM001–MEM005 all fixed on current `main`: MEM001 (data-at-exec 64 MiB total, #711), MEM002
(`MAX_ROW_ARRAY_SIZE = 65535`), MEM003 (#719), MEM004 (`impl Drop for Presenter`), MEM005
(`metadata().len()` check). The MEM001–MEM005 sections are not rewritten here (this
intake only appends); an operator should refresh their status. Any duplicate
check must read code, not the header.

**Resolved 2026-12-26:** the header and the MEM001–MEM005 status lines now record all
five as fixed with current-tree evidence (see "Prior findings status
(2026-12-26)"). The intake statuses are refreshed in the same table: MEM023, MEM016,
MEM024, MEM025, MEM026, MEM018, MEM027, MEM028 fixed; MEM015 fixed 2026-12-29, task
MEM015; MEM017 fixed 2026-12-30, task MEM017 (MEM016 and MEM018 fixed 2026-12-28, task
MEM016); all intake findings are now fixed. The
`10-call-lifetime` task that carried the MEM015/MEM016/MEM017/MEM018 extend list is
merged (PR #746), so those four were queued again in the 2026-12-26 queue
intake below.

### Queue mapping

The queue was consolidated on 2026-12-16 (fewer, larger PRs). The final pending
tasks are `10-call-lifetime` (lane 1), `10-transport-runtime` (lane 1, depends
on `10-call-lifetime`), `10-wire-evolution` (lane 2), and `10-read-path-cost`
(lane 1, depends on `10-wire-evolution`). One finding gets a new task; the rest
extend those four.

**New task (proposal `target/queue/proposals/grok-03.json`).**

- `10-server-resource-bounds` (lane 1, depends on `10-call-lifetime`) → 4.4,
  MEM027 (`hello` bypass), MEM028 (session before TLS, config clone). It is kept
  separate because it changes `crates/flex-odbc-server`, which
  `10-transport-runtime` does not touch (that task is host transport only); if
  the owner prefers to fold it into `10-transport-runtime`, add the same goal
  text and touches there instead.

**Extend list (existing pending tasks; add the text and touches below).**

- `10-call-lifetime` → 2.2 (already Part 2), 2.3, 3.2, 3.3, MEM018
  (`Connection::release`), the `SQLFreeStmt(SQL_DROP)` scope. Extra goal text:
  "Also stop losing teardown. `notify_free_stmt`
  (`sdk/src/odbc/ffi/statement.rs:109-129`) and `Connection::release`
  (`sdk/src/odbc/handles/connection.rs:83-104`) send `FreeStmt`,
  `Disconnect`, and `FreeConnect` under the fixed 1 s `TEARDOWN_TIMEOUT`
  (`sdk/src/odbc/handles/mod.rs:41`) and discard the reply, so a timed-out or
  aborted notice leaks a server cursor, or a whole server connection and its
  statements, until the channel closes. Record failed frees on `Connection`
  and resend them before the connection's next request; do the same for a lost
  `FreeConnect`; document in `proto/connection.proto:23-26` and
  `docs/sidecar-guide.md` that `Disconnect` must drop every statement under the
  connection; expose a test-only statement count for a conformance case. In
  `release_cursor`'s `Err` arm
  (`sdk/src/odbc/ffi/statement.rs:174-181`), take `stmt.result` and call
  `close_cursor()` when `!error.transport_applied_fate()` (not
  `!error.is_server_failure()`, which is also true for retryable
  `Timeout`/`Aborted`/`Reestablish`), so a dead channel does not keep the page
  until `SQLFreeHandle(STMT)`. Do not change the 1 s bound or make teardown
  block a query." Extra touches: `sdk/src/odbc/handles/connection.rs`,
  `sdk/src/odbc/handles/env.rs`, `proto/connection.proto`,
  `docs/sidecar-guide.md`.
- `10-wire-evolution` → 1.1 (byte budget already Part 1; retained page after
  `SQL_NO_DATA`) and 2.5 (optional). Extra goal text: "Also release the result
  set after its cursor ends: `Cursor::finish`
  (`sdk/src/odbc/result_set.rs:468-471`) leaves `self.page` and
  `read_state.encoded` resident until the next page install, cursor close,
  re-execute, or statement free. In `finish()`, for a forward-only cursor,
  drop `page` and `read_state`, and clear the consumed rows before a
  forward-only page request so the old page and the decode buffer never
  coexist; for a static cursor keep the page and verify every scroll-back path
  reloads through `load_page_at` first. For the sample cursors this PR already
  edits, store forward-only rows in a `VecDeque` and build pages with
  `drain(..)` instead of cloning
  (`samples/rust-sample/src/model/row_cursor.rs:18-27`), and add a 'stream, do
  not materialize' line to `docs/sidecar-guide.md`." Extra touches:
  `sdk/src/odbc/result_set.rs`.
- `10-read-path-cost` → 4.1 (safe subset) and MEM024 (decode-before-consumed).
  Extra goal text: "In `get_data` move the consumed check before
  `value_from_cell` (`sdk/src/odbc/result_set.rs:844` vs `:856`) so a consumed
  column returns `SQL_NO_DATA` without decoding, and use `std::mem::take` for
  the forward-only delivered row (`:483`) and the block fetch `first_row`
  (`sdk/src/odbc/ffi/statement.rs:3004`), keeping the clone for static
  cursors. Do not change the wire or the shape of `read_state.encoded`." Extra
  touches: none beyond the task's existing `sdk/src/odbc/result_set.rs` and
  `sdk/src/odbc/ffi/statement.rs`.
- `10-transport-runtime` → 4.2 (`body.clone`, already covered) and 4.3
  (already covered); no text change needed.

## Queue intake (2026-12-26)

Accepted code findings with `code-path` proof are queued as one task each under
`.local/audit-queue/` with `scripts/queue-control.ps1 -AddTask`; no
`needs-measurement` entry exists this run, and no disputed finding is queued.

| ID | Disposition | Task / branch / lane |
|---|---|---|
| MEM006 | Queued | `memory-m6-pre-connect-attribute-retention` — `fix/memory-m6-pre-connect-attribute-retention` — lane 1 |
| MEM007 | Queued | `memory-m7-deferred-teardown-queue-cap` — `fix/memory-m7-deferred-teardown-queue-cap` — lane 1 |
| MEM008 | Queued | `memory-m8-async-worker-pin` — `fix/memory-m8-async-worker-pin` — lane 1 |
| MEM009 | Queued | `memory-m9-read-material-size-cap` — `fix/memory-m9-read-material-size-cap` — lane 1 |
| MEM015 | Fixed (2026-12-29, task MEM015) | `memory-g3-2-release-cursor-fatal-drop` — `fix/memory-g3-2-release-cursor-fatal-drop` — lane 1 |
| MEM016, MEM018 | Fixed (2026-12-28, task MEM016) | `memory-g3-teardown-resend` — `fix/memory-g3-teardown-resend` — lane 1 |
| MEM017 | Fixed (2026-12-30, task MEM017) | `refactor-g3-4-disconnect-frees-statements` — `feat/g3-4-disconnect-contract` — lane 1 |

Counts: **4 queued, 3 fixed, 0 skipped.** MEM001–MEM005 are fixed and need no task.
MEM016 and MEM018 share one teardown-resend change (the prior intake grouped
them the same way); MEM015 and MEM017 are separate fixes. No source, test, spec,
baseline, or configuration changed in this task.

## Grok review reconciliation (2026-12-27)

**Provenance.** Grok's independent memory review
`.local/grok-reviews/03-memory-review.md` (Pass 3 re-run, reviewed `main`
`1b7ff536`, 2026-12-23) diffed by substance against this deliverable at
`c2f79ff1`. Grok's own M1–M4 numbering is not this ledger's MEM IDs; the mapping
is below. No source, test, spec, baseline, or other doc changed.

**Counts.** Matched: 15 ledger findings (MEM001–MEM005, MEM015–MEM018, MEM023–MEM028) plus
4 accepted-by-design / cross-ledger / instrumentation-gap items. Grok-only:
5 findings added as MEM010–MEM014. Ours-only: 4 findings (MEM006–MEM009).

### Matched findings

| Grok item | Our ID | Disposition |
|---|---|---|
| M1 (`release_cursor` keeps page after fatal failure) | MEM015 | matched, fixed |
| M2 (lost `free_stmt`/`disconnect`/`free_connect` not resent) | MEM016, MEM018 | matched, still open |
| M3 (text/binary cell copied 2–3 times) | MEM024 | matched; safe subset fixed, residual copies are the Measurement gap item |
| Minor 3 (data-at-execution values cloned) | Already tracked (4.2) | matched, bounded transient copy, no new task |
| Minor 6 (sessions per driver key) | Accepted by design (`Environment.sessions`) | matched, bounded by installed driver keys |
| Minor 7 (disconnect-frees-statements contract) | MEM017 | matched, fixed |
| Minor 8 (secrets copied into protobuf strings) | Cross-ledger (security) | matched, out of memory scope |
| Minor 9 (no soak/leak CI job) | Instrumentation gap | matched, recorded not a finding |
| Progress 1.1 | MEM023 | matched, fixed; residual overlap MEM011 |
| Progress 1.2 | Accepted by design (diagnostics ring) | matched; fetch cap is MEM010 |
| Progress 1.3, 2.1, 3.1, 3.4 | Accepted by design / sound | matched |
| Progress 2.2 | Already tracked (`10-call-lifetime`) | matched, fixed |
| Progress 2.3 | MEM015 | matched, fixed |
| Progress 2.4 | Refuted | matched |
| Progress 2.5 | MEM026 | matched, fixed |
| Progress 3.2 | MEM016 | matched, still open |
| Progress 3.3 | MEM017 | matched, fixed |
| Progress 3.5 | Instrumentation gap | matched |
| Progress 4.1 | MEM024 | matched, partly fixed |
| Progress 4.2 | Already tracked (`10-transport-runtime`) | matched, mostly fixed |
| Progress 4.3 | Already tracked (`10-transport-runtime`) | matched, fixed |
| Progress 4.4 | MEM025 | matched, fixed; residual pre-auth cap MEM014 |
| Progress 4.5 | Refuted | matched |
| Progress MEM018 | MEM018 | matched, still open |
| Progress MEM027 | MEM027 | matched, fixed |
| Progress MEM028 | MEM028 | matched, fixed |
| Progress MEM001–MEM005 | MEM001–MEM005 | matched, fixed |

### Grok-only findings (added)

| New ID | Grok item | Severity | Status |
|---|---|---|---|
| MEM010 | MEM004 — fetch diagnostic cap up to 262,140 records | medium | fixed |
| MEM011 | Minor 1 — old/new page overlap during fetch | low | fixed |
| MEM012 | Minor 2 — static cursor row cloned twice | low | fixed |
| MEM013 | Minor 4 — server `JoinSet` keeps finished tasks | low | fixed |
| MEM014 | Minor 5 — pre-auth connections not capped | low | fixed |

### Ours-only findings (missed by Grok)

| ID | Finding | Status |
|---|---|---|
| MEM006 | `Connection.pre_connect_attributes` grows per set and survives connect | fixed |
| MEM007 | `Sidecar.deferred` is an unbounded `VecDeque` | fixed |
| MEM008 | Detached async worker holds `Arc<Statement>` and is not module-pinned | fixed |
| MEM009 | `read_material` reads token/PEM files whole with no size cap | fixed |

### Notes and corrections

- **MEM024 status.** Our ledger marks MEM024 fixed for the safe subset (consumed
  check before decode, `mem::take` of forward-only rows); Grok rates it
  "partly fixed" because the cell clones remain. The remaining borrowed-view /
  UTF-16 cache work is already the Measurement gap item, so no new ID is
  minted and MEM024 stays fixed.
- **Diagnostic cap wording.** The 2026-12-26 "2026-12-26 additions" bullet
  said `DiagSink` "16 records / 262,140 bytes"; the code constant is 262,140
  **records** (`MAX_FETCH_RECORDS`), now recorded as MEM010. The bullet is
  corrected in place.
- **Grok Minor 5 / MEM014** is a residual of MEM025 (fixed); **Grok Minor 1 / MEM011**
  is a residual of MEM023 (fixed). Neither changes the prior status.
- **Queue.** MEM010–MEM014 are not yet queued; the 2026-12-26 queue intake table
  above is unchanged. Queue intake for MEM010–MEM014 follows owner review.
