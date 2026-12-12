# Documentation-versus-code audit (2026-12-09)

Base: `origin/main` @ `0b55eed`. Scope: ADR 0001–0010 and the developer-facing
docs named in queue task `7-doc-code-audit`. Docs only; no driver, wire, sample,
or test code was changed.

Method: each ADR decision was checked against the current source. The code, the
export table, and the roadmap ledger are the evidence; an ADR header or a prose
document is only a claim. Line numbers are in the audited tree at `0b55eed`.

Evidence commands used throughout:

- `git grep -n "fn SQLFetchScroll\|fn SQLExtendedFetch" sdk/src` →
  `sdk/src/odbc/ffi/statement.rs:1623,1649`
- `git grep -c '^SQL' sdk/abi-tests/exported-symbols.txt` → **88**
- `git grep -c '^SQL.*W$' sdk/abi-tests/exported-symbols.txt` → **26** — an
  undercount: four lines carry a trailing note (`SQLDriverConnectW direct`,
  `SQLExecDirectW direct`, `SQLColAttributeW direct`, `SQLGetInfoW direct`).
  The correct count is **30** wide symbols (`^SQL\S*W(\s|$)`), so D2 is a false
  positive and README's "30 wide" is right.
- `scripts/check-docs-export-surface.ps1` (the current docs/export-surface
  gate) counts the export list's symbol names ending in `W`: **88** exports and
  **30** wide, re-verified 2026-12-10.
- `git grep -n "connect_grpc" sdk/src/sidecar.rs` → `:42,51` (no `spawn`)
- `git grep -n "tonic" scripts/test.ps1` → `:119-121` (tonic required in the
  default tree)
- `git grep -n "^\s*grpc\s*=" -- '*/Cargo.toml'` → no feature definition
  (`scripts/test.ps1:131-135` asserts this)

## Summary

| ADR | Subject | Verdict | Status line |
|---|---|---|---|
| 0001 | One sidecar per environment, versioned envelope | partial — envelope and per-environment session implemented; process-lifetime decisions superseded by ADR 0007 §6 | refreshed |
| 0002 | IPC concurrency, timeouts, cancellation | implemented; §7 superseded by ADR 0007 §6 | refreshed |
| 0003 | ODBC object model and query pipeline | implemented, including descriptor field API and row-wise/array binding | refreshed |
| 0004 | Parameter values on execute | implemented | accurate |
| 0005 | Setup dialog and `SQLDriverConnect` prompting | implemented | accurate |
| 0006 | Descriptor field API, tranche 1 | implemented, including the set/record/copy/wide follow-ons | refreshed |
| 0007 | gRPC transport | implemented — gRPC is the only transport | refreshed |
| 0008 | gRPC authentication material | implemented; `ABORT_GRACE` retired by `7-grpc-abort-grace` | accurate; stale feature/`--grpc` bullets refreshed |
| 0009 | Data-source authentication | implemented | accurate |
| 0010 | Scrollable cursors, `SQLFetchScroll`, `SQLExtendedFetch` | implemented | refreshed |

## ADR 0001 — one sidecar per environment, versioned envelope

| Decision | Verdict | Evidence |
|---|---|---|
| 1. Process lifetime: spawn at environment allocation, host owns the child | **superseded** | The sidecar child-process path is gone: `sdk/src/sidecar.rs:42,51` has only `connect_grpc`; `sdk/src/supervisor.rs`, `sdk/src/ipc/frame.rs`, and the sidecar Job Object path are absent. The setup-provider Job Object remains (`sdk/src/platform.rs:731-909`, used at `sdk/src/setup_engine/provider.rs:243`). ADR 0007 §6 (`0007-grpc-transport.md:329-352`) records the removal. |
| 2. Wire protocol v1: versioned envelope | implemented | `proto/driver.proto:22-24` (`protocol_version` must be 1); `sdk/src/sidecar.rs:133,181-184` sends and validates it; `sdk/src/ipc/mod.rs:24-27`. |
| 3. Handshake and versioning | implemented | `hello` request/response in `proto/driver.proto:26,63-87`; capability bits at `:75-78,84-87`; `sdk/src/sidecar.rs:74-103`. |
| 4. Handle mapping and diagnostics | implemented | Opaque tokens in `sdk/src/odbc/handles/registry.rs`; per-handle diagnostics in `sdk/src/odbc/diag.rs` and `sdk/src/odbc/ffi/diagnostics.rs`. |
| 5. Configuration | partial/superseded | Registry-only discovery is implemented (`sdk/src/config.rs:137-198,361-380`); the pipe-specific `SidecarCommand`/`TransportType` values are ignored unknowns (`sdk/src/config.rs:333-334`; ADR 0007 §6). |
| 6. Samples and tests | implemented | Three samples and the harness target protocol v1; `sdk/src/ipc/mod.rs:29-42` is the dispatch table. |

The ADR's "Implementation phases" and Job Object consequence text
(`0001:201-231`) describe the pipe-era process design and are superseded by ADR
0007 §6; they are not current-facing and were not rewritten here.

## ADR 0002 — concurrency, timeouts, cancellation

| Decision | Verdict | Evidence |
|---|---|---|
| 1. One data request in flight per environment | implemented | `sdk/src/session.rs:48-57` (in-flight record and data slot); `sdk/src/odbc/handles/env.rs:113-128`. |
| 2. Per-request deadline | implemented | `sdk/src/session.rs:26-29` (each request carries its own deadline; a missed deadline cancels only that request). The source is now the ODBC timeout attribute (ADR 0007 decision 7). |
| 3. Reader/dispatcher and writer separation | implemented | `sdk/src/sidecar.rs:341,353` (writer and reader loops); `sdk/src/session.rs:4-7`. |
| 4. Out-of-band cancellation | implemented, transport-adjusted | `sdk/src/odbc/ffi/cancel.rs:21,40` exports `SQLCancel`/`SQLCancelHandle`; `proto/driver.proto:54-55,68,91-95`; capability gate `supports_cancel` at `:75,84`; `sdk/src/session.rs:19-20`. The cancel is an out-of-band unary call, not a same-pipe frame. |
| 5. Sidecar responsibilities | implemented | Mock plus the Rust, C# and Java sidecars implement capability negotiation and cancel; `test-harness/src/bin/mock_sidecar.rs`. |
| 6. Fetch stays pull/unary | implemented | `sdk/src/ipc/mod.rs:44-47`; page requests only when `has_more` (roadmap "Protocol notes"). |
| 7. Pipe is the only transport | **superseded** | The section says so inline at `0002:255-259`; ADR 0007 §6 removes the pipe and makes gRPC the only transport. |
| 8. Async execution out of scope | accurate | No async exports; `SQL_ATTR_ASYNC_ENABLE` accepts only off (`sdk/src/odbc/attributes.rs`). |
| 9. Sidecar lifetime and idle shutdown | **superseded** | No child process remains; `#22` is closed as option C. |

"Implementation status" (`0002:314-326`) already recorded that timeouts and
cancellation landed, but its sample and sidecar bullet were stale (it said all
samples advertise `supports_cancel=false`; the gRPC server SDK sets it true at
`crates/flex-odbc-server/src/service.rs:86`). That bullet and the Job Object
bullet were refreshed with the status line.

## ADR 0003 — object model, descriptors, query pipeline

