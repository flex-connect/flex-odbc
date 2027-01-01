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
if (agent !== 'task-reviewer' && agent !== 'second-family-reviewer') process.exit(0);

const tool = payload.tool_name ?? '';
if (['Edit', 'Write', 'MultiEdit', 'NotebookEdit'].includes(tool)) {
  deny(`${agent} is read-only; ${tool} is not allowed.`);
}

if (tool === 'Bash' || tool === 'PowerShell') {
  const command = payload.tool_input?.command;
  if (typeof command !== 'string' || command.length === 0) {
    deny(`${agent} shell command is missing.`);
  }
  const patterns = [
    {
      name: 'git index or working-tree mutation',
      test: (c) =>
        /\bgit\s+(?:-\S+\s+)*(add|commit|checkout|restore|stash)\b/i.test(c),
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
      test: (c) => /(?:^|[^<\-=])>{1,2}(?!&)(?!\s*\$null\b)/i.test(c),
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
      deny(`${agent} is read-only; ${pattern.name} is not allowed.`);
    }
  }
}

process.exit(0);
