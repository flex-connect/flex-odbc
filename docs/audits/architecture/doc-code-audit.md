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
  The correct count is **30** wide symbols (`^SQL\S*W(\s|$)`), so DOC002 is a false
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
| 4. Data-at-execution and output parameters deferred | implemented — deferral superseded | Output and input/output binds carry `Parameter.input_output_type` and return `OperationResponse.output_parameters` (`proto/statement.proto:47-65`, `proto/driver.proto:93,106,189`; accepted at `sdk/src/odbc/ffi/statement.rs:1586-1597`, written back by `sdk/src/odbc/convert/parameter.rs:1219`); data-at-execution input is assembled host-side by `SQLParamData`/`SQLPutData` (`sdk/src/odbc/ffi/statement.rs:1094,1338`). The ODBC 3.8 streamed kinds bind (`SQL_SUCCESS`); a kind-8 input bound buffer is `07007` at execute, and the unimplemented streaming slice is `HYC00` at execute before any request. |
| 5. Bindings are host-local APD state | implemented | `sdk/src/odbc/handles/statement.rs:416`. |

Re-verified 2026-12-12 (finding ARC015): decision 4's deferral is superseded.
#479 shipped output and input/output parameter binds — the host sends
`Parameter.input_output_type`, gates them on the sidecar's
`supports_output_parameters`, and writes returned cells back through
`convert::parameter::write_output_parameters` — and #485 shipped
data-at-execution input through `SQLParamData`/`SQLPutData`. Line numbers in
this row and note are at base `c1a417c2`, the 2026-12-12 branch point. The ODBC
3.8 streamed kinds (`SQL_PARAM_INPUT_OUTPUT_STREAM`/`SQL_PARAM_OUTPUT_STREAM`)
bind (`SQL_SUCCESS`); a kind-8 input bound buffer is `07007` at execute, and the
unimplemented streaming slice is `HYC00` at execute before any request. The
`.claude/rules` half was applied by `docs/rules-sweep` (2026-12-20), closing the
2026-12-12 deferred entry (ARC015).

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
**That pass landed on 2026-12-09, and DOC001–DOC021 are now closed.** The disposition
column records where each item was fixed; DOC002's stale claim was the audit's own
undercount, not a document defect. DOC002 and DOC017 were re-verified against the
export-surface gate on 2026-12-10.

| ID | File:line | Stale claim | Code evidence | Disposition |
|---|---|---|---|---|
| DOC001 | `README.md:32-41,50-51` | 4-byte framing over stdin/stdout, pipe default, `grpc` feature build | `sdk/src/ipc/mod.rs:1-4`, `sdk/src/config.rs:333-334`, `scripts/test.ps1:119-121` | fixed in the 2026-12-09 docs closeout |
| DOC002 | `README.md:17` | "30 wide `SQL...W` forms" | **false positive:** the export table has 30 wide symbols; the audit's `^SQL.*W$` regex missed four annotated lines. README is correct | resolved 2026-12-10: re-verified 88 exports / 30 wide with the export-surface gate; README's count is correct, no numeric change (the counting rule was added) |
| DOC003 | `BUILD.md:3-16,63-94,204-245,366-374` | spawns a sidecar process; `SidecarCommand`, `TransportType`, `IpcTimeoutMs`; `--features grpc` | gRPC-only code; tonic always built; no feature | fixed in the 2026-12-09 docs closeout |
| DOC004 | `BUILD.md:58-60` | required `dm-tier` check name | already recorded open in `docs/deferred.md` (2026-12-08 "Stale `dm-tier` references") | fixed in the 2026-12-09 docs closeout |
| DOC005 | `DEVELOPMENT.md:19-22` | pipe framing, `src/supervisor.rs`, feature-gated gRPC client | `supervisor.rs` absent; `sdk/src/ipc/mod.rs:56` (`pub mod grpc;`, ungated) | fixed in the 2026-12-09 docs closeout |
| DOC006 | `DEVELOPMENT.md:67-72,106` | config keys include `SidecarCommand`, `TransportType`, `IpcTimeoutMs` | `sdk/src/config.rs:333-334` treats them as unknown | fixed in the 2026-12-09 docs closeout |
| DOC007 | `DEVELOPMENT.md:325,346-355` | gRPC tier is feature-gated; `--grpc` names a missing feature | `test-harness/tests/cli_usage.rs:8-14` asserts `--grpc` is rejected | fixed in the 2026-12-09 docs closeout |
| DOC008 | `DEVELOPMENT.md:850` | "`SQLCancel`/`SQLCancelHandle` (not exported yet)" | `sdk/src/odbc/ffi/cancel.rs:21,40`; export table lines 38-39 | fixed in the 2026-12-09 docs closeout |
| DOC009 | `DEVELOPMENT.md:853-855` | Windows Job Object / idle sidecar reuse | process path removed by ADR 0007 §6 | fixed in the 2026-12-09 docs closeout |
| DOC010 | `DEVELOPMENT.md:937-944` | 4-byte framing, spawn at `SQLAllocEnv`, `ipc.timeout.ms` cancel frame | gRPC-only code; `sdk/src/session.rs:26-29` | fixed in the 2026-12-09 docs closeout |
| DOC011 | `CLAUDE.md:13-15,94,210-221` | "length-prefixed protobuf on stdin/stdout"; only `pipe` implemented; spawn/kill/reap at ENV alloc/free | `sdk/src/ipc/mod.rs:1-4`; `sdk/src/config.rs:400-414`; `sdk/src/sidecar.rs:42,51` | fixed in this PR (`CLAUDE.md`) |
| DOC012 | `docs/grpc-deployment.md:4,14,19-31,50-54,262,275-278` | default build is pipe-only; enable with `--features grpc`; `SidecarCommand`/`IpcTimeoutMs`/`TransportType=pipe` | gRPC-only code; no feature | fixed in the 2026-12-09 docs closeout |
| DOC013 | `docs/architecture/agreed-findings.md:3,35-58,146` | pipe-era evidence (`frame.rs`, `supervisor.rs`), "remote transport … not an `ipc.mode`" | those files are gone; the document is explicitly a 2026-12-05 snapshot at `390d45d` | fixed 2026-12-11: `agreed-findings.md:3-8` is a 2026-12-10 re-run; no pipe-era text remains |
| DOC014 | `docs/architecture/grpc-runtime-spike.md:3-12` | "no implementation is committed" | implementation is committed; the document is a dated spike | historical; no change |
| DOC015 | `.claude/rules/wire-protocol.md:18,64-66,76-77,88-91` | 4-byte framing, process spawn/reap, `ipc.timeout.ms`, pipe writer | gRPC-only code | fixed in this PR (`.claude/rules/wire-protocol.md`) |
| DOC016 | `.claude/rules/odbc-behavior.md:34,59-61,163,268-269,403-404,453,492` | sixteen wide entrypoints; cancel kills the sidecar; descriptor access not implemented; row-wise/array binding deferred; 55 exports; "Only `SQLForeignKeys` remains"; `SQLPrimaryKeysW` is Phase 5 | 30 wide, 88 exports; descriptor and row-wise/array exports/code landed; `SQLForeignKeys` and `SQLPrimaryKeysW` are exported; a missed deadline keeps the session | fixed in this PR (`.claude/rules/odbc-behavior.md`) |
| DOC017 | `docs/roadmap.md:11` | 86 exported entrypoints | export table has 88 | resolved 2026-12-10: the roadmap states 88, re-verified against the export table; fixed in the 2026-12-09 docs closeout |
| DOC018 | `docs/roadmap.md:47` | descriptor field access and row-wise/array binding remain pending | exports and `attributes.rs` | fixed in the 2026-12-09 docs closeout |
| DOC019 | `docs/roadmap.md:409-411` | scrollable cursors and `SQLExtendedFetch` are queued | `statement.rs:1623,1649` | fixed in the audit PR (Phase 9 narrative updated) |
| DOC020 | `docs/roadmap.md:486-496` | remote/gRPC transport queued; read timeouts/cancel "landed" with sample hooks deferred to gRPC | gRPC is the only transport; cancellation exported | fixed in the 2026-12-09 docs closeout |
| DOC021 | `docs/deferred.md:3038-3044,3114-3118,3140-3143` | says every spawned sidecar is in a Job Object and #22's follow-up is open; says a default build has no gRPC transport and needs the `grpc` feature; says `SQLFreeHandle(ENV)` kills/reaps the child; says fetch is "when implemented" | the sidecar process is gone (`sdk/src/sidecar.rs:42,51`); tonic is always built (`scripts/test.ps1:119-121`); fetch is implemented (`sdk/src/odbc/ffi/statement.rs:1600`) | fixed in the 2026-12-09 docs closeout (the affected bullets were rewritten) |
| DOC022 | `docs/queue-lanes.md`, `docs/queue-progress.md` | scheduler mechanics only | no transport or driver-behavior claim contradicts the code | current |
| DOC023 | `docs/architecture/code-map.md`, `docs/architecture/design-review.md` | listed as audit inputs | both are untracked and absent from this checkout (`git ls-files` gives no output) | not-reproduced 2026-12-11: both now exist on disk but remain untracked/ignored; still not audited |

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
DOC021 belong to the same slice-5 pass.

---

