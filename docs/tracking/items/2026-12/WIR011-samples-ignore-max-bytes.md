---
id: WIR011-samples-ignore-max-bytes
kind: issue
state: resolved
status_text: resolved (2026-12-30, task V11, PR #1150)
title: Rust/C#/Java samples ignore `max_bytes` on page-carrying requests
date: 2026-12-27
track: wire
priority: low
effort: M
rationale: Rust/C#/Java samples ignore `max_bytes` on page-carrying requests
evidence: `samples/rust-sample`, `samples/csharp-sample`, `samples/java-sample`
action: Thread `max_bytes` into the sample page builders and stop at the encoded page length (or document the samples as row-only).
source: docs/wire/agreed-findings.md
plan: PT-31
updated: 2026-12-31
---

- **Evidence.** `samples/rust-sample/src/backend/csv_backend.rs:723-725,784-789,813`;
  `samples/csharp-sample/src/Controller/RequestRouter.cs:130-313`;
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/RequestRouter.java:152-369`;
  `test-harness/src/bin/mock_sidecar/mod.rs:2213-2313,3715-3758`.
- **Compatibility direction.** Host → Rust/C#/Java sample sidecar.
- **Failure mode.** The host sends `max_bytes = HOST_PAGE_BYTES` on every
  page-carrying request; the Rust/C#/Java samples pass only `max_rows` and
  ignore `max_bytes`, while the mock stops a page at the byte budget
  (`take_page`/`page_bounds`). A sample page can exceed the requested byte
  budget; the host still decodes it, so no wrong result, but the protocol bound
  is not honored.
- **Problem.** The three sample server SDKs do not implement the `max_bytes`
  page bound.
- **Smallest proposed fix.** Thread `max_bytes` into the sample page builders
  and stop at the encoded page length (or document the samples as row-only).
- **Scope.** One reviewable PR (three samples).
- **Status.** resolved.
- PR: #1150
- Resolved (2026-12-30, task V11): the Rust, C#, and Java samples now thread
  `max_bytes` into their page builders and stop a page at the encoded `Page`
  length as well as `max_rows`, always returning at least one row and setting
  `has_more` when rows remain; `max_bytes = 0` disables the byte stop. Parity
  tests cover ExecDirect, Fetch, static/bookmark fetches, Rust GetTypeInfo,
  Java Execute/MoreResults/catalog, and the 20 KB single-row fixture. Marked
  V11 resolved in `docs/wire/agreed-findings.md`.
