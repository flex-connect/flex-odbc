---
id: DP017-capabilities-mutex-clone
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp17-capabilities-oncelock, PR #1005)
title: `SidecarCapabilities` sits behind a `Mutex` and is cloned on every read
date: 2026-12-27
track: design-patterns
priority: low
effort: M
rationale: `SidecarCapabilities` sits behind a `Mutex` and is cloned on every read
evidence: `sdk/src/sidecar.rs`
action: Use `OnceLock<SidecarCapabilities>` (or an `Arc` swap) and return a reference or cheap clone.
source: docs/design-patterns/agreed-findings.md
plan: PT-26
updated: 2026-12-28
---

- **Evidence.** `sidecar.rs:220` `capabilities: Mutex<SidecarCapabilities>`;
  `:321-323` `capabilities()` returns `lock(&self.capabilities).clone()`;
  `:315-318` `install_capabilities` clones on write.
- **Pattern / anti-pattern.** Mutable lock for a fixed handshake fact.
- **Problem.** Capabilities are set once at handshake but sit behind a `Mutex`
  and are cloned on every read.
- **Smallest proposed fix.** Use `OnceLock<SidecarCapabilities>` (or an `Arc`
  swap) and return a reference or cheap clone.
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 L6);
  re-verified at HEAD `45489c17`.
- Resolved (2026-12-28, task refactor-dp17-capabilities-oncelock, PR #1005): moved `SidecarCapabilities` to a `OnceLock`.
