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
    CustomerIdsFirstTwo,
    CustomerIdNameFirstTwo,
    OrderIdsFirstThree,
    OrderIdsCustomersRevenueFirstThree,
    NullableValue,
    NullableValues,
    /// An unnamed INTEGER expression (`select 1 + 1`).
    UnnamedExpression,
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
    BinaryValue,
    GuidValue,
    NumericText,
    InvalidNumericText,
    DateText,
    TimeText,
    TimestampText,
    InvalidTemporalText,
    IntervalOverflowText,
    IntervalInvalidText,
    IntervalLiterals,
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

        // The data-at-execution probe compares a cast customer id with the
        // assembled parameter; the replay asserts only the final return code.
        if query.starts_with("select name from customers where cast(customer_id as varchar(10)) ") {
            return Some(QuerySpec {
                kind: QueryKind::NoRows,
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
            "update customers set name = name where customer_id <= 3" => QuerySpec {
                kind: QueryKind::AffectedRows(3),
                schema: ResultSchema::default(),
            },
            "update customers set name = name where 1 = 0" => QuerySpec {
                kind: QueryKind::NoRowsAffected,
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
            "select customer_id from customers where customer_id <= 2 order by customer_id" => {
                QuerySpec {
                    kind: QueryKind::CustomerIdsFirstTwo,
                    schema: customer_id_result(),
                }
            }
            "select customer_id, name from customers where customer_id <= 2 order by customer_id" => {
                QuerySpec {
                    kind: QueryKind::CustomerIdNameFirstTwo,
                    schema: customer_id_name_result(),
                }
            }
            "select order_id from orders where order_id <= 1003 order by order_id" => QuerySpec {
                kind: QueryKind::OrderIdsFirstThree,
                schema: order_id_result(),
            },
            "select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id" => {
                QuerySpec {
                    kind: QueryKind::OrderIdsCustomersRevenueFirstThree,
                    schema: order_id_customer_id_revenue_result(),
                }
            }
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
            "select 1 + 1" => QuerySpec {
                kind: QueryKind::UnnamedExpression,
                schema: unnamed_expression_result(),
            },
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
            "select cast(0x0001ff as varbinary(3)) as bin_value" => QuerySpec {
                kind: QueryKind::BinaryValue,
                schema: binary_result(),
            },
            "select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value" => {
                QuerySpec {
                    kind: QueryKind::GuidValue,
                    schema: guid_result(),
                }
            }
            "select cast('1234.56' as varchar(20)) as num_text" => QuerySpec {
                kind: QueryKind::NumericText,
                schema: text_result("num_text", 20),
            },
            "select cast('12x' as varchar(20)) as num_text" => QuerySpec {
                kind: QueryKind::InvalidNumericText,
                schema: text_result("num_text", 20),
            },
            "select cast('2023-01-15' as varchar(20)) as date_text" => QuerySpec {
                kind: QueryKind::DateText,
                schema: text_result("date_text", 20),
            },
            "select cast('10:30:00' as varchar(20)) as time_text" => QuerySpec {
                kind: QueryKind::TimeText,
                schema: text_result("time_text", 20),
            },
            "select cast('2023-01-15 10:30:00' as varchar(30)) as ts_text" => QuerySpec {
                kind: QueryKind::TimestampText,
                schema: text_result("ts_text", 30),
            },
            "select cast('2023-13-45' as varchar(20)) as bad_text" => QuerySpec {
                kind: QueryKind::InvalidTemporalText,
                schema: text_result("bad_text", 20),
            },
            "select 'interval ''163'' year' as iv_text" => QuerySpec {
                kind: QueryKind::IntervalOverflowText,
                schema: text_result("iv_text", 22),
            },
            "select 'interval ''abc'' year' as iv_text" => QuerySpec {
                kind: QueryKind::IntervalInvalidText,
                schema: text_result("iv_text", 22),
            },
            _ if query == INTERVAL_LITERALS_SQL => QuerySpec {
                kind: QueryKind::IntervalLiterals,
                schema: interval_literals_result(),
            },
            _ => return None,
        };
        Some(spec)
    }
}

/// The thirteen interval literals the capture reads as one row.
const INTERVAL_LITERALS_SQL: &str = "select 'interval ''63'' year' as c1, 'interval ''11'' month' as c2, 'interval ''63'' day' as c3, 'interval ''12'' hour' as c4, 'interval ''39'' minute' as c5, 'interval ''59.163'' second(3)' as c6, 'interval ''63-11'' year to month' as c7, 'interval ''63 12'' day to hour' as c8, 'interval ''63 12:39'' day to minute' as c9, 'interval ''63 12:39:59.163'' day to second(3)' as c10, 'interval ''12:39'' hour to minute' as c11, 'interval ''12:39:59.163'' hour to second(3)' as c12, 'interval ''39:59.163'' minute to second(3)' as c13";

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

fn order_id_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("order_id", 4, 10, 0, false)])
}

fn order_id_customer_id_revenue_result() -> ResultSchema {
    ResultSchema::new(vec![
        ColumnSpec::new("order_id", 4, 10, 0, false),
        ColumnSpec::new("customer_id", 4, 10, 0, false),
        ColumnSpec::new("revenue", 3, 10, 2, false),
    ])
}

fn nullable_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("nullable_value", 4, 10, 0, true)])
}

fn unnamed_expression_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("", 4, 10, 0, true)])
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

fn binary_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("bin_value", -2, 3, 0, false)])
}

fn guid_result() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new("guid_value", -11, 36, 0, false)])
}

fn text_result(name: &str, column_size: u64) -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new(name, 12, column_size, 0, false)])
}

fn interval_literals_result() -> ResultSchema {
    let sizes = [22, 24, 21, 22, 24, 30, 32, 30, 33, 42, 33, 39, 37];
    ResultSchema::new(
        sizes
            .iter()
            .enumerate()
            .map(|(index, size)| ColumnSpec::new(&format!("c{}", index + 1), 12, *size, 0, false))
            .collect(),
    )
}
