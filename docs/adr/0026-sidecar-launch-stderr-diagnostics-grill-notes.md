# ADR 0026 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-20. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens:

- reference — verified every normative claim against the repository rules, the
  ADRs, the frozen spec, and the cited docs;
- code-impact — verified every claim about current code (file:line), call
  sites, tests, docs, and wire/proto impact against the tree;
- adversarial — attacked the decision itself: pipe and thread failure modes,
  redaction correctness, concurrency, security, cost, and what the ADR leaves
  open.

One counter-round; the architect resolved every challenge. All three lenses
conceded every first-pass challenge in the counter-round; no new challenge was
raised.

## Outcome

22 challenges: 22 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | The ADR stated one 2 s drain bound on finish, while the frozen spec required two sequential 2 s waits (up to 4 s), understating the delay. | resolved — one shared 2 s drain budget per finish (reader EOF, then mirror drain within the same deadline); the spec is revised to match. | Decision 1, Consequences |
| G2 | reference | Decision 4 emits the failure line through `trace::warn`, which takes the process stderr lock the mirror holds across a blocking write, so a blocked stderr could wedge the failure path. | resolved — the mirror writes through its own duplicated host-stderr handle without the process stderr lock; the guarantee is narrowed to the reader, the child, and the pipe drain. | Decision 1 |
| G3 | reference | The ADR said the threads are joined on finish while promising a bounded wait; a reader blocked in read cannot be bounded by join. | resolved — finish detaches a still-blocked reader or mirror at the shared deadline; `pin_module` runs before the threads start; residual lifetime is stated. | Decision 1, Consequences |
| G4 | reference | ADR 0021 decision 4 calls a pin-mismatch attempt "invisible", but the ADR logs every failed attempt including a pin mismatch. | resolved — "invisible" is stated as invisible to the application; each failed attempt is recorded on the host diagnostic line. | Decision 5 |
| G5 | reference | The pre-#739 older-sidecar note overgeneralized `--launch-material-stdin requires a value`; the pre-#739 C# sample prints `unknown flag: --launch-material-stdin`. | resolved — the note is qualified per sidecar parser (Java/Rust message; C# unknown-flag message; non-zero exit). | Decision 5 |
| G6 | reference | Supersedes left ADR 0021's port-0 alternative premise "the host does not read the child's stderr (no pipes)" in force, and quoted stdout inheritance and the still-true no-log-file sentence. | resolved — Supersedes covers the port-0 stderr rationale (readiness stays endpoint-only) and quotes only the stderr clauses; the no-log-file sentence stays true. | Header |
| G7 | reference | The ADR called `FLEX_ODBC_TRACE_FILE` a test hook; `trace.rs` and the phase-11 spec define it as a host-warning file channel. | resolved — described as the host-warning file channel when set (operator-settable override). | Decision 4 |
| G8 | code-impact | The setup-dialog citation `sdk/src/odbc/setup_glue.rs:477-488` is `test_outcome_from_diagnostics`, not `HostConnectionTester::test` (339-361, error branch 345-347). | resolved — citation corrected to `:339-361` (error branch `:345-347`). | Context |
| G9 | code-impact | The ADR adds reader/mirror threads without requiring `pin_module(PinSite::Launcher)`, and `start_idle_thread` skips pinning when `idle_timeout` is `None`. | resolved — `pin_module` runs before the threads start on every spawn, and the spec adds a spawn test with `idle_timeout: None`. | Decision 1, Decision 6 |
| G10 | code-impact | The ADR said the threads are joined and gave two 2 s waits; the spec requires detaching a blocked thread at the bound. | resolved — one shared 2 s budget and detach-at-bound, consistent with the revised spec. | Decision 1 |
| G11 | code-impact | The already-running `ChildExited` path never calls `fail_launch`, so the ADR's emission point for that diagnostic line is unnamed. | resolved — a shared `log_launch_failure(spec, exit_code, tail)` emitter is named for both `fail_launch` and the already-running path (non-consuming snapshot). | Decision 4, Decision 6 |
| G12 | adversarial | The mirror holding the process stderr lock across a write blocks `trace::warn`, the `SQLAllocHandle(ENV)` trace, and the setup dialog Test path, contradicting the no-stall claim. | resolved — the mirror writes through a duplicated host-stderr handle without the process stderr lock; the guarantee is narrowed to the reader, child, and pipe drain. | Decision 1 |
| G13 | adversarial | `finish()` cannot both enforce the 2 s bound and join a blocking read or write; detaching leaks a thread, pipe handle, and zeroizing token copy, and the module may unload. | resolved — shared 2 s budget, detach at the bound, unconditional module pinning, and the residual thread/token lifetime stated. | Decision 1, Consequences |
| G14 | adversarial | If the child exits before the stdin write, `stdin.write_all` fails with a broken pipe and `spawn` returns `IM001`, discarding the captured stderr and emitting no diagnostic line. | resolved — on a stdin write error the host checks `try_wait()`; an exited child keeps its child and capture so the early-exit retry path reports its code and tail; `IM001` only when the child is alive; spec adds the rule and test. | Decision 3, Decision 6 |
| G15 | adversarial | The redactor flushed a held-back token prefix unchanged at EOF or mismatch, leaking a 42/43-character token prefix. | resolved — a held prefix of at least 16 characters is replaced with `[redacted-token]` on mismatch or EOF; shorter prefixes flush unchanged; tests added. | Decision 2, Decision 6 |
| G16 | adversarial | The already-running `ChildExited` diagnostic has no emitter seam, while the spec requires `snapshot_after_drain`/`child_exit_code` without removing the entry. | resolved — the shared `log_launch_failure` emitter is called from the already-running path using those non-consuming seams. | Decision 4 |
| G17 | adversarial | Decision 5 claims details reach all three surfaces, but a readiness-deadline expiry keeps `Timeout { timeout_ms }` with no exit code or tail in the Display. | resolved — the claim is narrowed: early exit and pin-mismatch exhaustion carry code/tail in Display; a deadline expiry's tail appears only on the host diagnostic line. | Decision 5 |
| G18 | adversarial | Concurrent acquires can race the per-attempt capture: `fail_launch` takes and kills a replacement child and attributes the wrong exit code/tail. | resolved — `fail_launch` is bound to its attempt (material or generation); a replaced child is untouched and a stale attempt reports `None`/empty; spec adds a concurrent-acquire test. | Decision 4, Decision 6 |
| G19 | adversarial | ADR and spec disagree on the drain budget, and three attempts with two 2 s waits can take 12 s, exceeding the 10 s readiness deadline. | resolved — one shared 2 s budget per finish (worst 6 s for three attempts, under the default deadline); ADR and spec agree. | Decision 1, Consequences |
| G20 | adversarial | A reader-thread start failure mapped to `ChildExited { None, empty }` reports a false early exit and routes a local defect to the launch path instead of host-only `IM001`. | resolved — capture start is fallible; reader/mirror thread-start failures terminate and reap the child and return a host-only `IM001` configuration defect with a dedicated message. | Decision 3, Decision 6 |
| G21 | adversarial | The "material never appears" guarantee covers only exact token bytes and literal PEM markers; transformed encodings (line-wrapped, encoded, bare bodies) are not redacted. | resolved — the guarantee is stated precisely and the residual risk is recorded. | Decision 2, Consequences |
| G22 | adversarial | The ADR said `exit_code` is `None` for signal/exception termination, but on Windows `ExitStatus::code()` is always `Some`; an exception reports a negative `i32`. | resolved — the ADR and spec state the Windows behavior (negative decimal `i32`; `None` only when no status is available). | Decision 3 |
