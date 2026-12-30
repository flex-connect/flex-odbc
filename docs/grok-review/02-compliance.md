# Compliance audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/compliance-audit/SKILL.md`
Tracked ledger (read only): `docs/compliance/agreed-findings.md`

## Scope and method

Stages ran in order: map the ODBC surface, evaluate against the ledger and the code, then reconcile. Subagents could not be spawned, so this session did the stages.

The skill says the audit never builds or tests. This run followed that. The Microsoft reference was not re-fetched page by page. Open ledger items were re-read in code. Fixed items were taken from the ledger unless a cited line had moved.

Claims are marked verified or inferred.

## Findings

No Critical or High finding that is still open.

### Medium

#### CO-M1 — ODBC escapes are only partly translated

- Severity: Medium
- Tracking: ALREADY TRACKED `C7`. Update: the owner later made the host dialect-neutral (`F32`, ADR 0043). The compliance ledger still lists C7 as open.
- Evidence (verified): `sdk/src/odbc/sql_normalize/mappings.rs:33-46` uses one `OdbcEscapeRewrite` for every dialect. Tests at `:529-532` expect `{fn UCASE([a])}` to become `UCASE([a])`. `docs/developer/conformance-matrix.md:132` says there are no Appendix E renames, and `{call}`, `{escape}`, and `{guid}` pass through.
- Impact: a client that writes `{fn UCASE(x)}` or `{d '...'}` still depends on the sidecar. The old C7 text about a `tsql` profile and a `postgres` pass-through is stale. The client risk remains if the sidecar does not speak ODBC escapes.
- Fix: either keep the dialect-neutral rule and update C7 to match ADR 0043, or add the missing escape handling the owner still wants. Do not treat the old profile text as current.
- Effort: M

### Low

#### CO-L1 — `SQLFreeHandle(DBC)` does not check `connected`

- Severity: Low
- Tracking: ALREADY TRACKED `C4-4`
- Evidence (verified): `sdk/src/odbc/ffi/allocation.rs:198-211` frees a live DBC and then calls `dbc.release()`. There is no `connected` check on this path.
- Impact: the reference is silent here. A free of a still-connected DBC relies on `release()` rather than an explicit disconnect error.
- Fix: if the owner wants the stricter rule, reject a connected DBC with `HY010` before free. Otherwise mark C4-4 accepted by design.
- Effort: S

#### CO-L2 — bound ANSI character writes can split a multi-byte character

- Severity: Low
- Tracking: ALREADY TRACKED `C4-15`. Update: the cited lines moved.
- Evidence (verified): `sdk/src/odbc/result_set.rs:2463-2478` `write_bound_character` copies `capacity_bytes.min(encoded.len())` bytes. It does not back up to a whole character. The ledger still cites `:2418-2425`, which is now `bind_offset`.
- Impact: on a DBCS code page, a bound ANSI column can end with a partial character.
- Fix: cut on a whole-character boundary, the same way the unbound string path does. Refresh the ledger line numbers.
- Effort: S

## Prior findings re-check

The ledger's current table marks C4-1, C4-2, C4-5, C4-7 through C4-12, C4-14, C4-17, C4-18, C4-19, C4-22, C4-23, and C5, C6, C8 through C13 as fixed. This run did not re-read every fixed site. C4-4, C4-15, and C7 were re-read.

C4-19 is marked fixed in code. Document conflict D90 is still open in the document audit.

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 1 |
| Low | 0 | 1 | 1 |

Low findings listed: 2. None cut.
