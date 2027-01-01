//! Green behavior-preservation guard for the PRF021-static-cursor-row-double-clone static-cursor rowset clone
//! spec (`docs/test-specs/phase-0/refactor-p21-static-cursor-row-clone.md`).
//!
//! A static rowset currently clones every page row through
//! `take_positioned_row` and overwrites `Cursor.current` per row. The fix
//! copies only the first row of the rowset into `current` and reads the later
//! rows in place by page index, so the `RowsetStep::Row` payload changes
//! shape. These tests ignore the payload field, match only `number`/`index`,
//! and guard the observable cursor behavior through the public result-set
//! methods: static rowset steps and their numbers/indexes, `Done` past the
//! snapshot or page, page rows left intact, positioned-row and `current_row`
//! behavior, deleted/updated marks, page replacement and the current-row
//! fallback, forward-only advance, and `needs_page` /
//! `static_rowset_buffered`.

#![allow(clippy::expect_used, clippy::needless_pass_by_value, clippy::panic)]

use std::sync::Arc;

use flex_odbc::odbc::result_set::{CursorStep, CursorType, ResultSet, RowsetStep};
use flex_odbc_proto::{Cell, Page, Result as ResultMeta, Row, Value, value};

/// The positioned row may be shared (`Arc<Row>`) or owned; both forms expose
/// the same `Row` data.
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

/// Match a row step without naming or binding the row payload field, which
/// may become an owned row or a page index after the fix.
fn expect_rowstep(step: RowsetStep) -> (usize, usize) {
    match step {
        RowsetStep::Row { number, index, .. } => (number, index),
        _ => panic!("expected a RowsetStep::Row"),
    }
}

fn expect_done(step: RowsetStep) {
    assert!(
        matches!(step, RowsetStep::Done),
        "expected RowsetStep::Done"
    );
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

fn forward_result(rows: Vec<Row>, row_count: u64, has_more: bool) -> ResultSet {
    ResultSet::new(ResultMeta::default(), page(rows, 0, row_count, has_more))
}

/// Static `next_rowset` steps follow the absolute position: the rowset's
/// numbers and indexes advance with `start + filled`, `Done` is returned past
/// the buffered page or past the snapshot, and the page rows stay intact.
#[test]
fn static_rowset_steps_follow_absolute_rows_and_page_rows_stay_intact() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let row3 = text_row(3, "three");
    let mut result_set = static_result(vec![row1.clone(), row2.clone(), row3.clone()], 1, 4, true);

    let mut step = result_set.cursor.next_rowset(CursorType::Static, 1, 0);
    assert_eq!(expect_rowstep(step), (1, 0));
    step = result_set.cursor.next_rowset(CursorType::Static, 1, 1);
    assert_eq!(expect_rowstep(step), (2, 1));
    step = result_set.cursor.next_rowset(CursorType::Static, 1, 2);
    assert_eq!(expect_rowstep(step), (3, 2));
    // Row 4 is in the snapshot but not in the buffered page; row 5 is past
    // the snapshot.
    expect_done(result_set.cursor.next_rowset(CursorType::Static, 1, 3));
    expect_done(result_set.cursor.next_rowset(CursorType::Static, 1, 4));

    // The page rows were not consumed or mutated by the rowset steps.
    assert_eq!(result_set.cursor.row_at(1), Some(row1.clone()));
    assert_eq!(result_set.cursor.row_at(2), Some(row2.clone()));
    assert_eq!(result_set.cursor.row_at(3), Some(row3.clone()));
    assert_eq!(result_set.cursor.row_at(4), None);

    // The same page still answers a later rowset with a non-1 start.
    step = result_set.cursor.next_rowset(CursorType::Static, 2, 0);
    assert_eq!(expect_rowstep(step), (2, 0));
    step = result_set.cursor.next_rowset(CursorType::Static, 2, 1);
    assert_eq!(expect_rowstep(step), (3, 1));
    expect_done(result_set.cursor.next_rowset(CursorType::Static, 2, 2));
    expect_done(result_set.cursor.next_rowset(CursorType::Static, 2, 3));

    // Positioning still returns the untouched page rows afterwards.
    for (absolute, expected) in [(1, &row1), (2, &row2), (3, &row3)] {
        let returned = result_set
            .cursor
            .take_positioned_row(absolute)
            .expect("page row");
        assert_row(&returned, expected);
        assert_eq!(result_set.cursor.current_row(), Some(expected));
        assert_eq!(result_set.cursor.row_number(), absolute);
        assert!(result_set.cursor.current_is_valid());
    }
    assert_eq!(result_set.cursor.row_at(1), Some(row1));
    assert_eq!(result_set.cursor.row_at(2), Some(row2));
    assert_eq!(result_set.cursor.row_at(3), Some(row3));
}

