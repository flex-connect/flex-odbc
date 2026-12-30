# Document audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/document-audit/SKILL.md`
Tracked ledger (read only): `docs/architecture/doc-code-audit.md`

## Scope and method

Stages ran in order: claim inventory, evaluator check, reconciliation. The skill would apply doc-behind fixes. This run did not edit any document except files under `docs/grok-review/`.

A few current claims were re-read. The full claim map was not rebuilt.

## Findings

### High

#### DO-H1 — `SQLEndTran` docs and code still disagree

- Severity: High
- Tracking: ALREADY TRACKED `D89` (disputed)
- Evidence (inferred): `docs/architecture/doc-code-audit.md:1016-1030` says the rule still describes an autocommit-only no-op, while the code forwards `end_tran` when the sidecar is transaction-capable. ADR 0036 is still Proposed. This run did not re-read the rule file.
- Impact: a reader of the rule and a reader of the code get two contracts.
- Fix: the owner must accept ADR 0036 and update the rule, or revert the forwarding.
- Effort: M

#### DO-H2 — `SQLGetInfo` forwarding docs and code still disagree

- Severity: High
- Tracking: ALREADY TRACKED `D90` (disputed)
- Evidence (inferred): `docs/architecture/doc-code-audit.md:1033-1046` says the rule claims reference defaults, while the code forwards some InfoTypes when the sidecar advertises them. ADR 0027 and ADR 0029 are Proposed.
- Impact: same as D89. The contract is not settled.
- Fix: accept the ADRs and update the docs, or revert the forwarding.
- Effort: M

### Medium

#### DO-M1 — `.claude/rules` count and behavior text is still stale

- Severity: Medium
- Tracking: ALREADY TRACKED `D83`–`D88`
- Evidence (verified for D83 and D86): `.claude/rules/odbc-info.md:86-87` still says 65 supported ids, 93 exported symbols, and 30 wide forms. `.claude/rules/odbc-strings-wide.md:44` still says thirty wide entrypoints. The export list has 96 symbols and 31 wide forms. D84, D85, D87, and D88 were not re-read.
- Impact: the path-scoped rules are what coders follow. Stale counts and behavior text cause wrong work.
- Fix: operator update of the six rule files.
- Effort: S

#### DO-M2 — agent and ADR counts in the AI guide drifted again

- Severity: Medium
- Tracking: REGRESSION of `D96` and `D97`
- Evidence (verified): `docs/ai-assisted-development.md:64` says "twenty-one agents". `.claude/agents` has 35 files. Round 5 had already corrected this to thirty-four (`doc-code-audit.md:981`). ADR and skill counts were not re-read on the later lines.
- Impact: the guide under-counts the agents a new reader will find.
- Fix: set the agent count to 35, and re-check the ADR and skill counts on the same page.
- Effort: S

### Low

#### DO-L1 — wire rule still omits date and time, and misplaces `PAGE_SIZE`

- Severity: Low
- Tracking: ALREADY TRACKED `F28` for date/time. NEW for the `PAGE_SIZE` path. Also overlaps architecture AR-L2 and AR-L3.
- Evidence (verified): `.claude/rules/wire-protocol.md:100-101` and `:110`. `proto/row.proto:31-32`. `sdk/src/odbc_types.rs:335`.
- Impact: the normative wire rule is stale.
- Fix: update those two sentences.
- Effort: S

#### DO-L2 — conformance matrix still says 95 exported symbols

- Severity: Low
- Tracking: ALREADY TRACKED `F27`
- Evidence (verified): `docs/developer/conformance-matrix.md:134` says `95 exported symbols`. The export list has 96.
- Impact: the support text disagrees with the export list.
- Fix: change 95 to 96, and fix the guard so this cannot drift again.
- Effort: S

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 2 | 0 |
| Medium | 0 | 1 | 1 |
| Low | 0 | 1 | 1 |

DO-L1 is counted as an update because it mixes tracked F28 with a new path error. DO-M2 is a regression of D96/D97.

Low findings listed: 2. None cut.
