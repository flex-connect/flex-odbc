---
id: WFL054-permission-deny-prefix-broad-allow
kind: grooming
state: resolved
status_text: resolved (2026-12-31, PR #1191)
title: permission deny rules are prefix-based and the committed allow list is broad
date: 2026-12-27
track: workflow
priority: medium
effort: L
rationale: permission deny rules are prefix-based and the committed allow list is broad
evidence: Defect: `.claude/settings.json` denies only `git merge|rebase|reset|clean` and `gh issue create`; no `git push` deny; allows `PowerShell(cargo run:*)`, `PowerShell(mvn:*)`, `PowerShell(dotnet run:*)`; `Get-BaseDeniedTools` applies only to processes the runner launches.
action: deny `git push:*`, `git -C:*`, `git branch -D:*`, `git worktree remove --force:*`, `gh pr merge:*`, `gh api:*`, `Remove-Item -Recurse:*`; narrow `cargo run:*` to the harness and perf forms and `mvn:*` to `mvn -B -f samples/java-sample/pom.xml:*`.
source: docs/workflow/agreed-findings.md
plan: PT-06, PT-21
updated: 2026-12-31
---

- Defect: `.claude/settings.json` denies only `git merge|rebase|reset|clean`
  and `gh issue create`; no `git push` deny; allows `PowerShell(cargo run:*)`,
  `PowerShell(mvn:*)`, `PowerShell(dotnet run:*)`; `Get-BaseDeniedTools`
  applies only to processes the runner launches.
- Fix shape: deny `git push:*`, `git -C:*`, `git branch -D:*`,
  `git worktree remove --force:*`, `gh pr merge:*`, `gh api:*`,
  `Remove-Item -Recurse:*`; narrow `cargo run:*` to the harness and perf
  forms and `mvn:*` to `mvn -B -f samples/java-sample/pom.xml:*`.
- Correction: prefix denies are bypassable; the hook from WFL053-primary-checkout-guard-gaps should also
  catch `git push` to `main` patterns.
- Disposition: accepted (medium), operator-applied draft under
  `docs/agent-changes/`.
- Grok 2026-12-24: M6 (matched; still open — deny list unchanged, no
  `git push` deny, broad `cargo run`/`mvn`/`dotnet run` allows).
- Resolved (2026-12-31, PR #1191, `ca2a4bb1`): `.claude/settings.json` denies
  `git push`, `git -C`, `git branch -D`, `git worktree remove --force`,
  `gh pr merge`, `gh api`, and `Remove-Item -Recurse` on both Bash and
  PowerShell; `cargo run` is narrowed to the harness and perf forms, `mvn` to
  `mvn -B -f samples/java-sample/pom.xml`, and `dotnet run` to the baseline
  project; `block-primary-checkout-shell-writes.mjs` also catches `git push`
  to `main`. Draft `docs/agent-changes/settings-guardrails.md` marked applied.
