// PreToolUse guard: keep agent worktrees under the repository's .worktrees/.
//
// The Agent tool's `isolation: "worktree"` makes the harness create a
// worktree under .claude/worktrees/agent-<id>. This project gives every task
// its own .worktrees/<slug> worktree instead, so the harness-managed form is
// refused with a message that names the repository convention.

import { readFileSync } from 'node:fs';

let payload;
try {
  payload = JSON.parse(readFileSync(0, 'utf8'));
} catch {
  process.exit(0);
}

if (payload.tool_name !== 'Agent') process.exit(0);
const input = payload.tool_input ?? {};
if (input.isolation !== 'worktree') process.exit(0);

process.stderr.write(
  'Blocked: the Agent tool worktree isolation creates ' +
    '.claude/worktrees/agent-<id>, outside this repository\'s convention.\n' +
    'Create the task worktree under .worktrees/<slug> with ' +
    '`git worktree add .worktrees/<slug> -b <feat|fix>/<slug>` and run the ' +
    'task there. Remove it with `git worktree remove .worktrees/<slug>` and ' +
    'delete its branch once the PR merges or closes.\n',
);
process.exit(2);
