# 0028 — Advertise environment-scoped SQLGetInfo capability values in the hello handshake

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/odbc/info.rs`, `sdk/src/sidecar.rs`
- **Date:** 2026-12-20
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (per-environment
  serialization, deadlines, cancel), ADR 0007 (gRPC transport, governed
  requests, additive evolution), ADR 0010 (cursors; §8 cursor values), ADR 0017
  (reserved-field and stage-2 removal precedent), ADR 0019
  (`supports_enumeration` request/response bit pair precedent), ADR 0022 (the
  pending `HelloResponse.supports_raw_sql = 17` draft), ADR 0023 (the pending
  server SDK router and its `Capabilities`/hello mapping), ADR 0024 (the
  pending client seam and `SidecarCapabilities`), ADR 0026 (the pending
  type-info request and `HelloRequest.supports_type_info = 13` /
  `HelloResponse.supports_type_info = 18`), ADR 0027 (SQL_TXN_CAPABLE
  forwarding; `HelloResponse.supports_txn_capable = 19` and the environment-
  scope limit on hello), `docs/deferred/open.md`
  `DEF-2026-12-15-sidecar-hello-capability-advertisement-f`,
  `docs/deferred/archive/2026-12.md` (the entry's detail),
  `docs/compliance/agreed-findings.md` C4-2/H2 and F6,
  `docs/test-specs/phase-4/sql-get-info.md`,
  `docs/developer/sidecar-guide.md` §5–§6,
  `docs/developer/conformance-matrix.md`, `sdk/src/odbc/info.rs`,
  `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/env.rs`,
  `sdk/src/odbc/handles/channel.rs`, `sdk/src/odbc/ffi/connection.rs`,
  `sdk/src/odbc/descriptor/mod.rs`, `sdk/src/odbc/statement_text.rs`,
  `sdk/src/config.rs`, `proto/driver.proto`, `proto/connection.proto`,
  `crates/flex-odbc-proto/build.rs`, `crates/flex-odbc-proto/tests/wire.rs`,
  `crates/flex-odbc-server/src/tests.rs`, `test-harness/src/lib.rs`,
  `test-harness/src/bin/mock_sidecar/`, the three samples
- **Amends:** the phase-4 SQLGetInfo spec's precedence chain (for the 61
  advertisable capability InfoTypes a hello advertisement joins the chain
  between the per-driver ODBCINST override and the host built-in default), its
  "Capability defaults (this slice)" note that the values are host-designed
  only (the 61 advertisable ids become host defaults that a sidecar hello
  advertisement can override), its per-driver override scope/availability/
  validation wording (an absent, malformed, or ambiguous-alias override falls
  through to the advertisement before the built-in default; a value larger than
  `SQL_MAX_IDENTIFIER_LEN` (128) for the four `SQL_MAX_*_NAME_LEN` ids is
  malformed-as-absent), its "Fixture and replay impact" note and its
  "Conflicts / pending" note that the hello capability advertisement is
  deferred (no longer deferred: this ADR defines the contract, effective with
  Slice 1 (ADR 0028)). ADR 0027 decision 1's
  `HelloResponse.supports_txn_capable = 19` is **extended, not superseded**:
  this ADR exercises ADR 0027's delegated scope decision for environment-wide
  values, adds an environment-scoped advertisement beside the connection-
  scoped `get_info` gate, keeps `SQL_TXN_CAPABLE` (and every other
  connection-scoped data-source value) out of the hello advertisement, and
  adds no second independent gate for `SQL_TXN_CAPABLE`. The phase-4 spec
  revision is this task's Slice 0 fixture commit and lands before the ADR
  commit; its new contract sections are marked "effective with Slice 1
  (ADR 0028)". No accepted ADR decision is rewritten.
- **Wire impact:** additive. `HelloRequest.supports_get_info_advertisement = 15`
  (field 13 is claimed by the pending ADR 0026 draft, field 14 is
  `supports_certificate_auth`); `HelloResponse.supports_get_info_advertisement =
  20` and `repeated GetInfoValue get_info_values = 21` (field 17 is claimed by
  the pending ADR 0022 draft, 18 by the pending ADR 0026 draft, 19 by ADR
  0027); new `message GetInfoValue { uint32 info_type = 1; oneof value { string
  text = 2; uint64 number = 3; } }` in `proto/connection.proto` beside
  `GetInfoRequest`/`GetInfoResponse`. No new `Request.body` entry, no governed
  operation, no `build.rs` classification change, no `PROTOCOL_VERSION` bump.
  The host sets request field 15 unconditionally (an old sidecar ignores it)
  and sends no new request; when the response bit is absent or false the host
  keeps its built-in capability defaults.
- **Grill:** required — [notes](grill-notes/0028-hello-capability-advertisement-grill-notes.md)

## Context

`SQLGetInfo` "returns general information about the driver and data source
associated with a connection"
([SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17);
the phase-4 spec's
[Reference digest](https://github.com/flex-connect/flex-odbc/blob/main/docs/test-specs/phase-4/sql-get-info.md)
is the repository's verbatim extract). The reference page describes no
configuration-supplied or sidecar-supplied value mechanism; the host answers
most values itself without IPC (`sdk/src/odbc/info.rs:105-125`):

- `SQL_DBMS_NAME` (17) and `SQL_DBMS_VER` (18) are forwarded through the
  connection-scoped `get_info` request (`Request.get_info = 23` at
  `proto/driver.proto:40`; `GetInfoRequest`/`GetInfoResponse` at
  `proto/connection.proto:33-48`), cached per connection in `DbmsCache`.
- `SQL_TXN_CAPABLE` (46) is forwarded the same way when the sidecar advertised
  `HelloResponse.supports_txn_capable = 19` (ADR 0027; pending Slice 1 — today
  the field is absent from `proto/driver.proto` and InfoType 46 falls to the
  defined `SmallInt` default 0, `SQL_TC_NONE`), with a `SQL_TC_NONE` fallback.
- The cursor values (ADR 0010 §8) are host-local; some are derived from the
  sidecar's `supports_static_cursor`, `supports_bookmarks`, and
  `supports_set_pos` hello bits.
- Six host-owned identity/ABI values (`host_value`,
  `sdk/src/odbc/info.rs:437-456`: `SQL_MAX_CONCURRENT_ACTIVITIES`/
  `SQL_ACTIVE_STATEMENTS` 1, `SQL_DRIVER_NAME` 6, `SQL_DRIVER_VER` 7,
  `SQL_DRIVER_ODBC_VER` 77, `SQL_ODBC_VER` 10, `SQL_GETDATA_EXTENSIONS` 81) and
  the capability group (`capability_value`, `sdk/src/odbc/info.rs:515-649`)
  are answered from host tables.

The capability group is the host's ANSI-sidecar capability default: the 8
early arms of `capability_value` (`:519-530`) plus the 57 rows of the phase-4
spec's "Capability defaults (this slice)" table (65 InfoType ids in all). Power
BI DirectQuery needed the values to fold Group/Sort/AddColumns; the values are
host-designed, and the SQL Server capture is a checklist (the scenarios match
only the return code). The phase-4 spec's per-driver ODBCINST override
(`SqlGetInfo.<InfoTypeName>`) lets an operator replace any of those values on
the resolved driver key, host-locally, with no wire change.

The deferred entry
`DEF-2026-12-15-sidecar-hello-capability-advertisement-f` records the gap: the
per-driver override corrects a host-owned value, but a sidecar cannot advertise
the values it knows. flex-powerbi-connector section 3 asks the sidecar hello to
carry capability values behind the override and ahead of the host built-in
default. The expected shape is an additive `HelloRequest`/`HelloResponse`
advertisement with no `PROTOCOL_VERSION` bump, touching the proto, the mock,
the server crate, and every sample; the precedence is ODBCINST override >
hello advertisement > host built-in default > connector-side override. The
implementation is a separate follow-up slice.

The handshake today: `run_handshake` (`sdk/src/sidecar.rs:773-819`) sends
`HelloRequest` with every existing request bit true (`:781-795`) and installs
`SidecarCapabilities::from(&hello)` (`:800`, `From<&HelloResponse>` at
`:146-164`) on the `Sidecar`; it is called by `SQLAllocHandle(SQL_HANDLE_ENV)`
establish (`sdk/src/odbc/handles/env.rs:260`) and on reopen (`:443`). The
environment already carries per-environment configuration: `info_overrides`
(`sdk/src/odbc/handles/env.rs:73-92`), installed from `DriverConfig` before
transport establishment (`:185`), consulted by `get_info` before `host_value`
(`sdk/src/odbc/info.rs:118-121`).

ADR 0027 decision 1 establishes the boundary this ADR must honor:

- `hello` is environment-scoped and precedes connect; the existing hello
  fields are sidecar implementation capabilities, not data-source values.
- `SQL_TXN_CAPABLE` is connection-scoped (the reference describes the driver
  or data source "associated with a connection"; SQLGetInfo takes a connection
  handle) and must not ride `hello`; the same objection applies to any
  data-source value (for example DBMS name/version).
- The environment-scoped advertisement is limited to driver/implementation
  values the host would otherwise default, and this ADR owns the scope
  decision for every other value.
- This ADR extends ADR 0027 decision 1 instead of duplicating it: it reuses
  `supports_txn_capable` or explicitly supersedes it, and adds no second
  independent gate for `SQL_TXN_CAPABLE`.

ADR 0027 rejected a general `supports_get_info_values` bit **for its own
slice**: a general bit that gated a `get_info` request would obligate an old
sidecar to answer future InfoTypes. This ADR uses a distinct name
(`supports_get_info_advertisement`) for the environment-scoped advertisement,
where the sidecar sends the values proactively in its own hello reply and an
old sidecar omits the fields; it does not gate any `get_info` request.

**Scope of the 61 advertisable ids.** They are the rows of the host's
capability-default table, the values the host answers itself today from a fixed
table. The reference attributes many of them to the data source (for example
`SQL_CONVERT_*` "supported by the data source", the `SQL_*_FUNCTIONS` masks
"driver and associated data source", `SQL_CATALOG_TERM` "the data source
vendor's name", `SQL_MAX_*_NAME_LEN` "in the data source", `SQL_GROUP_BY`), and
one environment can open connections to different data sources (ADR 0001). The
advertisement is environment-scoped, so the contract is not that these values
are driver-only; it is that a sidecar advertises an id only when its value
holds for every connection the environment will serve. A single-backend
sidecar (the common case: the CSV samples, H2, one SQL Server DSN) can state
its implementation's capability defaults; a sidecar whose connections vary
across data sources omits the ids whose value varies (the host built-in
default then applies). A connection-scoped advertisement for values that vary
per connection or data source is a later ADR (see Alternatives). Values that
are data-source or connection properties, host ABI identity, host-enforced
limits, or conformance claims stay out (decision 3).

## Decision

### 1. Wire shape: one request bit, one response bit, one repeated typed-value field

Add to `proto/driver.proto` (field numbers are next free; no field is reused):

```proto
message HelloRequest {
    // ... fields 1-12, 14 ...
    bool supports_get_info_advertisement = 15; // the host reads HelloResponse.get_info_values
}

