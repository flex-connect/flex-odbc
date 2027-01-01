# ADR 0035 grill notes

Review record, not normative. The ADR is
[0035-sql-diag-class-origin.md](../0035-sql-diag-class-origin.md).

- **Date:** 2026-12-22
- **Scope:** docs-only decision record (no implementation in this task)
- **ADR status:** Accepted (2026-12-23, project-owner approval)

## Method

Three independent read-only `adr-griller` reviewers, one per lens, ran in
parallel on the draft ADR:

- **reference** — checked the ODBC 3.5 Programmer's Reference pages
  (`SQLGetDiagField`, `SQLSTATEs`, Appendix A, `SQLSTATE Mappings`) and
  ISO/IEC 9075-3 (SQL/CLI) subclause 5.3.7 against the draft's claims.
- **code-impact** — checked the draft's citations, spec references, and
  follow-up list against the repository (`sdk/src/odbc/ffi/diagnostics.rs`,
  the phase-5 and phase-10 specs, the ABI and conformance tests, the developer
  docs, and the rule draft).
- **adversarial** — attacked the draft's premise, internal consistency,
  evidence coverage, and the wire-evolution update.

One counter-round: the architect answered every challenge and revised the ADR
from class `HY` → `"ODBC 3.0"` to class `HY` → `"ISO 9075"`. The same three
reviewers were resumed with the replies. The reference and adversarial
reviewers conceded all their first-round challenges; the code-impact reviewer
conceded its first-round challenges and raised one new low challenge about the
ABI test wording, and the reference reviewer raised the same point as a new
low challenge. The architect applied the wording fix. All 19 challenges are
resolved; no `open` rows.

## Outcome

19 challenges (reference 7, code-impact 6, adversarial 6): 19 resolved, 0
partial, 0 open. The ADR was amended for every accepted challenge; the
amendments are listed in the table. The challenge IDs below are sequential
across the three lenses; the original per-lens ID is in the challenge text
(R = reference, C = code-impact, A = adversarial).

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | R1: Decision 1 keeps `"ODBC 3.0"` for class `HY`, contradicting the reference's class-origin rule (`"ODBC 3.0"` for class `IM` only) and the `SQLSTATE Mappings` page's alignment of `HYxxx` with Open Group/ISO. | resolved — decision changed to class `HY` → `"ISO 9075"` | Decision, Context, Rationale |
| G2 | reference | R2: the `SQL_DIAG_SUBCLASS_ORIGIN` row is consistent with `HY` being an ISO class with ODBC-specific subclasses; the draft's "contradiction" argument should be dropped. | resolved — the subclass row is described as governing the subclass portion; the contradiction argument is removed | Context, Rationale |
| G3 | reference | R3: the "Sequence of Status Records" rule ("SQLSTATEs defined by the Open Group CLI specification (classes 03 through HZ)") includes `HY`, contradicting the draft's claim that `HY` is not Open Group/ISO. | resolved — cited in Context and Rationale | Context, Rationale |
| G4 | reference | R4: the draft assigns `"ODBC 3.0"` to `HY` states (for example `HY000`, `HY092`) that the reference does not list as ODBC-specific. | resolved — all `HY` states derive `"ISO 9075"` for class origin; only class `IM` is `"ODBC 3.0"` | Decision |
| G5 | reference | R5: class origin and subclass origin differing is the reference's expected split (for example `42S02`), not an inconsistency. | resolved — the ADR states the split and that it is expected | Rationale |
| G6 | reference | R6: the draft misreads the `SQLSTATE Mappings` page; it says `HYxxx` align with Open Group and ISO standards. | resolved — the reading is corrected and the quote cited | Context, Rationale |
| G7 | code-impact | C1: the ADR cites record-fields spec item 1 for the class-origin deviation, but item 1 is the `SQL_DIAG_SUBCLASS_ORIGIN` decision; the class-origin deviation is in "Conflicts / pending" and "Resolved / out of scope" item 2. | resolved — citations corrected | Context, Consequences |
| G8 | code-impact | C2: `sql-get-diag-field-w.md` has no class-origin derivation text, so the draft's claim that it records the deviation is wrong; the spec update must add the decision note. | resolved — Consequences says the spec update adds a resolved-decision note | Consequences |
| G9 | code-impact | C3: the follow-up list omits `docs/developer/sidecar-guide.md`, the agent-changes rule draft, `docs/developer/conformance-matrix.md`, and the wire-evolution test-matrix row. | resolved — all four added to the follow-up list | Consequences |
| G10 | code-impact | C4: `Diagnostic.class_origin` is a plain proto3 string (no presence); empty means derive host-side, not an "optional field". | resolved — wording corrected | Header, Context |
| G11 | code-impact | C5: the unit test is the sole oracle for `HY` class origin; no ABI or conformance test exercises an `HY` record's derived class origin. | resolved — noted; the follow-up adds an ABI/conformance assertion for an `HY` record with empty `class_origin` | Decision, Consequences |
| G12 | adversarial | A1: the premise that `HY` is not Open Group/ISO is contradicted by the "Sequence of Status Records" ranking rule, the `SQLSTATEs` page, and the `SQLSTATE Mappings` page. | resolved — decision changed to `"ISO 9075"` and the evidence cited | Decision, Context, Rationale |
| G13 | adversarial | A2: the draft is internally inconsistent: it uses the subclass list to justify `HY` being ODBC-specific but rejects that list for `01S`/`42S`. | resolved — the class-portion rule is applied uniformly; the subclass list governs subclass origin only | Decision, Rationale |
| G14 | adversarial | A3: the decision covers all `HY` states, but the evidence covers only `HYT00`/`HYT01` and the listed subclasses. | resolved — the ADR justifies the whole class `HY` via ISO/IEC 9075-3 subclause 5.3.7 ("CLI-specific condition") | Context, Decision |
| G15 | adversarial | A4: follow-ups omit `docs/developer/sidecar-guide.md` and the agent-changes rule draft. | resolved — added | Consequences |
| G16 | adversarial | A5: no ABI or conformance test exercises `HY` derivation. | resolved — noted; the follow-up adds an ABI/conformance assertion | Decision, Consequences |
| G17 | adversarial | A6: the wire-evolution derivation sentence must be rewritten to keep `"ODBC 3.0"` for class `IM` only and `"ISO 9075"` otherwise including `HY`, not just reframed as a deviation. | resolved — Consequences now says the deviation sentence is removed and the test-matrix row updated | Consequences |
| G18 | code-impact | C6 (counter-round): the ADR says "the ABI test only checks class-`01` records", but the ABI test checks class-`42`/`28` records (`42S02`, `28000`) and the conformance test checks class-`01`; neither asserts class origin for an `HY` record. | resolved — wording corrected to "the ABI test checks class-`42`/`28` records and the conformance test checks class-`01` records, and neither asserts class origin for an `HY` record" | Decision |
| G19 | reference | R7 (counter-round): same ABI-test wording error as C6; the class-`01` assertion is the SDK conformance test `a_warning_reply_posts_its_diagnostics_in_order`. | resolved — same wording correction | Decision |
