# SQL_ATTR_MAX_LENGTH and async execution rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLSetStmtAttr`/`SQLGetStmtAttr`,
  `SQLSetConnectAttr`/`SQLGetConnectAttr`, and `SQLGetInfo` bullets.
- Status: proposed by task `sql-attr-max-length` (reviewer finding); the lane
  cannot write `.claude/`.
- Contract: `docs/test-specs/phase-5/sql-attributes.md` ("SQL_ATTR_MAX_LENGTH
  semantics", "Asynchronous execution semantics") and
  `docs/test-specs/phase-4/sql-get-info.md` (`SQL_ASYNC_MODE`). Host change:
  `sdk/src/odbc/attributes.rs`, `sdk/src/odbc/async_exec.rs`,
  `sdk/src/odbc/ffi/statement/exec.rs`, `sdk/src/odbc/ffi/complete_async.rs`,
  `sdk/src/odbc/info.rs`.

## How to apply

Replace each **Before** fragment with its **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines. The three
fragments do not overlap.

## Statement attributes — Before (verbatim)

```markdown
  value applies to later result sets. The sidecar owns the forwarded policy:
  `SQL_ATTR_NOSCAN` stores off/on, async on is `HYC00`, `SQL_ATTR_AUTO_IPD`,
  `SQL_ATTR_METADATA_ID`, `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR`,
  and the parameter-array/bookmark-pointer group are `HYC00`, an out-of-set
  discrete value is `HY024`, and an unknown identifier is `HY092`. A forward
```

## Statement attributes — After (verbatim replacement)

```markdown
  value applies to later result sets. `SQL_ATTR_MAX_LENGTH` is host-owned: any
  `SQLULEN` value is stored (default 0, no `01S02`/`HY024`) and caps
  character/binary source bytes before conversion on the first `SQLGetData`
  call per column and every `SQLFetch`/`SQLFetchScroll` bound column, returning
  `SQL_SUCCESS` with the attribute value as the indicator and no `01004`/`01S07`
  (a too-small `BufferLength` still warns `01004` and keeps that indicator).
  `SQL_ATTR_ASYNC_ENABLE` is host-owned at statement and connection scope
  (`SQL_ASYNC_ENABLE_OFF`/`ON` stored, `HY024` otherwise; statement override
  else connection value; effective get at 4 bytes); with an effective ON the
  async-capable wire operations run on a host worker through the single
  per-environment data round-trip slot and return `SQL_STILL_EXECUTING` (2),
  completing through polling the original function (arguments ignored after the
  handle check) or `SQLCompleteAsync`; `SQLCancel`/`SQLCancelHandle` stay out
  of band and complete the worker `HY008`, and other statement/connection calls
  not in the reference allowed list are `HY010` while an operation is in
  flight. The sidecar owns the forwarded policy:
  `SQL_ATTR_NOSCAN` stores off/on, `SQL_ATTR_AUTO_IPD`,
  `SQL_ATTR_METADATA_ID`, `SQL_ATTR_SIMULATE_CURSOR`,
  and the parameter-array/bookmark-pointer group are `HYC00`, an out-of-set
  discrete value is `HY024`, and an unknown identifier is `HY092`. A forward
```

## Connection attributes — Before (verbatim)

```markdown
  `StringLengthPtr` gets the untruncated byte count. The sidecar owns the
  forwarded policy (access mode, timeouts, quiet mode, packet size,
  autocommit, transaction isolation, async enable, disconnect behavior,
  automatic IPD, `SQL_ATTR_METADATA_ID`, and the Driver Manager attributes —
  `HYC00`/`HY024`/`HY092`); a failed forward leaves the host unchanged, and
```

## Connection attributes — After (verbatim replacement)

```markdown
  `StringLengthPtr` gets the untruncated byte count. `SQL_ATTR_ASYNC_ENABLE` is
  host-owned at connection scope (`SQL_ASYNC_ENABLE_OFF`/`ON` stored, `HY024`
  otherwise, default OFF, 4-byte `SQLUINTEGER` get, works before connect and
  after disconnect, no frame) and is the default for statements with no
  statement-level override. The sidecar owns the
  forwarded policy (access mode, timeouts, quiet mode, packet size,
  autocommit, transaction isolation, disconnect behavior,
  automatic IPD, `SQL_ATTR_METADATA_ID`, and the Driver Manager attributes —
  `HYC00`/`HY024`/`HY092`); a failed forward leaves the host unchanged, and
```

## SQLGetInfo — Before (verbatim)

```markdown
  `SQL_MAX_CONCURRENT_ACTIVITIES` and its
  ODBC 2.0 alias `SQL_ACTIVE_STATEMENTS` (both InfoType 1, `SQLUSMALLINT` 1),
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER |
  SQL_GD_BLOCK`, `SQLUINTEGER` 7) are host-local; `SQL_DBMS_NAME` and
```

## SQLGetInfo — After (verbatim replacement)

```markdown
  `SQL_MAX_CONCURRENT_ACTIVITIES` and its
  ODBC 2.0 alias `SQL_ACTIVE_STATEMENTS` (both InfoType 1, `SQLUSMALLINT` 1),
  `SQL_ASYNC_MODE` (`SQL_AM_STATEMENT` 2, `SQLUINTEGER` 4 bytes),
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER |
  SQL_GD_BLOCK`, `SQLUINTEGER` 7) are host-local; `SQL_DBMS_NAME` and
```

## Apply checklist (main session)

1. Apply all three replacements to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_ASYNC_ENABLE`,
   and `SQL_ASYNC_MODE` are host-local; no wire or sidecar behavior moves.
3. The `docs/deferred/open.md` entry
   `DEF-2026-12-23-claude-rules-odbc-behavior-sql-attr-max-length` is removed
   once applied.
