// PreToolUse guard: refuse whole-file Read of known large files.
//
// Narrow denylist (not a blanket line-count rule): a Read with no offset and
// no limit is denied when the target is under one of the listed paths and is
// over 24 KiB or 400 lines. Any Read with offset or limit is allowed.
// Grep/Glob are unaffected.
//
// Install: copy to .claude/hooks/read-guard.mjs and add a PreToolUse entry
// with matcher "Read" in .claude/settings.json.

import { readFileSync, statSync } from 'node:fs';
import { resolve } from 'node:path';

const MAX_BYTES = 24 * 1024;
const MAX_LINES = 400;

// Path fragments (forward-slash, lower-case) that hold large reference data.
const DENY = [
  '/docs/archive/deferred/',
  '/docs/archive/roadmap.md',
  '/docs/archive/agent-changes/',
  '/docs/audits/',
  '/docs/tracking/items.csv',
  '/test-data/expected/',
  '/.local/queue/tasks.json',
  '/docs/developer/queue-lanes.md',
  '/docs/test-specs/',
];

let payload;
try {
  payload = JSON.parse(readFileSync(0, 'utf8'));
} catch {
  process.exit(0);
}

if (payload.tool_name !== 'Read') process.exit(0);
const input = payload.tool_input ?? {};
if (input.offset !== undefined || input.limit !== undefined) process.exit(0);
const target = input.file_path;
if (typeof target !== 'string' || target.length === 0) process.exit(0);

const cwd = typeof payload.cwd === 'string' ? payload.cwd : process.cwd();
const path = resolve(cwd, target);
const normalized = path.replace(/\\/g, '/').toLowerCase();
if (!DENY.some((fragment) => normalized.includes(fragment))) process.exit(0);

let size;
try {
  const st = statSync(path);
  if (!st.isFile()) process.exit(0);
  size = st.size;
} catch {
  process.exit(0);
}

let lines = 0;
if (size <= MAX_BYTES) {
  try {
    const text = readFileSync(path, 'utf8');
    for (let i = 0; i < text.length; i++) {
      if (text.charCodeAt(i) === 10) lines++;
    }
  } catch {
    process.exit(0);
  }
}

if (size > MAX_BYTES || lines > MAX_LINES) {
  const detail =
    size > MAX_BYTES ? `${Math.round(size / 1024)} KiB` : `${lines} lines`;
  process.stderr.write(
    `Blocked: whole-file Read of ${target} (${detail}).\n` +
      'Use Grep to locate the part you need, then Read with offset/limit ' +
      '(or a narrower range). For JSON/CSV data, query it with a script ' +
      'instead of reading it whole.\n',
  );
  process.exit(2);
}
process.exit(0);
