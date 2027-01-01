# SQLGetInfoW (Phase 5)

## Reference

- [SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  (refetched 2026-12-08; source of the digest, including the W-form
  `BufferLength`/`StringLengthPtr` sentences, the Returns line, the complete
  SQLSTATE table, and the Information Type descriptions)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-04; names `SQLGetInfoW` among the functions with ANSI and W
  versions and states that its length is "count-of-bytes")
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQLUSMALLINT`,
  `SQLUINTEGER`, `SQLRETURN`, and the `SQL_*` InfoType values; `um/sqlext.h`
  for `SQL_ACTIVE_STATEMENTS`.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint, no `get_info_*_w` (or any `SQLGetInfoW`) baseline scenario
exists, and CI has no SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The precedents are
`docs/test-specs/phase-4/sql-get-info.md` (the ANSI host behavior this form
mirrors), `docs/test-specs/phase-5/sql-col-attribute-w.md` (the byte-counted
wide buffer and its even/odd rule), and `docs/test-specs/phase-5/sql-get-diag-field-w.md`
(the wide boundary writing through `write_wide_output_string_bytes`). The test
of record is the direct-FFI ABI test `get_info_w_through_the_dll`; the
capture-based replay set is unchanged.

The target is `SQLGetInfoW` only. The ANSI `SQLGetInfo` is landed
(`sdk/src/odbc/ffi/connection.rs`, line 277) and is the behavioral template.
The value table and forwarding policy live in `sdk/src/odbc/info.rs`
(`InfoValue::Text` / `SmallInt` / `Integer`); `SQL_DBMS_NAME` and `SQL_DBMS_VER`
cross the process boundary through the existing `get_info = 23` request, and
every other value is host-local. The wide form changes only the boundary:
character output is UTF-16LE, and **`BufferLength` and `StringLengthPtr` are
byte counts** and `BufferLength` must be even (see "Resolved decisions"). No
protocol frame is added and the sidecar is unaware of the width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLGetInfo(  
     SQLHDBC         ConnectionHandle,  
     SQLUSMALLINT    InfoType,  
     SQLPOINTER      InfoValuePtr,  
     SQLSMALLINT     BufferLength,  
     SQLSMALLINT *   StringLengthPtr);  
```

The wide form `SQLGetInfoW` keeps this signature; `InfoValuePtr` is
`SQLPOINTER` and the pointed-to type is chosen by `InfoType` (see "Resolved
decisions", item 2).

### Arguments

**ConnectionHandle** [Input] Connection handle.

**InfoType** [Input] Type of information.

**InfoValuePtr** [Output] Pointer to a buffer in which to return the
information. Depending on the *InfoType* requested, the information returned
will be one of the following: a null-terminated character string, an
SQLUSMALLINT value, an SQLUINTEGER bitmask, an SQLUINTEGER flag, an SQLUINTEGER
binary value, or a SQLULEN value.

If the *InfoType* argument is SQL\_DRIVER\_HDESC or SQL\_DRIVER\_HSTMT, the
*InfoValuePtr* argument is both input and output. (See the SQL\_DRIVER\_HDESC or
SQL\_DRIVER\_HSTMT descriptors later in this function description for more
information.)

If *InfoValuePtr* is NULL, *StringLengthPtr* will still return the total number
of bytes (excluding the null-termination character for character data)
available to return in the buffer pointed to by *InfoValuePtr*.

**BufferLength** [Input] Length of the \**InfoValuePtr* buffer. If the value in
*\*InfoValuePtr* is not a character string or if *InfoValuePtr* is a null
pointer, the *BufferLength* argument is ignored. The driver assumes that the
size of *\*InfoValuePtr* is SQLUSMALLINT or SQLUINTEGER, based on the
*InfoType*. If *\*InfoValuePtr* is a Unicode string (when calling
**SQLGetInfoW**), the *BufferLength* argument must be an even number; if not,
SQLSTATE HY090 (Invalid string or buffer length) is returned.

**StringLengthPtr** [Output] Pointer to a buffer in which to return the total
number of bytes (excluding the null-termination character for character data)
available to return in \**InfoValuePtr*.

For character data, if the number of bytes available to return is greater than
or equal to *BufferLength*, the information in \**InfoValuePtr* is truncated to
*BufferLength* bytes minus the length of a null-termination character and is
null-terminated by the driver.

For all other types of data, the value of *BufferLength* is ignored and the
driver assumes the size of \**InfoValuePtr* is SQLUSMALLINT or SQLUINTEGER,
depending on the *InfoType*.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLGetInfo** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The
following table lists the SQLSTATE values typically returned by **SQLGetInfo**
and explains each one in the context of this function; the notation "(DM)"
precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
return code associated with each SQLSTATE value is SQL\_ERROR, unless noted
otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**InfoValuePtr* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in \**StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) The type of information requested in *InfoType* requires an open connection. Of the information types reserved by ODBC, only SQL\_ODBC\_VER can be returned without an open connection. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY024 | Invalid attribute value | (DM) The *InfoType* argument was SQL\_DRIVER\_HSTMT, and the value pointed to by *InfoValuePtr* was not a valid statement handle. (DM) The *InfoType* argument was SQL\_DRIVER\_HDESC, and the value pointed to by *InfoValuePtr* was not a valid descriptor handle. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. (DM) The value specified for *BufferLength* was an odd number, and *\*InfoValuePtr* was of a Unicode data type. |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *ConnectionHandle* does not support the function. |

### Information Types in scope (reference descriptions, verbatim)

The host implements the five character types and two numeric types below; the
ODBC 2.0 alias shares InfoType 1 with its ODBC 3.0 name. Every other InfoType
follows the ANSI classification: a defined ODBC 3.5 type returns the reference
default at its named width, an ODBC-reserved value ODBC 3.5 does not define is
`HY096`, and an unsupported driver-specific value is `HYC00`.

