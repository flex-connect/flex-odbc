using System.Runtime.InteropServices;

namespace SqlServerBaseline;

/// <summary>
/// ANSI ODBC entrypoints from the Windows Driver Manager. The capture tool is
/// an ODBC application, so it goes through odbc32.dll exactly as a host
/// application would; it never loads the SQL Server driver DLL directly.
/// </summary>
internal static class Odbc
{
    private const string Dll = "odbc32.dll";

    internal const short SQL_SUCCESS = 0;
    internal const short SQL_SUCCESS_WITH_INFO = 1;
    internal const short SQL_NO_DATA = 100;
    internal const short SQL_ERROR = -1;
    internal const short SQL_INVALID_HANDLE = -2;

    internal const short SQL_HANDLE_ENV = 1;
    internal const short SQL_HANDLE_DBC = 2;
    internal const short SQL_HANDLE_STMT = 3;
    internal const short SQL_HANDLE_DESC = 4;

    internal const int SQL_ATTR_ODBC_VERSION = 200;
    internal const int SQL_OV_ODBC3 = 3;
    internal const short SQL_NTS = -3;
    internal const ushort SQL_DRIVER_NOPROMPT = 0;

    internal const ushort SQL_CLOSE = 0;
    internal const ushort SQL_DROP = 1;
    internal const ushort SQL_UNBIND = 2;
    internal const ushort SQL_RESET_PARAMS = 3;

    internal const short SQL_C_CHAR = 1;
    internal const short SQL_C_WCHAR = -8;
    internal const short SQL_C_BIT = -7;
    internal const short SQL_C_STINYINT = -26;
    internal const short SQL_C_UTINYINT = -28;
    internal const short SQL_C_SSHORT = -15;
    internal const short SQL_C_USHORT = -17;
    internal const short SQL_C_SLONG = -16;
    internal const short SQL_C_ULONG = -18;
    internal const short SQL_C_SBIGINT = -25;
    internal const short SQL_C_UBIGINT = -27;
    internal const short SQL_C_FLOAT = 7;
    internal const short SQL_C_DOUBLE = 8;
    internal const short SQL_C_TYPE_DATE = 91;
    internal const short SQL_C_TYPE_TIME = 92;
    internal const short SQL_C_TYPE_TIMESTAMP = 93;

    internal const long SQL_NULL_DATA = -1;
    internal const long SQL_NO_TOTAL = -4;

    internal const short SQL_DIAG_NUMBER = 2;

    internal const ushort SQL_DRIVER_NAME = 6;
    internal const ushort SQL_DRIVER_VER = 7;
    internal const ushort SQL_DBMS_NAME = 17;
    internal const ushort SQL_DBMS_VER = 18;

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLAllocHandle(
        short handleType,
        IntPtr inputHandle,
        IntPtr outputHandle);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLFreeHandle(short handleType, IntPtr handle);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLSetEnvAttr(
        IntPtr environmentHandle,
        int attribute,
        IntPtr value,
        int stringLength);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLDriverConnect(
        IntPtr connectionHandle,
        IntPtr windowHandle,
        byte[] inConnectionString,
        short stringLength1,
        IntPtr outConnectionString,
        short bufferLength,
        out short stringLength2,
        ushort driverCompletion);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLConnect(
        IntPtr connectionHandle,
        byte[] serverName,
        short nameLength1,
        byte[] userName,
        short nameLength2,
        byte[] authentication,
        short nameLength3);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLDisconnect(IntPtr connectionHandle);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLPrepare(
        IntPtr statementHandle,
        byte[] statementText,
        int textLength);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLExecDirect(
        IntPtr statementHandle,
        byte[] statementText,
        int textLength);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLExecute(IntPtr statementHandle);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLFreeStmt(IntPtr statementHandle, ushort option);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLNumResultCols(
        IntPtr statementHandle,
        out short columnCount);

    /// <summary>Pass a null ColumnCountPtr (undefined by the reference) to capture what the Driver Manager does.</summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi, EntryPoint = "SQLNumResultCols")]
    internal static extern short SQLNumResultCols(
        IntPtr statementHandle,
        IntPtr columnCountPtr);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLDescribeCol(
        IntPtr statementHandle,
        ushort columnNumber,
        byte[] columnName,
        short bufferLength,
        out short nameLength,
        out short dataType,
        out nuint columnSize,
        out short decimalDigits,
        out short nullable);

    /// <summary>
    /// Pass a null ColumnName buffer. The reference defines this: no name is
    /// returned, but NameLengthPtr still receives the length.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi, EntryPoint = "SQLDescribeCol")]
    internal static extern short SQLDescribeColNullName(
        IntPtr statementHandle,
        ushort columnNumber,
        IntPtr columnName,
        short bufferLength,
        out short nameLength,
        out short dataType,
        out nuint columnSize,
        out short decimalDigits,
        out short nullable);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLRowCount(IntPtr statementHandle, out nint rowCount);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLFetch(IntPtr statementHandle);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetData(
        IntPtr statementHandle,
        ushort columnNumber,
        short targetType,
        IntPtr targetValue,
        nint bufferLength,
        out nint strLenOrInd);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLCloseCursor(IntPtr statementHandle);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetDiagRec(
        short handleType,
        IntPtr handle,
        short recNumber,
        byte[] sqlState,
        out int nativeError,
        byte[] messageText,
        short bufferLength,
        out short textLength);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetDiagField(
        short handleType,
        IntPtr handle,
        short recNumber,
        short diagIdentifier,
        IntPtr diagInfo,
        short bufferLength,
        out short stringLength);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetInfo(
        IntPtr connectionHandle,
        ushort infoType,
        IntPtr infoValue,
        short bufferLength,
        out short stringLength);

    /// <summary>
    /// The byte size of a C target type on Windows (SQLWCHAR is two bytes and
    /// the datetime structs are packed). Variable-length character targets
    /// report their element size; the caller sizes their buffers with
    /// BufferLength instead. Values verified against um/sql.h, um/sqlext.h,
    /// and um/sqlucode.h in the Windows SDK.
    /// </summary>
    internal static int CTypeSize(short targetType)
    {
        return targetType switch
        {
            SQL_C_CHAR => 1,
            SQL_C_WCHAR => 2,
            SQL_C_BIT => 1,
            SQL_C_STINYINT => 1,
            SQL_C_UTINYINT => 1,
            SQL_C_SSHORT => 2,
            SQL_C_USHORT => 2,
            SQL_C_SLONG => 4,
            SQL_C_ULONG => 4,
            SQL_C_SBIGINT => 8,
            SQL_C_UBIGINT => 8,
            SQL_C_FLOAT => 4,
            SQL_C_DOUBLE => 8,
            SQL_C_TYPE_DATE => 6,
            SQL_C_TYPE_TIME => 6,
            SQL_C_TYPE_TIMESTAMP => 16,
            _ => throw new ArgumentOutOfRangeException(
                nameof(targetType), targetType, "unknown C target type"),
        };
    }
}
