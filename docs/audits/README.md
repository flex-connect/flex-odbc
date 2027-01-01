# Audit ledgers

Cumulative, append-only audit ledgers. Each ledger keeps every prior finding
ID; a later audit may update a finding's status and evidence but must not drop
or renumber an ID. `scripts/check-audit-deliverable.ps1` enforces this in the
gate and CI.

| Domain | Ledger | ID prefix |
|---|---|---|
| Architecture | [architecture/agreed-findings.md](./architecture/agreed-findings.md) | `F` |
| Documentation | [architecture/doc-code-audit.md](./architecture/doc-code-audit.md) | `D` |
| CI | [ci/agreed-findings.md](./ci/agreed-findings.md) | `CI` |
| Compliance | [compliance/agreed-findings.md](./compliance/agreed-findings.md) | `C` |
| Concurrency | [concurrency/agreed-findings.md](./concurrency/agreed-findings.md) | `T` |
| Design patterns | [design-patterns/agreed-findings.md](./design-patterns/agreed-findings.md) | `DP` |
| FFI | [ffi/agreed-findings.md](./ffi/agreed-findings.md) | `A` |
| Memory | [memory/agreed-findings.md](./memory/agreed-findings.md) | `M` |
| Performance | [performance/agreed-findings.md](./performance/agreed-findings.md) | `P` |
| Security | [security/agreed-findings.md](./security/agreed-findings.md) | `S` |
| Testing | [testing/agreed-findings.md](./testing/agreed-findings.md) | `Q` |
| Wire protocol | [wire/agreed-findings.md](./wire/agreed-findings.md) | `V` |
| Workflow | [workflow/agreed-findings.md](./workflow/agreed-findings.md) | `W` |

Generated audit snapshots (`*-map.md`, `*-review.md`, `code-map.md`,
`design-review.md`, `doc-map.md`, `doc-review.md`) stay in their domain
folders (`docs/architecture/`, `docs/<domain>/`), and backlog snapshots
(`backlog-map.md`, `backlog-review.md`) stay in `docs/tracking/`; all are
git-ignored, not tracked, and refreshed by the cartographer and evaluator
agents.
