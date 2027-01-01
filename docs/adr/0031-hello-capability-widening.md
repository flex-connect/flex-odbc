# 0031 — Widen the hello capability advertisement to SQL_SUBQUERIES, SQL_UNION, and SQL_KEYWORDS

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/odbc/info.rs`, `sdk/src/odbc_info.rs`
- **Date:** 2026-12-21
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0028 (hello capability advertisement: the advertisable set,
  validation, precedence, lifetime, and the widening clause), ADR 0027
  (`SQL_TXN_CAPABLE` forwarding; the override table's host-owned-plus-46
  invariant), ADR 0001 (sidecar per environment), ADR 0007 (gRPC transport,
  additive evolution), ADR 0010 (cursor values), ADR 0017 (reserved-field
  precedent), ADR 0019 and ADR 0026 (hello bit-pair precedent),
  `docs/test-specs/phase-4/sql-get-info.md`, `docs/developer/sidecar-guide.md`
  §5–§6, `docs/developer/conformance-matrix.md`, `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/mod.rs`, `sdk/src/odbc/ffi/connection.rs`, `sdk/src/config.rs`,
  `test-harness/src/bin/mock_sidecar/handlers/info.rs`,
  `test-harness/src/lib.rs`, `BUILD.md`
- **Amends:** ADR 0028 decision 2 (the override table and host-owned set:
  `SQL_KEYWORDS` 89, `SQL_SUBQUERIES` 95, and `SQL_UNION` 96 join
  `INFO_OVERRIDE_NAMES` and the host-owned set; the table grows from 77
  spellings / 72 distinct ids to 80 / 75), decision 3 (the advertisable set
  widens from 61 to 64 ids; the widening clause is exercised), decision 4 (the
  text cap becomes per-InfoType: 8192 UTF-8 bytes for `SQL_KEYWORDS`, 128 for
  every other `Text` id; the bounded map holds at most 64 entries), and
  decision 7 (the mock fixture table grows to 64 entries and gains a dedicated
  `SQL_KEYWORDS` variable; the test plan adds the three ids); and ADR 0027
  decision 3 (the sentence that `SQL_SUBQUERIES` 95 and `SQL_UNION` 96 stay at
  0 until the H2 ADR decides: the host built-in defaults stay 0, but the two
  ids become advertisable and may be non-zero when a sidecar advertises; the
  H2 ADR still owns the conformance claim). The phase-4 spec's "Scope of this
  slice", "Capability defaults", "Per-driver ODBCINST override" (Precedence,
  Validation), "Availability", "Validation and fallback", "Implementation
  touch points", "Required tests", "Hello capability advertisement", "Replay
  plan", and "Conflicts / pending" sections are amended by this task's Slice 0
  fixture commit (every occurrence of the 61-id set, the 128-byte cap, and the
  95/96 stay-at-0 rule). ADR 0028's wire shape, handshake rules, precedence
  order, malformed-as-absent rule, and lifetime are unchanged; no accepted ADR
  decision is rewritten.
- **Wire impact:** none. No proto field, message, capability bit,
  `Request.body` entry, governed operation, `build.rs` classification, or
  `PROTOCOL_VERSION` bump. The wire already carries numeric `info_type` ids and
  typed `GetInfoValue` values; the host's advertisable-set predicate and
  validation bounds change host-side only. An old sidecar that does not
  advertise the three ids keeps the host built-in defaults; an old host ignores
  entries for the three ids (they are outside its 61-id set) and keeps its
  built-in defaults. No new request; the hello request/response bits and
  `get_info_values` are unchanged.
- **Grill:** required — [notes](grill-notes/0031-hello-capability-widening-grill-notes.md)

## Context

ADR 0028 Slice 1 landed (PR #881, commit `fdcdf0b2`) and ADR 0027 Slice 1
landed (PR #885, commit `8b09e004`). The host validates
`HelloResponse.get_info_values` against the 61-id advertisable set
(`advertisable_info_type`, `sdk/src/odbc/info.rs:671-680`), the 128-byte text
cap (`MAX_ADVERTISED_TEXT_BYTES`, `:667`), and the per-format width checks
(`validate_advertised_value`, `:716-750`). The 61 ids are the `capability_value`
rows (`:530-664`) minus four excluded ids; all 61 are host-owned
(`is_host_owned`, `:447-449`) and all are in `INFO_OVERRIDE_NAMES`
(`:286-382`; 77 spellings / 72 distinct ids after ADR 0027 Slice 1).

ADR 0028 decision 3 names the widening candidates: `SQL_PROCEDURES` (21),
`SQL_CONCAT_NULL_BEHAVIOR` (22), `SQL_SUBQUERIES` (95), `SQL_UNION` (96),
`SQL_BATCH_SUPPORT` (121), `SQL_ASYNC_MODE` (10021), and
`SQL_DESCRIBE_PARAMETER` (10002). It says the advertisable set can widen in a
later ADR without a wire change (the wire carries numeric ids and the host
validates against its own set); it does not narrow without a new ADR.

This ADR widens to three ids: `SQL_SUBQUERIES` (95), `SQL_UNION` (96), and
`SQL_KEYWORDS` (89). `SQL_SUBQUERIES` and `SQL_UNION` are named candidates;
`SQL_KEYWORDS` is added under ADR 0028's widening clause read as covering
environment-wide capability values (the host answers it at the inapplicable
default and a sidecar can state it environment-wide) even though ADR 0028's
candidate list did not name it. The reference defines `SQL_KEYWORDS` as "all
data source-specific keywords", so it is data-source-attributed: it is
advertisable only when the keyword list holds for every connection the
environment serves, and a multi-data-source sidecar omits it (ADR 0028's
sidecar contract). Power BI DirectQuery folding needs to know whether the
backend supports subqueries (`SQL_SUBQUERIES`), `UNION`/`UNION ALL`
(`SQL_UNION`), and which identifiers are reserved keywords (`SQL_KEYWORDS`) so
it can quote or escape them. The host currently answers 0/0/empty (the
inapplicable defaults) for all three; a sidecar that knows its backend's SQL
dialect can advertise the real values. The host built-in defaults stay
0/0/empty (unchanged; the H2 ADR owns the SQL-92 Entry conformance claim and
its Entry-floor tension). The other named candidates (21, 22, 121, 10021,
10002) remain for a later widening ADR.

**Reference facts** (verbatim from the SQLGetInfo page's "Information Types"
table; the Slice 0 spec revision adds them to the Reference digest):

> SQL\_SUBQUERIES | 2.0 | An SQLUINTEGER bitmask enumerating the predicates
> that support subqueries:SQL\_SQ\_CORRELATED\_SUBQUERIESSQL\_SQ\_COMPARISONSQ
> L\_SQ\_EXISTSSQL\_SQ\_INSQL\_SQ\_QUANTIFIEDThe
> SQL\_SQ\_CORRELATED\_SUBQUERIES bitmask indicates that all predicates that
> support subqueries support correlated subqueries.A SQL-92 Entry
> level-conformant driver will always return a bitmask in which all of these
> bits are set.

> SQL\_UNION | 2.0 | An SQLUINTEGER bitmask enumerating the support for the
> **UNION** clause:SQL\_U\_UNION = The data source supports the **UNION**
> clause.SQL\_U\_UNION\_ALL = The data source supports the **ALL** keyword in
> the **UNION** clause. (**SQLGetInfo** returns both SQL\_U\_UNION and
> SQL\_U\_UNION\_ALL in this case.)A SQL-92 Entry level-conformant driver will
> always return both of these options as supported.

> SQL\_KEYWORDS | 2.0 | A character string that contains a comma-separated
> list of all data source-specific keywords. This list does not contain
> keywords specific to ODBC or keywords used by both the data source and ODBC.
> This list represents all the reserved keywords; interoperable applications
> should not use these words in object names.For a list of ODBC keywords, see
> Reserved Keywords in Appendix C: SQL Grammar. The **#define** value
> SQL\_ODBC\_KEYWORDS contains a comma-separated list of ODBC keywords.

The reference states no maximum length for `SQL_KEYWORDS`; the 8192-byte cap
is a host validation bound (driver-defined), not a reference requirement. The
reference's default-value table gives `SQLUINTEGER` bitmask 0L and character
string (not `"Y"`/`"N"`) the empty string, which are the host built-in defaults
for 95/96/89. The reference's SQL-92 Entry implication (all `SQL_SUBQUERIES`
bits, both `SQL_UNION` bits) is a tension with the host's fixed
`SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY` while its built-in defaults for
95/96 are 0. The phase-4 spec's "Conflicts / pending" records 95/96 at 0 under
the Entry claim; this ADR adds the Entry implication to that section and does
not change the host built-in defaults or the conformance claim. The host's
Entry claim already implies the floor; the H2 ADR owns resolving the tension.
A sidecar advertising 95/96 should advertise the full Entry bitmask (all
`SQL_SQ_*` bits / both `SQL_U_*` bits) when its backend supports them, or omit
the id; the host does not validate the bits (semantic correctness is the
sidecar's, ADR 0028 decision 3).

**Current code facts.**

- `defined_format` already classifies 89 as `InfoFormat::Text` and 95/96 as
  `InfoFormat::Integer` (SQLUINTEGER bitmask) (`sdk/src/odbc/info.rs:249-280`),
  so the wire variant and width checks already exist; only the advertisable-set
  predicate, the text cap, the host-owned/override membership, and the
  built-in table entries change.
- `capability_value` does not answer 89/95/96 today; `host_value` returns
  `None` for them; `is_host_owned` is false; `INFO_OVERRIDE_NAMES` does not
  name them. `get_info` falls to `format.default_value()` (0/0/empty) on a
  connected DBC; on a never-connected DBC the FFI adapter returns `08003`
  because `is_host_owned` is false (`sdk/src/odbc/ffi/connection.rs:518-531`).
- The capability InfoType constants live in `sdk/src/odbc/mod.rs:415-452`;
  `SQL_KEYWORDS`, `SQL_SUBQUERIES`, and `SQL_UNION` are not defined there yet.
- The mock's `GET_INFO_FIXTURE` table has 61 entries
  (`test-harness/src/bin/mock_sidecar/handlers/info.rs:137-267`);
  `MOCK_SIDECAR_GET_INFO_VALUES` splits on commas (`:339-371`), so a
  `SQL_KEYWORDS` payload (itself a comma-separated list) cannot be expressed in
  that variable.
- The doc comment at `sdk/src/odbc/info.rs:282-285` says "The values
  [`host_value`] answers itself plus `SQL_TXN_CAPABLE` are overridable";
  `BUILD.md:391` says "Only the host-owned InfoTypes are overridable". The
  task goal's quoted stale wording ("Only the values host_value answers itself
  are overridable") was superseded by ADR 0027 Slice 1's comment update; the
  implementation follow-up updates both comments to the widened set and fixes
  `BUILD.md`'s omission of `SQL_TXN_CAPABLE`.

## Decision

### 1. Advertisable set widens from 61 to 64 ids

Add `SQL_SUBQUERIES` (95), `SQL_UNION` (96), and `SQL_KEYWORDS` (89) to the
advertisable set. The set becomes the 68 InfoType ids `capability_value`
answers minus the same four excluded ids (`SQL_MAX_IDENTIFIER_LEN`,
`SQL_MAX_STATEMENT_LEN`, `SQL_SQL_CONFORMANCE`,
`SQL_ODBC_INTERFACE_CONFORMANCE`) = 64 ids. The wire does not change:
`HelloRequest.supports_get_info_advertisement = 15`,
`HelloResponse.supports_get_info_advertisement = 20`,
`repeated GetInfoValue get_info_values = 21`, and `GetInfoValue { uint32
info_type = 1; oneof value { string text = 2; uint64 number = 3; } }` are
unchanged. No `PROTOCOL_VERSION` bump, no new field, no `build.rs`
classification change, no governed operation.

- The three ids are added to `capability_value` with the reference's
  inapplicable defaults: `SQL_SUBQUERIES => InfoValue::Integer(0)`,
  `SQL_UNION => InfoValue::Integer(0)`, `SQL_KEYWORDS =>
  InfoValue::Text(String::new())`. The host built-in default is unchanged
  (0/0/empty); the entries make the three ids host-owned and advertisable
  through the existing `advertisable_info_type` predicate
  (`capability_value(info_type).is_some()` minus the four excluded ids), with
  no separate list.
- The other named widening candidates (`SQL_PROCEDURES` 21,
  `SQL_CONCAT_NULL_BEHAVIOR` 22, `SQL_BATCH_SUPPORT` 121, `SQL_ASYNC_MODE`
  10021, `SQL_DESCRIBE_PARAMETER` 10002) remain non-advertisable in this ADR;
  a later widening ADR may add them.
- The four excluded capability ids and every other non-advertisable id
  (identity/ABI, cursor, forwarded, H2-owned, DM-owned, undefined, and the
  `HY096`/`HYC00` ranges) stay non-advertisable; a hello entry for one is
  ignored (ADR 0028 decision 4).

### 2. Host-owned and override membership: 89/95/96 join both

- **Host-owned.** Adding the three ids to `capability_value` makes
  `host_value` return `Some` for them, so `is_host_owned` is true. They answer
  on an allocated-but-never-connected DBC (the host-owned availability rule,
  `sdk/src/odbc/ffi/connection.rs:518-531`) with the advertised value (or the
  built-in default 0/0/empty), and are `08003` after a later disconnect, like
  the other 61. This keeps the environment-scoped advertisement answerable
  before connect (the ADR 0028 decision 5 rationale) and keeps the advertisable
  set = `capability_value` minus four. The reference's `08003` row requires an
  open connection; the host-owned pre-connect answer is the existing documented
  deviation (the Windows DM probe path) extended to these three ids, consistent
  with the environment-wide advertisement installed at ENV allocation. The
  spec's "Conflicts / pending" records the extension. `SQL_KEYWORDS` is
  data-source-attributed: the sidecar advertises it only when the list holds
  for every connection the environment serves (a multi-data-source sidecar
  omits it).
- **Override names.** Add `("SQL_KEYWORDS", SQL_KEYWORDS)`,
  `("SQL_SUBQUERIES", SQL_SUBQUERIES)`, and `("SQL_UNION", SQL_UNION)` to
  `INFO_OVERRIDE_NAMES`. The table grows from 77 spellings / 72 distinct ids
  to 80 spellings / 75 distinct ids (no new aliases; the three ids have no
  ODBC 2.0 alias). The invariant "override names are the host-owned set plus
  `SQL_TXN_CAPABLE`" stays true. The precedence chain for the three ids is the
  uniform one: ODBCINST override > hello advertisement > host built-in default
  (0/0/empty) > connector-side override.
- **Payload formats.** `SQL_SUBQUERIES`/`SQL_UNION` overrides are ASCII
  decimal `SQLUINTEGER` (0-4294967295) per the existing `Integer` payload rule;
  `SQL_KEYWORDS` is literal text per the existing `Text` payload rule (no new
  override cap; the 8192-byte cap is the wire advertisement bound, decision 3).
  The host does not validate the bitmask bits or parse the keyword list
  (semantic correctness is the operator's/sidecar's).
- **Doc comments.** The implementation follow-up updates the
  `INFO_OVERRIDE_NAMES`/`override_info_type` doc comments
  (`sdk/src/odbc/info.rs:282-285`, `:384-386`) and `BUILD.md` §`SQLGetInfo`
  overrides (`:386-397`) to the widened set: the host-owned set (now including
  `SQL_KEYWORDS`, `SQL_SUBQUERIES`, `SQL_UNION`) plus `SQL_TXN_CAPABLE`.

### 3. Validation: per-InfoType text cap (SQL_KEYWORDS 8192 UTF-8 bytes)

ADR 0028 decision 4's validation rules apply unchanged except for the text
cap, which becomes per-InfoType:

- `SQL_SUBQUERIES` (95) and `SQL_UNION` (96): `defined_format` is
  `InfoFormat::Integer` (SQLUINTEGER bitmask). The entry must carry the
  `Number` variant and a value <= 4294967295; a `Text` variant or a number >
  4294967295 is malformed-as-absent. The host does not validate the bitmask
  bits against the `SQL_SQ_*`/`SQL_U_*` sets (semantic correctness is the
  sidecar's, ADR 0028 decision 3). `number: 0` is a valid advertised value
  (oneof presence).
- `SQL_KEYWORDS` (89): `defined_format` is `InfoFormat::Text` (other char).
  The entry must carry the `Text` variant; a `Number` variant is
  malformed-as-absent. The text is UTF-8 and at most 8192 UTF-8 bytes; a
  longer text is malformed-as-absent. An empty string is a valid advertised
  value (the reference's inapplicable default / no data-source-specific
  keywords; oneof presence). The host does not parse or validate the
  comma-separated keyword list (semantic correctness is the sidecar's).
- Every other `Text`/`YesNo` InfoType keeps the 128 UTF-8 byte cap
  (`MAX_ADVERTISED_TEXT_BYTES`). The Y/N exact-`"Y"`/`"N"` rule, the
  `SmallInt`/`Integer`/`Size` width checks, the four `SQL_MAX_*_NAME_LEN` <=
  128 bound, the duplicate-id rule, the whole-list response-bit gate, and
  malformed-as-absent are unchanged.
- **Why 8192.** The reference states no maximum length for `SQL_KEYWORDS`; a
  real backend's reserved-keyword list is a comma-separated list of hundreds
  of words (SQL Server has ~200+ reserved keywords; a large dialect can exceed
  4 KB). 8192 UTF-8 bytes gives headroom for a large dialect while bounding
  what the environment retains. The 64 MiB `MAX_MESSAGE_SIZE` envelope still
  bounds the decoded list.
- **Bounded.** The host scans the decoded list once and keeps a map keyed by
  the 64 advertisable ids (at most 64 accepted entries); non-advertisable
  entries are not stored; a duplicated id is malformed and removed. The
  retained text is at most 8192 bytes for `SQL_KEYWORDS` and 128 bytes for
  each other advertisable `Text` id (the 10 other advertisable `Text`/`YesNo`
  ids: `SQL_MULT_RESULT_SETS`, `SQL_SEARCH_PATTERN_ESCAPE`, `SQL_COLUMN_ALIAS`,
  `SQL_CATALOG_NAME`, `SQL_ORDER_BY_COLUMNS_IN_SELECT`,
  `SQL_IDENTIFIER_QUOTE_CHAR`, `SQL_CATALOG_NAME_SEPARATOR`, `SQL_CATALOG_TERM`,
  `SQL_SCHEMA_TERM`, `SQL_TABLE_TERM`), so the environment retains at most
  8192 + 10*128 = 9472 bytes of advertised text plus the numeric entries.
- **Override asymmetry.** The 8192-byte cap is the wire advertisement
  validation bound; the ODBCINST override payload for `SQL_KEYWORDS` remains
  literal text with no new cap (operator-owned local registry configuration,
  existing rule). The host does not truncate an advertised or overridden
  `SQL_KEYWORDS` value at the `SQLGetInfo` boundary; the existing
  `BufferLength`/`01004` truncation rules apply.

### 4. Precedence, availability, and lifetime unchanged

- Precedence for the three ids: ODBCINST override > hello advertisement > host
  built-in default (0/0/empty) > connector-side override. The advertisement is
  installed on the `Environment` when the channel is installed (establish or
  reopen), kept across idle close/reopen, replaced on reopen, and absent on a
  host-only or failed-establish environment (ADR 0028 decision 5). No new
  cache; no per-connection state.
- Availability: all three are host-owned, so they answer on an
  allocated-but-never-connected DBC from the advertisement installed at ENV
  allocation (or the built-in default), are `08003` after a later disconnect,
  and a stale/unknown handle is `SQL_INVALID_HANDLE`. `SQLGetInfoW` shares the
  path: `SQL_KEYWORDS` is UTF-16LE with byte-counted
  `BufferLength`/`StringLengthPtr`; `SQL_SUBQUERIES`/`SQL_UNION` are 4-byte
  `SQLUINTEGER` numeric output at the ANSI width.
- `SQL_TXN_CAPABLE` (46), `SQL_DEFAULT_TXN_ISOLATION` (26),
  `SQL_TXN_ISOLATION_OPTION` (72), `SQL_SQL_CONFORMANCE` (118), and
  `SQL_ODBC_INTERFACE_CONFORMANCE` (152) are unchanged and non-advertisable.
  The H2 transaction-policy ADR still owns the conformance claim and the
  transaction InfoTypes; the host built-in defaults for 95/96 stay 0 (the
  Entry-floor tension is recorded in the phase-4 spec's "Conflicts / pending"
  and is not changed here).

### 5. Mock, tests, and docs impact

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/handlers/info.rs`):
  - `GET_INFO_FIXTURE` grows from 61 to 64 entries: `("SQL_KEYWORDS", 89,
    GetInfoFixtureFormat::Text)`, `("SQL_SUBQUERIES", 95,
    GetInfoFixtureFormat::Integer)`, `("SQL_UNION", 96,
    GetInfoFixtureFormat::Integer)`.
  - `MOCK_SIDECAR_GET_INFO_VALUES` keeps its comma-separated
    `<InfoTypeName>=<payload>` grammar; `SQL_SUBQUERIES`/`SQL_UNION` use the
    existing `Integer` decimal payload (0-4294967295). A comma-free
    `SQL_KEYWORDS` value (for example `SELECT`) is expressible there; a
    comma-containing keyword list is not, because the grammar splits on
    commas. Add a dedicated `MOCK_SIDECAR_GET_INFO_KEYWORDS=<text>` variable
    whose value is the literal keyword list (commas allowed), emitted as
    `GetInfoValue { info_type: 89, text: <value> }` when set (including the
    empty string). The mock reads it with `std::env::var` directly, not the
    `env_var` helper (`test-harness/src/bin/mock_sidecar/mod.rs:1852-1854`),
    which filters empty values, so an empty value is distinguishable from
    unset. If both variables supply `SQL_KEYWORDS`, the mock emits two entries
    for id 89 and the host's existing duplicate-id rule treats it as
    malformed-as-absent (no new mock check). The variable joins the removal
    list in `SidecarConfig::with_config` (`test-harness/src/lib.rs:186-188`),
    which grows from three to four fixed names. No `flex-odbc-test-support`
    change.
  - `MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED` gains `long-keywords` (8193 bytes
    of `SQL_KEYWORDS` text; malformed-as-absent, host default empty string
    applies), `integer-out-of-width` (4294967296 for `SQL_SUBQUERIES`;
    malformed-as-absent, host default 0 applies), `keywords-number` (89 with
    the `Number` variant), `subqueries-text` (95 with the `Text` variant), and
    `union-text` (96 with the `Text` variant). The existing `wrong-variant`
    case is InfoType 88 (`SQL_GROUP_BY`) with `Text` and does not cover
    89/95/96; the existing `long-text` (129 bytes for `SQL_CATALOG_TERM`)
    still covers the 128-byte cap for the other `Text` ids.
  - The mock's hello handler, response bit, and `get_info` dispatch are
    unchanged; the mock advertises the three ids only through the fixture
    variables.
