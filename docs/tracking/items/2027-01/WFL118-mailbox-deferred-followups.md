---
id: WFL118-mailbox-deferred-followups
kind: issue
state: resolved
status_text: resolved (2027-01-02, reused-id cleanup, manual -Done/-Remove cleanup, Windows id disambiguation, strict severity, and attempt/round/in_reply_to fields implemented, PR #1251)
title: mailbox follow-ups for reused ids, manual cleanup, Windows id collisions, severity, and message fields
date: 2027-01-02
track: workflow
priority: low
effort: M
rationale: WFL117 landed the per-task mailbox, but leftover folders, manual cleanup, Windows id collisions, severity checks, and message-field structure were deferred so the first mailbox landing could stay limited.
evidence: `scripts/queue-runner/queue-store.ps1:581-624`, `scripts/queue-runner/queue-store.ps1:940-948`, `docs/tracking/items/2027-01/WFL117-coder-tester-reviewer-mailbox.md`
action: implement the deferred mailbox follow-ups listed in Needed.
summary: finish the deferred mailbox follow-ups from WFL117: reused-id leftovers, manual -Done and -Remove cleanup, trailing-dot and reserved-name Windows id collisions, stricter severity validation, and separate attempt, round, and in_reply_to fields with tighter size definitions.
source: PR #1236 review follow-up (2027-01-02)
updated: 2027-01-02
---

- Function: workflow
- Found by: operator, while finishing PR #1236 for WFL117
- Observed: WFL117 created `.local/queue/tasks/<id>/msgs/` and deferred
  several mailbox edge cases. A reused task id can keep an old mailbox
  folder if cleanup did not run. Manual `-Done` and `-Remove` do not yet
  share the done-path mailbox cleanup. Mailbox-id sanitizing can still
  collide on Windows for trailing dots and reserved names. Finding
  `severity` is not strictly validated. Message files do not yet have
  separate `attempt`, `round`, and `in_reply_to` fields, and `size`
  definitions are still loose. The existing `refs` field already links
  commits and replies.
- Expected: those follow-ups are tracked separately from WFL117. WFL117 is
  resolved; the operator dropped the after measurement of architect prompt
  tokens.
- Needed: clean leftover mailbox folders when a task id is reused after a
  failed cleanup; run mailbox cleanup on manual `-Done` and `-Remove`;
  reject or disambiguate trailing-dot and reserved-name Windows task ids;
  validate finding `severity` strictly; add separate `attempt`, `round`,
  and `in_reply_to` fields and tighter `size` definitions.
- Related: WFL117
- Source PR: #1236
- PR: #1251
- Resolved (2027-01-02): claim-time mailbox init clears leftovers for a
  reused id, manual `-Done` and `-Remove` run mailbox cleanup, mailbox ids
  disambiguate trailing-dot and reserved Windows device names while log ids
  normalize to a safe name,
  finding severity is validated as `low`/`medium`/`high`/`critical`, and
  message files carry separate `attempt`, `round`, and `in_reply_to` fields
  with tighter `size` definitions.
