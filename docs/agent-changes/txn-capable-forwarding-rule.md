# SQL_TXN_CAPABLE forwarding rules — applyable proposal

- Targets: `.claude/rules/wire-capabilities.md` and `.claude/rules/odbc-info.md`
- Status: proposal for the operator (the implementation lane cannot write `.claude/`).
- Scope: one new capability bullet in `wire-capabilities.md` and one sentence in
  the `SQLGetInfo` bullet of `odbc-info.md`. No other rule text changes; do
  not reflow or renumber surrounding text. ADR 0027 adds no protocol version
  bump, no `Request.body` entry, no governed operation, and no `ServerConfig`
  change.

## Apply step — `.claude/rules/wire-capabilities.md`

Insert the new bullet below immediately after the bullet that begins
"`SQLGetInfo` capability advertisement is negotiated by capability, not a
protocol version bump:".

```markdown
- `SQL_TXN_CAPABLE` forwarding is negotiated by capability, not a protocol
  version bump: `HelloResponse.supports_txn_capable = 19` says the sidecar
  answers `get_info` InfoType 46 with the connection's true value. The host
  sets no `HelloRequest` bit and sends `get_info` InfoType 46 only when the
  connected sidecar advertised the bit; absent or false uses the host fallback
  `SQL_TC_NONE` (0) with no request. The reply is a numeric `oneof` value in
  `0..=4` (`SQL_TC_NONE` 0, `SQL_TC_DML` 1, `SQL_TC_ALL` 2, `SQL_TC_DDL_COMMIT`
  3, `SQL_TC_DDL_IGNORE` 4); a text, missing, or out-of-range success value is
  malformed (`HY000`), and a failure reply maps its SQLSTATE (empty becomes
  `HY000`). The first successful reply is cached per connection and cleared on
  disconnect/teardown; a failure or malformed reply caches nothing. A sidecar
  advertises the bit only when it answers InfoType 46 truthfully, and not for a
  non-`SQL_TC_NONE` value until the H2 transaction-policy ADR forwards
  transaction control.
```

## Apply step — `.claude/rules/odbc-info.md`

In the `SQLGetInfo` bullet, append this sentence to the paragraph that begins
"The capability group" (before the next sentence about every other defined
type):

```markdown
`SQL_TXN_CAPABLE` (46) is forwarded through `get_info` when the sidecar
advertised `HelloResponse.supports_txn_capable` (ADR 0027), with the per-driver
ODBCINST `SqlGetInfo.SQL_TXN_CAPABLE` override consulted before the sidecar
value and the fallback on every call, a `SQL_TC_NONE` fallback without the bit,
and the first successful reply cached per connection and cleared on
disconnect/teardown; the open-connection rule is unchanged, and `SQLGetInfoW`
shares the path.
```
