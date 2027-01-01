---
id: WFL098-gitattributes-normalize
kind: def
state: resolved
status_text: resolved (2026-12-20, 11-gitattributes-normalize / #801)
title: Full-repo .gitattributes normalization
date: 2026-12-18
track: workflow
order: 57
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while `11-rulebook-consolidation` (Grok 07 DOC110-documentation-hygiene-items).
- Observed: the tree has 343 CRLF files including 18 under `.claude/`;
  `.gitattributes` is scoped to `*.ps1 text eol=lf` only.
- Expected: a full-repo normalization with `.gitattributes` covering the
  tracked text files, applied by the operator because the lane cannot write
  `.claude/`.
- Needed: an operator applies full-repo line-ending normalization and the 18
  `.claude/` renormalizations; the lane cannot write `.claude/`.
- Draft: `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md` (the
  operator commands for the 18 `.claude/` files in the primary checkout).
- Resolved: #801 (`149ae8f5`) extended `.gitattributes` to `* text=auto eol=lf`
  plus explicit extension rules and normalized the tracked tree; `git ls-files
  --eol` shows every tracked file LF in the index, including `.claude/` (0
  non-LF). The operator draft is marked applied.
