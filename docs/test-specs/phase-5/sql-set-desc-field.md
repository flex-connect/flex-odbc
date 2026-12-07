# SQLSetDescField (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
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

#### Consistency Checks

A consistency check is performed by the driver automatically whenever an application passes in a value for the SQL\_DESC\_DATA\_PTR field of the ARD, APD, or IPD. If any of the fields is inconsistent with other fields, **SQLSetDescField** will return SQLSTATE HY021 (Inconsistent descriptor information). For more information, see "Consistency Check" in **SQLSetDescRec**.

### Host notes from the captures

- Integer-valued fields take the value in `ValuePtr` itself (cast to `SQLPOINTER`), not a pointer to an integer; `BufferLength` is ignored. Probes confirmed SQLSRV32 stores the pointer argument as the field value, so the host passes the value in `ValuePtr`.
- Pointer-valued fields take a pointer in `ValuePtr`; `BufferLength` is ignored.
- Character fields take a pointer to ANSI text and `BufferLength` bytes. ANSI `SQLSetDescField` has no wide form in this slice.
- A failed call leaves the record undefined; no scenario reads a record after a failed write.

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

## Expected outcomes
`result` is compared exactly by `step_matches`: `{"value": n}`, `{"set": bool}`, `{"text": "...", "stringLength": n}`, `{"handle": "non-null"|"null"}`. A step with `match` `["return"]` asserts only the return code; error steps add `sql_state`; get steps add `result`.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `set_desc_field_explicit_header_round_trip`: SET COUNT 3, ARRAY_SIZE 4, BIND_TYPE 0, ARRAY_STATUS_PTR buffer, BIND_OFFSET_PTR buffer | SQL_SUCCESS | - | return (x5) |
| `set_desc_field_explicit_header_round_trip`: GET COUNT, ARRAY_SIZE, BIND_TYPE | SQL_SUCCESS | - | return, result; 3, 4, 0 |
| `set_desc_field_explicit_header_round_trip`: GET ARRAY_STATUS_PTR, BIND_OFFSET_PTR | SQL_SUCCESS | - | return, result; set true (x2) |
| `set_desc_field_explicit_header_round_trip`: SET ARRAY_STATUS_PTR null, BIND_OFFSET_PTR null; GET both | SQL_SUCCESS | - | return; SET return; GET set false (x2) |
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

Setup (non-asserted) steps: allocate ENV/DBC/STM; connect; SQLAllocHandle(DESC); the owning statement's SQLGetStmtAttr handle reads; SQLExecDirect / SQLBindCol / SQLBindParameter. Setup return codes are skipped by `step_matches`.

## Host-only ABI cases: identifier length (`22001`)

No `ScenarioDefinition` is added for this rule. SQLSRV32 returns
`SQL_ERROR`/`HY092` for every IPD `SQL_DESC_NAME` write, so the over-long case
cannot be captured as host behavior, and the fixture is frozen. These rows are
host-defined (`replay` none, `portability` portable) and do not enter the
captured replay set; the mechanical replay rules apply only to
`ScenarioDefinition`s. They are exercised in
`sdk/abi-tests/tests/exports.rs::set_desc_field_identifier_length_through_the_dll`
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
- `PENDING_REPLAY` entries this spec adds: two explicit entries, `set_desc_field_ipd_name_character` and `set_desc_field_rows_processed_ptr_ird`. Each reason records the SQL Server capture as a documented deviation from the ODBC 3.5 reference (conflicts 1 and 2 below): SQLSRV32 returns HY092 for IPD SQL_DESC_NAME and HY016 for IRD SQL_DESC_ROWS_PROCESSED_PTR, while the host follows the reference and accepts both fields. The other 15 flex/portable scenarios are in the sorted golden array in `replayable_scenarios_are_the_expected_set` and replay green against the mock now that the arm is mapped; the two `dm` scenarios stay excluded by `replay_policy_allows`. The two explicit entries are re-validated (the staleness test replays each and requires it to stay red) and are removed only when the deviation is resolved or a new fixture capture changes the scenario.
- This `22001` rule adds no `ScenarioDefinition` and no `REQUIRED_SCENARIOS` entry, and no baseline is re-captured. The existing 19 scenarios keep their classification. The over-long `SQL_DESC_NAME` case is uncapturable (SQLSRV32 `HY092`, conflict 1); its executable oracle is the host-only ABI test `set_desc_field_identifier_length_through_the_dll` listed above. Those rows have replay `none` and do not change the golden or `PENDING_REPLAY` sets.
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact SQLSTATE when matched). Never drop a `match` field to make a deviation pass.
- Per-scenario outcome:
  - golden/green (15): `set_desc_field_explicit_header_round_trip`, `set_desc_field_explicit_record_round_trip`, `set_desc_field_explicit_count_growth`, `set_desc_field_negative_rec_number`, `set_desc_field_ipd_bookmark_rec_number`, `set_desc_field_unknown_field_identifier`, `set_desc_field_read_only_alloc_type`, `set_desc_field_ird_read_only`, `set_desc_field_numeric_ignores_buffer_length`, `set_desc_field_ard_pointers_after_bind_col`, `set_desc_field_apd_octet_length_after_bind_param`, `set_desc_field_rows_processed_ptr_ipd`, `set_desc_field_array_status_ptr_implicit`, `set_desc_field_header_ignores_rec_number`, `set_desc_field_negative_character_buffer_length`.
  - explicit `PENDING_REPLAY` (2): `set_desc_field_ipd_name_character` (SQLSRV32 HY092 vs the reference's IPD R/W, conflict 1) and `set_desc_field_rows_processed_ptr_ird` (SQLSRV32 HY016 vs the reference's IRD R/W, conflict 2). These stay red after the arm lands; do not add them to the golden array.
  - never replayed (`portability: dm`, reference-only): `set_desc_field_invalid_handle`, `set_desc_field_wrong_handle_type`.

