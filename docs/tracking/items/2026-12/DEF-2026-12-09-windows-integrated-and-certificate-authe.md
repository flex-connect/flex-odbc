---
id: DEF-2026-12-09-windows-integrated-and-certificate-authe
kind: def
state: resolved
status_text: resolved (2026-12-15, task `8-certificate-auth`)
title: Windows integrated and certificate authentication contract proposed; both resolved
date: 2026-12-09
track: docs
order: 176
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, task `8-auth-integrated-cert-adr`
- Observed: `Trusted_Connection`/SSPI and certificate-based data-source
  authentication have no family or wire shape. They are separate from the
  gRPC mutual TLS in ADR 0008.
- Expected: ADR 0011 defines the inference keys and precedence, the
  `IntegratedAuth`/`CertificateAuth` variants and hello bits, the sidecar-owned
  multi-round SSPI exchange, the certificate sources and key protection,
  NOPROMPT and prompting behavior, SQLSTATEs, and redaction. The private key
  never crosses the wire; the host sends a store thumbprint or a sidecar-local
  path.
- Resolved for integrated: ADR 0011 was accepted 2026-12-11 and
  `8-oauth-integrated-auth` landed the integrated half — `IntegratedAuth`
  (`AuthMaterial.integrated = 7`, `allow_ui`), `AUTH_METHOD_INTEGRATED = 7`,
  `supports_integrated_auth = 8` in both hello directions, highest-precedence
  `Trusted_Connection`/`Integrated Security` inference, the dual capability
  gate, the completion-mode policy, mock outcome modes, the three samples'
  accept-and-route contract, and host unit/ABI/SDK/sample tests
  (`docs/test-specs/phase-8/integrated-auth.md`).
- Resolved for certificate: `8-certificate-auth` landed the certificate half —
  `CertificateAuth` (`AuthMaterial.certificate = 8`),
  `StoreCertificate`/`FileCertificate`, `AUTH_METHOD_CERTIFICATE = 8`,
  `supports_certificate_auth = 14` in both hello directions, the five-key
  inference and grammar matrix, the store/file capability gate, the auth-config
  merge, mock outcome modes and report lines, the three samples'
  accept-and-route contract, and host unit/ABI/SDK/sample tests
  (`docs/test-specs/phase-8/certificate-auth.md`). The follow-ups (a connect-time
  picker/enumeration, subject/issuer selection, a custom data-source CA or
  revocation policy, combined certificate plus user/password, rotation without a
  new connection, non-literal passphrase sources, a host→sidecar transport
  store, real certificate loading in a sample, and the setup-schema `secret`
  mark) remain deferred per ADR 0011 §10.
