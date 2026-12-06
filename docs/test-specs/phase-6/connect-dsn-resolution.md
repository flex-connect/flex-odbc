# Connect-time DSN resolution and OutConnectionString (Phase 6, ADR 0005 phase 3a)

Task: `6-setup-dsn-resolution`. Branch: `feat/setup-dsn-resolution`.

Scope: `driver_connect` and `connect` resolve `DSN=` from ODBC.INI and complete
`OutConnectionString`. This is phase 3a only. Phase 3b
(`6-setup-prompt-modes`) owns the `DriverCompletion` matrix, the prompting
dialog, null-`HWND` `IM008`, `SQL_NO_DATA` on cancel, and `NOPROMPT`
missing-required `08001`. No `sdk/`, `proto/`, mock, sample, or script change is
part of the fixture commit.

Normative sources, in order: the Microsoft ODBC reference (digest below) and
ADR 0005 (`docs/adr/0005-dsn-setup-dialog.md` §6, with §7 and §9 for the
`UID`/`PWD` and driver-identifier rules). Where this spec freezes a host detail
the ADR leaves open, this spec is the fixture.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17

## Reference digest

Verbatim from the two pages above. Do not paraphrase.

### SQLDriverConnect

#### Arguments

*ConnectionHandle* [Input] Connection handle.

*WindowHandle* [Input] Window handle. The application can pass the handle of the parent window, if applicable, or a null pointer if either the window handle is not applicable or **SQLDriverConnect** will not present any dialog boxes.

*InConnectionString* [Input] A full connection string (see the syntax in "Comments"), a partial connection string, or an empty string.

*StringLength1* [Input] Length of \**InConnectionString*, in characters if the string is Unicode, or bytes if string is ANSI or DBCS.

*OutConnectionString* [Output] Pointer to a buffer for the completed connection string. Upon successful connection to the target data source, this buffer contains the completed connection string. Applications should allocate at least 1,024 characters for this buffer.

If *OutConnectionString* is NULL, *StringLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutConnectionString*.

*BufferLength* [Input] Length of the \**OutConnectionString* buffer, in characters.

*StringLength2Ptr* [Output] Pointer to a buffer in which to return the total number of characters (excluding the null-termination character) available to return in \**OutConnectionString*. If the number of characters available to return is greater than or equal to *BufferLength*, the completed connection string in \**OutConnectionString* is truncated to *BufferLength* minus the length of a null-termination character.

*DriverCompletion* [Input] Flag that indicates whether the Driver Manager or driver must prompt for more connection information:

SQL\_DRIVER\_PROMPT, SQL\_DRIVER\_COMPLETE, SQL\_DRIVER\_COMPLETE\_REQUIRED, or SQL\_DRIVER\_NOPROMPT.

(For additional information, see "Comments.")

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

#### SQLSTATE

When **SQLDriverConnect** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with an *fHandleType* of SQL\_HANDLE\_DBC and an *hHandle* of *ConnectionHandle*. The following table lists the SQLSTATE values commonly returned by **SQLDriverConnect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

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

#### Applicable comments

A connection string has the following syntax:

*connection-string* ::= *empty-string*[;] | *attribute*[;] | *attribute*; *connection-string*

*empty-string* ::=*attribute* ::= *attribute-keyword*=*attribute-value* | DRIVER=[{]*attribute-value*[}]

*attribute-keyword* ::= DSN | UID | PWD | *driver-defined-attribute-keyword*

*attribute-value* ::= *character-string*

*driver-defined-attribute-keyword* ::= *identifier*

where *character-string* has zero or more characters; *identifier* has one or more characters; *attribute-keyword* is not case-sensitive; *attribute-value* may be case-sensitive; and the value of the **DSN** keyword does not consist solely of blanks.

Because of connection string and initialization file grammar, keywords and attribute values that contain the characters **[]{}(),;?\*=!@** not enclosed with braces should be avoided. The value of the **DSN** keyword cannot consist only of blanks and should not contain leading blanks. Because of the grammar of the system information, keywords and data source names cannot contain the backslash (\) character.

Applications do not have to add braces around the attribute value after the **DRIVER** keyword unless the attribute contains a semicolon (;), in which case the braces are required. If the attribute value that the driver receives includes braces, the driver should not remove them but they should be part of the returned connection string.

A DSN or connection string value enclosed with braces ({}) containing any of the characters **[]{}(),;?\*=!@** is passed intact to the driver. However, when using these characters in a keyword, the Driver Manager returns an error when working with file DSNs but passes the connection string to the driver for regular connection strings. Avoid using embedded braces in a keyword value.

