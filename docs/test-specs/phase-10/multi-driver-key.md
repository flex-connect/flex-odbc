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
`connect`, `driver_connect`, `get_info`, `get_functions`, `native_sql`,
`alloc_handle`, `set_connect_attr`, `get_connect_attr`, `set_env_attr`,
`free_handle`, `disconnect`, plus the host helpers
`select_driver_identifier`, `resolve_driver_key`,
`load_by_resolved_location`, `plan_connect`, `establish_sidecar`,
`alloc_connect`, `connect_forwarded`, `request_with_connection_then`,
`dissolve`, `restore_connections`, `release`, `release_launcher`,
`register_channel`, `connection_connected`, `connection_disconnected`.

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

Current code facts (verified against the current tree; cite these in the
implementation):

- `sdk/src/config.rs:40` `DRIVER_NAME = "flex-odbc"`;
  `sdk/src/config.rs:335` `select_driver_identifier(explicit, dsn_driver)`
  (explicit wins, blank counts as absent);
  `sdk/src/config.rs:347` `looks_like_driver_path` (contains `\` or `/`, or
  ends `.dll`); `sdk/src/config.rs:353` (Windows; `:433` non-Windows)
  `resolve_driver_key(base, identifier)`
  (None/blank -> `flex-odbc`; direct subkey; path-like identifier matches a
  subkey's `Driver` value case-insensitively; fallback `flex-odbc`);
  `sdk/src/config.rs:494` `DriverConfig::load()` = `load_for_driver(None)`;
  `sdk/src/config.rs:500` `DriverConfig::load_for_driver(Some(identifier))`
  used by the setup engine (`sdk/src/odbc/setup_glue.rs:263`). The direct-subkey
  branch returns the caller's casing (`base.subkey(name)`), and
  `DriverConfig.driver_key` is the full display path (`HKLM\...\<subkey>`,
  `config.rs:653`).
- `sdk/src/odbc/handles/env.rs:74` `Environment` owns one `Arc<Channel>`,
  `odbc_version`, `config_failure`, `info_overrides`, `advertised_info`,
  `normalizer`, `trace_config`, `launcher_released`, `next_request_id`,
  `seams`, `diags`, `connections`.
  `establish_sidecar()` (`env.rs:242`) calls `DriverConfig::load()` (always
  `flex-odbc`) at `SQLAllocHandle(ENV)`; config discovery failure -> host-only
  env with stored `IM002`/`IM001` (`host_only_config`, `env.rs:295`, called at
  `:245`, `:264`, `:274`); launch failure -> allocation error (`:279`,
  `:348-351`); transport/timeout failure -> host-only with `08001` (`:284-287`,
  `:330-337`); handshake server failure -> host-only with `HY000` (`:338-343`);
  `alloc_env` rejection (`EstablishFailure::Rejected`) -> allocation error
  (`:344-347`). `install_info_overrides` (`:251`) and `install_trace_config`
  (`:256`) run from the loaded config before transport establishment and are
  kept on a host-only environment. `install_sidecar` (`env.rs:356`) registers
  the launcher channel by `launch.key`; `dissolve` (`env.rs:806`) / `Drop`
  (`env.rs:851`) release
  the launcher and close the channel; `restore_connections` (`env.rs:572`)
  re-allocates a server-side connection for every DBC in `env.connections` on
  reopen. The request-id counter is one shared `AtomicU64` (`env.rs:91`,
  `:434-436`); `reopen` (`env.rs:487-529`) loads `start` from it (`:492`) and
  `install_reopened_sidecar` stores `next` back (`:546`).
  `connection_connected`/`connection_disconnected` delegate to `self.channel`
  (`env.rs:780-787`); `dissolve` uses one `env_handshake_deadline()`
  (`env.rs:806-818`; `sdk/src/sidecar.rs:775`); `release_launcher` uses one
  `launcher_released: AtomicBool` (`env.rs:93`, `:821-828`).
- `sdk/src/odbc/handles/channel.rs:95` `Channel` is one gRPC channel + idle
  close/reopen lifecycle; `launch_key`, `idle_timeout`, `connected`,
  `in_flight` (`channel.rs:72`).
- `sdk/src/odbc/handles/connection.rs:21` `Connection` has `env`,
  `connection_id: AtomicU64`, `connected`, `ever_connected`, `attributes`,
  `normalizer: Mutex<Option<Arc<Normalizer>>>`, `dbms_cache`, `identity`
  (`connection_name`/`server_name`, `connection.rs:62`), `diags`;
  `release()` (`connection.rs:217`) sends best-effort `disconnect`/
  `free_connect` notices.
- `sdk/src/odbc/connect.rs:54` `connect` records the connection identity
  (`record_connection_identity`, `connect.rs:89`, called at `:59`) ->
  `connect_precheck` (stored config failure, already open `08002`, missing env
  `08001`; `connect.rs:124`, `connect.rs:132`) -> empty string `08001` ->
  `resolved_connection_string` (DSN completion via `OdbcIni::resolve`) and
  `update_server_name` (`connect.rs:111`, called at `:75-77`) ->
  `connect_forwarded`; `alloc_connect` (`connect.rs:239`) sends
  `AllocConnectRequest` on the env channel (or host-only DBC with id 0 when
  `env.config_failure().is_some()`, `:257-273`);
  `connect_forwarded_with_deadline` (`connect.rs:361`) reads
  `env.auth_capabilities()`, parses the string, `sql_dialect_override`
  (`connect.rs:457`), auth selection, `send_connect` (`connect.rs:685`);
  `report_config_failure` (`connect.rs:804`).
- `sdk/src/odbc/ffi/connection.rs:47` `SQLConnect`/`SQLConnectW` (`:157`) build
  `DSN=<server>;UID=...;PWD=...` and call `connect`; empty server -> `IM002`;
  `SQLConnect`/`SQLConnectW` set the connection identity from `ServerName`
  (`:95`, `:206`) and call `report_config_failure` before building the
  string (`:111`, `:222`); `SQLDriverConnect` (`:262`)/`SQLDriverConnectW`
  (`:408`) call `record_connection_identity` (`:324`, `:470`), `plan_connect`
  (`:326`, `:472`), then `connect`/`connect_forwarded` (and
  `update_server_name` at `:342`, `:488` for a completed string);
  `SQLSetConnectAttr`
  (`:1147`)/`SQLGetConnectAttr` (`:1353`) forward to the sidecar via
  `request_attribute` (`sdk/src/odbc/ffi/common.rs:243`; called at
  `ffi/connection.rs:1324`, `:1474`) using `dbc.connection_id()` and work
  before connect; `request_attribute` maps `IpcError::Closed` to `08S01`
  (`sdk/src/odbc/response.rs:42-73`); `SQLGetInfo` (`:547`) host-owned values
  are available on an allocated-but-never-connected DBC
  (`ffi/connection.rs:660-673`);
  `SQLGetFunctions` uses `env.capabilities()` (`ffi/connection.rs:857-859`);
  `SQLNativeSql` raw mode (`ffi/connection.rs:1527-1529`).
- `sdk/src/odbc/setup_glue.rs:47` `plan_connect` computes
  `identity = select_driver_identifier(explicit DRIVER, stored DSN Driver).unwrap_or("flex-odbc")`
  (`setup_glue.rs:99-103`), calls `connect_precheck_error` before parsing/
  resolving identity, loads the setup engine for that identity
  (`setup_glue.rs:263`), and returns `ConnectPlan::Raw` (`:150`),
  `ConnectPlan::Completed(completed_string)` (`:177`), or `ConnectPlan::Cancel`
  (`:179`); `complete_connection_string`/`complete_prompted_connection_string`
  emit `DRIVER=<value>` when the DSN has a `Driver` value or the app supplied
  `DRIVER=`; `HostConnectionTester::test` (`setup_glue.rs:339`; struct at
  `:321`) allocates a fresh env (default `flex-odbc`), `establish_sidecar()`,
  `alloc_connect`, `connect_test_connection` (`setup_glue.rs:443`) with a
  string including `DRIVER=<request.driver>` (`test_connection_string`,
  `setup_glue.rs:407`); `HostEnumerator::enumerate` (`setup_glue.rs:388-389`)
  loads `DriverConfig::load_for_driver(Some(&request.driver))` and
  `sdk/src/odbc/enumerate.rs:76-108` (`enumerate_resolved`/`establish`)
  establishes a transient env with that plan, `alloc_connect`, and
  `connect_with_string` (`enumerate.rs:218-234`, `probe_connection`) with the
  rendered values (which may not include `DRIVER=`).
- `sdk/src/setup_engine/registry.rs:189-194` `OdbcIni::read_dsn` (user then
  system, not merged; `read_dsn_in` at `:161`); `OdbcIni::resolve` (`:210`)
  returns None if an explicit `DRIVER`
  is present (presence-based, even blank; `:212`), no usable DSN, unregistered
  DSN, or registry error; else `dsn::complete_connection_string`.
- `sdk/src/odbc/info.rs:109` `get_info` precedence
  `env.info_override(info_type).or_else(|| env.advertised_info(info_type)).or_else(|| host_value(info_type)).unwrap_or_else(default)`
  (`info.rs:127-133`); `SQL_DATA_SOURCE_NAME` is host-owned from
  `dbc.server_name()` (`info.rs:120`, `is_host_owned` at `:450-452`);
  `host_value(SQL_DRIVER_NAME) = "flex_odbc.dll"` (`info.rs:460`); cursor
  values (`info.rs:164-170`) and `SQL_TXN_CAPABLE` (`info.rs:828-838`) read the
  environment's channel capabilities.
- `sdk/src/launcher.rs:38` launcher registry keyed by the driver key
  (`LaunchKey` = driver key only); `register_channel(key, Weak<Channel>)`
  (`launcher.rs:1318-1340`) keeps a list of channels per key; `release(key)`
  (`launcher.rs:1387-1402`) re-arms the idle stop.
- `crates/flex-odbc-test-support/src/driver_config.rs` `DriverConfigFixture`
  creates only the `flex-odbc` subkey; `create_key` is private and
  `set`/`set_u32`/`set_property` write only under `self.key`. `sdk/abi-tests`
  has no `windows-sys` dependency.
- `docs/adr/0001-sidecar-per-environment.md` decision 1 ("All connections under
  one environment share one process"), decision 5 (configuration);
  `docs/adr/0002-ipc-concurrency-cancellation.md` (per-environment
  serialization and cancellation); `docs/adr/0005-dsn-setup-dialog.md` §6
  (Default data source); `docs/adr/0007-grpc-transport.md` (ODBCINST.INI driver
  key as the only configuration source; decision 5 per-channel idle close);
  `docs/adr/0008-grpc-auth.md` decisions 2 and 3 (material read once per
  session at session establishment); `docs/adr/0012-attribute-passthrough.md`
  decision 3 (pass-through; pre-connect record/replay is an extension);
  `docs/adr/0014-file-dsns-savefile.md` (file DSNs are DM-owned);
  `docs/adr/0017-host-sql-normalization.md` (normalization rules);
  `docs/adr/0021-sidecar-launch.md` decision 2 ("A launched process is shared;
  a session is per environment"), decision 3 (process idle stop);
  `docs/adr/0022-sql-normalization-seam.md` (`SqlDialect` driver-key default);
  `docs/adr/0028-hello-capability-advertisement.md` decision 5
  (environment-scoped advertisement and overrides);
  `docs/adr/0031-hello-capability-widening.md` (hello widening per session);
  `docs/test-specs/phase-6/config-bad-driver-diagnostic.md` (frozen rule: the
  four connect entrypoints report the stored config failure before DSN
  resolution or any request; amended by ADR 0034 decision 5 for non-default
  driver keys — see the amendment section in that spec);
  `docs/test-specs/phase-6/connect-dsn-resolution.md`
  (Driver Guidelines, explicit DRIVER suppresses DSN lookup);
  `docs/test-specs/phase-4/sql-get-info.md`; `docs/developer/grpc-deployment.md`;
  `BUILD.md` lines 427-434.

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
   - An unparseable connection string, a missing/unregistered DSN, a DSN
     without a `Driver` value, a DSN registry read error (as `OdbcIni::resolve`
     treats a registry read error as absent), or a `FILEDSN=`-only string (the
     host does not resolve file DSNs; ADR 0014) yields no identifier.
     `SQLConnect` with `ServerName="DEFAULT"` is an ordinary DSN name
     (`Default` section) with no driver-side Default fallback.
   - The identifier resolves to an ODBCINST.INI subkey through the existing
     `resolve_driver_key` rules: blank/absent -> `flex-odbc`; a direct subkey
     name (driver description or DLL path); a path-like identifier (contains
     `\` or `/`, or ends `.dll` case-insensitively) matches the first subkey
     (sorted by ASCII-lowercased name) whose `Driver` value equals the
     identifier after `/` -> `\` normalization and trimming, compared ASCII
     case-insensitively; otherwise the `flex-odbc` fallback. The resolved
     subkey name is the connection's **driver key**.
   - The driver key is the **canonical** registry subkey name: the host
     enumerates the base subkeys and matches case-insensitively to obtain the
     registry's actual casing, so `DRIVER=FLEX-ODBC-ALT` and
     `DRIVER=flex-odbc-alt` map to one session and one launch key.
   - A load-by-resolved-location function in `sdk/src/config.rs` reads the
     subkey directly from the resolved location without re-running
     `resolve_driver_key`. The session map is keyed by the canonical resolved
     location path; the launcher key remains the resolved
     `DriverConfig.driver_key` (the full display path). The resolved path is
     never passed back through `load_for_driver(Some(...))`, which would
     re-resolve it and fall back to `flex-odbc`.
   - The host reads a driver key's configuration once per (environment, driver
     key) session, not once per connection. The default key's configuration is
     snapshotted at `SQLAllocHandle(ENV)`; a non-default key's configuration is
     snapshotted at its first session establishment (the first connect that
     resolves to it). A later registry edit affects only a later environment
     for the default key and only a later session establishment for a
     non-default key.
   - TLS/auth material is read once per session at session establishment (ADR
     0008 decisions 2 and 3): the default session at `SQLAllocHandle(ENV)`, a
     non-default session at its first connect; no reload/rotation within a
     session. The hello capability widening applies per session (ADR 0031);
     the driver-key `SqlDialect` default is per session (ADR 0022).

2. **Session model.** The environment keeps one sidecar session per driver key.
   The default `flex-odbc` session is established at `SQLAllocHandle(ENV)`
   exactly as today (load the `flex-odbc` key, install overrides and
   `SqlDialect`, build the gRPC plan, connect/launch, `hello`/`alloc_env`,
   install channel and hello advertisement; discovery failure -> host-only with
   stored `IM002`/`IM001`; launch failure -> allocation error;
   transport/handshake failure -> host-only with `08001`/`HY000`). A default-key
   launch failure still fails `SQLAllocHandle(ENV)` as today (no handle, so no
   connection of any key); a default-key discovery/config-defect/transport/
   handshake failure leaves the environment host-only and does not block a
   non-default key connection. A **session** owns everything per-driver-key
   today: the `Channel` (sidecar, plan, launch key, idle close, reopen), the
   `SqlGetInfo` overrides, the hello advertisement, the default `SqlDialect`
   normalizer, the driver-owned call trace configuration (`trace_config`), the
   stored config failure, the `alloc_env` session, the request-id counter, and
   the launcher release flag. The environment keeps the
   shared state: ODBC version, connections set, diagnostics, and the OAuth2
   seams. At connect, resolve the connection's driver key: the default key uses
   the default session (no change); another key gets or establishes that key's
   session on the environment (reuse an open or idle-closed session; an
   idle-closed channel reopens with its retained plan, as today; otherwise load
   the key's configuration and establish it with the same rules as the default
   session). After `alloc_env` and before `alloc_connect`/`connect`, the new
   session sends `set_env_attr` with the environment's stored ODBC version
   (when one was set), so the sidecar sees the same environment attribute as
   the default session. A discovery failure (`IM002`/`IM001`), a
   config-defect/transport/handshake failure (`08001`/`HY000`), or a launch
   failure (`08001`) is reported on the connecting DBC, not on the environment
   handle (the environment handle already exists); a failed session
   establishment is not cached, so a later connect retries. A key that exists
   but has no connection values (setup-only) is treated as absent for
   connection configuration and reports `IM002` (existing `ConfigError::NotFound`
   classification); a key with connection values that are unusable reports
   `IM001`. The session's hello advertisement, `SqlGetInfo` overrides, and
   `SqlDialect` apply to connections bound to it. Per-environment serialization
   (ADR 0002) becomes per-session serialization: one data request outstanding
   per session/channel; different sessions may run concurrently. Cancellation
   stays out of band and targets the session of the connection it names. The
   request-id counter is per session (or uses `fetch_max` and never stores a
   lower value), so a reopen of one session cannot move the counter backwards
   and duplicate an in-flight request id on another session. The launcher
   registry stays keyed by driver key (ADR 0021 decision 2); each session
   registers its channel under its own launch key, and the registry already
   keeps a list of channels per key (`launcher.rs:1318-1340`).
   `connection_connected`/`connection_disconnected` route to the bound
   session's channel and launcher key, so a non-default connection's idle-stop
   count applies to the non-default key's launcher entry. Environment free/drop
   releases every session's launch key: the release flag is per session (or a
   set of released keys), and `release_launcher` iterates every session and
   releases each session's launch key once. `SQLFreeHandle(ENV)` sends `free_env`
   on every open session and closes every channel; each session gets its own
   `env_handshake_deadline()` for its best-effort `free_env`, and a failed or
   timed-out `free_env` on one session does not block closing the others; an
   idle-closed session sends nothing; freeing an environment with live
   connections remains `HY010`. Two idle mechanisms stay distinct: the process
   idle stop (ADR 0021 decision 3) stops a launched process when no connection
   under any environment sharing that driver key is connected for
   `SidecarIdleTimeoutMs`; the per-channel idle close (ADR 0007 decision 5)
   closes a session's channel when no connection bound to that session is
   connected and no request is in flight for `TransportIdleTimeoutMs`. This
   amends ADR 0001 decisions 1 and 5, ADR 0002, ADR 0021 decisions 2 and 3,
   ADR 0028 decision 5, ADR 0008 decisions 2 and 3, and ADR 0031
   (environment-scoped -> per (environment, driver key) session).

3. **Connection binding.** `SQLAllocHandle(DBC)` is unchanged: it sends
   `alloc_connect` on the default `flex-odbc` session (or allocates a host-only
   DBC with connection id 0 when the default session is host-only) and binds
   the DBC to the default session. At connect, after resolving the driver key:
   the default key keeps the DBC on the default session and its existing
   connection id; another key establishes/reuses that key's session and sends
   `alloc_connect` on it (bounded by the login deadline). If `alloc_connect`
   fails, the connect fails with the mapped SQLSTATE and the DBC stays bound to
   its previous session (unconnected), so a later connect can retry (rollback).
   On a successful `alloc_connect`, the host binds the DBC to the resolved
   session and its new connection id, releases the old connection object with a
   best-effort `free_connect` notice (only when the old session is open and the
   old connection id is non-zero; a host-only default session sends nothing),
   clears `DbmsCache`, and replays the recorded pre-connect sets in order on the
   new connection object after `alloc_connect` and before `connect`. A replay
   rejection or a `connect` failure leaves the DBC bound to the resolved
   session (unconnected); the default connection object was already released. A
   later connect to the default key rebinds: it sends `alloc_connect` on the
   default session, releases the non-default connection object with
   `free_connect`, binds, and replays. `SQLDisconnect` leaves the DBC bound to
   its session and connection id; a reconnect to the same key reuses it, and a
   reconnect to another key rebinds as above. Every request that embeds a
   connection id uses the bound session's channel and the bound connection id.
   A reopen of a session re-allocates the server-side connection only for the
   DBCs bound to that session. Pre-connect forwarded attributes:
   `SQLSetConnectAttr`/`SQLSetConnectAttrW` before connect continue to forward
   immediately to the default session (preserving the immediate verdict and
   pre-connect `SQLGetConnectAttr` read-back); immediate pre-connect forwarding
   is the existing direct-FFI host behavior (the reference's DM defers the
   driver's `SQLSetConnectAttr` to connect). The host records each successful
   forwarded set (attribute id and value) made while the DBC is not connected;
   post-connect sets are not recorded (they are connection state on the bound
   session); the record is cleared on `SQLFreeHandle(DBC)`. When connect binds
   the DBC to a non-default session, the host replays the recorded sets in
   order on the new connection object after `alloc_connect` and before
   `connect`; a replay rejection fails the connect with the reply's SQLSTATE.
   This is a documented host deviation from the reference: the reference says a
   pre-connect attribute persists even if `SQLSetConnectAttr` fails in the
   driver when the application connects, and the DM returns
   `SQL_SUCCESS_WITH_INFO`/`IM006` for the connection function; the host treats
   a replay rejection on the resolved session as a connect failure with the
   reply's SQLSTATE (the default-key path is unchanged; the spec's
   Conflicts/pending records it). Host-owned attributes and the deadline mirror
   are already per-DBC and need no replay. After connect, sets and gets go to
   the bound session. A pre-connect forwarded set on a host-only default
   session fails with the existing `request_attribute` mapping (no sidecar;
   `IpcError::Closed` -> the existing transport SQLSTATE), is not recorded, and
   is not replayed; the application can set it after connecting to the
   non-default key. No new local-record path is added. `SQLDisconnect` and
   `SQLFreeHandle(DBC)` operate on the bound session as today; a DBC that never
   connected stays bound to the default session.

4. **Configuration scope.** After connect, the connection's driver key
   determines the sidecar endpoint/launch/TLS/auth material (the session's
   plan), the `SqlGetInfo` overrides and hello advertisement used by
   `SQLGetInfo` (the bound session's maps), the default `SqlDialect` normalizer
   (the bound session's `SqlDialect`), with the connection-string/DSN
   `SqlDialect` override still winning over the driver-key default and `tsql`
   as the final fallback, and the setup schema/provider (already per
   identifier). Every capability read resolves through the connection's bound
   session, not the environment's default channel: `capabilities()`,
   `auth_capabilities()`, `supports_raw_sql()`, `unimplemented_functions()`,
   `sidecar_handle()`, `SQLGetInfo` cursor values and `SQL_TXN_CAPABLE`,
   `SQLGetFunctions`, `SQLNativeSql` raw mode, statement/catalog gates, cancel,
   and connect. Before connect (allocated-but-never-connected DBC), host-owned
   `SQLGetInfo` values use the default session's overrides and advertisement,
   as today; the Windows DM's pre-connect probe is unchanged. A non-default
   key's `SqlGetInfo.SQL_DRIVER_ODBC_VER` override is not visible to the DM's
   pre-connect classification (the DM classifies the driver DLL, which is the
   same `flex_odbc.dll` for every key). After a later disconnect, the
   connection keeps its bound session's configuration for the `08003` rule
   (host-owned values are `08003` after disconnect except `SQL_ODBC_VER`,
   unchanged). `SQL_DRIVER_NAME` stays `"flex_odbc.dll"`: the reference defines
   it as the file name of the driver used to access the data source, and every
   registered driver name is the same `flex_odbc.dll` host; it is not the
   ODBCINST.INI key name. A driver key that wants a different reported name
   uses the existing `SqlGetInfo.SQL_DRIVER_NAME` override. `SQL_DRIVER_VER`
   and `SQL_DRIVER_ODBC_VER` are unchanged. `SQLGetInfo` forwarded values
   (`SQL_DBMS_NAME`, `SQL_DBMS_VER`) and `SQL_TXN_CAPABLE` come from the bound
   session's sidecar; the per-connection `DbmsCache` is cleared on disconnect
   and on a session rebind. `SQLGetInfo` precedence remains
   `override -> advertisement -> host built-in -> default`, evaluated against
   the bound session's maps.

5. **Compatibility and fallback.** Existing DSNs and connection strings that
   name `flex-odbc`, name no driver, or name an unregistered driver behave
   exactly as today: the identifier resolves to the `flex-odbc` key (or the
   fallback), the default session is used, and no new wire frame is sent. A
   blank `DRIVER=` suppresses the DSN lookup and resolves to the `flex-odbc`
   fallback; it does not read the DSN's `Driver=`. An explicit `DRIVER=` wins
   over the DSN's `Driver=` when both appear. The host follows the phase-6 §G
   presence-based rule: an explicit `DRIVER=`, even blank, suppresses the DSN
   lookup regardless of keyword order; the explicit value wins when non-blank,
   and the `flex-odbc` fallback applies when blank. Repeated keywords use the
   first occurrence. An unregistered identifier (description or path) resolves
   to the `flex-odbc` fallback (existing `resolve_driver_key` rule); there is
   no "missing second key" path. The `flex-odbc` fallback is a host
   compatibility choice for direct-FFI callers (existing rule and `BUILD.md`),
   not the reference DM's `IM003`; the DM would return `IM003` for an
   unregistered `DRIVER` keyword. The Default data source fallback is DM-owned
   (ADR 0005 §6); the host's `flex-odbc` fallback for a missing/unregistered
   DSN is a direct-FFI deviation. `DSN=DEFAULT` is an ordinary DSN name
   (`Default` section) with no driver-side Default fallback. FILEDSN resolution
   is DM-owned (ADR 0014); the host does not resolve file DSNs, so a
   `FILEDSN=`-only string yields no identifier and falls back to `flex-odbc`
   (direct-FFI deviation). A registered driver key that is present but unusable
   (missing `ProtocolType`, non-string required value, bad endpoint, missing TLS
   material, etc.) reports its own `IM001`; a missing key reports `IM002`; a key
   that exists but has no connection values (setup-only) is treated as absent
   for connection configuration and reports `IM002` (existing
   `ConfigError::NotFound` classification); a transport/handshake failure
   reports `08001`/`HY000`. `IM001`/`IM002` are the phase-6 frozen host mappings
   (present-but-unusable vs absent config) and `08001`/`HY000` are the ADR 0001
   §4 / ADR 0007 transport/handshake mappings; they are host-chosen mappings,
   not the reference's definitions of `IM001`/`IM002` (which are DM SQLSTATEs).
   These are reported on the connecting DBC, not on the environment handle,
   when the key is non-default. A missing or unusable default `flex-odbc` key
   does not block a connection that resolves to another registered key: the
   connect path resolves the connection's driver key before consulting the
   default session's stored config failure; the stored default failure applies
   only when the connection resolves to the default key. This amends the
   phase-6 frozen rule (`docs/test-specs/phase-6/config-bad-driver-diagnostic.md`)
   "the four connect entrypoints report the stored SQLSTATE before DSN
   resolution or any request": the host resolves the connection's driver key
   first (which may read ODBC.INI for a `DSN=`), and reports the stored default
   failure when the resolved key is the default key; no sidecar request is sent
   on the default session. The observable behavior for a DBC whose connection
   resolves to the default key is unchanged (same SQLSTATE, no sidecar request).
   The amended order: resolve the connection's driver key first; if the
   resolved key is the default key, report the stored default config failure
   before the already-open `08002` and empty-input checks, exactly as the
   phase-6 rule requires (an empty connection string and an empty `SQLConnect`
   `ServerName` resolve to the default key, so a config-failed default
   environment reports the stored failure for them — unchanged); if the
   resolved key is non-default, skip the stored default failure and proceed.
   The already-open `08002` check applies to every connect.
   `SQLConnect`/`SQLConnectW`'s `report_config_failure` and `plan_connect`'s
   `connect_precheck_error` move after driver-key resolution (or take the
   resolved key), so a host-only default environment with a valid second key
   can connect via `SQLDriverConnect` and the Test button. No wire protocol
   change: the same requests and responses; a session is another
   `hello`/`alloc_env`/`set_env_attr`/`alloc_connect`/`connect` sequence on its
   own channel; no proto field, capability bit, or envelope change.

6. **Setup engine.** `ConfigDSN`/`ConfigDSNW` keep using `lpszDriver`; the
   connect prompt keeps using `select_driver_identifier(explicit DRIVER,
   stored DSN Driver)` with `flex-odbc` fallback; the Test button's
   `test_connection_string` includes `DRIVER=<request.driver>` so the connect
   path resolves the same key; the enumeration probe
   (`HostEnumerator`/`enumerate.rs`) binds its transient environment/connection
   to the driver key it loaded (`request.driver`), not the default: the probe
   must pass the driver identity explicitly or include `DRIVER=<request.driver>`
   in the probe's connection string so its transient connection uses the loaded
   key's session rather than the default. `report_config_failure` and
   `connect_precheck_error` move after driver-key resolution (or take the
   resolved key), so a host-only default environment with a valid second key
   can connect via `SQLDriverConnect` and the Test button.

7. **Tests.** Unit tests in `sdk/src/config.rs`, `sdk/src/odbc/connect.rs`,
   `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/info.rs`, and
   `sdk/src/odbc/setup_glue.rs` for identifier resolution (including canonical
   casing and the load-by-resolved-location path), the session map, binding and
   rebind, pre-connect attribute replay and record lifetime, configuration
   scope, and fallback. ABI tests in `sdk/abi-tests/tests/multi_driver_key.rs`
   registering two driver keys under the test ODBCINST root (default
   `flex-odbc` and a second key, for example `flex-odbc-alt`) pointing at two
   mock sidecars: `SQLConnect` to a DSN whose `Driver=` is the second key;
   `SQLDriverConnect` with `DRIVER=<second key>`, blank `DRIVER=`, and `DSN=`;
   two connections under one environment, one per key, each seeing its own
   `SqlGetInfo` override and `SqlDialect` normalization; a config-failed default
   environment with empty input (stored failure) and with a valid second key
   (connect succeeds); unusable second key `IM001`; setup-only second key
   `IM002`; unregistered second identifier falling back to `flex-odbc`;
   pre-connect forwarded attribute replay; `SQL_DRIVER_NAME` `"flex_odbc.dll"`
   on both keys unless overridden. A two-sidecar capability ABI test asserting
   `SQLGetFunctions`, `SQLGetInfo(SQL_SCROLL_OPTIONS)`, and `SQLNativeSql`
   differ per connection when the two mock sidecars advertise different
   capabilities. A wire test asserting the non-default session sends
   `set_env_attr` with the environment's stored ODBC version after `alloc_env`
   and before `alloc_connect`/`connect`. A second mock sidecar is required for
   the per-key hello advertisement test (the mock reads
   `MOCK_SIDECAR_GET_INFO_VALUES` at startup); one mock can serve both keys
   only when the test does not need different hello advertisements. No SQL
   Server baseline scenarios, no capture, no `REQUIRED_SCENARIOS` change. Docs
   updates: `docs/developer/grpc-deployment.md`, `BUILD.md`. The ABI fixture
   extends `DriverConfigFixture`
   (`crates/flex-odbc-test-support/src/driver_config.rs`) with a second-key
   helper; `sdk/abi-tests` has no `windows-sys` dependency, so writing the
   second key directly in `sdk/abi-tests/tests/common/mod.rs` is not
   implementable. The follow-up task's `touches` list widens to include that
   file.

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
   **canonical** registry subkey name: the host enumerates the base subkeys and
   matches case-insensitively to obtain the registry's actual casing, so
   `DRIVER=FLEX-ODBC-ALT` and `DRIVER=flex-odbc-alt` map to one session and one
   launch key. It is the ODBCINST.INI subkey name, not the `Driver` value and
   not the reported `SQL_DRIVER_NAME`.
5. A load-by-resolved-location function in `sdk/src/config.rs` reads the subkey
   directly from the resolved location without re-running `resolve_driver_key`.
   The session map is keyed by the canonical resolved location path; the
   launcher key remains the resolved `DriverConfig.driver_key` (the full
   display path). The resolved path is never passed back through
   `load_for_driver(Some(...))`, which would re-resolve it and fall back to
   `flex-odbc`.
6. The connect path resolves the driver key from the connection string as
   follows:

| Entrypoint | Explicit `DRIVER=` | DSN `Driver=` | Result |
| --- | --- | --- | --- |
| `SQLDriverConnect`/`W` | present, non-blank | any | explicit value (first occurrence) |
| `SQLDriverConnect`/`W` | present, blank | any | `flex-odbc` fallback; DSN lookup suppressed |
| `SQLDriverConnect`/`W` | absent | present, non-blank | DSN `Driver=` value |
| `SQLDriverConnect`/`W` | absent | absent/blank/unregistered DSN | `flex-odbc` fallback |
| `SQLDriverConnect`/`W` | absent | DSN registry read error | `flex-odbc` fallback |
| `SQLDriverConnect`/`W` | absent | `FILEDSN=`-only string | `flex-odbc` fallback |
| `SQLDriverConnect`/`W` | unparseable string | n/a | `flex-odbc` fallback |
| `SQLConnect`/`W` | n/a | present, non-blank | DSN `Driver=` value |
| `SQLConnect`/`W` | n/a | absent/blank/unregistered DSN | `flex-odbc` fallback |
| `SQLConnect`/`W` | n/a | `ServerName="DEFAULT"` | ordinary DSN name (`Default` section); no driver-side Default fallback |

7. A prompted `SQLDriverConnect` uses the identity the setup engine selected
   (`select_driver_identifier(explicit DRIVER, stored DSN Driver)` with
   `flex-odbc` fallback). The completed connection string carries
   `DRIVER=<identity>` when the DSN has a `Driver` value or the application
   supplied `DRIVER=`; when neither supplies a driver, the identity is
   `flex-odbc` and the completed string carries no `DRIVER=`, which resolves to
   `flex-odbc`.
8. The host reads a driver key's configuration once per (environment, driver
   key) session, not once per connection. The default key's configuration is
   snapshotted at `SQLAllocHandle(ENV)`; a non-default key's configuration is
   snapshotted at its first session establishment (the first connect that
   resolves to it). A later registry edit affects only a later environment for
   the default key and only a later session establishment for a non-default
   key.
9. The DSN lookup is the existing `OdbcIni::read_dsn` order: user scope
   (`HKCU\SOFTWARE\ODBC\ODBC.INI\<DSN>`), then system scope
   (`HKLM\...`), stopping at the first scope that has the section; the scopes
   are not merged. An explicit `DRIVER=` suppresses the lookup entirely
   (presence-based, even blank, regardless of keyword order), per the phase-6
   §G presence-based rule, the reference Driver Guidelines, and
   `OdbcIni::resolve` (`sdk/src/setup_engine/registry.rs:210-212`). The
   explicit value wins when non-blank; blank falls back to `flex-odbc`;
   repeated keywords use the first occurrence.
10. DSN edge cases: a DSN registry read error yields no identifier (default
    key); `SQLConnect` with `ServerName="DEFAULT"` is an ordinary DSN name
    (`Default` section) with no driver-side Default fallback; a `FILEDSN=`-only
    string yields no identifier (the host does not resolve file DSNs; ADR 0014)
    and falls back to `flex-odbc`.
11. TLS/auth material is read once per session at session establishment (ADR
    0008 decisions 2 and 3): the default session at `SQLAllocHandle(ENV)`, a
    non-default session at its first connect; no reload/rotation within a
    session. The hello capability widening applies per session (ADR 0031); the
    driver-key `SqlDialect` default is per session (ADR 0022).

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/config.rs` | `select_driver_identifier_prefers_explicit_and_treats_blank_as_absent` | explicit non-blank wins; blank explicit falls back to DSN; blank DSN yields `None` |
| unit | `resolve_driver_key_defaults_to_flex_odbc_for_absent_or_blank` | `None`, `""`, `"   "` -> `flex-odbc` |
| unit | `resolve_driver_key_matches_a_direct_subkey_name` | a registered subkey name (description) resolves to itself |
| unit | `resolve_driver_key_matches_a_path_like_identifier_to_the_driver_value` | a DLL path containing `\` or `/`, or ending `.dll`, matches the subkey whose `Driver` value equals it |
| unit | `resolve_driver_key_path_match_is_case_insensitive_and_normalizes_slashes` | `/` and `\` forms and case differences match |
| unit | `resolve_driver_key_falls_back_to_flex_odbc_for_an_unregistered_identifier` | an unregistered description or path -> `flex-odbc` |
| unit | `resolve_driver_key_canonicalizes_the_subkey_name_case_insensitively` | `FLEX-ODBC-ALT` and `flex-odbc-alt` resolve to the registry's actual subkey casing; one session and one launch key |
| unit | `load_by_resolved_location_reads_the_subkey_without_re_resolving` | the resolved location path loads the subkey directly; it is never passed back through `load_for_driver(Some(...))` |
| unit | `load_for_driver_reads_the_named_key_and_falls_back_to_flex_odbc` | `load_for_driver(Some("flex-odbc-alt"))` reads that key; `None`/blank reads `flex-odbc` |
| unit | `driver_key_configuration_is_snapshotted_at_env_alloc_for_default_and_first_session_for_non_default` | a later registry edit affects only a later environment (default) or a later session establishment (non-default) |

## Part 2 — Session model

### Contract

1. The environment keeps one sidecar session per driver key. A **session** owns
   the `Channel` (sidecar, plan, launch key, idle close, reopen), the
   `SqlGetInfo` overrides, the hello advertisement, the default `SqlDialect`
   normalizer, the driver-owned call trace configuration (`trace_config`), the
   stored config failure, the `alloc_env` session, the request-id counter, and
   the launcher release flag. `trace_config` is read from the session's driver
   key's loaded config at session establishment and installed before transport
   establishment, so a host-only default session keeps it (existing behavior);
   the default session's trace config is installed at `SQLAllocHandle(ENV)`, a
   non-default session's at its first connect. An `alloc_env` rejection
   (`EstablishFailure::Rejected`) remains an allocation error with no handle
   (phase-6 mapping table); only transport/timeout/server handshake failures
   leave the environment host-only with stored `08001`/`HY000`.
2. The environment keeps the shared state: ODBC version, the connections set,
   diagnostics, and the OAuth2 seams.
3. The default `flex-odbc` session is established at `SQLAllocHandle(ENV)`
   exactly as today: load the `flex-odbc` key, install overrides and
   `SqlDialect`, build the gRPC plan, connect/launch, `hello`/`alloc_env`,
   install the channel and hello advertisement. Discovery failure -> host-only
   environment with stored `IM002`/`IM001`; launch failure -> allocation error
   (no handle, so no connection of any key); transport/handshake failure ->
   host-only with `08001`/`HY000`. A default-key launch failure still fails
   `SQLAllocHandle(ENV)` as today; a default-key discovery/config-defect/
   transport/handshake failure leaves the environment host-only and does not
   block a non-default key connection.
4. At connect, resolve the connection's driver key (Part 1):
   - The default key uses the default session (no change).
   - Another key gets or establishes that key's session on the environment:
     reuse an open or idle-closed session (an idle-closed channel reopens with
     its retained plan, as today); otherwise load the key's configuration and
     establish it with the same rules as the default session. After `alloc_env`
     and before `alloc_connect`/`connect`, the new session sends `set_env_attr`
     with the environment's stored ODBC version (when one was set), so the
     sidecar sees the same environment attribute as the default session.
   - A discovery failure (`IM002`/`IM001`), a config-defect/transport/handshake
     failure (`08001`/`HY000`), or a launch failure (`08001`) is reported on the
     connecting DBC, not on the environment handle (the environment handle
     already exists).
   - A failed session establishment is not cached, so a later connect retries.
   - A key that exists but has no connection values (setup-only) is treated as
     absent for connection configuration and reports `IM002` (existing
     `ConfigError::NotFound` classification); a key with connection values that
     are unusable reports `IM001`.
5. The session's hello advertisement, `SqlGetInfo` overrides, and `SqlDialect`
   apply to connections bound to it. TLS/auth material is read once per session
   at session establishment (ADR 0008 decisions 2 and 3): the default session
   at `SQLAllocHandle(ENV)`, a non-default session at its first connect; no
   reload/rotation within a session. The hello capability widening applies per
   session (ADR 0031).
6. Per-environment serialization (ADR 0002) becomes per-session serialization:
   one data request outstanding per session/channel; different sessions may run
   concurrently. Cancellation stays out of band and targets the session of the
   connection it names. The request-id counter is per session (or uses
   `fetch_max` and never stores a lower value), so a reopen of one session
   cannot move the counter backwards and duplicate an in-flight request id on
   another session.
7. The launcher registry stays keyed by driver key (ADR 0021 decision 2); each
   session registers its channel under its own launch key, and the registry
   already keeps a list of channels per key (`launcher.rs:1318-1340`).
   `connection_connected`/`connection_disconnected` route to the bound
   session's channel and launcher key, so a non-default connection's idle-stop
   count applies to the non-default key's launcher entry.
8. Environment free/drop releases every session's launch key: the release flag
   is per session (or a set of released keys), and `release_launcher` iterates
   every session and releases each session's launch key once.
   `SQLFreeHandle(ENV)` sends `free_env` on every open session and closes every
   channel; each session gets its own `env_handshake_deadline()` for its
   best-effort `free_env`, and a failed or timed-out `free_env` on one session
   does not block closing the others; an idle-closed session sends nothing;
   freeing an environment with live connections remains `HY010`
   (`sdk/src/odbc/handles/registry.rs:254-265`).
9. Two idle mechanisms stay distinct: the process idle stop (ADR 0021 decision
   3) stops a launched process when no connection under any environment sharing
   that driver key is connected for `SidecarIdleTimeoutMs`; the per-channel idle
   close (ADR 0007 decision 5) closes a session's channel when no connection
   bound to that session is connected and no request is in flight for
   `TransportIdleTimeoutMs`.
10. This amends ADR 0001 decisions 1 and 5, ADR 0002, ADR 0021 decisions 2 and
    3, ADR 0028 decision 5, ADR 0008 decisions 2 and 3, and ADR 0031
    (environment-scoped -> per (environment, driver key) session).

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/handles/env.rs` | `environment_keeps_one_session_per_driver_key` | two keys -> two sessions; same key -> one session |
| unit | `environment_default_session_is_established_at_alloc_env` | `SQLAllocHandle(ENV)` loads `flex-odbc` and installs the default session |
| unit | `environment_default_launch_failure_fails_alloc_env` | a default-key launch failure fails `SQLAllocHandle(ENV)` (no handle, no connection of any key) |
| unit | `environment_default_discovery_failure_leaves_host_only_and_does_not_block_a_second_key` | a default-key discovery/config-defect/transport/handshake failure leaves the env host-only; a non-default key connect still succeeds |
| unit | `environment_dissolve_sends_free_env_on_every_open_session` | two open sessions -> two `free_env` frames, both channels closed |
| unit | `environment_dissolve_skips_an_idle_closed_session` | an idle-closed session sends no `free_env` |
| unit | `environment_dissolve_gives_each_session_its_own_handshake_deadline` | a failed/timed-out `free_env` on one session does not block closing the others |
| unit | `environment_restore_connections_reallocates_only_the_sessions_bound_dbcs` | a reopen re-allocates only DBCs bound to that session |
| unit | `environment_free_with_live_connections_is_hy010` | `SQLFreeHandle(ENV)` with a live DBC -> `SQL_ERROR`/`HY010` |
| unit | `environment_releases_every_session_launch_key_on_drop` | drop releases each session's launch key |
| unit | `environment_release_launcher_releases_each_session_key_once` | `release_launcher` iterates every session and releases each session's launch key once |
| unit | `environment_sessions_serialize_independently` | a request on session A does not block a request on session B |
| unit | `environment_request_id_counter_is_per_session_and_never_moves_backwards` | a reopen of one session cannot move the counter backwards or duplicate an in-flight request id on another session |
| unit | `environment_connection_connected_routes_to_the_bound_sessions_launcher_key` | `connection_connected`/`connection_disconnected` route to the bound session's channel and launcher key |
| unit | `environment_info_override_and_advertisement_are_per_session` | each session's maps are independent |
| unit | `environment_normalizer_is_per_session` | each session's default `SqlDialect` is independent |
| unit | `trace_config_is_per_session_and_follows_the_bound_session` | each session's `trace_config` comes from its driver key's loaded config; `config_for_object` resolves env -> default session, dbc -> bound session, stmt/desc -> its connection's bound session; before connect a DBC uses the default session's trace config; `traced_alloc_env` uses the default session's trace config |
| unit | `environment_non_default_session_sends_set_env_attr_with_the_stored_odbc_version` | after `alloc_env` and before `alloc_connect`/`connect`, the non-default session sends `set_env_attr` with the environment's stored ODBC version (when one was set) |
| unit | `environment_process_idle_stop_and_channel_idle_close_are_distinct` | process idle stop (`SidecarIdleTimeoutMs`, ADR 0021 decision 3) vs per-channel idle close (`TransportIdleTimeoutMs`, ADR 0007 decision 5) |

## Part 3 — Connection binding and pre-connect attribute replay

### Contract

1. `SQLAllocHandle(DBC)` is unchanged: it sends `alloc_connect` on the default
   `flex-odbc` session (or allocates a host-only DBC with connection id 0 when
   the default session is host-only) and binds the DBC to the default session.
2. At connect, after resolving the driver key:
   - The default key keeps the DBC on the default session and its existing
     connection id.
   - Another key establishes/reuses that key's session and sends `alloc_connect`
     on it (bounded by the login deadline). If `alloc_connect` fails, the
     connect fails with the mapped SQLSTATE and the DBC stays bound to its
     previous session (unconnected), so a later connect can retry (rollback).
   - On a successful `alloc_connect`, the host binds the DBC to the resolved
     session and its new connection id, releases the old connection object with
     a best-effort `free_connect` notice (only when the old session is open and
     the old connection id is non-zero; a host-only default session sends
     nothing), clears `DbmsCache`, and replays the recorded pre-connect sets in
     order on the new connection object after `alloc_connect` and before
     `connect`.
   - A replay rejection or a `connect` failure leaves the DBC bound to the
     resolved session (unconnected); the default connection object was already
     released. A later connect to the default key rebinds: it sends
     `alloc_connect` on the default session, releases the non-default
     connection object with `free_connect`, binds, and replays.
3. `SQLDisconnect` leaves the DBC bound to its session and connection id; a
   reconnect to the same key reuses it, and a reconnect to another key rebinds
   as above.
4. Every request that embeds a connection id uses the bound session's channel
   and the bound connection id.
5. A reopen of a session re-allocates the server-side connection only for the
   DBCs bound to that session.
6. Pre-connect forwarded attributes:
   - `SQLSetConnectAttr`/`SQLSetConnectAttrW` before connect continue to
     forward immediately to the default session (preserving the immediate
     verdict and pre-connect `SQLGetConnectAttr` read-back). Immediate
     pre-connect forwarding is the existing direct-FFI host behavior; the
     reference's DM defers the driver's `SQLSetConnectAttr` to connect.
   - The host records each successful forwarded set (attribute id and value)
     made while the DBC is not connected. Post-connect sets are not recorded
     (they are connection state on the bound session). The record is cleared on
     `SQLFreeHandle(DBC)`.
   - When connect binds the DBC to a non-default session, the host replays the
     recorded sets in order on the new connection object after `alloc_connect`
     and before `connect`.
   - A replay rejection fails the connect with the reply's SQLSTATE. This is a
     documented host deviation from the reference: the reference says a
     pre-connect attribute persists even if `SQLSetConnectAttr` fails in the
     driver when the application connects, and the DM returns
     `SQL_SUCCESS_WITH_INFO`/`IM006` for the connection function; the host
     treats a replay rejection on the resolved session as a connect failure
     with the reply's SQLSTATE (the default-key path is unchanged; the spec's
     Conflicts/pending records it).
   - Host-owned attributes and the deadline mirror are already per-DBC and need
     no replay.
   - After connect, sets and gets go to the bound session.
