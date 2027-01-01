# `SQLDriverConnect`/`SQLDriverConnectW` negative `BufferLength` rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the connection bullet (currently
  lines 92-97; the replaced sentence is lines 95-97)
- Status: proposed 2026-12-20 (task `driver-connect-negative-buffer-length`);
  pending operator apply.
- Scope: one sentence of the connection bullet's `SQLDriverConnectW` paragraph.
  The rest of the bullet (the `SQLAllocHandle` sentence and the other
  connection rules) is unchanged. Do not reflow or renumber the rest of the
  bullet.

## Apply step

In `.claude/rules/odbc-behavior.md`, replace the three-line sentence identified
below with the replacement. The bullet opening and the following
`SQLAllocHandle(SQL_HANDLE_STMT)` sentence are unchanged.

## Before (verbatim, lines 95-97)

```markdown
  `08001`, a negative input length is `HY090`, a negative `BufferLength` is
  `SQL_ERROR` with no diagnostic (ANSI parity; the reference's `HY090` is (DM)),
  and truncation is pair-safe with `01004`.
```

## After (verbatim replacement)

```markdown
  `08001`, a negative input length is `HY090`, a negative `BufferLength` (any
  negative value, not only `SQL_NTS`) is treated as no output buffer: no text
  is written, `StringLength2Ptr` is still set when non-null, and the connection
  result (`SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`) is returned so the connection
  stays open (ANSI and wide share the rule; the reference's `HY090` is (DM)),
  and truncation is pair-safe with `01004`.
```

## Verification

- The claim holds: `SQLDriverConnect` and `SQLDriverConnectW`
  (`sdk/src/odbc/ffi/connection.rs`) share the rule; a negative `BufferLength`
  is treated as no output buffer before the shared output helper is called, so
  no text is written, `StringLength2Ptr` is still set, and the connection
  result is returned. The shared `write_output_string`/
  `write_wide_output_string` helpers (`sdk/src/odbc/ffi/strings.rs`) keep
  rejecting a negative length for their other callers (`SQLDescribeCol`,
  `SQLGetDiagRecW`, catalog functions).
- `sdk/abi-tests/tests/connect.rs::driver_connect_w_through_the_dll` and
  `allocates_sets_env_attr_and_frees_through_the_dll` pin the rule for wide and
  ANSI; `test-harness/tests/connection_driver_connect_negative_buffer.rs` pins
  it for both through the SDK harness; the DM wide-entrypoint scenario 6
  (`test-harness/src/dm/wide_entrypoint.rs`) accepts either a DM `HY090` screen
  or the driver's success with the connection left open.
- `docs/test-specs/phase-5/sql-driver-connect-w.md` carries the revised rule
  (Host behavior contract step 5, Scenarios, Expected outcomes, Test plan item
  7, Resolved decisions item 3).
- No code, spec, or baseline change is part of this proposal.
