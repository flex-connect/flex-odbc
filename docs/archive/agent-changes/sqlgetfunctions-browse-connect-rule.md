# SQLGetFunctions browse-connect capability rule — applyable proposal

- Target: `.claude/rules/wire-capabilities.md` and `.claude/rules/odbc-info.md`
- Status: proposal for the operator (the implementation lane cannot write
  `.claude/`).
- Scope: one sentence in the browse-connect bullet of `wire-capabilities.md`
  and one sentence in the `SQLGetFunctions` bullet of `odbc-info.md`. No other
  rule text changes; do not reflow or renumber surrounding text. Compliance
  finding C8 changes only host-local `SQLGetFunctions` answers; no wire, proto,
  or advertisable set change.

## Apply step 1 — `.claude/rules/wire-capabilities.md`

In the browse-connection bullet, replace the sentence ending fragment:

### Before

```markdown
  host sends it only when the sidecar advertised the response bit; without the
  bit `SQLBrowseConnect`/`SQLBrowseConnectW` return `HYC00` before any browse
  request while remaining exported and reported supported by `SQLGetFunctions`.
```

### After

```markdown
  host sends it only when the sidecar advertised the response bit; without the
  bit `SQLBrowseConnect`/`SQLBrowseConnectW` return `HYC00` before any browse
  request while remaining exported; `SQLGetFunctions` reports `SQL_FALSE` for
  `SQL_API_SQLBROWSECONNECT` in every selector when the sidecar does not
  advertise the bit or lists `SQLBrowseConnect` in `unimplemented_functions`.
```

## Apply step 2 — `.claude/rules/odbc-info.md`

In the `SQLGetFunctions` bullet, insert the sentence after the undefined-id
fragment:

### Before

```markdown
  `SQL_TRUE`/`SQL_FALSE` (a defined but unimplemented function is `SQL_FALSE`);
  an undefined id is `SQL_ERROR`/`HY095`.
```

### After

```markdown
  `SQL_TRUE`/`SQL_FALSE` (a defined but unimplemented function is `SQL_FALSE`);
  an undefined id is `SQL_ERROR`/`HY095`. `SQLBrowseConnect` (55) follows
  `HelloResponse.supports_browse_connect` and the sidecar's
  `unimplemented_functions`: it is reported `SQL_TRUE` in all three selectors
  only when the connected sidecar advertises the bit and does not list
  `SQLBrowseConnect`.
```
