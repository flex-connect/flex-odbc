# 0035 — `SQL_DIAG_CLASS_ORIGIN` for SQLSTATE class `HY`

- **Status:** Accepted (2026-12-23, project-owner approval).
- **Implementation:** implemented — `sdk/src/odbc/ffi/diagnostics.rs`
- **Date:** 2026-12-22
- **Deciders:** project owner (sign-off), task architect (design)
- **Related:** [SQLGetDiagField function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17),
  [SQLSTATEs](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/sqlstates?view=sql-server-ver17),
  [Appendix A: ODBC Error Codes](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17),
  [SQLSTATE Mappings](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/sqlstate-mappings?view=sql-server-ver17),
  ISO/IEC 9075-3 (SQL/CLI) subclause 5.3.7 (CLI-specific status codes),
  ADR 0002 (timeout SQLSTATEs `HYT00`/`HYT01`), ADR 0007 (deadline mapping),
  `docs/test-specs/phase-5/sql-get-diag-field-w.md`,
  `docs/test-specs/phase-5/sql-get-diag-field-record-fields.md`,
  `docs/test-specs/phase-10/wire-evolution.md` Part 3,
  `sdk/src/odbc/ffi/diagnostics.rs`,
  `docs/deferred/open.md` `DEF-2026-12-16-sql-diag-class-origin-for-the-odbc-defin`
- **Amends:** none. This ADR resolves the ambiguity recorded in
  `DEF-2026-12-16-sql-diag-class-origin-for-the-odbc-defin`; it changes no
  accepted ADR decision.
- **Wire impact:** none. No proto field, message, capability bit, or
  `PROTOCOL_VERSION` change. `Diagnostic.class_origin` stays a plain proto3
  string whose empty value means derive host-side; the decision governs only
  that derivation.
- **Grill:** required — [notes](grill-notes/0035-sql-diag-class-origin-grill-notes.md)

## Context

`SQLGetDiagField` returns `SQL_DIAG_CLASS_ORIGIN` as a string naming the
document that defines the class portion of the record's SQLSTATE. The reference
row says:

> A string that indicates the document that defines the class portion of the
> SQLSTATE value in this record. Its value is "ISO 9075" for all SQLSTATEs
> defined by Open Group and ISO call-level interface. For ODBC-specific
> SQLSTATEs (all those whose SQLSTATE class is "IM"), its value is "ODBC 3.0".

The host derives the field when the sidecar leaves `Diagnostic.class_origin`
empty (`sdk/src/odbc/ffi/diagnostics.rs:102`, `default_class_origin`):
`"ODBC 3.0"` for class `IM` or `HY` (including the `HYTxx` subclasses), and
`"ISO 9075"` for every other class. An explicit sidecar value is passed through
unchanged (`diagnostics.rs:114`, `class_origin`). The unit test
`class_origin_defaults_follow_the_sqlstate_class` (`diagnostics.rs:989`) pins
`IM001`/`HY000`/`HYT00` → `"ODBC 3.0"` and
`01S02`/`42S02`/`22003`/`01004` → `"ISO 9075"`.

The reference's class-origin rule is explicit: `"ISO 9075"` for SQLSTATEs
defined by Open Group and ISO call-level interface, and `"ODBC 3.0"` for
ODBC-specific SQLSTATEs, defined as **all those whose SQLSTATE class is
`IM`**. The other reference pages agree:

- `SQLSTATEs`: "The SQLSTATEs in this manual are based on those found in the
  ISO/IEF CLI specification, although those SQLSTATEs that start with IM are
  specific to ODBC."
- Appendix A: "The class 'IM' is specific to warnings and errors that derive
  from the implementation of ODBC itself."
- `SQLGetDiagField`, "Sequence of Status Records": "SQLSTATEs defined by the
  Open Group CLI specification (classes 03 through HZ) outrank ODBC- and
  driver-defined SQLSTATEs." The range `03` through `HZ` includes `HY`.
- `SQLSTATE Mappings`: "In ODBC 3.x, HYxxx SQLSTATEs are returned instead of
  S1xxx, and 42Sxx SQLSTATEs are returned instead of S00XX. This was done to
  align with Open Group and ISO standards."

