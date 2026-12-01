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

    internal const int SQL_ATTR_ODBC_VERSION = 200;
    internal const int SQL_OV_ODBC3 = 3;
    internal const short SQL_NTS = -3;
    internal const ushort SQL_DRIVER_NOPROMPT = 0;

    internal const ushort SQL_CLOSE = 0;
    internal const ushort SQL_DROP = 1;
    internal const ushort SQL_UNBIND = 2;
    internal const ushort SQL_RESET_PARAMS = 3;

    internal const short SQL_C_CHAR = 1;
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
}
