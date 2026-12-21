# Multi-driver key resolution (Phase 10, host configuration)

Plan task: `multi-driver-key-adr` (docs-only ADR task; this spec is the frozen
contract for the follow-up implementation task `multi-driver-key-config`).
Branch: `feat/multi-driver-key-adr`. Scope: per-connection ODBCINST.INI driver
key resolution so multiple registered driver names (for example `flex-odbc` and
`flex-odbc-trino`) can each have their own ODBCINST driver key (endpoint,
launch, setup schema, `SqlGetInfo` overrides, `SqlDialect`). This is host
configuration resolution, not SQL Server behavior: it adds no SQL Server
baseline scenario, no capture, no `test-data/expected/*` change, no
`REQUIRED_SCENARIOS` change, and no `PENDING_REPLAY` entry. The baseline tool is
not run. The mock sidecar covers the wire.

Methods are named after the ODBC entrypoint without the `SQL` prefix:
`connect`, `driver_connect`, `get_info`, `alloc_handle`, `set_connect_attr`,
`get_connect_attr`, `free_handle`, `disconnect`, plus the host helpers
`select_driver_identifier`, `resolve_driver_key`, `plan_connect`,
`establish_sidecar`, `alloc_connect`, `connect_forwarded`,
`request_with_connection_then`, `dissolve`, `restore_connections`, `release`,
`register_channel`.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlallochandle-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconnectattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### `connect` — SQLConnect

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the specified value of the *ValuePtr* argument in **SQLSetConnectAttr** and substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
| 08002 | Connection name in use | (DM) The specified *ConnectionHandle* had already been used to establish a connection with a data source, and the connection was still open or the user was browsing for a connection. |
| 08004 | Server rejected the connection | The data source rejected the establishment of the connection for implementation-defined reasons. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was trying to connect failed before the function completed processing. |
| 28000 | Invalid authorization specification | The value specified for the argument *UserName* or the value specified for the argument *Authentication* violated restrictions defined by the data source. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | (DM) The Driver Manager was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The **SQLConnect** function was called, and before it completed execution, [SQLCancelHandle Function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLConnect** function was called again on the *ConnectionHandle*. Or, the **SQLConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function (not this one) was called for the *ConnectionHandle* and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *NameLength1*, *NameLength2*, or *NameLength3* was less than 0 but not equal to SQL\_NTS. (DM) The value specified for argument *NameLength1* exceeded the maximum length for a data source name. |
| HYT00 | Timeout expired | The query timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_LOGIN\_TIMEOUT. |
| HY114 | Driver does not support connection level asynchronous function execution | (DM) The application enabled the asynchronous operation on the connection handle before making the connection. However, the driver does not support asynchronous operations on the connection handle. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver specified by the data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the argument *ServerName* was not found in the system information, nor was there a default driver specification. |
| IM003 | Specified driver could not be connected to | (DM) The driver listed in the data source specification in system information was not found or could not be connected to for some other reason. |
| IM004 | Driver's SQLAllocHandle on SQL\_HANDLE\_ENV failed | (DM) During **SQLConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with a *HandleType* of SQL\_HANDLE\_ENV and the driver returned an error. |
| IM005 | Driver's SQLAllocHandle on SQL\_HANDLE\_DBC failed | (DM) During **SQLConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with a *HandleType* of SQL\_HANDLE\_DBC and the driver returned an error. |
| IM006 | Driver's SQLSetConnectAttr failed | During **SQLConnect**, the Driver Manager called the driver's **SQLSetConnectAttr** function and the driver returned an error. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| IM009 | Unable to connect to translation DLL | The driver was unable to connect to the translation DLL that was specified for the data source. |
| IM010 | Data source name too long | (DM) *\*ServerName* was longer than SQL\_MAX\_DSN\_LENGTH characters. |
| IM014 | The specified DSN contains an architecture mismatch between the Driver and Application | (DM) 32-bit application uses a DSN connecting to a 64-bit driver; or vice versa. |
| IM015 | Driver's SQLConnect on SQL\_HANDLE\_DBC\_INFO\_HANDLE failed | If a driver returns SQL\_ERROR, the Driver Manager will return SQL\_ERROR to the application and the connection will fail. For more information about SQL\_HANDLE\_DBC\_INFO\_TOKEN, see [Developing Connection-Pool Awareness in an ODBC Driver](../develop-driver/developing-connection-pool-awareness-in-an-odbc-driver). |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |
| S1118 | Driver does not support asynchronous notification | When the driver does not support asynchronous notification, you cannot set SQL\_ATTR\_ASYNC\_DBC\_EVENT or SQL\_ATTR\_ASYNC\_DBC\_RETCODE\_PTR. |

Comments (verbatim):

> The Driver Manager does not connect to a driver until the application calls a function (**SQLConnect**, **SQLDriverConnect**, or **SQLBrowseConnect**) to connect to the driver. Until that point, the Driver Manager works with its own handles and manages connection information. When the application calls a connection function, the Driver Manager checks whether a driver is currently connected to for the specified *ConnectionHandle*:
>
> - If a driver is not connected to, the Driver Manager connects to the driver and calls **SQLAllocHandle** with a *HandleType* of SQL\_HANDLE\_ENV, **SQLAllocHandle** with a *HandleType* of SQL\_HANDLE\_DBC, **SQLSetConnectAttr** (if the application specified any connection attributes), and the connection function in the driver. The Driver Manager returns SQLSTATE IM006 (Driver's **SQLSetConnectOption** failed) and SQL\_SUCCESS\_WITH\_INFO for the connection function if the driver returned an error for **SQLSetConnectAttr**. For more information, see [Connecting to a Data Source or Driver](../develop-app/connecting-to-a-data-source-or-driver).
> - If the specified driver is already connected to on the *ConnectionHandle*, the Driver Manager calls only the connection function in the driver. In this case, the driver must make sure that all connection attributes for the *ConnectionHandle* maintain their current settings.
> - If a different driver is connected to, the Driver Manager calls **SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_DBC, and then, if no other driver is connected to in that environment, it calls **SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_ENV in the connected driver and then disconnects that driver. It then performs the same operations as when a driver is not connected to.
>
> The driver then allocates handles and initializes itself.
>
> When the application calls **SQLDisconnect**, the Driver Manager calls **SQLDisconnect** in the driver. However, it does not disconnect the driver. This keeps the driver in memory for applications that repeatedly connect to and disconnect from a data source. When the application calls **SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_DBC, the Driver Manager calls **SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_DBC and then **SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_ENV in the driver, and then disconnects the driver.
>
> An ODBC application can establish more than one connection.

Driver Manager Guidelines (verbatim):

> The contents of \**ServerName* affect how the Driver Manager and a driver work together to establish a connection to a data source.
>
> - If \**ServerName* contains a valid data source name, the Driver Manager locates the corresponding data source specification in the system information and connects to the associated driver. The Driver Manager passes each **SQLConnect** argument to the driver.
> - If the data source name cannot be found or *ServerName* is a null pointer, the Driver Manager locates the default data source specification and connects to the associated driver. The Driver Manager passes to the driver the *UserName* and *Authentication* arguments unmodified, and "DEFAULT" for the *ServerName* argument.
> - If the *ServerName* argument is "DEFAULT", the Driver Manager locates the default data source specification and connects to the associated driver. The Driver Manager passes each **SQLConnect** argument to the driver.
> - If the data source name cannot be found or *ServerName* is a null pointer, and the default data source specification does not exist, the Driver Manager returns SQL\_ERROR with SQLSTATE IM002 (Data source name not found and no default driver specified).
>
> After it is connected to by the Driver Manager, a driver can locate its corresponding data source specification in the system information and use driver-specific information from the specification to complete its set of required connection information.

### `driver_connect` — SQLDriverConnect

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**OutConnectionString* was not large enough to return the entire connection string, so the connection string was truncated. The length of the untruncated connection string is returned in \**StringLength2Ptr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S00 | Invalid connection string attribute | An invalid attribute keyword was specified in the connection string (*InConnectionString*), but the driver was able to connect to the data source anyway. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the specified value pointed to by the *ValuePtr* argument in **SQLSetConnectAttr** and substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S08 | Error saving file DSN | The string in *\*InConnectionString* contained a **FILEDSN** keyword, but the .dsn file was not saved. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S09 | Invalid keyword | (DM) The string in *\*InConnectionString* contained a **SAVEFILE** keyword but not a **DRIVER** or a **FILEDSN** keyword. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
| 08002 | Connection name in use | (DM) The specified *ConnectionHandle* had already been used to establish a connection with a data source, and the connection was still open. |
| 08004 | Server rejected the connection | The data source rejected the establishment of the connection for implementation-defined reasons. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was attempting to connect failed before the **SQLDriverConnect** function completed processing. |
| 28000 | Invalid authorization specification | Either the user identifier or the authorization string, or both, as specified in the connection string (*InConnectionString*), violated restrictions defined by the data source. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*szMessageText* buffer describes the error and its cause. |
| HY000 | General error: Invalid file dsn | (DM) The string in \**InConnectionString* contained a FILEDSN keyword, but the name of the .dsn file was not found. |
| HY000 | General error: Unable to create file buffer | (DM) The string in \**InConnectionString* contained a FILEDSN keyword, but the .dsn file was unreadable. |
| HY001 | Memory allocation error | The Driver Manager was unable to allocate memory required to support execution or completion of the **SQLDriverConnect** function. The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The function was called, and before it completed execution, the [SQLCancelHandle function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLDriverConnect** function was called again on the *ConnectionHandle*. Or, the **SQLDriverConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) Another asynchronously executing function (not **SQLDriverConnect**) was called for the *ConnectionHandle* and was still executing when the **SQLDriverConnect** function was called. |
| HY013 | Memory management error | The **SQLDriverConnect** function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *StringLength1* was less than 0 and was not equal to SQL\_NTS. (DM) The value specified for argument *BufferLength* was less than 0. |
| HY092 | Invalid attribute/option identifier | (DM) The *DriverCompletion* argument was SQL\_DRIVER\_PROMPT, and the *WindowHandle* argument was a null pointer. |
| HY110 | Invalid driver completion | (DM) The value specified for the argument *DriverCompletion* was not equal to SQL\_DRIVER\_PROMPT, SQL\_DRIVER\_COMPLETE, SQL\_DRIVER\_COMPLETE\_REQUIRED, or SQL\_DRIVER\_NOPROMPT. (DM) Connection pooling was enabled, and the value specified for the argument *DriverCompletion* was not equal to SQL\_DRIVER\_NOPROMPT. |
| HYC00 | Optional feature not implemented | The driver does not support the version of ODBC behavior that the application requested. |
| HYT00 | Timeout expired | The login timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_LOGIN\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the specified data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the connection string (*InConnectionString*) was not found in the system information, and there was no default driver specification. (DM) ODBC data source and default driver information could not be found in the system information. |
| IM003 | Specified driver could not be loaded | (DM) The driver listed in the data source specification in the system information or specified by the **DRIVER** keyword was not found or could not be loaded for some other reason. |
| IM004 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_ENV failed | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with an *fHandleType* of SQL\_HANDLE\_ENV and the driver returned an error. |
| IM005 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_DBC failed. | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with an *fHandleType* of SQL\_HANDLE\_DBC and the driver returned an error. |
| IM006 | Driver's **SQLSetConnectAttr** failed | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLSetConnectAttr** function and the driver returned an error. |
| IM007 | No data source or driver specified; dialog prohibited | No data source name or driver was specified in the connection string, and *DriverCompletion* was SQL\_DRIVER\_NOPROMPT. |
| IM008 | Dialog failed | The driver attempted to display its login dialog box and failed.*WindowHandle* was a null pointer, and *DriverCompletion* was not SQL\_DRIVER\_NO\_PROMPT. |
| IM009 | Unable to load translation DLL | The driver was unable to load the translation DLL that was specified for the data source or for the connection. |
| IM010 | Data source name too long | (DM) The attribute value for the DSN keyword was longer than SQL\_MAX\_DSN\_LENGTH characters. |
| IM011 | Driver name too long | (DM) The attribute value for the **DRIVER** keyword was longer than 255 characters. |
| IM012 | DRIVER keyword syntax error | (DM) The keyword-value pair for the **DRIVER** keyword contained a syntax error. (DM) The string in *\*InConnectionString* contained a **FILEDSN** keyword, but the .dsn file did not contain a **DRIVER** keyword or a **DSN** keyword. |
| IM014 | The specified DSN contains an architecture mismatch between the Driver and Application | (DM) 32-bit application uses a DSN connecting to a 64-bit driver; or vice versa. |
| IM015 | Driver's SQLDriverConnect on SQL\_HANDLE\_DBC\_INFO\_HANDLE failed | If a driver returns SQL\_ERROR, the Driver Manager will return SQL\_ERROR to the application and the connection will fail. For more information about SQL\_HANDLE\_DBC\_INFO\_TOKEN, see [Developing Connection-Pool Awareness in an ODBC Driver](../develop-driver/developing-connection-pool-awareness-in-an-odbc-driver). |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |
| S1118 | Driver does not support asynchronous notification | When the driver does not support asynchronous notification, you cannot set SQL\_ATTR\_ASYNC\_DBC\_EVENT or SQL\_ATTR\_ASYNC\_DBC\_RETCODE\_PTR. |

Connection-string grammar (verbatim):

> *connection-string* ::= *empty-string*[;] | *attribute*[;] | *attribute*; *connection-string*
>
> *empty-string* ::=*attribute* ::= *attribute-keyword*=*attribute-value* | DRIVER=[{]*attribute-value*[}]
>
> *attribute-keyword* ::= DSN | UID | PWD | *driver-defined-attribute-keyword*
>
> *attribute-value* ::= *character-string*
>
> *driver-defined-attribute-keyword* ::= *identifier*
>
> where *character-string* has zero or more characters; *identifier* has one or more characters; *attribute-keyword* is not case-sensitive; *attribute-value* may be case-sensitive; and the value of the **DSN** keyword does not consist solely of blanks.

Keyword table (verbatim rows):

| Keyword | Attribute value description |
| --- | --- |
| **DSN** | Name of a data source as returned by **SQLDataSources** or the data sources dialog box of **SQLDriverConnect**. |
| **DRIVER** | Description of the driver as returned by the **SQLDrivers** function. For example, Rdb or SQL Server. |
| **UID** | A user ID. |
| **PWD** | The password corresponding to the user ID, or an empty string if there is no password for the user ID (PWD=;). |

Repeated keywords (verbatim):

> If any keywords are repeated in the connection string, the driver uses the value associated with the first occurrence of the keyword. If the **DSN** and **DRIVER** keywords are included in the same connection string, the Driver Manager and the driver use whichever keyword appears first.

Driver Manager Guidelines (verbatim):

> The Driver Manager constructs a connection string to pass to the driver in the *InConnectionString* argument of the driver's **SQLDriverConnect** function. The Driver Manager does not modify the *InConnectionString* argument passed to it by the application.
>
> The action of the Driver Manager is based on the value of the *DriverCompletion* argument:
>
> - SQL\_DRIVER\_PROMPT: If the connection string does not contain either the **DRIVER**, **DSN**, or **FILEDSN** keyword, the Driver Manager displays the Data Sources dialog box. It constructs a connection string from the data source name returned by the dialog box and any other keywords passed to it by the application. If the data source name returned by the dialog box is empty, the Driver Manager specifies the keyword-value pair DSN=Default. (This dialog box will not display a data source with the name "Default".)
> - SQL\_DRIVER\_COMPLETE or SQL\_DRIVER\_COMPLETE\_REQUIRED: If the connection string specified by the application includes the **DSN** keyword, the Driver Manager copies the connection string specified by the application. Otherwise, it takes the same actions as it does when *DriverCompletion* is SQL\_DRIVER\_PROMPT.
> - SQL\_DRIVER\_NOPROMPT: The Driver Manager copies the connection string specified by the application.
>
> If the connection string specified by the application contains the **DRIVER** keyword, the Driver Manager copies the connection string specified by the application.
>
> Using the connection string it has constructed, the Driver Manager determines which driver to use, connects to that driver, and passes the connection string it has constructed to the driver; for more information about the interaction of the Driver Manager and the driver, see the "Comments" section in [SQLConnect Function](sqlconnect-function). If the connection string does not contain the **DRIVER** keyword, the Driver Manager determines which driver to use as follows:
>
> 1. If the connection string contains the **DSN** keyword, the Driver Manager retrieves the driver associated with the data source from the system information.
> 2. If the connection string does not contain the **DSN** keyword or the data source is not found, the Driver Manager retrieves the driver associated with the Default data source from the system information. (For more information, see [Default Subkey](../install/default-subkey).) The Driver Manager changes the value of the **DSN** keyword in the connection string to "DEFAULT".
> 3. If the **DSN** keyword in the connection string is set to "DEFAULT", the Driver Manager retrieves the driver associated with the Default data source from the system information.
> 4. If the data source is not found and the Default data source is not found, the Driver Manager returns SQL\_ERROR with SQLSTATE IM002 (Data source not found and no default driver specified).

Driver Guidelines (verbatim):

> The driver checks whether the connection string passed to it by the Driver Manager contains the **DSN** or **DRIVER** keyword. If the connection string contains the **DRIVER** keyword, the driver cannot retrieve information about the data source from the system information. If the connection string contains the **DSN** keyword or does not contain either the **DSN** or the **DRIVER** keyword, the driver can retrieve information about the data source from the system information as follows:
>
> 1. If the connection string contains the **DSN** keyword, the driver retrieves the information for the specified data source.
> 2. If the connection string does not contain the **DSN** keyword, the specified data source is not found, or the **DSN** keyword is set to "DEFAULT", the driver retrieves the information for the Default data source.
>
> The driver uses any information it retrieves from the system information to augment the information passed to it in the connection string. If the information in the system information duplicates information in the connection string, the driver uses the information in the connection string.

### `get_info` — SQLGetInfo

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \*\*InfoValuePtr* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in \*\*StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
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

Comments (verbatim):

> **SQLGetInfo** returns SQLSTATE HY096 (Invalid argument value) for values of *InfoType* that are in the range of information types reserved for use by ODBC but are not defined by the version of ODBC supported by the driver. To determine what version of ODBC a driver complies with, an application calls **SQLGetInfo** with the SQL\_DRIVER\_ODBC\_VER information type. **SQLGetInfo** returns SQLSTATE HYC00 (Optional feature not implemented) for values of *InfoType* that are in the range of information types reserved for driver-specific use but are not supported by the driver.
>
> All calls to **SQLGetInfo** require an open connection, except when the *InfoType* is SQL\_ODBC\_VER, which returns the version of the Driver Manager.

Information Type Descriptions (verbatim rows):

| Information Type | ODBC Version | Description |
| --- | --- | --- |
| SQL\_DBMS\_NAME | 1.0 | A character string with the name of the DBMS product accessed by the driver. |
| SQL\_DBMS\_VER | 1.0 | A character string that indicates the version of the DBMS product accessed by the driver. The version is of the form ##.##.####, where the first two digits are the major version, the next two digits are the minor version, and the last four digits are the release version. The driver must render the DBMS product version in this form but can also append the DBMS product-specific version. For example, "04.01.0000 Rdb 4.1". |
| SQL\_DRIVER\_NAME | 1.0 | A character string with the file name of the driver used to access the data source. |
| SQL\_DRIVER\_ODBC\_VER | 2.0 | A character string with the version of ODBC that the driver supports. The version is of the form ##.##, where the first two digits are the major version and the next two digits are the minor version. SQL\_SPEC\_MAJOR and SQL\_SPEC\_MINOR define the major and minor version numbers. For the version of ODBC described in this manual, these are 3 and 0, and the driver should return "03.00".The ODBC Driver Manager will not modify the return value of SQLGetInfo(SQL\_DRIVER\_ODBC\_VER) to maintain backward compatibility for existing applications. The driver specifies which value will be returned. However, a driver that supports C data type extensibility must return 3.8 (or higher) when an application calls **SQLSetEnvAttr** to set SQL\_ATTR\_ODBC\_VERSION to 3.8. For more information, see [C Data Types in ODBC](../develop-app/c-data-types-in-odbc). |
| SQL\_DRIVER\_VER | 1.0 | A character string with the version of the driver and optionally, a description of the driver. At a minimum, the version is of the form ##.##.####, where the first two digits are the major version, the next two digits are the minor version, and the last four digits are the release version. |
| SQL\_ODBC\_VER | 1.0 | A character string with the version of ODBC to which the Driver Manager conforms. The version is of the form ##.##.0000, where the first two digits are the major version and the next two digits are the minor version. This is implemented only in the Driver Manager. |
| SQL\_TXN\_CAPABLE | 1.0 | Note: The information type was introduced in ODBC 1.0; each return value is labeled with the version in which it was introduced.An SQLUSMALLINT value describing the transaction support in the driver or data source:SQL\_TC\_NONE = Transactions not supported. (ODBC 1.0)SQL\_TC\_DML = Transactions can contain only Data Manipulation Language (DML) statements (**SELECT**, **INSERT**, **UPDATE**, **DELETE**). Data Definition Language (DDL) statements encountered in a transaction cause an error. (ODBC 1.0)SQL\_TC\_DDL\_COMMIT = Transactions can contain only DML statements. DDL statements (**CREATE TABLE**, **DROP INDEX**, and so on) encountered in a transaction cause the transaction to be committed. (ODBC 2.0)SQL\_TC\_DDL\_IGNORE = Transactions can contain only DML statements. DDL statements encountered in a transaction are ignored. (ODBC 2.0)SQL\_TC\_ALL = Transactions can contain DDL statements and DML statements in any order. (ODBC 1.0)(Because support of transactions is mandatory in SQL-92, a SQL-92 conformant driver [any level] will never return SQL\_TC\_NONE.) |

### `alloc_handle` — SQLAllocHandle

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_INVALID\_HANDLE, or SQL\_ERROR.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) The *HandleType* argument was SQL\_HANDLE\_STMT or SQL\_HANDLE\_DESC, but the connection specified by the *InputHandle* argument was not open. The connection process must be completed successfully (and the connection must be open) for the driver to allocate a statement or descriptor handle. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \**MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | (DM) The Driver Manager was unable to allocate memory for the specified handle. The driver was unable to allocate memory for the specified handle. |
| HY009 | Invalid use of null pointer | (DM) The *OutputHandlePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) The *HandleType* argument was SQL\_HANDLE\_DBC, and **SQLSetEnvAttr** has not been called to set the SQL\_ODBC\_VERSION environment attribute. (DM) An asynchronously executing function was called for the **InputHandle** and was still executing when the **SQLAllocHandle** function was called with **HandleType** set to SQL\_HANDLE\_STMT or SQL\_HANDLE\_DESC. |
| HY013 | Memory management error | The *HandleType* argument was SQL\_HANDLE\_DBC, SQL\_HANDLE\_STMT, or SQL\_HANDLE\_DESC; and the function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY014 | Limit on the number of handles exceeded | The driver-defined limit for the number of handles that can be allocated for the type of handle indicated by the *HandleType* argument has been reached. |
| HY092 | Invalid attribute/option identifier | (DM) The *HandleType* argument was not: SQL\_HANDLE\_ENV, SQL\_HANDLE\_DBC, SQL\_HANDLE\_STMT, or SQL\_HANDLE\_DESC. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The *HandleType* argument was SQL\_HANDLE\_DESC and the driver was an ODBC 2.*x* driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The *HandleType* argument was SQL\_HANDLE\_STMT, and the driver was not a valid ODBC driver. (DM) The *HandleType* argument was SQL\_HANDLE\_DESC, and the driver does not support allocating a descriptor handle. |

