//! Parameter-array addressing, materialization, and status/processed writes
//! (ADR 0029).
//!
//! The host applies the operation array, computes each set's buffer addresses
//! from the APD/IPD headers, converts every proceeded set with the existing
//! C-to-SQL matrix, and writes the status array and processed count at the
//! header's width tag.

use std::collections::BTreeMap;

use flex_odbc_proto::Parameter;

use super::{
    ConvertError, Converted, PARAMETER_FIELD_OVERHEAD, apply_wide_decimal_cell, check_pair,
    convert, input_from_bytes, input_output_type, is_output_only_kind, read_input,
    record_conversion,
};
use crate::ipc::grpc::MAX_MESSAGE_SIZE;
use crate::odbc::descriptor::{Descriptor, ParameterBinding, RowsProcessedWidth};
use crate::odbc::domain::Cell;
use crate::odbc::result_set::binding_element_size;
use crate::odbc::{
    SQL_PARAM_IGNORE, SQL_ROW_ERROR, SQL_ROW_UPDATED, SQLLEN, SQLUINTEGER, SQLULEN, SQLUSMALLINT,
};

/// Data-at-execution chunks keyed by `(original set, parameter number)`;
/// `None` is `SQL_NULL_DATA`.
pub type AssembledArrayValues = BTreeMap<(usize, usize), Option<Vec<u8>>>;

/// Encoded overhead of one `repeated Cell` entry in `Parameter.values`.
const CELL_FIELD_OVERHEAD: usize = 1 + 5;

/// Encoded overhead of the `values` field itself (tag plus length prefix).
const VALUES_FIELD_OVERHEAD: usize = 1 + 5;

/// The APD/IPD header state a parameter-array execute reads (ADR 0029).
#[derive(Debug, Clone, Copy)]
pub struct ParameterArray {
    pub set_count: usize,
    pub bind_type: SQLLEN,
    pub bind_offset_ptr: usize,
    pub operation_ptr: usize,
    pub status_ptr: usize,
    pub processed_ptr: usize,
    pub processed_width: RowsProcessedWidth,
}

impl ParameterArray {
    /// The array state when the APD `SQL_DESC_ARRAY_SIZE` is above one; a size
    /// of 0 or 1 is the single-row path.
    pub fn from_descriptors(apd: &Descriptor, ipd: &Descriptor) -> Option<Self> {
        let size = apd.array_size();
        if size <= 1 {
            return None;
        }
        let set_count = usize::try_from(size).ok()?;
        Some(Self {
            set_count,
            bind_type: apd.bind_type(),
            bind_offset_ptr: apd.bind_offset_ptr(),
            operation_ptr: apd.array_status_ptr(),
            status_ptr: ipd.array_status_ptr(),
            processed_ptr: ipd.rows_processed_ptr(),
            processed_width: ipd.rows_processed_width(),
        })
    }

    /// The application's bind offset, or 0 when the pointer is null.
    ///
    /// # Safety
    ///
    /// A non-null `bind_offset_ptr` must point at a readable native integer.
    pub unsafe fn offset(&self) -> isize {
        if self.bind_offset_ptr == 0 {
            return 0;
        }
        // SAFETY: forwarded from the caller.
        unsafe { *(self.bind_offset_ptr as *const isize) }
    }

    /// The original set numbers (1-based) that proceed, in ascending order.
    ///
    /// # Safety
    ///
    /// A non-null `operation_ptr` must point at `set_count` readable
    /// `SQLUSMALLINT` entries.
    pub unsafe fn proceeded_sets(&self) -> Vec<usize> {
        if self.operation_ptr == 0 {
            return (1..=self.set_count).collect();
        }
        let mut proceeded = Vec::with_capacity(self.set_count);
        for set in 1..=self.set_count {
            // SAFETY: the caller guarantees the operation array is readable.
            let entry = unsafe {
                (self.operation_ptr as *const SQLUSMALLINT)
                    .add(set - 1)
                    .read_unaligned()
            };
            if !is_ignored_operation(entry) {
                proceeded.push(set);
            }
        }
        proceeded
    }

