use crate::model::{ColumnSpec, ResultSchema};

/// The fixture queries the sample answers, keyed by normalized SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryKind {
    Empty,
    NonQuery,
    /// A searched DML that affected this many rows.
    AffectedRows(u64),
    /// A searched DML that matched no rows (`SQL_NO_DATA`).
    NoRowsAffected,
    CustomerIds,
    CustomerNames,
    CustomerNameById(Option<i64>),
    CustomerIdAndName,
    NullableValue,
    NullableValues,
    NoRows,
    CustomerTypes,
    OrderTypes,
    OrderRevenues,
    CountryRevenue,
    CreditLimits,
    Ratings,
    ActiveFlags,
    CreatedAtValues,
    Countries,
    CustomerMetadata,
}

impl QueryKind {
    /// A searched DML reports an affected-row outcome and no result set.
    pub fn is_searched_dml(&self) -> bool {
        matches!(self, Self::AffectedRows(_) | Self::NoRowsAffected)
    }
}

/// A matched query's kind and result descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuerySpec {
    pub kind: QueryKind,
    pub schema: ResultSchema,
}

/// Maps a normalized SQL string to its query kind and result descriptor.
pub struct QueryCatalog;

impl QueryCatalog {
    pub fn lookup(query: &str) -> Option<QuerySpec> {
        // The parameterized lookup shape after `?` substitution (ADR 0004).
        // A NULL or non-integer literal selects no row.
        if let Some(literal) = query.strip_prefix("select name from customers where customer_id = ")
        {
            return Some(QuerySpec {
                kind: QueryKind::CustomerNameById(literal.parse::<i64>().ok()),
                schema: name_result(),
            });
        }

        let spec = match query {
            "" | "select 1" => QuerySpec {
                kind: QueryKind::Empty,
                schema: ResultSchema::default(),
            },
            "set nocount on" => QuerySpec {
                kind: QueryKind::NonQuery,
                schema: ResultSchema::default(),
            },
            "create table #row_count_temp (id int not null, name varchar(20) null)" => QuerySpec {
                kind: QueryKind::NonQuery,
                schema: ResultSchema::default(),
            },
            "update customers set name = name where customer_id <= 2" => QuerySpec {
                kind: QueryKind::AffectedRows(2),
                schema: ResultSchema::default(),
            },
            "insert into #row_count_temp (id, name) values (1, 'a')" => QuerySpec {
                kind: QueryKind::AffectedRows(1),
                schema: ResultSchema::default(),
            },
            "insert into #row_count_temp (id, name) values (1, 'a'), (2, 'b')" => QuerySpec {
                kind: QueryKind::AffectedRows(2),
                schema: ResultSchema::default(),
            },
            "delete from #row_count_temp where id <= 2" => QuerySpec {
                kind: QueryKind::AffectedRows(2),
                schema: ResultSchema::default(),
            },
            "update #row_count_temp set name = name where id = 99" => QuerySpec {
                kind: QueryKind::NoRowsAffected,
                schema: ResultSchema::default(),
            },
            "delete from #row_count_temp where id = 99" => QuerySpec {
                kind: QueryKind::NoRowsAffected,
                schema: ResultSchema::default(),
            },
            "select customer_id from customers order by customer_id" => QuerySpec {
                kind: QueryKind::CustomerIds,
                schema: customer_id_result(),
            },
            "select name from customers order by customer_id" => QuerySpec {
                kind: QueryKind::CustomerNames,
                schema: name_result(),
            },
            "select customer_id, name from customers order by customer_id" => QuerySpec {
                kind: QueryKind::CustomerIdAndName,
                schema: customer_id_name_result(),
            },
            "select cast(null as int) as nullable_value" => QuerySpec {
                kind: QueryKind::NullableValue,
                schema: nullable_result(),
            },
            "select cast(null as int) as nullable_value from customers order by customer_id" => {
                QuerySpec {
                    kind: QueryKind::NullableValues,
                    schema: nullable_result(),
                }
            }
            "select customer_id from customers where 1 = 0" => QuerySpec {
                kind: QueryKind::NoRows,
                schema: customer_id_result(),
            },
            // The descriptor-field probes read record 1 only; the empty
            // `where 1 = 0` page keeps the metadata work to that record.
            "select name from customers where 1 = 0" => QuerySpec {
                kind: QueryKind::NoRows,
                schema: name_result(),
            },
            // The wide descriptor-field alias reads: the IRD reports the alias
            // text and the fixture `name` column's type, with no rows.
            "select name as [café😀] from customers where 1 = 0" => QuerySpec {
                kind: QueryKind::NoRows,
                schema: ResultSchema::new(vec![ColumnSpec::new("café😀", -9, 64, 0, false)]),
            },
            "select name as [😀ab] from customers where 1 = 0" => QuerySpec {
                kind: QueryKind::NoRows,
                schema: ResultSchema::new(vec![ColumnSpec::new("😀ab", -9, 64, 0, false)]),
            },
            "select customer_id, name, country, credit_limit, active, created_at, rating from customers where 1 = 0" => {
                QuerySpec {
                    kind: QueryKind::NoRows,
                    schema: customer_id_result(),
                }
            }
            "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id" => {
                QuerySpec {
                    kind: QueryKind::CustomerTypes,
                    schema: customer_types_result(),
                }
            }
            "select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id" => {
                QuerySpec {
                    kind: QueryKind::OrderTypes,
                    schema: order_types_result(),
                }
            }
            "select revenue from orders order by order_id" => QuerySpec {
                kind: QueryKind::OrderRevenues,
                schema: revenue_result(),
            },
            "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country" => {
                QuerySpec {
                    kind: QueryKind::CountryRevenue,
                    schema: country_revenue_result(),
                }
            }
            "select credit_limit from customers order by customer_id" => QuerySpec {
                kind: QueryKind::CreditLimits,
                schema: credit_limit_result(),
            },
            "select rating from customers order by customer_id" => QuerySpec {
                kind: QueryKind::Ratings,
                schema: rating_result(),
            },
            "select active from customers order by customer_id" => QuerySpec {
                kind: QueryKind::ActiveFlags,
                schema: active_result(),
            },
            "select created_at from customers order by customer_id" => QuerySpec {
                kind: QueryKind::CreatedAtValues,
                schema: created_at_result(),
            },
            "select country from customers order by customer_id" => QuerySpec {
                kind: QueryKind::Countries,
                schema: country_result(),
            },
            "select created_at, active, rating from customers order by customer_id" => QuerySpec {
                kind: QueryKind::CustomerMetadata,
                schema: customer_metadata_result(),
            },
            _ => return None,
        };
        Some(spec)
    }
}

