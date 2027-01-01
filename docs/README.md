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
- [developer/ai-assisted-development.md](./developer/ai-assisted-development.md) — the agentic
  development workflow: roles, queue, boundaries, and blocked-task recovery.
- [developer/phases.md](./developer/phases.md) — phase history and delivery
  labels; [developer/agent-briefs.md](./developer/agent-briefs.md) — agent
  spawn briefs; [developer/definition-of-done.md](./developer/definition-of-done.md)
  — per-entrypoint checklist; decisions D1–D21 are in
  [adr/0045-development-decisions.md](./adr/0045-development-decisions.md).
- [tracking/README.md](./tracking/README.md) — tracking item store and generated view.
- [developer/queue-lanes.md](./developer/queue-lanes.md) — task queue lanes and control.
- [developer/queue-progress.md](./developer/queue-progress.md) — queue progress
  event contract.
- [developer/security-review.md](./developer/security-review.md) — reviewer
  security checklist.
- [developer/strategic-direction.md](./developer/strategic-direction.md) — next bets and data-source
  gap analysis.
- [adr/README.md](./adr/README.md) — architecture decisions (historical records).
- [test-specs/README.md](./test-specs/README.md) — frozen per-function test
  specs.

## Documentation folders

Every `docs/` subfolder and its purpose; the full repository folder map is in
[DEVELOPMENT.md](../DEVELOPMENT.md#repository-layout).

- [adr/README.md](./adr/README.md) — architecture decision records (historical).
- [audits/](./audits/) — cumulative audit ledgers, one per domain; see
  [audits/README.md](./audits/README.md).
- [assets/](./assets/) — diagram assets used by docs.
- [archive/](./archive/) — archived historical docs: the old deferred store
  (`archive/deferred.md`, `archive/deferred/`), the archived roadmap
  (`archive/roadmap.md`), the gRPC
  runtime spike (`archive/grpc-runtime-spike.md`), the review playbook
  (`archive/complete_review_playbook.md`), the spec-precedence audit
  (`archive/spec-precedence-audit.md`), the archived agent-rulebook and
  workflow change proposals and records (`archive/agent-changes/`), and
  historical plans
  (`archive/ipc-spine-fixes-plan.md`, `archive/odbcinst-config-plan.md`,
  `archive/setup-dialog-plan.md`); the canonical store is `tracking/`.
- [developer/](./developer/) — sidecar implementer guides (sidecar guide,
  conformance and conversion matrices, ODBC support, gRPC deployment, demos,
  [static analysis](./developer/static-analysis.md)) and workflow/process
  guides (ai-assisted development, queue lanes, queue progress, security
  review, strategic direction).
- `<domain>/` (`architecture/`, `compliance/`, `concurrency/`,
  `design-patterns/`, `ffi/`, `memory/`, `performance/`, `security/`,
  `testing/`, `wire/`, `workflow/`) — git-ignored audit snapshots
  (`*-map.md`, `*-review.md`) stay in their domain folders; tracked ledgers
  live in `audits/`.
- [test-specs/](./test-specs/) — frozen per-function test specs, grouped by
  phase.
- [tracking/](./tracking/) — canonical tracking items
  (`items/<YYYY-MM>/<id>.md`) and generated `items.csv`; see
  [tracking/README.md](./tracking/README.md).

The remaining top-level pointer stubs are [docs/roadmap.md](./roadmap.md) and
[docs/deferred.md](./deferred.md).
