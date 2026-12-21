# ADR 0031 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-21. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens:

- reference — verified every normative claim against the Microsoft ODBC
  reference page for SQLGetInfo (`SQL_SUBQUERIES`, `SQL_UNION`,
  `SQL_KEYWORDS`, the `08003` row, and the default-value table), the phase-4
  spec's Reference digest, Defined InfoTypes catalog, capability defaults,
  override rules, hello advertisement, and "Conflicts / pending", and the
  existing ADRs (0028, 0027, 0001, 0007, 0010, 0017, 0019, 0026);
- code-impact — verified every claim about current code (file:line):
  `defined_format`, `capability_value`, `advertisable_info_type`,
  `MAX_ADVERTISED_TEXT_BYTES`, `validate_advertised_value`, `is_host_owned`,
  `INFO_OVERRIDE_NAMES`, the capability InfoType constants, the FFI
  availability rule, `config.rs`, the mock fixture table and malformed cases,
  the `with_config` removal list, the existing count assertions, and the docs
  (`BUILD.md`, sidecar guide, conformance matrix);
- adversarial — attacked the decision itself: the widening-clause wording for
  data-source-attributed `SQL_KEYWORDS`, ADR 0027 coordination, the SQL-92
  Entry floor, host-owned pre-connect availability, the dedicated mock
  variable's empty-string and both-variables behavior, malformed-case
  coverage, the Amends list, and the test plan.

One counter-round: the architect replied to every first-pass challenge. All
three lenses conceded every first-pass challenge. No lens raised a new
challenge in the counter-round.

## Outcome

