use super::*;

/// The statement whose need-data state gates a descriptor call: the parent
/// statement for an implicit descriptor, or a statement on the descriptor's
/// connection that currently associates it as its ARD or APD.
fn associated_statement(
    desc: &crate::odbc::handles::Descriptor,
) -> Option<std::sync::Arc<handles::Statement>> {
    if let Some(stmt_id) = desc.parent().statement() {
        let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve(handles::to_handle(stmt_id.get())) else {
            return None;
        };
        return Some(stmt);
    }
    let dbc_id = desc.parent().connection()?;
    let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(handles::to_handle(dbc_id.get())) else {
        return None;
    };
    let siblings: Vec<std::sync::Weak<handles::Statement>> =
        handles::lock(dbc.statements()).values().cloned().collect();
    for weak in siblings {
        let Some(stmt) = weak.upgrade() else {
            continue;
        };
        if !handles::is_live(stmt.handle().get()) {
            continue;
        }
        if std::ptr::eq(std::sync::Arc::as_ptr(&stmt.effective_ard()), desc)
            || std::ptr::eq(std::sync::Arc::as_ptr(&stmt.effective_apd()), desc)
        {
            return Some(stmt);
        }
    }
    None
}

/// The implicit descriptor's parent statement, resolved from its explicit
/// parent token through the FFI statement context.
fn parent_statement(
    desc: &crate::odbc::handles::Descriptor,
) -> Option<std::sync::Arc<handles::Statement>> {
    let stmt_id = desc.parent().statement()?;
    StmtCtx::resolve(handles::to_handle(stmt_id.get()))
        .ok()
        .map(|ctx| ctx.stmt)
}

/// Return `SQL_ERROR`/`HY010` when the descriptor's associated statement is in
/// need-data. An implicit descriptor posts on its parent statement's
/// diagnostics; an explicit descriptor has no statement handle and posts on its
/// own sink.
fn descriptor_need_data_gate(desc: &crate::odbc::handles::Descriptor) -> Option<SQLRETURN> {
    let stmt = associated_statement(desc)?;
    if !stmt.has_data_at_execution() {
        return None;
    }
    let diags = match desc.kind() {
        Some(_) => stmt.diags(),
        None => desc.diags(),
    };
    diags.set(
        SqlState::FunctionSequenceError,
        0,
        "Function sequence error: the statement is in SQL_NEED_DATA",
    );
    Some(SQL_ERROR)
}

/// The combined phase gate for descriptor operations not in the streamed
/// whitelist (`SQLCopyDesc`).
fn descriptor_active_phase_gate(desc: &crate::odbc::handles::Descriptor) -> Option<SQLRETURN> {
    let stmt = associated_statement(desc)?;
    if !stmt.has_data_at_execution() && !stmt.has_streamed_phase() {
        return None;
    }
    let diags = match desc.kind() {
        Some(_) => stmt.diags(),
        None => desc.diags(),
    };
    diags.set(
        SqlState::FunctionSequenceError,
        0,
        "Function sequence error: a statement is in SQL_NEED_DATA or has a streamed output parameter available",
    );
    Some(SQL_ERROR)
}

/// Reset the associated statement's `SQL_DIAG_ROW_COUNT` header field for an
/// implicit descriptor. A descriptor call is a nondiagnostic call on the
/// statement, so the reference resets the field; an explicit descriptor has no
/// statement handle of its own.
fn reset_implicit_statement_row_count(desc: &crate::odbc::handles::Descriptor) {
    if desc.kind().is_some()
        && let Some(stmt_id) = desc.parent().statement()
        && let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve(handles::to_handle(stmt_id.get()))
    {
        stmt.reset_diag_row_count();
    }
}

// -------------------------------------------------------------------------
// Descriptor field access
// -------------------------------------------------------------------------

/// `SQLGetDescField` (ANSI): read one header or record field of a descriptor.
///
/// Host-local: the descriptor is host state and no sidecar frame is sent. A
/// header field's `RecNumber` is ignored, so any non-negative value reads the
/// header value; a negative `RecNumber` is still `07009`. Record fields are
/// addressed by a 1-based `RecNumber`; record 0 is the bookmark record, which
/// an APD or IPD rejects, the IRD gates on `SQL_ATTR_USE_BOOKMARKS` and an open
/// cursor, and an ARD or explicit application descriptor stores (ADR 0010
/// decision 14). Diagnostics post on the parent statement handle for an
/// implicit descriptor and on the descriptor handle for a standalone explicit
/// descriptor.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetDescField(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetDescField",
        SQL_HANDLE_DESC,
        descriptor_handle,
        || {
            guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
                // SAFETY: the caller guarantees the output buffers.
                unsafe {
                    get_desc_field(DescFieldRequest {
                        descriptor_handle,
                        rec_number,
                        field_identifier,
                        value_pointer,
                        buffer_length,
                        string_length_pointer,
                        text_width: DescriptorTextWidth::Ansi,
                    })
                }
            })
        },
        move || {
            format!(
                "rec={rec_number} field={field_identifier} value={} length={buffer_length} string_length={}",
                crate::odbc::ffi::trace::pointer(value_pointer),
                crate::odbc::ffi::trace::pointer(string_length_pointer)
            )
        },
    )
}

