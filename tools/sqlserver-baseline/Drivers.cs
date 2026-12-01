using Microsoft.Win32;

namespace SqlServerBaseline;

internal static class Drivers
{
    private static readonly string[] Preference =
    [
        "ODBC Driver 18 for SQL Server",
        "ODBC Driver 17 for SQL Server",
        "SQL Server",
    ];

    internal static string Detect(string? requested)
    {
        if (!string.IsNullOrWhiteSpace(requested))
        {
            return requested;
        }

        HashSet<string> installed = Installed();
        foreach (string candidate in Preference)
        {
            if (installed.Contains(candidate))
            {
                return candidate;
            }
        }
        throw new InvalidOperationException(
            "No SQL Server ODBC driver found; pass --driver.");
    }

    private static HashSet<string> Installed()
    {
        RegistryView view = Environment.Is64BitProcess
            ? RegistryView.Registry64
            : RegistryView.Registry32;
        using RegistryKey localMachine = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, view);
        using RegistryKey? key = localMachine.OpenSubKey(
            @"SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers");
        string[] names = key?.GetValueNames() ?? [];
        return new HashSet<string>(names, StringComparer.OrdinalIgnoreCase);
    }
}