# Documentation-versus-code audit — round 2 (2026-12-11)

Base: `main` @ `2dd69eb`, working tree clean; replayed onto `e021e7fd` for the
PR, where the test-count table (DOC031) was regenerated, DOC035 was reconciled with
the newer `SQL_CA2_CRC_EXACT` text, and the residual `.claude/rules` drift
found on the newer base (DOC043–DOC045) was added and fixed. Inputs:
`docs/architecture/doc-map.md` (416 claims, C1–C416) and
`docs/architecture/doc-review.md` (Stage 2). Scope: the current-facing
documents in the cartographer's scope, including ADR 0011 (Proposed) and the
documents round 1 did not audit in depth (`docs/conformance-matrix.md`,
`docs/odbc-support.md`, `docs/odbcinst-config-plan.md`,
`docs/ai-assisted-development.md`, `docs/sidecar-guide.md`). Docs only; no
driver, wire, sample, or test code was changed.

Counts: **0 carried open, 0 closed this run, 22 new, 0 disputed** — 20
doc-behind, 2 ambiguous, 0 code issues. All 23 prior findings were re-verified:
20 fixed, DOC014 historical, DOC022 current, DOC023 not-reproduced (the two snapshots
now exist on disk but remain untracked and not audited). The counter-round
accepted 18 of the 19 findings from stages 1–2; DOC038 was reclassified from
doc-behind to ambiguous by agreement of both agents. DOC043–DOC045 were found while
reconciling this branch onto `e0226de2` and are fixed here too. No high or
medium finding was withdrawn or left disputed, and no code finding was
accepted, so no task was queued.

## Doc updates applied

