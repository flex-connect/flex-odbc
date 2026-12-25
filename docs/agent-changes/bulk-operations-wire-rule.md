# Bulk operations wire rule — applyable proposal

- Target: `.claude/rules/wire-protocol.md` — the envelope-entry list — and
  `.claude/rules/wire-capabilities.md` — a new capability bullet.
- Status: proposal for the operator (the implementation lane cannot write
  `.claude/`).
- Scope: ADR 0040 / Phase 10 (`bulk-operations`). No protocol version bump; the
  change is additive (`HelloRequest.supports_bulk_operations = 18`,
  `HelloResponse.supports_bulk_operations = 25`, `Request.bulk = 46` with
  `BulkRequest`/`BulkRow`/`BulkOperation`, and
  `OperationResponse.bulk_rows = 14` with `BulkRowResult`). The governed
  operation list grows from 25 to 26 (`bulk` is governed; exempt stays 11; 37
  total).

## Apply step 1 — envelope-entry list

In the bullet beginning `- The envelope carries `hello`, ...`, add the
capability-gated `bulk = 46` entry after `set_pos = 42` and add `bulk` to the
list of entries the host sends today:

```markdown
`more_results = 41`, the capability-gated `set_pos = 42`, the capability-gated
`bulk = 46` (ADR 0040), the setup engine's capability-gated `enumerate = 43`,
```

and in the "The host sends every envelope entry today" sentence, change
`set_pos` to `set_pos` and `bulk`:

```markdown
(`only when the sidecar advertised `supports_set_pos`; `SQL_POSITION` never
crosses the wire`), `bulk` (only when the sidecar advertised
`supports_bulk_operations` with `supports_static_cursor`), and
```

## Apply step 2 — new capability bullet

In `.claude/rules/wire-capabilities.md`, add after the positioned-updates
capability bullet:

```markdown
- Bulk operations and multirow `SQLSetPos` are capability-gated: the host sets
  `HelloRequest.supports_bulk_operations = 18` unconditionally and a sidecar
  that serves `BulkRequest` sets `HelloResponse.supports_bulk_operations = 25`
  (ADR 0040). Effective bulk read requires `supports_static_cursor` and the
  response bit; effective bulk write also requires `supports_set_pos`; the
  by-bookmark operations also require `supports_bookmarks`. `Request.bulk = 46`
  carries `BulkRequest { connection_id, statement_id, operation, repeated
  BulkRow rows }`, where `BulkOperation` is
  `BULK_OPERATION_ADD`/`UPDATE_BY_BOOKMARK`/`DELETE_BY_BOOKMARK`/
  `FETCH_BY_BOOKMARK`/`REFRESH_ROWS`/`UPDATE_ROWS`/`DELETE_ROWS`, and `BulkRow`
  is `{ bookmark, row_number, values }` (`bookmark` is the 1-based snapshot
  position for by-bookmark operations, `row_number` the 1-based absolute
  snapshot row for multirow `SQLSetPos`, `values` the bound column values for
  ADD/UPDATE_BY_BOOKMARK/UPDATE_ROWS). The reply is an `OperationResponse`
  carrying `bulk_rows = 14` as `repeated BulkRowResult { success, sql_state,
  error_message, diagnostics, row, bookmark }` in request order; a
  whole-request failure is top-level `ERROR` with empty `bulk_rows`, and a
  partial failure is top-level `SUCCESS_WITH_INFO` with per-row records. The
  host builds the request incrementally against the existing parameter budget,
  stops with `HY000` before adding a row that would exceed the 64 MiB bound,
  and checks the final `Request::encoded_len()`; a host-built oversize request
  never marks the transport dead. The sidecar bounds the encoded reply by
  `MAX_MESSAGE_SIZE` and returns a whole-request `HY000` with empty
  `bulk_rows` when exceeded. Inserted rows carry bookmark `row_count + k`,
  are bookmark-addressable but not in fetch order, and `Page.row_count` and
  `FetchRequest.bookmark` (`1..=row_count`) are unchanged; a later execute
  sees the base table. The sidecar never receives
  `SQL_ATTR_ROW_OPERATION_PTR`; the host filters ignored rows before building
  the request.
```