- **Tests (implementation follow-up):**
  - Host unit tests (`sdk/src/odbc/info.rs`): the advertisable set is 64 ids
    (the 61 plus 89, 95, 96; the 4 excluded capability ids and the
    identity/ABI/cursor/forwarded/H2-owned ids rejected);
    `SQL_SUBQUERIES`/`SQL_UNION` accept `Number` 0, 31/3, 4294967295 and
    reject 4294967296 and `Text`; `SQL_KEYWORDS` accepts `Text` `""` and a
    comma-separated list of 8192 bytes and rejects 8193 bytes and `Number`; the
    128-byte cap still rejects 129 bytes for `SQL_CATALOG_TERM`; precedence
    (override beats advertisement; advertisement beats built-in default
    0/0/empty; malformed advertisement falls through to the built-in default);
    `is_host_owned` true for 89/95/96; `INFO_OVERRIDE_NAMES` is 80 spellings /
    75 distinct ids and parses the three new names; a never-connected DBC
    returns the advertised value (or built-in default) for the three ids and
    `08003` after disconnect. The existing count assertions are updated:
    `host_owned.len()` 71 -> 74 (`info.rs:1386`), `capability.len()` 65 -> 68
    (`:1517`), `advertisable.len()` 61 -> 64 (`:1518`), and `expected.len()`
    65 -> 68 in `capability_values_replace_the_inapplicable_default` (`:1131`,
    plus the three new capability rows).
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): advertised
    `SQL_SUBQUERIES=31`, `SQL_UNION=3`, `SQL_KEYWORDS=SELECT,FROM,WHERE` are
    returned; an empty `MOCK_SIDECAR_GET_INFO_KEYWORDS` advertises the empty
    string; `SqlGetInfo.SQL_SUBQUERIES=1` beats the advertised 31;
    `SqlGetInfo.SQL_KEYWORDS=...` beats the advertised list; `long-keywords`,
    `integer-out-of-width`, `keywords-number`, `subqueries-text`, and
    `union-text` are ignored with the host defaults (empty string / 0) and
    `SQL_SUCCESS`; `SQLGetInfoW` returns UTF-16LE text for `SQL_KEYWORDS` and
    4-byte numeric for 95/96; a never-connected DBC returns the advertised
    values; `08003` after disconnect.
  - ABI (`sdk/abi-tests/tests/connect.rs`): an advertised value and the
    override-over-advertisement precedence for the three ids at the C ABI (via
    `DriverConfigFixture::set`).
  - Proto: no change; the existing wire pins and schema compatibility guard are
    unchanged.
  - Baseline: no scenario, capture, `REQUIRED_SCENARIOS`, or
    `test-data/expected` change; the advertised values are host/sidecar
    contract values, not SQL Server captures.
