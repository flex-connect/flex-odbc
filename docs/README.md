# flex-odbc documentation

This index splits the guides by audience. The end-user docs cover installing,
configuring, and using the driver as shipped. The developer docs cover writing
a sidecar and contributing to the repository.

A sidecar implementer extends the end-user docs to fit their own sidecar: the
end-user guides describe the driver and the reference sidecars, and your
sidecar's own install, configuration, and usage notes belong alongside them.

## End-user documentation

Installing, configuring, and using the driver:

- [odbc-support.md](./user/odbc-support.md) — supported ODBC entrypoints by use
  case, with status and known gaps.
- [grpc-deployment.md](./user/grpc-deployment.md) — TLS gRPC deployment,
  certificates, tokens, configuration, and the Windows installer.
- [java-power-bi-demo.md](./user/java-power-bi-demo.md) — Power BI Desktop
  walkthrough with the H2-backed Java sidecar.
- [power-bi-connector-oauth-discovery.md](./user/power-bi-connector-oauth-discovery.md)
  — OAuth2 discovery design note for a Power Query connector.

## Developer documentation

Sidecar implementers and contributors:

- [sidecar-guide.md](./developer/sidecar-guide.md) — how to write a sidecar:
  lifecycle, protocol, paging, SQLSTATEs, timeouts, configuration, and testing.
- [conformance-matrix.md](./developer/conformance-matrix.md) — per-export
  host-verified behavior and test of record.
- [conversion-matrix.md](./developer/conversion-matrix.md) — data type
  conversion matrix for `SQLGetData`, `SQLBindCol`, and `SQLBindParameter`.

## Other references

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
- [adr/](./adr/) — architecture decisions (historical records).
- [test-specs/README.md](./test-specs/README.md) — frozen per-function test
  specs.

The old top-level paths (`docs/odbc-support.md`, `docs/grpc-deployment.md`,
`docs/java-power-bi-demo.md`, `docs/power-bi-connector-oauth-discovery.md`,
`docs/sidecar-guide.md`, `docs/conformance-matrix.md`, and
`docs/conversion-matrix.md`) remain as short pointer stubs to the new paths.