| InfoType (host) | ABI value | Reference description (verbatim) | Return type |
| --- | --- | --- | --- |
| `SQL_DRIVER_NAME` | 6 | "A character string with the file name of the driver used to access the data source." | character string |
| `SQL_DRIVER_VER` | 7 | "A character string with the version of the driver and optionally, a description of the driver. At a minimum, the version is of the form ##.##.####, where the first two digits are the major version, the next two digits are the minor version, and the last four digits are the release version." | character string |
| `SQL_DBMS_NAME` | 17 | "A character string with the name of the DBMS product accessed by the driver." | character string (sidecar) |
| `SQL_DBMS_VER` | 18 | "A character string that indicates the version of the DBMS product accessed by the driver. The version is of the form ##.##.#### ... The driver must render the DBMS product version in this form but can also append the DBMS product-specific version." | character string (sidecar) |
| `SQL_DRIVER_ODBC_VER` | 77 | "A character string with the version of ODBC that the driver supports. The version is of the form ##.##, where the first two digits are the major version and the next two digits are the minor version. SQL\_SPEC\_MAJOR and SQL\_SPEC\_MINOR define the major and minor version numbers. For the version of ODBC described in this manual, these are 3 and 0, and the driver should return "03.00".The ODBC Driver Manager will not modify the return value of SQLGetInfo(SQL\_DRIVER\_ODBC\_VER) to maintain backward compatibility for existing applications. The driver specifies which value will be returned. However, a driver that supports C data type extensibility must return 3.8 (or higher) when an application calls **SQLSetEnvAttr** to set SQL\_ATTR\_ODBC\_VERSION to 3.8. For more information, see C Data Types in ODBC." | character string |
| `SQL_MAX_CONCURRENT_ACTIVITIES` | 1 | "An SQLUSMALLINT value that specifies the maximum number of active statements that the driver can support for a connection. ... This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_ACTIVE\_STATEMENTS." | `SQLUSMALLINT` |
| `SQL_ACTIVE_STATEMENTS` | 1 | The "Information Types Renamed for ODBC 3.x" table: "SQL\_ACTIVE\_STATEMENTS \| SQL\_MAX\_CONCURRENT\_ACTIVITIES". | `SQLUSMALLINT` (same ABI value) |
| `SQL_GETDATA_EXTENSIONS` | 81 | "An SQLUINTEGER bitmask enumerating extensions to **SQLGetData**. ... SQL\_GD\_ANY\_COLUMN ... SQL\_GD\_ANY\_ORDER ..." | `SQLUINTEGER` bitmask |

### Unicode argument units

Verbatim from [Unicode Function
Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17):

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

`SQLGetInfo` is in that page's list of functions that support both Unicode (W)
and ANSI (A) versions. The page's own `SQLGetInfoW` example is the exception it
describes, and the function page's W-form sentence confirms it (see "Resolved
decisions", item 1).

## Resolved decisions

### 1. `BufferLength` and `StringLengthPtr` count **bytes** (not `SQLWCHAR` units)

Decided from the function page and the Unicode page, not assumed from
`SQLDescribeColW`. Exact wording:

> If *\*InfoValuePtr* is a Unicode string (when calling **SQLGetInfoW**), the
> *BufferLength* argument must be an even number; if not, SQLSTATE HY090
> (Invalid string or buffer length) is returned.

> **StringLengthPtr** [Output] Pointer to a buffer in which to return the total
> number of bytes (excluding the null-termination character for character data)
> available to return in \**InfoValuePtr*.

> For character data, if the number of bytes available to return is greater than
> or equal to *BufferLength*, the information in \**InfoValuePtr* is truncated
> to *BufferLength* bytes minus the length of a null-termination character and
> is null-terminated by the driver.

> For example, **SQLGetInfoW** will still take the length as count-of-bytes, but
> **SQLExecDirectW** will use count-of-characters.

> (DM) The value specified for *BufferLength* was an odd number, and
> *\*InfoValuePtr* was of a Unicode data type.

An even-number requirement is a constraint only for a byte count: a
`SQLWCHAR`-unit count has no reason to be even. `StringLengthPtr` is stated in
bytes, and the null-termination character of a UTF-16 string is one `SQLWCHAR` =
2 bytes. The Unicode page names `SQLGetInfoW` explicitly as the
count-of-bytes exception.

Therefore, for `SQLGetInfoW`:

- `BufferLength` is a **byte** length of the `InfoValuePtr` buffer and must be
  even for character output.
- `StringLengthPtr` is the **byte** count of the untruncated character value,
  excluding the 2-byte NUL. `"flex_odbc.dll"` (13 units) reports **26**;
  `"Microsoft SQL Server"` (20 units) reports **40**.
- Truncation copies at most `BufferLength - 2` bytes of whole `SQLWCHAR` units,
  writes a terminating 2-byte NUL unit, and warns when the text did not fit.
- A non-BMP character is a surrogate pair: 4 bytes and 2 units.

**This differs from `SQLDescribeColW` and `SQLGetDiagRecW`.** Those function
pages say "in characters"/"total number of characters" and have no even-number
sentence, so their wide forms count `SQLWCHAR` units. `SQLGetInfoW`'s page does
have the even-number sentence and the Unicode page's explicit
`SQLGetInfoW` example, so this form counts bytes. The byte-counted writer
`strings.rs::write_wide_output_string_bytes` (added for `SQLColAttributeW` and
reused by `SQLGetDiagFieldW`) is the implementation and must be reused;
`write_wide_output_string` (unit-counted) must not change.

### 2. Value category per InfoType, and which arguments each category uses

The host's implemented InfoTypes and their categories (from
`sdk/src/odbc/info.rs`):

