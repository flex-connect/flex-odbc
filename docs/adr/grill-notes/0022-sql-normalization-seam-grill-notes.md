# ADR 0022 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-18. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens:

- reference — verified every normative claim against the Microsoft ODBC
  reference pages and the repository rules and captures;
- code-impact — verified every claim about current code (file:line), the
  affected call sites, tests, mock, samples, and wire/proto impact;
- adversarial — attacked the decision itself: alternatives, failure modes,
  migration and rollback, the dual-path and removal criterion, security, cost,
  and what the ADR leaves open.

One counter-round; the architect resolved every challenge. All three lenses
conceded every first-pass challenge in the counter-round; the adversarial lens
raised one new challenge (G24) while verifying the reply, which was accepted
and amended.

## Outcome

24 challenges: 24 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | §1 states `22018` for invalid `CP_ACP` bytes and lone surrogates without the ADR 0017 §2 "host decision; the reference is silent" caveat; the reference defines `22018` as a cast-specification error and SQLNativeSql does not list it. | resolved — restored the ADR 0017 §2 caveat and cited the reference's `22018` definition. | §1 |
| G2 | reference | §1 says `{escape}` has no ANSI form; the reference documents the ANSI `ESCAPE` clause, and ADR 0017 §3's rationale was the associated `LIKE` predicate rewrite. | resolved — §1 now says `{escape}` is pass-through because translating it requires rewriting the associated `LIKE` predicate; "no ANSI form" is kept for `{call}` and `{guid}`. | §1 |
| G3 | reference | §2 maps an unknown `SqlDialect` to `IM001` as if it were the reference's definition; `IM001` is the repository's configuration convention. | resolved — §2 cites the repo rule (`odbc-behavior.md`; `error.rs:229-260`) and records `IM001` as a documented host deviation from the reference's definition. | §2 |
| G4 | reference | §1 says `SQLNativeSql` returns the text the host would put on the wire without citing the reference's target-dialect translation or recording the host-local normalized return as a deviation. | resolved — §1 cites the reference and records the host-local normalized return (not the sidecar's final target-dialect SQL) as a documented deviation, as ADR 0017 §4 did. | §1 |
| G5 | reference | §9 says ADR 0017 §2 is carried forward unchanged, but §3 moves bracketed identifiers to the T-SQL/ODBC profile, so `[...]` is no longer preserved in the other profiles. | resolved — §9 carries §2 forward except the bracketed-identifier preservation rule, which becomes profile-specific (T-SQL/ODBC only). | §9 |
| G6 | reference | The `{fn CONVERT}` map omits the reference's `SQL_TINYINT`, `SQL_GUID`, and `SQL_INTERVAL_*` types; `{fn CONVERT(expr, SQL_INTERVAL_DAY)}` has an ANSI form. | resolved — §1 cites the reference's full `data_type` list and states those types pass through unchanged (no ANSI form for TINYINT/GUID; interval types deferred to a follow-up profile). | §1 |
| G7 | reference | The reference's interval literal allows an optional sign; `{interval -'1' DAY}` passes through the current pattern. | resolved — §1 states the signed interval form passes through unchanged in the `tsql` profile (conservative; a follow-up may handle it). | §1 |
| G8 | code-impact | Adding `HelloResponse` field 17 breaks every exhaustive Rust struct literal, not only the mock and Rust sample named in §4/§8. | resolved — §4 lists every exhaustive literal that adds `supports_raw_sql: false` and notes `..Default::default()` literals are unaffected. | §4, §8, Follow-ups |
| G9 | code-impact | §8 attributes the sample hello responses to catalog/test/execute lines, not the hello-response builders; the C#/Java "sets false" wording contradicts §4's "no code change for the default". | resolved — §8 cites the actual hello-response builders (`response_factory.rs:218`, `ResponseFactory.cs:178`, `ResponseFactory.java:144`), states C#/Java default false with no code change, and keeps the catalog lines as catalog references. | §8 |
| G10 | code-impact | The dialect-neutral bracket rule leaves `[...]` unchanged for `postgres`/`ansi`, but `SQLNumParams` and the sidecar marker parsers still skip `[...]` as an identifier. | resolved — §3 states the host marker scanner (`parameters.rs`) uses the same `DialectProfile` preserved-construct rules as the normalizer; the sidecar marker parsers are sidecar-owned and follow the profile they serve; the non-T-SQL behavior is documented in the sidecar guide. | §3, §7 |
| G11 | code-impact | The ADR omits the config, environment, and sidecar plumbing needed for `SqlDialect` and `supports_raw_sql`. | resolved — §3 names `config.rs:63-76,413-430,748-818`, `handles/env.rs:39-56,143-164,288-292`, `sidecar.rs:99,255-262,831`, and the new `ConfigError` variant. | §3, Follow-ups |
| G12 | code-impact | The ADR does not say whether `mappings::normalize_units`/`normalize_ansi` remain; the fuzz target and module tests call them directly. | resolved — §3 keeps them as thin public wrappers over `Normalizer::for_dialect(SqlDialect::Tsql)` for the fuzz target (`fuzz/fuzz_targets/sql_normalize.rs:3,13`), module tests (`mappings.rs:793,799,865,894,960,1030,1044`), and `statement.rs:10283`; the FFI uses the `Normalizer`. | §3, §8 |
| G13 | code-impact | `SqlText` exposes `pub(crate)` `Token` in a `pub mod`. | resolved — the seam is `pub(crate)` and `Token`/`TokenKind` stay `pub(crate)`; the public `mappings` wrappers remain. | §3 |
| G14 | adversarial | The removal criterion is vacuous: no supported sidecar advertises the new bit, so its first condition is already true at introduction and the second is undefined. | resolved — §6 names a concrete trigger (first release review after the three `SqlDialect` profiles ship and no supported sidecar advertises `supports_raw_sql`), the owner decision, and the migration condition; the raw branch is the required opt-out exercised by the raw-mode mock and handshake-negative test. | §6 |
| G15 | adversarial | The default `tsql` profile leaves ARC052 unresolved by default; the ADR claims moving brackets into the T-SQL profile resolves it. | resolved — §2 states ARC052 remains for the default `tsql` profile; non-T-SQL applications select `SqlDialect=postgres`/`ansi` or the sidecar opts out; the overclaim is removed. | §2, Consequences, Alternatives |
| G16 | adversarial | `SqlDialect` as a driver-key value is per environment/driver installation, not per connection/DSN. | resolved — §2 adds an optional connection-string/DSN override resolved per connection; the connection resolves its `Normalizer` from the effective value. | §2, §3 |
| G17 | adversarial | The `Normalizer` API cannot implement the raw branch as written: `for_dialect` takes only `SqlDialect` and the normalize methods always normalize. | resolved — §3 adds `Mode { Normalized, Raw }` to `normalize_units`/`normalize_ansi`; the FFI passes `Mode::Raw` when the sidecar advertised `supports_raw_sql`. | §3 |
| G18 | adversarial | The `SqlTranslator` injection seam is unreachable: `DialectProfile` is private and there is no constructor or registration hook for a custom translator. | resolved — §3 exposes `DialectProfile` and `Normalizer::from_profile` (crate-internal) so a fake `SqlTranslator` can be injected and tested. | §3, §7 |
| G19 | adversarial | The seam is declared `pub` in a `pub mod` chain, so it is public Rust API, not host-internal. | resolved — §3 makes the seam `pub(crate)`; the public `mappings` wrappers remain; the C ABI is unchanged. | §3 |
| G20 | adversarial | Pipeline idempotence is asserted but not guaranteed by per-rewrite idempotence when rewrites are ordered and re-scanned. | resolved — §3 states the composition condition (rewrites are disjoint and idempotent; the profile's idempotence is a tested property). | §3, §7 |
| G21 | adversarial | The scanner extension is named but undefined; the `Rewrite` trait and `SqlText` expose no scanner-extension API. | resolved — §3 defines `ScanRules { bracket_identifiers: bool }` passed to `scan_units`; the T-SQL/ODBC profile sets true, the others false. | §3 |
| G22 | adversarial | The compatibility claim is overbroad: a pre-stage-2 sidecar that expected raw text may exist. | resolved — §5 defines "supported sidecar" as built against the current stage-2 protocol; a pre-stage-2 sidecar that expected raw text was already broken by stage 2 and is not a supported configuration. | §5 |
| G23 | adversarial | The ADR cites `supports_cancel` as a response-only precedent, but it is mirrored in `HelloRequest` and `HelloResponse`. | resolved — §4 cites the response-only `supports_wide_decimal` (field 16) instead. | §4 |
| G24 | adversarial | §8 says the mock's `normalize_units` tests move to the `Normalizer` API, but the accepted G13 amendment makes the seam `pub(crate)` and the mock is a separate crate. | resolved — §8 keeps the mock tests on the public `mappings::normalize_units`/`normalize_ansi` wrappers; the fake `SqlTranslator` test lives inside the `flex_odbc` crate. | §8, §7 |
