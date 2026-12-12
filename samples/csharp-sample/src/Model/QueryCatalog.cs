namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>The fixture queries the sample answers, keyed by normalized SQL.</summary>
public enum QueryKind
{
    Empty,
    NonQuery,
    /// <summary>A searched DML that affected a known number of rows.</summary>
    AffectedRows,
    /// <summary>A searched DML that matched no rows (SQL_NO_DATA).</summary>
    NoRowsAffected,
    CustomerIds,
    CustomerNames,
    CustomerNameById,
    CustomerIdAndName,
    CustomerIdsFirstTwo,
    CustomerIdNameFirstTwo,
    OrderIdsFirstThree,
    OrderIdsCustomersRevenueFirstThree,
    NullableValue,
    NullableValues,
    /// <summary>An unnamed INTEGER expression (select 1 + 1).</summary>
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

/// <summary>A matched query's kind and result descriptor.</summary>
public sealed record QuerySpec(
    QueryKind Kind,
    ResultSchema Schema,
    long? CustomerId = null,
    ulong? AffectedRows = null);

/// <summary>Maps a normalized SQL string to its query kind and result descriptor.</summary>
public static class QueryCatalog
{
    /// <summary>A searched DML reports an affected-row outcome and no result set.</summary>
    public static bool IsSearchedDml(QueryKind kind)
    {
        return kind == QueryKind.AffectedRows || kind == QueryKind.NoRowsAffected;
    }