The connection string may include any number of driver-defined keywords. Because the **DRIVER** keyword does not use information from the system information, the driver must define enough keywords so that a driver can connect to a data source using only the information in the connection string. (For more information, see "Driver Guidelines," later in this section.) The driver defines which keywords are required to connect to the data source.

The following table describes the attribute values of the **DSN**, **FILEDSN**, **DRIVER**, **UID**, **PWD**, and **SAVEFILE** keywords.

| Keyword | Attribute value description |
| --- | --- |
| **DSN** | Name of a data source as returned by **SQLDataSources** or the data sources dialog box of **SQLDriverConnect**. |
| **FILEDSN** | Name of a .dsn file from which a connection string will be built for the data source. These data sources are called file data sources. |
| **DRIVER** | Description of the driver as returned by the **SQLDrivers** function. For example, Rdb or SQL Server. |
| **UID** | A user ID. |
| **PWD** | The password corresponding to the user ID, or an empty string if there is no password for the user ID (PWD=;). |
| **SAVEFILE** | The file name of a .dsn file in which the attribute values of keywords used in making the present, successful connection should be saved. |

For information about how an application chooses a data source or driver, see [Choosing a Data Source or Driver](../develop-app/choosing-a-data-source-or-driver).

If any keywords are repeated in the connection string, the driver uses the value associated with the first occurrence of the keyword. If the **DSN** and **DRIVER** keywords are included in the same connection string, the Driver Manager and the driver use whichever keyword appears first.

The **FILEDSN** and **DSN** keywords are mutually exclusive: whichever keyword appears first is used, and the one that appears second is ignored. The **FILEDSN** and **DRIVER** keywords, on the other hand, are not mutually exclusive. If any keyword appears in a connection string with **FILEDSN**, then the attribute value of the keyword in the connection string is used rather than the attribute value of the same keyword in the .dsn file.

The **SAVEFILE** keyword must be used in conjunction with the **DRIVER** keyword, the **FILEDSN** keyword, or both, or the function returns SQL\_SUCCESS\_WITH\_INFO with SQLSTATE 01S09 (Invalid keyword). The **SAVEFILE** keyword must appear before the **DRIVER** keyword in the connection string, or the results will be undefined.

#### Driver Manager Guidelines

The Driver Manager constructs a connection string to pass to the driver in the *InConnectionString* argument of the driver's **SQLDriverConnect** function. The Driver Manager does not modify the *InConnectionString* argument passed to it by the application.

The action of the Driver Manager is based on the value of the *DriverCompletion* argument:

- SQL\_DRIVER\_PROMPT: If the connection string does not contain either the **DRIVER**, **DSN**, or **FILEDSN** keyword, the Driver Manager displays the Data Sources dialog box. It constructs a connection string from the data source name returned by the dialog box and any other keywords passed to it by the application. If the data source name returned by the dialog box is empty, the Driver Manager specifies the keyword-value pair DSN=Default. (This dialog box will not display a data source with the name "Default".)
- SQL\_DRIVER\_COMPLETE or SQL\_DRIVER\_COMPLETE\_REQUIRED: If the connection string specified by the application includes the **DSN** keyword, the Driver Manager copies the connection string specified by the application. Otherwise, it takes the same actions as it does when *DriverCompletion* is SQL\_DRIVER\_PROMPT.
- SQL\_DRIVER\_NOPROMPT: The Driver Manager copies the connection string specified by the application.

If the connection string specified by the application contains the **DRIVER** keyword, the Driver Manager copies the connection string specified by the application.

Using the connection string it has constructed, the Driver Manager determines which driver to use, connects to that driver, and passes the connection string it has constructed to the driver; for more information about the interaction of the Driver Manager and the driver, see the "Comments" section in [SQLConnect Function](sqlconnect-function). If the connection string does not contain the **DRIVER** keyword, the Driver Manager determines which driver to use as follows:

1. If the connection string contains the **DSN** keyword, the Driver Manager retrieves the driver associated with the data source from the system information.
2. If the connection string does not contain the **DSN** keyword or the data source is not found, the Driver Manager retrieves the driver associated with the Default data source from the system information. (For more information, see [Default Subkey](../install/default-subkey).) The Driver Manager changes the value of the **DSN** keyword in the connection string to "DEFAULT".
3. If the **DSN** keyword in the connection string is set to "DEFAULT", the Driver Manager retrieves the driver associated with the Default data source from the system information.
4. If the data source is not found and the Default data source is not found, the Driver Manager returns SQL\_ERROR with SQLSTATE IM002 (Data source not found and no default driver specified).

