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
