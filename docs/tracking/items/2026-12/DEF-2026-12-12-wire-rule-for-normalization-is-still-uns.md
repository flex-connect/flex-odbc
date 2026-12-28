---
id: DEF-2026-12-12-wire-rule-for-normalization-is-still-uns
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: Wire rule for normalization is still unstated
date: 2026-12-12
track: docs
order: 115
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `0-normalization-docs`; refreshed 2026-12-13 by
  `0-drop-normalized-capability`
- Observed: the tasks update `docs/sidecar-guide.md` and
  `.claude/rules/wire-protocol.md`. The guide change is delivered; the harness
  denies the rule edit to the architect and `task-coder` ("requested
  permissions to edit ... which is a sensitive file"), and the lane may not
  write under `.claude/`. The current wire rule still says nothing about SQL
  normalization.
- Expected: two bullets in the wire rule. (1) SQL text is always normalized
  before the wire: `ExecDirectRequest.query` and `PrepareRequest.query` carry
  the normalized ANSI subset in `docs/sidecar-guide.md` §5b, not the
  application's original text; there is no capability negotiation, and
  `HelloResponse` field 12 (the former `supports_normalized_sql`) is reserved;
  `SQLNativeSql` returns that same normalized text host-locally; text the
  normalizer does not recognize is forwarded unchanged. (2) A starter declares
  its gaps in `HelloResponse.unimplemented_functions`; the harness skips only a
  declared function whose call returns `HYC00`/`IM001`, never attributes a
  host-generated `HYC00` to a backend, and an undeclared `HYC00` fails even
  under `--allow-unsupported`; the mock and Java declare nothing and reject the
  flag (ADR 0015). The rule should also note that normalized SQL stays a UTF-8
  `string`: ANSI entrypoints decode `CP_ACP` once with `MB_ERR_INVALID_CHARS`
  and post `SQL_ERROR`/`22018` on invalid input with no request; wide wire
  entrypoints (`SQLExecDirectW`, `SQLPrepareW`) convert with
  `String::from_utf16` and post `SQL_ERROR`/`22018` on a lone surrogate with no
  request; `SQLNativeSqlW` stays host-local and preserves lone surrogates. A
  `[` starts a bracketed identifier only when the immediately preceding code
  unit is start-of-input, whitespace, or one of
  `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript and
  passes through unchanged.
- Needed: an operator allow for `.claude/rules/wire-protocol.md`, or a manual
  edit by the operator; this is documentation only, not a behavior change.
- Resolved: the SQL-normalization bullet now states the unconditional
  normalization, the reserved `HelloResponse` field 12, the strict ANSI decode
  and wide conversion rules, the bracket-context rule, and the
  `unimplemented_functions` declaration rule (the normalization text had
  already landed; this sweep closes the stale duplicate).