| Decision | Verdict | Evidence |
|---|---|---|
| 1. Handle objects are the identity/lifetime layer | implemented | `sdk/src/odbc/handles/{registry,env,connection,statement}.rs`; registry tokens never dereferenced. |
| 2. Domain objects own behavior | implemented | `Cursor`/`ResultSet` in `sdk/src/odbc/result_set.rs:266,583`; conversion in `sdk/src/odbc/convert/`. |
| 3. Hybrid data representation | implemented | `proto/result.proto:13,21`, `proto/page.proto:18`, `proto/row.proto:13,22`. |
| 4. Thin FFI layer | implemented | `sdk/src/odbc/ffi/*` adapters delegate to handle/domain methods. |
| 5. Descriptors: minimal foundation now, field API with binding | implemented | Four implicit descriptors per statement (`sdk/src/odbc/handles/statement.rs:414-420`); field/record/copy exports at `sdk/src/odbc/ffi/statement.rs:6042,6226,6451,6533,6597`; row-wise/array binding in `sdk/src/odbc/attributes.rs:125-171`. |
| 6. Metadata reads the IRD; `SQLRowCount` interim | implemented | `SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute`/`SQLRowCount` at `sdk/src/odbc/ffi/statement.rs:2180,2231,2438,2658`; searched-DML counts now use `OperationResponse.affected_rows` (`proto/driver.proto:123`), so the "deferred" sentence at `0003:149-156` is superseded. |
| 7. Host SQL parse/rewrite deferred | accurate | SQL text is re-emitted; no parser/rewriter in `sdk/src`. |

## ADR 0004 — parameter values on execute

| Decision | Verdict | Evidence |
|---|---|---|
| 1. Values travel with execution | implemented | `proto/statement.proto:59,71` (both execute requests carry `parameters`). |
| 2. Number, SQL type, `Cell` | implemented | `proto/statement.proto:49`; `proto/row.proto:13,22`. |
| 3. Host converts C to SQL at execute | implemented | `sdk/src/odbc/convert/parameter.rs`. |
| 4. Data-at-execution and output parameters deferred | implemented — deferral superseded | Output and input/output binds carry `Parameter.input_output_type` and return `OperationResponse.output_parameters` (`proto/statement.proto:47-65`, `proto/driver.proto:93,106,189`; accepted at `sdk/src/odbc/ffi/statement.rs:1586-1597`, written back by `sdk/src/odbc/convert/parameter.rs:1219`); data-at-execution input is assembled host-side by `SQLParamData`/`SQLPutData` (`sdk/src/odbc/ffi/statement.rs:1094,1338`). Only the ODBC 3.8 streamed kinds remain `HYC00`. |
| 5. Bindings are host-local APD state | implemented | `sdk/src/odbc/handles/statement.rs:416`. |

Re-verified 2026-12-12 (finding F15): decision 4's deferral is superseded.
#479 shipped output and input/output parameter binds — the host sends
`Parameter.input_output_type`, gates them on the sidecar's
`supports_output_parameters`, and writes returned cells back through
`convert::parameter::write_output_parameters` — and #485 shipped
data-at-execution input through `SQLParamData`/`SQLPutData`. Line numbers in
this row and note are at base `c1a417c2`, the 2026-12-12 branch point. Only the ODBC 3.8
streamed kinds (`SQL_PARAM_INPUT_OUTPUT_STREAM`/`SQL_PARAM_OUTPUT_STREAM`) stay
`HYC00`. The `.claude/rules` half remains open in the 2026-12-12 deferred entry
(F15) and is covered by the queued proposal
`docs/agent-changes/rules-doc-sweep.md` (task `7-rules-doc-sweep`, "Docs: one
applyable rule-file sweep for the landed and in-flight slices").

## ADR 0005 — setup dialog and `SQLDriverConnect` prompting

| Decision | Verdict | Evidence |
|---|---|---|
| 1–4. Shared engine, v1 scope, declarative schema, generic dialog/provider | implemented | `sdk/src/setup_engine/engine.rs`, `setup/src/ffi.rs:29,50`, `sdk/src/setup_engine/schema.rs`, `sdk/src/setup_engine/provider.rs`, `sdk/src/setup_engine/dialog.rs`. |
| 5–8. Mode matrix, connect-time DSN resolution, completion semantics, persistence | implemented | `sdk/src/setup_engine/engine.rs` (`ModePolicy`); `sdk/src/setup_engine/registry.rs`; `driver_completion` handling at `sdk/src/odbc/ffi/connection.rs:196-238,1112`. |
| 9–11. Driver identity, packaging, testability | implemented | `sdk/src/config.rs`; setup DLL built and exported by `scripts/test.ps1:174-193`; scripted dialog in `sdk/src/setup_engine/engine.rs:211-218`. |
| 12. Deferrals | accurate | Database/schema enumeration and `ConfigDriver` remain deferred in `docs/deferred.md`. |
| 13. Win32 adapter placement | implemented | `sdk/src/setup_engine/dialog.rs`, `setup/src/confirm.rs`, `setup/src/installer.rs`. |

Status line is current (phases 1–4 implemented).

## ADR 0006 — descriptor field API, tranche 1

| Decision | Verdict | Evidence |
|---|---|---|
| 1. Implicit descriptors get statement-owned tokens | implemented | `sdk/src/odbc/handles/statement.rs:414-420`; `sdk/src/odbc/descriptor.rs`. |
| 2. `SQLGetDescField` is host-local and ANSI | implemented | Export at `sdk/abi-tests/exported-symbols.txt:46`; implementation in `sdk/src/odbc/ffi/statement.rs`. |
| 3. Field coverage bounded by the descriptor model | implemented | `sdk/src/odbc/descriptor.rs` and the field mapping in `sdk/src/odbc/ffi/statement.rs`. |
| 4. Error/return behavior follows the reference | implemented | Reference-derived handling in `sdk/src/odbc/ffi/statement.rs`; conformance tests under `test-harness/tests/`. |
| Out of scope this slice (set/record/copy/wide) | **landed since** | `SQLSetDescField` (`:6533`), `SQLSetDescFieldW` (export line 51), `SQLGetDescRec` (`:6226`), `SQLGetDescRecW` (export line 49), `SQLSetDescRec` (`:6451`), `SQLCopyDesc` (`:6597`), `SQLGetDescFieldW` (`:6042`). |

The Status line's "follow-on tasks" wording is stale and was refreshed; the
"Out of scope this slice" section stays as the tranche record.

## ADR 0007 — gRPC transport

| Decision | Verdict | Evidence |
|---|---|---|
| 1. `transport.type` selector; `ipc.mode` removed | **superseded by decision 6** | `ipc.mode` remains an ignored unknown; `TransportType` itself is now an ignored unknown (`sdk/src/config.rs:333-334`). |
| 1a. `ODBCINST.INI` driver key is the only source | implemented | `sdk/src/config.rs:137-198,361-414`; `DEVELOPMENT.md:57-77` (registry description, apart from the stale pipe keys). |
| 2. Message is the contract; frame prefix is pipe-only | **superseded** | No pipe codec remains; `sdk/src/ipc/grpc.rs:4-5` records that HTTP/2 frames the messages. |
| 3. Session fate on timeout: cancel the request, keep the session | implemented | `sdk/src/session.rs:26-29`; `sdk/src/sidecar.rs` timeout tests (`:585,615,713,754,812`). |
| 4. Trust boundary and security model | implemented | `sdk/src/transport.rs:242-264` (`validate_credentials`), `:287-308` (client plan), `:361` (token file). |
| 5. One environment, one session, one channel | implemented | `sdk/src/odbc/handles/env.rs:35-39`; `sdk/src/sidecar.rs:42,51`. |
| 6. gRPC is the only transport | implemented | `sdk/src/config.rs:333-334,361-414`; `scripts/test.ps1:119-121,131-135`; no `grpc` feature in any manifest. |
| 7. Deadlines from ODBC timeout attributes | implemented | `sdk/src/session.rs:26-29`; deadline sources in `sdk/src/odbc/attributes.rs`. |

Rust, C# and Java server SDKs are present (`crates/flex-odbc-server`,
`samples/csharp-sample/src/Server/GrpcConfig.cs`,
`samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcConfig.java`).
The Status line and the "gRPC-only, queued and split" bullet
(`0007:498-504`) said the pipe was still the default and the feature gate still
existed; both were refreshed. Decision 1's old selector text remains as the
historical decision and is explicitly superseded by decision 6.