- **Docs (implementation follow-up):** `docs/developer/sidecar-guide.md` §5
  (advertisable set 61 -> 64; `SQL_KEYWORDS` 8192-byte cap; the three ids) and
  §6 (hello table unchanged); `docs/developer/conformance-matrix.md`
  (SQLGetInfo row: 64 advertisable ids, `SQL_KEYWORDS` cap); `BUILD.md`
  §`SQLGetInfo` overrides (the three new override names and
  `SQL_TXN_CAPABLE`); `sdk/src/odbc/info.rs` doc comments. No wire-protocol
  rule change (the wire is unchanged); no `docs/deferred/open.md` or archive
  edit in this task (lane 2 owns them).

### 6. Staged implementation slices

- **Slice 0 — this task (docs only).** ADR 0031, its grill notes, and the
  phase-4 spec revision (the fixture commit lands before the ADR commit; the
  amended sections are marked "effective with Slice 1 (ADR 0031)"). The spec
  revision amends every section listed in Amends: the 61-id set, the 128-byte
  cap, the 95/96 stay-at-0 rule, the override table counts, the mock fixture
  table and malformed cases, the test plan, and "Conflicts / pending" (the
  95/96 Entry implication and the host-owned pre-connect deviation extension).
  No proto, SDK, mock, sample, server-crate, or baseline change.
