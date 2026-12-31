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