ISO/IEC 9075-3 (SQL/CLI) subclause 5.3.7 defines class `HY` as
"CLI-specific condition" (the SQLSTATE class and subclass values for
CLI-specific conditions) and requires `CLASS_ORIGIN` and `SUBCLASS_ORIGIN` to
be `"ISO 9075"` for a status condition whose class/subclass is defined there.
The ODBC additions within class `HY` (for example `HY095`, `HY097`, `HY098`,
`HY099`, `HY100`, `HY101`, `HY105`, `HY107`, `HY109`, `HY110`, `HY111`,
`HYT00`, and `HYT01`) are ODBC-specific **subclasses**; the
`SQL_DIAG_SUBCLASS_ORIGIN` row lists them among "The ODBC-specific SQLSTATES
for which 'ODBC 3.0' is returned". That row governs the subclass portion (the
last three characters), not the class portion. The reference's own model has
ODBC-specific subclasses inside ISO classes: `01S00`/`01S02` (class `01`),
`42S01`/`42S02` (class `42`), and `HY095`/`HYT00`/`HYT01` (class `HY`).

The host's current `"ODBC 3.0"` for class `HY` is therefore a deviation from
the reference. Before this ADR it was recorded as a documented deviation in
`docs/test-specs/phase-10/wire-evolution.md` Part 3 and
`docs/test-specs/phase-5/sql-get-diag-field-record-fields.md` ("Conflicts /
pending" and "Resolved / out of scope" item 2); the spec updates in this task
now record the ADR 0035 decision with the implementation follow-up pending.
The owner decision is tracked as
`DEF-2026-12-16-sql-diag-class-origin-for-the-odbc-defin`. The host's timeout
mapping uses `HYT00` and `HYT01` (ADR 0002, ADR 0007), so the decision affects
the class origin of the host's own timeout records as well as any sidecar
`HY` state.

## Decision

1. **Class `HY` derives `"ISO 9075"`.** When the sidecar leaves
   `Diagnostic.class_origin` empty, the host returns `"ISO 9075"` for every
   SQLSTATE whose class (first two characters) is `HY`, including `HYT00` and
   `HYT01`. Their class portion is defined by ISO/IEC 9075-3 (SQL/CLI); their
   subclass origin remains `"ODBC 3.0"` per the `SQL_DIAG_SUBCLASS_ORIGIN` row.
2. **Class `IM` derives `"ODBC 3.0"`** (unchanged).
3. **Every other class derives `"ISO 9075"`** (unchanged), including the
   ODBC-specific subclasses `01S`, `07S`, `08S`, `21S`, `25S`, and `42S`: their
   class portion (`01`, `07`, `08`, `21`, `25`, `42`) is an Open Group/ISO
   class, and the reference scopes the class-origin rule to the class portion,
   not the subclass list.
4. **An explicit `Diagnostic.class_origin` is passed through unchanged**
   (unchanged). The derivation is a fallback for replies that omit the field
   and for host-generated records.
5. **The value is the literal `"ODBC 3.0"`, not `"ODBC 3.5"`.** The reference's
   valid values are `"ISO 9075"` and `"ODBC 3.0"`; the
   `SQL_DIAG_SUBCLASS_ORIGIN` row states "same format and valid values as
   `SQL_DIAG_CLASS_ORIGIN`".
6. **Behavior change and implementation follow-up.** The host currently
   returns `"ODBC 3.0"` for class `HY` (`diagnostics.rs:102`). This ADR changes
   the decision to `"ISO 9075"`; a separate implementation task (not this
   docs-only task) must:
   - change `default_class_origin` to return `"ODBC 3.0"` only for class `IM`
     and `"ISO 9075"` for every other class (including `HY`);
   - update the unit test `class_origin_defaults_follow_the_sqlstate_class`
     (`diagnostics.rs:989`) so `HY000`/`HYT00` expect `"ISO 9075"`;
   - add an ABI/conformance assertion for an `HY` record with an empty
     `class_origin` (the unit test is currently the sole oracle; the mock's
     `MOCK_SIDECAR_DIAGNOSTIC_MULTI` records set an explicit `class_origin`;
     the ABI test checks class-`42`/`28` records and the conformance test
     checks class-`01` records, and neither asserts class origin for an `HY`
     record);
   - update the documentation listed under Consequences.

   Until that follow-up lands, the host keeps `"ODBC 3.0"` for class `HY` and
   the specs record the decision with the pending follow-up.

## Rationale

- **The reference's class-origin rule is explicit and exhaustive.** It defines
  `"ISO 9075"` for SQLSTATEs defined by Open Group and ISO call-level
  interface and `"ODBC 3.0"` for ODBC-specific SQLSTATEs, defined as all those
  whose class is `IM`. Class `HY` is defined by ISO/IEC 9075-3 (SQL/CLI) as
  "CLI-specific condition"; it is not an ODBC-specific class.
- **Every other reference statement agrees.** The `SQLSTATEs` page says the
  manual's SQLSTATEs are based on ISO/IEC CLI except `IM`; Appendix A says only
  class `IM` is specific to ODBC; the "Sequence of Status Records" range
  `03` through `HZ` includes `HY`; the `SQLSTATE Mappings` page says `HYxxx`
  align with Open Group and ISO standards.
- **The subclass-origin list is about the subclass portion.** The
  `SQL_DIAG_SUBCLASS_ORIGIN` row's "ODBC-specific SQLSTATES" list names
  ODBC-specific subclasses within ISO classes (`01S00`, `01S02`, `42S01`,
  `42S02`, `HY095`, `HYT00`, `HYT01`, ...). Class origin and subclass origin
  can differ: `42S02` has class origin `"ISO 9075"` and subclass origin
  `"ODBC 3.0"`; `HYT00` has class origin `"ISO 9075"` and subclass origin
  `"ODBC 3.0"`. The class-origin row's parenthetical "(all those whose
  SQLSTATE class is 'IM')" is the definition of ODBC-specific SQLSTATEs for
  the class origin.
