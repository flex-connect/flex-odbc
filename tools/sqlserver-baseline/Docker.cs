using System.ComponentModel;
using System.Diagnostics;
using System.Text.Json;

namespace SqlServerBaseline;

internal static class Docker
{
    internal static void EnsureRunning(string name, string image, string? saPassword)
    {
        if (IsRunning(name))
        {
            return;
        }

        ProcessResult inspect = Run(["inspect", name], throwOnError: false);
        if (inspect.ExitCode == 0)
        {
            Run(["start", name], throwOnError: true);
            return;
        }

        if (string.IsNullOrEmpty(saPassword))
        {
            throw new InvalidOperationException(
                $"Set MSSQL_SA_PASSWORD to create container '{name}'.");
        }

        // Pass the password through the environment rather than argv so it does
        // not appear in the docker process command line.
        Dictionary<string, string?> environment = new()
        {
            ["MSSQL_SA_PASSWORD"] = saPassword,
        };
        Run(
            [
                "run",
                "-d",
                "--name",
                name,
                "-e",
                "ACCEPT_EULA=Y",
                "-e",
                "MSSQL_SA_PASSWORD",
                "-p",
                "1433:1433",
                image,
            ],
            throwOnError: true,
            environment);
    }

    internal static string? ContainerPassword(string name)
    {
        ProcessResult result = Run(
            ["inspect", name, "--format", "{{json .Config.Env}}"],
            throwOnError: false);
        if (result.ExitCode != 0 || string.IsNullOrWhiteSpace(result.StandardOutput))
        {
            return null;
        }

        try
        {
            using JsonDocument document = JsonDocument.Parse(result.StandardOutput);
            foreach (JsonElement item in document.RootElement.EnumerateArray())
            {
                string? value = item.GetString();
                if (value is null)
                {
                    continue;
                }
                if (value.StartsWith("MSSQL_SA_PASSWORD=", StringComparison.Ordinal))
                {
                    return value["MSSQL_SA_PASSWORD=".Length..];
                }
                if (value.StartsWith("SA_PASSWORD=", StringComparison.Ordinal))
                {
                    return value["SA_PASSWORD=".Length..];
                }
            }
        }
        catch (JsonException)
        {
            return null;
        }
        return null;
    }

    private static bool IsRunning(string name)
    {
        ProcessResult result = Run(
            ["ps", "--filter", $"name=^/{name}$", "--format", "{{.Names}}"],
            throwOnError: false);
        return result.ExitCode == 0 && !string.IsNullOrWhiteSpace(result.StandardOutput);
    }

    private static ProcessResult Run(
        IReadOnlyList<string> arguments,
        bool throwOnError,
        IReadOnlyDictionary<string, string?>? environment = null)
    {
        ProcessStartInfo start = new("docker")
        {
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
        };
        foreach (string argument in arguments)
        {
            start.ArgumentList.Add(argument);
        }
        if (environment is not null)
        {
            foreach ((string key, string? value) in environment)
            {
                start.Environment[key] = value;
            }
        }

        Process process;
        try
        {
            process = Process.Start(start)
                ?? throw new InvalidOperationException("docker did not start");
        }
        catch (Win32Exception ex)
        {
            throw new InvalidOperationException($"Cannot run docker: {ex.Message}", ex);
        }

        using (process)
        {
            Task<string> stdout = process.StandardOutput.ReadToEndAsync();
            Task<string> stderr = process.StandardError.ReadToEndAsync();
            process.WaitForExit();
            string output = stdout.GetAwaiter().GetResult();
            string error = stderr.GetAwaiter().GetResult();
            if (throwOnError && process.ExitCode != 0)
            {
                throw new InvalidOperationException(
                    $"docker {string.Join(' ', arguments)} failed: {error.Trim()}");
            }
            return new ProcessResult(process.ExitCode, output);
        }
    }

    private sealed record ProcessResult(int ExitCode, string StandardOutput);
}
