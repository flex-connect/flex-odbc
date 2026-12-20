# SQLBindParameter streamed parameter kinds — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLBindParameter` bullet, the
  sentence that says the ODBC 3.8 streamed kinds are "defined but unsupported
  (`HYC00`)".
- Status: proposal only; not applied. The task brief forbids writes under
  `.claude/`, so a main session applies this file.
- Contract: the `SQLBindParameter` reference
  (https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  defines `SQL_PARAM_INPUT_OUTPUT_STREAM` (8) and `SQL_PARAM_OUTPUT_STREAM`
  (16) as valid `InputOutputType` values; the `SQLExecute`/`SQLExecDirect`
  reference makes a kind-8 input bound buffer `07007` at execute. Spec:
  `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`. Host change:
  `sdk/src/odbc/ffi/statement/exec.rs`,
  `sdk/src/odbc/convert/parameter/mod.rs`, and `sdk/src/odbc/diag.rs`, task
  `streamed-parameter-kinds`.

## How to apply

Replace the **Before** fragment with the **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines. This fragment
does not overlap the pending `sqlbindparameter-null-indicator-rule.md` proposal.

## Before (verbatim)

```markdown
  `SQL_PARAM_OUTPUT` are implemented (ADR 0004); only the ODBC 3.8 streamed
  kinds (the Windows SDK values 8 and 16) are defined but unsupported
  (`HYC00`), and any other value is `HY105`.
```

## After (verbatim replacement)

```markdown
  `SQL_PARAM_OUTPUT` are implemented (ADR 0004); the ODBC 3.8 streamed kinds
  (the Windows SDK values 8 and 16) bind (`SQL_SUCCESS`), a kind-8 input bound
  buffer is `07007` at execute, and the unimplemented streaming slice is
  `HYC00` at execute before any request; any other value is `HY105`.
```

## Apply checklist (main session)

1. Apply the replacement above to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: this is host-local APD validation and the
   execute-time `07007`/`HYC00` boundary; no wire or sidecar behavior moves.
3. The matching `docs/deferred/open.md` entry
   (`DEF-2026-12-02-output-parameters-and-data-at-execution`) is already updated
   by the fixture commit; no further deferred edit is needed.
