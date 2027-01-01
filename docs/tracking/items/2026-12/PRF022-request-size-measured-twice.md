---
id: PRF022-request-size-measured-twice
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-p22-request-size-twice, PR #1018)
title: The request size is measured twice per request.
date: 2026-12-27
track: performance
priority: low
effort: M
rationale: The request size is measured twice per request.
evidence: `sdk/src/sidecar.rs`, `sdk/src/ipc/grpc.rs`
action: compute `encoded_len` once and pass it to the gRPC send path, or drop the redundant check.
source: docs/performance/agreed-findings.md
plan: PT-15, PT-24
updated: 2026-12-28
---

- **Category:** serialization and decode. **Owning area:**
  `sdk/src/sidecar.rs` and `sdk/src/ipc/grpc.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok Minor 3.
- **Measurement:** unmeasured / operator-run. No phase isolates the
  request-size check.
- **Code evidence:** `sdk/src/sidecar.rs:1322` and `sdk/src/ipc/grpc.rs:545`
  both call `request.encoded_len()`. Grok's `grpc.rs:460` cite is from
  `1b7ff536`; the line shifted. G2 intake 1.3 records the request-body clones
  in the same path; this is the duplicate size measurement.
- **Problem:** the encoded length is computed twice per request on the send
  path.
- **Smallest fix:** compute `encoded_len` once and pass it to the gRPC send
  path, or drop the redundant check.
- **Expected effect:** one fewer `encoded_len` pass per request; small.
- **Acceptance metric:** a unit test that the size check runs once, or a
  same-tag release A/B on `mock.execute`; no wire change.
- **One-PR scope:** `sdk/src/sidecar.rs` and `sdk/src/ipc/grpc.rs`.
- **Constraint:** the `MAX_MESSAGE_SIZE` guard must stay on both the request
  and the reply path; no wire change.
- Resolved (2026-12-28, task refactor-p22-request-size-twice, PR #1018): measured the request size once per request.
