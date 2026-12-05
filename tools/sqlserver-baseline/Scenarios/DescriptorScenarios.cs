namespace SqlServerBaseline;

internal static partial class Scenarios
{
    private const string SelectDescriptorColumns =
        "select customer_id, name, country, credit_limit, active, created_at, rating "
        + "from customers where 1 = 0";
    private const string SelectCustomerNameNoRows =
        "select name from customers where 1 = 0";

    internal static IReadOnlyList<ScenarioDefinition> Descriptor { get; } =
    [
        new("alloc_desc_on_connected_connection", 1, "flex","portable", context =>
        {
            // Explicit descriptors are connection-scoped and require an open
            // connection; allocation itself is the only observable behavior
            // until the field API lands.
            (_, IntPtr dbc) = Setup(context);
            context.AllocDesc(dbc, "assert", ["return"]);
        }),
        new("alloc_desc_on_allocated_connection", 1, "flex","portable", context =>
        {
            // The connection exists but is not open: 08003.
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.AllocDesc(dbc, "assert", ["return", "sql_state"]);
        }),
        new("alloc_desc_after_disconnect", 1, "flex","portable", context =>
        {
            // SQLDisconnect leaves the connection handle allocated but closed,
            // so a later descriptor allocation is 08003 as well.
            (_, IntPtr dbc) = Setup(context);
            context.Disconnect(dbc);
            context.AllocDesc(dbc, "assert", ["return", "sql_state"]);
        }),
        new("alloc_desc_null_output", 1, "flex","dm", context =>
        {
            // The Driver Manager screens a null OutputHandlePtr (HY009).
            (_, IntPtr dbc) = Setup(context);
            context.AllocDescNullOutput(dbc);
        }),
        new("free_desc_handle", 1, "flex","portable", context =>
        {
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.FreeHandle(Odbc.SQL_HANDLE_DESC, desc);
        }),
        new("free_desc_handle_twice", 1, "flex","dm", context =>
        {
            // The Driver Manager rejects the stale handle before the driver.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.FreeHandle(Odbc.SQL_HANDLE_DESC, desc);
            context.FreeHandle(Odbc.SQL_HANDLE_DESC, desc);
        }),
        new("free_dbc_with_live_desc", 1, "flex","portable", context =>
        {
            // A connection with a subsidiary descriptor cannot be freed: HY010.
            (_, IntPtr dbc) = Setup(context);
            context.AllocDesc(dbc);
            context.FreeHandle(Odbc.SQL_HANDLE_DBC, dbc, ["return", "sql_state"]);
        }),
        new("disconnect_with_live_desc", 1, "flex","portable", context =>
        {
            // SQLDisconnect drops the connection's descriptors. The dropped
            // handle must not be used afterwards (the reference says the Driver
            // Manager does not validate handles), so capture only the defined
            // behavior: disconnect succeeds while the descriptor is live.
            (_, IntPtr dbc) = Setup(context);
            context.AllocDesc(dbc);
            context.Disconnect(dbc);
        }),
        new("alloc_desc_from_env_parent", 1, "flex","dm", context =>
        {
            // SQL_HANDLE_DESC requires a connection handle as InputHandle; a
            // valid environment handle is rejected before the driver.
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, Odbc.SQL_OV_ODBC3, "setup");
            context.AllocDesc(
                env,
                "assert",
                ["return"],
                Odbc.SQL_HANDLE_ENV,
                "env");
        }),
        new("alloc_desc_from_null_parent", 1, "flex","dm", context =>
        {
            // A null InputHandle is rejected before the driver. (Passing a
            // freed connection handle is undefined per the reference and
            // access-violates in the Windows Driver Manager, so it cannot be
            // captured; see the descriptor test spec.)
            context.AllocDesc(
                IntPtr.Zero,
                "assert",
                ["return"],
                Odbc.SQL_HANDLE_DBC,
                "null");
        }),