| Category | InfoTypes | `InfoValuePtr` in the W form | `BufferLength` | `StringLengthPtr` |
| --- | --- | --- | --- | --- |
| character string | `SQL_DRIVER_NAME` 6, `SQL_DRIVER_VER` 7, `SQL_DBMS_NAME` 17, `SQL_DBMS_VER` 18, `SQL_DRIVER_ODBC_VER` 77 | **`SQLWCHAR *`**, UTF-16LE | bytes, even | byte count |
| `SQLUSMALLINT` | `SQL_MAX_CONCURRENT_ACTIVITIES` 1 (`SQL_ACTIVE_STATEMENTS` alias) | `SQLUSMALLINT *` (16-bit) | ignored | 2 (the C width) |
| `SQLUINTEGER` bitmask | `SQL_GETDATA_EXTENSIONS` 81 | `SQLUINTEGER *` (32-bit) | ignored | 4 (the C width) |

The host's value table returns `SQL_DRIVER_NAME` `"flex_odbc.dll"`,
`SQL_DRIVER_VER` `"00.01.0001"` (the crate version in `##.##.####` form),
`SQL_DRIVER_ODBC_VER` `"03.50"` (the ODBC 3.5 conformance target),
`SQL_MAX_CONCURRENT_ACTIVITIES` /
`SQL_ACTIVE_STATEMENTS` `1`, and `SQL_GETDATA_EXTENSIONS`
`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER` = 3. `SQL_DBMS_NAME` and `SQL_DBMS_VER`
come from the sidecar (the mock answers `"Microsoft SQL Server"` and
`"16.00.4245"`).

The reference's wider set (SQLULEN values, flags, binary values, the
`SQL_DRIVER_HDESC`/`SQL_DRIVER_HSTMT` in/out types) is out of this slice: the
host's `InfoValue` enum has exactly `Text`, `SmallInt`, and `Integer`.

### 3. `BufferLength` is ignored for numeric output and for a null pointer

Verbatim: "If the value in *\*InfoValuePtr* is not a character string or if
*InfoValuePtr* is a null pointer, the *BufferLength* argument is ignored. The
driver assumes that the size of *\*InfoValuePtr* is SQLUSMALLINT or SQLUINTEGER,
based on the *InfoType*."

Therefore:

- Numeric output (`SmallInt`, `Integer`) never inspects `BufferLength`: a
  negative, odd, or zero value still succeeds and the value is written when
  `InfoValuePtr` is non-null. A null `InfoValuePtr` still writes the C width to
  `StringLengthPtr`.
- Character output with a **null** `InfoValuePtr` ignores `BufferLength` too:
  the call succeeds and only `StringLengthPtr` is written. In particular, an
  odd or negative `BufferLength` alongside a null pointer is not `HY090`. The
  adapter mirrors the ANSI host's `effective_length = 0` for a null pointer, so
  `write_wide_output_string_bytes` (which rejects negative/odd before it checks
  for a null destination) is called with length 0 and only writes the byte
  count.
- `StringLengthPtr` is optional: a null pointer is never dereferenced.

This mirrors the ANSI host, whose negative-length check is gated on a non-null
`InfoValuePtr` and which is reached only for `InfoValue::Text`.

### 4. Negative and odd `BufferLength` on character output

Verbatim: the W-form sentence returns "SQLSTATE HY090 (Invalid string or buffer
length)" for a non-even `BufferLength`; the HY090 row lists "less than 0" and
"was an odd number, and *\*InfoValuePtr* was of a Unicode data type".

Decided for `SQLGetInfoW`, character output with a non-null `InfoValuePtr`:

- `BufferLength < 0` is `SQL_ERROR`/`HY090`, with **nothing written** (the
  buffer and `StringLengthPtr` stay at their sentinels). This matches the ANSI
  host and the reference's "less than 0".
- An **odd** `BufferLength` is `SQL_ERROR`/`HY090`, with nothing written. This
  is the W-only rule. The host rejects the value rather than invent a
  partial-unit write; `write_wide_output_string_bytes` already rejects negative
  and odd lengths, and the adapter posts `HY090` explicitly because the helper
  returns only `SQL_ERROR`.
- The check runs **after** `info::get_info`, so an undefined or unsupported
  InfoType (`HY096`/`HYC00`) or a sidecar failure wins over `HY090`.

The reference marks both HY090 rows "(DM)"; the host still produces both for
direct-FFI callers, exactly as the ANSI host already produces the negative
case. A Driver Manager may screen them in a DM-based deployment; the ABI tier
calls the DLL directly.

### 5. Truncation posts `01004`

When the untruncated byte count is greater than or equal to `BufferLength`,
`SQL_SUCCESS_WITH_INFO` is returned, `StringLengthPtr` holds the full byte
count, and a `01004` record ("String data, right truncated") is posted. This
is the reference's `01004` row and matches the ANSI host, which pushes
`01004` on truncation. The copy is **pair-safe**: a cut between a high and a
low surrogate backs off one unit rather than splitting the pair, and still
warns. `BufferLength == 2` writes only the NUL (capacity 0 units) and warns for
non-empty text.

### 6. `BufferLength == 0`

`BufferLength == 0` on character output writes no text, leaves the buffer
untouched, writes the full byte count to `StringLengthPtr`, and returns
`SQL_SUCCESS`. The reference states no return code for an empty buffer and the
ANSI helper (`write_bytes`) succeeds with a zero length; the W form matches.

### 7. Null pointers

- A null `InfoValuePtr` on a character InfoType: `SQL_SUCCESS`, no text, byte
  count written, `BufferLength` ignored (item 3). This is the reference's
  explicit sentence.
- A null `StringLengthPtr`: `SQL_SUCCESS`; text is still written. The helper
  guards the pointer.
- A null `InfoValuePtr` on a numeric InfoType: `SQL_SUCCESS`, only the C width
  is written to a non-null `StringLengthPtr`.
- There is no `HY009` for either pointer.

### 8. Unsupported, undefined, and defaulted `InfoType`

