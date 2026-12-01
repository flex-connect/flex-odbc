/// One column of a result descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnSpec {
    pub name: String,
    pub type_code: i32,
    pub column_size: u64,
    pub decimal_digits: i32,
    pub nullable: bool,
}

impl ColumnSpec {
    pub fn new(
        name: &str,
        type_code: i32,
        column_size: u64,
        decimal_digits: i32,
        nullable: bool,
    ) -> Self {
        Self {
            name: name.to_owned(),
            type_code,
            column_size,
            decimal_digits,
            nullable,
        }
    }
}
