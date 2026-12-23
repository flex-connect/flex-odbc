//! The shared static-snapshot and base-table state for the reduced CSV
//! backend. `SQLSetPos` and `SQLBulkOperations` mutate the same snapshot and
//! base rows, so a later execute sees inserted, updated, and deleted rows.

use std::sync::{Arc, Mutex, MutexGuard};

use flex_odbc_proto::{
    BulkOperation, BulkRequest, BulkRow, BulkRowResult, Cell, DecimalValue, OperationResponse, Row,
    SetPosOperation, SetPosRequest, SetPosValue, value,
};

use crate::model::{
    CancelFlag, Customer, DataCell, DataPage, DataRow, DateValue, Decimal, PageProvider,
    SampleData, TimeValue, Timestamp,
};
use crate::view::{ResponseFactory, ResultProjection};

/// One base-table row. A tombstoned row stays in place so snapshot base indices
/// remain stable.
#[derive(Debug, Clone)]
pub(super) struct BaseRow {
    pub(super) row: DataRow,
    pub(super) deleted: bool,
}

/// One inserted row, addressable by its bookmark beyond the static snapshot.
#[derive(Debug, Clone)]
struct InsertedRow {
    bookmark: u64,
    row: DataRow,
    base_index: usize,
    deleted: bool,
}

/// Mutable state shared by one statement's cursor and its snapshot mutations.
#[derive(Debug)]
pub(super) struct SnapshotRows {
    rows: Vec<DataRow>,
    base_indices: Vec<usize>,
    deleted: Vec<bool>,
    inserted: Vec<InsertedRow>,
    next_bookmark: u64,
    /// The result schema's column count, used for inserted rows even when the
    /// snapshot has no rows.
    width: usize,
}

fn lock(shared: &Arc<Mutex<SnapshotRows>>) -> MutexGuard<'_, SnapshotRows> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Build the base rows from the fixture customers, sorted by customer_id.
pub(super) fn base_rows(data: &SampleData) -> Vec<BaseRow> {
    let mut customers: Vec<&Customer> = data.customers.iter().collect();
    customers.sort_by_key(|customer| customer.customer_id);
    customers
        .into_iter()
        .map(|customer| BaseRow {
            row: DataRow::new(vec![
                DataCell::integer(customer.customer_id),
                DataCell::text(customer.name.clone()),
                DataCell::text(customer.country.clone()),
                DataCell::timestamp(customer.created_at),
                DataCell::decimal(customer.credit_limit),
                DataCell::bit(customer.active),
                DataCell::double(customer.rating),
            ]),
            deleted: false,
        })
        .collect()
}

/// Build a statement snapshot from the live base rows.
pub(super) fn new_snapshot(
    base_rows: &[BaseRow],
    row_limit: usize,
    width: usize,
) -> Arc<Mutex<SnapshotRows>> {
    let mut rows = Vec::new();
    let mut base_indices = Vec::new();
    for (base_index, base) in base_rows.iter().enumerate() {
        if base.deleted {
            continue;
        }
        if row_limit > 0 && rows.len() >= row_limit {
            break;
        }
        rows.push(base.row.clone());
        base_indices.push(base_index);
    }
    let next_bookmark = rows.len() as u64 + 1;
    let deleted = vec![false; rows.len()];
    Arc::new(Mutex::new(SnapshotRows {
        rows,
        base_indices,
        deleted,
        inserted: Vec::new(),
        next_bookmark,
        width,
    }))
}

/// The snapshot provider serves the fixed fetch order from the shared rows.
#[derive(Debug)]
pub(super) struct SnapshotProvider {
    shared: Arc<Mutex<SnapshotRows>>,
}

pub(super) fn provider(shared: Arc<Mutex<SnapshotRows>>) -> SnapshotProvider {
    SnapshotProvider { shared }
}

impl PageProvider for SnapshotProvider {
    fn row_count(&self) -> Option<usize> {
        Some(lock(&self.shared).rows.len())
    }

