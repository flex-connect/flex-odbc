//! Green behavior-preservation guard for the MEM012-positioned-row-double-clone positioned-row double-clone
//! spec (`docs/test-specs/phase-0/refactor-m12-positioned-row-clone.md`).
//!
//! `take_positioned_row` clones the page row and then clones that clone into
//! `Cursor.current`. The fix keeps the same observable behavior while cloning
//! the row at most once. `Cursor` fields are private to
//! `sdk/src/odbc/result_set.rs`, so the red allocation-count assertion is an
//! in-crate unit test required by the spec; these tests guard the observable
//! cursor behavior through the public result-set methods directly: the
//! returned row and `current_row()` equal the page row, the absolute row
//! number follows the requested row, repeated and earlier positioning work,
//! the current-row branch answers a row outside the buffered page, deleted
//! rows stay invalid, an exhausted cursor returns `None`, and static
//! `next_rowset` steps keep returning the positioned rows.

#![allow(clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use flex_odbc::odbc::result_set::{CursorStep, CursorType, ResultSet, RowsetStep};
use flex_odbc_proto::{Cell, Page, Result as ResultMeta, Row, Value, value};

/// The returned positioned row may be shared (`Arc<Row>`) after the fix; both
/// forms expose the same `Row` data.
trait AsRow {
    fn as_row(&self) -> &Row;
}

impl AsRow for Row {
    fn as_row(&self) -> &Row {
        self
    }
}

impl AsRow for Arc<Row> {
    fn as_row(&self) -> &Row {
        self
    }
}

/// Assert a returned/shared row equals the expected proto row.
fn assert_row<T: AsRow>(actual: &T, expected: &Row) {
    assert_eq!(actual.as_row(), expected);
}

fn text_row(bookmark: u64, text: &str) -> Row {
    Row {
        cells: vec![Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Text(text.to_owned())),
            }),
        }],
        bookmark,
    }
}

fn page(rows: Vec<Row>, first_row: u64, row_count: u64, has_more: bool) -> Page {
    Page {
        rows,
        has_more,
        first_row,
        row_count,
    }
}

fn static_result(rows: Vec<Row>, first_row: u64, row_count: u64, has_more: bool) -> ResultSet {
    ResultSet::from_page(
        ResultMeta::default(),
        page(rows, first_row, row_count, has_more),
        0,
        CursorType::Static,
    )
    .expect("valid static page")
}

/// Match a row step without naming or binding the row payload field (the
/// pinned `RowSource` enum after PRF021-static-cursor-row-double-clone); page rows are verified through
/// `row_at`.
fn expect_rowstep(step: &RowsetStep) -> (usize, usize) {
    match step {
        RowsetStep::Row { number, index, .. } => (*number, *index),
        _ => panic!("expected a RowsetStep::Row"),
    }
}

/// Positioning on a buffered page row returns that row, makes it current,
/// reports its absolute number, and repeats for the same and earlier rows.
#[test]
fn page_positioning_returns_and_keeps_the_page_row() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let row3 = text_row(3, "three");
    let mut result_set = static_result(vec![row1.clone(), row2.clone(), row3.clone()], 1, 4, true);

    let returned = result_set.cursor.take_positioned_row(2).expect("row 2");
    assert_row(&returned, &row2);
    assert_eq!(result_set.cursor.current_row(), Some(&row2));
    assert_eq!(result_set.cursor.row_number(), 2);
    assert!(result_set.cursor.current_is_valid());

    let repeated = result_set
        .cursor
        .take_positioned_row(2)
        .expect("row 2 again");
    assert_row(&repeated, &row2);
    assert_eq!(result_set.cursor.current_row(), Some(&row2));
    assert_eq!(result_set.cursor.row_number(), 2);

    let next = result_set.cursor.take_positioned_row(3).expect("row 3");
    assert_row(&next, &row3);
    assert_eq!(result_set.cursor.current_row(), Some(&row3));
    assert_eq!(result_set.cursor.row_number(), 3);

    let earlier = result_set.cursor.take_positioned_row(1).expect("row 1");
    assert_row(&earlier, &row1);
    assert_eq!(result_set.cursor.current_row(), Some(&row1));
    assert_eq!(result_set.cursor.row_number(), 1);
    assert_eq!(result_set.cursor.row_at(1), Some(row1));
    assert_eq!(result_set.cursor.row_at(3), Some(row3));
}

/// A row outside the buffered page is positionable only while it is the
/// current row; the current-row branch returns it and leaves the page intact.
#[test]
fn a_row_outside_the_page_is_positioned_from_the_current_row() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let row3 = text_row(3, "three");
    let row4 = text_row(4, "four");
    let mut result_set = static_result(vec![row1, row2.clone()], 1, 4, true);
    assert!(
        result_set
            .cursor
            .load_page_at(page(vec![row3.clone(), row4], 3, 4, false), 3)
            .expect("valid addressed page")
    );
    result_set.cursor.install_rowset_current(row2.clone(), 2);

    let returned = result_set
        .cursor
        .take_positioned_row(2)
        .expect("current row 2");
    assert_row(&returned, &row2);
    assert_eq!(result_set.cursor.current_row(), Some(&row2));
    assert_eq!(result_set.cursor.row_number(), 2);
    assert!(result_set.cursor.current_is_valid());

    // Neither in the page nor current: not positionable.
    assert!(result_set.cursor.take_positioned_row(1).is_none());
    assert_eq!(result_set.cursor.row_number(), 2);
    assert_eq!(result_set.cursor.current_row(), Some(&row2));

    let page_row = result_set
        .cursor
        .take_positioned_row(3)
        .expect("page row 3");
    assert_row(&page_row, &row3);
    assert_eq!(result_set.cursor.current_row(), Some(&row3));
    assert_eq!(result_set.cursor.row_number(), 3);

    // Row 2 left the page earlier and is no longer the current row.
    assert!(result_set.cursor.take_positioned_row(2).is_none());
    assert_eq!(result_set.cursor.row_number(), 3);
}