/// `SQLGetDescFieldW`: the wide form of `SQLGetDescField`.
///
/// Shares the ANSI field model and error rules. A character field is written as
/// UTF-16LE: `BufferLength` and `StringLengthPtr` count bytes, truncation keeps
/// `floor((BufferLength - 2) / 2)` whole units (an odd length is treated as a
/// byte count and a trailing lone high surrogate is kept, per the capture), and
/// a null `ValuePtr` writes no text but still reports the untruncated byte
/// count. Numeric and pointer fields ignore `BufferLength`. Diagnostics post on
/// the parent statement handle for an implicit descriptor and on the descriptor
/// handle for a standalone explicit descriptor.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetDescFieldW(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetDescFieldW",
        SQL_HANDLE_DESC,
        descriptor_handle,
        || {
            guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
                // SAFETY: the caller guarantees the output buffers.
                unsafe {
                    get_desc_field(DescFieldRequest {
                        descriptor_handle,
                        rec_number,
                        field_identifier,
                        value_pointer,
                        buffer_length,
                        string_length_pointer,
                        text_width: DescriptorTextWidth::Wide,
                    })
                }
            })
        },
        move || {
            format!(
                "rec={rec_number} field={field_identifier} value={} length={buffer_length} string_length={}",
                crate::odbc::ffi::trace::pointer(value_pointer),
                crate::odbc::ffi::trace::pointer(string_length_pointer)
            )
        },
    )
}

/// How a character descriptor field is encoded at the output boundary.
#[derive(Clone, Copy)]
enum DescriptorTextWidth {
    /// Active-code-page bytes, `BufferLength`-1 bytes plus a NUL.
    Ansi,
    /// UTF-16LE bytes, `BufferLength` counted in bytes.
    Wide,
}

/// The `SQLGetDescField` arguments for one descriptor field read.
#[derive(Clone, Copy)]
struct DescFieldRequest {
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
    text_width: DescriptorTextWidth,
}

/// Shared body of `SQLGetDescField` and `SQLGetDescFieldW`.
///
/// # Safety
///
/// `request.value_pointer` must be null or writable for the field's documented
/// width (or `request.buffer_length` bytes for a character field), and
/// `request.string_length_pointer` must be null or writable.
unsafe fn get_desc_field(request: DescFieldRequest) -> SQLRETURN {
    let Ok(DescCtx { desc, .. }) = DescCtx::resolve(request.descriptor_handle) else {
        return SQL_INVALID_HANDLE;
    };
    reset_implicit_statement_row_count(&desc);
    // A descriptor associated with a statement (the four implicit descriptors)
    // posts its diagnostics on the parent statement, where the reference says
    // SQLGetDiagRec reads them. A standalone explicit descriptor has no
    // statement handle, so it keeps its own sink.
    let statement = desc.kind().and_then(|_| parent_statement(&desc));
    let diags = match &statement {
        Some(stmt) => stmt.diags(),
        None => desc.diags(),
    };
    diags.clear();
    if let Some(return_code) = descriptor_need_data_gate(&desc) {
        return return_code;
    }

    let field = request.field_identifier as SQLUSMALLINT;
    let record_number = i32::from(request.rec_number);

    if is_header_field(field)
        && !(field == SQL_DESC_DATETIME_INTERVAL_PRECISION && record_number > 0)
    {
        // SAFETY: forwarded from the caller.
        return unsafe { get_desc_header_field(&desc, diags, field, record_number, &request) };
    }

    if record_number < 0 {
        diags.set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }
    // Record 0 is the bookmark record. An APD or IPD rejects it; the IRD
    // shapes it by the effective USE_BOOKMARKS mode and answers SQL_NO_DATA
    // until its cursor is open; an ARD or explicit application descriptor
    // always exposes the stored record (ADR 0010 decision 14).
    let bookmark = record_number == 0;
    let mut bookmark_mode = BookmarkMode::Off;
    if bookmark {
        match get_desc_bookmark_mode(&desc, diags) {
            Ok(mode) => bookmark_mode = mode,
            Err(return_code) => return return_code,
        }
    }
    // An IRD read needs a prepared or executed statement. A directly executed
    // statement returns to idle on SQLCloseCursor, so it also reports HY007.
    // The state check precedes the record-count check: an empty IRD before
    // prepare reports HY007 rather than a bare SQL_NO_DATA.
    if !bookmark && desc.kind() == Some(DescriptorKind::Ird) {
        let prepared_or_executed = parent_statement(&desc)
            .is_some_and(|stmt| stmt.is_prepared() || stmt.row_count().is_some());
        if !prepared_or_executed {
            diags.set(
                SqlState::AssociatedStatementNotPrepared,
                0,
                "Associated statement is not prepared",
            );
            return SQL_NO_DATA;
        }
    }
    if !bookmark && record_number as usize > desc.record_count() {
        return SQL_NO_DATA;
    }

    let record = if bookmark {
        desc.bookmark_record(bookmark_mode)
    } else {
        let Some(record) = desc.record(record_number as SQLUSMALLINT) else {
            return SQL_NO_DATA;
        };
        record
    };
    // SAFETY: forwarded from the caller.
    unsafe {
        write_desc_record_field(
            &desc,
            diags,
            &record,
            bookmark,
            bookmark_mode,
            field,
            &request,
        )
    }
}