The wide form inherits the ANSI three-way classification. A defined ODBC 3.5
type the host does not implement returns `SQL_SUCCESS` with the reference
default at the named C width (Y/N character -> `"N"`, other character -> empty
string, `SQLUSMALLINT` -> 0, `SQLUINTEGER` -> 0, `SQLULEN` -> 0). An
ODBC-reserved value ODBC 3.5 does not define (0-999 and 10000-19999) is
`SQL_ERROR`/`HY096`; an unsupported driver-specific value (1000-9999 and 20000
and above) is `SQL_ERROR`/`HYC00`, with nothing written. A driver-specific
value such as 9999 stays `HYC00`. There is no wide-only default-value rule;
`docs/test-specs/phase-4/sql-get-info.md` carries the catalog and the ranges.

### 9. Connection state and sidecar failures

- Forwarded values (`SQL_DBMS_NAME`/`SQL_DBMS_VER`) require an open connection;
  on a never-connected DBC or after disconnect they are `SQL_ERROR`/`08003`
  ("Connection not open"), posted on the DBC, with nothing written. Host-owned
  values are available on an allocated-but-never-connected DBC because the
  Windows DM probes `SQL_DRIVER_ODBC_VER` before connect to classify the driver
  as ODBC 3.x; this is a documented DM-required deviation from the reference.
  After a successful connect and a later disconnect, `08003` applies again.
  The connection-state check precedes `get_info` and the buffer checks.
- `SQL_DBMS_NAME`/`SQL_DBMS_VER` are forwarded through the existing `get_info`
  request. A sidecar failure record is mapped to its SQLSTATE (empty -> 
  `HY000`); a malformed reply is `HY000`; a transport failure is `08S01` and
  shuts the sidecar down; a missing environment is `08001`. All are inherited
  from `SQLGetInfo` unchanged.
- A null, stale/freed, or wrong-type handle is `SQL_INVALID_HANDLE` from
  `guard_with_handle`, with no diagnostic. This precedes the connected check.

### 10. Validation and call order

1. **Handle.** `guard_with_handle` / `handles::get_dbc`: null, stale, freed, or
   a token of the wrong type is `SQL_INVALID_HANDLE`, no diagnostic.
2. **Clear diagnostics.** `dbc.diags.clear()` on entry (ANSI parity).
3. **Connection state.** Forwarded values on a never-connected or disconnected
   DBC -> `SQL_ERROR`/`08003`, nothing written; host-owned values are allowed
   on a never-connected DBC.
4. **Resolve the value.** `info::get_info`: host table first, then the sidecar
   for 17/18, then the ANSI defined-InfoType default table. An ODBC-reserved
   undefined value -> `HY096`; an unsupported driver-specific value -> `HYC00`;
   sidecar errors as in item 9. This precedes every buffer check.
5. Character category: if `InfoValuePtr` is non-null, reject `BufferLength < 0`
   or odd with `HY090`, writing nothing; otherwise call
   `write_wide_output_string_bytes` with length 0 for a null destination (so
   the helper does not reject an ignored `BufferLength`) and push `01004` when
   it returns `SQL_SUCCESS_WITH_INFO`.
6. Numeric category: `write_number` writes the C width to `StringLengthPtr`
   (when non-null) and the value to `InfoValuePtr` (when non-null); it never
   inspects `BufferLength`.

The order makes `HY096`, `HYC00`, `08003`, and sidecar states win over
`HY090`.

## Host behavior contract

`SQLGetInfoW` mirrors ANSI `SQLGetInfo`; only the character boundary changes.
It reuses `info::get_info`, `write_number`, `guard_with_handle`, and
`write_wide_output_string_bytes`, and adds `SQLGetInfoW` beside `SQLGetInfo`
under the same guard in `sdk/src/odbc/ffi/connection.rs`.

- Character values are UTF-16LE; ASCII host values widen one byte to one
  `SQLWCHAR` unit.
- `BufferLength` and `StringLengthPtr` are byte counts; the even rule is W-only
  and applies only to character output with a non-null pointer. A null pointer
  passes an effective length of 0 to the writer, mirroring ANSI.
- Numeric values keep the ANSI ABI: `InfoValuePtr` points at the C width the
  InfoType names, `BufferLength` is ignored, and `StringLengthPtr` receives
  that width (2 or 4).
- `01004`, `08003`, `08S01`, `HY000`, `08001`, `HY090`, and `HYC00` are
  reachable exactly as in ANSI; `SQL_INVALID_HANDLE` is return-only.
- No protocol change; the sidecar is unaware of the width.

ANSI parity: for the same ASCII character value, the text is equal and the
reported length doubles (13 vs 26 for `SQL_DRIVER_NAME`; 20 vs 40 for
`SQL_DBMS_NAME`). The ANSI form copies `BufferLength - 1` bytes of text plus a
one-byte NUL; the W form copies `BufferLength - 2` bytes of whole units plus a
two-byte NUL.

## Scenarios

