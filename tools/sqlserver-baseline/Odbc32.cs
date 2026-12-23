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
    internal const short SQL_NEED_DATA = 99;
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
    // DriverCompletion values from um/sqlext.h in the Windows SDK. A value
    // outside these four is HY110 (reference), captured as a DM-only scenario.
    internal const ushort SQL_DRIVER_NOPROMPT = 0;
    internal const ushort SQL_DRIVER_COMPLETE = 1;
    internal const ushort SQL_DRIVER_PROMPT = 2;
    internal const ushort SQL_DRIVER_COMPLETE_REQUIRED = 3;

    // SQLStatistics options from um/sqlext.h in the Windows SDK. Unique selects
    // the index type (SQL_INDEX_UNIQUE 0 / SQL_INDEX_ALL 1); Reserved selects
    // how eagerly CARDINALITY and PAGES are fetched (SQL_QUICK 0 / SQL_ENSURE 1).
    internal const ushort SQL_INDEX_UNIQUE = 0;
    internal const ushort SQL_INDEX_ALL = 1;
    internal const ushort SQL_QUICK = 0;
    internal const ushort SQL_ENSURE = 1;

    // SQLSpecialColumns options from um/sql.h and um/sqlext.h in the Windows
    // SDK. IdentifierType selects BEST_ROWID (1) or ROWVER (2); Scope is
    // CURROW (0), TRANSACTION (1), or SESSION (2); Nullable is NO_NULLS (0) or
    // NULLABLE (1); PSEUDO_COLUMN is the result column's UNKNOWN (0),
    // NOT_PSEUDO (1), or PSEUDO (2) value.
    internal const short SQL_BEST_ROWID = 1;
    internal const short SQL_ROWVER = 2;
    internal const short SQL_SCOPE_CURROW = 0;
    internal const short SQL_SCOPE_TRANSACTION = 1;
    internal const short SQL_SCOPE_SESSION = 2;
    internal const short SQL_NO_NULLS = 0;
    internal const short SQL_NULLABLE = 1;
    internal const short SQL_PC_UNKNOWN = 0;
    internal const short SQL_PC_NOT_PSEUDO = 1;
    internal const short SQL_PC_PSEUDO = 2;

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
    // Column 0's fixed-length C target: SQL_C_BOOKMARK is SQL_C_ULONG. The
    // capture records the canonical alias.
    internal const short SQL_C_BOOKMARK = SQL_C_ULONG;
    internal const short SQL_C_SBIGINT = -25;
    internal const short SQL_C_UBIGINT = -27;
    internal const short SQL_C_FLOAT = 7;
    internal const short SQL_C_DOUBLE = 8;
    internal const short SQL_C_TYPE_DATE = 91;
    internal const short SQL_C_TYPE_TIME = 92;
    internal const short SQL_C_TYPE_TIMESTAMP = 93;
    // SQL data types used by SQLGetTypeInfo, from um/sql.h in the Windows SDK.
    // SQL_ALL_TYPES (0) selects every supported type. SQL_INTERVAL_YEAR (101)
    // is a valid ODBC 3.x type the SQL Server driver does not support, used to
    // probe the reference's "valid but unsupported -> empty result set" rule.
    internal const short SQL_ALL_TYPES = 0;
    internal const short SQL_DECIMAL = 3;
    internal const short SQL_INTEGER = 4;
    internal const short SQL_NUMERIC = 2;
    internal const short SQL_REAL = 7;
    internal const short SQL_VARBINARY = -3;
    internal const short SQL_LONGVARCHAR = -1;
    internal const short SQL_DOUBLE = 8;
    internal const short SQL_VARCHAR = 12;
    internal const short SQL_TYPE_DATE = 91;
    internal const short SQL_TYPE_TIME = 92;
    internal const short SQL_TYPE_TIMESTAMP = 93;
    internal const short SQL_GUID = -11;
    internal const short SQL_INTERVAL_YEAR = 101;
    internal const short SQL_BIT = -7;
    internal const short SQL_WVARCHAR = -9;
    // Verbose datetime/interval SQL_DESC_TYPE values and the SQL_CODE_*
    // datetime interval codes SQLSetDescRec writes through its SubType
    // argument. SQL_DATETIME (9) and SQL_INTERVAL (10) are the verbose types;
    // SQL_CODE_DATE (1) and SQL_CODE_TIMESTAMP (3) are datetime codes and
    // SQL_CODE_YEAR (1) an interval code.
    internal const short SQL_DATETIME = 9;
    internal const short SQL_INTERVAL = 10;
    internal const short SQL_CODE_DATE = 1;
    internal const short SQL_CODE_YEAR = 1;
    internal const short SQL_CODE_TIMESTAMP = 3;

    // Valid C types the host does not implement yet: captured so the bind and
    // fetch behavior is pinned before the conversion slices land.
    internal const short SQL_C_DEFAULT = 99;
    internal const short SQL_C_BINARY = -2;
    // Column 0's variable-length C target: SQL_C_VARBOOKMARK is SQL_C_BINARY.
    internal const short SQL_C_VARBOOKMARK = SQL_C_BINARY;
    internal const short SQL_C_NUMERIC = 2; // SQL_NUMERIC
    internal const short SQL_C_GUID = -11;
    // The 13 interval C types are 100 + the concise interval code (um/sql.h).
    internal const short SQL_C_INTERVAL_YEAR = 101;
    internal const short SQL_C_INTERVAL_MONTH = 102;
    internal const short SQL_C_INTERVAL_DAY = 103;
    internal const short SQL_C_INTERVAL_HOUR = 104;
    internal const short SQL_C_INTERVAL_MINUTE = 105;
    internal const short SQL_C_INTERVAL_SECOND = 106;
    internal const short SQL_C_INTERVAL_YEAR_TO_MONTH = 107;
    internal const short SQL_C_INTERVAL_DAY_TO_HOUR = 108;
    internal const short SQL_C_INTERVAL_DAY_TO_MINUTE = 109;
    internal const short SQL_C_INTERVAL_DAY_TO_SECOND = 110;
    internal const short SQL_C_INTERVAL_HOUR_TO_MINUTE = 111;
    internal const short SQL_C_INTERVAL_HOUR_TO_SECOND = 112;
    internal const short SQL_C_INTERVAL_MINUTE_TO_SECOND = 113;

    internal const long SQL_NULL_DATA = -1;
    internal const long SQL_NO_TOTAL = -4;
    // The data-at-execution indicators from um/sql.h. SQL_LEN_DATA_AT_EXEC
    // declares the total byte count; SQL_DATA_AT_EXEC leaves it unknown.
    internal const long SQL_DATA_AT_EXEC = -2;
    internal const long SQL_LEN_DATA_AT_EXEC_OFFSET = -100;
    internal static long SQL_LEN_DATA_AT_EXEC(long length) =>
        SQL_LEN_DATA_AT_EXEC_OFFSET - length;

    internal const short SQL_DIAG_NUMBER = 2;
    // The cursor row-count header field (um/sqlext.h). It is an SQLLEN and its
    // contents are defined only after execute.
    internal const short SQL_DIAG_CURSOR_ROW_COUNT = -1249;

    // SQLColAttribute FieldIdentifier values. The ODBC 3.x names share their
    // numeric define with the ODBC 2.x SQL_COLUMN_* names except for
    // COUNT/NAME/NULLABLE (mapped by the Driver Manager) and
    // LENGTH/PRECISION/SCALE (different meanings). Values from um/sql.h and
    // um/sqlext.h in the Windows SDK.
    internal const ushort SQL_DESC_COUNT = 1001;
    internal const ushort SQL_DESC_TYPE = 1002;
    internal const ushort SQL_DESC_LENGTH = 1003;
    internal const ushort SQL_DESC_PRECISION = 1005;
    internal const ushort SQL_DESC_SCALE = 1006;
    internal const ushort SQL_DESC_NULLABLE = 1008;
    internal const ushort SQL_DESC_NAME = 1011;
    internal const ushort SQL_DESC_UNNAMED = 1012;
    internal const ushort SQL_DESC_OCTET_LENGTH = 1013;
    internal const ushort SQL_DESC_DATETIME_INTERVAL_CODE = 1007;
    internal const ushort SQL_DESC_CONCISE_TYPE = 2; // SQL_COLUMN_TYPE
    internal const ushort SQL_DESC_DISPLAY_SIZE = 6; // SQL_COLUMN_DISPLAY_SIZE
    internal const ushort SQL_DESC_UNSIGNED = 8; // SQL_COLUMN_UNSIGNED
    internal const ushort SQL_DESC_FIXED_PREC_SCALE = 9; // SQL_COLUMN_MONEY
    internal const ushort SQL_DESC_UPDATABLE = 10; // SQL_COLUMN_UPDATABLE
    internal const ushort SQL_DESC_AUTO_UNIQUE_VALUE = 11; // SQL_COLUMN_AUTO_INCREMENT
    internal const ushort SQL_DESC_CASE_SENSITIVE = 12; // SQL_COLUMN_CASE_SENSITIVE
    internal const ushort SQL_DESC_SEARCHABLE = 13; // SQL_COLUMN_SEARCHABLE
    internal const ushort SQL_DESC_TYPE_NAME = 14; // SQL_COLUMN_TYPE_NAME
    internal const ushort SQL_DESC_TABLE_NAME = 15; // SQL_COLUMN_TABLE_NAME
    internal const ushort SQL_DESC_SCHEMA_NAME = 16; // SQL_COLUMN_OWNER_NAME
    internal const ushort SQL_DESC_CATALOG_NAME = 17; // SQL_COLUMN_QUALIFIER_NAME
    internal const ushort SQL_DESC_LABEL = 18; // SQL_COLUMN_LABEL
    internal const ushort SQL_DESC_BASE_COLUMN_NAME = 22;
    internal const ushort SQL_DESC_BASE_TABLE_NAME = 23;
    internal const ushort SQL_DESC_LITERAL_PREFIX = 27;
    internal const ushort SQL_DESC_LITERAL_SUFFIX = 28;
    internal const ushort SQL_DESC_LOCAL_TYPE_NAME = 29;
    internal const ushort SQL_DESC_NUM_PREC_RADIX = 32;
    // Descriptor header and record fields SQLGetDescField reads, from um/sql.h
    // and um/sqlext.h. The pointer and array-size fields are SQLULEN/SQLLEN or
    // pointers; the rest are SQLSMALLINT/SQLINTEGER.
    internal const ushort SQL_DESC_ALLOC_TYPE = 1099;
    internal const ushort SQL_DESC_ARRAY_SIZE = 20;
    internal const ushort SQL_DESC_ARRAY_STATUS_PTR = 21;
    internal const ushort SQL_DESC_BIND_OFFSET_PTR = 24;
    internal const ushort SQL_DESC_BIND_TYPE = 25;
    internal const ushort SQL_DESC_ROWS_PROCESSED_PTR = 26;
    internal const ushort SQL_DESC_OCTET_LENGTH_PTR = 1004;
    internal const ushort SQL_DESC_INDICATOR_PTR = 1009;
    internal const ushort SQL_DESC_DATA_PTR = 1010;
    internal const ushort SQL_DESC_PARAMETER_TYPE = 33;
    internal const short SQL_DESC_ALLOC_AUTO = 1;
    internal const short SQL_DESC_ALLOC_USER = 2;
    internal const int SQL_BIND_BY_COLUMN = 0;
    internal const short SQL_PARAM_INPUT = 1;
    internal const short SQL_PARAM_INPUT_OUTPUT = 2;
    internal const short SQL_PARAM_OUTPUT = 4;
    internal const short SQL_PARAM_INPUT_OUTPUT_STREAM = 8;
    internal const short SQL_PARAM_OUTPUT_STREAM = 16;
    // Values of SQL_DESC_UNNAMED.
    internal const short SQL_NAMED = 0;
    internal const short SQL_UNNAMED = 1;
    // The four statement attributes that return implicit descriptor handles.
    internal const int SQL_ATTR_APP_ROW_DESC = 10010;
    internal const int SQL_ATTR_APP_PARAM_DESC = 10011;
    internal const int SQL_ATTR_IMP_ROW_DESC = 10012;
    internal const int SQL_ATTR_IMP_PARAM_DESC = 10013;
    // ODBC 2.x aliases that an ODBC 3.x driver must still accept.
    internal const ushort SQL_COLUMN_LENGTH = 3;
    internal const ushort SQL_COLUMN_PRECISION = 4;
    internal const ushort SQL_COLUMN_SCALE = 5;

    // SQLGetInfo information types, from um/sql.h and um/sqlext.h in the
    // Windows SDK. SQL_ACTIVE_STATEMENTS is the ODBC 2.0 name that ODBC 3.0
    // renamed to SQL_MAX_CONCURRENT_ACTIVITIES; the rename kept the X/Open
    // value, so both are 1 and both are SQLUSMALLINT outputs.
    // SQL_GETDATA_EXTENSIONS is an SQLUINTEGER bitmask.
    internal const ushort SQL_ACTIVE_STATEMENTS = 1;
    internal const ushort SQL_MAX_CONCURRENT_ACTIVITIES = 1;
    // SQL_TXN_CAPABLE (um/sqlext.h): an SQLUSMALLINT describing transaction
    // support (SQL_TC_NONE 0 through SQL_TC_DDL_IGNORE 4).
    internal const ushort SQL_TXN_CAPABLE = 46;
    internal const ushort SQL_DRIVER_NAME = 6;
    internal const ushort SQL_DRIVER_VER = 7;
    internal const ushort SQL_DBMS_NAME = 17;
    internal const ushort SQL_DBMS_VER = 18;
    internal const ushort SQL_DRIVER_ODBC_VER = 77;
    internal const ushort SQL_GETDATA_EXTENSIONS = 81;
    // Information types for the reference default-value categories and the
    // InfoType range boundaries, from um/sql.h and um/sqlext.h in the Windows
    // SDK. SQL_DRIVER_HDBC is an SQLULEN output implemented by the Driver
    // Manager alone; SQL_ASYNC_MODE is a plain SQLUINTEGER value; the rest
    // cover the Y/N character, other character, SQLUSMALLINT, and SQLUINTEGER
    // bitmask categories. SQL_INFO_LAST (114) is the last ODBC 2.x low-range
    // InfoType; SQL_INFO_DRIVER_START (1000) begins the driver-specific low
    // range, so 0-999 is ODBC-reserved, 1000-9999 is driver-specific,
    // 10000-19999 is ODBC-reserved, and 20000 and above is driver-specific.
    // The SQLGetInfo reference states the ranges exist but gives no numbers.
    internal const ushort SQL_MAX_DRIVER_CONNECTIONS = 0;
    internal const ushort SQL_DRIVER_HDBC = 3;
    internal const ushort SQL_SEARCH_PATTERN_ESCAPE = 14;
    internal const ushort SQL_STRING_FUNCTIONS = 50;
    internal const ushort SQL_ASYNC_MODE = 10021;
    internal const ushort SQL_INFO_LAST = 114;
    internal const ushort SQL_INFO_DRIVER_START = 1000;
    // Capability information types (values from um/sql.h and um/sqlext.h). The
    // host now reports ANSI-sidecar capability defaults instead of the
    // inapplicable default for these; SQL_CL_START is a value of
    // SQL_CATALOG_LOCATION, not an InfoType of its own.
    internal const ushort SQL_COLUMN_ALIAS = 87;
    internal const ushort SQL_GROUP_BY = 88;
    internal const ushort SQL_IDENTIFIER_QUOTE_CHAR = 29;
    internal const ushort SQL_MAX_IDENTIFIER_LEN = 10005;
    internal const ushort SQL_MAX_COLUMNS_IN_GROUP_BY = 97;
    internal const ushort SQL_MAX_COLUMNS_IN_ORDER_BY = 99;
    internal const ushort SQL_MAX_COLUMNS_IN_SELECT = 100;
    internal const ushort SQL_MAX_CATALOG_NAME_LEN = 34;
    internal const ushort SQL_MAX_SCHEMA_NAME_LEN = 32;
    internal const ushort SQL_MAX_TABLE_NAME_LEN = 35;
    internal const ushort SQL_MAX_COLUMN_NAME_LEN = 30;
    internal const ushort SQL_OJ_CAPABILITIES = 115;
    internal const ushort SQL_SQL92_RELATIONAL_JOIN_OPERATORS = 161;
    internal const ushort SQL_SQL92_VALUE_EXPRESSIONS = 165;
    internal const ushort SQL_CONVERT_FUNCTIONS = 48;
    internal const ushort SQL_NUMERIC_FUNCTIONS = 49;
    internal const ushort SQL_SYSTEM_FUNCTIONS = 51;
    internal const ushort SQL_TIMEDATE_FUNCTIONS = 52;
    internal const ushort SQL_TIMEDATE_ADD_INTERVALS = 109;
    internal const ushort SQL_TIMEDATE_DIFF_INTERVALS = 110;
    internal const ushort SQL_ORDER_BY_COLUMNS_IN_SELECT = 90;
    internal const ushort SQL_SQL_CONFORMANCE = 118;
    internal const ushort SQL_ODBC_INTERFACE_CONFORMANCE = 152;
    internal const ushort SQL_CATALOG_NAME = 10003;
    internal const ushort SQL_CATALOG_NAME_SEPARATOR = 41;
    internal const ushort SQL_CATALOG_LOCATION = 114;
    internal const ushort SQL_CATALOG_TERM = 42;
    internal const ushort SQL_CATALOG_USAGE = 92;
    internal const ushort SQL_SCHEMA_TERM = 39;
    internal const ushort SQL_SCHEMA_USAGE = 91;
    internal const ushort SQL_TABLE_TERM = 45;
    // The per-target SQL_CONVERT_* family. 53-71 are the ODBC 1.0 block;
    // 122-126 and 123/124 are the ODBC 3.0 header block the Learn page omits;
    // 173 is SQL_CONVERT_GUID (ODBC 3.5).
    internal const ushort SQL_CONVERT_BIGINT = 53;
    internal const ushort SQL_CONVERT_BINARY = 54;
    internal const ushort SQL_CONVERT_BIT = 55;
    internal const ushort SQL_CONVERT_CHAR = 56;
    internal const ushort SQL_CONVERT_DATE = 57;
    internal const ushort SQL_CONVERT_DECIMAL = 58;
    internal const ushort SQL_CONVERT_DOUBLE = 59;
    internal const ushort SQL_CONVERT_FLOAT = 60;
    internal const ushort SQL_CONVERT_INTEGER = 61;
    internal const ushort SQL_CONVERT_LONGVARCHAR = 62;
    internal const ushort SQL_CONVERT_NUMERIC = 63;
    internal const ushort SQL_CONVERT_REAL = 64;
    internal const ushort SQL_CONVERT_SMALLINT = 65;
    internal const ushort SQL_CONVERT_TIME = 66;
    internal const ushort SQL_CONVERT_TIMESTAMP = 67;
    internal const ushort SQL_CONVERT_TINYINT = 68;
    internal const ushort SQL_CONVERT_VARBINARY = 69;
    internal const ushort SQL_CONVERT_VARCHAR = 70;
    internal const ushort SQL_CONVERT_LONGVARBINARY = 71;
    internal const ushort SQL_CONVERT_WCHAR = 122;
    internal const ushort SQL_CONVERT_INTERVAL_DAY_TIME = 123;
    internal const ushort SQL_CONVERT_INTERVAL_YEAR_MONTH = 124;
    internal const ushort SQL_CONVERT_WLONGVARCHAR = 125;
    internal const ushort SQL_CONVERT_WVARCHAR = 126;
    internal const ushort SQL_CONVERT_GUID = 173;
    // Cursor and scroll information types (ADR 0010 section 8). The ODBC 2.x
    // SQL_FETCH_DIRECTION, SQL_SCROLL_CONCURRENCY, and SQL_STATIC_SENSITIVITY
    // (83) are deprecated in 3.x but a 3.x driver must still answer them; the
    // SQLGetInfo page lists them as deprecated without repeating their value
    // tables, so the values come from um/sql.h. The 3.x cursor-attribute
    // values also come from um/sql.h.
    internal const ushort SQL_FETCH_DIRECTION = 8;
    // SQL_BOOKMARK_PERSISTENCE (um/sql.h): the SQL_BP_* bitmask of operations
    // that preserve bookmarks.
    internal const ushort SQL_BOOKMARK_PERSISTENCE = 82;
    internal const ushort SQL_CURSOR_COMMIT_BEHAVIOR = 23;
    internal const ushort SQL_CURSOR_ROLLBACK_BEHAVIOR = 24;
    internal const ushort SQL_SCROLL_CONCURRENCY = 43;
    internal const ushort SQL_SCROLL_OPTIONS = 44;
    internal const ushort SQL_ROW_UPDATES = 11;
    internal const ushort SQL_STATIC_SENSITIVITY = 83;
    internal const ushort SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1 = 146;
    internal const ushort SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2 = 147;
    internal const ushort SQL_STATIC_CURSOR_ATTRIBUTES1 = 167;
    internal const ushort SQL_STATIC_CURSOR_ATTRIBUTES2 = 168;
    internal const ushort SQL_KEYSET_CURSOR_ATTRIBUTES1 = 150;
    internal const ushort SQL_KEYSET_CURSOR_ATTRIBUTES2 = 151;
    internal const ushort SQL_DYNAMIC_CURSOR_ATTRIBUTES1 = 144;
    internal const ushort SQL_DYNAMIC_CURSOR_ATTRIBUTES2 = 145;

    // SQLGetInfo cursor bitmasks and the SQL_CB_* behavior values.
    internal const uint SQL_SO_FORWARD_ONLY = 0x00000001;
    internal const uint SQL_SO_KEYSET_DRIVEN = 0x00000002;
    internal const uint SQL_SO_DYNAMIC = 0x00000004;
    internal const uint SQL_SO_MIXED = 0x00000008;
    internal const uint SQL_SO_STATIC = 0x00000010;
    internal const uint SQL_SCCO_READ_ONLY = 0x00000001;
    internal const uint SQL_FD_FETCH_NEXT = 0x00000001;
    internal const uint SQL_FD_FETCH_FIRST = 0x00000002;
    internal const uint SQL_FD_FETCH_LAST = 0x00000004;
    internal const uint SQL_FD_FETCH_PRIOR = 0x00000008;
    internal const uint SQL_FD_FETCH_ABSOLUTE = 0x00000010;
    internal const uint SQL_FD_FETCH_RELATIVE = 0x00000020;
    internal const uint SQL_FD_FETCH_RESUME = 0x00000040;
    internal const uint SQL_FD_FETCH_BOOKMARK = 0x00000080;
    internal const uint SQL_SENSITIVITY_UNSPECIFIED = 0x00000000;
    internal const uint SQL_SENSITIVITY_INSENSITIVE = 0x00000001;
    internal const uint SQL_SENSITIVITY_SENSITIVE = 0x00000002;
    internal const uint SQL_CA1_NEXT = 0x00000001;
    internal const uint SQL_CA1_ABSOLUTE = 0x00000002;
    internal const uint SQL_CA1_RELATIVE = 0x00000004;
    internal const uint SQL_CA1_BOOKMARK = 0x00000008;
    internal const uint SQL_CA2_READ_ONLY_CONCURRENCY = 0x00000001;
    internal const uint SQL_CA2_MAX_ROWS_SELECT = 0x00000080;
    internal const uint SQL_CA2_MAX_ROWS_CATALOG = 0x00000800;
    // The cursor row-count availability bits (um/sqlext.h).
    internal const uint SQL_CA2_CRC_EXACT = 0x00001000;
    internal const uint SQL_CA2_CRC_APPROXIMATE = 0x00002000;
    internal const ushort SQL_CB_CLOSE = 1;
    internal const ushort SQL_CB_PRESERVE = 2;

    // Statement attributes and their values for scrollable cursors (ADR 0010
    // sections 1 and 2). SQL_ROWSET_SIZE is the ODBC 2.x alias of
    // SQL_ATTR_ROW_ARRAY_SIZE; both address the same ARD header.
    internal const int SQL_ATTR_MAX_ROWS = 1;
    internal const int SQL_ATTR_ROW_BIND_TYPE = 5;
    internal const int SQL_ATTR_CURSOR_TYPE = 6;
    internal const int SQL_ATTR_CONCURRENCY = 7;
    internal const int SQL_ATTR_KEYSET_SIZE = 8;
    internal const int SQL_ROWSET_SIZE = 9;
    internal const int SQL_ATTR_USE_BOOKMARKS = 12;
    internal const int SQL_ATTR_ROW_NUMBER = 14;
    internal const int SQL_ATTR_FETCH_BOOKMARK_PTR = 16;
    internal const int SQL_ATTR_ROW_BIND_OFFSET_PTR = 23;
    internal const int SQL_ATTR_ROW_STATUS_PTR = 25;
    internal const int SQL_ATTR_ROWS_FETCHED_PTR = 26;
    internal const int SQL_ATTR_ROW_ARRAY_SIZE = 27;
    internal const int SQL_ATTR_CURSOR_SCROLLABLE = -1;
    internal const int SQL_ATTR_CURSOR_SENSITIVITY = -2;
    internal const int SQL_CURSOR_FORWARD_ONLY = 0;
    internal const int SQL_CURSOR_KEYSET_DRIVEN = 1;
    internal const int SQL_CURSOR_DYNAMIC = 2;
    internal const int SQL_CURSOR_STATIC = 3;
    internal const int SQL_CONCUR_READ_ONLY = 1;
    internal const int SQL_CONCUR_LOCK = 2;
    internal const int SQL_CONCUR_ROWVER = 3;
    internal const int SQL_CONCUR_VALUES = 4;
    internal const int SQL_UB_OFF = 0;
    internal const int SQL_UB_ON = 1;
    // SQL_UB_FIXED is the ODBC 2.x name for SQL_UB_ON.
    internal const int SQL_UB_FIXED = SQL_UB_ON;
    internal const int SQL_UB_VARIABLE = 2;
    internal const int SQL_NONSCROLLABLE = 0;
    internal const int SQL_SCROLLABLE = 1;
    internal const int SQL_SENSITIVITY_UNSPECIFIED_VALUE = 0;
    internal const int SQL_SENSITIVITY_INSENSITIVE_VALUE = 1;
    internal const int SQL_SENSITIVITY_SENSITIVE_VALUE = 2;

    // Fetch orientations (um/sqlext.h).
    internal const short SQL_FETCH_NEXT = 1;
    internal const short SQL_FETCH_FIRST = 2;
    internal const short SQL_FETCH_LAST = 3;
    internal const short SQL_FETCH_PRIOR = 4;
    internal const short SQL_FETCH_ABSOLUTE = 5;
    internal const short SQL_FETCH_RELATIVE = 6;
    internal const short SQL_FETCH_RESUME = 7;
    internal const short SQL_FETCH_BOOKMARK = 8;

    // Row status array values (um/sql.h).
    internal const ushort SQL_ROW_SUCCESS = 0;
    internal const ushort SQL_ROW_DELETED = 1;
    internal const ushort SQL_ROW_UPDATED = 2;
    internal const ushort SQL_ROW_NOROW = 3;
    internal const ushort SQL_ROW_ADDED = 4;
    internal const ushort SQL_ROW_ERROR = 5;
    internal const ushort SQL_ROW_SUCCESS_WITH_INFO = 6;

    // SQLGetFunctions FunctionId selectors and output values, from um/sql.h
    // and um/sqlext.h in the Windows SDK. SQL_API_ALL_FUNCTIONS (0) is the
    // ODBC 2.x selector and the 100-element array index; the 999 selector
    // fills a 250-word (4,000-bit) bitmap read with SQL_FUNC_EXISTS.
    internal const ushort SQL_API_ALL_FUNCTIONS = 0;
    internal const ushort SQL_API_ODBC3_ALL_FUNCTIONS = 999;
    internal const int SQL_API_ODBC3_ALL_FUNCTIONS_SIZE = 250;
    internal const ushort SQL_TRUE = 1;
    internal const ushort SQL_FALSE = 0;

    // Individual SQLGetFunctions FunctionId values used by the scenarios.
    internal const ushort SQL_API_SQLGETFUNCTIONS = 44;
    internal const ushort SQL_API_SQLGETINFO = 45;
    internal const ushort SQL_API_SQLFETCH = 13;
    internal const ushort SQL_API_SQLNATIVESQL = 62;
    internal const ushort SQL_API_SQLPRIVATEDRIVERS = 79;
    internal const ushort SQL_API_SQLALLOCHANDLESTD = 73;
    internal const ushort SQL_API_SQLEXTENDEDFETCH = 59;
    internal const ushort SQL_API_SQLCANCELHANDLE = 1550;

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
    internal static extern short SQLBrowseConnect(
        IntPtr connectionHandle,
        byte[] inConnectionString,
        short stringLength1,
        IntPtr outConnectionString,
        short bufferLength,
        out short stringLength2);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLDisconnect(IntPtr connectionHandle);

    /// <summary>
    /// Return the SQL string as the driver would submit it. Both character
    /// arguments are marshalled by the caller so a null <c>InStatementText</c>
    /// (the reference's HY009) and a null <c>OutStatementText</c> (length-only
    /// call) can be passed. <c>TextLength1</c>, <c>BufferLength</c>, and
    /// <c>TextLength2Ptr</c> are SQLINTEGER.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLNativeSql(
        IntPtr connectionHandle,
        byte[] inStatementText,
        int textLength1,
        IntPtr outStatementText,
        int bufferLength,
        out int textLength2);

    /// <summary>Pass a null InStatementText (reference HY009).</summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi, EntryPoint = "SQLNativeSql")]
    internal static extern short SQLNativeSqlNullInput(
        IntPtr connectionHandle,
        IntPtr inStatementText,
        int textLength1,
        IntPtr outStatementText,
        int bufferLength,
        out int textLength2);

    /// <summary>
    /// Wide form of <see cref="SQLNativeSql"/>: both character arguments are
    /// UTF-16LE, and <c>TextLength1</c>, <c>BufferLength</c>, and
    /// <c>TextLength2Ptr</c> count SQLWCHAR (16-bit) units. The caller
    /// marshals the buffers so a null <c>InStatementText</c> (the reference's
    /// HY009) and a null <c>OutStatementText</c> (length-only call) can be
    /// passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLNativeSqlW(
        IntPtr connectionHandle,
        byte[]? inStatementText,
        int textLength1,
        IntPtr outStatementText,
        int bufferLength,
        out int textLength2);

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

    /// <summary>
    /// Wide form of <see cref="SQLExecDirect"/>: the statement text is UTF-16LE
    /// and <c>TextLength</c> counts SQLWCHAR (16-bit) units or SQL_NTS. Used by
    /// the descriptor scenarios because only a wide statement can carry a
    /// non-BMP column alias into the IRD name fields.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLExecDirectW(
        IntPtr statementHandle,
        byte[] statementText,
        int textLength);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLExecute(IntPtr statementHandle);

    /// <summary>
    /// Associate a cursor name with a statement. The name buffer is marshalled
    /// by the caller so a null <c>CursorName</c> (the reference's HY009) and an
    /// explicit <c>NameLength</c> can be passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLSetCursorName(
        IntPtr statementHandle,
        byte[] cursorName,
        short nameLength);

    /// <summary>
    /// Wide form of <see cref="SQLSetCursorName"/>: the name is UTF-16LE and
    /// <c>NameLength</c> counts SQLWCHAR (16-bit) units. The caller marshals
    /// the buffer so a null pointer and an explicit unit length can be passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLSetCursorNameW(
        IntPtr statementHandle,
        byte[]? cursorName,
        short nameLength);

    /// <summary>
    /// Read back a statement's cursor name. The name buffer is marshalled by
    /// the caller so a null <c>CursorName</c> (the reference's "return the
    /// length but no text") can be passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetCursorName(
        IntPtr statementHandle,
        byte[] cursorName,
        short bufferLength,
        out short nameLength);

    /// <summary>Pass a null CursorName buffer (reference-defined length-only call).</summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi, EntryPoint = "SQLGetCursorName")]
    internal static extern short SQLGetCursorNameNullBuffer(
        IntPtr statementHandle,
        IntPtr cursorName,
        short bufferLength,
        out short nameLength);

    /// <summary>
    /// Wide form of <see cref="SQLGetCursorName"/>: the name buffer is UTF-16LE
    /// and <c>BufferLength</c>/<c>NameLengthPtr</c> count SQLWCHAR (16-bit)
    /// units. The caller marshals the buffer so a null <c>CursorName</c> can be
    /// passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetCursorNameW(
        IntPtr statementHandle,
        byte[] cursorName,
        short bufferLength,
        out short nameLength);

    /// <summary>Pass a null CursorName buffer to the wide form.</summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi, EntryPoint = "SQLGetCursorNameW")]
    internal static extern short SQLGetCursorNameWNullBuffer(
        IntPtr statementHandle,
        IntPtr cursorName,
        short bufferLength,
        out short nameLength);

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

    /// <summary>
    /// Return the number of parameter markers in the prepared statement.
    /// <c>ParameterCountPtr</c> is SQLSMALLINT*.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLNumParams(
        IntPtr statementHandle,
        out short parameterCount);

    /// <summary>
    /// Describe one parameter marker of the prepared statement:
    /// <c>ParameterNumber</c> is SQLUSMALLINT, <c>DataTypePtr</c> and
    /// <c>DecimalDigitsPtr</c>/<c>NullablePtr</c> are SQLSMALLINT*, and
    /// <c>ParameterSizePtr</c> is SQLULEN*.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLDescribeParam(
        IntPtr statementHandle,
        ushort parameterNumber,
        out short dataType,
        out nuint parameterSize,
        out short decimalDigits,
        out short nullable);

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

    /// <summary>
    /// Pass a null output pointer (NameLengthPtr, DataTypePtr, ColumnSizePtr,
    /// DecimalDigitsPtr, or NullablePtr). The reference defines no behavior for
    /// a null output pointer, so each is passed through to capture the Driver
    /// Manager's screen. Every non-null pointer is a caller-allocated buffer.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi, EntryPoint = "SQLDescribeCol")]
    internal static extern short SQLDescribeColNullOutput(
        IntPtr statementHandle,
        ushort columnNumber,
        byte[] columnName,
        short bufferLength,
        IntPtr nameLengthPtr,
        IntPtr dataTypePtr,
        IntPtr columnSizePtr,
        IntPtr decimalDigitsPtr,
        IntPtr nullablePtr);

    /// <summary>
    /// One entrypoint covers both output shapes: numeric fields use
    /// <paramref name="numericAttributePtr"/> and ignore the character
    /// arguments; character fields use <paramref name="characterAttributePtr"/>
    /// and <paramref name="stringLength"/>. Both pointers are marshalled by the
    /// caller so a null <c>CharacterAttributePtr</c> (reference-defined) can be
    /// passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLColAttribute(
        IntPtr statementHandle,
        ushort columnNumber,
        ushort fieldIdentifier,
        IntPtr characterAttributePtr,
        short bufferLength,
        out short stringLength,
        IntPtr numericAttributePtr);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLRowCount(IntPtr statementHandle, out nint rowCount);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLFetch(IntPtr statementHandle);

    /// <summary>
    /// Fetch a rowset at an orientation. <c>FetchOrientation</c> is
    /// SQLSMALLINT and <c>FetchOffset</c> is SQLLEN. The Driver Manager maps
    /// the call to SQLExtendedFetch for a 2.x driver.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLFetchScroll(
        IntPtr statementHandle,
        short fetchOrientation,
        nint fetchOffset);

    /// <summary>
    /// The ODBC 2.x rowset fetch. <c>FetchOrientation</c> is SQLUSMALLINT,
    /// <c>FetchOffset</c> is SQLLEN, <c>RowCountPtr</c> is SQLULEN*, and
    /// <c>RowStatusArray</c> is SQLUSMALLINT*. The caller passes a null status
    /// pointer to capture the reference's undefined case.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLExtendedFetch(
        IntPtr statementHandle,
        ushort fetchOrientation,
        nint fetchOffset,
        out nuint rowCount,
        IntPtr rowStatusArray);

    /// <summary>
    /// Read one descriptor field. <c>RecNumber</c> and <c>FieldIdentifier</c>
    /// are SQLSMALLINT; <c>ValuePtr</c> is marshalled by the caller so a null
    /// output pointer, an integer buffer, or a pointer-sized buffer can be
    /// passed. <c>BufferLength</c> and <c>StringLengthPtr</c> are SQLINTEGER.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetDescField(
        IntPtr descriptorHandle,
        short recNumber,
        short fieldIdentifier,
        IntPtr valuePtr,
        int bufferLength,
        out int stringLength);

    /// <summary>
    /// Wide form of <see cref="SQLGetDescField"/>. For a character field the
    /// caller marshals a UTF-16LE buffer. The reference says a Unicode value
    /// makes <c>BufferLength</c> and <c>StringLengthPtr</c> byte counts (and
    /// requires an even <c>BufferLength</c>); the caller passes the value
    /// through unchanged so odd and negative lengths are captured as the
    /// Driver Manager and driver answer them.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetDescFieldW(
        IntPtr descriptorHandle,
        short recNumber,
        short fieldIdentifier,
        IntPtr valuePtr,
        int bufferLength,
        out int stringLength);

    /// <summary>
    /// Read the seven record fields in one call. <c>RecNumber</c> and
    /// <c>BufferLength</c> are SQLSMALLINT; every output pointer is marshalled
    /// by the caller so a null pointer (the reference's suppress-a-field rule)
    /// can be passed. <c>LengthPtr</c> is SQLLEN; the rest are SQLSMALLINT.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetDescRec(
        IntPtr descriptorHandle,
        short recNumber,
        IntPtr name,
        short bufferLength,
        IntPtr stringLengthPtr,
        IntPtr typePtr,
        IntPtr subTypePtr,
        IntPtr lengthPtr,
        IntPtr precisionPtr,
        IntPtr scalePtr,
        IntPtr nullablePtr);

    /// <summary>
    /// Wide form of <see cref="SQLGetDescRec"/>: <c>Name</c> is a UTF-16LE
    /// buffer and the caller marshals it. The reference page defines only the
    /// ANSI signature and says <c>BufferLength</c>/<c>StringLengthPtr</c> count
    /// characters; the caller passes the length through unchanged so the
    /// capture measures SQLSRV32/odbc32's byte-vs-unit rule.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetDescRecW(
        IntPtr descriptorHandle,
        short recNumber,
        IntPtr name,
        short bufferLength,
        IntPtr stringLengthPtr,
        IntPtr typePtr,
        IntPtr subTypePtr,
        IntPtr lengthPtr,
        IntPtr precisionPtr,
        IntPtr scalePtr,
        IntPtr nullablePtr);

    /// <summary>
    /// Write one descriptor field. <c>RecNumber</c> and <c>FieldIdentifier</c>
    /// are SQLSMALLINT; <c>ValuePtr</c> is marshalled by the caller so an
    /// integer buffer, a pointer value, or a character buffer can be passed.
    /// <c>BufferLength</c> is SQLINTEGER.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLSetDescField(
        IntPtr descriptorHandle,
        short recNumber,
        short fieldIdentifier,
        IntPtr valuePtr,
        int bufferLength);

    /// <summary>
    /// Wide form of <see cref="SQLSetDescField"/>. For a character field the
    /// caller marshals a UTF-16LE buffer. The reference counts a character
    /// <c>BufferLength</c> in bytes and defines no even-length rule for this
    /// entrypoint, so the caller passes the length through unchanged to capture
    /// SQL_NTS, odd, and negative values as the Driver Manager and driver answer
    /// them.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLSetDescFieldW(
        IntPtr descriptorHandle,
        short recNumber,
        short fieldIdentifier,
        IntPtr valuePtr,
        int bufferLength);

    /// <summary>
    /// Set several descriptor record fields at once. <c>RecNumber</c>,
    /// <c>Type</c>, <c>SubType</c>, <c>Precision</c>, and <c>Scale</c> are
    /// SQLSMALLINT; <c>Length</c> is SQLLEN; the three pointers are marshalled
    /// by the caller so a null pointer can be passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLSetDescRec(
        IntPtr descriptorHandle,
        short recNumber,
        short type,
        short subType,
        nint length,
        short precision,
        short scale,
        IntPtr dataPtr,
        IntPtr stringLengthPtr,
        IntPtr indicatorPtr);

    /// <summary>
    /// Copy every descriptor field except SQL_DESC_ALLOC_TYPE from the source
    /// handle to the target handle. Both arguments are SQLHDESC; the target may
    /// be an application descriptor or an IPD, never an IRD.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLCopyDesc(
        IntPtr sourceDescHandle,
        IntPtr targetDescHandle);

    /// <summary>
    /// Read a statement attribute. The four descriptor attributes write an
    /// SQLULEN handle; the caller sizes <c>ValuePtr</c> to a pointer. The
    /// integer output attributes ignore <c>BufferLength</c>.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetStmtAttr(
        IntPtr statementHandle,
        int attribute,
        IntPtr valuePtr,
        int bufferLength,
        out int stringLength);

    /// <summary>
    /// Set a statement attribute. <c>ValuePtr</c> carries either a pointer or an
    /// integer value; the caller marshals it.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLSetStmtAttr(
        IntPtr statementHandle,
        int attribute,
        IntPtr valuePtr,
        int stringLength);

    /// <summary>
    /// Bind one parameter. <c>InputOutputType</c>, <c>ValueType</c>, and
    /// <c>ParameterType</c> are SQLSMALLINT; <c>ColumnSize</c> is SQLULEN and
    /// <c>BufferLength</c> is SQLLEN. Both value and indicator pointers are
    /// marshalled by the caller so a null/indicator combination can be passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLBindParameter(
        IntPtr statementHandle,
        ushort parameterNumber,
        short inputOutputType,
        short valueType,
        short parameterType,
        nuint columnSize,
        short decimalDigits,
        IntPtr parameterValuePtr,
        nint bufferLength,
        IntPtr strLenOrIndPtr);

    /// <summary>
    /// Return the application token of the next data-at-execution parameter (or
    /// column) and, when no more data is needed, complete the execution.
    /// <c>ValuePtrPtr</c> is an output pointer to an application pointer-sized
    /// cell; the caller passes it explicitly so the null-pointer capture can
    /// pass a null value.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLParamData(
        IntPtr statementHandle,
        IntPtr valuePtrPtr);

    /// <summary>
    /// Send one chunk of a data-at-execution parameter or column value.
    /// <c>DataPtr</c> is a caller-marshalled buffer and <c>StrLen_or_Ind</c> is
    /// SQLLEN, so SQL_NTS, SQL_NULL_DATA, and an explicit length can all be
    /// passed (including the null-pointer and negative-length error probes).
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLPutData(
        IntPtr statementHandle,
        IntPtr dataPtr,
        nint strLenOrInd);

    /// <summary>
    /// Bind a result-set column to an application buffer and length/indicator
    /// buffer. Both pointers are marshalled by the caller so a null
    /// <c>TargetValuePtr</c> (the reference's unbind) and a null
    /// <c>StrLen_or_IndPtr</c> can be passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLBindCol(
        IntPtr statementHandle,
        ushort columnNumber,
        short targetType,
        IntPtr targetValuePtr,
        nint bufferLength,
        IntPtr strLenOrIndPtr);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetData(
        IntPtr statementHandle,
        ushort columnNumber,
        short targetType,
        IntPtr targetValue,
        nint bufferLength,
        out nint strLenOrInd);

    // Same entrypoint with an explicit indicator pointer, so a scenario can
    // pass a null StrLen_or_IndPtr (the argument-validation capture).
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi, EntryPoint = "SQLGetData")]
    internal static extern short SQLGetDataPointer(
        IntPtr statementHandle,
        ushort columnNumber,
        short targetType,
        IntPtr targetValue,
        nint bufferLength,
        IntPtr strLenOrInd);

    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLCloseCursor(IntPtr statementHandle);

    /// <summary>
    /// Advance to the next result set or row count of an executed batch.
    /// Returns SQL_NO_DATA once every result has been processed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLMoreResults(IntPtr statementHandle);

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
    /// Report whether one ODBC function is supported. One entrypoint covers
    /// all three output shapes: an individual FunctionId writes one
    /// SQLUSMALLINT, SQL_API_ODBC3_ALL_FUNCTIONS writes a
    /// SQL_API_ODBC3_ALL_FUNCTIONS_SIZE-word bitmap, and SQL_API_ALL_FUNCTIONS
    /// writes a 100-element SQLUSMALLINT array. The pointer is marshalled by
    /// the caller so each shape (and a null SupportedPtr) can be passed.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetFunctions(
        IntPtr connectionHandle,
        ushort functionId,
        IntPtr supportedPtr);

    /// <summary>
    /// Return the data types the data source supports as a standard result set
    /// on <paramref name="statementHandle"/>. SQL_ALL_TYPES (0) selects every
    /// type. The caller reads the result set with the usual
    /// SQLNumResultCols/SQLDescribeCol/SQLFetch/SQLGetData calls.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLGetTypeInfo(
        IntPtr statementHandle,
        short dataType);

    /// <summary>
    /// Return the tables (and views) matching the four filters as a standard
    /// result set on <paramref name="statementHandle"/>. Each filter pointer is
    /// marshalled by the caller so a null pointer (no constraint), a
    /// NUL-terminated buffer with <c>SQL_NTS</c>, and an explicit length can be
    /// passed. The caller reads the result set with the usual metadata/fetch
    /// calls.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLTables(
        IntPtr statementHandle,
        IntPtr catalogName,
        short nameLength1,
        IntPtr schemaName,
        short nameLength2,
        IntPtr tableName,
        short nameLength3,
        IntPtr tableType,
        short nameLength4);

    /// <summary>
    /// Return the columns matching the four filters as a standard result set on
    /// <paramref name="statementHandle"/>. Each filter pointer is marshalled by
    /// the caller so a null pointer (no constraint), a NUL-terminated buffer
    /// with <c>SQL_NTS</c>, and an explicit length can be passed. The caller
    /// reads the result set with the usual metadata/fetch calls.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLColumns(
        IntPtr statementHandle,
        IntPtr catalogName,
        short nameLength1,
        IntPtr schemaName,
        short nameLength2,
        IntPtr tableName,
        short nameLength3,
        IntPtr columnName,
        short nameLength4);

    /// <summary>
    /// Return the columns that make up a table's primary key as a standard
    /// result set on <paramref name="statementHandle"/>. Each filter pointer is
    /// marshalled by the caller so a null pointer, a NUL-terminated buffer with
    /// <c>SQL_NTS</c>, and an explicit length can be passed. The caller reads
    /// the result set with the usual metadata/fetch calls.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLPrimaryKeys(
        IntPtr statementHandle,
        IntPtr catalogName,
        short nameLength1,
        IntPtr schemaName,
        short nameLength2,
        IntPtr tableName,
        short nameLength3);

    /// <summary>
    /// Return the foreign keys between the primary-key and foreign-key tables as
    /// a standard result set on <paramref name="statementHandle"/>. Each filter
    /// pointer is marshalled by the caller so a null pointer, a NUL-terminated
    /// buffer with <c>SQL_NTS</c>, and an explicit length can be passed. Both
    /// table names may be null only together; the caller reads the result set
    /// with the usual metadata/fetch calls.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLForeignKeys(
        IntPtr statementHandle,
        IntPtr pkCatalogName,
        short nameLength1,
        IntPtr pkSchemaName,
        short nameLength2,
        IntPtr pkTableName,
        short nameLength3,
        IntPtr fkCatalogName,
        short nameLength4,
        IntPtr fkSchemaName,
        short nameLength5,
        IntPtr fkTableName,
        short nameLength6);

    /// <summary>
    /// Return the statistics and indexes of a single table as a standard result
    /// set on <paramref name="statementHandle"/>. Each name pointer is marshalled
    /// by the caller so a null pointer, a NUL-terminated buffer with
    /// <c>SQL_NTS</c>, and an explicit length can be passed. TableName is
    /// required and the names are literal values, not search patterns.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLStatistics(
        IntPtr statementHandle,
        IntPtr catalogName,
        short nameLength1,
        IntPtr schemaName,
        short nameLength2,
        IntPtr tableName,
        short nameLength3,
        ushort unique,
        ushort reserved);

    /// <summary>
    /// Return the procedures matching the three filters as a standard result
    /// set on <paramref name="statementHandle"/>. Each filter pointer is
    /// marshalled by the caller so a null pointer, a NUL-terminated buffer with
    /// <c>SQL_NTS</c>, and an explicit length can be passed. CatalogName is a
    /// literal value; SchemaName and ProcName are string search patterns.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLProcedures(
        IntPtr statementHandle,
        IntPtr catalogName,
        short nameLength1,
        IntPtr schemaName,
        short nameLength2,
        IntPtr procName,
        short nameLength3);

    /// <summary>
    /// Return the parameters and result-set columns of the procedures matching
    /// the four filters as a standard result set on
    /// <paramref name="statementHandle"/>. Each filter pointer is marshalled by
    /// the caller so a null pointer, a NUL-terminated buffer with
    /// <c>SQL_NTS</c>, and an explicit length can be passed. CatalogName is a
    /// literal value; SchemaName, ProcName, and ColumnName are string search
    /// patterns.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLProcedureColumns(
        IntPtr statementHandle,
        IntPtr catalogName,
        short nameLength1,
        IntPtr schemaName,
        short nameLength2,
        IntPtr procName,
        short nameLength3,
        IntPtr columnName,
        short nameLength4);

    /// <summary>
    /// Return the tables and their privileges as a standard result set on
    /// <paramref name="statementHandle"/>. Each filter pointer is marshalled by
    /// the caller so a null pointer, a NUL-terminated buffer with
    /// <c>SQL_NTS</c>, and an explicit length can be passed. CatalogName is a
    /// literal value; SchemaName and TableName are string search patterns. The
    /// caller reads the result set with the usual metadata/fetch calls.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLTablePrivileges(
        IntPtr statementHandle,
        IntPtr catalogName,
        short nameLength1,
        IntPtr schemaName,
        short nameLength2,
        IntPtr tableName,
        short nameLength3);

    /// <summary>
    /// Return the columns of a table and their privileges as a standard result
    /// set on <paramref name="statementHandle"/>. Each filter pointer is
    /// marshalled by the caller so a null pointer, a NUL-terminated buffer with
    /// <c>SQL_NTS</c>, and an explicit length can be passed. CatalogName,
    /// SchemaName, and TableName are literal values; ColumnName is a string
    /// search pattern. The caller reads the result set with the usual
    /// metadata/fetch calls.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLColumnPrivileges(
        IntPtr statementHandle,
        IntPtr catalogName,
        short nameLength1,
        IntPtr schemaName,
        short nameLength2,
        IntPtr tableName,
        short nameLength3,
        IntPtr columnName,
        short nameLength4);

    /// <summary>
    /// Return the optimal row-identifying columns (<c>SQL_BEST_ROWID</c>) or the
    /// automatically updated columns (<c>SQL_ROWVER</c>) of one table as a
    /// standard result set on <paramref name="statementHandle"/>. Each name
    /// pointer is marshalled by the caller so a null pointer, a NUL-terminated
    /// buffer with <c>SQL_NTS</c>, and an explicit length can be passed.
    /// TableName is required and the names are literal values, not search
    /// patterns.
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Winapi)]
    internal static extern short SQLSpecialColumns(
        IntPtr statementHandle,
        short identifierType,
        IntPtr catalogName,
        short nameLength1,
        IntPtr schemaName,
        short nameLength2,
        IntPtr tableName,
        short nameLength3,
        short scope,
        short nullable);

    /// <summary>
    /// The byte size of a fixed-size C target type on Windows. SQLWCHAR is two
    /// bytes, the datetime structs are packed, and the interval C types share
    /// the 28-byte SQL_INTERVAL_STRUCT (a 4-byte enum, a 2-byte sign, two
    /// bytes of padding, then a 20-byte union). SQL_C_NUMERIC and SQL_C_GUID
    /// are 16 bytes. Character and binary targets are variable length and
    /// throw; the caller sizes those with BufferLength instead. Values verified
    /// against um/sql.h, um/sqlext.h, and um/sqlucode.h in the Windows SDK.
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
            SQL_C_NUMERIC => 19,
            SQL_C_GUID => 16,
            SQL_C_TYPE_DATE => 6,
            SQL_C_TYPE_TIME => 6,
            SQL_C_TYPE_TIMESTAMP => 16,
            SQL_C_INTERVAL_YEAR => 28,
            SQL_C_INTERVAL_MONTH => 28,
            SQL_C_INTERVAL_DAY => 28,
            SQL_C_INTERVAL_HOUR => 28,
            SQL_C_INTERVAL_MINUTE => 28,
            SQL_C_INTERVAL_SECOND => 28,
            SQL_C_INTERVAL_YEAR_TO_MONTH => 28,
            SQL_C_INTERVAL_DAY_TO_HOUR => 28,
            SQL_C_INTERVAL_DAY_TO_MINUTE => 28,
            SQL_C_INTERVAL_DAY_TO_SECOND => 28,
            SQL_C_INTERVAL_HOUR_TO_MINUTE => 28,
            SQL_C_INTERVAL_HOUR_TO_SECOND => 28,
            SQL_C_INTERVAL_MINUTE_TO_SECOND => 28,
            _ => throw new ArgumentOutOfRangeException(
                nameof(targetType), targetType, "unknown C target type"),
        };
    }
}