    fn fetch_page(&mut self, start: usize, size: usize, cancel: &CancelFlag) -> Option<DataPage> {
        let snapshot = lock(&self.shared);
        let total = snapshot.rows.len();
        let end = start.saturating_add(size).min(total);
        let mut rows = Vec::new();
        if start < total {
            for row in &snapshot.rows[start..end] {
                if cancel.is_cancelled() {
                    return None;
                }
                rows.push(row.clone());
            }
        }
        if cancel.is_cancelled() {
            return None;
        }
        Some(DataPage {
            rows,
            has_more: end < total,
            ..Default::default()
        })
    }

    fn release(&mut self) {}
}

impl SnapshotProvider {
    /// A plain row for tests; the provider's page path uses `fetch_page`.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(super) fn snapshot_rows(&self) -> Vec<Vec<DataCell>> {
        lock(&self.shared)
            .rows
            .iter()
            .map(|row| row.cells.clone())
            .collect()
    }
}

/// Convert a proto cell into the sample's typed cell.
fn data_cell(cell: &Cell) -> Result<DataCell, (&'static str, &'static str)> {
    if cell.null {
        return Ok(DataCell::Null);
    }
    let Some(value) = &cell.value else {
        return Ok(DataCell::Null);
    };
    let Some(kind) = &value.kind else {
        return Err(("HY000", "malformed bulk cell"));
    };
    Ok(match kind {
        value::Kind::Integer(integer) => DataCell::Integer(*integer),
        value::Kind::DecimalValue(decimal) => DataCell::Decimal(decimal_value(decimal)?),
        value::Kind::DoubleValue(double) => DataCell::Double(*double),
        value::Kind::Bit(bit) => DataCell::Bit(*bit),
        value::Kind::Text(text) => DataCell::Text(text.clone()),
        value::Kind::Timestamp(timestamp) => DataCell::Timestamp(Timestamp {
            year: timestamp.year,
            month: timestamp.month,
            day: timestamp.day,
            hour: timestamp.hour,
            minute: timestamp.minute,
            second: timestamp.second,
            nanosecond: timestamp.nanosecond,
        }),
        value::Kind::Date(date) => DataCell::date(DateValue {
            year: date.year,
            month: date.month,
            day: date.day,
        }),
        value::Kind::Time(time) => DataCell::time(TimeValue {
            hour: time.hour,
            minute: time.minute,
            second: time.second,
            nanosecond: time.nanosecond,
        }),
        value::Kind::Binary(_) => {
            return Err(("07006", "binary values are not supported by the CSV sample"));
        }
    })
}

fn decimal_value(decimal: &DecimalValue) -> Result<Decimal, (&'static str, &'static str)> {
    let unscaled = if decimal.unscaled_be.is_empty() {
        i128::from(decimal.unscaled)
    } else {
        let mut bytes = decimal.unscaled_be.as_slice();
        while bytes.len() > 1
            && ((bytes[0] == 0 && bytes[1] & 0x80 == 0)
                || (bytes[0] == 0xff && bytes[1] & 0x80 != 0))
        {
            bytes = &bytes[1..];
        }
        if bytes.len() > 16 {
            return Err(("22003", "decimal value is out of range"));
        }
        let negative = bytes[0] & 0x80 != 0;
        let mut value: i128 = if negative { -1 } else { 0 };
        for byte in bytes {
            value = value.wrapping_shl(8) | i128::from(*byte);
        }
        value
    };
    let unscaled =
        i64::try_from(unscaled).map_err(|_| ("22003", "decimal value is out of range"))?;
    Ok(Decimal::new(unscaled, decimal.scale))
}