    public static QuerySpec? Lookup(string query)
    {
        // The parameterized lookup shape after `?` substitution (ADR 0004).
        // A NULL or non-integer literal selects no row.
        const string byIdPrefix = "select name from customers where customer_id = ";
        if (query.StartsWith(byIdPrefix, System.StringComparison.Ordinal))
        {
            string literal = query.Substring(byIdPrefix.Length);
            long? customerId = long.TryParse(
                literal,
                System.Globalization.NumberStyles.Integer,
                System.Globalization.CultureInfo.InvariantCulture,
                out long parsed)
                ? parsed
                : null;
            return new QuerySpec(QueryKind.CustomerNameById, NameResult(), customerId);
        }

        // The data-at-execution probe compares a cast customer id with the
        // assembled parameter; the replay asserts only the final return code.
        const string castProbePrefix =
            "select name from customers where cast(customer_id as varchar(10)) ";
        if (query.StartsWith(castProbePrefix, System.StringComparison.Ordinal))
        {
            return new QuerySpec(QueryKind.NoRows, NameResult());
        }

        switch (query)
        {
            case "":
            case "select 1":
                return new QuerySpec(QueryKind.Empty, ResultSchema.Empty);
            case "set nocount on":
                return new QuerySpec(QueryKind.NonQuery, ResultSchema.Empty);
            case "create table #row_count_temp (id int not null, name varchar(20) null)":
                return new QuerySpec(QueryKind.NonQuery, ResultSchema.Empty);
            case "update customers set name = name where customer_id <= 2":
                return new QuerySpec(QueryKind.AffectedRows, ResultSchema.Empty, null, 2);
            case "update customers set name = name where customer_id <= 3":
                return new QuerySpec(QueryKind.AffectedRows, ResultSchema.Empty, null, 3);
            case "update customers set name = name where 1 = 0":
                return new QuerySpec(QueryKind.NoRowsAffected, ResultSchema.Empty);
            case "insert into #row_count_temp (id, name) values (1, 'a')":
                return new QuerySpec(QueryKind.AffectedRows, ResultSchema.Empty, null, 1);
            case "insert into #row_count_temp (id, name) values (1, 'a'), (2, 'b')":
                return new QuerySpec(QueryKind.AffectedRows, ResultSchema.Empty, null, 2);
            case "delete from #row_count_temp where id <= 2":
                return new QuerySpec(QueryKind.AffectedRows, ResultSchema.Empty, null, 2);
            case "update #row_count_temp set name = name where id = 99":
                return new QuerySpec(QueryKind.NoRowsAffected, ResultSchema.Empty);
            case "delete from #row_count_temp where id = 99":
                return new QuerySpec(QueryKind.NoRowsAffected, ResultSchema.Empty);
            case "select customer_id from customers order by customer_id":
                return new QuerySpec(QueryKind.CustomerIds, CustomerIdResult());
            case "select name from customers order by customer_id":
                return new QuerySpec(QueryKind.CustomerNames, NameResult());
            case "select customer_id, name from customers order by customer_id":
                return new QuerySpec(QueryKind.CustomerIdAndName, CustomerIdNameResult());
            case "select customer_id from customers where customer_id <= 2 order by customer_id":
                return new QuerySpec(QueryKind.CustomerIdsFirstTwo, CustomerIdResult());
            case "select customer_id, name from customers where customer_id <= 2 order by customer_id":
                return new QuerySpec(QueryKind.CustomerIdNameFirstTwo, CustomerIdNameResult());
            case "select order_id from orders where order_id <= 1003 order by order_id":
                return new QuerySpec(QueryKind.OrderIdsFirstThree, OrderIdResult());
            case "select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id":
                return new QuerySpec(
                    QueryKind.OrderIdsCustomersRevenueFirstThree,
                    OrderIdCustomerIdRevenueResult());
            case "select cast(null as int) as nullable_value":
                return new QuerySpec(QueryKind.NullableValue, NullableResult());
            case "select cast(null as int) as nullable_value from customers order by customer_id":
                return new QuerySpec(QueryKind.NullableValues, NullableResult());
            case "select 1 + 1":
                return new QuerySpec(QueryKind.UnnamedExpression, UnnamedExpressionResult());
            case "select customer_id from customers where 1 = 0":
                return new QuerySpec(QueryKind.NoRows, CustomerIdResult());
            // The descriptor-field probes read record 1 only; the empty
            // `where 1 = 0` page keeps the metadata work to that record.
            case "select name from customers where 1 = 0":
                return new QuerySpec(QueryKind.NoRows, NameResult());
            // The wide descriptor-field alias reads: the IRD reports the
            // alias text and the fixture `name` column's type, with no rows.
            case "select name as [café😀] from customers where 1 = 0":
                return new QuerySpec(
                    QueryKind.NoRows,
                    ResultWith(new ColumnSpec("café😀", -9, 64, 0, false)));
            case "select name as [😀ab] from customers where 1 = 0":
                return new QuerySpec(
                    QueryKind.NoRows,
                    ResultWith(new ColumnSpec("😀ab", -9, 64, 0, false)));
            case "select customer_id, name, country, credit_limit, active, created_at, rating from customers where 1 = 0":
                return new QuerySpec(QueryKind.NoRows, CustomerIdResult());
            case "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id":
                return new QuerySpec(QueryKind.CustomerTypes, CustomerTypesResult());
            case "select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id":
                return new QuerySpec(QueryKind.OrderTypes, OrderTypesResult());
            case "select revenue from orders order by order_id":
                return new QuerySpec(QueryKind.OrderRevenues, RevenueResult());
            case "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country":
                return new QuerySpec(QueryKind.CountryRevenue, CountryRevenueResult());
            case "select credit_limit from customers order by customer_id":
                return new QuerySpec(QueryKind.CreditLimits, CreditLimitResult());
            case "select rating from customers order by customer_id":
                return new QuerySpec(QueryKind.Ratings, RatingResult());
            case "select active from customers order by customer_id":
                return new QuerySpec(QueryKind.ActiveFlags, ActiveResult());
            case "select created_at from customers order by customer_id":
                return new QuerySpec(QueryKind.CreatedAtValues, CreatedAtResult());
            case "select country from customers order by customer_id":
                return new QuerySpec(QueryKind.Countries, CountryResult());
            case "select created_at, active, rating from customers order by customer_id":
                return new QuerySpec(QueryKind.CustomerMetadata, CustomerMetadataResult());
            case "select cast(0x0001ff as varbinary(3)) as bin_value":
                return new QuerySpec(QueryKind.BinaryValue, BinaryResult());
            case "select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value":
                return new QuerySpec(QueryKind.GuidValue, GuidResult());
            case "select cast('1234.56' as varchar(20)) as num_text":
                return new QuerySpec(QueryKind.NumericText, TextResult("num_text", 20));
            case "select cast('12x' as varchar(20)) as num_text":
                return new QuerySpec(QueryKind.InvalidNumericText, TextResult("num_text", 20));
            case "select cast('2023-01-15' as varchar(20)) as date_text":
                return new QuerySpec(QueryKind.DateText, TextResult("date_text", 20));
            case "select cast('10:30:00' as varchar(20)) as time_text":
                return new QuerySpec(QueryKind.TimeText, TextResult("time_text", 20));
            case "select cast('2023-01-15 10:30:00' as varchar(30)) as ts_text":
                return new QuerySpec(QueryKind.TimestampText, TextResult("ts_text", 30));
            case "select cast('2023-13-45' as varchar(20)) as bad_text":
                return new QuerySpec(QueryKind.InvalidTemporalText, TextResult("bad_text", 20));
            case "select 'interval ''163'' year' as iv_text":
                return new QuerySpec(QueryKind.IntervalOverflowText, TextResult("iv_text", 22));
            case "select 'interval ''abc'' year' as iv_text":
                return new QuerySpec(QueryKind.IntervalInvalidText, TextResult("iv_text", 22));
            case IntervalLiteralsSql:
                return new QuerySpec(QueryKind.IntervalLiterals, IntervalLiteralsResult());
            default:
                return null;
        }
    }

    private static ResultSchema ResultWith(params ColumnSpec[] columns)
    {
        return new ResultSchema(columns);
    }

    private static ResultSchema CustomerIdResult()
    {
        return ResultWith(new ColumnSpec("customer_id", 4, 10, 0, false));
    }

    private static ResultSchema NameResult()
    {
        return ResultWith(new ColumnSpec("name", -9, 64, 0, false));
    }

