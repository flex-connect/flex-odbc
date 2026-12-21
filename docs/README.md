# flex-odbc documentation

This index is organized for the repository's two audiences: **sidecar
implementers** who use flex-odbc as an SDK to build their own ODBC driver, and
**developers and contributors** who work on flex-odbc itself.

flex-odbc does not ship an end-user driver. The guides below describe the host
and the reference sidecars; each driver built on flex-odbc owns its own
installation, configuration, and end-user documentation.

## Sidecar implementer guides

Writing, deploying, and checking a sidecar:

- [sidecar-guide.md](./developer/sidecar-guide.md) — how to write a sidecar:
  lifecycle, protocol, paging, SQLSTATEs, timeouts, configuration, and testing.
- [conformance-matrix.md](./developer/conformance-matrix.md) — per-export
  host-verified behavior and test of record.
- [conversion-matrix.md](./developer/conversion-matrix.md) — data type
  conversion matrix for `SQLGetData`, `SQLBindCol`, and `SQLBindParameter`.
- [odbc-support.md](./developer/odbc-support.md) — supported ODBC entrypoints by
  use case, with status and known gaps.
- [grpc-deployment.md](./developer/grpc-deployment.md) — TLS gRPC deployment,
  certificates, tokens, configuration, and the Windows installer.
- [java-power-bi-demo.md](./developer/java-power-bi-demo.md) — Power BI Desktop
  walkthrough with the H2-backed Java sidecar.
- [power-bi-connector-oauth-discovery.md](./developer/power-bi-connector-oauth-discovery.md)
  — OAuth2 discovery design note for a Power Query connector.
- [test-harness/README.md](../test-harness/README.md) — reusable conformance
  harness for a sidecar.
- [samples/](../samples/) — reference sidecars in Rust, C#, and Java.

## Contributor guides

Working on the flex-odbc repository itself:

- [BUILD.md](../BUILD.md) — prerequisites, building the driver, and running the
  tests.
- [DEVELOPMENT.md](../DEVELOPMENT.md) — repository layout, layers, and test
  strategy.
- [CONTRIBUTING.md](../CONTRIBUTING.md) — branch/PR process and code style.
- [ai-assisted-development.md](./ai-assisted-development.md) — the agentic
  development workflow: roles, queue, boundaries, and blocked-task recovery.
- [roadmap.md](./roadmap.md) — implementation roadmap and phase ledger.
- [deferred.md](./deferred.md) — deferred-work index.
- [queue-lanes.md](./queue-lanes.md) — task queue lanes and control.
- [strategic-direction.md](./strategic-direction.md) — next bets and data-source
  gap analysis.
- [adr/](./adr/) — architecture decisions (historical records).
- [test-specs/README.md](./test-specs/README.md) — frozen per-function test
  specs.

The old top-level paths (`docs/odbc-support.md`, `docs/grpc-deployment.md`,
`docs/java-power-bi-demo.md`, `docs/power-bi-connector-oauth-discovery.md`,
`docs/sidecar-guide.md`, `docs/conformance-matrix.md`, and
`docs/conversion-matrix.md`) remain as short pointer stubs to the new paths.