7. `SQLDisconnect` and `SQLFreeHandle(DBC)` operate on the bound session as
   today; a DBC that never connected stays bound to the default session.
8. A pre-connect forwarded set on a host-only default session fails with the
   existing `request_attribute` mapping (no sidecar; `IpcError::Closed` -> the
   existing transport SQLSTATE), is not recorded, and is not replayed; the
   application can set it after connecting to the non-default key. No new
   local-record path is added.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/connect.rs` | `connect_non_default_key_establishes_a_session_and_binds_the_dbc` | second key -> session established, `alloc_connect` on it, DBC bound to it |
| unit | `connect_reuses_an_existing_non_default_session` | a second connect to the same key reuses the session |
| unit | `connect_failed_non_default_session_establishment_is_not_cached` | a failed establishment is retried on the next connect |
| unit | `connect_non_default_key_releases_the_default_connection_with_free_connect` | default connection object gets a best-effort `free_connect` |
| unit | `connect_non_default_alloc_connect_failure_rolls_back_to_the_previous_binding` | failed `alloc_connect` -> DBC stays on its previous binding, unconnected |
| unit | `connect_replays_pre_connect_forwarded_attributes_in_order` | recorded sets replay in order after `alloc_connect`, before `connect` |
| unit | `connect_replay_rejection_fails_with_the_reply_sqlstate_and_leaves_the_dbc_bound_to_the_resolved_session` | a replay rejection fails connect with the reply's SQLSTATE; DBC stays bound to the resolved session (unconnected) |
| unit | `connect_failure_after_binding_leaves_the_dbc_bound_to_the_resolved_session` | a `connect` failure leaves the DBC bound to the resolved session (unconnected) |
| unit | `connect_reconnect_to_the_default_key_rebinds_and_replays` | after a non-default connect, a later connect to the default key sends `alloc_connect` on the default session, releases the non-default connection with `free_connect`, binds, and replays |
| unit | `connect_disconnect_retains_the_binding_and_reconnect_to_the_same_key_reuses_it` | `SQLDisconnect` leaves the DBC bound to its session and connection id; reconnect to the same key reuses it |
| unit | `connect_reconnect_to_another_key_rebinds` | reconnect to another key rebinds as above |
| unit | `connect_default_key_uses_the_default_session_without_a_new_frame` | default key sends no new session frame |
| unit | `connect_records_only_pre_connect_forwarded_sets_and_clears_on_dbc_free` | only successful pre-connect forwarded sets are recorded; the record is cleared on `SQLFreeHandle(DBC)` |
| unit | `connect_post_connect_sets_are_not_recorded` | post-connect sets are not recorded |
| unit | `connect_pre_connect_forwarded_set_on_host_only_default_session_fails_and_is_not_replayed` | fails with the existing `request_attribute` mapping (`IpcError::Closed` -> existing transport SQLSTATE); not recorded; not replayed |
| unit | `connect_already_open_08002_applies_to_every_connect` | the already-open `08002` check applies to every connect |

## Part 4 — Configuration scope

### Contract

1. After connect, the connection's driver key determines:
   - the sidecar endpoint/launch/TLS/auth material (the session's plan);
   - the `SqlGetInfo` overrides and hello advertisement used by `SQLGetInfo`
     (the bound session's maps);
   - the default `SqlDialect` normalizer (the bound session's `SqlDialect`),
     with the connection-string/DSN `SqlDialect` override still winning over
     the driver-key default and `tsql` as the final fallback;
   - the driver-owned call trace configuration (`trace_config`): a connection
     bound to a non-default key traces with that key's `TraceFile`,
     `TraceMaxBytes`, and setup schema; `config_for_object` resolves the
     object's bound session (env -> default session; dbc -> bound session;
     stmt/desc -> its connection's bound session); before connect a DBC is
     bound to the default session and uses the default session's trace config;
     `traced_alloc_env` uses the default session's trace config;
   - the setup schema/provider (already per identifier).
2. Every capability read resolves through the connection's bound session, not
   the environment's default channel: `capabilities()`, `auth_capabilities()`,
   `supports_raw_sql()`, `unimplemented_functions()`, `sidecar_handle()`,
   `SQLGetInfo` cursor values and `SQL_TXN_CAPABLE`, `SQLGetFunctions`,
   `SQLNativeSql` raw mode, statement/catalog gates, cancel, and connect.
3. Before connect (allocated-but-never-connected DBC), host-owned `SQLGetInfo`
   values use the default session's overrides and advertisement, as today; the
   Windows DM's pre-connect probe is unchanged. A non-default key's
   `SqlGetInfo.SQL_DRIVER_ODBC_VER` override is not visible to the DM's
   pre-connect classification (the DM classifies the driver DLL, which is the
   same `flex_odbc.dll` for every key).
4. After a later disconnect, the connection keeps its bound session's
   configuration for the `08003` rule (host-owned values are `08003` after
   disconnect except `SQL_ODBC_VER`, unchanged).
5. `SQL_DRIVER_NAME` stays `"flex_odbc.dll"`: the reference defines it as the
   file name of the driver used to access the data source, and every registered
   driver name is the same `flex_odbc.dll` host; it is not the ODBCINST.INI key
   name. A driver key that wants a different reported name uses the existing
   `SqlGetInfo.SQL_DRIVER_NAME` override.
6. `SQL_DRIVER_VER` and `SQL_DRIVER_ODBC_VER` are unchanged.
7. `SQLGetInfo` forwarded values (`SQL_DBMS_NAME`, `SQL_DBMS_VER`) and
   `SQL_TXN_CAPABLE` come from the bound session's sidecar; the per-connection
   `DbmsCache` is cleared on disconnect and on a session rebind.
8. `SQLGetInfo` precedence remains
   `override -> advertisement -> host built-in -> default`, evaluated against
   the bound session's maps.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/info.rs` | `get_info_uses_the_bound_sessions_overrides_and_advertisement` | each bound session's override/advertisement wins for its DBC |
