# Java H2 backend bootstrap (Phase 0, task `java-h2-bootstrap`)

The Java sample gains `dev.flexconnect.odbc.backend.H2Backend`: a lazily
constructed named in-memory H2 database with lower-cased identifiers and a
`dbo` schema, seeded once per instance from the same `customers.csv` and
`orders.csv` fixture the CSV samples read. JDBC (`java.sql`, `DriverManager`)
is confined to this one production class. The backend is not wired into
`GrpcOptions` and the shipped default stays CSV in this slice.

No capture and no host, wire, SDK, scenario, baseline, mock, or proto behavior
changes. Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`,
`sdk/`, `proto/`, or `test-harness/` changes, and no `src/main` file is edited
by this fixture.

## Reference

- No ODBC reference page applies. This is sample-internal Java bootstrap inside
  the Java sidecar: it opens and seeds a database, not an ODBC entrypoint, and
  no SQLSTATE surface or wire message changes. The Microsoft ODBC
  Programmer's Reference is not fetched because ADR 0015 §2 and ADR 0018 §7 own
  the behavior; the reference has no rule about a sample's internal storage.
- Governing contract: ADR 0015 §2 (H2 conformance profile, metadata stays
  catalog-owned), `docs/adr/0015-sample-implementations-and-conformance-tiers.md`,
  and ADR 0018 §7 (the `java-h2-*` phase row), `docs/adr/0018-connection-factory-seam.md`.
- Scheduling: `docs/archive/deferred.md`, the "2026-12-13 — Java epic — scheduled"
  entry (H2 implementing the seam with JDBC confined to the backend).
- Prior fixture: `docs/test-specs/phase-0/java-csv-backend-seam.md` (the
  production seam and controller construction this backend will later join).

## Reference digest

Verbatim from ADR 0015 §2, the H2 profile bullet:

```text
- H2 runs as a named in-memory database with lower-cased identifiers and a
  `dbo` schema, seeded at startup from `test-data/customers.csv` and
  `test-data/orders.csv`, the same fixture the CSV samples read. Loading is
  lazy, once per accepted channel, as the CSV samples already do. Quoted
  identifiers remain case-sensitive, so the catalog emits them exactly as
  captured.
```

Verbatim from ADR 0015 §2, the metadata-ownership bullet:

```text
- The checked-in `ColumnCatalog`/`ResultSchema` model remains the source of
  result metadata and the catalog functions. The backend does **not** derive
  metadata from JDBC: H2's type names, sizes, and `INFORMATION_SCHEMA` rows do
  not reproduce the captured SQL Server-shaped baselines.
