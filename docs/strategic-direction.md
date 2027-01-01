# Strategic direction: next bets

This page records the options for what to build after the Java/Power BI
milestone and the recommendation among them. It is a decision document, not a
commitment: the tracking items in [`tracking/README.md`](./tracking/README.md)
stay the implementation record, and each bet below becomes a queue task only
once it is accepted.

## Where the project stands

- The host exports 92 entrypoints against ODBC 3.5; phases 0–9 have landed and
  phases 6–7 are in progress with tracked deferred items
  ([`phases.md`](./developer/phases.md), [`odbc-support.md`](./developer/odbc-support.md)).
- Power BI Desktop works end to end against the Rust host and the H2-backed Java
  sidecar, for both Import and DirectQuery
  ([`java-power-bi-demo.md`](./developer/java-power-bi-demo.md)).
- Known framework gaps: `SQLEndTran` is an autocommit no-op, bulk operations and
  the multirow `SQLSetPos` row-operation array are out of scope, asynchronous
  execution is out of scope, and the supported platform is 64-bit Windows only
  (Linux/unixODBC is #4).

## The four directions

The four candidate directions are not four equal choices. They form a
dependency graph: the SDK is the foundation, data sources are the product, client
apps are credibility, and Linux is audience expansion.

| Direction | What it buys | Cost | Risk |
|---|---|---|---|
| **SDK itself** | Transactions, bulk, async, performance, memory bounds | Continuous | Speculative work without a consumer |
| **Client apps** | Compatibility evidence; surfaces SDK gaps | Low per client | Endless certification; no downloadable artifact |
| **Data sources** | A real driver people download; adoption | High per driver | Each driver is a product with its own support burden |
| **Linux** | Data-engineering audience (pyodbc, R, server-side ETL) | High (unixODBC, 32-bit `SQLWCHAR`, packaging, CI) | Large lift before any visible payoff |

Two pairings are coherent:

- **Trino + Linux** targets Linux-first data engineers, the audience that uses
  pyodbc and R and that runs Trino, StarRocks, and Druid. It is the path that
  beats the existing Windows-only Trino driver on its weak axis.
- **Excel/Access + StarRocks** targets the Windows enterprise BI crowd (Power
  BI, Excel, Tableau), which is where the current Windows strength already is.

## Data-source gap analysis

Status is as of late 2025 and must be re-verified before a bet is accepted; the
ODBC driver landscape changes year to year.

| Data source | ODBC status (late 2025) | Fit for flex-odbc | Verdict |
|---|---|---|---|
| **Trino** | `trinodb/trino-odbc` is Apache-2.0 but self-described "partially implemented": Windows-only, Excel/Power BI only, no password auth, no wide-char, Core conformance only "close", low activity | Excellent — SQL engine, strong JDBC, large BI demand | **Best target** |
| **StarRocks** | No native driver; relies on MySQL Connector/ODBC, which has wire-version and CVE problems | Good — SQL, JDBC, large APAC BI use | Strong second |
| **Apache Doris** | Same as StarRocks — MySQL ODBC workaround only | Good — SQL, JDBC | Strong second |
| **Apache Druid** | Only the commercial Simba driver; no OSS option | Decent — Druid SQL, Avatica JDBC, smaller audience | Medium |
| **ClickHouse** | Official, actively maintained (`v1.5.0`, Nov 2025) | — | **No gap** |
| **Apache Pinot** | `startreedata/pinot-odbc-driver` is fairly complete (ODBC 3.x, `W` entrypoints, catalog functions) | — | **No gap** (evidence the model works) |
| **PrestoDB** | No maintained OSS driver, but the project is declining versus Trino | — | Skip unless a customer asks |
| **Arrow Flight SQL** | Apache ships one in `apache/arrow`; Dremio builds it; early and limited | It is a protocol, not a data source | Different play, not a driver gap |
| **NoSQL / SaaS** (DynamoDB, Cosmos DB, Salesforce, Elasticsearch) | Commercial only (Simba/CData) or a bridge | Poor — not SQL engines; needs a SQL layer | Avoid |

### Why Trino is the standout

1. **The gap is explicit and narrow.** The official driver's own README scopes it
   to Excel and Power BI Desktop on Windows and points users to a commercial
   driver for everything else. A cross-platform, full-conformance driver beats
   it on every axis.
2. **One driver covers the lakehouse.** Trino's connectors reach Iceberg, Delta,
   Hudi, S3, Postgres, MySQL, Kafka, and more, so a Trino ODBC driver is
   effectively ODBC for the modern data lake rather than one database.
3. **It is nearly a drop-in from what exists.** The Java sample's H2 backend
   swaps for the Trino JDBC driver and the router, seam, and server stay.

## Recommendation

1. **Client probe (one to two weeks).** Run Excel or Access plus one developer
   tool (SSMS, Azure Data Studio, or DBeaver) against the current driver. This
   is cheap, finds SDK gaps such as the `SQLEndTran` and `SQLSetPos` holes while
   the code is fresh, and produces compatibility evidence for the README. Record
   anything not fixed in [`tracking/items/`](./tracking/items/); do not turn it into a
   certification project.
2. **`flex-odbc-trino` on Windows, as the flagship.** A Java sidecar over the
   Trino JDBC driver, with the framework pinned by version. This is the
   adoption engine.
3. **Linux/unixODBC (#4), as the fast follow.** This is what makes the Trino
   driver competitive with, and better than, the Windows-only incumbent.
4. **SDK hardening stays continuous and consumer-driven.** The memory and
   performance queue keeps moving; the flagship driver pulls feature work
   forward instead of guessing at it.

The caution: do not build many drivers. Each is a product with its own auth,
type mapping, dialect, and support burden. The framework's moat is that anyone
can build a driver with it, so one flagship plus a strong sidecar developer
experience beats five half-maintained drivers. That is also why the narrow
official Trino driver is an opening: the community needs a real one, and
offering a better implementation back to the Trino project is strong visibility
for the framework.

## When to choose differently

If the priority is Windows enterprise BI rather than Linux data engineering,
flip the order: StarRocks or Doris plus client testing first, and Linux later.
The strongest single bet remains Trino on the current framework with Linux as
the follow-through.

## Decision points

- **Trino versus StarRocks/Doris.** Trino has the clearer gap and the lakehouse
  reach; StarRocks/Doris have the larger enterprise-BI install base but a
  "good enough" MySQL ODBC workaround today.
- **Linux timing.** Linux is the differentiator against the incumbent Trino
  driver, so it should follow the flagship rather than wait for a separate epic.
- **Upstream offer.** Decide whether to offer the finished Trino driver to the
  Trino project or keep it under the flex-connect organization. The naming and
  trademark question favors a clean-room driver under the project's own name
  until an invitation exists.

## Sources

- [trinodb/trino-odbc](https://github.com/trinodb/trino-odbc)
- [ClickHouse ODBC driver](https://github.com/ClickHouse/clickhouse-odbc)
- [startreedata/pinot-odbc-driver](https://github.com/startreedata/pinot-odbc-driver)
- [Apache Arrow Flight SQL ODBC](https://github.com/apache/arrow/tree/main/cpp/src/arrow/flight/sql/odbc)
- [Simba Druid ODBC](https://insightsoftware.com/drivers/apache-druid-odbc/)
- [Apache Doris Power BI and ODBC docs](https://doris.apache.org/docs/4.x/connection-integration/data-integration/powerbi/)
- [StarRocks MySQL protocol issue #57092](https://github.com/StarRocks/starrocks/issues/57092)
