# Agent briefs (spawn prompts)

The architect spawns each agent with a brief like the ones below. Fill in the
`<placeholders>`; do not paraphrase away the constraints. Agents never
commit — the architect makes the fixture and implementation commits (D2) from
the handoff reports. The test-first rule ("Do not merge red tests or commit an
`#[ignore]` placeholder") and the replay policy (the `origin` field is advisory
only) are in `.claude/skills/odbc-test-author/SKILL.md`. Decision ids
(D1–D21) are recorded in `docs/adr/0045-development-decisions.md`.

## Mailbox

The runner creates the per-task mailbox folder
`.local/queue/tasks/<id>/msgs/` at claim and removes the per-task folder at
done; manual `-Done` and `-Remove` run the same per-task mailbox cleanup. Retries and resumes keep existing messages, but a reused task id starts
fresh: a claim whose task record lacks `mailbox_initialized` clears leftover
messages. Mailbox ids disambiguate trailing-dot ids (`task.` vs
`task`) and reserved Windows device names (case-insensitive `CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, including names with an extension such as `CON.txt`); all-dots ids are rejected. Log ids are normalized to a safe name with no trailing dot and not a reserved Windows device name. Briefs give the absolute
mailbox path. Subagents write small structured message files there instead of
pasting full text into the next agent's prompt. Each file is immutable and
named `NNNN-<from>-<type>.md`. Each message file carries `from`, `to`,
`type` (`spec-defect`, `revision`, `finding`, `fix`, or `decision`), `refs`
(file:line and commit), and the separate optional fields `attempt` (attempt
number), `round` (iteration round), and `in_reply_to` (file name of the
message being answered); findings also carry `severity`, which must be one of `low`, `medium`, `high`, or `critical` (lowercase only; any other or missing severity is rejected), and `size`, defined tightly:
- `trivial`: one or two lines with no behavior change (typo, name, comment, doc wording).
- `small`: a localized change in one file or function, with no public API or wire change.
- `normal`: everything else: multiple files, or a behavior, public API, or wire change.

The architect writes `decision` messages
and passes only the message file paths and its decisions to the next agent.
Coder and tester return status, mailbox paths, and a one-line outcome.
The reviewer final message is status, count, security, and outcome.

The reviewer never applies fixes and stays read-only. Full `mailbox`
finding blocks go in an earlier assistant message. Tool calls after that
message do not start a new review round. The final message is a separate
short summary with this exact shape: `status: clean` or `status: findings`,
`count: <n>` (`0` on a clean review), `security: none` or
`security: <severity> <file:line>`, and `outcome: <one line>`. The
SubagentStop hook reads `agent_transcript_path` and
`scripts/queue-runner/persist-reviewer-mailbox.ps1` writes those findings. Immediately
when each reviewer returns, and before `reviewer-done`, read
`review-persist-<agent-type>.json` for that reviewer. A missing, pending,
or failed receipt is not a clean review. The architect decides who fixes each finding and records the
outcome in the mailbox, either `fixed by architect in <sha>` or `sent to coder`.
The architect fixes a finding itself only when severity is Low, the change is
one or two lines, it changes no behavior (typos, names, comments, doc wording),
and it touches no frozen fixture path, unsafe, FFI, or wire code; everything
else goes to the coder with the message file path. Frozen-file changes still
need the tester route and a `Fixture-Revision:` trailer; the 3-round limit
stays.

**Tester** (before implementation):

```text
Target: <function> (Phase <n>).
Read the phase entry in docs/archive/phases.md.
Read .claude/agents/task-tester.md and follow
.claude/skills/odbc-test-author/SKILL.md exactly.
Reference: <ODBC reference URL(s) for the function>. Fetch the page once and
write the spec's verbatim Reference digest (Returns, SQLSTATE, argument rules).
Plan constraints: <the decisions that govern this function, e.g. D1/D8/D10>.
Add scenarios to tools/sqlserver-baseline/Scenarios/<Domain>Scenarios.cs
(append; Catalog order is fixed), capture with the baseline tool, update
REQUIRED_SCENARIOS, classify every scenario per the skill's replay policy,
and write docs/test-specs/<phase>/<function>.md. One line per scenario.
Do not implement driver behavior. Do not commit. Stay available after the
handoff for questions routed through the architect.
Write revision messages to the absolute task mailbox path in the spawn
prompt (from, to, type: revision, refs file:line and commit). Use a new
immutable NNNN-task-tester-revision.md file. Return a short summary: status,
mailbox paths, and a one-line outcome.
Report the skill's handoff in 40 lines or fewer: files changed; commands and
pass/fail; scenario names; spec path; per-scenario classification (golden
list, PENDING_REPLAY entry, or auto-pending call); deferred/conflict items.
No plan recap, logs, or diffs.
```

**Coder** (after the tester's report):

```text
Target: <function> (Phase <n>).
Read the phase entry in docs/archive/phases.md.
Read .claude/agents/task-coder.md and the spec at
docs/test-specs/<phase>/<function>.md, including its Reference digest.
Extract only this function's scenarios from
test-data/expected/function-baselines.json (do not read the file whole).
Fetch the ODBC reference page only if the digest and the captures leave a
question open, and say so: <ODBC reference URL(s) for the function>.
Plan constraints: <same decisions, plus any spine files allowed in this
commit per D2>.
Implement per the spec: ffi/ under guard_with_handle, proto messages and
dispatch, mock handler with failure modes, the three sample dispatchers,
export lists, the DriverApi surface, and the replay runner mapping. Move the
function's scenarios out of PENDING_REPLAY in the same change and update the
golden lists; the staleness test names anything left behind.
If a captured step or the spec is ambiguous or looks wrong, stop and report
the question instead of guessing; write a spec-defect mailbox message and
the architect will pass that path to the tester. Do not edit the spec or
baseline, and never change an expectation to make the implementation pass.
Publish coder sub-stage progress through queue-control's locked checkpoint as
each sub-stage completes. Pass `-QueuePath '<queue path>'` when running in a
lane worktree:
`.\scripts\queue-control.ps1 -Checkpoint <task-id> -Event <slug> -Detail '<one-line text>' -QueuePath '<queue path>'`.
Slugs in order:
`sdk-implemented`, `mock-implemented`, `sample-rust`, `gate-start`,
`gate-done`; each marks completion, so the interval from the previous event is
that sub-stage's duration. The coder lands the host, mock, tests, and the Rust
sample in the function PR; the runner queues the C# and Java sample follow-ups
(see `docs/developer/ai-assisted-development.md` §4), so the coder does not
emit `sample-csharp` or `sample-java` in the function PR.
Host-local functions skip the sample event; wide forms normally skip
`mock-implemented` and the sample event. Write `gate-start` right before the D3
gate and `gate-done` when it is green. Missing events are valid. Publish
progress only through `-Checkpoint`; never print progress to stdout.
While iterating, run only the affected tests quietly. Run the D3 gate once
right before handoff (`.\scripts\gate.ps1`; fmt, clippy, and
`.\scripts\test.ps1`, skipped when the diff is documentation-only) with
PowerShell. Do not commit. Write spec-defect and fix messages to the absolute
task mailbox path in the spawn prompt (from, to, type: spec-defect|fix, refs
file:line and commit) as new immutable NNNN-task-coder-<type>.md files; the
architect passes only the message file path to the next agent. Return a short
summary: status, mailbox paths, and a one-line outcome.
Report in 40 lines or fewer: files changed; commands
and pass/fail; deferred items as {title, body, rationale}. No logs or diffs.
```

**Reviewer** (after the coder's report):

```text
Review the diff for <function> (Phase <n>): <commit range>.
Read the phase entry in docs/archive/phases.md.
Read .claude/agents/task-reviewer.md and fetch the ODBC reference page(s)
yourself: <ODBC reference URL(s) for the function>.
Verify: the fixture commit precedes the implementation commit; no baseline
was hand-edited; replay assertions come from captured Step data and
step_matches; PENDING_REPLAY is consistent (every entry still fails); wire
neutrality if proto files moved; and the ODBC reference for disputed
behavior.
When the diff touches the FFI boundary, authentication, TLS, token handling,
diagnostics, configuration or registry parsing, samples, or dependencies,
read docs/developer/security-review.md and apply its five-point reviewer checklist: no
secrets in logs, SQLSTATE text, or error strings; zeroize on token paths; TLS
verification never disabled; validate lengths before allocating or reading;
registry and configuration values untrusted. Report a security finding as its
own line, `security: <severity> <file:line> — <one-line fix>`, and treat it as
blocking until the architect fixes it or records an explicit deferral in
docs/tracking/items/<YYYY-MM>/<id>.md. Dependency additions also run
`cargo deny check` via `.\scripts\gate.ps1 -Security` against `deny.toml`.
Run the D3 gate once with PowerShell (`.\scripts\gate.ps1`; not once per
finding) and the replay CLI
(--library --replay --sidecar "<mock>"); expected: <passed> passed,
<pending> pending, 0 failed. Skip the full gate only when the architect says
the coder's green gate covers this exact tree and you change nothing.
Do not edit, commit, push, or merge. Stay read-only: do not write mailbox
files. Put full mailbox finding blocks in an earlier assistant message
(from, to, type: finding, refs file:line and commit, severity, size:
trivial|small|normal). A security finding body starts with
`security: <severity>`. You may use tools after that message. Then send a
separate final message that is only this summary:
`status: clean` or `status: findings`, `count: <n>` (`0` when clean),
`security: none` or `security: <severity> <file:line>`, and
`outcome: <one line>`. Do not put mailbox blocks in the final message.
The persist hook writes the findings. The reviewer never applies fixes.
```

The architect triages the reviewer's findings and decides who fixes each
finding: record `fixed by architect in <sha>` or `sent to coder` in the
mailbox. The architect fixes a finding itself only when severity is Low, the
change is one or two lines, it changes no behavior, and it touches no frozen
fixture path, unsafe, FFI, or wire code; everything else goes to the coder with
the message file path. Otherwise defer the finding in
`docs/tracking/items/<YYYY-MM>/<id>.md`, and record the phase completion.