## ADR 0008 — gRPC authentication material

| Decision | Verdict | Evidence |
|---|---|---|
| 1. Property keys and applicability | implemented | `sdk/src/config.rs:62` (`GrpcAuthKeys`), `:33` (`TransportEndpoint`). |
| 2. Server authentication and mutual TLS | implemented | `sdk/src/transport.rs:242-264`; `crates/flex-odbc-server/src/config.rs:18`. |
| 3. Bearer token: file source only | implemented | `sdk/src/transport.rs:361-362`; `sdk/src/config.rs` key parsing. |
| 4. Endpoint scheme and local-versus-remote defaults | implemented | `sdk/src/transport.rs:16-183,242-264`. |
| 5. Failure SQLSTATE mapping | implemented | Authentication errors in `sdk/src/transport.rs` and connect handling in `sdk/src/odbc/ffi/connection.rs`. |
| 6. Abort unblocks the receive | implemented (backstop retired) | `GrpcAbort::abort` enqueues `IpcError::Aborted` on the result channel (`sdk/src/ipc/grpc.rs`); the reader discards it and keeps receiving (`sdk/src/sidecar.rs`); no watchdog code exists or is needed. |
| 7. Secret handling and redaction | implemented | `sdk/src/secret.rs`; redacted `Debug` in `crates/flex-odbc-server/src/config.rs`. |
| 8. No second transport, no anonymous fallback | implemented | Loopback still requires a credential (`sdk/src/transport.rs:242-264`). |
| 9. Deferred list | accurate | `docs/deferred.md` matches decisions 9's items. |

Status line is current. Its implementation-status bullets repeated the ADR 0007
`grpc` feature and `--grpc` wording and were refreshed with the same evidence:
no feature exists (`scripts/test.ps1:119-135`) and the samples reject `--grpc`
(`samples/rust-sample/src/grpc.rs:330`).

## ADR 0009 — data-source authentication

| Decision | Verdict | Evidence |
|---|---|---|
| 1. Credential families and inference | implemented | `sdk/src/odbc/auth.rs:116,262`. |
| 2. Secret sources and precedence | implemented | `sdk/src/odbc/auth.rs:331,425` (file/env/literal), `sdk/src/secret.rs`. |
| 3. `AuthMaterial` wire shape | implemented | `proto/auth.proto:16`; `proto/connection.proto:20`. |
| 4. Auth-config exchange | implemented | `proto/driver.proto:52,67,76-77`; `sdk/src/odbc/auth.rs:545,558`. |
| 5. OAuth2 configuration surface | implemented | `sdk/src/oauth/config.rs`. |
| 6. Acquisition, cache, refresh | implemented | `sdk/src/oauth/{discovery,token,cache,http}.rs`. |
| 7. Interactive flow and `NOPROMPT` | implemented | `sdk/src/oauth/{interactive,browser}.rs`; `sdk/src/odbc/ffi/connection.rs:238`. |
| 8. SQLSTATE mapping | implemented | `sdk/src/odbc/auth.rs` errors and connect mapping in `sdk/src/odbc/ffi/connection.rs`. |
| 9. Secret handling and redaction | implemented | `sdk/src/secret.rs`; auth diagnostics in `sdk/src/odbc/auth.rs`. |
| 10. Deferred list | accurate | `docs/deferred.md` Phase 8 section. |

Status line is current.

## ADR 0010 — scrollable cursors

| Decision | Verdict | Evidence |
|---|---|---|
| 1. Forward-only default plus static cursor | implemented | `sdk/src/odbc/attributes.rs:342-435`; `sdk/src/odbc/info.rs:136-156`. |
| 2. Cursor attributes and consistency | implemented | `sdk/src/odbc/attributes.rs:194-436,509-511`. |
| 3. Static snapshot with position-addressed pages | implemented | `proto/statement.proto:61-63,73-75,83`; `proto/page.proto`; `proto/driver.proto:78`. |
| 4. Orientation resolution stays in the host | implemented | `sdk/src/odbc/ffi/statement.rs:1615-1680` (`fetch_rowset`). |
| 5. Rowset, status, rows-fetched semantics | implemented | Same fetch engine; block-rowset handling in `sdk/src/odbc/result_set.rs`. |
| 6. `SQLFetchScroll` entrypoint | implemented | `sdk/src/odbc/ffi/statement.rs:1623`; export table line 41. |
| 7. `SQLExtendedFetch` ODBC 2.x contract | implemented | `sdk/src/odbc/ffi/statement.rs:1649`; export table line 42. |
| 8. `SQLGetInfo` values | implemented | `sdk/src/odbc/info.rs:136-156`. |
| 9. Memory bounds and failure | implemented | `row_limit`/`start_row` on the wire (`proto/statement.proto:63,75,83`) and the host page bounds. |
| 10. Deferred list | accurate | `docs/deferred.md` Phase 9 items. |
| 11. Roadmap amendment | implemented | Phase 9 exists in `docs/roadmap.md:409-411,782`. |

The Status line ("No implementation yet") and the "Queued, in order" bullets
(`0010:599-604`) were stale and were refreshed.

## Documentation drift

"Deferred" meant the file was outside the task's `touches` or was a `.claude/`
rule the brief protected; the finding was recorded for a follow-up docs pass.
**That pass landed on 2026-12-09, and D1–D21 are now closed.** The disposition
column records where each item was fixed; D2's stale claim was the audit's own
undercount, not a document defect. D2 and D17 were re-verified against the
export-surface gate on 2026-12-10.