fn customer_id_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("customer_id", 4, 10, 0, false)])
}

fn name_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("name", -9, 64, 0, false)])
}

fn customer_id_name_result() -> ResultSchema {
    ResultSchema::new(vec![
        ColumnSpec::new("customer_id", 4, 10, 0, false),
        ColumnSpec::new("name", -9, 64, 0, false),
    ])
}

fn nullable_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("nullable_value", 4, 10, 0, true)])
}

fn customer_types_result() -> ResultSchema {
    ResultSchema::new(vec![
        ColumnSpec::new("customer_id", 4, 10, 0, false),
        ColumnSpec::new("name", -9, 64, 0, false),
        ColumnSpec::new("country", 12, 2, 0, false),
        ColumnSpec::new("created_at", 93, 23, 3, false),
        ColumnSpec::new("credit_limit", 3, 10, 2, false),
        ColumnSpec::new("active", -7, 1, 0, false),
        ColumnSpec::new("rating", 8, 53, 0, false),
    ])
}

fn order_types_result() -> ResultSchema {
    ResultSchema::new(vec![
        ColumnSpec::new("order_id", 4, 10, 0, false),
        ColumnSpec::new("customer_id", 4, 10, 0, false),
        ColumnSpec::new("revenue", 3, 10, 2, false),
        ColumnSpec::new("order_ts", 93, 23, 3, false),
        ColumnSpec::new("discount_rate", 8, 53, 0, false),
        ColumnSpec::new("quantity", 4, 10, 0, false),
        ColumnSpec::new("paid", -7, 1, 0, false),
    ])
}

fn country_revenue_result() -> ResultSchema {
    ResultSchema::new(vec![
        ColumnSpec::new("country", 12, 2, 0, false),
        ColumnSpec::new("revenue", 3, 10, 2, false),
    ])
}

fn credit_limit_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("credit_limit", 3, 10, 2, false)])
}

fn revenue_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("revenue", 3, 10, 2, false)])
}

fn rating_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("rating", 6, 53, 0, false)])
}

fn active_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("active", -7, 1, 0, false)])
}

fn created_at_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("created_at", 93, 23, 3, false)])
}

fn country_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("country", 12, 2, 0, false)])
}

fn customer_metadata_result() -> ResultSchema {
    ResultSchema::new(vec![
        ColumnSpec::new("created_at", 93, 23, 3, false),
        ColumnSpec::new("active", -7, 1, 0, false),
        ColumnSpec::new("rating", 6, 53, 0, false),
    ])
}