| unit | `get_info_sql_driver_name_stays_flex_odbc_dll_for_every_driver_key` | `"flex_odbc.dll"` on both keys |
| unit | `get_info_sql_driver_name_override_wins_for_a_driver_key` | `SqlGetInfo.SQL_DRIVER_NAME` override per key |
| unit | `get_info_before_connect_uses_the_default_session` | allocated-but-never-connected DBC uses default session's maps |
| unit | `get_info_after_disconnect_is_08003_except_sql_odbc_ver` | `08003` after disconnect except `SQL_ODBC_VER` |
| unit | `get_info_dbms_cache_is_cleared_on_disconnect_and_rebind` | `DbmsCache` cleared on disconnect and on rebind |
| unit | `get_info_cursor_values_and_txn_capable_use_the_bound_session` | `SQL_SCROLL_OPTIONS` and `SQL_TXN_CAPABLE` read the bound session's capabilities |
| unit | `get_functions_uses_the_bound_sessions_unimplemented_functions` | `SQLGetFunctions` reads the bound session's `unimplemented_functions()` |
| unit | `native_sql_raw_mode_uses_the_bound_session` | `SQLNativeSql` raw mode reads the bound session's `supports_raw_sql()` |
| unit | `capability_reads_route_through_the_bound_session` | `capabilities()`, `auth_capabilities()`, `supports_raw_sql()`, `unimplemented_functions()`, `sidecar_handle()`, statement/catalog gates, cancel, and connect use the bound session |
| unit `sdk/src/odbc/connect.rs` | `connect_sql_dialect_override_wins_over_the_driver_key_default` | connection-string/DSN `SqlDialect` wins; `tsql` final fallback |

