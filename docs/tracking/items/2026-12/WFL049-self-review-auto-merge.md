---
id: WFL049-self-review-auto-merge
kind: grooming
state: resolved
status_text: resolved (partial, step 1 deferred; 2026-12-30, task WFL049-self-review-auto-merge, PR #1114)
title: one model reviews its own work, and merges are automatic
date: 2026-12-27
track: workflow
priority: high
effort: L
rationale: one model reviews its own work, and merges are automatic
evidence: `docs/claude-code-token-tuning.md:9`; `docs/ai-assisted-development.md:119,419`; `CLAUDE.md:205`; PRs #747–#749 merged with 0 GitHub reviews; #749 fixed a Critical pyodbc bug (`is_known_c_type` omitted `SQL_C_LONG`/`SQL_C_SHORT`/`SQL_C_TINYINT`).
action: accepted (partial, high). Steps 2–3 (CODEOWNERS plus required owner review; fix the `CLAUDE.md:205` / `ai-assisted-development.md:419` conflict) → `11-merge-policy-codeowners`. Step 4 (every supported conformance-matrix cell has a test ID) → `11-conformance-matrix-test-ids`.
source: docs/workflow/agreed-findings.md
plan: PT-06
updated: 2026-12-31
---

- Defect: the reviewer is the coder's twin model, merges are automatic, the
  docs disagree on whether an agent may merge its own PR, and
  `docs/conformance-matrix.md` "supported" cells have no test IDs.
- Evidence: `docs/claude-code-token-tuning.md:9`;
  `docs/ai-assisted-development.md:119,419`; `CLAUDE.md:205`; PRs #747–#749
  merged with 0 GitHub reviews; #749 fixed a Critical pyodbc bug
  (`is_known_c_type` omitted `SQL_C_LONG`/`SQL_C_SHORT`/`SQL_C_TINYINT`).
- Correction: the runner spawns `task-architect`, not the reviewer, and the
  reviewer is `model: opus` in frontmatter; the "one model" claim is stale for
  the agent files (see WFL109). Step 1 (different-family reviewer on risky
  diffs) is already recorded in `docs/deferred.md:2055-2068` and is blocked on
  an operator second-family preset; not tasked.
- Disposition: accepted (partial, high). Steps 2–3 (CODEOWNERS plus required
  owner review; fix the `CLAUDE.md:205` / `ai-assisted-development.md:419`
  conflict) → `11-merge-policy-codeowners`. Step 4 (every supported
  conformance-matrix cell has a test ID) → `11-conformance-matrix-test-ids`.
- Grok 2026-12-24: H1 (matched; no second-family reviewer live, CODEOWNERS
  PRs merge without approval; step 1 still deferred).
- PR: #1114
- Resolved (2026-12-30, task WFL049-self-review-auto-merge): verified at the branch base —
  `.github/CODEOWNERS` covers the protected surfaces (`.github/CODEOWNERS`,
  `.claude/`, `CLAUDE.md`, `.github/workflows/`, `scripts/queue-*.ps1`,
  `proto/`, `sdk/src/odbc/ffi/`, `deny.toml`, `Cargo.toml`); `CLAUDE.md` and
  `docs/ai-assisted-development.md` agree on the merge policy (the runner
  auto-merges queued tasks not touching CODEOWNERS paths, a human merges
  CODEOWNERS paths, direct pushes to `main` are forbidden);
  `docs/developer/conformance-matrix.md` names a test ID for every supported
  cell. Step 3 (merge-policy conflict) landed in #784; steps 2 and 4
  (CODEOWNERS and conformance test IDs) landed in #786; step 1
  (different-family reviewer on risky diffs) stays deferred on an operator
  second-family preset.