Comments (verbatim):

> **SQLAllocHandle** does not set the SQL\_ATTR\_ODBC\_VERSION environment attribute when it is called to allocate an environment handle; the environment attribute must be set by the application, or SQLSTATE HY010 (Function sequence error) will be returned when **SQLAllocHandle** is called to allocate a connection handle.
>
> Under a Driver Manager's environment handle, if there already exists a driver's environment handle, then **SQLAllocHandle** with a *HandleType* of SQL\_HANDLE\_ENV is not called in that driver when a connection is made, only **SQLAllocHandle** with a *HandleType* of SQL\_HANDLE\_DBC. If a driver's environment handle does not exist under the Driver Manager's environment handle, both SQLAllocHandle with a HandleType of SQL\_HANDLE\_ENV and SQLAllocHandle with a HandleType of SQL\_HANDLE\_DBC are called in the driver when the first connection handle of the environment is connected to the driver.
>
> The Driver Manager processes the **SQLAllocHandle** function and calls the driver's **SQLAllocHandle** function when the application calls **SQLConnect**, **SQLBrowseConnect**, or **SQLDriverConnect**. (For more information, see [SQLConnect Function](sqlconnect-function).)
>
> The actual connection that will be used is not determined by the Driver Manager until **SQLConnect** or **SQLDriverConnect** is called. The Driver Manager uses the connection options in the call to **SQLConnect** (or the connection keywords in the call to **SQLDriverConnect**) and the connection attributes set after connection allocation to determine which connection in the pool should be used. For more information, see [SQLConnect Function](sqlconnect-function).