## Part 5 — Compatibility and fallback

### Contract

1. Existing DSNs and connection strings that name `flex-odbc`, name no driver,
   or name an unregistered driver behave exactly as today: the identifier
   resolves to the `flex-odbc` key (or the fallback), the default session is
   used, and no new wire frame is sent.
2. A blank `DRIVER=` suppresses the DSN lookup and resolves to the `flex-odbc`
   fallback; it does not read the DSN's `Driver=`.
3. An explicit `DRIVER=` wins over the DSN's `Driver=` when both appear. The
   host follows the phase-6 §G presence-based rule: an explicit `DRIVER=`, even
   blank, suppresses the DSN lookup regardless of keyword order; the explicit
   value wins when non-blank, and the `flex-odbc` fallback applies when blank.
   Repeated keywords use the first occurrence.
4. An unregistered identifier (description or path) resolves to the `flex-odbc`
   fallback (existing `resolve_driver_key` rule); there is no "missing second
   key" path. The `flex-odbc` fallback is a host compatibility choice for
   direct-FFI callers (existing rule and `BUILD.md`), not the reference DM's
   `IM003`; the DM would return `IM003` for an unregistered `DRIVER` keyword.
5. The Default data source fallback is DM-owned (ADR 0005 §6); the host's
   `flex-odbc` fallback for a missing/unregistered DSN is a direct-FFI
   deviation. `DSN=DEFAULT` is an ordinary DSN name (`Default` section) with no
   driver-side Default fallback.
