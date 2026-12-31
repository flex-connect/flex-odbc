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
