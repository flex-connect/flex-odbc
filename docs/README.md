# flex-odbc documentation

Two audiences: **sidecar implementers** who build an ODBC driver on flex-odbc,
and **developers and contributors** who work on flex-odbc itself. flex-odbc
does not ship an end-user driver; each driver owns its own installation,
configuration, and end-user documentation.

## Sidecar implementers

- [developer/sidecar-guide.md](./developer/sidecar-guide.md) — write a sidecar: lifecycle, protocol, paging, SQLSTATEs, timeouts, samples.
- [developer/conformance-matrix.md](./developer/conformance-matrix.md) — per-export host-verified behavior and test of record.
- [developer/conversion-matrix.md](./developer/conversion-matrix.md) — data type conversion for `SQLGetData`, `SQLBindCol`, and `SQLBindParameter`.
- [developer/odbc-support.md](./developer/odbc-support.md) — supported ODBC entrypoints by use case, with status and known gaps.
- [developer/grpc-deployment.md](./developer/grpc-deployment.md) — TLS gRPC deployment, certificates, tokens, configuration, and the Windows installer.
- [developer/oauth.md](./developer/oauth.md) — host OAuth2 configuration, discovery, flows, token handling, refresh, and redaction.
- [test-harness/README.md](../test-harness/README.md) — reusable conformance harness.
- [samples/](../samples/) — Rust, C#, and Java reference sidecars.

## Contributors

- [BUILD.md](../BUILD.md) — prerequisites, build, installer, release.
- [DEVELOPMENT.md](../DEVELOPMENT.md) — repository layout, layers, test tiers.
- [CONTRIBUTING.md](../CONTRIBUTING.md) — branch/PR process, shell commands, and code style.
- [developer/ai-assisted-development.md](./developer/ai-assisted-development.md) — agentic workflow: roles, queue, boundaries, failure handling.
- [developer/queue-lanes.md](./developer/queue-lanes.md) — task queue lanes, delivery, and locking.
- [developer/queue-triage.md](./developer/queue-triage.md) — blocked-task triage, conflict repair, and fixture-freeze and reviewer-tree guards.
- [developer/queue-commands.md](./developer/queue-commands.md) — queue script command reference, flags, and self-tests.
- [developer/queue-progress.md](./developer/queue-progress.md) — queue progress event contract.
- [developer/security-review.md](./developer/security-review.md) — reviewer security checklist and static-analysis coverage.
- [developer/strategic-direction.md](./developer/strategic-direction.md) — next bets and data-source gap analysis.
- [developer/agent-briefs.md](./developer/agent-briefs.md) — agent spawn briefs.
- [developer/definition-of-done.md](./developer/definition-of-done.md) — per-entrypoint checklist.
- [archive/phases.md](./archive/phases.md) — phase history and delivery labels.
- [adr/0045-development-decisions.md](./adr/0045-development-decisions.md) — development decisions D1–D21.
- [adr/README.md](./adr/README.md) — architecture decisions (historical).
- [tracking/README.md](./tracking/README.md) — tracking item store.
- [test-specs/README.md](./test-specs/README.md) — frozen test specs.

## Folders

- [adr/](./adr/) — architecture decision records.
- [audits/README.md](./audits/README.md) — cumulative audit ledgers.
- [assets/](./assets/) — diagram assets.
- [archive/](./archive/) — archived historical docs and plans; the canonical tracking store is `tracking/`.
- [developer/](./developer/) — sidecar implementer and contributor guides.
- [test-specs/](./test-specs/) — frozen per-function test specs by phase.
- [tracking/](./tracking/) — canonical tracking items and generated view.

Audit snapshots (`docs/architecture/`, `docs/security/`, and similar) are
git-ignored; refresh them with the matching cartographer/evaluator agents.

Top-level pointer stubs: [roadmap.md](./roadmap.md), [deferred.md](./deferred.md).
