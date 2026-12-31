# SQL normalization seam wire rule — operator-applied update (ADR 0022 stage 1)

> **Superseded by `docs/agent-changes/dialect-neutral-normalizer-wire-rule.md`:**
> the bracket-identifier sentence in the replacement below no longer applies
> (ADR 0043 owner decision 2026-12-30: `[` is ordinary text for every profile).
> Apply the dialect-neutral draft instead.

- Target: `.claude/rules/wire-protocol.md` (the path-scoped wire-protocol rule).
  The lane cannot write `.claude/` (`scripts/queue-runner.ps1`, architect
  brief), so the operator applies this file.
- Supersedes the SQL-text bullet recorded in
  `docs/agent-changes/normalization-wire-rule.md` for the pre-ADR-0022
  unconditional normalization contract.
- Scope: replace the single SQL-text bullet only. Do not reflow or renumber
  the surrounding bullets (`Protobuf string fields` above; `A starter declares
  its gaps` below).

## Current rule line (verbatim)

`.claude/rules/wire-protocol.md:291-311` on the task branch:

```markdown
- SQL text is normalized host-side before it reaches the wire:
  `ExecDirectRequest.query` and `PrepareRequest.query` carry the normalized
  ANSI subset in `docs/developer/sidecar-guide.md` §5b, not the application's
  original text. There is no capability negotiation; `HelloResponse` field 12 (the
  former `supports_normalized_sql`) is reserved. `SQLNativeSql` returns that
  same normalized text host-locally, and text the normalizer does not
  recognize is forwarded unchanged. Normalized SQL stays a UTF-8 `string`:
  ANSI entrypoints decode `CP_ACP` once with `MB_ERR_INVALID_CHARS` and post
  `SQL_ERROR`/`22018` on invalid input with no request (`SQLExecDirect`/
  `SQLPrepare` send the normalized `String` directly; `SQLNativeSql` re-encodes
  `CP_ACP`); wide wire entrypoints (`SQLExecDirectW`, `SQLPrepareW`) convert
  with `String::from_utf16` and post `SQL_ERROR`/`22018` on a lone surrogate
  with no request, while `SQLNativeSqlW` stays host-local and preserves lone
  surrogates. A `[` starts a bracketed identifier only when the immediately
  preceding code unit is start-of-input, whitespace, or one of
  `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript and
  passes through unchanged. Recursive rewrites are capped at
  `MAX_ESCAPE_DEPTH` (64): the outermost 64 apply and the 65th and deeper pass
  through verbatim. The TOP rewrite is disqualified by a top-level `OFFSET`,
  `FETCH`, `LIMIT`, or a second top-level `TOP` (and by a top-level `;`,
  `UNION`/`EXCEPT`/`INTERSECT`, `OPTION`, or `FOR`).
```

## Applyable replacement

Replace `.claude/rules/wire-protocol.md:291-311` with:

```markdown
- SQL text is normalized host-side before it reaches the wire by the
  connection's `SqlDialect` profile (`tsql` default; `postgres` and `ansi`
  are registered profiles, stage-1 pass-through with no rewrites):
  `ExecDirectRequest.query` and `PrepareRequest.query` carry the normalized
  ANSI subset in `docs/developer/sidecar-guide.md` §5b, not the application's
  original text. `HelloResponse.supports_raw_sql = 17` is the sidecar opt-out:
  when advertised, the host sends the application text unchanged (no rewrites,
  no translator) while still validating encoding (ANSI entrypoints decode
  `CP_ACP` once with `MB_ERR_INVALID_CHARS` and post `SQL_ERROR`/`22018` on
  invalid input with no request; wide wire entrypoints convert with
  `String::from_utf16` and post `SQL_ERROR`/`22018` on a lone surrogate with no
  request). Absent/false (the proto3 default) means normalized; field 12 stays
  reserved; there is no `PROTOCOL_VERSION` bump. `SQLNativeSql`/`SQLNativeSqlW`
  return the text the host would put on the wire in both modes;
  `SQLNativeSqlW` stays host-local and preserves lone surrogates. The
  `SqlDialect` driver key, with a connection-string/DSN override, selects the
  profile; an unknown value is a configuration error (`SQL_ERROR`/`IM001` on
  connect with no request). `SQLNumParams` counts `?` markers with the
  connection profile's preserved-construct rules. Normalized and raw SQL stay
  a UTF-8 `string`. For the `tsql` profile, text the normalizer does not
  recognize is forwarded unchanged; a `[` starts a bracketed identifier only
  when the immediately preceding code unit is start-of-input, whitespace, or
  one of `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript
  and passes through unchanged (non-T-SQL profiles treat `[` as ordinary
  text); recursive rewrites are capped at `MAX_ESCAPE_DEPTH` (64): the
  outermost 64 apply and the 65th and deeper pass through verbatim; the TOP
  rewrite is disqualified by a top-level `OFFSET`, `FETCH`, `LIMIT`, or a
  second top-level `TOP` (and by a top-level `;`, `UNION`/`EXCEPT`/`INTERSECT`,
  `OPTION`, or `FOR`).
```

## Apply checklist (operator)

1. Confirm `.claude/rules/wire-protocol.md` carries the current bullet above
   and replace it with the Applyable replacement verbatim.
2. Leave the `Protobuf string fields` bullet above and the `A starter declares
   its gaps` bullet below unchanged.
3. No code, proto, harness, script, or baseline change;
   `docs/developer/sidecar-guide.md` §5b is the normative source for the
   subset and the `SqlDialect`/`supports_raw_sql` contract.
4. Mark the deferred entry
   `DEF-2026-12-21-sql-normalization-seam-wire-rule` resolved in
   `docs/deferred/archive/2026-12.md` and remove it from
   `docs/deferred/open.md`.
