---
id: DEF-2026-12-09-static-credential-file-env-sources-and-a
kind: def
state: resolved
status_text: resolved
title: Static credential file/env sources and API-key placement are removed
date: 2026-12-09
track: docs
order: 177
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, task `8-auth-bare-value-surface`
- Observed: the host previously resolved `ApiKeyFile`/`ApiKeyEnv`,
  `BearerTokenFile`/`BearerTokenEnv`, and the OAuth2 access/refresh File/Env
  keys, and `ApiKeyLocation` chose header versus query. The host now carries
  only bare per-connection values (`ApiKey` with an optional `ApiKeyName`,
  `AccessToken`, `OAuth2AccessToken`, `OAuth2RefreshToken`) and the sidecar
  owns placement.
- Expected: ADR 0009 decisions 1-3, 5, 8, and 9 and the Phase 8 specs
  (`auth-wire.md`, `oauth-flows.md`, `oauth-device-code.md`,
  `oauth-token-cache.md`) are amended; a connection string that still sets a
  removed key is `IM001` naming the replacement.
- Needed: the lane-1 task `8-auth-bare-value-impl` implements the contract;
  close this entry when it lands. No further design work.