### `set_connect_attr` — SQLSetConnectAttr

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr* and substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08002 | Connection name in use | The *Attribute* argument was SQL\_ATTR\_ODBC\_CURSORS, and the driver was already connected to the data source. |
| 08003 | Connection not open | (DM) An *Attribute* value was specified that required an open connection, but the *ConnectionHandle* was not in a connected state. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | The *Attribute* argument was SQL\_ATTR\_CURRENT\_CATALOG, and a result set was pending. |
| 25000 | Illegal operation while in a local transaction | A connection was in a local transaction while attempting to enlist in a distributed transaction connection (DTC) by setting the connection attribute SQL\_ATTR\_ENLIST\_IN\_DTC. A connection is already enlisted in a DTC. A connection has been enlisted in a distributed transaction connection and a local transaction was started by setting SQL\_ATTR\_AUTOCOMMIT to SQL\_AUTOCOMMIT\_OFF. |
| 3D000 | Invalid catalog name | The *Attribute* argument was SQL\_CURRENT\_CATALOG, and the specified catalog name was invalid. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The **SQLSetConnectAttr** function was called, and before it completed execution, the [SQLCancelHandle function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLSetConnectAttr** function was called again on the *ConnectionHandle*. Or, the **SQLSetConnectAttr** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The *Attribute* argument identified a connection attribute that required a string value, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for a *StatementHandle* associated with the *ConnectionHandle* and was still executing when **SQLSetConnectAttr** was called. (DM) An asynchronously executing function (not this one) was called for the *ConnectionHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *ConnectionHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for a *StatementHandle* associated with the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) **SQLBrowseConnect** was called for the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before **SQLBrowseConnect** returned SQL\_SUCCESS\_WITH\_INFO or SQL\_SUCCESS. |
| HY011 | Attribute cannot be set now | The *Attribute* argument was SQL\_ATTR\_TXN\_ISOLATION, and a transaction was open. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL\_ATTR\_ACCESS\_MODE or SQL\_ATTR\_ASYNC\_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL\_ATTR\_TRACEFILE or SQL\_ATTR\_TRANSLATE\_LIB, and *ValuePtr* was an empty string. |
| HY090 | Invalid string or buffer length | *(DM) \*ValuePtr* is a character string, and the *StringLength* argument was less than 0 but was not SQL\_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. (DM) The value specified for the argument *Attribute* was a read-only attribute. |
| HY114 | Driver does not support connection-level asynchronous function execution | (DM) An application attempted to enable asynchronous function execution with SQL\_ATTR\_ASYNC\_DBC\_FUNCTIONS\_ENABLE for a driver that does not support asynchronous connection operations. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about the suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HY121 | Cursor Library and Driver-Aware Pooling cannot be enabled at the same time | For more information, see [Driver-Aware Connection Pooling](../develop-app/driver-aware-connection-pooling). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC connection or statement attribute for the version of ODBC supported by the driver but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *ConnectionHandle* does not support the function. |
| IM009 | Unable to load translation DLL | The driver was unable to load the translation DLL that was specified for the connection. This error can be returned only when *Attribute* is SQL\_ATTR\_TRANSLATE\_LIB. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |
| S1118 | Driver does not support asynchronous notification | SQL\_ATTR\_ASYNC\_DBC\_EVENT was set (after the connection was made) but asynchronous notification is not supported by the driver. |

Comments (verbatim):

> An application can call **SQLSetConnectAttr** at any time between the time the connection is allocated and freed. All connection and statement attributes successfully set by the application for the connection persist until **SQLFreeHandle** is called on the connection. For example, if an application calls **SQLSetConnectAttr** before connecting to a data source, the attribute persists even if **SQLSetConnectAttr** fails in the driver when the application connects to the data source; if an application sets a driver-specific attribute, the attribute persists even if the application connects to a different driver on the connection.
>
> Some connection attributes can be set only before a connection has been made; others can be set only after a connection has been made. The following table indicates those connection attributes that must be set either before or after a connection has been made. *Either* indicates that the attribute can be set either before or after connection.

| Attribute | Set before or after connection? |
| --- | --- |
| SQL\_ATTR\_ACCESS\_MODE | Either[1] |
| SQL\_ATTR\_ASYNC\_DBC\_EVENT | Either |
| SQL\_ATTR\_ASYNC\_DBC\_FUNCTIONS\_ENABLE | Either[4] |
| SQL\_ATTR\_ASYNC\_DBC\_PCALLBACK | Either |
| SQL\_ATTR\_ASYNC\_DBC\_PCONTEXT | Either |
| SQL\_ATTR\_ASYNC\_ENABLE | Either[2] |
| SQL\_ATTR\_AUTO\_IPD | Either |
| SQL\_ATTR\_AUTOCOMMIT | Either[5] |
| SQL\_ATTR\_CONNECTION\_DEAD | After |
| SQL\_ATTR\_CONNECTION\_TIMEOUT | Either |
| SQL\_ATTR\_CURRENT\_CATALOG | Either[1] |
| SQL\_ATTR\_DBC\_INFO\_TOKEN | After |
| SQL\_ATTR\_ENLIST\_IN\_DTC | After |
| SQL\_ATTR\_LOGIN\_TIMEOUT | Before |
| SQL\_ATTR\_METADATA\_ID | Either |
| SQL\_ATTR\_ODBC\_CURSORS | Before |
| SQL\_ATTR\_PACKET\_SIZE | Before |
| SQL\_ATTR\_QUIET\_MODE | Either |
| SQL\_ATTR\_TRACE | Either |
| SQL\_ATTR\_TRACEFILE | Either |
| SQL\_ATTR\_TRANSLATE\_LIB | After |
| SQL\_ATTR\_TRANSLATE\_OPTION | After |
| SQL\_ATTR\_TXN\_ISOLATION | Either[3] |

### `get_connect_attr` — SQLGetConnectAttr

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The data returned in \**ValuePtr* was truncated to be *BufferLength* minus the length of a null-termination character. The length of the untruncated string value is returned in *\*StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) An *Attribute* value that required an open connection was specified. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned from the diagnostic data structure by the argument *MessageText* in **SQLGetDiagField** describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQLBrowseConnect** was called for the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before **SQLBrowseConnect** returned SQL\_SUCCESS\_WITH\_INFO or SQL\_SUCCESS. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *ConnectionHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and BufferLength was less than zero but not equal to SQL\_NTS. |
| HY092 | Invalid attribute/option identifier | The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. |
| HY114 | Driver does not support connection-level asynchronous function execution | (DM) An application attempted to enable asynchronous function execution with SQL\_ATTR\_ASYNC\_DBC\_FUNCTIONS\_ENABLE for a driver that does not support asynchronous connection operations. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC connection attribute for the version of ODBC supported by the driver, but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *ConnectionHandle* does not support the function. |

Comments (verbatim):

> Depending on the attribute, an application does not have to establish a connection before calling **SQLGetConnectAttr**. However, if **SQLGetConnectAttr** is called and the specified attribute does not have a default and has not been set by a prior call to **SQLSetConnectAttr**, **SQLGetConnectAttr** will return SQL\_NO\_DATA.

### Appendix A — ODBC error codes

Class rule (verbatim):

> The character string value returned for an SQLSTATE consists of a two-character class value followed by a three-character subclass value. A class value of "01" indicates a warning and is accompanied by a return code of SQL\_SUCCESS\_WITH\_INFO. Class values other than "01," except for the class "IM," indicate an error and are accompanied by a return value of SQL\_ERROR. The class "IM" is specific to warnings and errors that derive from the implementation of ODBC itself. The subclass value "000" in any class indicates that there is no subclass for that SQLSTATE. The assignment of class and subclass values is defined by SQL-92.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Can be returned from |
| --- | --- | --- |
| 08001 | Client unable to establish connection | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| 08002 | Connection name in use | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** **SQLSetConnectAttr** |
| 08003 | Connection not open | **SQLAllocHandle** **SQLDisconnect** **SQLEndTran** **SQLGetConnectAttr** **SQLGetInfo** **SQLNativeSql** **SQLSetConnectAttr** |
| 08004 | Server rejected the connection | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| 08S01 | Communication link failure | **SQLBrowseConnect** **SQLColumnPrivileges** **SQLColumns** **SQLConnect** **SQLCopyDesc** **SQLDescribeCol** **SQLDescribeParam** **SQLDriverConnect** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetConnectAttr** **SQLGetData** **SQLGetDescField** **SQLGetDescRec** **SQLGetFunctions** **SQLGetInfo** **SQLGetTypeInfo** **SQLMoreResults** **SQLNativeSql** **SQLNumParams** **SQLNumResultCols** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLPutData** **SQLSetConnectAttr** **SQLSetDescField** **SQLSetDescRec** **SQLSetEnvAttr** **SQLSetStmtAttr** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
| 28000 | Invalid authorization specification | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| HY000 | General error | All ODBC functions except:**SQLError** **SQLGetDiagField** **SQLGetDiagRec** |
| HY090 | Invalid string or buffer length | **SQLBindCol** **SQLBindParameter** **SQLBrowseConnect** **SQLBulkOperations** **SQLColAttribute** **SQLColumnPrivileges** **SQLColumns** **SQLConnect** **SQLDataSources** **SQLDescribeCol** **SQLDriverConnect** **SQLDrivers** **SQLExecDirect** **SQLExecute** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetConnectAttr** **SQLGetCursorName** **SQLGetData** **SQLGetDescField** **SQLGetInfo** **SQLGetStmtAttr** **SQLNativeSql** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLPutData** **SQLSetConnectAttr** **SQLSetCursorName** **SQLSetDescField** **SQLSetDescRec** **SQLSetEnvAttr** **SQLSetStmtAttr** **SQLSetPos** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
| HY096 | Invalid information type | **SQLGetInfo** |
| HYC00 | Optional feature not implemented | **SQLBindCol** **SQLBindParameter** **SQLBulkOperations** **SQLColAttribute** **SQLColumnPrivileges** **SQLColumns** **SQLDriverConnect** **SQLEndTran** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetConnectAttr** **SQLGetData** **SQLGetEnvAttr** **SQLGetInfo** **SQLGetStmtAttr** **SQLGetTypeInfo** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLSetConnectAttr** **SQLSetEnvAttr** **SQLSetPos** **SQLSetStmtAttr** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
| IM001 | Driver does not support this function | All ODBC functions except:**SQLAllocHandle** **SQLDataSources** **SQLDrivers** **SQLFreeHandle** **SQLGetFunctions** |
| IM002 | Data source name not found and no default driver specified | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM003 | Specified driver could not be loaded | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM004 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_ENV failed | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM005 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_DBC failed | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM006 | Driver's **SQLSetConnectAttr** failed | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM009 | Unable to load translation DLL | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** **SQLSetConnectAttr** |
| IM010 | Data source name too long | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM014 | Invalid name of File DSN | **SQLDriverConnect** |

