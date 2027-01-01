# SQLSetDescField (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescrec-function?view=sql-server-ver17 (the SQLSetDescField page defers the consistency-check rules to this page's "Consistency Checks" section)
- Descriptor model: `docs/adr/0006-descriptor-field-api.md` (sections 1 and 3)
- Read path and shared handles: `docs/test-specs/phase-5/sql-get-desc-field.md`

## Reference digest
Verbatim from the page above (fetched once; do not refetch this session).

### Syntax

```cpp
SQLRETURN SQLSetDescField(
     SQLHDESC      DescriptorHandle,
     SQLSMALLINT   RecNumber,
     SQLSMALLINT   FieldIdentifier,
     SQLPOINTER    ValuePtr,
     SQLINTEGER    BufferLength);
```

### Argument rules

*DescriptorHandle* [Input] Descriptor handle.

*RecNumber* [Input] Indicates the descriptor record containing the field that the application seeks to set. Descriptor records are numbered from 0, with record number 0 being the bookmark record. The *RecNumber* argument is ignored for header fields.

*FieldIdentifier* [Input] Indicates the field of the descriptor whose value is to be set. For more information, see "*FieldIdentifier* Argument" in the "Comments" section.

*ValuePtr* [Input] Pointer to a buffer containing the descriptor information, or an integer value. The data type depends on the value of *FieldIdentifier*. If *ValuePtr* is an integer value, it may be considered as 8 bytes (SQLLEN), 4 bytes (SQLINTEGER) or 2 bytes (SQLSMALLINT), depending on the value of the *FieldIdentifier* argument.

*BufferLength* [Input] If *FieldIdentifier* is an ODBC-defined field and *ValuePtr* points to a character string or a binary buffer, this argument should be the length of \**ValuePtr*. For character string data, this argument should contain the number of bytes in the string.

If *FieldIdentifier* is an ODBC-defined field and *ValuePtr* is an integer, *BufferLength* is ignored.

If *FieldIdentifier* is a driver-defined field, the application indicates the nature of the field to the Driver Manager by setting the *BufferLength* argument. *BufferLength* can have the following values:

- If *ValuePtr* is a pointer to a character string, then *BufferLength* is the length of the string or SQL\_NTS.
- If *ValuePtr* is a pointer to a binary buffer, then the application places the result of the SQL\_LEN\_BINARY\_ATTR(*length*) macro in *BufferLength*. This places a negative value in *BufferLength*.
- If *ValuePtr* is a pointer to a value other than a character string or a binary string, then *BufferLength* should have the value SQL\_IS\_POINTER.
- If *ValuePtr* contains a fixed-length value, then *BufferLength* is either SQL\_IS\_INTEGER, SQL\_IS\_UINTEGER, SQL\_IS\_SMALLINT, or SQL\_IS\_USMALLINT, as appropriate.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### Diagnostics (SQLSTATE)

