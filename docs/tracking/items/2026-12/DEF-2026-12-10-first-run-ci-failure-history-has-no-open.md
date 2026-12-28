---
id: DEF-2026-12-10-first-run-ci-failure-history-has-no-open
kind: def
state: resolved
status_text: resolved (2026-12-10, task `7-ci-first-run-failures`)
title: First-run CI failure history has no open reproducible defect
date: 2026-12-10
track: tooling
order: 166
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while acting on the 2026-12-10 dev-flow analysis
- Observed: the `7-dev-flow-timing` analysis recorded 20 `checks-failed`
  events across its 107-delivery window (18.7%). The shared queue now holds 109
  task records (101 merged), where the same 20 events are 18.3% (19.8% of the
  merged deliveries). Eighteen are from 2026-12-08..09 under the pre-#304 CI
  layout and the old check-wait logic: 12 are real defects fixed by `debdad7`
  (#246), `32792eb` (#249), and `eb8251f` (#252); 3 are check-wait bugs (an
  immediate failure on an empty rollup or on a check at the completion cap)
  fixed by `db488db` (#285); and 3 are one Java-sample flake (#271) that passed
  on the same commit's rerun. The other 2 are #357's conformance-helper gap,
  fixed by `c09e1d5`. The `build-test` and legacy sample contexts are retired
  by #304 and #346. No `checks-failed` event occurs after #357; the 13 merged
  first-run passes are #361-#370, #388, #389, and #393.
- Expected: a fixes-only follow-up. The conformance callback helper was
  removed by `8-remove-oauth-custom-scheme` (owner decision 2026-12-17); the
  current gate exercises the DLL replay path that #246 missed; pending/no-rollup
  checks keep waiting under the hard cap. Nothing in the historical categories
  reproduces on the current workflow.
- Needed: no driver, wire, proto, CI-check, or baseline change. Keep the three
  sample jobs parallel and do not relax a required check. The follow-up was to
  classify the history, confirm the reproduction verdicts, and make the rate
  observable.
- Resolved: the classification table and the reproduction verdicts are in
  `docs/queue-progress.md` ("Delivery failure classification"). `-Progress`
  now prints a per-task `checks:` line and an aggregate `checks summary:` line
  that separates first-run real failures from retries and flakes by a documented
  precedence (`check-wait`, `real`, `retried`, `superseded`, `open`), pinned by
  the `delivery-checks-classification` cases in `-SelfTestTooling`. No
  workflow change was needed.