#### Driver Guidelines

The driver checks whether the connection string passed to it by the Driver Manager contains the **DSN** or **DRIVER** keyword. If the connection string contains the **DRIVER** keyword, the driver cannot retrieve information about the data source from the system information. If the connection string contains the **DSN** keyword or does not contain either the **DSN** or the **DRIVER** keyword, the driver can retrieve information about the data source from the system information as follows:

1. If the connection string contains the **DSN** keyword, the driver retrieves the information for the specified data source.
2. If the connection string does not contain the **DSN** keyword, the specified data source is not found, or the **DSN** keyword is set to "DEFAULT", the driver retrieves the information for the Default data source.

The driver uses any information it retrieves from the system information to augment the information passed to it in the connection string. If the information in the system information duplicates information in the connection string, the driver uses the information in the connection string.

Based on the value of *DriverCompletion*, the driver prompts the user for connection information, such as the user ID and password, and connects to the data source:

- SQL\_DRIVER\_PROMPT: The driver displays a dialog box, using the values from the connection string and system information (if any) as initial values. When the user exits the dialog box, the driver connects to the data source. It also constructs a connection string from the value of the **DSN** or **DRIVER** keyword in \**InConnectionString* and the information returned from the dialog box. It places this connection string in the \**OutConnectionString* buffer.
- SQL\_DRIVER\_COMPLETE or SQL\_DRIVER\_COMPLETE\_REQUIRED: If the connection string contains enough information, and that information is correct, the driver connects to the data source and copies \**InConnectionString* to \**OutConnectionString*. If any information is missing or incorrect, the driver takes the same actions as it does when *DriverCompletion* is SQL\_DRIVER\_PROMPT, except that if *DriverCompletion* is SQL\_DRIVER\_COMPLETE\_REQUIRED, the driver disables the controls for any information not required to connect to the data source.
- SQL\_DRIVER\_NOPROMPT: If the connection string contains enough information, the driver connects to the data source and copies \**InConnectionString* to \**OutConnectionString*. Otherwise, the driver returns SQL\_ERROR for **SQLDriverConnect**.

On successful connection to the data source, the driver also sets \**StringLength2Ptr* to the length of the output connection string that is available to return in \**OutConnectionString*.

If the user cancels a dialog box presented by the Driver Manager or the driver, **SQLDriverConnect** returns SQL\_NO\_DATA.

For information about how the Driver Manager and the driver interact during the connection process, see [SQLConnect Function](sqlconnect-function).

### SQLConnect

#### Arguments

*ConnectionHandle* [Input] Connection handle.

*ServerName* [Input] Data source name. The data might be located on the same computer as the program, or on another computer somewhere on a network. For information about how an application chooses a data source, see [Choosing a Data Source or Driver](../develop-app/choosing-a-data-source-or-driver).

*NameLength1* [Input] Length of \**ServerName* in characters.

*UserName* [Input] User identifier.

*NameLength2* [Input] Length of \**UserName* in characters.

*Authentication* [Input] Authentication string (typically the password).

*NameLength3* [Input] Length of \**Authentication* in characters.

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

#### SQLSTATE

When **SQLConnect** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The following table lists the SQLSTATE values typically returned by **SQLConnect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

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

#### Driver Manager Guidelines

The contents of \**ServerName* affect how the Driver Manager and a driver work together to establish a connection to a data source.

- If \**ServerName* contains a valid data source name, the Driver Manager locates the corresponding data source specification in the system information and connects to the associated driver. The Driver Manager passes each **SQLConnect** argument to the driver.
- If the data source name cannot be found or *ServerName* is a null pointer, the Driver Manager locates the default data source specification and connects to the associated driver. The Driver Manager passes to the driver the *UserName* and *Authentication* arguments unmodified, and "DEFAULT" for the *ServerName* argument.
- If the *ServerName* argument is "DEFAULT", the Driver Manager locates the default data source specification and connects to the associated driver. The Driver Manager passes each **SQLConnect** argument to the driver.
- If the data source name cannot be found or *ServerName* is a null pointer, and the default data source specification does not exist, the Driver Manager returns SQL\_ERROR with SQLSTATE IM002 (Data source name not found and no default driver specified).

