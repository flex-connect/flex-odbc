# SQLBindCol indicator-only binding rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLBindCol` bullet.
- Status: proposal only; not applied. The task brief forbids writes under
  `.claude/`, so a main session applies this file.
- Contract: the SQLBindCol reference's indicator-only binding rule. Spec:
  `docs/test-specs/phase-2/sql-bind-col.md`, sections "Host rule: ColumnNumber
  host cap (`07009`)" and "Architect decisions". Host change:
  `sdk/src/odbc/descriptor/`, `sdk/src/odbc/ffi/statement/exec.rs`, and
  `sdk/src/odbc/result_set.rs`, task `2-sql-bind-col-indicator-only`.

## How to apply

Replace each **Before** fragment with its **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines. The three
fragments do not overlap.

## SQLBindCol — Before (verbatim)

```markdown
  next `SQLFetch` writes the binding (column-wise, single-row only). A null
  `TargetValuePtr` unbinds and succeeds even when the column was not bound;
  column 0 (bookmarks off) and a column past an executed or prepared result
  are `07009`;
```

## SQLBindCol — After (verbatim replacement)

```markdown
  next `SQLFetch` writes the binding (column-wise, single-row only). A null
  `TargetValuePtr` with a null `StrLen_or_IndPtr` unbinds and succeeds even
  when the column was not bound; a null `TargetValuePtr` with a non-null
  `StrLen_or_IndPtr` is an indicator-only binding that keeps the
  length/indicator pointer and writes the converted length or `SQL_NULL_DATA`
  with no data buffer (no `01004`); column 0 with a null `TargetValuePtr`
  releases the bookmark binding regardless of `StrLen_or_IndPtr`; column 0
  (bookmarks off) and a column past an executed or prepared result are
  `07009`;
```

## SQLBindCol — Before (verbatim)

```markdown
  unchanged and does not grow `SQL_DESC_COUNT`. `SQL_DESC_COUNT` is the highest
  bound column; unbinding that column lowers the count to the highest remaining
  binding. Bindings survive `SQLPrepare`, `SQLExecDirect`, `SQLCloseCursor`, and
```

## SQLBindCol — After (verbatim replacement)

```markdown
  unchanged and does not grow `SQL_DESC_COUNT`. `SQL_DESC_COUNT` is the highest
  bound column, including an indicator-only column; unbinding that column
  lowers the count to the highest remaining binding. Bindings survive
  `SQLPrepare`, `SQLExecDirect`, `SQLCloseCursor`, and
```

## SQLBindCol — Before (verbatim)

```markdown
  bound fetch writes fixed targets at the C type's size (ignoring
  `BufferLength`) and character targets at `BufferLength` bytes with the
  converted length in the indicator; a NULL cell leaves the data buffer
  untouched and sets `SQL_NULL_DATA`. Row-wise and array binding are
```

## SQLBindCol — After (verbatim replacement)

```markdown
  bound fetch writes fixed targets at the C type's size (ignoring
  `BufferLength`) and character targets at `BufferLength` bytes with the
  converted length in the indicator; a NULL cell leaves the data buffer
  untouched and sets `SQL_NULL_DATA`. An indicator-only binding writes only
  the indicator/octet-length cells (the converted length or `SQL_NULL_DATA`)
  and no data buffer; conversion still runs, and a too-small `BufferLength`
  reports the full converted length with `SQL_SUCCESS` (no `01004`). Row-wise
  and array binding are
```

## Apply checklist (main session)

1. Apply all three replacements to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: this is host-local ARD state and fetch
   write-back; no wire or sidecar behavior moves.
3. The `docs/deferred/open.md` entry
   `DEF-2026-12-17-sqlbindcol-cannot-keep-an-indicator-only` is already removed
   by the task.
