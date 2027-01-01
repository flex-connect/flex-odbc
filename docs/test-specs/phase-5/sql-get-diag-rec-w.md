# SQLGetDiagRecW (Phase 5)

## Reference

- [SQLGetDiagRec function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagrec-function?view=sql-server-ver17)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR` and `SQL_NTS`.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint and CI has no SQL Server, so no `ScenarioDefinition` is added
and `test-data/expected/function-baselines.json` is unchanged. The precedent is
`docs/test-specs/phase-5/sql-driver-connect-w.md` (output-buffer and
truncation), `sql-prepare-w.md`, and `sql-exec-direct-w.md`. The test of record
is the direct-FFI ABI test `get_diag_rec_w_through_the_dll`; the capture-based
replay set is unchanged.

> **Later supersession (Phase 10 Part 6).** SQLSTATE sanitization (D2), rank
> ordering/eviction and `SQL_ERROR` preservation (D4), the message prefix
> `[Flex Connect][flex-odbc]` / `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]`
> (D6), and whole-character ANSI diagnostic truncation are specified by
> `docs/test-specs/phase-10/diagnostic-completeness.md`; where this spec
> restates message text or truncation rules, that spec governs.

The target is `SQLGetDiagRecW` only. The ANSI `SQLGetDiagRec` is already landed
(`sdk/src/odbc/ffi/diagnostics.rs`) and is the behavioral template. Diagnostics
are host-local per-handle records (`sdk/src/odbc/diag.rs`); the wide form reads
the same `DiagRecord`s and changes only the boundary: `SqlState` and
`MessageText` are UTF-16LE and `BufferLength`/`TextLengthPtr` count `SQLWCHAR`
(16-bit) units. No protocol frame is added and the sidecar is unaware of the
width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLGetDiagRec(  
     SQLSMALLINT     HandleType,  
     SQLHANDLE       Handle,  
     SQLSMALLINT     RecNumber,  
     SQLCHAR *       SQLState,  
     SQLINTEGER *    NativeErrorPtr,  
     SQLCHAR *       MessageText,  
     SQLSMALLINT     BufferLength,  
     SQLSMALLINT *   TextLengthPtr);  
```

The wide form `SQLGetDiagRecW` substitutes `SQLWCHAR *` for `SQLState` and
`MessageText`; `BufferLength` and `TextLengthPtr` stay `SQLSMALLINT` and count
`SQLWCHAR` units (see "Unicode argument units").

### Arguments

*HandleType* [Input] A handle type identifier that describes the type of handle
for which diagnostics are required. Must be one of the following:

- SQL\_HANDLE\_DBC
- SQL\_HANDLE\_DBC\_INFO\_TOKEN
- SQL\_HANDLE\_DESC
- SQL\_HANDLE\_ENV
- SQL\_HANDLE\_STMT

SQL\_HANDLE\_DBC\_INFO\_TOKEN handle is used only by the Driver Manager and
driver. Applications should not use this handle type. For more information
about SQL\_HANDLE\_DBC\_INFO\_TOKEN, see [Developing Connection-Pool Awareness
in an ODBC Driver](../develop-driver/developing-connection-pool-awareness-in-an-odbc-driver).

*Handle* [Input] A handle for the diagnostic data structure, of the type
indicated by *HandleType*. If *HandleType* is SQL\_HANDLE\_ENV, *Handle* can be
either a shared or an unshared environment handle.

*RecNumber* [Input] Indicates the status record from which the application
seeks information. Status records are numbered from 1.

*SQLState* [Output] Pointer to a buffer in which to return a five-character
SQLSTATE code (and terminating NULL) for the diagnostic record *RecNumber*. The
first two characters indicate the class; the next three indicate the subclass.
This information is contained in the SQL\_DIAG\_SQLSTATE diagnostic field. For
more information, see [SQLSTATEs](../develop-app/sqlstates).

*NativeErrorPtr* [Output] Pointer to a buffer in which to return the native
error code, specific to the data source. This information is contained in the
SQL\_DIAG\_NATIVE diagnostic field.

*MessageText* [Output] Pointer to a buffer in which to return the diagnostic
message text string. This information is contained in the
SQL\_DIAG\_MESSAGE\_TEXT diagnostic field. For the format of the string, see
[Diagnostic Messages](../develop-app/diagnostic-messages).