- **Slice 1 — implementation follow-up (one task and PR).**
  `sdk/src/odbc/info.rs` (the three `capability_value` entries with
  inapplicable defaults, the three `INFO_OVERRIDE_NAMES` entries, the
  per-InfoType text cap, the advertisable set 64, the doc comments),
  `sdk/src/odbc/mod.rs` (the `SQL_KEYWORDS`/`SQL_SUBQUERIES`/`SQL_UNION`
  constants), the mock (`GET_INFO_FIXTURE` 64 entries,
  `MOCK_SIDECAR_GET_INFO_KEYWORDS`, the five new malformed cases, the
  `with_config` removal list), the tests above, and the docs
  (`sidecar-guide.md`, `conformance-matrix.md`, `BUILD.md`). No proto change,
  no wire change, no sample change, no server-crate change, no baseline change.
- **Slice 2 — sample and real-sidecar adoption (later).** Real sidecars and
  samples advertise `SQL_SUBQUERIES`, `SQL_UNION`, and `SQL_KEYWORDS` where
  their backend verifies them (for example the Java H2 sample's subquery/UNION
  support and keyword list).

## Consequences

- A sidecar can advertise `SQL_SUBQUERIES`, `SQL_UNION`, and `SQL_KEYWORDS`;
  the operator override still wins; the host built-in defaults (0/0/empty)
  apply when neither is present.
