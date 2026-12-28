---
id: DEF-2026-12-11-scorecard-ciibestpracticesid-no-openssf
kind: def
state: resolved
status_text: resolved (2026-12-22, codeql-scorecard-hygiene)
title: Scorecard CIIBestPracticesID: no OpenSSF Best Practices badge
date: 2026-12-11
track: ci
order: 157
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Task: codeql-scorecard-hygiene
- Found by: architect, while triaging the code-scanning alerts after PR #432
- Observed: code scanning alert #73 (`Scorecard/CIIBestPracticesID`,
  `refs/heads/main`) reports `score is 0: no effort to earn an OpenSSF best
  practices badge detected`.
- Expected: the project registers at <https://www.bestpractices.dev/> and links
  its badge from the README, as the README already does for the Scorecard badge.
- Needed: a maintainer registers `flex-connect/flex-odbc`, completes the
  self-assessment, and adds the badge. The action is external to this
  repository.
- Resolved: task `codeql-scorecard-hygiene`: the README links the OpenSSF Best
  Practices badge for project 18024 since #450, with the questionnaire
  completion external to the repository.
