---
id: DEF-2026-12-14-doc-audit-round-4-claude-rules-drift-d54
kind: def
state: resolved
status_text: resolved (2026-12-14, `fix/rules-drift-d54-d58`)
title: Doc-audit round 4: `.claude/rules` drift (D54–D58)
date: 2026-12-14
track: docs
order: 101
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: document-audit round 4, while auditing docs against code at
  `9468c314`. These edits are doc-behind fixes to files under `.claude/`, which
  a queue task may not write; apply them in the main session.
- Observed and needed (each is doc-behind; the code/ADR is the contract):
  - **D54** `.claude/rules/odbc-behavior.md:492` says "61 supported ids (89
    exported symbols, 30 of them wide forms ...)"; the table has 64 supported
    ids (`sdk/src/odbc/functions.rs`) and 92 exported symbols. Edit to "64
    supported ids (92 exported symbols, 30 of them wide forms ...)".
  - **D55 (high)** `.claude/rules/odbc-behavior.md:330-335` says
    `SQL_PARAM_INPUT` is the only implemented kind and output/input-output are
    `HYC00`; `sdk/src/odbc/convert/parameter.rs` and
    `sdk/src/odbc/ffi/statement.rs:1646-1658` implement INPUT/OUTPUT/INPUT_OUTPUT
    (only the ODBC 3.8 streamed kinds are `HYC00`), per ADR 0004. Replace the
    sentence accordingly.
  - **D56 (high)** `.claude/rules/odbc-behavior.md:618-620` (and the
    `SQLBindCol` bullet at `:314-316`) calls `SQL_C_DEFAULT`/`NUMERIC`/
    `BINARY`/`GUID`/interval targets "deferred" and `HYC00`;
    `sdk/src/odbc/convert/to_c.rs:4,97-99,116-141` implements them
    (`SQL_C_BINARY` for binary sources only). State they are implemented, keep
    `HYC00` for a genuinely unimplemented target and `HY003` for an unknown C
    id.
  - **D57** `.claude/rules/wire-protocol.md` has no normalization bullet; the
    `query` field always carries host-normalized ANSI, `SQLNativeSql` returns
    it, and `HelloResponse` field 12 is reserved
    (`sdk/src/odbc/ffi/statement.rs:755-765,841-848`;
    `proto/driver.proto:115-117`; already written in
    `docs/deferred.md:166-190`). Add those bullets.
  - **D58** `.claude/rules/wire-protocol.md:155` says the three samples are
    CSV-backed; the Java sample defaults to H2
    (`samples/java-sample/.../server/GrpcOptions.java:195-221`). Edit to: "The
    Rust and C# samples are CSV-backed; the Java sample ships H2 by default and
    loads the same CSV fixture to seed it."
- Expected: the operator applies these five rule edits in the main checkout;
  they are documentation only and change no behavior.
- Needed: operator action (queue tasks cannot write `.claude/`).
- Resolution: all five edits applied in the main session on
  `fix/rules-drift-d54-d58`; no behavior changed.