6. FILEDSN resolution is DM-owned (ADR 0014); the host does not resolve file
   DSNs, so a `FILEDSN=`-only string yields no identifier and falls back to
   `flex-odbc` (direct-FFI deviation).
7. A registered driver key that is present but unusable (missing `ProtocolType`,
   non-string required value, bad endpoint, missing TLS material, etc.) reports
   its own `IM001`; a missing key reports `IM002`; a key that exists but has no
   connection values (setup-only) is treated as absent for connection
   configuration and reports `IM002` (existing `ConfigError::NotFound`
   classification); a transport/handshake failure reports `08001`/`HY000`.
   `IM001`/`IM002` are the phase-6 frozen host mappings (present-but-unusable vs
   absent config) and `08001`/`HY000` are the ADR 0001 §4 / ADR 0007
   transport/handshake mappings; they are host-chosen mappings, not the
   reference's definitions of `IM001`/`IM002` (which are DM SQLSTATEs). These
   are reported on the connecting DBC, not on the environment handle, when the
   key is non-default.
8. A missing or unusable default `flex-odbc` key does not block a connection
   that resolves to another registered key: the connect path resolves the
   connection's driver key before consulting the default session's stored
   config failure; the stored default failure applies only when the connection
   resolves to the default key.
9. This amends the phase-6 frozen rule
   (`docs/test-specs/phase-6/config-bad-driver-diagnostic.md`) "the four
   connect entrypoints report the stored SQLSTATE before DSN resolution or any
   request": the host resolves the connection's driver key first (which may
   read ODBC.INI for a `DSN=`), and reports the stored default failure when the
   resolved key is the default key; no sidecar request is sent on the default
   session. The observable behavior for a DBC whose connection resolves to the
   default key is unchanged (same SQLSTATE, no sidecar request).
