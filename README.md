# flex-odbc

flex-odbc is an open-source ODBC driver framework and SDK for building native
ODBC drivers. It decouples the platform ODBC API from database logic, so a
sidecar implementer can build a driver without Win32/ODBC boilerplate.

The repository serves two audiences:

- **Sidecar implementers** who use flex-odbc as an SDK and implement their own
  ODBC driver.
- **Developers and contributors** who work on the host DLL, wire protocol,
  setup DLL, test harness, samples, and tests.

flex-odbc does not ship an end-user driver. The samples are reference sidecars
and starting points; each driver built on flex-odbc owns its own installation,
configuration, and end-user documentation.

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)
[![Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](https://www.rust-lang.org/)
[![CI](https://github.com/flex-connect/flex-odbc/actions/workflows/ci.yml/badge.svg)](https://github.com/flex-connect/flex-odbc/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/projects/github.com/flex-connect/flex-odbc/badge)](https://securityscorecards.dev/viewer/?uri=github.com/flex-connect/flex-odbc)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/18024/badge)](https://www.bestpractices.dev/projects/18024)

## Key features

- **Contract-first:** flat `proto/*.proto` set (`driver.proto` envelope,
  `service.proto` binding, plus domain files); all communication is typed and
  validated.
- **Polyglot sidecars:** write data-fetching logic in Rust, C#, Java, or any
  language.
- **Broad ODBC 3.5 surface:** 96 exported entrypoints, including 31 wide
  `SQL...W` forms. See
  [docs/developer/odbc-support.md](docs/developer/odbc-support.md) for the
  support matrix and known gaps.
- **Memory-safe host:** opaque handle registry, bounded message decoding, and
  no unwinding across the ODBC C ABI.

## Architecture

The host is a TLS gRPC client: one channel per ODBC environment, carrying the
version-1 `Request`/`Response` protobuf envelope over unary `Sidecar.Call`.
Data-source authentication is host-side and independent of the transport;
configuration comes only from the `ODBCINST.INI` driver key. 64-bit Windows
(MSVC) is supported today; the transport and platform layers are isolated for a
Linux/unixODBC port. See [DEVELOPMENT.md](./DEVELOPMENT.md#layers) for the
layers and [docs/adr/README.md](./docs/adr/README.md) for decisions.

## Quickstart

`scripts/setup-env.py` installs the toolchain (Rust, Visual Studio 2022, JDK 21,
.NET 10, Maven); `--with-sqlserver` adds Docker Desktop and SQL Server 2022 for
baseline capture. Rust is pinned in `rust-toolchain.toml`.

```powershell
py .\scripts\setup-env.py
.\scripts\build-sdk.ps1          # -> target\release\flex_odbc.dll
```

Sidecar implementers should reference this repository as a submodule or
external dependency rather than forking it. The implementer-facing contract is
[docs/developer/sidecar-guide.md](./docs/developer/sidecar-guide.md);
[test-harness/README.md](./test-harness/README.md) covers the conformance
harness. Build and test details are in [BUILD.md](./BUILD.md).

## Documentation

The full index is [docs/README.md](./docs/README.md).

- [BUILD.md](./BUILD.md) — prerequisites, building the driver, and running the
  tests.
- [DEVELOPMENT.md](./DEVELOPMENT.md) — repository layout, layers, and test
  strategy.
- [CONTRIBUTING.md](./CONTRIBUTING.md) — branch/PR process and submission
  checks.
