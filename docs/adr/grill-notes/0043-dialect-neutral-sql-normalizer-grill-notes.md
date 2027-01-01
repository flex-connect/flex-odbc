# ADR 0043 grill notes

## Method

Three read-only `adr-griller` lenses reviewed the draft ADR 0043 in parallel:
`reference` (ODBC reference conformance), `code-impact` (affected code, tests,
and docs), and `adversarial` (scope, compatibility, and ambiguity). Each lens
returned numbered challenges with evidence. The architect answered every
challenge, ran one counter-round with the same three agents, and applied the
accepted amendments to the ADR. All challenges were resolved; none is open.

## Outcome

All 32 challenges were resolved (31 from the grill plus the owner row G32).
The ADR now qualifies the wire-payload
change, names every exact-text consumer including the three samples and the
mock marker parser, specifies the `{fn}` grammar and malformed-escape rule,
amends ADR 0022 decision 6's removal criterion, and records the reference
deviations (ODBC scalar function names, `SQL_ATTR_NOSCAN`, `SQLNativeSql`
22007) and the silent `ansi`/`postgres` behavior change.

## Challenges

| G | Lens | Challenge | Resolution | Amendment |
|---|------|-----------|------------|-----------|
| G1 | reference | Positive ANSI example `FETCH FIRST N ROWS ONLY OFFSET M ROWS` is not ANSI standard SQL; the standard order is `OFFSET M ROWS FETCH FIRST N ROWS ONLY`. | resolved — example corrected. | Context, decision 5 |
| G2 | reference | `{fn name(args)}` to `name(args)` with no Appendix E renames contradicts the reference's driver-translates-function-names rule; the deviation is not recorded. | resolved — reference cited; deviation recorded in Consequences as owner-directed, not an open deferred item. | Context, Consequences |
| G3 | reference | `{escape ...}` is listed as pass-through without stating it has an ANSI form; `{call}`/`{guid}` do not. | resolved — per-escape ANSI-form table added with reference citation. | Decision 2 |
| G4 | reference | `{interval}` mapping omits the optional sign; `{interval -'1' DAY}` is valid ODBC. | resolved — optional sign preserved; sidecar-guide corrected; test added. | Decision 2, decision 5, decision 7 |
| G5 | reference | `SQL_ATTR_NOSCAN` is not addressed; `SQL_NOSCAN_ON` means the driver does not scan for escapes. | resolved — deviation recorded (forwarded to sidecar, host still unescapes; pre-existing, out of scope) with a follow-up. | Consequences, follow-ups |
| G6 | reference | `{fn CONVERT(c, SQL_INTEGER)}` leaves the ODBC type keyword `SQL_INTEGER` in the SQL text. | resolved — noted that `SQL_*` type keywords are ODBC-specific and sidecar-owned. | Decision 2, Consequences |
| G7 | reference | Decision 4 drops ADR 0022's `SQLNativeSql` deviation note and the 22007 non-emission. | resolved — deviation note and 22007 non-emission carried into decision 4 with reference citation. | Decision 4 |
| G8 | code-impact | ADR cites a non-existent `docs/agent-changes/dialect-neutral-normalizer-wire-rule.md`. | resolved — file created in this PR with the exact rule replacement text. | Follow-ups |
| G9 | code-impact | Decision 5 omits the `passthrough` golden section, which encodes a TOP rewrite. | resolved — `passthrough` added to the revised golden sections. | Decision 5 |
| G10 | code-impact | Decision 5 omits the normalizer's own unit tests that hardcode old outputs. | resolved — `sdk/src/odbc/sql_normalize/{mod,mappings}.rs` tests named. | Decision 5 |
| G11 | code-impact | Decision 5 omits `statement_parameter_execution.rs`, which asserts `select 1 as [?]` executes with no `07002`. | resolved — added; the case now has one marker and zero bindings and expects `07002`. | Decision 5 |
| G12 | code-impact | Decision 5 omits `sdk/src/odbc/info.rs` `native_sql_raw_mode_uses_the_bound_session`. | resolved — added; the default key returns the input unchanged. | Decision 5 |
| G13 | code-impact | Decision 5 does not say the `direct-query.created_at_count_projection` special-case is removed. | resolved — special-case and `normalizer_matches` flag removal stated. | Decision 5 |
| G14 | code-impact | Keeping `parameters::parameter_marker_count` on `bracket_identifiers: true` disagrees with `SQLNumParams`/`07002`. | resolved — helper switched to `bracket_identifiers: false`; tests and doc updated. | Decision 3, decision 5 |
| G15 | code-impact | Decision 2 does not define whether `{fn 123(x)}` or wrong-arity `{fn CONVERT(c)}` is malformed. | resolved — `{fn}` name grammar and no-arity rule specified. | Decision 2, decision 5 |
| G16 | code-impact | Positive-test example `FETCH FIRST N ROWS ONLY OFFSET M ROWS` is not ANSI standard SQL. | resolved — same as G1. | Decision 5 |
| G17 | code-impact | Follow-up updates only the ARC032-tsql-profile-fn-renames status; the tracking item and MEM005 row stay open. | resolved — tracking item and MEM005 row added to the follow-up. | Follow-ups |
| G18 | code-impact | Decision 3 says all `SqlDialect` values resolve to one profile, but ABI and seam tests assert per-dialect output differences. | resolved — per-dialect tests become acceptance tests proving the key is accepted and the output is identical. | Decision 3, decision 5 |
| G19 | adversarial | "Wire impact: none" is false for the wire payload; every default connection sends different SQL and breaks sidecars built against the old `tsql` profile. | resolved — header qualified; affected sidecars named; rekeying or `supports_raw_sql` required. | Header, Consequences |
| G20 | adversarial | Rekeying list omits the three sample catalogs and their tests. | resolved — sample catalogs, marker parsers, and tests added to decision 5 and touches. | Decision 5 |
| G21 | adversarial | Sidecar marker parsers still treat `[` as a bracketed identifier, so `[?]` counts 0 in the sidecar while the host counts 1. | resolved — mock and sample marker parsers drop bracket skipping to match the host's neutral `ScanRules`. | Decision 3, decision 5, Consequences |
| G22 | adversarial | Public `parameters::parameter_marker_count` stays on `bracket_identifiers: true`. | resolved — same as G14. | Decision 3, decision 5 |
| G23 | adversarial | Golden `passthrough` section omitted from the revision list. | resolved — same as G9. | Decision 5 |
| G24 | adversarial | ADR 0022 decision 6's removal criterion is tied to three `SqlDialect` profiles shipping, which ADR 0043 removes. | resolved — removal criterion amended to the dialect-neutral end state. | Decision 6 |
| G25 | adversarial | Follow-up cites a non-existent agent-changes file. | resolved — same as G8. | Follow-ups |
| G26 | adversarial | `SqlDialect=ansi` users silently lose Appendix E renames and `postgres` users silently gain escape unescaping; no diagnostic is stated. | resolved — silent behavior change documented; no diagnostic or warning emitted. | Decision 7, Consequences |
| G27 | adversarial | `{fn}` shape/name grammar is underspecified (`{fn 123(x)}`, `{fn UCASE (x)}`, `{fn GETDATE()}`, `{fn UCASE(x) y}`). | resolved — same as G15. | Decision 2, decision 5 |
| G28 | adversarial | Escape-span rule for a malformed recognized escape containing a nested recognized escape is ambiguous. | resolved — malformed recognized escape emits the whole span verbatim with no inner unescaping. | Decision 2, decision 5 |
| G29 | adversarial | `docs/developer/conformance-matrix.md` rows are stale and not in the follow-ups. | resolved — conformance-matrix rows added to the doc updates and touches. | Decision 7, decision 5, follow-ups |
| G30 | adversarial | Supersession scope is imprecise: decision 1's target and escape-mapping parts changed. | resolved — Supersedes line names decision 1's target and escape-mapping parts explicitly. | Header, decision 6 |
| G31 | adversarial | `Normalizer::name()` still reports `"tsql"`/`"postgres"`/`"ansi"` for one neutral profile. | resolved — documented as the configured `SqlDialect` key label, not a behavior description. | Decision 1 |
| G32 | owner | ADR 0043 decision 3 keeps the bracket-identifier scanner disabled; the SQLSRV32 capture treats `[name?column]` as an identifier and reports 0 markers. | resolved — owner decision 2026-12-30: remove `ScanRules` and the bracket-identifier scanner; the scanner uses the SQLGetInfo default `"` only; a driver with another quote char is a documented limitation; capture scenarios use `"name"`, not `[name]`. | Decision 1, decision 3, Consequences, Alternatives |