/// `take_positioned_row` and `row_at` return the page rows, make the requested
/// row current, and keep its absolute number and validity.
#[test]
fn positioning_a_page_row_updates_current_row_and_row_number() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let row3 = text_row(3, "three");
    let mut result_set = static_result(vec![row1.clone(), row2.clone(), row3.clone()], 1, 3, false);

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

    let later = result_set.cursor.take_positioned_row(3).expect("row 3");
    assert_row(&later, &row3);
    assert_eq!(result_set.cursor.current_row(), Some(&row3));
    assert_eq!(result_set.cursor.row_number(), 3);

    let earlier = result_set.cursor.take_positioned_row(1).expect("row 1");
    assert_row(&earlier, &row1);
    assert_eq!(result_set.cursor.current_row(), Some(&row1));
    assert_eq!(result_set.cursor.row_number(), 1);
    assert_eq!(result_set.cursor.row_at(1), Some(row1));
    assert_eq!(result_set.cursor.row_at(2), Some(row2));
    assert_eq!(result_set.cursor.row_at(3), Some(row3));
}

/// Deleted and updated marks survive the static rowset steps and still decide
/// validity when a row is positioned.
#[test]
fn static_rowset_preserves_deleted_and_updated_marks() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let row3 = text_row(3, "three");
    let row4 = text_row(4, "four");
    let mut result_set = static_result(
        vec![row1.clone(), row2.clone(), row3.clone(), row4.clone()],
        1,
        4,
        false,
    );

    result_set.cursor.mark_row_deleted(2);
    result_set.cursor.mark_row_updated(3);
    // A deleted row cannot also carry the updated mark.
    result_set.cursor.mark_row_updated(2);

    for filled in 0..4 {
        let step = result_set.cursor.next_rowset(CursorType::Static, 1, filled);
        assert_eq!(expect_rowstep(step), (filled + 1, filled));
    }

    assert!(result_set.cursor.row_is_deleted(2));
    assert!(!result_set.cursor.row_is_deleted(3));
    assert!(result_set.cursor.row_is_updated(3));
    assert!(!result_set.cursor.row_is_updated(2));
    assert_eq!(result_set.cursor.row_at(1), Some(row1));
    assert_eq!(result_set.cursor.row_at(2), Some(row2.clone()));
    assert_eq!(result_set.cursor.row_at(3), Some(row3.clone()));
    assert_eq!(result_set.cursor.row_at(4), Some(row4));

    let deleted = result_set
        .cursor
        .take_positioned_row(2)
        .expect("deleted row 2");
    assert_row(&deleted, &row2);
    assert_eq!(result_set.cursor.current_row(), Some(&row2));
    assert!(!result_set.cursor.current_is_valid());

    let updated = result_set
        .cursor
        .take_positioned_row(3)
        .expect("updated row 3");
    assert_row(&updated, &row3);
    assert_eq!(result_set.cursor.current_row(), Some(&row3));
    assert_eq!(result_set.cursor.row_number(), 3);
    assert!(result_set.cursor.current_is_valid());
    assert!(result_set.cursor.row_is_updated(3));

    result_set.cursor.clear_row_updated(3);
    assert!(!result_set.cursor.row_is_updated(3));
}

