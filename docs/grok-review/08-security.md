# Security audit

Date: 2026-12-31
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/security-audit/SKILL.md`
Tracked ledger (read only): `docs/security/agreed-findings.md`

## Method

Deep re-run. The cartographer mapped TLS, bearer auth, trace redaction, server auth order, connection caps, and supply-chain files. The evaluator read `sdk/src/ipc/grpc.rs` TLS setup and the pinned verifier, `sdk/src/transport.rs` pin check, `crates/flex-odbc-server/src/config.rs` token compare, `service.rs` auth-before-dispatch, `server.rs` pre-auth cap, `sdk/src/redact.rs`, `deny.toml`, and the CI deny command.

Ran on Linux: `cargo deny check advisories licenses sources` exited 0 (`advisories ok, licenses ok, sources ok`). `cargo audit` exited 0 after scanning 207 crates; the log printed no advisory. CodeQL alerts were not listed: `pwsh` is not installed, and the alert API was not called. No secret value was printed.

## Findings

No Critical or High finding was proven. Server `Call` authorizes before dispatch (`crates/flex-odbc-server/src/service.rs:315-321`). The pre-auth cap drops extra sockets (`crates/flex-odbc-server/src/server.rs:146-149`). Trace redaction replaces `PWD` and the other reserved keys (`sdk/src/redact.rs:9-16`).

### Medium

#### SE-M1 — the launch pin verifier ignores certificate time

- Severity: Medium
- Tracking: NEW
- Evidence (verified): `sdk/src/ipc/grpc.rs:304-318` `verify_server_cert` accepts a leaf when `pin.accepts_leaf` matches the SPKI hash. The `_now` argument is unused. `sdk/src/transport.rs:44-49` compares only the SPKI SHA-256. Handshake signatures are still checked (`grpc.rs:321-336`).
- Impact: an expired or not-yet-valid child certificate is accepted if the key matches the pin. The pin still blocks a different key. A stolen child key stays usable after the certificate expires.
- Fix: after the pin matches, check the leaf validity window against `_now`, or document that launch pins ignore expiry and keep the child key lifetime short.
- Effort: S

### Low

#### SE-L1 — CI `cargo deny` still omits `bans`

- Severity: Low
- Tracking: ALREADY TRACKED `S5`
- Evidence (verified): `.github/workflows/ci.yml:220` runs `cargo deny check advisories licenses sources`. `deny.toml` has no `[bans]` table. This Linux run used the same three checks and they passed.
- Impact: a banned crate is not rejected by CI.
- Fix: add `bans` to the CI command, or change the policy text to match CI.
- Effort: S

#### SE-L2 — Dependabot minor and patch updates still auto-merge

- Severity: Low
- Tracking: ALREADY TRACKED `S14`
- Evidence (verified): `.github/workflows/dependabot-auto-merge.yml:20-33` enables auto-merge for every Dependabot pull request.
- Impact: a bad minor update can land after checks, with no human review.
- Fix: require a human review, or record this as accepted policy.
- Effort: S

#### SE-L3 — bearer compare returns early when lengths differ

- Severity: Low
- Tracking: NEW
- Evidence (verified): `crates/flex-odbc-server/src/config.rs:173-176` returns false at once when the token lengths differ. Equal lengths are compared without an early exit (`:177-181`).
- Impact: a caller can learn the token length from timing. The token bytes are not leaked by this branch.
- Fix: compare against a fixed maximum length, or document the length leak as accepted.
- Effort: S

#### SE-L4 — Unix fuzz job still skips the host parsers

- Severity: Low
- Tracking: ALREADY TRACKED `S8`, update. The workflow comment now names `sql_normalize`.
- Evidence (verified): `.github/workflows/fuzz.yml:43-47` fuzzes only the protobuf target. It says the config and `sql_normalize` targets need the Windows host crate.
- Impact: those parsers are not in the Unix fuzz job.
- Fix: move the pure parsers to a crate that builds on Linux, or keep the gap documented.
- Effort: M

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 1 | 0 | 0 |
| Low | 1 | 2 | 1 |

First run: 0 Critical, 0 High, 0 Medium, 3 Low.
This run: 0 Critical, 0 High, 1 Medium, 4 Low.

Low findings listed: 4. None cut.