10. The amended order: resolve the connection's driver key first; if the
    resolved key is the default key, report the stored default config failure
    before the already-open `08002` and empty-input checks, exactly as the
    phase-6 rule requires (an empty connection string and an empty `SQLConnect`
    `ServerName` resolve to the default key, so a config-failed default
    environment reports the stored failure for them — unchanged); if the
    resolved key is non-default, skip the stored default failure and proceed.
    The already-open `08002` check applies to every connect.
    `SQLConnect`/`SQLConnectW`'s `report_config_failure` and `plan_connect`'s
    `connect_precheck_error` move after driver-key resolution (or take the
    resolved key), so a host-only default environment with a valid second key
    can connect via `SQLDriverConnect` and the Test button.
11. No wire protocol change: the same requests and responses; a session is
    another `hello`/`alloc_env`/`set_env_attr`/`alloc_connect`/`connect`
    sequence on its own channel; no proto field, capability bit, or envelope
    change.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/connect.rs` | `connect_resolves_the_driver_key_from_explicit_driver` | explicit `DRIVER=` selects the key |
| unit | `connect_resolves_the_driver_key_from_the_dsn_driver_value` | DSN `Driver=` selects the key |
| unit | `connect_blank_driver_suppresses_dsn_lookup_and_uses_flex_odbc` | blank `DRIVER=` -> `flex-odbc`, DSN not read |
| unit | `connect_explicit_driver_wins_over_the_dsn_driver_value` | explicit wins over DSN `Driver=` |
| unit | `connect_explicit_driver_suppresses_dsn_lookup_regardless_of_keyword_order` | `DSN=...;DRIVER=...` and `DRIVER=...;DSN=...` both suppress the DSN lookup |
| unit | `connect_repeated_keywords_use_the_first_occurrence` | repeated keywords use the first occurrence |
| unit | `connect_unparseable_string_or_missing_dsn_uses_flex_odbc` | unparseable/missing DSN -> `flex-odbc` |
| unit | `connect_dsn_registry_read_error_yields_no_identifier` | a DSN registry read error -> default key |
| unit | `connect_filedns_only_string_yields_no_identifier` | `FILEDSN=`-only string -> default key |
| unit | `connect_server_name_default_is_an_ordinary_dsn_name` | `ServerName="DEFAULT"` reads the `Default` section; no driver-side Default fallback |
| unit | `connect_unregistered_second_identifier_falls_back_to_flex_odbc` | an unregistered second description or path -> `flex-odbc` fallback; default session used; no new wire frame |
| unit | `connect_setup_only_second_key_reports_im002` | a setup-only second key (no connection values) -> `IM002` on the connecting DBC |
| unit | `connect_unusable_second_key_reports_im001` | unusable second key (connection values present but invalid) -> `IM001` on DBC |
| unit | `connect_missing_default_key_does_not_block_a_registered_second_key` | host-only default env; second-key connect succeeds |
| unit | `connect_missing_default_key_reports_im002_for_the_default_key` | default-key connect reports stored `IM002` |
| unit | `connect_config_failed_default_env_with_empty_input_reports_the_stored_failure` | a config-failed default env with an empty connection string or empty `SQLConnect` `ServerName` reports the stored failure (phase-6 unchanged) |
| unit | `connect_config_failed_default_env_with_a_valid_second_key_connects` | a config-failed default env with a valid second key connects successfully |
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
6. `report_config_failure` and `connect_precheck_error` move after driver-key
   resolution (or take the resolved key), so a host-only default environment
   with a valid second key can connect via `SQLDriverConnect` and the Test
   button.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/setup_glue.rs` | `plan_connect_selects_the_driver_identity_from_explicit_driver_or_dsn` | explicit `DRIVER=` wins; else DSN `Driver=`; else `flex-odbc` |
| unit | `plan_connect_completed_string_carries_driver_when_the_dsn_or_app_supplies_one` | completed string carries `DRIVER=<identity>` |
| unit | `plan_connect_completed_string_omits_driver_when_neither_supplies_one` | no `DRIVER=`; resolves to `flex-odbc` |
| unit | `test_connection_string_includes_driver_request_driver` | Test button string includes `DRIVER=<request.driver>` |
| unit | `enumerator_probe_binds_to_the_loaded_driver_key` | probe's transient connection uses `request.driver`'s session |
| unit | `plan_connect_precheck_runs_after_driver_key_resolution` | `connect_precheck_error` runs after driver-key resolution; a host-only default env with a valid second key proceeds |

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
`MOCK_SIDECAR_GET_INFO_VALUES` (the mock reads it at startup); one mock can
serve both keys only when the test does not need different hello
advertisements. Per-key `SqlGetInfo.*` overrides and `SqlDialect` are registry
values on each key.

| Tier | Test | Assertion |
|---|---|---|
| ABI `sdk/abi-tests/tests/multi_driver_key.rs` | `sqlconnect_dsn_driver_selects_the_second_key` | `SQLConnect` to a DSN whose `Driver=` is the second key -> second session, `alloc_connect` + `connect` on it, default connection released with `free_connect` |
| ABI | `sqldriverconnect_explicit_driver_selects_the_second_key` | `DRIVER=<second key>` -> second session |
| ABI | `sqldriverconnect_blank_driver_uses_the_flex_odbc_fallback` | blank `DRIVER=` with a DSN whose `Driver=` is the second key -> default session |
| ABI | `sqldriverconnect_dsn_selects_the_second_key` | `DSN=<dsn with Driver=second key>` -> second session |
| ABI | `two_connections_under_one_environment_use_their_own_keys` | one connection per key; each sees its own `SqlGetInfo` override and `SqlDialect` normalization |
| ABI | `missing_default_key_does_not_block_a_registered_second_key` | ENV host-only; second-key connect succeeds; default-key connect reports stored `IM002` |
| ABI | `config_failed_default_environment_with_empty_input_reports_the_stored_failure` | config-failed default env with empty input reports the stored failure (phase-6 unchanged) |
| ABI | `config_failed_default_environment_with_a_valid_second_key_connects` | config-failed default env with a valid second key connects successfully |
| ABI | `unusable_second_key_reports_im001` | second key present but unusable (connection values present but invalid) -> `SQL_ERROR`/`IM001` on DBC |
| ABI | `setup_only_second_key_reports_im002` | second key present but setup-only (no connection values) -> `SQL_ERROR`/`IM002` on DBC |
| ABI | `unregistered_second_identifier_falls_back_to_flex_odbc` | unregistered second description or path -> `flex-odbc` fallback; default session used; no new wire frame |
| ABI | `pre_connect_forwarded_attribute_is_replayed_on_the_second_key` | pre-connect `SQLSetConnectAttr` forwarded to default session, then replayed on the second session after `alloc_connect` before `connect` |
| ABI | `pre_connect_forwarded_attribute_on_host_only_default_session_fails_and_is_not_replayed` | fails with the existing `request_attribute` mapping (`IpcError::Closed` -> existing transport SQLSTATE); not recorded; not replayed |
| ABI | `sql_driver_name_is_flex_odbc_dll_on_both_keys` | `SQLGetInfo(SQL_DRIVER_NAME)` -> `"flex_odbc.dll"` on both keys |
| ABI | `sql_driver_name_override_is_per_key` | `SqlGetInfo.SQL_DRIVER_NAME` override on one key wins for that key only |
| ABI | `sql_dialect_default_is_per_key_and_connection_override_wins` | each key's `SqlDialect` default; connection-string `SqlDialect` wins |
| ABI | `sql_get_info_override_is_per_key` | each key's `SqlGetInfo.*` override wins for its connection |
| ABI | `two_sidecar_capabilities_differ_per_connection` | two mock sidecars advertising different capabilities: `SQLGetFunctions`, `SQLGetInfo(SQL_SCROLL_OPTIONS)`, and `SQLNativeSql` differ per connection |
| ABI | `per_key_hello_advertisement_uses_a_second_mock_sidecar` | each key's hello advertisement comes from its own mock sidecar (`MOCK_SIDECAR_GET_INFO_VALUES` read at startup) |
| ABI | `non_default_session_sends_set_env_attr_with_the_stored_odbc_version` | wire test: after `alloc_env` and before `alloc_connect`/`connect`, the non-default session sends `set_env_attr` with the environment's stored ODBC version |
| ABI | `rollback_on_failed_alloc_connect_keeps_the_previous_binding` | a failed `alloc_connect` on the resolved session fails the connect and leaves the DBC on its previous binding |
| ABI | `replay_rejection_fails_connect_and_leaves_the_dbc_bound_to_the_resolved_session` | a replay rejection fails the connect with the reply's SQLSTATE; DBC stays bound to the resolved session (unconnected) |
| ABI | `reconnect_to_the_default_key_rebinds_and_replays` | after a non-default connect, a later connect to the default key rebinds and replays |
| ABI | `environment_free_sends_free_env_on_every_session` | `SQLFreeHandle(ENV)` sends `free_env` on both open sessions |

The ABI fixture extends `DriverConfigFixture`
(`crates/flex-odbc-test-support/src/driver_config.rs`) with a second-key helper
(for example `add_driver_key(name)` returning a key handle with
`set`/`set_u32`/`set_property`). `sdk/abi-tests` has no `windows-sys`
dependency, so writing the second key directly in
`sdk/abi-tests/tests/common/mod.rs` is not implementable; the fixture extension
is required. The follow-up task's `touches` list widens to include
`crates/flex-odbc-test-support/src/driver_config.rs`.

### Mock sidecar

No new mock mode is required. The existing mock sidecar covers the wire: the
same `hello`/`alloc_env`/`set_env_attr`/`alloc_connect`/`connect` sequence on
each session's channel, `MOCK_SIDECAR_GET_INFO_VALUES` for per-key hello
advertisement (read at startup; a second mock sidecar is required when the test
needs different hello advertisements per key), `MOCK_SIDECAR_REPORT` for frame
observation, and `MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE` for rejection
cases. The mock's `--exit-on-free-env` flag is used by the ABI fixture as
today.

### No SQL Server baseline

No SQL Server baseline scenario, capture, `test-data/expected/*` change,
`REQUIRED_SCENARIOS` change, or `PENDING_REPLAY` entry is added. This behavior
is host configuration resolution, not SQL Server behavior; the baseline tool is
not run.

### Docs

- `docs/developer/grpc-deployment.md`: configuration comes from the resolved
  ODBCINST.INI driver key per connection (explicit `DRIVER=`, DSN `Driver=`,
  `flex-odbc` fallback); the driver key is the canonical registry subkey name;
  each driver key has its own endpoint/launch/TLS/auth, `SqlGetInfo` overrides,
  hello advertisement, and `SqlDialect`; the default `flex-odbc` session is
  established at `SQLAllocHandle(ENV)`; a non-default key's session is
  established at connect; snapshot timing (default at ENV allocation,
  non-default at first session establishment); `SQL_DRIVER_NAME` stays
  `"flex_odbc.dll"` unless overridden.
