//! Host SQL normalization: dialect-neutral ODBC escape unescaping (ADR 0043).
//!
//! The host normalizes SQL text before it is placed on the wire unless the
//! sidecar opts out with `HelloResponse.supports_raw_sql` (ADR 0022 §4,
//! ADR 0043 §4). [`Normalizer`] is the single entry point: it owns a
//! [`DialectProfile`] (ordered [`Rewrite`] passes, an optional
//! [`SqlTranslator`], and the scanner's [`ScanRules`]) and runs the pipeline in
//! [`Mode::Normalized`] or returns the input unchanged in [`Mode::Raw`]. Every
//! `SqlDialect` value resolves to the same dialect-neutral profile;
//! [`mappings::normalize_units`] and [`mappings::normalize_ansi`] are thin
//! wrappers over it in normalized mode.

pub mod engine;
pub mod mappings;

use engine::{Token, build_match_table, scan_units};

pub use crate::sql_dialect::SqlDialect;

/// Whether the host normalizes or forwards raw text (sidecar opt-out).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Normalized,
    Raw,
}

/// One conservative rewrite pass over a scanned SQL text.
pub(crate) trait Rewrite: Send + Sync {
    #[allow(dead_code)] // read by tests and diagnostics.
    fn name(&self) -> &'static str;
    fn rewrite(&self, text: &SqlText<'_>) -> Vec<u16>;
}

/// The scanned view shared by rewrites: code units, preserved-construct
/// tokens, and the brace/paren match table.
#[allow(dead_code)] // `tokens`/`table` are read by fake rewrites in tests.
pub(crate) struct SqlText<'a> {
    pub units: &'a [u16],
    pub tokens: &'a [Token],
    pub table: &'a [usize],
}

/// An injected parser/translator for a dialect that needs more than
/// conservative rewrites.
pub(crate) trait SqlTranslator: Send + Sync {
    #[allow(dead_code)] // read by the fake translator in tests.
    fn name(&self) -> &'static str;
    /// Translate one statement to strict ANSI/non-ODBC. `None` means the
    /// translator does not recognize the text; the host passes it through
    /// unchanged (never rejects).
    fn translate(&self, text: &str) -> Option<String>;
}

/// The scanner's dialect-specific preserved constructs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScanRules {
    pub bracket_identifiers: bool,
}

/// A dialect profile: ordered rewrites, an optional translator, and the
/// scanner rules.
pub(crate) struct DialectProfile {
    #[allow(dead_code)] // exposed through `Normalizer::name`.
    pub(crate) name: &'static str,
    pub(crate) rewrites: Vec<Box<dyn Rewrite>>,
    pub(crate) translator: Option<Box<dyn SqlTranslator>>,
    pub(crate) scan_rules: ScanRules,
}

/// The host's single normalization entry point.
pub(crate) struct Normalizer {
    profile: DialectProfile,
}

impl Normalizer {
    /// Build the dialect-neutral profile labeled with `dialect`'s key name.
    pub(crate) fn for_dialect(dialect: SqlDialect) -> Self {
        Self::from_profile(DialectProfile {
            name: dialect.as_str(),
            rewrites: vec![Box::new(mappings::OdbcEscapeRewrite)],
            translator: None,
            scan_rules: ScanRules {
                bracket_identifiers: false,
            },
        })
    }

    /// Build a normalizer from an explicit profile.
    pub(crate) fn from_profile(profile: DialectProfile) -> Self {
        Self { profile }
    }

    /// Normalize a `[u16]` code-unit SQL text.
    ///
    /// `Mode::Raw` returns the input unchanged with no scan, rewrite, or
    /// translator. `Mode::Normalized` scans once, runs each rewrite in
    /// registration order (re-scanning after a rewrite that changes the text),
    /// then calls the translator when present and the text is valid UTF-16.
    pub(crate) fn normalize_units(&self, units: &[u16], mode: Mode) -> Vec<u16> {
        if mode == Mode::Raw {
            return units.to_vec();
        }
        let rules = self.profile.scan_rules;
        let mut current = units.to_vec();
        let mut tokens = scan_units(&current, &rules);
        let mut table = build_match_table(&current, &tokens);
        for rewrite in &self.profile.rewrites {
            let text = SqlText {
                units: &current,
                tokens: &tokens,
                table: &table,
            };
            let next = rewrite.rewrite(&text);
            if next != current {
                current = next;
                tokens = scan_units(&current, &rules);
                table = build_match_table(&current, &tokens);
            }
        }
        if let Some(translator) = &self.profile.translator
            && let Ok(text) = String::from_utf16(&current)
            && let Some(translated) = translator.translate(&text)
        {
            current = translated.encode_utf16().collect();
        }
        current
    }

    /// Normalize SQL text supplied through an ANSI entrypoint.
    ///
    /// The input is decoded strictly from the active code page in both modes;
    /// invalid bytes return `None`. The decoded text is normalized once and
    /// returned directly, with no re-encode/decode round trip.
    pub(crate) fn normalize_ansi(&self, bytes: &[u8], mode: Mode) -> Option<String> {
        self.normalize_ansi_with(bytes, mode, crate::platform::decode_ansi_strict)
    }

    /// The `normalize_ansi` pipeline with an injected strict decoder.
    ///
    /// Production passes `platform::decode_ansi_strict`; the
    /// code-page-parameterized tests pass a decoder for a code page that has
    /// invalid bytes so the decode-failure path runs on any active code page.
    fn normalize_ansi_with(
        &self,
        bytes: &[u8],
        mode: Mode,
        decode: fn(&[u8]) -> Option<String>,
    ) -> Option<String> {
        let text = decode(bytes)?;
        let units: Vec<u16> = text.encode_utf16().collect();
        let normalized = self.normalize_units(&units, mode);
        String::from_utf16(&normalized).ok()
    }

    /// The scanner rules of the active profile.
    pub(crate) fn scan_rules(&self) -> ScanRules {
        self.profile.scan_rules
    }

    /// The profile name (`"tsql"`, `"postgres"`, or `"ansi"`).
    #[allow(dead_code)] // read by tests and diagnostics.
    pub(crate) fn name(&self) -> &'static str {
        self.profile.name
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::Value;