/// Read a descriptor header field.
///
/// # Safety
///
/// `request.value_pointer` must be null or writable for the field's documented
/// width.
unsafe fn get_desc_header_field(
    desc: &crate::odbc::handles::Descriptor,
    diags: &crate::odbc::diag::DiagSink,
    field: SQLUSMALLINT,
    record_number: i32,
    request: &DescFieldRequest,
) -> SQLRETURN {
    if record_number < 0 {
        diags.set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }
    // The reference says a header field ignores RecNumber, so a header
    // value reads back whatever the record number (the out-of-range
    // SQL_NO_DATA rule applies to record fields only).
    if let Some(value) = desc.header_numeric(field) {
        // SAFETY: forwarded from the caller.
        return unsafe { write_descriptor_integer(field, value, request.value_pointer) };
    }
    if let Some(pointer) = desc.header_pointer(field) {
        // SAFETY: forwarded from the caller.
        return unsafe { write_descriptor_pointer(request.value_pointer, pointer) };
    }
    diags.set(
        SqlState::InvalidDescriptorFieldIdentifier,
        0,
        "Invalid descriptor field identifier",
    );
    SQL_ERROR
}

/// Validate record 0 (the bookmark record) and return the effective bookmark
/// mode.
fn get_desc_bookmark_mode(
    desc: &crate::odbc::handles::Descriptor,
    diags: &crate::odbc::diag::DiagSink,
) -> Result<BookmarkMode, SQLRETURN> {
    match desc.kind() {
        Some(DescriptorKind::Ird) => {
            let Some(stmt) = parent_statement(desc) else {
                diags.set(
                    SqlState::AssociatedStatementNotPrepared,
                    0,
                    "Associated statement is not prepared",
                );
                return Err(SQL_NO_DATA);
            };
            let bookmark_mode = stmt.attributes().bookmark_mode();
            if bookmark_mode == BookmarkMode::Off {
                diags.set(
                    SqlState::InvalidDescriptorIndex,
                    0,
                    "Invalid descriptor index",
                );
                return Err(SQL_ERROR);
            }
            if !(stmt.is_prepared() || stmt.row_count().is_some()) {
                diags.set(
                    SqlState::AssociatedStatementNotPrepared,
                    0,
                    "Associated statement is not prepared",
                );
                return Err(SQL_NO_DATA);
            }
            // The metadata is known after prepare/execute, but the record
            // itself exists only while the cursor is open.
            if !stmt.has_open_cursor() {
                return Err(SQL_NO_DATA);
            }
            Ok(bookmark_mode)
        }
        Some(DescriptorKind::Apd) | Some(DescriptorKind::Ipd) => {
            diags.set(
                SqlState::InvalidDescriptorIndex,
                0,
                "Invalid descriptor index",
            );
            Err(SQL_ERROR)
        }
        Some(DescriptorKind::Ard) | None => Ok(BookmarkMode::Off),
    }
}

/// Write one record field of a descriptor.
///
/// # Safety
///
/// `request.value_pointer` must be null or writable for the field's documented
/// width (or `request.buffer_length` bytes for a character field), and
/// `request.string_length_pointer` must be null or writable.
unsafe fn write_desc_record_field(
    desc: &crate::odbc::handles::Descriptor,
    diags: &crate::odbc::diag::DiagSink,
    record: &crate::odbc::descriptor::DescriptorRecord,
    bookmark: bool,
    bookmark_mode: BookmarkMode,
    field: SQLUSMALLINT,
    request: &DescFieldRequest,
) -> SQLRETURN {
    let kind = desc.kind();
    if bookmark {
        if let Some(value) = desc.bookmark_numeric(bookmark_mode, field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_integer(field, value, request.value_pointer) };
        }
        if let Some(pointer) = desc.bookmark_pointer(field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_pointer(request.value_pointer, pointer) };
        }
    } else {
        if let Some(value) = record.descriptor_numeric(kind, field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_integer(field, value, request.value_pointer) };
        }
        if let Some(pointer) = record.pointer_attribute(kind, field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_pointer(request.value_pointer, pointer) };
        }
    }
    if let Some(text) = record.character_attribute(field) {
        if request.buffer_length < 0 {
            diags.invalid_length();
            return SQL_ERROR;
        }
        let return_code = match request.text_width {
            DescriptorTextWidth::Ansi => {
                // SAFETY: forwarded from the caller.
                unsafe {
                    write_output_string_whole_chars(
                        request.value_pointer.cast::<SQLCHAR>(),
                        request.buffer_length,
                        &text,
                        request.string_length_pointer,
                    )
                }
            }
            DescriptorTextWidth::Wide => {
                // SAFETY: forwarded from the caller.
                unsafe {
                    write_wide_output_string_bytes_whole_units(
                        request.value_pointer.cast::<SQLWCHAR>(),
                        request.buffer_length,
                        &text,
                        request.string_length_pointer,
                    )
                }
            }
        };
        if return_code == SQL_SUCCESS_WITH_INFO {
            diags.truncated_warning();
        }
        return return_code;
    }

    diags.set(
        SqlState::InvalidDescriptorFieldIdentifier,
        0,
        "Invalid descriptor field identifier",
    );
    SQL_ERROR
}

