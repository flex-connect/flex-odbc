# ADR 0038 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-22. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens, reviewed the draft ADR
against the Microsoft ODBC 3.5 reference, the repository at `8ccb0edb`, and
the phase-4 `sql-get-info.md` spec:

- reference — verified the 14 InfoType ids, names, formats, defaults,
  mutability, availability/SQLSTATEs, `SQLSetConnectAttr`/`SQLGetConnectAttr`
  semantics, and the SQL Server/TDS claims against the reference pages and the
  repo's ADR 0027/0028/0031/0036/0037 decisions;
- code-impact — verified every file, field number, literal, guard test, count,
  and claim about current host/mock/sample behavior against the code,
  including the `SidecarClient` trait, `DbmsCache`, `request_with_refresh`,
  and exhaustive `Response` literals;
- adversarial — attacked the round-trip premise, lazy-failure behavior,
  OAuth2 refresh retry, ADR 0031 conflict, stale-cache and malformed-delta
  paths, duplicate-id policy, response coverage, text caps, reset
  invalidation, statement-scoped invalidation, and mock privacy.

One counter-round: the architect answered every challenge, the same three
agents conceded or defended with new evidence, and the architect resolved every
challenge. The ADR carries the accepted amendments.

## Outcome

33 challenges: 33 resolved, 0 partial, 0 open.

The largest amendments: `SQL_ACCESSIBLE_PROCEDURES` (20) joins the bundle as a
mutable YesNo value (14 ids total); `SQL_COLLATION_SEQ` is immutable;
`SQL_ATTR_ACCESS_MODE` no longer clears `SQL_DATA_SOURCE_READ_ONLY`; the
`SQL_DATA_SOURCE_NAME` wording matches the existing `dbc.server_name()`
behavior; the baseline-coverage claim is corrected; the cursor-value rationale
cites ADR 0010 §8; `SQL_ATTR_RESET_CONNECTION` is marked ODBC 3.8 / DM-only and
optional and clears only after a successful reset reply; the not-in-bundle
classification is corrected; the `SidecarClient` trait returns a `Reply`
struct and the four affected files are in Slice 1; exhaustive literals are
"every exhaustive literal in the workspace"; connect is special-cased so a
failed connect never installs a bundle; `cached_dbms()`/`cache_dbms()` are
reimplemented or removed; `prepare`, `get_type_info`, and `enumerate` with a
DBC are in the carrying list; pre-connect `set_attribute` replies are ignored;
the first `28000` refresh reply's delta is applied inside the send closure;
new-id lazy failures fall back to the host default; duplicate ids are
malformed-as-absent; the text cap is per-InfoType (8192 for `SQL_KEYWORDS`,
128 for other Text ids); the round-trip benefit is stated as up to four round
trips today plus 10 new values; the ADR 0031 `SQL_KEYWORDS` conflict is
reconciled; the freshness bound is stated; malformed deltas clear the cached
entry; the override-table invariant includes any ids ADR 0031 adds; statement-
scoped requests are covered by invalidation; and the mock logs only InfoType
ids.

