# ADR 0004: Parameter values on execute requests

- **Status:** Accepted; input-parameter wire fields, host materialization, and
  substitution in the mock and the three CSV samples implemented
- **Date:** 2026-12-03
- **Deciders:** project owner
- **Related:** ADR 0003 (query pipeline; parameter markers deferred there),
  `docs/roadmap.md` Phase 3 and the Tier 2 parameter task, `docs/deferred.md`
- **Wire impact:** `ExecDirectRequest` gains `repeated Parameter parameters = 5`;
  `ExecuteRequest` gains `repeated Parameter parameters = 4`. Protocol version
  stays 1 (proto3 repeated fields default to empty, so an old sidecar decodes an
  old request unchanged, but cannot execute parameterized SQL).

## Context

`SQLBindParameter` stores an input binding in the statement's APD, and
`SQLNumParams`/`SQLDescribeParam` can report the markers in a prepared
statement, but neither `SQLExecute` nor `SQLExecDirect` sends the bound values
to the sidecar. The sidecar receives the SQL text with `?` markers and has no
way to execute it. The samples and the mock likewise do not substitute markers.

Two questions had to be settled before implementation:

1. **When** do parameter values travel: with `prepare`, with `execute` /
   `exec_direct`, or through a separate bind frame?
2. **How** is a value encoded: the typed `Value` the result wire already uses,
   or application text passed through to the database?

## Decisions

### 1. Values travel with execution, not with prepare

`PrepareRequest` stays metadata-only. `ExecDirectRequest` and `ExecuteRequest`
carry the current APD bindings as `repeated Parameter parameters`.

ODBC bindings are execution-time state: an application may rebind between
`SQLExecute` calls, and `SQLExecDirect` can use bindings it never prepared.
Sending the values with the execution request keeps that contract, keeps
`prepare`'s reply shape unchanged, and avoids a bind frame that would have to
be invalidated or replayed on every execute.

### 2. Each parameter is a number, an SQL type, and a `Cell`

```proto
message Parameter {
    uint32 number = 1;   // 1-based SQLBindParameter parameter number
    int32 sql_type = 2;  // the application's ParameterType (ODBC SQL code)
    Cell value = 3;      // explicit NULL or a typed Value
}
```

`Cell` is reused from the result wire. The NULL marker and the typed
`Value` (integer, decimal, double, bit, text, timestamp, binary) already have a
single validated contract; sidecars decode a parameter with the same code that
decodes a result cell. `sql_type` makes the value self-describing: the host
sends the type the application assigned, so a backend binds
`SQL_INTEGER`/`SQL_DECIMAL`/`SQL_TIMESTAMP` explicitly instead of inferring a
type from the value's variant.

The host does **not** send a parameter for an unbound number. A sidecar that
counts markers may reject a count mismatch with `07002` (COUNT field incorrect,
the SQLExecDirect/SQLExecute diagnostics table entry for this condition); the
host forwards that SQLSTATE like any other sidecar rejection.

### 3. The host converts C to SQL at execute time

The application binds a C type (`ValueType`) and an SQL type (`ParameterType`).
The wire carries the SQL-typed value, so `SQLExecute`/`SQLExecDirect` read the
bound application buffer and convert C to SQL, mirroring the SQL-to-C matrix in
`sdk/src/odbc/convert/` in the other direction:

- Character C types (`SQL_C_CHAR`, `SQL_C_WCHAR`) decode to text; text is
  parsed for numeric, bit, and character targets.
- Fixed integer and approximate C types range-check against the target
  (`22003` when out of range) and render as text for character targets.
- `SQL_C_BIT` converts to bit, integer, or character.
- `SQL_C_TYPE_TIMESTAMP` passes its components through as `TimestampValue`
  and renders as text for character targets.
- Exact numeric targets accept fixed integer C values (scaled by the binding's
  `DecimalDigits`) and reject text-to-decimal until that conversion is pinned.

A conversion the driver deliberately does not implement yet is `HYC00`; a C/SQL
pair with no defined conversion is `07006`; invalid numeric text is `22018`;
an out-of-range numeric value is `22003`; an invalid length indicator is
`HY090`. The `Cell`'s variant always belongs to the SQL type family, the same
rule the result wire states.

### 4. Data-at-execution and output parameters stay deferred

`SQLBindParameter` accepts a data-at-execution indicator, as the reference
allows it. Execution of such a binding reports `HYC00` until `SQLParamData` and
`SQLPutData` exist; the host must not read a value buffer the application has
not supplied. Output and input/output parameters are already rejected at bind
time with `HYC00`.

### 5. Bindings remain host-local APD state

No wire message changes when a parameter is bound, reset, or rebound; only the
execute request snapshots the current bindings. `SQL_RESET_PARAMS` clears them,
so the next execute sends no parameters. This preserves the Phase 3 property
that `SQLBindParameter` never touches the pipe.

## Consequences

- Sidecars can execute parameterized SQL from typed values without parsing SQL
  literals; the mock and the three samples substitute each marker with the
  value's literal before routing.
- A sidecar that ignores `parameters` still speaks the protocol but cannot run
  parameterized statements; this is a backend capability, not a version
  mismatch.
- The host's conversion matrix is smaller than the reference's full table; the
  unsupported pairs are explicit SQLSTATEs, recorded in `docs/deferred.md`, not
  silent misbehavior.
- Parameter types that the result wire cannot represent as a distinct variant
  (date, time, intervals, GUID, binary) are deferred with the SQL type family.

## Alternatives considered

- **Text-only encoding** — rejected: it pushes ODBC C-to-SQL conversion into
  every sidecar, loses the NULL/type distinction, and invites SQL-injection
  mistakes when a sidecar builds literals.
- **Bind-time frames** — rejected: bindings are host-local by design, may be
  rebound between executes, and a bind frame would add ordering and lifetime
  state for no gain.
- **A parameter message per family** (integer parameter, text parameter, ...) —
  rejected: it duplicates the existing `Cell`/`Value` contract and burdens every
  sample with more message types.
- **Sending raw application bytes plus C type** — rejected: it makes the wire a
  transport for application memory layouts and forces every sidecar to know
  Windows C types.

## Follow-ups

- Data-at-execution parameters (`SQLParamData`/`SQLPutData`) as their own task.
- Text-to-decimal and text-to-timestamp parameter conversion; date/time SQL
  parameter targets.
- Sample substitution in Rust, C#, and Java, with a cross-implementation
  parameter scenario once all three land.
- `SQLDescribeParam` reporting types that match the bound parameters when a
  backend can infer them; the mock's deterministic metadata is unchanged.

## References

- `proto/statement.proto` (`Parameter`, `ExecDirectRequest`, `ExecuteRequest`)
- `proto/row.proto` (`Cell`, `Value`)
- `sdk/src/odbc/convert/` (C/SQL type identifiers and conversions)
- `sdk/src/odbc/descriptor.rs` (`ParameterBinding`, APD storage)
- ODBC reference: `SQLBindParameter`, `SQLExecute`, `SQLExecDirect`,
  `SQLParamData`, `SQLPutData`
  (https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
- ADR 0003; `docs/roadmap.md`; `docs/deferred.md`
