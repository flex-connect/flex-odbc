# WFL117 operator agent-doc text

`.claude/**` is operator-only. Apply the snippets below on the task branch.
Keep `task-reviewer` and `second-family-reviewer` read-only. Do not grant
them `Write`. Persist reviewer findings with the SubagentStop hook and
`scripts/persist-reviewer-mailbox.ps1`. `-QueuePath` is required and must
be the absolute primary queue file.

The applied agent docs keep this contract: mailbox folder
`.local/queue/tasks/<id>/msgs/`; fields `from`, `to`, `type`, `refs`; types
`spec-defect`, `revision`, `finding`, `fix`, and `decision`; finding `size`
`trivial`, `small`, or `normal`; immutable `NNNN-<from>-<type>.md` files;
a short return summary; the reviewer never applies fixes; the architect decides who fixes each finding and records `fixed by architect in <sha>` or
`sent to coder`; self-fix only when severity is Low, the change is one or
two lines, it changes no behavior, and it touches no frozen fixture path,
unsafe, FFI, or wire code; the 3-round limit stays.

Reviewer output uses two assistant messages. The earlier message holds the
full `mailbox` finding blocks, or no blocks on a clean review. A later tool
call does not start a new review round. The final message is only this
summary:

```text
status: clean
count: 0
security: none
outcome: pass
```

or, when there are findings:

```text
status: findings
count: 1
security: none
outcome: one low finding
```

A security finding uses the existing reviewer line
`security: <severity> <file:line>`. The summary then uses that same form,
for example `security: high sdk/src/ffi.rs:40`, and the mailbox finding
body starts with `security: <severity>`.

## task-architect.md

Replace this exact text:

```text
you may apply a minimal, targeted repair
yourself when that is the smallest safe change
```

with:

```text
you may fix a review finding yourself only under the reviewer-fix
ownership rule: severity Low, one or two lines, no behavior change, and
no frozen fixture path, unsafe, FFI, or wire code
```

Replace this exact triage text:

```text
Triage findings: a
  one-line fallout fix you may apply yourself and must name in your report;
  anything substantive goes back to `task-coder` through a new Agent call.
```

with:

```text
Triage findings from the mailbox files. You decide who fixes each finding
and write a decision message: `fixed by architect in <sha>` or
`sent to coder`. Fix a finding yourself only when severity is Low, the
change is one or two lines, it changes no behavior (typos, names, comments,
doc wording), and it touches no frozen fixture path, unsafe, FFI, or wire
code. Everything else goes to the coder with the message file path.
Immediately when each reviewer returns, and before checkpointing
reviewer-done, read `review-persist-<agent-type>.json` for that reviewer.
A missing, pending, or failed receipt is not a clean review.
```

Replace this exact text:

```text
You may not edit
  implementation code except the one-line fallout fix above.
```

with:

```text
You may not edit
  implementation code except a finding that meets the mailbox self-fix
  rule above.
```

Replace `the reviewer's findings through you; relay the questions.` with:

```text
the reviewer's findings through mailbox files; pass the message path, not
the full text.
```

The current committed architect file still needs the remaining edits in
`Remaining .claude edits` below.

## task-coder.md

Replace this exact text:

```text
discuss it with the
  tester through the architect
```

with:

```text
write a spec-defect mailbox message to the absolute mailbox path in the
spawn prompt. The architect passes that path to the tester.
```

Replace this exact text:

```text
present your evidence
  through the architect
```

with:

```text
write a mailbox message with your evidence. The architect passes the path.
```

Add:

```text
- Write spec-defect and fix messages as immutable
  `NNNN-task-coder-<type>.md` files with `from`, `to`, `type`, and `refs`.
  Return a short summary: status, mailbox paths, and a one-line outcome.
```

## task-tester.md

Replace `When the coder raises a spec/test defect through the architect` with:

```text
When the coder raises a spec/test defect in a mailbox message
```

Add:

```text
- Write revision messages to the absolute mailbox path in the spawn prompt
  as immutable `NNNN-task-tester-revision.md` files with `from`, `to`,
  `type: revision`, and `refs`. Return a short summary: status, mailbox
  paths, and a one-line outcome.
```

## task-reviewer.md

Keep the read-only opening. Add:

```text
- Stay read-only. Do not write mailbox files. Put full `mailbox` finding
  blocks in an earlier assistant message with `from`, `to`, `type: finding`,
  `refs`, `severity`, and `size` (`trivial`, `small`, or `normal`).
  A security finding body starts with `security: <severity>`. You may use
  tools after that message. Then send a separate final message that is only
  this short summary: `status: clean` or `status: findings`, `count: <n>`,
  and `count: 0` when clean, `security: none` or
  `security: <severity> <file:line>`, and `outcome: <one line>`. Do not put
  mailbox blocks in the final message. The persist hook writes those
  findings. The reviewer never applies fixes.
```

Replace this exact text:

```text
respond with the reference evidence through
  the architect
```

with:

```text
return the reference evidence in a mailbox finding block for the persist
helper.
```

Replace this exact text:

```text
- Report in 40 lines or fewer. List findings only as severity, the symbol or
  test name, and a one-line fix. If every check passes, one line: `pass`.
```

