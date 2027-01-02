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

## task-architect.md

Replace `you may apply a minimal, targeted repair yourself when that is the
smallest safe change` with:

```text
you may fix a review finding yourself only under the reviewer-fix
ownership rule: severity Low, one or two lines, no behavior change, and
no frozen fixture path, unsafe, FFI, or wire code.
```

Replace the `implemented` triage sentence that starts `Triage findings: a
one-line fallout fix` with:

```text
Triage findings from the mailbox files. You decide who fixes each finding
and write a decision message: `fixed by architect in <sha>` or
`sent to coder`. Fix a finding yourself only when severity is Low, the
change is one or two lines, it changes no behavior (typos, names, comments,
doc wording), and it touches no frozen fixture path, unsafe, FFI, or wire
code. Everything else goes to the coder with the message file path.
After the reviewer returns, read `review-persist.json` in the mailbox.
A missing or failed receipt is not a clean review.
```

Replace `You may not edit implementation code except the one-line fallout fix above.` with:

```text
You may not edit implementation code except a finding that meets the
mailbox self-fix rule above.
```

Replace `the reviewer's findings through you; relay the questions.` with:

```text
the reviewer's findings through mailbox files; pass the message path, not
the full text.
```

Add after the context-size rule:

```text
- Mailbox: give each subagent the absolute path of
  `.local/queue/tasks/<id>/msgs/`. Pass only message file paths and your
  decisions. Require a short return summary: status, mailbox paths, and a
  one-line outcome. The persist hook writes reviewer findings from
  `agent_transcript_path`. After review, read `review-persist.json`.
  Retries and resumes keep existing mailbox messages.
```

## task-coder.md

Replace `discuss it with the tester through the architect` with:

```text
write a spec-defect mailbox message to the absolute mailbox path in the
spawn prompt. The architect passes that path to the tester.
```

Replace `present your evidence through the architect` with:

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
  The final message is only a short summary: status, count, outcome, and
  for each finding severity, security, size, file:line + symbol. Always
  flag security findings in the summary. The persist hook writes those
  findings. Never apply fixes.
```

Replace `respond with the reference evidence through the architect` with:

```text
return the reference evidence in a mailbox finding block for the persist
helper.
```

## Hook and settings

Keep `.claude/hooks/block-reviewer-writes.mjs` denying every reviewer
`Write`/`Edit` and file-writing shell command.

Add this `SubagentStop` block to `.claude/settings.json`:

```json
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

The hook reads `agent_transcript_path`, not the parent `transcript_path`.
It reads `FLEX_ODBC_QUEUE_TASK` and `FLEX_ODBC_QUEUE_PATH`. If either is
missing, it fails and does not write a worktree mailbox.

If a lane worktree cannot read the primary `.local/queue` folder, add that
folder to `additionalDirectories` in local settings.