## Frozen design (architect)

Current code facts (verified; cite these in the implementation):

- `sdk/src/config.rs:40` `DRIVER_NAME = "flex-odbc"`;
  `sdk/src/config.rs:319` `select_driver_identifier(explicit, dsn_driver)`
  (explicit wins, blank counts as absent);
  `sdk/src/config.rs:331` `looks_like_driver_path` (contains `\` or `/`, or
  ends `.dll`); `sdk/src/config.rs:337` `resolve_driver_key(base, identifier)`
  (None/blank -> `flex-odbc`; direct subkey; path-like identifier matches a
  subkey's `Driver` value case-insensitively; fallback `flex-odbc`);
  `sdk/src/config.rs:476` `DriverConfig::load()` = `load_for_driver(None)`;
  `sdk/src/config.rs:482` `DriverConfig::load_for_driver(Some(identifier))`
  used by the setup engine (`sdk/src/odbc/setup_glue.rs:263`).
- `sdk/src/odbc/handles/env.rs:74` `Environment` owns one `Arc<Channel>`,
  `config_failure`, `info_overrides`, `advertised_info`, `normalizer`,
  `launcher_released`, `next_request_id`, `seams`, `diags`, `connections`.
  `establish_sidecar()` (`env.rs:220`) calls `DriverConfig::load()` (always
  `flex-odbc`) at `SQLAllocHandle(ENV)`; config discovery failure -> host-only
  env with stored `IM002`/`IM001` (`env.rs:268`); launch failure -> allocation
  error; transport/handshake failure -> host-only with `08001`/`HY000`
  (`env.rs:278`, `env.rs:291`). `install_sidecar` (`env.rs:329`) registers the
  launcher channel by `launch.key`; `dissolve` (`env.rs:779`) / `Drop`
  (`env.rs:824`) release the launcher and close the channel;
  `restore_connections` (`env.rs:545`) re-allocates a server-side connection
  for every DBC in `env.connections` on reopen.
- `sdk/src/odbc/handles/channel.rs:95` `Channel` is one gRPC channel + idle
  close/reopen lifecycle; `launch_key`, `idle_timeout`, `connected`,
  `in_flight` (`channel.rs:72`).
- `sdk/src/odbc/handles/connection.rs:21` `Connection` has `env`,
  `connection_id: AtomicU64`, `connected`, `ever_connected`, `attributes`,
  `normalizer: Mutex<Option<Arc<Normalizer>>>`, `dbms_cache`, `diags`;
  `release()` (`connection.rs:180`) sends best-effort `disconnect`/
  `free_connect` notices.
- `sdk/src/odbc/connect.rs:54` `connect` -> `connect_precheck` (stored config
  failure, already open `08002`, missing env `08001`; `connect.rs:81`,
  `connect.rs:89`) -> empty string `08001` -> `resolved_connection_string`
  (DSN completion via `OdbcIni::resolve`) -> `connect_forwarded`;
  `alloc_connect` (`connect.rs:196`) sends `AllocConnectRequest` on the env
  channel (or host-only DBC with id 0 when `env.config_failure().is_some()`);
  `connect_forwarded_with_deadline` (`connect.rs:318`) reads
  `env.auth_capabilities()`, parses the string, `sql_dialect_override`
  (`connect.rs:414`), auth selection, `send_connect` (`connect.rs:642`).
- `sdk/src/odbc/ffi/connection.rs:46` `SQLConnect`/`SQLConnectW` (`:131`) build
  `DSN=<server>;UID=...;PWD=...` and call `connect`; empty server -> `IM002`;
  `SQLDriverConnect` (`:210`)/`SQLDriverConnectW` (`:325`) call `plan_connect`
  then `connect`/`connect_forwarded`; `SQLSetConnectAttr` (`:940`)/
  `SQLGetConnectAttr` (`:1117`) forward to the sidecar via `request_attribute`
  (`sdk/src/odbc/ffi/common.rs:243`) using `dbc.connection_id()` and work
  before connect; `SQLGetInfo` (`:433`) host-owned values are available on an
  allocated-but-never-connected DBC (`ffi/connection.rs:518-531`).
- `sdk/src/odbc/setup_glue.rs:47` `plan_connect` computes
  `identity = select_driver_identifier(explicit DRIVER, stored DSN Driver).unwrap_or("flex-odbc")`
  (`setup_glue.rs:99-103`), loads the setup engine for that identity
  (`setup_glue.rs:263`), and returns `ConnectPlan::Completed(completed_string)`;
  `complete_connection_string`/`complete_prompted_connection_string` emit
  `DRIVER=<value>` when the DSN has a `Driver` value or the app supplied
  `DRIVER=`; `HostConnectionTester::test` (`setup_glue.rs:321`) allocates a
  fresh env (default `flex-odbc`), `establish_sidecar()`, `alloc_connect`,
  `connect_test_connection` (`setup_glue.rs:443`) with a string including
  `DRIVER=<request.driver>` (`test_connection_string`, `setup_glue.rs:407`);
  `HostEnumerator::enumerate` (`setup_glue.rs:370`) loads
  `DriverConfig::load_for_driver(Some(&request.driver))` and
  `sdk/src/odbc/enumerate.rs:65` establishes a transient env with that plan,
  `alloc_connect`, and `connect_with_string` with the rendered values (which
  may not include `DRIVER=`).
- `sdk/src/setup_engine/registry.rs:161` `OdbcIni::read_dsn` (user then system,
  not merged); `OdbcIni::resolve` (`:210`) returns None if an explicit `DRIVER`
  is present (presence-based, even blank; `:212`), no usable DSN, unregistered
  DSN, or registry error; else `dsn::complete_connection_string`.
- `sdk/src/odbc/info.rs:109` `get_info` precedence
  `env.info_override(info_type).or_else(|| env.advertised_info(info_type)).or_else(|| host_value(info_type)).unwrap_or_else(default)`
  (`info.rs:124-130`); `host_value(SQL_DRIVER_NAME) = "flex_odbc.dll"`
  (`info.rs:457`).
- `sdk/src/launcher.rs:38` launcher registry keyed by the driver key
  (`LaunchKey` = driver key only); `register_channel(key, Weak<Channel>)`
  (`launcher.rs:1318`); `release(key)` (`launcher.rs:1387`).
- `docs/adr/0001-sidecar-per-environment.md` decision 1 ("All connections under
  one environment share one process"), decision 5 (configuration);
  `docs/adr/0021-sidecar-launch.md` decision 2 ("A launched process is shared;
  a session is per environment"), decision 3 (idle stop);
  `docs/adr/0028-hello-capability-advertisement.md` decision 5
  (environment-scoped advertisement and overrides);
  `docs/test-specs/phase-6/config-bad-driver-diagnostic.md` (frozen rule: the
  four connect entrypoints report the stored config failure before DSN
  resolution or any request); `docs/test-specs/phase-6/connect-dsn-resolution.md`
  (Driver Guidelines, explicit DRIVER suppresses DSN lookup);
  `docs/test-specs/phase-4/sql-get-info.md`; `docs/developer/grpc-deployment.md`;
  `BUILD.md` lines 426-433.

Decisions to freeze:

1. **Driver identifier resolution at connect.** One shared resolution function
   in `sdk/src/config.rs` used by the setup engine and the connect path.
   Inputs:
   - `SQLDriverConnect`/`SQLDriverConnectW`: the connection string's explicit
     `DRIVER=` value (presence-based, ASCII case-insensitive; a blank `DRIVER=`
     counts as absent for the identifier but still suppresses the DSN lookup
     per the reference Driver Guidelines and `OdbcIni::resolve`); otherwise the
     `DSN=` entry's `Driver=` value from ODBC.INI (user scope then system
     scope, as `OdbcIni::read_dsn`); otherwise none.
   - `SQLConnect`/`SQLConnectW`: the `DSN=` entry's `Driver=` value (the host
     builds `DSN=<server>;UID=...;PWD=...` and resolves the DSN); otherwise
     none.
   - A prompted `SQLDriverConnect` uses the identity the setup engine already
     selected (`select_driver_identifier(explicit DRIVER, stored DSN Driver)`
     with `flex-odbc` fallback); the completed connection string carries
     `DRIVER=<identity>` when the DSN has a `Driver` value or the application
     supplied `DRIVER=`, so the connect path resolves the same key from the
     completed string; when neither supplies a driver, the identity is
     `flex-odbc` and the completed string carries no `DRIVER=`, which resolves
     to `flex-odbc`.
   - An unparseable connection string, a missing/unregistered DSN, or a DSN
     without a `Driver` value yields no identifier.
   - The identifier resolves to an ODBCINST.INI subkey through the existing
     `resolve_driver_key` rules: blank/absent -> `flex-odbc`; a direct subkey
     name (driver description or DLL path); a path-like identifier (contains
     `\` or `/`, or ends `.dll`) matches a subkey's `Driver` value
     case-insensitively; otherwise the `flex-odbc` fallback. The resolved
     subkey name is the connection's **driver key**.
   - The host reads a driver key's configuration once per (environment, driver
     key) session, not once per connection; a later registry edit affects only
     a later environment (existing ADR 0028 §5 rule).

2. **Session model.** The environment keeps one sidecar session per driver key.
   The default `flex-odbc` session is established at `SQLAllocHandle(ENV)`
   exactly as today (load the `flex-odbc` key, install overrides and
   `SqlDialect`, build the gRPC plan, connect/launch, `hello`/`alloc_env`,
   install channel and hello advertisement; discovery failure -> host-only with
   stored `IM002`/`IM001`; launch failure -> allocation error;
   transport/handshake failure -> host-only with `08001`/`HY000`). A **session**
   owns everything per-driver-key today: the `Channel` (sidecar, plan, launch
   key, idle close, reopen), the `SqlGetInfo` overrides, the hello
   advertisement, the default `SqlDialect` normalizer, the stored config
   failure, and the `alloc_env` session. The environment keeps the shared
   state: ODBC version, connections set, diagnostics, request-id counter, OAuth2
   seams, launcher release. At connect, resolve the connection's driver key:
   the default key uses the default session (no change); another key gets or
   establishes that key's session on the environment (reuse an open or
   idle-closed session; otherwise load the key's configuration and establish it
   with the same rules; a discovery failure `IM002`/`IM001`, a
   config-defect/transport/handshake failure `08001`/`HY000`, or a launch
   failure `08001` is reported on the connecting DBC, not on the environment
   handle; a failed session establishment is not cached, so a later connect
   retries). The session's hello advertisement, `SqlGetInfo` overrides, and
   `SqlDialect` apply to connections bound to it. Per-environment serialization
   (ADR 0002) becomes per-session serialization: one data request outstanding
   per session/channel; different sessions may run concurrently. The launcher
   registry stays keyed by driver key (ADR 0021 decision 2); each session
   registers its channel under its own launch key; environment free/drop
   releases every session's launch key. `SQLFreeHandle(ENV)` sends `free_env`
   on every open session and closes every channel; an idle-closed session sends
   nothing; freeing an environment with live connections remains `HY010`. The
   idle stop per launched process is unchanged (ADR 0021 decision 3). This
   amends ADR 0001 decision 1, ADR 0021 decision 2, and ADR 0028 decision 5
   (environment-scoped -> per (environment, driver key) session).

3. **Connection binding.** `SQLAllocHandle(DBC)` is unchanged: it sends
   `alloc_connect` on the default `flex-odbc` session (or allocates a host-only
   DBC with connection id 0 when the default session is host-only) and binds
   the DBC to the default session. At connect, after resolving the driver key:
   the default key keeps the DBC on the default session and its existing
   connection id; another key establishes/reuses that key's session, sends
   `alloc_connect` on it (bounded by the login deadline), binds the DBC to that
   session and its new connection id, and releases the default session's
   connection object with a best-effort `free_connect` notice (no reopen; a
   host-only default session sends nothing). If the resolved session's
   `alloc_connect` fails, the connect fails with the mapped SQLSTATE and the
   DBC stays bound to the default session (unconnected), so a later connect can
   retry. Every request that embeds a connection id uses the bound session's
   channel and the bound connection id. A reopen of a session re-allocates the
   server-side connection only for the DBCs bound to that session. Pre-connect
   forwarded attributes: `SQLSetConnectAttr`/`SQLSetConnectAttrW` before
   connect continue to forward immediately to the default session (preserving
   the immediate verdict and pre-connect `SQLGetConnectAttr` read-back); the
   host records each successful forwarded set (attribute id and value) on the
   DBC; when connect binds the DBC to a non-default session, the host replays
   the recorded sets in order on the new connection object after
   `alloc_connect` and before `connect`; a replay rejection fails the connect
   with the reply's SQLSTATE. Host-owned attributes and the deadline mirror are
   already per-DBC and need no replay. After connect, sets and gets go to the
   bound session. `SQLDisconnect` and `SQLFreeHandle(DBC)` operate on the bound
   session as today; a DBC that never connected stays bound to the default
   session.

4. **Configuration scope.** After connect, the connection's driver key
   determines the sidecar endpoint/launch/TLS/auth material (the session's
   plan), the `SqlGetInfo` overrides and hello advertisement used by
   `SQLGetInfo` (the bound session's maps), the default `SqlDialect` normalizer
   (the bound session's `SqlDialect`), with the connection-string/DSN
   `SqlDialect` override still winning over the driver-key default and `tsql`
   as the final fallback, and the setup schema/provider (already per
   identifier). Before connect (allocated-but-never-connected DBC), host-owned
   `SQLGetInfo` values use the default session's overrides and advertisement,
   as today; the Windows DM's pre-connect probe is unchanged. After a later
   disconnect, the connection keeps its bound session's configuration for the
   `08003` rule (host-owned values are `08003` after disconnect except
   `SQL_ODBC_VER`, unchanged). `SQL_DRIVER_NAME` stays `"flex_odbc.dll"`: the
   reference defines it as the file name of the driver used to access the data
   source, and every registered driver name is the same `flex_odbc.dll` host;
   it is not the ODBCINST.INI key name. A driver key that wants a different
   reported name uses the existing `SqlGetInfo.SQL_DRIVER_NAME` override.
   `SQL_DRIVER_VER` and `SQL_DRIVER_ODBC_VER` are unchanged. `SQLGetInfo`
   forwarded values (`SQL_DBMS_NAME`, `SQL_DBMS_VER`) and `SQL_TXN_CAPABLE`
   come from the bound session's sidecar; the per-connection `DbmsCache` is
   cleared on disconnect and on a session rebind.

5. **Compatibility and fallback.** Existing DSNs and connection strings that
   name `flex-odbc`, name no driver, or name an unregistered driver behave
   exactly as today: the identifier resolves to the `flex-odbc` key (or the
   fallback), the default session is used, and no new wire frame is sent. A
   blank `DRIVER=` suppresses the DSN lookup and resolves to the `flex-odbc`
   fallback; it does not read the DSN's `Driver=`. An explicit `DRIVER=` wins
   over the DSN's `Driver=` when both appear (first occurrence wins per the
   reference; the host's parser keeps the first occurrence;
   `select_driver_identifier` gives the explicit value precedence). A
   registered driver key that is present but unusable (missing `ProtocolType`,
   non-string required value, bad endpoint, missing TLS material, etc.) reports
   its own `IM001`; a missing key reports `IM002`; a transport/handshake failure
   reports `08001`/`HY000`. These are reported on the connecting DBC, not on the
   environment handle, when the key is non-default. A missing or unusable
   default `flex-odbc` key does not block a connection that resolves to another
   registered key: the connect path resolves the connection's driver key before
   consulting the default session's stored config failure; the stored default
   failure applies only when the connection resolves to the default key. This
   amends the phase-6 frozen rule
   (`docs/test-specs/phase-6/config-bad-driver-diagnostic.md`) "the four
   connect entrypoints report the stored SQLSTATE before DSN resolution or any
   request": the host resolves the connection's driver key first (which may
   read ODBC.INI for a `DSN=`), and reports the stored default failure when the
   resolved key is the default key; no sidecar request is sent on the default
   session. The observable behavior for a DBC whose connection resolves to the
   default key is unchanged (same SQLSTATE, no sidecar request). The
   empty-connection-string `08001`, empty-`SQLConnect`-DSN `IM002`, and
   already-open `08002` checks keep their order before driver-key resolution.
   No wire protocol change: the same requests and responses; a session is
   another `hello`/`alloc_env`/`alloc_connect`/`connect` sequence on its own
   channel; no proto field, capability bit, or envelope change.

6. **Setup engine.** `ConfigDSN`/`ConfigDSNW` keep using `lpszDriver`; the
   connect prompt keeps using `select_driver_identifier(explicit DRIVER,
   stored DSN Driver)` with `flex-odbc` fallback; the Test button's
   `test_connection_string` includes `DRIVER=<request.driver>` so the connect
   path resolves the same key; the enumeration probe
   (`HostEnumerator`/`enumerate.rs`) binds its transient environment/connection
   to the driver key it loaded (`request.driver`), not the default: the probe
   must pass the driver identity explicitly or include `DRIVER=<request.driver>`
   in the probe's connection string so its transient connection uses the loaded
   key's session rather than the default.

7. **Tests.** Unit tests in `sdk/src/config.rs`, `sdk/src/odbc/connect.rs`,
   `sdk/src/odbc/handles/env.rs` for identifier resolution, session map,
   binding, pre-connect attribute replay, configuration scope, and fallback.
   ABI tests in `sdk/abi-tests/` registering two driver keys under the test
   ODBCINST root (default `flex-odbc` and a second key, e.g. `flex-odbc-alt`)
   pointing at two mock sidecars (or one mock with distinct
   endpoints/overrides/dialects): `SQLConnect` to a DSN whose `Driver=` is the
   second key; `SQLDriverConnect` with `DRIVER=<second key>`, blank `DRIVER=`,
   and `DSN=`; two connections under one environment, one per key, each seeing
   its own `SqlGetInfo` override and `SqlDialect` normalization; missing default
   `flex-odbc` key with a registered second key (ENV host-only, second-key
   connect succeeds, default-key connect reports stored `IM002`); unusable
   second key `IM001`; missing second key `IM002`; pre-connect forwarded
   attribute replay; `SQL_DRIVER_NAME` `"flex_odbc.dll"` on both keys unless
   overridden. No SQL Server baseline scenarios, no capture, no
   `REQUIRED_SCENARIOS` change. Docs updates:
   `docs/developer/grpc-deployment.md`, `BUILD.md`.

## Part 1 — Driver identifier resolution

### Contract

1. One shared resolution function in `sdk/src/config.rs` is used by the setup
   engine and the connect path. It takes the explicit `DRIVER=` value (if any)
   and the resolved DSN's `Driver=` value (if any), and returns the driver key.
2. `select_driver_identifier(explicit, dsn_driver)` keeps its current rule:
   the explicit value wins when non-blank after trimming; a blank explicit
   value counts as absent; otherwise the DSN value when non-blank; otherwise
   `None`.
3. `resolve_driver_key(base, identifier)` keeps its current rules:
   - `None` or blank -> the `flex-odbc` subkey.
   - A direct subkey name (driver description or DLL path) -> that subkey.
   - A path-like identifier (contains `\` or `/`, or ends `.dll`
     case-insensitively) -> the first subkey (sorted by ASCII-lowercased name)
     whose `Driver` value equals the identifier after `/` -> `\` normalization
     and trimming, compared ASCII case-insensitively.
   - Otherwise -> the `flex-odbc` subkey.
4. The resolved subkey name is the connection's **driver key**. It is the
   ODBCINST.INI subkey name, not the `Driver` value and not the reported
   `SQL_DRIVER_NAME`.
5. The connect path resolves the driver key from the connection string as
   follows:

| Entrypoint | Explicit `DRIVER=` | DSN `Driver=` | Result |
| --- | --- | --- | --- |
| `SQLDriverConnect`/`W` | present, non-blank | any | explicit value (first occurrence) |
| `SQLDriverConnect`/`W` | present, blank | any | `flex-odbc` fallback; DSN lookup suppressed |
| `SQLDriverConnect`/`W` | absent | present, non-blank | DSN `Driver=` value |
| `SQLDriverConnect`/`W` | absent | absent/blank/unregistered DSN | `flex-odbc` fallback |
| `SQLDriverConnect`/`W` | unparseable string | n/a | `flex-odbc` fallback |
| `SQLConnect`/`W` | n/a | present, non-blank | DSN `Driver=` value |
| `SQLConnect`/`W` | n/a | absent/blank/unregistered DSN | `flex-odbc` fallback |

6. A prompted `SQLDriverConnect` uses the identity the setup engine selected
   (`select_driver_identifier(explicit DRIVER, stored DSN Driver)` with
   `flex-odbc` fallback). The completed connection string carries
   `DRIVER=<identity>` when the DSN has a `Driver` value or the application
   supplied `DRIVER=`; when neither supplies a driver, the identity is
   `flex-odbc` and the completed string carries no `DRIVER=`, which resolves to
   `flex-odbc`.
7. The host reads a driver key's configuration once per (environment, driver
   key) session, not once per connection. A later registry edit affects only a
   later environment (ADR 0028 §5).
8. The DSN lookup is the existing `OdbcIni::read_dsn` order: user scope
   (`HKCU\SOFTWARE\ODBC\ODBC.INI\<DSN>`), then system scope
   (`HKLM\...`), stopping at the first scope that has the section; the scopes
   are not merged. An explicit `DRIVER=` suppresses the lookup entirely
   (presence-based, even blank), per the reference Driver Guidelines and
   `OdbcIni::resolve` (`sdk/src/setup_engine/registry.rs:210-212`).

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/config.rs` | `select_driver_identifier_prefers_explicit_and_treats_blank_as_absent` | explicit non-blank wins; blank explicit falls back to DSN; blank DSN yields `None` |
| unit | `resolve_driver_key_defaults_to_flex_odbc_for_absent_or_blank` | `None`, `""`, `"   "` -> `flex-odbc` |
| unit | `resolve_driver_key_matches_a_direct_subkey_name` | a registered subkey name (description) resolves to itself |
| unit | `resolve_driver_key_matches_a_path_like_identifier_to_the_driver_value` | a DLL path containing `\` or `/`, or ending `.dll`, matches the subkey whose `Driver` value equals it |
| unit | `resolve_driver_key_path_match_is_case_insensitive_and_normalizes_slashes` | `/` and `\` forms and case differences match |
| unit | `resolve_driver_key_falls_back_to_flex_odbc_for_an_unregistered_identifier` | an unregistered description or path -> `flex-odbc` |
| unit | `load_for_driver_reads_the_named_key_and_falls_back_to_flex_odbc` | `load_for_driver(Some("flex-odbc-alt"))` reads that key; `None`/blank reads `flex-odbc` |

## Part 2 — Session model

### Contract

1. The environment keeps one sidecar session per driver key. A **session** owns
   the `Channel` (sidecar, plan, launch key, idle close, reopen), the
   `SqlGetInfo` overrides, the hello advertisement, the default `SqlDialect`
   normalizer, the stored config failure, and the `alloc_env` session.
2. The environment keeps the shared state: ODBC version, the connections set,
   diagnostics, the request-id counter, the OAuth2 seams, and the launcher
   release flag.
3. The default `flex-odbc` session is established at `SQLAllocHandle(ENV)`
   exactly as today: load the `flex-odbc` key, install overrides and
   `SqlDialect`, build the gRPC plan, connect/launch, `hello`/`alloc_env`,
   install the channel and hello advertisement. Discovery failure -> host-only
   environment with stored `IM002`/`IM001`; launch failure -> allocation error;
   transport/handshake failure -> host-only with `08001`/`HY000`.
4. At connect, resolve the connection's driver key (Part 1):
   - The default key uses the default session (no change).
   - Another key gets or establishes that key's session on the environment:
     reuse an open or idle-closed session; otherwise load the key's
     configuration and establish it with the same rules as the default session.
   - A discovery failure (`IM002`/`IM001`), a config-defect/transport/handshake
     failure (`08001`/`HY000`), or a launch failure (`08001`) is reported on the
     connecting DBC, not on the environment handle.
   - A failed session establishment is not cached, so a later connect retries.
5. The session's hello advertisement, `SqlGetInfo` overrides, and `SqlDialect`
   apply to connections bound to it.
6. Per-environment serialization (ADR 0002) becomes per-session serialization:
   one data request outstanding per session/channel; different sessions may run
   concurrently.
7. The launcher registry stays keyed by driver key (ADR 0021 decision 2); each
   session registers its channel under its own launch key; environment
   free/drop releases every session's launch key.
8. `SQLFreeHandle(ENV)` sends `free_env` on every open session and closes every
   channel; an idle-closed session sends nothing; freeing an environment with
   live connections remains `HY010` (`sdk/src/odbc/handles/registry.rs:254-265`).
9. The idle stop per launched process is unchanged (ADR 0021 decision 3).
10. This amends ADR 0001 decision 1, ADR 0021 decision 2, and ADR 0028
    decision 5 (environment-scoped -> per (environment, driver key) session).

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/handles/env.rs` | `environment_keeps_one_session_per_driver_key` | two keys -> two sessions; same key -> one session |
| unit | `environment_default_session_is_established_at_alloc_env` | `SQLAllocHandle(ENV)` loads `flex-odbc` and installs the default session |
| unit | `environment_dissolve_sends_free_env_on_every_open_session` | two open sessions -> two `free_env` frames, both channels closed |
| unit | `environment_dissolve_skips_an_idle_closed_session` | an idle-closed session sends no `free_env` |
| unit | `environment_restore_connections_reallocates_only_the_sessions_bound_dbcs` | a reopen re-allocates only DBCs bound to that session |
| unit | `environment_free_with_live_connections_is_hy010` | `SQLFreeHandle(ENV)` with a live DBC -> `SQL_ERROR`/`HY010` |
| unit | `environment_releases_every_session_launch_key_on_drop` | drop releases each session's launch key |
| unit | `environment_sessions_serialize_independently` | a request on session A does not block a request on session B |
| unit | `environment_info_override_and_advertisement_are_per_session` | each session's maps are independent |
| unit | `environment_normalizer_is_per_session` | each session's default `SqlDialect` is independent |

## Part 3 — Connection binding and pre-connect attribute replay

### Contract

1. `SQLAllocHandle(DBC)` is unchanged: it sends `alloc_connect` on the default
   `flex-odbc` session (or allocates a host-only DBC with connection id 0 when
   the default session is host-only) and binds the DBC to the default session.
2. At connect, after resolving the driver key:
   - The default key keeps the DBC on the default session and its existing
     connection id.
   - Another key establishes/reuses that key's session, sends `alloc_connect`
     on it (bounded by the login deadline), binds the DBC to that session and
     its new connection id, and releases the default session's connection
     object with a best-effort `free_connect` notice (no reopen; a host-only
     default session sends nothing).
3. If the resolved session's `alloc_connect` fails, the connect fails with the
   mapped SQLSTATE and the DBC stays bound to the default session
   (unconnected), so a later connect can retry.
4. Every request that embeds a connection id uses the bound session's channel
   and the bound connection id.
5. A reopen of a session re-allocates the server-side connection only for the
   DBCs bound to that session.
6. Pre-connect forwarded attributes:
   - `SQLSetConnectAttr`/`SQLSetConnectAttrW` before connect continue to
     forward immediately to the default session (preserving the immediate
     verdict and pre-connect `SQLGetConnectAttr` read-back).
   - The host records each successful forwarded set (attribute id and value)
     on the DBC.
   - When connect binds the DBC to a non-default session, the host replays the
     recorded sets in order on the new connection object after `alloc_connect`
     and before `connect`.
   - A replay rejection fails the connect with the reply's SQLSTATE.
   - Host-owned attributes and the deadline mirror are already per-DBC and need
     no replay.
   - After connect, sets and gets go to the bound session.
7. `SQLDisconnect` and `SQLFreeHandle(DBC)` operate on the bound session as
   today; a DBC that never connected stays bound to the default session.
8. A pre-connect forwarded set on a host-only default session fails as today
   (no sidecar); it is not recorded and not replayed.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/connect.rs` | `connect_non_default_key_establishes_a_session_and_binds_the_dbc` | second key -> session established, `alloc_connect` on it, DBC bound to it |
| unit | `connect_reuses_an_existing_non_default_session` | a second connect to the same key reuses the session |
| unit | `connect_failed_non_default_session_establishment_is_not_cached` | a failed establishment is retried on the next connect |
| unit | `connect_non_default_key_releases_the_default_connection_with_free_connect` | default connection object gets a best-effort `free_connect` |
| unit | `connect_non_default_alloc_connect_failure_keeps_the_default_binding` | failed `alloc_connect` -> DBC stays on default, unconnected |
| unit | `connect_replays_pre_connect_forwarded_attributes_in_order` | recorded sets replay in order after `alloc_connect`, before `connect` |
| unit | `connect_replay_rejection_fails_with_the_reply_sqlstate` | a replay rejection fails connect with the reply's SQLSTATE |
| unit | `connect_default_key_uses_the_default_session_without_a_new_frame` | default key sends no new session frame |
| unit | `connect_empty_string_and_already_open_checks_precede_driver_key_resolution` | empty string `08001` and already-open `08002` precede resolution |

## Part 4 — Configuration scope

### Contract

1. After connect, the connection's driver key determines:
   - the sidecar endpoint/launch/TLS/auth material (the session's plan);
   - the `SqlGetInfo` overrides and hello advertisement used by `SQLGetInfo`
     (the bound session's maps);
   - the default `SqlDialect` normalizer (the bound session's `SqlDialect`),
     with the connection-string/DSN `SqlDialect` override still winning over
     the driver-key default and `tsql` as the final fallback;
   - the setup schema/provider (already per identifier).
2. Before connect (allocated-but-never-connected DBC), host-owned `SQLGetInfo`
   values use the default session's overrides and advertisement, as today; the
   Windows DM's pre-connect probe is unchanged.
3. After a later disconnect, the connection keeps its bound session's
   configuration for the `08003` rule (host-owned values are `08003` after
   disconnect except `SQL_ODBC_VER`, unchanged).
4. `SQL_DRIVER_NAME` stays `"flex_odbc.dll"`: the reference defines it as the
   file name of the driver used to access the data source, and every registered
   driver name is the same `flex_odbc.dll` host; it is not the ODBCINST.INI key
   name. A driver key that wants a different reported name uses the existing
   `SqlGetInfo.SQL_DRIVER_NAME` override.
5. `SQL_DRIVER_VER` and `SQL_DRIVER_ODBC_VER` are unchanged.
6. `SQLGetInfo` forwarded values (`SQL_DBMS_NAME`, `SQL_DBMS_VER`) and
   `SQL_TXN_CAPABLE` come from the bound session's sidecar; the per-connection
   `DbmsCache` is cleared on disconnect and on a session rebind.
7. `SQLGetInfo` precedence remains
   `env.info_override(info_type).or_else(|| env.advertised_info(info_type)).or_else(|| host_value(info_type)).unwrap_or_else(default)`
   (`sdk/src/odbc/info.rs:124-130`), now evaluated against the bound session's
   maps.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/info.rs` | `get_info_uses_the_bound_sessions_overrides_and_advertisement` | each bound session's override/advertisement wins for its DBC |
| unit | `get_info_sql_driver_name_stays_flex_odbc_dll_for_every_driver_key` | `"flex_odbc.dll"` on both keys |
| unit | `get_info_sql_driver_name_override_wins_for_a_driver_key` | `SqlGetInfo.SQL_DRIVER_NAME` override per key |
| unit | `get_info_before_connect_uses_the_default_session` | allocated-but-never-connected DBC uses default session's maps |
| unit | `get_info_after_disconnect_is_08003_except_sql_odbc_ver` | `08003` after disconnect except `SQL_ODBC_VER` |
| unit | `get_info_dbms_cache_is_cleared_on_disconnect_and_rebind` | `DbmsCache` cleared on disconnect and on rebind |
| unit `sdk/src/odbc/connect.rs` | `connect_sql_dialect_override_wins_over_the_driver_key_default` | connection-string/DSN `SqlDialect` wins; `tsql` final fallback |

## Part 5 — Compatibility and fallback

### Contract

1. Existing DSNs and connection strings that name `flex-odbc`, name no driver,
   or name an unregistered driver behave exactly as today: the identifier
   resolves to the `flex-odbc` key (or the fallback), the default session is
   used, and no new wire frame is sent.
2. A blank `DRIVER=` suppresses the DSN lookup and resolves to the `flex-odbc`
   fallback; it does not read the DSN's `Driver=`.
3. An explicit `DRIVER=` wins over the DSN's `Driver=` when both appear (first
   occurrence wins per the reference; the host's parser keeps the first
   occurrence; `select_driver_identifier` gives the explicit value precedence).
