using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Net;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Controller;
using FlexOdbc.Sidecar.CSharp.Model;

namespace FlexOdbc.Sidecar.CSharp.Server;

/// <summary>The parsed command line.</summary>
internal sealed class GrpcOptions
{
    private static readonly HashSet<string> KnownFlags = new(StringComparer.Ordinal)
    {
        "--launch-material-stdin",
        "--tls-cert",
        "--tls-key",
        "--client-ca",
        "--token-file",
        "--bind",
        "--idle-timeout-ms",
        "--principal",
    };

    public required IPEndPoint Bind { get; init; }

    public string? TlsCertPath { get; init; }

    public string? TlsKeyPath { get; init; }

    public string? ClientCaPath { get; init; }

    public string? TokenFilePath { get; init; }

    /// <summary>
    /// When true the server reads the launch material from stdin and none of
    /// the file flags is set.
    /// </summary>
    public bool LaunchMaterialStdin { get; init; }

    public long IdleTimeoutMs { get; init; }

    /// <summary>The authenticated client population's name.</summary>
    public string Principal { get; init; } = "sidecar";

    /// <summary>Parse the server flags. Paths are not read here.</summary>
    public static GrpcOptions Parse(string[] args)
    {
        IPEndPoint? bind = null;
        string? tlsCert = null;
        string? tlsKey = null;
        string? clientCa = null;
        string? tokenFile = null;
        bool launchMaterialStdin = false;
        long idleTimeoutMs = (long)GrpcLimits.DefaultIdleTimeout.TotalMilliseconds;
        string principal = "sidecar";

        int index = 0;
        while (index < args.Length)
        {
            string flag = args[index];
            if (!KnownFlags.Contains(flag))
            {
                throw new GrpcUsageException($"unknown flag: {flag}");
            }
            if (flag == "--launch-material-stdin")
            {
                launchMaterialStdin = true;
                index++;
                continue;
            }
            if (index + 1 >= args.Length)
            {
                throw new GrpcUsageException($"{flag} requires a value");
            }
            string value = args[index + 1];
            switch (flag)
            {
                case "--tls-cert":
                    tlsCert = value;
                    break;
                case "--tls-key":
                    tlsKey = value;
                    break;
                case "--client-ca":
                    clientCa = value;
                    break;
                case "--token-file":
                    tokenFile = value;
                    break;
                case "--bind":
                    try
                    {
                        bind = IPEndPoint.Parse(value);
                    }
                    catch (FormatException)
                    {
                        throw new GrpcUsageException(
                            $"invalid --bind address: {value}");
                    }
                    break;
                case "--idle-timeout-ms":
                    if (!long.TryParse(
                            value,
                            NumberStyles.None,
                            CultureInfo.InvariantCulture,
                            out idleTimeoutMs))
                    {
                        throw new GrpcUsageException(
                            $"invalid --idle-timeout-ms value: {value}");
                    }
                    break;
                case "--principal":
                    principal = value;
                    break;
                default:
                    throw new GrpcUsageException($"unknown flag: {flag}");
            }
            index += 2;
        }

        if (launchMaterialStdin)
        {
            string? conflicting = tlsCert is not null ? "--tls-cert"
                : tlsKey is not null ? "--tls-key"
                : tokenFile is not null ? "--token-file"
                : clientCa is not null ? "--client-ca"
                : null;
            if (conflicting is not null)
            {
                throw new GrpcUsageException(
                    $"--launch-material-stdin cannot be combined with {conflicting}");
            }
        }
        else
        {
            if (tlsCert is null)
            {
                throw new GrpcUsageException("--tls-cert is required");
            }
            if (tlsKey is null)
            {
                throw new GrpcUsageException("--tls-key is required");
            }
            if (clientCa is null && tokenFile is null)
            {
                throw new GrpcUsageException(
                    "at least one of --client-ca or --token-file is required");
            }
        }

        return new GrpcOptions
        {
            Bind = bind ?? new IPEndPoint(IPAddress.Loopback, 8443),
            TlsCertPath = tlsCert,
            TlsKeyPath = tlsKey,
            ClientCaPath = clientCa,
            TokenFilePath = tokenFile,
            LaunchMaterialStdin = launchMaterialStdin,
            IdleTimeoutMs = idleTimeoutMs,
            Principal = principal,
        };
    }
}

