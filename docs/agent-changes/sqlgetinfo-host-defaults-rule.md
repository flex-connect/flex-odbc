# SQLGetInfo honest host defaults rule — applyable proposal

- Target: `.claude/rules/odbc-info.md`
- Status: proposal for the operator (the implementation lane cannot write
  `.claude/`).
- Scope: one sentence fragment in the `SQLGetInfo` bullet. No other rule text
  changes; do not reflow or renumber surrounding text. Compliance finding C6
  changes only host-local `SQLGetInfo` defaults; no wire, proto, or advertisable
  set change.

## Apply step — `.claude/rules/odbc-info.md`

In the `SQLGetInfo` bullet, replace the paragraph ending fragment:

### Before

```markdown
  else 0; ADR 0029). Every other ODBC 3.5-defined InfoType returns the
  reference default at its named width; ODBC-reserved-undefined values
  (0-999 and 10000-19999) are `HY096`, and an unsupported driver-specific
  value is `HYC00`.
```

### After

```markdown
  else 0; ADR 0029). The connection-scoped host defaults
  `SQL_SUBQUERIES` (`SQL_SQ_COMPARISON | SQL_SQ_EXISTS | SQL_SQ_IN |
  SQL_SQ_QUANTIFIED | SQL_SQ_CORRELATED_SUBQUERIES` = 31), `SQL_UNION`
  (`SQL_U_UNION | SQL_U_UNION_ALL` = 3), `SQL_LIKE_ESCAPE_CLAUSE` (`"Y"`),
  `SQL_OUTER_JOINS` (`"F"`), `SQL_KEYWORDS` (the sorted, comma-separated
  SQL-92 reserved words), `SQL_PROCEDURE_TERM` (`"procedure"`),
  `SQL_PROCEDURES` (`"Y"`), and `SQL_EXPRESSIONS_IN_ORDERBY` (`"Y"`) are
  host-local but connection-scoped (not host-owned, advertisable, or
  overridable); `SQL_DEFAULT_TXN_ISOLATION` and `SQL_TXN_ISOLATION_OPTION`
  follow `SQL_TXN_CAPABLE` (0 when `SQL_TC_NONE`, else
  `SQL_TXN_READ_COMMITTED` = 2), and `SQL_DESCRIBE_PARAMETER` is `"Y"` when
  `SQLGetFunctions` reports `SQLDescribeParam` supported, else `"N"`. Every
  other ODBC 3.5-defined InfoType returns the reference default at its named
  width; ODBC-reserved-undefined values (0-999 and 10000-19999) are `HY096`,
  and an unsupported driver-specific value is `HYC00`.
```