| ID | File:line | Stale claim | Code evidence | Disposition |
|---|---|---|---|---|
| D1 | `README.md:32-41,50-51` | 4-byte framing over stdin/stdout, pipe default, `grpc` feature build | `sdk/src/ipc/mod.rs:1-4`, `sdk/src/config.rs:333-334`, `scripts/test.ps1:119-121` | fixed in the 2026-12-09 docs closeout |
| D2 | `README.md:17` | "30 wide `SQL...W` forms" | **false positive:** the export table has 30 wide symbols; the audit's `^SQL.*W$` regex missed four annotated lines. README is correct | resolved 2026-12-10: re-verified 88 exports / 30 wide with the export-surface gate; README's count is correct, no numeric change (the counting rule was added) |
| D3 | `BUILD.md:3-16,63-94,204-245,366-374` | spawns a sidecar process; `SidecarCommand`, `TransportType`, `IpcTimeoutMs`; `--features grpc` | gRPC-only code; tonic always built; no feature | fixed in the 2026-12-09 docs closeout |
| D4 | `BUILD.md:58-60` | required `dm-tier` check name | already recorded open in `docs/deferred.md` (2026-12-08 "Stale `dm-tier` references") | fixed in the 2026-12-09 docs closeout |
| D5 | `DEVELOPMENT.md:19-22` | pipe framing, `src/supervisor.rs`, feature-gated gRPC client | `supervisor.rs` absent; `sdk/src/ipc/mod.rs:56` (`pub mod grpc;`, ungated) | fixed in the 2026-12-09 docs closeout |
| D6 | `DEVELOPMENT.md:67-72,106` | config keys include `SidecarCommand`, `TransportType`, `IpcTimeoutMs` | `sdk/src/config.rs:333-334` treats them as unknown | fixed in the 2026-12-09 docs closeout |
| D7 | `DEVELOPMENT.md:325,346-355` | gRPC tier is feature-gated; `--grpc` names a missing feature | `test-harness/tests/cli_usage.rs:8-14` asserts `--grpc` is rejected | fixed in the 2026-12-09 docs closeout |
| D8 | `DEVELOPMENT.md:850` | "`SQLCancel`/`SQLCancelHandle` (not exported yet)" | `sdk/src/odbc/ffi/cancel.rs:21,40`; export table lines 38-39 | fixed in the 2026-12-09 docs closeout |
| D9 | `DEVELOPMENT.md:853-855` | Windows Job Object / idle sidecar reuse | process path removed by ADR 0007 §6 | fixed in the 2026-12-09 docs closeout |
| D10 | `DEVELOPMENT.md:937-944` | 4-byte framing, spawn at `SQLAllocEnv`, `ipc.timeout.ms` cancel frame | gRPC-only code; `sdk/src/session.rs:26-29` | fixed in the 2026-12-09 docs closeout |
| D11 | `CLAUDE.md:13-15,94,210-221` | "length-prefixed protobuf on stdin/stdout"; only `pipe` implemented; spawn/kill/reap at ENV alloc/free | `sdk/src/ipc/mod.rs:1-4`; `sdk/src/config.rs:400-414`; `sdk/src/sidecar.rs:42,51` | fixed in this PR (`CLAUDE.md`) |
| D12 | `docs/grpc-deployment.md:4,14,19-31,50-54,262,275-278` | default build is pipe-only; enable with `--features grpc`; `SidecarCommand`/`IpcTimeoutMs`/`TransportType=pipe` | gRPC-only code; no feature | fixed in the 2026-12-09 docs closeout |
| D13 | `docs/architecture/agreed-findings.md:3,35-58,146` | pipe-era evidence (`frame.rs`, `supervisor.rs`), "remote transport … not an `ipc.mode`" | those files are gone; the document is explicitly a 2026-12-05 snapshot at `390d45d` | fixed 2026-12-11: `agreed-findings.md:3-8` is a 2026-12-10 re-run; no pipe-era text remains |
| D14 | `docs/architecture/grpc-runtime-spike.md:3-12` | "no implementation is committed" | implementation is committed; the document is a dated spike | historical; no change |
| D15 | `.claude/rules/wire-protocol.md:18,64-66,76-77,88-91` | 4-byte framing, process spawn/reap, `ipc.timeout.ms`, pipe writer | gRPC-only code | fixed in this PR (`.claude/rules/wire-protocol.md`) |
| D16 | `.claude/rules/odbc-behavior.md:34,59-61,163,268-269,403-404,453,492` | sixteen wide entrypoints; cancel kills the sidecar; descriptor access not implemented; row-wise/array binding deferred; 55 exports; "Only `SQLForeignKeys` remains"; `SQLPrimaryKeysW` is Phase 5 | 30 wide, 88 exports; descriptor and row-wise/array exports/code landed; `SQLForeignKeys` and `SQLPrimaryKeysW` are exported; a missed deadline keeps the session | fixed in this PR (`.claude/rules/odbc-behavior.md`) |
| D17 | `docs/roadmap.md:11` | 86 exported entrypoints | export table has 88 | resolved 2026-12-10: the roadmap states 88, re-verified against the export table; fixed in the 2026-12-09 docs closeout |
| D18 | `docs/roadmap.md:47` | descriptor field access and row-wise/array binding remain pending | exports and `attributes.rs` | fixed in the 2026-12-09 docs closeout |
| D19 | `docs/roadmap.md:409-411` | scrollable cursors and `SQLExtendedFetch` are queued | `statement.rs:1623,1649` | fixed in the audit PR (Phase 9 narrative updated) |
| D20 | `docs/roadmap.md:486-496` | remote/gRPC transport queued; read timeouts/cancel "landed" with sample hooks deferred to gRPC | gRPC is the only transport; cancellation exported | fixed in the 2026-12-09 docs closeout |
| D21 | `docs/deferred.md:3038-3044,3114-3118,3140-3143` | says every spawned sidecar is in a Job Object and #22's follow-up is open; says a default build has no gRPC transport and needs the `grpc` feature; says `SQLFreeHandle(ENV)` kills/reaps the child; says fetch is "when implemented" | the sidecar process is gone (`sdk/src/sidecar.rs:42,51`); tonic is always built (`scripts/test.ps1:119-121`); fetch is implemented (`sdk/src/odbc/ffi/statement.rs:1600`) | fixed in the 2026-12-09 docs closeout (the affected bullets were rewritten) |
| D22 | `docs/queue-lanes.md`, `docs/queue-progress.md` | scheduler mechanics only | no transport or driver-behavior claim contradicts the code | current |
| D23 | `docs/architecture/code-map.md`, `docs/architecture/design-review.md` | listed as audit inputs | both are untracked and absent from this checkout (`git ls-files` gives no output) | not-reproduced 2026-12-11: both now exist on disk but remain untracked/ignored; still not audited |

## Changes in this PR

- Added this audit.
- Refreshed the stale ADR status text for 0001, 0002, 0003, 0006, 0007,
  0008, and 0010: headers plus directly stale implementation-status bullets
  (the ADR 0002 sample/Job Object bullets, ADR 0007's feature/`--grpc`/queued
  bullets, ADR 0008's feature/`--grpc` bullets, and ADR 0010's queued bullets).
  Decision bodies were not rewritten, with one clarification: ADR 0007 decision
  6 now says the sidecar Job Object is deleted while the setup-provider Job
  Object remains.
- Refreshed the roadmap ledger rows that the code contradicts: Phase 5 (slice
  2b landed), Phase 7 (gRPC-only and all three server SDKs landed; the stale
  deferred cell no longer lists the SDKs), Phase 9
  (`SQLFetchScroll`/`SQLExtendedFetch` implemented), and the Phase 9 narrative
  paragraph that the row would otherwise contradict.
- Left `README.md`, `BUILD.md`, `DEVELOPMENT.md`, `CLAUDE.md`,
  `docs/grpc-deployment.md`, the architecture snapshots, and the `.claude/rules`
  files unchanged: they are outside this task's `touches` or are
  harness-guarded. The rows still marked "deferred" are the backlog for the
  slice-5 current-facing docs pass.

