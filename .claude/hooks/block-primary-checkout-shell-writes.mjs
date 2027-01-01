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

// .worktrees/lane1 and .worktrees/lane2 belong to the runner (CLAUDE.md
// Worktrees). Checked from any cwd, including another lane worktree using a
// relative path such as ../lane1.
const laneWorktreePath = /(?:^|[\\/\s'"`])lane[12](?=[\\/'"`\s]|$)/i;
const deletionVerb =
  /\b(?:rm|rmdir|rd|del|Remove-Item|ri)\b|Directory\]::Delete|Directory::Delete/i;
for (const segment of command.split(/[|;&\n]/)) {
  const worktreeRemove = segment.match(/\bgit\b[^|;&\n]*\bworktree\s+remove\b/i);
  if (worktreeRemove && laneWorktreePath.test(segment)) {
    fail(
      'removing a lane worktree (.worktrees/lane1 or .worktrees/lane2) is forbidden; ' +
        'lane worktrees belong to the runner.',
    );
  }
  if (deletionVerb.test(segment) && laneWorktreePath.test(segment)) {
    fail(
      'deleting a lane worktree (.worktrees/lane1 or .worktrees/lane2) is forbidden; ' +
        'lane worktrees belong to the runner.',
    );
  }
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
        /\bgit\s+(?:-\S+\s+)*(checkout|restore|stash|commit|add|switch)\b/i.test(
          c,
        ),
    },
    {
      name: 'output redirection',
      test: (c) => /(?:^|[^<\-=])>{1,2}(?!&)(?!\s*\$null\b)/i.test(c),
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