/// Replacing a buffered row keeps it current and addressable; after a page
/// replacement an earlier current row still answers from the current-row
/// fallback while the page rows keep winning.
#[test]
fn replacing_a_row_and_reloading_a_page_keep_the_current_row() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let updated1 = text_row(1, "updated");
    let row3 = text_row(3, "three");
    let row4 = text_row(4, "four");
    let mut result_set = static_result(vec![row1, row2], 1, 4, true);

    result_set.cursor.replace_rowset_row(updated1.clone(), 1);
    assert_eq!(result_set.cursor.row_at(1), Some(updated1.clone()));
    assert_eq!(result_set.cursor.current_row(), Some(&updated1));
    assert_eq!(result_set.cursor.row_number(), 1);
    let returned = result_set
        .cursor
        .take_positioned_row(1)
        .expect("updated row 1");
    assert_row(&returned, &updated1);
    assert_eq!(result_set.cursor.current_row(), Some(&updated1));

    assert!(
        result_set
            .cursor
            .load_page_at(page(vec![row3.clone(), row4.clone()], 3, 4, false), 3)
            .expect("valid addressed page")
    );

    // Row 1 is outside the new page but is still the current row.
    let kept = result_set
        .cursor
        .take_positioned_row(1)
        .expect("current row 1");
    assert_row(&kept, &updated1);
    assert_eq!(result_set.cursor.current_row(), Some(&updated1));
    assert_eq!(result_set.cursor.row_number(), 1);
    assert!(result_set.cursor.current_is_valid());
    assert_eq!(result_set.cursor.row_at(1), Some(updated1.clone()));
    assert_eq!(result_set.cursor.row_at(3), Some(row3.clone()));
    assert_eq!(result_set.cursor.row_at(4), Some(row4));

    // Row 2 is neither in the page nor current: not positionable, state kept.
    assert!(result_set.cursor.take_positioned_row(2).is_none());
    assert_eq!(result_set.cursor.row_number(), 1);
    assert_eq!(result_set.cursor.current_row(), Some(&updated1));
    assert!(result_set.cursor.current_is_valid());

    // Page rows position normally; once row 3 is current, row 1 is no longer
    // reachable outside the page.
    let page_row = result_set
        .cursor
        .take_positioned_row(3)
        .expect("page row 3");
    assert_row(&page_row, &row3);
    assert_eq!(result_set.cursor.current_row(), Some(&row3));
    assert_eq!(result_set.cursor.row_number(), 3);
    assert!(result_set.cursor.take_positioned_row(1).is_none());
    assert_eq!(result_set.cursor.row_number(), 3);
    assert_eq!(result_set.cursor.current_row(), Some(&row3));
}

/// Forward-only `advance` and `next_rowset` keep consuming the page in order
/// and report `More`/`NeedPage` when the consumed page has more rows.
#[test]
fn forward_only_advance_and_rowset_steps_are_unchanged() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let mut result_set = forward_result(vec![row1.clone(), row2.clone()], 2, false);
    assert_eq!(result_set.cursor.advance(), CursorStep::Row);
    assert_eq!(result_set.cursor.current_row(), Some(&row1));
    assert_eq!(result_set.cursor.row_number(), 1);
    assert_eq!(result_set.cursor.advance(), CursorStep::Row);
    assert_eq!(result_set.cursor.current_row(), Some(&row2));
    assert_eq!(result_set.cursor.row_number(), 2);
    assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    assert!(result_set.cursor.current_row().is_none());
    assert!(!result_set.cursor.current_is_valid());

    let mut result_set = forward_result(vec![row1, row2], 2, false);
    assert_eq!(
        expect_rowstep(result_set.cursor.next_rowset(CursorType::ForwardOnly, 1, 0)),
        (1, 0)
    );
    assert_eq!(
        expect_rowstep(result_set.cursor.next_rowset(CursorType::ForwardOnly, 1, 1)),
        (2, 1)
    );
    expect_done(result_set.cursor.next_rowset(CursorType::ForwardOnly, 1, 2));

    let row1 = text_row(1, "one");
    let mut result_set = forward_result(vec![row1], 1, true);
    assert_eq!(result_set.cursor.advance(), CursorStep::Row);
    assert_eq!(result_set.cursor.advance(), CursorStep::More);
    let mut result_set = forward_result(vec![text_row(1, "one")], 1, true);
    assert_eq!(
        expect_rowstep(result_set.cursor.next_rowset(CursorType::ForwardOnly, 1, 0)),
        (1, 0)
    );
    assert!(matches!(
        result_set.cursor.next_rowset(CursorType::ForwardOnly, 1, 1),
        RowsetStep::NeedPage { start_row: 0 }
    ));
}

