# Definition of done per entrypoint

The checklist for landing one ODBC entrypoint. Item numbers are stable; frozen
test specs reference them (for example DoD #10). The archived roadmap is in
`docs/archive/roadmap.md`; development decisions D1–D21 are in
`docs/adr/0045-development-decisions.md`.

1. Export in `sdk/src/odbc/ffi/` under `guard_with_handle`, with handle
   validation, `SAFETY` comments, and diagnostics.
2. Proto messages, `Request`/`Response` oneof entries, and Rust dispatch.
3. Mock sidecar handler plus failure modes.
4. Rust sample dispatcher in the function PR; the runner queues per-sample
   follow-up tasks `sample-csharp-<fn>` and `sample-java-<fn>` that depend on
   the function task (all three implement protocol v1).
5. One line in `sdk/abi-tests/exported-symbols.txt` and the ABI behavior tests;
   `scripts/test.ps1` reads the same list.
6. Conformance tests for success and error paths.
7. Docs: README capability list, `DEVELOPMENT.md`, and the CLAUDE.md
   follow-up list where relevant.
8. fmt, clippy, and `.\scripts\test.ps1` green.
9. Expectations come from the reference; where it is silent or explicitly
   driver-defined, function-level codes and diagnostics come from
   `function-baselines.json` and result rows from
   `test-data/expected/query-baselines.json`. Never hand-write either; extend
   the capture catalog instead. A capture that contradicts the reference is a
   documented deviation, not the expectation.
10. Cross-process entrypoints record their timeout and cancellation status per
    ADR 0002. The deadline and cancellation work (#1, ADR 0002) has landed, so
    no pending-timeout note is added.
11. Before implementation, the tester extends the domain scenario catalog,
    captures SQL Server responses, and writes the test spec; the coder adds the
    replay test and implementation.
12. Placement follows ADR 0003: behavior lives on the owning handle/domain
    object, `ffi/` stays a thin adapter, and no module-per-entrypoint or
    object-per-function is introduced. The samples keep their documented
    layout and tests follow D16.