message HelloResponse {
    // ... fields 1-11, 13-16 ...
    bool supports_get_info_advertisement = 20; // the sidecar populates get_info_values
    repeated GetInfoValue get_info_values = 21; // environment-scoped SQLGetInfo values
}
```

Add to `proto/connection.proto` beside `GetInfoRequest`/`GetInfoResponse`
(`:33-48`); `driver.proto` already imports `connection.proto` (`:7`):

```proto
// One environment-scoped SQLGetInfo capability value advertised in hello
// (ADR 0028). `info_type` is the numeric ODBC InfoType; the oneof presence
// distinguishes an advertised 0 or empty string from an absent entry.
message GetInfoValue {
    uint32 info_type = 1;
    oneof value {
        string text = 2;
        uint64 number = 3;
    }
}
```

- **Field numbers.** `HelloRequest` 15: 13 is claimed by the pending ADR 0026
  draft (`supports_type_info`), 14 is `supports_certificate_auth`.
  `HelloResponse` 20 and 21: 17 is claimed by the pending ADR 0022 draft
  (`supports_raw_sql`), 18 by the pending ADR 0026 draft
  (`supports_type_info`), 19 by ADR 0027 (`supports_txn_capable`). If a pending
  draft is rejected its field stays unused.
- **Naming.** `supports_get_info_advertisement` is distinct from the
  `supports_get_info_values` name ADR 0027 rejected for a `get_info` request
  gate; the request bit says the host reads `get_info_values` and the response
  bit says the sidecar populates it.
- **Message placement.** `GetInfoValue` is in `proto/connection.proto` beside
  the other get_info messages; the hello reply in `driver.proto` references
  it. `hello` stays exempt in `crates/flex-odbc-proto/build.rs` (`EXEMPT` at
  `:31-43`; `GOVERNED` at `:4-28`): no new `Request.body` entry, no governed
  operation, no `authorization.rs` or `ServerConfig` change.
- **Numeric key, typed value.** `info_type` is the numeric ODBC InfoType id,
  the same key `get_info` uses. Aliases share an id (for example
  `SQL_ACTIVE_STATEMENTS`/`SQL_MAX_CONCURRENT_ACTIVITIES` = 1,
  `SQL_QUALIFIER_LOCATION`/`SQL_CATALOG_LOCATION` = 114), and the wire carries
  no name strings: names are case-insensitive in ODBCINST and are not a wire
  vocabulary today.
- **`oneof value` presence is required.** `text: ""` and `number: 0` are valid
  advertised values (`SQL_GROUP_BY = 0` is `SQL_GB_NOT_SUPPORTED`; a
  `SQL_CONVERT_*` mask can be 0); proto3's default-value omission would
  otherwise make 0 or empty indistinguishable from an absent value. A
  `GetInfoValue` with no `value` arm is malformed. `uint64 number` covers every
  unsigned ODBC numeric width (`SQLUSMALLINT` 0–65535, `SQLUINTEGER`
  0–4294967295, `SQLULEN`); a negative number is not representable.
  `GetInfoResponse.number` (int64) is the connection-scoped reply and is
  unchanged.
- **Handshake rules.**
  - The host sets `HelloRequest.supports_get_info_advertisement = true`
    unconditionally, like every other `HelloRequest` bit
    (`sdk/src/sidecar.rs:781-795`). The request bit says the host reads
    `get_info_values`.
  - A sidecar populates `HelloResponse.get_info_values` only when the host's
    request bit is true. An old host omits field 15 and reads nothing; a
    sidecar talking to an old host omits field 21 and leaves the response bit
    false.
  - The sidecar sets `HelloResponse.supports_get_info_advertisement = true`
    when it implements this advertisement, including when the list is empty
    ("I advertise, with no overrides; use the host defaults"). The host reads
    `get_info_values` only when the response bit is true; a false or absent
    bit ignores the list in full, even if non-empty.
  - No `PROTOCOL_VERSION` bump; additive fields only. Absent or false is the
    absence semantics: an old sidecar omits fields 20–21 and the host uses its
    built-in defaults; an old host ignores fields 20–21 and never sets field
    15.
  - Why a request/response pair rather than a response-only bit like
    `supports_wide_decimal` (16) or `supports_txn_capable` (19): the
    advertisement is a new request/response data payload, not a yes/no gate on
    an existing request. The request bit lets a sidecar omit a potentially long
    list for an old host that would discard it; the response bit gates the list
    and distinguishes "no advertisement" from "advertised, no overrides". The
    pair mirrors ADR 0019 (`supports_enumeration` 12/15) and ADR 0026
    (`supports_type_info` 13/18).

### 2. Precedence: ODBCINST override > hello advertisement > host built-in default > connector-side override

For the 61 advertisable InfoTypes (decision 3), highest first:

1. **Per-driver ODBCINST `SqlGetInfo.<InfoTypeName>` override.** Existing
   registry spelling, case-insensitivity, empty-as-absent, malformed-as-absent,
   alias rules, and payload formats apply unchanged. An absent, malformed, or
   ambiguous override is not applied and falls through to the advertisement,
   then the built-in default. Ambiguous keeps the existing spec rule: the
   spellings that resolve to one InfoType are parsed together, and if any
   spelling is malformed or their values disagree (for example
   `SqlGetInfo.SQL_CATALOG_TERM` and `SqlGetInfo.SQL_QUALIFIER_TERM` with
   different values), the whole override is not applied.
2. **Hello advertisement.** A valid `GetInfoValue` entry for that `info_type`
   in the environment's hello reply (validated per decision 4).
3. **Host built-in default.** The `capability_value` answer (the phase-4
   spec's capability defaults table).
4. **Connector-side `SQLGetInfo` override.** Last resort, implemented in
   flex-powerbi-connector outside this repository; the host never sees it;
   unchanged.

- The hello advertisement sits exactly where the deferred entry asks: behind
  the per-driver `SqlGetInfo.<InfoTypeName>` override and ahead of the host
  built-in default.
- The override table (`INFO_OVERRIDE_NAMES`, `sdk/src/odbc/info.rs:276-371`;
  76 spellings / 71 distinct ids today, 77 / 72 after ADR 0027 Slice 1) is
  unchanged: the 61 advertisable ids are all already override names, and no
  name joins or leaves the table. `is_host_owned` (`:432`) is unchanged: all 61
  are host-owned, and the host still answers them without IPC.
- **`SQL_TXN_CAPABLE` (46) is not advertisable** and its chain is unchanged
  from ADR 0027 decision 2: override > sidecar `get_info` when
  `supports_txn_capable` > `SQL_TC_NONE` fallback > connector-side. This ADR
  adds no second gate for it and keeps `supports_txn_capable = 19` as decided.
- Non-advertisable InfoTypes are unchanged: the four excluded capability ids
  (decision 3), the host identity/ABI values, the cursor values, the forwarded
  `SQL_DBMS_NAME`/`SQL_DBMS_VER`, `SQL_TXN_CAPABLE`, `SQL_DEFAULT_TXN_ISOLATION`
  (26), `SQL_TXN_ISOLATION_OPTION` (72), the DM-owned handle values, every
  other ODBC 3.5-defined InfoType, and the `HY096`/`HYC00` ranges. A hello
  entry for one of them is ignored (decision 4).

### 3. Advertisable set: 61 environment-scoped capability ids

**Advertisable** means: an entry for the id is accepted in the hello
advertisement and can override the host built-in default. The set is the 65
InfoType ids `capability_value` answers (`sdk/src/odbc/info.rs:515-649`) minus
four host-enforced or conformance ids:

- The 7 early capability arms other than `SQL_MAX_STATEMENT_LEN`:
  `SQL_AGGREGATE_FUNCTIONS`, `SQL_CORRELATION_NAME`, `SQL_IDENTIFIER_CASE`,
  `SQL_QUOTED_IDENTIFIER_CASE`, `SQL_MULT_RESULT_SETS`,
  `SQL_SEARCH_PATTERN_ESCAPE`, `SQL_SQL92_PREDICATES`.
- The 54 rows of the spec's capability defaults table other than
  `SQL_MAX_IDENTIFIER_LEN`, `SQL_SQL_CONFORMANCE`, and
  `SQL_ODBC_INTERFACE_CONFORMANCE`: `SQL_GROUP_BY`,
  `SQL_MAX_COLUMNS_IN_GROUP_BY`, `SQL_MAX_COLUMNS_IN_ORDER_BY`,
  `SQL_MAX_COLUMNS_IN_SELECT`, `SQL_OJ_CAPABILITIES`, `SQL_COLUMN_ALIAS`,
  `SQL_IDENTIFIER_QUOTE_CHAR`, `SQL_SQL92_RELATIONAL_JOIN_OPERATORS`,
  `SQL_SQL92_VALUE_EXPRESSIONS`, `SQL_CONVERT_FUNCTIONS`, the 25
  `SQL_CONVERT_*` ids (`BIGINT`, `BINARY`, `BIT`, `CHAR`, `DATE`, `DECIMAL`,
  `DOUBLE`, `FLOAT`, `INTEGER`, `LONGVARCHAR`, `NUMERIC`, `REAL`, `SMALLINT`,
  `TIME`, `TIMESTAMP`, `TINYINT`, `VARBINARY`, `VARCHAR`, `LONGVARBINARY`,
  `WCHAR`, `INTERVAL_DAY_TIME`, `INTERVAL_YEAR_MONTH`, `WLONGVARCHAR`,
  `WVARCHAR`, `GUID`), `SQL_STRING_FUNCTIONS`, `SQL_NUMERIC_FUNCTIONS`,
  `SQL_TIMEDATE_FUNCTIONS`, `SQL_SYSTEM_FUNCTIONS`,
  `SQL_TIMEDATE_ADD_INTERVALS`, `SQL_TIMEDATE_DIFF_INTERVALS`,
  `SQL_ORDER_BY_COLUMNS_IN_SELECT`, `SQL_CATALOG_NAME`,
  `SQL_CATALOG_NAME_SEPARATOR`, `SQL_CATALOG_LOCATION`, `SQL_CATALOG_USAGE`,
  `SQL_SCHEMA_USAGE`, `SQL_MAX_CATALOG_NAME_LEN`,
  `SQL_MAX_SCHEMA_NAME_LEN`, `SQL_MAX_TABLE_NAME_LEN`,
  `SQL_MAX_COLUMN_NAME_LEN`, `SQL_CATALOG_TERM`, `SQL_SCHEMA_TERM`,
  `SQL_TABLE_TERM`.

The four excluded capability ids, and everything else outside the set, is
**not advertisable**; a hello entry for one is ignored:

- **Host-enforced limits.** `SQL_MAX_IDENTIFIER_LEN` (10005): the host
  declares and enforces `descriptor::MAX_IDENTIFIER_LEN = 128`
  (`sdk/src/odbc/descriptor/mod.rs:64-67`; `SQLSetDescField` `SQL_DESC_NAME`
  returns `22001` past it, `:1045-1063`). `SQL_MAX_STATEMENT_LEN` (105): the
  host enforces its own statement-text cap (`MAX_STATEMENT_UNITS`,
  `sdk/src/odbc/statement_text.rs:19`). A sidecar-advertised value would
  contradict the host's enforcement. The four `SQL_MAX_*_NAME_LEN` rows stay
  advertisable, bounded by `descriptor::MAX_IDENTIFIER_LEN` (decision 4), so
  they cannot exceed the fixed `SQL_MAX_IDENTIFIER_LEN = 128`.
- **Conformance claims.** `SQL_SQL_CONFORMANCE` (118): the SQL-92 Entry claim
  and the transaction policy are the H2 ADR's (ADR 0027 decision 3).
  `SQL_ODBC_INTERFACE_CONFORMANCE` (152): the host's ODBC 3.5 interface
  conformance, a host ABI property.
- **Driver identity:** `SQL_DRIVER_NAME` (6), `SQL_DRIVER_VER` (7),
  `SQL_DRIVER_ODBC_VER` (77).
- **Driver-Manager-only value:** `SQL_ODBC_VER` (10), which the reference
  implements only in the Driver Manager and the host answers at the
  inapplicable empty default.
- **Host ABI properties:** `SQL_MAX_CONCURRENT_ACTIVITIES`/
  `SQL_ACTIVE_STATEMENTS` (1; roadmap D17 one activity),
  `SQL_GETDATA_EXTENSIONS` (81; the host's `SQLGetData`).
- **Cursor values** (ADR 0010 §8; all non-advertisable):
  - bit-derived from `supports_static_cursor`/`supports_bookmarks`/
    `supports_set_pos`: `SQL_SCROLL_OPTIONS`, `SQL_SCROLL_CONCURRENCY`,
    `SQL_FETCH_DIRECTION`, `SQL_STATIC_CURSOR_ATTRIBUTES1`,
    `SQL_STATIC_CURSOR_ATTRIBUTES2`;
  - fixed host constants in `cursor_value` (`sdk/src/odbc/info.rs:200-220`):
    `SQL_STATIC_SENSITIVITY`, `SQL_ROW_UPDATES`, the four keyset/dynamic
    cursor-attribute InfoTypes (`SQL_KEYSET_CURSOR_ATTRIBUTES1/2`,
    `SQL_DYNAMIC_CURSOR_ATTRIBUTES1/2`), `SQL_CURSOR_COMMIT_BEHAVIOR`,
    `SQL_CURSOR_ROLLBACK_BEHAVIOR`;
  - `SQL_BOOKMARK_PERSISTENCE` (82), answered at the defined `Integer(0)`
    default (`info.rs:118-121`).
  Together that is the four cursor-attribute families (eight InfoTypes) plus
  the other cursor values.
- **Connection-scoped/data-source values:** `SQL_DBMS_NAME` (17),
  `SQL_DBMS_VER` (18), `SQL_TXN_CAPABLE` (46; ADR 0027),
  `SQL_DEFAULT_TXN_ISOLATION` (26), `SQL_TXN_ISOLATION_OPTION` (72) (H2-owned;
  ADR 0027 decisions 2–3).
- **Everything else:** DM-owned handle values (`SQL_DRIVER_HDBC`, etc.),
  every other ODBC 3.5-defined InfoType (stays at the reference inapplicable
  default), and the `HY096`/`HYC00` ranges.

**Widening.** The advertisable set can widen in a later ADR without a wire
change (the wire carries numeric ids and the host validates against its own
set); it does not narrow without a new ADR. Slice 1 is limited to the
capability-default table. The named widening candidates are the
driver/implementation SQL-feature InfoTypes the host currently answers at the
inapplicable default and a sidecar can state environment-wide:
`SQL_PROCEDURES` (21), `SQL_CONCAT_NULL_BEHAVIOR` (22), `SQL_SUBQUERIES` (95),
`SQL_UNION` (96), `SQL_BATCH_SUPPORT` (121), `SQL_ASYNC_MODE` (10021), and
`SQL_DESCRIBE_PARAMETER` (10002). A widening ADR extends the host's
advertisable-set predicate and the sidecar contract; the wire does not change.

**Sidecar contract.** A sidecar that populates `get_info_values` follows the
same contract as the other hello bits:

- Advertise a value only when it is the sidecar implementation's
  environment-wide truth: it holds for every connection the sidecar will serve
  under this environment. Do not advertise a value that varies per connection
  or per data source (for example `SQL_IDENTIFIER_CASE` when it depends on the
  connected backend's collation, or a `SQL_CONVERT_*` mask that differs by
  server version); omit it and the host built-in default applies.
- Advertise only ids the sidecar knows; omit ids it wants the host default
  for. Omission is not an error and falls through to the host built-in
  default.
- Semantic correctness (enumerated values, bitmask bits, text semantics) is
  owned by the sidecar, the same rule as the ODBCINST override: the host does
  not validate numeric values against the InfoType's enumerated value set (for
  example `SQL_GROUP_BY` accepts any `SQLUSMALLINT` in range). The host
  validates wire well-formedness, widths, and the advertisable set only
  (decision 4).
- Where the reference states an implication from the host's fixed
  `SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY` / `SQL_ODBC_INTERFACE_CONFORMANCE =
  SQL_OIC_CORE` claims to a capability value (for example an SQL-92 Entry
  driver returns `SQL_IC_SENSITIVE` for `SQL_QUOTED_IDENTIFIER_CASE`), a
  sidecar is expected to advertise a value consistent with the claim; the host
  does not validate this (semantic correctness is the sidecar's). The existing
  tension between the Entry claim and the host's own defaults (for example
  `SQL_GROUP_BY = SQL_GB_NO_RELATION`) is the H2 ADR's (ADR 0027 decision 3)
  and is not changed here.
- Advertised text is UTF-8 (proto `string`). The sidecar sends typed values
  (`text` or `number`), not the ODBCINST override's string payload; the
  override's Y/N and ASCII-decimal text grammar does not apply to the wire
  advertisement (only the Y/N exact-`"Y"`/`"N"` value check and the text-length
  cap apply, decision 4). ANSI/UTF-16 conversion at the
  `SQLGetInfo`/`SQLGetInfoW` boundary is unchanged.

### 4. Validation and fallback: malformed-as-absent, per entry, bounded

The host validates `HelloResponse.get_info_values` once when the handshake's
channel is installed (decision 5), when
`HelloResponse.supports_get_info_advertisement` is true. An entry is accepted
only when all of the following hold:

- `info_type` is in the 61-id advertisable set (decision 3);
- `value` is present (oneof set);
- the variant matches the InfoType's `defined_format`: `Text` for a `Text`
  format (Y/N char and other char), `Number` for `SmallInt`, `Integer`, and
  `Size`;
- for a Y/N InfoType (`SQL_COLUMN_ALIAS`, `SQL_CATALOG_NAME`,
  `SQL_ORDER_BY_COLUMNS_IN_SELECT`, `SQL_MULT_RESULT_SETS`), the text is
  exactly `"Y"` or `"N"` (uppercase); any other text is malformed;
- for any `Text` InfoType, the text is at most 128 UTF-8 bytes; a longer text
  is malformed;
- the number fits the InfoType's C width: `SmallInt` ≤ 65535, `Integer` ≤
  4294967295, `Size` any `uint64` (no advertisable id is `Size` today; the
  width check is defined for completeness);
- for the four `SQL_MAX_*_NAME_LEN` ids (`SQL_MAX_CATALOG_NAME_LEN` 34,
  `SQL_MAX_SCHEMA_NAME_LEN` 32, `SQL_MAX_TABLE_NAME_LEN` 35,
  `SQL_MAX_COLUMN_NAME_LEN` 30), the number is ≤
  `descriptor::MAX_IDENTIFIER_LEN` (128); a larger number is malformed
  (consistent with the fixed `SQL_MAX_IDENTIFIER_LEN = 128`);
- no other entry in the list has the same `info_type`: a duplicated id makes
  that id malformed-as-absent, so the result does not depend on list order.

**Bounded.** The host scans the decoded list once and keeps a map keyed by the
61 advertisable ids (at most 61 accepted entries); non-advertisable entries
are not stored, and an id seen twice is marked malformed and removed. The list
itself is bounded by the existing 64 MiB `MAX_MESSAGE_SIZE` envelope check; the
61-entry map and the 128-byte text cap bound what the environment retains.

**Malformed-as-absent.** An entry that fails validation is ignored for that
id: it posts no SQLSTATE and no diagnostic record, it does not fail
`SQLAllocHandle(SQL_HANDLE_ENV)`, it does not shut the sidecar down, and it
leaves the remaining valid entries in effect. The id falls through to the host
built-in default (the override above it still wins if present). This mirrors
the ODBCINST override's malformed-as-absent rule.

- A non-advertisable, unknown, undefined, or inapplicable `info_type`, a
  DM-owned id, or an id in the `HY096`/`HYC00` ranges is ignored: the id is
  outside the advertisable set, and `SQLGetInfo` behavior for it is unchanged.
- A whole-list gate: `supports_get_info_advertisement` false or absent ignores
  `get_info_values` in full (decision 1). The response bit is the gate, like
  every other hello bit.
- The host trusts well-formed advertised values as it trusts the sidecar's
  other capability bits (the sidecar contract in decision 3); it does not
  validate enumerated sets.
- `supports_txn_capable` and the `get_info` InfoType 46 path are unchanged
  (ADR 0027 decision 2); an entry with `info_type = 46` is non-advertisable
  and ignored.

### 5. Availability, lifetime, and host state

- **Install.** The advertisement is read from the `HelloResponse` of the
  handshake (`sdk/src/sidecar.rs:773-819`), validated once (decision 4), and
  stored on the `Environment` beside the override map
  (`Environment.info_overrides`, `sdk/src/odbc/handles/env.rs:73-92`), as an
  environment-scoped `info_type -> InfoValue` map. It is installed when the
  channel is installed, not at `run_handshake` success:
  - establish: `install_sidecar` (`env.rs:291`), called from
    `finish_establish` (`:262`) after `run_handshake` succeeds; a failed
    establish (`08001`, `HY000`) shuts the sidecar down and installs nothing;
  - reopen: the reopen path's `Ok` arm after `finish_reopen` returns `Some`
    (`env.rs:448-458`); a failed `restore_connections` (`:443-446`, `:460-463`)
    shuts the new sidecar down and installs no channel, so the previous map
    stays.
  The map is known before `SQLConnect`, like the override map.
- **Replace and keep.** It is replaced when a reopened channel is installed
  (above) and kept across an idle close/reopen: it is environment
  configuration, like the override map, not per-session state. The idle close
  shuts the `Sidecar` down and moves the channel to `IdleClosed`
  (`sdk/src/odbc/handles/channel.rs:429-447`), while `Environment::capabilities()`
  returns the default when idle-closed (`env.rs:335-340`); the advertisement
  must not live on the `Sidecar` session, or a host-owned `SQLGetInfo` on a
  never-connected DBC (`sdk/src/odbc/ffi/connection.rs:518-526`) would flip to
  the host default after an idle timeout and back after reopen. The sidecar
  implementation does not change while the environment lives, so the last
  successful handshake's map stays valid; a new sidecar binary is picked up by
  the next reopen's handshake.
- **Absent advertisement.** A host-only environment (configuration discovery
  failed, `IM002`/`IM001`) has no handshake and no advertisement and answers
  the host built-in defaults (unchanged). An environment whose configuration
  loaded but whose establishment failed (`08001` or `HY000`) stores the
  failure (`env.rs:242-246`, `:265-277`), stays host-only, and reports that
  stored failure on every connect precheck (`sdk/src/odbc/connect.rs:87-96`);
  it has no advertisement and no later handshake — a new
  `SQLAllocHandle(SQL_HANDLE_ENV)` is required.
- **Availability and ABI unchanged.** All 61 are host-owned (`is_host_owned`):
  they answer on an allocated-but-never-connected DBC from the advertisement
  installed at ENV allocation, are `08003` after a later disconnect, and a
  stale or unknown handle is `SQL_INVALID_HANDLE`. That pre-connect answer is
  the host-owned availability rule (`sdk/src/odbc/ffi/connection.rs:518-526`),
  an existing documented host deviation from the reference's `08003` row
  (which exempts only `SQL_ODBC_VER`); the advertisement leaves the host's
  availability rule unchanged and never relaxes the connection rule, the
  C-width/`HY090`/truncation rules, or the `HY096`/`HYC00` range rules.
  `SQLGetInfoW` shares the path: the same value is written as UTF-16LE with
  byte-counted `BufferLength`/`StringLengthPtr` for character output and at
  the InfoType's ANSI width for numeric output.
- **Per-call precedence, no new cache.** Precedence is evaluated per call:
  override (read at ENV allocation) -> advertisement (installed when the
  channel is installed) -> built-in default. No per-connection cache is added
  for advertised values (they are environment-scoped constants); `DbmsCache`
  for forwarded values and ADR 0027's per-connection `SQL_TXN_CAPABLE` cache
  are unchanged.
- **Host implementation shape (Slice 1).** `SidecarCapabilities`
  (`sdk/src/sidecar.rs:105-121`, `From<&HelloResponse>` at `:146-164`) gains
  the boolean `supports_get_info_advertisement` (it stays `Clone`, no map).
  The handshake records the response bit and the raw `get_info_values` list on
  the `Sidecar`; the `Environment` validates the list through a helper in
  `sdk/src/odbc/info.rs` (where `defined_format` and the advertisable set
  live) and installs the resulting map when the channel is installed (above).
  `get_info` (`sdk/src/odbc/info.rs:105-125`) becomes
  `env.info_override(info_type)` `.or_else(|| env.advertised_info(info_type))`
  `.or_else(|| host_value(...))` `.unwrap_or_else(||
  format.default_value())`. `sdk/src/config.rs` and `INFO_OVERRIDE_NAMES` are
  unchanged.

### 6. Relationship to ADR 0027

- ADR 0027 decision 1's `HelloResponse.supports_txn_capable = 19` and the
  connection-scoped `get_info` InfoType 46 path are kept as decided; this ADR
  adds the environment-scoped advertisement beside them and adds no second
  independent gate for `SQL_TXN_CAPABLE`.
- `SQL_TXN_CAPABLE` (46), `SQL_DEFAULT_TXN_ISOLATION` (26), and
  `SQL_TXN_ISOLATION_OPTION` (72) are not advertisable; a hello entry for them
  is ignored. The H2 transaction-policy ADR (C4-2) still owns the
  `SQL_SQL_CONFORMANCE` claim, InfoTypes 26/72, and the final transaction
  capability shape.
- ADR 0027's relationship paragraph asked this ADR to reuse or explicitly
  supersede `supports_txn_capable` and not to add a second gate; this ADR
  reuses it and adds none. ADR 0027 limited the environment-scoped
  advertisement to driver/implementation values and delegated the scope
  decision for every other value to this ADR; this ADR exercises that
  delegation for environment-wide values (values that hold for every
  connection under the environment) and keeps connection-scoped data-source
  values out. ADR 0027's rejection of "a general
  `supports_get_info_values` bit" applied to a `get_info` request gate; this
  ADR's differently named `supports_get_info_advertisement` bit pair gates the
  hello reply payload only.
- If the pending ADR 0023 server router or ADR 0024 client seam lands first,
  the new fields extend their capability surface; whichever lands second
  reconciles the current `HelloResponse` bits plus
  `supports_get_info_advertisement` and `get_info_values` (per ADR 0027 G23).

### 7. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Hello (`mod.rs:3638-3692`, exhaustive literal at `:3661`) reads
    `HelloRequest.supports_get_info_advertisement`; it sets
    `supports_get_info_advertisement` and populates `get_info_values` only
    when the request bit is true. The response bit comes from a helper in
    `handlers/info.rs` beside `wide_decimal_advertised` (`:49`) and
    `enumeration_advertised` (`:55`): advertised by default with an empty
    `get_info_values` list, so every existing test keeps the host defaults;
    withheld by `MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES=1` (response bit false,
    list empty) so the no-advertisement path stays testable.
  - One comma-separated list variable,
    `MOCK_SIDECAR_GET_INFO_VALUES=<InfoTypeName>=<payload>[,<InfoTypeName>=<payload>...]`
    (for example `MOCK_SIDECAR_GET_INFO_VALUES=SQL_GROUP_BY=1,SQL_CATALOG_TERM=db`).
    The mock has its own `const` table of the 61 advertisable names (canonical
    ODBC 3.x names, no aliases), ids, and formats in `handlers/info.rs`; it
    does not import the host's `info` module (the mock binary's only
    `flex_odbc` import is a test at `mod.rs:5862`) and needs no host
    visibility change. An unknown name, or a numeric payload that does not
    parse as ASCII decimal per the ODBCINST override grammar, is a fixture
    error: the mock prints a stderr message and exits non-zero at startup. An
    empty payload for a `Text` InfoType emits `text: ""` (the oneof-presence
    case); a text payload must not contain a comma. For a Y/N InfoType any
    payload is emitted as the text (including a lowercase value, so the
    host's malformed-as-absent path is reachable through this switch too).
  - `MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED=<case>` appends one malformed
    entry to the list: `unknown` (an undefined id such as 180),
    `non-advertisable` (`SQL_SQL_CONFORMANCE` 118; ignored, host default 1
    applies), `txn-capable` (`SQL_TXN_CAPABLE` 46; ignored, ADR 0027 behavior
    unchanged), `driver-name` (`SQL_DRIVER_NAME` 6; ignored, host identity
    applies), `wrong-variant` (a number for a text InfoType or text for a
    numeric one), `out-of-width` (65536 for a `SmallInt`), `missing-value` (a
    `GetInfoValue` with no oneof arm), `duplicate` (two entries for the same
    id), `bad-yes-no` (`"y"` for a Y/N InfoType), `long-text` (129 bytes of
    text), or `name-len-over-128` (129 for `SQL_MAX_TABLE_NAME_LEN`).
  - The three fixed variable names (`MOCK_SIDECAR_GET_INFO_VALUES`,
    `MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES`,
    `MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED`) join the removal list in
    `SidecarConfig::with_config` (`test-harness/src/lib.rs:150-189`); no
    `flex-odbc-test-support` change is needed.
  - The `get_info` dispatch (`mod.rs:4081-4095`) and `request_name`
    (`mod.rs:1841`) are unchanged: advertised capability values never cross
    the wire as a `get_info` request.
- **Server crate.** `hello` is exempt and ungoverned; there is no
  classification, authorization, generated-operation, or `ServerConfig`
  change. The hello handler returns the `HelloResponse`, so advertising is its
  choice. The exhaustive `HelloResponse` literal in
  `crates/flex-odbc-server/src/tests.rs:169` gains
  `supports_get_info_advertisement: false` and `get_info_values: Vec::new()`.
  The pending ADR 0023 `Capabilities` struct and hello mapping gain the fields
  if ADR 0023 lands first.
- **Samples.** The Rust sample (in the function PR, per the sample follow-up
  split) adds `supports_get_info_advertisement: false` and `get_info_values:
  Vec::new()` to its `HelloResponse` literal
  (`samples/rust-sample/src/view/response_factory.rs:218`); its `get_info`
  handler is unchanged. The C# and Java samples regenerate the proto bindings;
  the new fields default false/empty (`ResponseFactory.cs:178` and
  `ResponseFactory.java:144` may set them explicitly for clarity), and their
  `GetInfo` handlers are unchanged. A sample advertises the mechanism and
  values only in a later slice (Slice 2) once its backend's capabilities are
  verified.
- **Tests.**
  - Host unit tests (`sdk/src/odbc/info.rs`): the advertisable-set predicate
    (61 ids accepted; the 4 excluded capability ids and the identity/ABI,
    cursor, forwarded, and H2-owned ids rejected); per-format validation
    (`Text`/`Number` mismatch, missing oneof, `SmallInt` 65535 vs 65536,
    `Integer` 4294967295 vs 4294967296, Y/N exact vs lowercase, text of 128
    bytes accepted vs 129 rejected, `SQL_MAX_TABLE_NAME_LEN` 128 accepted vs
    129 rejected, duplicate id); precedence (override beats advertisement;
    advertisement beats built-in default; malformed or ambiguous-alias
    override falls through to the advertisement; malformed advertisement falls
    through to the built-in default); an advertised `SQL_GROUP_BY = 0` and an
    advertised empty string are accepted (oneof presence);
    `SQL_TXN_CAPABLE`/`SQL_SQL_CONFORMANCE` entries ignored; non-advertisable
    ids keep their behavior.
  - Handshake and environment tests (`sdk/src/sidecar.rs` and
    `sdk/src/odbc/handles/env.rs`): the host hello sets
    `supports_get_info_advertisement = true`; a reply with the bit true and a
    list installs the validated map; a reply with the bit absent/false leaves
    it empty even with a non-empty list; an idle close keeps the last map and
    a never-connected DBC still answers the advertised value; a reopen
    replaces the map; a failed reopen (handshake or `restore_connections`
    failure) keeps the previous map; a failed establish (`08001`) has no map
    and a later connect reports the stored failure.
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): the default
    mock (bit true, empty list) returns the host defaults; an advertised
    value (`MOCK_SIDECAR_GET_INFO_VALUES=SQL_GROUP_BY=1`) is returned;
    `SqlGetInfo.SQL_GROUP_BY=2` beats the advertised 1; the withheld bit
    (`MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES=1`) returns the default with no
    `get_info` request (report line absent); each malformed case is ignored:
    `non-advertisable` (118), `wrong-variant`, `out-of-width`,
    `missing-value`, `duplicate`, `bad-yes-no`, `long-text`, and
    `name-len-over-128` leave the host default applying with `SQL_SUCCESS`, and
    `unknown` (180) answers `HY096` (the reserved-range response; the
    advertisement is ignored and the normal classification applies);
    `txn-capable` (46) leaves ADR 0027's behavior unchanged (connected
    fallback `SmallInt` 0 when `supports_txn_capable` is absent);
    `driver-name` (6) leaves the host identity `flex_odbc.dll` applying; an
    advertised value on an
    allocated-but-never-connected DBC is returned (the host-owned rule) and
    is `08003` after disconnect; a host-only environment returns the defaults;
    `SQLGetInfoW` returns the same value with UTF-16LE text and the InfoType's
    ANSI numeric width. The override test needs
    `SidecarConfig::set_driver_value(name, value)` (`test-harness/src/lib.rs`,
    whose fixture is private); Slice 1 adds it if ADR 0027 Slice 1 has not
    landed (the ABI tier already has `DriverConfigFixture::set`).
  - `grpc_conformance` (`test-harness/src/grpc_conformance.rs`): a raw hello
    with `HelloRequest.supports_get_info_advertisement` false receives a
    response without the response bit and with an empty list, even when the
    mock's `MOCK_SIDECAR_GET_INFO_VALUES` is set.
  - ABI (`sdk/abi-tests/tests/connect.rs`): an advertised value and the
    override-over-advertisement precedence at the C ABI (via
    `DriverConfigFixture::set`).
  - Proto (`crates/flex-odbc-proto/tests/wire.rs`): pin
    `HelloRequest.supports_get_info_advertisement` field 15 (tag `(15 << 3) |
    0 = 120`, varint `0x78`), `HelloResponse.supports_get_info_advertisement`
    field 20 (tag `(20 << 3) | 0 = 160`, varint `0xA0 0x01`), and
    `HelloResponse.get_info_values` field 21 (tag `(21 << 3) | 2 = 170`,
    varint `0xAA 0x01`), a `GetInfoValue` round trip with `text` (including
    `""`) and `number` (including `0`) and the absent-value case, absent
    fields decode to false/empty, and the new fields collide with no existing
    field (fields 17–19 are not required to stay unclaimed, since ADR 0027
    Slice 1 claims 19); the schema compatibility guard (`PROTO_COMPAT_BASE=main;
    cargo test -q -p flex-odbc-proto --test schema_compat`) must pass.
  - Exhaustive `HelloResponse` literals gain
    `supports_get_info_advertisement: false, get_info_values: Vec::new()`:
    `sdk/src/ipc/grpc.rs:1361`, `sdk/src/odbc/connect.rs:845`,
    `sdk/src/odbc/ffi/cancel.rs:453`, `sdk/src/odbc/ffi/env.rs:594`, `:651`,
    `:846`, `crates/flex-odbc-server/src/tests.rs:169`,
    `test-harness/src/grpc_conformance.rs:616`, `:675`,
    `tools/perf/src/mock/server.rs:343`,
    `samples/rust-sample/src/view/response_factory.rs:218`. The mock's literal
    (`test-harness/src/bin/mock_sidecar/mod.rs:3661`) sets
    `supports_get_info_advertisement` from the helper and `get_info_values`
    from the fixture. The `..Default::default()` literals need no edit. The
    host hello (`sdk/src/sidecar.rs:781`) gains
    `supports_get_info_advertisement: true`; the exhaustive `HelloRequest`
    literal in `sdk/src/ipc/grpc.rs:1332` and
    `crates/flex-odbc-server/src/tests.rs:299` gain the field.
  - Baseline: no scenario, capture, `REQUIRED_SCENARIOS`, or
    `test-data/expected` change; the advertised values are host/sidecar
    contract values, not SQL Server captures.
- **Docs (Slice 1).** `docs/developer/sidecar-guide.md` §5 (capability table
  row for `supports_get_info_advertisement` and the `get_info_values` contract)
  and §6 (hello request/response table); `docs/developer/conformance-matrix.md`
  (SQLGetInfo row: hello advertisement precedence); `docs/test-specs/phase-4/
  sql-get-info.md` (the contract added by this ADR task, marked "effective
  with Slice 1 (ADR 0028)"). The wire-protocol and ODBC-behavior rule updates
  are delivered as an operator-applied draft under `docs/agent-changes/` if
  the implementation lane cannot write `.claude/`. No `test-data/expected`
  edit.

### 8. Staged implementation slices

- **Slice 0 — this task (docs only).** ADR 0028, its grill notes, and the
  phase-4 spec revision (the fixture commit, landing before the ADR commit;
  the amended sections are marked "effective with Slice 1 (ADR 0028)"). No
  proto, SDK, mock, sample, server-crate, or baseline change.
- **Slice 1 — wire, host, server-crate literal, mock, Rust sample literal,
  compile parity, tests, docs.** One implementation task and one PR: the
  shared files (`proto/driver.proto`, `proto/connection.proto`,
  `sdk/src/sidecar.rs`, `sdk/src/odbc/info.rs`, `sdk/src/odbc/handles/env.rs`,
  `test-harness/src/lib.rs`, the mock, the Rust sample) change once (D2). It
  adds `GetInfoValue`, the request/response fields, the
  `SidecarCapabilities.supports_get_info_advertisement` field and its
  handshake copy, the validation helper and the environment-scoped
  advertisement map, the precedence insertion, the mock fixture switches, the
  exhaustive literal updates, the tests above, and the docs. If ADR 0027 Slice
  1 has not landed, the two slices touch some of the same shared files
  (`proto/driver.proto`, `sdk/src/sidecar.rs`, `test-harness/src/lib.rs`, the
  mock, the exhaustive literals) but not the same field numbers; coordinate
  the shared-file edits in the second PR's rebase (D2). The mock advertises by
  default with an empty list; the samples leave the bits false.
  `SQL_TXN_CAPABLE`, `SQL_SQL_CONFORMANCE`, and InfoTypes 26/72 are unchanged.
- **Slice 2 — sample and real-sidecar adoption (later).** Real sidecars and
  samples advertise `supports_get_info_advertisement` and the environment-wide
  capability values their backend verifies (for example the Java H2 sample's
  conversion masks and function support), and a later ADR may widen the
  advertisable set (decision 3) without a wire change. Connection-scoped
  capability values (values that vary per connection or per data source) need
  their own ADR; the H2 transaction-policy ADR owns the transaction InfoTypes.

## Consequences

- A sidecar can advertise the environment-wide SQLGetInfo capability values it
  knows; an operator override still wins; the host built-in default applies
  when neither is present. The precedence is ODBCINST override > hello
  advertisement > host built-in default > connector-side override.
- The wire change is additive: two optional bools, one repeated typed-value
  field, and one new message; no `PROTOCOL_VERSION` bump; `hello` stays exempt
  and ungoverned; no server-crate classification, authorization, or
  `ServerConfig` change.
- The host gains an environment-scoped advertisement map, one bounded
  validation helper, and one precedence step in `get_info`;
  `SidecarCapabilities` gains one boolean; no new per-connection cache;
  `INFO_OVERRIDE_NAMES`, `is_host_owned`, availability, and the C ABI are
  unchanged.
- Malformed, duplicate, oversized, or non-advertisable entries are ignored per
  id with no SQLSTATE; the environment still establishes; the remaining valid
  entries apply.
- `SQL_TXN_CAPABLE` keeps ADR 0027's connection-scoped gate and fallback with
  no second gate; `SQL_SQL_CONFORMANCE` and the transaction InfoTypes stay
  with the H2 ADR; connection-scoped data-source values stay out of `hello`.
- The mock, the server crate, and the samples carry the new hello fields; only
  the mock advertises the mechanism in Slice 1 (empty list by default, with
  per-InfoType and malformed fixture switches).
- No scenario, capture, or `test-data/expected` change.

## Alternatives considered

- **A `HelloResponse` map/struct field without the request/response bit pair.**
  Rejected: the convention for every new hello capability is a bit pair
  (ADR 0019, ADR 0026) so a sidecar knows whether the host reads the payload
  and the host knows whether the list is authoritative; the request bit lets a
  sidecar omit a long list for an old host.
- **Advertise in the connection-scoped `connect` reply (or a connection-scoped
  capability message).** Rejected for Slice 1: host-owned values answer before
  connect on an allocated-but-never-connected DBC (the host-owned availability
  rule), so a connection-scoped advertisement would arrive only after connect
  and make the same `SQLGetInfo` call return the host default before connect
  and the advertised value after it. The deferred entry asks for the hello
  advertisement; environment-wide values are stable across the environment's
  lifetime. A connection-scoped channel for values that vary per connection or
  data source is a later ADR.
- **Reuse `GetInfoResponse`/a `GetInfoRequest` probe per InfoType.** Rejected:
  the host answers these values without IPC and before connect; probing 61
  InfoTypes at connect or on first `SQLGetInfo` would add round trips and an
  error-based negotiation for values that are environment constants.
- **Put the values in the existing `HelloResponse` `unimplemented_functions`
  or a string map.** Rejected: a string map re-invents InfoType names (aliases,
  case) and text parsing; `unimplemented_functions` is the ADR 0015 gap
  declaration and is not a value channel.
- **Use the `get_info` wire message (`GetInfoResponse`) as the advertisement
  entry.** Rejected: `GetInfoResponse` carries `success`/`sql_state`/
  `diagnostics` and an int64 number; the advertisement is a bare typed value
  list, and a shared message would conflate a failed call reply with an
  advertised value. `GetInfoValue` is the minimal value shape.
- **Response-only bit (no `HelloRequest` field).** Rejected: the request bit
  tells a sidecar whether the host reads the list; omitting it would send a
  list to every old host. The bit pair also matches ADR 0019/0026.
- **Name the bits `supports_get_info_values`.** Rejected: ADR 0027 rejected
  that name for a `get_info` request gate; `supports_get_info_advertisement`
  says the mechanism is the hello advertisement and leaves the other name
  free.
- **Advertise every host-owned value, including identity and limits.**
  Rejected: the host enforces `SQL_MAX_IDENTIFIER_LEN`/`SQL_MAX_STATEMENT_LEN`
  itself; `SQL_DRIVER_NAME`/`SQL_DRIVER_VER`/`SQL_DRIVER_ODBC_VER`/
  `SQL_ODBC_VER` are the driver's own identity or the DM-only value;
  `SQL_SQL_CONFORMANCE` and `SQL_ODBC_INTERFACE_CONFORMANCE` are conformance
  claims owned by H2 and the host ABI; cursor values already come from hello
  bits.
- **Advertise only the ids the host does not enforce, but let the four
  `SQL_MAX_*_NAME_LEN` values be any `SmallInt`.** Rejected: the host reports
  `SQL_MAX_IDENTIFIER_LEN = 128` and enforces it; a name-length value above 128
  would contradict it. The four stay advertisable at ≤ 128.
- **Carry `SQL_TXN_CAPABLE` or DBMS name/version in `hello`.** Rejected: ADR
  0027 decision 1 — `hello` is environment-scoped and precedes connect; those
  are connection-scoped data-source values; `SQL_TXN_CAPABLE` already has its
  connection-scoped gate.
- **Validate numeric values against enumerated sets.** Rejected: the
  ODBCINST override does not (the operator/sidecar owns semantic correctness),
  and enumerated sets change across ODBC versions; the host validates wire
  shape, format variant, width, text length, the name-length bound, and the
  advertisable set only.
- **Treat a malformed advertisement as a handshake failure (`08001`).**
  Rejected: a malformed capability value is a sidecar bug, not a transport
  failure; malformed-as-absent matches the override rule and keeps the
  environment usable.
- **Store the advertisement on the `Sidecar` session and clear it on idle
  close.** Rejected: host-owned `SQLGetInfo` values would flip to host
  defaults after an idle timeout and back after reopen; the advertisement is
  environment configuration like the override map and is stored on the
  `Environment`.
- **Take `HelloRequest` field 13 or `HelloResponse` field 17/18/19.**
  Rejected: the pending ADR 0022, ADR 0026, and ADR 0027 drafts claim them;
  15, 20, and 21 avoid a collision.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The Slice 1 implementation task is queued separately; it is not part of this
  docs-only task. It includes the mock fixture switches, the exhaustive
  literal updates, and the docs in decision 7.
- The lane-2 docs task closes
  `DEF-2026-12-15-sidecar-hello-capability-advertisement-f` when the ADR is
  accepted; this task does not edit `docs/deferred/open.md` or
  `docs/deferred/archive/2026-12.md`.
- The H2 transaction-policy ADR (C4-2) still owns `SQL_SQL_CONFORMANCE`,
  `SQL_DEFAULT_TXN_ISOLATION` (26), `SQL_TXN_ISOLATION_OPTION` (72), and the
  final transaction capability shape; it may redefine, extend, or reserve
  `supports_txn_capable`, with no second independent gate.
- A later ADR may widen the advertisable set (without a wire change; decision
  3 names the candidates) or add a connection-scoped advertisement channel for
  data-source capability values.
