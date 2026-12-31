# Reviewer read-only hook and PR watcher shell removal — applyable proposal

- Targets: `.claude/settings.json`, new `.claude/hooks/block-reviewer-writes.mjs`,
  `.claude/agents/task-reviewer.md`, `.claude/agents/task-pr-watcher.md`.
- Status: applied 2026-12-31 (PR #1191, `ca2a4bb1`): sections 1-4 applied
  (`block-reviewer-writes.mjs` installed, `task-reviewer.md` carries the hook
  sentence, `task-pr-watcher` has `tools: Read, Grep` and the no-shell body).
  Section 5 (alternative) was not taken. The sections below are the proposal as
  written, not the current tree.
- Contract: `docs/workflow/agreed-findings.md` G7-22;
  `.claude/agents/task-reviewer.md:4`,
  `.claude/agents/task-pr-watcher.md:4`, `docs/ai-assisted-development.md`
  §4.1.
- Scope: enforce the read-only role of `task-reviewer` with a `PreToolUse` hook
  keyed on the agent type. PR #993 has `task-pr-watcher` run
  `scripts/pr-state.ps1` itself; if this draft later removes the watcher's
  shell, allow that one helper and have the architect pass the JSON. The runner half
  (recording the reviewer-start tip and status and blocking on a change) is
  already implemented in `scripts/queue-runner.ps1` and
  `scripts/queue-control.ps1`.

## 1. New hook: `.claude/hooks/block-reviewer-writes.mjs`

`PreToolUse` on `Bash|PowerShell|Edit|Write|MultiEdit|NotebookEdit`. The hook
reads `payload.agent_type` or `payload.agent_name`. When the agent is
`task-reviewer`, it denies `Edit`/`Write`/`MultiEdit`/`NotebookEdit`, shell
writes (`git add|commit|checkout|restore|stash`, file-writing cmdlets, `>`
redirection), `git push`, and mutating `gh pr` commands (`merge`, `create`,
`comment`, `ready`), exiting 2 with a message. Unknown agent types are allowed.

```javascript
// PreToolUse guard: keep read-only agents from writing.
// Keyed on payload.agent_type or payload.agent_name. Unknown agents are allowed.

import { readFileSync } from 'node:fs';

function deny(message) {
  process.stderr.write(`Blocked: ${message}\n`);
  process.exit(2);
}

let payload;
try {
  payload = JSON.parse(readFileSync(0, 'utf8'));
} catch {
  process.exit(0);
}

const agent = payload.agent_type ?? payload.agent_name ?? '';
if (agent !== 'task-reviewer') process.exit(0);

const tool = payload.tool_name ?? '';
if (['Edit', 'Write', 'MultiEdit', 'NotebookEdit'].includes(tool)) {
  deny(`task-reviewer is read-only; ${tool} is not allowed.`);
}

if (tool === 'Bash' || tool === 'PowerShell') {
  const command = payload.tool_input?.command;
  if (typeof command !== 'string' || command.length === 0) {
    deny('task-reviewer shell command is missing.');
  }
  const patterns = [
    {
      name: 'git index or working-tree mutation',
      test: (c) =>
        /\bgit\b[^|;&\n]*\b(add|commit|checkout|restore|stash)\b/i.test(c),
    },
    {
      name: 'file-writing cmdlet',
      test: (c) =>
        /\b(Set-Content|Out-File|Add-Content|New-Item|Remove-Item|Move-Item|Copy-Item|Rename-Item|Clear-Content|Tee-Object)\b/i.test(
          c,
        ),
    },
    {
      name: 'output redirection',
      test: (c) => /(?:^|[^<\-])>{1,2}(?!&)/.test(c),
    },
    {
      name: 'git push',
      test: (c) => /\bgit\b[^|;&\n]*\bpush\b/i.test(c),
    },
    {
      name: 'mutating gh pr command',
      test: (c) => /\bgh\s+pr\s+(merge|create|comment|ready)\b/i.test(c),
    },
  ];
  for (const pattern of patterns) {
    if (pattern.test(command)) {
      deny(`task-reviewer is read-only; ${pattern.name} is not allowed.`);
    }
  }
}

process.exit(0);
```

## 2. `.claude/settings.json` — hook entry

Add this entry to `hooks.PreToolUse` (the existing entries stay):

```json
      {
        "matcher": "Bash|PowerShell|Edit|Write|MultiEdit|NotebookEdit",
        "hooks": [
          {
            "type": "command",
            "command": "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/block-reviewer-writes.mjs\"",
            "timeout": 15
          }
        ]
      }
```

## 3. `.claude/agents/task-reviewer.md`

The frontmatter `tools:` line stays `Bash, PowerShell, Read, Glob, Grep,
WebFetch`; the reviewer still needs the shell for read-only checks and the
gate. The hook enforces read-only. Add one sentence to the opening paragraph.

### Before (verbatim, lines 8-9)

```markdown
You are the reviewer for flex-odbc. Read and test only. Do not edit, commit,
push, or merge.
```

### After (verbatim replacement)

```markdown
You are the reviewer for flex-odbc. Read and test only. Do not edit, commit,
push, or merge. A `PreToolUse` hook enforces this: `Edit`/`Write`/`MultiEdit`,
file-writing cmdlets, `git add`/`commit`/`checkout`/`restore`/`stash`,
`git push`, and mutating `gh pr` commands are denied for `task-reviewer`.
```

## 4. `.claude/agents/task-pr-watcher.md` — remove the shell

Current tree: the watcher runs `.\scripts\pr-state.ps1 -PrNumber <n>` once
and returns its JSON, including exit code `3` (budget expired, pending JSON
still printed). If this draft is applied later, the architect runs that
helper and passes the JSON to the watcher. The watcher keeps `Read` and
`Grep` for the brief and repository context, and has no shell.

### Frontmatter before (verbatim, lines 1-6)

```yaml
---
name: task-pr-watcher
description: Use by task-architect during delivery follow-up to poll a flex-odbc pull request read-only and report check, conflict, and mergeability state. Never edits, pushes, or merges.
tools: Bash, PowerShell, Read, Grep
model: haiku
---
```

### Frontmatter after

```yaml
---
name: task-pr-watcher
description: Use by task-architect during delivery follow-up to poll a flex-odbc pull request read-only and report check, conflict, and mergeability state. Never edits, pushes, or merges.
tools: Read, Grep
model: haiku
---
```

### Body before (verbatim, lines 8-20)

```markdown
You are the PR watcher for flex-odbc. `task-architect` starts you after the
queue runner submits a pull request. You are read-only: never edit, commit,
push, merge, or mutate the queue.

Poll with the read-only `gh` commands the session allows:

- `gh pr view <n> --json state,mergeable,mergeStateStatus,statusCheckRollup,url`
- `gh pr checks <n>` for a compact rollup
- `gh pr diff <n> --name-only` when the architect asks for the changed paths

Poll every 15 to 30 seconds up to the budget in the brief (default five
minutes). Stop as soon as the state is terminal: every check completed, a
failure appears, or the PR conflicts, closes, or merges.
```

### Body after (verbatim replacement)

```markdown
You are the PR watcher for flex-odbc. `task-architect` starts you after the
queue runner submits a pull request. You are read-only: never edit, commit,
push, merge, or mutate the queue.

You have no shell. The architect runs the read-only
`.\scripts\pr-state.ps1 -PrNumber <n>` (or passes its JSON output) and gives
you the result. Interpret the JSON and return it unchanged when it is already
in the required shape; if the architect gives you raw `gh` output, compute the
same state.

Stop as soon as the state is terminal: every check completed, a failure
appears, or the PR conflicts, closes, or merges.
```

The JSON schema and rules (lines 22-37) are unchanged.

## 5. Alternative: keep the shell with a read-only helper hook

If the operator prefers to keep `tools: Bash, PowerShell, Read, Grep` on
`task-pr-watcher`, add a `PreToolUse` hook keyed on the agent type that allows
only `.\scripts\pr-state.ps1` and, when changed paths are requested,
`gh pr diff`, and denies every other shell command. The frontmatter and body
stay as they are after PR #993.

New `.claude/hooks/block-pr-watcher-shell.mjs`:

```javascript
// PreToolUse guard: task-pr-watcher may run only read-only gh pr commands.
// Unknown agents are allowed.

import { readFileSync } from 'node:fs';

function deny(message) {
  process.stderr.write(`Blocked: ${message}\n`);
  process.exit(2);
}

let payload;
try {
  payload = JSON.parse(readFileSync(0, 'utf8'));
} catch {
  process.exit(0);
}

const agent = payload.agent_type ?? payload.agent_name ?? '';
if (agent !== 'task-pr-watcher') process.exit(0);

const tool = payload.tool_name ?? '';
if (tool !== 'Bash' && tool !== 'PowerShell') process.exit(0);

const command = payload.tool_input?.command;
if (typeof command !== 'string' || command.length === 0) {
  deny('task-pr-watcher shell command is missing.');
}

if (/[;&|\r\n`]|\$\(/.test(command)) {
  deny('task-pr-watcher may run one read-only gh pr command at a time.');
}

