---
id: SEC006-device-code-uri-scheme-check
kind: issue
state: resolved
status_text: resolved (2026-12-29, task S6, PR #1074)
title: Device-code `verification_uri_complete` is opened via `ShellExecuteW("open", url)` without scheme validation
date: 2026-12-27
track: security
priority: medium
effort: S
rationale: Device-code `verification_uri_complete` is opened via `ShellExecuteW("open", url)` without scheme validation
evidence: `sdk/src/oauth/device.rs`, `sdk/src/platform/windows.rs`
action: validate `verification_uri_complete` (and `verification_uri`) is `https://` with no whitespace or control characters before `browser.launch`; skip the launch on invalid.
source: docs/security/agreed-findings.md
plan: PT-02
updated: 2026-12-31
---

- Evidence: `sdk/src/oauth/device.rs:220-224`
  (`runner.browser.launch(complete.expose())`); `sdk/src/oauth/device.rs:417-429`
  (`parse_authorization_response` accepts any non-empty string for
  `verification_uri` and `verification_uri_complete`); `sdk/src/oauth/browser.rs:29-31`
  (`SystemBrowser::launch` → `platform::open_browser`);
  `sdk/src/platform/windows.rs:663-699` (`ShellExecuteW("open", url)`).
- Problem: a malicious or compromised authorization server (or a
  sidecar-configured device endpoint) can return `file://`, `javascript:`, a
  UNC path, or an executable path; `ShellExecuteW("open", ...)` opens or
  executes it. Tests only use `https://` URLs (`sdk/src/oauth/device.rs:1357-1438`).
  The launch failure is ignored (`:220-223`), so the message box still shows
  the base URI and code, but the invalid URL has already been handed to the
  shell.
- Smallest proposed fix: validate `verification_uri_complete` (and
  `verification_uri`) is `https://` with no whitespace or control characters
  before `browser.launch`; skip the launch on invalid.
- Scope: one PR in `sdk/src/oauth/device.rs` (plus a unit test with a
  non-https `verification_uri_complete`). Status: **open**.
- Policy: violates the resilience lens ("OAuth device-code and loopback URLs
  are validated before opening a browser or sending a request");
  `docs/security-review.md` has no OAuth URL rule (judgment call).
- Queue: accepted code finding; ready-to-run `-AddTask` JSON and command are
  printed in the architect's report (not added to `.local/queue/tasks.json`).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 H2 (matched; same
  finding, High in Grok's scale).
- PR: #1074
- Resolved (2026-12-29, task S6): `poll` in `sdk/src/oauth/device.rs` validates
  both `verification_uri` and `verification_uri_complete` (`https://` ASCII
  case-insensitive, no whitespace or control character) before
  `browser.launch`; an invalid URI skips the launch silently with no error or
  SQLSTATE change, and `parse_authorization_response` acceptance is unchanged.
  Unit tests cover non-https complete and base URIs, whitespace/control
  characters, uppercase scheme, absent complete URI, no URI echo in errors, and
  parse acceptance.