After it is connected to by the Driver Manager, a driver can locate its corresponding data source specification in the system information and use driver-specific information from the specification to complete its set of required connection information.

## Host-conformance expectations

These are the frozen expectations for `driver_connect` and `connect` in this
phase. The captures below cannot observe them directly (the baseline runs
through `odbc32.dll` and the SQL Server driver), so the coder pins them with
host unit tests in the same change. They follow ADR 0005 §6 (and §7/§9 where
noted) and the reference digest.

### A. DSN lookup and merge

1. Resolve `DSN=` in `driver_connect` and in `connect`'s `ServerName`. Read the
   user DSN (`HKCU\SOFTWARE\ODBC\ODBC.INI\<DSN>`), then the system DSN
   (`HKLM\...`), matching `SQLGetConfigMode`'s `BOTH` order; reuse
   `setup::registry::OdbcIni::read_dsn`. The scan stops at the first scope that
   has the section.
2. Merge the application keywords with the DSN entry:
   - An explicit application value wins over the DSN value (reference, "Driver
     Guidelines": "If the information in the system information duplicates
     information in the connection string, the driver uses the information in
     the connection string"). `UID`/`PWD` supplied as `SQLConnect` arguments are
     explicit values.
   - The first occurrence of a repeated keyword wins (reference, "If any
     keywords are repeated in the connection string, the driver uses the value
     associated with the first occurrence of the keyword").
   - `DRIVER` comes from the DSN entry's `Driver` value when the application
     supplies no `DRIVER`; an explicit `DRIVER`/`Driver=` wins over the DSN's
     value (ADR 0005 §9). The DSN entry's `Driver` value is not forwarded as
     `Driver=` under its registry spelling; it is the `DRIVER` keyword.
   - `DSN=` is retained from the application string.
3. Forward the merged keyword set to the sidecar as the `connect` request's
   connection string. The sidecar receives the merged set, not the raw input.
4. A DSN absent from both scopes is forwarded unchanged, byte for byte. The
   driver does not synthesize `IM002`; the Driver Manager owns that lookup
   (ADR 0005 §6; capture `driver_connect_dsn_not_found_noprompt`,
   `sqlconnect_dsn_not_found`).
5. The sidecar's `connect` rejection maps through the existing operation-reply
   path. Flex does not re-resolve or re-prompt (ADR 0005 §7; the prompting
   matrix is phase 3b).

### B. OutConnectionString

1. When a DSN was resolved, `OutConnectionString` is the merged/completed
   string in canonical `key=value;` form. When no DSN was resolved (for example
   a `NOPROMPT` connect whose input has no `DSN=`), it is the raw echo of the
   input, preserving today's captured behavior, including
   `connect_truncated_output`. The replay runner substitutes `DSN=replay;` for
   every captured `"default"`/`"given"` input, so `connect_truncated_output`
   does not pin the no-DSN raw bytes; the coder pins the no-DSN raw echo with a
   host unit test that passes the original string.
2. Canonical form (frozen for host unit tests):
   - `DSN=<name>;` first when `DSN` is present in the merged set.
   - `DRIVER=<value>;` next when the merged set has a driver (brace-quoted per
     the rule below); the remaining keywords follow in merge order: explicit
     application keywords in their input order, then DSN-entry keywords not
     already present, in the registry enumeration order.
   - Each pair is `key=value` terminated by `;`, including the last.
   - Keywords are emitted as found except the reserved `DSN`, `DRIVER`, `UID`,
     and `PWD`, which are upper-cased. Values are case-sensitive and preserved.
   - Brace-quote a value when it has a leading or trailing blank or contains
     any of `[]{}(),;?*=!@`; double a literal `}` inside the braces. This is
     the reference's grammar caution, not a new rule.
3. Truncation uses the existing buffer rules: `StringLength2Ptr` is the
   untruncated character count, the buffer keeps `BufferLength - 1` characters
   plus a NUL, and the call returns `SQL_SUCCESS_WITH_INFO`/`01004`. Existing
   `driver_connect` buffer handling and the ANSI/wide parity rules are
   unchanged; this phase only changes the string that is copied.
4. A null `OutConnectionString` still returns the untruncated length and writes
   no text (reference, Arguments).

### C. `connect` (SQLConnect)

1. `ServerName` is the DSN. Resolve it with the same algorithm. `UserName` and
   `Authentication` become explicit `UID`/`PWD` keywords, so they win over a
   DSN value; a null pointer or zero length supplies none.
2. The merged set is forwarded to the sidecar. `SQLConnect` has no output
   connection string.
3. An absent DSN is forwarded unchanged; the Driver Manager owns `IM002`
   (capture `sqlconnect_dsn_not_found`). An empty `ServerName` stays today's
   `IM002` capture (`sqlconnect_empty_dsn`).
4. The reference's resolution rule (a driver may locate its data source
   specification and complete its required information) does not add a Default
   fallback: `DEFAULT` handling is the Driver Manager's, and the driver-side
   fallback is not part of ADR 0005 §6. State it as unchanged from today.

### D. Schema and secrets

1. DSN resolution must not require a configured setup schema. The shipped
   `config/driver.properties` has no `setup.schema`; connections and the
   samples keep working. Phase 3a does not read the schema and applies no
   schema defaults. Schema defaults belong to the prompting prefill (phase 3b).
   Architect decision: phase 3a resolves with the `setup::dsn` parser/merge and
   `setup::registry::OdbcIni` primitives only; it does not construct a
   `SetupEngine`. The engine's `prefill`/`complete` (schema defaults, required
   values) are phase 3b, so a DSN connect never fails for want of a schema.
