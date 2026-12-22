# SQLDescribeParam deadline rule — applyable proposal

- Target: `.claude/rules/wire-protocol.md`, the data-dispatch deadline bullet.
- Status: proposed 2026-12-22 by task `sql-describe-param-timeout-sqlstate`.
- Contract: the SQLDescribeParam reference page (lists `HYT01` only, tied to
  `SQL_ATTR_CONNECTION_TIMEOUT`), ADR 0007, and the frozen phase-7 deadline
  table (`docs/test-specs/phase-7/grpc-only-slice2-deadlines.md`). Host change:
  `sdk/src/odbc/ffi/statement/exec.rs`, task
  `sql-describe-param-timeout-sqlstate`.

## How to apply

Replace the **Before** fragment with the **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines.

## Deadline bullet — Before (verbatim)

```markdown
  it (`None` waits without a deadline): `SQL_ATTR_LOGIN_TIMEOUT` for connect and
  authentication, `SQL_ATTR_QUERY_TIMEOUT` for query operations, catalog
  functions, and `SQLDescribeParam`, and `SQL_ATTR_CONNECTION_TIMEOUT` for
  information calls (`SQLGetInfo`), connection attribute pass-through, and
  disconnect; the environment handshake is bounded by a fixed 30-second host
```

## Deadline bullet — After (verbatim replacement)

```markdown
  it (`None` waits without a deadline): `SQL_ATTR_LOGIN_TIMEOUT` for connect and
  authentication, `SQL_ATTR_QUERY_TIMEOUT` for query operations and catalog
  functions, and `SQL_ATTR_CONNECTION_TIMEOUT` for information calls
  (`SQLGetInfo`), `SQLDescribeParam`, connection attribute pass-through, and
  disconnect; the environment handshake is bounded by a fixed 30-second host
```

## Apply checklist (main session)

1. Apply the replacement to `.claude/rules/wire-protocol.md`.
2. No other rule file changes: this is a host-side deadline assignment; no wire
   field or sidecar behavior moves.
3. The `docs/deferred/open.md` entry
   `DEF-2026-12-22-describe-param-timeout-wire-rule` is removed once applied.
