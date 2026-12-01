using System;
using System.IO;
using FlexOdbc.Sidecar.CSharp.Backend;

namespace FlexOdbc.Sidecar.CSharp.Tests
{
    internal static class FixtureData
    {
        public static string DataDirectory()
        {
            var directory = new DirectoryInfo(AppContext.BaseDirectory);
            while (directory is not null)
            {
                string candidate = Path.Combine(
                    directory.FullName,
                    "test-harness",
                    "data",
                    "customers.csv");
                if (File.Exists(candidate))
                {
                    return Path.GetDirectoryName(candidate)!;
                }
                directory = directory.Parent;
            }
            throw new DirectoryNotFoundException(
                $"test-harness/data not found above {AppContext.BaseDirectory}");
        }

        public static CsvBackend Backend()
        {
            return CsvBackend.Load(DataDirectory());
        }
    }
}