4. A registered driver key that is present but unusable (missing
   `ProtocolType`, non-string required value, bad endpoint, missing TLS
   material, etc.) reports its own `IM001`; a missing key reports `IM002`; a
   transport/handshake failure reports `08001`/`HY000`. These are reported on
   the connecting DBC, not on the environment handle, when the key is
   non-default.
5. A missing or unusable default `flex-odbc` key does not block a connection
   that resolves to another registered key: the connect path resolves the
   connection's driver key before consulting the default session's stored
   config failure; the stored default failure applies only when the connection
   resolves to the default key.
6. This amends the phase-6 frozen rule
   (`docs/test-specs/phase-6/config-bad-driver-diagnostic.md`) "the four
   connect entrypoints report the stored SQLSTATE before DSN resolution or any
   request": the host resolves the connection's driver key first (which may
   read ODBC.INI for a `DSN=`), and reports the stored default failure when the
   resolved key is the default key; no sidecar request is sent on the default
   session. The observable behavior for a DBC whose connection resolves to the
   default key is unchanged (same SQLSTATE, no sidecar request).
7. The empty-connection-string `08001`, empty-`SQLConnect`-DSN `IM002`, and
   already-open `08002` checks keep their order before driver-key resolution.
8. No wire protocol change: the same requests and responses; a session is
   another `hello`/`alloc_env`/`alloc_connect`/`connect` sequence on its own
   channel; no proto field, capability bit, or envelope change.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/connect.rs` | `connect_resolves_the_driver_key_from_explicit_driver` | explicit `DRIVER=` selects the key |
| unit | `connect_resolves_the_driver_key_from_the_dsn_driver_value` | DSN `Driver=` selects the key |
| unit | `connect_blank_driver_suppresses_dsn_lookup_and_uses_flex_odbc` | blank `DRIVER=` -> `flex-odbc`, DSN not read |
| unit | `connect_explicit_driver_wins_over_the_dsn_driver_value` | explicit wins over DSN `Driver=` |
| unit | `connect_unparseable_string_or_missing_dsn_uses_flex_odbc` | unparseable/missing DSN -> `flex-odbc` |
| unit | `connect_missing_default_key_does_not_block_a_registered_second_key` | host-only default env; second-key connect succeeds |
| unit | `connect_missing_default_key_reports_im002_for_the_default_key` | default-key connect reports stored `IM002` |
| unit | `connect_unusable_second_key_reports_im001` | unusable second key -> `IM001` on DBC |
| unit | `connect_missing_second_key_reports_im002` | missing second key -> `IM002` on DBC |
| unit | `connect_non_default_transport_failure_reports_08001_on_the_dbc` | transport failure -> `08001` on DBC |
| unit | `connect_non_default_handshake_failure_reports_hy000_on_the_dbc` | handshake failure -> `HY000` on DBC |
| unit | `connect_non_default_launch_failure_reports_08001_on_the_dbc` | launch failure -> `08001` on DBC |

## Part 6 — Setup engine

### Contract

1. `ConfigDSN`/`ConfigDSNW` keep using `lpszDriver`.
2. The connect prompt keeps using `select_driver_identifier(explicit DRIVER,
   stored DSN Driver)` with `flex-odbc` fallback.
3. The Test button's `test_connection_string` includes
   `DRIVER=<request.driver>` so the connect path resolves the same key
   (`sdk/src/odbc/setup_glue.rs:407`).
4. The enumeration probe (`HostEnumerator`/`enumerate.rs`) binds its transient
   environment/connection to the driver key it loaded (`request.driver`), not
   the default: the probe must pass the driver identity explicitly or include
   `DRIVER=<request.driver>` in the probe's connection string so its transient
   connection uses the loaded key's session rather than the default.
5. The setup schema/provider remain per identifier (`load_setup_engine`,
   `sdk/src/odbc/setup_glue.rs:263`).

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/setup_glue.rs` | `plan_connect_selects_the_driver_identity_from_explicit_driver_or_dsn` | explicit `DRIVER=` wins; else DSN `Driver=`; else `flex-odbc` |
| unit | `plan_connect_completed_string_carries_driver_when_the_dsn_or_app_supplies_one` | completed string carries `DRIVER=<identity>` |
| unit | `plan_connect_completed_string_omits_driver_when_neither_supplies_one` | no `DRIVER=`; resolves to `flex-odbc` |
| unit | `test_connection_string_includes_driver_request_driver` | Test button string includes `DRIVER=<request.driver>` |
| unit | `enumerator_probe_binds_to_the_loaded_driver_key` | probe's transient connection uses `request.driver`'s session |