15 challenges: 15 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | (R-G1) The ADR calls `SQL_KEYWORDS` a "driver/implementation SQL-feature InfoType" under ADR 0028's widening trigger, but the reference defines it as "all data source-specific keywords", and the ADR never restates the environment-wide omission rule for it. | resolved — the ADR drops the "driver/implementation" characterization, states `SQL_KEYWORDS` is data-source-attributed and advertisable only when the keyword list holds for every connection the environment serves (a multi-data-source sidecar omits it), and reads the widening clause as covering environment-wide capability values; the Slice 0 spec revision adds the environment-wide rule to the sidecar contract. | Context, decision 2, decision 5, Slice 0 |
| G2 | reference | (R-G2) The Amends paragraph says Slice 0 amends only the spec's "Advertisable capability ids", "Widening", and "Hello capability advertisement" sections, but the spec states the 61-id set and the 128-byte cap in many other sections. | resolved — Amends and Slice 0 list every affected section ("Scope of this slice", "Capability defaults", "Per-driver ODBCINST override" Precedence/Validation, "Availability", "Validation and fallback", "Implementation touch points", "Required tests", "Hello capability advertisement", "Replay plan", "Conflicts / pending"), and the tester amends every occurrence of the 61-id set, the 128-byte cap, and the 95/96 stay-at-0 rule. | Amends, Slice 0 |
| G3 | reference | (R-G3) The ADR says the reference's SQL-92 Entry implication for 95/96 is the existing tension recorded in the spec's "Conflicts / pending", but that section records 95/96 at 0 and the Entry claim without stating the Entry implication for 95/96. | resolved — the Slice 0 spec revision adds the 95/96 Entry implication (all `SQL_SUBQUERIES` bits, both `SQL_UNION` bits) to "Conflicts / pending" and lists it in Amends; the ADR says the spec records 95/96 at 0 under the Entry claim and this ADR adds the implication. | Context, Amends, Slice 0 |
| G4 | reference | (R-G4) "Where its backend supports them" reads as permitting partial bitmasks, while the reference's Entry rule is unconditional (all `SQL_SUBQUERIES` bits, both `SQL_UNION` bits). | resolved — reworded: a sidecar advertising 95/96 should advertise the full Entry bitmask when its backend supports them, or omit the id; the host does not validate the bits. | Context, alternatives |
| G5 | code-impact | (C-G1) The ADR claims the existing `wrong-variant` malformed case covers a number for `SQL_KEYWORDS` and text for `SQL_SUBQUERIES`/`SQL_UNION`, but `wrong-variant` is InfoType 88 (`SQL_GROUP_BY`) with `Text`. | resolved — the mock gains `keywords-number` (89, `Number`), `subqueries-text` (95, `Text`), and `union-text` (96, `Text`); the SDK conformance case list and the ADR are corrected. | Decision 5, Slice 1 |
| G6 | code-impact | (C-G2) The host-unit-test plan omits existing count assertions the widening breaks: `host_owned.len() == 71` (`info.rs:1386`), `capability.len() == 65` (`:1517`), `advertisable.len() == 61` (`:1518`), and `expected.len() == 65` (`:1131`). | resolved — the Slice 1 test plan adds the four assertion updates (71 -> 74, 65 -> 68, 61 -> 64, 65 -> 68 plus the three new capability rows). | Decision 5, Slice 1 |
| G7 | code-impact | (C-G3) The Amends header and Slice 0 list only three spec sections, but stale "61 advertisable" counts remain in Precedence, Validation and fallback, and the Replay plan. | resolved — the expanded Amends and Slice 0 section list covers every occurrence (including Precedence, Validation and fallback, and the Replay plan). | Amends, Slice 0 |
| G8 | adversarial | (A-G1) ADR 0027 decision 3 and the spec's "Conflicts / pending" say 72/95/96 stay at 0 until H2 decides, but Amends lists only ADR 0028 decisions 2/3/4/7 and three spec sections. | resolved — Amends adds ADR 0027 decision 3 and the spec's "Conflicts / pending"; the ADR states the host built-in defaults stay 0 while advertised values may be non-zero and the H2 ADR still owns the conformance claim. | Amends, decision 4 |
| G9 | adversarial | (A-G2) `SQL_KEYWORDS` is justified under ADR 0028's widening trigger, but the trigger says "driver/implementation SQL-feature InfoTypes" while the reference defines `SQL_KEYWORDS` as data-source-specific. | resolved — the widening clause is read as covering environment-wide capability values; the "driver/implementation" wording is dropped and the environment-wide contract for `SQL_KEYWORDS` is stated. | Context, decision 2 |
| G10 | adversarial | (A-G3) The dedicated `MOCK_SIDECAR_GET_INFO_KEYWORDS` variable cannot express the empty string because the mock's `env_var` helper filters empty values. | resolved — the mock reads the variable with `std::env::var` directly (not the `env_var` helper), so an empty value is distinguishable from unset; the test plan adds an empty-string advertisement test. | Decision 5, Slice 1 |
| G11 | adversarial | (A-G4) The ADR says the existing `wrong-variant` malformed case covers a number for `SQL_KEYWORDS` and text for `SQL_SUBQUERIES`/`SQL_UNION`, but `wrong-variant` is a single InfoType 88 `Text` entry. | resolved — new malformed cases `keywords-number`, `subqueries-text`, and `union-text` are added and the ADR is corrected. | Decision 5, Slice 1 |
| G12 | adversarial | (A-G5) The rejection of the SQL-92 Entry-floor defaults says "the host does not claim SQL features it does not implement", but the host reports `SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY`, which implies all `SQL_SUBQUERIES` bits and both `SQL_UNION` bits; "where its backend supports them" also weakens the Entry implication. | resolved — the ADR states the host's fixed Entry claim already implies the floor and the H2 ADR owns resolving it; the "does not claim" rationale and the "where its backend supports them" wording are dropped. | Context, alternatives |
| G13 | adversarial | (A-G6) The Amends header lists only three spec sections, but "Capability defaults", "Per-driver ODBCINST override" Precedence/Validation, "Implementation touch points", and "Conflicts / pending" also state the 61-id set or the 95/96 stay-at-0 rule. | resolved — Amends and Slice 0 list every affected spec section. | Amends, Slice 0 |
| G14 | adversarial | (A-G7) Making 89/95/96 host-owned extends the documented pre-connect deviation from the reference's `08003` row to three more ids, including data-source-specific `SQL_KEYWORDS`; the rejection of the advertisable-but-not-host-owned alternative rests on the internal invariant and pre-connect consistency, not a reference requirement. | resolved — the spec's "Conflicts / pending" and the ADR explicitly record the deviation extension (the existing documented host-owned pre-connect answer, consistent with the environment-wide advertisement installed at ENV allocation); 89/95/96 stay host-owned for consistency with the other 61 and the invariant. | Decision 2, consequences, Slice 0 |
| G15 | adversarial | (A-G8) The ADR says `SQL_KEYWORDS` cannot be expressed in the comma-separated variable, but a comma-free value is valid there; setting both variables emits a duplicate id 89, which the host treats as malformed-as-absent, and the ADR does not define that behavior. | resolved — the ADR states the comma-separated variable accepts a comma-free `SQL_KEYWORDS` value, a comma-containing list requires the dedicated variable, and if both variables supply `SQL_KEYWORDS` the mock emits two entries for id 89 and the host's existing duplicate-id rule treats it as malformed-as-absent (no new mock check). | Decision 5, consequences |
