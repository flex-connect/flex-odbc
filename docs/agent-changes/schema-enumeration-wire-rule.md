# Wire-protocol enumeration rule — applyable proposal

- Target: `.claude/rules/wire-protocol.md` (the path-scoped wire-protocol rule)
- Status: proposal only; not applied. The queue brief forbids writes under
  `.claude/`, so a main session applies it.
- Scope: one envelope-list edit, one sentence edit in the same bullet, and one
  new capability bullet. No other rule text changes; do not reflow or renumber
  the surrounding text. Enumeration adds no transport and no protocol version
  bump, so nothing else in the rule changes.
- Relation to `docs/agent-changes/certificate-auth-wire-rule.md` and
  `docs/agent-changes/integrated-auth-wire-rule.md`: those target the
  "Authentication material crosses the wire only by capability:" bullet. This
  proposal adds a separate bullet after the cancellation bullet and does not
  touch theirs; all three may be applied in any order.

## Apply step

In `.claude/rules/wire-protocol.md`:

1. In the bullet that begins "The envelope carries `hello`, `alloc_env`,",
   insert `enumerate = 43` after `more_results = 41` in the request list, and
   insert `enumerate = 17` in the response list, after `attribute = 16` and
   before `and cancel = 30`.
2. In the same bullet, replace the clause "… `free_cursor`, and `more_results`."
   with "… `free_cursor`, `more_results`, and the setup engine's
   capability-gated `enumerate`."
3. Insert the new bullet below immediately after the bullet that begins
   "Cancellation is negotiated by capability, not a protocol version bump:".

## Replacement text

```markdown
- Enumeration is negotiated by capability, not a protocol version bump:
  `HelloRequest.supports_enumeration = 12` says the host can send a probe and
  `HelloResponse.supports_enumeration = 15` says the sidecar answers one. The
  host sends `enumerate = 43` (`EnumerateRequest { connection_id, scope,
  max_items }`) only when the sidecar advertised the bit, and only from the
  setup engine's explicit probe, never from the connect path, rendering, or
  save. `max_items` bounds the reply (`0` means the host default, 1,024) and
  `truncated` says more names exist; there is no paging. `EnumerateResponse
  { supported, success, sql_state, error_message, names, truncated }`
  (`enumerate = 17`) answers one scope: `supported = false` is a normal
  per-scope refusal and `success = false` is a failed attempt. Names are unique
  in case-insensitive ascending order and the host preserves that order. A
  sidecar that does not advertise the bit never receives a probe.
```

## Before (verbatim, for context)

The envelope bullet, request list and response sentence as they read today:

```markdown
- The envelope carries `hello`, `alloc_env`, `free_env`, `set_env_attr`,
  `alloc_connect`, `connect`, `disconnect`, `free_connect`, `get_info = 23`,
  `get_tables = 24`, `get_columns = 25`, `describe_param = 26`,
  `get_primary_keys = 27`, `get_foreign_keys = 28`, `get_statistics = 29`,
  `get_procedures = 31`, `get_procedure_columns = 32`,
  `get_table_privileges = 33`, `get_column_privileges = 34`,
  `auth_config = 35`, `get_special_columns = 36`, `refresh_auth = 37`,
  `set_attribute = 38`, `get_attribute = 39`, `free_cursor = 40`,
  `more_results = 41`, the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`, and the out-of-band `cancel = 30` control entry. The host
  sends every envelope entry today: the lifecycle
  entries, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `connect`,
  `disconnect`, `get_info`, the catalog requests, `describe_param`, the auth
  exchange (`auth_config`, `refresh_auth`), the attribute pass-through
  (`set_attribute`, `get_attribute`), `free_cursor`, and `more_results`.
  …
  The response
  carries `hello = 10`, `operation = 11`, `get_info = 12`,
  `describe_param = 13`, `auth_config = 14`, `refresh_auth = 15`,
  `attribute = 16`, and `cancel = 30`.
```

The "…" elides the catalog-filter and other sentences between the two edited
clauses; edit only the two clauses named in the apply step.