## Conflicts / pending
User decision (2026-12-06): follow the ODBC 3.5 reference for conflicts 1-3; the SQL Server capture is the documented deviation. No capture was changed, `test-data/expected/*` is untouched, and the expected-outcome table above remains the captured contract. The `22001` identifier-length rule (item 7) and the IRD `SQL_DESC_NAME` SQLSTATE choice (item 8) are reference-derived and have no capture.

1. `set_desc_field_ipd_name_character` (IPD SQL_DESC_NAME) - **resolved, follow the reference.** The reference classifies SQL_DESC_NAME as IPD R/W and says it is undefined if the driver does not support named parameters; SQLSRV32 returns `SQL_ERROR`/`HY092` ("Invalid attribute/option identifier") for "param" with BufferLength 5, 6, and SQL_NTS, before and after prepare and bind. The host will accept and store the name, applying the reference character `BufferLength` rules. The scenario keeps its captured `SQL_ERROR`/`HY092` and is an explicit `PENDING_REPLAY` entry whose reason records the HY092 capture as the documented deviation.
2. `set_desc_field_rows_processed_ptr_ird` (IRD SQL_DESC_ROWS_PROCESSED_PTR) - **resolved, follow the reference.** The reference classifies it IRD R/W and HY016 expressly excludes SQL_DESC_ROWS_PROCESSED_PTR from the IRD reject list; SQLSRV32 returns `SQL_ERROR`/`HY016` at RecNumber 0 and 1. The host will accept the write. The scenario keeps its captured `SQL_ERROR`/`HY016` and is an explicit `PENDING_REPLAY` entry whose reason records the HY016 capture as the documented deviation.
3. `set_desc_field_rows_processed_ptr_ipd` (IPD ROWS_PROCESSED_PTR, RecNumber handling) - **resolved, follow the reference.** At RecNumber 1 SQLSRV32 accepts the write and reads it back (the scenario). At RecNumber 0 it returns `07009`, although the reference says RecNumber is ignored for header fields. The host ignores RecNumber for header fields, so IPD ROWS_PROCESSED_PTR at record 0 succeeds. The scenario uses record 1 and does not assert record 0, so it stays green; the coder adds a host unit test for the record-0 rule.
4. `set_desc_field_negative_character_buffer_length` (HY090 attribution) - **resolved, follow the capture and the direct-FFI rule.** The reference marks HY090 (DM); the capture surfaces HY090 through SQLSRV32 (origin driver), and a direct-FFI caller must receive it as well. The scenario is classified `flex`/`portable`, matching `get_desc_field_negative_buffer_length`.
5. Integer `ValuePtr` convention - **resolved by probe.** SQLSetDescField takes an integer field's value in `ValuePtr` itself; a pointer to the value is read as an address (CONCISE_TYPE HY021, OCTET_LENGTH returns a heap address). The capture helpers and the replay plan follow the value-in-ValuePtr form.
6. ANSI vs wide - **out of scope.** SQLSetDescFieldW, SQLSetDescRec, SQLGetDescRec, SQLCopyDesc, explicit-descriptor binding, and row-wise/array binding are separate queued functions (D18).
7. IPD `SQL_DESC_NAME` identifier length (`22001`) - **resolved, follow the reference; no capture.** The reference's `22001` row returns `SQL_ERROR` when `FieldIdentifier` is `SQL_DESC_NAME` and `BufferLength` is larger than `SQL_MAX_IDENTIFIER_LEN`. The driver's declared limit is 128 characters (the SQL Server target), checked as a raw `BufferLength` value on the ANSI `SQLSetDescField` only; 128 is accepted, `SQL_NTS` is exempt, and the existing negative-length `HY090` check is unchanged. Field-validity errors (`HY091` on ARD/APD, `HY016` on the IRD, `07009` for `RecNumber <= 0`) outrank it. SQLSRV32 rejects every IPD `SQL_DESC_NAME` write with `HY092`, so the over-long case is uncapturable; the existing `set_desc_field_ipd_name_character` capture and its `PENDING_REPLAY` entry are unchanged. `SQLGetInfo` stays out of scope (D18): `SQL_MAX_IDENTIFIER_LEN` still answers `HYC00`, and 128 is the declared value a later implementation must report. The executable oracle is `sdk/abi-tests/tests/exports.rs::set_desc_field_identifier_length_through_the_dll`.
8. IRD `SQL_DESC_NAME` SQLSTATE (`HY016` vs `HY091`) - **resolved, follow the SQLSTATE table and the existing IRD-first behavior; no capture.** The page's `SQL_DESC_NAME` paragraph says setting the field on an IRD returns `HY091`, while the `HY016` SQLSTATE row returns `HY016` for any IRD field other than `SQL_DESC_ARRAY_STATUS_PTR` or `SQL_DESC_ROWS_PROCESSED_PTR`. Both name the same call, so the page is internally inconsistent. The host keeps its established IRD rule and returns `HY016` for `SQL_DESC_NAME`, as it does for every other rejected IRD field; the host-only ABI case `set_desc_field_name_on_ird` pins it.
