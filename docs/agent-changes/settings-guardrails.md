# Settings guardrails, hooks, and turn budgets — applyable proposal

- Targets: `.claude/settings.json`, new `.claude/hooks/*.mjs`,
  `.claude/agents/*.md` frontmatter.
- Status: applied 2026-12-31 (PR #1191, `ca2a4bb1`): all five hooks, the
  settings entries, and `maxTurns` on every agent are in the tree. Applied
  against the then-current files where the draft was stale: section 6 deltas
  applied instead of replacing `settings.json`; `maxTurns` 20 for
  `queue-proposer`, 40 for `queue-repair`, 20 for `*-cartographer`, 30 for
  `*-evaluator` for agents absent from the section 8 table. The sections below
  are the proposal as written, not the current tree.
- Contract: `docs/workflow/agreed-findings.md` G7-12, G7-13, G7-17.
- Scope: add fast in-loop feedback (rustfmt after edits, `cargo check` on stop),
  turn budgets on every agent, a fail-closed primary-checkout shell-write guard
  that also catches `git push` to `main`, a toolchain check at session start,
  and narrowed permission allow/deny rules. No behavior change to the runner or
  the queue.

## 1. New hook: `.claude/hooks/rustfmt-edited-file.mjs`

`PostToolUse` on `Edit|Write|MultiEdit`. Formats an edited `.rs` file in place
with `rustfmt --edition 2024 <file>`. Non-`.rs` files and missing files are
skipped. A rustfmt failure is reported to stderr and never blocks the edit
(exit 0).

```javascript
// PostToolUse hook: format an edited Rust file in place.
// Non-.rs files and missing files are skipped. A rustfmt failure is reported
// to stderr but never blocks the edit (exit 0).

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

let payload;
try {
  payload = JSON.parse(readFileSync(0, 'utf8'));
} catch {
  process.exit(0);
}

const input = payload.tool_input ?? {};
const target = input.file_path;
if (typeof target !== 'string' || !target.toLowerCase().endsWith('.rs')) {
  process.exit(0);
}

const cwd = typeof payload.cwd === 'string' ? payload.cwd : process.cwd();
const file = resolve(cwd, target);
if (!existsSync(file)) process.exit(0);

try {
  execFileSync('rustfmt', ['--edition', '2024', file], {
    stdio: ['ignore', 'pipe', 'pipe'],
    encoding: 'utf8',
  });
} catch (error) {
  const detail = (error.stderr || error.message || '').toString().trim();
  process.stderr.write(`rustfmt failed for ${file}: ${detail}\n`);
}
process.exit(0);
```

## 2. New hook: `.claude/hooks/cargo-check-changed-crates.mjs`

`Stop` hook. Derives changed crates from `git diff --name-only HEAD` (staged
and unstaged; falls back to `git diff --name-only` when `HEAD` is absent),
skips when no `.rs` file changed, and runs `cargo check -q -p <crate>` for each
changed crate with a 120-second timeout per crate. On failure it exits 2 with
the compiler output so the agent fixes it before stopping.

```javascript
// Stop hook: cargo check the crates whose Rust files changed.
// Skips when no Rust file changed. Exits 2 with the compiler output on failure
// so the agent fixes it before stopping.

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

const TIMEOUT_MS = 120000;

function git(args, cwd) {
  return execFileSync('git', ['-C', cwd, ...args], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  }).trim();
}

let payload;
try {
  payload = JSON.parse(readFileSync(0, 'utf8'));
} catch {
  process.exit(0);
}

const cwd = typeof payload.cwd === 'string' ? payload.cwd : process.cwd();

let repoRoot;
try {
  repoRoot = git(['rev-parse', '--show-toplevel'], cwd);
} catch {
  process.exit(0);
}

let changed;
try {
  changed = git(['diff', '--name-only', 'HEAD'], repoRoot);
} catch {
  try {
    changed = git(['diff', '--name-only'], repoRoot);
  } catch {
    process.exit(0);
  }
}

const rustFiles = changed
  .split(/\r?\n/)
  .map((line) => line.trim())
  .filter((line) => line.toLowerCase().endsWith('.rs'));
if (rustFiles.length === 0) process.exit(0);

function crateFor(file) {
  let dir = dirname(resolve(repoRoot, file));
  for (;;) {
    const manifest = join(dir, 'Cargo.toml');
    if (existsSync(manifest)) {
      const text = readFileSync(manifest, 'utf8');
      if (/^\s*\[package\]\s*$/m.test(text)) {
        const match = text.match(/^\s*name\s*=\s*"([^"]+)"/m);
        if (match) return match[1];
      }
    }
    const parent = dirname(dir);
    if (parent === dir) return null;
    dir = parent;
  }
}

const crates = [...new Set(rustFiles.map(crateFor).filter(Boolean))].sort();
if (crates.length === 0) process.exit(0);

for (const crate of crates) {
  try {
    execFileSync('cargo', ['check', '-q', '-p', crate], {
      cwd: repoRoot,
      encoding: 'utf8',
      timeout: TIMEOUT_MS,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
  } catch (error) {
    const output = [error.stdout, error.stderr]
      .filter(Boolean)
      .join('\n')
      .trim();
    const reason =
      error.code === 'ETIMEDOUT'
        ? `cargo check -q -p ${crate} timed out after ${TIMEOUT_MS / 1000}s`
        : `cargo check -q -p ${crate} failed`;
    process.stderr.write(`${reason}\n${output}\n`);
    process.exit(2);
  }
}
process.exit(0);
```

## 3. New hook: `.claude/hooks/block-primary-checkout-shell-writes.mjs`

`PreToolUse` on `Bash|PowerShell`. Fails closed (exit 2) on bad input, missing
git, or no repository. Blocks write patterns when the shell runs in the primary
checkout (or the command names the primary root): `cargo fmt` without
`--check`; `Set-Content|Out-File|Add-Content|New-Item|Remove-Item|Move-Item|Copy-Item`;
`git (checkout|restore|stash|commit|add|switch)`; `>` redirection. It also
blocks `git push` targeting `main` (`git push origin main`,
`git push origin HEAD:main`, `git push --force ... main`) in any checkout.

```javascript
// PreToolUse guard: block write patterns in the repository's primary checkout
// and any git push targeting main. Fails closed (exit 2) on bad input, missing
// git, or no repository.

import { execFileSync } from 'node:child_process';
import { readFileSync, realpathSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

function fail(message) {
  process.stderr.write(`Blocked: ${message}\n`);
  process.exit(2);
}

function canonical(path) {
  try {
    return realpathSync.native(path);
  } catch {
    return resolve(path);
  }
}

function samePath(left, right) {
  const a = canonical(left);
  const b = canonical(right);
  return process.platform === 'win32'
    ? a.toLowerCase() === b.toLowerCase()
    : a === b;
}

function git(args, cwd) {
  return execFileSync('git', ['-C', cwd, ...args], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  }).trim();
}

let payload;
try {
  payload = JSON.parse(readFileSync(0, 'utf8'));
} catch {
  fail('invalid hook payload (expected JSON on stdin).');
}

const command = payload.tool_input?.command;
if (typeof command !== 'string' || command.length === 0) {
  fail('hook payload has no command.');
}

const scriptDir = dirname(fileURLToPath(import.meta.url));
let commonDir;
try {
  commonDir = git(
    ['rev-parse', '--path-format=absolute', '--git-common-dir'],
    scriptDir,
  );
} catch {
  try {
    commonDir = resolve(
      scriptDir,
      git(['rev-parse', '--git-common-dir'], scriptDir),
    );
  } catch {
    fail('cannot locate the git repository (is git installed?).');
  }
}
const primaryRoot = dirname(canonical(commonDir));

const cwd = typeof payload.cwd === 'string' ? payload.cwd : process.cwd();
let dir = resolve(cwd);
let repoRoot = null;
let gitIsDirectory = false;
for (;;) {
  try {
    gitIsDirectory = statSync(join(dir, '.git')).isDirectory();
    repoRoot = dir;
    break;
  } catch {
    const parent = dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
}
if (!repoRoot) {
  fail(`cannot determine the repository for ${cwd}.`);
}

const pushSegment = command.match(/\bgit\b[^|;&\n]*\bpush\b[^|;&\n]*/i);
const pushToMain = pushSegment
  ? /(?:^|[\s:])(?:refs\/heads\/)?(?:HEAD:)?main(?=$|[\s:])/i.test(
      pushSegment[0],
    )
  : false;
if (pushToMain) {
  fail(
    'git push targeting main is forbidden; push a feature branch and open a PR.',
  );
}

const inPrimary = gitIsDirectory && samePath(repoRoot, primaryRoot);
const mentionsPrimary = command
  .toLowerCase()
  .includes(primaryRoot.toLowerCase());

if (inPrimary || mentionsPrimary) {
  const patterns = [
    {
      name: 'cargo fmt without --check',
      test: (c) => /\bcargo\s+fmt\b/i.test(c) && !/--check\b/i.test(c),
    },
    {
      name: 'file-writing cmdlet',
      test: (c) =>
        /\b(Set-Content|Out-File|Add-Content|New-Item|Remove-Item|Move-Item|Copy-Item)\b/i.test(
          c,
        ),
    },
    {
      name: 'git working-tree or index mutation',
      test: (c) =>
        /\bgit\b[^|;&\n]*\b(checkout|restore|stash|commit|add|switch)\b/i.test(
          c,
        ),
    },
    {
      name: 'output redirection',
      test: (c) => /(?:^|[^<\-])>{1,2}(?!&)/.test(c),
    },
  ];
  for (const pattern of patterns) {
    if (pattern.test(command)) {
      fail(
        `write pattern (${pattern.name}) in the primary checkout (${primaryRoot}). ` +
          'Run it in a linked worktree instead: .worktrees/<name>.',
      );
    }
  }
}

process.exit(0);
```

## 4. Changed hook: `.claude/hooks/block-primary-checkout-edits.mjs`

Fail closed (exit 2 with a message) on bad input, missing git, or no
repository. The linked-worktree, different-clone, and primary-checkout `.local/`
allowances are unchanged.

```javascript
// PreToolUse guard: keep file edits out of the repository's primary checkout.
// Fails closed (exit 2) on bad input, missing git, or no repository.
//
// Linked worktrees (.worktrees/<name>) are allowed; their .git is a file.
// Harness-managed .claude/worktrees/<name> worktrees are refused below.
// Git-ignored local scheduler state under the primary checkout's .local/ is
// allowed.
// The primary checkout's .git is a directory, and every linked worktree shares
// that directory as its common git dir, so the primary root can be derived
// even when this script runs from inside a worktree.

import { execFileSync } from 'node:child_process';
import { readFileSync, realpathSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

function fail(message) {
  process.stderr.write(`Blocked: ${message}\n`);
  process.exit(2);
}

function canonical(path) {
  try {
    return realpathSync.native(path);
  } catch {
    return resolve(path);
  }
}

function samePath(left, right) {
  const a = canonical(left);
  const b = canonical(right);
  return process.platform === 'win32'
    ? a.toLowerCase() === b.toLowerCase()
    : a === b;
}

function isWithin(path, parent) {
  const base = canonical(parent) + (process.platform === 'win32' ? '\\' : '/');
  const target = canonical(path);
  return process.platform === 'win32'
    ? target.toLowerCase().startsWith(base.toLowerCase())
    : target.startsWith(base);
}

function git(args, cwd) {
  return execFileSync('git', ['-C', cwd, ...args], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  }).trim();
}

let payload;
try {
  payload = JSON.parse(readFileSync(0, 'utf8'));
} catch {
  fail('invalid hook payload (expected JSON on stdin).');
}

const input = payload.tool_input ?? {};
const target = input.file_path ?? input.notebook_path;
if (typeof target !== 'string' || target.length === 0) {
  fail('hook payload has no file_path or notebook_path.');
}

const scriptDir = dirname(fileURLToPath(import.meta.url));

let commonDir;
try {
  commonDir = git(
    ['rev-parse', '--path-format=absolute', '--git-common-dir'],
    scriptDir,
  );
} catch {
  try {
    commonDir = resolve(
      scriptDir,
      git(['rev-parse', '--git-common-dir'], scriptDir),
    );
  } catch {
    fail('cannot locate the git repository (is git installed?).');
  }
}

const primaryRoot = dirname(canonical(commonDir));
const cwd = typeof payload.cwd === 'string' ? payload.cwd : process.cwd();
const targetPath = resolve(cwd, target);

let dir = targetPath;
try {
  if (!statSync(dir).isDirectory()) dir = dirname(dir);
} catch {
  dir = dirname(dir);
}

let repoRoot = null;
let gitIsDirectory = false;
for (;;) {
  try {
    gitIsDirectory = statSync(join(dir, '.git')).isDirectory();
    repoRoot = dir;
    break;
  } catch {
    const parent = dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
}

if (!repoRoot) {
  fail(`${targetPath} is not inside a git repository.`);
}

// Harness-managed agent worktrees are not the repository convention.
if (
  !gitIsDirectory &&
  isWithin(repoRoot, join(primaryRoot, '.claude', 'worktrees'))
) {
  fail(
    `${repoRoot} is a harness-managed worktree. ` +
      'Task worktrees live under .worktrees/<name>; create one there with ' +
      '`git worktree add`.',
  );
}
// A linked worktree (its .git is a file): allow.
if (!gitIsDirectory) process.exit(0);
// A different clone of the repository: allow.
if (!samePath(repoRoot, primaryRoot)) process.exit(0);
// Git-ignored local scheduler state (.local/queue/...) is not repository
// content; allow edits there from the primary checkout.
if (isWithin(targetPath, join(primaryRoot, '.local'))) process.exit(0);

fail(
  `${targetPath} is in the primary checkout (${primaryRoot}). ` +
    'Edit files in a linked worktree instead: .worktrees/<name>.',
);
```

## 5. New hook: `.claude/hooks/check-toolchain.mjs`

`SessionStart` hook. Checks that `node` and `git` are runnable; exits 2 with a
message when either is missing.

```javascript
// SessionStart hook: fail closed when the toolchain is missing.

import { execFileSync } from 'node:child_process';

function check(name, args) {
  try {
    execFileSync(name, args, {
      stdio: ['ignore', 'pipe', 'pipe'],
      encoding: 'utf8',
    });
  } catch (error) {
    process.stderr.write(
      `Blocked: required tool '${name}' is missing or not runnable: ${error.message}\n`,
    );
    process.exit(2);
  }
}

check('node', ['--version']);
check('git', ['--version']);
process.exit(0);
```

## 6. `.claude/settings.json` — permissions before/after

### Before (verbatim, lines 32-42 and 56-67)

```json
      "PowerShell(cargo fmt:*)",
      "PowerShell(cargo clippy:*)",
      "PowerShell(cargo test:*)",
      "PowerShell(cargo build:*)",
      "PowerShell(cargo run:*)",
      "PowerShell(cargo check:*)",
      "PowerShell(dotnet build:*)",
      "PowerShell(dotnet test:*)",
      "PowerShell(dotnet run:*)",
      "PowerShell(dotnet restore:*)",
      "PowerShell(mvn:*)",
```

```json
    "deny": [
      "Bash(git merge:*)",
      "Bash(git rebase:*)",
      "Bash(git reset:*)",
      "Bash(git clean:*)",
      "Bash(gh issue create:*)",
      "PowerShell(git merge:*)",
      "PowerShell(git rebase:*)",
      "PowerShell(git reset:*)",
      "PowerShell(git clean:*)",
      "PowerShell(gh issue create:*)"
    ]
```

### After (replacement entries)

```json
      "PowerShell(cargo fmt:*)",
      "PowerShell(cargo clippy:*)",
      "PowerShell(cargo test:*)",
      "PowerShell(cargo build:*)",
      "PowerShell(cargo run -p flex-odbc-test-harness:*)",
      "PowerShell(cargo run --bin flex-odbc-test-harness:*)",
      "PowerShell(cargo run -p flex-odbc-perf:*)",
      "PowerShell(cargo run --release -p flex-odbc-perf:*)",
      "PowerShell(cargo check:*)",
      "PowerShell(dotnet build:*)",
      "PowerShell(dotnet test:*)",
      "PowerShell(dotnet run --project tools\\sqlserver-baseline:*)",
      "PowerShell(dotnet restore:*)",
      "PowerShell(mvn -B -f samples/java-sample/pom.xml:*)",
```

```json
    "deny": [
      "Bash(git merge:*)",
      "Bash(git rebase:*)",
      "Bash(git reset:*)",
      "Bash(git clean:*)",
      "Bash(git push:*)",
      "Bash(git -C:*)",
      "Bash(git branch -D:*)",
      "Bash(git worktree remove --force:*)",
      "Bash(gh issue create:*)",
      "Bash(gh pr merge:*)",
      "Bash(gh api:*)",
      "PowerShell(git merge:*)",
      "PowerShell(git rebase:*)",
      "PowerShell(git reset:*)",
      "PowerShell(git clean:*)",
      "PowerShell(git push:*)",
      "PowerShell(git -C:*)",
      "PowerShell(git branch -D:*)",
      "PowerShell(git worktree remove --force:*)",
      "PowerShell(gh issue create:*)",
      "PowerShell(gh pr merge:*)",
      "PowerShell(gh api:*)",
      "PowerShell(Remove-Item -Recurse:*)"
    ]
```

Prefix denies are bypassable; the shell-write hook in section 3 is the
enforcement for `git push` to `main` and primary-checkout writes.

## 7. `.claude/settings.json` — full proposed file

```json
{
  "permissions": {
    "allow": [
      "Bash(git status:*)",
      "Bash(git log:*)",
      "Bash(git diff:*)",
      "Bash(git show:*)",
      "Bash(git ls-files:*)",
      "Bash(git branch:*)",
      "Bash(git rev-parse:*)",
      "Bash(git add:*)",
      "Bash(git commit:*)",
      "Bash(git fetch:*)",
      "Bash(git pull:*)",
      "PowerShell(git status:*)",
      "PowerShell(git log:*)",
      "PowerShell(git diff:*)",
      "PowerShell(git show:*)",
      "PowerShell(git ls-files:*)",
      "PowerShell(git branch:*)",
      "PowerShell(git rev-parse:*)",
      "PowerShell(git add:*)",
      "PowerShell(git commit:*)",
      "PowerShell(git fetch:*)",
      "PowerShell(git pull:*)",
      "PowerShell(gh pr view:*)",
      "PowerShell(gh pr list:*)",
      "PowerShell(gh pr checks:*)",
      "PowerShell(gh pr diff:*)",
      "Agent",
      "Skill",
      "PowerShell(cargo fmt:*)",
      "PowerShell(cargo clippy:*)",
      "PowerShell(cargo test:*)",
      "PowerShell(cargo build:*)",
      "PowerShell(cargo run -p flex-odbc-test-harness:*)",
      "PowerShell(cargo run --bin flex-odbc-test-harness:*)",
      "PowerShell(cargo run -p flex-odbc-perf:*)",
      "PowerShell(cargo run --release -p flex-odbc-perf:*)",
      "PowerShell(cargo check:*)",
      "PowerShell(dotnet build:*)",
      "PowerShell(dotnet test:*)",
      "PowerShell(dotnet run --project tools\\sqlserver-baseline:*)",
      "PowerShell(dotnet restore:*)",
      "PowerShell(mvn -B -f samples/java-sample/pom.xml:*)",
      "PowerShell(docker ps:*)",
      "PowerShell(docker inspect:*)",
      "PowerShell(.\\scripts\\test.ps1:*)",
      "PowerShell(scripts\\test.ps1:*)",
      "PowerShell(.\\scripts\\gate.ps1:*)",
      "PowerShell(scripts\\gate.ps1:*)",
      "PowerShell(.\\scripts\\audit.ps1:*)",
      "PowerShell(scripts\\audit.ps1:*)",
      "PowerShell(.\\scripts\\check-audit-deliverable.ps1:*)",
      "PowerShell(scripts\\check-audit-deliverable.ps1:*)",
      "PowerShell(.\\scripts\\build-sdk.ps1:*)",
      "WebFetch(domain:learn.microsoft.com)"
    ],
    "deny": [
      "Bash(git merge:*)",
      "Bash(git rebase:*)",
      "Bash(git reset:*)",
      "Bash(git clean:*)",
      "Bash(git push:*)",
      "Bash(git -C:*)",
      "Bash(git branch -D:*)",
      "Bash(git worktree remove --force:*)",
      "Bash(gh issue create:*)",
      "Bash(gh pr merge:*)",
      "Bash(gh api:*)",
      "PowerShell(git merge:*)",
      "PowerShell(git rebase:*)",
      "PowerShell(git reset:*)",
      "PowerShell(git clean:*)",
      "PowerShell(git push:*)",
      "PowerShell(git -C:*)",
      "PowerShell(git branch -D:*)",
      "PowerShell(git worktree remove --force:*)",
      "PowerShell(gh issue create:*)",
      "PowerShell(gh pr merge:*)",
      "PowerShell(gh api:*)",
      "PowerShell(Remove-Item -Recurse:*)"
    ]
  },
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Edit|Write|MultiEdit|NotebookEdit",
        "hooks": [
          {
            "type": "command",
            "command": "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/block-primary-checkout-edits.mjs\"",
            "timeout": 15
          }
        ]
      },
      {
        "matcher": "Bash|PowerShell",
        "hooks": [
          {
            "type": "command",
            "command": "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/block-primary-checkout-shell-writes.mjs\"",
            "timeout": 15
          }
        ]
      },
      {
        "matcher": "Agent",
        "hooks": [
          {
            "type": "command",
            "command": "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/block-agent-worktree-isolation.mjs\"",
            "timeout": 15
          }
        ]
      }
    ],
    "PostToolUse": [
      {
        "matcher": "Edit|Write|MultiEdit",
        "hooks": [
          {
            "type": "command",
            "command": "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/rustfmt-edited-file.mjs\"",
            "timeout": 30
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/cargo-check-changed-crates.mjs\"",
            "timeout": 600
          }
        ]
      }
    ],
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/check-toolchain.mjs\"",
            "timeout": 15
          }
        ]
      }
    ]
  }
}
```

## 8. Agent frontmatter `maxTurns`

Add `maxTurns` after `model` in every `.claude/agents/*.md` frontmatter. The
values are proposals; the operator may tune them.

| Agent | Before | After |
|---|---|---|
| `task-architect` | `model: opus` | `model: opus` + `maxTurns: 80` |
| `task-coder` | `model: sonnet` | `model: sonnet` + `maxTurns: 60` |
| `task-tester` | `model: sonnet` | `model: sonnet` + `maxTurns: 40` |
| `task-reviewer` | `model: opus` | `model: opus` + `maxTurns: 40` |
| `task-triage` | `model: sonnet` | `model: sonnet` + `maxTurns: 30` |
| `task-pr-watcher` | `model: haiku` | `model: haiku` + `maxTurns: 20` |
| `adr-griller` | `model: opus` | `model: opus` + `maxTurns: 20` |
| `queue-planner` | `model: haiku` | `model: haiku` + `maxTurns: 20` |
| `architecture-cartographer` | `model: haiku` | `model: haiku` + `maxTurns: 20` |
| `document-cartographer` | `model: haiku` | `model: haiku` + `maxTurns: 20` |
| `memory-cartographer` | `model: haiku` | `model: haiku` + `maxTurns: 20` |
| `performance-cartographer` | `model: haiku` | `model: haiku` + `maxTurns: 20` |
| `security-cartographer` | `model: haiku` | `model: haiku` + `maxTurns: 20` |
| `workflow-cartographer` | `model: haiku` | `model: haiku` + `maxTurns: 20` |
| `architecture-evaluator` | `model: opus` | `model: opus` + `maxTurns: 30` |
| `document-evaluator` | `model: opus` | `model: opus` + `maxTurns: 30` |
| `memory-evaluator` | `model: opus` | `model: opus` + `maxTurns: 30` |
| `performance-evaluator` | `model: opus` | `model: opus` + `maxTurns: 30` |
| `security-evaluator` | `model: opus` | `model: opus` + `maxTurns: 30` |
| `workflow-evaluator` | `model: opus` | `model: opus` + `maxTurns: 30` |

Example (`task-coder.md`):

Before:

```yaml
---
name: task-coder
description: ...
tools: Bash, PowerShell, Read, Write, Edit, Glob, Grep
model: sonnet
---
```

After:

```yaml
---
name: task-coder
description: ...
tools: Bash, PowerShell, Read, Write, Edit, Glob, Grep
model: sonnet
maxTurns: 60
---
```

## Apply steps

1. Add the five new hook files under `.claude/hooks/`:
   `rustfmt-edited-file.mjs`, `cargo-check-changed-crates.mjs`,
   `block-primary-checkout-shell-writes.mjs`, `check-toolchain.mjs`, and
   replace `block-primary-checkout-edits.mjs` with section 4.
2. Replace `.claude/settings.json` with section 7 (or apply the permission and
   hook edits from sections 6 and 7).
3. Add `maxTurns` to every `.claude/agents/*.md` frontmatter per section 8.
4. Restart every lane shell and interactive session so the new settings and
   hooks load.

## Verification

- `node --check .claude/hooks/rustfmt-edited-file.mjs` and the same for the
  other four hook files exit 0.
- `Get-Content .claude/settings.json -Raw | ConvertFrom-Json` succeeds.
- Sample payloads:
  - `{"tool_name":"Edit","tool_input":{"file_path":"sdk/src/lib.rs"},"cwd":"<worktree>"}`
    piped to `rustfmt-edited-file.mjs` exits 0 and formats the file.
  - `{"tool_name":"Edit","tool_input":{"file_path":"README.md"},"cwd":"<worktree>"}`
    exits 0 without running rustfmt.
  - `{"tool_name":"PowerShell","tool_input":{"command":"cargo fmt"},"cwd":"<primary>"}`
    piped to `block-primary-checkout-shell-writes.mjs` exits 2; the same
    payload with `cwd` in a linked worktree exits 0.
  - `{"tool_name":"PowerShell","tool_input":{"command":"git push origin main"},"cwd":"<worktree>"}`
    exits 2; `git push origin feat/x` exits 0.
  - `{"tool_name":"PowerShell","tool_input":{"command":"git status"},"cwd":"<primary>"}`
    exits 0.
  - `{"tool_name":"Edit","tool_input":{"file_path":"<primary>/README.md"},"cwd":"<primary>"}`
    piped to `block-primary-checkout-edits.mjs` exits 2; a linked-worktree path
    exits 0; invalid JSON exits 2.
  - `{"tool_name":"Stop","cwd":"<worktree>"}` piped to
    `cargo-check-changed-crates.mjs` exits 0 when no `.rs` file changed and
    exits 2 with compiler output when a changed crate fails to check.
  - `{}` piped to `check-toolchain.mjs` exits 0 when `node` and `git` are on
    `PATH`.
- `git status --porcelain` in the primary checkout is clean after the sample
  payloads (use a scratch worktree for the rustfmt sample).
