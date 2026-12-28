---
id: DEF-2026-12-11-c-listener-setup-leaks-tls-material-when
kind: def
state: resolved
status_text: resolved (2026-12-12, task `7-csharp-listener-tls-disposal`)
title: C# listener setup leaks TLS material when a pre-start step throws
date: 2026-12-11
track: cross-cutting
order: 154
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: task-reviewer, while reviewing `7-grpc-server-chain-loading` (Phase 7)
- Observed: `samples/csharp-sample/src/Server/GrpcServer.cs` `Bind` creates the
  leaf certificate, the intermediate chain, and the client-CA collection
  before the only catch, which wraps `app.StartAsync()`. A throw from
  `LoadClientCa`, `builder.Build()`, or `MapGrpcService` leaks those
  certificates; the intermediate chain joins a pre-existing window.
- Expected: every `X509Certificate2` the listener owns is disposed on every
  failure path before startup succeeds.
- Needed: widen the try/catch to cover material creation through startup, or
  hold the material in a disposable that owns all three collections. A small
  separate fix with no observable behavior change.
- Resolved (2026-12-12, task `7-csharp-listener-tls-disposal`): a private
  `ListenerMaterial` owner now holds the leaf, the intermediate chain, and the
  client-CA roots. `Bind` creates it immediately after `config.Validate()` and
  covers material creation, builder construction, `Build`, `MapGrpcService`,
  and `StartAsync` with one try/catch that disposes the material exactly once
  on failure. Success transfers ownership to `GrpcBoundServer`, whose `Stop`
  remains the only disposer on the normal path, so the failure path and the
  successful owner never overlap. The success path and TLS behavior are
  unchanged.