If *MessageText* is NULL, *TextLengthPtr* will still return the total number of
characters (excluding the null-termination character for character data)
available to return in the buffer pointed to by *MessageText*.

*BufferLength* [Input] Length of the \**MessageText* buffer in characters. There
is no maximum length of the diagnostic message text.

*TextLengthPtr* [Output] Pointer to a buffer in which to return the total number
of characters (excluding the number of characters required for the
null-termination character) available to return in *\*MessageText*. If the
number of characters available to return is greater than *BufferLength*, the
diagnostic message text in *\*MessageText* is truncated to *BufferLength* minus
the length of a null-termination character.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_NO\_DATA, or
SQL\_INVALID\_HANDLE.

### SQLSTATE

**The function page has no SQLSTATE table.** `SQLGetDiagRec` reports its own
outcome through the return values above, not through a diagnostic record. The
page's diagnostics text, verbatim:

### Diagnostics

**SQLGetDiagRec** does not post diagnostic records for itself. It uses the
following return values to report the outcome of its own execution:

- SQL\_SUCCESS: The function successfully returned diagnostic information.
- SQL\_SUCCESS\_WITH\_INFO: The \**MessageText* buffer was too small to hold the
  requested diagnostic message. No diagnostic records were generated. To
  determine that a truncation occurred, the application must compare
  *BufferLength* to the actual number of bytes available, which is written to
  \**TextLengthPtr*.
- SQL\_INVALID\_HANDLE: The handle indicated by *HandleType* and *Handle* was not
  a valid handle.
- SQL\_ERROR: One of the following occurred:

    - *RecNumber* was negative or 0.
    - *BufferLength* was less than zero.
    - When using asynchronous notification, the asynchronous operation on the
      handle was not complete.
- SQL\_NO\_DATA: *RecNumber* was greater than the number of diagnostic records
  that existed for the handle specified in *Handle.* The function also returns
  SQL\_NO\_DATA for any positive *RecNumber* if there are no diagnostic records
  for *Handle*.

Because the page exposes no SQLSTATE table, this spec assigns **no SQLSTATE**
to any `SQLGetDiagRecW` outcome of its own: `SQL_ERROR` (record below 1,
negative `BufferLength`) and `SQL_NO_DATA` (past the end) carry **no diagnostic
record**, and truncation's `SQL_SUCCESS_WITH_INFO` carries **no `01004` record**.
The states this spec asserts (`HY092`, `HY009`, `42S02`, `HY024`, `08003`) are
the *records being read*, produced by other entrypoints, not states posted by
`SQLGetDiagRecW`.

### Comments

An application typically calls **SQLGetDiagRec** when a previous call to an ODBC
function has returned SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO. However, because
any ODBC function can post zero or more diagnostic records each time it is
called, an application can call **SQLGetDiagRec** after any ODBC function call.
An application can call **SQLGetDiagRec** multiple times to return some or all
of the records in the diagnostic data structure. ODBC imposes no limit to the
number of diagnostic records that can be stored at any one time.

**SQLGetDiagRec** cannot be used to return fields from the header of the
diagnostic data structure. (The *RecNumber* argument must be greater than 0.)
The application should call **SQLGetDiagField** for this purpose.

**SQLGetDiagRec** retrieves only the diagnostic information most recently
associated with the handle specified in the *Handle* argument. If the
application calls another ODBC function, except **SQLGetDiagRec**,
**SQLGetDiagField**, or **SQLError**, any diagnostic information from the
previous calls on the same handle is lost.

An application can scan all diagnostic records by looping, incrementing
*RecNumber*, as long as **SQLGetDiagRec** returns SQL\_SUCCESS. Calls to
**SQLGetDiagRec** are nondestructive to the header and record fields. The
application can call **SQLGetDiagRec** again at a later time to retrieve a field
from a record as long as no other function, except **SQLGetDiagRec**,
**SQLGetDiagField**, or **SQLError**, has been called in the interim. The
application can also retrieve a count of the total number of diagnostic records
available by calling **SQLGetDiagField** to retrieve the value of the
SQL\_DIAG\_NUMBER field, and then calling **SQLGetDiagRec** that many times.

For a description of the fields of the diagnostic data structure, see
[SQLGetDiagField](sqlgetdiagfield-function). For more information, see [Using
SQLGetDiagRec and SQLGetDiagField](../develop-app/using-sqlgetdiagrec-and-sqlgetdiagfield)
and [Implementing SQLGetDiagRec and SQLGetDiagField](../develop-app/implementing-sqlgetdiagrec-and-sqlgetdiagfield).

