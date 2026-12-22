# SQLEndTran forwarding wire rules — applyable proposal

- Target: `.claude/rules/wire-protocol.md` — the envelope-entry list and one new
  capability bullet.
- Status: proposal for the operator (the implementation lane cannot write
  `.claude/`).
- Scope: ADR 0036 Slice 1 (`end-tran-forwarding`). No protocol version bump;
  the change is additive (`HelloRequest.supports_transactions = 17`,
  `HelloResponse.supports_transactions = 23`, `Request.end_tran = 45` with
  `EndTranRequest`/`EndTranOperation` in `proto/connection.proto`). The
  governed-operation list grows from 24 to 25 (`end_tran` is governed; exempt
  stays 11; 36 total).

## Apply step 1 — envelope-entry list

Replace the **Before** fragment with the **After** fragment verbatim. This also
corrects the already-missing `get_type_info = 44`.

### Before (verbatim)

```markdown
- The envelope carries `hello`, `alloc_env`, `free_env`, `set_env_attr`,
  `alloc_connect`, `connect`, `disconnect`, `free_connect`, `get_info = 23`,
  `get_tables = 24`, `get_columns = 25`, `describe_param = 26`,
  `get_primary_keys = 27`, `get_foreign_keys = 28`, `get_statistics = 29`,
  `get_procedures = 31`, `get_procedure_columns = 32`,
  `get_table_privileges = 33`, `get_column_privileges = 34`,
  `auth_config = 35`, `get_special_columns = 36`, `refresh_auth = 37`,
  `set_attribute = 38`, `get_attribute = 39`, `free_cursor = 40`,
  `more_results = 41`, the capability-gated `set_pos = 42`, the setup engine's
  capability-gated `enumerate = 43`, the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`, and the out-of-band `cancel = 30` control entry. The host
  sends every envelope entry today: the lifecycle
  entries, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `connect`,
  `disconnect`, `get_info`, the catalog requests, `describe_param`, the auth
  exchange (`auth_config`, `refresh_auth`), the attribute pass-through
  (`set_attribute`, `get_attribute`), `free_cursor`, `more_results`, `set_pos`
  (only when the sidecar advertised `supports_set_pos`; `SQL_POSITION` never
  crosses the wire), and `enumerate` (only from the setup engine's explicit
  probe, when the sidecar advertised `supports_enumeration`).
```

### After (verbatim replacement)

```markdown
- The envelope carries `hello`, `alloc_env`, `free_env`, `set_env_attr`,
  `alloc_connect`, `connect`, `disconnect`, `free_connect`, `get_info = 23`,
  `get_tables = 24`, `get_columns = 25`, `describe_param = 26`,
  `get_primary_keys = 27`, `get_foreign_keys = 28`, `get_statistics = 29`,
  `get_procedures = 31`, `get_procedure_columns = 32`,
  `get_table_privileges = 33`, `get_column_privileges = 34`,
  `auth_config = 35`, `get_special_columns = 36`, `refresh_auth = 37`,
  `set_attribute = 38`, `get_attribute = 39`, `free_cursor = 40`,
  `more_results = 41`, the capability-gated `set_pos = 42`, the setup engine's
  capability-gated `enumerate = 43`, the capability-gated `get_type_info = 44`,
  the capability-gated `end_tran = 45`, the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`, and the out-of-band `cancel = 30` control entry. The host
  sends every envelope entry today: the lifecycle
  entries, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `connect`,
  `disconnect`, `get_info`, the catalog requests, `describe_param`, the auth
  exchange (`auth_config`, `refresh_auth`), the attribute pass-through
  (`set_attribute`, `get_attribute`), `free_cursor`, `more_results`, `set_pos`
  (only when the sidecar advertised `supports_set_pos`; `SQL_POSITION` never
  crosses the wire), `enumerate` (only from the setup engine's explicit
  probe, when the sidecar advertised `supports_enumeration`), `get_type_info`
  (only when the sidecar advertised `supports_type_info`), and `end_tran` (only
  when the sidecar advertised `supports_transactions` and the host autocommit
  mirror is not `On`).
```

## Apply step 2 — new capability bullet

Insert the new bullet immediately after the bullet that begins "Enumeration is
negotiated by capability, not a protocol version bump:".

```markdown
- Transactions are negotiated by capability, not a protocol version bump:
  `HelloRequest.supports_transactions = 17` says the host can send `end_tran`
  and `HelloResponse.supports_transactions = 23` says the sidecar executes
  transactions (ADR 0036). The host sets the request bit unconditionally and
  treats the response bit as the execution capability alone, independent of
  `HelloResponse.supports_txn_capable = 19` (the `SQL_TXN_CAPABLE` reporting
  gate). `Request.end_tran = 45` carries `EndTranRequest { connection_id,
  operation }` with `EndTranOperation` `END_TRAN_OPERATION_UNSPECIFIED = 0`,
  `END_TRAN_OPERATION_COMMIT = 1`, `END_TRAN_OPERATION_ROLLBACK = 2`; the reply
  is an `OperationResponse`. The host sends it only when the response bit is
  true and the connection's autocommit mirror is not `On`; without the bit it
  keeps the autocommit-only no-op and refuses `SQL_AUTOCOMMIT_OFF` locally with
  `HYC00`. `end_tran` is a governed operation (the governed list is 25 entries,
  exempt 11, 36 total). A sidecar that advertises the bit must accept
  `SQL_AUTOCOMMIT_OFF`, answer `end_tran` commit/rollback, and answer `25000`
  on `disconnect` with an incomplete transaction while keeping the connection
  and its attribute store.
```

## Apply checklist (main session)

1. Apply steps 1–2 to `.claude/rules/wire-protocol.md`.
2. No other rule file changes: the behavior bullets are in
   `end-tran-forwarding-behavior-rule.md`.
3. No `PROTOCOL_VERSION` bump and no `ServerConfig` change.
