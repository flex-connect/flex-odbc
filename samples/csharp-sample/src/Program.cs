using System;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Server;

namespace FlexOdbc.Sidecar.CSharp
{
    /// <summary>Composition root: select the backend and run the server loop.</summary>
    internal static class Program
    {
        private static int Main(string[] args)
        {
            ISidecarBackend backend;
            try
            {
                backend = args.Contains("--odbc")
                    ? new OdbcBackend()
                    : CsvBackend.LoadFromEnvironment();
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine($"C# sidecar: {ex.Message}");
                return 1;
            }

            Console.Error.WriteLine("C# sidecar started. Waiting for commands...");
            try
            {
                using var input = Console.OpenStandardInput();
                using var output = Console.OpenStandardOutput();
                SidecarServer.Serve(input, output, backend);
            }
            finally
            {
                if (backend is IDisposable disposable)
                {
                    disposable.Dispose();
                }
            }

            Console.Error.WriteLine("C# sidecar exiting.");
            return 0;
        }
    }
}
