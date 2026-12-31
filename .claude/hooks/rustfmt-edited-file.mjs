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
