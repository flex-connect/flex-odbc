# 0016 — Performance benchmarking

- **Status:** accepted (2026-12-12, project-owner direction)
- **Date:** 2026-12-12
- **Deciders:** project owner (direction), task architect
- **Wire impact:** none. The benchmark is a test tool. The mock's bench mode
  is a test-only process mode (an environment variable), not a protocol
  change.

## Context

No benchmark tooling exists in the repository. The deliverable is the SDK: the
host DLL, its FFI and handle layers, the conversion code, and the gRPC
transport client. Sidecar implementations are user code. A benchmark run
against a real sidecar therefore measures the SDK plus someone else's backend,
and a regression cannot be attributed.

The mock sidecar is deterministic and its per-request work is nearly constant.
A benchmark against it isolates the SDK and the transport client: changes in
the numbers come from our code, not from a database. A separate benchmark
against a real sidecar (the Java/H2 sample, or an implementer's sidecar) gives
end-to-end numbers and is useful to implementers, but it must not gate the
SDK.

The repository already has the two transport modes a benchmark needs:
`libloading` against the built DLL (as `sdk/abi-tests` does) and the Windows
Driver Manager through `odbc32.dll` (the opt-in `--dm` flow).

## Decision

### 1. One tool, one driver

Add a Rust workspace crate (working name `flex-odbc-perf`, at `tools/perf`)
that links the SDK crate for the in-process mode and loads the built DLL with
`libloading` for the export path, and drives the Driver Manager with
`odbc32` when asked.

Targets and transports are orthogonal:

- target: mock sidecar, a sidecar command line, or no sidecar (`--local`);
- transport: direct DLL (`--dll`) or Driver Manager (`--dm`).

### 2. Modes

| Mode | What it times | Cadence | Gates |
|---|---|---|---|
| `--local` | Host-local hot paths only: `SQLGetData`/`SQLBindCol` conversion for every C target, `SQLFetch` over a buffered page, descriptor get/set and copy, host-local metadata and `SQLGetInfo`/`SQLGetFunctions`, diagnostics | Per push | Yes |
| `--target mock` | SDK + IPC + a canned server response | Per push (`--dll`) | Yes |
| `--target <sidecar>` | End-to-end, including the backend | Nightly (Java/H2) / on demand | No |

`--local` sets up a result once through the mock, then times only the local
calls. It is stable enough to gate tightly in CI and gives attribution the
end-to-end number cannot: a conversion or descriptor regression appears here,
not as a blur in a TLS round trip.

The mock gets a bench mode (`MOCK_SIDECAR_MODE=bench` or an equivalent
test-only switch) that returns a prebuilt page without JSON parsing or model
work. Without it, the mock's own serde cost would sit inside the measured
number.

### 3. Workloads

The driver covers the paths that carry the deliverable's cost:

- environment allocation and the TLS/gRPC handshake;
- connect and disconnect;
- prepare and execute of a small result;
- first page and subsequent pages (above `PAGE_SIZE`);
- per-row `SQLGetData` versus bound `SQLBindCol` fetches;
- catalog calls and host-local info/functions;
- ANSI and wide entrypoints;
- N independent environments (per-environment serialization means
  concurrency is across environments).

### 4. Metrics and comparison

Warm-up, fixed iterations, and a JSON report with per-phase breakdown and
p50/p95/p99 plus throughput. `--compare <baseline.json>` applies a
machine-tagged tolerance (for example 25–30%) and exits non-zero only when
explicitly asked.

Checked-in baselines are machine-tagged. The direct-DLL numbers gate; the
Driver Manager numbers are reported and compared but not gated, because they
vary by DM version and machine.

### 5. Cadence

- Per push: `--local` and `--target mock --dll`.
- Nightly: `--target mock --dm` and `--target java/h2 --dm`.
- On demand: the full matrix and comparison report.

The benchmark is not part of `scripts/gate.ps1`. It runs from
`scripts/perf.ps1`. Promote the nightly Driver Manager run to per-push only
after it is demonstrated stable on the CI runner.

### 6. Dependency policy

The benchmark adds no native dependency to the workspace. It uses the existing
SDK, `libloading`, and `odbc32`. The mock bench mode is test-only.

## Consequences

- The workspace gains a small benchmark crate; the default gate does not
  build or run it.
- CI gains a nightly performance job with published artifacts.
- Regressions are attributed by phase, and the Driver Manager difference to
  the direct path becomes visible.
- Implementers get a documented command to profile their own sidecar against
  the same workloads.

## Alternatives considered

- **A performance mode inside the mock sidecar.** Rejected: it conflates the
  conformance double's role with measurement and would add test-only state to
  a component whose determinism is its value.
- **Benchmark only real sidecars.** Rejected: it measures user code and
  prevents attribution.
- **Criterion microbenchmarks of individual functions.** Rejected: they do not
  measure the end-to-end call path, which is the contract.
- **Gate on Driver Manager numbers.** Rejected: DM and machine variance make
  the gate flaky.

## Follow-ups

- Implementation tasks are intentionally not queued yet; the owner wants a
  `grill-me` review first.
- The Java/H2 benchmark target depends on the sample work in ADR 0015.