No `ScenarioDefinition` is added: the function is connection-scoped, the only
sidecar path (`SQL_DBMS_NAME`/`SQL_DBMS_VER`) already exists and is captured
through ANSI `SQLGetInfo`, and no SQL Server capture exists for the wide
entrypoint. Each row is a host/ABI test scenario, classified for replay. All
rows are exercised in
`sdk/abi-tests/tests/connect.rs::get_info_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `get_info_w_before_connect` | An allocated but unconnected DBC answers host-owned values (`SQL_DRIVER_NAME`, 26 bytes) and rejects a forwarded value (`SQL_DBMS_NAME`) with `SQL_ERROR`/`08003`. | none / portable | ABI 1 |
| `get_info_w_driver_name_bytes` | `SQL_DRIVER_NAME` writes `"flex_odbc.dll"` as UTF-16LE and reports **26** bytes, not 13 units. | none / portable | ABI 2 |
| `get_info_w_host_strings` | `SQL_DRIVER_VER` and `SQL_DRIVER_ODBC_VER` are wide strings with byte lengths 20 and 10. | none / portable | ABI 3 |
| `get_info_w_dbms_from_sidecar` | `SQL_DBMS_NAME`/`SQL_DBMS_VER` forward and return the mock's `"Microsoft SQL Server"`/`"16.00.4245"` with lengths 40/20. | none / portable | ABI 4 |
| `get_info_w_usmallint` | `SQL_MAX_CONCURRENT_ACTIVITIES` and its alias InfoType 1 write `SQLUSMALLINT` 1 with length 2. | none / portable | ABI 5 |
| `get_info_w_uint_bitmask` | `SQL_GETDATA_EXTENSIONS` writes `SQLUINTEGER` 3 with length 4. | none / portable | ABI 6 |
| `get_info_w_numeric_ignores_buffer_length` | Numeric InfoTypes succeed with `BufferLength` -1 or 3 (odd) and with a null `InfoValuePtr`, writing the C width. | none / portable | ABI 7 |
| `get_info_w_truncation` | A 4-byte buffer copies `f` + NUL, reports 26, returns `SQL_SUCCESS_WITH_INFO` and posts `01004`. | none / portable | ABI 8 |
| `get_info_w_truncation_boundary` | 26 bytes truncates to 12 units + NUL and warns; 28 bytes fits and succeeds, clearing `01004`. | none / portable | ABI 9 |
| `get_info_w_two_byte_buffer` | `BufferLength` 2 writes only the NUL unit, reports 26, and warns. | none / portable | ABI 10 |
| `get_info_w_zero_buffer_length` | `BufferLength` 0 leaves the buffer untouched, reports 26, and returns `SQL_SUCCESS`. | none / portable | ABI 11 |
| `get_info_w_negative_buffer_length` | `BufferLength` -2 on a character value is `SQL_ERROR`/`HY090` with nothing written. | none / portable | ABI 12 |
| `get_info_w_odd_buffer_length` | The W-only even rule: `BufferLength` 7 is `SQL_ERROR`/`HY090` with nothing written. | none / portable | ABI 13 |
| `get_info_w_null_info_value` | A null `InfoValuePtr` succeeds and reports the byte count, and ignores an odd/negative `BufferLength`. | none / portable | ABI 14 |
| `get_info_w_null_string_length` | A null `StringLengthPtr` is tolerated and the text is still written. | none / portable | ABI 15 |
| `get_info_w_invalid_info_type` | InfoType 9999 is `SQL_ERROR`/`HYC00` with nothing written, even with `BufferLength` -1 (type resolution precedes the length check). | none / portable | ABI 16 |
| `get_info_w_after_disconnect` | After `SQLDisconnect` the DBC is `SQL_ERROR`/`08003`, not `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates `08003` before the driver) | ABI 17 |
| `get_info_w_invalid_handle` | A null DBC, an ENV passed as a DBC, and a freed DBC are `SQL_INVALID_HANDLE` with nothing written. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 18 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change. The byte-counted writer is
already covered by `strings.rs::wide_byte_counted_*`; this spec adds no unit
test.

## Expected outcomes

