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
