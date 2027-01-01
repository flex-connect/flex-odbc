---
paths:
  - "docs/adr/**"
  - "docs/adr/*.md"
---

## ADR process

- **Index.** `docs/adr/README.md` lists every ADR with its status, date, and implementation state.
- **Numbering.** An ADR is `docs/adr/NNNN-<slug>.md` with the next free
  four-digit number. Never reuse or renumber an ADR. A changed decision is a
  new ADR that supersedes the old one; do not rewrite an accepted decision in
  place. An amendment that does not change the decision edits the ADR and
  records the amendment in its grill notes.
- **Header.** Every ADR opens with `# NNNN — <title>` and a bullet list:
  `Status`, `Date`, `Deciders`, `Related`, `Amends` (or `Supersedes`),
  `Wire impact`, and `Grill`. Status is `Proposed` until the owner approves
  it; the owner is the only one who moves it to `Accepted`.
- **Grill line.** The header carries exactly one of:
  - `- **Grill:** required — [notes](grill-notes/NNNN-<slug>-grill-notes.md)`
  - `- **Grill:** not required — <reason>`
  A grill is required when the ADR changes the wire protocol, a proto field,
  or a capability bit; the public SDK or C ABI surface; a guarded invariant in
  `CLAUDE.md`; security, TLS, authentication, or credential handling; a
  cross-cutting refactor; a dependency or transport; or amends or supersedes
  an accepted ADR's decision. A small ADR that changes no decision records
  `not required` with a reason.
- **Grill notes.** A required grill writes
  `docs/adr/grill-notes/NNNN-<slug>-grill-notes.md` (or a group file
  `NNNN-MMMM-grill-notes.md` in `docs/adr/grill-notes/` covering a range) following the
  format of `docs/adr/grill-notes/0015-0017-grill-notes.md`: a `## Method` section naming at
  least two reviewer lenses (`reference`, `code-impact`, `adversarial`), and a
  challenge table whose rows are `| G<n> | Lens | Challenge | Resolution |
  Amendment |`. Every resolution starts with `resolved`, `partial`, or `open`;
  an `open` row states the owner question and ends with `?`. The procedure is
  `.claude/skills/adr-grill/SKILL.md`.
- **Companion notes.** Non-decision sections live in
  `docs/adr/notes/NNNN-<slug>.md`; the ADR keeps the heading with a pointer.
  Decisions stay in the ADR; never split a decision across files.
- **Check.** Run `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main`
  before committing an ADR. The gate and the `Docs checks` CI job run the same
  check. ADRs that predate this rule (present and unchanged at the baseline
  ref) are grandfathered.
- **Owner approval.** The grill is advice, not approval. An ADR with an `open`
  challenge is reported to the owner with the exact question; it is not
  accepted until the owner decides.
