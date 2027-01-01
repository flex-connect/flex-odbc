# Audit ledgers

Cumulative, append-only audit ledgers. Each ledger keeps every prior finding
ID; a later audit may update a finding's status and evidence but must not drop
or renumber an ID. `scripts/check-audit-deliverable.ps1` enforces this in the
gate and CI.

| Domain | Ledger | ID prefix |
|---|---|---|
| Architecture | [architecture/agreed-findings.md](./architecture/agreed-findings.md) | `ARC` |
| Documentation | [architecture/doc-code-audit.md](./architecture/doc-code-audit.md) | `DOC` |
| CI | [ci/agreed-findings.md](./ci/agreed-findings.md) | `CI` |
| Compliance | [compliance/agreed-findings.md](./compliance/agreed-findings.md) | `CMP` |
| Concurrency | [concurrency/agreed-findings.md](./concurrency/agreed-findings.md) | `CON` |
| Design patterns | [design-patterns/agreed-findings.md](./design-patterns/agreed-findings.md) | `DP` |
| FFI | [ffi/agreed-findings.md](./ffi/agreed-findings.md) | `FFI` |
| Memory | [memory/agreed-findings.md](./memory/agreed-findings.md) | `MEM` |
| Performance | [performance/agreed-findings.md](./performance/agreed-findings.md) | `PRF` |
| Security | [security/agreed-findings.md](./security/agreed-findings.md) | `SEC` |
| Testing | [testing/agreed-findings.md](./testing/agreed-findings.md) | `TST` |
| Wire protocol | [wire/agreed-findings.md](./wire/agreed-findings.md) | `WIR` |
| Workflow | [workflow/agreed-findings.md](./workflow/agreed-findings.md) | `WFL` |

A finding ID is `<CODE><NNN>` (three-digit zero-padded; `DP` and `CI` are
two-letter codes). A tracking item for a finding shares the number and adds a
slug: `ARC026-ansi-truncation-reencode`; see
[`docs/tracking/README.md`](../tracking/README.md). The old prefixes were
renamed in 2027-01 (`CI` and `DP` are unchanged); see
[`docs/tracking/id-migration-2027-01.md`](../tracking/id-migration-2027-01.md).

Generated audit snapshots (`*-map.md`, `*-review.md`, `code-map.md`,
`design-review.md`, `doc-map.md`, `doc-review.md`) stay in their domain
folders (`docs/architecture/`, `docs/<domain>/`), and backlog snapshots
(`backlog-map.md`, `backlog-review.md`) stay in `docs/tracking/`; all are
git-ignored, not tracked, and refreshed by the cartographer and evaluator
agents.