| ID | Doc file:line | Stale claim | Code evidence | Fix applied |
|---|---|---|---|---|
| DOC024 | `README.md:46-51` | secrets come from a file, an environment variable, or a literal | `sdk/src/odbc/auth.rs:303-314` (`REMOVED_KEYS`); `BUILD.md:152-162` | states literal connection-string values; the removed file/env/placement keys are `IM001` |
| DOC025 | `docs/sidecar-guide.md:154-165,256-284` | "all four" capabilities; the operation table omits `refresh_auth` | `proto/driver.proto:53-55,71,83,93`; `sdk/src/odbc/ffi/env.rs:164-183` | "all five"; added `supports_auth_refresh` and `refresh_auth` rows with the 37/15 ids |
| DOC026 | `.claude/rules/wire-protocol.md:25-36,70-76` | envelope and capability lists omit `refresh_auth`/`supports_auth_refresh` | `proto/driver.proto:53-55,71,83,93` | added `refresh_auth = 37`, `Response.refresh_auth = 15`, and `supports_auth_refresh`; states the both-peers gate |
| DOC027 | `.claude/rules/odbc-behavior.md:264-278` | `SQLRowCount` rule omits `affected_rows_unavailable` | `proto/driver.proto:130`; `sdk/src/odbc/ffi/statement.rs:114-138` | added the `-1`/`UNKNOWN_ROW_COUNT` path |
| DOC028 | `.claude/rules/odbc-behavior.md:605-606` | `SQL_ATTR_CP_MATCH` setter returns `HY092` | `sdk/src/odbc/ffi/env.rs:348-357` | getter and setter are both `HYC00` |
| DOC029 | `docs/deferred.md:572-594`; `docs/adr/0009-data-source-auth.md:1021,1366-1381,1400-1401` | token-response fields "implementation pending"/"not yet landed" | `proto/auth.proto:104-121`; `sdk/src/oauth/config.rs:10,61-111`; `test-harness/tests/oauth_flows.rs:2849,2946` | status changed to implemented/landed with evidence |
| DOC030 | `BUILD.md:75-76` | the driver key is the fixed constant `flex-odbc` | `sdk/src/config.rs:29-30,134-135,224-300` | key follows `lpszDriver`/`DRIVER`/the DSN's `Driver=`, with `flex-odbc` as fallback |
| DOC031 | `DEVELOPMENT.md:310-376` | stale test counts and a missing-file list | measured at `e021e7fd` during the PR replay | table regenerated (871/22/140, ABI 102, 155 C#, 135 Java); omitted files added, including `statement_close_cursor_release`, `statement_diag_cursor_row_count`, and `statement_more_results` |
| DOC032 | `docs/sidecar-guide.md:445-446` | `SQLDisconnect` reports `08S01` for any request error | `sdk/src/odbc/ffi/connection.rs:729-772` | reply status, `HYT01`, and `08S01` only for non-server transport failure |
| DOC033 | `docs/sidecar-guide.md:372-380,423-425` | `OperationResponse` omits `affected_rows_unavailable` | `proto/driver.proto:130`; `statement.rs:124-127` | field added and the `-1` outcome stated |
| DOC034 | `docs/sidecar-guide.md:537-540` | `-Register` still requires `-TlsCa` | `scripts/build-sdk.ps1:8-44` | states the current registration surface and system trust |
| DOC035 | `docs/odbc-support.md:80` | `SQL_GETDATA_EXTENSIONS` is cursor-gated | `sdk/src/odbc/info.rs:227` | host-local; only the cursor surface is capability-gated |
| DOC036 | `docs/grpc-deployment.md:396-399` | the wire rule still describes the pipe wire | `.claude/rules/wire-protocol.md:18-24` | stale follow-up bullet deleted (DOC026 fixed the remaining omission) |
| DOC037 | `docs/ai-assisted-development.md:64,233-241,338,356-357` | seven agents, `test.ps1` as the gate, 3,300 lines, ten ADRs, two skills | `.claude/agents` (9), `.claude/skills` (4), `docs/adr` (11), `scripts/gate.ps1` | counts and the gate command corrected |
| DOC039 | `docs/odbcinst-config-plan.md:11-12,36-39` | spawns the sidecar; pre-gRPC key set; fixed driver name | no process spawn; `sdk/src/config.rs:224-300` | superseded note added and the three passages corrected |
| DOC040 | `docs/roadmap.md:11-24` | the 88-entrypoint list omits three catalog families and a `W` marker | `sdk/abi-tests/exported-symbols.txt:70-85` | added `SQLSpecialColumns(W)`, `SQLTablePrivileges(W)`, `SQLColumnPrivileges(W)`, and `SQLProcedureColumns(W)` |
| DOC042 | `DEVELOPMENT.md:975-980` | stale `.claude/` agent and skill list | `.claude/agents` (9), `.claude/skills` (4) | lists the cartographer/evaluator agents and the four skills |
| DOC043 | `.claude/rules/wire-protocol.md:25-38,56-59` | the envelope omits `set_attribute = 38`, `get_attribute = 39`, `free_cursor = 40`, and `more_results = 41`; the reply list omits `attribute = 16`; the host-sent prose omits all of them | `proto/driver.proto:59-66,80,129-159`; `proto/statement.proto:91-110`; `sdk/src/odbc/ffi/statement.rs:82-121,860-961`; `sdk/src/odbc/ffi/common.rs:188-357` | listed the four requests and the `attribute` reply, added their contracts, and named them in the host-sent list |
| DOC044 | `.claude/rules/odbc-behavior.md:140-158,454-457` | both close paths are called host-local; there is no `SQLMoreResults` bullet; `SQLGetFunctions` says 60 supported ids and 88 exported symbols | `sdk/src/odbc/ffi/statement.rs:82-121,860-961`; `sdk/src/odbc/functions.rs:127`; `sdk/abi-tests/exported-symbols.txt` (89) | both close paths send `free_cursor` when a cursor is open; added the `SQLMoreResults`/batch `SQLRowCount` contract; counts are 61 ids and 89 symbols |
| DOC045 | `.claude/rules/odbc-behavior.md:326-386` | statement and connection attributes are called host-local; the host-owned list wrongly rejects a non-zero query timeout; the landed ADR 0012 pass-through is absent | `sdk/src/odbc/attributes.rs:1-22,208-232,290-478`; `sdk/src/odbc/ffi/statement.rs:6132-6219`; `sdk/src/odbc/ffi/connection.rs:1761-1803`; `docs/conformance-matrix.md:111,113` | both entrypoints state the ADR 0012 split: the host-owned set and gates, raw-id `set_attribute`/`get_attribute` forwarding, and the sidecar-owned policy and error mapping |

`docs/deferred.md` was also updated to close the two entries this round fixed
(the wire-rule `refresh_auth` item and the sidecar-guide `-TlsCa` item), plus
the four open `.claude/rules` follow-ups DOC043–DOC045 resolve (statement and
connection attribute pass-through, `free_cursor`, and `SQLMoreResults`/batch
text). The bare-value half of the second wire-rule entry remains open.

## Code issues (accepted)

None. No code-deviation finding survived verification; the two ambiguous
findings below are questions, not accepted code issues.

## Ambiguous — human decision required

### DOC038 — is `REG_EXPAND_SZ` part of the driver-key contract?

- **Document:** `BUILD.md:84` and `DEVELOPMENT.md:66-67` say every value is
  `REG_SZ`; ADR 0007 decision 1a (`docs/adr/0007-grpc-transport.md:82,119`)
  says `REG_SZ`.
- **Code:** `sdk/src/platform.rs:832-858` accepts and expands `REG_EXPAND_SZ`;
  `docs/sidecar-guide.md:473-519` documents both.
- **Question:** Is `REG_EXPAND_SZ` part of the supported driver-key contract
  (then ADR 0007 decision 1a and BUILD/DEVELOPMENT must say so), or is `REG_SZ`
  the contract and `sdk/src/platform.rs:832-858` the defect?
- **Status:** both agents agreed on `ambiguous`; no document edit was applied.

### DOC041 — does ADR 0003 require a distinct `Query` type?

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

- DOC014 remains historical: `docs/architecture/grpc-runtime-spike.md:3-5` is an
  explicitly dated 2026-12-07 spike; no action.
- No finding was rejected.

## Not audited

The dated snapshots and frozen artifacts listed in round 1 stay out of scope:
`docs/architecture/grpc-runtime-spike.md`, `docs/claude-code-token-tuning*.md`,
`docs/security-review.md`, `docs/ipc-spine-fixes-plan.md`,
`docs/setup-dialog-plan.md`, `docs/architecture/agreed-findings.md`,
`docs/test-specs/**`, `test-data/**`, and `tools/sqlserver-baseline/**`.
`docs/architecture/code-map.md` and `design-review.md` remain untracked and
ignored (DOC023).

## Suggested order

1. **DOC038 and DOC041** — human decisions; they gate any follow-up.
2. **DOC024 and DOC025** — high-severity user-facing contracts; fixed this round,
   verify in review.
3. **DOC026–DOC034, DOC039** — medium and low drift; fixed this round.
4. **DOC035–DOC037, DOC040, DOC042** — low counts, wording, and file lists; fixed this
   round.
5. **DOC043–DOC045** — the residual `.claude/rules` drift on the newer base; fixed
   this round and closes the matching `docs/deferred.md` follow-ups.

## Changes in this round

- Applied the 20 accepted doc-behind fixes across `README.md`, `BUILD.md`,
  `DEVELOPMENT.md`, `docs/adr/0009-data-source-auth.md`,
  `docs/ai-assisted-development.md`, `docs/deferred.md`,
  `docs/grpc-deployment.md`, `docs/odbc-support.md`,
  `docs/odbcinst-config-plan.md`, `docs/roadmap.md`,
  `docs/sidecar-guide.md`, `.claude/rules/odbc-behavior.md`, and
  `.claude/rules/wire-protocol.md`.
- Re-verified DOC001–DOC023; DOC013 is now fixed and DOC023 is not-reproduced (both
  snapshots exist on disk but remain untracked).
- Added DOC043–DOC045 for the `.claude/rules` drift that the newer `e0226de2` base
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

Counts: **2 carried open (DOC038, DOC041), 0 closed this run, 7 new, 0 newly
disputed** — 7 doc-behind, 0 code issues; DOC014 remains historical. All 45 prior
findings were re-verified: 40 fixed/resolved, DOC014 historical, DOC022 current,
DOC023 not-reproduced, and DOC038/DOC041 still ambiguous (carried). The counter-round
accepted all seven new findings and corrected the DOC048 README wording (the idle
test is SDK-conformance, not a `--replay` scenario). No high or medium finding
was withdrawn or left disputed, and no code finding was accepted, so no task
was queued.

Resolved after the round (2026-12-12): DOC038 and DOC041 — see the Decision record at
the end of this document.

## Prior findings (DOC001–DOC045)

| ID | Status | Evidence |
|---|---|---|
| DOC001 | fixed | `README.md:35-46` is gRPC/TLS only. |
| DOC002 | fixed | `sdk/abi-tests/exported-symbols.txt` has 89 SQL symbols, 30 wide. |
| DOC003 | fixed | `BUILD.md:85-108` lists the stale keys as ignored unknowns. |
| DOC004 | fixed | `BUILD.md:67` keeps the `dm-tier` check; `.github/workflows/ci.yml:377` defines it. |
| DOC005 | fixed | No `sdk/src/supervisor.rs`; `sdk/src/ipc/mod.rs` declares gRPC ungated. |
| DOC006 | fixed | `DEVELOPMENT.md:73-74` treats the three stale keys as ignored. |
| DOC007 | fixed | `DEVELOPMENT.md:376` rejects `--grpc`; `test-harness/tests/cli_usage.rs` exists. |
| DOC008 | fixed | `SQLCancel`/`SQLCancelHandle` at `exported-symbols.txt:39-40`. |
| DOC009 | fixed | No sidecar Job Object or reuse text remains; the idle-status drift is DOC048. |
| DOC010 | fixed | No 4-byte framing or spawn-at-alloc text. |
| DOC011 | fixed | `CLAUDE.md:234-238` describes the channel lifecycle. |
| DOC012 | fixed | `docs/grpc-deployment.md` is gRPC-only. |
| DOC013 | fixed | `docs/architecture/agreed-findings.md:3,10` is the 2026-12-10 re-run. |
| DOC014 | historical | `docs/architecture/grpc-runtime-spike.md:3-5` is a dated 2026-12-07 spike. |
| DOC015 | fixed | `.claude/rules/wire-protocol.md:18-24` states no frame prefix. |
| DOC016 | fixed | `.claude/rules/odbc-behavior.md:15-44` lists 30 wide forms; counts 30/89. |
| DOC017 | fixed | `docs/roadmap.md:11` states 89 entrypoints. |
| DOC018 | fixed | `docs/roadmap.md:11-25` includes descriptor and row-wise/array work. |
| DOC019 | fixed | `docs/roadmap.md:488-490` records Phase 9 implemented. |
| DOC020 | fixed | `docs/roadmap.md:902` records gRPC-only Phase 7. |
| DOC021 | fixed | Pipe-era transport bullets are gone; `docs/deferred.md:4696` is pre-quoting. |
| DOC022 | current | Queue docs describe tooling mechanics only; no driver/transport contradiction. |
| DOC023 | not-reproduced | `git ls-files docs/architecture/code-map.md docs/architecture/design-review.md` returns nothing. |
| DOC024 | fixed | `README.md:49-51`; `sdk/src/odbc/auth.rs:303-314`. |
| DOC025 | fixed | `docs/sidecar-guide.md:166,177,331`. |
| DOC026 | fixed | `.claude/rules/wire-protocol.md:31-32,75,90-98`. |
| DOC027 | fixed | `.claude/rules/odbc-behavior.md` `SQLRowCount` carries `affected_rows_unavailable`/`-1`. |
| DOC028 | fixed | `sdk/src/odbc/ffi/env.rs:236-243,291-295` return `HYC00`. |
| DOC029 | fixed | `docs/deferred.md:638` resolved; `docs/adr/0009-data-source-auth.md:1382`. |
| DOC030 | fixed | `BUILD.md:75-77` key follows `lpszDriver`/`DRIVER`/DSN `Driver=`. |
| DOC031 | fixed (re-drifted) | The round-2 table is present; new staleness is DOC049. |
| DOC032 | fixed | `docs/sidecar-guide.md:518-522`. |
| DOC033 | fixed | `docs/sidecar-guide.md:450,497`. |
| DOC034 | fixed | `scripts/build-sdk.ps1:12-63` has no `-TlsCa`. |
| DOC035 | fixed | `docs/odbc-support.md:81`. |
| DOC036 | fixed | `docs/grpc-deployment.md` has no pipe-wire bullet. |
| DOC037 | fixed (partial) | Nine agents, four skills, `gate.ps1`; new counts are DOC051/DOC052. |
| DOC038 | decided | `REG_EXPAND_SZ` is supported; docs updated 2026-12-12 (Decision record). |
| DOC039 | fixed | `docs/odbcinst-config-plan.md:9-11` carries the superseded note. |
| DOC040 | fixed | `docs/roadmap.md:22-24` lists the four catalog families with `W`. |
| DOC041 | decided | No distinct `Query` type; `Statement`-owned lifecycle; ADR 0003 amended 2026-12-12 (Decision record). |
| DOC042 | fixed | `DEVELOPMENT.md:1022-1026` lists the cartographer/evaluator agents and four skills. |
| DOC043 | fixed | `.claude/rules/wire-protocol.md:31-34,40,58-76`. |
| DOC044 | fixed | `.claude/rules/odbc-behavior.md` closes both paths with `free_cursor`, has the `SQLMoreResults` bullet, and uses 61 ids/89 symbols. |
| DOC045 | fixed | `.claude/rules/odbc-behavior.md` states the ADR 0012 split for both attribute entrypoints. |

## Doc updates applied

| ID | Doc file:line | Stale claim | Code evidence | Fix applied |
|---|---|---|---|---|
| DOC046 | `docs/sidecar-guide.md:490-493` | an absent `Result` on a catalog call means no columns | `sdk/src/odbc/ffi/statement.rs:58-76` (`install_catalog_reply`) posts `HY000` and returns `SQL_ERROR` | split the sentence: prepare/execute means no columns; a catalog call is malformed and `SQL_ERROR`/`HY000`; a missing `Page` with a present `Result` is a valid empty first page |
| DOC047 | `docs/conformance-matrix.md:165-167` | malformed-success catalog replies are "not yet hardened" | `sdk/src/odbc/ffi/statement.rs:58-76`; `docs/deferred.md:1847-1874` resolves it 2026-12-11 | removed the stale reference cross-check bullet |
| DOC048 | `README.md:106`; `DEVELOPMENT.md:996-998`; `CLAUDE.md:237-238` | idle channel reuse/shutdown (#22) is not covered / is a follow-up | `sdk/src/config.rs:33-38,428-432`; `sdk/src/odbc/handles/channel.rs`; `test-harness/tests/grpc_idle_reuse.rs`; `docs/roadmap.md:571-581,902` | README says it is covered by the SDK conformance tier, not `--replay`; removed the DEVELOPMENT "not covered" bullet; CLAUDE follow-ups now Linux (#4) and async only |
| DOC049 | `DEVELOPMENT.md:314,316,370,379,380` | test counts 871/140/55/168/135 | measured at `dd801a79`: 880 / 143 / 61 / 169 / 140; ABI 134 and setup 22 unchanged | table regenerated |
| DOC050 | `tools/client-simulator/README.md:177` | ANSI exports "53 of 82" | `sdk/abi-tests/exported-symbols.txt`: 89 symbols, 59 not ending `W`, 16 `direct` | "(59 of 89)"; the 16 is unchanged |
| DOC051 | `docs/ai-assisted-development.md:358` | "eleven ADRs" | `docs/adr/` has 14 files (0001–0014) | "fourteen ADRs" |
| DOC052 | `docs/ai-assisted-development.md:340` | "about 3,900 lines" | `scripts/queue-runner.ps1` is 4,379 non-blank lines (4,749 total); `queue-planner.ps1` is 85 | "about 4,400 lines" |

## Code issues (accepted)

None. Neither stage classified a code-deviation finding; DOC038 and DOC041 are
questions, not accepted code issues. No task was queued.

## Disputed — human decision required (resolved 2026-12-12)

### DOC038 — is `REG_EXPAND_SZ` part of the driver-key contract?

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

### DOC041 — does ADR 0003 require a distinct `Query` type?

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

- DOC014 remains historical: `docs/architecture/grpc-runtime-spike.md:3-5` is an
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
and `design-review.md` remain untracked and ignored (DOC023).

## Suggested order

1. **DOC038 and DOC041** — human decisions; carried and still gating any follow-up.
2. **DOC046 and DOC047** — the sidecar catalog contract; fixed this round.
3. **DOC048** — the idle reuse status across README/DEVELOPMENT/CLAUDE; fixed
   this round.
4. **DOC049 and DOC050** — count tables a contributor reads; fixed this round.
5. **DOC051 and DOC052** — low counts in the AI-assisted guide; fixed this round.

## Changes in this round

- Applied the seven accepted doc-behind fixes across `README.md`,
  `DEVELOPMENT.md`, `CLAUDE.md`, `docs/sidecar-guide.md`,
  `docs/conformance-matrix.md`, `docs/ai-assisted-development.md`, and
  `tools/client-simulator/README.md`.
- Re-verified DOC001–DOC045: 40 fixed/resolved, DOC014 historical, DOC022 current, DOC023
  not-reproduced, and DOC038/DOC041 carried ambiguous.
- The counter-round accepted all seven new findings; for DOC048 it corrected the
  README fix to name the SDK conformance tier rather than `--replay`.
- No `docs/deferred.md` entry was closed or added: DOC046/DOC047's entry was already
  resolved, and DOC038/DOC041 stay recorded in this deliverable.
- Changed no source code, test, spec, baseline, or configuration.

## Decision record — DOC038 and DOC041 (2026-12-12)

The two carried questions were decided by the project owner (main session),
and the stale side of each contract was updated. No source code, test, spec,
baseline, or configuration changed.

### DOC038 — `REG_EXPAND_SZ` is part of the driver-key contract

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

### DOC041 — no distinct `Query` type is required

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

# Documentation-versus-code audit — round 4 (2026-12-14)

Base: `origin/main` @ `9468c314`, branch `feat/document-audit-20261214`, working
tree clean at run start. Inputs: `docs/architecture/doc-map.md` (300 claims,
C1–C300, across 38 current-facing documents) and
`docs/architecture/doc-review.md` (stage 2). Scope: the root docs, ADRs
0001–0018 plus the grill notes, the roadmap and deferred ledgers, the
conformance/support/deployment/sidecar/queue/AI-guide docs, the two path-scoped
rules, and the three sample READMEs. Docs only; no driver, wire, sample, test,
spec, baseline, or configuration was changed.

Counts: **0 carried open, 6 re-drifted prior findings (DOC031, DOC042, DOC044, DOC049, DOC051,
DOC052) re-reported under new IDs, 29 new, 0 disputed, 1 historical (DOC014)** — 29
doc-behind (22 applied here, 7 recorded in `docs/deferred.md`), 0 code issues.
No finding was withdrawn or rejected. The counter-round accepted all 29 with one
fix addition to DOC056 and introduced no new finding. No high or medium finding was
left disputed, and no code finding was accepted. The dependent intake task
`7-doc-findings-intake-20261214` then mapped the round: **2 queued, 27
skipped** — DOC077 and DOC081 queued, 22 fixes already applied here, and DOC054–DOC058
operator-applied under `.claude/`.

## Prior findings (DOC001–DOC052)

`fixed` means the prior edit still holds on this tree; `re-drifted` names the new
finding that supersedes it. Evidence is at base `9468c314`.

| ID | Prior status | Current status | Evidence / check |
|---|---|---|---|
| DOC001 | fixed | fixed | `README.md:35-59` is gRPC/TLS only. |
| DOC002 | resolved | fixed | `exported-symbols.txt`: 92 SQL symbols, 30 wide; `README.md:22` says 92/30. |
| DOC003 | fixed | fixed | `BUILD.md:109-110` treats `TransportType`/`SidecarCommand`/`IpcTimeoutMs` as ignored. |
| DOC004 | fixed | fixed | `BUILD.md:67`; `.github/workflows/ci.yml:411` defines `dm-tier`. |
| DOC005 | fixed | fixed | No `sdk/src/supervisor.rs`; gRPC in `sdk/src/ipc`. |
| DOC006 | fixed | fixed | `DEVELOPMENT.md:78` lists the three stale keys as ignored. |
| DOC007 | fixed | fixed | `test-harness/tests/cli_usage.rs` exists; `DEVELOPMENT.md:384` says `--grpc` is rejected. |
| DOC008 | fixed | fixed | `exported-symbols.txt:42-43` `SQLCancel`/`SQLCancelHandle`. |
| DOC009 | fixed | fixed | No sidecar Job Object/reuse text; idle reuse covered (DOC048). |
| DOC010 | fixed | fixed | No 4-byte framing or spawn-at-alloc text in the current-facing docs. |
| DOC011 | fixed | fixed | `CLAUDE.md:256-258` channel/`free_env` lifecycle. |
| DOC012 | fixed | fixed | `docs/grpc-deployment.md` is gRPC-only. |
| DOC013 | fixed | fixed | `docs/architecture/agreed-findings.md:3-10` is the 2026-12-14 re-run. |
| DOC014 | historical | historical | `docs/architecture/grpc-runtime-spike.md:3-5`, dated 2026-12-07. |
| DOC015 | fixed | fixed | `wire-protocol.md` states no frame prefix. |
| DOC016 | fixed | fixed | `odbc-behavior.md:33-44` lists 30 wide forms (the 89/92 count is DOC054). |
| DOC017 | fixed | fixed | `roadmap.md:11` states 92. |
| DOC018 | fixed | fixed | `roadmap.md:11-25` includes descriptor and row-wise/array work. |
| DOC019 | fixed | fixed | `roadmap.md:501-505` records Phase 9 implemented. |
| DOC020 | fixed | fixed | `roadmap.md:925` records gRPC-only Phase 7. |
| DOC021 | fixed | fixed | No pipe-era transport bullets remain. |
| DOC022 | current | current | Queue docs match the runner/control scripts (lanes, sleep 10 s, defaults). |
| DOC023 | not-reproduced | not-reproduced | `code-map.md`/`design-review.md` exist on disk but are ignored (`.gitignore:84-85`); not tracked. |
| DOC024 | fixed | fixed | `README.md:51-53` removed keys `IM001`; `sdk/src/odbc/auth.rs`. |
| DOC025 | fixed | fixed | `sidecar-guide.md:177,298,459` `supports_auth_refresh`. |
| DOC026 | fixed | fixed | Wire rule has `refresh_auth = 37`, reply 15, capability. |
| DOC027 | fixed | fixed | `proto/driver.proto:198` `affected_rows_unavailable`. |
| DOC028 | fixed | fixed | `sdk/src/odbc/ffi/env.rs` CP_MATCH setter/getter `HYC00`. |
| DOC029 | fixed | fixed | `docs/deferred.md:638`; ADR 0009:1379-1420 implemented. |
| DOC030 | fixed | fixed | `BUILD.md:75-77` key follows `lpszDriver`/`DRIVER`/DSN `Driver=`. |
| DOC031 | fixed (re-drifted) | re-drifted | Round-3 table present but counts stale again; **DOC073**. |
| DOC032 | fixed | fixed | `sidecar-guide.md:659-661` `HYT01`/`08S01` split. |
| DOC033 | fixed | fixed | `proto/driver.proto:198-199`. |
| DOC034 | fixed | fixed | `scripts/build-sdk.ps1` has no `-TlsCa`. |
| DOC035 | fixed | fixed | `odbc-support.md:109` `SQL_GETDATA_EXTENSIONS` host-local. |
| DOC036 | fixed | fixed | No pipe-wire bullet in `grpc-deployment.md`. |
| DOC037 | fixed | fixed | 15 agents; `ai-assisted-development.md:64` says fifteen; `gate.ps1` is the gate. |
| DOC038 | decided/fixed | fixed | `BUILD.md:85-88`, `DEVELOPMENT.md:70`, ADR 0007:82,120, ADR 0008:66, `grpc-deployment.md:58` all state `REG_SZ`/`REG_EXPAND_SZ`; `platform.rs` expands. Still holds. |
| DOC039 | fixed | fixed | `odbcinst-config-plan.md:9-12` superseded note present. |
| DOC040 | fixed | fixed | `roadmap.md:22-24` lists the four catalog families with `W`. |
| DOC041 | decided/fixed | fixed | ADR 0003:29 past tense, decision 2 statement-owned (`:70-99`), amendment at `:95`; no `Query` type in `sdk/src`. |
| DOC042 | fixed (re-drifted) | re-drifted | Agent/skill list now omits two skills; **DOC076**. |
| DOC043 | fixed | fixed | Wire rule lists `set_attribute`/`get_attribute`/`free_cursor`/`more_results` and reply `attribute`. |
| DOC044 | fixed (re-drifted) | re-drifted | `free_cursor` and `SQLMoreResults` hold, but the supported-id count (61→64) and export count (89→92) re-drifted; **DOC054**. |
| DOC045 | fixed | fixed | `odbc-behavior.md:197,353-354,397-398` states the ADR 0012 split. |
| DOC046 | fixed | fixed | `sidecar-guide.md:630-631` malformed catalog → `HY000`. |
| DOC047 | fixed | fixed | `conformance-matrix.md:148-166` has no "not yet hardened" bullet. |
| DOC048 | fixed | fixed | `README.md:108` says idle reuse is SDK-conformance, not `--replay`. |
| DOC049 | fixed (re-drifted) | re-drifted | Test counts stale again; **DOC073**. |
| DOC050 | fixed | fixed | `tools/client-simulator/README.md:311` says "62 of 92" (current). |
| DOC051 | fixed (re-drifted) | re-drifted | `ai-assisted-development.md:667` says fourteen ADRs; **DOC075**. |
| DOC052 | fixed (re-drifted) | re-drifted | `ai-assisted-development.md:649` says about 4,400 lines; **DOC075**. |

DOC038 and DOC041 doc updates still hold (checked above). No prior ID was renumbered,
reused, or dropped.

## Doc updates applied

| ID | Doc file:line | Stale claim | Code evidence | Fix applied |
|---|---|---|---|---|
| DOC053 | `BUILD.md:219` | "all 91 ODBC entrypoints" | `sdk/abi-tests/exported-symbols.txt`: 92 symbols, 30 wide | "92" |
| DOC059 | `CLAUDE.md:73-74` | C# `--odbc` selects `OdbcBackend` | no `OdbcBackend`; `samples/csharp-sample/README.md:46` lists `--odbc` removed; test asserts rejection | "CSV-only starter; the removed `--odbc` flag is a usage error" |
| DOC060 | `CLAUDE.md:69` | C# tests cover "both backends" | single `samples/csharp-sample/src/Backend/CsvBackend.cs` | "(router, the CSV backend, and the gRPC server)" |
| DOC061 | `CLAUDE.md:70` | Java tests cover only `CsvBackend` | `H2BackendTest`, `server/BackendSelectionTest.java`, and other Java tests | "(router, CSV and H2 backends, backend selection, and the gRPC server)" |
| DOC062 | `CLAUDE.md:271-272` | samples share a `transport` layer | no `transport` package under `samples/` | removed `/ transport` |
| DOC063 | `README.md:49-55` | auth families omit Windows integrated | `docs/odbc-support.md:56`; integrated implemented, certificate keys `IM001` | added Windows integrated (`Trusted_Connection`/`Integrated Security`; certificate `IM001`) |
| DOC064 | `BUILD.md:504,508-511` | Java sample is CSV-backed | `Main.java:15-16`, `GrpcOptions.java:195-221` select H2; `backend/seam/` exists | "default backend is H2 seeded from the CSV fixture"; "seam, and CSV/H2 backends" |
| DOC065 | `docs/adr/0013:38,210` | ADR 0011 "(proposed)" | `docs/adr/0011:3` "Accepted (2026-12-11)" | "accepted 2026-12-11" at both lines |
| DOC066 | `docs/adr/0011:579` | "The three samples are CSV-backed" | Java default H2; Rust/C# CSV | split the sentence: Rust/C# CSV, Java H2 seeded from the same CSVs |
| DOC067 | `docs/adr/0001:200-202` | C# uses `--odbc` for a real data source | no `OdbcBackend`; ADR 0015 reduced starter | "C# sample is a CSV-only starter and the Java sample defaults to H2" |
| DOC068 | `docs/adr/0015:101-102` | 72 `PENDING_REPLAY`, 722 runnable | `PENDING_REPLAY` has 97 entries (`test-harness/src/function_baseline_replay.rs:297-686`) | "97 ... leaving 697 runnable; 25 are the interim host-rejection entries" |
| DOC069 | `docs/adr/0015:206-212` | Java stays CSV-catalog-backed until the epic lands | H2 default landed 2026-12-14 (`docs/deferred.md:59-77`) | "landed 2026-12-14 ... Until `java-strict-acceptance` lands" |
| DOC070 | `docs/deferred.md:111-144` | 2026-12-13 entry says H2/default are future work | 2026-12-14 entries (`:31-45`, `:59-77`) record the seam, H2, and default flip landed | appended "Resolved in part 2026-12-14 ... only `java-strict-acceptance` remains" |
| DOC071 | `docs/roadmap.md:923`; `docs/conformance-matrix.md:169` | Phase 5 "in progress"; `SQL_C_WCHAR` in `SQLBindCol` "is Phase 5" | wide forms and `SQL_C_WCHAR` landed (`to_c.rs:26-33,298,355`); roadmap `:487` defines Phase 5 as attributes/wide | Phase 5 → `done`; conformance-matrix "implemented" |
| DOC072 | `docs/roadmap.md:927` | Branch `feat/cursor-bookmarks`; defers positioned updates and `SQL_RD_OFF` | `statement.rs:2398-2625` positioned ops, `:2828+` `SQL_RD_OFF`; ADR 0010:3-10 | branch → `main`; removed "positioned updates" and "`SQL_RD_OFF`" |
| DOC073 | `DEVELOPMENT.md:322-328` | Unit 880, rust-sample 37, six-file ABI 102 | measured: 980 / 41 / 112; `auth_integrated_abi` 13 absent | regenerated rows and added the `auth_integrated_abi.rs` row |
| DOC074 | `DEVELOPMENT.md:388` | Java suite 213 | 216 `@Test` methods | "216" |
| DOC075 | `docs/ai-assisted-development.md:649,667-668` | "about 4,400 lines"; "fourteen ADRs"; "four project skills" | queue-runner 7,317 non-blank lines; 18 ADRs; 6 skills | "about 7,300 lines"; "eighteen ADRs"; "six project skills" |
| DOC076 | `DEVELOPMENT.md:1137-1138` | four skills | `.claude/skills/` has six | listed all six |
| DOC078 | `docs/grpc-deployment.md:71-74` | "no `~` or environment-variable expansion" | `platform.rs` expands `REG_EXPAND_SZ`; DOC038 decision | "no `~` expansion; a path value stored in a `REG_EXPAND_SZ` value has its `%VAR%` references expanded" |
| DOC079 | `docs/odbc-support.md:198` | driver-key `REG_SZ` decimal milliseconds | `platform.rs:832` accepts both | "`REG_SZ` or `REG_EXPAND_SZ`" |
| DOC080 | `docs/odbcinst-config-plan.md:39` | PascalCase `REG_SZ` values | DOC038 decision; `grpc-deployment.md:58` | "PascalCase string values (`REG_SZ` or `REG_EXPAND_SZ`)" |

## Doc updates deferred (outside the task's touches)

These are accepted doc-behind fixes to files a queue task may not write; each is
recorded with its proposed edit in `docs/deferred.md` (2026-12-14, doc-audit
round 4).

| ID | Doc file:line | Proposed fix | Why deferred |
|---|---|---|---|
| DOC054 | `.claude/rules/odbc-behavior.md:492` | 61/89 → 64 supported ids / 92 exports | `.claude/` is operator-applied |
| DOC055 | `.claude/rules/odbc-behavior.md:330-335` | state INPUT/OUTPUT/INPUT_OUTPUT are implemented; only streamed kinds `HYC00` | `.claude/` |
| DOC056 | `.claude/rules/odbc-behavior.md:618-620` and `:314-316` | state the listed C targets are implemented (`SQL_C_BINARY` for binary sources only) | `.claude/` |
| DOC057 | `.claude/rules/wire-protocol.md` | add the normalization bullets (normalized ANSI on the wire, `SQLNativeSql`, field 12 reserved) | `.claude/` |
| DOC058 | `.claude/rules/wire-protocol.md:155` | Rust/C# CSV, Java H2 default seeded from CSVs | `.claude/` |
| DOC077 | `test-harness/README.md:208-210,319-321` | Rust/C# run `customer_types` query tier; Java runs eight cases and replay | outside `touches` |
| DOC081 | `samples/rust-sample/README.md:120-122` | C# is queries-only; Java runs `--replay --queries --parameters` | outside `touches` |

## Intake — queue mapping (2026-12-14)

`7-doc-findings-intake-20261214` re-verified the round's findings at
`origin/main` (`395c5f16`) and mapped every accepted, actionable,
still-reproducing one. The round produced no accepted code-deviation, so no
code task exists; the two deferred doc-behind README fixes are queueable and
were queued, and the five `.claude/rules` fixes remain operator-applied because
a non-interactive lane may not write under `.claude/`.

| ID | Disposition | Task / branch / lane or reason |
|---|---|---|
| DOC077 | Queued | `doc-d77-harness-readme-sample-waves` — `feat/doc-d77-harness-readme-sample-waves` — lane 2 |
| DOC081 | Queued | `doc-d81-rust-sample-readme-invocations` — `feat/doc-d81-rust-sample-readme-invocations` — lane 2 |
| DOC054 | Not queued — operator-applied | `.claude/rules/odbc-behavior.md:492` count fix; exact edit in `docs/deferred.md` (sensitive deliverable) |
| DOC055 | Not queued — operator-applied | `.claude/rules/odbc-behavior.md:330-335` parameter-kind fix; exact edit in `docs/deferred.md` (sensitive deliverable) |
| DOC056 | Not queued — operator-applied | `.claude/rules/odbc-behavior.md:618-620,314-316` C-target fix; exact edit in `docs/deferred.md` (sensitive deliverable) |
| DOC057 | Not queued — operator-applied | `.claude/rules/wire-protocol.md` normalization bullets; exact edit in `docs/deferred.md` (sensitive deliverable) |
| DOC058 | Not queued — operator-applied | `.claude/rules/wire-protocol.md:155` sample-backend sentence; exact edit in `docs/deferred.md` (sensitive deliverable) |
| DOC053, DOC059–DOC076, DOC078–DOC080 | Skipped — already applied | 22 doc-behind fixes committed in the audit PR |

Prior IDs DOC001–DOC052 keep the status recorded in their tables and were not
re-queued; the six re-drifts are mapped by their new IDs above (DOC031/DOC049 → DOC073,
DOC042 → DOC076, DOC044 → DOC054, DOC051/DOC052 → DOC075).

Counts: **2 queued, 27 skipped** (22 applied in the audit PR, 5 operator-applied
rule fixes), 0 accepted code issues. Both added tasks are pending on lane 2
with no dependency edge and no cycle, confirmed with
`queue-runner.ps1 -Status`.

## Code issues (accepted)

None. Every finding is doc-behind: the code and the accepted ADRs agree, and the
stale side is the document. No code-deviation survived verification, so no code
task was queued; the intake queued the two deferred doc-behind README fixes
(DOC077, DOC081). DOC079/DOC080 depend on the DOC038 `REG_EXPAND_SZ` decision, which
`sdk/src/platform.rs` honors, so the code is not the deviating side.

## Disputed — human decision required

None. All 29 findings were accepted in the counter-round; none was rejected,
withdrawn, or left disputed.

## Withdrawn (low, with evidence)

None. No finding was withdrawn.

## Rejected / historical

- DOC014 remains historical: `docs/architecture/grpc-runtime-spike.md:3-5` is an
  explicitly dated 2026-12-07 spike; no action.

## Not audited

Dated snapshots, plans, and generated artifacts stay out of scope:
`docs/architecture/grpc-runtime-spike.md`, `agreed-findings.md`, `code-map.md`,
`design-review.md`, `doc-map.md`, `doc-review.md`, and this deliverable itself;
`docs/claude-code-token-tuning*.md`, `docs/token-usage-baseline.md`,
`docs/security-review.md`, `docs/ipc-spine-fixes-plan.md`,
`docs/setup-dialog-plan.md`, `docs/spec-precedence-audit.md`, and
`docs/power-bi-connector-oauth-discovery.md`; `docs/agent-changes/*`; the frozen
test specs under `docs/test-specs/`, `test-data/**`, and
`tools/sqlserver-baseline/**`. `docs/architecture/code-map.md` and
`design-review.md` remain untracked and ignored (DOC023).

## Suggested order

1. **DOC055 and DOC056** — high: the rule misstates shipped parameter and C-target
   behavior; operator-applied (`.claude/rules`).
2. **DOC054, DOC057, DOC058** — medium: rule counts, the missing normalization rule, and
   the sample-backend sentence; operator-applied (`.claude/rules`).
3. **DOC063, DOC064, DOC069, DOC070, DOC071, DOC072, DOC073, DOC075, DOC077, DOC078, DOC081** — medium:
   user-facing status/count/README drift; most are fixed here, DOC077/DOC081 deferred
   to a `test-harness`/`samples` docs change.
4. **DOC053, DOC059–DOC062, DOC065–DOC068, DOC074, DOC076, DOC079, DOC080** — low/medium: fixed here.

## Changes in this round

- Applied 22 accepted doc-behind fixes across `README.md`, `CLAUDE.md`,
  `BUILD.md`, `DEVELOPMENT.md`, and `docs/{adr/0001,adr/0011,adr/0013,adr/0015,
  conformance-matrix,grpc-deployment,odbc-support,odbcinst-config-plan,roadmap,
  deferred,ai-assisted-development}`.
- Recorded 7 accepted doc-behind fixes that touch `.claude/rules/*`,
  `test-harness/README.md`, and `samples/rust-sample/README.md` in
  `docs/deferred.md` for the operator / a follow-up docs change.
- Re-verified DOC001–DOC052: 44 fixed/decided and still hold, 6 re-drifted (re-reported
  as DOC054/DOC073/DOC075/DOC076), DOC014 historical, DOC022 current, DOC023 not-reproduced.
- The counter-round accepted all 29 new findings and added the `SQLBindCol`
  bullet and the `SQL_C_BINARY` qualification to DOC056; no second round was
  needed.
- The dependent intake queued DOC077 and DOC081 on lane 2 and left the five
  `.claude/rules` fixes with the operator; it changed only this deliverable.
- Changed no source code, test, spec, baseline, or configuration.

# Documentation-versus-code audit — round 5 (2026-12-26)

Base: `main` @ `7753b981`, branch `chore/audit-2026-12-26`, working tree clean
at run start. Inputs: `docs/architecture/doc-map.md` (933 claims, C1–C933,
across the current-facing documents) and `docs/architecture/doc-review.md`
(stage 2). Scope: the root docs, ADRs 0001–0041, the roadmap and deferred
ledgers, the conformance/support/deployment/sidecar/queue/AI-guide/
strategic-direction docs, the 18 `.claude/rules/*.md` files, and the
sample/tooling READMEs. Docs only; no driver, wire, sample, test, spec,
baseline, or configuration was changed.

Counts: **0 carried open, 0 closed this run, 21 new, 2 disputed, 1 historical**
— 19 doc-behind (13 applied here, 6 recorded in `docs/deferred/open.md`), 2
ambiguous (DOC089, DOC090), 0 code issues. All 81 prior findings were re-verified:
69 fixed, 9 re-drifted (DOC016, DOC037, DOC044, DOC050, DOC051, DOC052, DOC053, DOC054, DOC075 —
re-reported as DOC086, DOC096, DOC083, DOC095, DOC097, DOC097, DOC082, DOC083, DOC097), 1 historical
(DOC014), 1 current (DOC022), 1 not-reproduced (DOC023). DOC077 and DOC081 are fixed by
PR #608 and PR #610. The counter-round accepted all 21 findings and introduced
no new finding. No finding was withdrawn or rejected. No code finding was
accepted, so no task was queued.

## Prior findings (DOC001–DOC081)

`fixed` means the prior defect is absent on this tree; `re-drifted` names the
new finding that supersedes it. Evidence is at base `7753b981`.

| ID | Prior status | Current status | Evidence / check |
|---|---|---|---|
| DOC001 | fixed | fixed | `README.md:35-59` is gRPC/TLS only. |
| DOC002 | fixed | fixed | `README.md:29` now 96/31; prior 92/30 evidence superseded. |
| DOC003 | fixed | fixed | `BUILD.md:109-110` stale keys ignored. |
| DOC004 | fixed | fixed | `BUILD.md:67`; `.github/workflows/ci.yml` defines `dm-tier`. |
| DOC005 | fixed | fixed | No `sdk/src/supervisor.rs`; gRPC in `sdk/src/ipc`. |
| DOC006 | fixed | fixed | `DEVELOPMENT.md:78` stale keys ignored. |
| DOC007 | fixed | fixed | `test-harness/tests/cli_usage.rs`; `DEVELOPMENT.md:398`. |
| DOC008 | fixed | fixed | `exported-symbols.txt:44-45` `SQLCancel`/`SQLCancelHandle`. |
| DOC009 | fixed | fixed | No Job Object/reuse text; idle reuse covered. |
| DOC010 | fixed | fixed | No 4-byte framing/spawn-at-alloc text. |
| DOC011 | fixed | fixed | `CLAUDE.md:59` channel/`free_env` lifecycle present. |
| DOC012 | fixed | fixed | `docs/grpc-deployment.md` gRPC-only. |
| DOC013 | fixed | fixed | `docs/architecture/agreed-findings.md:3-10`. |
| DOC014 | historical | historical | `docs/architecture/grpc-runtime-spike.md:3-5`, dated 2026-12-07. |
| DOC015 | fixed | fixed | `wire-protocol.md` states no frame prefix. |
| DOC016 | fixed | re-drifted | `.claude/rules/odbc-strings-wide.md:44` says thirty wide; actual 31 → **DOC086**. |
| DOC017 | fixed | fixed | `roadmap.md:11` now 96; prior 92 evidence superseded. |
| DOC018 | fixed | fixed | `roadmap.md:11-25` descriptor/row-wise/array work. |
| DOC019 | fixed | fixed | `roadmap.md:501-505` Phase 9 implemented. |
| DOC020 | fixed | fixed | `roadmap.md:980` gRPC-only Phase 7. |
| DOC021 | fixed | fixed | No pipe-era transport bullets. |
| DOC022 | current | current | Queue docs match runner/control scripts. |
| DOC023 | not-reproduced | not-reproduced | `code-map.md`/`design-review.md` ignored (`.gitignore:84-85`). |
| DOC024 | fixed | fixed | `README.md:51-53` removed keys `IM001`; `sdk/src/odbc/auth.rs`. |
| DOC025 | fixed | fixed | `sidecar-guide.md:177,298,459` `supports_auth_refresh`. |
| DOC026 | fixed | fixed | Wire rule `refresh_auth = 37`, reply 15. |
| DOC027 | fixed | fixed | `proto/driver.proto:198` `affected_rows_unavailable`. |
| DOC028 | fixed | fixed | `sdk/src/odbc/ffi/env.rs` CP_MATCH `HYC00`. |
| DOC029 | fixed | fixed | Token-response pending text absent from `docs/deferred.md`/`open.md`; `docs/adr/0009-data-source-auth.md:3` accepted and implemented. |
| DOC030 | fixed | fixed | `BUILD.md:75-77` key follows `lpszDriver`/`DRIVER`/DSN `Driver=`. |
| DOC031 | fixed (re-drifted) | fixed | Via DOC073; `DEVELOPMENT.md:334-337` counts updated. |
| DOC032 | fixed | fixed | `sidecar-guide.md:659-661` `HYT01`/`08S01` split. |
| DOC033 | fixed | fixed | `proto/driver.proto:198-199`. |
| DOC034 | fixed | fixed | `scripts/build-sdk.ps1` no `-TlsCa`. |
| DOC035 | fixed | fixed | `odbc-support.md:117` `SQL_GETDATA_EXTENSIONS` host-local. |
| DOC036 | fixed | fixed | No pipe-wire bullet in `grpc-deployment.md`. |
| DOC037 | fixed | re-drifted | `docs/ai-assisted-development.md:64` says twenty-one agents; actual 34 → **DOC096**. |
| DOC038 | decided/fixed | fixed | `REG_SZ`/`REG_EXPAND_SZ` text holds; `platform.rs` expands. |
| DOC039 | fixed | fixed | `odbcinst-config-plan.md:9-12` superseded note. |
| DOC040 | fixed | fixed | `roadmap.md:22-24` four catalog families with `W`. |
| DOC041 | decided/fixed | fixed | ADR 0003 past tense; no `Query` type. |
| DOC042 | fixed (re-drifted) | fixed | Via DOC076; `DEVELOPMENT.md:1242-1246` lists all skills. |
| DOC043 | fixed | fixed | Wire rule lists `set_attribute`/`get_attribute`/`free_cursor`/`more_results`. |
| DOC044 | fixed (re-drifted) | re-drifted | `.claude/rules/odbc-info.md:83` says 65/93/30; actual 67/96/31 → **DOC083**. |
| DOC045 | fixed | fixed | `.claude/rules/odbc-attributes.md` states ADR 0012 split. |
| DOC046 | fixed | fixed | `sidecar-guide.md:1294` malformed catalog → `HY000`. |
| DOC047 | fixed | fixed | `conformance-matrix.md:148-166` no "not yet hardened". |
| DOC048 | fixed | fixed | `README.md:108` idle reuse SDK-conformance. |
| DOC049 | fixed (re-drifted) | fixed | Via DOC073; `DEVELOPMENT.md:334-337` counts updated. |
| DOC050 | fixed (re-drifted) | re-drifted | `tools/client-simulator/README.md:316` says 64 of 94; actual 65 of 96 → **DOC095**. |
| DOC051 | fixed (re-drifted) | re-drifted | `docs/ai-assisted-development.md:977-978` says eighteen ADRs/eight skills; actual 41/16 → **DOC097**. |
| DOC052 | fixed (re-drifted) | re-drifted | Same as DOC051 → **DOC097**. |
| DOC053 | fixed | re-drifted | `BUILD.md:554` says 92; actual 96 → **DOC082**. |
| DOC054 | fixed (re-drifted) | re-drifted | `.claude/rules/odbc-info.md:83` 65/93/30; actual 67/96/31 → **DOC083**. |
| DOC055 | fixed | fixed | `.claude/rules/odbc-bind.md` INPUT/OUTPUT/INPUT_OUTPUT implemented; streamed kinds `HYC00`. |
| DOC056 | fixed | fixed | `.claude/rules/odbc-bind.md` C targets implemented; `SQL_C_BINARY` every family. |
| DOC057 | fixed | fixed | `.claude/rules/wire-results.md` normalization bullets present. |
| DOC058 | fixed | fixed | `.claude/rules/wire-protocol.md` Rust/C# CSV, Java H2 seeded. |
| DOC059 | fixed | fixed | `CLAUDE.md` no `--odbc` text; sample details moved. |
| DOC060 | fixed | fixed | `CLAUDE.md` no "both backends" text. |
| DOC061 | fixed | fixed | `CLAUDE.md` no `CsvBackend` text. |
| DOC062 | fixed | fixed | `CLAUDE.md` no `/ transport` text. |
| DOC063 | fixed | fixed | `README.md:49-55` includes Windows integrated. |
| DOC064 | fixed | fixed | `BUILD.md:504,508-511` Java H2 default. |
| DOC065 | fixed | fixed | `docs/adr/0013:38,210` ADR 0011 accepted 2026-12-11. |
| DOC066 | fixed | fixed | `docs/adr/0011:579` split CSV/H2. |
| DOC067 | fixed | fixed | `docs/adr/0001:200-202` C# CSV-only, Java H2. |
| DOC068 | fixed | fixed | `docs/adr/0015:101-102` 97 pending/697 runnable. |
| DOC069 | fixed | fixed | `docs/adr/0015:206-212` Java H2 landed. |
| DOC070 | fixed | fixed | `docs/deferred/archive/2026-12.md:2602-2605` resolved-in-part note. |
| DOC071 | fixed | fixed | `roadmap.md:923` Phase 5 done; `conformance-matrix.md:169` implemented. |
| DOC072 | fixed | fixed | `roadmap.md:927` branch `main`; no positioned-updates/`SQL_RD_OFF` deferral. |
| DOC073 | fixed | fixed | `DEVELOPMENT.md:334-337` now 1397/41/126; prior 980/41/112 superseded. |
| DOC074 | fixed | fixed | `DEVELOPMENT.md:402` now 210; prior 216 superseded. |
| DOC075 | fixed (re-drifted) | re-drifted | `docs/ai-assisted-development.md:977-978` eighteen ADRs/eight skills; actual 41/16 → **DOC097**. |
| DOC076 | fixed | fixed | `DEVELOPMENT.md:1242-1246` lists all skills. |
| DOC077 | queued | fixed | `test-harness/README.md:342-346,458-461`; queue task `doc-d77-harness-readme-sample-waves` done/merged PR #608. |
| DOC078 | fixed | fixed | `docs/grpc-deployment.md:71-74` `REG_EXPAND_SZ` expansion. |
| DOC079 | fixed | fixed | `docs/odbc-support.md:198` `REG_SZ` or `REG_EXPAND_SZ`. |
| DOC080 | fixed | fixed | `docs/odbcinst-config-plan.md:39` `REG_SZ`/`REG_EXPAND_SZ`. |
| DOC081 | queued | fixed | `samples/rust-sample/README.md:154-162`; queue task `doc-d81-rust-sample-readme-invocations` done/merged PR #610. |

No prior ID was renumbered, reused, or dropped.

## Doc updates applied

| ID | Doc file:line | Stale claim | Code evidence | Fix applied |
|---|---|---|---|---|
| DOC082 | `BUILD.md:554` | "all 92 ODBC entrypoints" | `sdk/abi-tests/exported-symbols.txt`: 96 SQL symbols, 31 wide | "96" |
| DOC091 | `docs/developer/odbc-support.md:316-317` | asynchronous execution out of scope; `SQL_ATTR_ASYNC_ENABLE` accepts only off | `sdk/src/odbc/async_exec.rs`; `docs/developer/odbc-support.md:298`; ADR 0002 §8 amended 2026-12-24 | "Statement-level asynchronous execution is host-local (ADR 0002 §8); `SQL_ATTR_ASYNC_ENABLE` accepts off and on." |
| DOC092 | `docs/roadmap.md:270-271` | "ODBC asynchronous execution does not exist." | `sdk/src/odbc/async_exec.rs`; `docs/roadmap.md:412-418,650`; ADR 0002 §8 | "ODBC statement-level asynchronous execution is host-local (ADR 0002 §8)." |
| DOC093 | `docs/roadmap.md:137-139` | seven basic types | `sdk/src/odbc/type_info.rs:96,104` (18 types); `docs/developer/odbc-support.md:119` | replaced with the 18-type list in `DATA_TYPE` order |
| DOC094 | `docs/roadmap.md:985` | Phase 12 branch `feat/windows-installer` | `git branch -a` has no such ref; Phase 12 in progress | branch → `main` |
| DOC095 | `tools/client-simulator/README.md:316` | "64 of 94" | 96 SQL symbols, 31 wide → 65 ANSI | "65 of 96" |
| DOC096 | `docs/ai-assisted-development.md:64` | "twenty-one agents" | `.claude/agents/*.md` has 34 files | "thirty-four agents" |
| DOC097 | `docs/ai-assisted-development.md:977-978` | "eighteen ADRs"; "eight project skills" | `docs/adr/0001`–`0041` (41); `.claude/skills/*/SKILL.md` (16) | "forty-one ADRs"; "sixteen project skills" |
| DOC098 | `docs/ai-assisted-development.md:21,26` | "92 entrypoints, 30 of them wide"; "92 functions" | 96 SQL symbols, 31 wide | "96 entrypoints, 31 of them wide"; "96 functions" |
| DOC099 | `docs/strategic-direction.md:11-13,17-20` | 92 entrypoints; phases 0–9 landed, 6–7 in progress; `SQLEndTran` no-op; bulk/multirow `SQLSetPos` and async out of scope | 96 exports; `docs/roadmap.md:972-985` (0–5, 8–11 done; 6, 7, 12 in progress); `sdk/src/odbc/handles/connection.rs:529-533`; `docs/roadmap.md:983`; `sdk/src/odbc/async_exec.rs` | updated counts/phases; gaps now optimistic concurrency and Windows-only; `SQLEndTran` forwarding noted with ADR 0036 Proposed |
| DOC100 | `docs/ai-assisted-development.md:981` | "Last updated: 2026-12-15" | file contains 2026-12-25 text at `:179` | "2026-12-26" |
| DOC101 | `docs/adr/0030-driver-owned-call-trace-log.md:104` | "all 92 symbols" | 96 SQL symbols | "96" |
| DOC102 | `DEVELOPMENT.md:337` | brace list `{export_table,connect,timeouts,catalog,diagnostics,statement}.rs` | `sdk/abi-tests/tests/` has no `catalog.rs`/`statement.rs`; actual files listed | replaced with the 11 actual file names |

## Doc updates deferred (outside the task's touches)

These are accepted doc-behind fixes to files a queue task may not write; each is
recorded with its proposed edit in `docs/deferred/open.md` and
`docs/deferred/archive/2026-12.md` (2026-12-26, doc-audit round 5).

| ID | Doc file:line | Proposed fix | Why deferred |
|---|---|---|---|
| DOC083 | `.claude/rules/odbc-info.md:83-84` | 65/93/30 → 67 supported ids / 96 exports / 31 wide | `.claude/` is operator-applied |
| DOC084 | `.claude/rules/odbc-info.md:99-103` | seven basic types → the 18-type list | `.claude/` |
| DOC085 | `.claude/rules/odbc-info.md:24-25` | `SQL_GETDATA_EXTENSIONS` 7 → 23 (`SQL_GD_OUTPUT_PARAMS`) | `.claude/` |
| DOC086 | `.claude/rules/odbc-strings-wide.md:44-53` | thirty → thirty-one; add `SQLBrowseConnectW` | `.claude/` |
| DOC087 | `.claude/rules/odbc-connect.md:85-86` | negative `BufferLength` → no output buffer, connection result returned | `.claude/` |
| DOC088 | `.claude/rules/odbc-execute.md:146-147` | direct-execute cursor describable while live; close/failed execute `HY010` | `.claude/` |

## Code issues (accepted)

None. Every finding is doc-behind or ambiguous: the code and the accepted ADRs
agree, and the stale side is the document. No code-deviation survived
verification, so no code task was queued.

## Disputed — human decision required

### DOC089 — high — ambiguous — `SQLEndTran` contract conflict

- **Document:** `.claude/rules/odbc-connect.md:100-108`;
  `docs/developer/odbc-support.md:42`.
- **Claim:** `SQLEndTran` is the autocommit-only no-op; a connected DBC returns
  `SQL_SUCCESS` for commit/rollback and the call sends nothing to the sidecar.
- **Code:** `sdk/src/odbc/handles/connection.rs:495-533` forwards `end_tran`
  when `transaction_capable()` and the autocommit mirror is not `On`; tests at
  `:763-888` assert both the no-op and forwarding paths.
- **Conflict:** `docs/developer/sidecar-guide.md:310-338,937` documents
  `supports_transactions` (flags 17/23) and `end_tran` (field 45) as current;
  ADR 0036 (`docs/adr/0036-end-tran-forwarding.md:3`) is **Proposed**.
- **Question for the human:** is ADR 0036 accepted (then update the rule and
  `odbc-support.md:42`), or is the forwarding code to be reverted until
  acceptance?
- **Status:** both agents agreed `ambiguous`; no document edit was applied.

### DOC090 — high — ambiguous — `SQLGetInfo` capability-gated forwarding conflict

- **Document:** `.claude/rules/odbc-info.md:52`;
  `docs/developer/odbc-support.md:117`.
- **Claim:** every other ODBC 3.5-defined InfoType returns the reference
  default at its named width.
- **Code:** `sdk/src/odbc/info.rs:116-121,152-155,296-302,904-931` forwards
  `SQL_TXN_CAPABLE` (46) when `supports_txn_capable` and
  `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` when
  `supports_parameter_arrays`.
- **Conflict:** `docs/developer/sidecar-guide.md:262-265,299-301,938`
  documents both; ADR 0027 and ADR 0029 are **Proposed**.
- **Question for the human:** are ADR 0027/0029 accepted (then update the rule
  and `odbc-support.md:117`), or is the forwarding code to be reverted?
- **Status:** both agents agreed `ambiguous`; no document edit was applied.

## Withdrawn (low, with evidence)

None. No finding was withdrawn.

## Rejected / historical

- DOC014 remains historical: `docs/architecture/grpc-runtime-spike.md:3-5` is an
  explicitly dated 2026-12-07 spike; no action.
- No finding was rejected.

## Not audited

Dated snapshots, plans, and generated artifacts stay out of scope:
`docs/architecture/grpc-runtime-spike.md`, `agreed-findings.md`,
`docs/design-patterns/agreed-findings.md`, `code-map.md`, `design-review.md`,
`doc-map.md`, `doc-review.md`, and this deliverable itself;
`docs/claude-code-token-tuning*.md` (no tracked files at `7753b981`),
`docs/token-usage-baseline.md`, `docs/security-review.md`,
`docs/ipc-spine-fixes-plan.md`, `docs/setup-dialog-plan.md`,
`docs/spec-precedence-audit.md`, `docs/power-bi-connector-oauth-discovery.md`
(root redirect; the developer copy is audited), `docs/complete_review_playbook.md`,
`docs/agent-changes/*`, the per-audit `docs/*/agreed-findings.md`, the frozen
test specs under `docs/test-specs/`, `test-data/**`,
`tools/sqlserver-baseline/**`, and `docs/deferred/archive/*.md`.
`docs/architecture/code-map.md` and `design-review.md` remain untracked and
ignored (DOC023).

## Suggested order

1. **DOC089 and DOC090** — high, human decisions; they gate any follow-up.
2. **DOC083–DOC088** — medium, `.claude/rules` drift; operator-applied (recorded in
   `docs/deferred/open.md`).
3. **DOC082, DOC091–DOC099, DOC102** — medium, user-facing counts/status/README drift;
   fixed here.
4. **DOC100, DOC101** — low; fixed here.

## Changes in this round

- Applied 13 accepted doc-behind fixes across `BUILD.md`, `DEVELOPMENT.md`,
  `docs/adr/0030-driver-owned-call-trace-log.md`,
  `docs/ai-assisted-development.md`, `docs/developer/odbc-support.md`,
  `docs/roadmap.md`, `docs/strategic-direction.md`, and
  `tools/client-simulator/README.md`.
- Recorded 6 accepted doc-behind fixes under `.claude/rules/` in
  `docs/deferred/open.md` and `docs/deferred/archive/2026-12.md` for the
  operator.
- Re-verified DOC001–DOC081: 69 fixed, 9 re-drifted (re-reported as DOC082, DOC083, DOC086,
  DOC095, DOC096, DOC097), DOC014 historical, DOC022 current, DOC023 not-reproduced; DOC077 and
  DOC081 are fixed by PR #608 and PR #610.
- The counter-round accepted all 21 findings; no second round was needed.
- Changed no source code, test, spec, baseline, or configuration.

