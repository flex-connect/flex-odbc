# ADR 0004: Parameter values on execute requests

- **Status:** Accepted; input parameters, output and input/output parameter
  direction, returned values, host materialization, substitution in the mock
  and the three CSV samples, and data-at-execution input parameters
  (host-side chunk assembly, no wire change) implemented
- **Implementation:** implemented — `sdk/src/odbc/parameters.rs`, `sdk/src/odbc/ffi/statement/exec.rs`
- **Date:** 2026-12-03 (output parameters extended 2026-12-11)
- **Deciders:** project owner
- **Related:** ADR 0003 (query pipeline; parameter markers deferred there),
  `docs/roadmap.md` Phase 3 and the Tier 2 parameter task, `docs/deferred.md`
- **Wire impact:** `ExecDirectRequest` gains `repeated Parameter parameters = 5`;
  `ExecuteRequest` gains `repeated Parameter parameters = 4`; `Parameter` gains
  `int32 input_output_type = 4`; `OperationResponse` gains `repeated
  OutputParameter output_parameters = 11`; the hello exchange gains
  `supports_output_parameters = 8` on both messages. Data-at-execution input
  parameters add no wire field: the host assembles their chunks into the same
  `repeated Parameter` entries. Protocol version stays 1
  (proto3 repeated fields default to empty and unknown fields are ignored, so an
  old sidecar decodes an old request unchanged, but cannot execute parameterized
  SQL or return output values).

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

Output values return on the same execution reply. `OperationResponse` gains
`repeated OutputParameter output_parameters`, where each record names the
1-based parameter number and carries a `Cell` in the binding's SQL type family.
The host processes the records in ascending number order after a successful
reply; a NULL cell, or an absent record for a bound output parameter, writes
`SQL_NULL_DATA`. This keeps output parameters on the existing unary call and
avoids a follow-up frame that would have to be matched to the execute.

### 2. Each parameter is a number, an SQL type, a direction, and a `Cell`

```proto
message Parameter {
    uint32 number = 1;            // 1-based SQLBindParameter parameter number
    int32 sql_type = 2;           // the application's ParameterType (ODBC SQL code)
    Cell value = 3;               // explicit NULL or a typed Value
    int32 input_output_type = 4;  // ODBC InputOutputType; absent/0 = input
}

message OutputParameter {
    uint32 number = 1;  // 1-based parameter number
    Cell value = 2;     // the returned value; a NULL cell means no value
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

### 4. Output values require an advertised capability; streaming stays deferred

`SQLBindParameter` accepts `SQL_PARAM_OUTPUT` and `SQL_PARAM_INPUT_OUTPUT`
host-locally. Execution writes the returned values back through the same
SQL-to-C conversion matrix as `SQLGetData`, honoring the bound C type,
`BufferLength`, and the indicator: a character target truncates with `01004` and
reports the untruncated length, a fixed target writes the C type's size, and a
NULL or absent value sets `SQL_NULL_DATA` without touching the data buffer. A
failed reply writes nothing.

Direction is capability-negotiated: the hello exchange carries
`supports_output_parameters`. A statement with an output-capable binding whose
sidecar did not advertise response support is `HYC00` before any execute frame,
because the host cannot distinguish a sidecar that ignored the direction from
one that returned no value. Input-only statements never consult the capability,
so an old sidecar keeps working for input parameters.

`SQL_PARAM_OUTPUT` with both `ParameterValuePtr` and `StrLen_or_IndPtr` null
binds and discards the value, as the reference defines. The ODBC 3.8 streamed
kinds and data-at-execution remain `HYC00`: `SQLParamData`/`SQLPutData` are not
exported, and the host must not read a value buffer the application has not
supplied.

### 5. Data-at-execution values are assembled host-side before execution

`SQL_DATA_AT_EXEC` and `SQL_LEN_DATA_AT_EXEC(length)` are host-local APD state.
`SQLExecute`/`SQLExecDirect` returns `SQL_NEED_DATA` without a frame; each
`SQLPutData` appends the chunk to the current parameter; the `SQLParamData` after
the last chunk assembles every value and sends the normal execute frame with the
same `repeated Parameter` entries. No chunk frame, per-chunk request, or wire
field is added: a sidecar cannot observe that a value arrived in pieces. The two
entrypoints are ANSI-only because the reference defines no wide form. Chunking
is limited to character C data to a character SQL target, the reference's own
rule; other C types accept exactly one chunk (`HY019`).

### 6. Bindings remain host-local APD state

No wire message changes when a parameter is bound, reset, or rebound; only the
execute request snapshots the current bindings. `SQL_RESET_PARAMS` clears them,
so the next execute sends no parameters. This preserves the Phase 3 property
that `SQLBindParameter` never touches the pipe.

## Consequences

- Sidecars can execute parameterized SQL from typed values without parsing SQL
  literals; the mock and the three samples substitute each marker with the
  value's literal before routing, and return deterministic typed output values
  for output-capable bindings.
- A sidecar that ignores `parameters` still speaks the protocol but cannot run
  parameterized statements; this is a backend capability, not a version
  mismatch. A sidecar that does not advertise `supports_output_parameters`
  keeps input parameters working and gets `HYC00` for output-capable statements.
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

- The ODBC 3.8 streamed output kinds (`SQL_PARAM_DATA_AVAILABLE` and
  `SQLGetData` on an output parameter) as their own task.
- Text-to-decimal and text-to-timestamp parameter conversion; date/time SQL
  parameter targets.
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