## Part 7 — Tests and docs

### Unit tests

The unit tests listed in Parts 1-6 are the frozen names. They live in
`sdk/src/config.rs`, `sdk/src/odbc/connect.rs`,
`sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/info.rs`, and
`sdk/src/odbc/setup_glue.rs`. They use the existing test seams
(`FLEX_ODBC_ODBCINST_ROOT`, `FLEX_ODBC_ODBCINI_ROOT`, the mock sidecar, and the
in-process `TestKey`/registry helpers in `sdk/src/config.rs` tests).

### ABI tests

New file `sdk/abi-tests/tests/multi_driver_key.rs`. The fixture registers two
driver keys under the test ODBCINST root: the default `flex-odbc` and a second
key (for example `flex-odbc-alt`). The second key points at a second mock
sidecar (or the same mock sidecar when only registry overrides/dialect differ).
Per-key hello advertisement requires a second mock sidecar started with its own
`MOCK_SIDECAR_GET_INFO_VALUES` (the mock reads it at startup); per-key
`SqlGetInfo.*` overrides and `SqlDialect` are registry values on each key.

| Tier | Test | Assertion |
|---|---|---|
| ABI `sdk/abi-tests/tests/multi_driver_key.rs` | `sqlconnect_dsn_driver_selects_the_second_key` | `SQLConnect` to a DSN whose `Driver=` is the second key -> second session, `alloc_connect` + `connect` on it, default connection released with `free_connect` |
| ABI | `sqldriverconnect_explicit_driver_selects_the_second_key` | `DRIVER=<second key>` -> second session |
| ABI | `sqldriverconnect_blank_driver_uses_the_flex_odbc_fallback` | blank `DRIVER=` with a DSN whose `Driver=` is the second key -> default session |
| ABI | `sqldriverconnect_dsn_selects_the_second_key` | `DSN=<dsn with Driver=second key>` -> second session |
| ABI | `two_connections_under_one_environment_use_their_own_keys` | one connection per key; each sees its own `SqlGetInfo` override and `SqlDialect` normalization |
| ABI | `missing_default_key_does_not_block_a_registered_second_key` | ENV host-only; second-key connect succeeds; default-key connect reports stored `IM002` |
| ABI | `unusable_second_key_reports_im001` | second key present but unusable -> `SQL_ERROR`/`IM001` on DBC |
| ABI | `missing_second_key_reports_im002` | second key absent -> `SQL_ERROR`/`IM002` on DBC |
| ABI | `pre_connect_forwarded_attribute_is_replayed_on_the_second_key` | pre-connect `SQLSetConnectAttr` forwarded to default session, then replayed on the second session after `alloc_connect` before `connect` |
| ABI | `sql_driver_name_is_flex_odbc_dll_on_both_keys` | `SQLGetInfo(SQL_DRIVER_NAME)` -> `"flex_odbc.dll"` on both keys |
| ABI | `sql_driver_name_override_is_per_key` | `SqlGetInfo.SQL_DRIVER_NAME` override on one key wins for that key only |
| ABI | `sql_dialect_default_is_per_key_and_connection_override_wins` | each key's `SqlDialect` default; connection-string `SqlDialect` wins |
| ABI | `sql_get_info_override_is_per_key` | each key's `SqlGetInfo.*` override wins for its connection |
| ABI | `environment_free_sends_free_env_on_every_session` | `SQLFreeHandle(ENV)` sends `free_env` on both open sessions |