    use super::*;

    fn golden() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../test-data/expected/sql-normalization.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
        serde_json::from_str(&text).expect("parse sql-normalization.json")
    }

    fn units_of(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn string_of(units: &[u16]) -> String {
        String::from_utf16(units).expect("valid UTF-16")
    }

    fn normalize_str(normalizer: &Normalizer, input: &str, mode: Mode) -> String {
        string_of(&normalizer.normalize_units(&units_of(input), mode))
    }

    fn case_str<'a>(case: &'a Value, key: &str) -> &'a str {
        case[key]
            .as_str()
            .unwrap_or_else(|| panic!("case field {key} is a string"))
    }

    fn case_units(case: &Value, key: &str) -> Vec<u16> {
        case[key]
            .as_array()
            .unwrap_or_else(|| panic!("case field {key} is an array"))
            .iter()
            .map(|unit| {
                u16::try_from(
                    unit.as_u64()
                        .unwrap_or_else(|| panic!("unit {unit} is an integer")),
                )
                .unwrap_or_else(|_| panic!("unit {unit} fits u16"))
            })
            .collect()
    }

    struct GoldenCase {
        label: String,
        input: Vec<u16>,
        expected: Vec<u16>,
        section: &'static str,
        is_wide: bool,
    }

    fn golden_cases(golden: &Value) -> Vec<GoldenCase> {
        let mut cases = Vec::new();
        for section in ["engine", "mappings"] {
            for group in ["cases", "ansi_cases"] {
                for case in golden[section][group]
                    .as_array()
                    .unwrap_or_else(|| panic!("{section}.{group} is an array"))
                {
                    let name = case_str(case, "name");
                    cases.push(GoldenCase {
                        label: format!("{section}.{group}/{name}"),
                        input: units_of(case_str(case, "input")),
                        expected: units_of(case_str(case, "expected")),
                        section,
                        is_wide: false,
                    });
                }
            }
            for case in golden[section]["wide_cases"]
                .as_array()
                .unwrap_or_else(|| panic!("{section}.wide_cases is an array"))
            {
                let name = case_str(case, "name");
                cases.push(GoldenCase {
                    label: format!("{section}.wide_cases/{name}"),
                    input: case_units(case, "input_units"),
                    expected: case_units(case, "expected_units"),
                    section,
                    is_wide: true,
                });
            }
        }
        for case in golden["passthrough"]["cases"]
            .as_array()
            .expect("passthrough.cases is an array")
        {
            let name = case_str(case, "name");
            cases.push(GoldenCase {
                label: format!("passthrough.cases/{name}"),
                input: units_of(case_str(case, "input")),
                expected: units_of(case_str(case, "expected")),
                section: "passthrough",
                is_wide: false,
            });
        }
        for case in golden["passthrough"]["wide_cases"]
            .as_array()
            .expect("passthrough.wide_cases is an array")
        {
            let name = case_str(case, "name");
            cases.push(GoldenCase {
                label: format!("passthrough.wide_cases/{name}"),
                input: case_units(case, "input_units"),
                expected: case_units(case, "expected_units"),
                section: "passthrough",
                is_wide: true,
            });
        }
        for pair in golden["fixtures"]["pairs"]
            .as_array()
            .expect("fixtures.pairs is an array")
        {
            let name = case_str(pair, "name");
            let raw = case_str(pair, "raw");
            let normalized = case_str(pair, "normalized");
            cases.push(GoldenCase {
                label: format!("fixtures.pairs/{name}"),
                input: units_of(raw),
                expected: units_of(normalized),
                section: "fixtures",
                is_wide: false,
            });
        }
        cases
    }

    /// The ANSI golden rows: `ansi.cases`, `ansi.ansi_cases`, and
    /// `ansi.wide_cases`.
    fn ansi_golden_cases(golden: &Value) -> Vec<GoldenCase> {
        let mut cases = Vec::new();
        for group in ["cases", "ansi_cases"] {
            for case in golden["ansi"][group]
                .as_array()
                .unwrap_or_else(|| panic!("ansi.{group} is an array"))
            {
                let name = case_str(case, "name");
                cases.push(GoldenCase {
                    label: format!("ansi.{group}/{name}"),
                    input: units_of(case_str(case, "input")),
                    expected: units_of(case_str(case, "expected")),
                    section: "ansi",
                    is_wide: false,
                });
            }
        }
        for case in golden["ansi"]["wide_cases"]
            .as_array()
            .expect("ansi.wide_cases is an array")
        {
            let name = case_str(case, "name");
            cases.push(GoldenCase {
                label: format!("ansi.wide_cases/{name}"),
                input: case_units(case, "input_units"),
                expected: case_units(case, "expected_units"),
                section: "ansi",
                is_wide: true,
            });
        }
        cases
    }

    /// The scanner-only normalizer the `engine` golden group pins: rewrite
    /// bracketed identifiers only, leaving mapping constructs untouched.
    fn scanner_only_normalize(units: &[u16]) -> Vec<u16> {
        let rules = ScanRules {
            bracket_identifiers: true,
        };
        let mut output = Vec::with_capacity(units.len());
        for token in engine::scan_units(units, &rules) {
            if token.kind == engine::TokenKind::BracketIdentifier && token.terminated {
                engine::push_bracket_identifier(
                    &mut output,
                    &units[token.start + 1..token.end - 1],
                );
            } else {
                output.extend_from_slice(&units[token.start..token.end]);
            }
        }
        output
    }

    #[test]
    fn tsql_profile_matches_golden_json() {
        let golden = golden();
        let normalizer = Normalizer::for_dialect(SqlDialect::Tsql);
        assert_eq!(normalizer.name(), "tsql");
        for case in golden_cases(&golden) {
            if case.section == "engine" {
                // The `engine` group is the scanner-only golden: mapping
                // constructs such as `TOP` stay untouched there.
                assert_eq!(
                    scanner_only_normalize(&case.input),
                    case.expected,
                    "{}",
                    case.label
                );
            } else {
                assert_eq!(
                    normalizer.normalize_units(&case.input, Mode::Normalized),
                    case.expected,
                    "{}",
                    case.label
                );
            }
        }
        let pair = golden["fixtures"]["pairs"]
            .as_array()
            .expect("fixtures.pairs is an array")
            .iter()
            .find(|pair| case_str(pair, "name") == "direct-query.created_at_count_projection")
            .expect("created_at_count_projection pair");
        assert_eq!(case_str(pair, "raw"), case_str(pair, "normalized"));
    }

    #[test]
    fn tsql_profile_equals_public_wrapper() {
        let golden = golden();
        let normalizer = Normalizer::for_dialect(SqlDialect::Tsql);
        for case in golden_cases(&golden) {
            assert_eq!(
                normalizer.normalize_units(&case.input, Mode::Normalized),
                mappings::normalize_units(&case.input),
                "{}",
                case.label
            );
            if !case.is_wide {
                let bytes = crate::platform::encode_ansi(&string_of(&case.input));
                assert_eq!(
                    normalizer.normalize_ansi(&bytes, Mode::Normalized),
                    mappings::normalize_ansi(&bytes),
                    "{} ansi",
                    case.label
                );
            }
        }
    }

    #[test]
    fn postgres_profile_accepts_key_and_matches_dialect_neutral_output() {
        let golden = golden();
        let postgres = Normalizer::for_dialect(SqlDialect::Postgres);
        let tsql = Normalizer::for_dialect(SqlDialect::Tsql);
        assert_eq!(postgres.name(), "postgres");
        assert!(!postgres.scan_rules().bracket_identifiers);
        for case in golden_cases(&golden) {
            let actual = postgres.normalize_units(&case.input, Mode::Normalized);
            assert_eq!(
                actual,
                tsql.normalize_units(&case.input, Mode::Normalized),
                "{} matches the tsql profile",
                case.label
            );
            if case.section != "engine" {
                assert_eq!(actual, case.expected, "{}", case.label);
            }
        }
        for case in ansi_golden_cases(&golden) {
            assert_eq!(
                postgres.normalize_units(&case.input, Mode::Normalized),
                case.expected,
                "{}",
                case.label
            );
        }
        for (input, expected) in [
            (
                "SELECT {fn CONVERT(a, SQL_INTEGER)} FROM t",
                "SELECT CONVERT(a, SQL_INTEGER) FROM t",
            ),
            (
                "SELECT {fn UCASE(name)} FROM t",
                "SELECT UCASE(name) FROM t",
            ),
            (
                "SELECT {d '2020-01-31'} FROM t",
                "SELECT DATE '2020-01-31' FROM t",
            ),
            (
                "SELECT * FROM {oj t1 JOIN t2 ON t1.id = t2.id}",
                "SELECT * FROM t1 JOIN t2 ON t1.id = t2.id",
            ),
            (
                "SELECT {interval '1' DAY} FROM t",
                "SELECT INTERVAL '1' DAY FROM t",
            ),
            ("SELECT [col] FROM [t]", "SELECT [col] FROM [t]"),
        ] {
            assert_eq!(
                normalize_str(&postgres, input, Mode::Normalized),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn ansi_profile_matches_golden_json() {
        let golden = golden();
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        assert_eq!(normalizer.name(), "ansi");
        assert!(!normalizer.scan_rules().bracket_identifiers);
        for case in ansi_golden_cases(&golden) {
            assert_eq!(
                normalizer.normalize_units(&case.input, Mode::Normalized),
                case.expected,
                "{}",
                case.label
            );
            assert_eq!(
                normalizer.normalize_units(&case.expected, Mode::Normalized),
                case.expected,
                "{} idempotent",
                case.label
            );
            assert_eq!(
                normalizer.normalize_units(&case.input, Mode::Raw),
                case.input,
                "{} raw",
                case.label
            );
            if !case.is_wide {
                let input_text = string_of(&case.input);
                let expected_text = string_of(&case.expected);
                let input_bytes = crate::platform::encode_ansi(&input_text);
                let expected_bytes = crate::platform::encode_ansi(&expected_text);
                assert_eq!(
                    normalizer
                        .normalize_ansi(&input_bytes, Mode::Normalized)
                        .as_deref(),
                    Some(expected_text.as_str()),
                    "{} ansi",
                    case.label
                );
                assert_eq!(
                    normalizer
                        .normalize_ansi(&expected_bytes, Mode::Normalized)
                        .as_deref(),
                    Some(expected_text.as_str()),
                    "{} ansi idempotent",
                    case.label
                );
                assert_eq!(
                    normalizer
                        .normalize_ansi(&input_bytes, Mode::Raw)
                        .as_deref(),
                    Some(input_text.as_str()),
                    "{} ansi raw",
                    case.label
                );
            }
        }
    }

    #[test]
    fn ansi_profile_equals_expected_idempotence() {
        let golden = golden();
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        for case in ansi_golden_cases(&golden) {
            let first = normalizer.normalize_units(&case.input, Mode::Normalized);
            let second = normalizer.normalize_units(&first, Mode::Normalized);
            assert_eq!(second, first, "{}", case.label);
            if !case.is_wide {
                let bytes = crate::platform::encode_ansi(&string_of(&case.input));
                let first_ansi = normalizer.normalize_ansi(&bytes, Mode::Normalized);
                let second_ansi = first_ansi.as_deref().and_then(|text| {
                    let encoded = crate::platform::encode_ansi(text);
                    normalizer.normalize_ansi(&encoded, Mode::Normalized)
                });
                assert_eq!(second_ansi, first_ansi, "{} ansi", case.label);
            }
        }
    }

    #[test]
    fn ansi_profile_negative_cases() {
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        for input in [
            "SELECT {guid '01234567-89ab-cdef-0123-456789abcdef'} FROM t",
            "SELECT {call myproc(?)}",
            "SELECT {? = call myproc(?)}",
            "SELECT a FROM t WHERE b LIKE 'x%' {escape '\\'}",
            "SELECT {foo bar} FROM t",
            "SELECT {d '2020-01-31' FROM t",
            "SELECT {d 2020-01-31} FROM t",
            "SELECT {fn UCASE} FROM t",
            "SELECT {fn UCASE(x FROM t",
            "SELECT {fn UCASE(x} FROM t",
            "SELECT {fn UCASE(x} ) FROM t",
            "SELECT {fn UCASE(x) y} FROM t",
            "SELECT {fn (x)} FROM t",
            "SELECT {fn} FROM t",
            "SELECT {fn 123(x)} FROM t",
            "SELECT 'abc {fn UCASE(x)}",
            "SELECT \"abc {fn UCASE(x)}",
            "SELECT 1 -- {fn UCASE(x)}",
            "SELECT /* {fn UCASE(x)}",
            "SELECT '{fn UCASE(x)} {d ''2020-01-31''}' FROM t",
            "SELECT \"{fn UCASE(x)}\" FROM t",
            "SELECT 1 -- {fn UCASE(x)}\nFROM t",
            "SELECT 1 /* {fn CONVERT(x, SQL_INTEGER)} */ FROM t",
            "SELECT 1 /* a /* {fn UCASE(x)} */ b */ FROM t",
            "SELECT 'it''s {fn UCASE(x)}' FROM t",
        ] {
            assert_eq!(
                normalize_str(&normalizer, input, Mode::Normalized),
                input,
                "{input}"
            );
            let bytes = crate::platform::encode_ansi(input);
            assert_eq!(
                normalizer
                    .normalize_ansi(&bytes, Mode::Normalized)
                    .as_deref(),
                Some(input),
                "{input} ansi"
            );
        }
        for (input, expected) in [
            ("SELECT {fn GETDATE()} FROM t", "SELECT GETDATE() FROM t"),
            (
                "SELECT {fn VENDOR_FN({fn UCASE(x)})} FROM t",
                "SELECT VENDOR_FN(UCASE(x)) FROM t",
            ),
            (
                "SELECT {interval -'1' DAY} FROM t",
                "SELECT INTERVAL -'1' DAY FROM t",
            ),
            (
                "SELECT {fn CONVERT(c, SQL_TINYINT)} FROM t",
                "SELECT CONVERT(c, SQL_TINYINT) FROM t",
            ),
            (
                "SELECT {fn CONVERT(c, SQL_GUID)} FROM t",
                "SELECT CONVERT(c, SQL_GUID) FROM t",
            ),
            (
                "SELECT {fn CONVERT(c, SQL_INTERVAL_DAY)} FROM t",
                "SELECT CONVERT(c, SQL_INTERVAL_DAY) FROM t",
            ),
            (
                "SELECT {fn CONVERT(c, SQL_INTERVAL_YEAR_TO_MONTH)} FROM t",
                "SELECT CONVERT(c, SQL_INTERVAL_YEAR_TO_MONTH) FROM t",
            ),
            (
                "SELECT {fn CONVERT(c, SQL_ORACLE)} FROM t",
                "SELECT CONVERT(c, SQL_ORACLE) FROM t",
            ),
            ("SELECT {fn CONVERT(c)} FROM t", "SELECT CONVERT(c) FROM t"),
            (
                "SELECT {fn CONVERT(, SQL_INTEGER)} FROM t",
                "SELECT CONVERT(, SQL_INTEGER) FROM t",
            ),
            (
                "SELECT {fn CONVERT(c, )} FROM t",
                "SELECT CONVERT(c, ) FROM t",
            ),
            (
                "SELECT {fn CONVERT(c, SQL_INTEGER, 1)} FROM t",
                "SELECT CONVERT(c, SQL_INTEGER, 1) FROM t",
            ),
        ] {
            assert_eq!(
                normalize_str(&normalizer, input, Mode::Normalized),
                expected,
                "{input}"
            );
            let bytes = crate::platform::encode_ansi(input);
            assert_eq!(
                normalizer
                    .normalize_ansi(&bytes, Mode::Normalized)
                    .as_deref(),
                Some(expected),
                "{input} ansi"
            );
        }
    }

    #[test]
    fn ansi_profile_pass_through_cases() {
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        for name in [
            "ASCII",
            "CHAR",
            "CONCAT",
            "DIFFERENCE",
            "INSERT",
            "LEFT",
            "LENGTH",
            "LOCATE",
            "LTRIM",
            "REPEAT",
            "REPLACE",
            "RIGHT",
            "RTRIM",
            "SOUNDEX",
            "SPACE",
            "RAND",
            "TRUNCATE",
            "DAYNAME",
            "DAYOFMONTH",
            "DAYOFWEEK",
            "DAYOFYEAR",
            "HOUR",
            "MINUTE",
            "MONTH",
            "MONTHNAME",
            "QUARTER",
            "SECOND",
            "TIMESTAMPADD",
            "TIMESTAMPDIFF",
            "WEEK",
            "YEAR",
            "DATABASE",
        ] {
            let input = format!("SELECT {{fn {name}(a, 1)}} FROM t");
            let expected = format!("SELECT {name}(a, 1) FROM t");
            assert_eq!(
                normalize_str(&normalizer, &input, Mode::Normalized),
                expected,
                "{name}"
            );
        }
        for (input, expected) in [
            ("SELECT {call myproc(?)}", "SELECT {call myproc(?)}"),
            ("SELECT {? = call myproc(?)}", "SELECT {? = call myproc(?)}"),
            (
                "SELECT a FROM t WHERE b LIKE 'x%' {escape '\\'}",
                "SELECT a FROM t WHERE b LIKE 'x%' {escape '\\'}",
            ),
            (
                "SELECT {guid '01234567-89ab-cdef-0123-456789abcdef'} FROM t",
                "SELECT {guid '01234567-89ab-cdef-0123-456789abcdef'} FROM t",
            ),
            ("SELECT {foo bar} FROM t", "SELECT {foo bar} FROM t"),
            (
                "SELECT {foo {fn UCASE(x)}} FROM t",
                "SELECT {foo UCASE(x)} FROM t",
            ),
            ("SELECT {fn GETDATE()} FROM t", "SELECT GETDATE() FROM t"),
            (
                "SELECT {fn VENDOR_FN({fn UCASE(x)})} FROM t",
                "SELECT VENDOR_FN(UCASE(x)) FROM t",
            ),
            (
                "SELECT {fn SoundEx(name)} FROM t",
                "SELECT SoundEx(name) FROM t",
            ),
            (
                "SELECT {fn SOUNDEX (name)} FROM t",
                "SELECT SOUNDEX (name) FROM t",
            ),
        ] {
            assert_eq!(
                normalize_str(&normalizer, input, Mode::Normalized),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn ansi_profile_no_tsql_rewrites() {
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        for input in [
            "SELECT [col] FROM [t]",
            "SELECT TOP 5 a FROM t",
            "SELECT COUNT_BIG(*) FROM t",
        ] {
            assert_eq!(
                normalize_str(&normalizer, input, Mode::Normalized),
                input,
                "{input}"
            );
        }
        assert_eq!(
            normalize_str(
                &normalizer,
                "SELECT TOP 2 {fn UCASE(name)} FROM [t]",
                Mode::Normalized
            ),
            "SELECT TOP 2 UCASE(name) FROM [t]"
        );
    }

    #[test]
    fn ansi_profile_bracket_context_g1_9() {
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        for input in [
            "SELECT [col] FROM [t]",
            "SELECT [a]]b] FROM t",
            "SELECT ARRAY[1,2] FROM t",
            "SELECT [?] FROM t",
        ] {
            assert_eq!(
                normalize_str(&normalizer, input, Mode::Normalized),
                input,
                "{input}"
            );
        }
        assert_eq!(
            normalize_str(
                &normalizer,
                "SELECT [{fn UCASE(x)}] FROM [t]",
                Mode::Normalized
            ),
            "SELECT [UCASE(x)] FROM [t]"
        );
        assert_eq!(
            normalize_str(
                &normalizer,
                "SELECT {fn UCASE([a])} FROM t",
                Mode::Normalized
            ),
            "SELECT UCASE([a]) FROM t"
        );
    }

    #[test]
    fn ansi_depth_cap_64() {
        let depth = 65usize;
        let mut input = String::new();
        for _ in 0..depth {
            input.push_str("{fn UCASE(");
        }
        input.push('x');
        for _ in 0..depth {
            input.push_str(")}");
        }
        let mut expected = String::new();
        for _ in 0..64 {
            expected.push_str("UCASE(");
        }
        expected.push_str("{fn UCASE(x)}");
        for _ in 0..64 {
            expected.push(')');
        }
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        assert_eq!(
            normalize_str(&normalizer, &input, Mode::Normalized),
            expected
        );
        assert_eq!(normalize_str(&normalizer, &input, Mode::Raw), input);
    }

    #[test]
    fn ansi_profile_strict_decode_both_modes() {
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        if let Some(invalid) = invalid_cp_acp_byte() {
            assert_eq!(
                normalizer.normalize_ansi(&[invalid], Mode::Normalized),
                None
            );
            assert_eq!(normalizer.normalize_ansi(&[invalid], Mode::Raw), None);
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::Globalization::CP_UTF8;

            let decode = |bytes: &[u8]| crate::platform::decode_code_page_strict(CP_UTF8, bytes);
            assert_eq!(
                normalizer.normalize_ansi_with(&[0xFF], Mode::Normalized, decode),
                None
            );
            assert_eq!(
                normalizer.normalize_ansi_with(&[0xFF], Mode::Raw, decode),
                None
            );
        }
    }

    #[test]
    fn ansi_profile_cp_acp_non_ascii_roundtrip() {
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        let input = "SELECT {fn UCASE(café)} FROM t";
        let bytes = crate::platform::encode_ansi(input);
        let decoded = crate::platform::decode_ansi_strict(&bytes).expect("valid CP_ACP");
        assert_eq!(decoded, input);
        assert_eq!(
            normalizer
                .normalize_ansi(&bytes, Mode::Normalized)
                .as_deref(),
            Some("SELECT UCASE(café) FROM t")
        );
    }

    #[test]
    fn ansi_profile_wide_lone_surrogate_preserved() {
        let golden = golden();
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        let wide: Vec<GoldenCase> = ansi_golden_cases(&golden)
            .into_iter()
            .filter(|case| case.is_wide)
            .collect();
        assert!(!wide.is_empty(), "wide ANSI golden rows exist");
        for case in wide {
            assert!(
                case.input.contains(&0xD800),
                "{} has a lone surrogate",
                case.label
            );
            assert_eq!(
                normalizer.normalize_units(&case.input, Mode::Normalized),
                case.expected,
                "{}",
                case.label
            );
            assert_eq!(
                normalizer.normalize_units(&case.expected, Mode::Normalized),
                case.expected,
                "{} idempotent",
                case.label
            );
        }
    }

    #[test]
    fn ansi_profile_unknown_function_passthrough() {
        let normalizer = Normalizer::for_dialect(SqlDialect::Ansi);
        for (input, expected) in [
            ("SELECT {fn GETDATE()} FROM t", "SELECT GETDATE() FROM t"),
            (
                "SELECT {fn VENDOR_FN({fn UCASE(x)})} FROM t",
                "SELECT VENDOR_FN(UCASE(x)) FROM t",
            ),
            (
                "SELECT {fn SoundEx(name)} FROM t",
                "SELECT SoundEx(name) FROM t",
            ),
        ] {
            assert_eq!(
                normalize_str(&normalizer, input, Mode::Normalized),
                expected,
                "{input}"
            );
        }
        assert_eq!(
            normalize_str(
                &normalizer,
                "SELECT {fn UCASE({fn GETDATE()})} FROM t",
                Mode::Normalized
            ),
            "SELECT UCASE(GETDATE()) FROM t"
        );
    }

    #[test]
    fn sidecar_guide_5b_dialect_neutral_normalizer_documented() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/developer/sidecar-guide.md");
        let guide = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
        for needle in [
            "dialect-neutral",
            "| `tsql`",
            "| `postgres`",
            "| `ansi`",
            "`{d",
            "`{t",
            "`{ts",
            "`{interval",
            "`{oj",
            "`{fn",
            "UCASE",
            "CONVERT",
            "SQL_INTEGER",
            "`{call",
            "`{escape",
            "`{guid",
            "`TOP`",
            "`COUNT_BIG`",
            "`[identifier]`",
            "SQLNumParams",
            "select [?] from t",
            "MAX_ESCAPE_DEPTH",
            "supports_raw_sql",
            "raw",
        ] {
            assert!(
                guide.contains(needle),
                "sidecar guide 5b is missing {needle:?}"
            );
        }
    }

    struct ReplaceUnit {
        name: &'static str,
        from: u16,
        to: u16,
    }

    impl Rewrite for ReplaceUnit {
        fn name(&self) -> &'static str {
            self.name
        }

        fn rewrite(&self, text: &SqlText<'_>) -> Vec<u16> {
            text.units
                .iter()
                .map(|&unit| if unit == self.from { self.to } else { unit })
                .collect()
        }
    }

    struct FakeTranslator {
        needle: char,
        replacement: &'static str,
        calls: Arc<AtomicUsize>,
    }

    impl FakeTranslator {
        fn new(needle: char, replacement: &'static str) -> (Self, Arc<AtomicUsize>) {
            let calls = Arc::new(AtomicUsize::new(0));
            (
                Self {
                    needle,
                    replacement,
                    calls: Arc::clone(&calls),
                },
                calls,
            )
        }
    }

    impl SqlTranslator for FakeTranslator {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn translate(&self, text: &str) -> Option<String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            text.contains(self.needle)
                .then(|| self.replacement.to_owned())
        }
    }

    fn profile(
        name: &'static str,
        rewrites: Vec<Box<dyn Rewrite>>,
        translator: Option<Box<dyn SqlTranslator>>,
        bracket_identifiers: bool,
    ) -> DialectProfile {
        DialectProfile {
            name,
            rewrites,
            translator,
            scan_rules: ScanRules {
                bracket_identifiers,
            },
        }
    }

    #[test]
    fn raw_mode_skips_rewrites_and_translator() {
        let golden = golden();
        let (translator, calls) = FakeTranslator::new('x', "TRANSLATED");
        let profiles = [
            Normalizer::for_dialect(SqlDialect::Tsql),
            Normalizer::for_dialect(SqlDialect::Postgres),
            Normalizer::for_dialect(SqlDialect::Ansi),
            Normalizer::from_profile(profile(
                "fake",
                vec![Box::new(ReplaceUnit {
                    name: "a-to-b",
                    from: b'a' as u16,
                    to: b'b' as u16,
                })],
                Some(Box::new(translator)),
                true,
            )),
        ];
        for normalizer in &profiles {
            for case in golden_cases(&golden) {
                assert_eq!(
                    normalizer.normalize_units(&case.input, Mode::Raw),
                    case.input,
                    "{} under {}",
                    case.label,
                    normalizer.name()
                );
            }
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn rewrite_order_rescans_after_change() {
        let a = || -> Box<dyn Rewrite> {
            Box::new(ReplaceUnit {
                name: "a-to-b",
                from: b'a' as u16,
                to: b'b' as u16,
            })
        };
        let b = || -> Box<dyn Rewrite> {
            Box::new(ReplaceUnit {
                name: "b-to-c",
                from: b'b' as u16,
                to: b'c' as u16,
            })
        };
        let ab = Normalizer::from_profile(profile("ab", vec![a(), b()], None, true));
        assert_eq!(normalize_str(&ab, "a", Mode::Normalized), "c");
        let ba = Normalizer::from_profile(profile("ba", vec![b(), a()], None, true));
        assert_eq!(normalize_str(&ba, "a", Mode::Normalized), "b");
    }

    #[test]
    fn translator_replaces_on_some() {
        let (translator, calls) = FakeTranslator::new('x', "TRANSLATED");
        let normalizer = Normalizer::from_profile(profile(
            "fake",
            Vec::new(),
            Some(Box::new(translator)),
            true,
        ));
        assert_eq!(
            normalize_str(&normalizer, "select x", Mode::Normalized),
            "TRANSLATED"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // The translator runs after the rewrites: `a` becomes `b`, then the
        // translator sees `b` and replaces it.
        let (translator, _) = FakeTranslator::new('b', "TRANSLATED");
        let normalizer = Normalizer::from_profile(profile(
            "fake",
            vec![Box::new(ReplaceUnit {
                name: "a-to-b",
                from: b'a' as u16,
                to: b'b' as u16,
            })],
            Some(Box::new(translator)),
            true,
        ));
        assert_eq!(
            normalize_str(&normalizer, "a", Mode::Normalized),
            "TRANSLATED"
        );
    }

    #[test]
    fn translator_passes_through_on_none() {
        let (translator, calls) = FakeTranslator::new('x', "TRANSLATED");
        let normalizer = Normalizer::from_profile(profile(
            "fake",
            Vec::new(),
            Some(Box::new(translator)),
            true,
        ));
        assert_eq!(
            normalize_str(&normalizer, "select y", Mode::Normalized),
            "select y"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn translator_skipped_on_lone_surrogate() {
        let (translator, calls) = FakeTranslator::new('x', "TRANSLATED");
        let normalizer = Normalizer::from_profile(profile(
            "fake",
            Vec::new(),
            Some(Box::new(translator)),
            true,
        ));
        let mut input = units_of("select x ");
        input.push(0xD800);
        assert_eq!(normalizer.normalize_units(&input, Mode::Normalized), input);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn translator_skipped_in_raw_mode() {
        let (translator, calls) = FakeTranslator::new('x', "TRANSLATED");
        let normalizer = Normalizer::from_profile(profile(
            "fake",
            Vec::new(),
            Some(Box::new(translator)),
            true,
        ));
        assert_eq!(
            normalize_str(&normalizer, "select x", Mode::Raw),
            "select x"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    fn invalid_cp_acp_byte() -> Option<u8> {
        (0x80u8..=0xFF).find(|&byte| crate::platform::decode_ansi_strict(&[byte]).is_none())
    }

    #[test]
    fn normalize_ansi_strict_decode_both_modes() {
        let Some(invalid) = invalid_cp_acp_byte() else {
            // The active code page defines every byte (CP1252); the strict
            // decode path is covered by `platform`'s code-page-parameterized
            // test.
            return;
        };
        let normalizer = Normalizer::for_dialect(SqlDialect::Tsql);
        assert_eq!(
            normalizer.normalize_ansi(&[invalid], Mode::Normalized),
            None
        );
        assert_eq!(normalizer.normalize_ansi(&[invalid], Mode::Raw), None);
    }

    #[cfg(windows)]
    #[test]
    fn normalize_ansi_decode_failure_both_modes_on_any_code_page() {
        use windows_sys::Win32::Globalization::CP_UTF8;

        // CP1252 defines every byte, so exercise the strict-decode `None`
        // path through the code-page-parameterized decoder with UTF-8 and an
        // invalid byte.
        let decode = |bytes: &[u8]| crate::platform::decode_code_page_strict(CP_UTF8, bytes);
        let normalizer = Normalizer::for_dialect(SqlDialect::Tsql);
        assert_eq!(
            normalizer.normalize_ansi_with(&[0xFF], Mode::Normalized, decode),
            None
        );
        assert_eq!(
            normalizer.normalize_ansi_with(&[0xFF], Mode::Raw, decode),
            None
        );
        // Valid bytes still decode and pass through in raw mode.
        assert_eq!(
            normalizer
                .normalize_ansi_with("café".as_bytes(), Mode::Raw, decode)
                .as_deref(),
            Some("café")
        );
    }

    #[test]
    fn normalize_ansi_raw_returns_decoded_text() {
        let bytes = crate::platform::encode_ansi("café");
        let decoded = crate::platform::decode_ansi_strict(&bytes).expect("valid CP_ACP");
        let normalizer = Normalizer::for_dialect(SqlDialect::Tsql);
        assert_eq!(
            normalizer.normalize_ansi(&bytes, Mode::Raw).as_deref(),
            Some(decoded.as_str())
        );
    }

    #[test]
    fn depth_cap_64() {
        let depth = 65usize;
        let mut input = String::new();
        for _ in 0..depth {
            input.push_str("{fn UCASE(");
        }
        input.push('x');
        for _ in 0..depth {
            input.push_str(")}");
        }
        let mut expected = String::new();
        for _ in 0..64 {
            expected.push_str("UCASE(");
        }
        expected.push_str("{fn UCASE(x)}");
        for _ in 0..64 {
            expected.push(')');
        }
        let normalizer = Normalizer::for_dialect(SqlDialect::Tsql);
        assert_eq!(
            normalize_str(&normalizer, &input, Mode::Normalized),
            expected
        );
        assert_eq!(normalize_str(&normalizer, &input, Mode::Raw), input);
    }

    #[test]
    fn idempotence_golden() {
        let golden = golden();
        let normalizer = Normalizer::for_dialect(SqlDialect::Tsql);
        for case in golden_cases(&golden) {
            let output = if case.section == "engine" {
                scanner_only_normalize(&case.expected)
            } else {
                normalizer.normalize_units(&case.expected, Mode::Normalized)
            };
            assert_eq!(output, case.expected, "{}", case.label);
        }
    }

    #[test]
    fn bracket_identifiers_are_plain_text_for_every_profile() {
        let allowed = [
            "", " ", "\t", "\r", "\n", "(", ",", ".", ";", "+", "-", "*", "/", "%", "=", "<", ">",
            "!", "&", "|", "^", "~", "{", "}", ":",
        ];
        for dialect in [SqlDialect::Tsql, SqlDialect::Postgres, SqlDialect::Ansi] {
            let normalizer = Normalizer::for_dialect(dialect);
            for prefix in allowed {
                let input = format!("{prefix}[col]");
                assert_eq!(
                    normalize_str(&normalizer, &input, Mode::Normalized),
                    input,
                    "prefix {prefix:?} under {}",
                    normalizer.name()
                );
            }
            for input in ["ARRAY[1,2]", "arr[1]", "m['k']", "ARRAY[arr[1]]", "é[col]"] {
                assert_eq!(
                    normalize_str(&normalizer, input, Mode::Normalized),
                    input,
                    "subscript {input:?} under {}",
                    normalizer.name()
                );
            }
            assert_eq!(
                normalize_str(
                    &normalizer,
                    "SELECT [{fn UCASE(x)}] FROM [t]",
                    Mode::Normalized
                ),
                "SELECT [UCASE(x)] FROM [t]",
                "{}",
                normalizer.name()
            );
        }
    }

    #[test]
    fn negative_cases() {
        let unchanged = [
            "SELECT 'abc",
            "SELECT \"abc",
            "SELECT [abc",
            "SELECT /* abc",
            "SELECT ISNULL(a, b) FROM t",
            "SELECT GETDATE()",
            "SET NOCOUNT ON",
            "GO",
            "SELECT * FROM #temp",
            "SELECT 0x1F",
            "SELECT CAST(a AS uniqueidentifier)",
            "SELECT a FROM t OPTION (RECOMPILE)",
            "SELECT a + b FROM t",
            "SELECT dbo.vendor_fn(a) FROM t",
            "SELECT TOP 5 PERCENT a FROM t",
            "SELECT TOP 5 WITH TIES a FROM t",
            "SELECT TOP ? a FROM t",
            "SELECT TOP (5+1) a FROM t",
            "SELECT TOP 5 a FROM t UNION SELECT b FROM u",
            "SELECT TOP 5 a FROM t; SELECT 1",
            "SELECT TOP 5 a FROM t OPTION (RECOMPILE)",
            "SELECT TOP 5 a FROM t FOR XML PATH('')",
            "SELECT TOP 5 a FROM t OFFSET 1 ROWS",
            "SELECT TOP 5 a FROM t FETCH FIRST 5 ROWS ONLY",
            "SELECT TOP 5 a FROM t LIMIT 5",
            "SELECT TOP 5 TOP 3 a FROM t",
            "SELECT TOP 5 a FROM t -- c",
            "DELETE TOP 5 FROM t",
            "SELECT dbo.COUNT_BIG(*) FROM t",
            "SELECT COUNT_BIG(*) OVER (PARTITION BY a) FROM t",
            "SELECT COUNT_BIG() FROM t",
            "SELECT 'TOP 5 COUNT_BIG(*) {fn CONVERT(a, SQL_INTEGER)}' FROM t",
            "SELECT a /* TOP 5 COUNT_BIG(*) */ FROM t",
            "SELECT \"TOP 5\" FROM t",
            "SELECT [TOP 5] FROM t",
            "SELECT [?] FROM t",
        ];
        for dialect in [SqlDialect::Tsql, SqlDialect::Postgres, SqlDialect::Ansi] {
            let normalizer = Normalizer::for_dialect(dialect);
            for input in unchanged {
                assert_eq!(
                    normalize_str(&normalizer, input, Mode::Normalized),
                    input,
                    "{input} under {}",
                    normalizer.name()
                );
            }
        }
    }

    #[test]
    fn pass_through_cases() {
        for dialect in [SqlDialect::Tsql, SqlDialect::Postgres, SqlDialect::Ansi] {
            let normalizer = Normalizer::for_dialect(dialect);
            for input in [
                "SELECT {call myproc(?)}",
                "SELECT {? = call myproc(?)}",
                "SELECT a FROM t WHERE b LIKE 'x%' {escape '\\'}",
                "SELECT {guid '01234567-89ab-cdef-0123-456789abcdef'} FROM t",
                "SELECT {foo bar} FROM t",
            ] {
                assert_eq!(
                    normalize_str(&normalizer, input, Mode::Normalized),
                    input,
                    "{input} under {}",
                    normalizer.name()
                );
            }
            for (input, expected) in [
                (
                    "SELECT {fn CONVERT(a, SQL_TINYINT)} FROM t",
                    "SELECT CONVERT(a, SQL_TINYINT) FROM t",
                ),
                (
                    "SELECT {fn CONVERT(a, SQL_GUID)} FROM t",
                    "SELECT CONVERT(a, SQL_GUID) FROM t",
                ),
                (
                    "SELECT {fn CONVERT(a, SQL_INTERVAL_DAY)} FROM t",
                    "SELECT CONVERT(a, SQL_INTERVAL_DAY) FROM t",
                ),
                (
                    "SELECT {interval -'1' DAY} FROM t",
                    "SELECT INTERVAL -'1' DAY FROM t",
                ),
            ] {
                assert_eq!(
                    normalize_str(&normalizer, input, Mode::Normalized),
                    expected,
                    "{input} under {}",
                    normalizer.name()
                );
            }
        }
    }

    #[test]
    fn wide_lone_surrogate_preserved() {
        for dialect in [SqlDialect::Tsql, SqlDialect::Postgres, SqlDialect::Ansi] {
            let normalizer = Normalizer::for_dialect(dialect);
            let ordinary = vec![b'a' as u16, 0xD800, b'b' as u16];
            assert_eq!(
                normalizer.normalize_units(&ordinary, Mode::Normalized),
                ordinary
            );
            assert_eq!(normalizer.normalize_units(&ordinary, Mode::Raw), ordinary);

            let bracketed = vec![b'[' as u16, 0xD800, b'a' as u16, b']' as u16];
            assert_eq!(
                normalizer.normalize_units(&bracketed, Mode::Normalized),
                bracketed,
                "{}",
                normalizer.name()
            );
            assert_eq!(normalizer.normalize_units(&bracketed, Mode::Raw), bracketed);
        }
    }

    fn collect_sql_strings(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    if key == "sql"
                        && let Some(text) = child.as_str()
                    {
                        out.push(text.to_owned());
                    }
                    collect_sql_strings(child, out);
                }
            }
            Value::Array(items) => {
                for item in items {
                    collect_sql_strings(item, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn power_bi_corpus_replay() {
        let golden = golden();
        let tsql = Normalizer::for_dialect(SqlDialect::Tsql);
        for case in golden_cases(&golden) {
            if case.section != "fixtures" {
                continue;
            }
            assert_eq!(
                tsql.normalize_units(&case.input, Mode::Normalized),
                case.expected,
                "{}",
                case.label
            );
            assert_eq!(
                tsql.normalize_units(&case.expected, Mode::Normalized),
                case.expected,
                "{} fixed point",
                case.label
            );
        }

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tools/client-simulator/power-bi");
        let direct_query_path = root.join("direct-query/direct-query-cases.json");
        let direct_query: Value = serde_json::from_str(
            &std::fs::read_to_string(&direct_query_path)
                .unwrap_or_else(|err| panic!("read {}: {err}", direct_query_path.display())),
        )
        .expect("parse direct-query-cases.json");
        for case in direct_query["queries"]
            .as_array()
            .expect("queries is an array")
        {
            for fragment in case["contains"].as_array().expect("contains is an array") {
                let fragment = fragment.as_str().expect("fragment is a string");
                assert_eq!(
                    normalize_str(&tsql, fragment, Mode::Normalized),
                    fragment,
                    "direct-query fragment {fragment:?}"
                );
            }
        }

        let import_path = root.join("import/power-bi-import.json");
        let import: Value = serde_json::from_str(
            &std::fs::read_to_string(&import_path)
                .unwrap_or_else(|err| panic!("read {}: {err}", import_path.display())),
        )
        .expect("parse power-bi-import.json");
        let mut sql_strings = Vec::new();
        collect_sql_strings(&import, &mut sql_strings);
        assert!(!sql_strings.is_empty(), "import fixture has SQL text");
        for sql in sql_strings {
            assert_eq!(
                normalize_str(&tsql, &sql, Mode::Normalized),
                sql,
                "import SQL {sql:?}"
            );
        }
    }

    #[test]
    fn sql_dialect_parse_accepts_known_values() {
        assert_eq!(SqlDialect::parse("tsql"), Some(SqlDialect::Tsql));
        assert_eq!(SqlDialect::parse("TSQL"), Some(SqlDialect::Tsql));
        assert_eq!(SqlDialect::parse(" postgres "), Some(SqlDialect::Postgres));
        assert_eq!(SqlDialect::parse("Ansi"), Some(SqlDialect::Ansi));
        assert_eq!(SqlDialect::parse("\tansi\r\n"), Some(SqlDialect::Ansi));
        assert_eq!(SqlDialect::Tsql.as_str(), "tsql");
        assert_eq!(SqlDialect::Postgres.as_str(), "postgres");
        assert_eq!(SqlDialect::Ansi.as_str(), "ansi");
    }

    #[test]
    fn sql_dialect_parse_rejects_unknown() {
        for raw in ["oracle", "mssql", "tsql2", "", "   ", "\t\n"] {
            assert_eq!(SqlDialect::parse(raw), None, "{raw:?}");
        }
    }
}