    /// The binding adjusted to one set's buffer addresses.
    ///
    /// # Safety
    ///
    /// The application's buffers must be valid at the computed addresses.
    pub unsafe fn binding_for_set(
        &self,
        binding: &ParameterBinding,
        set: usize,
        offset: isize,
    ) -> ParameterBinding {
        let mut adjusted = *binding;
        let row = (set - 1) as isize;
        let data_stride = binding_element_size(
            self.bind_type,
            binding.value_type,
            binding.buffer_length,
            false,
        ) as isize;
        let indicator_stride = binding_element_size(
            self.bind_type,
            binding.value_type,
            binding.buffer_length,
            true,
        ) as isize;
        // Match the fetch path's wrapping arithmetic (`bound_address`) so a
        // huge stride or offset behaves the same in debug and release builds.
        if binding.value != 0 {
            let row_term = row.wrapping_mul(data_stride);
            adjusted.value = (binding.value as isize)
                .wrapping_add(offset)
                .wrapping_add(row_term) as usize;
        }
        if binding.indicator != 0 {
            let row_term = row.wrapping_mul(indicator_stride);
            adjusted.indicator = (binding.indicator as isize)
                .wrapping_add(offset)
                .wrapping_add(row_term) as usize;
        }
        adjusted
    }

    /// Write the processed count at the header's width tag.
    ///
    /// # Safety
    ///
    /// A non-null `processed_ptr` must be writable for the width tag.
    pub unsafe fn write_processed(&self, count: usize) {
        if self.processed_ptr == 0 {
            return;
        }
        match self.processed_width {
            RowsProcessedWidth::Ulen => {
                // SAFETY: the application supplies a writable SQLULEN cell.
                unsafe {
                    (self.processed_ptr as *mut SQLULEN).write_unaligned(count as SQLULEN);
                }
            }
            RowsProcessedWidth::Uinteger => {
                // SAFETY: the application supplies a writable SQLUINTEGER cell.
                unsafe {
                    (self.processed_ptr as *mut SQLUINTEGER).write_unaligned(count as SQLUINTEGER);
                }
            }
        }
    }

    /// Write the status array.
    ///
    /// # Safety
    ///
    /// A non-null `status_ptr` must be writable for `statuses.len()`
    /// `SQLUSMALLINT` entries.
    pub unsafe fn write_status(&self, statuses: &[SQLUSMALLINT]) {
        if self.status_ptr == 0 {
            return;
        }
        for (index, status) in statuses.iter().enumerate() {
            // SAFETY: the application supplies a writable status array.
            unsafe {
                (self.status_ptr as *mut SQLUSMALLINT)
                    .add(index)
                    .write_unaligned(*status);
            }
        }
    }
}

/// Whether an operation-array entry skips its set (ADR 0029).
///
/// `SQL_PARAM_IGNORE` (1) collides with `SQL_ROW_DELETED` (1); both mean skip.
fn is_ignored_operation(entry: SQLUSMALLINT) -> bool {
    entry == SQL_PARAM_IGNORE || entry == SQL_ROW_UPDATED || entry == SQL_ROW_ERROR
}

/// One array execution's wire parameters and conversion warning.
#[derive(Debug)]
pub struct ArrayParameterValues {
    pub parameters: Vec<Parameter>,
    pub warning: Option<&'static str>,
}

/// A conversion error in one original set.
#[derive(Debug)]
pub struct ArrayConvertError {
    pub error: ConvertError,
    pub set: usize,
    pub number: usize,
}

/// Convert one set's cell for a binding, from assembled chunks or the bound
/// buffer.
///
/// # Safety
///
/// Every non-assembled binding's value buffer and indicator must be readable at
/// the set's address.
unsafe fn array_cell(
    binding: &ParameterBinding,
    array: &ParameterArray,
    set: usize,
    number: usize,
    offset: isize,
    assembled: Option<&AssembledArrayValues>,
) -> Result<Converted, ArrayConvertError> {
    if let Some(bytes) = assembled.and_then(|values| values.get(&(set, number))) {
        let input = match bytes {
            Some(bytes) => {
                check_pair(binding.value_type, binding.parameter_type)
                    .map_err(|error| ArrayConvertError { error, set, number })?;
                // SAFETY: the assembled bytes came from validated SQLPutData
                // chunks.
                Some(
                    unsafe { input_from_bytes(binding, bytes) }
                        .map_err(|error| ArrayConvertError { error, set, number })?,
                )
            }
            None => None,
        };
        convert(input, binding).map_err(|error| ArrayConvertError { error, set, number })
    } else {
        // SAFETY: forwarded from the caller.
        let adjusted = unsafe { array.binding_for_set(binding, set, offset) };
        // SAFETY: forwarded from the caller.
        let input = unsafe { read_input(&adjusted) }.map_err(|error| ArrayConvertError {
            error,
            set,
            number,
        })?;
        convert(input, binding).map_err(|error| ArrayConvertError { error, set, number })
    }
}