Calling an API other than the one that's being executed asynchronously will
generate HY010 "Function sequence error". However, the error record cannot be
retrieved before the asynchronous operation completes.

### HandleType Argument

Each handle type can have diagnostic information associated with it. The
*HandleType* argument denotes the handle type of the *Handle* argument.

Some header and record fields cannot be returned for environment, connection,
statement, and descriptor handles. Those handles for which a field is not
applicable are indicated in the "Header Fields" and "Record Fields" sections in
[SQLGetDiagField](sqlgetdiagfield-function).

A call to **SQLGetDiagRec** will return SQL\_INVALID\_HANDLE if *HandleType* is
SQL\_HANDLE\_SENV, which denotes a shared environment handle. However, if
*HandleType* is SQL\_HANDLE\_ENV, *Handle* can be either a shared or an
unshared environment handle.

### Unicode argument units

Verbatim from [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17):

> For Unicode functions that always return or take strings or length arguments,
> the arguments are passed as count-of-characters. For functions that return
> length information for server data, the display size and precision are
> described in number of characters. When a length (transfer size of the data)
> could refer to string or nonstring data, the length is described in octet
> lengths. For example, **SQLGetInfoW** will still take the length as
> count-of-bytes, but **SQLExecDirectW** will use count-of-characters.
>
> Count-of-characters refers to the number of bytes (octets) for ANSI functions
> and the number of WCHAR (16-bit words) for UNICODE functions. In particular, a
> double-byte character sequence (DBCS) or a multibyte character sequence (MBCS)
> can be composed of multiple bytes. A UTF-16 Unicode character sequence can be
> composed of multiple WCHARs.

`SQLGetDiagRec` and `SQLGetDiagField` are both named in that page's list of
functions that support ANSI and Unicode versions. Every argument that carries a
length is a string length:

- `SqlState`: a character string; the reference fixes its buffer at a
  five-character SQLSTATE plus a terminating NULL, i.e. **6 `SQLWCHAR` units**.
  There is no length argument for this buffer.
- `MessageText`: a character string; `BufferLength` is its buffer size in
  characters ("Length of the \**MessageText* buffer in characters").
- `BufferLength` and `TextLengthPtr` are therefore **`SQLWCHAR` (16-bit word)
  counts** for the W form, per "count-of-characters ... WCHAR (16-bit words) for
  UNICODE functions". A non-BMP character is a surrogate pair and counts as two
  units.

**No length here is octet-counted.** The exception in the quoted paragraph is
for a transfer size that "could refer to string or nonstring data" (the page's
example is `SQLGetInfoW`). `SQLGetDiagRec` has no such argument: the only lengths
are the size and returned size of the `MessageText` character buffer.
`NativeErrorPtr` is numeric and carries no length. The Diagnostics prose says
"the actual number of bytes available" for `TextLengthPtr`; that is the generic
ANSI wording, and the Unicode Function Arguments page resolves it to WCHAR units
for the W entrypoint.

## Host behavior contract

