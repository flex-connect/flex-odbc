---
name: adr-grill
description: Run the bounded multi-agent grill for a high-impact ADR (draft, three independent read-only reviewers with distinct lenses, one counter-round, architect resolution, grill notes, ADR amendments, check script). Use when writing or amending an ADR that touches the wire protocol, public SDK/ABI surface, a guarded invariant, security, or a cross-cutting refactor.
---

# ADR grill

An ADR is a decision record, not a design sketch. A high-impact ADR is grilled
before it is accepted: three independent read-only reviewers attack it from
different lenses, the author answers once, and the architect records what
changed and what is still open. The durable decisions belong in the ADR; the
review record belongs in `docs/adr/NNNN-...-grill-notes.md`.

The rule that decides when a grill is required is
`.claude/rules/adr-process.md`.

## When to run

Run the full grill (three lenses, one counter-round) when the ADR:

- changes the wire protocol, a proto field, or a capability bit;
- changes the public SDK or C ABI surface, or a guarded invariant in
  `CLAUDE.md`;
- changes security, TLS, authentication, or credential handling;
- is a cross-cutting refactor or a new dependency or transport;
- amends or supersedes an accepted ADR's decision.

A small ADR (a typo, a link, a clarification that changes no decision) records
`Grill: not required — <reason>` and runs no reviewers.

## Procedure

1. **Draft the ADR** at `docs/adr/NNNN-<slug>.md` with the next free number.
   Use the header fields in `.claude/rules/adr-process.md`, including
   `- **Grill:** required — [notes](NNNN-<slug>-grill-notes.md)`.
2. **Spawn three `adr-griller` agents in parallel** (read-only fan-out), one
   per lens: `reference`, `code-impact`, and `adversarial`. Give each the ADR
   path, its lens, and the round (`first`). Do not let one reviewer see
   another's challenges before the first pass returns.
3. **Answer every challenge** in a reply file or in the brief: for each `G<n>`,
   accept (with the amendment), reject (with evidence), or mark partial. Do
   not silently drop a high or medium challenge.
4. **One counter-round.** Send the replies back to the same three agents
   (resume each with its reply). Each concedes or defends with new evidence.
   No second counter-round; a challenge still disputed after this round is
   recorded as `open` with the exact owner question.
5. **Resolve and amend.** Apply the accepted amendments to the ADR. Record
   each challenge's resolution as `resolved`, `partial`, or `open`:
   - `resolved` — the ADR was amended or the challenge was withdrawn with
     evidence;
   - `partial` — a narrow technical definition or an owner decision on scope
     or timing remains, named in the row;
   - `open` — the owner must decide; the row states the question and ends
     with `?`.
6. **Write the grill notes** at `docs/adr/NNNN-<slug>-grill-notes.md` (or a
   group file `docs/adr/NNNN-MMMM-grill-notes.md` when one grill covers a
   range). Follow the format of `docs/adr/0015-0017-grill-notes.md`:

   ```markdown
   # ADR NNNN grill notes

   Review record, not normative. The durable decisions belong in the ADR.

   Date: YYYY-MM-DD. Scope: design only; no implementation was assessed.

   ## Method

   Three independent read-only reviewers, one per lens:
   - reference — ...
   - code-impact — ...
   - adversarial — ...

   One counter-round; the architect resolved every challenge.

   ## Outcome

   N challenges: N resolved, N partial, N open.

   ## Challenges

   | ID | Lens | Challenge | Resolution | Amendment |
   |---|---|---|---|---|
   | G1 | adversarial | ... | resolved — ... | ... |
   ```

7. **Check.** Run `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main` (or
   `-SelfTest`). It fails when a new ADR has no `Grill:` line, a required
   grill has no notes, the Method section names fewer than two lenses, a
   challenge row has no valid resolution, or an `open` row states no question.
8. **Owner approval.** The grill does not approve the ADR. The owner approves
   it; until then the ADR's Status is Proposed. An `open` challenge is a
   decision for the owner and is named in the architect's report.

## Guardrails

- The grillers are read-only leaves: they never edit, commit, push, or merge.
- The architect writes the ADR and the notes; the notes are a review record,
  not a second decision document.
- Under the task queue, the task architect runs this skill for an ADR task and
  may spawn `adr-griller` only for it. The main session runs it for an
  out-of-band ADR.
- A grill never blocks a task or a lane: an unresolved challenge is recorded
  as `open` and reported to the owner.
