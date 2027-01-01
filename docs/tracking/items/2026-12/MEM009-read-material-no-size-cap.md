---
id: MEM009-read-material-no-size-cap
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-m9-read-material-cap, PR #1020)
title: `read_material` reads a token/PEM file whole with no size cap before the parser rejects an oversized one.
date: 2026-12-27
track: memory
priority: low
effort: M
rationale: `read_material` reads a token/PEM file whole with no size cap before the parser rejects an oversized one.
evidence: `transport.rs`
action: Check `std::fs::metadata(path)?.len()` against a documented cap (for example 64 KiB for the token file, 1 MiB for PEM) before `read_material` reads; on excess return the existing config error. One file.
source: docs/memory/agreed-findings.md
plan: PT-25
updated: 2026-12-28
---

**Evidence (allocation edge).** `read_material` calls `std::fs::read(path)`
with no size check (`sdk/src/transport.rs:622-629`). Callers: token file
(`:541-542`), PEM certs (`:631-651`), PEM key (`:653-666`). The token file is
read whole and only its first line is used (`:711-725`); the PEM parsers run
after the whole file is resident.

**Release edges.** The `Zeroizing<Vec<u8>>`/`Secret` buffers drop on every
error and success return; nothing is retained after the plan is built.

**Proof status.** `code-path` — the read edge and the callers are cited; no
byte count asserted.

**Problem.** A corrupt or oversized token/PEM file is read whole before the
parser rejects it, the same class as M5 at a different site.

**Smallest fix (one PR).** Check `std::fs::metadata(path)?.len()` against a
documented cap (for example 64 KiB for the token file, 1 MiB for PEM) before
`read_material` reads; on excess return the existing config error. One file.

**Scope.** One reviewable PR. **Status:** open.
- Resolved (2026-12-28, task refactor-m9-read-material-cap, PR #1020): added `read_material_capped` with per-material size caps.