2. `UID`/`PWD` appear in the merged or completed string only when supplied or
   entered (ADR 0005 §7); they are never synthesized and never persisted by
   this driver. A value already stored in the DSN entry was entered when the
   DSN was created, so it merges and is forwarded like any other stored value;
   phase 3a adds no new persistence. Resolution never writes the registry.

### E. Registry errors and a missing `Driver` (architect-confirmed)

A registry read error is not a new driver error: an unreadable DSN section is
treated as absent and the input is forwarded unchanged, so a broken hive cannot
turn a working connect into a new SQLSTATE. Likewise, a section without a
usable `Driver` value is treated as resolved for its other values but supplies
no `DRIVER`. These are host choices the reference does not decide; the coder
must not change them without the architect.

### F. Empty or blank `DSN` (architect-confirmed)

A `DSN` keyword whose value is empty or blank is treated as absent: the input
is forwarded unchanged, as with an unregistered DSN. `SQLConnect`'s empty
`ServerName` keeps its existing `IM002` before resolution. The Driver Manager
owns the reference's invalid-DSN diagnostics for direct callers.

## Scenarios

- `driver_connect_dsn_not_found_noprompt` - `NOPROMPT` names an unregistered DSN; the Driver Manager returns `IM002`.
- `sqlconnect_dsn_not_found` - `connect` names an unregistered DSN; the Driver Manager returns `IM002`.
- `driver_connect_registered_dsn_truncated_output` - a registered DSN resolves and the completed string is truncated with `01004`.
- `driver_connect_registered_dsn_noprompt` - a registered DSN resolves and connects; SQL Server's informational records are reference-only.
- `driver_connect_registered_dsn_explicit_server_wins` - an explicit `Server=` overrides the DSN's unreachable `Server` and connects.
- `sqlconnect_registered_dsn` - `connect` resolves a registered DSN and connects.

Each DSN scenario creates its temporary user DSN inside the scenario and
removes it in a `finally`; no credentials are written to the registry (the
`Uid`/`Pwd` values travel only in the connection string, which the capture
never records) and no DSN survives the run.

## Expected outcomes

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `driver_connect_dsn_not_found_noprompt` `SQLDriverConnect` | `SQL_ERROR` | `IM002` | `return`, `sql_state` |
| `sqlconnect_dsn_not_found` `SQLConnect` | `SQL_ERROR` | `IM002` | `return`, `sql_state` |
| `driver_connect_registered_dsn_truncated_output` `SQLDriverConnect` | `SQL_SUCCESS_WITH_INFO` | `01004` | `return`, `sql_state` |
| `driver_connect_registered_dsn_noprompt` `SQLDriverConnect` | `SQL_SUCCESS_WITH_INFO` | `01000` | `return`, `sql_state` |
| `driver_connect_registered_dsn_explicit_server_wins` `SQLDriverConnect` | `SQL_SUCCESS_WITH_INFO` | `01000` | `return`, `sql_state` |
| `sqlconnect_registered_dsn` `SQLConnect` | `SQL_SUCCESS_WITH_INFO` | `01000` | `return`, `sql_state` |

The `01000` rows assert only the first informational record; the SQL Server
message text and native errors stay unmatched.

## Replay plan

- `DriverApi` methods needed: none new. `driver_connect` and `connect` already
  exist in `test-harness/src/function_baseline_replay.rs`
  (`REPLAY_CONNECTION_STRING = b"DSN=replay;\0"`).