/// Validate every bound column and value before mutating one row.
fn apply_values(
    row: &mut DataRow,
    values: &[SetPosValue],
) -> Result<(), (&'static str, &'static str)> {
    let mut updates = Vec::with_capacity(values.len());
    for value in values {
        let column = usize::try_from(value.column).unwrap_or(usize::MAX);
        if column == 0 || column > row.cells.len() {
            return Err(("HY090", "invalid column number"));
        }
        let cell = match &value.value {
            Some(cell) => data_cell(cell)?,
            None => DataCell::Null,
        };
        updates.push((column - 1, cell));
    }
    for (index, cell) in updates {
        row.cells[index] = cell;
    }
    Ok(())
}

enum BulkTarget {
    Static(usize),
    Inserted(usize),
}

fn locate_bookmark(
    snapshot: &SnapshotRows,
    bookmark: u64,
) -> Result<BulkTarget, (&'static str, &'static str)> {
    if bookmark == 0 {
        return Err(("HY111", "invalid bookmark value"));
    }
    if bookmark <= snapshot.rows.len() as u64 {
        let index = usize::try_from(bookmark - 1).unwrap_or(usize::MAX);
        if snapshot.deleted[index] {
            Err(("HY109", "the target row was deleted"))
        } else {
            Ok(BulkTarget::Static(index))
        }
    } else if let Some(index) = snapshot
        .inserted
        .iter()
        .position(|row| row.bookmark == bookmark)
    {
        if snapshot.inserted[index].deleted {
            Err(("HY109", "the target row was deleted"))
        } else {
            Ok(BulkTarget::Inserted(index))
        }
    } else {
        Err(("HY111", "invalid bookmark value"))
    }
}

fn locate_absolute_row(
    snapshot: &SnapshotRows,
    row_number: u64,
) -> Result<usize, (&'static str, &'static str)> {
    let index = usize::try_from(row_number.saturating_sub(1)).unwrap_or(usize::MAX);
    if row_number == 0 || index >= snapshot.rows.len() {
        return Err(("HY109", "row number is beyond the snapshot"));
    }
    if snapshot.deleted[index] {
        return Err(("HY109", "the target row was deleted"));
    }
    Ok(index)
}

fn bulk_row_success(bookmark: u64, row: Option<Row>) -> BulkRowResult {
    BulkRowResult {
        success: true,
        sql_state: String::new(),
        error_message: String::new(),
        diagnostics: Vec::new(),
        row,
        bookmark,
    }
}

fn bulk_row_failure(state: &str, message: &str) -> BulkRowResult {
    BulkRowResult {
        success: false,
        sql_state: state.to_owned(),
        error_message: message.to_owned(),
        diagnostics: Vec::new(),
        row: None,
        bookmark: 0,
    }
}

fn projected(row: &DataRow, bookmark: u64) -> Row {
    ResultProjection::row(row, bookmark)
}

/// Serve one `SQLSetPos` against the statement snapshot, mutating both the
/// snapshot and the base table.
pub(super) fn set_pos(
    base_rows: &mut [BaseRow],
    shared: &Arc<Mutex<SnapshotRows>>,
    set: &SetPosRequest,
) -> OperationResponse {
    let connection_id = set.connection_id;
    let operation = match SetPosOperation::try_from(set.operation) {
        Ok(
            operation @ (SetPosOperation::Refresh
            | SetPosOperation::Update
            | SetPosOperation::Delete),
        ) => operation,
        _ => return ResponseFactory::failure("HY092", "invalid SQLSetPos operation"),
    };
    let mut snapshot = lock(shared);
    let index = match locate_absolute_row(&snapshot, set.row_number) {
        Ok(index) => index,
        Err((state, message)) => return ResponseFactory::failure(state, message),
    };
    match operation {
        SetPosOperation::Refresh => {
            let row = projected(&snapshot.rows[index], set.row_number);
            ResponseFactory::success_with_page(
                connection_id,
                flex_odbc_proto::Page {
                    rows: vec![row],
                    has_more: false,
                    first_row: set.row_number,
                    row_count: snapshot.rows.len() as u64,
                },
            )
        }
        SetPosOperation::Update => {
            if let Err((state, message)) = apply_values(&mut snapshot.rows[index], &set.values) {
                return ResponseFactory::failure(state, message);
            }
            let base_index = snapshot.base_indices[index];
            if let Some(base) = base_rows.get_mut(base_index) {
                base.row = snapshot.rows[index].clone();
            }
            ResponseFactory::success(connection_id)
        }
        SetPosOperation::Delete => {
            snapshot.deleted[index] = true;
            let base_index = snapshot.base_indices[index];
            if let Some(base) = base_rows.get_mut(base_index) {
                base.deleted = true;
            }
            ResponseFactory::success(connection_id)
        }
        SetPosOperation::Position | SetPosOperation::Unspecified => {
            ResponseFactory::failure("HY092", "invalid SQLSetPos operation")
        }
    }
}