`SQLGetDiagRecW` mirrors ANSI `SQLGetDiagRec` exactly; only the boundary
encoding and unit width change. The ANSI behavior below is what the landed code
does (`diagnostics.rs::SQLGetDiagRec` plus `strings.rs::write_bytes`); the wide
form reuses `with_diags` and `write_wide_output_string`.

Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_DBC/..., ...)` then `with_diags`:
   a null handle, a stale/freed token, or a token whose type does not match
   `HandleType` is `SQL_INVALID_HANDLE`, with no diagnostic. This check precedes
   `RecNumber`: a null handle with `RecNumber` 0 is `SQL_INVALID_HANDLE`, not
   `SQL_ERROR`. ENV, DBC, STMT, and DESC handles are accepted; the reference's
   `SQL_HANDLE_SENV` and `SQL_HANDLE_DBC_INFO_TOKEN` do not exist in this host.
2. **Record number.** `RecNumber < 1` is `SQL_ERROR`, with no diagnostic and no
   output written. The reference has no SQLSTATE for this; do not post `HY000`,
   `07009`, or any other state.
3. **Record lookup.** A positive `RecNumber` past the record count (including
   any positive number when the handle has no records) is `SQL_NO_DATA`, with no
   output written. Reads are non-destructive: the record stays readable.
4. **`SqlState`.** If non-null, widen the five stored SQLSTATE bytes (ASCII,
   `SQL_STATE_LEN == 5`) to `SQLWCHAR` and write a NUL unit: exactly 6 units.
   There is no buffer-length argument and no truncation. The ANSI path copies
   all five stored bytes (including NUL padding from `state_bytes`); the wide
   path must widen the stored bytes, not the trimmed `state_str()`.
5. **`NativeErrorPtr`.** If non-null, write the record's `SQLINTEGER` native
   error unchanged.
6. **`MessageText`.** Encode the record's message (`String`, from the sidecar's
   UTF-8 `error_message` or a host message) to UTF-16LE and call
   `write_wide_output_string(MessageText, BufferLength, &message, TextLengthPtr)`:
   - `BufferLength < 0` is `SQL_ERROR`, with **no diagnostic**. This check runs
     after steps 4-5, so `SqlState` and `NativeErrorPtr` are already written;
     `TextLengthPtr` is not written. It is also `SQL_ERROR` when `MessageText`
     is null, because the length check comes first.
   - `TextLengthPtr`, if non-null, receives the **full untruncated unit count**
     excluding the NUL, capped at `SQLSMALLINT::MAX`. It is written even when
     `MessageText` is null or `BufferLength` is 0.
   - A null `MessageText` or `BufferLength == 0` writes no text and returns
     `SQL_SUCCESS` (no truncation warning).
   - Otherwise copy at most `BufferLength - 1` units and write a terminating NUL.
     Truncation returns `SQL_SUCCESS_WITH_INFO` with **no `01004` record** (see
     "SQLSTATE"): the reference says SQLGetDiagRec "does not post diagnostic
     records for itself" and "No diagnostic records were generated".
   - Truncation is **pair-safe**: a cut between a high and a low surrogate backs
     off one unit rather than splitting the pair, and still returns
     `SQL_SUCCESS_WITH_INFO`. `BufferLength == 1` writes only the NUL and warns
     when the message is non-empty.
   - The reported length is capped but the truncation test compares against the
     uncapped encoded length, mirroring ANSI `write_bytes`; a message longer
     than `SQLSMALLINT::MAX` units still warns when truncated.
7. **No diagnostic is posted by this function under any outcome.** In
   particular, `SQL_SUCCESS_WITH_INFO` leaves the handle's existing records
   intact; a subsequent `RecNumber` past them is still `SQL_NO_DATA`.

Null arguments: `SqlState`, `NativeErrorPtr`, `MessageText`, and `TextLengthPtr`
are all tolerated and independently optional. There is no `HY009`; the
reference has no null-pointer error for this function.

ANSI parity notes: the ANSI entrypoint counts bytes in the active code page;
the W form counts `SQLWCHAR` units and encodes UTF-16LE. For ASCII states and
messages the two forms produce equal text. The ANSI host posts no diagnostic for
record-below-1, past-the-end, negative length, or truncation, and the W form
must match.

## Scenarios

No `ScenarioDefinition` is added: diagnostics are host-local, the sidecar emits
the same records, and no SQL Server capture exists for the wide entrypoint. Each
row is a host test scenario, classified for replay. All rows are exercised in
`sdk/abi-tests/tests/diagnostics.rs::get_diag_rec_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `get_diag_rec_w_state_and_message` | `SQLSetStmtAttr(stmt, 1234)` posts `HY092`; the wide read returns the 5-unit state plus NUL, the wide host message, `NativeErrorPtr` 0, the full unit count, and `SQL_SUCCESS`. | none / portable | ABI |
| `get_diag_rec_w_null_text_hy009` | `SQLExecDirect(stmt, null, -5)` posts `HY009` (null checked before length); the wide read returns `HY009` and the wide message. | none / portable | ABI |
| `get_diag_rec_w_sidecar_failure` | A `FAIL` query with `MOCK_SIDECAR_SQLSTATE=42S02` and `MOCK_SIDECAR_MESSAGE` posts `42S02`; the wide read returns the sidecar state and the exact UTF-16 message. | none / portable | ABI |
| `get_diag_rec_w_ansi_parity` | The same record read through ANSI and W has the same state and (ASCII) message text; the forms share one sink. | none / portable | ABI |
| `get_diag_rec_w_other_handle_types` | An ENV record (`SQLSetEnvAttr` bad value -> `HY024`) and a DBC record (`SQLAllocHandle(STMT)` before connect -> `08003`) are readable through the wide form. | none / portable | ABI |
| `get_diag_rec_w_message_truncation` | A small `BufferLength` writes a NUL-terminated prefix, returns `SQL_SUCCESS_WITH_INFO`, reports the full unit count, and adds no record (`RecNumber` 2 is `SQL_NO_DATA`). | none / portable | ABI |
| `get_diag_rec_w_pair_safe_truncation` | A message `ab😀cd` (6 units) with `BufferLength` 4 writes `ab` + NUL (backs off the high surrogate), reports 6, and warns. | none / portable | ABI |
| `get_diag_rec_w_one_unit_buffer` | `BufferLength` 1 writes only the NUL, reports the full count, and warns for a non-empty message. | none / portable | ABI |
| `get_diag_rec_w_zero_buffer_length` | `BufferLength` 0 leaves the buffer untouched, reports the full count, and returns `SQL_SUCCESS`. | none / portable | ABI |
| `get_diag_rec_w_negative_buffer_length` | `BufferLength` -1 is `SQL_ERROR`; `SqlState` and `NativeErrorPtr` were written first (ANSI parity); `TextLengthPtr` is untouched; no record is posted. | none / portable | ABI |
| `get_diag_rec_w_null_outputs` | Null `SqlState`, `NativeErrorPtr`, `MessageText`, and `TextLengthPtr` are each tolerated; null `MessageText` still writes the length. | none / portable | ABI |
| `get_diag_rec_w_record_zero_and_negative` | `RecNumber` 0 and -1 are `SQL_ERROR` with no output and no diagnostic. | none / portable | ABI |
| `get_diag_rec_w_record_out_of_range` | `RecNumber` 2 with one record is `SQL_NO_DATA` with no output; record 1 is still readable afterwards. | none / portable | ABI |
| `get_diag_rec_w_invalid_handle` | A null handle (with `RecNumber` 0), a freed handle, and a type-mismatched handle are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change. `write_wide_output_string`
behavior is already covered by `sdk/src/odbc/ffi/strings.rs::wide_*`; this spec
adds no unit test.

