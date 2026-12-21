# ADR 0030 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-21. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens:

- reference — verified every normative claim against the repository rules, the
  ADRs, the ODBC reference, and the cited docs;
- code-impact — verified every claim about current code (file:line), call
  sites, tests, docs, and wire/proto impact against the tree;
- adversarial — attacked the decision itself: redaction correctness, pointer
  safety, concurrency, file rotation, security, cost, and what the ADR leaves
  open.

One counter-round; the architect resolved every challenge. All three lenses
conceded every first-pass challenge in the counter-round; no new challenge was
raised.

## Outcome

34 challenges: 34 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | The ADR named the `SAVEFILE` reserved keys as the secret set, but `sdk/src/odbc/auth/echo.rs` has six `SAVEFILE` keys and four `REDACTED_KEYS`; the union is seven unique keys including `CertificatePassword`, and the `SAVEFILE` rule omits segments rather than replacing values. | resolved — the secret set is the union of the six `SAVEFILE` reserved keys and the four `REDACTED_KEYS` (seven unique keys including `CertificatePassword`) plus schema-marked secrets; a new trace redactor replaces values with `***`, keeping keys, separators, and non-secret values. | Decision 3 |
| G2 | reference | The ADR bounded the logged connection string to 512 bytes before redaction, which could log a partial secret value. | resolved — the entrypoint reads the full connection string (bounded by `MAX_STRING_BYTES` = 1 MiB), redacts it, and the trace truncates the redacted output to 512 bytes; a partial secret value is never logged. | Decision 3 |
| G3 | reference | The ADR said the formatter reads string arguments, contradicting the no-dereference rule and reading strings the entrypoint rejected before reading. | resolved — the formatter never dereferences application pointers; the entrypoint notes validated strings through a per-call trace context, and an unread string is logged as `ptr`/`null` or `not-read`. | Decision 2, Decision 3 |
| G4 | reference | The ADR placed the trace inside `guard_with_handle`, so a trace panic could change the return code or unwind. | resolved — the trace wrapper sits outside `guard_with_handle` and runs formatting and writing inside its own `catch_unwind` (or a panic-free path); a trace defect never unwinds into the host or changes the return code. | Decision 2 |
| G5 | reference | The ADR said the formatter never dereferences pointers, yet the wrapper must find the new environment after `SQLAllocHandle(ENV)` and read diagnostics after a free. | resolved — the wrapper may read `*OutputHandle` after a successful `SQLAllocHandle(ENV)`/`SQLAllocEnv` allocation (the entrypoint wrote it), and captures the environment, trace configuration, and diagnostic sink (holding an `Arc`) before a free. | Decision 2 |
| G6 | reference | The ADR's "never logs secrets" guarantee contradicted logging statement text, which can contain credentials. | resolved — the guarantee is qualified to connection-string secrets, `SQLConnect` authentication, bound parameter values, `SQLPutData` data, and output buffers; statement text is logged as supplied and the residual risk is stated in the docs and risks. | Decision 3, Consequences |
| G7 | reference | The ADR bounded the file only by `TraceMaxBytes` with no upper clamp, so an operator value could allow an unbounded file, and the size check could overflow. | resolved — `TraceMaxBytes` is clamped to 1 GiB (1,073,741,824) and the rotation check uses saturating or checked arithmetic. | Decision 1, Decision 4 |
| G8 | reference | The ADR did not say how rotation replaces an existing backup on Windows, where rename over an open or existing file fails. | resolved — the writer opens the file per line (create+append), writes, and closes; rotation removes an existing `<path>.1` (ignoring not-found) and renames `<path>` to `<path>.1`; if either fails, the line is dropped. | Decision 4 |
| G9 | code-impact | The ADR traced every exported entrypoint, but delegating wrappers (`SQLCancel` → `SQLCancelHandle`, the 2.x wrappers → `SQLAllocHandle`/`SQLFreeHandle`) would emit two lines. | resolved — inner bodies are factored into private `*_impl` functions so each exported entrypoint has exactly one trace wrapper and emits one line under its own name; a test covers each delegating wrapper. | Decision 2, Decision 6 |
| G10 | code-impact | The ADR listed tests in the ADR itself, but the test-first workflow requires a tester-authored spec before implementation. | resolved — the tester authors `docs/test-specs/phase-5/driver-owned-call-trace-log.md` before implementation; the ADR lists the required test content. | Decision 6 |
| G11 | code-impact | The ADR said the SQLSTATE is the call's own record, but several entrypoints do not clear diagnostics at entry (`SQLGetDiagRec`, `SQLGetDiagField`, `SQLCancelHandle` during a connect, free calls). | resolved — the SQLSTATE is the first diagnostic record on the call's diagnostic handle after the call; for clearing calls it is the call's own record, and for non-clearing calls it may be pre-existing. | Decision 2 |
| G12 | code-impact | The ADR did not say how ANSI and wide strings are decoded or how the 512-byte bound counts units. | resolved — ANSI strings are decoded with `platform::decode_ansi` (lossy on invalid) and wide strings from UTF-16LE before the 512-byte UTF-8 bound; the scan counts bytes for ANSI and `SQLWCHAR` units for wide. | Decision 2 |
| G13 | code-impact | The ADR's connection-string redactor did not say what happens when the string does not parse. | resolved — the redactor is fail-closed: a strict `ConnectionString::parse` failure logs `<unparseable>`; a parsed string replaces every secret-valued keyword's value with `***`; a sentinel test covers malformed input. | Decision 3, Decision 6 |
| G14 | code-impact | The ADR did not say where the schema-marked secret keys come from or when they are read. | resolved — the trace configuration carries the resolved driver's setup schema parsed once at environment allocation from `DriverConfig.setup_schema`; a missing, unreadable, relative, or malformed schema falls back to the seven reserved keys. | Decision 1, Decision 3 |
| G15 | code-impact | The ADR's handle-kind rule was ambiguous for `SQLCancel`, `SQLAllocConnect`, `SQLFreeConnect`, and `SQLFreeEnv`. | resolved — the handle-kind list is explicit: `SQLCancel` logs `stmt:<token>`, `SQLAllocConnect` `env:<token>`, `SQLFreeConnect` `dbc:<token>`, `SQLFreeEnv` `env:<token>`, `SQLAllocEnv` `none`. | Decision 2 |
| G16 | code-impact | The ADR did not say how polymorphic attribute setters (`SQLSetConnectAttr`, `SQLSetStmtAttr`, `SQLSetDescField`) log `ValuePtr` without dereferencing it. | resolved — `SQLSetEnvAttr` logs the integer value; `SQLSetConnectAttr`/`SQLSetConnectAttrW` logs decimal for host-owned integer attributes, the validated string for `SQL_ATTR_CURRENT_CATALOG`, and `value=<ptr|null>` for every other attribute; `SQLSetStmtAttr`/`SQLSetStmtAttrW` logs decimal for host-owned integer attributes and `value=<ptr|null>` otherwise; `SQLSetDescField`/`SQLSetDescFieldW` logs `rec`, `field`, `value=<ptr|null>`, and `length` and never dereferences `ValuePtr` (numeric field values are an accepted omission). | Decision 3 |
| G17 | code-impact | The ADR did not say whether `SQLGetConnectAttr`/`SQLGetConnectAttrW` reads the `SQL_ATTR_CURRENT_CATALOG` output buffer. | resolved — only the setter logs the validated input string; the getter logs the output pointer only. | Decision 3 |
| G18 | code-impact | The ADR did not say which `SQLAllocHandle(ENV)` outcomes are traced or what happens on a `DriverConfig::load()` error. | resolved — `SQLAllocHandle(ENV)` is traced when connected or host-only after a loaded configuration (`IM001` material defect, `08001`, `HY000`); any `DriverConfig::load()` error (`IM002` or an `IM001` configuration defect) leaves no trace configuration; a launch or `alloc_env` failure that rolls back the environment is not traced. | Decision 1 |
| G19 | adversarial | The secret set and replacement rule were inconsistent with `echo.rs` and could leak `CertificatePassword`. | resolved — the seven-key union plus schema-marked secrets, replaced with `***`; see G1. | Decision 3 |
| G20 | adversarial | Truncating the connection string before redaction could leak a partial secret. | resolved — read the full string up to `MAX_STRING_BYTES`, redact, then truncate; see G2. | Decision 3 |
| G21 | adversarial | The formatter reading strings could read a pointer the entrypoint rejected before reading. | resolved — entrypoint notes validated strings through the per-call trace context; see G3. | Decision 2, Decision 3 |
| G22 | adversarial | A trace panic inside `guard_with_handle` could change the return code or unwind into the host. | resolved — the wrapper sits outside `guard_with_handle` with its own `catch_unwind`; see G4. | Decision 2 |
| G23 | adversarial | The no-dereference rule contradicted reading `*OutputHandle` after `SQLAllocHandle(ENV)` and reading diagnostics after a free. | resolved — the wrapper may read `*OutputHandle` after a successful ENV allocation and captures the environment, trace configuration, and diagnostic sink before a free; see G5. | Decision 2 |
| G24 | adversarial | The "never logs secrets" guarantee contradicted logging statement text. | resolved — the guarantee is qualified and the statement-text residual risk is documented; see G6. | Decision 3, Consequences |
| G25 | adversarial | An unbounded `TraceMaxBytes` or an overflowing size check could allow an unbounded file. | resolved — the 1 GiB upper clamp and saturating/checked arithmetic; see G7. | Decision 1, Decision 4 |
| G26 | adversarial | Rotation by rename over an existing or open file fails on Windows. | resolved — open-per-line, remove-then-rename, drop-on-failure; see G8. | Decision 4 |
| G27 | adversarial | Delegating wrappers would emit two trace lines. | resolved — private `*_impl` bodies with one trace wrapper per export and a one-line test; see G9. | Decision 2, Decision 6 |
| G28 | adversarial | The ADR depended on a spec that did not exist. | resolved — the tester authors the spec before implementation; see G10. | Decision 6 |
| G29 | adversarial | The SQLSTATE could be a stale pre-existing record on non-clearing calls. | resolved — the clear-at-entry behavior is documented and the pre-existing-record cases are listed; see G11. | Decision 2 |
| G30 | adversarial | ANSI decoding and the 512-byte bound were unspecified. | resolved — `platform::decode_ansi` (lossy on invalid), UTF-16LE for wide, decode-then-bound, bytes for ANSI and `SQLWCHAR` units for wide; see G12. | Decision 2 |
| G31 | adversarial | A malformed connection string could bypass redaction. | resolved — strict `ConnectionString::parse` failure logs `<unparseable>`; see G13. | Decision 3, Decision 6 |
| G32 | adversarial | The schema-marked secret source and its per-call cost were unspecified. | resolved — parsed once at ENV allocation from `DriverConfig.setup_schema` with the seven-key fallback; see G14. | Decision 1, Decision 3 |
| G33 | adversarial | The handle kind was ambiguous for the delegating and 2.x wrappers. | resolved — the explicit handle-kind list; see G15. | Decision 2 |
| G34 | adversarial | Polymorphic `ValuePtr` arguments could be dereferenced or logged inconsistently. | resolved — the per-attribute logging rule without dereferencing; see G16. | Decision 3 |