"Output" is the wide buffer state after the call; lengths are bytes. The setup
connects with `DSN=mock`; the mock's DBMS values are `"Microsoft SQL Server"`
(20 units, 40 bytes) and `"16.00.4245"` (10 units, 20 bytes). Sentinels are
`0xABCDu16`-filled cells and `-7` for `StringLengthPtr`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLGetInfoW` | allocated but unconnected DBC, `SQL_DRIVER_NAME` | `SQL_SUCCESS` | — | `flex_odbc.dll` + NUL (13 units); length **26** (host-owned exception) |
| `SQLGetInfoW` | allocated but unconnected DBC, `SQL_DBMS_NAME` | `SQL_ERROR` | `08003` | nothing written |
| `SQLGetInfoW` | `SQL_DRIVER_NAME` 6, `BufferLength` 64 | `SQL_SUCCESS` | — | `flex_odbc.dll` + NUL (13 units); length **26** |
| `SQLGetInfoW` | `SQL_DRIVER_VER` 7 | `SQL_SUCCESS` | — | `00.01.0001` + NUL (10 units); length **20** |
| `SQLGetInfoW` | `SQL_DRIVER_ODBC_VER` 77 | `SQL_SUCCESS` | — | `03.50` + NUL (5 units); length **10** |
| `SQLGetInfoW` | `SQL_DBMS_NAME` 17 | `SQL_SUCCESS` | — | `Microsoft SQL Server` + NUL (20 units); length **40** |
| `SQLGetInfoW` | `SQL_DBMS_VER` 18 | `SQL_SUCCESS` | — | `16.00.4245` + NUL (10 units); length **20** |
| `SQLGetInfoW` | InfoType 1, `BufferLength` 0/-1/3 | `SQL_SUCCESS` | — | `SQLUSMALLINT` 1; length 2; `BufferLength` ignored |
| `SQLGetInfoW` | InfoType 1 (`SQL_ACTIVE_STATEMENTS` alias) | `SQL_SUCCESS` | — | `SQLUSMALLINT` 1; length 2 |
| `SQLGetInfoW` | InfoType 81, `BufferLength` 0/-1/3 | `SQL_SUCCESS` | — | `SQLUINTEGER` 3; length 4; `BufferLength` ignored |
| `SQLGetInfoW` | InfoType 81, null `InfoValuePtr` | `SQL_SUCCESS` | — | value not written; length 4 |
| `SQLGetInfoW` | `SQL_DRIVER_NAME`, `BufferLength` 4 | `SQL_SUCCESS_WITH_INFO` | `01004` | `f` + NUL; length 26 |
| `SQLGetInfoW` | `SQL_DRIVER_NAME`, `BufferLength` 26 | `SQL_SUCCESS_WITH_INFO` | `01004` | `flex_odbc.dl` + NUL (12 units); length 26 |
| `SQLGetInfoW` | `SQL_DRIVER_NAME`, `BufferLength` 28 | `SQL_SUCCESS` | — | `flex_odbc.dll` + NUL (13 units); length 26; prior `01004` cleared |
| `SQLGetInfoW` | `SQL_DRIVER_NAME`, `BufferLength` 2 | `SQL_SUCCESS_WITH_INFO` | `01004` | NUL unit only; length 26 |
| `SQLGetInfoW` | `SQL_DRIVER_NAME`, `BufferLength` 0 | `SQL_SUCCESS` | — | buffer untouched; length 26 |
| `SQLGetInfoW` | `SQL_DRIVER_NAME`, `BufferLength` -2 | `SQL_ERROR` | `HY090` | nothing written (buffer and length sentinels) |
| `SQLGetInfoW` | `SQL_DRIVER_NAME`, `BufferLength` 7 (odd) | `SQL_ERROR` | `HY090` | nothing written |
| `SQLGetInfoW` | `SQL_DRIVER_NAME`, null `InfoValuePtr`, `BufferLength` 26/-1/7 | `SQL_SUCCESS` | — | no text; length 26 |
| `SQLGetInfoW` | `SQL_DRIVER_NAME`, null `StringLengthPtr`, `BufferLength` 64 | `SQL_SUCCESS` | — | text + NUL written |
| `SQLGetInfoW` | InfoType 9999, `BufferLength` 64 | `SQL_ERROR` | `HYC00` | nothing written |
| `SQLGetInfoW` | InfoType 9999, `BufferLength` -1 | `SQL_ERROR` | `HYC00` | nothing written; type resolution precedes `HY090` |
| `SQLGetInfoW` | after `SQLDisconnect`, `SQL_DRIVER_NAME` | `SQL_ERROR` | `08003` | nothing written |
| `SQLGetInfoW` | null / ENV-as-DBC / freed DBC | `SQL_INVALID_HANDLE` | — | nothing written |
| `SQLGetInfo` (ANSI) | `SQL_DRIVER_NAME`, `BufferLength` 64 | `SQL_SUCCESS` | — | `flex_odbc.dll` + NUL; length **13** |

## Test plan

### `sdk/abi-tests/tests/connect.rs::get_info_w_through_the_dll`

Mirror `get_info_through_the_dll` (line 1872): the same `CONFIG_ENV_LOCK`,
temporary `driver.properties`, `mock_sidecar_path()`, `library()`, and
cleanup.

- The existing `GetInfoFn` (line 205) is already the right signature:
  `(SqlHandle, u16, *mut c_void, i16, *mut i16) -> SqlReturn`. Resolve
  `b"SQLGetInfoW\0"`; resolve `b"SQLGetInfo\0"` with the same type for the
  parity check.
- Reuse `wide(&str) -> Vec<u16>` (line 974) and `diagnostic_state` (line 986)
  with `GetDiagRecFn` for `01004`/`08003`/`HY090`/`HYC00`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, and `DisconnectFn`.
- Use `let mut buf = [0xABCDu16; N];` wide buffers and exact-width numeric
  cells (`u16` for InfoType 1, `u32` for InfoType 81). `BufferLength` is
  `buf.len() as i16 * 2` (bytes). `length: i16 = -7` is the sentinel.
- No `MOCK_SIDECAR_*` override is needed: the mock's default `get_info` answers
  InfoTypes 17/18 and the test does not exercise the failure modes; those are
  already covered by the ANSI test and `connection_get_info`.

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC;
leave it unconnected for step 1. Connect with `DSN=mock;` (`SQL_NTS` -3,
128-byte output) before step 2.

1. **Before connect.** `SQLGetInfoW(dbc, 6, buf, 64, &mut length)` ->
   `SQL_SUCCESS`; the first 14 cells equal `wide("flex_odbc.dll")`;
   `length == 26`; the cell after the NUL is still `0xABCD`. Then
   `SQLGetInfoW(dbc, 17, ...)` -> `SQL_ERROR`; `diagnostic_state` `08003`;
   buffer and length sentinels untouched.
2. **Driver name.** After connect: InfoType 6 with a 64-byte buffer ->
   `SQL_SUCCESS`; the first 14 cells equal `wide("flex_odbc.dll")` (13 units +
   NUL); `length == 26` (not 13); the cell after the NUL is still `0xABCD`.
3. **Host strings.** InfoType 7 -> `SQL_SUCCESS`, `wide("00.01.0001")`,
   `length == 20`; InfoType 77 -> `SQL_SUCCESS`, `wide("03.50")`,
   `length == 10` (the capture's `"03.52"` is SQL Server's value and is never
   an expectation here).
4. **Sidecar strings.** InfoType 17 -> `SQL_SUCCESS`,
   `wide("Microsoft SQL Server")`, `length == 40`; InfoType 18 ->
   `SQL_SUCCESS`, `wide("16.00.4245")`, `length == 20`.
5. **SQLUSMALLINT.** InfoType 1 into a `u16` cell with `BufferLength` 0 ->
   `SQL_SUCCESS`, value 1, `length == 2`; the same ABI value again (the
   `SQL_ACTIVE_STATEMENTS` alias) -> same result.
6. **SQLUINTEGER bitmask.** InfoType 81 into a `u32` cell with `BufferLength` 0
   -> `SQL_SUCCESS`, value 3, `length == 4`.
7. **Numeric ignores the buffer length.** InfoType 1 with `BufferLength` -1 and
   InfoType 81 with `BufferLength` 3 (odd) -> `SQL_SUCCESS`, values 1 and 3;
   InfoType 81 with a null `InfoValuePtr` -> `SQL_SUCCESS`, `length == 4`, no
   write. No `HY090` is posted (the buffer is ignored for numeric output).
8. **Truncation.** InfoType 6 with a 4-byte buffer -> `SQL_SUCCESS_WITH_INFO`;
   cells `f`, NUL; cell 2 keeps `0xABCD`; `length == 26`; `diagnostic_state`
   `01004`.
9. **Truncation boundary.** InfoType 6 with 26 bytes ->
   `SQL_SUCCESS_WITH_INFO`; the first 13 cells equal `wide("flex_odbc.dl")`
   (12 units + NUL); `length == 26`; `01004`. With 28 bytes -> `SQL_SUCCESS`;
   the first 14 cells equal `wide("flex_odbc.dll")`; `length == 26`; a direct
   `get_diag_rec(dbc, 1, ...)` now returns `SQL_NO_DATA` (the successful call
   cleared the record). Do not call `diagnostic_state` here: it asserts a
   record exists.
10. **Two-byte buffer.** InfoType 6 with `BufferLength` 2 -> 
    `SQL_SUCCESS_WITH_INFO`; cell 0 is 0 (NUL only); cell 1 keeps `0xABCD`;
    `length == 26`; `01004`.
11. **Zero length.** InfoType 6 with `BufferLength` 0 on a `0xABCD`-filled
    buffer -> `SQL_SUCCESS`; every cell is still `0xABCD`; `length == 26`; a
    direct `get_diag_rec(dbc, 1, ...)` returns `SQL_NO_DATA` (no record was
    posted).
12. **Negative length.** InfoType 6 with `BufferLength` -2 and sentinels ->
    `SQL_ERROR`; `diagnostic_state` `HY090`; buffer and `length` still
    sentinels.
13. **Odd length.** InfoType 6 with `BufferLength` 7 -> `SQL_ERROR`;
    `diagnostic_state` `HY090`; nothing written. This is the W-only even rule.
14. **Null info value.** InfoType 6 with a null `InfoValuePtr` and
    `BufferLength` 26 -> `SQL_SUCCESS`, `length == 26`, no buffer to inspect.
    Repeat with `BufferLength` -1 and 7 -> `SQL_SUCCESS` (the null pointer makes
    `BufferLength` irrelevant); no `HY090` in either case.
15. **Null string length.** InfoType 6 with a valid 64-byte buffer and a null
    `StringLengthPtr` -> `SQL_SUCCESS`; the text is still written.
16. **Unsupported type.** InfoType 9999 with a sentinel buffer and
    `BufferLength` 64 -> `SQL_ERROR`; `diagnostic_state` `HYC00`; nothing
    written. InfoType 9999 with `BufferLength` -1 -> `SQL_ERROR`/`HYC00` (type
    resolution precedes `HY090`); nothing written.
17. **After disconnect.** `SQLDisconnect(dbc)` -> `SQL_SUCCESS`; InfoType 6 ->
    `SQL_ERROR`; `diagnostic_state` `08003` (the DBC handle is still valid).
18. **Invalid handles.** Null DBC -> `SQL_INVALID_HANDLE`;
    `SQLGetInfoW(env, 6, ...)` (ENV token passed as a DBC) ->
    `SQL_INVALID_HANDLE`; allocate a second DBC, free it, call ->
    `SQL_INVALID_HANDLE`. In every case the buffer and length keep their
    sentinels.

Cleanup: after `SQLDisconnect`, free the first DBC and the ENV under the lock
and remove `FLEX_ODBC_CONFIG`.

### Unit tests

None required. The byte-counted writer is already covered by
`strings.rs::wide_byte_counted_buffer_reports_bytes_and_truncates`,
`wide_byte_counted_buffer_rejects_negative_and_odd_lengths`,
`wide_byte_counted_truncation_does_not_split_a_surrogate_pair`, and
`wide_byte_counted_null_or_empty_writes_no_text`; the value table is covered by
`info.rs::host_values_cover_the_implemented_information_types` and
`numeric_widths_follow_the_information_type`. The adapter's `HY090`-posting and
`01004`-posting branches are pinned by the ABI test. No new helper is expected.

### ANSI tests this spec mirrors

- `sdk/abi-tests/tests/connect.rs::get_info_through_the_dll` (the same host
  values, sidecar values, numeric widths, truncation, zero length, null pointer,
  `HYC00`, `HY090`, `08003`, and invalid handle).
- `sdk/src/odbc/info.rs` unit tests (the value table and numeric widths).
- `test-harness/tests/connection_get_info.rs` (the ANSI host-only conformance
  coverage of the same rules).
- Captured replay scenarios (unchanged): `get_info_driver_name`,
  `get_info_driver_ver`, `get_info_driver_odbc_ver`, `get_info_dbms_name`,
  `get_info_dbms_ver`, `get_info_getdata_extensions`,
  `get_info_max_concurrent_activities`, `get_info_active_statements`,
  `get_info_name_truncated`, `get_info_buffer_length_zero`,
  `get_info_null_info_value`, `get_info_invalid_info_type`, plus the `dm`
  scenarios `get_info_before_connect`, `get_info_after_disconnect`,
  `get_info_negative_buffer_length`, and `get_info_invalid_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLGetInfo` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `get_info_*` scenario keeps its outcome: the flex/portable ones
  replay green (including `get_info_driver_odbc_ver`, whose host answer changes
  to `"03.50"` while the captured `"03.52"` is not matched),
  `get_info_before_connect`, `get_info_after_disconnect`,
  `get_info_negative_buffer_length`, and `get_info_invalid_handle` stay
  `dm`/never replayed, and `get_info_invalid_info_type` keeps
  `SQL_ERROR`/`HYC00`. `SQLGetInfoW` does not touch the capture or the ANSI
  result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute` and `connect_empty_connection_string` are
  unchanged.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  widened `u16` text, the **byte** `StringLengthPtr`, the numeric C-width
  values, and untouched sentinels; `diagnostic_state` for `01004`, `08003`,
  `HY090`, and `HYC00`, and a direct `SQLGetDiagRec` asserting `SQL_NO_DATA`
  after a successful call. No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLGetInfoW"` beside
  `"SQLGetInfo"`. `sdk/abi-tests/tests/export_table.rs` compares the actual DLL
  export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` covers the symbol.
  Reuse `GetInfoFn`; add
  `get_info_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 44 exports" -> "the 45 exports"
  (line 1); add a `SQLGetInfoW` row after `SQLGetInfo` (line 53) with UTF-16LE
  character values, **byte-counted even** `BufferLength` and byte
  `StringLengthPtr` (26 for `SQL_DRIVER_NAME`, 40 for `SQL_DBMS_NAME`),
  numeric values (`SQLUSMALLINT` 2 / `SQLUINTEGER` 4) ignoring `BufferLength`,
  `HY090` for a negative/odd character buffer with a non-null pointer,
  `01004` truncation with a posted record, `HYC00`, `08003`, `08S01`, and
  malformed `HY000`; reference-derived, ABI `get_info_w_through_the_dll`.
  Extend the no-capture note (lines 94-100) from eight to nine wide
  entrypoints and name `SQLGetInfoW`; state that its units are bytes like
  `SQLColAttributeW`/`SQLGetDiagFieldW`.
