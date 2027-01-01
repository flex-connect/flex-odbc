# 0012 — Attribute pass-through to the sidecar

- **Status:** accepted (2026-12-11, project-owner direction)
- **Implementation:** implemented — `sdk/src/odbc/attributes.rs`, `sdk/src/odbc/handles/connection.rs`
- **Date:** 2026-12-11
- **Deciders:** project owner (direction), task architect
- **Wire impact:** two request entries and one response entry on the
  protocol-v1 envelope, plus one request/response message set.
- **Supersedes:** the host-local statement/connection attribute rule in
  `.claude/rules/odbc-behavior.md` for the forwarded attributes listed in
  decision 3. The host-owned subset in decision 2 stays host-local.

## Context

`SQLSetStmtAttr`/`SQLGetStmtAttr` (ANSI and wide) and the connection forms are
host-local today: the host maps, rejects, and substitutes ODBC-defined attribute
identifiers and values itself (`sdk/src/odbc/attributes.rs`). The project owner
directed on 2026-12-11 that attributes pass through to the sidecar using the
ODBC-defined keys and values instead of a host mapping/wrapping layer, so the
backend owns validation, storage, substitution, and readback.

The connection family follows in `5-sql-connect-attr-sidecar-passthrough` and
must reuse the same messages without a proto change.

## Decision

### 1. Generic wire messages

Add to `proto/driver.proto` (beside the envelope-level `CancelRequest`):

- `SetAttributeRequest` and `GetAttributeRequest`: `scope` (connection or
  statement), `connection_id`, `statement_id` (statement scope only; 0
  otherwise), and `attribute` — the raw ODBC `SQL_ATTR_*` identifier as an
  `int32`, exactly the value from the ODBC headers. `SetAttributeRequest` also
  carries a `value` oneof: `integer` (the raw `SQLPOINTER`/`SQLULEN`/
  `SQLUINTEGER` value, zero-extended), `text` (UTF-8), or `null` (a null
  `ValuePtr`).
- `AttributeResponse`: `success`, `sql_state`, `error_message`,
  `OperationStatus status`, and the same `value` oneof for a get reply.

Envelope entries: `set_attribute = 38`, `get_attribute = 39`, response
`attribute = 16`.

Statement attributes send `integer` (no accepted statement attribute is
character-valued); `text` and `null` exist for the connection form, where
`SQL_ATTR_CURRENT_CATALOG` is the one character-valued attribute. The host
decides only how to read the application pointer (text versus integer); it does
not translate ids or values.

The ODBC identifiers and values are the SDK-defined constants in every
implementation. A sidecar that cannot reference the Windows headers defines
named constants with the same numeric values; it must not invent a parallel
vocabulary.

### 2. Host-owned attributes

The host keeps what its own machinery needs, answers it locally, and sends no
frame for it:

| Attribute | Why the host owns it |
|---|---|
| `SQL_ATTR_MAX_ROWS` | The host trims result pages to this limit. It tracks the requested limit and the effective limit the open cursor was installed with, reports `01S02` on a set while a cursor is open, and restores the requested value when the cursor closes. |
| `SQL_ATTR_KEYSET_SIZE` | The host-local cursor close restores the requested value after the `01S02` substitute, which a sidecar cannot observe; a positive size is substituted with 0 for the cursor's lifetime. |
| `SQL_ATTR_QUERY_TIMEOUT` | The host derives the per-operation deadline from it. |
| `SQL_ATTR_RETRIEVE_DATA` | The host's fetch path reads it to suppress bound-column retrieval. |
| `SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_CURSOR_SCROLLABLE`, `SQL_ATTR_CURSOR_SENSITIVITY`, `SQL_ATTR_CONCURRENCY` | The effective value shapes the host's static-snapshot request (ADR 0010 decision 2) and follows the consistency table; a `01S02` substitute is restored to the requested value when the cursor closes, and the sidecar cannot observe a host-local close (`docs/deferred.md`, 2026-12-07). |
| `SQL_ATTR_ROW_BIND_TYPE`, `SQL_ATTR_ROW_BIND_OFFSET_PTR`, `SQL_ATTR_ROW_ARRAY_SIZE` (and `SQL_ROWSET_SIZE`), `SQL_ATTR_ROW_STATUS_PTR`, `SQL_ATTR_ROWS_FETCHED_PTR` | Real ARD/IRD header state shared with `SQLSetDescField` and consumed by `SQLFetch`. |
| `SQL_ATTR_APP_ROW_DESC`, `SQL_ATTR_APP_PARAM_DESC`, `SQL_ATTR_IMP_ROW_DESC`, `SQL_ATTR_IMP_PARAM_DESC` | Descriptor handles owned by the host registry. |
| `SQL_ATTR_ROW_NUMBER` | The host's live cursor position. |

The host also keeps the ABI concerns: handle and connection-state gates, the
cursor-open `24000` / prepared `HY011` ordering for the cursor-shaping family,
character `StringLength` units and `BufferLength`/`StringLengthPtr` truncation
for the connection form, and each attribute's output width.

### 3. Forwarded attributes

`SQL_ATTR_NOSCAN`, `SQL_ATTR_USE_BOOKMARKS`, `SQL_ATTR_ASYNC_ENABLE`,
`SQL_ATTR_ENABLE_AUTO_IPD`, `SQL_ATTR_METADATA_ID`,
`SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR`, the parameter-array and
bookmark-pointer attributes, and any unknown identifier are forwarded. The
sidecar owns the reference-derived policy and reproduces the host's current
outcomes: `HYC00` for a valid but unsupported attribute or value, `HY024` for a
discrete-set value outside its set, and `HY092` for an unknown identifier. `SQL_ATTR_ASYNC_ENABLE` is forwarded like any other attribute; ODBC
asynchronous execution stays out of scope, so the sidecar rejects the on value.

The host does not pre-check a forwarded value. A sidecar rejection is mapped
from the reply.

### 4. No capability negotiation

The envelope stays protocol version 1 and the hello exchange is unchanged. The
host, the mock, and the three samples change in lockstep; a sidecar that does
not understand the new entry answers a protocol/empty-body error, which the host
maps to `HY000`.

### 5. Error mapping

| Reply | Host result |
|---|---|
| `success`, status success/unspecified | `SQL_SUCCESS` |
| status `SUCCESS_WITH_INFO` (`01S02`) | `SQL_SUCCESS_WITH_INFO` with the `01S02` diagnostic |
| status `NO_DATA` | `SQL_NO_DATA` |
| failure | `SQL_ERROR` with the reply's SQLSTATE and message |
| unexpected or malformed reply | `SQL_ERROR`/`HY000` |
| transport failure | `SQL_ERROR`/`08S01`, sidecar shut down (existing policy) |

### 6. Deadlines

A statement attribute request uses the statement's `SQL_ATTR_QUERY_TIMEOUT`
deadline (`None` when 0). The connection form will use the connection timeout
in the dependent task.

## Consequences

- Attribute set/get now serializes through the environment channel; the mock
  and the three sample backends each need a per-statement store and the policy
  table above.
- Behavior is preserved: the SDK and ABI suites stay green, and the sidecar
  policy must reproduce the current SQLSTATEs.
- Forwarding is observable: the mock's request report lists
  `request set_attribute`/`request get_attribute`, and an attribute fault mode
  proves the host maps a sidecar failure rather than pre-checking.
- `.claude/rules/odbc-behavior.md`, `docs/odbc-support.md`,
  `docs/conformance-matrix.md`, and the phase-5 attribute specs are updated to
  describe the split.
