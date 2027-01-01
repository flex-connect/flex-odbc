---
id: SEC007-launch-path-parent-folder-trust
kind: issue
state: resolved
status_text: resolved (2026-12-30, task S7, PR #1135)
title: Launch path trust checks the exe file DACL/SHA-256 only, not its parent folders
date: 2026-12-27
track: security
priority: low
effort: M
rationale: Launch path trust checks the exe file DACL/SHA-256 only, not its parent folders
evidence: `sdk/src/config.rs`, `sdk/src/platform/security.rs`
action: check the executable's parent directory DACL (and any user-writable ancestor) with the same `walk_dacl`, or require the exe under an admin-only directory.
source: docs/security/agreed-findings.md
plan: PT-12
updated: 2026-12-31
---

- Evidence: `sdk/src/config.rs:750-775` (`validate_launch_path` checks
  absolute, exists, is_file, DACL, SHA-256); `sdk/src/config.rs:779-793`
  (`recheck_launch_path`); `sdk/src/platform/security.rs:108-118`
  (`check_launch_path_dacl` opens the file only); `security.rs:146-237`
  (`walk_dacl` walks file ACEs only); `sdk/src/launcher.rs:1225` (recheck at
  spawn, before `CreateProcessW` at `:1234`).
- Problem: a writable parent folder allows replacement with a file whose DACL
  passes (an attacker can set an ACE for the current user); without a SHA-256
  pin the replacement runs; with a pin, TOCTOU between the recheck and
  `CreateProcessW` remains.
- Smallest proposed fix: check the executable's parent directory DACL (and any
  user-writable ancestor) with the same `walk_dacl`, or require the exe under
  an admin-only directory.
- Scope: one PR in `sdk/src/config.rs` and `sdk/src/platform/security.rs` plus
  tests. Status: **open**; scope disputed (see below).
- Policy: judgment call (lens gap; `docs/security-review.md` does not mention
  folders).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M2 (matched; same
  finding, Medium in Grok's scale).
- **Decision (2026-12-27, owner).** Add an immediate-parent directory DACL
  check (reuse `walk_dacl` with a directory mask: `FILE_ADD_FILE`,
  `FILE_ADD_SUBDIRECTORY`, `DELETE`, `WRITE_DAC`, `WRITE_OWNER`,
  `FILE_DELETE_CHILD`; open with `FILE_FLAG_BACKUP_SEMANTICS`; check at load
  and at spawn) and close the TOCTOU by holding the `FILE_SHARE_READ` handle
  from `recheck_launch_path` through `CreateProcessW`. Do not walk every
  ancestor to the root; document that the executable must sit under an
  admin-only tree (ancestors are not checked). The change touches
  credential/execution handling, so it needs a grill under
  `.claude/rules/adr-process.md`.
- **Status (2026-12-27).** Decided — follow-up task pending.
- **ADR 0042 (accepted 2026-12-27).** Supersedes the 2026-12-27 decision's
  "do not walk every ancestor" and admin-only-tree requirement: check the
  immediate parent and every ancestor up to the volume root with the
  accepted-principal rule (adding `TrustedInstaller`), refuse UNC, device,
  non-fixed-drive, reparse-point, dot-dot, extended-prefix, and trailing
  dot/space paths, and hold the executable and immediate-parent handles from
  `recheck_launch_path` through `CreateProcessW` with handle-based SHA-256.
- PR: #1135
- Resolved (2026-12-30, task S7): `sdk/src/platform/security.rs`
  `check_launch_path_dacl_guard` validates the path shape, refuses reparse
  points and final-path mismatches, checks the file DACL, walks the immediate
  parent (`PARENT_WRITE_MASK`) and every ancestor (`ANCESTOR_WRITE_MASK`), and
  returns a `LaunchPathGuard` holding the executable and immediate-parent
  handles; `walk_dacl` skips inherit-only and non-access system ACEs; `SidBuffer`
  is 32 bytes and `TrustedInstaller` is accepted. `sdk/src/config.rs`
  `validate_launch_path` drops the guard after the check and
  `recheck_launch_path` returns it; `sdk/src/launcher.rs` `spawn` holds it
  across `spawn_child`; `sdk/src/platform/windows.rs` `handle_sha256` hashes
  the held executable handle. Tests in `sdk/src/platform/security.rs`,
  `sdk/src/config.rs`, `sdk/src/platform.rs`, and `sdk/src/launcher.rs`;
  `docs/developer/grpc-deployment.md` and `docs/security/agreed-findings.md`
  updated. Residual: the DACL check is point-in-time; a previously writable
  parent needs `SidecarLaunchSha256`.