/// `SQLGetDescRec` (ANSI): read the per-record fields of one descriptor record.
///
/// Host-local: the descriptor is host state and no sidecar frame is sent. It
/// reports `SQL_DESC_NAME`, `SQL_DESC_TYPE`, `SQL_DESC_DATETIME_INTERVAL_CODE`,
/// `SQL_DESC_OCTET_LENGTH`, `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, and
/// `SQL_DESC_NULLABLE`; each field is written only when its output pointer is
/// non-null. `LengthPtr` carries `SQL_DESC_OCTET_LENGTH` on every descriptor
/// type, matching `SQLGetDescField`.
///
/// Record 0 is the bookmark record: it is `07009` on the APD and IPD, gated by
/// the effective bookmark mode and an open cursor on the IRD, and readable on
/// the ARD and an explicit descriptor (ADR 0010 decision 14). A negative
/// record is `07009`; a record past `SQL_DESC_COUNT` is `SQL_NO_DATA`.
/// An IRD whose statement is neither prepared nor executed is
/// `SQL_NO_DATA`/`HY007`, matching `SQLGetDescField`. A negative character
/// `BufferLength` is `HY090`, and truncation of the name is
/// `SQL_SUCCESS_WITH_INFO`/`01004`. Diagnostics post on the descriptor handle.
///
/// # Safety
///
/// Each output pointer must be null or writable for its documented width, and
/// `Name` must be null or writable for `BufferLength` bytes.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn SQLGetDescRec(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    name: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    string_length_pointer: *mut SQLSMALLINT,
    type_pointer: *mut SQLSMALLINT,
    sub_type_pointer: *mut SQLSMALLINT,
    length_pointer: *mut SQLLEN,
    precision_pointer: *mut SQLSMALLINT,
    scale_pointer: *mut SQLSMALLINT,
    nullable_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetDescRec",
        SQL_HANDLE_DESC,
        descriptor_handle,
        || {
            guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
                // SAFETY: the caller guarantees the output buffers.
                unsafe {
                    get_desc_rec::<Ansi>(
                        descriptor_handle,
                        rec_number,
                        name,
                        buffer_length,
                        string_length_pointer,
                        type_pointer,
                        sub_type_pointer,
                        length_pointer,
                        precision_pointer,
                        scale_pointer,
                        nullable_pointer,
                    )
                }
            })
        },
        move || {
            format!(
                "rec={rec_number} name={} buffer_length={buffer_length} string_length={} type={} sub_type={} length={} precision={} scale={} nullable={}",
                crate::odbc::ffi::trace::pointer(name),
                crate::odbc::ffi::trace::pointer(string_length_pointer),
                crate::odbc::ffi::trace::pointer(type_pointer),
                crate::odbc::ffi::trace::pointer(sub_type_pointer),
                crate::odbc::ffi::trace::pointer(length_pointer),
                crate::odbc::ffi::trace::pointer(precision_pointer),
                crate::odbc::ffi::trace::pointer(scale_pointer),
                crate::odbc::ffi::trace::pointer(nullable_pointer)
            )
        },
    )
}

/// `SQLGetDescRecW`: the wide form of `SQLGetDescRec`.
///
/// Shares the ANSI record model and error rules. `Name` is UTF-16LE and
/// `BufferLength`/`StringLengthPtr` count `SQLWCHAR` (16-bit unit) counts, not
/// bytes; truncation keeps `BufferLength - 1` whole units (a straddling
/// surrogate pair keeps its lone high surrogate, per the capture) and warns
/// `01004`. A null `Name` writes no text but still reports the untruncated unit
/// count. Diagnostics post on the descriptor handle.
///
/// # Safety
///
/// Each output pointer must be null or writable for its documented width, and
/// `Name` must be null or writable for `BufferLength` units.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn SQLGetDescRecW(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    name: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    string_length_pointer: *mut SQLSMALLINT,
    type_pointer: *mut SQLSMALLINT,
    sub_type_pointer: *mut SQLSMALLINT,
    length_pointer: *mut SQLLEN,
    precision_pointer: *mut SQLSMALLINT,
    scale_pointer: *mut SQLSMALLINT,
    nullable_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetDescRecW",
        SQL_HANDLE_DESC,
        descriptor_handle,
        || {
            guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
                // SAFETY: the caller guarantees the output buffers.
                unsafe {
                    get_desc_rec::<Wide>(
                        descriptor_handle,
                        rec_number,
                        name,
                        buffer_length,
                        string_length_pointer,
                        type_pointer,
                        sub_type_pointer,
                        length_pointer,
                        precision_pointer,
                        scale_pointer,
                        nullable_pointer,
                    )
                }
            })
        },
        move || {
            format!(
                "rec={rec_number} name={} buffer_length={buffer_length} string_length={} type={} sub_type={} length={} precision={} scale={} nullable={}",
                crate::odbc::ffi::trace::pointer(name),
                crate::odbc::ffi::trace::pointer(string_length_pointer),
                crate::odbc::ffi::trace::pointer(type_pointer),
                crate::odbc::ffi::trace::pointer(sub_type_pointer),
                crate::odbc::ffi::trace::pointer(length_pointer),
                crate::odbc::ffi::trace::pointer(precision_pointer),
                crate::odbc::ffi::trace::pointer(scale_pointer),
                crate::odbc::ffi::trace::pointer(nullable_pointer)
            )
        },
    )
}

