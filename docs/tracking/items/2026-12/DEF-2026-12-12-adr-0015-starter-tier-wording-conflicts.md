---
id: DEF-2026-12-12-adr-0015-starter-tier-wording-conflicts
kind: def
state: resolved
status_text: resolved (2026-12-20, 0-adr-0015-consequences-wording / #643)
title: ADR 0015 starter tier wording conflicts with the skip rule
date: 2026-12-12
track: docs
order: 114
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `0-rust-starter`
- Observed: ADR 0015 §4 lets `--allow-unsupported` skip only a declared,
  sidecar-attributed `HYC00`; `SQLExecDirect`, `SQLExecute`, `SQLFetch`,
  `SQLGetInfo`, and the connect entrypoints are `HostPreRoundTrip` and never
  skippable (pinned by `cli_undeclared_hyc00_fails_even_with_the_flag`). The
  Consequences in §8 say CI runs the C#/Rust starters with
  `--allow-unsupported` plus their `--case` selection, which reads as the full
  function-replay wave. A minimal starter that returns `HYC00` for every other
  statement cannot pass that wave.
- Expected: the §8 Consequences state that the function-replay tier gates the
  mock and Java only; the starters are gated on lifecycle plus their selected
  query case, and the full wave stays their implementer to-do list. §1 already
  says the SDK's conformance obligation is tested against the mock, not every
  sample.
- Needed: owner confirmation of the ADR wording amendment. `0-rust-starter`
  implements the corrected reading (lifecycle plus `--queries --case
  customer_types`, no replay wave); `0-csharp-starter` follows it. No code or
  baseline change beyond that.
- Resolved: #643 (`111a0122`) amended the ADR 0015 Consequences to state that
  the function-replay wave gates the mock and Java only and the C#/Rust
  starters are gated on lifecycle plus their selected `--queries --case`; the
  full wave stays their implementer to-do list.