## Expected outcomes

"SQLSTATE" below is the state of the record being read; `SQLGetDiagRecW` posts
no record for any of its own outcomes. "Output" is the wide buffer state after
the call.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLGetDiagRecW` | one `HY092` record, `RecNumber` 1 | `SQL_SUCCESS` | `HY092` | units 0..4 `HY092`, unit 5 NUL; native 0; message = host text; length = unit count |
| `SQLGetDiagRecW` | one `HY009` record from a null `SQLExecDirect` text | `SQL_SUCCESS` | `HY009` | state + NUL; message = `Invalid use of null pointer` |
| `SQLGetDiagRecW` | one `42S02` sidecar record | `SQL_SUCCESS` | `42S02` | state + NUL; message = `MOCK_SIDECAR_MESSAGE` UTF-16 |
| `SQLGetDiagRecW` | same record via ANSI then W | `SQL_SUCCESS` | `HY092`/`HY009`/`42S02` | equal state and ASCII message |
| `SQLGetDiagRecW` | ENV `HY024` / DBC `08003` record | `SQL_SUCCESS` | `HY024` / `08003` | state + NUL; message units |
| `SQLGetDiagRecW` | `BufferLength` < units + 1 | `SQL_SUCCESS_WITH_INFO` | record state | `BufferLength - 1` units + NUL; length = full count; still one record |
| `SQLGetDiagRecW` | `ab😀cd`, `BufferLength` 4 | `SQL_SUCCESS_WITH_INFO` | record state | `ab` + NUL (pair intact); length 6 |
| `SQLGetDiagRecW` | `BufferLength` 1, non-empty message | `SQL_SUCCESS_WITH_INFO` | record state | unit 0 NUL; length = full count |
| `SQLGetDiagRecW` | `BufferLength` 0, non-null buffer | `SQL_SUCCESS` | record state | buffer untouched; length = full count |
| `SQLGetDiagRecW` | `BufferLength` -1 | `SQL_ERROR` | none posted | state and native written; `TextLengthPtr` untouched; no text |
| `SQLGetDiagRecW` | null `MessageText`, valid `BufferLength` | `SQL_SUCCESS` | record state | no text; length = full count |
| `SQLGetDiagRecW` | null `SqlState` / `NativeErrorPtr` / `TextLengthPtr` | `SQL_SUCCESS` | record state | the other outputs are written normally |
| `SQLGetDiagRecW` | `RecNumber` 0 or negative | `SQL_ERROR` | none | nothing written |
| `SQLGetDiagRecW` | `RecNumber` 2 with one record | `SQL_NO_DATA` | none | nothing written; record 1 still readable |
| `SQLGetDiagRecW` | null / freed / type-mismatched handle | `SQL_INVALID_HANDLE` | none | nothing written |
| `write_wide_output_string` | helper (already covered) | `SQL_SUCCESS_WITH_INFO` / `SQL_SUCCESS` / `SQL_ERROR` | — | `strings.rs::wide_*` |

## Test plan

### `sdk/abi-tests/tests/diagnostics.rs::get_diag_rec_w_through_the_dll`

Mirror `get_diag_rec_w`'s ANSI neighbors and `exec_direct_w_through_the_dll`:
the same `CONFIG_ENV_LOCK`, temporary `driver.properties`, mock sidecar, and
cleanup. Add:

- `type GetDiagRecWFn = unsafe extern "system" fn(i16, SqlHandle, i16, *mut u16,
  *mut i32, *mut u16, i16, *mut i16) -> SqlReturn;` and resolve
  `SQLGetDiagRecW`.
- Reuse the existing `wide(&str) -> Vec<u16>` helper and the ANSI
  `GetDiagRecFn`/`diagnostic_state` for the parity assertion.
- Set `MOCK_SIDECAR_SQLSTATE=42S02` and
  `MOCK_SIDECAR_MESSAGE=ab😀cd` **before** `SQLAllocHandle(ENV)` (the sidecar
  reads them at spawn and they stay for the test); remove both under the lock
  in cleanup.
- Use a wide message buffer of, say, `[0u16; 64]` and a sentinel
  `TextLengthPtr`, and compare units with `encode_utf16()`.

Setup order: allocate the ENV; set `SQL_ATTR_ODBC_VERSION` to 3 (the env becomes
usable and this posts no record); then attempt the invalid value 99 ->
`SQL_ERROR`/`HY024` while no DBC exists, so the "set too late" `HY010` rule
cannot interfere; read that ENV record through `SQLGetDiagRecW`. Then allocate
the DBC and read its pre-connect `08003` record, call `SQLDriverConnect`, and
allocate the STMT for the remaining assertions. The listed assertion order
groups by subject, not by literal call order.

1. `SQLSetStmtAttr(stmt, 1234, null, 0)` -> `SQL_ERROR`/`HY092`; the wide read
   of record 1 returns `HY092` (5 units + NUL at index 5), native 0,
   `"Invalid attribute/option identifier: 1234"` as UTF-16, and
   `TextLengthPtr == message.encode_utf16().count()`.
2. The same record read with `BufferLength` 8 -> `SQL_SUCCESS_WITH_INFO`, the
   first 7 units of the message + NUL, the full unit count, and
   `RecNumber` 2 -> `SQL_NO_DATA` afterwards (no `01004` record was added).
   Record 1 is still readable (non-destructive).
3. `BufferLength` 4 on a record whose message starts `ab😀` (the sidecar
   `42S02` record) -> `ab` + NUL and the full count (pair not split).
4. `BufferLength` 1 -> unit 0 NUL, full count, warning.
5. `BufferLength` 0 with a non-null untouched buffer -> `SQL_SUCCESS`, buffer
   unchanged, full count.
6. `BufferLength` -1 with a sentinel `TextLengthPtr` -> `SQL_ERROR`; the state
   buffer holds `HY092` and the native cell 0 (written before the length
   check); the sentinel is unchanged.
7. `SQLExecDirect(stmt, null, -5)` -> `SQL_ERROR`/`HY009`; the wide read returns
   `HY009` and `"Invalid use of null pointer"`.
8. A `FAIL` query (`wide("select 1 FAIL")`) -> `SQL_ERROR`/`42S02`; the wide
   read returns `42S02` and exactly `ab😀cd` (with a large buffer).
9. Null `SqlState` with valid message -> `SQL_SUCCESS`, message and length
   written. Null `MessageText` + non-null length -> `SQL_SUCCESS`, length
   written. Null `TextLengthPtr` -> `SQL_SUCCESS`, message written. Null
   `NativeErrorPtr` -> `SQL_SUCCESS`, state written.
10. `RecNumber` 0 and -1 (with all outputs sentinel-filled) -> `SQL_ERROR` and
    nothing written.
11. `RecNumber` 2 -> `SQL_NO_DATA`, nothing written; then record 1 ->
    `SQL_SUCCESS`.
12. `SQLSetEnvAttr(env, SQL_ATTR_ODBC_VERSION, 99, 0)` -> `SQL_ERROR`/`HY024`;
    the wide read on the ENV handle returns `HY024`. Allocate a DBC and
    `SQLAllocHandle(STMT, dbc, ...)` before connect -> `SQL_ERROR`/`08003`; the
    wide read on the DBC returns `08003`.
13. ANSI parity: read the STMT `HY092` record through ANSI `SQLGetDiagRec` and
    through `SQLGetDiagRecW`; states and ASCII message text are equal.
14. Null handle with `RecNumber` 0 -> `SQL_INVALID_HANDLE` (handle check first);
    a freed STMT -> `SQL_INVALID_HANDLE`; `SQLGetDiagRecW(SQL_HANDLE_DBC, env,
    ...)` (ENV token, DBC type) -> `SQL_INVALID_HANDLE`.

### Unit tests

None. `write_wide_output_string` is covered by `strings.rs::wide_*`
(`wide_output_buffer_is_truncated_with_info`, `wide_output_buffer_reports_full_length`,
`wide_null_output_buffer_is_tolerated`, `wide_negative_output_buffer_length_is_an_error`,
`wide_truncation_does_not_split_a_surrogate_pair`,
`wide_length_is_counted_in_wchar_units_not_bytes`, `wide_non_ascii_round_trips`).
No new helper is expected. If implementation needs one, the fixture is frozen:
stop and route the change through the architect.

### ANSI tests this spec mirrors

- `sdk/src/odbc/ffi/diagnostics.rs::diag_rec_rejects_record_zero` (record 0 ->
  `SQL_ERROR`) and `diag_field_reads_number_state_and_message`.
- `sdk/abi-tests/tests/connect.rs::allocates_sets_env_attr_and_frees_through_the_dll`
  (the `HY024` ENV record and the `08003` DBC record read by ANSI, plus
  `diagnostic_state`).
- `sdk/abi-tests/tests/statement.rs::exec_direct_w_through_the_dll` (the `HY009`,
  `HY092`, and `42S02` records this test reads through the W form) and
  `driver_connect_w_through_the_dll` (the output-buffer/truncation pattern).
- `test-harness/tests/process_lifecycle.rs` (record 2 `SQL_NO_DATA`, record 0
  `SQL_ERROR` on a real mock failure).

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLGetDiagRec` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `diag_rec_*` scenario keeps its outcome:
  `diag_rec_iteration` stays in `PENDING_REPLAY` for its known
  capture/host deviation (`HY011` vs `HY092` on the invalid-attribute setup
  step, `docs/archive/deferred.md`); its `diag_rec_1` (`SQL_SUCCESS`/`HY011`) and
  `diag_rec_2` (`SQL_NO_DATA`) steps are unaffected. `SQLGetDiagRecW` does not
  change the capture or the host result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute` and `connect_empty_connection_string` are
  also unchanged.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  widened state units, the `SQLINTEGER` native error, the exact `u16` message
  and `TextLengthPtr`, and the untouched sentinels; ANSI parity compares against
  `SQLGetDiagRec`. No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLGetDiagRecW"` beside
  `"SQLGetDiagRec"`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` covers the symbol. Add
  `GetDiagRecWFn` and `get_diag_rec_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 40 exports" -> "the 41 exports"
  (line 1); add a `SQLGetDiagRecW` row beside `SQLGetDiagRec` (line 56) with
  UTF-16LE `SqlState`/`MessageText`, `SQLWCHAR`-counted
  `BufferLength`/`TextLengthPtr`, the 6-unit state buffer, pair-safe truncation
  with `SQL_SUCCESS_WITH_INFO` and **no posted `01004`** (the function does not
  post for itself), `SQL_ERROR` for record below 1 and negative `BufferLength`,
  `SQL_NO_DATA` past the end, and `SQL_INVALID_HANDLE`; reference-derived, ABI
  `get_diag_rec_w_through_the_dll`, unit `strings.rs::wide_*`. Extend the
  no-capture note (line 90) to name `SQLGetDiagRecW`. Also correct the existing
  `SQLGetDiagRec` row's "truncation `01004`" to say truncation is
  `SQL_SUCCESS_WITH_INFO` with no diagnostic record (reference "Diagnostics"),
  so the ANSI and W rows agree (decided 2026-12-03: same PR).
