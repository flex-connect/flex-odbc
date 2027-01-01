---
id: SEC013-read-material-file-size-cap
kind: issue
state: resolved
status_text: resolved (2026-12-30, already fixed)
title: `read_material` reads the whole token, cert, or key file with no size cap
date: 2026-12-27
track: security
priority: low
effort: M
rationale: `read_material` reads the whole token, cert, or key file with no size cap
evidence: `sdk/src/transport.rs`
action: cap the read (for example a bounded read with a fixed maximum) and return a configuration error above the cap.
source: docs/security/agreed-findings.md
plan: PT-25, PT-26
updated: 2026-12-30
---

- Evidence: `sdk/src/transport.rs:622-629` (`read_material` calls
  `std::fs::read(path)` with no size bound); callers `:632` (`read_pem_certs`),
  `:654` (`read_pem_key`), `:712` (`read_token_file`).
- Problem: a token, certificate, or key file of arbitrary size is read whole
  into memory. The path is admin configuration, so impact is low; a large or
  wrong file can exhaust memory or stall the connect path.
- Smallest proposed fix: cap the read (for example a bounded read with a
  fixed maximum) and return a configuration error above the cap.
- Scope: one PR in `sdk/src/transport.rs` plus a unit test. Status: **open**.
- Policy: judgment call (resilience lens; bounded reads).
- From the Grok review reconciliation (Grok 2026-12-24 m7); re-verified at HEAD
  `ea76897d`.
- Resolved (2026-12-30, already fixed): `read_material` now calls
  `read_material_capped(path, MAX_PEM_FILE_BYTES)` (`sdk/src/transport.rs:627-628`),
  `read_token_file` uses `MAX_TOKEN_FILE_BYTES` (`:736`), and the cap is
  enforced from file metadata before any read (`:633-645`); unit tests cover
  the over-cap rejection (`:1350-1462`). No further change needed.
