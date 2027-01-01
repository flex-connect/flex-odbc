---
id: SEC011-setup-provider-exe-trust
kind: issue
state: resolved
status_text: resolved (2026-12-29, task S11, PR #1080)
title: `SetupProvider` exe is spawned with no DACL or SHA-256 check
date: 2026-12-27
track: security
priority: medium
effort: M
rationale: `SetupProvider` exe is spawned with no DACL or SHA-256 check
evidence: `sdk/src/setup_engine/provider.rs`, `sdk/src/platform.rs`
action: call `check_launch_path_dacl` (and the parent-folder check from S7) on the provider program before spawn, and add an optional `SetupProviderSha256` pin.
source: docs/security/agreed-findings.md
plan: PT-12
updated: 2026-12-31
---

- Evidence: `sdk/src/setup_engine/provider.rs:239-244` (`from_command` only
  calls `CommandSpec::parse_absolute`); `sdk/src/platform.rs:87-116`
  (`parse_absolute` checks absolute and `is_file()` only);
  `sdk/src/setup_engine/provider.rs:272-278` (`Command::new(...).spawn()`);
  `sdk/src/config.rs:73,1013` (`SetupProvider` read from the driver key);
  `sdk/src/setup_engine/engine.rs:398` (`SetupProvider::from_config`).
  Compare `sdk/src/config.rs:750-775,779-793` and
  `sdk/src/platform/security.rs:108-118` (the sidecar launch path checks the
  exe DACL and optional SHA-256).
- Problem: the setup provider is an exe named in the driver key and started by
  the driver, but it gets none of the launch-path DACL or hash checks. A
  user-writable folder or a replaced exe runs when the DSN setup dialog or a
  prompted `SQLDriverConnect` invokes the provider.
- Smallest proposed fix: call `check_launch_path_dacl` (and the parent-folder
  check from S7) on the provider program before spawn, and add an optional
  `SetupProviderSha256` pin.
- Scope: one PR in `sdk/src/setup_engine/provider.rs` and `sdk/src/config.rs`
  plus tests. Status: **open**.
- Policy: violates the resilience lens ("launch DACL/hash/argv checks"); the
  same risk SEC064 fixed for `SidecarLaunch`.
- From the Grok review reconciliation (Grok 2026-12-24 M3); re-verified at HEAD
  `ea76897d`.
- PR: #1080
- Resolved (2026-12-29, task S11): `SetupProvider::invoke` checks the provider
  program with `check_launch_path_dacl_guard` and holds the guard across
  `Command::spawn()`; the optional `SetupProviderSha256` pin is read from the
  driver key only when `SetupProvider` is present, parsed as `IM001` when
  malformed, and checked before spawn on all platforms (mismatch or read
  failure is `ProviderError::LaunchPath`). Tests in `sdk/src/config.rs`,
  `sdk/src/platform/security.rs`, and `sdk/src/setup_engine/provider.rs`.
  Residual: S7's parent-folder/ancestor directory DACL check and the sidecar
  launcher's held-handle contract remain open; the provider guard closes the
  file TOCTOU only, so a writable parent folder can still replace the provider
  before the guard opens it; the SHA-256 pin is the integrity control.
