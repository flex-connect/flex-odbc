namespace SqlServerBaseline;

internal static partial class Scenarios
{
    private const string SelectDescriptorColumns =
        "select customer_id, name, country, credit_limit, active, created_at, rating "
        + "from customers where 1 = 0";
    private const string SelectCustomerNameNoRows =
        "select name from customers where 1 = 0";
    private const string SelectDescriptorCustomerIds =
        "select customer_id from customers order by customer_id";
    private const string SelectCustomerNameByParameter =
        "select name from customers where customer_id = ?";
    // SQLExecDirectW is the only entrypoint that can carry these aliases: the
    // ANSI code page cannot encode U+1F600, so an ANSI statement would lose the
    // astral code point before the driver saw it.
    private const string SelectAliasedWideNameNoRows =
        "select name as [café\U0001F600] from customers where 1 = 0";
    private const string SelectEmojiFirstAliasNoRows =
        "select name as [\U0001F600ab] from customers where 1 = 0";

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
            // application-descriptor attributes; the spec specifies the
            // assignment and the revert rules.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetStmtAttr(stmt, Odbc.SQL_ATTR_APP_ROW_DESC, desc, "desc");
            context.SetStmtAttr(stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, desc, "desc");
        }),

        // SQLSetDescField: the write path over the same descriptor model. Every
        // write is observed by a following SQLGetDescField on the same handle.

        new("set_desc_field_explicit_header_round_trip", 5, "flex","portable", context =>
        {
            // Header fields written on an explicit descriptor read back from
            // the same handle.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT, 3);
            context.SetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_ARRAY_SIZE, 4);
            context.SetDescFieldNumeric(
                desc, 0, Odbc.SQL_DESC_BIND_TYPE, Odbc.SQL_BIND_BY_COLUMN);
            context.SetDescFieldPointer(desc, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.SetDescFieldPointer(desc, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_ARRAY_SIZE);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_BIND_TYPE);
            context.GetDescFieldPointer(desc, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointer(desc, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.SetDescFieldPointer(
                desc, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR, nullPointer: true);
            context.SetDescFieldPointer(
                desc, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR, nullPointer: true);
            context.GetDescFieldPointer(desc, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointer(desc, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
        }),
        new("set_desc_field_explicit_record_round_trip", 5, "flex","portable", context =>
        {
            // Type, octet length, and the three deferred binding pointers
            // written to record 1 read back from the same record.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR);
            context.SetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH, 32);
            context.SetDescFieldPointer(desc, 1, Odbc.SQL_DESC_DATA_PTR);
            context.SetDescFieldPointer(desc, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.SetDescFieldPointer(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldPointer(desc, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(desc, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointer(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("set_desc_field_explicit_count_growth", 5, "flex","portable", context =>
        {
            // Writing a record past SQL_DESC_COUNT grows the header count to
            // that record number.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 3, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(desc, 3, Odbc.SQL_DESC_CONCISE_TYPE);
        }),
        new("set_desc_field_negative_rec_number", 5, "flex","portable", context =>
        {
            // A negative RecNumber on an application-descriptor record field
            // is 07009.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, -1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_ipd_bookmark_rec_number", 5, "flex","portable", context =>
        {
            // Record 0 is the bookmark record; a record field on the IPD at
            // record 0 is 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldNumeric(
                ipd, 0, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_unknown_field_identifier", 5, "flex","portable", context =>
        {
            // An identifier outside the ODBC-defined range is HY091.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR);
            context.SetDescFieldNumeric(
                desc, 1, 9999, 0, match: ["return", "sql_state"]);
        }),
        new("set_desc_field_read_only_alloc_type", 5, "flex","portable", context =>
        {
            // SQL_DESC_ALLOC_TYPE is a read-only ODBC-defined field: HY091.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 0, Odbc.SQL_DESC_ALLOC_TYPE, Odbc.SQL_DESC_ALLOC_AUTO,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_ird_read_only", 5, "flex","portable", context =>
        {
            // The IRD is an implementation descriptor; setting a record field
            // other than the status/rows-processed pointers is rejected. The
            // reference says HY016; the capture pins SQLSRV32's answer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.SetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_ipd_name_character", 5, "flex","portable", context =>
        {
            // SQL_DESC_NAME is a character field on the IPD; BufferLength is
            // the encoded byte length and the write reads back.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldCharacter(
                ipd, 1, Odbc.SQL_DESC_NAME, "param",
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_numeric_ignores_buffer_length", 5, "flex","portable", context =>
        {
            // BufferLength is ignored for an integer-valued field.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_SLONG,
                bufferLength: -1);
            context.GetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_CONCISE_TYPE);
        }),
        new("set_desc_field_ard_pointers_after_bind_col", 5, "flex","portable", context =>
        {
            // The deferred binding pointers on the implicit ARD are writable
            // and land in the record SQLBindCol already populated.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.SetDescFieldPointer(ard, 1, Odbc.SQL_DESC_DATA_PTR);
            context.SetDescFieldPointer(ard, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.SetDescFieldPointer(ard, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
            context.GetDescFieldNumeric(ard, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldPointer(ard, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(ard, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointer(ard, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("set_desc_field_apd_octet_length_after_bind_param", 5, "flex","portable", context =>
        {
            // The implicit APD record populated by SQLBindParameter accepts a
            // new SQL_DESC_OCTET_LENGTH and reads it back.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_OCTET_LENGTH, 8);
            context.GetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_OCTET_LENGTH);
        }),
        new("set_desc_field_rows_processed_ptr_ird", 5, "flex","portable", context =>
        {
            // The reference classifies the IRD ROWS_PROCESSED_PTR as R/W, but
            // SQLSRV32 rejects any write to the IRD with HY016. The capture
            // pins the reference conflict.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.SetDescFieldPointer(
                ird, 0, Odbc.SQL_DESC_ROWS_PROCESSED_PTR,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_rows_processed_ptr_ipd", 5, "flex","portable", context =>
        {
            // SQLSRV32 accepts the IPD rows-processed pointer at record 1 and
            // reads it back. (Record 0 is rejected with 07009, unlike the
            // reference's "RecNumber is ignored for header fields".)
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldPointer(ipd, 1, Odbc.SQL_DESC_ROWS_PROCESSED_PTR);
            context.GetDescFieldPointer(ipd, 1, Odbc.SQL_DESC_ROWS_PROCESSED_PTR);
        }),
        new("set_desc_field_array_status_ptr_implicit", 5, "flex","portable", context =>
        {
            // SQL_DESC_ARRAY_STATUS_PTR is a writable header field on both
            // implicit implementation descriptors and reads back.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldPointer(
                ird, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointer(
                ird, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.SetDescFieldPointer(
                ipd, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointer(
                ipd, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
        }),
        new("set_desc_field_header_ignores_rec_number", 5, "flex","portable", context =>
        {
            // RecNumber is ignored for a header field: COUNT written with
            // record 7 is the header count.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(desc, 7, Odbc.SQL_DESC_COUNT, 2);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT);
        }),
        new("set_desc_field_negative_character_buffer_length", 5, "flex","portable", context =>
        {
            // A negative BufferLength on a character field is HY090. The
            // reference marks it Driver Manager; the capture's HY090 comes back
            // through the driver, and a direct-FFI caller must get it too.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldCharacter(
                ipd, 1, Odbc.SQL_DESC_NAME, "param",
                bufferLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_invalid_handle", 5, "flex","dm", context =>
        {
            // A null descriptor handle is SQL_INVALID_HANDLE (Driver Manager).
            context.SetDescFieldNumeric(
                IntPtr.Zero, 0, Odbc.SQL_DESC_COUNT, 1,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_wrong_handle_type", 5, "flex","dm", context =>
        {
            // A statement handle passed as SQLHDESC is SQL_INVALID_HANDLE.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetDescFieldNumeric(
                stmt, 0, Odbc.SQL_DESC_COUNT, 1,
                match: ["return", "sql_state"],
                handleName: "stmt");
        }),

        // SQLGetDescFieldW: the wide read path over the same descriptor model.
        // Character fields are UTF-16LE; the reference counts BufferLength and
        // StringLengthPtr in bytes for a Unicode value and requires an even
        // BufferLength. The aliased-column scenarios use SQLExecDirectW because
        // only UTF-16 statement text carries a non-BMP alias into the IRD.

        new("get_desc_field_w_ird_names_after_execute", 5, "flex","portable", context =>
        {
            // Wide character IRD reads after SQLExecDirectW: the alias carries a
            // BMP accent and an astral code point, so NAME/LABEL round-trip in
            // UTF-16LE and report a UTF-16 byte length.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirectW(stmt, SelectAliasedWideNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldCharacterW(ird, 1, Odbc.SQL_DESC_NAME);
            context.GetDescFieldCharacterW(ird, 1, Odbc.SQL_DESC_LABEL);
            context.GetDescFieldCharacterW(ird, 1, Odbc.SQL_DESC_TYPE_NAME);
            context.GetDescFieldCharacterW(ird, 1, Odbc.SQL_DESC_LOCAL_TYPE_NAME);
        }),
        new("get_desc_field_w_ird_metadata_after_execute", 5, "flex","portable", context =>
        {
            // Numeric IRD parity: SQLGetDescFieldW reads the same record fields
            // as the ANSI form and ignores BufferLength for an integer value.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_LENGTH);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_PRECISION);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_SCALE);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_DISPLAY_SIZE);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_NULLABLE);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_UNSIGNED);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_UPDATABLE);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_AUTO_UNIQUE_VALUE);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_NUM_PREC_RADIX);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_SEARCHABLE);
            context.GetDescFieldNumericW(ird, 1, Odbc.SQL_DESC_FIXED_PREC_SCALE);
        }),
        new("get_desc_field_w_ard_binding_after_bind_col", 5, "flex","portable", context =>
        {
            // Numeric and pointer ARD parity after SQLBindCol.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescFieldNumericW(ard, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumericW(ard, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumericW(ard, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldPointerW(ard, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointerW(ard, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointerW(ard, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("get_desc_field_w_header_defaults", 5, "flex","portable", context =>
        {
            // Header parity: application-descriptor defaults, the IPD header,
            // and the IPD SQL_DESC_ROWS_PROCESSED_PTR rejection (HY091).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.GetDescFieldNumericW(ard, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumericW(ard, 0, Odbc.SQL_DESC_ARRAY_SIZE);
            context.GetDescFieldNumericW(ard, 0, Odbc.SQL_DESC_BIND_TYPE);
            context.GetDescFieldPointerW(ard, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointerW(ard, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.GetDescFieldNumericW(apd, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumericW(apd, 0, Odbc.SQL_DESC_ARRAY_SIZE);
            context.GetDescFieldNumericW(apd, 0, Odbc.SQL_DESC_BIND_TYPE);
            context.GetDescFieldPointerW(apd, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointerW(apd, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.GetDescFieldNumericW(ipd, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldPointerW(ipd, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointerW(
                ipd, 0, Odbc.SQL_DESC_ROWS_PROCESSED_PTR,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_w_header_with_rec_number", 5, "flex","portable", context =>
        {
            // The captured out-of-range-before-header rule applies to the wide
            // form too: a header read with RecNumber past the count is
            // SQL_NO_DATA.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescFieldNumericW(
                ard, 7, Odbc.SQL_DESC_COUNT, ["return"]);
        }),
        new("get_desc_field_w_ird_before_prepare", 5, "flex","portable", context =>
        {
            // HY007: the IRD's statement was never prepared or executed.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldNumericW(
                ird, 1, Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_w_ird_after_close_cursor", 5, "flex","portable", context =>
        {
            // After SQLExecDirect and SQLCloseCursor there is no open cursor, so
            // the IRD record read is SQL_NO_DATA with HY007.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.CloseCursor(stmt, role: "setup");
            context.GetDescFieldNumericW(
                ird, 1, Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_w_negative_rec_number", 5, "flex","portable", context =>
        {
            // A negative RecNumber on a record field is 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescFieldNumericW(
                ard, -1, Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_w_bookmark_rec_number_ird", 5, "flex","portable", context =>
        {
            // RecNumber 0 on an IRD record field with bookmarks off is 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldNumericW(
                ird, 0, Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_w_unknown_field_identifier", 5, "flex","portable", context =>
        {
            // An unknown identifier on a populated ARD record is HY091. The
            // bound column gives record 1 so the field check is reached before
            // the record-count check.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescFieldNumericW(
                ard, 1, 9999,
                ["return", "sql_state"]);
        }),
        new("get_desc_field_w_negative_buffer_length", 5, "flex","portable", context =>
        {
            // A negative BufferLength on a character field is HY090.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldCharacterW(
                ird, 1, Odbc.SQL_DESC_NAME,
                bufferLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_field_w_odd_buffer_length", 5, "flex","portable", context =>
        {
            // The reference requires an even BufferLength for a Unicode value.
            // The capture pins what SQLSRV32/odbc32 do with an odd byte count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldCharacterW(
                ird, 1, Odbc.SQL_DESC_TYPE_NAME,
                bufferLength: 7,
                match: ["return", "sql_state", "result"]);
        }),
        new("get_desc_field_w_character_null_value_ptr", 5, "flex","portable", context =>
        {
            // A null ValuePtr still reports the untruncated UTF-16 byte count in
            // StringLengthPtr and writes no text.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldCharacterW(
                ird, 1, Odbc.SQL_DESC_TYPE_NAME,
                nullBuffer: true,
                match: ["return", "result"]);
        }),
        new("get_desc_field_w_character_truncation", 5, "flex","portable", context =>
        {
            // A short byte buffer truncates an ASCII field with 01004; the
            // recorded StringLengthPtr is the untruncated UTF-16 byte count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldCharacterW(
                ird, 1, Odbc.SQL_DESC_TYPE_NAME,
                bufferLength: 8,
                match: ["return", "sql_state", "result"]);
        }),
        new("get_desc_field_w_truncation_across_surrogate", 5, "flex","portable", context =>
        {
            // The IRD NAME is an astral-first alias. A 4-byte buffer can hold
            // only the high surrogate, so a pair-safe driver must drop it and
            // warn 01004; a byte-at-a-time write splits the pair (decoded as
            // U+FFFD). The capture pins which SQLSRV32 does.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirectW(stmt, SelectEmojiFirstAliasNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescFieldCharacterW(
                ird, 1, Odbc.SQL_DESC_NAME,
                bufferLength: 4,
                match: ["return", "sql_state", "result"]);
        }),

        // SQLSetDescFieldW: the wide write path over the same descriptor model.
        // The reference counts a character BufferLength in bytes and says a
        // wide form shares the ANSI field model, so integer and pointer fields
        // keep the value-in-ValuePtr/address-in-ValuePtr convention and ignore
        // BufferLength. IPD SQL_DESC_NAME is the only writable character field;
        // SQLSRV32 rejects it with HY092 (the ANSI conflict), so the character
        // success cases are uncapturable and remain explicit PENDING_REPLAY
        // entries whose expected outcomes follow the capture.

        new("set_desc_field_w_ipd_name_bmp_accent", 5, "flex","portable", context =>
        {
            // A wide IPD SQL_DESC_NAME carrying a BMP accent. "café" is four
            // UTF-16LE units; BufferLength is the byte length excluding the
            // terminator, so a units-based driver would read too few bytes.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldCharacterW(
                ipd, 1, Odbc.SQL_DESC_NAME, "café",
                bufferLength: 8,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_w_ipd_name_surrogate_pair", 5, "flex","portable", context =>
        {
            // A wide IPD SQL_DESC_NAME carrying an astral code point as a
            // UTF-16LE surrogate pair; BufferLength counts the UTF-16LE bytes
            // including the two-byte NUL terminator.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldCharacterW(
                ipd, 1, Odbc.SQL_DESC_NAME, "par\U0001F600am",
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_w_ipd_name_nts", 5, "flex","portable", context =>
        {
            // SQL_NTS tells the wide entrypoint the UTF-16LE text is
            // NUL-terminated; it is not a negative-length HY090.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldCharacterW(
                ipd, 1, Odbc.SQL_DESC_NAME, "param",
                bufferLength: Odbc.SQL_NTS,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_w_negative_character_buffer_length", 5, "flex","portable", context =>
        {
            // A negative BufferLength other than SQL_NTS on a character field
            // is HY090. The reference marks it Driver Manager; the capture's
            // HY090 comes back through the driver, and a direct-FFI caller must
            // get it too.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldCharacterW(
                ipd, 1, Odbc.SQL_DESC_NAME, "param",
                bufferLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_w_odd_character_buffer_length", 5, "flex","portable", context =>
        {
            // The SQLSetDescField reference defines no even-length rule for a
            // wide character BufferLength (unlike SQLGetDescFieldW), so the
            // capture pins what SQLSRV32/odbc32 do with an odd byte count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldCharacterW(
                ipd, 1, Odbc.SQL_DESC_NAME, "param",
                bufferLength: 7,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_w_character_buffer_length_includes_terminator", 5, "flex","portable", context =>
        {
            // BufferLength counts the UTF-16LE bytes including the two-byte NUL
            // terminator: "ab" is 4 content bytes plus 2 terminator bytes.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldCharacterW(
                ipd, 1, Odbc.SQL_DESC_NAME, "ab",
                bufferLength: 6,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_w_explicit_header_round_trip", 5, "flex","portable", context =>
        {
            // Header fields written through SQLSetDescFieldW read back through
            // SQLGetDescFieldW on the same explicit descriptor.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumericW(desc, 0, Odbc.SQL_DESC_COUNT, 3);
            context.SetDescFieldNumericW(desc, 0, Odbc.SQL_DESC_ARRAY_SIZE, 4);
            context.SetDescFieldNumericW(
                desc, 0, Odbc.SQL_DESC_BIND_TYPE, Odbc.SQL_BIND_BY_COLUMN);
            context.SetDescFieldPointerW(desc, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.SetDescFieldPointerW(desc, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.GetDescFieldNumericW(desc, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumericW(desc, 0, Odbc.SQL_DESC_ARRAY_SIZE);
            context.GetDescFieldNumericW(desc, 0, Odbc.SQL_DESC_BIND_TYPE);
            context.GetDescFieldPointerW(desc, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointerW(desc, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.SetDescFieldPointerW(
                desc, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR, nullPointer: true);
            context.SetDescFieldPointerW(
                desc, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR, nullPointer: true);
            context.GetDescFieldPointerW(desc, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointerW(desc, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
        }),
        new("set_desc_field_w_explicit_record_round_trip", 5, "flex","portable", context =>
        {
            // Integer and pointer record fields written through
            // SQLSetDescFieldW read back through SQLGetDescFieldW; CONCISE_TYPE
            // also sets TYPE.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumericW(
                desc, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR);
            context.SetDescFieldNumericW(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH, 32);
            context.SetDescFieldPointerW(desc, 1, Odbc.SQL_DESC_DATA_PTR);
            context.SetDescFieldPointerW(desc, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.SetDescFieldPointerW(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
            context.GetDescFieldNumericW(desc, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumericW(desc, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumericW(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldPointerW(desc, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointerW(desc, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointerW(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("set_desc_field_w_numeric_ignores_buffer_length", 5, "flex","portable", context =>
        {
            // An integer field's value travels in ValuePtr itself and
            // BufferLength is ignored, even through the wide entrypoint.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetDescFieldNumericW(
                apd, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_SLONG,
                bufferLength: -1);
            context.GetDescFieldNumericW(apd, 1, Odbc.SQL_DESC_CONCISE_TYPE);
        }),
        new("set_desc_field_w_negative_rec_number", 5, "flex","portable", context =>
        {
            // A negative RecNumber on an application-descriptor record field
            // is 07009 through the wide entrypoint too.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumericW(
                desc, -1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_w_read_only_alloc_type", 5, "flex","portable", context =>
        {
            // SQL_DESC_ALLOC_TYPE is a read-only ODBC-defined field: HY091.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumericW(
                desc, 0, Odbc.SQL_DESC_ALLOC_TYPE, Odbc.SQL_DESC_ALLOC_AUTO,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_w_ird_read_only", 5, "flex","portable", context =>
        {
            // The IRD is an implementation descriptor; setting a record field
            // other than the status/rows-processed pointers is HY016.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.SetDescFieldNumericW(
                ird, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_w_invalid_handle", 5, "flex","dm", context =>
        {
            // A null descriptor handle is SQL_INVALID_HANDLE (Driver Manager).
            context.SetDescFieldNumericW(
                IntPtr.Zero, 0, Odbc.SQL_DESC_COUNT, 1,
                match: ["return", "sql_state"]);
        }),

        // SQLCopyDesc: copy every field except SQL_DESC_ALLOC_TYPE from a source
        // handle to a target application descriptor or IPD. Copied state is
        // observed through SQLGetDescField on the target. An invalid source
        // returns SQL_INVALID_HANDLE with no SQLSTATE, and a failed copy aborts
        // with the target contents undefined, so error scenarios read no target
        // field.

        new("copy_desc_explicit_to_explicit_round_trip", 5, "flex","portable", context =>
        {
            // Header and record fields copied from one explicit descriptor to
            // another overwrite the target's pre-set values, while the target's
            // SQL_DESC_ALLOC_TYPE stays SQL_DESC_ALLOC_USER.
            (_, IntPtr dbc) = Setup(context);
            IntPtr source = context.AllocDesc(dbc, name: "src");
            IntPtr target = context.AllocDesc(dbc, name: "dst");
            context.SetDescFieldNumeric(source, 0, Odbc.SQL_DESC_COUNT, 2);
            context.SetDescFieldNumeric(source, 0, Odbc.SQL_DESC_ARRAY_SIZE, 4);
            context.SetDescFieldNumeric(
                source, 0, Odbc.SQL_DESC_BIND_TYPE, Odbc.SQL_BIND_BY_COLUMN);
            context.SetDescFieldPointer(source, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.SetDescFieldPointer(source, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.SetDescFieldNumeric(
                source, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_CHAR);
            context.SetDescFieldNumeric(source, 1, Odbc.SQL_DESC_OCTET_LENGTH, 32);
            context.SetDescFieldPointer(source, 1, Odbc.SQL_DESC_DATA_PTR);
            context.SetDescFieldPointer(source, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.SetDescFieldPointer(source, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
            context.SetDescFieldNumeric(target, 0, Odbc.SQL_DESC_COUNT, 1);
            context.SetDescFieldNumeric(target, 0, Odbc.SQL_DESC_ARRAY_SIZE, 7);
            context.SetDescFieldNumeric(
                target, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_SLONG);
            context.SetDescFieldNumeric(target, 1, Odbc.SQL_DESC_OCTET_LENGTH, 4);
            context.CopyDesc(source, target);
            context.GetDescFieldNumeric(target, 0, Odbc.SQL_DESC_ALLOC_TYPE);
            context.GetDescFieldNumeric(target, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(target, 0, Odbc.SQL_DESC_ARRAY_SIZE);
            context.GetDescFieldNumeric(target, 0, Odbc.SQL_DESC_BIND_TYPE);
            context.GetDescFieldPointer(target, 0, Odbc.SQL_DESC_ARRAY_STATUS_PTR);
            context.GetDescFieldPointer(target, 0, Odbc.SQL_DESC_BIND_OFFSET_PTR);
            context.GetDescFieldNumeric(target, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(target, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(target, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldPointer(target, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(target, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointer(target, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("copy_desc_ard_to_apd", 5, "flex","portable", context =>
        {
            // The ARD record populated by SQLBindCol copies to the APD of the
            // same statement.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.CopyDesc(ard, apd);
            context.GetDescFieldNumeric(apd, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldPointer(apd, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(apd, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointer(apd, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("copy_desc_ird_to_ipd_after_execute", 5, "flex","portable", context =>
        {
            // The executed statement's populated IRD copies to its IPD: the
            // record carries the result column's SQL type and octet length.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.CopyDesc(ird, ipd);
            context.GetDescFieldNumeric(ipd, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_OCTET_LENGTH);
        }),
        new("copy_desc_ard_to_explicit_descriptor", 5, "flex","portable", context =>
        {
            // An explicitly allocated application descriptor is a valid copy
            // target for the implicit ARD.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr target = context.AllocDesc(dbc);
            context.CopyDesc(ard, target);
            context.GetDescFieldNumeric(target, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(target, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(target, 1, Odbc.SQL_DESC_OCTET_LENGTH);
        }),
        new("copy_desc_source_ird_before_prepare", 5, "flex","portable", context =>
        {
            // A source IRD whose statement was never prepared or executed is
            // HY007; the call aborts and the target contents are undefined, so
            // no target field is read.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            IntPtr target = context.AllocDesc(dbc);
            context.CopyDesc(ird, target, ["return", "sql_state"]);
        }),
        new("copy_desc_source_ird_after_prepare", 5, "flex","portable", context =>
        {
            // Fields may be copied from an IRD once the statement is prepared;
            // the prepared result column reaches the explicit target.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            IntPtr target = context.AllocDesc(dbc);
            context.CopyDesc(ird, target);
            context.GetDescFieldNumeric(target, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(target, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(target, 1, Odbc.SQL_DESC_TYPE);
        }),
        new("copy_desc_source_ipd_before_prepare", 5, "flex","portable", context =>
        {
            // Fields may be copied from an IPD whether or not the statement is
            // prepared; SQLBindParameter populates the source IPD without a
            // prepare and the target IPD reads back its count and parameter
            // type.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr sourceIpd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            IntPtr targetStmt = context.AllocExtraStmt(dbc, "stmt2");
            IntPtr targetIpd = context.GetStmtAttrDescriptor(
                targetStmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd2", "setup");
            context.CopyDesc(sourceIpd, targetIpd);
            context.GetDescFieldNumeric(targetIpd, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(
                targetIpd, 1, Odbc.SQL_DESC_PARAMETER_TYPE);
        }),
        new("copy_desc_target_ird", 5, "flex","portable", context =>
        {
            // An IRD cannot be a copy target: HY016. The target contents are
            // undefined, so no field is read.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            IntPtr source = context.AllocDesc(dbc);
            context.CopyDesc(source, ird, ["return", "sql_state"]);
        }),
        new("copy_desc_null_source", 5, "flex","dm", context =>
        {
            // A null source descriptor handle is SQL_INVALID_HANDLE with no
            // SQLSTATE; the Driver Manager screens it.
            (_, IntPtr dbc) = Setup(context);
            IntPtr target = context.AllocDesc(dbc);
            context.CopyDesc(
                IntPtr.Zero, target,
                ["return", "sql_state"],
                sourceName: "null");
        }),
        new("copy_desc_null_target", 5, "flex","dm", context =>
        {
            // A null target descriptor handle is SQL_INVALID_HANDLE.
            (_, IntPtr dbc) = Setup(context);
            IntPtr source = context.AllocDesc(dbc);
            context.CopyDesc(
                source, IntPtr.Zero,
                ["return", "sql_state"],
                targetName: "null");
        }),
        new("copy_desc_wrong_handle_type", 5, "flex","dm", context =>
        {
            // A statement handle passed as the source SQLHDESC is
            // SQL_INVALID_HANDLE; the Driver Manager checks the handle type.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr target = context.AllocDesc(dbc);
            context.CopyDesc(
                stmt, target,
                ["return", "sql_state"],
                sourceName: "stmt");
        }),
        new("copy_desc_stale_source", 5, "flex","dm", context =>
        {
            // A freed descriptor handle used as the source is
            // SQL_INVALID_HANDLE. The target is allocated before the free so
            // the driver cannot reuse the stale value.
            (_, IntPtr dbc) = Setup(context);
            IntPtr source = context.AllocDesc(dbc, name: "src");
            IntPtr target = context.AllocDesc(dbc, name: "dst");
            context.FreeHandle(Odbc.SQL_HANDLE_DESC, source);
            context.CopyDesc(
                source, target,
                ["return", "sql_state"],
                sourceName: "stale");
        }),
        new("copy_desc_stale_target", 5, "flex","dm", context =>
        {
            // A freed descriptor handle used as the target is
            // SQL_INVALID_HANDLE.
            (_, IntPtr dbc) = Setup(context);
            IntPtr source = context.AllocDesc(dbc, name: "src");
            IntPtr target = context.AllocDesc(dbc, name: "dst");
            context.FreeHandle(Odbc.SQL_HANDLE_DESC, target);
            context.CopyDesc(
                source, target,
                ["return", "sql_state"],
                targetName: "stale");
        }),
        new("copy_desc_apd_to_ipd_data_ptr_inconsistent", 5, "flex","portable", context =>
        {
            // The source APD record's effective DATA_PTR travels with the copy.
            // On an APD the record is a valid C description (SQL_C_SLONG, the
            // 4-byte fixed size); on the IPD target -16 is not a valid SQL
            // type, so the reference's target consistency check returns HY021
            // and aborts the copy. SQLSRV32 accepts the copy and copies the
            // record fields (the documented capture deviation).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_SLONG);
            context.SetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_OCTET_LENGTH, 4);
            context.SetDescFieldPointer(apd, 1, Odbc.SQL_DESC_DATA_PTR);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.CopyDesc(apd, ipd, ["return", "sql_state"]);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_OCTET_LENGTH);
        }),
        new("copy_desc_apd_to_ipd_data_ptr_consistent", 5, "flex","portable", context =>
        {
            // SQL_C_BIT (-7) is also SQL_BIT, and OCTET_LENGTH 1 is the fixed
            // size for both, so an APD record with DATA_PTR passes the target
            // consistency check in either descriptor role. This pins that the
            // check does not reject a cross-kind copy that is valid on both
            // sides.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_BIT);
            context.SetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_OCTET_LENGTH, 1);
            context.SetDescFieldPointer(apd, 1, Odbc.SQL_DESC_DATA_PTR);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.CopyDesc(apd, ipd, ["return", "sql_state"]);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_OCTET_LENGTH);
        }),
        new("copy_desc_ard_to_apd_executes_parameter", 5, "flex","portable", context =>
        {
            // The reference's row-to-parameter use case: stmt2 fetches customer
            // ids into its ARD buffers, and a copy of stmt2's ARD record to
            // stmt1's APD makes the copied buffer the executable parameter.
            // SQLBindParameter ran first and its value buffer holds 1, so a
            // result of "Carol" (customer_id 3) proves SQLExecute used the
            // copied buffer, not the pre-copy binding.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc, "stmt2");
            context.ExecDirect(
                stmt2, SelectDescriptorCustomerIds, role: "setup", handle: "stmt2");
            context.BindCol(stmt2, 1, Odbc.SQL_C_SLONG, 4);
            context.Fetch(stmt2, match: ["return", "result"], handle: "stmt2");
            context.Fetch(stmt2, match: ["return", "result"], handle: "stmt2");
            context.Fetch(stmt2, match: ["return", "result"], handle: "stmt2");
            // SQL Server has one active statement per connection (no MARS), so
            // close the source cursor before executing on stmt1. SQLCloseCursor
            // keeps the ARD bindings and the fetched buffer value (the captured
            // "closest accepted shape": SQLSRV32 rejects the execute otherwise
            // with HY000 "Connection is busy with results for another hstmt").
            context.CloseCursor(stmt2, role: "setup");
            context.Prepare(stmt, SelectCustomerNameByParameter, role: "setup");
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                role: "setup", initialValue: 1);
            IntPtr ard2 = context.GetStmtAttrDescriptor(
                stmt2, Odbc.SQL_ATTR_APP_ROW_DESC, "ard2", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.CopyDesc(ard2, apd, ["return", "sql_state"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
            // Position the cursor on the only result row before SQLGetData.
            context.Fetch(stmt, role: "setup");
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 16, ["return", "result"]);
        }),

        // SQLGetDescRec: the seven record fields (NAME, TYPE,
        // DATETIME_INTERVAL_CODE, OCTET_LENGTH, PRECISION, SCALE, NULLABLE) in
        // one call. A null output pointer suppresses that field (reference);
        // the scenarios read only the fields the reference defines for the
        // descriptor type and assert SQL_SUCCESS for the undefined ones. The
        // captured SQL_DESC_LENGTH values on the IRD become explicit pending
        // entries: the host returns SQL_DESC_OCTET_LENGTH as the reference
        // requires, matching SQLGetDescField (spec conflict 1).

        new("get_desc_rec_ird_after_prepare", 5, "flex","portable", context =>
        {
            // SQL_DESC_NAME/TYPE/DATETIME_INTERVAL_CODE/OCTET_LENGTH/PRECISION/
            // SCALE/NULLABLE for record 1 (customer_id INT NOT NULL) after
            // SQLPrepare. SQLSRV32 fills the IRD from prepare alone. LengthPtr
            // returns the captured SQL_DESC_LENGTH value (10) on the IRD while
            // the reference maps LengthPtr to SQL_DESC_OCTET_LENGTH, which the
            // host reports as 4 (spec conflict 1).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(ird, 1);
        }),
        new("get_desc_rec_ird_after_execute", 5, "flex","portable", context =>
        {
            // The same record 1 fields after SQLExecDirect opens a cursor.
            // LengthPtr returns the captured SQL_DESC_LENGTH value (10) on the
            // IRD while the reference maps LengthPtr to SQL_DESC_OCTET_LENGTH,
            // which the host reports as 4 (spec conflict 1).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(ird, 1);
        }),
        new("get_desc_rec_ird_datetime_subtype", 5, "flex","portable", context =>
        {
            // Record 6 is created_at DATETIME: SubTypePtr carries
            // SQL_DESC_DATETIME_INTERVAL_CODE (SQL_CODE_TIMESTAMP). LengthPtr
            // returns the captured SQL_DESC_LENGTH value (23) on the IRD while
            // the reference maps LengthPtr to SQL_DESC_OCTET_LENGTH, which the
            // host reports as 16 (spec conflict 1).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(ird, 6);
        }),
        new("get_desc_rec_ard_after_bind_col", 5, "flex","portable", context =>
        {
            // SQLBindCol fills ARD record 1 with the C type and its octet
            // length. NAME/PRECISION/SCALE/NULLABLE are undefined for an ARD,
            // so those output pointers are null.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescRec(
                ard, 1,
                nullName: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_apd_after_bind_param", 5, "flex","portable", context =>
        {
            // SQLBindParameter fills APD record 1 with the C type and its
            // octet length; the other record fields are undefined for an APD.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.GetDescRec(
                apd, 1,
                nullName: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_explicit_round_trip", 5, "flex","portable", context =>
        {
            // An explicit descriptor does not yet have a descriptor type, so
            // SQLSRV32 rejects the implementation-only record fields NAME and
            // NULLABLE with HY091. The application fields that the landed
            // SQLSetDescField model writes round trip: CONCISE_TYPE also sets
            // TYPE and DATETIME_INTERVAL_CODE, and the type defaults supply
            // PRECISION/SCALE.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_INTEGER);
            context.SetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_OCTET_LENGTH, 4);
            context.GetDescRec(
                desc, 1,
                nullName: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_explicit_defaults", 5, "flex","portable", context =>
        {
            // Record 2 is inside SQL_DESC_COUNT but was never written. The
            // reference reports default values for an application descriptor
            // (SQL_DESC_TYPE is SQL_C_DEFAULT); fields with no default are
            // undefined, so only TypePtr is read.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT, 2);
            context.GetDescRec(
                desc, 2,
                nullName: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_name_truncation", 5, "flex","portable", context =>
        {
            // BufferLength 4 on NAME "customer_id" truncates the text to three
            // characters plus the NUL and reports the untruncated 11-character
            // count with SQL_SUCCESS_WITH_INFO/01004.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(
                ird, 1,
                bufferLength: 4,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state", "result"]);
        }),
        new("get_desc_rec_null_output_pointers", 5, "flex","portable", context =>
        {
            // Every output pointer is null: the call returns SQL_SUCCESS and
            // writes nothing.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(
                ird, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_null_name_returns_length", 5, "flex","portable", context =>
        {
            // A null Name pointer suppresses the text but StringLengthPtr still
            // reports the untruncated character count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(
                ird, 1,
                nullName: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_undefined_application_fields", 5, "flex","portable", context =>
        {
            // NAME and NULLABLE are undefined for ARD and APD records, but the
            // reference returns SQL_SUCCESS with an undefined value.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            string[] returnOnly = ["return"];
            context.GetDescRec(
                ard, 1,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                match: returnOnly);
            context.GetDescRec(
                apd, 1,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                match: returnOnly);
        }),
        new("get_desc_rec_bookmark_rec_number_ird", 5, "flex","portable", context =>
        {
            // RecNumber 0 is the bookmark record; with bookmarks off an IRD
            // record field at record 0 is 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(
                ird, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_bookmark_rec_number_ipd", 5, "flex","portable", context =>
        {
            // A record field on the IPD at the bookmark record is 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.GetDescRec(
                ipd, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_bookmark_rec_number_application", 5, "flex","portable", context =>
        {
            // RecNumber 0 on the application descriptors and on an explicit
            // descriptor: a populated ARD/APD has a record 0 addressable as
            // the bookmark record, so the capture pins the answer.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr desc = context.AllocDesc(dbc);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            string[] probe = ["return", "sql_state"];
            context.GetDescRec(
                ard, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: probe);
            context.GetDescRec(
                apd, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: probe);
            context.GetDescRec(
                desc, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: probe);
        }),
        new("get_desc_rec_negative_rec_number", 5, "flex","portable", context =>
        {
            // A negative RecNumber is 07009.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.GetDescRec(
                desc, -1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_past_count", 5, "flex","portable", context =>
        {
            // RecNumber greater than SQL_DESC_COUNT is SQL_NO_DATA: an empty
            // explicit descriptor (count 0) and an executed IRD (count 1,
            // asked for record 8).
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(
                desc, 5,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return"]);
            context.GetDescRec(
                ird, 8,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return"]);
        }),
        new("get_desc_rec_ird_before_prepare", 5, "flex","portable", context =>
        {
            // The IRD's statement was never prepared or executed: the capture
            // returns SQL_NO_DATA and posts no SQLSTATE. The reference's HY007
            // rule is the host behavior (spec conflict 2).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(
                ird, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_ird_after_close_cursor", 5, "flex","portable", context =>
        {
            // A directly executed statement returns to idle on SQLCloseCursor,
            // so the IRD record read is SQL_NO_DATA; the capture posts no
            // SQLSTATE, and the reference's HY007 rule is the host behavior
            // (spec conflict 2).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.CloseCursor(stmt, role: "setup");
            context.GetDescRec(
                ird, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_ird_after_prepared_close_cursor", 5, "flex","portable", context =>
        {
            // Closing an executed prepared statement's cursor restores the
            // prepared IRD, so the record fields are available again. LengthPtr
            // returns the captured SQL_DESC_LENGTH value (10) on the IRD while
            // the reference maps LengthPtr to SQL_DESC_OCTET_LENGTH, which the
            // host reports as 4 (spec conflict 1).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectDescriptorColumns, role: "setup");
            context.Execute(stmt, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.CloseCursor(stmt, role: "setup");
            context.GetDescRec(ird, 1);
        }),
        new("get_desc_rec_negative_buffer_length", 5, "flex","portable", context =>
        {
            // A negative BufferLength on the character field: the capture
            // returns SQL_ERROR/HY009. The reference states no rule; the host
            // follows the SQLGetDescField parity rule and returns HY090 (spec
            // conflict 3).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(
                ird, 1,
                bufferLength: -1,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_zero_buffer_length", 5, "flex","portable", context =>
        {
            // BufferLength 0: no text is written but StringLengthPtr still
            // reports the count (the reference's truncation rule at its edge).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRec(
                ird, 1,
                bufferLength: 0,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state", "result"]);
        }),
        new("get_desc_rec_invalid_handle", 5, "flex","dm", context =>
        {
            // A null descriptor handle is SQL_INVALID_HANDLE (Driver Manager).
            context.GetDescRec(
                IntPtr.Zero, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_wrong_handle_type", 5, "flex","dm", context =>
        {
            // A statement handle passed as SQLHDESC is SQL_INVALID_HANDLE.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetDescRec(
                stmt, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"],
                handleName: "stmt");
        }),

        // SQLGetDescRecW: the wide form of the seven record fields. Name is
        // UTF-16LE and BufferLength is passed through unchanged, so the
        // capture measures the wide byte-vs-SQLWCHAR-unit rule. The numeric
        // fields, bookmark rules, record-count rules, and diagnostics mirror
        // the landed ANSI scenarios; the aliased scenarios use SQLExecDirectW
        // because only UTF-16 statement text carries a non-BMP alias into the
        // IRD.

        new("get_desc_rec_w_ird_names_after_execute", 5, "flex","portable", context =>
        {
            // Wide IRD NAME after SQLExecDirectW. The alias "café😀" has a BMP
            // accent and an astral code point, so the name round-trips through
            // UTF-16LE and StringLengthPtr pins whether the wide form counts
            // bytes or SQLWCHAR units.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirectW(stmt, SelectAliasedWideNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 1,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_w_ird_metadata_after_execute", 5, "flex","portable", context =>
        {
            // Numeric IRD record parity through the wide form. NAME is read as
            // an ASCII "customer_id" and the six numeric outputs match the ANSI
            // scenario (LengthPtr is the captured SQL_DESC_LENGTH on the IRD).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(ird, 1);
        }),
        new("get_desc_rec_w_ird_datetime_subtype", 5, "flex","portable", context =>
        {
            // Record 6 (created_at DATETIME) through the wide form: TypePtr
            // SQL_DATETIME (9) and SubTypePtr SQL_CODE_TIMESTAMP (3).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(ird, 6);
        }),
        new("get_desc_rec_w_ard_after_bind_col", 5, "flex","portable", context =>
        {
            // Wide ARD record parity after SQLBindCol(SQL_C_CHAR, 32): TYPE 1,
            // DATETIME_INTERVAL_CODE 0, OCTET_LENGTH 32. NAME/PRECISION/SCALE/
            // NULLABLE are undefined for an ARD, so those pointers are null.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.GetDescRecW(
                ard, 1,
                nullName: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_w_apd_after_bind_param", 5, "flex","portable", context =>
        {
            // Wide APD record parity after SQLBindParameter(SQL_C_SLONG):
            // TYPE -16, DATETIME_INTERVAL_CODE 0, OCTET_LENGTH 4.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.GetDescRecW(
                apd, 1,
                nullName: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_w_explicit_round_trip", 5, "flex","portable", context =>
        {
            // The application fields written with SQLSetDescField round trip
            // through the wide form: CONCISE_TYPE also sets TYPE, and
            // OCTET_LENGTH reads back in LengthPtr.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_INTEGER);
            context.SetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_OCTET_LENGTH, 4);
            context.GetDescRecW(
                desc, 1,
                nullName: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_w_explicit_defaults", 5, "flex","portable", context =>
        {
            // Record 2 is inside SQL_DESC_COUNT but was never written; the
            // application default TypePtr is SQL_C_DEFAULT (99). Fields with no
            // default are undefined, so only TypePtr is read.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT, 2);
            context.GetDescRecW(
                desc, 2,
                nullName: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_w_name_truncation", 5, "flex","portable", context =>
        {
            // BufferLength 4 on the wide NAME "customer_id". The captured text
            // and StringLengthPtr pin the wide truncation unit (bytes vs
            // SQLWCHAR units) and the 01004 warning.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 1,
                bufferLength: 4,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state", "result"]);
        }),
        new("get_desc_rec_w_null_output_pointers", 5, "flex","portable", context =>
        {
            // Every output pointer is null: SQL_SUCCESS and nothing written.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_w_null_name_returns_length", 5, "flex","portable", context =>
        {
            // A null Name suppresses the text but StringLengthPtr still reports
            // the untruncated wide length (bytes or units, as measured).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 1,
                nullName: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true);
        }),
        new("get_desc_rec_w_undefined_application_fields", 5, "flex","portable", context =>
        {
            // NAME and NULLABLE are undefined for ARD and APD records but the
            // wide form returns SQL_SUCCESS, like the ANSI form.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            string[] returnOnly = ["return"];
            context.GetDescRecW(
                ard, 1,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                match: returnOnly);
            context.GetDescRecW(
                apd, 1,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                match: returnOnly);
        }),
        new("get_desc_rec_w_bookmark_rec_number_ird", 5, "flex","portable", context =>
        {
            // RecNumber 0 on the IRD with bookmarks off is SQL_ERROR/07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_w_bookmark_rec_number_ipd", 5, "flex","portable", context =>
        {
            // A record field on the IPD at the bookmark record is 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.GetDescRecW(
                ipd, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_w_bookmark_rec_number_application", 5, "flex","portable", context =>
        {
            // RecNumber 0 on the populated ARD and APD is 07009; on an explicit
            // descriptor whose SQL_DESC_COUNT is 0 it is SQL_SUCCESS (the
            // capture extends the reference's bookmark rejection to the
            // application descriptors).
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr desc = context.AllocDesc(dbc);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            string[] probe = ["return", "sql_state"];
            context.GetDescRecW(
                ard, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: probe);
            context.GetDescRecW(
                apd, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: probe);
            context.GetDescRecW(
                desc, 0,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: probe);
        }),
        new("get_desc_rec_w_negative_rec_number", 5, "flex","portable", context =>
        {
            // A negative RecNumber is 07009.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.GetDescRecW(
                desc, -1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_w_past_count", 5, "flex","portable", context =>
        {
            // RecNumber greater than SQL_DESC_COUNT is SQL_NO_DATA: an empty
            // explicit descriptor (count 0) and an executed IRD (asked for
            // record 8).
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                desc, 5,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return"]);
            context.GetDescRecW(
                ird, 8,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return"]);
        }),
        new("get_desc_rec_w_ird_before_prepare", 5, "flex","portable", context =>
        {
            // The IRD's statement was never prepared or executed: the capture
            // returns SQL_NO_DATA and posts no SQLSTATE. The host returns HY007
            // per the reference and the ANSI SQLGetDescRec rule.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_w_ird_after_close_cursor", 5, "flex","portable", context =>
        {
            // A directly executed statement returns to idle on SQLCloseCursor,
            // so the IRD record read is SQL_NO_DATA with no captured SQLSTATE;
            // the host returns HY007 per the reference and ANSI parity.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.CloseCursor(stmt, role: "setup");
            context.GetDescRecW(
                ird, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_w_ird_after_prepared_close_cursor", 5, "flex","portable", context =>
        {
            // Closing an executed prepared statement's cursor restores the
            // prepared IRD, so the wide record read succeeds; LengthPtr is the
            // captured SQL_DESC_LENGTH (the ANSI conflict) and becomes an
            // explicit pending entry once the wide replay arm lands.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectDescriptorColumns, role: "setup");
            context.Execute(stmt, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.CloseCursor(stmt, role: "setup");
            context.GetDescRecW(ird, 1);
        }),
        new("get_desc_rec_w_negative_buffer_length", 5, "flex","portable", context =>
        {
            // A negative BufferLength on the wide NAME: the capture pins the
            // answer (the ANSI capture is HY009); the host follows the
            // SQLGetDescField parity rule and returns HY090.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 1,
                bufferLength: -1,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_w_zero_buffer_length", 5, "flex","portable", context =>
        {
            // BufferLength 0 writes no text but StringLengthPtr still reports
            // the untruncated wide length with 01004.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 1,
                bufferLength: 0,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state", "result"]);
        }),
        new("get_desc_rec_w_odd_buffer_length", 5, "flex","portable", context =>
        {
            // An odd BufferLength (7) on the wide NAME: the reference page has
            // no even-length rule, so the capture pins how SQLSRV32/odbc32
            // truncate and whether the length is a byte or unit count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDescriptorColumns, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 1,
                bufferLength: 7,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state", "result"]);
        }),
        new("get_desc_rec_w_truncation_across_surrogate", 5, "flex","portable", context =>
        {
            // The IRD NAME is the astral-first alias "😀ab" (four SQLWCHAR
            // units). BufferLength 2 truncates to one unit, which is the high
            // surrogate of the astral pair. The capture pins whether the wide
            // form splits the pair at a unit boundary (the SQLGetDescFieldW
            // precedent) or drops it pair-safely.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirectW(stmt, SelectEmojiFirstAliasNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.GetDescRecW(
                ird, 1,
                bufferLength: 2,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state", "result"]);
        }),
        new("get_desc_rec_w_invalid_handle", 5, "flex","dm", context =>
        {
            // A null descriptor handle is SQL_INVALID_HANDLE (Driver Manager).
            context.GetDescRecW(
                IntPtr.Zero, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"]);
        }),
        new("get_desc_rec_w_wrong_handle_type", 5, "flex","dm", context =>
        {
            // A statement handle passed as SQLHDESC is SQL_INVALID_HANDLE.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetDescRecW(
                stmt, 1,
                nullName: true,
                nullStringLength: true,
                nullType: true,
                nullSubType: true,
                nullLength: true,
                nullPrecision: true,
                nullScale: true,
                nullNullable: true,
                match: ["return", "sql_state"],
                handleName: "stmt");
        }),

        // SQLSetDescRec: the record-write path over the same descriptor model.
        // Each write is observed by a following SQLGetDescField on the same
        // record.

        new("set_desc_rec_explicit_record_round_trip", 5, "flex","portable", context =>
        {
            // Type, octet length, precision, scale, and the three deferred
            // pointers written in one call read back from the same explicit
            // descriptor record. Setting SQL_DESC_TYPE also sets
            // SQL_DESC_CONCISE_TYPE to the same concise type.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(desc, 1, Odbc.SQL_C_CHAR, 0, 32, 0, 0);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_PRECISION);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_SCALE);
            context.GetDescFieldPointer(desc, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(desc, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointer(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("set_desc_rec_explicit_numeric_precision_scale", 5, "flex","portable", context =>
        {
            // Non-zero precision and scale on a numeric type are stored
            // explicitly, and the record pointer consistency check accepts
            // them.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(
                desc, 1, Odbc.SQL_C_NUMERIC, 0, 16, 10, 2);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_PRECISION);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_SCALE);
        }),
        new("set_desc_rec_explicit_count_growth", 5, "flex","portable", context =>
        {
            // Setting record 3 changes SQL_DESC_COUNT to 3.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(desc, 3, Odbc.SQL_C_CHAR, 0, 8, 0, 0);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(desc, 3, Odbc.SQL_DESC_TYPE);
        }),
        new("set_desc_rec_null_pointers", 5, "flex","portable", context =>
        {
            // A null DataPtr unbinds the record: after the second call
            // SQL_DESC_COUNT is 0 and the record field reads SQL_NO_DATA
            // because the record no longer exists.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(desc, 1, Odbc.SQL_C_CHAR, 0, 32, 0, 0);
            context.SetDescRec(
                desc, 1, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                nullDataPtr: true,
                nullStringLengthPtr: true,
                nullIndicatorPtr: true);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldPointer(desc, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(desc, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointer(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("set_desc_rec_implicit_ard_round_trip", 5, "flex","portable", context =>
        {
            // The statement's implicit ARD accepts a record written through its
            // handle, growing SQL_DESC_COUNT and reading the fields back.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.SetDescRec(ard, 1, Odbc.SQL_C_SLONG, 0, 4, 0, 0);
            context.GetDescFieldNumeric(ard, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(ard, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(ard, 1, Odbc.SQL_DESC_OCTET_LENGTH);
            context.GetDescFieldPointer(ard, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(ard, 1, Odbc.SQL_DESC_INDICATOR_PTR);
            context.GetDescFieldPointer(ard, 1, Odbc.SQL_DESC_OCTET_LENGTH_PTR);
        }),
        new("set_desc_rec_ard_null_data_ptr_unbinds", 5, "flex","portable", context =>
        {
            // A null DataPtr on the ARD unbinds the column SQLBindCol bound:
            // SQL_DESC_COUNT drops to 0 and the record field reads SQL_NO_DATA.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.SetDescRec(
                ard, 1, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                nullDataPtr: true);
            context.GetDescFieldNumeric(ard, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldPointer(ard, 1, Odbc.SQL_DESC_DATA_PTR);
        }),
        new("set_desc_rec_implicit_apd_rec_zero", 5, "flex","portable", context =>
        {
            // Record 0 on an implicitly allocated APD. The reference says
            // SQL_ERROR/07009; SQLSRV32 returns SQL_ERROR/07006 for this write
            // with non-null pointers. The capture keeps the 07006 answer; the
            // host follows the reference and returns 07009, so the scenario is
            // an explicit PENDING_REPLAY deviation. An explicitly allocated
            // application descriptor is not subject to this error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetDescRec(
                apd, 0, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_negative_rec_number", 5, "flex","portable", context =>
        {
            // A negative RecNumber is SQL_ERROR/07009.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(
                desc, -1, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_ipd_bookmark_rec_number", 5, "flex","portable", context =>
        {
            // Record 0 on the IPD is the bookmark record: SQL_ERROR/07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescRec(
                ipd, 0, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_ird_handle", 5, "flex","portable", context =>
        {
            // SQLSetDescRec must not be called on an IRD:
            // SQL_ERROR/HY016.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.SetDescRec(
                ird, 1, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_invalid_handle", 5, "flex","dm", context =>
        {
            // A null descriptor handle is SQL_INVALID_HANDLE (Driver Manager).
            context.SetDescRec(
                IntPtr.Zero, 1, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_wrong_handle_type", 5, "flex","dm", context =>
        {
            // A statement handle passed as SQLHDESC is SQL_INVALID_HANDLE.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetDescRec(
                stmt, 1, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                match: ["return", "sql_state"],
                handleName: "stmt");
        }),

        // SQLSetDescField: the SQL_DESC_DATA_PTR consistency check. The
        // reference runs the check automatically whenever DATA_PTR is set on
        // an ARD, APD, or IPD; the record's declared type and length must
        // agree (HY021 otherwise), an IPD DATA_PTR is not stored and only
        // forces the check, and an IRD never runs it.

        new("set_desc_field_data_ptr_inconsistent_length", 5, "flex","portable", context =>
        {
            // SQL_C_SLONG is four bytes, so OCTET_LENGTH 2 disagrees with the
            // declared type; the reference returns HY021 when DATA_PTR is set.
            // The capture pins SQLSRV32's answer to the same write.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_C_SLONG);
            context.SetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH, 2);
            context.SetDescFieldPointer(
                desc, 1, Odbc.SQL_DESC_DATA_PTR,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_ipd_data_ptr_inconsistent", 5, "flex","portable", context =>
        {
            // An IPD DATA_PTR forces the check and is not stored. SQL_INTEGER
            // is four bytes, so OCTET_LENGTH 2 is inconsistent and the
            // reference returns HY021. The capture pins SQLSRV32's answer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_INTEGER);
            context.SetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_OCTET_LENGTH, 2);
            context.SetDescFieldPointer(
                ipd, 1, Odbc.SQL_DESC_DATA_PTR,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_ipd_data_ptr_not_stored", 5, "flex","portable", context =>
        {
            // A consistent IPD record accepts a DATA_PTR write to force the
            // check, but the pointer is not stored: a following read does not
            // return the written value.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_CONCISE_TYPE, Odbc.SQL_INTEGER);
            context.SetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_OCTET_LENGTH, 4);
            context.SetDescFieldPointer(ipd, 1, Odbc.SQL_DESC_DATA_PTR);
            context.GetDescFieldPointer(
                ipd, 1, Odbc.SQL_DESC_DATA_PTR,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_ird_data_ptr_no_check", 5, "flex","portable", context =>
        {
            // A consistency check cannot be performed on an IRD. DATA_PTR is
            // not one of the two writable IRD pointer headers, so the write
            // is HY016 rather than HY021.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.SetDescFieldPointer(
                ird, 1, Odbc.SQL_DESC_DATA_PTR,
                match: ["return", "sql_state"]);
        }),

        // SQLSetDescRec follow-up gaps: the datetime/interval SubType write,
        // bookmark record 0 on the implicit ARD and on an explicitly allocated
        // application descriptor, and the shared SQL_DESC_DATA_PTR consistency
        // check (its type and octet-length parts). The reference runs the
        // check on every SQLSetDescRec call for an APD, ARD, or IPD.

        new("set_desc_rec_datetime_subtype_timestamp", 5, "flex","portable", context =>
        {
            // Type SQL_DATETIME with SubType SQL_CODE_TIMESTAMP writes the
            // record's datetime interval code. The record fields read back
            // through SQLGetDescField. The host has no SubType model yet, so
            // the capture pins SQLSRV32's answer.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(
                desc, 1, Odbc.SQL_DATETIME, Odbc.SQL_CODE_TIMESTAMP, 16, 0, 0);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH);
        }),
        new("set_desc_rec_interval_subtype", 5, "flex","portable", context =>
        {
            // Type SQL_INTERVAL with SubType SQL_CODE_YEAR. The host has no
            // interval model; the scenario records SQLSRV32's answer for the
            // interval write and the fields it reads back.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(
                desc, 1, Odbc.SQL_INTERVAL, Odbc.SQL_CODE_YEAR, 4, 0, 0);
            context.GetDescFieldNumeric(desc, 0, Odbc.SQL_DESC_COUNT);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.GetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH);
        }),
        new("set_desc_rec_implicit_ard_bookmark_rec_number", 5, "flex","portable", context =>
        {
            // RecNumber 0 on the statement's implicit ARD with bookmarks off.
            // The reference's 07009 row lists record 0 for an implicitly
            // allocated APD and the IPD, not for an implicit ARD, and it
            // recommends setting SQL_ATTR_USE_BOOKMARKS before writing the
            // bookmark record. The capture pins SQLSRV32's answer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.SetDescRec(
                ard, 0, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_explicit_bookmark_rec_number", 5, "flex","portable", context =>
        {
            // RecNumber 0 on an explicitly allocated application descriptor.
            // The reference exempts explicit application descriptors from the
            // 07009 row because it is not known whether the descriptor is an
            // APD or ARD until execute time; record 0 is the bookmark record.
            // Only the return and SQLSTATE are captured: a failed write leaves
            // the record contents undefined (reference note).
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(
                desc, 0, Odbc.SQL_C_CHAR, 0, 32, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_inconsistent_length", 5, "flex","portable", context =>
        {
            // SQL_C_SLONG is four bytes, so Length 2 is inconsistent with the
            // declared type. The reference performs the consistency check on
            // every SQLSetDescRec call and returns HY021. The capture pins
            // SQLSRV32's answer to the same write.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(
                desc, 1, Odbc.SQL_C_SLONG, 0, 2, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_negative_length", 5, "flex","portable", context =>
        {
            // A negative SQL_DESC_OCTET_LENGTH is invalid for any type; the
            // reference's consistency check on SQLSetDescRec returns HY021.
            // The capture pins SQLSRV32's answer to the same write.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(
                desc, 1, Odbc.SQL_C_SLONG, 0, -1, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_ipd_inconsistent_length", 5, "flex","portable", context =>
        {
            // An IPD record with SQL_INTEGER (four bytes) and Length 2 is
            // inconsistent. DataPtr on an IPD forces the check and is not
            // stored; the reference returns HY021. The capture pins
            // SQLSRV32's answer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescRec(
                ipd, 1, Odbc.SQL_INTEGER, 0, 2, 0, 0,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_rec_explicit_fixed_length_consistent", 5, "flex","portable", context =>
        {
            // The consistent counterpart of the mismatches on an explicit
            // application descriptor: SQL_C_SLONG with its four-byte Length
            // passes the consistency check and the fields read back.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescRec(desc, 1, Odbc.SQL_C_SLONG, 0, 4, 0, 0);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_TYPE);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_OCTET_LENGTH);
        }),

        // SQLSetDescField writable record-field extension: the reference's
        // remaining R/W record fields. SQL_DESC_PRECISION, SCALE, LENGTH,
        // DATETIME_INTERVAL_CODE, and NUM_PREC_RADIX are R/W on ARD/APD/IPD
        // records and read only on the IRD; SQL_DESC_PARAMETER_TYPE and
        // SQL_DESC_UNNAMED are IPD-only. Each field is read immediately after
        // its write, because writing another record field can reset
        // type-attribute defaults. NUM_PREC_RADIX is probed separately so a
        // rejected write cannot leave the record undefined for the other
        // reads. SQL_DESC_DATETIME_INTERVAL_PRECISION is deferred: its numeric
        // id 26 collides with the ROWS_PROCESSED_PTR header.

        new("set_desc_field_explicit_numeric_fields_round_trip", 5, "flex","portable", context =>
        {
            // The five numeric record fields written and read back one at a
            // time on record 1 of an explicit descriptor.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_PRECISION, 10);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_PRECISION);
            context.SetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_SCALE, 2);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_SCALE);
            context.SetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_LENGTH, 12);
            context.GetDescFieldNumeric(desc, 1, Odbc.SQL_DESC_LENGTH);
            context.SetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE, Odbc.SQL_CODE_TIMESTAMP);
            context.GetDescFieldNumeric(
                desc, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE);
        }),
        new("set_desc_field_ard_numeric_fields_round_trip", 5, "flex","portable", context =>
        {
            // The same five fields on the implicit ARD record populated by
            // SQLBindCol.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            context.SetDescFieldNumeric(ard, 1, Odbc.SQL_DESC_PRECISION, 10);
            context.GetDescFieldNumeric(ard, 1, Odbc.SQL_DESC_PRECISION);
            context.SetDescFieldNumeric(ard, 1, Odbc.SQL_DESC_SCALE, 2);
            context.GetDescFieldNumeric(ard, 1, Odbc.SQL_DESC_SCALE);
            context.SetDescFieldNumeric(ard, 1, Odbc.SQL_DESC_LENGTH, 12);
            context.GetDescFieldNumeric(ard, 1, Odbc.SQL_DESC_LENGTH);
            context.SetDescFieldNumeric(
                ard, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE, Odbc.SQL_CODE_TIMESTAMP);
            context.GetDescFieldNumeric(
                ard, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE);
        }),
        new("set_desc_field_apd_numeric_fields_round_trip", 5, "flex","portable", context =>
        {
            // The same five fields on the implicit APD record populated by
            // SQLBindParameter.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_PRECISION, 10);
            context.GetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_PRECISION);
            context.SetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_SCALE, 2);
            context.GetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_SCALE);
            context.SetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_LENGTH, 12);
            context.GetDescFieldNumeric(apd, 1, Odbc.SQL_DESC_LENGTH);
            context.SetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE, Odbc.SQL_CODE_TIMESTAMP);
            context.GetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE);
        }),
        new("set_desc_field_ipd_numeric_fields_round_trip", 5, "flex","portable", context =>
        {
            // The five numeric fields plus the IPD-only
            // SQL_DESC_PARAMETER_TYPE and SQL_DESC_UNNAMED on the implicit IPD
            // record populated by SQLBindParameter. PARAMETER_TYPE is written
            // as INPUT_OUTPUT to prove storage rather than the SQL_PARAM_INPUT
            // default; UNNAMED has only one writable value (SQL_UNNAMED).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_PRECISION, 10);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_PRECISION);
            context.SetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_SCALE, 2);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_SCALE);
            context.SetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_LENGTH, 12);
            context.GetDescFieldNumeric(ipd, 1, Odbc.SQL_DESC_LENGTH);
            context.SetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE, Odbc.SQL_CODE_TIMESTAMP);
            context.GetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_DATETIME_INTERVAL_CODE);
            context.SetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_PARAMETER_TYPE, Odbc.SQL_PARAM_INPUT_OUTPUT);
            context.GetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_PARAMETER_TYPE);
            context.SetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_UNNAMED, Odbc.SQL_UNNAMED);
            context.GetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_UNNAMED);
        }),
        new("set_desc_field_num_prec_radix_application_descriptors", 5, "flex","portable", context =>
        {
            // SQL_DESC_NUM_PREC_RADIX on the implicit ARD and APD records.
            // The reference marks it ARD/APD/IPD R/W. No read follows: a
            // rejected write leaves the record undefined, and the capture
            // records the write's own answer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetDescFieldNumeric(
                ard, 1, Odbc.SQL_DESC_NUM_PREC_RADIX, 10,
                match: ["return", "sql_state"]);
            context.SetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_NUM_PREC_RADIX, 10,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_num_prec_radix_ipd", 5, "flex","portable", context =>
        {
            // SQL_DESC_NUM_PREC_RADIX on the implicit IPD record. The
            // reference marks it IPD R/W; only the write is captured because a
            // rejected write leaves the record undefined and no read may
            // follow it.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_NUM_PREC_RADIX, 10,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_ipd_unnamed_named_rejected", 5, "flex","portable", context =>
        {
            // Setting the IPD SQL_DESC_UNNAMED to SQL_NAMED is the one value
            // rule the SQLSTATE table names for these fields: HY092. (The
            // SQL_DESC_UNNAMED paragraph says HY091; the spec records the
            // internal inconsistency and follows the table.)
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_UNNAMED, Odbc.SQL_NAMED,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_ipd_parameter_type_invalid", 5, "flex","dm", context =>
        {
            // An invalid SQL_DESC_PARAMETER_TYPE is HY105, which the reference
            // marks (DM). The Driver Manager may screen it before the driver,
            // so the capture is reference-only and is never replayed.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr ipd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_PARAM_DESC, "ipd", "setup");
            context.SetDescFieldNumeric(
                ipd, 1, Odbc.SQL_DESC_PARAMETER_TYPE, 99,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_ird_numeric_field_read_only", 5, "flex","portable", context =>
        {
            // A writable-on-application-descriptors record field (PRECISION)
            // is read-only on the IRD: HY016, the IRD rule the SQLSTATE table
            // states for any IRD field other than the two pointer headers.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerNameNoRows, role: "setup");
            IntPtr ird = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_IMP_ROW_DESC, "ird", "setup");
            context.SetDescFieldNumeric(
                ird, 1, Odbc.SQL_DESC_PRECISION, 10,
                match: ["return", "sql_state"]);
        }),
        new("set_desc_field_application_descriptor_implementation_fields_rejected", 5, "flex","portable", context =>
        {
            // SQL_DESC_UNNAMED is unused on the ARD and
            // SQL_DESC_PARAMETER_TYPE is unused on the APD; both are HY091
            // (FieldIdentifier invalid for the DescriptorHandle).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard", "setup");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetDescFieldNumeric(
                ard, 1, Odbc.SQL_DESC_UNNAMED, Odbc.SQL_UNNAMED,
                match: ["return", "sql_state"]);
            context.SetDescFieldNumeric(
                apd, 1, Odbc.SQL_DESC_PARAMETER_TYPE, Odbc.SQL_PARAM_INPUT,
                match: ["return", "sql_state"]);
        }),

        // SQLSetStmtAttr explicit application-descriptor assignment.

        new("set_stmt_attr_app_desc_assignment_round_trip", 5, "flex","portable", context =>
        {
            // An explicitly allocated descriptor assigned as APP_ROW_DESC or
            // APP_PARAM_DESC is what SQLGetStmtAttr reports afterwards: a
            // header written on the explicit handle reads back through the
            // returned handle. The implicit ARD/APD would report array size 1.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 0, Odbc.SQL_DESC_ARRAY_SIZE, 4);
            context.SetStmtAttr(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, desc, "desc",
                ["return", "sql_state"]);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard");
            context.GetDescFieldNumeric(
                ard, 0, Odbc.SQL_DESC_ARRAY_SIZE, handleName: "ard");
            context.SetStmtAttr(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, desc, "desc",
                ["return", "sql_state"]);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd");
            context.GetDescFieldNumeric(
                apd, 0, Odbc.SQL_DESC_ARRAY_SIZE, handleName: "apd");
        }),
        new("set_stmt_attr_app_desc_revert_to_implicit", 5, "flex","portable", context =>
        {
            // Setting either application-descriptor attribute to SQL_NULL_DESC
            // dissociates the explicit descriptor and reverts to the implicit
            // ARD/APD; the implicit default array size 1 is what reads back.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 0, Odbc.SQL_DESC_ARRAY_SIZE, 4);
            context.SetStmtAttr(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, desc, "desc",
                ["return", "sql_state"]);
            context.SetStmtAttr(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, desc, "desc",
                ["return", "sql_state"]);
            context.SetStmtAttr(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, IntPtr.Zero, "null",
                ["return", "sql_state"]);
            context.SetStmtAttr(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, IntPtr.Zero, "null",
                ["return", "sql_state"]);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd");
            context.GetDescFieldNumeric(
                ard, 0, Odbc.SQL_DESC_ARRAY_SIZE, handleName: "ard");
            context.GetDescFieldNumeric(
                apd, 0, Odbc.SQL_DESC_ARRAY_SIZE, handleName: "apd");
        }),
        new("set_stmt_attr_app_row_desc_implicit_apd", 5, "flex","dm", context =>
        {
            // APP_ROW_DESC cannot be set to another implicitly allocated
            // descriptor of the same statement: HY017, which the reference
            // marks (DM). The capture documents the DM's screening; the host
            // rule is reference-derived and covered by direct-FFI tests.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd", "setup");
            context.SetStmtAttr(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, apd, "apd",
                ["return", "sql_state"]);
        }),
        new("free_desc_dissociates_app_descriptors", 5, "flex","portable", context =>
        {
            // A user-allocated descriptor handle freed with
            // SQLFreeHandle(SQL_HANDLE_DESC) is dissociated from every
            // statement that used it, and each reverts to its implicit ARD/APD.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.SetDescFieldNumeric(
                desc, 0, Odbc.SQL_DESC_ARRAY_SIZE, 4);
            context.SetStmtAttr(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, desc, "desc",
                ["return", "sql_state"]);
            context.SetStmtAttr(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, desc, "desc",
                ["return", "sql_state"]);
            context.FreeHandle(Odbc.SQL_HANDLE_DESC, desc);
            IntPtr ard = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_ROW_DESC, "ard");
            IntPtr apd = context.GetStmtAttrDescriptor(
                stmt, Odbc.SQL_ATTR_APP_PARAM_DESC, "apd");
            context.GetDescFieldNumeric(
                ard, 0, Odbc.SQL_DESC_ARRAY_SIZE, handleName: "ard");
            context.GetDescFieldNumeric(
                apd, 0, Odbc.SQL_DESC_ARRAY_SIZE, handleName: "apd");
        }),
    ];
}