The ABI fixture needs a second-key helper. `DriverConfigFixture`
(`crates/flex-odbc-test-support/src/driver_config.rs`) currently creates only
the `flex-odbc` key and exposes `base()`/`dir()`/`set()`. The coder may extend
`DriverConfigFixture` with a second-key helper (for example
`add_driver_key(name)` returning a key handle with `set`/`set_u32`), or write
the second key directly in `sdk/abi-tests/tests/common/mod.rs` using the
registry API. If `DriverConfigFixture` is extended, the task's `touches` list
must include `crates/flex-odbc-test-support/src/driver_config.rs`; the
architect should confirm that widening.

### Mock sidecar

No new mock mode is required. The existing mock sidecar covers the wire: the
same `hello`/`alloc_env`/`alloc_connect`/`connect` sequence on each session's
channel, `MOCK_SIDECAR_GET_INFO_VALUES` for per-key hello advertisement,
`MOCK_SIDECAR_REPORT` for frame observation, and `MOCK_SIDECAR_SQLSTATE`/
`MOCK_SIDECAR_MESSAGE` for rejection cases. The mock's `--exit-on-free-env`
flag is used by the ABI fixture as today.

### No SQL Server baseline

No SQL Server baseline scenario, capture, `test-data/expected/*` change,
`REQUIRED_SCENARIOS` change, or `PENDING_REPLAY` entry is added. This behavior
is host configuration resolution, not SQL Server behavior; the baseline tool is
not run.

### Docs

- `docs/developer/grpc-deployment.md`: configuration comes from the resolved
  ODBCINST.INI driver key per connection (explicit `DRIVER=`, DSN `Driver=`,
  `flex-odbc` fallback); each driver key has its own endpoint/launch/TLS/auth,
  `SqlGetInfo` overrides, hello advertisement, and `SqlDialect`; the default
  `flex-odbc` session is established at `SQLAllocHandle(ENV)`; a non-default
  key's session is established at connect; `SQL_DRIVER_NAME` stays
  `"flex_odbc.dll"` unless overridden.
- `BUILD.md` lines 426-433: the ODBCINST.INI key name follows the driver
  (`ConfigDSN` `lpszDriver`, connection `DRIVER` keyword or resolved DSN
  `Driver=`, `flex-odbc` fallback; DLL path matches the entry whose `Driver`
  value is that path); the same key carries the transport, `SqlGetInfo.*`,
  `SqlDialect`, and setup-only values.

### Files the coder may touch

`sdk/src/config.rs`, `sdk/src/odbc/handles/env.rs`,
`sdk/src/odbc/handles/channel.rs` (if the session split needs it),
`sdk/src/odbc/handles/connection.rs` (if the binding/replay state needs it),
`sdk/src/odbc/connect.rs`, `sdk/src/odbc/ffi/connection.rs`,
`sdk/src/odbc/setup_glue.rs`, `sdk/src/odbc/enumerate.rs`,
`sdk/src/odbc/info.rs`, `sdk/src/odbc/attributes.rs` (if the replay record
needs it), `sdk/abi-tests/tests/multi_driver_key.rs` (new),
`sdk/abi-tests/tests/common/mod.rs`, `crates/flex-odbc-test-support/src/driver_config.rs`
(second-key fixture helper; confirm with the architect),
`docs/developer/grpc-deployment.md`, `BUILD.md`. No `proto/`, `samples/`,
`scripts/`, `test-data/expected/*`, `tools/sqlserver-baseline/`, or
`REQUIRED_SCENARIOS` change.

## Expected outcomes

No SQL Server capture exists; every value below is from the reference digest,
an ADR decision, or the frozen contract above. `Match` is exact unless stated.