/// Materialize the APD bindings for the proceeded sets.
///
/// `assembled` maps `(original set, parameter number)` to the data-at-execution
/// chunks (`None` for `SQL_NULL_DATA`).
///
/// # Safety
///
/// Every non-assembled binding's value buffer and indicator must be readable at
/// each proceeded set's address.
pub unsafe fn parameter_array_values(
    bindings: &[(usize, ParameterBinding)],
    array: &ParameterArray,
    proceeded: &[usize],
    assembled: Option<&AssembledArrayValues>,
    wide_decimal: bool,
    reserve: usize,
) -> Result<ArrayParameterValues, ArrayConvertError> {
    use prost::Message as _;

    let budget = MAX_MESSAGE_SIZE.saturating_sub(reserve);
    // SAFETY: forwarded from the caller.
    let offset = unsafe { array.offset() };
    let first_set = proceeded.first().copied().unwrap_or(1);
    let mut parameters = Vec::with_capacity(bindings.len());
    let mut warning = None;
    let mut total = 0usize;
    for (number, binding) in bindings {
        let wire_number = u32::try_from(*number).map_err(|_| ArrayConvertError {
            error: ConvertError::out_of_range("parameter number exceeds the wire range"),
            set: first_set,
            number: *number,
        })?;
        let mut parameter = Parameter {
            number: wire_number,
            sql_type: i32::from(binding.parameter_type),
            value: None,
            input_output_type: input_output_type(binding.parameter_kind),
            values: Vec::new(),
        };
        let skeleton = parameter
            .encoded_len()
            .checked_add(PARAMETER_FIELD_OVERHEAD)
            .and_then(|len| {
                if is_output_only_kind(binding.parameter_kind) {
                    Some(len)
                } else {
                    len.checked_add(VALUES_FIELD_OVERHEAD)
                }
            })
            .and_then(|len| total.checked_add(len))
            .ok_or_else(|| ArrayConvertError {
                error: ConvertError::invalid_length(
                    "the bound parameters exceed the 64 MiB request limit",
                ),
                set: first_set,
                number: *number,
            })?;
        if skeleton > budget {
            return Err(ArrayConvertError {
                error: ConvertError::invalid_length(
                    "the bound parameters exceed the 64 MiB request limit",
                ),
                set: first_set,
                number: *number,
            });
        }
        total = skeleton;
        if is_output_only_kind(binding.parameter_kind) {
            parameters.push(parameter);
            continue;
        }
        let mut values = Vec::with_capacity(proceeded.len());
        for &set in proceeded {
            // SAFETY: forwarded from the caller.
            let cell = unsafe { array_cell(binding, array, set, *number, offset, assembled) }?;
            let mut cell: flex_odbc_proto::Cell = record_conversion(cell, &mut warning).into();
            apply_wide_decimal_cell(&mut cell, wide_decimal).map_err(|error| {
                ArrayConvertError {
                    error,
                    set,
                    number: *number,
                }
            })?;
            let cell_len = cell
                .encoded_len()
                .checked_add(CELL_FIELD_OVERHEAD)
                .and_then(|len| total.checked_add(len))
                .ok_or_else(|| ArrayConvertError {
                    error: ConvertError::invalid_length(
                        "the bound parameters exceed the 64 MiB request limit",
                    ),
                    set,
                    number: *number,
                })?;
            if cell_len > budget {
                return Err(ArrayConvertError {
                    error: ConvertError::invalid_length(
                        "the bound parameters exceed the 64 MiB request limit",
                    ),
                    set,
                    number: *number,
                });
            }
            total = cell_len;
            values.push(cell);
        }
        parameter.values = values;
        parameters.push(parameter);
    }
    Ok(ArrayParameterValues {
        parameters,
        warning,
    })
}

