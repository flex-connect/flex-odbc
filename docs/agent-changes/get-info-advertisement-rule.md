# SQLGetInfo hello capability advertisement rules — applyable proposal

- Targets: `.claude/rules/wire-capabilities.md` and `.claude/rules/odbc-info.md`
- Status: proposal for the operator (the implementation lane cannot write `.claude/`).
- Scope: one new capability bullet in `wire-capabilities.md` and one sentence in
  the `SQLGetInfo` bullet of `odbc-info.md`. No other rule text changes; do
  not reflow or renumber surrounding text. ADR 0028 adds no protocol version
  bump, no `Request.body` entry, no governed operation, and no `ServerConfig`
  change.

## Apply step — `.claude/rules/wire-capabilities.md`

Insert the new bullet below immediately after the bullet that begins
"Enumeration is negotiated by capability, not a protocol version bump:".

```markdown
- `SQLGetInfo` capability advertisement is negotiated by capability, not a
  protocol version bump: `HelloRequest.supports_get_info_advertisement = 15`
  says the host can read an advertisement and
  `HelloResponse.supports_get_info_advertisement = 20` says the sidecar
  advertises values. The host sets the request bit unconditionally; the
  sidecar populates `HelloResponse.get_info_values = 21` (`repeated
  GetInfoValue { uint32 info_type = 1; oneof value { string text = 2; uint64
  number = 3; } }`) only when the request bit is true, and sets the response
  bit even with an empty list. The host reads the list only when the response
  bit is true and ignores it in full when false or absent. `info_type` is the
  numeric ODBC InfoType id; the oneof arm is required (`text: ""` and
  `number: 0` are valid). The host validates once at channel install: only the
  61 advertisable capability ids, format variant match, Y/N exact `"Y"`/`"N"`,
  text at most 128 UTF-8 bytes, C-width fit, four `SQL_MAX_*_NAME_LEN` <= 128,
  and a duplicate id malformed-as-absent; a malformed or non-advertisable
  entry is ignored for that id with no diagnostic. The validated map is
  environment configuration installed with the channel, kept across an idle
  close, replaced on reopen, and unchanged by a failed establish or reopen.
  Precedence is per-driver ODBCINST `SqlGetInfo.<InfoTypeName>` override >
  hello advertisement > host built-in default > connector-side override;
  `SQL_TXN_CAPABLE` (46) and other non-advertisable ids are unchanged.
```

## Apply step — `.claude/rules/odbc-info.md`

In the `SQLGetInfo` bullet, append this sentence to the paragraph that begins
"The capability group" (before the next sentence about every other defined
type):

```markdown
The 61 advertisable capability InfoTypes follow per-driver ODBCINST
`SqlGetInfo.<InfoTypeName>` override > environment-scoped hello advertisement
(`HelloResponse.supports_get_info_advertisement`/`get_info_values`, ADR 0028;
malformed, duplicated, or non-advertisable entries ignored) > host built-in
default; the advertisement is installed with the channel, survives an idle
close, and is replaced on reopen, and `SQLGetInfoW` shares the path.
```