- `docs/handoff.md`: "40 exports" -> 41 (line 29); add `SQLGetDiagRecW` to the
  wide list and change "four Phase 5 wide entrypoints" to five (lines 36-39).
  The replay counts (213 passed, 3 pending, 0 failed) are unchanged.
- `DEVELOPMENT.md`: "the 40 exports" -> 41 (line 175); the ABI test row
  `23` -> `24` (line 144).
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 713) — add `SQLGetDiagRecW` to
  the landed wide list; keep "the remaining wide entrypoints remain".
- `sdk/src/odbc/ffi/mod.rs`: `pub use diagnostics::{SQLGetDiagField,
  SQLGetDiagRec, SQLGetDiagRecW};` (line 30).
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`. Update the comment (lines 142-144) to "41 exported
  symbols over 36 supported ids (the five W symbols share ids 7, 11, 19, 41,
  and 1011)". `SQL_API_SQLGETDIAGREC` is id 1011 and is already supported, so
  the bitmap and the individual answers do not change.
- `sdk/src/odbc/functions.rs`: unchanged. `SQL_API_SQLGETDIAGREC` (1011) covers
  the ANSI and wide symbols; the W export is a new symbol, not a new id.
- `sdk/src/odbc/ffi/diagnostics.rs`: add `SQLGetDiagRecW` beside the ANSI
  entrypoint under `guard_with_handle` + `with_diags`; reuse `SQL_STATE_LEN`,
  `write_wide_output_string`, and the existing record lookup. No protocol
  change.

## Conflicts / pending

- **No SQLSTATE table on the reference page.** This spec's digest reproduces
  the page's Diagnostics return-value rules instead and assigns no SQLSTATE to
  `SQLGetDiagRecW`'s own outcomes. This is a property of the reference, not a
  capture conflict.
- **`01004` is not posted.** The page says SQLGetDiagRec "does not post
  diagnostic records for itself" and "No diagnostic records were generated" for
  `SQL_SUCCESS_WITH_INFO`; the landed ANSI host posts none. The task brief's
  "truncation ... with `01004`" and the existing `docs/developer/conformance-matrix.md`
  ANSI row's "truncation `01004`" are inconsistent with the reference. The wide
  form must return `SQL_SUCCESS_WITH_INFO` with no new record. The matrix ANSI
  row is corrected in the same PR (decided 2026-12-03); no capture or host
  behavior changes.
- **Record-below-1 state.** The reference gives `SQL_ERROR` for `RecNumber`
  negative or 0 and no SQLSTATE; the ANSI host posts none. Do not assign
  `HY000` or `07009`.
- `SQL_HANDLE_SENV`, `SQL_HANDLE_DBC_INFO_TOKEN`, and the asynchronous
  notification `SQL_ERROR` condition are outside this host's handle model and
  are not implemented or tested.
- The capture `diag_rec_iteration` stays `PENDING_REPLAY` for its unrelated
  `HY011` vs `HY092` deviation; this spec neither adds nor removes it.

## Resolved / out of scope

No residual open questions (all decided 2026-12-03).

1. **Conformance-matrix ANSI row.** The existing `SQLGetDiagRec` row's
   "truncation `01004`" is corrected in the same PR to "SQL_SUCCESS_WITH_INFO
   with no diagnostic record", so the ANSI and W rows agree.
2. **Reported-length saturation.** `write_wide_output_string` caps
   `TextLengthPtr` at `SQLSMALLINT::MAX` but warns against the uncapped length.
   A message above 32,767 units cannot be staged through the mock (Windows caps
   a single environment variable at 32,767 characters), so this stays inherited
   helper behavior, not an ABI scenario.
3. **`SQLGetDiagFieldW`.** The same Unicode list names `SQLGetDiagField`, and
   the reference's `SQLGetDiagRecW` comments point to it for header fields. It
   is a separate Phase 5 entrypoint and is out of scope for this spec.
