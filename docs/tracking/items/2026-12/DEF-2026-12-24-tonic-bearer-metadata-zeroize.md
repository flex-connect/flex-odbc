---
id: DEF-2026-12-24-tonic-bearer-metadata-zeroize
kind: def
state: resolved
status_text: resolved (2026-12-24, OOB fix)
title: tonic `AsciiMetadataValue` has no `Zeroize`, so the session-lifetime bearer metadata copy is not wiped on drop
date: 2026-12-24
track: security
order: 5
rationale: resolved by the 2026-12-24 OOB fix: the bearer metadata is backed by a `Zeroizing<Vec<u8>>` owner via `Bytes::from_owner`, so the header bytes are wiped when the last clone drops
evidence: `docs/deferred/archive/2026-12.md:33-39`, `sdk/src/ipc/grpc.rs:384-401`
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Tracking: https://github.com/grpc/grpc-rust/issues/3170
- Found by: architect, while closing the remaining accepted limitation from `DEF-2026-12-17-secrets-auth-hardening-accepted-limitati`.
- Observed: tonic 0.14.11's `AsciiMetadataValue` has no `Zeroize` implementation, so the session-lifetime `authorization: Bearer` metadata copy in `sdk/src/ipc/grpc.rs` (`Shared.token`, built once at connect by `token_metadata`) is not wiped on drop. The source `String` is zeroized at parse time and `set_sensitive(true)` is set on the metadata value.
- Expected: security-review checklist item 2 (zeroize on token paths) — bearer metadata is wiped when its owner drops.
- Resolved (2026-12-24, OOB fix): `token_metadata` now builds the header bytes in a `Zeroizing<Vec<u8>>` handed to `Bytes::from_owner`; `HeaderValue` stores that `Bytes` without copying and every clone shares it, so the buffer is wiped when the last clone drops. `set_sensitive(true)` stays set, and a unit test pins the wipe on last-clone drop.
