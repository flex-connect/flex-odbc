# Dialect-neutral normalizer wire rule — operator-applied update (ADR 0043)

- Target: `.claude/rules/wire-results.md` (the SQL-text bullet) and
  `.claude/rules/odbc-execute.md` (the `SQLNumParams` and `SQLNativeSql`
  bullets). The lane cannot write `.claude/` (`scripts/queue-runner.ps1`,
  architect brief), so the operator applies this file.
- Supersedes the SQL-text bullet recorded in
  `docs/agent-changes/sql-normalization-seam-wire-rule.md` for the ADR 0022
  dialect-profile contract.
- Scope: replace the three bullets only. Do not reflow or renumber the
  surrounding bullets.

## Current rule lines (verbatim)

`.claude/rules/wire-results.md` SQL-text bullet:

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

`.claude/rules/odbc-execute.md` `SQLNumParams` bullet:

```markdown
- `SQLNumParams` is host-local and sends nothing to the sidecar. It is
  `SQL_ERROR`/`HY010` before a successful prepare; afterwards it reports the
  number of `?` markers in the prepared text, counted by
  `sdk/src/odbc/parameters.rs` with string literals, quoted and bracketed
  identifiers, and `--`/`/* */` comments skipped (an unterminated construct
  swallows the rest of the text). Bindings do not change the reported count. A
  null `ParameterCountPtr` is guarded. The wide entrypoint does not
  exist (no wide form is needed for this function).
```

`.claude/rules/odbc-execute.md` `SQLNativeSql` bullet opening:

```markdown
- `SQLNativeSql` and `SQLNativeSqlW` are host-local: they return the normalized
  ANSI text the host would put on the wire (ADR 0017 §2, §7), not the input
  unchanged. Validation order: handle (`SQL_INVALID_HANDLE`), open connection
```

## Applyable replacements

Replace the `.claude/rules/wire-results.md` SQL-text bullet with:

```markdown
- SQL text is normalized host-side before it reaches the wire by one
  dialect-neutral normalizer for every `SqlDialect` value (`tsql` default;
  `postgres` and `ansi` are accepted and resolve to the same profile):
  `ExecDirectRequest.query` and `PrepareRequest.query` carry the normalized
  ODBC-escape-unescaped text in `docs/developer/sidecar-guide.md` §5b, not the
  application's original text. `HelloResponse.supports_raw_sql = 17` is the
  sidecar opt-out: when advertised, the host sends the application text
  unchanged (no unescaping, no translator) while still validating encoding
  (ANSI entrypoints decode `CP_ACP` once with `MB_ERR_INVALID_CHARS` and post
  `SQL_ERROR`/`22018` on invalid input with no request; wide wire entrypoints
  convert with `String::from_utf16` and post `SQL_ERROR`/`22018` on a lone
  surrogate with no request). Absent/false (the proto3 default) means
  normalized; field 12 stays reserved; there is no `PROTOCOL_VERSION` bump.
  `SQLNativeSql`/`SQLNativeSqlW` return the text the host would put on the
  wire in both modes; `SQLNativeSqlW` stays host-local and preserves lone
  surrogates. The `SqlDialect` driver key, with a connection-string/DSN
  override, is accepted for compatibility; an unknown value is a configuration
  error (`SQL_ERROR`/`IM001` on connect with no request). `SQLNumParams`
  counts `?` markers with the host's fixed scan (string literals,
  double-quoted identifiers, and comments skipped; `[` is ordinary text).
  Normalized and raw SQL stay a UTF-8 `string`.
  The normalizer unescapes `{d}`, `{t}`, `{ts}`, `{interval}`, `{oj}`, and
  `{fn name(args)}` to `name(args)` (function name unchanged; no Appendix E
  renames, no `{fn CONVERT}` to `CAST`); `{call}`, `{escape}`, `{guid}`,
  unknown/malformed escapes, T-SQL `TOP`/`COUNT_BIG`, and `[ident]` pass
  through unchanged; recursive escapes are capped at `MAX_ESCAPE_DEPTH` (64):
  the outermost 64 apply and the 65th and deeper pass through verbatim.
```

Replace the `.claude/rules/odbc-execute.md` `SQLNumParams` bullet with:

```markdown
- `SQLNumParams` is host-local and sends nothing to the sidecar. It is
  `SQL_ERROR`/`HY010` before a successful prepare; afterwards it reports the
  number of `?` markers in the prepared text, counted by
  `sdk/src/odbc/parameters.rs` with string literals, double-quoted
  identifiers, and `--`/`/* */` comments skipped (an unterminated construct
  swallows the rest of the text; `[` is ordinary text for every profile, so a
  `?` inside `[...]` counts). Bindings do not change the reported count. A
  null `ParameterCountPtr` is guarded. The wide entrypoint does not
  exist (no wide form is needed for this function).
```

Replace the opening of the `.claude/rules/odbc-execute.md` `SQLNativeSql`
bullet with:

```markdown
- `SQLNativeSql` and `SQLNativeSqlW` are host-local: they return the
  dialect-neutral normalized text the host would put on the wire (ADR 0043),
  not the input unchanged for a recognized ODBC escape. Validation order:
  handle (`SQL_INVALID_HANDLE`), open connection
```

## Apply checklist (operator)

1. Confirm `.claude/rules/wire-results.md` carries the current SQL-text bullet
   above and replace it with the Applyable replacement verbatim.
2. Confirm `.claude/rules/odbc-execute.md` carries the current `SQLNumParams`
   and `SQLNativeSql` bullets above and replace them with the Applyable
   replacements verbatim.
3. In the `.claude/rules/odbc-execute.md` `SQLExecDirect` bullet, replace the
   wrapped fragment `connection's \`ScanRules\`, like \`SQLNumParams\`` with
   `same scan as \`SQLNumParams\`` (the text wraps across lines as
   `with the\n  connection's ...`).
4. Leave the surrounding bullets unchanged.
5. No code, proto, harness, script, or baseline change;
   `docs/developer/sidecar-guide.md` §5b is the normative source for the
   dialect-neutral normalizer and the `SqlDialect`/`supports_raw_sql`
   contract.
