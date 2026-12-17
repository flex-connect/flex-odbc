# Memory audit — agreed findings

Current state (2026-12-15): first audit run complete. Counts: **0 carried open,
0 closed this run, 5 new, 0 disputed, 0 needs-measurement, 0 rejected, 0
withdrawn.** Cumulative: 5 findings (M1–M5), all low, all open.

- Audit date: 2026-12-15. The audit ran on `main` at `1033d445`; this PR
  re-verifies every cite on `83678cfd` (current `main`). Only
  `sdk/src/odbc/convert/parameter.rs` moved between the two commits (#705), so
  M1's line references are updated; every other cited file is unchanged.
- Audit branch: `feat/memory-audit-20261215` (audit commit `da5344cf`); the
  workflow tooling landed separately as #706.
- Inputs: `docs/memory/memory-map.md` (memory-cartographer) and
  `docs/memory/memory-review.md` (memory-evaluator) are git-ignored snapshots;
  this file is the tracked deliverable. Both agents re-verified every finding in
  the stage-3 counter-round; the cartographer accepted all five and confirmed
  the code-map corrections. No finding was disputed, withdrawn, or rejected.
- Method: `.claude/skills/memory-audit/SKILL.md`. Run it interactively with
  `/memory-audit`, or unattended with `.\scripts\audit.ps1 -Kind memory`, which
  snapshots the ledger, runs the audit, guards it against a lost prior ID, and
  commits the result after a pass; it never pushes.
- Evidence: every accepted finding carries one proof status — `code-path`,
  `existing-instrumentation`, or `needs-measurement`. A runtime claim is a
  measurement task with an exact command and threshold, never a proven leak
  until the measurement runs. All five findings here are `code-path` (a
  control-flow/ownership mechanism, no measured byte count).
- Scope: the host `flex_odbc.dll` and its edges — `sdk/src` (handles, FFI,
  transport/session, result buffering, conversion, statics), the wire types in
  `crates/flex-odbc-proto`, the setup engine, and the instrumentation surfaces
  in `sdk/abi-tests`, `test-harness`, `scripts`, and `.github/workflows`.
- Out of scope: third-party crate internals, Windows heap/allocator internals,
  caller-owned ODBC buffers, the C#/Java/Rust sidecar sample servers, secret
  zeroization (security ledger), ownership-layer design shape (architecture
  ledger), and performance tuning.

## Accepted

| ID | Sev | Category | Proof | One line | Owning area |
|----|-----|----------|-------|----------|-------------|
| M1 | low | M-FFI | code-path | Data-at-execution chunks are bounded only per parameter (1 MiB); the 64 MiB total is checked only after every chunk is resident. | `odbc/handles/statement.rs`, `odbc/ffi/statement.rs`, `odbc/convert/parameter.rs` |
| M2 | low | M-RESULT | code-path | The rowset size is unvalidated; the fetch path resizes a status array proportional to an app-supplied value, and an allocation failure aborts. | `odbc/attributes.rs`, `odbc/descriptor.rs`, `odbc/result_set.rs`, `odbc/ffi/statement.rs` |
| M3 | low | M-HANDLE | code-path | A descriptor's record list grows to the app-supplied record index; `SQL_DESC_COUNT` is capped at `SQLSMALLINT::MAX` but the index-growth paths are not. | `odbc/descriptor.rs`, `odbc/ffi/statement.rs` |
| M4 | low | M-HANDLE | code-path | The device-code prompt thread's `JoinHandle` is dropped without joining; there is no `Drop for Presenter`, so an unwind leaks the box and thread. | `platform.rs`, `oauth/device.rs` |
| M5 | low | M-STATIC | code-path | The DPAPI token-store load reads a whole entry file with no byte cap before the bounds-checked parser rejects an oversized one. | `platform.rs`, `oauth/protected_store.rs` |

## Accepted findings

### M1 — low — M-FFI — `code-path`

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

**Scope.** One reviewable PR. **Status:** open.

### M2 — low — M-RESULT — `code-path`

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

**Scope.** One reviewable PR. **Status:** open.

### M3 — low — M-HANDLE — `code-path`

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

**Scope.** One reviewable PR. **Status:** open.

### M4 — low — M-HANDLE — `code-path`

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

**Scope.** One reviewable PR. **Status:** open.

### M5 — low — M-STATIC — `code-path`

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

**Scope.** One reviewable PR. **Status:** open.

## Needs measurement

None. Every candidate the map left open settled to a code-path release edge or a
documented bound; no finding rests on residency, growth rate, peak bytes, queue
depth, or a race, so none is a measurement task. The absence of allocator/soak
instrumentation is recorded under "Accepted by design / instrumentation gap"
below, not as a finding.

## Disputed — human decision required

None. Every candidate settled from code; the stage-3 counter-round produced no
dispute.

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
  from the successful, `08003`, and transport-failure disconnect branches
  (`sdk/src/odbc/ffi/connection.rs:714-778`). The server side is out of scope;
  the `disconnect` envelope body is sent before the local free (`:709-713`).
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
  end stays `SQL_NO_DATA` (`result_set.rs`).
- **Diagnostics ring.** 16 records (`sdk/src/odbc/diag.rs:14`), replaced by `set`
  per operation; messages are host-formatted or one server message per reply, so
  the retained size is bounded by the reply cap.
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
  without it.

### Cross-references owned by other ledgers

- **Bearer-token `AsciiMetadataValue` copy** (map open question 4,
  `sdk/src/ipc/grpc.rs:245-252`) — **Owned by security S3**; the memory audit
  adds no release-path or bound proof, so no `M` ID is minted.
- **Notification-only teardown timeout** — **Owned by architecture F1** (fixed,
  PR #307).
- **Token/discovery cache caps** — **Owned by architecture F8** (fixed, PR #403);
  the 64-entry/300 s and 64-entry/30-day bounds are re-verified at
  `sdk/src/oauth/cache.rs:422`, `sdk/src/oauth/discovery.rs:23,26,223`,
  `sdk/src/oauth/protected_store.rs:30,33`.
- **Aggregate parameter request cap** — **Owned by architecture F13** (fixed,
  `sdk/src/odbc/convert/parameter.rs:595-606`). M1 does **not** duplicate F13:
  F13 proves the cap exists at request build; M1 proves the cap is applied only
  after the data-at-execution chunks have accumulated.
- **Test-seam / dead-code shape** — the unconditional `SCRIPTED_*` statics are
  the architecture ledger's dead-code concern (F9, F22), not a memory concern.

## Suggested order

1. **M2** — the only path from one application attribute to a host allocation
   whose failure aborts the process; a validation check is the smallest change.
2. **M1** — closes the gap between the documented 64 MiB request cap and what
   the host actually holds while the request is assembled.
3. **M4** — a one-method `Drop` closes a detached UI thread and a message box
   that can outlive the connect.
4. **M3** — a cap aligned with the existing `SQL_DESC_COUNT` bound removes the
   one-call record amplification.
5. **M5** — a metadata size check before the token-store read; lowest impact
   because the file is written by the host in the user's own profile.