/// Serve one `SQLBulkOperations` request over the shared snapshot and base.
pub(super) fn bulk(
    base_rows: &mut Vec<BaseRow>,
    shared: &Arc<Mutex<SnapshotRows>>,
    bulk: &BulkRequest,
) -> OperationResponse {
    let connection_id = bulk.connection_id;
    let operation = match BulkOperation::try_from(bulk.operation) {
        Ok(
            operation @ (BulkOperation::Add
            | BulkOperation::UpdateByBookmark
            | BulkOperation::DeleteByBookmark
            | BulkOperation::FetchByBookmark
            | BulkOperation::RefreshRows
            | BulkOperation::UpdateRows
            | BulkOperation::DeleteRows),
        ) => operation,
        Ok(BulkOperation::Unspecified) | Err(_) => {
            return ResponseFactory::failure("HY092", "invalid bulk operation");
        }
    };
    let mut snapshot = lock(shared);
    let width = snapshot.width;
    let mut results = Vec::with_capacity(bulk.rows.len());
    for row in &bulk.rows {
        let result = match operation {
            BulkOperation::Add => bulk_add(base_rows, &mut snapshot, width, row),
            BulkOperation::UpdateByBookmark => {
                bulk_update_by_bookmark(base_rows, &mut snapshot, row)
            }
            BulkOperation::DeleteByBookmark => {
                bulk_delete_by_bookmark(base_rows, &mut snapshot, row)
            }
            BulkOperation::FetchByBookmark => bulk_fetch_by_bookmark(&snapshot, row),
            BulkOperation::RefreshRows => bulk_refresh_rows(&snapshot, row),
            BulkOperation::UpdateRows => bulk_update_rows(base_rows, &mut snapshot, row),
            BulkOperation::DeleteRows => bulk_delete_rows(base_rows, &mut snapshot, row),
            BulkOperation::Unspecified => unreachable!("unspecified bulk operation rejected above"),
        };
        results.push(result);
    }
    ResponseFactory::bulk_success(connection_id, results)
}

fn bulk_add(
    base_rows: &mut Vec<BaseRow>,
    snapshot: &mut SnapshotRows,
    width: usize,
    row: &BulkRow,
) -> BulkRowResult {
    let mut inserted = DataRow::new(vec![DataCell::Null; width]);
    if let Err((state, message)) = apply_values(&mut inserted, &row.values) {
        return bulk_row_failure(state, message);
    }
    let bookmark = snapshot.next_bookmark;
    snapshot.next_bookmark += 1;
    let base_index = base_rows.len();
    base_rows.push(BaseRow {
        row: inserted.clone(),
        deleted: false,
    });
    snapshot.inserted.push(InsertedRow {
        bookmark,
        row: inserted,
        base_index,
        deleted: false,
    });
    bulk_row_success(bookmark, None)
}