No new ambiguity needed a `docs/deferred.md` entry: every drift item has a
direct code contradiction. The stale `docs/deferred.md` transport bullets in
D21 belong to the same slice-5 pass.

---

# Documentation-versus-code audit — round 2 (2026-12-11)

Base: `main` @ `2dd69eb`, working tree clean; replayed onto `e021e7fd` for the
PR, where the test-count table (D31) was regenerated, D35 was reconciled with
the newer `SQL_CA2_CRC_EXACT` text, and the residual `.claude/rules` drift
found on the newer base (D43–D45) was added and fixed. Inputs:
`docs/architecture/doc-map.md` (416 claims, C1–C416) and
`docs/architecture/doc-review.md` (Stage 2). Scope: the current-facing
documents in the cartographer's scope, including ADR 0011 (Proposed) and the
documents round 1 did not audit in depth (`docs/conformance-matrix.md`,
`docs/odbc-support.md`, `docs/odbcinst-config-plan.md`,
`docs/ai-assisted-development.md`, `docs/sidecar-guide.md`). Docs only; no
driver, wire, sample, or test code was changed.

Counts: **0 carried open, 0 closed this run, 22 new, 0 disputed** — 20
doc-behind, 2 ambiguous, 0 code issues. All 23 prior findings were re-verified:
20 fixed, D14 historical, D22 current, D23 not-reproduced (the two snapshots
now exist on disk but remain untracked and not audited). The counter-round
accepted 18 of the 19 findings from stages 1–2; D38 was reclassified from
doc-behind to ambiguous by agreement of both agents. D43–D45 were found while
reconciling this branch onto `e0226de2` and are fixed here too. No high or
medium finding was withdrawn or left disputed, and no code finding was
accepted, so no task was queued.

## Doc updates applied

