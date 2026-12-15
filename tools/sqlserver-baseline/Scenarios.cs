namespace SqlServerBaseline;

/// <summary>
/// A named call sequence. The catalog is the only hand-authored part of the
/// capture: every expected value is whatever SQL Server returns when the
/// sequence runs.
/// </summary>
internal sealed record ScenarioDefinition(
    string Name,
    int Phase,
    string Replay,
    string Portability,
    Action<ScenarioContext> Run)
{
    internal ScenarioRecord Capture(string connectionString)
    {
        ScenarioContext context = new(connectionString);
        try
        {
            Run(context);
            return new ScenarioRecord
            {
                Name = Name,
                Phase = Phase,
                Replay = Replay,
                Portability = Portability,
                Steps = [.. context.Steps],
            };
        }
        catch (Exception ex)
        {
            throw new InvalidOperationException(
                $"scenario '{Name}' failed: {ex.Message}", ex);
        }
        finally
        {
            context.Cleanup();
        }
    }
}

internal static partial class Scenarios
{
    private const string SelectCustomers =
        "select customer_id, name from customers order by customer_id";
    private const string SelectCustomerIds =
        "select customer_id from customers order by customer_id";
    private const string SelectNames =
        "select name from customers order by customer_id";
    private const string SelectOrderRevenue =
        "select revenue from orders order by order_id";
    private const string SelectNullableValue =
        "select cast(null as int) as nullable_value";
    // One NULL cell per customer, so a bound rowset of size > 1 has an error
    // in every row (the SQLExtendedFetch all-rows-error rule).
    private const string SelectNullValues =
        "select cast(null as int) as nullable_value from customers order by customer_id";
    private const string SelectCountry =
        "select country from customers order by customer_id";
    private const string SelectCountryRevenue =
        "select c.country, sum(o.revenue) as revenue "
        + "from customers c join orders o on c.customer_id = o.customer_id "
        + "group by c.country order by c.country";
    private const string SelectCreditLimits =
        "select credit_limit from customers order by customer_id";
    private const string SelectRatings =
        "select rating from customers order by customer_id";
    private const string SelectActive =
        "select active from customers order by customer_id";
    private const string SelectCreatedAt =
        "select created_at from customers order by customer_id";
    private const string SelectCustomerTypes =
        "select created_at, active, rating from customers order by customer_id";
    // New source families for the remaining SQL-to-C targets. Binary and GUID
    // values are produced with a cast so the fixture schema (and every existing
    // catalog/query baseline) stays unchanged. The character cells carry the
    // numeric, temporal, and interval text the reference converts.
    private const string SelectBinary =
        "select cast(0x0001ff as varbinary(3)) as bin_value";
    private const string SelectGuid =
        "select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value";
    private const string SelectNumericText =
        "select cast('1234.56' as varchar(20)) as num_text";
    private const string SelectInvalidNumericText =
        "select cast('12x' as varchar(20)) as num_text";
    private const string SelectDateText =
        "select cast('2023-01-15' as varchar(20)) as date_text";
    private const string SelectTimeText =
        "select cast('10:30:00' as varchar(20)) as time_text";
    private const string SelectTimestampText =
        "select cast('2023-01-15 10:30:00' as varchar(30)) as ts_text";
    private const string SelectInvalidTemporalText =
        "select cast('2023-13-45' as varchar(20)) as bad_text";
    // DATE and TIME source families, written as ANSI CAST expressions so the
    // server describes a genuine SQL_TYPE_DATE (91) / SQL_TYPE_TIME (92)
    // column. The ODBC escape literals ({d '...'}, {t '...'}) capture as
    // SQL_TYPE_TIMESTAMP (93) on this driver, which would not exercise the
    // date/time source families; the ANSI form passes through the host
    // normalizer unchanged (docs/sidecar-guide.md §5b).
    private const string SelectDateValue =
        "select cast('2023-01-15' as date) as d";
    private const string SelectTimeValue =
        "select cast('10:30:00' as time(0)) as t";
    private const string SelectTimeFractionValue =
        "select cast('10:30:00.1234567' as time(7)) as t";
    // One interval literal per SQL_C_INTERVAL_* target, in target order. Each
    // leading field is two digits so it fits the SQLGetData default leading
    // precision (2); the character text is the full ODBC interval literal.
    private const string SelectIntervalAll =
        "select 'INTERVAL ''63'' YEAR' as c1, "
        + "'INTERVAL ''11'' MONTH' as c2, "
        + "'INTERVAL ''63'' DAY' as c3, "
        + "'INTERVAL ''12'' HOUR' as c4, "
        + "'INTERVAL ''39'' MINUTE' as c5, "
        + "'INTERVAL ''59.163'' SECOND(3)' as c6, "
        + "'INTERVAL ''63-11'' YEAR TO MONTH' as c7, "
        + "'INTERVAL ''63 12'' DAY TO HOUR' as c8, "
        + "'INTERVAL ''63 12:39'' DAY TO MINUTE' as c9, "
        + "'INTERVAL ''63 12:39:59.163'' DAY TO SECOND(3)' as c10, "
        + "'INTERVAL ''12:39'' HOUR TO MINUTE' as c11, "
        + "'INTERVAL ''12:39:59.163'' HOUR TO SECOND(3)' as c12, "
        + "'INTERVAL ''39:59.163'' MINUTE TO SECOND(3)' as c13";
    // A three-digit leading field overflows the default leading precision (2);
    // an unparseable literal is not a valid interval.
    private const string SelectIntervalOverflow =
        "select 'INTERVAL ''163'' YEAR' as iv_text";
    private const string SelectIntervalInvalid =
        "select 'INTERVAL ''abc'' YEAR' as iv_text";
    private const string InvalidSql = "select * from missing_table";

    private static (IntPtr Env, IntPtr Dbc) Setup(
        ScenarioContext context,
        bool connect = true)
    {
        IntPtr env = context.AllocEnv();
        context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, Odbc.SQL_OV_ODBC3, "setup");
        IntPtr dbc = context.AllocDbc(env);
        if (connect)
        {
            context.Connect(dbc, role: "setup");
        }
        return (env, dbc);
    }

    private static (IntPtr Env, IntPtr Dbc, IntPtr Stmt) SetupWithStatement(
        ScenarioContext context,
        bool connect = true)
    {
        (IntPtr env, IntPtr dbc) = Setup(context, connect);
        IntPtr stmt = context.AllocStmt(dbc, "setup");
        return (env, dbc, stmt);
    }
}