/// A deleted positioned row is returned with its data but is not valid.
#[test]
fn a_deleted_positioned_row_is_not_valid() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let row3 = text_row(3, "three");
    let mut result_set = static_result(vec![row1.clone(), row2.clone(), row3], 1, 3, false);

    result_set.cursor.mark_row_deleted(2);
    assert!(!result_set.cursor.current_is_valid());

    let returned = result_set
        .cursor
        .take_positioned_row(2)
        .expect("deleted row 2");
    assert_row(&returned, &row2);
    assert_eq!(result_set.cursor.current_row(), Some(&row2));
    assert_eq!(result_set.cursor.row_number(), 2);
    assert!(!result_set.cursor.current_is_valid());

    let valid = result_set.cursor.take_positioned_row(1).expect("row 1");
    assert_row(&valid, &row1);
    assert!(result_set.cursor.current_is_valid());

    let deleted_again = result_set
        .cursor
        .take_positioned_row(2)
        .expect("deleted row 2 again");
    assert_row(&deleted_again, &row2);
    assert!(!result_set.cursor.current_is_valid());
    assert_eq!(result_set.cursor.row_at(2), Some(row2));
}

/// Once the cursor is exhausted, no row is positionable even if the row number
/// still names the last delivered row.
#[test]
fn an_exhausted_cursor_has_no_positioned_row() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let mut result_set = static_result(vec![row1, row2], 1, 2, false);
    assert_eq!(result_set.cursor.advance(), CursorStep::Row);
    assert_eq!(result_set.cursor.advance(), CursorStep::Row);
    assert_eq!(result_set.cursor.advance(), CursorStep::NoData);

    assert!(result_set.cursor.take_positioned_row(2).is_none());
    assert!(result_set.cursor.take_positioned_row(1).is_none());
    assert_eq!(result_set.cursor.row_number(), 2);
    assert!(result_set.cursor.current_row().is_none());
    assert!(!result_set.cursor.current_is_valid());
}

/// `replace_rowset_row` updates the page row and the current row;
/// `load_page_at` replaces the page while the current row stays addressable.
#[test]
fn replacing_a_row_and_reloading_a_page_preserve_the_current_row() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let updated = text_row(1, "updated");
    let mut result_set = static_result(vec![row1, row2.clone()], 1, 2, false);

    result_set.cursor.replace_rowset_row(updated.clone(), 1);
    assert_eq!(result_set.cursor.row_at(1), Some(updated.clone()));
    assert_eq!(result_set.cursor.current_row(), Some(&updated));
    assert_eq!(result_set.cursor.row_number(), 1);

    let returned = result_set
        .cursor
        .take_positioned_row(1)
        .expect("updated row 1");
    assert_row(&returned, &updated);
    assert_eq!(result_set.cursor.current_row(), Some(&updated));

    assert!(
        result_set
            .cursor
            .load_page_at(page(vec![row2.clone()], 2, 2, false), 2)
            .expect("valid addressed page")
    );
    let kept = result_set
        .cursor
        .take_positioned_row(1)
        .expect("current row 1");
    assert_row(&kept, &updated);
    assert_eq!(result_set.cursor.current_row(), Some(&updated));
    assert_eq!(result_set.cursor.row_number(), 1);
    assert_eq!(result_set.cursor.row_at(1), Some(updated));

    let page_row = result_set
        .cursor
        .take_positioned_row(2)
        .expect("page row 2");
    assert_row(&page_row, &row2);
    assert_eq!(result_set.cursor.current_row(), Some(&row2));
}

/// Static `next_rowset` steps return the page rows by absolute position, stop
/// at the clamped snapshot count, and answer a row outside the page from the
/// installed current row.
#[test]
fn static_rowset_steps_return_the_positioned_rows() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let row3 = text_row(3, "three");
    let row4 = text_row(4, "four");
    let mut result_set = static_result(vec![row1.clone(), row2.clone(), row3.clone()], 1, 4, true);

    assert_eq!(
        expect_rowstep(&result_set.cursor.next_rowset(CursorType::Static, 1, 0)),
        (1, 0)
    );
    assert_eq!(result_set.cursor.row_at(1), Some(row1.clone()));
    assert_eq!(result_set.cursor.current_row(), Some(&row1));
    assert_eq!(
        expect_rowstep(&result_set.cursor.next_rowset(CursorType::Static, 1, 1)),
        (2, 1)
    );
    assert_eq!(result_set.cursor.row_at(2), Some(row2));
    assert_eq!(
        expect_rowstep(&result_set.cursor.next_rowset(CursorType::Static, 1, 2)),
        (3, 2)
    );
    assert_eq!(result_set.cursor.row_at(3), Some(row3));
    assert_eq!(
        result_set.cursor.next_rowset(CursorType::Static, 1, 3),
        RowsetStep::Done
    );
    assert_eq!(
        result_set.cursor.next_rowset(CursorType::Static, 1, 4),
        RowsetStep::Done
    );

    result_set.cursor.install_rowset_current(row4.clone(), 4);
    assert_eq!(
        expect_rowstep(&result_set.cursor.next_rowset(CursorType::Static, 1, 3)),
        (4, 3)
    );
    assert_eq!(result_set.cursor.row_at(4), Some(row4.clone()));
    assert_eq!(result_set.cursor.current_row(), Some(&row4));
}
