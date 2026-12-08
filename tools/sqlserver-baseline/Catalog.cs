namespace SqlServerBaseline;

internal static class Catalog
{
    // This order is the checked-in JSON's scenario order. Add new scenarios at
    // the end of their domain list and add the list here deliberately; do not
    // reorder existing groups without re-capturing the baseline.
    internal static IReadOnlyList<ScenarioDefinition> All { get; } =
    [
        .. Scenarios.EnvironmentAttributes,
        .. Scenarios.ConnectionLifecycle,
        .. Scenarios.EnvironmentTeardown,
        .. Scenarios.ConnectionTeardown,
        .. Scenarios.EnvironmentDiagnostics,
        .. Scenarios.Statement,
        .. Scenarios.Metadata,
        .. Scenarios.Fetch,
        .. Scenarios.Descriptor,
        .. Scenarios.Bind,
        .. Scenarios.Info,
        .. Scenarios.Prepare,
        .. Scenarios.Execute,
        .. Scenarios.Functions,
        .. Scenarios.TypeInfo,
        .. Scenarios.Tables,
        .. Scenarios.Columns,
        .. Scenarios.PrimaryKeys,
        .. Scenarios.ForeignKeys,
        .. Scenarios.Statistics,
        .. Scenarios.Procedures,
        .. Scenarios.ProcedureColumns,
        .. Scenarios.TablePrivileges,
        .. Scenarios.ColumnPrivileges,
        .. Scenarios.SpecialColumns,
    ];
}