/// `static_rowset_buffered` and `needs_page` keep the buffered-page rules:
/// covered rowsets need no page, rowsets leaving or preceding the page request
/// its start row, and a snapshot-ending page covers the rest of the snapshot.
#[test]
fn static_rowset_buffering_and_needs_page_are_unchanged() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let row3 = text_row(3, "three");
    let row4 = text_row(4, "four");
    let mut result_set = static_result(vec![row1, row2], 1, 4, true);

    assert!(result_set.cursor.static_rowset_buffered(1, 2));
    assert!(result_set.cursor.static_rowset_buffered(2, 1));
    assert!(!result_set.cursor.static_rowset_buffered(2, 2));
    assert!(result_set.cursor.static_rowset_buffered(5, 1));
    assert!(result_set.cursor.static_rowset_buffered(3, 0));
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 1, 0, 2),
        None
    );
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 1, 1, 2),
        None
    );
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 1, 2, 2),
        None
    );
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 2, 0, 2),
        Some(2)
    );
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 1, 1, 3),
        Some(2)
    );
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 5, 0, 1),
        None
    );
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 3, 0, 0),
        None
    );

    assert!(
        result_set
            .cursor
            .load_page_at(page(vec![row3, row4], 3, 4, false), 3)
            .expect("valid addressed page")
    );
    assert!(result_set.cursor.static_rowset_buffered(3, 5));
    assert!(result_set.cursor.static_rowset_buffered(3, 2));
    assert!(!result_set.cursor.static_rowset_buffered(1, 1));
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 3, 0, 5),
        None
    );
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 3, 0, 2),
        None
    );
    assert_eq!(
        result_set.cursor.needs_page(CursorType::Static, 1, 0, 1),
        Some(1)
    );
}

/// An exhausted static cursor returns `Done` from `next_rowset` for every in-
/// snapshot row and has no positioned row.
#[test]
fn an_exhausted_static_cursor_has_no_rowset_step() {
    let row1 = text_row(1, "one");
    let row2 = text_row(2, "two");
    let mut result_set = static_result(vec![row1, row2], 1, 2, false);
    assert_eq!(result_set.cursor.advance(), CursorStep::Row);
    assert_eq!(result_set.cursor.advance(), CursorStep::Row);
    assert_eq!(result_set.cursor.advance(), CursorStep::NoData);

    expect_done(result_set.cursor.next_rowset(CursorType::Static, 1, 0));
    expect_done(result_set.cursor.next_rowset(CursorType::Static, 2, 0));
    expect_done(result_set.cursor.next_rowset(CursorType::Static, 3, 0));
    assert!(result_set.cursor.take_positioned_row(1).is_none());
    assert!(result_set.cursor.take_positioned_row(2).is_none());
    assert_eq!(result_set.cursor.row_number(), 2);
    assert!(result_set.cursor.current_row().is_none());
    assert!(!result_set.cursor.current_is_valid());
}