- Fixture for `driver_connect_registered_dsn_truncated_output`: the replay
  runner must seed `FLEX_ODBC_ODBCINI_ROOT` with a user DSN named `replay`
  (for example `<root>\user\replay` with `Driver=flex-odbc`) and remove it
  afterwards. `OdbcIni::from_env` maps both scopes under `HKCU\<root>\user` and
  `...\system`. The merged canonical string must exceed 16 bytes; `DRIVER=`
  from the DSN entry alone is at least 17 characters, so no schema is needed.
  The raw `DSN=replay;` is 11 characters (12 with the NUL), which is why this
  scenario distinguishes resolution from a raw echo.
- Replay test location and scenario filter:
  `test-harness/tests/function_baseline_replay.rs` replays every
  `replay == "flex" && portability == "portable"` scenario. Run
  `cargo test -q -p flex-odbc-test-harness --test function_baseline_replay -- --test-threads=1`.
- `PENDING_REPLAY` entries this spec adds:
  - `driver_connect_registered_dsn_truncated_output` - DSN resolution and the
    completed `OutConnectionString` are not implemented yet; the raw
    `DSN=replay` fits the 16-byte buffer, so the connect is `SQL_SUCCESS`
    instead of `SQL_SUCCESS_WITH_INFO`/`01004`. The coder removes this entry in
    the same change that makes it green.
- Per-scenario outcome:
  - `driver_connect_dsn_not_found_noprompt` - `flex`/`dm`: reference-only; the
    Driver Manager produces `IM002` before the driver sees the call. Never
    replayed.
  - `sqlconnect_dsn_not_found` - `flex`/`dm`: reference-only for the same
    reason. Never replayed.
  - `driver_connect_registered_dsn_truncated_output` - `flex`/`portable`:
    `PENDING_REPLAY` now; green after implementation plus the `replay` DSN
    fixture.
  - `driver_connect_registered_dsn_noprompt` - `capture-only`/`server`: the
    SQL Server informational records and the completed text are the server
    driver's. Never replayed.
  - `driver_connect_registered_dsn_explicit_server_wins` - `capture-only`/
    `server`: the merge precedence is observable only through the SQL Server
    driver; the host unit tests cover flex's merge. Never replayed.
  - `sqlconnect_registered_dsn` - `capture-only`/`server`: the `01000`
    informational records are server-specific and there is no
    `OutConnectionString`. Never replayed.
- Assertions: `step_matches` with the captured `return` and `sql_state`
  (`diagnostic: "last"` for the truncation scenario, `"first"` otherwise).

## Conflicts / pending

- The capture cannot establish flex's driver-side merge or its canonical
  `OutConnectionString`: the baseline runs through `odbc32.dll` and the legacy
  SQL Server driver, and the only observable text would contain credentials.
  The ADR §6 and reference expectations above are therefore host-conformance
  assertions, not captures. This is a coverage gap, not a reference/capture
  conflict.
- The reference's Driver Guidelines describe a Default-data-source fallback for
  an absent `DSN` (or `DSN=DEFAULT`). ADR 0005 §6 deliberately leaves that
  fallback to the Driver Manager by forwarding an absent DSN unchanged; the
  host does not implement the Default fallback. Architect decision, not a
  capture conflict.
- Where the reference's "first occurrence" rule and the Driver Guidelines'
  explicit-value rule meet, this spec freezes explicit values winning and the
  DSN entry filling the gaps (§A.2). An explicit `DRIVER` wins over the DSN's
  `Driver` value; this is how ADR 0005 §9's "the `DRIVER` keyword or the
  resolved DSN's `Driver=` value" ordering reads, and it supersedes a literal
  "`Driver=` comes from the DSN entry" in §6.
- Reference vs ADR, recorded in `docs/deferred.md` (2026-12-06): the Driver
  Guidelines also say "If the connection string contains the DRIVER keyword,
  the driver cannot retrieve information about the data source from the system
  information." ADR 0005 §6 asks the host to merge the DSN regardless; §A.2
  keeps that behavior (explicit `DRIVER` wins, the rest of the DSN still
  fills). Whether an explicit `DRIVER` should suppress the lookup is an open
  product decision; behavior does not change until it is settled.
- Phase 3b items (prompting, `IM008`, `SQL_NO_DATA` on cancel,
  `NOPROMPT` missing-required `08001`) remain out of scope and are not
  asserted here.