The code-impact reviewer's G9 count correction ("9 new ids") was based on the
pre-G1 13-id bundle; after adding `SQL_ACCESSIBLE_PROCEDURES` (20), the bundle
is 14 ids and the new-id count is 10.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | `SQL_ACCESSIBLE_PROCEDURES` (20) is misclassified as a capability/feature value and excluded; it is the user's execute privilege over `SQLProcedures` results, the parallel of `SQL_ACCESSIBLE_TABLES` (19). | resolved — added to the bundle as a mutable YesNo value; bundle is 14 ids. | Decision 2 table and semantics; counts throughout. |
| G2 | reference | `SQL_COLLATION_SEQ` (10004) is classified mutable and said to change with the database; the reference defines it as the server's default collation for the default character set. | resolved — classified immutable per connection and removed from the mutable-invalidation set. | Decision 2 table and semantics; Decision 4 mutable set. |
| G3 | reference | The `SQL_ATTR_ACCESS_MODE` invalidation and "access mode as a hint" wording contradict the reference: `SQL_DATA_SOURCE_READ_ONLY` is the data source's own status, not the connection access mode. | resolved — dropped the access-mode cache clear and hint wording; the sidecar sends a change if the value changes. | Decision 2 semantics; Decision 4 attribute-set invalidation. |
| G4 | reference | The ADR describes `SQL_DATA_SOURCE_NAME` as host-owned from the connection string, but the code returns `dbc.server_name()` (the `Server` keyword), not the DSN name the reference defines. | resolved — corrected the wording; the existing deviation is unchanged and recorded as a follow-up. | Context; Decision 2 not-in-bundle; Follow-ups. |
| G5 | reference | The claim that existing `SQLGetInfo` scenarios cover the bundle values is false; no capture covers the new ids. | resolved — corrected: existing scenarios cover only 17/18/46; the mock-sidecar wire tests are the oracle; return-only scenarios can be added later. | Decision 6 tests. |
| G6 | reference | The cursor-value rationale is inaccurate for `SQL_CURSOR_COMMIT_BEHAVIOR`/`ROLLBACK_BEHAVIOR`, which the reference defines as data-source behavior. | resolved — cite ADR 0010 §8 as the decision; note the data-source behavior but the host reports `SQL_CB_PRESERVE` and a backend cannot override it under this ADR. | Decision 2 not-in-bundle. |
| G7 | reference | `SQL_ATTR_RESET_CONNECTION` (116) is ODBC 3.8 and DM-only, outside the ODBC 3.5 conformance target, but the ADR treats it as a normal sidecar-accepted attribute. | resolved — marked ODBC 3.8 / DM-only and optional, outside the ODBC 3.5 target; clear only after a successful reset reply if the sidecar accepts raw id 116. | Decision 4 attribute-set invalidation; Follow-ups. |
| G8 | reference | The not-in-bundle list says `SQL_ACCESSIBLE_PROCEDURES`, `SQL_PROCEDURES`, `SQL_DESCRIBE_PARAMETER`, `SQL_MULT_RESULT_SETS`, `SQL_MULTIPLE_ACTIVE_TXN`, `SQL_NEED_LONG_DATA_LEN`, `SQL_ROW_UPDATES`, `SQL_POS_OPERATIONS`, `SQL_LOCK_TYPES`, and `SQL_CURSOR_SENSITIVITY` stay environment-scoped or host-owned; most are neither. | resolved — corrected: `SQL_ACCESSIBLE_PROCEDURES` is in the bundle; `SQL_MULT_RESULT_SETS` is environment-scoped; `SQL_ROW_UPDATES` is host-owned; the others return the reference default. | Decision 2 not-in-bundle. |
| G9 | code-impact | The "transport returns `connection_info` alongside the body" change requires changing the `SidecarClient` trait and every caller, but Slice 1 omits them. | resolved — the trait returns a `Reply { body, connection_info }` struct; `sdk/src/sidecar.rs`, `sdk/src/sidecar_test_support.rs`, `sdk/src/odbc/auth/oauth_flow.rs`, and `sdk/src/session.rs` are in Slice 1; `FakeSidecarClient` returns empty by default. | Decision 1 host plumbing; Decision 7 Slice 1. |
| G10 | code-impact | The exhaustive-literal list omits production server and handshake literals plus many test literals. | resolved — replaced with "every exhaustive literal in the workspace"; `crates/flex-odbc-server/src/service.rs` and `sdk/src/sidecar.rs` are named; `controller/mod.rs:413` is a `Request` literal. | Decision 6 server crate. |
| G11 | code-impact | A generic helper applying `connection_info` before `then` would install a bundle on a failed connect. | resolved — connect is special-cased: the initial bundle is applied inside `send_connect`'s callback after `operation_succeeded`; the helper applies after `then` returns `Ok`. | Decision 1 host plumbing; Decision 4 routing. |
| G12 | code-impact | `SQL_ATTR_RESET_CONNECTION` clearing is stated three conflicting ways. | resolved — one rule: clear all entries after a successful reset reply if the sidecar accepts raw id 116; on failure leave the cache unchanged. | Decision 4 attribute-set invalidation; Decision 7. |
| G13 | code-impact | `DbmsCache` public `cached_dbms()`/`cache_dbms()` are omitted from the accessor list. | resolved — reimplemented over the map (or removed if no callers); update the unit test and `docs/test-specs/phase-10/read-path-cost.md`. | Decision 3 cache; Decision 6 docs. |
| G14 | code-impact | The response list omits `prepare` and `enumerate` with a DBC, which use the same helpers. | resolved — added `prepare`, `get_type_info`, and `enumerate` with a DBC; every connection-scoped helper reply is covered. | Decision 4 which responses. |
| G15 | code-impact | Pre-connect `set_attribute` replies can install a bundle before connect; a later failed connect does not clear it. | resolved — gate application on the connection being connected; pre-connect `set_attribute` replies are ignored; a failed connect never installs a bundle. | Decision 1 host plumbing; Decision 4 routing. |
| G16 | code-impact | The `request_with_refresh` retry path is unclear about whether the first `28000` reply's `connection_info` is applied or dropped. | resolved — the first `28000` reply's delta is applied inside the send closure before refresh; the final reply's delta is applied too. | Decision 1 host plumbing; Decision 4 discarded responses. |
| G17 | code-impact | Lazy `get_info` for the new ids changes dispatch and failure mapping; `supports_connection_info` subsumes the 46/47 bits. | resolved — the new branch precedes `defined_format`; for the new ids a failure/malformed reply falls back to the host default, transport remains `08S01`; 17/18/46/47 keep existing mapping; a bundle-capable sidecar without the old bits receives `get_info` for 46/47. | Decision 3 precedence and lazy fallback. |
| G18 | code-impact | Duplicate-id last-wins differs from ADR 0028's duplicate-as-malformed policy. | resolved — aligned with ADR 0028: a duplicated id is malformed-as-absent. | Decision 3 validation; Decision 4 delta semantics. |
| G19 | code-impact | `SQL_DATA_SOURCE_NAME` "host-owned from the connection string" contradicts the current `dbc.server_name()` behavior. | resolved — corrected the wording; the existing deviation is unchanged. | Context; Decision 2 not-in-bundle. |
| G20 | code-impact | The 64 KiB text cap conflicts with the existing 128-byte advertisement cap. | resolved — per-InfoType cap: 8192 UTF-8 bytes for `SQL_KEYWORDS`, 128 for other Text ids; the constant is separate and `MAX_ADVERTISED_TEXT_BYTES` is unchanged. | Decision 3 validation. |
| G21 | adversarial | The round-trip benefit is overstated: only 4 of the 13 ids are forwarded today; the other 9 return host defaults, so the bundle replaces at most 4 round trips. | resolved — state the actual reduction (up to 4 round trips today) and justify the 10 new values on their own merits. | Context; Consequences. |
| G22 | adversarial | Lazy `get_info` for the new ids turns a previously successful reference default into `SQL_ERROR`/`HYC00` when an advertising sidecar omits an id or fails. | resolved — for the 10 new ids, a failure or malformed reply falls back to the host default; transport remains `08S01`; 17/18/46/47 keep existing mapping. | Decision 3 lazy fallback. |
| G23 | adversarial | The OAuth2 refresh retry discards the first `28000` response body and its `connection_info`; the delta is lost and the cache is not cleared. | resolved — apply `connection_info` inside the send closure for every response, including the first `28000` reply, before the retry policy discards the body. | Decision 1 host plumbing; Decision 4 discarded responses. |
| G24 | adversarial | ADR 0031 says `SQL_KEYWORDS` joins `INFO_OVERRIDE_NAMES` and the host-owned set; ADR 0038 says all bundle ids remain non-host-owned and `08003` before connect/after disconnect. | resolved — reconciled: if ADR 0031 lands, `SQL_KEYWORDS` remains in `INFO_OVERRIDE_NAMES` but is not host-owned; `08003` availability; bundle wins over hello. If ADR 0031 does not land, it is not in the override table. | Header Amends; Decision 2 overlaps; Decision 3 availability. |
| G25 | adversarial | Stale cache for externally changed mutable values: the sidecar can attach deltas only to connection-scoped responses, so external changes are not detected until then; "without polling" is false. | resolved — state the freshness bound; require the sidecar to re-check mutable values on each connection-scoped response; remove the "without polling" claim. | Decision 4 freshness bound; Decision 5 sidecar contract; Consequences. |
| G26 | adversarial | A malformed delta leaves a stale cached value because malformed-as-absent and missing-in-delta both retain the old value. | resolved — in a delta, a malformed entry clears the cached entry for that id; malformed-as-absent remains only for the initial bundle. | Decision 3 validation; Decision 4 delta semantics. |
| G27 | adversarial | Duplicate-id last-wins contradicts ADR 0028's duplicate-as-malformed policy for the same `GetInfoValue` shape. | resolved — aligned with ADR 0028: a duplicated id is malformed-as-absent. | Decision 3 validation; Decision 4 delta semantics. |
| G28 | adversarial | The response list omits `prepare`, `get_type_info`, and `enumerate` with a DBC. | resolved — included; every connection-scoped response may carry `connection_info`. | Decision 4 which responses. |
| G29 | adversarial | The 64 KiB text cap contradicts ADR 0031's 8192-byte cap for `SQL_KEYWORDS` and is inconsistent with the hello advertisement path. | resolved — per-InfoType cap: 8192 for `SQL_KEYWORDS`, 128 for other Text ids. | Decision 3 validation. |
| G30 | adversarial | The override-table invariant conflicts with ADR 0031: if ADR 0031 lands, `SQL_KEYWORDS` is already in `INFO_OVERRIDE_NAMES` and the host-owned set. | resolved — the invariant is the host-owned set plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME`, plus any ids ADR 0031 adds; if ADR 0031 lands, the `SQL_KEYWORDS` override applies but it is not host-owned. | Decision 3 precedence; Decision 2 overlaps. |
| G31 | adversarial | `SQL_ATTR_RESET_CONNECTION` invalidation is inconsistent: clear before the request and "successful reset"; a rejected reset still clears and causes lazy re-fetch. | resolved — clear all entries only after a successful reset reply; on failure leave the cache unchanged; mark the attribute ODBC 3.8 / DM-only and optional. | Decision 4 attribute-set invalidation; Follow-ups. |
| G32 | adversarial | The invalidation wording "connection-scoped request" is ambiguous for statement-scoped requests (`execute`, `exec_direct`, `fetch`, catalog) that carry `connection_id` and can change context. | resolved — invalidation applies to every request carrying the connection, including statement-scoped execute/fetch/catalog, not only the `request_with_connection*` helpers. | Decision 4 discarded responses. |
| G33 | adversarial | The mock-sidecar privacy rule does not require redacting `connection_info` switch values; a test fixture could leak a user name into the report file. | resolved — the mock logs only the InfoType id, never the value, for `connection_info` switches and deltas; a test asserts the report contains no user-name value. | Decision 3 privacy; Decision 6 mock and tests. |