/// Shared body of `SQLGetDescRec` and `SQLGetDescRecW`.
///
/// # Safety
///
/// Every output pointer must be null or writable for its documented width.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)]
unsafe fn get_desc_rec<E: OdbcText>(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    name: *mut E::Unit,
    buffer_length: SQLSMALLINT,
    string_length_pointer: *mut SQLSMALLINT,
    type_pointer: *mut SQLSMALLINT,
    sub_type_pointer: *mut SQLSMALLINT,
    length_pointer: *mut SQLLEN,
    precision_pointer: *mut SQLSMALLINT,
    scale_pointer: *mut SQLSMALLINT,
    nullable_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    let Ok(DescCtx { desc, .. }) = DescCtx::resolve(descriptor_handle) else {
        return SQL_INVALID_HANDLE;
    };
    reset_implicit_statement_row_count(&desc);
    if let Some(return_code) = descriptor_need_data_gate(&desc) {
        return return_code;
    }
    desc.diags().clear();

    let record_number = i32::from(rec_number);
    if record_number < 0 {
        desc.diags().set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }
    // Record 0 is the bookmark record (ADR 0010 decision 14). An APD or IPD
    // rejects it; the IRD shapes it by the effective USE_BOOKMARKS mode and
    // answers SQL_NO_DATA until its cursor is open; an ARD or explicit
    // application descriptor always exposes the stored record.
    let bookmark = record_number == 0;
    let mut bookmark_mode = BookmarkMode::Off;
    if bookmark {
        match desc.kind() {
            Some(DescriptorKind::Ird) => {
                let Some(stmt) = parent_statement(&desc) else {
                    desc.diags().set(
                        SqlState::AssociatedStatementNotPrepared,
                        0,
                        "Associated statement is not prepared",
                    );
                    return SQL_NO_DATA;
                };
                bookmark_mode = stmt.attributes().bookmark_mode();
                if bookmark_mode == BookmarkMode::Off {
                    desc.diags().set(
                        SqlState::InvalidDescriptorIndex,
                        0,
                        "Invalid descriptor index",
                    );
                    return SQL_ERROR;
                }
                if !(stmt.is_prepared() || stmt.row_count().is_some()) {
                    desc.diags().set(
                        SqlState::AssociatedStatementNotPrepared,
                        0,
                        "Associated statement is not prepared",
                    );
                    return SQL_NO_DATA;
                }
                if !stmt.has_open_cursor() {
                    return SQL_NO_DATA;
                }
            }
            Some(DescriptorKind::Apd) | Some(DescriptorKind::Ipd) => {
                desc.diags().set(
                    SqlState::InvalidDescriptorIndex,
                    0,
                    "Invalid descriptor index",
                );
                return SQL_ERROR;
            }
            Some(DescriptorKind::Ard) | None => {}
        }
    }
    // An IRD read needs a prepared or executed statement. A directly executed
    // statement returns to idle on SQLCloseCursor, so it also reports HY007.
    // The state check precedes the record-count check.
    if !bookmark && desc.kind() == Some(DescriptorKind::Ird) {
        let prepared_or_executed = parent_statement(&desc)
            .is_some_and(|stmt| stmt.is_prepared() || stmt.row_count().is_some());
        if !prepared_or_executed {
            desc.diags().set(
                SqlState::AssociatedStatementNotPrepared,
                0,
                "Associated statement is not prepared",
            );
            return SQL_NO_DATA;
        }
    }
    if !bookmark && record_number as usize > desc.record_count() {
        return SQL_NO_DATA;
    }

    let record = if bookmark {
        desc.bookmark_record(bookmark_mode)
    } else {
        let Some(record) = desc.record(record_number as SQLUSMALLINT) else {
            return SQL_NO_DATA;
        };
        record
    };

    let mut return_code = SQL_SUCCESS;
    let name_text = record
        .character_attribute(SQL_DESC_NAME)
        .unwrap_or_default();
    // SAFETY: forwarded from the caller.
    let name_code =
        unsafe { E::write_desc_name(name, buffer_length, &name_text, string_length_pointer) };
    if name_code == SQL_ERROR {
        desc.diags().invalid_length();
        return SQL_ERROR;
    }
    if name_code == SQL_SUCCESS_WITH_INFO {
        desc.diags().truncated_warning();
        return_code = SQL_SUCCESS_WITH_INFO;
    }

    let numeric = |field: SQLUSMALLINT| {
        desc.desc_rec_numeric(&record, field).unwrap_or_default() as SQLSMALLINT
    };
    if !type_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        // Unaligned writes tolerate a buffer that is not naturally aligned.
        unsafe { type_pointer.write_unaligned(numeric(SQL_DESC_TYPE)) };
    }
    if !sub_type_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        unsafe { sub_type_pointer.write_unaligned(numeric(SQL_DESC_DATETIME_INTERVAL_CODE)) };
    }
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLLEN.
        unsafe {
            length_pointer.write_unaligned(
                desc.desc_rec_numeric(&record, SQL_DESC_OCTET_LENGTH)
                    .unwrap_or_default(),
            );
        }
    }
    if !precision_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        unsafe { precision_pointer.write_unaligned(numeric(SQL_DESC_PRECISION)) };
    }
    if !scale_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        unsafe { scale_pointer.write_unaligned(numeric(SQL_DESC_SCALE)) };
    }
    if !nullable_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        unsafe { nullable_pointer.write_unaligned(numeric(SQL_DESC_NULLABLE)) };
    }
    return_code
}