with:

```text
- Put findings in the earlier mailbox message. The final message is only
  the short summary above. A clean review uses `count: 0`.
```

## second-family-reviewer.md

Keep the read-only opening. Add the same reviewer mailbox rule used for
`task-reviewer.md`.

Replace this exact text:

```text
- Report findings only as severity, `file:line`, and a one-line fix. If every
  check passes, one line: `pass`. Report in 40 lines or fewer.
```

with:

```text
- Stay read-only. Do not write mailbox files. Put full `mailbox` finding
  blocks in an earlier assistant message with `from`, `to`, `type: finding`,
  `refs`, `severity`, and `size` (`trivial`, `small`, or `normal`).
  A security finding body starts with `security: <severity>`. You may use
  tools after that message. Then send a separate final message that is only
  this short summary: `status: clean` or `status: findings`, `count: <n>`,
  and `count: 0` when clean, `security: none` or
  `security: <severity> <file:line>`, and `outcome: <one line>`. Do not put
  mailbox blocks in the final message. The persist hook writes those
  findings. The reviewer never applies fixes.
```

## Hook and settings

Keep `.claude/hooks/block-reviewer-writes.mjs` denying every reviewer
`Write`/`Edit` and file-writing shell command.

Add these blocks to `.claude/settings.json`. SubagentStop
`additionalContext` is delivered to the subagent, not the parent architect.
The `Agent` PostToolUse hook reads the receipt and reports a missing,
pending, or failed persist to the architect.

```json
"SubagentStart": [
  {
    "matcher": "task-reviewer|second-family-reviewer",
    "hooks": [
      {
        "type": "command",
        "command": "pwsh",
        "args": [
          "-NoProfile",
          "-File",
          "${CLAUDE_PROJECT_DIR}/scripts/persist-reviewer-mailbox-hook.ps1"
        ],
        "timeout": 30
      }
    ]
  }
],
"SubagentStop": [
  {
    "matcher": "task-reviewer|second-family-reviewer",
    "hooks": [
      {
        "type": "command",
        "command": "pwsh",
        "args": [
          "-NoProfile",
          "-File",
          "${CLAUDE_PROJECT_DIR}/scripts/persist-reviewer-mailbox-hook.ps1"
        ],
        "timeout": 30
      }
    ]
  }
]
```

Add this handler to the existing `PostToolUse` array:

```json
{
  "matcher": "Agent|Task",
  "hooks": [
    {
      "type": "command",
      "command": "pwsh",
      "args": [
        "-NoProfile",
        "-File",
        "${CLAUDE_PROJECT_DIR}/scripts/alert-reviewer-mailbox-hook.ps1"
      ],
      "timeout": 15
    }
  ]
}
```

The stop hook reads `agent_transcript_path`, not the parent `transcript_path`.
It reads `FLEX_ODBC_QUEUE_TASK` and `FLEX_ODBC_QUEUE_PATH`. If both are
absent, the hook skips. If only one is set, or the path is not absolute, it
fails and does not write a worktree mailbox.

If a lane worktree cannot read the primary `.local/queue` folder, add that
folder to `additionalDirectories` in local settings.

A background Agent call returns `status: async_launched` before the
reviewer finishes. A resumed reviewer may return through `SendMessage`.
In those cases the architect reads `review-persist-<agent-type>.json`
directly when the reviewer result arrives.

## Remaining .claude edits

The owner applied these `.claude/agents/task-architect.md` edits on the
branch. No further `.claude` file change is required for this round. Do not
grant the reviewer `Write`. The text below is the applied replacement.

Replace this exact text:

```text
- Keep your context small: use the agents' 40-line reports and artifacts on
  disk. Never paste full logs, diffs, or baseline JSON into your context.
```

with:

```text
- Keep your context small: use the agents' short summaries and artifacts on
  disk. Never paste full logs, diffs, or baseline JSON into your context.
```

Replace this exact text:

```text
- Mailbox: give each subagent the absolute path of
  `.local/queue/tasks/<id>/msgs/`. Pass only message file paths and your
  decisions. Require a short return summary: status, mailbox paths, and a
  one-line outcome. The persist hook writes reviewer findings from
  `agent_transcript_path` with `scripts/persist-reviewer-mailbox.ps1`.
  Immediately when each reviewer returns, read
  `review-persist-<agent-type>.json` for that reviewer before
  checkpointing reviewer-done. Retries and resumes keep existing mailbox
  messages.
```

with:

```text
- Mailbox: give each subagent the exact absolute mailbox path supplied in
  this brief. Do not construct `.local/queue/tasks/<id>/msgs/` yourself.
  Pass only message file paths and your decisions. Coder and tester return
  status, mailbox paths, and a one-line outcome. The reviewer final message
  is status, count, security, and outcome. The persist hook writes reviewer
  findings from `agent_transcript_path` with
  `scripts/persist-reviewer-mailbox.ps1`. Immediately when each reviewer
  returns, read `review-persist-<agent-type>.json` for that reviewer before
  checkpointing reviewer-done. For a background or resumed reviewer, read
  that receipt directly when the reviewer result arrives. Retries and
  resumes keep existing mailbox messages.
```
