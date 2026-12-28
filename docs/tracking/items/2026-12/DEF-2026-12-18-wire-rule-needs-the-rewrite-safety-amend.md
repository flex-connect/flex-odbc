---
id: DEF-2026-12-18-wire-rule-needs-the-rewrite-safety-amend
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: Wire rule needs the rewrite-safety amendments
date: 2026-12-18
track: docs
order: 56
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: tester, while `10-sql-rewrite-safety`
- Observed: `.claude/rules/wire-protocol.md` is operator-owned and the lane
  cannot write under `.claude/`. Its SQL-normalization bullet still says "wide
  entrypoints preserve lone surrogates" and omits the bracket-context,
  strict-decode, depth-cap, and TOP-disqualifier rules.
- Expected: the operator updates the SQL-normalization bullet in
  `.claude/rules/wire-protocol.md` to match ADR 0017 §2/§3 and
  `docs/sidecar-guide.md` §5b:
  - ANSI entrypoints decode `CP_ACP` once with `MB_ERR_INVALID_CHARS`; invalid
    input is `SQL_ERROR`/`22018` with no request. `SQLExecDirect`/`SQLPrepare`
    send the normalized `String` directly; `SQLNativeSql` re-encodes `CP_ACP`.
  - Wide wire entrypoints (`SQLExecDirectW`, `SQLPrepareW`) convert with
    `String::from_utf16`; a lone surrogate is `SQL_ERROR`/`22018` with no
    request. `SQLNativeSqlW` stays host-local and preserves lone surrogates.
  - A `[` starts a bracketed identifier only when the immediately preceding
    code unit is start-of-input, whitespace, or one of
    `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript and
    passes through unchanged.
  - Recursive rewrites are capped at `MAX_ESCAPE_DEPTH` (64); the outermost 64
    apply and the 65th and deeper pass through verbatim. The TOP rewrite is
    disqualified by a top-level `OFFSET`, `FETCH`, `LIMIT`, or a second
    top-level `TOP`.
- Needed: an operator edit to `.claude/rules/wire-protocol.md`; documentation
  only, no behavior change.
- Resolved: the SQL-normalization bullet now states the strict `CP_ACP` decode
  and `22018` rule, the wide `String::from_utf16` lone-surrogate rule with
  host-local `SQLNativeSqlW`, the bracket-context rule, the `MAX_ESCAPE_DEPTH`
  (64) cap, and the TOP disqualifiers.