/// `SQLSetDescRec` (ANSI): write one descriptor record's binding fields.
///
/// Host-local: the descriptor is host state and no sidecar frame is sent. It
/// sets `SQL_DESC_TYPE`/`SQL_DESC_CONCISE_TYPE`, `SQL_DESC_OCTET_LENGTH`,
/// `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, and the data, octet-length, and
/// indicator pointers; a record past `SQL_DESC_COUNT` grows the count to it.
/// A null `DataPtr` on an ARD or an explicitly allocated descriptor releases
/// a 1-based record, so the count shrinks; on record 0 (the bookmark record of
/// an application descriptor) it unbinds the bookmark without changing the
/// count (ADR 0010 decision 14). A negative record and APD/IPD record 0 are
/// `07009`; an IRD is `HY016`. Diagnostics post on the descriptor handle.
///
/// # Safety
///
/// The three pointer arguments are stored as addresses; the caller owns any
/// buffer they refer to.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn SQLSetDescRec(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    type_code: SQLSMALLINT,
    sub_type: SQLSMALLINT,
    length: SQLLEN,
    precision: SQLSMALLINT,
    scale: SQLSMALLINT,
    data_pointer: SQLPOINTER,
    string_length_pointer: *mut SQLLEN,
    indicator_pointer: *mut SQLLEN,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSetDescRec",
        SQL_HANDLE_DESC,
        descriptor_handle,
        || {
            guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
                set_desc_rec(
                    descriptor_handle,
                    rec_number,
                    type_code,
                    sub_type,
                    length,
                    precision,
                    scale,
                    data_pointer,
                    string_length_pointer,
                    indicator_pointer,
                )
            })
        },
        move || {
            format!(
                "rec={rec_number} type={type_code} sub_type={sub_type} length={length} precision={precision} scale={scale} data={} string_length={} indicator={}",
                crate::odbc::ffi::trace::pointer(data_pointer),
                crate::odbc::ffi::trace::pointer(string_length_pointer),
                crate::odbc::ffi::trace::pointer(indicator_pointer)
            )
        },
    )
}

/// Shared body of `SQLSetDescRec`.
#[allow(clippy::too_many_arguments)]
fn set_desc_rec(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    type_code: SQLSMALLINT,
    sub_type: SQLSMALLINT,
    length: SQLLEN,
    precision: SQLSMALLINT,
    scale: SQLSMALLINT,
    data_pointer: SQLPOINTER,
    string_length_pointer: *mut SQLLEN,
    indicator_pointer: *mut SQLLEN,
) -> SQLRETURN {
    let Ok(DescCtx { desc, .. }) = DescCtx::resolve(descriptor_handle) else {
        return SQL_INVALID_HANDLE;
    };
    reset_implicit_statement_row_count(&desc);
    if let Some(return_code) = descriptor_need_data_gate(&desc) {
        return return_code;
    }
    desc.diags().clear();

    let data_ptr = (!data_pointer.is_null()).then_some(data_pointer as usize);
    let octet_length_ptr =
        (!string_length_pointer.is_null()).then_some(string_length_pointer as usize);
    let indicator_ptr = (!indicator_pointer.is_null()).then_some(indicator_pointer as usize);

    match desc.set_desc_rec(
        i32::from(rec_number),
        type_code,
        sub_type,
        length,
        precision,
        scale,
        data_ptr,
        octet_length_ptr,
        indicator_ptr,
    ) {
        Ok(()) => SQL_SUCCESS,
        Err(error) => {
            set_descriptor_set_error(desc.diags(), error);
            SQL_ERROR
        }
    }
}

/// `SQLSetDescField` (ANSI): write one header or record field of a descriptor.
///
/// Host-local: the descriptor is host state and no sidecar frame is sent. An
/// integer field's value travels in `ValuePtr` itself (not a pointer to it) and
/// `BufferLength` is ignored. A character field reads `BufferLength` ANSI bytes
/// from `ValuePtr`; a null `ValuePtr` is an empty string. Diagnostics are posted
/// on the descriptor handle.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetDescField(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSetDescField",
        SQL_HANDLE_DESC,
        descriptor_handle,
        || {
            guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
                // SAFETY: the caller guarantees the input buffer.
                unsafe {
                    set_desc_field(
                        descriptor_handle,
                        rec_number,
                        field_identifier,
                        value_pointer,
                        buffer_length,
                        DescriptorTextWidth::Ansi,
                    )
                }
            })
        },
        move || {
            format!(
                "rec={rec_number} field={field_identifier} value={} length={buffer_length}",
                crate::odbc::ffi::trace::pointer(value_pointer)
            )
        },
    )
}

/// `SQLSetDescFieldW`: the wide form of `SQLSetDescField`.
///
/// Shares the ANSI field model: an integer field's value travels in `ValuePtr`
/// itself, a pointer field's address is in `ValuePtr`, and `BufferLength` is
/// ignored for both. A character field is UTF-16LE and its `BufferLength` is a
/// byte count: an odd byte count floors to whole units, `SQL_NTS` scans to the
/// NUL unit, and any other negative length is `HY090`. Diagnostics post on the
/// descriptor handle.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetDescFieldW(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSetDescFieldW",
        SQL_HANDLE_DESC,
        descriptor_handle,
        || {
            guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
                // SAFETY: the caller guarantees the input buffer.
                unsafe {
                    set_desc_field(
                        descriptor_handle,
                        rec_number,
                        field_identifier,
                        value_pointer,
                        buffer_length,
                        DescriptorTextWidth::Wide,
                    )
                }
            })
        },
        move || {
            format!(
                "rec={rec_number} field={field_identifier} value={} length={buffer_length}",
                crate::odbc::ffi::trace::pointer(value_pointer)
            )
        },
    )
}