When **SQLSetDescField** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_DESC and a *Handle* of *DescriptorHandle*. The following table lists the SQLSTATE values commonly returned by **SQLSetDescField** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *\*ValuePtr* (if *ValuePtr* was a pointer) or the value in *ValuePtr* (if *ValuePtr* was an integer value), or *\*ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07009 | Invalid descriptor index | The *FieldIdentifier* argument was a record field, the *RecNumber* argument was 0, and the *DescriptorHandle* argument referred to an IPD handle. The *RecNumber* argument was less than 0, and the *DescriptorHandle* argument referred to an ARD or an APD. The *RecNumber* argument was greater than the maximum number of columns or parameters that the data source can support, and the *DescriptorHandle* argument referred to an APD or ARD. (DM) The *FieldIdentifier* argument was SQL\_DESC\_COUNT, and *\*ValuePtr* argument was less than 0. The *RecNumber* argument was equal to 0, and the *DescriptorHandle* argument referred to an implicitly allocated APD. (This error does not occur with an explicitly allocated application descriptor, because it is not known whether an explicitly allocated application descriptor is an APD or ARD until execute time.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22001 | String data, right truncated | The *FieldIdentifier* argument was SQL\_DESC\_NAME, and the *BufferLength* argument was a value larger than SQL\_MAX\_IDENTIFIER\_LEN. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) The *DescriptorHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* with which the *DescriptorHandle* was associated and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *DescriptorHandle*. This asynchronous function was still executing when the **SQLSetDescField** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *DescriptorHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY016 | Cannot modify an implementation row descriptor | The *DescriptorHandle* argument was associated with an IRD, and the *FieldIdentifier* argument was not SQL\_DESC\_ARRAY\_STATUS\_PTR or SQL\_DESC\_ROWS\_PROCESSED\_PTR. |
| HY021 | Inconsistent descriptor information | The SQL\_DESC\_TYPE and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields do not form a valid ODBC SQL type or a valid driver-specific SQL type (for IPDs) or a valid ODBC C type (for APDs or ARDs). Descriptor information checked during a consistency check was not consistent. (See "Consistency Check" in **SQLSetDescRec**.) |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and *BufferLength* was less than zero but was not equal to SQL\_NTS. (DM) The driver was an ODBC 2\*.x\* driver, the descriptor was an ARD, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HY091 | Invalid descriptor field identifier | The value specified for the *FieldIdentifier* argument was not an ODBC-defined field and was not an implementation-defined value. The *FieldIdentifier* argument was invalid for the *DescriptorHandle* argument. The *FieldIdentifier* argument was a read-only, ODBC-defined field. |
| HY092 | Invalid attribute/option identifier | The value in *\*ValuePtr* was not valid for the *FieldIdentifier* argument. The *FieldIdentifier* argument was SQL\_DESC\_UNNAMED, and *ValuePtr* was SQL\_NAMED. |
| HY105 | Invalid parameter type | (DM) The value specified for the SQL\_DESC\_PARAMETER\_TYPE field was invalid. (For more information, see the "*InputOutputType* Argument" section in **SQLBindParameter**.) |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [What's New in ODBC 3.8](../what-s-new-in-odbc-3-8). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *DescriptorHandle* does not support the function. |

### Host cap SQLSTATE (`SQL_DESC_ARRAY_SIZE`)

The **SQLSetDescField** SQLSTATE table above governs this function's own errors.
It does not list HY024; its HY092 row covers exactly the host-cap condition,
verbatim:

> | HY092 | Invalid attribute/option identifier | The value in *\*ValuePtr* was not valid for the *FieldIdentifier* argument. The *FieldIdentifier* argument was SQL\_DESC\_UNNAMED, and *ValuePtr* was SQL\_NAMED. |

A `SQL_DESC_ARRAY_SIZE` value above the host cap is "not valid for the
*FieldIdentifier* argument", so the descriptor write is `SQL_ERROR`/`HY092`.

The two write paths to the ARD header therefore report different SQLSTATEs,
because each function's own SQLSTATE table governs its call. The sibling
**SQLSetStmtAttr** page lists HY024 and requires the driver to verify the value,
verbatim:

> | HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |

So `SQLSetStmtAttr` (`SQL_ATTR_ROW_ARRAY_SIZE`/`SQL_ROWSET_SIZE`) returns
`SQL_ERROR`/`HY024` and `SQLSetDescField` (`SQL_DESC_ARRAY_SIZE`) returns
`SQL_ERROR`/`HY092`. The array-binding spec records the statement-attribute
path's HY024.

### Comments

An application can call **SQLSetDescField** to set any descriptor field one at a time. One call to **SQLSetDescField** sets a single field in a single descriptor. This function can be called to set any field in any descriptor type, provided the field can be set. (See the table later in this section.)

Note

If a call to **SQLSetDescField** fails, the contents of the descriptor record identified by the *RecNumber* argument are undefined.

Other functions can be called to set multiple descriptor fields with a single call of the function. The **SQLSetDescRec** function sets a variety of fields that affect the data type and buffer bound to a column or parameter (the SQL\_DESC\_TYPE, SQL\_DESC\_DATETIME\_INTERVAL\_CODE, SQL\_DESC\_OCTET\_LENGTH, SQL\_DESC\_PRECISION, SQL\_DESC\_SCALE, SQL\_DESC\_DATA\_PTR, SQL\_DESC\_OCTET\_LENGTH\_PTR, and SQL\_DESC\_INDICATOR\_PTR fields). **SQLBindCol** or **SQLBindParameter** can be used to make a complete specification for the binding of a column or parameter. These functions set a specific group of descriptor fields with one function call.

**SQLSetDescField** can be called to change the binding buffers by adding an offset to the binding pointers (SQL\_DESC\_DATA\_PTR, SQL\_DESC\_INDICATOR\_PTR, or SQL\_DESC\_OCTET\_LENGTH\_PTR). This changes the binding buffers without calling **SQLBindCol** or **SQLBindParameter**, which allows an application to change SQL\_DESC\_DATA\_PTR without changing other fields, such as SQL\_DESC\_DATA\_TYPE.

If an application calls **SQLSetDescField** to set any field other than SQL\_DESC\_COUNT or the deferred fields SQL\_DESC\_DATA\_PTR, SQL\_DESC\_OCTET\_LENGTH\_PTR, or SQL\_DESC\_INDICATOR\_PTR, the record becomes unbound.

Descriptor header fields are set by calling **SQLSetDescField** with the appropriate *FieldIdentifier*. Many header fields are also statement attributes, so they can also be set by a call to **SQLSetStmtAttr**. This allows applications to set a descriptor field without first obtaining a descriptor handle. When **SQLSetDescField** is called to set a header field, the *RecNumber* argument is ignored.

A *RecNumber* of 0 is used to set bookmark fields.

Note

The statement attribute SQL\_ATTR\_USE\_BOOKMARKS should always be set before calling **SQLSetDescField** to set bookmark fields. While this is not mandatory, it is strongly recommended.

#### Sequence of Setting Descriptor Fields

When setting descriptor fields by calling **SQLSetDescField**, the application must follow a specific sequence:

1. The application must first set the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE, or SQL\_DESC\_DATETIME\_INTERVAL\_CODE field.
2. After one of these fields has been set, the application can set an attribute of a data type, and the driver sets data type attribute fields to the appropriate default values for the data type. Automatic defaulting of type attribute fields ensures that the descriptor is always ready to use once the application has specified a data type. If the application explicitly sets a data type attribute, it is overriding the default attribute.
3. After one of the fields listed in step 1 has been set, and data type attributes have been set, the application can set SQL\_DESC\_DATA\_PTR. This prompts a consistency check of descriptor fields. If the application changes the data type or attributes after setting the SQL\_DESC\_DATA\_PTR field, the driver sets SQL\_DESC\_DATA\_PTR to a null pointer, unbinding the record. This forces the application to complete the proper steps in sequence, before the descriptor record is usable.

#### Initialization of Descriptor Fields

When a descriptor is allocated, the fields in the descriptor can be initialized to a default value, be initialized without a default value, or be undefined for the type of descriptor. The following tables indicate the initialization of each field for each type of descriptor, with "D" indicating that the field is initialized with a default, and "ND" indicating that the field is initialized without a default. If a number is shown, the default value of the field is that number. The tables also indicate whether a field is read/write (R/W) or read-only (R).

The fields of an IRD have a default value only after the statement has been prepared or executed and the IRD has been populated, not when the statement handle or descriptor has been allocated. Until the IRD has been populated, any attempt to gain access to a field of an IRD will return an error.

Some descriptor fields are defined for one or more, but not all, of the descriptor types (ARDs and IRDs, and APDs and IPDs). When a field is undefined for a type of descriptor, it is not needed by any of the functions that use that descriptor.

The fields that can be accessed by **SQLGetDescField** cannot necessarily be set by **SQLSetDescField**. Fields that can be set by **SQLSetDescField** are listed in the following tables.

The initialization of header fields is outlined in the table that follows.

| Header field name | Type | R/W | Default |
| --- | --- | --- | --- |
| SQL\_DESC\_ALLOC\_TYPE | SQLSMALLINT | ARD: R APD: R IRD: R IPD: R | ARD: SQL\_DESC\_ALLOC\_AUTO for implicit or SQL\_DESC\_ALLOC\_USER for explicit APD: SQL\_DESC\_ALLOC\_AUTO for implicit or SQL\_DESC\_ALLOC\_USER for explicit IRD: SQL\_DESC\_ALLOC\_AUTO IPD: SQL\_DESC\_ALLOC\_AUTO |
| SQL\_DESC\_ARRAY\_SIZE | SQLULEN | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD:[1] APD:[1] IRD: Unused IPD: Unused |
| SQL\_DESC\_ARRAY\_STATUS\_PTR | SQLUSMALLINT\* | ARD: R/W APD: R/W IRD: R/W IPD: R/W | ARD: Null ptr APD: Null ptr IRD: Null ptr IPD: Null ptr |
| SQL\_DESC\_BIND\_OFFSET\_PTR | SQLLEN\* | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: Null ptr APD: Null ptr IRD: Unused IPD: Unused |
| SQL\_DESC\_BIND\_TYPE | SQLINTEGER | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: SQL\_BIND\_BY\_COLUMN APD: SQL\_BIND\_BY\_COLUMN IRD: Unused IPD: Unused |
| SQL\_DESC\_COUNT | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: 0 APD: 0 IRD: D IPD: 0 |
| SQL\_DESC\_ROWS\_PROCESSED\_PTR | SQLULEN\* | ARD: Unused APD: Unused IRD: R/W IPD: R/W | ARD: Unused APD: Unused IRD: Null ptr IPD: Null ptr |

[1] These fields are defined only when the IPD is automatically populated by the driver. If not, they are undefined. If an application attempts to set these fields, SQLSTATE HY091 (Invalid descriptor field identifier) will be returned.

The initialization of record fields is as shown in the following table.

| Record field name | Type | R/W | Default |
| --- | --- | --- | --- |
| SQL\_DESC\_AUTO\_UNIQUE\_VALUE | SQLINTEGER | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_BASE\_COLUMN\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_BASE\_TABLE\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_CASE\_SENSITIVE | SQLINTEGER | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_CATALOG\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_CONCISE\_TYPE | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: SQL\_C\_ DEFAULT APD: SQL\_C\_ DEFAULT IRD: D IPD: ND |
| SQL\_DESC\_DATA\_PTR | SQLPOINTER | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: Null ptr APD: Null ptr IRD: Unused IPD: Unused[2] |
| SQL\_DESC\_DATETIME\_INTERVAL\_CODE | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION | SQLINTEGER | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_DISPLAY\_SIZE | SQLLEN | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_FIXED\_PREC\_SCALE | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_INDICATOR\_PTR | SQLLEN \* | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: Null ptr APD: Null ptr IRD: Unused IPD: Unused |
| SQL\_DESC\_LABEL | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_LENGTH | SQLULEN | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_LITERAL\_PREFIX | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_LITERAL\_SUFFIX | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_LOCAL\_TYPE\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_NULLABLE | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_NUM\_PREC\_RADIX | SQLINTEGER | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_OCTET\_LENGTH | SQLLEN | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_OCTET\_LENGTH\_PTR | SQLLEN \* | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: Null ptr APD: Null ptr IRD: Unused IPD: Unused |
| SQL\_DESC\_PARAMETER\_TYPE | SQLSMALLINT | ARD: Unused APD: Unused IRD: Unused IPD: R/W | ARD: Unused APD: Unused IRD: Unused IPD: D=SQL\_PARAM\_INPUT |
| SQL\_DESC\_PRECISION | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_ROWVER | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: ND IPD: ND |
| SQL\_DESC\_SCALE | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_SCHEMA\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_SEARCHABLE | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_TABLE\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_TYPE | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: SQL\_C\_DEFAULT APD: SQL\_C\_DEFAULT IRD: D IPD: ND |
| SQL\_DESC\_TYPE\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_UNNAMED | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_UNSIGNED | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_UPDATABLE | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |

[1] These fields are defined only when the IPD is automatically populated by the driver. If not, they are undefined. If an application attempts to set these fields, SQLSTATE HY091 (Invalid descriptor field identifier) will be returned.

[2] The SQL\_DESC\_DATA\_PTR field in the IPD can be set to force a consistency check. In a subsequent call to **SQLGetDescField** or **SQLGetDescRec**, the driver is not required to return the value that SQL\_DESC\_DATA\_PTR was set to.

#### Exercised field rules (verbatim)

**SQL\_DESC\_ALLOC\_TYPE [All]** This read-only SQLSMALLINT header field specifies whether the descriptor was allocated automatically by the driver or explicitly by the application. The application can obtain, but not modify, this field. The field is set to SQL\_DESC\_ALLOC\_AUTO by the driver if the descriptor was automatically allocated by the driver. It is set to SQL\_DESC\_ALLOC\_USER by the driver if the descriptor was explicitly allocated by the application.

**SQL\_DESC\_ARRAY\_SIZE [Application descriptors]** In ARDs, this SQLULEN header field specifies the number of rows in the rowset. This is the number of rows to be returned by a call to **SQLFetch** or **SQLFetchScroll** or to be operated on by a call to **SQLBulkOperations** or **SQLSetPos**.

In APDs, this SQLULEN header field specifies the number of values for each parameter.

The default value of this field is 1. If SQL\_DESC\_ARRAY\_SIZE is greater than 1, SQL\_DESC\_DATA\_PTR, SQL\_DESC\_INDICATOR\_PTR, and SQL\_DESC\_OCTET\_LENGTH\_PTR of the APD or ARD point to arrays. The cardinality of each array is equal to the value of this field.

**SQL\_DESC\_ARRAY\_STATUS\_PTR [All]** For each descriptor type, this SQLUSMALLINT \* header field points to an array of SQLUSMALLINT values. These arrays are named as follows: row status array (IRD), parameter status array (IPD), row operation array (ARD), and parameter operation array (APD).

**SQL\_DESC\_BIND\_OFFSET\_PTR [Application descriptors]** This SQLLEN \* header field points to the binding offset. It is set to a null pointer by default. If this field is not a null pointer, the driver dereferences the pointer and adds the dereferenced value to each of the deferred fields that has a non-null value in the descriptor record (SQL\_DESC\_DATA\_PTR, SQL\_DESC\_INDICATOR\_PTR, and SQL\_DESC\_OCTET\_LENGTH\_PTR) at fetch time and uses the new pointer values when binding.

**SQL\_DESC\_BIND\_TYPE [Application descriptors]** This SQLUINTEGER header field sets the binding orientation to be used for binding either columns or parameters.

In ARDs, this field specifies the binding orientation when **SQLFetchScroll** or **SQLFetch** is called on the associated statement handle.

To select column-wise binding for columns, this field is set to SQL\_BIND\_BY\_COLUMN (the default).

**SQL\_DESC\_COUNT [All]** This SQLSMALLINT header field specifies the 1-based index of the highest-numbered record that contains data. When the driver sets the data structure for the descriptor, it must also set the SQL\_DESC\_COUNT field to show how many records are significant. When an application allocates an instance of this data structure, it does not have to specify how many records to reserve room for. As the application specifies the contents of the records, the driver takes any required action to ensure that the descriptor handle refers to a data structure of the adequate size.

If additional columns or parameters are bound with numbers greater than the highest-numbered record that contains data, the driver automatically increases the value in the SQL\_DESC\_COUNT field.

The value in SQL\_DESC\_COUNT can be set explicitly by an application by calling **SQLSetDescField**. If the value in SQL\_DESC\_COUNT is explicitly decreased, all records with numbers greater than the new value in SQL\_DESC\_COUNT are effectively removed.

**SQL\_DESC\_ROWS\_PROCESSED\_PTR [Implementation descriptors]** In an IRD, this SQLULEN \* header field points to a buffer containing the number of rows fetched after a call to **SQLFetch** or **SQLFetchScroll**, or the number of rows affected in a bulk operation performed by a call to **SQLBulkOperations** or **SQLSetPos**, including error rows.

In an IPD, this SQLUINTEGER \* header field points to a buffer containing the number of sets of parameters that have been processed, including error sets. No number will be returned if this is a null pointer.

**SQL\_DESC\_CONCISE\_TYPE [All]** This SQLSMALLINT header field specifies the concise data type for all data types, including the datetime and interval data types.

The values in the SQL\_DESC\_CONCISE\_TYPE, SQL\_DESC\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields are interdependent. Each time one of the fields is set, the other must also be set. SQL\_DESC\_CONCISE\_TYPE can be set by a call to **SQLBindCol** or **SQLBindParameter**, or **SQLSetDescField**. SQL\_DESC\_TYPE can be set by a call to **SQLSetDescField** or **SQLSetDescRec**.

If SQL\_DESC\_CONCISE\_TYPE is set to a concise data type other than an interval or datetime data type, the SQL\_DESC\_TYPE field is set to the same value and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to 0.

**SQL\_DESC\_TYPE [All]** This SQLSMALLINT record field specifies the concise SQL or C data type for all data types except datetime and interval data types. For the datetime and interval data types, this field specifies the verbose data type, which is SQL\_DATETIME or SQL\_INTERVAL.

Whenever this field contains SQL\_DATETIME or SQL\_INTERVAL, the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field must contain the appropriate subcode for the concise type. For datetime data types, SQL\_DESC\_TYPE contains SQL\_DATETIME, and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field contains a subcode for the specific datetime data type. For interval data types, SQL\_DESC\_TYPE contains SQL\_INTERVAL and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field contains a subcode for the specific interval data type.

The values in the SQL\_DESC\_TYPE and SQL\_DESC\_CONCISE\_TYPE fields are interdependent. Each time one of the fields is set, the other must also be set. SQL\_DESC\_TYPE can be set by a call to **SQLSetDescField** or **SQLSetDescRec**. SQL\_DESC\_CONCISE\_TYPE can be set by a call to **SQLBindCol** or **SQLBindParameter**, or **SQLSetDescField**.

If SQL\_DESC\_TYPE is set to a concise data type other than an interval or datetime data type, the SQL\_DESC\_CONCISE\_TYPE field is set to the same value and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to 0.

If SQL\_DESC\_TYPE is set to the verbose datetime or interval data type (SQL\_DATETIME or SQL\_INTERVAL) and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to the appropriate subcode, the SQL\_DESC\_CONCISE TYPE field is set to the corresponding concise type. Trying to set SQL\_DESC\_TYPE to one of the concise datetime or interval types will return SQLSTATE HY021 (Inconsistent descriptor information).

**SQL\_DESC\_DATA\_PTR [Application descriptors and IPDs]** This SQLPOINTER record field points to a variable that will contain the parameter value (for APDs) or the column value (for ARDs). This field is a *deferred field*. It is not used at the time it is set but is used at a later time by the driver to retrieve data.

The column specified by the SQL\_DESC\_DATA\_PTR field of the ARD is unbound if the *TargetValuePtr* argument in a call to **SQLBindCol** is a null pointer or if the SQL\_DESC\_DATA\_PTR field in the ARD is set by a call to **SQLSetDescField** or **SQLSetDescRec** to a null pointer. Other fields are not affected if the SQL\_DESC\_DATA\_PTR field is set to a null pointer.

Whenever the SQL\_DESC\_DATA\_PTR field of an APD, ARD, or IPD is set, the driver checks that the value in the SQL\_DESC\_TYPE field contains one of the valid ODBC C data types or a driver-specific data type, and that all other fields affecting the data types are consistent.

**SQL\_DESC\_INDICATOR\_PTR [Application descriptors]** In ARDs, this SQLLEN \* record field points to the indicator variable. This variable contains SQL\_NULL\_DATA if the column value is a NULL. For APDs, the indicator variable is set to SQL\_NULL\_DATA to specify NULL dynamic arguments. Otherwise, the variable is zero (unless the values in SQL\_DESC\_INDICATOR\_PTR and SQL\_DESC\_OCTET\_LENGTH\_PTR are the same pointer).

This field is a *deferred field*: It is not used at the time it is set but is used at a later time by the driver to indicate nullability (for ARDs) or to determine nullability (for APDs).

**SQL\_DESC\_NAME [Implementation descriptors]** This SQLCHAR \* record field in a row descriptor contains the column alias, if it applies. If the column alias does not apply, the column name is returned. In either case, the driver sets the SQL\_DESC\_UNNAMED field to SQL\_NAMED when it sets the SQL\_DESC\_NAME field. If there is no column name or a column alias, the driver returns an empty string in the SQL\_DESC\_NAME field and sets the SQL\_DESC\_UNNAMED field to SQL\_UNNAMED.

An application can set the SQL\_DESC\_NAME field of an IPD to a parameter name or alias to specify stored procedure parameters by name. (For more information, see [Binding Parameters by Name (Named Parameters)](../develop-app/binding-parameters-by-name-named-parameters).) The SQL\_DESC\_NAME field of an IRD is a read-only field; SQLSTATE HY091 (Invalid descriptor field identifier) will be returned if an application attempts to set it.

In IPDs, this field is undefined if the driver does not support named parameters. If the driver supports named parameters and is capable of describing parameters, the parameter name is returned in this field.

**SQL\_DESC\_OCTET\_LENGTH [All]** This SQLLEN record field contains the length, in bytes, of a character string or binary data type. For fixed-length character or binary types, this is the actual length in bytes. For variable-length character or binary types, this is the maximum length in bytes. This value always excludes space for the null-termination character for implementation descriptors and always includes space for the null-termination character for application descriptors. For application data, this field contains the size of the buffer. For APDs, this field is defined only for output or input/output parameters.

**SQL\_DESC\_OCTET\_LENGTH\_PTR [Application descriptors]** This SQLLEN \* record field points to a variable that will contain the total length in bytes of a dynamic argument (for parameter descriptors) or of a bound column value (for row descriptors).

If the OCTET\_LENGTH\_PTR field of an ARD is a null pointer, the driver does not return length information for the column. If the SQL\_DESC\_OCTET\_LENGTH\_PTR field of an APD is a null pointer, the driver assumes that character strings and binary values are null-terminated.

#### Newly writable record field rules (verbatim)

The R/W classifications are in the "Initialization of Descriptor Fields" record
table above. These paragraphs are the reference's rules for the fields this
extension makes writable.

**SQL\_DESC\_DATETIME\_INTERVAL\_CODE [All]** This SQLSMALLINT record field contains the subcode for the specific datetime or interval data type when the SQL\_DESC\_TYPE field is SQL\_DATETIME or SQL\_INTERVAL. This is true for both SQL and C data types. The code consists of the data type name with "CODE" substituted for either "TYPE" or "C\_TYPE" (for datetime types), or "CODE" substituted for "INTERVAL" or "C\_INTERVAL" (for interval types).

If SQL\_DESC\_TYPE and SQL\_DESC\_CONCISE\_TYPE in an application descriptor are set to SQL\_C\_DEFAULT and the descriptor is not associated with a statement handle, the contents of SQL\_DESC\_DATETIME\_INTERVAL\_CODE are undefined.

This field can be set for the datetime data types listed in the following table.

| Datetime types | DATETIME\_INTERVAL\_CODE |
| --- | --- |
| SQL\_TYPE\_DATE/SQL\_C\_TYPE\_DATE | SQL\_CODE\_DATE |
| SQL\_TYPE\_TIME/SQL\_C\_TYPE\_TIME | SQL\_CODE\_TIME |
| SQL\_TYPE\_TIMESTAMP/ SQL\_C\_TYPE\_TIMESTAMP | SQL\_CODE\_TIMESTAMP |

This field can be set for the interval data types listed in the following table.

| Interval type | DATETIME\_INTERVAL\_CODE |
| --- | --- |
| SQL\_INTERVAL\_DAY/ SQL\_C\_INTERVAL\_DAY | SQL\_CODE\_DAY |
| SQL\_INTERVAL\_DAY\_TO\_HOUR/ SQL\_C\_INTERVAL\_DAY\_TO\_HOUR | SQL\_CODE\_DAY\_TO\_HOUR |
| SQL\_INTERVAL\_DAY\_TO\_MINUTE/ SQL\_C\_INTERVAL\_DAY\_TO\_MINUTE | SQL\_CODE\_DAY\_TO\_MINUTE |
| SQL\_INTERVAL\_DAY\_TO\_SECOND/ SQL\_C\_INTERVAL\_DAY\_TO\_SECOND | SQL\_CODE\_DAY\_TO\_SECOND |
| SQL\_INTERVAL\_HOUR/ SQL\_C\_INTERVAL\_HOUR | SQL\_CODE\_HOUR |
| SQL\_INTERVAL\_HOUR\_TO\_MINUTE/ SQL\_C\_INTERVAL\_HOUR\_TO\_MINUTE | SQL\_CODE\_HOUR\_TO\_MINUTE |
| SQL\_INTERVAL\_HOUR\_TO\_SECOND/ SQL\_C\_INTERVAL\_HOUR\_TO\_SECOND | SQL\_CODE\_HOUR\_TO\_SECOND |
| SQL\_INTERVAL\_MINUTE/ SQL\_C\_INTERVAL\_MINUTE | SQL\_CODE\_MINUTE |
| SQL\_INTERVAL\_MINUTE\_TO\_SECOND/ SQL\_C\_INTERVAL\_MINUTE\_TO\_SECOND | SQL\_CODE\_MINUTE\_TO\_SECOND |
| SQL\_INTERVAL\_MONTH/ SQL\_C\_INTERVAL\_MONTH | SQL\_CODE\_MONTH |
| SQL\_INTERVAL\_SECOND/ SQL\_C\_INTERVAL\_SECOND | SQL\_CODE\_SECOND |
| SQL\_INTERVAL\_YEAR/ SQL\_C\_INTERVAL\_YEAR | SQL\_CODE\_YEAR |
| SQL\_INTERVAL\_YEAR\_TO\_MONTH/ SQL\_C\_INTERVAL\_YEAR\_TO\_MONTH | SQL\_CODE\_YEAR\_TO\_MONTH |

For more information about the data intervals and this field, see [Data Type Identifiers and Descriptors](../appendixes/data-type-identifiers-and-descriptors).

**SQL\_DESC\_LENGTH [All]** This SQLULEN record field is either the maximum or actual length of a character string in characters or a binary data type in bytes. It is the maximum length for a fixed-length data type, or the actual length for a variable-length data type. Its value always excludes the null-termination character that ends the character string. For values whose type is SQL\_TYPE\_DATE, SQL\_TYPE\_TIME, SQL\_TYPE\_TIMESTAMP, or one of the SQL interval data types, this field has the length in characters of the character string representation of the datetime or interval value.

The value in this field may be different from the value for "length" as defined in ODBC 2\*.x\*. For more information, see [Appendix D: Data Types](../appendixes/appendix-d-data-types).

**SQL\_DESC\_NUM\_PREC\_RADIX [All]** This SQLINTEGER field contains a value of 2 if the data type in the SQL\_DESC\_TYPE field is an approximate numeric data type, because the SQL\_DESC\_PRECISION field contains the number of bits. This field contains a value of 10 if the data type in the SQL\_DESC\_TYPE field is an exact numeric data type, because the SQL\_DESC\_PRECISION field contains the number of decimal digits. This field is set to 0 for all non-numeric data types.

**SQL\_DESC\_PARAMETER\_TYPE [IPDs]** This SQLSMALLINT record field is set to SQL\_PARAM\_INPUT for an input parameter, SQL\_PARAM\_INPUT\_OUTPUT for an input/output parameter, SQL\_PARAM\_OUTPUT for an output parameter, SQL\_PARAM\_INPUT\_OUTPUT\_STREAM for an input/output streamed parameter, or SQL\_PARAM\_OUTPUT\_STREAM for an output streamed parameter. It is set to SQL\_PARAM\_INPUT by default.

For an IPD, the field is set to SQL\_PARAM\_INPUT by default if the IPD is not automatically populated by the driver (the SQL\_ATTR\_ENABLE\_AUTO\_IPD statement attribute is SQL\_FALSE). An application should set this field in the IPD for parameters that are not input parameters.

**SQL\_DESC\_PRECISION [All]** This SQLSMALLINT record field contains the number of digits for an exact numeric type, the number of bits in the mantissa (binary precision) for an approximate numeric type, or the numbers of digits in the fractional seconds component for the SQL\_TYPE\_TIME, SQL\_TYPE\_TIMESTAMP, or SQL\_INTERVAL\_SECOND data type. This field is undefined for all other data types.

The value in this field may be different from the value for "precision" as defined in ODBC 2\*.x\*. For more information, see [Appendix D: Data Types](../appendixes/appendix-d-data-types).

**SQL\_DESC\_SCALE [All]** This SQLSMALLINT record field contains the defined scale for decimal and numeric data types. The field is undefined for all other data types.

The value in this field may be different from the value for "scale" as defined in ODBC 2\*.x\*. For more information, see [Appendix D: Data Types](../appendixes/appendix-d-data-types).

**SQL\_DESC\_UNNAMED [Implementation descriptors]** This SQLSMALLINT record field in a row descriptor is set by the driver to either SQL\_NAMED or SQL\_UNNAMED when it sets the SQL\_DESC\_NAME field. If the SQL\_DESC\_NAME field contains a column alias or if the column alias does not apply, the driver sets the SQL\_DESC\_UNNAMED field to SQL\_NAMED. If an application sets the SQL\_DESC\_NAME field of an IPD to a parameter name or alias, the driver sets the SQL\_DESC\_UNNAMED field of the IPD to SQL\_NAMED. If there is no column name or a column alias, the driver sets the SQL\_DESC\_UNNAMED field to SQL\_UNNAMED.

An application can set the SQL\_DESC\_UNNAMED field of an IPD to SQL\_UNNAMED. A driver returns SQLSTATE HY091 (Invalid descriptor field identifier) if an application attempts to set the SQL\_DESC\_UNNAMED field of an IPD to SQL\_NAMED. The SQL\_DESC\_UNNAMED field of an IRD is read-only; SQLSTATE HY091 (Invalid descriptor field identifier) will be returned if an application attempts to set it.

**SQL\_DESC\_NULLABLE [Implementation descriptors]** In IRDs, this read-only SQLSMALLINT record field is SQL\_NULLABLE if the column can have NULL values, SQL\_NO\_NULLS if the column does not have NULL values, or SQL\_NULLABLE\_UNKNOWN if it is not known whether the column accepts NULL values. This field pertains to the result set column, not the base column.

In IPDs, this field is always set to SQL\_NULLABLE because dynamic parameters are always nullable and cannot be set by an application.

#### Consistency Checks

A consistency check is performed by the driver automatically whenever an application passes in a value for the SQL\_DESC\_DATA\_PTR field of the ARD, APD, or IPD. If any of the fields is inconsistent with other fields, **SQLSetDescField** will return SQLSTATE HY021 (Inconsistent descriptor information). For more information, see "Consistency Check" in **SQLSetDescRec**.

### Consistency Checks (SQLSetDescRec, verbatim)

Verbatim from the SQLSetDescRec page above; the SQLSetDescField page defers to this text.

A consistency check is performed by the driver automatically whenever an application sets the SQL\_DESC\_DATA\_PTR field of an APD, ARD, or IPD. If any of the fields is inconsistent with other fields, **SQLSetDescRec** will return SQLSTATE HY021 (Inconsistent descriptor information).

Whenever an application sets the SQL\_DESC\_DATA\_PTR field of an APD, ARD, or IPD, the driver checks that the value of the SQL\_DESC\_TYPE field and the values applicable to that SQL\_DESC\_TYPE field are valid and consistent. This check is always performed when **SQLBindParameter** or **SQLBindCol** is called or when **SQLSetDescRec** is called for an APD, ARD, or IPD. This consistency check includes the following checks on descriptor fields:

- The SQL\_DESC\_TYPE field must be one of the valid ODBC C or SQL types or a driver-specific SQL type. The SQL\_DESC\_CONCISE\_TYPE field must be one of the valid ODBC C or SQL types or a driver-specific C or SQL type, including the concise datetime and interval types.
- If the SQL\_DESC\_TYPE record field is SQL\_DATETIME or SQL\_INTERVAL, the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field must be one of the valid datetime or interval codes. (See the description of the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field in [SQLSetDescField](sqlsetdescfield-function).)
- If the SQL\_DESC\_TYPE field indicates a numeric type, the SQL\_DESC\_PRECISION and SQL\_DESC\_SCALE fields are verified to be valid.
- If the SQL\_DESC\_CONCISE\_TYPE field is a time or timestamp data type, an interval type with a seconds component, or one of the interval data types with a time component, the SQL\_DESC\_PRECISION field is verified to be a valid seconds precision.
- If the SQL\_DESC\_CONCISE\_TYPE is an interval data type, the SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION field is verified to be a valid interval leading precision value.

The SQL\_DESC\_DATA\_PTR field of an IPD is not normally set; however, an application can do so to force a consistency check of IPD fields. A consistency check cannot be performed on an IRD. The value that the SQL\_DESC\_DATA\_PTR field of the IPD is set to is not actually stored and cannot be retrieved by a call to **SQLGetDescField** or **SQLGetDescRec**; the setting is made only to force the consistency check.

#### SQLSetDescRec Returns and applicable SQLSTATEs (verbatim)

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07009 | Invalid descriptor index | The *RecNumber* argument was set to 0, and the *DescriptorHandle* referred to an IPD handle. The *RecNumber* argument was less than 0. The *RecNumber* argument was greater than the maximum number of columns or parameters that the data source can support, and the *DescriptorHandle* argument was an APD, IPD, or ARD. The *RecNumber* argument was equal to 0, and the *DescriptorHandle* argument referred to an implicitly allocated APD. (This error does not occur with an explicitly allocated application descriptor because it is not known whether an explicitly allocated application descriptor is an APD or ARD until execute time.) |
| HY016 | Cannot modify an implementation row descriptor | The *DescriptorHandle* argument was associated with an IRD. |
| HY021 | Inconsistent descriptor information | The *Type* field, or any other field associated with the SQL\_DESC\_TYPE field in the descriptor, was not valid or consistent. Descriptor information checked during a consistency check was not consistent. (See "Consistency Checks," later in this section.) |
| HY090 | Invalid string or buffer length | (DM) The driver was an ODBC *2.x* driver, the descriptor was an ARD, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |

Applicable argument rules (verbatim): *DescriptorHandle* [Input] Descriptor handle. This must not be an IRD handle. *RecNumber* [Input] Indicates the descriptor record that contains the fields to be set. Descriptor records are numbered from 0, with record number 0 being the bookmark record. This argument must be equal to or greater than 0. If *RecNumber* is greater than the value of SQL\_DESC\_COUNT, SQL\_DESC\_COUNTis changed to the value of *RecNumber*. *DataPtr* [Deferred Input or Output] The value to which to set the SQL\_DESC\_DATA\_PTR field for the descriptor record. *DataPtr* can be set to a null pointer. The *DataPtr* argument can be set to a null pointer to set the SQL\_DESC\_DATA\_PTR field to a null pointer. If the handle in the *DescriptorHandle* argument is associated with an ARD, this unbinds the column.

### Host notes from the captures

- Integer-valued fields take the value in `ValuePtr` itself (cast to `SQLPOINTER`), not a pointer to an integer; `BufferLength` is ignored. Probes confirmed SQLSRV32 stores the pointer argument as the field value, so the host passes the value in `ValuePtr`.
- Pointer-valued fields take a pointer in `ValuePtr`; `BufferLength` is ignored.
- Character fields take a pointer to ANSI text and `BufferLength` bytes. The landed wide form, `SQLSetDescFieldW`, stores UTF-16LE and keeps its captured character-field rules; this task does not change them.
- A failed call leaves the record undefined; no scenario reads a record after a failed write.
- SQLSRV32 stores `SQL_DESC_DATA_PTR` without a consistency check: an explicit application record with `SQL_C_SLONG` and `OCTET_LENGTH` 2 accepts the pointer, and so does an inconsistent IPD record. An IPD `SQL_DESC_DATA_PTR` read is `SQL_ERROR`/`HY091`, and an IRD `SQL_DESC_DATA_PTR` write is `SQL_ERROR`/`HY016`.
- SQLSRV32 rejects an invalid `SQL_DESC_CONCISE_TYPE` (9999) with `SQL_ERROR`/`HY021` at the type write itself, matching the reference's HY021 row. The record is undefined after that failure, so a record with an invalid declared type cannot be reached for the `DATA_PTR` type rule; that half of the check is uncapturable and has the host-only oracle below.

## Host rule: IPD `SQL_DESC_NAME` identifier length (`22001`)

The driver's declared maximum identifier length is **128** characters
(`SQL_MAX_IDENTIFIER_LEN`), matching the SQL Server target. This rule applies to
the ANSI `SQLSetDescField` entrypoint only. `SQLSetDescFieldW` is a separate
landed entrypoint and keeps its current behavior; do not widen the ANSI rule to
the shared character-field path in a way that changes `SQLSetDescFieldW`.

- **Limit and ordering.** `SQL_DESC_NAME` is the only writable character field.
  For an IPD record, an explicit, non-`SQL_NTS` `BufferLength` strictly greater
  than 128 is `SQL_ERROR`/`22001`, checked **before the text is read**. The value
  128 is accepted. The comparison is on the raw `BufferLength` value (bytes, per
  the reference's wording), not on a decoded character count.
- **`SQL_NTS`.** `SQL_NTS` is exempt from the length check: the host scans to
  the NUL and accepts any length without `22001`. A negative `BufferLength`
  other than `SQL_NTS` stays `SQL_ERROR`/`HY090`.
- **Precedence.** Field-validity errors keep their established outcomes and
  outrank the new `22001` rule: `SQL_DESC_NAME` on an ARD or APD is
  `SQL_ERROR`/`HY091`; on an IRD it is `SQL_ERROR`/`HY016`; a record field with
  `RecNumber <= 0` is `SQL_ERROR`/`07009`. An over-long `BufferLength` does not
  change those outcomes (an over-long write on the ARD is still `HY091`, and on
  the IPD at record 0 is still `07009`). Only an IPD record with a valid record
  number reaches the length rule.
- **Terminator nuance.** The captured convention counts the trailing NUL in
  `BufferLength` (`"param"` is 6). Because the reference compares `BufferLength`
  to the limit literally, a 128-character name passed with `BufferLength` 129
  is over-long and is `22001`; under that convention the limit leaves room for
  127 characters plus the terminator.
- **`SQLGetInfo` relationship.** `SQLGetInfo` is out of scope here (D18): the
  `SQL_MAX_IDENTIFIER_LEN` InfoType still answers `SQL_ERROR`/`HYC00`. The value
  128 is the driver's declared limit and is the value a later `SQLGetInfo`
  implementation must report (as a `SQLUSMALLINT`). This rule is enforced by
  `SQLSetDescField` alone and does not change `SQLGetInfo`.
- **No capture.** SQLSRV32 returns `SQL_ERROR`/`HY092` for every IPD
  `SQL_DESC_NAME` write (conflict 1), so the over-long case is uncapturable as
  host behavior. The existing `set_desc_field_ipd_name_character` scenario and
  its explicit `PENDING_REPLAY` entry are unchanged. The executable oracle is
  the direct-FFI ABI test below, written in the implementation commit.

## Host rule: `SQL_DESC_DATA_PTR` consistency check (`HY021`)

Scope: the check triggered by a `SQL_DESC_DATA_PTR` write, and by a
`SQLCopyDesc` target record that presents one, now covers the type and
octet-length rules plus three of the SQLSetDescRec "Consistency Checks"
bullets: the datetime/interval code, numeric precision/scale, and seconds
precision. The fourth bullet (interval leading precision) has no effective
value in this host and cannot fire (below). `SQLSetDescRec` runs the same value
rules on its incoming `Type`/`SubType`/`Length`/`Precision`/`Scale`. The check
belongs to the descriptor's set path, not to one export: `SQLSetDescField` and
`SQLSetDescFieldW` pointer writes share the record path, `SQLSetDescRec` calls
the value core directly, and `SQLCopyDesc` reuses the record path.

Shared-helper contract (`Descriptor` method, e.g. `check_data_ptr_record`):

- **Fires** when `SQL_DESC_DATA_PTR` is written (non-null or null) at a valid
  record of an ARD, APD, explicitly allocated application descriptor
  (`kind == None`), or IPD. It never fires on an IRD. Established field and
  index errors precede it: `HY016` for an IRD write, `HY091` for a non-writable
  field, `07009` for `RecNumber <= 0` on an ARD/APD, and the existing IPD
  bookmark `07009`.
- **Declared values.** The declared type and length are the record's effective
  values, whether they come from a `SQLBindCol`/`SQLBindParameter` binding, a
  copied record, or an explicit field write; a check that read only explicit
  overrides would miss an implicit ARD/APD binding. When no effective type has
  been established, the record is `SQL_C_DEFAULT` (valid) for an application
  descriptor; an IPD record with no established SQL type fails the type rule
  with `HY021`, because the check requires a valid type.
- **Type.** The record's declared type (`SQL_DESC_TYPE`, mirrored by
  `SQL_DESC_CONCISE_TYPE`) must be a valid ODBC C type the driver recognizes,
  or `SQL_C_DEFAULT`, on an ARD/APD/explicit application descriptor; on an IPD
  it must be a valid ODBC SQL type the driver recognizes. Any other value is
  `HY021`. The recognized set is the driver's `SQL_C_*`/`SQL_*` tables,
  including known-but-deferred C targets; the check tests type validity, not
  conversion support. The ODBC 2.x numeric identifiers
  `SQL_C_LONG`/`SQL_C_SHORT`/`SQL_C_TINYINT` (4/5/-6) are accepted on an ARD and
  stored as the application wrote them; output conversion normalizes them to
  `SQL_C_SLONG`/`SQL_C_SSHORT`/`SQL_C_STINYINT`.
- **Length.** The reference's consistency list has no separate length bullet;
  it requires "the values applicable to that `SQL_DESC_TYPE` field" to be
  "valid and consistent". The host reads that as a declared
  `SQL_DESC_OCTET_LENGTH` (from an explicit write or the binding-derived
  value) that must be non-negative and, for a type with a fixed byte size (the
  integer family, FLOAT, DOUBLE, BIT, the date/time/timestamp C structs, and
  fixed-size SQL types such as SQL_INTEGER), must equal that size.
  `SQL_C_CHAR`, `SQL_C_WCHAR`, `SQL_C_BINARY`, and variable-length SQL types
  accept any non-negative length, and a fixed-size ARD/APD binding derives the
  length from the C type because its `BufferLength` is ignored. When
  `OCTET_LENGTH` is unset, no length comparison is made. SQLSRV32 accepts the
  mismatch, so this part is a host interpretation pinned by the host-only
  oracle (conflict 9).
- **Check order.** The type-validity rule and the octet-length rule run first,
  in that order. The new bullets then run in the reference's listed order:
  (1) datetime/interval code, (2) numeric precision/scale, (3) seconds
  precision, (4) interval leading precision (not enforceable, below). Every
  failure is `HY021`; the first failing rule decides the outcome, and the
  record is undefined afterwards.
- **Consistency bullet (1): datetime/interval code.** Applies when the
  effective `SQL_DESC_TYPE` reads as `SQL_DATETIME` (9) or `SQL_INTERVAL`
  (10) - a stored/effective type of 9 or 10, or a concise datetime/interval
  type (91, 92, 93, 101-113) whose verbose type is 9 or 10. The declared code
  is the record's `SQL_DESC_DATETIME_INTERVAL_CODE` override; for
  `SQLSetDescRec`, the incoming `SubType` is the declared value when `Type` is
  9 or 10; otherwise the code the host already derives from the effective
  concise type (91/92/93 -> 1/2/3; 101-113 -> 1..13). A stored type of 9 or 10
  with no source derives 0, so the code is never absent and is never skipped.
  `SQL_DATETIME` accepts only `SQL_CODE_DATE` (1), `SQL_CODE_TIME` (2), and
  `SQL_CODE_TIMESTAMP` (3). `SQL_INTERVAL` accepts only `SQL_CODE_YEAR` (1)
  through `SQL_CODE_YEAR_TO_MONTH` (13). Any other code, including 0, is
  `HY021`. The reference does not require the code to match the concise
  datetime type; only membership is checked.
- **Consistency bullet (2): numeric precision and scale.** Applies when the
  declared type (the effective concise type on the record path, the incoming
  `Type` for `SQLSetDescRec`) is an exact or approximate numeric type. The
  declared precision is the record's `SQL_DESC_PRECISION` override, else the
  binding's effective precision: for an APD binding, `ColumnSize`; for an IPD
  binding, the mapped IPD field (`ColumnSize` for
  `SQL_DECIMAL`/`SQL_NUMERIC`/`SQL_FLOAT`/`SQL_REAL`/`SQL_DOUBLE`,
  `DecimalDigits` for `SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP`/`SQL_TIME`/
  `SQL_TIMESTAMP` and the seconds-bearing interval types, 0 otherwise); else
  absent. For `SQLSetDescRec`, the incoming `Precision` is the declared value.
  The declared scale is the record's `SQL_DESC_SCALE` override, else the
  binding's effective scale: for an APD binding, `DecimalDigits`; for an IPD
  binding, `DecimalDigits` for `SQL_NUMERIC`/`SQL_DECIMAL` and 0 otherwise;
  else absent. For `SQLSetDescRec`, the incoming `Scale` is the declared
  value. A declared precision of 0 is the C API's unset/default
  value (the host's records and bindings use it when the application names no
  precision), so it is accepted for every numeric type and makes no range
  comparison; a negative precision is `HY021`. An absent value is skipped,
  exactly as the length rule skips an unset `OCTET_LENGTH`.
  Recognized numeric types and ranges (precision; scale):
  - `SQL_NUMERIC` (2), `SQL_DECIMAL` (3), `SQL_C_NUMERIC` (2): 1..=38;
    0..=38 and scale <= precision.
  - `SQL_TINYINT` (-6), `SQL_C_STINYINT` (-26), `SQL_C_UTINYINT` (-28):
    1..=3; 0.
  - `SQL_SMALLINT` (5), `SQL_C_SSHORT` (-15), `SQL_C_USHORT` (-17): 1..=5; 0.
  - `SQL_INTEGER` (4), `SQL_C_SLONG` (-16), `SQL_C_ULONG` (-18): 1..=10; 0.
  - `SQL_BIGINT` (-5), `SQL_C_SBIGINT` (-25): 1..=19; 0.
  - `SQL_C_UBIGINT` (-27): 1..=20; 0.
  - `SQL_REAL` (7), `SQL_C_FLOAT` (7): 1..=24 (binary precision); the scale
    is undefined and not checked.
  - `SQL_FLOAT` (6): 1..=53 (the reference lets the driver choose 24 or 53);
    the scale is undefined and not checked.
  - `SQL_DOUBLE` (8), `SQL_C_DOUBLE` (8): 1..=53 (binary precision); the
    scale is undefined and not checked.
  - `SQL_BIT` (-7) and `SQL_C_BIT` (-7) are not numeric for this rule:
    `SQL_DESC_PRECISION`/`SQL_DESC_SCALE` are undefined for a single bit, so
    neither field is checked.
  A positive precision above the type's maximum, a negative precision, a
  decimal/numeric scale below 0 or above 38, a decimal/numeric scale above a
  positive precision, and a nonzero scale on an exact integer type are
  `HY021`. The bounds are grounded in the reference and the driver's declared
  catalog: 38 is the `SQLGetTypeInfo` DECIMAL column size and maximum scale
  (the reference marks the decimal maximum driver-defined); 19/20 are the
  reference's signed/unsigned `SQL_BIGINT` precision; 24/53 are the
  `SQL_REAL`/`SQL_DOUBLE` binary precisions and the `SQL_FLOAT` 24-or-53
  choice; 3/5/10 are the `SQL_TINYINT`/`SQL_SMALLINT`/`SQL_INTEGER` digit
  counts; 0 is the raw unset precision. No wider decimal or bigint value is
  accepted.
- **Consistency bullet (3): seconds precision.** Applies when the effective
  concise type is a time or timestamp type, or an interval type with a
  seconds component: `SQL_TYPE_TIME`/`SQL_C_TYPE_TIME` (92),
  `SQL_TYPE_TIMESTAMP`/`SQL_C_TYPE_TIMESTAMP` (93), the ODBC 2.x concise
  `SQL_TIME`/`SQL_TIMESTAMP` (10/11), `SQL_INTERVAL_SECOND` (106),
  `SQL_INTERVAL_DAY_TO_SECOND` (110), `SQL_INTERVAL_HOUR_TO_SECOND` (112), and
  `SQL_INTERVAL_MINUTE_TO_SECOND` (113). The declared value is the
  same effective `SQL_DESC_PRECISION` source as bullet (2) (the mapped IPD
  precision for an IPD binding, `ColumnSize` for an APD binding, the incoming
  `Precision` for `SQLSetDescRec`); an absent value is skipped. The valid
  seconds precision is 0..=9; any value outside it is `HY021`. The reference
  gives a default of 6 but no explicit maximum, and the C
  `TIMESTAMP_STRUCT.fraction` / `SQL_INTERVAL_STRUCT.fraction` member is a
  32-bit unsigned integer, so nine fractional digits is the narrowest
  reference-grounded bound; a wider value is rejected rather than accepted.
  Interval types without a `SECOND` field (YEAR through MINUTE,
  `DAY_TO_HOUR`, `DAY_TO_MINUTE`, `HOUR_TO_MINUTE`) have no seconds precision
  and are not checked.
- **Consistency bullet (4): interval leading precision - not enforceable.**
  The reference verifies `SQL_DESC_DATETIME_INTERVAL_PRECISION` when the
  concise type is an interval. In this host that field's identifier is 26,
  which is classified as the `SQL_DESC_ROWS_PROCESSED_PTR` header (conflict
  18): no record stores a leading precision, and `SQLSetDescRec` has no
  leading-precision argument. The bullet therefore has no effective value and
  can never fire. This slice does not add the field, change identifier 26, or
  widen any check to compensate; the residual is narrowed to this
  unenforceable bullet in `docs/archive/deferred.md`.
- **Null pointer.** A null `DATA_PTR` is still a write and runs the check
  ("whenever an application passes in a value"); a fresh record
  (`SQL_C_DEFAULT`, no declared length) passes. The ARD unbind and the
  "other fields are not affected" behavior are unchanged by the check.
- **IPD.** A passing IPD write is `SQL_SUCCESS` and stores nothing; a later
  `SQLGetDescField(SQL_DESC_DATA_PTR)` does not return the value (the captured
  SQLSRV32 answer is `HY091`, matching the reference's "cannot be retrieved").
- **IRD.** No consistency check: `SQL_DESC_DATA_PTR` is a record field the IRD
  rejects, so the write is `HY016`, never `HY021`.
- **Failure.** On `HY021` the record contents are undefined (page note); no
  scenario or host test reads the record after a failed write.
- **Wide.** `SQLSetDescFieldW` pointer writes reach the same set path, so the
  check applies there with identical rules. No character-field behavior of the
  landed `SQLSetDescFieldW` changes.

### Executable oracle: shared-helper unit tests

No new capture: SQLSRV32 accepts an inconsistent record, so the
reference-derived bullets have a host-only oracle. The coder adds one valid
and one invalid case per enforceable bullet to `sdk/src/odbc/descriptor.rs`.
Each case uses an explicitly allocated application descriptor so the
type-validity and octet-length rules pass; each expected failure is
`DescriptorSetError::InconsistentData` (`HY021`). The calls pass `Some(1)` for
the data pointer, `Some(2)` for the octet-length pointer, and `Some(3)` for
the indicator pointer.

| Case | `set_desc_rec` arguments | Expected |
| --- | --- | --- |
| bullet-1 valid | `1, SQL_DATETIME, SQL_CODE_TIMESTAMP, 16, 0, 0` | `Ok(())` |
| bullet-1 invalid | `1, SQL_DATETIME, 4, 16, 0, 0` | `Err(InconsistentData)` |
| bullet-2 valid | `1, SQL_C_NUMERIC, 0, 16, 10, 2` | `Ok(())` |
| bullet-2 invalid | `1, SQL_C_NUMERIC, 0, 16, 10, 11` | `Err(InconsistentData)` |
| bullet-3 valid | `1, SQL_C_TYPE_TIMESTAMP, 0, 16, 3, 0` | `Ok(())` |
| bullet-3 invalid | `1, SQL_C_TYPE_TIMESTAMP, 0, 16, 10, 0` | `Err(InconsistentData)` |
| bullet-4 | no case | never fires |

The existing helper tests stay green unchanged, because none of them
establishes a value the new bullets reject:
`set_desc_rec_writes_the_record_fields_and_grows_the_count` (C_CHAR, not
numeric), `set_desc_rec_stores_numeric_precision_and_scale` (numeric 10/2),
`set_desc_rec_null_data_ptr_unbinds_and_drops_the_count` (C_CHAR),
`set_desc_rec_accepts_a_consistent_fixed_length_record` (C_SLONG with the
accepted unset precision 0 and scale 0),
`set_desc_rec_rejects_inconsistent_type_and_length` (type/length errors run
first), `set_desc_rec_accepts_verbose_datetime_and_interval_type_codes`
(9/3 and 10/1), `set_desc_rec_stores_and_derives_datetime_and_interval_subtypes`,
`set_desc_rec_ignores_subtype_for_a_non_datetime_type`,
`set_desc_rec_checks_ipd_records_and_does_not_store_data_ptr` (SQL_INTEGER,
unset precision, scale 0), and the `data_ptr_check_*` / `copying_*` helper
tests (no precision or scale is established on their records, so bullets (2)
and (3) are skipped).

## Host rule: writable record fields (field-set extension)

Scope: the reference's remaining R/W record fields. `SQL_DESC_PRECISION`,
`SQL_DESC_SCALE`, `SQL_DESC_NUM_PREC_RADIX`, `SQL_DESC_LENGTH`, and
`SQL_DESC_DATETIME_INTERVAL_CODE` are R/W on ARD, APD, and IPD records (the
table's ARD/APD/IPD entries); `SQL_DESC_PARAMETER_TYPE` and
`SQL_DESC_UNNAMED` are IPD-only R/W. Every one is read-only on the IRD. These
join the already-writable `SQL_DESC_CONCISE_TYPE`/`TYPE`, `SQL_DESC_OCTET_LENGTH`,
the data/indicator/octet-length pointers, IPD `SQL_DESC_NAME`, and the header
fields; the existing rules are unchanged. `SQL_DESC_DATETIME_INTERVAL_PRECISION`
is deferred because its identifier collides with the
`SQL_DESC_ROWS_PROCESSED_PTR` header (conflict 18).

**Phase 10 extension.** An ARD record whose `SQL_DESC_DATA_PTR` is written
directly (through `SQLSetDescField` or `SQLSetDescRec`) is an application
binding: `SQLFetch` synthesizes a fetch binding from the record's effective
concise type and data/indicator/octet-length pointers, even when `SQLBindCol`
never ran on that column. The per-record `SQL_DESC_INDICATOR_PTR` and
`SQL_DESC_OCTET_LENGTH_PTR` overrides are honored independently, so a separate
indicator cell reports only `SQL_NULL_DATA` and the octet-length cell reports
the converted length (or `SQL_NULL_DATA` for a NULL). Record 0 keeps the
ADR 0010 decision-12 single-cell bookmark binding.

- **Integer convention.** Each is an integer field: its value travels in
  `ValuePtr` itself (cast to `SQLPOINTER`) and `BufferLength` is ignored, as
  for the existing integer record fields. The host stores it in the record;
  `SQLGetDescField` returns it at the field's documented width
  (`SQLSMALLINT` for PRECISION/SCALE/DATETIME_INTERVAL_CODE/PARAMETER_TYPE/
  UNNAMED, `SQLINTEGER` for NUM_PREC_RADIX, `SQLULEN` for LENGTH).
- **Descriptor-kind applicability.** On an explicitly allocated application
  descriptor (`kind == None`), on the implicit ARD, on the implicit APD, and on
  the IPD the five numeric fields are accepted and read back. On the IRD every
  one is `SQL_ERROR`/`HY016`, the page's IRD rule (any field other than
  `SQL_DESC_ARRAY_STATUS_PTR`/`SQL_DESC_ROWS_PROCESSED_PTR`).
  `SQL_DESC_PARAMETER_TYPE` on an ARD or APD and `SQL_DESC_UNNAMED` on an ARD
  or APD (the table's "Unused") are `SQL_ERROR`/`HY091`.
- **`SQL_DESC_UNNAMED` value rule.** Setting the IPD field to `SQL_NAMED` is
  `SQL_ERROR`/`HY092` (the SQLSTATE table row). The `SQL_DESC_UNNAMED`
  paragraph instead names `HY091` for the same call; the spec records that
  internal inconsistency below and follows the SQLSTATE table. `SQL_UNNAMED` is
  accepted.
- **`SQL_DESC_PARAMETER_TYPE` value rule.** An invalid value is
  `SQL_ERROR`/`HY105`, which the reference marks "(DM)". The capture's
  diagnostic comes from the Driver Manager and the scenario is `portability:
  dm`; the host contract does not claim `HY105` and this slice adds no
  `PARAMETER_TYPE` value validation.
- **`SQL_DESC_NUM_PREC_RADIX` conflict.** The reference table marks the field
  ARD/APD/IPD R/W, but SQLSRV32 rejects every write with `SQL_ERROR`/`HY091`.
  The host follows the reference and accepts the field; the capture is the
  documented deviation. The two scenarios replay green now only because the
  host also rejects the not-yet-implemented field; the implementation commit
  moves them to `PENDING_REPLAY` (conflict 13).
- **`SQL_DESC_DATETIME_INTERVAL_CODE` re-derives the concise type for a
  datetime/interval record.** The reference's TYPE/CONCISE_TYPE/
  DATETIME_INTERVAL_CODE interdependence rule says each time one of the three
  fields is set the others must also be set. A `SQL_DESC_DATETIME_INTERVAL_CODE`
  write therefore re-derives `SQL_DESC_CONCISE_TYPE` from the subcode for any
  record whose effective type is a datetime or interval type: a concise
  datetime type (ODBC 3.x `SQL_TYPE_DATE`/`SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP`
  91/92/93 or ODBC 2.x `SQL_DATE`/`SQL_TIME`/`SQL_TIMESTAMP` 9/10/11), an
  interval type (`SQL_INTERVAL_YEAR`..`SQL_INTERVAL_MINUTE_TO_SECOND`
  101-113), or a binding-derived datetime/interval type (`SQLBindCol`/
  `SQLBindParameter` on the ARD, APD, or IPD). The family is selected from the
  effective type: the datetime family derives the concise datetime type from
  the subcode and `SQL_DESC_TYPE` reads `SQL_DATETIME` (9); the interval family
  derives the concise interval type from the subcode and `SQL_DESC_TYPE` reads
  `SQL_INTERVAL` (10). The derived concise type is the ODBC 3.x datetime type
  (91/92/93) for the datetime family and the interval type (101-113) for the
  interval family, matching the existing verbose path. A record whose effective
  type is non-datetime (for example `SQL_C_CHAR`) or unset keeps the existing
  override-only behavior: the code override is stored and the concise type is
  unchanged. The existing verbose `SQL_DESC_TYPE` (`SQL_DATETIME`/`SQL_INTERVAL`)
  path is unchanged: it still derives the concise type from the subcode and a
  later subcode write updates it. A `SQL_DESC_TYPE` write of a concise datetime
  or interval type is still `SQL_ERROR`/`HY021` (the host rule below). No
  scenario asserts a propagation change; the executable oracle is the host-only
  tests below.
- **Record unbinding is out of scope except clear-on-type-change.** The page's
  broader Comments rule that setting any field other than `SQL_DESC_COUNT` or
  the deferred pointers makes the record unbound is not implemented or asserted
  by these scenarios. The narrower "Sequence of Setting Descriptor Fields" step
  3 rule — a successful type/type-attribute write after `SQL_DESC_DATA_PTR`
  clears `SQL_DESC_DATA_PTR` and unbinds the record — is implemented and pinned
  by the host-only tests in the "Host rule: clear-on-type-change" section. No
  scenario reads the binding pointers or `SQL_DESC_COUNT` after a non-deferred
  write. A capture that showed unbinding on a non-trigger field would be
  reported, not required.
- **Failure leaves the record undefined.** A rejected write (the NUM_PREC_RADIX
  probes, the UNNAMED/PARAMETER_TYPE/IRD probes) is asserted only by its
  return and SQLSTATE; no scenario reads the record after a failed write.
- **Wide entrypoint.** `SQLSetDescFieldW` pointer and integer writes reach the
  same set path, so the field extension applies there too. Its character rules
  are unchanged; no new wide scenario is added.

## Host rule: `SQL_DESC_TYPE` concise datetime/interval rejection (`HY021`)

The reference's `SQL_DESC_TYPE` paragraph (verbatim in the digest) says:
"Trying to set SQL_DESC_TYPE to one of the concise datetime or interval types
will return SQLSTATE HY021 (Inconsistent descriptor information)." The host
enforces that rule on the `SQL_DESC_TYPE` write itself.

- **Rejected set.** A `SQL_DESC_TYPE` write whose value is a concise datetime
  or interval type is `SQL_ERROR`/`HY021`
  (`DescriptorSetError::InconsistentData`): `SQL_TIMESTAMP` (11, the ODBC 2.x
  concise timestamp), `SQL_TYPE_DATE` (91), `SQL_TYPE_TIME` (92),
  `SQL_TYPE_TIMESTAMP` (93), and the thirteen interval types
  `SQL_INTERVAL_YEAR` through `SQL_INTERVAL_MINUTE_TO_SECOND` (101..=113). The
  C identifiers `SQL_C_TYPE_DATE`/`SQL_C_TYPE_TIME`/`SQL_C_TYPE_TIMESTAMP`
  share the 91/92/93 values and are rejected the same way.
- **Verbose exception.** `SQL_DATETIME` (9) and `SQL_INTERVAL` (10) remain
  accepted in the `SQL_DESC_TYPE` argument position. The value 10 is verbose
  `SQL_INTERVAL` here, not concise `SQL_TIME`; the verbose family keeps its
  existing concise-type derivation from `SQL_DESC_DATETIME_INTERVAL_CODE`
  (subcode 0 on the bookmark record). `SQL_DESC_CONCISE_TYPE` is unchanged: it
  still accepts the concise datetime and interval types (including 10 as
  concise `SQL_TIME`).
- **Non-datetime concise types.** Every other concise type (for example
  `SQL_C_SLONG`, `SQL_INTEGER`, `SQL_C_CHAR`, `SQL_C_BINARY`) remains accepted
  and stored as before.
- **Descriptor-kind applicability.** The rule lives in the shared record set
  path, so it is field-wide: the ordinary record path (`set_record_numeric`)
  rejects the concise datetime/interval value on an ARD, APD, IPD, and an
  explicitly allocated application descriptor; the bookmark record 0 path
  (`set_bookmark_field`) rejects it on an ARD and an explicitly allocated
  application descriptor. On the IRD the write is still `SQL_ERROR`/`HY016`
  (the IRD rule outranks the value rule); on an APD or IPD record 0 it is
  still `SQL_ERROR`/`07009` (the record-index rule outranks the value rule).
  A negative `RecNumber` is still `07009`.
- **Error precedence.** `HY016` for an IRD write and `07009` for a negative
  record or an APD/IPD record 0 are checked before the value rule; the `HY021`
  value rule applies only when the write reaches the record's `SQL_DESC_TYPE`
  arm. A failed write leaves the record undefined (page note); no test reads
  the record after the failure.
- **Wide entrypoint.** `SQLSetDescFieldW` shares the set path, so the same
  rejection applies there; no new wide scenario is added.
- **`SQLSetDescRec` is out of scope.** This fix changes only the
  `SQLSetDescField`/`SQLSetDescFieldW` `SQL_DESC_TYPE` write. `SQLSetDescRec`
  keeps its existing behavior (it accepts the verbose `SQL_DATETIME`/
  `SQL_INTERVAL` `Type` and derives the concise type from `SubType`; its
  consistency check is unchanged).
- **No capture.** No scenario sets `SQL_DESC_TYPE` (the existing scenarios
  only read it), so this rule adds no `ScenarioDefinition`, no
  `REQUIRED_SCENARIOS` entry, no `replay`/`portability` value, and no
  `test-data/expected/*` or baseline change. The reference decides the
  behavior; the executable oracles are the unit test
  `descriptor.rs::set_field_type_rejects_concise_datetime_and_interval_types`
  and the folded ABI assertions in
  `sdk/abi-tests/tests/statement_descriptor.rs::set_desc_rec_through_the_dll`
  (the existing `SQLSetDescField` section).

## Host rule: `SQL_DESC_ARRAY_SIZE` host cap (`HY092`)

`SQL_DESC_ARRAY_SIZE` is a R/W header field on an application descriptor (the
reference header table marks it ARD: R/W, APD: R/W). The host caps it at
`MAX_ROW_ARRAY_SIZE = 65535`, the same constant the
`SQL_ATTR_ROW_ARRAY_SIZE`/`SQL_ROWSET_SIZE` statement-attribute path uses (see
`docs/test-specs/phase-5/sql-array-binding.md`), which bounds the per-fetch
`SQLUSMALLINT` row-status array to 128 KiB.

- A value in `1..=65535` succeeds and stores in the header; `SQLGetDescField`
  reads it back.
- A value above `65535` (for example `65536`) is `SQL_ERROR`/`HY092` and leaves
  the previously stored value unchanged. The reference fixes no numeric maximum;
  this function's SQLSTATE table does not list HY024, and its HY092 row — "The
  value in *\*ValuePtr* was not valid for the *FieldIdentifier* argument" — is
  the table's error for a rejected field value. The statement-attribute path
  (`SQLSetStmtAttr`) reports `HY024` instead because that page's table lists
  that row and requires the driver to verify the value; each function's own
  table governs its call (see the digest).
- The value is an integer field: it travels in `ValuePtr` itself and
  `BufferLength` is ignored, as for the other integer header/record fields.
- No capture applies: this is host-only and reference-derived. It adds no
  `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `test-data/expected/*` or baseline change. The executable oracle is the unit
  test `descriptor.rs::array_size_rejects_values_above_the_host_cap` (the coder
  adds it); through the statement-attribute path the ABI test
  `set_stmt_attr_row_array_size_through_the_dll` in the array-binding spec covers
  the same constant.

## Host rule: clear-on-type-change

The reference's "Sequence of Setting Descriptor Fields" step 3 (verbatim in the
digest) says: "If the application changes the data type or attributes after
setting the SQL_DESC_DATA_PTR field, the driver sets SQL_DESC_DATA_PTR to a
null pointer, unbinding the record." The host enforces that rule on the
`SQLSetDescField`/`SQLSetDescFieldW` record set path. It closes the deferred
item `DEF-2026-12-08-sqlsetdescfield-data-ptr-consistency-che` (the open.md
title is stale; the SQLCopyDesc reuse resolved 2026-12-11); the architect
closes the entry in the implementation commit.

- **Trigger set.** The writable type and type-attribute record fields in this
  host: `SQL_DESC_TYPE`, `SQL_DESC_CONCISE_TYPE`,
  `SQL_DESC_DATETIME_INTERVAL_CODE`, `SQL_DESC_OCTET_LENGTH`,
  `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, `SQL_DESC_LENGTH`, and
  `SQL_DESC_NUM_PREC_RADIX`. A successful write of any one of these to a record
  whose effective `SQL_DESC_DATA_PTR` is non-null clears the effective
  `SQL_DESC_DATA_PTR` to null (0) and unbinds the record.
- **Effect.** The clear is equivalent to a null `SQL_DESC_DATA_PTR` write after
  the type/attribute write. Other fields are not affected (the reference's
  `SQL_DESC_DATA_PTR` paragraph: "Other fields are not affected if the
  SQL_DESC_DATA_PTR field is set to a null pointer"). On an ARD record with no
  indicator or octet-length pointers, the record becomes fully unbound; an ARD
  record with an indicator or octet-length pointer becomes the host's existing
  indicator-only binding (the data pointer is null, the length/indicator cells
  remain). On an APD record the effective `SQL_DESC_DATA_PTR` becomes null (the
  binding's value pointer is cleared from the effective record; the record is
  not usable until rebound). On an explicitly allocated application descriptor
  the effective `SQL_DESC_DATA_PTR` (explicit override or binding) becomes
  null. The bookmark record 0 is unbound (`SQL_DESC_DATA_PTR` reads 0). A
  trigger write when `SQL_DESC_DATA_PTR` is already null is a no-op for
  `SQL_DESC_DATA_PTR`.
- **Descriptor-kind applicability.** The rule lives in the shared record set
  path, so it applies to every writable record of an ARD, APD, IPD, or
  explicitly allocated application descriptor (`kind == None`), including
  bookmark record 0 of an ARD or explicitly allocated descriptor. On an IRD the
  write is still `SQL_ERROR`/`HY016` (the IRD rule outranks the rule); on an APD
  or IPD record 0 it is still `SQL_ERROR`/`07009`; a negative `RecNumber` is
  still `07009`.
- **Bookmark record 0.** On record 0 of an ARD or explicitly allocated
  descriptor, the writable numeric fields (`SQL_DESC_TYPE`,
  `SQL_DESC_CONCISE_TYPE`, `SQL_DESC_OCTET_LENGTH`, `SQL_DESC_PRECISION`,
  `SQL_DESC_SCALE`) are all trigger fields, so any successful numeric write
  clears the bookmark data pointer (`SQL_DESC_DATA_PTR` reads 0) and unbinds the
  record. The bookmark indicator and octet-length pointers are not affected.
  `SQL_DESC_COUNT` is never changed by a record-0 write.
- **IPD no-op.** On an IPD, `SQL_DESC_DATA_PTR` is never stored (the forced
  consistency check stores nothing), so the rule has no observable effect: the
  trigger write succeeds and a later `SQL_DESC_DATA_PTR` read stays
  `SQL_ERROR`/`HY091`.
- **Non-trigger fields.** `SQL_DESC_DATA_PTR`, `SQL_DESC_INDICATOR_PTR`,
  `SQL_DESC_OCTET_LENGTH_PTR`, `SQL_DESC_PARAMETER_TYPE`, `SQL_DESC_UNNAMED`,
  and `SQL_DESC_NAME` are not triggers: writing them does not clear
  `SQL_DESC_DATA_PTR`. Header fields are not record fields and do not trigger
  the rule. The broader Comments rule ("any field other than `SQL_DESC_COUNT`
  or the deferred pointers unbinds") stays out of scope (conflict 17).
- **Failed trigger write.** A failed trigger write (for example a
  `SQL_DESC_TYPE` concise datetime/interval value `HY021`, an IRD write
  `HY016`, a record-index error `07009`, or an invalid field `HY091`) leaves
  the record undefined (page note); no clear is asserted after a failure.
- **Wide entrypoint.** `SQLSetDescFieldW` shares the set path, so the rule
  applies there too. Its character-field behavior is unchanged.
- **Out of scope.** `SQLSetDescRec` sets the type and `SQL_DESC_DATA_PTR` in one
  call, and `SQLCopyDesc` copies the record as a whole; neither is changed by
  this rule. The broader Comments unbinding rule is out of scope (conflict 17).

## Host-only ABI/unit cases: datetime/interval code re-derivation

The `SQL_DESC_DATETIME_INTERVAL_CODE` re-derivation rule above is host-defined,
reference-derived, replay none, and no capture: it adds no `ScenarioDefinition`,
no `REQUIRED_SCENARIOS` entry, no `replay`/`portability` value, and no
`PENDING_REPLAY` entry, and no baseline is re-captured. The executable oracles
are:

- `sdk/src/odbc/descriptor/mod.rs` unit test
  `datetime_interval_code_write_rederives_concise_type_for_datetime_and_interval_records`
  - explicit concise `SQL_TYPE_DATE` and `SQL_INTERVAL_YEAR` records, a 2.x
  concise `SQL_DATE` record, binding-derived ARD, APD, and IPD datetime
  records, a binding-derived ARD interval record, a non-datetime `SQL_C_CHAR`
  record, an unset record, and the verbose `SQL_DESC_TYPE` datetime and
  interval paths.
- `sdk/abi-tests/tests/statement_descriptor.rs` ABI test
  `datetime_descriptor_fields_through_the_dll` (extended)
  - the same cases through the real DLL: explicit concise date and interval
    records, `SQLBindCol`/`SQLBindParameter` binding-derived datetime records
    on the ARD, APD, and IPD, a binding-derived ARD interval record, a
    non-datetime record, and the verbose `SQL_DESC_TYPE` datetime and interval
    paths.

## Scenarios
- `set_desc_field_explicit_header_round_trip` - header COUNT, ARRAY_SIZE, BIND_TYPE, ARRAY_STATUS_PTR, and BIND_OFFSET_PTR written on an explicit descriptor read back, and the pointer headers reset to null.
- `set_desc_field_explicit_record_round_trip` - record 1 CONCISE_TYPE and OCTET_LENGTH plus the DATA/INDICATOR/OCTET_LENGTH pointers written on an explicit descriptor read back; CONCISE_TYPE also sets TYPE.
- `set_desc_field_explicit_count_growth` - writing record 3 grows SQL_DESC_COUNT to 3.
- `set_desc_field_negative_rec_number` - RecNumber -1 on an explicit-descriptor record field is SQL_ERROR/07009.
- `set_desc_field_ipd_bookmark_rec_number` - record 0 on the IPD (bookmark record) is SQL_ERROR/07009.
- `set_desc_field_unknown_field_identifier` - FieldIdentifier 9999 on a populated record is SQL_ERROR/HY091.
- `set_desc_field_read_only_alloc_type` - SQL_DESC_ALLOC_TYPE is read-only: SQL_ERROR/HY091.
- `set_desc_field_ird_read_only` - setting CONCISE_TYPE on the IRD is SQL_ERROR/HY016.
- `set_desc_field_ipd_name_character` - setting the IPD character field SQL_DESC_NAME is SQL_ERROR/HY092 in the capture; the host follows the reference (IPD R/W), so this is an explicit PENDING_REPLAY entry (conflict 1).
- `set_desc_field_numeric_ignores_buffer_length` - an APD integer field written with BufferLength -1 succeeds and reads back as SQL_C_SLONG (-16).
- `set_desc_field_ard_pointers_after_bind_col` - the implicit ARD record populated by SQLBindCol accepts new DATA/INDICATOR/OCTET_LENGTH pointers and reads them back.
- `set_desc_field_apd_octet_length_after_bind_param` - the implicit APD record populated by SQLBindParameter accepts OCTET_LENGTH 8 and reads it back.
- `set_desc_field_rows_processed_ptr_ird` - writing ROWS_PROCESSED_PTR on the IRD is SQL_ERROR/HY016 in the capture; the host follows the reference (IRD R/W), so this is an explicit PENDING_REPLAY entry (conflict 2).
- `set_desc_field_rows_processed_ptr_ipd` - writing ROWS_PROCESSED_PTR on the IPD at record 1 succeeds and reads back; the reference's RecNumber-ignored-for-header-fields rule is covered by a host unit test, and this scenario stays green (conflict 3).
- `set_desc_field_array_status_ptr_implicit` - ARRAY_STATUS_PTR on the IRD and IPD is writable and reads back.
- `set_desc_field_header_ignores_rec_number` - COUNT written with RecNumber 7 applies to the header.
- `set_desc_field_negative_character_buffer_length` - BufferLength -1 on the IPD character field is SQL_ERROR/HY090 (see conflict 4).
- `set_desc_field_invalid_handle` - a null descriptor handle is SQL_INVALID_HANDLE (Driver Manager; reference-only).
- `set_desc_field_wrong_handle_type` - a statement handle passed as SQLHDESC is SQL_INVALID_HANDLE (Driver Manager; reference-only).
- `set_desc_field_data_ptr_inconsistent_length` - an explicit application record with `SQL_C_SLONG` and `OCTET_LENGTH` 2 accepts the `DATA_PTR` write in the capture; the reference runs the check and returns HY021 (conflict 9).
- `set_desc_field_ipd_data_ptr_inconsistent` - an IPD record with `SQL_INTEGER` and `OCTET_LENGTH` 2 accepts the `DATA_PTR` forced check in the capture; the reference returns HY021 (conflict 9).
- `set_desc_field_ipd_data_ptr_not_stored` - a consistent IPD record accepts the `DATA_PTR` write and the following read does not return it (HY091), so the pointer was not stored.
- `set_desc_field_ird_data_ptr_no_check` - an IRD `DATA_PTR` write is HY016, proving the consistency check is not applied to the IRD (conflict 11).
- `set_desc_field_explicit_numeric_fields_round_trip` - PRECISION, SCALE, LENGTH, and DATETIME_INTERVAL_CODE written and read back one at a time on an explicit descriptor record.
- `set_desc_field_ard_numeric_fields_round_trip` - the same four fields on the implicit ARD record populated by `SQLBindCol`.
- `set_desc_field_apd_numeric_fields_round_trip` - the same four fields on the implicit APD record populated by `SQLBindParameter`.
- `set_desc_field_ipd_numeric_fields_round_trip` - the same four fields plus the IPD-only `SQL_DESC_PARAMETER_TYPE` and `SQL_DESC_UNNAMED` on the implicit IPD record.
- `set_desc_field_num_prec_radix_application_descriptors` - `SQL_DESC_NUM_PREC_RADIX` on the ARD and APD records; the reference marks it R/W but SQLSRV32 returns HY091 (conflict 13).
- `set_desc_field_num_prec_radix_ipd` - `SQL_DESC_NUM_PREC_RADIX` on the IPD record; same capture/reference conflict, write only because a failed write leaves the record undefined.
- `set_desc_field_ipd_unnamed_named_rejected` - setting the IPD `SQL_DESC_UNNAMED` to `SQL_NAMED` is HY092 (conflict 14 records the page's HY091/HY092 wording conflict).
- `set_desc_field_ipd_parameter_type_invalid` - an invalid IPD `SQL_DESC_PARAMETER_TYPE` is HY105 with a Driver Manager diagnostic (reference-marked (DM); never replayed).
- `set_desc_field_ird_numeric_field_read_only` - a new writable record field (PRECISION) is read-only on the IRD: HY016.
- `set_desc_field_application_descriptor_implementation_fields_rejected` - `SQL_DESC_UNNAMED` on the ARD and `SQL_DESC_PARAMETER_TYPE` on the APD are HY091 (the table's "Unused").
- `set_desc_field_array_size_above_cap` - **host-only, no capture:** a `SQL_DESC_ARRAY_SIZE` header write above the host cap `65535` on an application descriptor is `SQL_ERROR`/`HY092` and leaves the previous value unchanged; `1..=65535` store. Planned unit `descriptor.rs::array_size_rejects_values_above_the_host_cap`; no `ScenarioDefinition` and no `REQUIRED_SCENARIOS` change.
- `SQL_DESC_TYPE` concise datetime/interval rejection - **host-only, no capture:** a `SQL_DESC_TYPE` write of 11, 91/92/93, or 101..=113 is `SQL_ERROR`/`HY021` on the ordinary record path and the bookmark record 0 path; verbose 9/10 and non-datetime concise types stay accepted; IRD stays `HY016` and APD/IPD record 0 stays `07009`. Unit `descriptor.rs::set_field_type_rejects_concise_datetime_and_interval_types`; folded ABI assertions in `set_desc_rec_through_the_dll`; no `ScenarioDefinition` and no `REQUIRED_SCENARIOS` change.
- `SQL_DESC_DATETIME_INTERVAL_PRECISION` is not captured; it is deferred (conflict 18).
- `SQL_DESC_DATA_PTR` clear-on-type-change - **host-only, no capture:** a successful write of a type/type-attribute record field (`SQL_DESC_TYPE`, `SQL_DESC_CONCISE_TYPE`, `SQL_DESC_DATETIME_INTERVAL_CODE`, `SQL_DESC_OCTET_LENGTH`, `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, `SQL_DESC_LENGTH`, `SQL_DESC_NUM_PREC_RADIX`) after `SQL_DESC_DATA_PTR` clears the effective `SQL_DESC_DATA_PTR` to null and unbinds the record on every ARD/APD/IPD/explicit record, including bookmark record 0; non-trigger fields do not clear; IPD is a no-op; failed writes leave the record undefined; wide shares the path. Unit `descriptor/mod.rs::set_field_type_change_clears_data_ptr` and `set_field_type_change_clears_bookmark_data_ptr`; ABI `statement_descriptor.rs::set_desc_field_clear_on_type_change_through_the_dll`; no `ScenarioDefinition` and no `REQUIRED_SCENARIOS` change.

## Expected outcomes
`result` is compared exactly by `step_matches`: `{"value": n}`, `{"set": bool}`, `{"text": "...", "stringLength": n}`, `{"handle": "non-null"|"null"}`. A step with `match` `["return"]` asserts only the return code; error steps add `sql_state`; get steps add `result`.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `set_desc_field_explicit_header_round_trip`: SET COUNT 3, ARRAY_SIZE 4, BIND_TYPE 0, ARRAY_STATUS_PTR buffer, BIND_OFFSET_PTR buffer | SQL_SUCCESS | - | return (x5) |
| `set_desc_field_explicit_header_round_trip`: GET COUNT, ARRAY_SIZE, BIND_TYPE | SQL_SUCCESS | - | return, result; 3, 4, 0 |
| `set_desc_field_explicit_header_round_trip`: GET ARRAY_STATUS_PTR, BIND_OFFSET_PTR | SQL_SUCCESS | - | return, result; set true (x2) |
| `set_desc_field_explicit_header_round_trip`: SET ARRAY_STATUS_PTR null, BIND_OFFSET_PTR null; GET both | SQL_SUCCESS | - | return; SET return; GET set false (x2) |
| `set_desc_field_array_size_above_cap` (host-only, no capture): SET ARRAY_SIZE 65535, then 65536, on an application descriptor | SQL_SUCCESS / SQL_ERROR | - / HY092 | 65535 stores and reads back; 65536 leaves 65535 unchanged; planned unit `descriptor.rs::array_size_rejects_values_above_the_host_cap` |
| `SQL_DESC_TYPE` concise datetime/interval rejection (host-only, no capture): SET `SQL_DESC_TYPE` 11, 91/92/93, 101..=113 on a record or bookmark record | SQL_ERROR | HY021 | return, sql_state; verbose 9/10 and non-datetime concise types SQL_SUCCESS; IRD HY016; APD/IPD record 0 07009; unit `descriptor.rs::set_field_type_rejects_concise_datetime_and_interval_types` and folded ABI assertions in `set_desc_rec_through_the_dll` |
| `set_desc_field_explicit_record_round_trip`: SET CONCISE_TYPE 1, OCTET_LENGTH 32, DATA_PTR, INDICATOR_PTR, OCTET_LENGTH_PTR | SQL_SUCCESS | - | return (x5) |
| `set_desc_field_explicit_record_round_trip`: GET CONCISE_TYPE, TYPE, OCTET_LENGTH | SQL_SUCCESS | - | return, result; 1, 1, 32 |
| `set_desc_field_explicit_record_round_trip`: GET DATA_PTR, INDICATOR_PTR, OCTET_LENGTH_PTR | SQL_SUCCESS | - | return, result; set true (x3) |
| `set_desc_field_explicit_count_growth`: SET record 3 CONCISE_TYPE 1; GET COUNT; GET record 3 CONCISE_TYPE | SQL_SUCCESS | - | return; return, result 3; return, result 1 |
| `set_desc_field_negative_rec_number`: SET record -1 CONCISE_TYPE | SQL_ERROR | 07009 | return, sql_state |
| `set_desc_field_ipd_bookmark_rec_number`: SET IPD record 0 CONCISE_TYPE | SQL_ERROR | 07009 | return, sql_state |
| `set_desc_field_unknown_field_identifier`: SET record 1 CONCISE_TYPE; SET record 1 field 9999 | SQL_SUCCESS, SQL_ERROR | -, HY091 | return; return, sql_state |
| `set_desc_field_read_only_alloc_type`: SET header ALLOC_TYPE 1 | SQL_ERROR | HY091 | return, sql_state |
| `set_desc_field_ird_read_only`: SET IRD record 1 CONCISE_TYPE | SQL_ERROR | HY016 | return, sql_state |
| `set_desc_field_ipd_name_character`: SET IPD record 1 NAME "param", BufferLength 6 | SQL_ERROR | HY092 | return, sql_state |
| `set_desc_field_numeric_ignores_buffer_length`: SET APD record 1 CONCISE_TYPE -16, BufferLength -1; GET it | SQL_SUCCESS | - | return (SET, BufferLength -1); return, result -16 |
| `set_desc_field_ard_pointers_after_bind_col`: SET ARD record 1 DATA_PTR, INDICATOR_PTR, OCTET_LENGTH_PTR; GET CONCISE_TYPE; GET the three pointers | SQL_SUCCESS | - | return (x3); return, result 1; return, result set true (x3) |
| `set_desc_field_apd_octet_length_after_bind_param`: SET APD record 1 OCTET_LENGTH 8; GET it | SQL_SUCCESS | - | return; return, result 8 |
| `set_desc_field_rows_processed_ptr_ird`: SET IRD header ROWS_PROCESSED_PTR buffer | SQL_ERROR | HY016 | return, sql_state |
| `set_desc_field_rows_processed_ptr_ipd`: SET IPD RecNumber 1 ROWS_PROCESSED_PTR buffer; GET it | SQL_SUCCESS | - | return; return, result set true |
| `set_desc_field_array_status_ptr_implicit`: SET IRD, IPD ARRAY_STATUS_PTR buffer; GET each | SQL_SUCCESS | - | return; return, result set true (x2) |
| `set_desc_field_header_ignores_rec_number`: SET COUNT 2 with RecNumber 7; GET COUNT | SQL_SUCCESS | - | return; return, result 2 |
| `set_desc_field_negative_character_buffer_length`: SET IPD record 1 NAME "param", BufferLength -1 | SQL_ERROR | HY090 | return, sql_state |
| `set_desc_field_invalid_handle`: SET on a null descriptor handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |
| `set_desc_field_wrong_handle_type`: SET on a statement handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |
| `set_desc_field_data_ptr_inconsistent_length`: SET rec 1 CONCISE_TYPE -16; SET OCTET_LENGTH 2; SET DATA_PTR buffer | SQL_SUCCESS, SQL_SUCCESS, SQL_SUCCESS (capture) | -, -, - | return; return; return, sql_state |
| `set_desc_field_ipd_data_ptr_inconsistent`: SET IPD rec 1 CONCISE_TYPE 4; SET OCTET_LENGTH 2; SET DATA_PTR buffer | SQL_SUCCESS, SQL_SUCCESS, SQL_SUCCESS (capture) | -, -, - | return; return; return, sql_state |
| `set_desc_field_ipd_data_ptr_not_stored`: SET IPD rec 1 CONCISE_TYPE 4; SET OCTET_LENGTH 4; SET DATA_PTR buffer; GET DATA_PTR | SQL_SUCCESS, SQL_SUCCESS, SQL_SUCCESS, SQL_ERROR | -, -, -, HY091 | return; return; return; return, sql_state |
| `set_desc_field_ird_data_ptr_no_check`: SET IRD rec 1 DATA_PTR buffer | SQL_ERROR | HY016 | return, sql_state |
| `set_desc_field_explicit_numeric_fields_round_trip`: explicit rec 1, SET then GET PRECISION 10, SCALE 2, LENGTH 12, DATETIME_INTERVAL_CODE 3 | SQL_SUCCESS x4; reads 10, 2, 12, 3 | - | return; return, result (x4) |
| `set_desc_field_ard_numeric_fields_round_trip`: implicit ARD after BindCol, same four fields | SQL_SUCCESS x4; reads 10, 2, 12, 3 | - | return; return, result (x4) |
| `set_desc_field_apd_numeric_fields_round_trip`: implicit APD after BindParameter, same four fields | SQL_SUCCESS x4; reads 10, 2, 12, 3 | - | return; return, result (x4) |
| `set_desc_field_ipd_numeric_fields_round_trip`: IPD, the four fields plus PARAMETER_TYPE 2 and UNNAMED 1 | SQL_SUCCESS x6; reads 10, 2, 12, 3, 2, 1 | - | return; return, result (x6) |
| `set_desc_field_num_prec_radix_application_descriptors`: SET ARD and APD NUM_PREC_RADIX 10 | SQL_ERROR, SQL_ERROR | HY091, HY091 | return, sql_state (x2) |
| `set_desc_field_num_prec_radix_ipd`: SET IPD NUM_PREC_RADIX 10 | SQL_ERROR | HY091 | return, sql_state |
| `set_desc_field_ipd_unnamed_named_rejected`: SET IPD UNNAMED SQL_NAMED (0) | SQL_ERROR | HY092 | return, sql_state |
| `set_desc_field_ipd_parameter_type_invalid`: SET IPD PARAMETER_TYPE 99 | SQL_ERROR | HY105 | return, sql_state (never replayed: dm) |
| `set_desc_field_ird_numeric_field_read_only`: SET executed statement's IRD rec 1 PRECISION 10 | SQL_ERROR | HY016 | return, sql_state |
| `set_desc_field_application_descriptor_implementation_fields_rejected`: SET ARD UNNAMED 1; SET APD PARAMETER_TYPE 1 | SQL_ERROR, SQL_ERROR | HY091, HY091 | return, sql_state (x2) |

The four record fields round-trip on every writable descriptor kind; the IPD
also stores `PARAMETER_TYPE` and `UNNAMED`, which are IPD-only. `NUM_PREC_RADIX`
is write-only here: the reference marks it R/W on ARD/APD/IPD, but SQLSRV32
rejects the write with `HY091` (conflict 13), so no read follows. `UNNAMED` and
`PARAMETER_TYPE` are rejected on the application descriptors (`HY091`) and
`PRECISION` on the IRD (`HY016`). An invalid `PARAMETER_TYPE` is `HY105`
screened by the Driver Manager (conflict 16). `SQL_DESC_DATETIME_INTERVAL_PRECISION`
is not written (conflict 18). The phase-5 rows follow the page note that a
failed `SQLSetDescField` leaves the record undefined, so no read follows a
failed write.

The two mismatch rows record the capture (`SQL_SUCCESS`); the host rule
returns `SQL_ERROR`/`HY021` (conflict 9), so those scenarios are the documented
deviation and remain `PENDING_REPLAY` after implementation. The IPD
not-stored row's `SET DATA_PTR` is `HY091` on the current host because the IPD
forced check is not implemented yet; it becomes `SQL_SUCCESS` with the check
(conflict 10). The IRD row matches the reference and the host.

Setup (non-asserted) steps: allocate ENV/DBC/STM; connect; SQLAllocHandle(DESC); the owning statement's SQLGetStmtAttr handle reads; SQLExecDirect / SQLBindCol / SQLBindParameter. Setup return codes are skipped by `step_matches`.

## Host-only ABI cases: identifier length (`22001`)

No `ScenarioDefinition` is added for this rule. SQLSRV32 returns
`SQL_ERROR`/`HY092` for every IPD `SQL_DESC_NAME` write, so the over-long case
cannot be captured as host behavior, and the fixture is frozen. These rows are
host-defined (`replay` none, `portability` portable) and do not enter the
captured replay set; the mechanical replay rules apply only to
`ScenarioDefinition`s. They are exercised in
`sdk/abi-tests/tests/statement.rs::set_desc_field_identifier_length_through_the_dll`
(written in the implementation commit).

Setup: mock-sidecar config; allocate ENV/DBC/STM; `SQLDriverConnect` with
`DSN=mock;` (`SQL_NTS`); read the implicit descriptors through `SQLGetStmtAttr`
(`SQL_ATTR_APP_ROW_DESC` 10010, `SQL_ATTR_APP_PARAM_DESC` 10011,
`SQL_ATTR_IMP_ROW_DESC` 10012, `SQL_ATTR_IMP_PARAM_DESC` 10013); allocate one
explicit descriptor where a row names `desc`. A failed call is checked with
`SQLGetDiagRec(SQL_HANDLE_DESC, handle, 1, ...)` and the SQLSTATE must match
exactly. The test asserts the return code and SQLSTATE; the success rows also
read the stored name back with `SQLGetDescField`.

| Case | Call | Return | SQLSTATE |
| --- | --- | --- | --- |
| `set_desc_field_name_buffer_128` | IPD record 1, 127 bytes + NUL, `BufferLength` 128 | SQL_SUCCESS | - |
| `set_desc_field_name_buffer_129` | IPD record 1, 128 bytes + NUL (a 128-character name), `BufferLength` 129 | SQL_ERROR | 22001 |
| `set_desc_field_name_nts_over_limit` | IPD record 1, 200-byte NUL-terminated name, `SQL_NTS` | SQL_SUCCESS | - |
| `set_desc_field_name_negative_buffer` | IPD record 1, `BufferLength` -1 | SQL_ERROR | HY090 |
| `set_desc_field_name_on_ard` | ARD record 1, `BufferLength` 129 | SQL_ERROR | HY091 |
| `set_desc_field_name_on_apd` | APD record 1, `BufferLength` 129 | SQL_ERROR | HY091 |
| `set_desc_field_name_on_ird` | IRD record 1, `BufferLength` 129 | SQL_ERROR | HY016 |
| `set_desc_field_name_record_zero` | IPD record 0, `BufferLength` 129 | SQL_ERROR | 07009 |
| `set_desc_field_name_negative_record` | IPD record -1, `BufferLength` 128 | SQL_ERROR | 07009 |

The over-long check is on `BufferLength` before the text is read; the
`buffer_129` row is the terminator nuance (128 characters plus NUL). The `ARD`/
`APD`/`IRD`/`record_zero` rows pin field-validity precedence over `22001`.

## Host-only ABI cases: DATA_PTR type and length validation (`HY021`)

The type-rule half of the check has no capture: SQLSRV32 rejects an invalid
`SQL_DESC_CONCISE_TYPE` (9999) at the type write with `SQL_ERROR`/`HY021`, and
the record is undefined after that failure, so a `DATA_PTR` write cannot reach
a record with an invalid declared type. The host's captured type-write contract
stores the value, so the `DATA_PTR` check is the gate this slice adds. These
rows are host-defined (`replay` none, `portability` portable) and do not enter
the captured replay set. They are exercised in
`sdk/abi-tests/tests/statement.rs::set_desc_field_data_ptr_check_through_the_dll`
(written in the implementation commit) plus a unit test on the shared helper.

Setup: mock-sidecar config; allocate ENV/DBC/STM; `SQLDriverConnect` with
`DSN=mock;` (`SQL_NTS`); read the implicit descriptors through
`SQLGetStmtAttr` (`SQL_ATTR_APP_ROW_DESC` 10010, `SQL_ATTR_APP_PARAM_DESC`
10011, `SQL_ATTR_IMP_ROW_DESC` 10012, `SQL_ATTR_IMP_PARAM_DESC` 10013);
allocate one explicit descriptor where a row names `desc`. A failed call is
checked with `SQLGetDiagRec(SQL_HANDLE_DESC, handle, 1, ...)` and the SQLSTATE
must match exactly.

| Case | Call | Return | SQLSTATE |
| --- | --- | --- | --- |
| `data_ptr_default_type` | explicit record 1, no type/length set (`SQL_C_DEFAULT`), `DATA_PTR` | SQL_SUCCESS | - |
| `data_ptr_consistent_fixed` | explicit record 1, `SQL_C_SLONG`, `OCTET_LENGTH` 4, `DATA_PTR` | SQL_SUCCESS | - |
| `data_ptr_consistent_character` | explicit record 1, `SQL_C_CHAR`, `OCTET_LENGTH` 32, `DATA_PTR` | SQL_SUCCESS | - |
| `data_ptr_fixed_length_mismatch` | explicit record 1, `SQL_C_SLONG`, `OCTET_LENGTH` 2, `DATA_PTR` | SQL_ERROR | HY021 |
| `data_ptr_negative_length` | explicit record 1, `SQL_C_CHAR`, `OCTET_LENGTH` -1, `DATA_PTR` | SQL_ERROR | HY021 |
| `data_ptr_invalid_type` | explicit record 1, `CONCISE_TYPE` 9999, `OCTET_LENGTH` 4, `DATA_PTR` | SQL_ERROR | HY021 |
| `data_ptr_w_invalid_type` | wide `SQLSetDescFieldW` record 1, `CONCISE_TYPE` 9999, `DATA_PTR` | SQL_ERROR | HY021 |
| `data_ptr_ipd_consistent_not_stored` | IPD record 1, `SQL_INTEGER`, `OCTET_LENGTH` 4, `DATA_PTR`; then `GET DATA_PTR` | SQL_SUCCESS, SQL_ERROR | -, HY091 |
| `data_ptr_ird` | IRD record 1, `DATA_PTR` | SQL_ERROR | HY016 |

The wide row pins that a pointer write through the landed `SQLSetDescFieldW`
reaches the same check; its character-field behavior is unchanged and has no
new row. The `data_ptr_fixed_length_mismatch` and IPD rows duplicate captured
scenarios on purpose: the ABI test is the executable oracle for the
reference-derived rule, while the captured rows are `PENDING_REPLAY` because
SQLSRV32 accepts the write.

## Host-only ABI cases: `SQL_DESC_TYPE` concise datetime/interval rejection (`HY021`)

No `ScenarioDefinition` is added: no scenario sets `SQL_DESC_TYPE` (the
existing scenarios only read it), and the reference decides the behavior.
These rows are host-defined (`replay` none, `portability` portable) and do not
enter the captured replay set. They are exercised in the folded assertions in
`sdk/abi-tests/tests/statement_descriptor.rs::set_desc_rec_through_the_dll`
(the existing `SQLSetDescField` section) plus the unit test
`descriptor.rs::set_field_type_rejects_concise_datetime_and_interval_types`.

Setup: mock-sidecar config; allocate ENV/DBC/STM; `SQLDriverConnect` with
`DSN=mock;` (`SQL_NTS`); read the implicit descriptors through `SQLGetStmtAttr`
(`SQL_ATTR_APP_ROW_DESC` 10010, `SQL_ATTR_APP_PARAM_DESC` 10011,
`SQL_ATTR_IMP_ROW_DESC` 10012, `SQL_ATTR_IMP_PARAM_DESC` 10013); allocate one
explicit descriptor where a row names `desc`. A failed call is checked with
`SQLGetDiagRec(SQL_HANDLE_DESC, handle, 1, ...)` and the SQLSTATE must match
exactly.

| Case | Call | Return | SQLSTATE |
| --- | --- | --- | --- |
| `desc_type_concise_timestamp_2x` | explicit record 1, `SQL_DESC_TYPE` 11 | SQL_ERROR | HY021 |
| `desc_type_concise_date` | explicit record 1, `SQL_DESC_TYPE` 91 | SQL_ERROR | HY021 |
| `desc_type_concise_time` | explicit record 1, `SQL_DESC_TYPE` 92 | SQL_ERROR | HY021 |
| `desc_type_concise_timestamp` | explicit record 1, `SQL_DESC_TYPE` 93 | SQL_ERROR | HY021 |
| `desc_type_concise_interval` | explicit record 1, `SQL_DESC_TYPE` 101..=113 | SQL_ERROR | HY021 |
| `desc_type_concise_on_ard_apd_ipd` | ARD/APD/IPD record 1, `SQL_DESC_TYPE` 91 | SQL_ERROR | HY021 |
| `desc_type_concise_bookmark` | explicit/ARD record 0, `SQL_DESC_TYPE` 91 | SQL_ERROR | HY021 |
| `desc_type_verbose_datetime` | explicit/ARD record 1 and 0, `SQL_DESC_TYPE` 9 | SQL_SUCCESS | - |
| `desc_type_verbose_interval` | explicit/ARD record 1 and 0, `SQL_DESC_TYPE` 10 | SQL_SUCCESS | - |
| `desc_type_non_datetime` | explicit record 1 and 0, `SQL_DESC_TYPE` `SQL_C_SLONG` | SQL_SUCCESS | - |
| `desc_type_concise_on_ird` | IRD record 1, `SQL_DESC_TYPE` 91 | SQL_ERROR | HY016 |
| `desc_type_concise_apd_ipd_record_zero` | APD/IPD record 0, `SQL_DESC_TYPE` 91 | SQL_ERROR | 07009 |
| `desc_type_concise_wide` | wide `SQLSetDescFieldW` explicit record 1, `SQL_DESC_TYPE` 91 | SQL_ERROR | HY021 |

The `desc_type_concise_*` rows pin the rejected set and the shared record and
bookmark paths; the verbose and non-datetime rows pin the exception; the IRD
and record-zero rows pin error precedence. `SQLSetDescRec` is out of scope and
has no row.

## Host-only ABI cases: clear-on-type-change

No `ScenarioDefinition` is added: the rule is reference-derived and no existing
scenario writes a trigger field after `SQL_DESC_DATA_PTR` and then reads the
pointer, so the fixture is frozen. These rows are host-defined (`replay` none,
`portability` portable) and do not enter the captured replay set. They are
exercised in
`sdk/abi-tests/tests/statement_descriptor.rs::set_desc_field_clear_on_type_change_through_the_dll`
(written in the implementation commit) plus the unit tests
`sdk/src/odbc/descriptor/mod.rs::set_field_type_change_clears_data_ptr` and
`sdk/src/odbc/descriptor/mod.rs::set_field_type_change_clears_bookmark_data_ptr`.

Setup: mock-sidecar config; allocate ENV/DBC/STM; `SQLDriverConnect` with
`DSN=mock;` (`SQL_NTS`); read the implicit descriptors through `SQLGetStmtAttr`
(`SQL_ATTR_APP_ROW_DESC` 10010, `SQL_ATTR_APP_PARAM_DESC` 10011,
`SQL_ATTR_IMP_ROW_DESC` 10012, `SQL_ATTR_IMP_PARAM_DESC` 10013); allocate one
explicit descriptor where a row names `desc`. A failed call is checked with
`SQLGetDiagRec(SQL_HANDLE_DESC, handle, 1, ...)` and the SQLSTATE must match
exactly. The test asserts the return code and SQLSTATE; the success rows also
read the stored fields back with `SQLGetDescField`.

| Case | Call | Return | SQLSTATE |
| --- | --- | --- | --- |
| `clear_on_type_change_trigger_fields` | explicit record 1, `DATA_PTR` set; write each of `SQL_DESC_TYPE`, `SQL_DESC_CONCISE_TYPE`, `SQL_DESC_DATETIME_INTERVAL_CODE`, `SQL_DESC_OCTET_LENGTH`, `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, `SQL_DESC_LENGTH`, `SQL_DESC_NUM_PREC_RADIX` with a valid value on a fresh record; then `GET DATA_PTR` | SQL_SUCCESS | - |
| `clear_on_type_change_ard_bind_col` | ARD record 1 bound with `SQLBindCol`; write `SQL_DESC_CONCISE_TYPE`; then `GET DATA_PTR`, `INDICATOR_PTR`, `OCTET_LENGTH_PTR` | SQL_SUCCESS | - |
| `clear_on_type_change_ard_explicit_data_ptr` | explicit record 1, `DATA_PTR` set, no indicator/octet-length pointers; write `SQL_DESC_OCTET_LENGTH`; then `GET DATA_PTR`, `INDICATOR_PTR`, `OCTET_LENGTH_PTR` | SQL_SUCCESS | - |
| `clear_on_type_change_apd_bind_param` | APD record 1 bound with `SQLBindParameter`; write `SQL_DESC_PRECISION`; then `GET DATA_PTR` | SQL_SUCCESS | - |
| `clear_on_type_change_bookmark_ard` | ARD record 0, `DATA_PTR` set; write `SQL_DESC_CONCISE_TYPE`; then `GET DATA_PTR`, `INDICATOR_PTR`, `OCTET_LENGTH_PTR` | SQL_SUCCESS | - |
| `clear_on_type_change_bookmark_explicit` | explicit record 0, `DATA_PTR` set; write `SQL_DESC_SCALE`; then `GET DATA_PTR` | SQL_SUCCESS | - |
| `clear_on_type_change_ipd_noop` | IPD record 1; write `SQL_DESC_CONCISE_TYPE`; then `GET DATA_PTR` | SQL_SUCCESS, SQL_ERROR | -, HY091 |
| `clear_on_type_change_non_trigger_pointers` | ARD record 1, `DATA_PTR` set; write `SQL_DESC_INDICATOR_PTR` and `SQL_DESC_OCTET_LENGTH_PTR`; then `GET DATA_PTR` | SQL_SUCCESS | - |
| `clear_on_type_change_non_trigger_ipd` | IPD record 1; write `SQL_DESC_PARAMETER_TYPE`, `SQL_DESC_UNNAMED`, `SQL_DESC_NAME`; then `GET DATA_PTR` | SQL_SUCCESS, SQL_ERROR | -, HY091 |
| `clear_on_type_change_other_fields_unchanged` | explicit record 1, `DATA_PTR`, `INDICATOR_PTR`, `OCTET_LENGTH_PTR`, `PRECISION` 10 set; write `SQL_DESC_SCALE` 2; then `GET DATA_PTR`, `INDICATOR_PTR`, `OCTET_LENGTH_PTR`, `PRECISION` | SQL_SUCCESS | - |
| `clear_on_type_change_already_null` | explicit record 1, `DATA_PTR` null; write `SQL_DESC_CONCISE_TYPE`; then `GET DATA_PTR` | SQL_SUCCESS | - |
| `clear_on_type_change_failed_write` | explicit record 1, `DATA_PTR` set; write `SQL_DESC_TYPE` 91 | SQL_ERROR | HY021 |
| `clear_on_type_change_wide` | wide `SQLSetDescFieldW` explicit record 1, `DATA_PTR` set; write `SQL_DESC_CONCISE_TYPE`; then `GET DATA_PTR` | SQL_SUCCESS | - |

The `trigger_fields` row pins the full trigger set; the ARD/APD/bookmark rows
pin the descriptor-kind effects (indicator-only binding, fully unbound, APD
effective null, bookmark unbind); the IPD rows pin the no-op; the non-trigger
rows pin that the deferred pointers and IPD-only fields do not clear; the
`other_fields_unchanged` row pins the reference's "Other fields are not
affected"; the `already_null` row pins the no-op; the `failed_write` row pins
that no clear is asserted after a failure (no read follows); the `wide` row pins
the shared wide path. The unit tests cover the same trigger set and descriptor
kinds directly on `Descriptor::set_field`, including the
`effective_column_binding` shape (indicator-only vs fully unbound) and the
bookmark record 0 path. `SQLSetDescRec` and `SQLCopyDesc` are out of scope and
have no row.

## Replay plan
- `DriverApi` methods needed in `test-harness/src/lib.rs` (matching the capture helpers in `ScenarioContext.cs`):
  - `set_desc_field_numeric(&self, desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT, value: SQLLEN, buffer_length: SQLINTEGER) -> SQLRETURN` - passes `value` in `ValuePtr` (not a pointer to it) and the recorded `buffer_length`.
  - `set_desc_field_pointer(&self, desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT, value: Option<SQLPOINTER>) -> SQLRETURN` - `None` passes a null `ValuePtr`.
  - `set_desc_field_character(&self, desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT, text: &[u8], buffer_length: SQLINTEGER) -> SQLRETURN` - ANSI text with its NUL terminator; `buffer_length` is the recorded byte count.
  - Implement the same methods on both `DriverApi` impls (library and DLL) with the matching FFI calls.
- Replay runner mapping in `test-harness/src/function_baseline_replay.rs`:
  - Add `SQLSetDescField` to `SUPPORTED_CALLS` (it is already in `KNOWN_CALLS`, added by the fixture commit so the catalog validates).
  - Resolve `args.handle` through the existing `handle()` names (`desc`, `ard`, `apd`, `ird`, `ipd`; `stmt`/`null` for the two dm probes).
  - Dispatch by the captured argument shape: an integer step carries `value` and `bufferLength` -> `set_desc_field_numeric`; a pointer step carries `value` of `"buffer"`/`"null"` -> `set_desc_field_pointer`; a character step carries `text` and `bufferLength` -> `set_desc_field_character`.
  - Map `args.field` symbols (`SQL_DESC_*`; `FieldIdentifier(N)` passes N through). No new symbol table is needed beyond the one the `SQLGetDescField` arm already has.
  - Read diagnostics from `SQL_HANDLE_DESC` on the descriptor handle, matching the capture.
- Replay test location and scenario filter: `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock` (mock sidecar) plus the in-module tests `every_flex_portable_scenario_is_replayed_or_pending`, `pending_entries_name_real_flex_portable_scenarios`, and `replayable_scenarios_are_the_expected_set`. Run `cargo test -p flex-odbc-test-harness -- --test-threads=1`.
- `PENDING_REPLAY` entries this spec adds: four explicit entries. Two are the pre-existing deviations `set_desc_field_ipd_name_character` and `set_desc_field_rows_processed_ptr_ird` (conflicts 1 and 2). Two are new:
  - `set_desc_field_ipd_data_ptr_inconsistent` - SQLSRV32 accepts the inconsistent IPD `DATA_PTR` (`SQL_SUCCESS`), while the host follows the reference and returns `HY021` (conflict 9). The captured expectation never changes, so the entry stays red permanently and is never added to the golden array.
  - `set_desc_field_ipd_data_ptr_not_stored` - the forced IPD check is not implemented yet, so the host rejects the `DATA_PTR` write with `HY091` (conflict 10). When the check lands, the write is `SQL_SUCCESS` and the `GET` stays `HY091`; the entry then goes green and the coder moves it from `PENDING_REPLAY` to the golden array in the implementation commit.
- `set_desc_field_data_ptr_inconsistent_length` replays green *before* implementation because the host has no check yet. The implementation commit must move it from the golden array to `PENDING_REPLAY` with the conflict-9 reason (the capture is `SQL_SUCCESS`; the host returns `HY021`). `set_desc_field_ird_data_ptr_no_check` matches the capture now and stays in the golden array.
- This `22001` rule adds no `ScenarioDefinition` and no `REQUIRED_SCENARIOS` entry, and no baseline is re-captured. The pre-existing 19 scenarios keep their classification. The over-long `SQL_DESC_NAME` case is uncapturable (SQLSRV32 `HY092`, conflict 1); its executable oracle is the host-only ABI test `set_desc_field_identifier_length_through_the_dll` listed above. Those rows have replay `none` and do not change the golden or `PENDING_REPLAY` sets.
- The `SQL_DESC_ARRAY_SIZE` host cap (`set_desc_field_array_size_above_cap`) is **host-only, reference-derived, no capture**: it adds no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no `replay`/`portability` value, and no `PENDING_REPLAY` entry, and no baseline is re-captured. The executable oracle is the planned unit test `descriptor.rs`; the `65535` constant is shared with the array-binding spec's `SQL_ATTR_ROW_ARRAY_SIZE`/`SQL_ROWSET_SIZE` path, but the rejection SQLSTATE differs by function — `HY092` here and `HY024` there — because each function's own SQLSTATE table governs its call.
- The DATA_PTR type/negative-length rows add no scenario: SQLSRV32 rejects the invalid type at the type write, so a record with an invalid declared type is unreachable after that failure. The executable oracle is the host-only ABI test `set_desc_field_data_ptr_check_through_the_dll` and a unit test on the shared helper (conflict 12). The shared check applies to pointer writes through `SQLSetDescFieldW`; no new wide scenario is added.
- The `SQL_DESC_TYPE` concise datetime/interval rejection is **host-only, reference-derived, no capture**: it adds no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no `replay`/`portability` value, and no `PENDING_REPLAY` entry, and no baseline is re-captured. No scenario sets `SQL_DESC_TYPE` (the existing scenarios only read it). The executable oracles are the unit test `descriptor.rs::set_field_type_rejects_concise_datetime_and_interval_types` and the folded ABI assertions in `sdk/abi-tests/tests/statement_descriptor.rs::set_desc_rec_through_the_dll`. `SQLSetDescRec` is out of scope.
- The `SQL_DESC_DATA_PTR` clear-on-type-change rule is **host-only, reference-derived, no capture**: it adds no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no `replay`/`portability` value, and no `PENDING_REPLAY` entry, and no baseline is re-captured. No existing scenario writes a trigger field after `SQL_DESC_DATA_PTR` and then reads the pointer, so the captured expectations are unchanged. The executable oracles are the unit tests `sdk/src/odbc/descriptor/mod.rs::set_field_type_change_clears_data_ptr` and `sdk/src/odbc/descriptor/mod.rs::set_field_type_change_clears_bookmark_data_ptr` and the ABI test `sdk/abi-tests/tests/statement_descriptor.rs::set_desc_field_clear_on_type_change_through_the_dll`. `SQLSetDescRec` and `SQLCopyDesc` are out of scope.
- The `SQL_DESC_DATETIME_INTERVAL_CODE` re-derivation rule is **host-defined, reference-derived, replay none, no capture**: it adds no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no `replay`/`portability` value, and no `PENDING_REPLAY` entry, and no baseline is re-captured. The executable oracles are the unit test `datetime_interval_code_write_rederives_concise_type_for_datetime_and_interval_records` and the extended ABI test `datetime_descriptor_fields_through_the_dll` listed above.
- Phase-5 writable record fields: the 10 scenarios are appended to `REQUIRED_SCENARIOS`; no new `DriverApi` method is needed (`set_desc_field_numeric` already passes the integer in `ValuePtr`).
  - The replay field map gains `SQL_DESC_DATETIME_INTERVAL_CODE`. `SQL_DESC_DATETIME_INTERVAL_PRECISION` is deferred (conflict 18), so its identifier 26 stays mapped to the `SQL_DESC_ROWS_PROCESSED_PTR` header only and no `fieldName` override is kept.
  - golden/green now (3): `set_desc_field_num_prec_radix_application_descriptors`, `set_desc_field_num_prec_radix_ipd`, `set_desc_field_application_descriptor_implementation_fields_rejected`. They pass because the current host rejects the unimplemented fields exactly as the capture does.
  - explicit `PENDING_REPLAY` (6): the four round-trip scenarios (`set_desc_field_explicit_numeric_fields_round_trip`, `set_desc_field_ard_numeric_fields_round_trip`, `set_desc_field_apd_numeric_fields_round_trip`, `set_desc_field_ipd_numeric_fields_round_trip`) because the host rejects the writes with `HY091` until they are implemented; `set_desc_field_ipd_unnamed_named_rejected` because the host returns `HY091` where the reference table says `HY092`; `set_desc_field_ird_numeric_field_read_only` because the host returns `HY091` where the reference says `HY016`.
  - never replayed (`portability: dm`, reference-only): `set_desc_field_ipd_parameter_type_invalid` (the `HY105` comes from the Driver Manager).
  - The two NUM_PREC_RADIX scenarios are green only while the host rejects the field. If the implementation follows the reference and accepts it (conflict 13), they move to `PENDING_REPLAY` with the captured `HY091` as the documented deviation; the golden array changes in that commit.
  - The round-trip scenarios interleave SET then GET per field. A failed write leaves the record undefined, so no scenario reads after a failed write.
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact SQLSTATE when matched). Never drop a `match` field to make a deviation pass.
- Per-scenario outcome (existing rows unchanged; phase-5 additions appended):
  - golden/green now (20): the pre-existing 15 (`set_desc_field_explicit_header_round_trip`, `set_desc_field_explicit_record_round_trip`, `set_desc_field_explicit_count_growth`, `set_desc_field_negative_rec_number`, `set_desc_field_ipd_bookmark_rec_number`, `set_desc_field_unknown_field_identifier`, `set_desc_field_read_only_alloc_type`, `set_desc_field_ird_read_only`, `set_desc_field_numeric_ignores_buffer_length`, `set_desc_field_ard_pointers_after_bind_col`, `set_desc_field_apd_octet_length_after_bind_param`, `set_desc_field_rows_processed_ptr_ipd`, `set_desc_field_array_status_ptr_implicit`, `set_desc_field_header_ignores_rec_number`, `set_desc_field_negative_character_buffer_length`) plus `set_desc_field_data_ptr_inconsistent_length` (green now; moves to `PENDING_REPLAY` when the check lands), `set_desc_field_ird_data_ptr_no_check`, and the phase-5 green set `set_desc_field_num_prec_radix_application_descriptors`, `set_desc_field_num_prec_radix_ipd`, `set_desc_field_application_descriptor_implementation_fields_rejected`.
  - explicit `PENDING_REPLAY` (10): `set_desc_field_ipd_name_character`, `set_desc_field_rows_processed_ptr_ird`, `set_desc_field_ipd_data_ptr_inconsistent`, `set_desc_field_ipd_data_ptr_not_stored`, and the phase-5 six `set_desc_field_explicit_numeric_fields_round_trip`, `set_desc_field_ard_numeric_fields_round_trip`, `set_desc_field_apd_numeric_fields_round_trip`, `set_desc_field_ipd_numeric_fields_round_trip`, `set_desc_field_ipd_unnamed_named_rejected`, `set_desc_field_ird_numeric_field_read_only`.
  - never replayed (`portability: dm`, reference-only) (3): `set_desc_field_invalid_handle`, `set_desc_field_wrong_handle_type`, `set_desc_field_ipd_parameter_type_invalid`.

## Conflicts / pending
User decision (2026-12-06): follow the ODBC 3.5 reference for conflicts 1-3; the SQL Server capture is the documented deviation. The DATA_PTR consistency-check rules (items 9-12) follow the reference the same way. The writable-record-field extension (items 13-18) follows the reference for R/W status and values; the SQLSRV32 `HY091` capture is the deviation in item 13. No capture was changed by hand, `test-data/expected/*` was regenerated only for the new captures, and the expected-outcome table above remains the captured contract. The `22001` identifier-length rule (item 7), the IRD `SQL_DESC_NAME` SQLSTATE choice (item 8), the type/negative-length half of the DATA_PTR rule (item 12), the clear-on-type-change rule (item 17), and the `SQL_DESC_TYPE` concise datetime/interval rejection (item 19) are reference-derived and have no capture.

1. `set_desc_field_ipd_name_character` (IPD SQL_DESC_NAME) - **resolved, follow the reference.** The reference classifies SQL_DESC_NAME as IPD R/W and says it is undefined if the driver does not support named parameters; SQLSRV32 returns `SQL_ERROR`/`HY092` ("Invalid attribute/option identifier") for "param" with BufferLength 5, 6, and SQL_NTS, before and after prepare and bind. The host will accept and store the name, applying the reference character `BufferLength` rules. The scenario keeps its captured `SQL_ERROR`/`HY092` and is an explicit `PENDING_REPLAY` entry whose reason records the HY092 capture as the documented deviation.
2. `set_desc_field_rows_processed_ptr_ird` (IRD SQL_DESC_ROWS_PROCESSED_PTR) - **resolved, follow the reference.** The reference classifies it IRD R/W and HY016 expressly excludes SQL_DESC_ROWS_PROCESSED_PTR from the IRD reject list; SQLSRV32 returns `SQL_ERROR`/`HY016` at RecNumber 0 and 1. The host will accept the write. The scenario keeps its captured `SQL_ERROR`/`HY016` and is an explicit `PENDING_REPLAY` entry whose reason records the HY016 capture as the documented deviation.
3. `set_desc_field_rows_processed_ptr_ipd` (IPD ROWS_PROCESSED_PTR, RecNumber handling) - **resolved, follow the reference.** At RecNumber 1 SQLSRV32 accepts the write and reads it back (the scenario). At RecNumber 0 it returns `07009`, although the reference says RecNumber is ignored for header fields. The host ignores RecNumber for header fields, so IPD ROWS_PROCESSED_PTR at record 0 succeeds. The scenario uses record 1 and does not assert record 0, so it stays green; the coder adds a host unit test for the record-0 rule.
4. `set_desc_field_negative_character_buffer_length` (HY090 attribution) - **resolved, follow the capture and the direct-FFI rule.** The reference marks HY090 (DM); the capture surfaces HY090 through SQLSRV32 (origin driver), and a direct-FFI caller must receive it as well. The scenario is classified `flex`/`portable`, matching `get_desc_field_negative_buffer_length`.
5. Integer `ValuePtr` convention - **resolved by probe.** SQLSetDescField takes an integer field's value in `ValuePtr` itself; a pointer to the value is read as an address (CONCISE_TYPE HY021, OCTET_LENGTH returns a heap address). The capture helpers and the replay plan follow the value-in-ValuePtr form.
6. ANSI vs wide - **wide is landed and out of this task's change scope.** SQLSetDescFieldW is a separate landed entrypoint that shares the record set path; character-field behavior is unchanged. SQLSetDescRec, SQLGetDescRec, SQLCopyDesc, explicit-descriptor binding, and row-wise/array binding are separate queued functions (D18).
7. IPD `SQL_DESC_NAME` identifier length (`22001`) - **resolved, follow the reference; no capture.** The reference's `22001` row returns `SQL_ERROR` when `FieldIdentifier` is `SQL_DESC_NAME` and `BufferLength` is larger than `SQL_MAX_IDENTIFIER_LEN`. The driver's declared limit is 128 characters (the SQL Server target), checked as a raw `BufferLength` value on the ANSI `SQLSetDescField` only; 128 is accepted, `SQL_NTS` is exempt, and the existing negative-length `HY090` check is unchanged. Field-validity errors (`HY091` on ARD/APD, `HY016` on the IRD, `07009` for `RecNumber <= 0`) outrank it. SQLSRV32 rejects every IPD `SQL_DESC_NAME` write with `HY092`, so the over-long case is uncapturable; the existing `set_desc_field_ipd_name_character` capture and its `PENDING_REPLAY` entry are unchanged. `SQLGetInfo` stays out of scope (D18): `SQL_MAX_IDENTIFIER_LEN` still answers `HYC00`, and 128 is the declared value a later implementation must report. The executable oracle is `sdk/abi-tests/tests/statement.rs::set_desc_field_identifier_length_through_the_dll`.
8. IRD `SQL_DESC_NAME` SQLSTATE (`HY016` vs `HY091`) - **resolved, follow the SQLSTATE table and the existing IRD-first behavior; no capture.** The page's `SQL_DESC_NAME` paragraph says setting the field on an IRD returns `HY091`, while the `HY016` SQLSTATE row returns `HY016` for any IRD field other than `SQL_DESC_ARRAY_STATUS_PTR` or `SQL_DESC_ROWS_PROCESSED_PTR`. Both name the same call, so the page is internally inconsistent. The host keeps its established IRD rule and returns `HY016` for `SQL_DESC_NAME`, as it does for every other rejected IRD field; the host-only ABI case `set_desc_field_name_on_ird` pins it.
9. `set_desc_field_data_ptr_inconsistent_length` and `set_desc_field_ipd_data_ptr_inconsistent` (`SQL_DESC_DATA_PTR` consistency check) - **resolved, follow the reference; capture is the documented deviation.** The reference runs the check whenever `DATA_PTR` is set on an APD, ARD, or IPD and returns `SQL_ERROR`/`HY021` when the record's declared type and length disagree. SQLSRV32 accepts both writes with `SQL_SUCCESS`: an explicit application record with `SQL_C_SLONG` and `OCTET_LENGTH` 2, and an IPD record with `SQL_INTEGER` and `OCTET_LENGTH` 2. The captured `SQL_SUCCESS` stays in the fixture and the host returns `HY021`; the two scenarios are explicit `PENDING_REPLAY` entries (the explicit-descriptor one moves there from the golden array in the implementation commit). The host-only ABI cases and the shared-helper unit test are the executable oracle.
10. `set_desc_field_ipd_data_ptr_not_stored` (IPD forced check) - **resolved, follow the reference; pending implementation.** The reference says an IPD `DATA_PTR` may be set to force the check, is not stored, and cannot be retrieved; SQLSRV32 accepts the consistent write and `SQLGetDescField` then returns `SQL_ERROR`/`HY091`, matching "cannot be retrieved". The host currently rejects the write with `HY091` because the forced check is not implemented; the implementation accepts the write and stores nothing, so the scenario goes green and moves from `PENDING_REPLAY` to the golden array.
11. `set_desc_field_ird_data_ptr_no_check` (no IRD check) - **resolved, follow the reference and the capture.** "A consistency check cannot be performed on an IRD", and the `HY016` row excludes only `SQL_DESC_ARRAY_STATUS_PTR` and `SQL_DESC_ROWS_PROCESSED_PTR`; `DATA_PTR` is a record field the IRD rejects. SQLSRV32 returns `SQL_ERROR`/`HY016` and the host matches, so the scenario is golden and pins that `HY021` never comes from an IRD write.
12. `DATA_PTR` type-validity half is uncapturable - **resolved, reference-derived host rule with a host-only oracle.** SQLSRV32 rejects an invalid `SQL_DESC_CONCISE_TYPE` (9999) with `SQL_ERROR`/`HY021` at the type write itself (the reference's HY021 row allows this), so the record is undefined afterwards and no `DATA_PTR` write can reach a record with an invalid declared type. The host's captured type-write contract stores the value, so the `DATA_PTR` check is the gate for this slice; the type rule (`HY021` for an invalid C/SQL type) and the negative-length rule have no baseline row and are pinned by `set_desc_field_data_ptr_check_through_the_dll` and a shared-helper unit test. Adding type-write validation is a separate decision: this slice does not change the captured type-write contract, and the host still accepts 9999 at the type write.
13. `set_desc_field_num_prec_radix_application_descriptors` and `set_desc_field_num_prec_radix_ipd` (`SQL_DESC_NUM_PREC_RADIX` R/W) - **conflict, reference wins; capture is the documented deviation.** The reference's record table marks `SQL_DESC_NUM_PREC_RADIX` R/W on the ARD, APD, and IPD. SQLSRV32 returns `SQL_ERROR`/`HY091` for the write on all three. The host follows the reference and makes the field writable; the captured `HY091` stays in the fixture, so both scenarios move from the golden array to `PENDING_REPLAY` in the implementation commit with this deviation as the reason. They are green today only because the host rejects every unimplemented field with `HY091`.
14. `set_desc_field_ipd_unnamed_named_rejected` (`SQL_DESC_UNNAMED` SQLSTATE) - **resolved, follow the SQLSTATE table.** The page's `SQL_DESC_UNNAMED` paragraph says a value other than `SQL_UNNAMED` returns `HY091`, while the `HY092` SQLSTATE row returns `HY092` when the field is `SQL_DESC_UNNAMED` and `ValuePtr` is `SQL_NAMED`. The page is internally inconsistent; SQLSRV32 returns `HY092`, matching the table. The host returns `HY092`. The scenario carries the captured `HY092` and is `PENDING_REPLAY` only until the field is writable.
15. `SQL_DESC_NULLABLE` is read-only - **correction to the earlier field list.** The reference marks `SQL_DESC_NULLABLE` IRD: R, IPD: R, and the IPD paragraph says it "is always set to SQL_NULLABLE ... and cannot be set by an application". It is therefore not part of this writable set. No scenario writes it; the host keeps it read-only. The earlier queue note that listed it among writable fields is corrected here and in `docs/archive/deferred.md`.
16. `set_desc_field_ipd_parameter_type_invalid` (`SQL_DESC_PARAMETER_TYPE` `HY105`) - **resolved, Driver-Manager-screened; no host contract.** The reference marks the `HY105` row (DM); SQLSRV32 surfaces `HY105` through the Driver Manager (the diagnostic message names the DM). The scenario records the captured return and SQLSTATE but is classified `replay: flex`, `portability: dm`, so it is never replayed against the host. Valid `PARAMETER_TYPE` writes are covered by the IPD round-trip.
17. Unbinding on a field write and type propagation - **narrowed: clear-on-type-change is in scope; the broader Comments rule stays out of scope; concise-record subcode re-derivation implemented (fix `sqlsetdescfield-datetime-interval-code`), no scenario.** The reference says setting any field other than `SQL_DESC_COUNT` or the deferred pointer fields makes the record unbound, and says a writer may leave a dependent field such as `DATETIME_INTERVAL_CODE` to be set. This task did not add a probe for unbinding and no scenario asserts it, so the capture is silent; the host does not unbind on a non-trigger field write (the broader unbinding rule remains out of scope). The narrower "Sequence of Setting Descriptor Fields" step 3 rule — a successful write of a type or type-attribute record field after `SQL_DESC_DATA_PTR` clears `SQL_DESC_DATA_PTR` and unbinds the record — is implemented and pinned by the host-only tests in the "Host rule: clear-on-type-change" section (no capture; SQLSRV32's behavior is not probed). The phase-3 datetime descriptor slice (`3-sql-bind-parameter-apd-datetime-fields`) added the verbose `SQL_DESC_TYPE` → concise derivation and the subcode re-derivation for a verbose type. The fix `sqlsetdescfield-datetime-interval-code` (DEF-2026-12-19-datetime-interval-code-write-does-not-rederive-the-concise-type) extends the subcode re-derivation to any datetime/interval effective type, including a concise datetime/interval record and a binding-derived datetime/interval type; the verbose `SQL_DESC_TYPE` path is unchanged. The host stores each field independently, except for the verbose `SQL_DESC_TYPE` family, the `SQL_DESC_TYPE` concise datetime/interval rejection (conflict 19), the clear-on-type-change rule, and the datetime/interval code re-derivation. If a later probe shows SQLSRV32 unbinding on a non-trigger field, it becomes a new conflict; no row is added here.
18. `SQL_DESC_DATETIME_INTERVAL_PRECISION` - **deferred, no scenario.** The record field's numeric identifier is 26, the same identifier the header field `SQL_DESC_ROWS_PROCESSED_PTR` uses. The host classifies 26 as the header everywhere, and the header rules are unchanged by this slice; making 26 a record field on the ARD, APD, or an explicit descriptor would change them. On the IPD the reference marks both names R/W, so the record interpretation is unresolvable without a kind-aware header rule. The field is therefore removed from this field set and recorded in `docs/archive/deferred.md`. The reference rule, kept for that work: "This SQLINTEGER record field contains the interval leading precision if the SQL_DESC_TYPE field is SQL_INTERVAL. When the SQL_DESC_DATETIME_INTERVAL_CODE field is set to an interval data type, this field is set to the default interval leading precision." No capture step and no replay assertion exists for it; identifier 26 stays mapped to the header in the recorder and the harness.
19. `SQL_DESC_TYPE` concise datetime/interval rejection (`HY021`) - **resolved, follow the reference; no capture.** The reference's `SQL_DESC_TYPE` paragraph says trying to set `SQL_DESC_TYPE` to one of the concise datetime or interval types returns `SQL_ERROR`/`HY021`. The host rejects 11, 91/92/93, and 101..=113 on the ordinary record path and the bookmark record 0 path; verbose `SQL_DATETIME` (9) and `SQL_INTERVAL` (10) stay accepted in the `SQL_DESC_TYPE` argument position, and non-datetime concise types stay accepted. `HY016` (IRD) and `07009` (negative record, APD/IPD record 0) outrank the value rule. No scenario sets `SQL_DESC_TYPE`, so this is host-only and reference-derived; the executable oracles are the unit test `descriptor.rs::set_field_type_rejects_concise_datetime_and_interval_types` and the folded ABI assertions in `set_desc_rec_through_the_dll`. `SQLSetDescRec` is out of scope. This closes `DEF-2026-12-19-sql-desc-type-accepts-concise-datetime-types` in the implementation commit.
