---
id: TST017-dm-truncated-transport-endpoint
kind: issue
state: resolved
status_text: resolved (2026-12-29, PR #1101)
title: Flaky ABI tests DM tier registers a truncated TransportEndpoint from a partial sidecar listening line
date: 2026-12-29
track: testing
priority: high
effort: S
rationale: The DM tier polled the sidecar stderr log with Select-String, which matched a partially written listening line and registered TransportEndpoint=https://127.0., so SQLAllocHandle(ENV) failed with 08001.
evidence: `scripts/test-dm.ps1:390`, `scripts/test-installer.ps1:815`, `scripts/dm-provisioning.ps1:36`
action: Read the listening line only when it is newline-terminated and its address parses as an IP endpoint; share the helper and cover it with a self-test case.
updated: 2026-12-29
---

- Function: Driver Manager tier (ABI tests)
- Found by: CI flake in PR #1094 ABI tests job 162866048236
- Observed: `SQLConnectW` returned `08001 ... the sidecar transport is closed`; the DM diagnostics showed `TransportEndpoint : https://127.0.`. The mock sidecar writes its `grpc listening on <addr>` stderr line in several chunks, and `Select-String` matched a partial line (`127.0.`).
- Expected: The DM tier waits for the complete newline-terminated listening line and registers the full `https://127.0.0.1:<port>` endpoint.
- Needed: A shared `Get-GrpcListeningEndpoint` helper that requires a newline-terminated line and a parseable `IPEndPoint`, used by `scripts/test-dm.ps1` and `scripts/test-installer.ps1`, with a `listening-line` self-test case.
- PR: #1101
- Resolved (2026-12-29, PR #1101): `Get-GrpcListeningEndpoint` in `scripts/dm-provisioning.ps1` reads the log with `FileShare.ReadWrite`, requires a newline-terminated line, and validates the address with `IPEndPoint.TryParse`; both scripts use it, and the `listening-line` self-test case covers partial, unterminated, unparseable, IPv4, IPv6, and open-handle writes.
