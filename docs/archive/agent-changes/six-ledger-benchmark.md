# Six-ledger benchmark

Archived from `docs/developer/ai-assisted-development.md` §3.

- Candidate: the `fable` alias (`@preset/minimax-m4-review[1m]`, model
  `minimax/minimax-m4`, reasoning medium).
- Benchmark tree: `307f4781` (the 2026-12-18 G7/G8 adjudication tree).
- Source review: the `workflow-evaluator` stage-2 cold-read pass.
- Candidate findings: 13 new findings W11-W23 (3 high, 3 medium, 7 low), all
  accepted-new, plus 2 prior findings re-verified as still present (WFL003, WFL005),
  both accepted ledger matches; 0 refuted, 0 withdrawn, 0 rejected, 0
  already-known.
- Counts: T=15, A=15, R=0, K=0, N=13; precision A/(A+R) = 1.00.
- Matched ledger findings: WFL003 (partially fixed) and WFL005 (still open), both
  medium; WFL001, WFL002, WFL004, WFL006, WFL007, WFL008, and WFL010 fixed; WFL009 not re-verified.
- Pass rule: T >= 5; precision >= 0.50; at least 2 accepted findings match
  accepted ledger findings with at least one medium or higher; every accepted
  finding's cited `file:line` exists at `307f4781` and the architect confirms
  the defect.
- Result: PASS (2026-12-19); recorded in
  `docs/tracking/items/2026-12/WFL095-openrouter-model-presets-for-the-review.md`.
