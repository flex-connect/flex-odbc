//! The input SQL dialect selected by the `SqlDialect` driver key or a
//! connection-string/DSN override.

/// The input SQL dialect selected by the `SqlDialect` driver key or a
/// connection-string/DSN override.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SqlDialect {
    /// T-SQL input with the ODBC escape mappings (the default).
    #[default]
    Tsql,
    /// PostgreSQL input (stage 1: pass-through).
    Postgres,
    /// ANSI/ODBC input with the shared ODBC escape rewrite and ANSI scalar
    /// function mappings.
    Ansi,
}

impl SqlDialect {
    /// Trim ASCII whitespace and match `tsql`, `postgres`, or `ansi`
    /// ASCII case-insensitively; `None` for any other value.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim_matches(|ch: char| ch.is_ascii_whitespace());
        if trimmed.eq_ignore_ascii_case("tsql") {
            Some(Self::Tsql)
        } else if trimmed.eq_ignore_ascii_case("postgres") {
            Some(Self::Postgres)
        } else if trimmed.eq_ignore_ascii_case("ansi") {
            Some(Self::Ansi)
        } else {
            None
        }
    }

    /// The lowercase spelling of the dialect.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tsql => "tsql",
            Self::Postgres => "postgres",
            Self::Ansi => "ansi",
        }
    }
}