/// `SQLCopyDesc` (ANSI): copy every descriptor field from the source to the
/// target except `SQL_DESC_ALLOC_TYPE`.
///
/// Host-local: descriptors are host state and no sidecar frame is sent. The
/// target can be an application descriptor or an IPD; an IRD target is
/// `SQL_ERROR`/`HY016`. A source IRD whose statement is neither prepared nor
/// executed is `SQL_ERROR`/`HY007`; an IPD source is valid regardless. A null,
/// unknown, stale, or wrong-type source or target handle is
/// `SQL_INVALID_HANDLE` with no diagnostic. Diagnostics post on the target
/// descriptor handle.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLCopyDesc(
    source_desc_handle: SQLHDESC,
    target_desc_handle: SQLHDESC,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLCopyDesc",
        SQL_HANDLE_DESC,
        target_desc_handle,
        || {
            guard_with_handle(SQL_HANDLE_DESC, target_desc_handle, || {
                copy_desc(source_desc_handle, target_desc_handle)
            })
        },
        move || {
            format!(
                "source={} target={}",
                crate::odbc::ffi::trace::format_handle_arg(SQL_HANDLE_DESC, source_desc_handle),
                crate::odbc::ffi::trace::format_handle_arg(SQL_HANDLE_DESC, target_desc_handle)
            )
        },
    )
}

/// Shared body of `SQLCopyDesc`.
///
/// Both handles resolve through the registry, so the four statement-owned
/// implicit descriptor tokens are accepted alongside explicit descriptors.
fn copy_desc(source_desc_handle: SQLHDESC, target_desc_handle: SQLHDESC) -> SQLRETURN {
    let Ok(DescCtx {
        desc: source,
        desc_id: source_id,
    }) = DescCtx::resolve(source_desc_handle)
    else {
        return SQL_INVALID_HANDLE;
    };
    let Ok(DescCtx {
        desc: target,
        desc_id: target_id,
    }) = DescCtx::resolve(target_desc_handle)
    else {
        return SQL_INVALID_HANDLE;
    };
    target.diags().clear();
    if source.is_poisoned() {
        target.diags().set(
            SqlState::GeneralError,
            0,
            "Internal error: the handle is unusable after a caught panic or recovered lock poison",
        );
        return SQL_ERROR;
    }
    reset_implicit_statement_row_count(&target);
    if let Some(return_code) = descriptor_active_phase_gate(&source) {
        return return_code;
    }
    if let Some(return_code) = descriptor_active_phase_gate(&target) {
        return return_code;
    }

    // An IRD cannot be a copy target; the reference spells this out as HY016.
    if target.kind() == Some(DescriptorKind::Ird) {
        target.diags().set(
            SqlState::CannotModifyImplementationRowDesc,
            0,
            "Cannot modify an implementation row descriptor",
        );
        return SQL_ERROR;
    }
    // An IRD source needs a prepared or executed statement. An IPD source has
    // no such gate.
    if source.kind() == Some(DescriptorKind::Ird) {
        let prepared_or_executed = parent_statement(&source)
            .is_some_and(|stmt| stmt.is_prepared() || stmt.row_count().is_some());
        if !prepared_or_executed {
            target.diags().set(
                SqlState::AssociatedStatementNotPrepared,
                0,
                "Associated statement is not prepared",
            );
            return SQL_ERROR;
        }
    }
    if source_id != target_id {
        // Copying `SQL_DESC_DATA_PTR` runs the target descriptor's consistency
        // check; the first inconsistent record aborts the call.
        if let Err(error) = target.copy_from(&source) {
            target.diags().set(error.sql_state(), 0, error.message());
            return SQL_ERROR;
        }
    }
    SQL_SUCCESS
}

