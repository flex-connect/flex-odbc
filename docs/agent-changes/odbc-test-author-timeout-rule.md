# odbc-test-author timeout rule — applyable proposal

- Target: `.claude/skills/odbc-test-author/SKILL.md`
- Status: open (operator-applied).
- Contract: `.claude/skills/odbc-test-author/SKILL.md:103-107`.
- Why: a timeout bump that does not name the race it closes hides a flaky test.

## `.claude/skills/odbc-test-author/SKILL.md:103-107` — before (verbatim)

```markdown
- Bound every wait. A test that opens a listener or spawns a child must wait
  with a deadline (`connect_timeout`, `recv_timeout`, `try_wait` plus a
  deadline, or a helper such as `wait_for_lines`), and must kill and reap the
  child in a drop guard. An unbounded wait wedges the whole gate and leaves the
  test binary holding the build output.
```

## `.claude/skills/odbc-test-author/SKILL.md:103-107` — after

```markdown
- Bound every wait. A test that opens a listener or spawns a child must wait
  with a deadline (`connect_timeout`, `recv_timeout`, `try_wait` plus a
  deadline, or a helper such as `wait_for_lines`), and must kill and reap the
  child in a drop guard. An unbounded wait wedges the whole gate and leaves the
  test binary holding the build output.
- A fix that only raises a timeout must name the race it closes; otherwise fix
  the race.
```
