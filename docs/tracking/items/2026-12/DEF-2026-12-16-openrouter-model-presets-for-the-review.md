---
id: DEF-2026-12-16-openrouter-model-presets-for-the-review
kind: def
state: resolved
status_text: resolved (2026-12-19, 11-second-family-reviewer)
title: OpenRouter model presets for the review agents
date: 2026-12-16
track: tooling
order: 77
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: scheduler, while reconciling the six external review passes.
- Observed: every agent runs on the same default preset, so a cold-read
  proposer and an ADR-anchored adjudicator share one model's priors. The
  intake showed the misses clustered in adversarial input, guard reachability,
  and FFI/Win32 lifetime, not in sampling settings.
- Expected: `docs/ai-assisted-development.md` §3.1 — three presets (`quick`,
  `standard`, `deep`) assigned by role, with reasoning effort and output cap as
  the levers; a second model family for the cold-read proposer where one is
  available.
- Needed: rerun one source review under the new presets and score accepted
  versus refuted findings against the six-ledger benchmark. The operator
  created `deepseek-quick`, `deepseek-standard`, and `deepseek-max` and mapped
  them to the `haiku`, `sonnet`, and `opus` aliases; each agent's `model:`
  frontmatter now names its alias.
- Benchmark (2026-12-19, `11-second-family-reviewer`): PASS.
  - Candidate: the `fable` alias (`@preset/minimax-m4-review[1m]`, model
    `minimax/minimax-m4`, reasoning medium).
  - Source review: the `workflow-evaluator` stage-2 cold-read pass at tree
    `307f4781` (the 2026-12-18 G7/G8 adjudication tree).
  - Candidate findings: 13 new findings W11-W23 (3 high, 3 medium, 7 low), all
    accepted-new (confirmed at `307f4781`), plus 2 prior findings re-verified
    as still present (W3 partially fixed, W5 still open), both accepted ledger
    matches; 0 refuted, 0 withdrawn, 0 rejected, 0 already-known.
  - Counts: T=15, A=15, R=0, K=0, N=13; precision A/(A+R) = 1.00.
  - Prior findings re-verified at `307f4781`: W3 partially fixed (accepted
    ledger match, medium), W5 still open (accepted ledger match, medium); W1,
    W2, W4, W6, W7, W8, and W10 fixed; W9 not re-verified.
  - Pass rule: T >= 5 (15); precision 1.00 >= 0.50; at least 2 accepted
    findings match accepted ledger findings (W3, W5, both medium); every
    accepted finding's cited `file:line` exists at `307f4781` and the architect
    confirms the defect. Result: PASS.
  - Scoring:

    | Candidate finding | Ledger match | Disposition |
    |---|---|---|
    | W11 | new | accepted |
    | W12 | new | accepted |
    | W13 | new | accepted |
    | W14 | new | accepted |
    | W15 | new | accepted |
    | W16 | new | accepted |
    | W17 | new | accepted |
    | W18 | new | accepted |
    | W19 | new | accepted |
    | W20 | new | accepted |
    | W21 | new | accepted |
    | W22 | new | accepted |
    | W23 | new | accepted |
    | W3 (prior finding re-verified) | W3 | accepted (partially fixed) |
    | W5 (prior finding re-verified) | W5 | accepted (still open) |
