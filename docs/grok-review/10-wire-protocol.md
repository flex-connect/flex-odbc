# Wire-protocol audit

Date: 2026-12-31
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/wire-protocol-audit/SKILL.md`
Tracked ledger (read only): `docs/wire/agreed-findings.md`

## Method

Deep re-run. The cartographer mapped `proto/*.proto`, `crates/flex-odbc-proto/src/lib.rs`, host protocol version and message size, the Rust server router, the mock page bounds, and the C# and Java sample routers and services. The evaluator read the request oneof, reserved fields, cancel paths, and the sample default arms.

Ran on Linux: `cargo test -p flex-odbc-proto` passed (51 + 11 + 13 + 1 tests across the proto targets). `cargo test -p flex-odbc-server` passed (108 + 24 + 9 tests). `cargo test -p flex-odbc-rust-sample` passed. Clippy with `-D warnings` passed for those three crates. C# and Java samples were read, not built. The Windows host codec path did not compile here. The CI fuzz job was not run.

## Findings

No Critical or High finding was proven.

Verified protocol facts:
- `PROTOCOL_VERSION` is 1 (`sdk/src/ipc/mod.rs:67`).
- Host gRPC messages are capped at 64 MiB (`sdk/src/ipc/grpc.rs:52`, `:200-201`).
- `proto/row.proto:15` reserves fields 2 and 3. `proto/auth.proto:97-98` reserves field 3 and the name `location`. `proto/driver.proto:147` and `:253` reserve removed fields.
- Request fields run through `bulk = 46` and `browse_connect = 47` (`proto/driver.proto:82-88`).
- Rust server router handles `Bulk` and `GetTypeInfo` (`crates/flex-odbc-server/src/router.rs:680-694`).
- C# and Java gRPC services answer cancel with `accepted=true` and `success=true` (`samples/csharp-sample/src/Server/GrpcService.cs:199-216`, `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java:183-197`). The old V3 cancel refusal is not the gRPC path. The router refusal helpers remain, but the service handles `Cancel` first.

### Low

#### WI-L1 — C# and Java routers still close the session for unhandled GetTypeInfo and Bulk

- Severity: Low
- Tracking: ALREADY TRACKED `V5`
- Evidence (verified): `samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/RequestRouter.java:46-449` has no `GET_TYPE_INFO` or `BULK` case. The default at `:449-455` returns `08001` and sets `close = true`. `samples/csharp-sample/src/Controller/RequestRouter.cs:32-402` has the same gap; the default at `:402-407` returns `08001` and `Close: true`. The Java hello builder shown in `ResponseFactory.java:161-195` does not set type-info or bulk support in the fields read. A host that honors the capability bit should not send those requests. A peer that sends them still hits the close path. The service layer does read `GET_TYPE_INFO` and `BULK` ids (`GrpcService.java:332-341`), then still routes the body to the router.
- Impact: an unhandled type-info or bulk request closes the sample session instead of returning a normal unsupported reply.
- Fix: add explicit cases that return `HYC00` and leave the session open, matching the Rust server SDK.
- Effort: M

The mock ignores `max_bytes` only when `MOCK_SIDECAR_OVERSIZE_REPLY=1` (`test-harness/src/bin/mock_sidecar/handlers/dispatch.rs:1982-1993`). That is a test mode, not a finding.

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 1 | 0 |

First run: 0 Critical, 0 High, 0 Medium, 2 Low.
This run: 0 Critical, 0 High, 0 Medium, 1 Low.

Low findings listed: 1. None cut.