- No wire change: no proto field, message, capability bit, or
  `PROTOCOL_VERSION` bump; an old sidecar and an old host interoperate
  unchanged.
- The advertisable set is 64 ids; the override table is 80 spellings / 75
  distinct ids; the three ids are host-owned and answer before connect like the
  other 61.
- The text cap is per-InfoType: 8192 UTF-8 bytes for `SQL_KEYWORDS`, 128 for
  every other `Text` id; the retained advertisement is bounded (at most 64
  entries; at most 9472 bytes of text).
- The mock gains a dedicated `SQL_KEYWORDS` fixture variable because the
  keyword list contains commas; the existing comma-separated variable is
  unchanged (a comma-free `SQL_KEYWORDS` value is still expressible there).
- The host-owned pre-connect answer (the existing documented deviation from
  the reference's `08003` row) extends to 89/95/96; the spec's "Conflicts /
  pending" records it.
- No scenario, capture, or `test-data/expected` change.

## Alternatives considered

- **Add the three ids to the advertisable set without making them host-owned
  or override names.** Rejected: the advertisable set would no longer be
  `capability_value` minus four; an advertised value would be `08003` on a
  never-connected DBC (inconsistent with the other 61 and with the
  environment-scoped advertisement installed at ENV allocation); and the
  operator would lose the top precedence step for these ids.
- **Make them host-owned but not override names.** Rejected: the invariant
  "override names are the host-owned set plus `SQL_TXN_CAPABLE`" would break,
  and an operator could not correct a sidecar's advertised value or set a value
  without a sidecar.
- **Keep the 128-byte text cap for `SQL_KEYWORDS`.** Rejected: a real
  backend's reserved-keyword list is a comma-separated list of hundreds of
  words and can exceed 128 bytes; the cap would make the advertisement unusable
  for its purpose. 8192 bytes bounds retention while fitting a large dialect.
- **Raise the text cap for every `Text` InfoType to 8192.** Rejected: the
  other `Text` ids are short identifiers/terms (quote char, separator,
  catalog/schema/table terms, Y/N flags); 128 bytes is already generous, and a
  uniform 8192-byte cap would multiply the retained bound by 64. The cap is
  per-InfoType.
- **Change the host built-in defaults for `SQL_SUBQUERIES`/`SQL_UNION` to the
  SQL-92 Entry floor (all bits / both bits).** Rejected for this ADR: the host
  built-in defaults stay 0 (unchanged); the host's fixed
  `SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY` already implies the Entry floor,
  and the H2 ADR owns resolving that tension (ADR 0027 decision 3). A sidecar
  that supports them advertises the full Entry bitmask; the host does not
  validate the bits.
- **Use `MOCK_SIDECAR_GET_INFO_VALUES` for `SQL_KEYWORDS` with an escaped comma
  or a different separator.** Rejected: changing the existing comma-separated
  grammar would break existing fixtures and tests; a dedicated
  `MOCK_SIDECAR_GET_INFO_KEYWORDS` variable is explicit and keeps the existing
  grammar unchanged.
- **Add the other named widening candidates (21, 22, 121, 10021, 10002) in
  this ADR.** Rejected: this ADR is scoped to the three ids Power BI
  DirectQuery needs for subquery/UNION folding and keyword escaping; the other
  candidates remain for a later widening ADR.
- **Change the wire to carry a name or a separate keywords field.** Rejected:
  the wire already carries numeric ids and typed values; widening is a
  host-side set change with no wire change (ADR 0028 decision 3).

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The Slice 1 implementation task is queued separately; it is not part of this
  docs-only task. It includes the doc-comment fix in `sdk/src/odbc/info.rs`
  and `BUILD.md`.
- The H2 transaction-policy ADR (C4-2) still owns `SQL_SQL_CONFORMANCE`,
  `SQL_DEFAULT_TXN_ISOLATION` (26), `SQL_TXN_ISOLATION_OPTION` (72), and the
  final transaction capability shape; it may also decide the host built-in
  defaults for `SQL_SUBQUERIES`/`SQL_UNION` under the SQL-92 Entry claim.
- A later widening ADR may add the remaining named candidates
  (`SQL_PROCEDURES` 21, `SQL_CONCAT_NULL_BEHAVIOR` 22, `SQL_BATCH_SUPPORT` 121,
  `SQL_ASYNC_MODE` 10021, `SQL_DESCRIBE_PARAMETER` 10002) without a wire change.