| ID | Doc file:line | Stale claim | Code evidence | Fix applied |
|---|---|---|---|---|
| D24 | `README.md:46-51` | secrets come from a file, an environment variable, or a literal | `sdk/src/odbc/auth.rs:303-314` (`REMOVED_KEYS`); `BUILD.md:152-162` | states literal connection-string values; the removed file/env/placement keys are `IM001` |
| D25 | `docs/sidecar-guide.md:154-165,256-284` | "all four" capabilities; the operation table omits `refresh_auth` | `proto/driver.proto:53-55,71,83,93`; `sdk/src/odbc/ffi/env.rs:164-183` | "all five"; added `supports_auth_refresh` and `refresh_auth` rows with the 37/15 ids |
| D26 | `.claude/rules/wire-protocol.md:25-36,70-76` | envelope and capability lists omit `refresh_auth`/`supports_auth_refresh` | `proto/driver.proto:53-55,71,83,93` | added `refresh_auth = 37`, `Response.refresh_auth = 15`, and `supports_auth_refresh`; states the both-peers gate |
| D27 | `.claude/rules/odbc-behavior.md:264-278` | `SQLRowCount` rule omits `affected_rows_unavailable` | `proto/driver.proto:130`; `sdk/src/odbc/ffi/statement.rs:114-138` | added the `-1`/`UNKNOWN_ROW_COUNT` path |
| D28 | `.claude/rules/odbc-behavior.md:605-606` | `SQL_ATTR_CP_MATCH` setter returns `HY092` | `sdk/src/odbc/ffi/env.rs:348-357` | getter and setter are both `HYC00` |
| D29 | `docs/deferred.md:572-594`; `docs/adr/0009-data-source-auth.md:1021,1366-1381,1400-1401` | token-response fields "implementation pending"/"not yet landed" | `proto/auth.proto:104-121`; `sdk/src/oauth/config.rs:10,61-111`; `test-harness/tests/oauth_flows.rs:2849,2946` | status changed to implemented/landed with evidence |
| D30 | `BUILD.md:75-76` | the driver key is the fixed constant `flex-odbc` | `sdk/src/config.rs:29-30,134-135,224-300` | key follows `lpszDriver`/`DRIVER`/the DSN's `Driver=`, with `flex-odbc` as fallback |
| D31 | `DEVELOPMENT.md:310-376` | stale test counts and a missing-file list | measured at `e021e7fd` during the PR replay | table regenerated (871/22/140, ABI 102, 155 C#, 135 Java); omitted files added, including `statement_close_cursor_release`, `statement_diag_cursor_row_count`, and `statement_more_results` |
| D32 | `docs/sidecar-guide.md:445-446` | `SQLDisconnect` reports `08S01` for any request error | `sdk/src/odbc/ffi/connection.rs:729-772` | reply status, `HYT01`, and `08S01` only for non-server transport failure |
| D33 | `docs/sidecar-guide.md:372-380,423-425` | `OperationResponse` omits `affected_rows_unavailable` | `proto/driver.proto:130`; `statement.rs:124-127` | field added and the `-1` outcome stated |
| D34 | `docs/sidecar-guide.md:537-540` | `-Register` still requires `-TlsCa` | `scripts/build-sdk.ps1:8-44` | states the current registration surface and system trust |
| D35 | `docs/odbc-support.md:80` | `SQL_GETDATA_EXTENSIONS` is cursor-gated | `sdk/src/odbc/info.rs:227` | host-local; only the cursor surface is capability-gated |
| D36 | `docs/grpc-deployment.md:396-399` | the wire rule still describes the pipe wire | `.claude/rules/wire-protocol.md:18-24` | stale follow-up bullet deleted (D26 fixed the remaining omission) |
| D37 | `docs/ai-assisted-development.md:64,233-241,338,356-357` | seven agents, `test.ps1` as the gate, 3,300 lines, ten ADRs, two skills | `.claude/agents` (9), `.claude/skills` (4), `docs/adr` (11), `scripts/gate.ps1` | counts and the gate command corrected |
| D39 | `docs/odbcinst-config-plan.md:11-12,36-39` | spawns the sidecar; pre-gRPC key set; fixed driver name | no process spawn; `sdk/src/config.rs:224-300` | superseded note added and the three passages corrected |
| D40 | `docs/roadmap.md:11-24` | the 88-entrypoint list omits three catalog families and a `W` marker | `sdk/abi-tests/exported-symbols.txt:70-85` | added `SQLSpecialColumns(W)`, `SQLTablePrivileges(W)`, `SQLColumnPrivileges(W)`, and `SQLProcedureColumns(W)` |
| D42 | `DEVELOPMENT.md:975-980` | stale `.claude/` agent and skill list | `.claude/agents` (9), `.claude/skills` (4) | lists the cartographer/evaluator agents and the four skills |
| D43 | `.claude/rules/wire-protocol.md:25-38,56-59` | the envelope omits `set_attribute = 38`, `get_attribute = 39`, `free_cursor = 40`, and `more_results = 41`; the reply list omits `attribute = 16`; the host-sent prose omits all of them | `proto/driver.proto:59-66,80,129-159`; `proto/statement.proto:91-110`; `sdk/src/odbc/ffi/statement.rs:82-121,860-961`; `sdk/src/odbc/ffi/common.rs:188-357` | listed the four requests and the `attribute` reply, added their contracts, and named them in the host-sent list |
| D44 | `.claude/rules/odbc-behavior.md:140-158,454-457` | both close paths are called host-local; there is no `SQLMoreResults` bullet; `SQLGetFunctions` says 60 supported ids and 88 exported symbols | `sdk/src/odbc/ffi/statement.rs:82-121,860-961`; `sdk/src/odbc/functions.rs:127`; `sdk/abi-tests/exported-symbols.txt` (89) | both close paths send `free_cursor` when a cursor is open; added the `SQLMoreResults`/batch `SQLRowCount` contract; counts are 61 ids and 89 symbols |
| D45 | `.claude/rules/odbc-behavior.md:326-386` | statement and connection attributes are called host-local; the host-owned list wrongly rejects a non-zero query timeout; the landed ADR 0012 pass-through is absent | `sdk/src/odbc/attributes.rs:1-22,208-232,290-478`; `sdk/src/odbc/ffi/statement.rs:6132-6219`; `sdk/src/odbc/ffi/connection.rs:1761-1803`; `docs/conformance-matrix.md:111,113` | both entrypoints state the ADR 0012 split: the host-owned set and gates, raw-id `set_attribute`/`get_attribute` forwarding, and the sidecar-owned policy and error mapping |

`docs/deferred.md` was also updated to close the two entries this round fixed
(the wire-rule `refresh_auth` item and the sidecar-guide `-TlsCa` item), plus
the four open `.claude/rules` follow-ups D43–D45 resolve (statement and
connection attribute pass-through, `free_cursor`, and `SQLMoreResults`/batch
text). The bare-value half of the second wire-rule entry remains open.

## Code issues (accepted)

None. No code-deviation finding survived verification; the two ambiguous
findings below are questions, not accepted code issues.

## Ambiguous — human decision required

### D38 — is `REG_EXPAND_SZ` part of the driver-key contract?

- **Document:** `BUILD.md:84` and `DEVELOPMENT.md:66-67` say every value is
  `REG_SZ`; ADR 0007 decision 1a (`docs/adr/0007-grpc-transport.md:82,119`)
  says `REG_SZ`.
- **Code:** `sdk/src/platform.rs:832-858` accepts and expands `REG_EXPAND_SZ`;
  `docs/sidecar-guide.md:473-519` documents both.
- **Question:** Is `REG_EXPAND_SZ` part of the supported driver-key contract
  (then ADR 0007 decision 1a and BUILD/DEVELOPMENT must say so), or is `REG_SZ`
  the contract and `sdk/src/platform.rs:832-858` the defect?
- **Status:** both agents agreed on `ambiguous`; no document edit was applied.

### D41 — does ADR 0003 require a distinct `Query` type?

- **Document:** `docs/adr/0003-odbc-object-model.md:66-89` (decision 2) names a
  `Query` object that owns the SQL text and the Direct/Prepared/Executed
  lifecycle; `CLAUDE.md:259-264` repeats the claim.
- **Code:** there is no `Query` type in `sdk/src`; `Statement` holds the
  prepared state (`sdk/src/odbc/handles/statement.rs:391,405-412,603-706`).
  `ResultSet`, `Cursor`, and `Descriptor` exist.
- **Question:** Does ADR 0003 decision 2 require a distinct `Query` type, or is
  the prepared/executed state on `Statement` an acceptable implementation? If a
  type is required, the smallest fix is to extract the query state into a
  `Query` owned by `Statement`; if not, mark the ADR wording as design intent.
- **Status:** both agents agreed on `ambiguous`; no document edit was applied.

## Withdrawn (low, with evidence)

None. No finding was withdrawn.

## Rejected / historical

- D14 remains historical: `docs/architecture/grpc-runtime-spike.md:3-5` is an
  explicitly dated 2026-12-07 spike; no action.
- No finding was rejected.

## Not audited

The dated snapshots and frozen artifacts listed in round 1 stay out of scope:
`docs/architecture/grpc-runtime-spike.md`, `docs/claude-code-token-tuning*.md`,
`docs/security-review.md`, `docs/ipc-spine-fixes-plan.md`,
`docs/setup-dialog-plan.md`, `docs/architecture/agreed-findings.md`,
`docs/test-specs/**`, `test-data/**`, and `tools/sqlserver-baseline/**`.
`docs/architecture/code-map.md` and `design-review.md` remain untracked and
ignored (D23).

## Suggested order

1. **D38 and D41** — human decisions; they gate any follow-up.
2. **D24 and D25** — high-severity user-facing contracts; fixed this round,
   verify in review.
3. **D26–D34, D39** — medium and low drift; fixed this round.
4. **D35–D37, D40, D42** — low counts, wording, and file lists; fixed this
   round.
5. **D43–D45** — the residual `.claude/rules` drift on the newer base; fixed
   this round and closes the matching `docs/deferred.md` follow-ups.

## Changes in this round

- Applied the 20 accepted doc-behind fixes across `README.md`, `BUILD.md`,
  `DEVELOPMENT.md`, `docs/adr/0009-data-source-auth.md`,
  `docs/ai-assisted-development.md`, `docs/deferred.md`,
  `docs/grpc-deployment.md`, `docs/odbc-support.md`,
  `docs/odbcinst-config-plan.md`, `docs/roadmap.md`,
  `docs/sidecar-guide.md`, `.claude/rules/odbc-behavior.md`, and
  `.claude/rules/wire-protocol.md`.
- Re-verified D1–D23; D13 is now fixed and D23 is not-reproduced (both
  snapshots exist on disk but remain untracked).
- Added D43–D45 for the `.claude/rules` drift that the newer `e0226de2` base
  exposed, fixed all three, and closed the four matching `docs/deferred.md`
  entries.
- Updated both audit skills and `scripts/audit.ps1` so an audit commits its
  tracked deliverable and doc edits after a passing guard (workflow change
  requested alongside this round).
- Changed no source code, test, spec, baseline, or configuration.

---

# Documentation-versus-code audit — round 3 (2026-12-11)

Base: `main` @ `dd801a79`, working tree clean. Inputs:
`docs/architecture/doc-map.md` (691 claims, C1–C691) and
`docs/architecture/doc-review.md` (stage 2). Scope: the current-facing
documents in the cartographer's scope, including ADRs 0011–0014, the
`.claude/agents`, `.claude/commands`, and `.claude/skills` files, and the
sample/tooling READMEs. Docs only; no driver, wire, sample, or test code was
changed.

Counts: **2 carried open (D38, D41), 0 closed this run, 7 new, 0 newly
disputed** — 7 doc-behind, 0 code issues; D14 remains historical. All 45 prior
findings were re-verified: 40 fixed/resolved, D14 historical, D22 current,
D23 not-reproduced, and D38/D41 still ambiguous (carried). The counter-round
accepted all seven new findings and corrected the D48 README wording (the idle
test is SDK-conformance, not a `--replay` scenario). No high or medium finding
was withdrawn or left disputed, and no code finding was accepted, so no task
was queued.

Resolved after the round (2026-12-12): D38 and D41 — see the Decision record at
the end of this document.

## Prior findings (D1–D45)

| ID | Status | Evidence |
|---|---|---|
| D1 | fixed | `README.md:35-46` is gRPC/TLS only. |
| D2 | fixed | `sdk/abi-tests/exported-symbols.txt` has 89 SQL symbols, 30 wide. |
| D3 | fixed | `BUILD.md:85-108` lists the stale keys as ignored unknowns. |
| D4 | fixed | `BUILD.md:67` keeps the `dm-tier` check; `.github/workflows/ci.yml:377` defines it. |
| D5 | fixed | No `sdk/src/supervisor.rs`; `sdk/src/ipc/mod.rs` declares gRPC ungated. |
| D6 | fixed | `DEVELOPMENT.md:73-74` treats the three stale keys as ignored. |
| D7 | fixed | `DEVELOPMENT.md:376` rejects `--grpc`; `test-harness/tests/cli_usage.rs` exists. |
| D8 | fixed | `SQLCancel`/`SQLCancelHandle` at `exported-symbols.txt:39-40`. |
| D9 | fixed | No sidecar Job Object or reuse text remains; the idle-status drift is D48. |
| D10 | fixed | No 4-byte framing or spawn-at-alloc text. |
| D11 | fixed | `CLAUDE.md:234-238` describes the channel lifecycle. |
| D12 | fixed | `docs/grpc-deployment.md` is gRPC-only. |
| D13 | fixed | `docs/architecture/agreed-findings.md:3,10` is the 2026-12-10 re-run. |
| D14 | historical | `docs/architecture/grpc-runtime-spike.md:3-5` is a dated 2026-12-07 spike. |
| D15 | fixed | `.claude/rules/wire-protocol.md:18-24` states no frame prefix. |
| D16 | fixed | `.claude/rules/odbc-behavior.md:15-44` lists 30 wide forms; counts 30/89. |
| D17 | fixed | `docs/roadmap.md:11` states 89 entrypoints. |
| D18 | fixed | `docs/roadmap.md:11-25` includes descriptor and row-wise/array work. |
| D19 | fixed | `docs/roadmap.md:488-490` records Phase 9 implemented. |
| D20 | fixed | `docs/roadmap.md:902` records gRPC-only Phase 7. |
| D21 | fixed | Pipe-era transport bullets are gone; `docs/deferred.md:4696` is pre-quoting. |
| D22 | current | Queue docs describe tooling mechanics only; no driver/transport contradiction. |
| D23 | not-reproduced | `git ls-files docs/architecture/code-map.md docs/architecture/design-review.md` returns nothing. |
| D24 | fixed | `README.md:49-51`; `sdk/src/odbc/auth.rs:303-314`. |
| D25 | fixed | `docs/sidecar-guide.md:166,177,331`. |
| D26 | fixed | `.claude/rules/wire-protocol.md:31-32,75,90-98`. |
| D27 | fixed | `.claude/rules/odbc-behavior.md` `SQLRowCount` carries `affected_rows_unavailable`/`-1`. |
| D28 | fixed | `sdk/src/odbc/ffi/env.rs:236-243,291-295` return `HYC00`. |
| D29 | fixed | `docs/deferred.md:638` resolved; `docs/adr/0009-data-source-auth.md:1382`. |
| D30 | fixed | `BUILD.md:75-77` key follows `lpszDriver`/`DRIVER`/DSN `Driver=`. |
| D31 | fixed (re-drifted) | The round-2 table is present; new staleness is D49. |
| D32 | fixed | `docs/sidecar-guide.md:518-522`. |
| D33 | fixed | `docs/sidecar-guide.md:450,497`. |
| D34 | fixed | `scripts/build-sdk.ps1:12-63` has no `-TlsCa`. |
| D35 | fixed | `docs/odbc-support.md:81`. |
| D36 | fixed | `docs/grpc-deployment.md` has no pipe-wire bullet. |
| D37 | fixed (partial) | Nine agents, four skills, `gate.ps1`; new counts are D51/D52. |
| D38 | decided | `REG_EXPAND_SZ` is supported; docs updated 2026-12-12 (Decision record). |
| D39 | fixed | `docs/odbcinst-config-plan.md:9-11` carries the superseded note. |
| D40 | fixed | `docs/roadmap.md:22-24` lists the four catalog families with `W`. |
| D41 | decided | No distinct `Query` type; `Statement`-owned lifecycle; ADR 0003 amended 2026-12-12 (Decision record). |
| D42 | fixed | `DEVELOPMENT.md:1022-1026` lists the cartographer/evaluator agents and four skills. |
| D43 | fixed | `.claude/rules/wire-protocol.md:31-34,40,58-76`. |
| D44 | fixed | `.claude/rules/odbc-behavior.md` closes both paths with `free_cursor`, has the `SQLMoreResults` bullet, and uses 61 ids/89 symbols. |
| D45 | fixed | `.claude/rules/odbc-behavior.md` states the ADR 0012 split for both attribute entrypoints. |

## Doc updates applied

| ID | Doc file:line | Stale claim | Code evidence | Fix applied |
|---|---|---|---|---|
| D46 | `docs/sidecar-guide.md:490-493` | an absent `Result` on a catalog call means no columns | `sdk/src/odbc/ffi/statement.rs:58-76` (`install_catalog_reply`) posts `HY000` and returns `SQL_ERROR` | split the sentence: prepare/execute means no columns; a catalog call is malformed and `SQL_ERROR`/`HY000`; a missing `Page` with a present `Result` is a valid empty first page |
| D47 | `docs/conformance-matrix.md:165-167` | malformed-success catalog replies are "not yet hardened" | `sdk/src/odbc/ffi/statement.rs:58-76`; `docs/deferred.md:1847-1874` resolves it 2026-12-11 | removed the stale reference cross-check bullet |
| D48 | `README.md:106`; `DEVELOPMENT.md:996-998`; `CLAUDE.md:237-238` | idle channel reuse/shutdown (#22) is not covered / is a follow-up | `sdk/src/config.rs:33-38,428-432`; `sdk/src/odbc/handles/channel.rs`; `test-harness/tests/grpc_idle_reuse.rs`; `docs/roadmap.md:571-581,902` | README says it is covered by the SDK conformance tier, not `--replay`; removed the DEVELOPMENT "not covered" bullet; CLAUDE follow-ups now Linux (#4) and async only |
| D49 | `DEVELOPMENT.md:314,316,370,379,380` | test counts 871/140/55/168/135 | measured at `dd801a79`: 880 / 143 / 61 / 169 / 140; ABI 134 and setup 22 unchanged | table regenerated |
| D50 | `tools/client-simulator/README.md:177` | ANSI exports "53 of 82" | `sdk/abi-tests/exported-symbols.txt`: 89 symbols, 59 not ending `W`, 16 `direct` | "(59 of 89)"; the 16 is unchanged |
| D51 | `docs/ai-assisted-development.md:358` | "eleven ADRs" | `docs/adr/` has 14 files (0001–0014) | "fourteen ADRs" |
| D52 | `docs/ai-assisted-development.md:340` | "about 3,900 lines" | `scripts/queue-runner.ps1` is 4,379 non-blank lines (4,749 total); `queue-planner.ps1` is 85 | "about 4,400 lines" |

## Code issues (accepted)

None. Neither stage classified a code-deviation finding; D38 and D41 are
questions, not accepted code issues. No task was queued.

## Disputed — human decision required (resolved 2026-12-12)

### D38 — is `REG_EXPAND_SZ` part of the driver-key contract?

- **Document:** `BUILD.md:85` and `DEVELOPMENT.md:68` say every value is
  `REG_SZ`; ADR 0007 decision 1a (`docs/adr/0007-grpc-transport.md:82,119`)
  says `REG_SZ`.
- **Code:** `sdk/src/platform.rs:832,854` accepts and expands `REG_EXPAND_SZ`;
  `docs/sidecar-guide.md:554-555` documents both.
- **Question:** Is `REG_EXPAND_SZ` part of the supported driver-key contract
  (then ADR 0007 decision 1a and BUILD/DEVELOPMENT must say so), or is `REG_SZ`
  the contract and `sdk/src/platform.rs:832-858` the defect?
- **Status (2026-12-12):** decided — `REG_EXPAND_SZ` is part of the contract.
  The host accepts `REG_SZ` and `REG_EXPAND_SZ` for every recognized string
  value and expands `%VAR%` references; an unresolved reference stays as
  written, an empty value (including one that expands to empty) is absent, and
  any other registry type is `IM001` (`sdk/src/platform.rs:811-859`,
  `sdk/src/error.rs:99-120`). `BUILD.md`, `DEVELOPMENT.md`, ADR 0007, ADR 0008,
  and `docs/grpc-deployment.md` now say so; no code change. See the Decision
  record.

### D41 — does ADR 0003 require a distinct `Query` type?

- **Document:** `docs/adr/0003-odbc-object-model.md:29` says there is no
  `Query` object, while `:66-89` (decision 2) names one that owns the SQL text
  and the Direct/Prepared/Executed lifecycle; `CLAUDE.md:259-264` repeats the
  claim.
- **Code:** there is no `Query` type in `sdk/src`; `Statement` holds the
  prepared state (`sdk/src/odbc/handles/statement.rs:391,405-412,603-706`).
  `ResultSet`, `Cursor`, and `Descriptor` exist.
- **Question:** Does ADR 0003 decision 2 require a distinct `Query` type, or is
  the prepared/executed state on `Statement` an acceptable implementation? If a
  type is required, the smallest fix is to extract the query state into a
  `Query` owned by `Statement`; if not, mark the ADR wording as design intent.
  The ADR is also internally inconsistent between `:29` and `:68-69`, which
  must be reconciled either way.
- **Status (2026-12-12):** decided — no distinct `Query` type is required.
  The Direct/Prepared/Executed lifecycle is statement-owned state
  (`Statement.prepared`, `prepared_query`, `direct_executed_query`,
  `prepared_columns`; `sdk/src/odbc/handles/statement.rs:391-412,603-706`), and
  `ResultSet`/`Cursor` own result behavior. ADR 0003 decision 2 carries the
  amendment, its context bullet is past tense, decision 7 and the sequencing
  item no longer name a `Query` object, and `CLAUDE.md` matches; no code
  change. See the Decision record.

## Withdrawn (low, with evidence)

None. No finding was withdrawn, and no low finding was rejected.

## Rejected / historical

- D14 remains historical: `docs/architecture/grpc-runtime-spike.md:3-5` is an
  explicitly dated 2026-12-07 spike; no action.
- ADR 0011 scope correction (not a finding): `docs/adr/0011-data-source-integrated-auth.md:3`
  is Proposed and `:559` says "Proposed; not implemented", so the map's
  C209–C218 are current-facing design, not normative. The ADR text is correct;
  no document edit was applied.

## Not audited

The dated snapshots and frozen artifacts stay out of scope:
`docs/architecture/grpc-runtime-spike.md`, `agreed-findings.md`, `code-map.md`,
`design-review.md`, `doc-map.md`, `doc-review.md`, and this deliverable itself;
`docs/claude-code-token-tuning*.md`, `docs/token-usage-baseline.md`,
`docs/security-review.md`, `docs/ipc-spine-fixes-plan.md`,
`docs/setup-dialog-plan.md`, `docs/spec-precedence-audit.md`, and
`docs/power-bi-connector-oauth-discovery.md`; the 130 frozen test specs,
`test-data/**`, and `tools/sqlserver-baseline/**`. `docs/architecture/code-map.md`
and `design-review.md` remain untracked and ignored (D23).

## Suggested order

1. **D38 and D41** — human decisions; carried and still gating any follow-up.
2. **D46 and D47** — the sidecar catalog contract; fixed this round.
3. **D48** — the idle reuse status across README/DEVELOPMENT/CLAUDE; fixed
   this round.
4. **D49 and D50** — count tables a contributor reads; fixed this round.
5. **D51 and D52** — low counts in the AI-assisted guide; fixed this round.

## Changes in this round

- Applied the seven accepted doc-behind fixes across `README.md`,
  `DEVELOPMENT.md`, `CLAUDE.md`, `docs/sidecar-guide.md`,
  `docs/conformance-matrix.md`, `docs/ai-assisted-development.md`, and
  `tools/client-simulator/README.md`.
- Re-verified D1–D45: 40 fixed/resolved, D14 historical, D22 current, D23
  not-reproduced, and D38/D41 carried ambiguous.
- The counter-round accepted all seven new findings; for D48 it corrected the
  README fix to name the SDK conformance tier rather than `--replay`.
- No `docs/deferred.md` entry was closed or added: D46/D47's entry was already
  resolved, and D38/D41 stay recorded in this deliverable.
- Changed no source code, test, spec, baseline, or configuration.

## Decision record — D38 and D41 (2026-12-12)

The two carried questions were decided by the project owner (main session),
and the stale side of each contract was updated. No source code, test, spec,
baseline, or configuration changed.

### D38 — `REG_EXPAND_SZ` is part of the driver-key contract

- **Decision:** the host accepts `REG_SZ` and `REG_EXPAND_SZ` for every
  recognized string value. A `REG_EXPAND_SZ` value has its `%VAR%` references
  expanded on read; an unresolved reference stays as written. An empty value,
  including one that expands to empty, counts as absent. Any other registry
  type is present-but-unusable (`ConfigError::RegistryType` → `IM001`).
- **Evidence:** `sdk/src/platform.rs:811-859` reads only the two string kinds
  and calls `ExpandEnvironmentStringsW` for the expandable one;
  `sdk/src/config.rs:366-402` treats an empty value as absent;
  `sdk/src/error.rs:99-120` maps a type error to `IM001`.
  `docs/sidecar-guide.md:556-557` already stated the contract.
- **Docs updated:** `BUILD.md:85`, `DEVELOPMENT.md:68`, ADR 0007 decision 1
  (`:82`) and decision 1a (`:120`), ADR 0007's idle-timeout value (`:384`),
  ADR 0008 decision 1 (`:65`), and `docs/grpc-deployment.md:58`.
- **Rationale:** the code path is deliberate and already documented in the
  sidecar guide; removing expansion would regress a working behavior for no
  contract benefit.

### D41 — no distinct `Query` type is required

- **Decision:** the Direct/Prepared/Executed lifecycle is `Statement`-owned
  state, not a separate `Query` type. `ResultSet` and `Cursor` own result
  behavior; the statement owns its query state, result state, and four
  implicit descriptors.
- **Evidence:** `sdk/src/odbc/handles/statement.rs:391-412` declares
  `prepared`, `prepared_query`, `direct_executed_query`, and
  `prepared_columns`, and `:603-706` implements the prepare/execute/close
  transitions over them; there is no `struct Query` in `sdk/src`.
- **Docs updated:** ADR 0003's context bullet (`:29`) is past tense, decision 2
  names the query lifecycle as statement-owned and carries the 2026-12-12
  amendment (`:70-99`), decision 7's parser-error sentence (`:184`), the
  sequencing item (`:214`), and `CLAUDE.md:263`.
- **Rationale:** extracting a type would be a no-behavior refactor across the
  execute/fetch paths; the reviewed split already keeps query lifecycle,
  result behavior, and descriptor state in separate objects.