- **The current host value misattributes an ISO class.** Returning
  `"ODBC 3.0"` for class `HY` attributes an ISO/IEC 9075-3 class to ODBC 3.0.

## Alternatives considered

- **Keep `"ODBC 3.0"` for class `HY` (current host behavior).** Rejected. It
  contradicts the reference's explicit `IM`-only class-origin rule, the
  `SQLSTATEs` page, Appendix A, the "Sequence of Status Records" range, the
  `SQLSTATE Mappings` page, and ISO/IEC 9075-3's class `HY` definition. The
  `SQL_DIAG_SUBCLASS_ORIGIN` row's "ODBC-specific" label for `HYT00`/`HYT01`
  is about the subclass portion, not the class portion.
- **`"ODBC 3.5"` for class `HY`.** Rejected. The reference's valid values are
  `"ISO 9075"` and `"ODBC 3.0"`; `"ODBC 3.5"` is not a valid value.
- **Sidecar-supplied value only, no host derivation.** Rejected. The wire field
  is optional, legacy replies omit it, and host-generated records have no
  sidecar value; the derivation is the required fallback.

## Consequences

- **Behavior change (follow-up task).** `default_class_origin` changes from
  `"ODBC 3.0"` for class `IM` or `HY` to `"ODBC 3.0"` for class `IM` only;
  class `HY` (including `HYT00`/`HYT01`) becomes `"ISO 9075"`. The unit test
  and an ABI/conformance assertion are updated/added. This task is docs-only
  and does not change `CLASS_ORIGIN` values.
- **Specs record the decision.** `docs/test-specs/phase-10/wire-evolution.md`
  Part 3: the derivation sentence keeps `"ODBC 3.0"` for class `IM` only and
  `"ISO 9075"` for every other class (explicitly including `HY`), the
  "Class `HY` stays `ODBC 3.0`" deviation sentence is removed, and the test
  matrix row drops "(documented deviation)" and expects `HY000`/`HYT00` →
  `"ISO 9075"`. `docs/test-specs/phase-5/sql-get-diag-field-record-fields.md`:
  item 1, "Conflicts / pending", and "Resolved / out of scope" item 2 cite
  this ADR and record the decision. `docs/test-specs/phase-5/sql-get-diag-field-w.md`
  currently has no class-origin derivation text; the spec update adds a
  resolved-decision note recording the decision for the wide form.
- **Documentation follow-ups when the ADR is accepted.** The comments in
  `sdk/src/odbc/ffi/diagnostics.rs` (`default_class_origin` and the unit test)
  that call class `HY` a "documented deviation" are reworded to cite this ADR;
  the diagnostics bullet in `.claude/rules/odbc-behavior.md` is
  operator-applied (the existing draft
  `docs/agent-changes/sql-get-diag-field-record-fields-rule.md` is the source
  and should be updated); `docs/developer/sidecar-guide.md` and
  `docs/developer/conformance-matrix.md` are updated where they state the old
  derivation.
- **Deferred entry.** `DEF-2026-12-16-sql-diag-class-origin-for-the-odbc-defin`
  is resolved by this decision; the owner/lane 2 closes it in
  `docs/deferred/open.md` and `docs/deferred/archive/2026-12.md` (this task
  does not edit those files).
- **Owner sign-off.** The owner approved the ADR on 2026-12-23; the host keeps
  `"ODBC 3.0"` for class `HY` until the implementation follow-up lands.