| Call / case | Return | SQLSTATE | Match |
|---|---|---|---|
| `SQLAllocHandle(ENV)`, default `flex-odbc` key valid | `SQL_SUCCESS` | — | default session established |
| `SQLAllocHandle(ENV)`, default key missing | `SQL_SUCCESS` | — | host-only env; stored `IM002` |
| `SQLAllocHandle(ENV)`, default key unusable | `SQL_SUCCESS` | — | host-only env; stored `IM001` |
| `SQLAllocHandle(DBC)` on default session | `SQL_SUCCESS` | — | `alloc_connect` on default session; DBC bound to default |
| `SQLAllocHandle(DBC)` on host-only default env | `SQL_SUCCESS` | — | host-only DBC id 0; bound to default |
| `SQLConnect` DSN `Driver=` = second key | `SQL_SUCCESS` | — | second session; `alloc_connect` + `connect` on it; default connection released with `free_connect` |
| `SQLConnect` DSN `Driver=` = `flex-odbc` | `SQL_SUCCESS` | — | default session; no new session |
| `SQLConnect` DSN missing/unregistered/no `Driver=` | sidecar outcome | — | default session; no new session |
| `SQLConnect` empty server | `SQL_ERROR` | `IM002` | before driver-key resolution |
| `SQLDriverConnect` explicit `DRIVER=<second key>` | `SQL_SUCCESS` | — | second session |
| `SQLDriverConnect` explicit `DRIVER=<DLL path>` matching second key's `Driver` value | `SQL_SUCCESS` | — | second session |
| `SQLDriverConnect` blank `DRIVER=` with `DSN=` whose `Driver=` is second key | `SQL_SUCCESS` | — | default session; DSN lookup suppressed |
| `SQLDriverConnect` `DRIVER=<second key>;DSN=<dsn with Driver=flex-odbc>` | `SQL_SUCCESS` | — | second key wins |
| `SQLDriverConnect` `DSN=<dsn with Driver=second key>` | `SQL_SUCCESS` | — | second session |
| `SQLDriverConnect` no `DRIVER`/`DSN` | `SQL_SUCCESS` | — | default session |
| `SQLDriverConnect` unparseable string | `SQL_SUCCESS` | — | default session |
| `SQLDriverConnect` already open | `SQL_ERROR` | `08002` | before driver-key resolution |
| `SQLDriverConnect` empty string | `SQL_ERROR` | `08001` | before driver-key resolution |
| Non-default key missing | `SQL_ERROR` | `IM002` | on DBC; no session cached |
| Non-default key unusable | `SQL_ERROR` | `IM001` | on DBC; no session cached |
| Non-default key transport/handshake failure | `SQL_ERROR` | `08001` or `HY000` | on DBC; no session cached |
| Non-default key launch failure | `SQL_ERROR` | `08001` | on DBC; no session cached |
| Missing default key + registered second key | `SQL_SUCCESS` (second key) | — | ENV host-only; second-key connect succeeds; default-key connect reports stored `IM002` |
| Unusable default key + registered second key | `SQL_SUCCESS` (second key) | — | ENV host-only; second-key connect succeeds; default-key connect reports stored `IM001` |
| Two connections under one env, one per key | `SQL_SUCCESS` | — | each sees its own `SqlGetInfo` override and `SqlDialect` normalization; `SQL_DRIVER_NAME` `"flex_odbc.dll"` on both unless overridden |
| Pre-connect `SQLSetConnectAttr` forwarded set, then connect to second key | `SQL_SUCCESS` | — | replay in order after `alloc_connect` before `connect`; pre-connect `SQLGetConnectAttr` reads back from default session |
| Replay rejection | `SQL_ERROR` | reply's SQLSTATE | connect fails |
| `SQLSetConnectAttr` after connect | `SQL_SUCCESS` | — | bound session |
| `SQLGetInfo` before connect | `SQL_SUCCESS` | — | default session's overrides/advertisement; host-owned values available |
| `SQLGetInfo` after disconnect | `SQL_ERROR` | `08003` | except `SQL_ODBC_VER` |
| `SQLGetInfo(SQL_DRIVER_NAME)` | `SQL_SUCCESS` | — | `"flex_odbc.dll"` on both keys; per-key override wins |
| `SQLGetInfo(SQL_DBMS_NAME/VER)` | `SQL_SUCCESS` | — | bound session's sidecar; `DbmsCache` cleared on disconnect/rebind |
| `SQLGetInfo(SQL_TXN_CAPABLE)` | `SQL_SUCCESS` | — | bound session's sidecar/override |
| `SQLFreeHandle(ENV)` with two open sessions | `SQL_SUCCESS` | — | `free_env` on both; channels closed; idle-closed session sends nothing |
| `SQLFreeHandle(ENV)` with live connections | `SQL_ERROR` | `HY010` | unchanged |
| `SQLDisconnect` on second-key DBC | `SQL_SUCCESS` | — | bound session |
| `SQLFreeHandle(DBC)` on second-key DBC | `SQL_SUCCESS` | — | bound session connection released |
| `SQLAllocHandle(STMT)` on second-key DBC | `SQL_SUCCESS` | — | bound session |
| `SQLExecDirect` on second-key DBC | `SQL_SUCCESS` | — | bound session channel and connection id |

## Replay plan

- `DriverApi` methods needed: none new. The ABI tests use `SQLAllocHandle`,
  `SQLSetEnvAttr`, `SQLConnect`, `SQLDriverConnect`, `SQLSetConnectAttr`,
  `SQLGetConnectAttr`, `SQLGetInfo`, `SQLExecDirect`, `SQLDisconnect`, and
  `SQLFreeHandle` as they exist.
- Replay test location and scenario filter: **no `function_baselines.json`
  scenario is added**, so no `PENDING_REPLAY` entry, no golden-list change, and
  no `REQUIRED_SCENARIOS` change. The new coverage lives in `sdk/` unit tests
  and `sdk/abi-tests/tests/multi_driver_key.rs`.
- Scenario outcomes: not applicable (zero scenarios); there is no flex/portable
  scenario to replay green or mark pending. State this in the PR body so a
  reviewer does not look for a baseline diff.
- Assertions: exact SQLSTATE and return code; exact `SQL_DRIVER_NAME`
  `"flex_odbc.dll"`; exact per-key override and `SqlDialect` normalization;
  exact frame order (`alloc_connect`, replay, `connect`; `free_connect` on the
  default session). No server message text is matched.

## Conflicts / pending

- **`SQL_DRIVER_NAME` vs registered driver name.** The reference defines
  `SQL_DRIVER_NAME` as "A character string with the file name of the driver
  used to access the data source." The frozen design keeps `"flex_odbc.dll"`
  for every driver key because every registered driver name is the same
  `flex_odbc.dll` host; the ODBCINST.INI key name is not the file name. A key
  that wants a different reported name uses the existing
  `SqlGetInfo.SQL_DRIVER_NAME` override. This is a deliberate reading of the
  reference, not a capture conflict.
- **Phase-6 config-failure order amendment.** The phase-6 frozen rule
  (`docs/test-specs/phase-6/config-bad-driver-diagnostic.md`) says the four
  connect entrypoints report the stored SQLSTATE before DSN resolution or any
  request. The frozen design amends it: the host resolves the connection's
  driver key first (which may read ODBC.INI for a `DSN=`), and reports the
  stored default failure when the resolved key is the default key; no sidecar
  request is sent on the default session. The observable behavior for a DBC
  whose connection resolves to the default key is unchanged. The phase-6 spec
  should be amended in the implementation task (or by the architect) to record
  this order.
- **DM `DRIVER=` description vs DLL path.** The reference describes the
  `DRIVER` keyword as "Description of the driver as returned by the SQLDrivers
  function." The host's `resolve_driver_key` also accepts a path-like
  identifier (contains `\` or `/`, or ends `.dll`) and matches a subkey's
  `Driver` value case-insensitively. This is the existing `BUILD.md` rule
  (lines 426-433) and is kept; a description that is a direct subkey name
  resolves directly. No reference conflict: the reference's Driver Manager
  loads the driver by the `DRIVER` keyword's registry entry, and the host's
  path matching is a compatibility extension for callers that pass the DLL
  path.
- **`SQLConnect` DSN `Driver=`.** The reference's `SQLConnect` Driver Manager
  Guidelines say the Driver Manager locates the data source specification and
  connects to the associated driver, and "After it is connected to by the
  Driver Manager, a driver can locate its corresponding data source
  specification in the system information and use driver-specific information
  from the specification to complete its set of required connection
  information." The host builds `DSN=<server>;UID=...;PWD=...` and resolves the
  DSN's `Driver=` value to select the driver key. This follows the reference's
  "driver can locate its corresponding data source specification" sentence;
  the host is the driver in the direct-FFI path.
- **`SQLSetConnectAttr` persistence vs replay.** The reference says attributes
  successfully set before connect persist even if `SQLSetConnectAttr` fails in
  the driver when the application connects, and a driver-specific attribute
  persists even if the application connects to a different driver. The frozen
  design records only successful forwarded sets and replays them on a rebind;
  a replay rejection fails the connect with the reply's SQLSTATE. This is the
  host's chosen behavior for the multi-session model; it does not change the
  default-key path.
- **`SQLAllocHandle` DM call timing.** The reference says the Driver Manager
  calls the driver's `SQLAllocHandle(ENV)` and `SQLAllocHandle(DBC)` at the
  first connect, not at the application's `SQLAllocHandle`. The host allocates
  the default session at `SQLAllocHandle(ENV)` and binds the DBC to the default
  session at `SQLAllocHandle(DBC)`; a non-default session is established at
  connect. This is the existing host model (ADR 0001) and is unchanged for the
  default key.
- **`SQLGetInfo` connection-scoped rule.** The reference says all calls to
  `SQLGetInfo` require an open connection except `SQL_ODBC_VER`. The host
  answers host-owned values on an allocated-but-never-connected DBC for the
  Windows DM's pre-connect classification probe, and `08003` after a later
  disconnect except `SQL_ODBC_VER` (existing phase-4 spec). The frozen design
  keeps this; before connect the default session's overrides/advertisement are
  used.
- **No capture conflict.** There is no SQL Server capture for any part, so no
  capture can contradict the reference and no `PENDING_REPLAY` entry exists.
- **Fixture touches question for the architect.** The ABI tests need a second
  driver key under the test ODBCINST root. `DriverConfigFixture` in
  `crates/flex-odbc-test-support/src/driver_config.rs` currently creates only
  the `flex-odbc` key. The implementation task's `touches` list does not
  include that crate; the architect should confirm whether the coder may extend
  `DriverConfigFixture` or should write the second key directly in
  `sdk/abi-tests/tests/common/mod.rs`.

## Acceptance criteria

- Part 1: one shared resolution function in `sdk/src/config.rs`; explicit
  `DRIVER=` wins over DSN `Driver=`; blank `DRIVER=` suppresses the DSN lookup
  and resolves to `flex-odbc`; path-like identifiers match a subkey's `Driver`
  value case-insensitively; unregistered identifiers fall back to `flex-odbc`.
- Part 2: the environment keeps one session per driver key; the default
  `flex-odbc` session is established at `SQLAllocHandle(ENV)`; a non-default
  session is established at connect and reused; a failed establishment is not
  cached; `SQLFreeHandle(ENV)` sends `free_env` on every open session and
  closes every channel; live connections remain `HY010`; per-session
  serialization; launcher keys are per driver key and released on free/drop.
- Part 3: `SQLAllocHandle(DBC)` binds to the default session; a non-default
  connect sends `alloc_connect` on the resolved session, binds the DBC, and
  releases the default connection with best-effort `free_connect`; a failed
  `alloc_connect` keeps the default binding; pre-connect forwarded sets are
  recorded and replayed in order after `alloc_connect` before `connect`; a
  replay rejection fails with the reply's SQLSTATE.
- Part 4: the bound session's plan, `SqlGetInfo` overrides, hello
  advertisement, and `SqlDialect` apply to the connection; the connection-string
  `SqlDialect` override still wins; `SQL_DRIVER_NAME` stays `"flex_odbc.dll"`
  unless overridden; `DbmsCache` is cleared on disconnect and rebind.
- Part 5: existing DSNs/connection strings naming `flex-odbc`, no driver, or an
  unregistered driver behave as today; a missing/unusable default key does not
  block a registered second key; the stored default failure applies only to
  the default key; `IM002`/`IM001`/`08001`/`HY000` are reported on the
  connecting DBC for a non-default key; no wire protocol change.
- Part 6: `ConfigDSN`/`ConfigDSNW` use `lpszDriver`; the connect prompt uses
  `select_driver_identifier`; the Test button includes `DRIVER=<request.driver>`;
  the enumeration probe binds to `request.driver`.
- Part 7: the unit and ABI tests above pass; `docs/developer/grpc-deployment.md`
  and `BUILD.md` are updated; no `test-data/expected/*`,
  `tools/sqlserver-baseline/`, or `REQUIRED_SCENARIOS` change; gate green; one
  PR.
