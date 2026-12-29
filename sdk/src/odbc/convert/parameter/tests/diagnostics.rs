use super::*;

#[test]
fn conversion_diagnostics_do_not_echo_the_bound_text() {
    const SENTINEL: &str = "s3cr3t-value";

    // A text that is not a date, time, timestamp, or numeric literal names
    // the expected family but not the value it rejected.
    for target in [
        SQL_TYPE_DATE,
        SQL_DATE,
        SQL_TYPE_TIME,
        SQL_TIME,
        SQL_TYPE_TIMESTAMP,
        SQL_TIMESTAMP,
    ] {
        let error = character_diagnostic(SENTINEL, target, 10, 0);
        assert_eq!(error.sql_state, "22018", "target {target}");
        assert!(
            !error.message.contains(SENTINEL),
            "target {target}: {}",
            error.message
        );
    }
    for target in [SQL_INTEGER, SQL_DECIMAL] {
        let error = character_diagnostic(SENTINEL, target, 10, 0);
        assert_eq!(error.sql_state, "22018", "target {target}");
        assert!(
            !error.message.contains(SENTINEL),
            "target {target}: {}",
            error.message
        );
    }

    // Whole-digit loss and fractional truncation to an integer target.
    for (text, expected) in [("2147483648", "22001"), ("3.5", "22001")] {
        let error = character_diagnostic(text, SQL_INTEGER, 0, 0);
        assert_eq!(error.sql_state, expected, "text {text}");
        assert!(
            !error.message.contains(text),
            "text {text}: {}",
            error.message
        );
    }

    // Decimal target: numeric literal, fractional truncation at the bound
    // scale, whole-digit loss for the bound precision, and the
    // representable domain.
    for (text, column_size, decimal_digits, expected) in [
        (SENTINEL, 10, 0, "22018"),
        ("1.2345", 10, 2, "22001"),
        ("1234", 2, 0, "22001"),
        ("99999999999999999999", 38, 0, "22003"),
    ] {
        let error = character_diagnostic(text, SQL_DECIMAL, column_size, decimal_digits);
        assert_eq!(error.sql_state, expected, "text {text}");
        assert!(
            !error.message.contains(text),
            "text {text}: {}",
            error.message
        );
    }
}

#[test]
fn conversion_diagnostics_do_not_echo_the_bound_double() {
    const SENTINEL: f64 = 1.0e19;
    let sentinel = SENTINEL.to_string();

    // An approximate value out of range for an integer target.
    let error = double_diagnostic(SENTINEL, SQL_INTEGER, 0, 0);
    assert_eq!(error.sql_state, "22003");
    assert!(
        !error.message.contains(sentinel.as_str()),
        "{}",
        error.message
    );

    // The representable decimal domain.
    let error = double_diagnostic(SENTINEL, SQL_DECIMAL, 38, 0);
    assert_eq!(error.sql_state, "22003");
    assert!(
        !error.message.contains(sentinel.as_str()),
        "{}",
        error.message
    );

    // A whole-digit loss against the bound precision.
    const PRECISION_VALUE: f64 = 98_765.0;
    let precision_value = PRECISION_VALUE.to_string();
    let error = double_diagnostic(PRECISION_VALUE, SQL_DECIMAL, 3, 0);
    assert_eq!(error.sql_state, "22003");
    assert!(
        !error.message.contains(precision_value.as_str()),
        "{}",
        error.message
    );
}

#[test]
fn conversion_diagnostics_do_not_echo_the_bound_bit_or_binary_text() {
    // Character to bit: a fractional value is 22001 and a whole value
    // outside the domain is 22003; neither names the parsed number.
    for (text, expected) in [("1.5", "22001"), ("2", "22003")] {
        let error = character_diagnostic(text, SQL_BIT, 0, 0);
        assert_eq!(error.sql_state, expected, "text {text}");
        assert!(
            !error.message.contains(text),
            "text {text}: {}",
            error.message
        );
    }

    // Character to binary: a non-hexadecimal pair is 22018 and does not
    // echo the sentinel text or its decimal code units.
    let error = character_hex_result(b"zz", 2, SQL_BINARY, 2).expect_err("a non-hexadecimal pair");
    assert_eq!(error.sql_state, "22018");
    assert!(!error.message.contains("zz"), "{}", error.message);
    assert!(!error.message.contains("122"), "{}", error.message);
}
