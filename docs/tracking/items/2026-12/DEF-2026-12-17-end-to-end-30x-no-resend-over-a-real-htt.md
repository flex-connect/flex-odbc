---
id: DEF-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt
kind: def
state: resolved
status_text: resolved (2026-12-24, real-tls-307-no-resend-tier, PR #988)
title: End-to-end 30x no-resend over a real HTTPS listener
date: 2026-12-17
track: cross-cutting
order: 66
rationale: resolved by task real-tls-307-no-resend-tier: `winhttp_does_not_follow_a_307` drives the production `https_request` against a real loopback HTTPS listener answering 307 and asserts one request and one body; it stays GH-runner-only and ignored in the default hermetic gate
evidence: `docs/deferred/archive/2026-12.md:1435-1457`, `sdk/src/platform/winhttp.rs:765`, `.github/workflows/ci.yml:594-598`
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: cross-cutting
- Found by: security intake G6-4; task `10-secrets-auth`.
- Observed: the default gate proves the 3xx status mapping and the
  `WINHTTP_DISABLE_REDIRECTS` option at the seam; it does not drive a real
  HTTPS listener.
- Needed: the GH-runner-only real-TLS tier already recorded (2026-12-07,
  2026-12-08) adds the listener that answers 307 and asserts one request and
  one body. Do not add a skip-verify or plaintext seam.
- Task: real-tls-307-no-resend-tier
- PR: #988
- Resolved (2026-12-24, real-tls-307-no-resend-tier): landed
  `winhttp_does_not_follow_a_307` in `sdk/src/platform/winhttp.rs` (ignored by
  default, gate `FLEX_ODBC_REAL_TLS=1`): it mints a fresh test CA and a
  `localhost`/`127.0.0.1` leaf with `rcgen`, installs the CA public certificate
  in `Cert:\LocalMachine\Root` and removes that CA's unique thumbprint in a
  drop guard, serves a real loopback HTTPS listener that answers 307
  `Temporary Redirect` with a `Location` to `/second`, asserts the production
  `https_request` with `TlsPolicy::System` and `ProxyPolicy::None` returns 307,
  exactly one request and one body sentinel, and no request reaches `/second`.
  The GH-runner-only `TLS 307 tests` step in the `Unit tests` job of
  `.github/workflows/ci.yml` asserts elevation, runs the test with
  `FLEX_ODBC_REAL_TLS=1` and `--ignored`, and has an `if: always()` CA-cleanup
  step. No skip-verify, plaintext, or custom-root
  seam was added; the default hermetic gate is unchanged.
