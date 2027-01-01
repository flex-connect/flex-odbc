# 0022 — SQL normalization extension seam and sidecar opt-out

- **Status:** Superseded in part by ADR 0043 (2026-12-29; see its decision 6).
  Originally accepted and implemented (2026-12-24, project-owner approval):
  #876 landed the `Rewrite`/`Normalizer` seam, `HelloResponse` field 17, the
  `SqlDialect` key, the `tsql` profile, the `SqlTranslator` interface, the raw
  branch, the mock/sample hello responses, the tests, and the
  `docs/sidecar-guide.md` §5b update; #879 landed the ANSI/ODBC profile. The
  PostgreSQL/ODBC profile and an injected parser/translator remain follow-ups.
- **Implementation:** partial — `sdk/src/odbc/sql_normalize/`; decision 2 is superseded by ADR 0043
- **Date:** 2026-12-18
- **Deciders:** project owner (direction), task architect (design)
- **Related:** ADR 0017 (host SQL normalization), `docs/audits/architecture/agreed-findings.md` ARC062 / S2 and ARC052, `docs/developer/sidecar-guide.md` §5b, `proto/driver.proto` `HelloResponse`, `sdk/src/odbc/sql_normalize/`, `docs/tracking/items/`
- **Supersedes:** ADR 0017. The conservative rules (§2), the T-SQL/ODBC mapping table (§3), `SQLNativeSql` (§4), the protocol contract (§5), and the test corpus (§6) carry forward as restated below; §1 (unconditional normalization) and §7 (the stage plan) are replaced.
- **Wire impact:** additive `HelloResponse` field 17 (`bool supports_raw_sql = 17`); field 12 stays reserved and is never reused; no `PROTOCOL_VERSION` bump; the default when the bit is absent is normalized strict ANSI/non-ODBC; `SQLNativeSql`/`SQLNativeSqlW` return the same text the host would put on the wire.
- **Grill:** required — [notes](grill-notes/0022-sql-normalization-seam-grill-notes.md)

## Context

ADR 0017 made the host normalize SQL before the wire so every sidecar
processes one dialect. Its stage 2 (2026-12-13) removed the negotiated
capability and made normalization unconditional: every SQL-bearing host
entrypoint normalizes, `HelloResponse` field 12 is reserved, and there is no
raw branch. The normalizer is conservative: it rewrites only the constructs it
recognizes and forwards everything else unchanged.

The current normalizer is a single T-SQL/ODBC mapping layer with no extension
seam. In `sdk/src/odbc/sql_normalize/`:

- `mappings.rs:40` `CONVERT_TYPES` (the `{fn CONVERT}` type map);
- `mappings.rs:101` `top_rewrite` (`SELECT TOP n` → `FETCH FIRST n ROWS ONLY`);
- `mappings.rs:190` `normalize_core` (the one-pass escape/bracket/`COUNT_BIG`
  loop);
- `mappings.rs:293` `rewrite_count_big` (`COUNT_BIG` → `CAST(COUNT(...) AS
  BIGINT)`);
- `mappings.rs:386` `map_escape` (the `{d}`, `{t}`, `{ts}`, `{interval}`,
  `{oj}`, `{fn}` escape chain);
- `mappings.rs:70` `normalize_units` and `mappings.rs:83` `normalize_ansi`
  (the two entry points);