if (!/^\s*gh\s+pr\s+(view|checks|diff)\b/i.test(command)) {
  deny(
    'task-pr-watcher may run only gh pr view, gh pr checks, and gh pr diff.',
  );
}

process.exit(0);
```

Settings entry for the alternative:

```json
      {
        "matcher": "Bash|PowerShell",
        "hooks": [
          {
            "type": "command",
            "command": "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/block-pr-watcher-shell.mjs\"",
            "timeout": 15
          }
        ]
      }
```

## Apply steps

1. Add `.claude/hooks/block-reviewer-writes.mjs` (section 1) and add the
   `PreToolUse` entry from section 2 to `.claude/settings.json`.
2. Apply the `task-reviewer.md` body edit from section 3.
3. Apply the `task-pr-watcher.md` frontmatter and body edits from section 4.
   If the operator chooses the alternative, skip section 4 and add
   `block-pr-watcher-shell.mjs` plus its settings entry from section 5.
4. Restart every lane shell and interactive session so the new settings and
   hooks load.

## Verification

- `node --check .claude/hooks/block-reviewer-writes.mjs` exits 0.
- `Get-Content .claude/settings.json -Raw | ConvertFrom-Json` succeeds.
- Sample payloads piped to `block-reviewer-writes.mjs`:
  - `{"agent_type":"task-reviewer","tool_name":"Edit","tool_input":{"file_path":"sdk/src/lib.rs"}}`
    exits 2.
  - `{"agent_type":"task-reviewer","tool_name":"PowerShell","tool_input":{"command":"git commit -m x"}}`
    exits 2.
  - `{"agent_type":"task-reviewer","tool_name":"PowerShell","tool_input":{"command":"Set-Content a.txt x"}}`
    exits 2.
  - `{"agent_type":"task-reviewer","tool_name":"PowerShell","tool_input":{"command":"git push origin feat/x"}}`
    exits 2.
  - `{"agent_type":"task-reviewer","tool_name":"PowerShell","tool_input":{"command":"gh pr merge 1"}}`
    exits 2.
  - `{"agent_type":"task-reviewer","tool_name":"PowerShell","tool_input":{"command":"cargo test -q -p flex-odbc"}}`
    exits 0.
  - `{"agent_type":"task-coder","tool_name":"Edit","tool_input":{"file_path":"sdk/src/lib.rs"}}`
    exits 0 (unknown or other agent types are allowed).
- Sample payloads piped to the alternative `block-pr-watcher-shell.mjs`:
  - `{"agent_type":"task-pr-watcher","tool_name":"PowerShell","tool_input":{"command":"gh pr view 12 --json state,mergeable"}}`
    exits 0.
  - `{"agent_type":"task-pr-watcher","tool_name":"PowerShell","tool_input":{"command":"gh pr checks 12"}}`
    exits 0.
  - `{"agent_type":"task-pr-watcher","tool_name":"PowerShell","tool_input":{"command":"gh pr diff 12 --name-only"}}`
    exits 0.
  - `{"agent_type":"task-pr-watcher","tool_name":"PowerShell","tool_input":{"command":"gh pr merge 12"}}`
    exits 2.
  - `{"agent_type":"task-pr-watcher","tool_name":"PowerShell","tool_input":{"command":"gh pr view 12; git push origin main"}}`
    exits 2.
- `task-pr-watcher.md` frontmatter has `tools: Read, Grep` (or the alternative
  hook is installed and the frontmatter is unchanged).
- `docs/ai-assisted-development.md` §4.1 matches the applied choice:
  `task-pr-watcher` has no shell (or runs only `gh pr view`/`checks`/`diff`),
  and `task-reviewer` is read-only via the hook.