    private static ResultSchema CustomerIdNameResult()
    {
        return ResultWith(
            new ColumnSpec("customer_id", 4, 10, 0, false),
            new ColumnSpec("name", -9, 64, 0, false));
    }

    private static ResultSchema OrderIdResult()
    {
        return ResultWith(new ColumnSpec("order_id", 4, 10, 0, false));
    }

    private static ResultSchema OrderIdCustomerIdRevenueResult()
    {
        return ResultWith(
            new ColumnSpec("order_id", 4, 10, 0, false),
            new ColumnSpec("customer_id", 4, 10, 0, false),
            new ColumnSpec("revenue", 3, 10, 2, false));
    }

    private static ResultSchema NullableResult()
    {
        return ResultWith(new ColumnSpec("nullable_value", 4, 10, 0, true));
    }

    private static ResultSchema UnnamedExpressionResult()
    {
        return ResultWith(new ColumnSpec("", 4, 10, 0, true));
    }

    private static ResultSchema CustomerTypesResult()
    {
        return ResultWith(
            new ColumnSpec("customer_id", 4, 10, 0, false),
            new ColumnSpec("name", -9, 64, 0, false),
            new ColumnSpec("country", 12, 2, 0, false),
            new ColumnSpec("created_at", 93, 23, 3, false),
            new ColumnSpec("credit_limit", 3, 10, 2, false),
            new ColumnSpec("active", -7, 1, 0, false),
            new ColumnSpec("rating", 8, 53, 0, false));
    }

    private static ResultSchema OrderTypesResult()
    {
        return ResultWith(
            new ColumnSpec("order_id", 4, 10, 0, false),
            new ColumnSpec("customer_id", 4, 10, 0, false),
            new ColumnSpec("revenue", 3, 10, 2, false),
            new ColumnSpec("order_ts", 93, 23, 3, false),
            new ColumnSpec("discount_rate", 8, 53, 0, false),
            new ColumnSpec("quantity", 4, 10, 0, false),
            new ColumnSpec("paid", -7, 1, 0, false));
    }

    private static ResultSchema CountryRevenueResult()
    {
        return ResultWith(
            new ColumnSpec("country", 12, 2, 0, false),
            new ColumnSpec("revenue", 3, 10, 2, false));
    }

    private static ResultSchema CreditLimitResult()
    {
        return ResultWith(new ColumnSpec("credit_limit", 3, 10, 2, false));
    }

    private static ResultSchema RevenueResult()
    {
        return ResultWith(new ColumnSpec("revenue", 3, 10, 2, false));
    }

    private static ResultSchema RatingResult()
    {
        return ResultWith(new ColumnSpec("rating", 6, 53, 0, false));
    }

    private static ResultSchema ActiveResult()
    {
        return ResultWith(new ColumnSpec("active", -7, 1, 0, false));
    }

    private static ResultSchema CreatedAtResult()
    {
        return ResultWith(new ColumnSpec("created_at", 93, 23, 3, false));
    }

    private static ResultSchema CountryResult()
    {
        return ResultWith(new ColumnSpec("country", 12, 2, 0, false));
    }

    private static ResultSchema CustomerMetadataResult()
    {
        return ResultWith(
            new ColumnSpec("created_at", 93, 23, 3, false),
            new ColumnSpec("active", -7, 1, 0, false),
            new ColumnSpec("rating", 6, 53, 0, false));
    }

    private static ResultSchema BinaryResult()
    {
        return ResultWith(new ColumnSpec("bin_value", -2, 3, 0, false));
    }

    private static ResultSchema GuidResult()
    {
        return ResultWith(new ColumnSpec("guid_value", -11, 36, 0, false));
    }

    private static ResultSchema TextResult(string name, ulong columnSize)
    {
        return ResultWith(new ColumnSpec(name, 12, columnSize, 0, false));
    }

    private static ResultSchema IntervalLiteralsResult()
    {
        ulong[] sizes = { 22, 24, 21, 22, 24, 30, 32, 30, 33, 42, 33, 39, 37 };
        var columns = new ColumnSpec[sizes.Length];
        for (int index = 0; index < sizes.Length; index++)
        {
            columns[index] = new ColumnSpec(
                "c" + (index + 1).ToString(System.Globalization.CultureInfo.InvariantCulture),
                12,
                sizes[index],
                0,
                false);
        }
        return ResultWith(columns);
    }

    /// <summary>The thirteen interval literals the capture reads as one row.</summary>
    private const string IntervalLiteralsSql =
        "select 'interval ''63'' year' as c1, 'interval ''11'' month' as c2, 'interval ''63'' day' as c3, 'interval ''12'' hour' as c4, 'interval ''39'' minute' as c5, 'interval ''59.163'' second(3)' as c6, 'interval ''63-11'' year to month' as c7, 'interval ''63 12'' day to hour' as c8, 'interval ''63 12:39'' day to minute' as c9, 'interval ''63 12:39:59.163'' day to second(3)' as c10, 'interval ''12:39'' hour to minute' as c11, 'interval ''12:39:59.163'' hour to second(3)' as c12, 'interval ''39:59.163'' minute to second(3)' as c13";
}
