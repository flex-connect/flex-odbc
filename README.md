# 🚀 Flex-ODBC: High-Performance Polyglot Driver Framework

**Flex-ODBC** is a modern, high-performance framework and SDK for building native ODBC drivers. By decoupling the platform ODBC API from your database logic, it lets a sidecar implementer build a fully functional driver in **C#, Java, Rust, or any language** without touching a single line of raw Win32/ODBC boilerplate.

The host layer is written in Rust: safe handle management, bounded message decoding, and panic containment at the C ABI boundary.

The repository serves two audiences:

- **Sidecar implementers** who use flex-odbc as an SDK and implement their own ODBC driver in the language of their choice.
- **Developers and contributors** who work on the host DLL, wire protocol, setup DLL, test harness, reference samples, and tests in this repository.

flex-odbc does not ship an end-user driver of its own. The samples are reference sidecars and starting points; each driver built on flex-odbc owns its own installation, configuration, and end-user documentation.

The repository is developed with a queue-driven multi-agent workflow. The operating model — roles, boundaries, allowed and denied actions, blocked-task recovery, and the validation checklist — is in [docs/developer/ai-assisted-development.md](./docs/developer/ai-assisted-development.md).

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)
[![Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](https://www.rust-lang.org/)
[![Status](https://img.shields.io/badge/Status-Development-orange.svg)]()
[![CI](https://github.com/flex-connect/flex-odbc/actions/workflows/ci.yml/badge.svg)](https://github.com/flex-connect/flex-odbc/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/projects/github.com/flex-connect/flex-odbc/badge)](https://securityscorecards.dev/viewer/?uri=github.com/flex-connect/flex-odbc)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/18024/badge)](https://www.bestpractices.dev/projects/18024)

---

## ✨ Key Features

* **Contract-First Design:** Defined by the flat `proto/*.proto` set (`driver.proto` envelope plus domain files). All communication is typed and validated.
* **Polyglot Sidecar Support:** Write your data-fetching logic in the language of your choice (Rust, C#, Java, ...).
* **Broad ODBC 3.5 Surface:** 96 exported entrypoints covering the environment and connection lifecycle, diagnostics, direct and prepared execution, paging fetch, multiple result sets, `SQLGetData` conversion, input parameters, column metadata, catalog functions, descriptors, statement and connection attributes, row-wise and array binding, and 31 wide `SQL...W` forms (host-DLL exports whose name ends in `W`). See [docs/developer/odbc-support.md](docs/developer/odbc-support.md) for the entrypoint-by-entrypoint support matrix, including partial surfaces and known gaps.
* **Real CSV Backend and Query Tier:** the Rust, C#, and Java samples load `customers.csv`/`orders.csv` from `FLEX_ODBC_SAMPLE_DATA`; the harness `--queries` tier drives execute → fetch → get-data and compares the rows with the SQL Server-captured `query-baselines.json`.
* **Memory-Safe Host:** Opaque handle registry, bounded message decoding, and no unwinding across the ODBC C ABI.
* **Cross-Platform Ready:** Windows (MSVC) today; the transport and platform layers are isolated for a Linux/unixODBC port.

---

## 🏗️ Architecture at a Glance

Flex-ODBC acts as a **High-Speed Bridge**. It handles the complex state management required by the ODBC Driver Manager and forwards requests to your "Backend" through a TLS gRPC connection.

1.  **SDK (Rust):** The "Bridge" DLL that the OS loads (`flex_odbc.dll`).
2.  **Schema (Protobuf):** The shared "Contract" for requests and data.
3.  **Sidecar (Java/C#/anything):** Your custom database implementation, served as a gRPC server.

The host is always the gRPC client. Each request is the version-1
`Request`/`Response` protobuf envelope carried by the unary `Sidecar.Call`
method over TLS gRPC. The host opens one channel per environment and
serializes data requests over it.
Request deadlines come from the ODBC attributes: `SQL_ATTR_LOGIN_TIMEOUT` for
connect and authentication, `SQL_ATTR_QUERY_TIMEOUT` for query operations, and
`SQL_ATTR_CONNECTION_TIMEOUT` for catalog and information calls, with the
environment handshake bounded by a fixed host constant. A missed deadline
cancels the in-flight RPC and keeps the session; out-of-band `SQLCancel` is
capability-negotiated (ADR 0007, ADR 0008; see
[docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md)). The transport is TLS-only
with mutual TLS or a file-based bearer token; there is no plaintext mode.
Data-source authentication is host-side and independent of the transport: the
family is inferred from the connection string (anonymous, Basic, UID-only,
bearer, API key, OAuth2 with PKCE, Windows integrated via
`Trusted_Connection`/`Integrated Security`, or certificate via
`CertificateThumbprint`/`CertificateFile`), secrets are literal connection-string
values (the removed file, environment-variable, and placement keys are
`IM001`), and a sidecar can advertise its accepted
methods and OAuth2 provider metadata (ADR 0009, ADR 0011; see
[docs/adr/0009-data-source-auth.md](docs/adr/0009-data-source-auth.md)).
Configuration comes only from the `ODBCINST.INI` driver key:
`ProtocolType=protobuf` and `TransportEndpoint=https://host[:port]` are
required, with optional `TransportTls*` material and `TransportTokenFile`.
There is no `driver.properties` or `FLEX_ODBC_CONFIG`.

---

## 🛠️ Getting Started as an External SDK

We recommend referencing this repository as a submodule or external dependency rather than forking it. This allows you to receive updates to the driver host without merge conflicts. The implementer-facing contract — lifecycle, wire protocol, paging, SQLSTATEs, and configuration — is in [docs/developer/sidecar-guide.md](./docs/developer/sidecar-guide.md).

### 1. Prerequisite: Environment Setup

Install Rust (the version pinned in `rust-toolchain.toml`) and the MSVC build tools (Visual Studio 2022 Build Tools). The setup script installs the rest of the driver and sample toolchain. Pass `--with-sqlserver` to also install Docker Desktop and start a SQL Server 2022 container; baseline capture additionally needs a SQL Server ODBC driver (for example ODBC Driver 18).

```powershell
py .\scripts\setup-env.py                    # driver and sample toolchain
py .\scripts\setup-env.py --with-sqlserver   # also Docker Desktop + SQL Server 2022
```

### 2. Build the driver

```powershell
.\scripts\build-sdk.ps1
# -> target\release\flex_odbc.dll
```

## 🧪 Testing a sidecar

[`test-harness`](./test-harness/README.md) is a reusable conformance harness for your implementation. Build
the driver and point the CLI at your sidecar's gRPC server command:

```powershell
cargo build --release -p flex-odbc
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll `
  --sidecar "path\to\your-sidecar.exe --your-flag"
```

Or use the prebuilt developer bundle (`flex-odbc-<version>-dev-x64.zip`): it
ships `flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`,
`flex_odbc_debug.dll` (the `test-trust-roots` host DLL),
`flex_odbc_setup_debug.dll` with `config/setup-schema.json`,
`flex_odbc_dm_proxy.dll`, `test-data/`, `proto/`, the sidecar guide, and
Java/C#/Rust sample reference source (no crates or workspace manifest).
Extract it and run from the extracted directory:

```powershell
flex-odbc-test-harness.exe --dll flex_odbc_debug.dll --sidecar '<command>'
```

The release `flex_odbc.dll` fails on the `--dll` + `--sidecar` path with
`test trust seam absent`, so harness runs use the bundled debug host DLL. For
direct ODBC tests with no MSI install, set `FLEX_ODBC_ODBCINST_ROOT` to an
isolated HKCU driver key and use host-launched mode
(`SidecarLaunchExecutable` / `SidecarLaunchArgs`). See
[docs/developer/sidecar-guide.md](./docs/developer/sidecar-guide.md#11-testing-a-sidecar).

`--sidecar` is a gRPC server command line: the harness starts each command once
with freshly minted PKI and a bearer token, then drives it over TLS. It is
repeatable; without it, the harness reads newline-separated commands from
`FLEX_ODBC_CONFORMANCE_SIDECARS`, and with neither it runs an in-process CSV
server. Use `--library` to drive the SDK library linked into the harness instead
of the DLL. The harness covers the implemented lifecycle
(environment/connection allocation, connect/disconnect, diagnostics, reconnect,
truncation, non-ASCII, and free), and `--replay` drives the captured
`SQLPrepare`, `SQLExecDirect`, `SQLExecute`, `SQLFetch`, `SQLBindCol`,
`SQLGetData`, `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`,
`SQLRowCount`, `SQLFreeStmt`, `SQLCloseCursor`, and descriptor alloc/free
scenarios; `--queries` compares the samples' execute/fetch/get-data results with
`query-baselines.json`. Capability-negotiated cancellation and the
attribute-derived deadlines, including an unresponsive server, are exercised;
idle channel reuse (see #22) is covered by the SDK conformance tier, not by
`--replay`.

Expected query results and function-level ODBC responses are captured from SQL
Server, never hand-written; see [BUILD.md](./BUILD.md) for the baseline tool.

## 📚 Documentation

The full documentation index is [docs/README.md](./docs/README.md), organized
for the repository's two audiences: sidecar implementers and contributors.
flex-odbc does not ship an end-user driver, so there is no separate end-user
guide; each driver built on flex-odbc owns its own user documentation.

**Sidecar implementers (build your own driver)**

- [docs/developer/sidecar-guide.md](./docs/developer/sidecar-guide.md) — how to write a sidecar: lifecycle, protocol, paging, SQLSTATEs, timeouts, configuration, and testing.
- [docs/developer/conformance-matrix.md](./docs/developer/conformance-matrix.md) — per-export host-verified behavior and test of record.
- [docs/developer/conversion-matrix.md](./docs/developer/conversion-matrix.md) — data type conversion matrix.
- [docs/developer/odbc-support.md](./docs/developer/odbc-support.md) — supported ODBC entrypoints by use case, with status and known gaps.
- [docs/developer/grpc-deployment.md](./docs/developer/grpc-deployment.md) — TLS gRPC deployment, certificates, tokens, and configuration.
- [docs/developer/java-power-bi-demo.md](./docs/developer/java-power-bi-demo.md) — Power BI Desktop walkthrough with the Java sidecar.
- [docs/developer/power-bi-connector-oauth-discovery.md](./docs/developer/power-bi-connector-oauth-discovery.md) — OAuth2 discovery for a Power Query connector.
- [docs/developer/static-analysis.md](./docs/developer/static-analysis.md) — static-analysis coverage: CodeQL (Rust and GitHub Actions), Scorecard scope, and the intentional C#/Java and Code Quality gaps.
- [test-harness/README.md](./test-harness/README.md) — reusable conformance harness for a sidecar.
- [samples/](./samples/) — reference sidecars in Rust, C#, and Java.

**Contributors (develop this repository)**

- [BUILD.md](./BUILD.md) — prerequisites, building the driver, and running the tests.
- [DEVELOPMENT.md](./DEVELOPMENT.md) — repository layout, layers, and test strategy.
- [CONTRIBUTING.md](./CONTRIBUTING.md) — branch/PR process and code style.
- [docs/developer/ai-assisted-development.md](./docs/developer/ai-assisted-development.md) — the agentic development workflow: roles, queue, boundaries, and blocked-task recovery.
- [docs/adr/README.md](./docs/adr/README.md) — architecture decisions.
- [docs/developer/phases.md](./docs/developer/phases.md) — phase history and delivery labels; decisions D1–D21 are in [ADR 0045](./docs/adr/0045-development-decisions.md).

**Project**

- [SECURITY.md](./SECURITY.md) — supported versions and how to report a vulnerability privately.
- [CHANGELOG.md](./CHANGELOG.md) — release notes for the current version.