```

Verbatim from ADR 0018 §7, this slice's phase row:

```text
| `java-h2-*` | H2 bootstrap, normalized ANSI query path, procedures and escapes, all behind the seam with JDBC confined to the backend |
```

The digest is silent on the concrete DDL, the JDBC URL, and seed binding; the
settled design below pins them, and the fixture is the oracle for the seeded
values. No capture or reference ambiguity is involved.

## Scenario

All scenarios are in-process JUnit 5 tests in
`samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/H2BackendTest.java`
(package `dev.flexconnect.odbc.backend`). Verification uses only `java.sql` and
`DriverManager`; no `org.h2.*` import, so the fixture compiles before the H2
dependency exists. Every backend and JDBC connection is closed
(try-with-resources for `java.sql.Connection`; `finally` for `H2Backend`,
whose pinned API is a plain `close()`, not an `AutoCloseable` contract).

| # | Scenario | What it proves |
|---|---|---|
| 1 | `loadCreatesTheSchemaAndBothTables` | `H2Backend.load(TestData.dataDir())` opens a database with schema `dbo`, tables `customers` and `orders`, and 6/7 seeded rows; `close()` is idempotent |
| 2 | `identifiersAreFoldedToLowerCase` | unquoted `select` from `dbo.customers` resolves; stored schema/table/column names are lower-case in `INFORMATION_SCHEMA`; the URL carries `DATABASE_TO_LOWER=TRUE` and no `DB_CLOSE_DELAY` |
| 3 | `quotedIdentifiersStayCaseSensitive` | `"customer_id"` resolves; `"CUSTOMER_ID"` and table `"Customers"` raise `SQLException` |
| 4 | `seedMatchesTheCsvFixture` | exact first-row values for `customers` (1/Alice/US/2023-01-15 10:30:00/5000.00/true/4.5) and `orders` (1001/1/120.50/2024-01-02 13:00:00/0.05/3/true) |
| 5 | `eachLoadIsAnIndependentDatabase` | two `load` calls have different URLs; a row inserted into one is not visible in the other; `close()` drops the in-memory database |
| 6 | `loadReportsTheSameFixtureErrorsAsTheCsvSource` | `load(Path)` on a missing directory throws `IllegalStateException` naming `customers.csv`; a malformed CSV throws `IllegalArgumentException` naming `2023-02-31` |
| 7 | `jdbcStaysConfinedToTheH2Backend` | every `java.sql`/`DriverManager` reference in `src/main/java` lives only in `backend/H2Backend.java` |

Scenario 6 also carries `loadFromEnvironmentRequiresTheVariable` (the unset/blank
`FLEX_ODBC_SAMPLE_DATA` contract). Java cannot mutate its own process
environment, so the test runs only when the variable is unset or blank and is
assumption-skipped when the environment supplies a value; the `load(Path)`
tests are the deterministic oracle for the shared fixture-error behavior.

## Expected outcomes

| Scenario | Expected |
|---|---|
| 1 | `information_schema.schemata` has one row with `schema_name = 'dbo'`; `information_schema.tables` for `dbo` is `[customers, orders]`; `select count(*)` is 6 and 7; a second `close()` throws nothing |
| 2 | stored table names `customers`/`orders` and customer column names `customer_id, name, country, created_at, credit_limit, active, rating` are all lower-case; unquoted count is 6; URL starts `jdbc:h2:mem:flex_odbc_`, contains `database_to_lower=true`, and does not contain `db_close_delay` |
| 3 | `select count(*) from dbo.customers where "customer_id" > 0` is 6; `select "CUSTOMER_ID" ...` and `select ... from dbo."Customers"` each throw `SQLException` |
| 4 | counts 6 and 7; customer 1 is `1, Alice, US, 2023-01-15T10:30, 5000.00, true, 4.5`; order 1001 is `1001, 1, 120.50, 2024-01-02T13:00, 0.05, 3, true` (decimal via `BigDecimal.compareTo`, timestamp via `getObject(LocalDateTime.class)`) |
| 5 | `first.url() != second.url()`; after inserting customer 99 into `first`, `first` counts 7 and `second` counts 6; after `first.close()`, a new connection to `first.url()` sees no `dbo.customers` (`SQLException`) |
| 6 | missing directory: `IllegalStateException` whose message contains `customers.csv`; bad date: `IllegalArgumentException` whose message contains `2023-02-31`; unset env: `IllegalStateException` with message `FLEX_ODBC_SAMPLE_DATA is not set` (assumption-guarded) |
| 7 | the only file containing `java.sql`/`DriverManager` is `backend/H2Backend.java`; the scan reports an empty violation list and the class exists |

The Java tests are the oracle; no capture, mock, SQL Server baseline, or ODBC
reference is involved. `test-data/expected/*` is untouched.

## Test pin (normative)

1. **Class and API.** Add
   `samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/H2Backend.java`,
   `public final class H2Backend` in package `dev.flexconnect.odbc.backend`:
   - `public static H2Backend loadFromEnvironment()` reads
     `FLEX_ODBC_SAMPLE_DATA` by delegating to
     `CsvDataSource.loadFromEnvironment()`; unset/blank throws
     `IllegalStateException` with the existing
     `FLEX_ODBC_SAMPLE_DATA is not set` message.
   - `public static H2Backend load(Path directory)` loads `SampleData` via
     `CsvDataSource.load(directory)`, opens one named in-memory H2 database,
     creates schema `dbo`, creates `dbo.customers` and `dbo.orders`, inserts
     every row once, and keeps the `java.sql.Connection` open for the
     instance's life.
   - `public String url()` returns the JDBC URL (a `String`; no `java.sql` type
     in the public API).
   - `public void close()` is idempotent and closes the connection; the
     in-memory database then disappears.
2. **Dependency and URL.** `pom.xml` gains the pinned H2 dependency
   `com.h2database:h2` `2.3.232` (declared once as an `<h2.version>` property,
   mirroring `<protobuf.version>`/`<grpc.version>`) so the driver is on the
   test runtime classpath. The URL is
   `jdbc:h2:mem:flex_odbc_<unique>;DATABASE_TO_LOWER=TRUE` with a
   per-instance unique name, user `sa`, empty password. Do **not** add
   `DB_CLOSE_DELAY=-1`: the held connection keeps the database alive and
   `close()` drops it.
3. **DDL (unquoted, folded to lower case).** Matching `ColumnCatalog`:
   - `dbo.customers(customer_id INTEGER NOT NULL, name VARCHAR(64) NOT NULL, country VARCHAR(2) NOT NULL, created_at TIMESTAMP(3) NOT NULL, credit_limit DECIMAL(10,2) NOT NULL, active BOOLEAN NOT NULL, rating DOUBLE PRECISION NOT NULL)`
   - `dbo.orders(order_id INTEGER NOT NULL, customer_id INTEGER NOT NULL, revenue DECIMAL(10,2) NOT NULL, order_ts TIMESTAMP(3) NOT NULL, discount_rate DOUBLE PRECISION NOT NULL, quantity INTEGER NOT NULL, paid BOOLEAN NOT NULL)`
4. **Seed fidelity.** `DecimalValue` binds as
   `BigDecimal.valueOf(unscaled, scale)`; `TimestampValue` binds as
   `LocalDateTime.of(year, month, day, hour, minute, second, nanosecond)` into
   `TIMESTAMP(3)`; boolean into `BOOLEAN`; ids/quantity into `INTEGER`.
   The fixture is 6 customers (7 CSV lines including the header) and 7 orders
   (8 lines including the header).
5. **Lazy once per channel.** `load`/`loadFromEnvironment` is the per-channel
   construction point, mirroring `CsvBackend.loadFromEnvironment()`. This slice
   does **not** wire H2 into `GrpcOptions` and adds no CLI flag; routing and
   the default flip are `java-h2-default-flip`.
6. **JDBC confinement.** `java.sql` and `DriverManager` appear only in
   `backend/H2Backend.java`. No `java.sql` type appears in a seam signature,
   `SidecarBackend`, `data/`, `model/`, `controller/`, `server/`, or `view/`.
   The static source-scan test enforces this deterministically from the Maven
   module basedir.
7. **Quoted identifiers.** `DATABASE_TO_LOWER=TRUE` folds unquoted DDL, so
   unquoted names resolve and quoted `"customer_id"` matches the stored name,
   while quoted `"CUSTOMER_ID"` and `"Customers"` are not found.
8. **Unchanged and green.** `CsvBackendTest`, the seam parity and golden tests,
   `RequestRouterTest`, `ConnectionPolicyTest`, `AttributePolicyTest`, and all
   server tests stay unchanged and green.

This fixture is test-first. Until `task-coder` adds the dependency and the
`H2Backend` class, test compilation fails only on the missing `H2Backend`
symbols described under Acceptance commands; no other source change is
required by these tests.

## Replay plan

- `DriverApi` methods needed: none new; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario is an in-process JUnit test,
  so none carries a `ScenarioDefinition` `replay` / `portability` value.
  Classification for all 7 scenarios is `n/a` (not `flex`, not `portable`, not
  `dm`, not `server`); nothing enters the golden replay set or
  `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none; no `docs/archive/deferred.md` entry
  is written by this fixture.
- Per-scenario outcome: scenarios 1-7 run green in process after
  implementation. Scenario 6's `loadFromEnvironmentRequiresTheVariable` is
  green when the variable is unset and assumption-skipped when the environment
  supplies it; the `load(Path)` assertions are the deterministic oracle.
- Assertions: the Java tests are the oracle; no capture, mock, SQL Server
  baseline, or ODBC reference is involved. `test-data/expected/*` is untouched.
- Every existing flex/portable scenario in the repository stays green; this
  task adds none.

## Acceptance commands

Run from the lane worktree root in PowerShell:

```powershell
mvn -B -q -f samples\java-sample\pom.xml test-compile
mvn -B -q -f samples\java-sample\pom.xml test
```

Before `task-coder` lands the dependency and class, only the first command
runs, and it must fail solely on the missing `H2Backend` symbols. The fixture
was captured in exactly this state (one missing class at the helper declaration
and class/variable misses at each use, nothing else):

```text
[ERROR] H2BackendTest.java:[38,39] cannot find symbol: class H2Backend
[ERROR] H2BackendTest.java:[69,9] cannot find symbol: class H2Backend
[ERROR] H2BackendTest.java:[69,29] cannot find symbol: variable H2Backend
[ERROR] H2BackendTest.java:[87,9] cannot find symbol: class H2Backend
[ERROR] H2BackendTest.java:[87,29] cannot find symbol: variable H2Backend
[ERROR] H2BackendTest.java:[114,9] cannot find symbol: class H2Backend
[ERROR] H2BackendTest.java:[114,29] cannot find symbol: variable H2Backend
[ERROR] H2BackendTest.java:[130,9] cannot find symbol: class H2Backend
[ERROR] H2BackendTest.java:[130,29] cannot find symbol: variable H2Backend
[ERROR] H2BackendTest.java:[171,9] cannot find symbol: class H2Backend
[ERROR] H2BackendTest.java:[171,27] cannot find symbol: variable H2Backend
[ERROR] H2BackendTest.java:[172,9] cannot find symbol: class H2Backend
[ERROR] H2BackendTest.java:[172,28] cannot find symbol: variable H2Backend
[ERROR] H2BackendTest.java:[206,19] cannot find symbol: variable H2Backend
[ERROR] H2BackendTest.java:[220,23] cannot find symbol: variable H2Backend
[ERROR] H2BackendTest.java:[236,13] cannot find symbol: variable H2Backend
```

`src/main` compiles and checkstyle passes in that state (the failure is in
`testCompile`, after `validate` and `compile`). After implementation, both
commands pass.

## Conflicts / pending

- **Wiring and default flip are later.** This slice adds the class and the
  dependency only. `GrpcOptions` does not construct an `H2Backend`, the shipped
  default stays CSV, and no CLI flag is added; that is `java-h2-default-flip`
  (ADR 0018 §7).
- **Query execution, procedures, and escapes are later.** This slice only
  bootstraps and seeds. Normalized ANSI query execution, `CREATE ALIAS`
  procedures, and the sidecar-owned `{call}`/`{escape}`/`{guid}` results are
  later `java-h2-*` slices (ADR 0015 §2).
- **Environment-variable error path.** Java cannot mutate its own process
  environment, so the unset/blank `FLEX_ODBC_SAMPLE_DATA` assertion is
  assumption-guarded and skipped when the environment supplies a value; the
  message contract is fixed to the `CsvDataSource` text the design delegates
  to. The `load(Path)` fixture-error tests are deterministic.
- **Close, not `AutoCloseable`.** The pinned API is a plain idempotent
  `close()`; the tests close the backend in `finally` rather than
  try-with-resources, and use try-with-resources for every JDBC connection.
- No SQL Server capture and no ODBC reference ambiguity are involved; ADR 0015
  §2 and ADR 0018 §7 are the normative sources. No capture contradicts
  anything, and `test-data/expected/*` is untouched.