/// <summary>A command-line usage error: a stderr message and a non-zero exit.</summary>
internal sealed class GrpcUsageException : Exception
{
    public GrpcUsageException(string message)
        : base(message)
    {
    }
}

/// <summary>The gRPC server entry point: read the material, bind, and serve.</summary>
internal static class GrpcMode
{
    public const string Usage =
        "usage: csharp-sidecar --tls-cert <PEM> --tls-key <PEM>\n"
        + "           [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]\n"
        + "           [--idle-timeout-ms <N>] [--principal <NAME>]\n"
        + "       csharp-sidecar --launch-material-stdin [--bind <ADDR>]\n"
        + "           [--idle-timeout-ms <N>] [--principal <NAME>]";

    public static int Run(string[] args)
    {
        GrpcServerConfig? config = null;
        LaunchMaterial? material = null;
        try
        {
            GrpcOptions options = GrpcOptions.Parse(args);
            byte[] certPem;
            byte[] keyPem;
            byte[]? clientCaPem;
            AuthToken? token;
            if (options.LaunchMaterialStdin)
            {
                material = LaunchMaterial.Read(Console.OpenStandardInput());
                certPem = material.CertPem;
                keyPem = material.KeyPem;
                clientCaPem = null;
                token = material.Token;
            }
            else
            {
                certPem = ReadFile(options.TlsCertPath!);
                keyPem = ReadFile(options.TlsKeyPath!);
                clientCaPem = options.ClientCaPath is null
                    ? null
                    : ReadFile(options.ClientCaPath);
                token = options.TokenFilePath is null
                    ? null
                    : AuthToken.FromFirstLine(ReadFile(options.TokenFilePath));
            }

            config = new GrpcServerConfig
            {
                Bind = options.Bind,
                Tls = new TlsIdentity(certPem, keyPem, clientCaPem),
                Token = token,
                IdleTimeout = TimeSpan.FromMilliseconds(options.IdleTimeoutMs),
                Principal = options.Principal,
            };

            using GrpcBoundServer bound = GrpcBoundServer.Bind(
                config,
                new CsvSessionFactory());
            Console.Error.WriteLine(
                $"csharp-sidecar: grpc listening on {bound.LocalAddress}");
            bound.ServeBlocking();
            return 0;
        }
        catch (GrpcUsageException ex)
        {
            Console.Error.WriteLine(ex.Message);
            Console.Error.WriteLine(Usage);
            return 2;
        }
        catch (GrpcConfigException ex)
        {
            Console.Error.WriteLine(ex.Message);
            return 2;
        }
        catch (IOException ex)
        {
            Console.Error.WriteLine($"csharp-sidecar: {ex.Message}");
            return 2;
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"csharp-sidecar: {ex.Message}");
            return 1;
        }
        finally
        {
            config?.Dispose();
            material?.Dispose();
        }
    }

    private static byte[] ReadFile(string path)
    {
        try
        {
            return File.ReadAllBytes(path);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            throw new GrpcUsageException($"could not read {path}: {ex.Message}");
        }
    }
}

/// <summary>One channel's application session over the unchanged router.</summary>
internal sealed class RouterSession : ISessionHandler
{
    private readonly ISidecarBackend backend;

    public RouterSession(ISidecarBackend backend)
    {
        this.backend = backend;
    }

    public int ConnectedCount => backend.ConnectedCount;

    public SessionReply Call(Request request, ICancelToken token)
    {
        RoutingResult result = RequestRouter.Route(request, backend, token);
        return new SessionReply(result.Response, result.Close);
    }

    public void Close()
    {
        backend.FreeEnv();
        if (backend is IDisposable disposable)
        {
            disposable.Dispose();
        }
    }
}

/// <summary>Loads the fixture data per accepted channel.</summary>
internal sealed class CsvSessionFactory : ISessionFactory
{
    public ISessionHandler Create()
    {
        return new RouterSession(CsvBackend.LoadFromEnvironment());
    }
}
