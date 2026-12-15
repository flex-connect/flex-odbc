# SQLBindParameter null-indicator rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLBindParameter` bullet, the
  sentence that says a null `StrLen_or_IndPtr` is `HY009`.
- Status: proposal only; not applied. The task brief forbids writes under
  `.claude/`, so a main session applies this file.
- Contract: the `SQLBindParameter` reference
  (https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  says a null `StrLen_or_IndPtr` means every input value is non-NULL and
  character and binary data is null-terminated, and that `SQL_PARAM_OUTPUT`
  discards the value when both pointers are null. Spec:
  `docs/test-specs/phase-3/sql-bind-parameter.md` ("StrLen_or_IndPtr and
  ParameterValuePtr null-pointer rules"). Host change:
  `sdk/src/odbc/ffi/statement.rs` and `sdk/src/odbc/convert/parameter.rs`, task
  `3-sql-bind-parameter-null-indicator`.

## How to apply

Replace the **Before** fragment with the **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines.

## Before (verbatim)

```markdown
  `HY004`; a null
  `StrLen_or_IndPtr` is `HY009`; a negative `BufferLength` is `HY090`; a
```

## After (verbatim replacement)

```markdown
  `HY004`; a null `StrLen_or_IndPtr` with a non-null `ParameterValuePtr` is
  accepted for input, input/output, and output (the reference assumes a
  non-NULL input value; character data is read NUL-terminated and a fixed C
  type at its C size, and an output parameter ignores the indicator at input);
  `SQL_PARAM_OUTPUT` with both `ParameterValuePtr` and `StrLen_or_IndPtr` null
  discards the output value, and a null value with an ordinary indicator (not
  `SQL_NULL_DATA` or a data-at-execution marker) stays host-defined `HY009`; a
  negative `BufferLength` is `HY090`; a
```

## Apply checklist (main session)

1. Apply the replacement above to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: this is host-local APD validation and the
   execute read path; no SQLSTATE outside `HY009` moves.
3. The matching `docs/deferred.md` entry (2026-12-02, "SQLBindParameter requires
   StrLen_or_IndPtr for input parameters") is already marked resolved by the
   task and names this proposal; no further deferred edit is needed.