- `docs/handoff.md`: "44 exports" -> 45 (line 29); add `SQLGetInfoW` to the
  entrypoint and wide lists (lines 30-41); change "eight Phase 5 wide
  entrypoints" to nine. The replay counts (213 passed, 3 pending, 0 failed)
  are unchanged.
- `DEVELOPMENT.md`: "the 44 exports" -> 45 (line 175); the ABI test row `27`
  -> `28` (line 144); optionally mention `SQLGetInfoW` beside `SQLGetInfo`
  (line 58).
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 713) — add `SQLGetInfoW` to the
  landed wide list; keep "the remaining wide entrypoints remain".
- `sdk/src/odbc/ffi/mod.rs`: add `SQLGetInfoW` to the `connection` re-export
  (line 28).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLGETINFO` (45) covers
  both the ANSI and wide symbols.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`. Update the comment (lines 142-144) to "45
  exported symbols over 36 supported ids (the nine W symbols share ids 6, 7, 8,
  11, 19, 41, 45, 1010, and 1011)".
- `sdk/src/odbc/ffi/connection.rs`: add `SQLGetInfoW` beside the ANSI entrypoint
  under `guard_with_handle` + `handles::get_dbc`; reuse `dbc.diags`, the
  connected check, `info::get_info`, and `write_number`; for `InfoValue::Text`
  call `write_wide_output_string_bytes` and post `HY090` when a non-null
  pointer meets a negative or odd `BufferLength`, and `01004` on
  `SQL_SUCCESS_WITH_INFO`. No protocol change.
