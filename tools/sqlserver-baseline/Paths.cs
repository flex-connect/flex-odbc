namespace SqlServerBaseline;

internal static class Paths
{
    /// <summary>Locate the repository root from the working directory or the assembly location.</summary>
    internal static string RepoRoot()
    {
        foreach (string start in new[] { Directory.GetCurrentDirectory(), AppContext.BaseDirectory })
        {
            DirectoryInfo? directory = new(start);
            while (directory is not null)
            {
                if (File.Exists(Path.Combine(directory.FullName, "Cargo.toml"))
                    && Directory.Exists(Path.Combine(directory.FullName, "test-harness")))
                {
                    return directory.FullName;
                }
                directory = directory.Parent;
            }
        }
        throw new InvalidOperationException(
            "Could not find the repository root; run from the repository or pass --data-dir.");
    }

    internal static string DataDir(Options options)
    {
        return options.DataDir ?? Path.Combine(RepoRoot(), "test-harness", "data");
    }
}
