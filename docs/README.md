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
- [developer/phases.md](./developer/phases.md) — phase history and delivery
  labels; [developer/agent-briefs.md](./developer/agent-briefs.md) — agent
  spawn briefs; [developer/definition-of-done.md](./developer/definition-of-done.md)
  — per-entrypoint checklist; decisions D1–D21 are in
  [adr/0045-development-decisions.md](./adr/0045-development-decisions.md).
- [tracking/README.md](./tracking/README.md) — tracking item store and generated view.
- [queue-lanes.md](./queue-lanes.md) — task queue lanes and control.
- [strategic-direction.md](./strategic-direction.md) — next bets and data-source
  gap analysis.
- [adr/](./adr/) — architecture decisions (historical records).
- [test-specs/README.md](./test-specs/README.md) — frozen per-function test
  specs.

## Documentation folders

Every `docs/` subfolder and its purpose; the full repository folder map is in
[DEVELOPMENT.md](../DEVELOPMENT.md#repository-layout).

- [adr/](./adr/) — architecture decision records (historical).
- [agent-changes/](./agent-changes/) — applyable agent-rulebook and workflow
  change proposals and records.
- [architecture/](./architecture/) — architecture audit ledger
  (`agreed-findings.md`), doc-code audit, and gRPC runtime spike.
- [assets/](./assets/) — diagram assets used by docs.
- [ci/](./ci/) — CI audit ledger (`agreed-findings.md`).
- [compliance/](./compliance/) — ODBC 3.5 compliance audit ledger
  (`agreed-findings.md`).
- [concurrency/](./concurrency/) — concurrency and thread-safety audit ledger
  (`agreed-findings.md`).
- [archive/](./archive/) — archived historical docs, including the old
  deferred store (`archive/deferred/`) and the archived roadmap
  (`archive/roadmap.md`); the canonical store is `tracking/`.
- [design-patterns/](./design-patterns/) — module design-patterns audit ledger
  (`agreed-findings.md`).
- [developer/](./developer/) — sidecar implementer guides: sidecar guide,
  conformance and conversion matrices, ODBC support, gRPC deployment, demos,
  and static analysis.
- [ffi/](./ffi/) — FFI/ABI and panic-safety audit ledger (`agreed-findings.md`).
- [memory/](./memory/) — memory and lifetime audit ledger (`agreed-findings.md`).
- [performance/](./performance/) — performance audit ledger
  (`agreed-findings.md`).
- [security/](./security/) — security audit ledger (`agreed-findings.md`).
- [test-specs/](./test-specs/) — frozen per-function test specs, grouped by
  phase.
- [testing/](./testing/) — test-quality audit ledger (`agreed-findings.md`).
- [tracking/](./tracking/) — canonical tracking items
  (`items/<YYYY-MM>/<id>.md`) and generated `items.csv`; see
  [tracking/README.md](./tracking/README.md).
- [wire/](./wire/) — wire-protocol audit ledger (`agreed-findings.md`).
- [workflow/](./workflow/) — queue-workflow audit ledger (`agreed-findings.md`).

Other top-level docs files: [complete_review_playbook.md](./complete_review_playbook.md)
(review prompt playbook), [queue-progress.md](./queue-progress.md) (queue
progress event contract), [security-review.md](./security-review.md) (reviewer
security checklist), [spec-precedence-audit.md](./spec-precedence-audit.md)
(capture-over-reference decisions), and historical plans
(`ipc-spine-fixes-plan.md`, `odbcinst-config-plan.md`,
`setup-dialog-plan.md`).

The old top-level paths (`docs/odbc-support.md`, `docs/grpc-deployment.md`,
`docs/java-power-bi-demo.md`, `docs/power-bi-connector-oauth-discovery.md`,
`docs/sidecar-guide.md`, `docs/conformance-matrix.md`,
`docs/conversion-matrix.md`, and `docs/roadmap.md`) remain as short pointer
stubs to the new paths.
