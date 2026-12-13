//! The catalog call arguments the router forwards to the backend. The starter
//! answers every catalog call with `HYC00`; the filter shapes stay so the
//! protocol adapter keeps its unchanged request decoding.

/// `SQLTables` filters: three search patterns and a table-type list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
    pub table_type: Option<String>,
}

/// `SQLColumns` filters: one literal catalog and three search patterns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
    pub column: Option<String>,
}

/// `SQLPrimaryKeys` filters: three literal value arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrimaryKeyFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
}

/// `SQLForeignKeys` filters: the primary-key and foreign-key tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForeignKeyFilters {
    pub pk_catalog: Option<String>,
    pub pk_schema: Option<String>,
    pub pk_table: Option<String>,
    pub fk_catalog: Option<String>,
    pub fk_schema: Option<String>,
    pub fk_table: Option<String>,
}

/// `SQLStatistics` filters: the table and the unique/reserved flags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatisticsFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
    pub unique: u16,
    pub reserved: u16,
}

/// `SQLSpecialColumns` filters: the table and the three numeric arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpecialColumnFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
    pub identifier_type: u16,
    pub scope: u16,
    pub nullable: u16,
}

/// `SQLProcedures` filters: two search patterns and a literal procedure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProceduresFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub proc: Option<String>,
}

/// `SQLProcedureColumns` filters: three search patterns and a literal column.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcedureColumnFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub proc: Option<String>,
    pub column: Option<String>,
}

/// `SQLTablePrivileges` filters: three search patterns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TablePrivilegeFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
}

/// `SQLColumnPrivileges` filters: two search patterns, a literal table, and a
/// search-pattern column.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnPrivilegeFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
    pub column: Option<String>,
}