/// The 1-based `(set, parameter number)` targets whose indicator is a
/// data-at-execution marker, in set-major order.
///
/// # Safety
///
/// Every non-null binding indicator must be readable at each proceeded set's
/// address.
pub unsafe fn data_at_execution_targets(
    bindings: &[(usize, ParameterBinding)],
    array: &ParameterArray,
    proceeded: &[usize],
) -> Vec<(usize, usize)> {
    // SAFETY: forwarded from the caller.
    let offset = unsafe { array.offset() };
    let mut targets = Vec::new();
    for &set in proceeded {
        for (number, binding) in bindings {
            if is_output_only_kind(binding.parameter_kind) {
                continue;
            }
            // SAFETY: forwarded from the caller.
            let adjusted = unsafe { array.binding_for_set(binding, set, offset) };
            if adjusted.indicator == 0 {
                continue;
            }
            // SAFETY: the caller guarantees every non-null indicator is readable.
            let indicator = unsafe { *(adjusted.indicator as *const SQLLEN) };
            if indicator == crate::odbc::SQL_DATA_AT_EXEC
                || indicator <= crate::odbc::SQL_LEN_DATA_AT_EXEC_OFFSET
            {
                targets.push((set, *number));
            }
        }
    }
    targets
}

/// Validate every non-data-at-execution binding at every proceeded set without
/// reading a data-at-execution value buffer.
///
/// # Safety
///
/// Every non-data-at-execution binding's value buffer and indicator must be
/// readable at each proceeded set's address.
pub unsafe fn validate_parameter_array_values(
    bindings: &[(usize, ParameterBinding)],
    array: &ParameterArray,
    proceeded: &[usize],
) -> Result<(), ArrayConvertError> {
    // SAFETY: forwarded from the caller.
    let offset = unsafe { array.offset() };
    for &set in proceeded {
        for (number, binding) in bindings {
            if is_output_only_kind(binding.parameter_kind) {
                continue;
            }
            // SAFETY: forwarded from the caller.
            let adjusted = unsafe { array.binding_for_set(binding, set, offset) };
            if adjusted.indicator != 0 {
                // SAFETY: the caller guarantees every non-null indicator is readable.
                let indicator = unsafe { *(adjusted.indicator as *const SQLLEN) };
                if indicator == crate::odbc::SQL_DATA_AT_EXEC
                    || indicator <= crate::odbc::SQL_LEN_DATA_AT_EXEC_OFFSET
                {
                    continue;
                }
            }
            // SAFETY: forwarded from the caller.
            let input = unsafe { read_input(&adjusted) }.map_err(|error| ArrayConvertError {
                error,
                set,
                number: *number,
            })?;
            convert(input, binding).map_err(|error| ArrayConvertError {
                error,
                set,
                number: *number,
            })?;
        }
    }
    Ok(())
}

/// The status array for a set count, initialized to `SQL_PARAM_UNUSED`.
pub fn unused_statuses(set_count: usize) -> Vec<SQLUSMALLINT> {
    vec![crate::odbc::SQL_PARAM_UNUSED; set_count]
}

/// The cell type used by the array materializer.
pub type ArrayCell = Cell;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::convert::types::{SQL_C_CHAR, SQL_VARCHAR};
    use crate::odbc::descriptor::RowsProcessedWidth;
    use crate::odbc::result_set::bound_address;

    fn binding(value: usize, indicator: usize) -> ParameterBinding {
        ParameterBinding {
            value_type: SQL_C_CHAR,
            parameter_type: SQL_VARCHAR,
            parameter_kind: crate::odbc::SQL_PARAM_INPUT,
            value,
            buffer_length: 0,
            indicator,
            column_size: 0,
            decimal_digits: 0,
            source_precision: 0,
            source_scale: 0,
        }
    }

    #[test]
    fn binding_for_set_wraps_huge_stride_and_offset_like_bound_address() {
        let stride = isize::MAX as SQLLEN;
        let array = ParameterArray {
            set_count: 3,
            bind_type: stride,
            bind_offset_ptr: 0,
            operation_ptr: 0,
            status_ptr: 0,
            processed_ptr: 0,
            processed_width: RowsProcessedWidth::Ulen,
        };
        let base = 0x1000usize;
        let indicator_base = 0x2000usize;
        let offset = isize::MAX;
        let set = 3usize;
        let binding = binding(base, indicator_base);
        // SAFETY: no dereference; the call only computes adjusted addresses.
        let adjusted = unsafe { array.binding_for_set(&binding, set, offset) };
        let row = set - 1;
        assert_eq!(adjusted.value, bound_address(base, offset, stride, row));
        assert_eq!(
            adjusted.indicator,
            bound_address(indicator_base, offset, stride, row)
        );
        let row_term = (row as isize).wrapping_mul(stride);
        assert_eq!(
            adjusted.value as isize,
            (base as isize).wrapping_add(offset).wrapping_add(row_term)
        );
    }
}
