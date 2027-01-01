---
id: FFI002-dm-proxy-variadic-transmute
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-a1-a2-dm-proxy-firewall, PR #1024)
title: dm-proxy forwards every export through a variadic `fn(usize, ...) -> isize` transmute
date: 2026-12-27
track: ffi
priority: low
effort: M
rationale: dm-proxy forwards every export through a variadic `fn(usize, ...) -> isize` transmute
evidence: `tools/dm-proxy`
action: Replace the variadic `forward_n` with per-export typed `extern "system" fn` pointers (or a macro that declares the exact ODBC signature and returns `SQLRETURN`), keeping the raw-value logging. One file.
source: docs/ffi/agreed-findings.md
plan: PT-26
updated: 2026-12-28
---

- **Evidence.** `tools/dm-proxy/src/lib.rs:80-154` (`forward_n`), `:91`
  (`transmute` to `unsafe extern "system" fn(usize, ...) -> isize`), `:95-152`
  (variadic dispatch by arity 1..13), `:165` (`fwd!` return type `isize`),
  `:158-160` (`ret16` only normalizes logging).
- **Trigger.** Every forwarded call.
- **Consequence.** Calling a non-variadic ODBC export through a variadic
  function pointer with mismatched argument types and return width is UB under
  the Rust/C function-pointer model; the `isize` return relies on the x64
  caller reading only `AX`. Works on Windows x64 today; a future compiler or
  ABI change can miscompile the call. Dev-only.
- **Problem.** The proxy forwards every ODBC signature through one variadic
  transmute instead of per-export typed function pointers.
- **Smallest proposed fix.** Replace the variadic `forward_n` with per-export
  typed `extern "system" fn` pointers (or a macro that declares the exact ODBC
  signature and returns `SQLRETURN`), keeping the raw-value logging. One file.
- **Scope.** One reviewable PR.
- **Status.** open.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 10 (matched;
  dev-only DM proxy variadic forwarding).
- Resolved (2026-12-28, task refactor-a1-a2-dm-proxy-firewall, PR #1024): replaced the variadic `forward_n` transmute with typed forwarding.