        // SQLGetDescField and the implicit descriptor handles (ADR 0006). The
        // four implicit descriptors are statement-owned; SQLGetStmtAttr returns
        // a handle for each, and its output is named in the step args ("ard",
        // "apd", "ird", "ipd") so the replay runner can remember it.
        new("get_desc_field_alloc_type_implicit", 5, "flex","portable", context =>
        {
            // Every implicit descriptor reports SQL_DESC_ALLOC_AUTO, including
            // the IRD before the statement is prepared.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.GetDescFieldNumeric(
                ard, 0, Odbc.SQL_DESC_ALLOC_TYPE);
            context.GetDescFieldNumeric(
                apd, 0, Odbc.SQL_DESC_ALLOC_TYPE);
            context.GetDescFieldNumeric(
                ird, 0, Odbc.SQL_DESC_ALLOC_TYPE);
            context.GetDescFieldNumeric(
                ipd, 0, Odbc.SQL_DESC_ALLOC_TYPE);
        }),
        new("get_desc_field_alloc_type_explicit", 5, "flex","portable", context =>
        {
            // An explicitly allocated descriptor reports SQL_DESC_ALLOC_USER.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_ALLOC_TYPE);
        }),
        new("get_desc_field_header_defaults", 5, "flex","portable", context =>
        {
            // Application-descriptor headers default to COUNT 0, ARRAY_SIZE 1,
            // SQL_BIND_BY_COLUMN, and null pointer fields. The IPD header has
            // COUNT 0 and null status/rows-processed pointers.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.GetDescFieldNumeric(
                ard, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(
                ard, 0, Odbc.SQL_DESC_ARRAY_SIZE);
            context.GetDescFieldNumeric(
                ard, 0, Odbc.SQL_DESC_BIND_TYPE);
            context.GetDescFieldPointer(
                ard, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointer(
                ard, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.GetDescFieldNumeric(
                apd, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(
                apd, 0, Odbc.SQL_DESC_ARRAY_SIZE);
            context.GetDescFieldNumeric(
                apd, 0, Odbc.SQL_DESC_BIND_TYPE);
            context.GetDescFieldPointer(
                apd, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointer(
                apd, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.GetDescFieldNumeric(
                ipd, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldPointer(
                ipd, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointer(
                ipd, 0, Odbc.SQL_DESC_ROWS_PROCESSED_PTR,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_header_with_rec_number", 5, "flex","portable", context =>
        {
            // A header-field read with a RecNumber past the record count:
            // SQLSRV32 returns SQL_NO_DATA. The reference says RecNumber is
            // ignored for header fields; the spec records the conflict.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescFieldNumeric(
                ard, 7, Odbc.SQL_DESC_COUNT, ["return"]);
        }),
        new("get_desc_field_explicit_descriptor_empty", 5, "flex","portable", context =>
        {
            // An explicit descriptor starts with the application-descriptor
            // header defaults and no records; a record read past COUNT is
            // SQL_NO_DATA.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_ARRAY_SIZE);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_BIND_TYPE);
            context.GetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_CONCISE_TYPE, ["return", "sql_state"]);
            context.GetDescFieldCharacter(
                desc, 1, Odbc.SQL_DESC_NAME, match: ["return", "sql_state"]);
        }),
        new("get_desc_field_ird_metadata_after_execute", 5, "flex","portable", context =>
        {
            // The IRD record fields after SQLExecDirect open a cursor. Column 1
            // is customer_id INT.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_LENGTH);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_PRECISION);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_SCALE);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_DISPLAY_SIZE);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_NULLABLE);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_UNSIGNED);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_UPDATABLE);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_AUTO_UNIQUE_VALUE);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_NUM_PREC_RADIX);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_SEARCHABLE);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_FIXED_PREC_SCALE);
        }),
        new("get_desc_field_ird_names_after_execute", 5, "flex","portable", context =>
        {
            // Character IRD fields for customer_id after SQLExecDirect.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_NAME);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_LABEL);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_TYPE_NAME);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_LOCAL_TYPE_NAME);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_SCHEMA_NAME);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_CATALOG_NAME);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_TABLE_NAME);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_BASE_COLUMN_NAME);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_BASE_TABLE_NAME);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_LITERAL_PREFIX);
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_LITERAL_SUFFIX);
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_UNNAMED);
        }),
        new("get_desc_field_ird_after_prepare", 5, "flex","portable", context =>
        {
            // The reference returns SQL_NO_DATA for an IRD when the statement
            // is prepared but no cursor is open.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_CONCISE_TYPE);
        }),
        new("get_desc_field_ird_after_close_cursor", 5, "flex","portable", context =>
        {
            // Executed with the cursor closed: no open cursor, so the IRD
            // record read is SQL_NO_DATA.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.CloseCursor(stmt, role: "setup");
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_ird_before_prepare", 5, "flex","portable", context =>
        {
            // HY007: the IRD's statement was never prepared or executed.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_ard_binding_after_bind_col", 5, "flex","portable", context =>
        {
            // SQLBindCol fills ARD record 1: the C target, its octet length,
            // and the data/indicator/octet-length pointers.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescFieldNumeric(
                ard, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(
                ard, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(
                ard, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldPointer(
                ard, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(
                ard, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointer(
                ard, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("get_desc_field_ard_count_after_bind", 5, "flex","portable", context =>
        {
            // COUNT is the highest bound column; unbinding the last binding
            // lowers it back to 0.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescFieldNumeric(
                ard, 0, Odbc.SQL_DESC_COUNT);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32, nullTarget: true);
            context.GetDescFieldNumeric(
                ard, 0, Odbc.SQL_DESC_COUNT);
        }),
        new("get_desc_field_apd_binding_after_bind_param", 5, "flex","portable", context =>
        {
            // SQLBindParameter fills APD record 1: the C target, its octet
            // length, and the data/indicator/octet-length pointers.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.GetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldPointer(
                apd, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(
                apd, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointer(
                apd, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("get_desc_field_ipd_parameter_type_after_bind_param", 5, "flex","portable", context =>
        {
            // The IPD record mirrors an input parameter: COUNT 1 and
            // SQL_DESC_PARAMETER_TYPE SQL_PARAM_INPUT.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.GetDescFieldNumeric(
                ipd, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_PARAMETER_TYPE);
        }),
        new("get_desc_field_invalid_handle", 5, "flex","dm", context =>
        {
            // A null descriptor handle is SQL_INVALID_HANDLE; the Driver
            // Manager screens it before the driver. An unknown non-null handle
            // access-violates in the Windows Driver Manager and cannot be
            // captured (see the descriptor test spec); wrong-type has its own
            // scenario.
            context.GetDescFieldNumeric(
                IntPtr.Zero, 0, Odbc.SQL_DESC_COUNT, ["return", "sql_state"]);
        }),
        new("get_desc_field_wrong_handle_type", 5, "flex","dm", context =>
        {
            // A statement handle passed as SQLHDESC is SQL_INVALID_HANDLE in
            // the Driver Manager (the handle type does not match).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetDescFieldNumeric(
                stmt, 0, Odbc.SQL_DESC_COUNT,
                ["return", "sql_state"],
                handleName: "stmt");
        }),
        new("get_desc_field_negative_rec_number", 5, "flex","portable", context =>
        {
            // A negative RecNumber on a record field is 07009, checked before
            // the record is addressed.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescFieldNumeric(
                ard, -1, Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_bookmark_rec_number_ird", 5, "flex","portable", context =>
        {
            // RecNumber 0 addresses the bookmark record. With bookmarks off,
            // an IRD record field at record 0 is 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldNumeric(
                ird, 0, Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_unknown_field_identifier", 5, "flex","portable", context =>
        {
            // An identifier outside the ODBC-defined range is HY091. A bound
            // column gives the ARD a record at RecNumber 1 so the field check is
            // reached before the record-count check.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescFieldNumeric(
                ard, 1, 9999,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_negative_buffer_length", 5, "flex","portable", context =>
        {
            // A negative BufferLength on a character field is HY090.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_NAME,
                bufferLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_field_character_truncation", 5, "flex","portable", context =>
        {
            // A short character buffer truncates with 01004 while
            // StringLengthPtr reports the untruncated byte count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldCharacter(
                ird, 1, Odbc.SQL_DESC_TYPE_NAME,
                bufferLength: 4,
                match: ["return", "sql_state", "result"]);
        }),
        new("get_stmt_attr_implicit_descriptor_handles", 5, "flex","portable", context =>
        {
            // All four descriptor attributes are retrievable on a connected
            // statement before it is prepared or executed.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStmtAttrDescriptor(stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard");
            context.GetStmtAttrDescriptor(stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd");
            context.GetStmtAttrDescriptor(stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird");
            context.GetStmtAttrDescriptor(stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd");
        }),
        new("set_stmt_attr_implicit_descriptors_read_only", 5, "flex","portable", context =>
        {
            // The implicit row and parameter descriptors are read-only:
            // SQLSetStmtAttr on either is HY017.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttr(stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, IntPtr.Zero, "null");
            context.SetStmtAttr(stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, IntPtr.Zero, "null");
        }),
        new("set_stmt_attr_app_descriptor_assignment", 5, "flex","portable", context =>
        {
            // SQLSRV32 accepts an explicit descriptor for both
            // application-descriptor attributes. The ADR expected HYC00; the
            // spec records the conflict.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetStmtAttr(stmt, Odbc.SQL_ATTR_APP_ROW_DESC, desc, "desc");
            context.SetStmtAttr(stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, desc, "desc");
        }),
    ];
}
