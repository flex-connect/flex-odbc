---
id: DEF-2026-12-07-data-source-authorization-policy-and-aud
kind: def
state: resolved
status_text: resolved (2026-12-11, task `7-grpc-authorization-policy`)
title: Data-source authorization policy and audit are sidecar-owned
date: 2026-12-07
track: security
order: 245
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: the host authenticates the sidecar to the data source; which
  principal may use which DSN, and audit shipping, remain the sidecar
  deployment's responsibility (ADR 0007 decision 4 already defers the gRPC
  equivalent).
- Expected: ADR 0009 decision 10.
- Needed: a server-side authorization and audit design, not a host change.
- Resolved: ADR 0007 §4a and `docs/sidecar-guide.md` §5a freeze the server-SDK
  decision point. The policy sees the listener identity (method and principal),
  the operation, the connection/statement ids, and the connection string for
  `connect`; a deny answers the ordinary reply shape with SQLSTATE `42000`;
  lifecycle, teardown, and cancel are exempt; every decision is audited to
  stderr without tokens, credentials, or the connection string. Rust, C#, and
  Java implement and test allow, deny, unauthenticated, exempt, no-policy, and
  panic cases. The host is unchanged and never authorizes. Remote audit-log
  shipping stays operator-owned, and per-certificate caller identity beyond
  the listener principal is not adopted in v1.
