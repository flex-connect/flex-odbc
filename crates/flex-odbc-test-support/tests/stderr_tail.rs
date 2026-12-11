//! The bounded stderr capture used by the gRPC forwarder.

use std::io::Cursor;

use flex_odbc_test_support::{STDERR_TAIL_CAP, StderrTail, read_capped_line};

#[test]
fn lines_are_retained_in_order() {
    let tail = StderrTail::new();
    tail.push_line("alpha");
    tail.push_line("beta");
    assert_eq!(tail.snapshot(), "alpha\nbeta");
}

#[test]
fn the_oldest_whole_lines_are_evicted_at_the_cap() {
    const LINE_LEN: usize = 1024;
    const TOTAL: usize = 500;
    let tail = StderrTail::new();
    let line = |index: usize| format!("{index:04}{}", "x".repeat(LINE_LEN - 4));
    for index in 0..TOTAL {
        tail.push_line(&line(index));
    }

    // `k` lines take `k * LINE_LEN + (k - 1)` bytes, so this many fit.
    let retained = (STDERR_TAIL_CAP + 1) / (LINE_LEN + 1);
    let snapshot = tail.snapshot();
    let lines: Vec<&str> = snapshot.lines().collect();
    assert_eq!(lines.len(), retained, "the tail keeps whole lines only");
    assert!(snapshot.len() <= STDERR_TAIL_CAP);
    assert!(
        lines.iter().all(|line| line.len() == LINE_LEN),
        "no retained line is truncated"
    );
    // The oldest retained line is the first one that fits, and the newest
    // line is present whole.
    assert_eq!(lines[0], line(TOTAL - retained));
    assert_eq!(lines[retained - 1], line(TOTAL - 1));
}

#[test]
fn a_single_line_longer_than_the_cap_keeps_its_tail() {
    let tail = StderrTail::new();
    let long = "y".repeat(STDERR_TAIL_CAP + 100);
    tail.push_line(&long);

    let snapshot = tail.snapshot();
    assert_eq!(snapshot.len(), STDERR_TAIL_CAP);
    assert!(long.ends_with(&snapshot), "the newest bytes are kept");
}

#[test]
fn the_reader_caps_one_over_long_line_and_still_consumes_it() {
    // `Cursor::fill_buf` exposes its input without copying, so this exercises
    // the reader's own retention: the line is three caps long while the
    // retained text never exceeds one cap.
    let mut input = vec![b'z'; STDERR_TAIL_CAP * 3];
    let mut reader = Cursor::new(&mut input[..]);
    let mut buffer = Vec::new();

    let line = read_capped_line(&mut reader, &mut buffer)
        .expect("read the over-long line")
        .expect("one line");
    assert_eq!(line.len(), STDERR_TAIL_CAP);
    assert_eq!(line, "z".repeat(STDERR_TAIL_CAP));
    assert!(
        read_capped_line(&mut reader, &mut buffer)
            .expect("read past the line")
            .is_none(),
        "the whole line was consumed"
    );
}

#[test]
fn the_reader_strips_line_endings_like_bufread_lines() {
    let mut reader = Cursor::new(b"alpha\r\nbeta\nlone\r".to_vec());
    let mut buffer = Vec::new();
    assert_eq!(
        read_capped_line(&mut reader, &mut buffer).expect("read alpha"),
        Some("alpha".to_owned())
    );
    assert_eq!(
        read_capped_line(&mut reader, &mut buffer).expect("read beta"),
        Some("beta".to_owned())
    );
    // A lone trailing `\r` is not a line ending; `BufRead::lines` keeps it.
    assert_eq!(
        read_capped_line(&mut reader, &mut buffer).expect("read lone"),
        Some("lone\r".to_owned())
    );
    assert_eq!(
        read_capped_line(&mut reader, &mut buffer).expect("read end"),
        None
    );
}
