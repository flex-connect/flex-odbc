# wire-protocol date/time Value kinds — applyable proposal

- Target: `.claude/rules/wire-protocol.md:100-101`
- Status: open (operator-applied).
- Finding: F28 in `docs/architecture/agreed-findings.md` (G1-X2 residual).
- Why: the rule lists seven `Value` kinds; `proto/row.proto:31-32` defines
  `DateValue date = 8` and `TimeValue time = 9`.

## `.claude/rules/wire-protocol.md:100-103` — before (verbatim)

```markdown
  `null` is explicit, and a non-NULL cell carries a typed `Value` (integer,
  decimal, double, bit, text, timestamp, or binary). The variant must belong to
  the SQL type family named by the column's `type_code`; a mismatch or malformed
  value is a protocol error (`SQL_ERROR`/`HY000`).
```

## `.claude/rules/wire-protocol.md:100-103` — after

```markdown
  `null` is explicit, and a non-NULL cell carries a typed `Value` (integer,
  decimal, double, bit, text, timestamp, date, time, or binary). The variant
  must belong to the SQL type family named by the column's `type_code`; a
  mismatch or malformed value is a protocol error (`SQL_ERROR`/`HY000`).
```

## Verification

- `proto/row.proto:22-34` defines the nine `Value` oneof arms: `integer = 1`,
  `decimal_value = 2`, `double_value = 3`, `bit = 4`, `text = 5`,
  `timestamp = 6`, `binary = 7`, `date = 8`, and `time = 9`.
- `proto/row.proto:59-64` defines `DateValue` (`year`, `month`, `day`) and
  `proto/row.proto:66-73` defines `TimeValue` (`hour`, `minute`, `second`,
  `nanosecond`).
- The rule's list now names all nine kinds; no other rule text changes.
