---
id: DEF-2026-12-09-grpc-credential-lifecycle-contract-settl
kind: def
state: resolved
status_text: resolved
title: gRPC credential lifecycle contract settled; automation is deployment tooling
date: 2026-12-09
track: docs
order: 175
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, task `7-grpc-credential-lifecycle-adr`
- Observed: ADR 0008 decision 9 deferred token provisioning, token refresh and
  rotation, encrypted private keys and passphrase sourcing, Windows
  certificate-store selection, and certificate issuance and rotation
  automation without deciding which side owns them.
- Expected: ADR 0008 decision 10 now fixes a restricted-ACL file as the v1
  token delivery mechanism, rejects an inherited-handle bootstrap because the
  host does not spawn the sidecar, keeps read-once/no-refresh semantics with
  rotation by re-establishment, keeps PEM-only unencrypted keys and no store
  selection, and assigns issuance, distribution, and rotation ordering to
  operator deployment tooling. `docs/grpc-deployment.md` records the runbook.
- Needed: none for the contract. Deployment automation remains operator-owned
  and outside this repository; a future encrypted-key or certificate-store
  mode needs its own decision.
