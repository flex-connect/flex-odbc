using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Net;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Controller;

namespace FlexOdbc.Sidecar.CSharp.Server
{
    /// <summary>The parsed <c>--grpc</c> command line.</summary>
    internal sealed class GrpcOptions
    {
        public required IPEndPoint Bind { get; init; }

        public required string TlsCertPath { get; init; }

        public required string TlsKeyPath { get; init; }

        public string? ClientCaPath { get; init; }

        public string? TokenFilePath { get; init; }

        public long IdleTimeoutMs { get; init; }

        public bool UseOdbc { get; init; }

        public static bool IsGrpcRequested(string[] args)
        {
            return Array.IndexOf(args, "--grpc") >= 0;
        }

        /// <summary>Parse the <c>--grpc</c> flags. Paths are not read here.</summary>
        public static GrpcOptions Parse(string[] args)
        {
            if (args.Length == 0 || args[0] != "--grpc")
            {
                throw new GrpcUsageException("`--grpc` must be the first argument");
            }

            IPEndPoint? bind = null;
            string? tlsCert = null;
            string? tlsKey = null;
            string? clientCa = null;
            string? tokenFile = null;
            long idleTimeoutMs = (long)GrpcLimits.DefaultIdleTimeout.TotalMilliseconds;
            bool useOdbc = false;

            int index = 1;
            while (index < args.Length)
            {
                string flag = args[index];
                if (flag == "--odbc")
                {
                    useOdbc = true;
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
                    default:
                        throw new GrpcUsageException($"unknown flag: {flag}");
                }
                index += 2;
            }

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

            return new GrpcOptions
            {
                Bind = bind ?? new IPEndPoint(IPAddress.Loopback, 8443),
                TlsCertPath = tlsCert,
                TlsKeyPath = tlsKey,
                ClientCaPath = clientCa,
                TokenFilePath = tokenFile,
                IdleTimeoutMs = idleTimeoutMs,
                UseOdbc = useOdbc,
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

    /// <summary>The <c>--grpc</c> mode: read the material, bind, and serve.</summary>
    internal static class GrpcMode
    {
        public const string Usage =
            "usage: csharp-sidecar --grpc --tls-cert <PEM> --tls-key <PEM>\n"
            + "           [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]\n"
            + "           [--idle-timeout-ms <N>] [--odbc]";

        public static int Run(string[] args)
        {
            GrpcServerConfig? config = null;
            try
            {
                GrpcOptions options = GrpcOptions.Parse(args);
                byte[] certPem = ReadFile(options.TlsCertPath);
                byte[] keyPem = ReadFile(options.TlsKeyPath);
                byte[]? clientCaPem = options.ClientCaPath is null
                    ? null
                    : ReadFile(options.ClientCaPath);
                AuthToken? token = options.TokenFilePath is null
                    ? null
                    : AuthToken.FromFirstLine(ReadFile(options.TokenFilePath));

                config = new GrpcServerConfig
                {
                    Bind = options.Bind,
                    Tls = new TlsIdentity(certPem, keyPem, clientCaPem),
                    Token = token,
                    IdleTimeout = TimeSpan.FromMilliseconds(options.IdleTimeoutMs),
                };

                using GrpcBoundServer bound = GrpcBoundServer.Bind(
                    config,
                    new CsvSessionFactory(options.UseOdbc));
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

        public SessionReply Call(Request request)
        {
            RoutingResult result = RequestRouter.Route(request, backend);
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
        private readonly bool useOdbc;

        public CsvSessionFactory(bool useOdbc)
        {
            this.useOdbc = useOdbc;
        }

        public ISessionHandler Create()
        {
            ISidecarBackend backend = useOdbc
                ? new OdbcBackend()
                : CsvBackend.LoadFromEnvironment();
            return new RouterSession(backend);
        }
    }
}