- `BUILD.md` lines 427-434: the ODBCINST.INI key name follows the driver
  (`ConfigDSN` `lpszDriver`, connection `DRIVER` keyword or resolved DSN
  `Driver=`, `flex-odbc` fallback; DLL path matches the entry whose `Driver`
  value is that path); the same key carries the transport, `SqlGetInfo.*`,
  `SqlDialect`, and setup-only values; `SQL_DRIVER_NAME` stays
  `"flex_odbc.dll"` unless overridden.

### Files the coder may touch

`sdk/src/config.rs`, `sdk/src/odbc/handles/env.rs`,
`sdk/src/odbc/handles/channel.rs` (if the session split needs it),
`sdk/src/odbc/handles/connection.rs` (if the binding/replay state needs it),
`sdk/src/odbc/handles/statement.rs` (capability reads),
`sdk/src/odbc/handles/registry.rs` (`alloc_dbc` at `:160`, if `Connection::new`
gains a session parameter), `sdk/src/odbc/connect.rs`,
`sdk/src/odbc/ffi/connection.rs`, `sdk/src/odbc/ffi/env.rs`,
`sdk/src/odbc/ffi/common.rs`, `sdk/src/odbc/ffi/cancel.rs` (capability reads),
`sdk/src/odbc/ffi/statement/attributes.rs`,
`sdk/src/odbc/ffi/statement/catalog.rs`, `sdk/src/odbc/ffi/statement/exec.rs`,
`sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/ffi/statement/mod.rs`
(capability reads), `sdk/src/odbc/setup_glue.rs`,
`sdk/src/odbc/enumerate.rs`, `sdk/src/odbc/info.rs`,
`sdk/src/odbc/functions.rs`, `sdk/src/odbc/attributes.rs` (if the replay record
needs it), `sdk/src/launcher.rs`,
`sdk/abi-tests/tests/multi_driver_key.rs` (new),
`sdk/abi-tests/tests/common/mod.rs`,
`crates/flex-odbc-test-support/src/driver_config.rs` (required second-key
fixture helper), `docs/developer/grpc-deployment.md`, `BUILD.md`. No `proto/`,
`samples/`, `scripts/`, `test-data/expected/*`, `tools/sqlserver-baseline/`, or
`REQUIRED_SCENARIOS` change.

## Expected outcomes

No SQL Server capture exists; every value below is from the reference digest,
an ADR decision, or the frozen contract above. `Match` is exact unless stated.

| Call / case | Return | SQLSTATE | Match |
|---|---|---|---|
| `SQLAllocHandle(ENV)`, default `flex-odbc` key valid | `SQL_SUCCESS` | — | default session established |
| `SQLAllocHandle(ENV)`, default key missing | `SQL_SUCCESS` | — | host-only env; stored `IM002`; non-default key connect still succeeds |
| `SQLAllocHandle(ENV)`, default key unusable | `SQL_SUCCESS` | — | host-only env; stored `IM001`; non-default key connect still succeeds |
| `SQLAllocHandle(ENV)`, default key launch failure | `SQL_ERROR` | — | no handle; no connection of any key |
| `SQLAllocHandle(ENV)`, default key transport/handshake failure | `SQL_SUCCESS` | — | host-only env; stored `08001`/`HY000`; non-default key connect still succeeds |
| `SQLAllocHandle(DBC)` on default session | `SQL_SUCCESS` | — | `alloc_connect` on default session; DBC bound to default |
| `SQLAllocHandle(DBC)` on host-only default env | `SQL_SUCCESS` | — | host-only DBC id 0; bound to default |
| `SQLConnect` DSN `Driver=` = second key | `SQL_SUCCESS` | — | second session; `set_env_attr` with stored ODBC version after `alloc_env` before `alloc_connect`; `alloc_connect` + `connect` on it; default connection released with `free_connect` |
| `SQLConnect` DSN `Driver=` = `flex-odbc` | `SQL_SUCCESS` | — | default session; no new session |
| `SQLConnect` DSN missing/unregistered/no `Driver=` | sidecar outcome | — | default session; no new session |
| `SQLConnect` DSN registry read error | sidecar outcome | — | no identifier; default session |
| `SQLConnect` `ServerName="DEFAULT"` | sidecar outcome | — | ordinary DSN name (`Default` section); no driver-side Default fallback |
| `SQLConnect` empty server | `SQL_ERROR` | `IM002` | resolves to default key; config-failed default env reports stored failure first (phase-6 unchanged) |
| `SQLDriverConnect` explicit `DRIVER=<second key>` | `SQL_SUCCESS` | — | second session |
| `SQLDriverConnect` explicit `DRIVER=<DLL path>` matching second key's `Driver` value | `SQL_SUCCESS` | — | second session |
| `SQLDriverConnect` `DRIVER=FLEX-ODBC-ALT` vs `flex-odbc-alt` | `SQL_SUCCESS` | — | canonical subkey name; one session and one launch key |
| `SQLDriverConnect` blank `DRIVER=` with `DSN=` whose `Driver=` is second key | `SQL_SUCCESS` | — | default session; DSN lookup suppressed |
| `SQLDriverConnect` `DRIVER=<second key>;DSN=<dsn with Driver=flex-odbc>` | `SQL_SUCCESS` | — | second key wins |
| `SQLDriverConnect` `DSN=<dsn with Driver=second key>` | `SQL_SUCCESS` | — | second session |
| `SQLDriverConnect` no `DRIVER`/`DSN` | `SQL_SUCCESS` | — | default session |
| `SQLDriverConnect` unparseable string | `SQL_SUCCESS` | — | default session |
| `SQLDriverConnect` `FILEDSN=`-only string | `SQL_SUCCESS` | — | no identifier; default session |
| `SQLDriverConnect` already open | `SQL_ERROR` | `08002` | applies to every connect |
| `SQLDriverConnect` empty string | `SQL_ERROR` | `08001` | resolves to default key; config-failed default env reports stored failure first (phase-6 unchanged) |
| Unregistered second identifier (description or path) | `SQL_SUCCESS` | — | `flex-odbc` fallback; default session; no new wire frame |
| Non-default key setup-only (no connection values) | `SQL_ERROR` | `IM002` | on DBC; no session cached |
| Non-default key unusable (connection values present but invalid) | `SQL_ERROR` | `IM001` | on DBC; no session cached |
| Non-default key transport/handshake failure | `SQL_ERROR` | `08001` or `HY000` | on DBC; no session cached |
| Non-default key launch failure | `SQL_ERROR` | `08001` | on DBC; no session cached |
| Missing default key + registered second key | `SQL_SUCCESS` (second key) | — | ENV host-only; second-key connect succeeds; default-key connect reports stored `IM002` |
| Unusable default key + registered second key | `SQL_SUCCESS` (second key) | — | ENV host-only; second-key connect succeeds; default-key connect reports stored `IM001` |
| Config-failed default env + empty input | `SQL_ERROR` | stored `IM002`/`IM001` | phase-6 unchanged; stored failure before `08002`/empty-input checks |
| Config-failed default env + valid second key | `SQL_SUCCESS` | — | connect succeeds; stored default failure skipped |
| Two connections under one env, one per key | `SQL_SUCCESS` | — | each sees its own `SqlGetInfo` override and `SqlDialect` normalization; `SQL_DRIVER_NAME` `"flex_odbc.dll"` on both unless overridden |
| Two mock sidecars with different capabilities | `SQL_SUCCESS` | — | `SQLGetFunctions`, `SQLGetInfo(SQL_SCROLL_OPTIONS)`, and `SQLNativeSql` differ per connection |
| Pre-connect `SQLSetConnectAttr` forwarded set, then connect to second key | `SQL_SUCCESS` | — | replay in order after `alloc_connect` before `connect`; pre-connect `SQLGetConnectAttr` reads back from default session |
| Pre-connect forwarded set on host-only default session | `SQL_ERROR` | existing transport SQLSTATE (`IpcError::Closed`) | not recorded; not replayed |
| Replay rejection | `SQL_ERROR` | reply's SQLSTATE | connect fails; DBC bound to resolved session (unconnected); deviation from reference (`IM006`/`SQL_SUCCESS_WITH_INFO`) |
| Failed `alloc_connect` on non-default session | `SQL_ERROR` | mapped SQLSTATE | DBC stays bound to previous session (rollback) |
| Connect failure after binding | `SQL_ERROR` | mapped SQLSTATE | DBC bound to resolved session (unconnected) |
| Reconnect to default key after non-default | `SQL_SUCCESS` | — | `alloc_connect` on default session; `free_connect` on non-default; binds; replays |
| `SQLSetConnectAttr` after connect | `SQL_SUCCESS` | — | bound session; not recorded |
| `SQLGetInfo` before connect | `SQL_SUCCESS` | — | default session's overrides/advertisement; host-owned values available; DM pre-connect probe sees default session only |
| `SQLGetInfo` after disconnect | `SQL_ERROR` | `08003` | except `SQL_ODBC_VER` |
| `SQLGetInfo(SQL_DRIVER_NAME)` | `SQL_SUCCESS` | — | `"flex_odbc.dll"` on both keys; per-key override wins |
| `SQLGetInfo(SQL_DBMS_NAME/VER)` | `SQL_SUCCESS` | — | bound session's sidecar; `DbmsCache` cleared on disconnect/rebind |
| `SQLGetInfo(SQL_TXN_CAPABLE)` | `SQL_SUCCESS` | — | bound session's sidecar/override |
| `SQLGetInfo(SQL_SCROLL_OPTIONS)` | `SQL_SUCCESS` | — | bound session's capabilities |
| `SQLGetFunctions` | `SQL_SUCCESS` | — | bound session's `unimplemented_functions()` |
| `SQLNativeSql` | `SQL_SUCCESS` | — | bound session's raw mode |
| Non-default session establishment | `SQL_SUCCESS` | — | `set_env_attr` with stored ODBC version after `alloc_env` before `alloc_connect`/`connect` |
| `SQLFreeHandle(ENV)` with two open sessions | `SQL_SUCCESS` | — | `free_env` on both; channels closed; idle-closed session sends nothing; each session own handshake deadline |
| `SQLFreeHandle(ENV)` with live connections | `SQL_ERROR` | `HY010` | unchanged |
| `SQLDisconnect` on second-key DBC | `SQL_SUCCESS` | — | bound session; DBC stays bound to session and connection id; reconnect same key reuses; reconnect another key rebinds |
| `SQLFreeHandle(DBC)` on second-key DBC | `SQL_SUCCESS` | — | bound session connection released; pre-connect record cleared |
| `SQLAllocHandle(STMT)` on second-key DBC | `SQL_SUCCESS` | — | bound session |
| `SQLExecDirect` on second-key DBC | `SQL_SUCCESS` | — | bound session channel and connection id |
| Process idle stop vs channel idle close | — | — | distinct mechanisms: `SidecarIdleTimeoutMs` (ADR 0021 decision 3) vs `TransportIdleTimeoutMs` (ADR 0007 decision 5) |

## Replay plan

- `DriverApi` methods needed: none new. The ABI tests use `SQLAllocHandle`,
  `SQLSetEnvAttr`, `SQLConnect`, `SQLDriverConnect`, `SQLSetConnectAttr`,
  `SQLGetConnectAttr`, `SQLGetInfo`, `SQLGetFunctions`, `SQLNativeSql`,
  `SQLExecDirect`, `SQLDisconnect`, and `SQLFreeHandle` as they exist.