fn bulk_update_by_bookmark(
    base_rows: &mut [BaseRow],
    snapshot: &mut SnapshotRows,
    row: &BulkRow,
) -> BulkRowResult {
    let target = match locate_bookmark(snapshot, row.bookmark) {
        Ok(target) => target,
        Err((state, message)) => return bulk_row_failure(state, message),
    };
    match target {
        BulkTarget::Static(index) => {
            if let Err((state, message)) = apply_values(&mut snapshot.rows[index], &row.values) {
                return bulk_row_failure(state, message);
            }
            let base_index = snapshot.base_indices[index];
            if let Some(base) = base_rows.get_mut(base_index) {
                base.row = snapshot.rows[index].clone();
            }
        }
        BulkTarget::Inserted(index) => {
            if let Err((state, message)) =
                apply_values(&mut snapshot.inserted[index].row, &row.values)
            {
                return bulk_row_failure(state, message);
            }
            let base_index = snapshot.inserted[index].base_index;
            if let Some(base) = base_rows.get_mut(base_index) {
                base.row = snapshot.inserted[index].row.clone();
            }
        }
    }
    bulk_row_success(row.bookmark, None)
}

fn bulk_delete_by_bookmark(
    base_rows: &mut [BaseRow],
    snapshot: &mut SnapshotRows,
    row: &BulkRow,
) -> BulkRowResult {
    let target = match locate_bookmark(snapshot, row.bookmark) {
        Ok(target) => target,
        Err((state, message)) => return bulk_row_failure(state, message),
    };
    let base_index = match target {
        BulkTarget::Static(index) => {
            snapshot.deleted[index] = true;
            snapshot.base_indices[index]
        }
        BulkTarget::Inserted(index) => {
            snapshot.inserted[index].deleted = true;
            snapshot.inserted[index].base_index
        }
    };
    if let Some(base) = base_rows.get_mut(base_index) {
        base.deleted = true;
    }
    bulk_row_success(row.bookmark, None)
}

fn bulk_fetch_by_bookmark(snapshot: &SnapshotRows, row: &BulkRow) -> BulkRowResult {
    match locate_bookmark(snapshot, row.bookmark) {
        Err((state, message)) => bulk_row_failure(state, message),
        Ok(BulkTarget::Static(index)) => {
            let fetched = projected(&snapshot.rows[index], row.bookmark);
            bulk_row_success(row.bookmark, Some(fetched))
        }
        Ok(BulkTarget::Inserted(index)) => {
            let fetched = projected(&snapshot.inserted[index].row, row.bookmark);
            bulk_row_success(row.bookmark, Some(fetched))
        }
    }
}

fn bulk_refresh_rows(snapshot: &SnapshotRows, row: &BulkRow) -> BulkRowResult {
    match locate_absolute_row(snapshot, row.row_number) {
        Err((state, message)) => bulk_row_failure(state, message),
        Ok(index) => {
            let refreshed = projected(&snapshot.rows[index], row.row_number);
            bulk_row_success(row.row_number, Some(refreshed))
        }
    }
}

fn bulk_update_rows(
    base_rows: &mut [BaseRow],
    snapshot: &mut SnapshotRows,
    row: &BulkRow,
) -> BulkRowResult {
    let index = match locate_absolute_row(snapshot, row.row_number) {
        Ok(index) => index,
        Err((state, message)) => return bulk_row_failure(state, message),
    };
    if let Err((state, message)) = apply_values(&mut snapshot.rows[index], &row.values) {
        return bulk_row_failure(state, message);
    }
    let base_index = snapshot.base_indices[index];
    if let Some(base) = base_rows.get_mut(base_index) {
        base.row = snapshot.rows[index].clone();
    }
    bulk_row_success(row.row_number, None)
}

fn bulk_delete_rows(
    base_rows: &mut [BaseRow],
    snapshot: &mut SnapshotRows,
    row: &BulkRow,
) -> BulkRowResult {
    let index = match locate_absolute_row(snapshot, row.row_number) {
        Ok(index) => index,
        Err((state, message)) => return bulk_row_failure(state, message),
    };
    snapshot.deleted[index] = true;
    let base_index = snapshot.base_indices[index];
    if let Some(base) = base_rows.get_mut(base_index) {
        base.deleted = true;
    }
    bulk_row_success(row.row_number, None)
}
