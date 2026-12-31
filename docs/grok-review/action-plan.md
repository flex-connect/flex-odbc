# Action plan

Date: 2026-12-31
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`

Order is by user impact. Each parent is one theme. Effort is a rough size, not a schedule.

## 1. Settle the disputed ODBC contracts

Parent effort: M

These block a clear driver contract.

| Item | Findings | Effort |
|---|---|---|
| Decide ADR 0036 and align `SQLEndTran` docs or code | DO-H1 / D89 | M |
| Decide ADR 0027 and ADR 0029 and align `SQLGetInfo` docs or code | DO-H2 / D90 | M |

A human must make both decisions. Do not queue them as silent doc edits.

## 2. Refresh the statement lifecycle debt

Parent effort: L

| Item | Findings | Effort |
|---|---|---|
| Update G8-7 evidence to the current `StmtState` enum | AR-H1, BL-H1 | S |
| Fold or document the side flags beside the enum | AR-H1 | L |

## 3. Finish the module-boundary residuals

Parent effort: M

| Item | Findings | Effort |
|---|---|---|
| Move function ids out of the `sidecar` → `odbc` edge | AR-M1, DP-M1 | M |
| Break the `connect` / `setup_glue` cycle | AR-M3, DP-M1 | M |
| Split launcher/sidecar and config/transport cycles | AR-L4, AR-L5 | M |

## 4. Move the rest of the statement domain out of FFI

Parent effort: L

| Item | Findings | Effort |
|---|---|---|
| Move exec, set-pos, and bulk into `odbc::stmt` | DP-M2, AR-M2 | L |
| Return typed errors from the remaining families | DP-M3 | L |

## 5. Check launch certificate time

Parent effort: S

| Item | Findings | Effort |
|---|---|---|
| Reject an expired or not-yet-valid pinned leaf, or document that the pin ignores time | SE-M1 | S |
| Stop the bearer compare from returning early on length | SE-L3 | S |

## 6. Align escape-sequence docs with the owner decision

Parent effort: M

| Item | Findings | Effort |
|---|---|---|
| Update C7 to ADR 0043, or add the escape handling the owner still wants | CO-M1 | M |

## 7. Close the read-only role gaps

Parent effort: L

| Item | Findings | Effort |
|---|---|---|
| Deny write tools for read-only roles and fail the checkout guard closed | WF-M1 / G7-22, G7-12, G7-13 | L |

Re-read the agent files before changing them. This run did not re-verify the code.

## 8. Fix export-count and rule drift

Parent effort: S

| Item | Findings | Effort |
|---|---|---|
| Make the export guard match "exported symbols" and scan `.claude/rules/` | AR-L1 / F27 | S |
| Correct 95/93/30 counts in the matrix and the rules | AR-L1, DO-M1, DO-L2 | S |
| Add `date` and `time` to the wire rule, and point `PAGE_SIZE` at `odbc_types.rs` | AR-L2, AR-L3, DO-L1 | S |
| Refresh the agent count in `docs/ai-assisted-development.md` | DO-M2 | S |
| Update stale wire rule lists V6–V9 | WI-L2 | M |

`.claude/` edits stay operator-applied.

## 9. Re-check the remaining low tracked items

Parent effort: M

Do these on a Windows host with `pwsh`, and re-read the code before closing anything.

| Item | Findings | Effort |
|---|---|---|
| C4-4, C4-15 | CO-L1, CO-L2 | S |
| T7 Java idle future | CN-L1 | S |
| Join the async worker thread | CN-L2, ME-L1 | M |
| G5-11 unaligned writes, G5-5 poison | FF-L1, FF-L2 | M |
| G3-4 disconnect contract | ME-L1 | S |
| P25 blocking pool, measure first | PE-L1 | M |
| S5, S8, S14 | SE-L1, SE-L2, SE-L4 | S |
| Q7, Q12, Q13 | TQ-L1, TQ-L2, TQ-L3 | M |
| V5 sample routers | WI-L1 | M |
| W7, W9, W16, W17, W20, W28–W31 | WF-L1, WF-L2, WF-L3 | M |
| Re-run the backlog scan and refresh stale items | BL-M1, BL-L1, BL-L2 | M |

## Suggested first week of work

1. Human decisions on D89 and D90.
2. Refresh G8-7.
3. Fix the export-count guard and the stale counts.
4. Finish the DP4 residuals.