- Replay test location and scenario filter: **no `function_baselines.json`
  scenario is added**, so no `PENDING_REPLAY` entry, no golden-list change, and
  no `REQUIRED_SCENARIOS` change. The new coverage lives in `sdk/` unit tests
  and `sdk/abi-tests/tests/multi_driver_key.rs`.
- Scenario outcomes: not applicable (zero scenarios); there is no flex/portable
  scenario to replay green or mark pending. State this in the PR body so a
  reviewer does not look for a baseline diff.
- Assertions: exact SQLSTATE and return code; exact `SQL_DRIVER_NAME`
  `"flex_odbc.dll"`; exact per-key override and `SqlDialect` normalization;
  exact frame order (`set_env_attr` with stored ODBC version after `alloc_env`
  before `alloc_connect`; `alloc_connect`, replay, `connect`; `free_connect` on
  the released connection object; `free_env` on every open session); canonical
  driver key casing; rollback and rebind state. No server message text is
  matched.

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
  request is sent on the default session. The amended order: resolve the
  connection's driver key first; if the resolved key is the default key, report
  the stored default config failure before the already-open `08002` and
  empty-input checks, exactly as the phase-6 rule requires (an empty connection
  string and an empty `SQLConnect` `ServerName` resolve to the default key, so
  a config-failed default environment reports the stored failure for them —
  unchanged); if the resolved key is non-default, skip the stored default
  failure and proceed. The already-open `08002` check applies to every connect.
  `SQLConnect`/`SQLConnectW`'s `report_config_failure` and `plan_connect`'s
  `connect_precheck_error` move after driver-key resolution (or take the
  resolved key), so a host-only default environment with a valid second key can
  connect via `SQLDriverConnect` and the Test button. The observable behavior
  for a DBC whose connection resolves to the default key is unchanged. The
  phase-6 spec should be amended in the implementation task (or by the
  architect) to record this order.
- **DSN vs `DRIVER` keyword order.** The reference's Driver Guidelines say
  that if the connection string contains `DRIVER`, the driver cannot retrieve
  information about the data source from the system information, and if it
  contains `DSN` or neither, the driver can; the reference's "whichever keyword
  appears first" reading is resolved in phase-6 §G
  (`docs/test-specs/phase-6/connect-dsn-resolution.md:586-597`) as
  presence-based: an explicit `DRIVER=`, even blank, suppresses the DSN lookup
  regardless of keyword order. The frozen design follows phase-6 §G.
- **DM `DRIVER=` description vs DLL path.** The reference describes the
  `DRIVER` keyword as "Description of the driver as returned by the SQLDrivers
  function" (the ODBCINST.INI subkey name). The host's `resolve_driver_key`
  also accepts a path-like identifier (contains `\` or `/`, or ends `.dll`) and
  matches a subkey's `Driver` value case-insensitively. This is the existing
  `BUILD.md` rule (lines 427-434) and is kept; a description that is a direct
  subkey name resolves directly. The reference's Driver Manager loads the
  driver by the `DRIVER` keyword's registry entry, and the host's path matching
  is a compatibility extension for callers that pass the DLL path.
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
- **`SQLSetConnectAttr` persistence vs replay (documented deviation).** The
  reference says attributes successfully set before connect persist even if
  `SQLSetConnectAttr` fails in the driver when the application connects, and a
  driver-specific attribute persists even if the application connects to a
  different driver; the DM returns `SQL_SUCCESS_WITH_INFO`/`IM006` for the
  connection function. The frozen design records only successful forwarded sets
  and replays them on a rebind; a replay rejection on the resolved session
  fails the connect with the reply's SQLSTATE. This is the host's chosen
  behavior for the multi-session model; it does not change the default-key
  path.
- **Immediate pre-connect forwarding vs DM deferral.** The reference's DM
  defers the driver's `SQLSetConnectAttr` to connect. The host forwards
  pre-connect `SQLSetConnectAttr` immediately to the default session; this is
  the existing direct-FFI host behavior, preserved for the immediate verdict
  and pre-connect `SQLGetConnectAttr` read-back.
- **Unregistered identifier fallback vs DM `IM003`.** The reference DM returns
  `IM003` for an unregistered `DRIVER` keyword. The host's `flex-odbc` fallback
  for an unregistered identifier (description or path) is a direct-FFI host
  compatibility choice (existing `resolve_driver_key` rule and `BUILD.md`),
  not the reference DM's `IM003`.
- **Default data source fallback vs DM.** The Default data source fallback is
  DM-owned (ADR 0005 §6). The host's `flex-odbc` fallback for a missing or
  unregistered DSN is a direct-FFI deviation. `DSN=DEFAULT` is an ordinary DSN
  name (`Default` section) with no driver-side Default fallback.
- **FILEDSN resolution is DM-owned.** ADR 0014 makes file DSN resolution
  DM-owned; the host does not resolve file DSNs, so a `FILEDSN=`-only string
  yields no identifier and falls back to `flex-odbc` (direct-FFI deviation).
- **Host-chosen SQLSTATE mappings.** `IM001`/`IM002` are the phase-6 frozen
  host mappings (present-but-unusable vs absent config); `08001`/`HY000` are
  the ADR 0001 §4 / ADR 0007 transport/handshake mappings. They are host-chosen
  mappings, not the reference's definitions of `IM001`/`IM002` (which are DM
  SQLSTATEs).
- **`SQLAllocHandle` DM call timing (host model deviation).** The reference
  says the Driver Manager calls the driver's `SQLAllocHandle(ENV)` and
  `SQLAllocHandle(DBC)` at the first connect, not at the application's
  `SQLAllocHandle`. The host allocates the default session at
  `SQLAllocHandle(ENV)` and binds the DBC to the default session at
  `SQLAllocHandle(DBC)`; a non-default session is established at connect. This
  is the existing host model (ADR 0001) and is unchanged for the default key.
- **`SQLGetInfo` connection-scoped rule and DM pre-connect probe.** The
  reference says all calls to `SQLGetInfo` require an open connection except
  `SQL_ODBC_VER`. The host answers host-owned values on an
  allocated-but-never-connected DBC for the Windows DM's pre-connect
  classification probe, and `08003` after a later disconnect except
  `SQL_ODBC_VER` (existing phase-4 spec). The frozen design keeps this; before
  connect the default session's overrides/advertisement are used. The DM's
  pre-connect probe sees the default session's overrides/advertisement; a
  non-default key's `SqlGetInfo.SQL_DRIVER_ODBC_VER` override is not visible to
  the DM's pre-connect classification (the DM classifies the driver DLL, which
  is the same `flex_odbc.dll` for every key).
- **No capture conflict.** There is no SQL Server capture for any part, so no
  capture can contradict the reference and no `PENDING_REPLAY` entry exists.
- **Fixture extension required.** The ABI tests need a second driver key under
  the test ODBCINST root. `DriverConfigFixture` in
  `crates/flex-odbc-test-support/src/driver_config.rs` currently creates only
  the `flex-odbc` key. The fixture is extended with a second-key helper;
  `sdk/abi-tests` has no `windows-sys` dependency, so writing the second key
  directly in `sdk/abi-tests/tests/common/mod.rs` is not implementable. The
  follow-up task's `touches` list widens to include
  `crates/flex-odbc-test-support/src/driver_config.rs`.

## Acceptance criteria

- Part 1: one shared resolution function in `sdk/src/config.rs`; explicit
  `DRIVER=` wins over DSN `Driver=`; blank `DRIVER=` suppresses the DSN lookup
  and resolves to `flex-odbc`; the phase-6 §G presence-based rule applies
  regardless of keyword order; repeated keywords use the first occurrence;
  path-like identifiers match a subkey's `Driver` value case-insensitively;
  unregistered identifiers fall back to `flex-odbc`; the driver key is the
  canonical registry subkey name; a load-by-resolved-location function reads
  the subkey without re-resolving; snapshot timing is default at
  `SQLAllocHandle(ENV)` and non-default at first session establishment; DSN
  registry read error, `ServerName="DEFAULT"`, and `FILEDSN=`-only yield no
  identifier.
- Part 2: the environment keeps one session per driver key; the default
  `flex-odbc` session is established at `SQLAllocHandle(ENV)`; a default-key
  launch failure fails allocation, while a default-key discovery/config-defect/
  transport/handshake failure leaves the env host-only and does not block a
  non-default key; a non-default session is established at connect and reused;
  after `alloc_env` and before `alloc_connect`/`connect` it sends `set_env_attr`
  with the stored ODBC version; a failed establishment is not cached;
  `SQLFreeHandle(ENV)` sends `free_env` on every open session and closes every
  channel, each session with its own handshake deadline; live connections
  remain `HY010`; per-session serialization; per-session request-id counter;
  `connection_connected`/`connection_disconnected` route to the bound session;
  launcher keys are per driver key and released once per session on free/drop;
  process idle stop and per-channel idle close are distinct.
- Part 3: `SQLAllocHandle(DBC)` binds to the default session; a non-default
  connect sends `alloc_connect` on the resolved session, binds the DBC, clears
  `DbmsCache`, and releases the old connection with best-effort `free_connect`
  (only when the old session is open and the old id is non-zero); a failed
  `alloc_connect` rolls back to the previous binding; a replay rejection or
  `connect` failure leaves the DBC bound to the resolved session (unconnected);
  a later connect to the default key rebinds and replays; `SQLDisconnect`
  retains the binding and reconnect to the same key reuses it; pre-connect
  forwarded sets are recorded only while not connected, cleared on
  `SQLFreeHandle(DBC)`, and replayed in order after `alloc_connect` before
  `connect`; a replay rejection fails with the reply's SQLSTATE (documented
  deviation); a pre-connect forwarded set on a host-only default session fails
  with the existing `request_attribute` mapping and is not recorded or
  replayed.
- Part 4: the bound session's plan, `SqlGetInfo` overrides, hello
  advertisement, and `SqlDialect` apply to the connection; every capability
  read resolves through the bound session; the connection-string `SqlDialect`
  override still wins; `SQL_DRIVER_NAME` stays `"flex_odbc.dll"` unless
  overridden; `DbmsCache` is cleared on disconnect and rebind; the DM
  pre-connect probe sees the default session only.
- Part 5: existing DSNs/connection strings naming `flex-odbc`, no driver, or an
  unregistered driver behave as today; an unregistered second identifier falls
  back to `flex-odbc`; a setup-only second key reports `IM002`; an unusable
  second key reports `IM001`; a missing/unusable default key does not block a
  registered second key; the stored default failure applies only to the
  default key and precedes `08002`/empty-input checks for it; a config-failed
  default env with a valid second key connects; `IM002`/`IM001`/`08001`/`HY000`
  are reported on the connecting DBC for a non-default key; no wire protocol
  change.
- Part 6: `ConfigDSN`/`ConfigDSNW` use `lpszDriver`; the connect prompt uses
  `select_driver_identifier`; the Test button includes `DRIVER=<request.driver>`;
  the enumeration probe binds to `request.driver`; `report_config_failure` and
  `connect_precheck_error` run after driver-key resolution.
- Part 7: the unit and ABI tests above pass (including the two-sidecar
  capability test, the per-key hello advertisement test with a second mock
  sidecar, and the `set_env_attr` wire test); `DriverConfigFixture` is extended
  with a second-key helper; `docs/developer/grpc-deployment.md` and `BUILD.md`
  are updated; no `test-data/expected/*`, `tools/sqlserver-baseline/`, or
  `REQUIRED_SCENARIOS` change; gate green; one PR.