- `engine.rs:136` `bracket_starts_identifier`, `engine.rs:192`
  `skip_bracketed`, `engine.rs:246` `push_bracket_identifier`, and
  `engine.rs:119` `starts_construct` (the scanner's bracket-identifier rule);
- `mod.rs:11-12` module declarations.

The FFI calls the free functions directly: `ffi/statement.rs:664`
`normalize_ansi_statement` and `:673` `normalize_wide_statement`, called from
`SQLExecDirect` (`:733`), `SQLExecDirectW` (`:801`), `SQLPrepare` (`:959`),
and `SQLPrepareW` (`:1035`); `ffi/connection.rs:1263` and `:1376` in
`SQLNativeSql`/`SQLNativeSqlW`; imports at `statement.rs:35` and
`connection.rs:17`.

The design tension (ARC062 / S2): the host is dialect-agnostic, yet it
unconditionally applies T-SQL rewrites. The bracket rewrite in particular hits
every dialect (ARC052): a PostgreSQL or ANSI application's `[` is treated as a
T-SQL delimited identifier. Stage 2 removed the capability bit, so a sidecar
that wants raw text or its own dialect handling has no way to ask for it.

The project owner directed on 2026-12-18 that the input dialect may be any ODBC
dialect (T-SQL/ODBC, PostgreSQL/ODBC, ANSI/ODBC), while the target is strict
ANSI/non-ODBC (for example, removing ODBC sequence escapes), and that the host
leave an interface so a later implementation can inject its own SQL
parser/translator.

## Decision

### 1. Normalize to strict ANSI/non-ODBC by default, with a sidecar opt-out

Every SQL-bearing host entrypoint (`SQLExecDirect`/`SQLExecDirectW`,
`SQLPrepare`/`SQLPrepareW`, `SQLNativeSql`/`SQLNativeSqlW`, and any future path
that forwards SQL text) runs the same pipeline: validate and decode the input,
then either normalize to strict ANSI/non-ODBC or forward the raw text when the
connected sidecar advertised `HelloResponse.supports_raw_sql`.

- **Default (bit absent or false): normalized.** The sidecar opts out by
  advertising `supports_raw_sql = true`.
- **Raw mode skips the rewrites and translator, not the encoding validation.**
  ANSI input is still decoded `CP_ACP` strictly (`SQL_ERROR`/`22018` on invalid
  bytes, no request); the wide wire entrypoints still reject a lone surrogate
  (`SQL_ERROR`/`22018`, no request); `SQLNativeSqlW` still preserves lone
  surrogates. Raw mode forwards the decoded text unchanged. The `22018` choice
  is a host decision: the reference is silent on statement-text encoding (ADR
  0017 §2), and the reference defines `22018` as "Invalid character value for
  cast specification" (SQLPrepare/SQLExecDirect SQLSTATE tables).
- **`SQLNativeSql`/`SQLNativeSqlW` return the text the host would put on the
  wire**: normalized strict ANSI in the default mode, raw in the opt-out mode.
  They stay host-local with no round trip. The reference describes
  `SQLNativeSql` as returning the SQL string as modified by the driver,
  including the driver's target-dialect translation; the host-local normalized
  return (not the sidecar's final target-dialect SQL) is a documented deviation,
  as ADR 0017 §4 recorded.
- **The target is strict ANSI/non-ODBC.** Every ODBC escape with an ANSI form
  is removed: `{d}`, `{t}`, `{ts}`, `{fn}`, `{oj}`, and `{interval}`. `{call}`
  and `{guid}` have no ANSI form and remain pass-through, sidecar-owned (ADR
  0017 §3). `{escape 'c'}` is pass-through because translating it requires
  rewriting the associated `LIKE` predicate into an `ESCAPE` clause (ADR 0017
  §3), not because it has no ANSI form. The host never rejects a statement
  because it does not parse; text the profile does not recognize passes through
  unchanged.
- **The `tsql` profile's `{fn CONVERT}` map is the ADR 0017 §3 table.** The
  reference's full `data_type` list also includes `SQL_TINYINT`, `SQL_GUID`,
  and the `SQL_INTERVAL_*` types; those pass through unchanged in the `tsql`
  profile (`SQL_TINYINT` and `SQL_GUID` have no ANSI form; the interval types
  are deferred to a follow-up profile). The signed interval form
  (`{interval -'1' DAY}`) also passes through unchanged in the `tsql` profile
  (conservative; a follow-up may handle the optional sign).

### 2. Input dialect profiles

The input dialect is selected by a new driver-key value `SqlDialect`:

| Value | Profile | Rewrites |
|---|---|---|
| `tsql` (default) | T-SQL/ODBC | The current T-SQL/ODBC mappings as one `Rewrite`: bracketed identifiers, `TOP`, `COUNT_BIG`, and the ODBC escapes. |
| `postgres` | PostgreSQL/ODBC | The shared ODBC escape rewrite; PostgreSQL-specific rewrites or an injected `SqlTranslator` land in follow-up tasks. |
| `ansi` | ANSI/ODBC | The shared ODBC escape rewrite. |

- The driver key supplies the default; a connection string or DSN may override
  `SqlDialect` for that connection, and the connection resolves its `Normalizer`
  from the effective value. The value is validated at configuration load; an
  unknown value is a configuration error (`IM001` on connect, no request). The
  `IM001` mapping is the repository's configuration convention
  (`odbc-behavior.md`; `sdk/src/error.rs:229-260`), recorded as a documented
  host deviation from the reference's `IM001` definition ("Driver does not
  support this function").
- The default `tsql` profile's output is byte-identical to today's normalizer
  (a golden test proves it), so the mock and sample catalogs need no rekeying
  in stage 1.
- ARC052 remains for the default `tsql` profile: a PostgreSQL/ANSI application
  that does not set `SqlDialect` still gets the T-SQL bracket rewrite. A
  PostgreSQL/ANSI application selects `SqlDialect=postgres`/`ansi`, or the
  sidecar opts out with `supports_raw_sql`. Flipping the default is a separate
  decision.
- When the sidecar advertises `supports_raw_sql`, the host forwards raw text
  and the profile is not applied; the `SqlDialect` value is still validated at
  configuration load.
- The capture corpus stays ANSI/ODBC; only the host output target changes.

### 3. The `Rewrite` trait and `Normalizer` seam

`sdk/src/odbc/sql_normalize/` gains the seam. The seam is crate-internal
(`pub(crate)`), not a C ABI export and not a stability promise; the existing
public `mappings::normalize_units`/`mappings::normalize_ansi` remain as thin
wrappers over `Normalizer::for_dialect(SqlDialect::Tsql)` for the mock, the
fuzz target, and the module tests.

```rust
/// Whether the host normalizes or forwards raw text (sidecar opt-out).
pub(crate) enum Mode { Normalized, Raw }

/// One conservative rewrite pass over a scanned SQL text.
pub(crate) trait Rewrite: Send + Sync {
    fn name(&self) -> &'static str;
    fn rewrite(&self, text: &SqlText<'_>) -> Vec<u16>;
}

/// The scanned view shared by rewrites: code units, preserved-construct
/// tokens, and the brace/paren match table.
pub(crate) struct SqlText<'a> {
    pub units: &'a [u16],
    pub tokens: &'a [Token],
    pub table: &'a [usize],
}

/// An injected parser/translator for a dialect that needs more than
/// conservative rewrites.
pub(crate) trait SqlTranslator: Send + Sync {
    fn name(&self) -> &'static str;
    /// Translate one statement to strict ANSI/non-ODBC. `None` means the
    /// translator does not recognize the text; the host passes it through
    /// unchanged (never rejects).
    fn translate(&self, text: &str) -> Option<String>;
}

/// The scanner's dialect-specific preserved constructs.
pub(crate) struct ScanRules { pub bracket_identifiers: bool }

/// A dialect profile: ordered rewrites, an optional translator, and the
/// scanner rules.
pub(crate) struct DialectProfile { /* name, rewrites, translator, scan_rules */ }

/// The host's single normalization entry point.
pub(crate) struct Normalizer { /* DialectProfile */ }

impl Normalizer {
    pub(crate) fn for_dialect(dialect: SqlDialect) -> Self;
    pub(crate) fn from_profile(profile: DialectProfile) -> Self;
    pub(crate) fn normalize_units(&self, units: &[u16], mode: Mode) -> Vec<u16>;
    pub(crate) fn normalize_ansi(&self, bytes: &[u8], mode: Mode) -> Option<String>;
}
```

- `Normalizer` owns a `DialectProfile`: an ordered list of `Rewrite`s, an
  optional `SqlTranslator`, and `ScanRules`. It is the single entry point for
  ANSI and wide normalization, replacing the direct
  `mappings::normalize_ansi`/`mappings::normalize_units` calls at the FFI call
  sites. `Mode::Raw` skips the rewrites and translator and returns the decoded
  text unchanged; `Mode::Normalized` runs the profile.
- The pipeline scans once with the profile's `ScanRules`, runs each `Rewrite`
  in registration order (each receives the scanned view of the current text; a
  rewrite that changes the text is re-scanned for the next one), then, when a
  `SqlTranslator` is present and the text is valid UTF-16, converts to `String`
  and calls `translate`; `Some(translated)` replaces the text and `None` passes
  it through. A lone surrogate skips the translator and keeps the rewrite
  output.
- Invariants (carried from ADR 0017 §2): string literals, double-quoted
  identifiers, comments, and `?` markers are preserved; the dialect profile
  may add preserved constructs (the T-SQL/ODBC profile sets
  `ScanRules { bracket_identifiers: true }` and adds bracketed identifiers with
  the `bracket_starts_identifier` rule); no rejection; idempotent; recursive
  rewrites are capped at `MAX_ESCAPE_DEPTH` (64). Rewrites in a profile must be
  disjoint (a later rewrite must not produce text an earlier rewrite would
  change) and idempotent; the profile's idempotence is a tested property
  (golden idempotence cases).
- The current T-SQL/ODBC mappings (`map_escape`, `CONVERT_TYPES`,
  `top_rewrite`, `rewrite_count_big`, `normalize_core`, and the bracket
  identifier rewrite) become one `Rewrite` implementation (`TsqlOdbcRewrite`),
  not hard-coded branches in `normalize_core`/`map_escape`. The shared scanner
  becomes dialect-neutral: bracketed identifiers move out of the shared
  scanner into the T-SQL/ODBC profile (`ScanRules`), so a non-T-SQL profile
  leaves `[...]` unchanged.
- The host marker scanner (`sdk/src/odbc/parameters.rs`) uses the same
  `DialectProfile` preserved-construct rules as the normalizer, so
  `SQLNumParams` and normalization agree. The sidecar marker parsers are
  sidecar-owned and follow the profile they serve (the mock and the three
  samples use the default `tsql` profile); the non-T-SQL behavior is
  documented in `docs/sidecar-guide.md` §5b.
- The FFI call sites (`statement.rs:664,673,733,801,959,1035`;
  `connection.rs:1263,1376`) call the connection's `Normalizer` instead of
  `mappings::normalize_ansi`/`normalize_units`. The environment owns the
  default `Normalizer` built from the resolved driver key's `SqlDialect`; a
  connection with a `SqlDialect` override resolves its own `Normalizer` from
  the effective value. The sidecar's `supports_raw_sql` capability selects
  `Mode::Raw` versus `Mode::Normalized`.
- Plumbing: `sdk/src/config.rs:63-76,413-430,748-818` (the `SqlDialect` key,
  the connection-string/DSN override, and a new `ConfigError` variant),
  `sdk/src/odbc/handles/env.rs:39-56,143-164,288-292` (the environment's
  `Normalizer` and `supports_raw_sql` accessor), and `sdk/src/sidecar.rs:99,255-262,831`
  (the capability storage and handshake).
- A later implementation injects its parser/translator by implementing
  `SqlTranslator` (or adding a `Rewrite`) and registering it in a
  `DialectProfile` through `Normalizer::from_profile`; the fake-translator test
  lives inside the `flex_odbc` crate. No dynamic loading and no new dependency
  in this ADR.

### 4. Capability-bit wire shape

- Additive `HelloResponse` field 17: `bool supports_raw_sql = 17;`. True means
  the sidecar accepts the application's raw SQL text and owns dialect
  handling; false or absent means the host normalizes to strict ANSI/non-ODBC
  (the default).
- Field 12 stays reserved and is never reused (`proto/driver.proto:126`).
  Fields 1-11 and 13-16 are in use (16 is `supports_wide_decimal`); 17 is the
  next free number.
- No `PROTOCOL_VERSION` bump. No `HelloRequest` mirror: the host is the only
  normalizer and the sidecar's preference is a response bit, like the
  response-only `supports_wide_decimal` (field 16); the host does not advertise
  normalization.
- proto3 default false means an existing sidecar that does not set the field
  gets the normalized default. Every exhaustive Rust `HelloResponse` struct
  literal adds `supports_raw_sql: false` (`sdk/src/odbc/connect.rs:680-696`,
  `sdk/src/odbc/ffi/env.rs:602-618,659-675,854-870`,
  `sdk/src/odbc/ffi/cancel.rs:444-460`, `sdk/src/ipc/grpc.rs:1358-1374`,
  `crates/flex-odbc-server/src/tests.rs:169-185`,
  `test-harness/src/grpc_conformance.rs:616-633,675-691`,
  `test-harness/src/bin/mock_sidecar/mod.rs:3581-3610`,
  `tools/perf/src/mock/server.rs:342-358`,
  `samples/rust-sample/src/view/response_factory.rs:218-251`); literals using
  `..Default::default()` are unaffected. The C# and Java generated bindings
  default false with no code change for the default.

### 5. Default: normalized

The default when the bit is absent is **normalized**. ADR 0017 §7 stage 2 made
normalization unconditional, so every sidecar built against the current
stage-2 protocol (the mock, the three samples, and out-of-tree version-1
sidecars) expects normalized text. A raw default would break them; the new bit
is an opt-out from the current baseline, not an opt-in to a new behavior. ADR
0017 §7 stage 1's raw default predated normalization; the baseline has flipped.
A pre-stage-2 sidecar that expected raw text was already broken by stage 2 and
is not a supported configuration. The default `tsql` profile's output is
byte-identical to today's normalizer, so the default path is a no-op change for
every existing consumer.

### 6. Dual-path migration and removal criterion

- **Stage 1 — dual path (implementation follow-up).** Add field 17, the seam,
  the `SqlDialect` key, the `tsql` profile as one `Rewrite`, the `SqlTranslator`
  interface (no implementation), and the raw branch. The host normalizes when
  the sidecar does not advertise `supports_raw_sql` and forwards raw when it
  does. Both paths are tested; the harness runs a raw-mode mock sidecar and a
  handshake-negative test proves absent selects normalized and true selects
  raw. Exact-text consumers stay keyed on normalized text; a raw-mode test
  proves raw text reaches the sidecar unchanged. `docs/sidecar-guide.md` §5b is
  updated to the new contract.
- **Removal criterion.** Remove the raw branch and field 17 at the first
  release review after the `SqlDialect` profiles for T-SQL/ODBC,
  PostgreSQL/ODBC, and ANSI/ODBC have shipped and no supported sidecar (the
  mock, the three samples, or a documented out-of-tree sidecar) advertises
  `supports_raw_sql`. The project owner makes the removal decision; if a
  supported sidecar advertises `supports_raw_sql`, the bit stays until that
  sidecar migrates. The end state is unconditional strict ANSI/non-ODBC
  normalization; field 12 stays reserved and field 17 becomes reserved on
  removal. The raw branch is the required sidecar opt-out and is exercised by
  the raw-mode mock and the handshake-negative test.
- No `PROTOCOL_VERSION` bump in either stage.

### 7. Test corpus

The follow-up implementation must satisfy:

- A golden table of input dialect → strict ANSI/non-ODBC output for
  T-SQL/ODBC, PostgreSQL/ODBC, and ANSI/ODBC inputs, including the current §3
  mappings as the `tsql` profile and ODBC escape removal for every profile.
- Idempotence; negative cases (unterminated literals/identifiers/comments,
  unrecognized constructs, `?` inside brackets, non-plain `TOP`,
  schema-qualified/`OVER`-windowed `COUNT_BIG`, empty argument list, words
  inside literals/comments/identifiers); pass-through cases; wide/ANSI encoding
  (`CP_ACP` strict decode, lone surrogates, `SQLNativeSqlW`); the depth cap;
  bracket context (ARC052: `[...]` is a T-SQL/ODBC rewrite, not a shared scanner
  rule; a non-T-SQL profile leaves it unchanged).
- The captured Power BI Import and DirectQuery corpus replayed through the
  normalizer. The capture corpus stays ANSI/ODBC; only the host output target
  changes.
- Dual-path tests (raw and normalized), a handshake-negative test, and
  capability-bit tests; `SQLNativeSql`/`SQLNativeSqlW` in both modes;
  `SqlDialect` configuration validation tests; `SQLNumParams` marker counting
  consistent with the profile's preserved constructs.
- Injected parser/translator seam tests inside the `flex_odbc` crate: a fake
  `SqlTranslator` proves injection through `Normalizer::from_profile`,
  replacement, and pass-through on `None`.
- Mock and three-sample catalog tests keyed on the normalized text; exact-text
  consumers rekeyed if the default output ever changes.

The corpus is a contract for the follow-up implementation, not implemented in
this ADR task.

### 8. Effect on the mock and the three samples

- **Mock** (`test-harness/src/bin/mock_sidecar/mod.rs`): the hello response
  sets `supports_raw_sql: false` (the default); a new raw-mode mock mode
  advertises `supports_raw_sql: true` for the dual-path and handshake-negative
  tests. `REPLAY_CASES` and `GOLDEN_CASES` stay keyed on normalized text. The
  `normalize_units` tests at `:5774`, `:7402`, `:7435`, `:7454`, and `:7487`
  stay on the public `mappings::normalize_units`/`normalize_ansi` wrappers (the
  mock is a separate crate and cannot name the `pub(crate)` `Normalizer`).
- **Rust sample**: the hello response builder is
  `samples/rust-sample/src/view/response_factory.rs:218-251` (adds
  `supports_raw_sql: false`); the catalog references are
  `samples/rust-sample/src/backend/csv_backend.rs:131`, `:914-925`, and
  `src/model/query_normalizer.rs:3-6` (whitespace/case fold, unchanged).
- **C# sample**: the hello response builder is
  `samples/csharp-sample/src/View/ResponseFactory.cs:178` (the generated
  binding defaults false, no code change); the catalog reference is
  `samples/csharp-sample/src/Backend/CsvBackend.cs:96` and
  `src/Model/QueryNormalizer.cs:4`.
- **Java sample**: the hello response builder is
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/view/ResponseFactory.java:144`
  (the generated binding defaults false, no code change); the catalog
  references are
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/model/QueryNormalizer.java:8-12`,
  `backend/H2Backend.java:618-639`, `model/EscapeCatalog.java`,
  `backend/WireBackend.java`, and `model/QueryCatalog.java`. H2 executes the
  host-normalized strict ANSI text.
- `docs/sidecar-guide.md` §5b (`:483-605`) is updated to the new contract:
  strict ANSI/non-ODBC target, the `supports_raw_sql` opt-out, the dialect
  profiles, and the `SqlDialect` key.

### 9. Effect on ADR 0017

ADR 0017 is superseded; its sections carry forward as follows:

- **§1 (unconditional normalization):** replaced. Normalization is the default,
  with the `supports_raw_sql` opt-out; the target is strict ANSI/non-ODBC.
- **§2 (conservative rules):** carried forward except the bracketed-identifier
  preservation rule, which becomes profile-specific (T-SQL/ODBC only).
- **§3 (mapping table):** carried forward as the `tsql` profile; the ODBC
  escape removal is shared across profiles; `{call}`, `{escape}`, and `{guid}`
  remain pass-through.
- **§4 (`SQLNativeSql`):** carried forward, amended to return raw text when
  the sidecar opted out.
- **§5 (protocol contract):** carried forward, amended with field 17 and the
  strict ANSI/non-ODBC target; field 12 stays reserved.
- **§6 (test corpus):** carried forward and extended with the dialect
  profiles, dual path, seam, and injected translator tests.
- **§7 (migration):** replaced by §6 of this ADR; stage 2's unconditional
  state becomes the default, not the only path.

## Consequences

- The host gains a `Rewrite`/`Normalizer` seam and a `SqlTranslator` interface;
  the `tsql` profile stays one pass, so the cost is unchanged for the default
  path.
- Existing sidecars built against the stage-2 protocol keep working unchanged:
  the default is normalized and the `tsql` profile's output is byte-identical
  to today's.
- The mock and the three samples add the `supports_raw_sql: false` field to
  their hello responses (Rust struct literals; C#/Java default false); the raw
  path is exercised by a mock mode and a handshake-negative test.
- `docs/sidecar-guide.md` §5b and the wire rule carry the new contract (#876).
- A sidecar that opts out receives raw application SQL and owns its own
  dialect handling; the host makes no guarantee about that text.
- ARC052 remains for the default `tsql` profile until the default flips or the
  application selects a non-T-SQL profile.

## Alternatives considered

- **Status quo (unconditional T-SQL normalization).** Rejected: it forces
  T-SQL rewrites on every dialect (ARC052) and gives a sidecar no opt-out.
- **Sidecar-owned T-SQL handling only.** Rejected: it duplicates the same work
  in every sidecar and leaves the dialect fragmented (ADR 0017).
- **A full AST parser now.** Rejected: the conservative seam is sufficient for
  the known constructs and safer for text it does not understand; a parser can
  be injected later through `SqlTranslator`.
- **Per-driver-key opt-in to normalization.** Rejected by the project owner in
  ADR 0017; the opt-out is a sidecar capability, not a driver key.
- **No capability bit (unconditional strict ANSI).** Rejected: a sidecar that
  wants raw text or its own dialect handling has no way to ask for it.
- **Raw default.** Rejected: it breaks every sidecar built against the stage-2
  protocol that expects normalized text; the opt-out preserves the current
  baseline.
- **An enum capability field for the input dialect.** Rejected for now: the
  input dialect is a host configuration value (`SqlDialect`), and the bool
  opt-out is the only wire change needed; a future dialect capability can be
  added additively if the sidecar must choose the profile.
- **A dialect-neutral default profile.** Rejected for now: it would change the
  default output and break the mock and sample catalogs; the default stays
  `tsql` and the non-T-SQL profiles are opt-in.

## Follow-ups

- Implementation landed in #876: the `Rewrite`/`Normalizer` seam,
  `HelloResponse` field 17, the `SqlDialect` key (driver key plus
  connection-string/DSN override), the `tsql` profile as one `Rewrite`, the
  `SqlTranslator` interface, the raw branch, the exhaustive Rust
  `HelloResponse` literals, the mock/sample hello responses, the tests, and the
  `docs/sidecar-guide.md` §5b update. #879 landed the ANSI/ODBC profile.
- Remaining dialect profile tasks: the PostgreSQL/ODBC rewrite and an injected
  parser/translator implementation.
- `docs/deferred/open.md`: `ARC043-sql-normalization-seam-adr` is
  resolved (2026-12-24).
- The owner approved this ADR on 2026-12-24; Status is `Accepted`.