- `.claude/rules/odbc-behavior.md` (outside this spec's edit scope): the
  `SQLGetInfo` paragraph still ends "The wide entrypoint is Phase 5." and the
  file counts eight wide entrypoints. Update the paragraph, the count, and the
  wide list (add `SQLGetInfoW`, byte-counted even `BufferLength`, byte
  `StringLengthPtr`) with this change; route it through the architect if the
  coder does not own that file.

## Conflicts / pending

- **No SQL Server capture exists** for `SQLGetInfoW`; the ANSI `get_info_*`
  captures and the direct-FFI ABI test are the only oracle. The capture-based
  replay set is unchanged.
- **`SQL_DRIVER_ODBC_VER` is the host's `"03.50"`, not the capture's `"03.52"`.**
  The reference lets the driver choose the value and requires 3.8 (or higher)
  only for drivers with C data type extensibility; this driver targets ODBC 3.5.
  The ANSI `get_info_driver_odbc_ver` scenario matches only its return code, so
  the `"03.52"` capture (SQL Server's value) stays green and no
  `PENDING_REPLAY` entry is needed. The wide form returns the same host value.
- **The Unicode page's general count-of-characters rule vs this function's
  explicit count-of-bytes rule.** The function page mandates an even
  `BufferLength` and byte lengths, and the Unicode page itself names
  `SQLGetInfoW` as the count-of-bytes example. The specific rule wins; this is a
  documented property of the reference, not a capture conflict.
- **HY090 is marked "(DM)" for both the negative and odd rows.** The main
  `BufferLength` paragraph states the odd case without the DM qualifier, and the
  ANSI host already produces the negative case directly. The W form produces
  both for direct-FFI callers; a DM deployment may screen them. No capture is
  affected.
- **`HY096` vs `HYC00`.** The reference reserves `HY096` for InfoTypes not valid
  for the supported ODBC version and `HYC00` for driver-specific values the
  driver does not support. The ANSI fixture now implements the default-value
  rule and the `HY096` range distinction
  (`docs/test-specs/phase-4/sql-get-info.md`); the wide form mirrors ANSI
  through the shared `info::get_info` resolution.
- **`SQL_DRIVER_HDESC`/`SQL_DRIVER_HSTMT` in/out InfoTypes** (`HY024`) are not
  implemented by this host; `InfoValuePtr` is output-only for every supported
  InfoType, so the wide form is too.
- **Unreachable reference states.** `01000`, `HY001`, `HY010`, `HY013`,
  `HY117`, `HYT01`, and `IM001` have no path in this host-local,
  non-asynchronous slice and are not tested. `08001` is reachable only from the
  host's own environment-unavailable mapping and is inherited from ANSI.
- **Non-ASCII host values cannot be staged.** Every implemented character value
  is ASCII, so pair-safe truncation of a surrogate pair remains writer-level
  unit coverage (`strings.rs::wide_byte_counted_*`), not an ABI scenario; the
  ABI test asserts byte counts and ASCII text.