/// Shared body of `SQLSetDescField` and `SQLSetDescFieldW`.
///
/// # Safety
///
/// For a character field, `value_pointer` must be null or readable for
/// `buffer_length` bytes (ANSI) or UTF-16LE bytes (wide), or NUL-terminated
/// when `buffer_length` is `SQL_NTS`.
unsafe fn set_desc_field(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    text_width: DescriptorTextWidth,
) -> SQLRETURN {
    let Ok(DescCtx { desc, .. }) = DescCtx::resolve(descriptor_handle) else {
        return SQL_INVALID_HANDLE;
    };
    reset_implicit_statement_row_count(&desc);
    if let Some(return_code) = descriptor_need_data_gate(&desc) {
        return return_code;
    }
    desc.diags().clear();

    let field = field_identifier as SQLUSMALLINT;
    let Some(mut value_kind) = set_field_value_kind(field) else {
        desc.diags().set(
            SqlState::InvalidDescriptorFieldIdentifier,
            0,
            "Invalid descriptor field identifier",
        );
        return SQL_ERROR;
    };
    if field == SQL_DESC_DATETIME_INTERVAL_PRECISION && rec_number > 0 {
        value_kind = DescriptorFieldValueKind::Integer;
    }

    let value = match value_kind {
        // An integer field's value is the `ValuePtr` value itself, read at the
        // field's documented width. A record `SQL_DESC_DATETIME_INTERVAL_PRECISION`
        // is SQLINTEGER, not a pointer-sized integer.
        DescriptorFieldValueKind::Integer => {
            let value = if field == SQL_DESC_DATETIME_INTERVAL_PRECISION {
                value_pointer as usize as i32 as isize
            } else {
                value_pointer as isize
            };
            DescriptorFieldValue::Integer(value)
        }
        DescriptorFieldValueKind::Pointer => DescriptorFieldValue::Pointer(value_pointer as usize),
        DescriptorFieldValueKind::Text => {
            if buffer_length < 0 && buffer_length != SQLINTEGER::from(SQL_NTS) {
                desc.diags().invalid_length();
                return SQL_ERROR;
            }
            // The ANSI identifier-length rule is checked before the text is
            // read, and field validity outranks it. `SQLSetDescFieldW` keeps
            // its own (wide) rules, so the gate is ANSI-only.
            if matches!(text_width, DescriptorTextWidth::Ansi)
                && let Err(error) = desc.check_name_field(i32::from(rec_number), buffer_length)
            {
                set_descriptor_set_error(desc.diags(), error);
                return SQL_ERROR;
            }
            let text = match text_width {
                // SAFETY: forwarded from the caller; `read_string` validates the
                // length and bounds a `SQL_NTS` scan.
                DescriptorTextWidth::Ansi => unsafe {
                    read_string(value_pointer.cast::<SQLCHAR>(), buffer_length)
                },
                // `BufferLength` is a UTF-16LE byte count: floor an odd count to
                // whole units and pass `SQL_NTS` through to the bounded scan.
                DescriptorTextWidth::Wide => {
                    let units = if buffer_length == SQLINTEGER::from(SQL_NTS) {
                        buffer_length
                    } else {
                        buffer_length / std::mem::size_of::<SQLWCHAR>() as SQLINTEGER
                    };
                    // SAFETY: forwarded from the caller; `read_wide_string`
                    // validates the unit count and bounds a `SQL_NTS` scan.
                    unsafe { read_wide_string(value_pointer.cast::<SQLWCHAR>(), units) }
                }
            };
            match text {
                Ok(text) => DescriptorFieldValue::Text(text),
                Err(crate::error::DriverError::InvalidUtf16) => {
                    desc.diags().invalid_character_value();
                    return SQL_ERROR;
                }
                Err(_) => {
                    desc.diags().invalid_length();
                    return SQL_ERROR;
                }
            }
        }
    };

    match desc.set_field(i32::from(rec_number), field, value) {
        Ok(()) => SQL_SUCCESS,
        Err(error) => {
            set_descriptor_set_error(desc.diags(), error);
            SQL_ERROR
        }
    }
}

/// The C width an integer descriptor field's documented type names.
fn descriptor_field_width(field: SQLUSMALLINT) -> usize {
    match field {
        SQL_DESC_ALLOC_TYPE
        | SQL_DESC_COUNT
        | SQL_DESC_CONCISE_TYPE
        | SQL_DESC_TYPE
        | SQL_DESC_PRECISION
        | SQL_DESC_SCALE
        | SQL_DESC_DATETIME_INTERVAL_CODE
        | SQL_DESC_NULLABLE
        | SQL_DESC_UNSIGNED
        | SQL_DESC_SEARCHABLE
        | SQL_DESC_FIXED_PREC_SCALE
        | SQL_DESC_UNNAMED
        | SQL_DESC_PARAMETER_TYPE => std::mem::size_of::<SQLUSMALLINT>(),
        SQL_DESC_DATETIME_INTERVAL_PRECISION => std::mem::size_of::<SQLINTEGER>(),
        SQL_DESC_BIND_TYPE
        | SQL_DESC_AUTO_UNIQUE_VALUE
        | SQL_DESC_CASE_SENSITIVE
        | SQL_DESC_DISPLAY_SIZE
        | SQL_DESC_NUM_PREC_RADIX
        | SQL_DESC_UPDATABLE => std::mem::size_of::<SQLUINTEGER>(),
        _ => std::mem::size_of::<SQLULEN>(),
    }
}

/// Write an integer descriptor field at the documented C width.
///
/// # Safety
///
/// `value_pointer` must be null or writable for the field's documented width.
unsafe fn write_descriptor_integer(
    field: SQLUSMALLINT,
    value: SQLLEN,
    value_pointer: SQLPOINTER,
) -> SQLRETURN {
    if !value_pointer.is_null() {
        // SAFETY: the caller supplies a buffer of the documented width;
        // unaligned writes tolerate buffers that are not naturally aligned.
        unsafe {
            match descriptor_field_width(field) {
                width if width == std::mem::size_of::<SQLUSMALLINT>() => {
                    value_pointer
                        .cast::<SQLUSMALLINT>()
                        .write_unaligned(value as SQLUSMALLINT);
                }
                width if width == std::mem::size_of::<SQLUINTEGER>() => {
                    value_pointer
                        .cast::<SQLUINTEGER>()
                        .write_unaligned(value as SQLUINTEGER);
                }
                _ => {
                    value_pointer
                        .cast::<SQLULEN>()
                        .write_unaligned(value as SQLULEN);
                }
            }
        }
    }
    SQL_SUCCESS
}

/// Write a pointer descriptor field.
///
/// # Safety
///
/// `value_pointer` must be null or writable for a `SQLPOINTER`.
unsafe fn write_descriptor_pointer(value_pointer: SQLPOINTER, value: usize) -> SQLRETURN {
    if !value_pointer.is_null() {
        // SAFETY: the caller supplies a writable pointer-sized buffer.
        unsafe {
            value_pointer
                .cast::<SQLPOINTER>()
                .write_unaligned(value as SQLPOINTER);
        }
    }
    SQL_SUCCESS
}
