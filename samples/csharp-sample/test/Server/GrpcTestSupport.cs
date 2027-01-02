using System;
using System.Collections.Generic;
using System.Net;
using System.Net.Security;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Model;
using FlexOdbc.Sidecar.CSharp.Server;
using FlexOdbc.Sidecar.CSharp.View;
using Grpc.Core;
using Grpc.Net.Client;
using Xunit;
using ProtoSidecar = FlexConnect.Odbc.Proto.Sidecar;

namespace FlexOdbc.Sidecar.CSharp.Tests;

/// <summary>Shared TLS material, a controllable session, and a client.</summary>
internal static class GrpcTestSupport
{
    public const string Token = "test-token";

    /// <summary>Attempts for a scenario whose first call can lose the idle race.</summary>
    public const int FirstCallAttempts = 3;

    /// <summary>
    /// Whether a first call reached the server after its idle watcher closed
    /// the session. The lazy channel's TLS setup can outlast the idle timeout
    /// on a loaded runner, so the scenario retries on a fresh server.
    /// </summary>
    public static bool IsFirstCallIdleRace(RpcException error)
    {
        return error.StatusCode == StatusCode.FailedPrecondition
            || error.StatusCode == StatusCode.Unavailable;
    }

    public static GrpcServerConfig Config(
        TestPki pki,
        string? token,
        bool mutualTls = false,
        TimeSpan? idle = null,
        IAuthorizationPolicy? policy = null,
        string principal = "sidecar")
    {
        return new GrpcServerConfig
        {
            Bind = new IPEndPoint(IPAddress.Loopback, 0),
            Tls = new TlsIdentity(
                Encoding.UTF8.GetBytes(pki.ServerCertPem),
                Encoding.UTF8.GetBytes(pki.ServerKeyPem),
                mutualTls ? Encoding.UTF8.GetBytes(pki.CaCertPem) : null),
            Token = token is null
                ? null
                : AuthToken.FromFirstLine(Encoding.UTF8.GetBytes(token)),
            IdleTimeout = idle ?? TimeSpan.Zero,
            Principal = principal,
            Policy = policy,
        };
    }

    public static GrpcServerConfig Config(
        TestChainPki pki,
        string? token,
        string? certPem = null)
    {
        return new GrpcServerConfig
        {
            Bind = new IPEndPoint(IPAddress.Loopback, 0),
            Tls = new TlsIdentity(
                Encoding.UTF8.GetBytes(certPem ?? pki.ServerChainPem),
                Encoding.UTF8.GetBytes(pki.ServerKeyPem),
                null),
            Token = token is null
                ? null
                : AuthToken.FromFirstLine(Encoding.UTF8.GetBytes(token)),
            IdleTimeout = TimeSpan.Zero,
        };
    }

    public static TestConnection Connect(
        GrpcBoundServer bound,
        TestPki pki,
        bool withClientCertificate = false,
        X509Certificate2? clientCertificate = null,
        int? maxSendMessageSize = null)
    {
        var handler = new SocketsHttpHandler();
        X509Certificate2 ca = pki.CaCertificate;
        handler.SslOptions.RemoteCertificateValidationCallback =
            (_, certificate, _, errors) => ValidateServer(certificate, ca, errors);
        X509Certificate2? presented = clientCertificate
            ?? (withClientCertificate ? pki.ClientCertificate : null);
        if (presented is not null)
        {
            handler.SslOptions.ClientCertificates =
                new X509CertificateCollection { presented };
        }
        GrpcChannel channel = GrpcChannel.ForAddress(
            $"https://{bound.LocalAddress}",
            new GrpcChannelOptions
            {
                HttpHandler = handler,
                MaxSendMessageSize = maxSendMessageSize,
            });
        return new TestConnection(channel, handler);
    }

    /// <summary>
    /// A client that trusts exactly <paramref name="root"/> and preloads no
    /// other certificate, so any intermediate must arrive in the server's
    /// presented chain.
    /// </summary>
    public static TestConnection ConnectTrustingOnlyRoot(
        GrpcBoundServer bound,
        X509Certificate2 root)
    {
        var handler = new SocketsHttpHandler();
        handler.SslOptions.RemoteCertificateValidationCallback =
            (_, certificate, chain, errors) =>
                ValidateServerWithPresentedChain(certificate, chain, root, errors);
        GrpcChannel channel = GrpcChannel.ForAddress(
            $"https://{bound.LocalAddress}",
            new GrpcChannelOptions { HttpHandler = handler });
        return new TestConnection(channel, handler);
    }

    public static Task<Response> Call(
        ProtoSidecar.SidecarClient client,
        Request request,
        string? token)
    {
        Metadata? headers = token is null
            ? null
            : new Metadata { { "authorization", $"Bearer {token}" } };
        return client.CallAsync(request, headers).ResponseAsync;
    }

    public static Task<Response> Call(
        ProtoSidecar.SidecarClient client,
        Request request,
        string? token,
        TimeSpan deadline)
    {
        Metadata? headers = token is null
            ? null
            : new Metadata { { "authorization", $"Bearer {token}" } };
        return client.CallAsync(
            request, headers, DateTime.UtcNow.Add(deadline)).ResponseAsync;
    }

    public static Task<Response> Call(
        ProtoSidecar.SidecarClient client,
        Request request,
        string? token,
        TimeSpan deadline,
        CancellationToken cancellationToken)
    {
        Metadata? headers = token is null
            ? null
            : new Metadata { { "authorization", $"Bearer {token}" } };
        return client.CallAsync(
            request,
            headers,
            DateTime.UtcNow.Add(deadline),
            cancellationToken).ResponseAsync;
    }

    public static Request Hello(ulong requestId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            Hello = new HelloRequest
            {
                MinVersion = 1,
                MaxVersion = 1,
                SupportsCancel = true,
            },
        };
    }

    public static Request AllocEnv(ulong requestId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            AllocEnv = new AllocEnvRequest(),
        };
    }

    public static Request FreeEnv(ulong requestId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            FreeEnv = new FreeEnvRequest(),
        };
    }

    public static Request FreeStmt(ulong requestId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            FreeStmt = new FreeStmtRequest(),
        };
    }

    public static Request AllocConnect(ulong requestId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            AllocConnect = new AllocConnectRequest(),
        };
    }

    public static Request Connect(
        ulong requestId,
        ulong connectionId,
        string connectionString)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            Connect = new ConnectRequest
            {
                ConnectionId = connectionId,
                ConnectionString = connectionString,
            },
        };
    }

    public static Request Disconnect(ulong requestId, ulong connectionId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            Disconnect = new DisconnectRequest { ConnectionId = connectionId },
        };
    }

    public static Request FreeConnect(ulong requestId, ulong connectionId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            FreeConnect = new FreeConnectRequest { ConnectionId = connectionId },
        };
    }

    public static Request Cancel(ulong requestId, ulong target)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            Cancel = new CancelRequest { TargetRequestId = target },
        };
    }

    /// <summary>Poll a predicate up to two seconds so a regression fails.</summary>
    public static async Task WaitFor(Func<bool> predicate, string what)
    {
        DateTime deadline = DateTime.UtcNow.AddSeconds(2);
        while (!predicate() && DateTime.UtcNow < deadline)
        {
            await Task.Delay(10);
        }
        Assert.True(predicate(), what);
    }

    private static bool ValidateServer(
        X509Certificate? certificate,
        X509Certificate2 ca,
        SslPolicyErrors errors)
    {
        if (certificate is not X509Certificate2 leaf)
        {
            return false;
        }
        if ((errors & SslPolicyErrors.RemoteCertificateNameMismatch) != 0)
        {
            return false;
        }
        using var chain = new X509Chain();
        chain.ChainPolicy.TrustMode = X509ChainTrustMode.CustomRootTrust;
        chain.ChainPolicy.CustomTrustStore.Add(ca);
        chain.ChainPolicy.RevocationMode = X509RevocationMode.NoCheck;
        return chain.Build(leaf);
    }

    /// <summary>
    /// Rebuild the peer chain trusting only <paramref name="root"/>, copying
    /// the intermediates the peer presented into the extra store. The build
    /// succeeds only when the server actually sent the intermediate.
    /// </summary>
    private static bool ValidateServerWithPresentedChain(
        X509Certificate? certificate,
        X509Chain? presented,
        X509Certificate2 root,
        SslPolicyErrors errors)
    {
        if (certificate is not X509Certificate2 leaf || presented is null)
        {
            return false;
        }
        if ((errors & SslPolicyErrors.RemoteCertificateNameMismatch) != 0)
        {
            return false;
        }
        using var chain = new X509Chain();
        chain.ChainPolicy.TrustMode = X509ChainTrustMode.CustomRootTrust;
        chain.ChainPolicy.CustomTrustStore.Add(root);
        chain.ChainPolicy.RevocationMode = X509RevocationMode.NoCheck;
        chain.ChainPolicy.VerificationFlags = X509VerificationFlags.NoFlag;
        foreach (X509ChainElement element in presented.ChainElements)
        {
            if (!string.Equals(
                element.Certificate.Thumbprint,
                root.Thumbprint,
                StringComparison.OrdinalIgnoreCase))
            {
                chain.ChainPolicy.ExtraStore.Add(element.Certificate);
            }
        }
        return chain.Build(leaf);
    }
}

/// <summary>A channel plus the handler it uses, disposed together.</summary>
internal sealed class TestConnection : IDisposable
{
    private readonly GrpcChannel channel;
    private readonly SocketsHttpHandler handler;

    public TestConnection(GrpcChannel channel, SocketsHttpHandler handler)
    {
        this.channel = channel;
        this.handler = handler;
        Client = new ProtoSidecar.SidecarClient(channel);
    }

    public ProtoSidecar.SidecarClient Client { get; }

    public void Dispose()
    {
        channel.Dispose();
        handler.Dispose();
    }
}

internal enum TestMode
{
    Echo,
    BlockOperations,
    CloseOnFreeEnv,
}

internal sealed class TestMetrics
{
    public int Creates;
    public int Calls;
    public int Closes;
}

internal sealed class TestGate
{
    private readonly ManualResetEventSlim started = new(false);
    private readonly ManualResetEventSlim open = new(false);

    public void WaitStarted(TimeSpan timeout)
    {
        Assert.True(started.Wait(timeout), "the handler did not start");
    }

    public void Block()
    {
        started.Set();
        Assert.True(open.Wait(TimeSpan.FromSeconds(10)), "the test gate did not open");
    }

    public void Release()
    {
        open.Set();
    }
}

internal sealed class TestSessionFactory : ISessionFactory
{
    private readonly TestMode mode;
    private readonly TestGate? gate;

    public TestSessionFactory(TestMode mode = TestMode.Echo, TestGate? gate = null)
    {
        this.mode = mode;
        this.gate = gate;
    }

    public TestMetrics Metrics { get; } = new();

    public ISessionHandler Create()
    {
        int id = Interlocked.Increment(ref Metrics.Creates);
        return new TestSession(id, Metrics, mode, gate);
    }
}

internal sealed class TestSession : ISessionHandler
{
    private readonly int id;
    private readonly TestMetrics metrics;
    private readonly TestMode mode;
    private readonly TestGate? gate;

    public TestSession(int id, TestMetrics metrics, TestMode mode, TestGate? gate)
    {
        this.id = id;
        this.metrics = metrics;
        this.mode = mode;
        this.gate = gate;
    }

    public SessionReply Call(Request request, ICancelToken token)
    {
        Interlocked.Increment(ref metrics.Calls);
        if (request.BodyCase == Request.BodyOneofCase.Hello)
        {
            return new SessionReply(
                ResponseFactory.Hello(request.RequestId, $"test-session-{id}", false, false),
                false);
        }
        if (request.BodyCase == Request.BodyOneofCase.FreeEnv
            && mode == TestMode.CloseOnFreeEnv)
        {
            return new SessionReply(
                ResponseFactory.Operation(
                    request.RequestId,
                    ResponseFactory.Success()),
                true);
        }
        if (mode == TestMode.BlockOperations)
        {
            gate!.Block();
        }
        return new SessionReply(
            ResponseFactory.Operation(request.RequestId, ResponseFactory.Success()),
            false);
    }

    public void Close()
    {
        Interlocked.Increment(ref metrics.Closes);
    }
}

/// <summary>Minted TLS material: a CA, a server leaf, and a client leaf.</summary>
internal sealed class TestPki : IDisposable
{
    private TestPki(
        RSA caKey,
        X509Certificate2 caCertificate,
        RSA serverKey,
        X509Certificate2 serverCertificate,
        RSA clientKey,
        X509Certificate2 clientCertificate)
    {
        CaKey = caKey;
        CaCertificate = caCertificate;
        ServerKey = serverKey;
        ServerCertificate = serverCertificate;
        ClientKey = clientKey;
        ClientCertificate = clientCertificate;
    }

    public RSA CaKey { get; }

    public X509Certificate2 CaCertificate { get; }

    public RSA ServerKey { get; }

    public X509Certificate2 ServerCertificate { get; }

    public RSA ClientKey { get; }

    public X509Certificate2 ClientCertificate { get; }

    public string CaCertPem => CaCertificate.ExportCertificatePem();

    public string ServerCertPem => ServerCertificate.ExportCertificatePem();

    public string ServerKeyPem => ServerKey.ExportPkcs8PrivateKeyPem();

    public string ClientCertPem => ClientCertificate.ExportCertificatePem();

    public string ClientKeyPem => ClientKey.ExportPkcs8PrivateKeyPem();

    public static TestPki Generate()
    {
        RSA caKey = RSA.Create(2048);
        var caRequest = new CertificateRequest(
            "CN=flex-odbc-test-ca",
            caKey,
            HashAlgorithmName.SHA256,
            RSASignaturePadding.Pkcs1);
        caRequest.CertificateExtensions.Add(
            new X509BasicConstraintsExtension(true, false, 0, true));
        caRequest.CertificateExtensions.Add(
            new X509KeyUsageExtension(
                X509KeyUsageFlags.KeyCertSign | X509KeyUsageFlags.CrlSign,
                true));
        X509Certificate2 ca = caRequest.CreateSelfSigned(
            DateTimeOffset.UtcNow.AddMinutes(-5),
            DateTimeOffset.UtcNow.AddHours(2));

        RSA serverKey = RSA.Create(2048);
        X509Certificate2 server = CreateLeaf(
            "CN=localhost",
            serverKey,
            ca,
            new[] { "localhost" },
            new[] { "127.0.0.1" },
            "1.3.6.1.5.5.7.3.1");

        RSA clientKey = RSA.Create(2048);
        X509Certificate2 client = CreateLeaf(
            "CN=flex-odbc-test-client",
            clientKey,
            ca,
            new[] { "flex-odbc-test-client" },
            Array.Empty<string>(),
            "1.3.6.1.5.5.7.3.2");
        // SChannel cannot present an in-memory key for client
        // authentication, so reimport the leaf through PKCS#12 to give it
        // a usable key container on Windows.
        byte[] clientPfx = client.Export(X509ContentType.Pfx);
        client.Dispose();
        client = X509CertificateLoader.LoadPkcs12(clientPfx, null);

        return new TestPki(caKey, ca, serverKey, server, clientKey, client);
    }

    public void Dispose()
    {
        ClientCertificate.Dispose();
        ServerCertificate.Dispose();
        CaCertificate.Dispose();
        ClientKey.Dispose();
        ServerKey.Dispose();
        CaKey.Dispose();
    }

    private static X509Certificate2 CreateLeaf(
        string subject,
        RSA key,
        X509Certificate2 issuer,
        IReadOnlyList<string> dnsNames,
        IReadOnlyList<string> ipAddresses,
        string extendedKeyUsage)
    {
        var request = new CertificateRequest(
            subject,
            key,
            HashAlgorithmName.SHA256,
            RSASignaturePadding.Pkcs1);
        var san = new SubjectAlternativeNameBuilder();
        foreach (string name in dnsNames)
        {
            san.AddDnsName(name);
        }
        foreach (string address in ipAddresses)
        {
            san.AddIpAddress(IPAddress.Parse(address));
        }
        request.CertificateExtensions.Add(san.Build());
        request.CertificateExtensions.Add(
            new X509BasicConstraintsExtension(false, false, 0, true));
        request.CertificateExtensions.Add(
            new X509KeyUsageExtension(X509KeyUsageFlags.DigitalSignature, true));
        request.CertificateExtensions.Add(
            new X509EnhancedKeyUsageExtension(
                new OidCollection { new Oid(extendedKeyUsage) },
                false));
        byte[] serial = new byte[16];
        RandomNumberGenerator.Fill(serial);
        X509Certificate2 certificate = request.Create(
            issuer,
            DateTimeOffset.UtcNow.AddMinutes(-5),
            DateTimeOffset.UtcNow.AddHours(1),
            serial);
        return certificate.CopyWithPrivateKey(key);
    }
}

/// <summary>
/// Minted TLS material for a two-level chain: a root CA, an intermediate CA
/// signed by the root, and a server leaf signed by the intermediate.
/// </summary>
internal sealed class TestChainPki : IDisposable
{
    private TestChainPki(
        RSA rootKey,
        X509Certificate2 root,
        RSA intermediateKey,
        X509Certificate2 intermediate,
        RSA serverKey,
        X509Certificate2 server)
    {
        RootKey = rootKey;
        RootCertificate = root;
        IntermediateKey = intermediateKey;
        IntermediateCertificate = intermediate;
        ServerKey = serverKey;
        ServerCertificate = server;
    }

    public RSA RootKey { get; }

    public X509Certificate2 RootCertificate { get; }

    public RSA IntermediateKey { get; }

    public X509Certificate2 IntermediateCertificate { get; }

    public RSA ServerKey { get; }

    public X509Certificate2 ServerCertificate { get; }

    public string RootCertPem => RootCertificate.ExportCertificatePem();

    /// <summary>The server leaf followed by its intermediate, leaf first.</summary>
    public string ServerChainPem =>
        ServerCertificate.ExportCertificatePem()
        + Environment.NewLine
        + IntermediateCertificate.ExportCertificatePem();

    public string LeafOnlyCertPem => ServerCertificate.ExportCertificatePem();

    public string ServerKeyPem => ServerKey.ExportPkcs8PrivateKeyPem();

    public static TestChainPki Generate()
    {
        DateTimeOffset notBefore = DateTimeOffset.UtcNow.AddMinutes(-5);
        DateTimeOffset caNotAfter = DateTimeOffset.UtcNow.AddHours(2);
        DateTimeOffset leafNotAfter = DateTimeOffset.UtcNow.AddHours(1);

        RSA rootKey = RSA.Create(2048);
        var rootRequest = new CertificateRequest(
            "CN=flex-odbc-test-root",
            rootKey,
            HashAlgorithmName.SHA256,
            RSASignaturePadding.Pkcs1);
        rootRequest.CertificateExtensions.Add(
            new X509BasicConstraintsExtension(true, false, 0, true));
        rootRequest.CertificateExtensions.Add(
            new X509KeyUsageExtension(
                X509KeyUsageFlags.KeyCertSign | X509KeyUsageFlags.CrlSign,
                true));
        rootRequest.CertificateExtensions.Add(
            new X509SubjectKeyIdentifierExtension(rootRequest.PublicKey, false));
        X509Certificate2 root = rootRequest.CreateSelfSigned(notBefore, caNotAfter);

        RSA intermediateKey = RSA.Create(2048);
        var intermediateRequest = new CertificateRequest(
            "CN=flex-odbc-test-intermediate",
            intermediateKey,
            HashAlgorithmName.SHA256,
            RSASignaturePadding.Pkcs1);
        intermediateRequest.CertificateExtensions.Add(
            new X509BasicConstraintsExtension(true, false, 0, true));
        intermediateRequest.CertificateExtensions.Add(
            new X509KeyUsageExtension(
                X509KeyUsageFlags.KeyCertSign | X509KeyUsageFlags.CrlSign,
                true));
        intermediateRequest.CertificateExtensions.Add(
            new X509SubjectKeyIdentifierExtension(
                intermediateRequest.PublicKey, false));
        intermediateRequest.CertificateExtensions.Add(
            X509AuthorityKeyIdentifierExtension.CreateFromCertificate(
                root, true, false));
        byte[] intermediateSerial = new byte[16];
        RandomNumberGenerator.Fill(intermediateSerial);
        X509Certificate2 intermediate = intermediateRequest.Create(
            root, notBefore, caNotAfter, intermediateSerial);

        RSA serverKey = RSA.Create(2048);
        var serverRequest = new CertificateRequest(
            "CN=localhost",
            serverKey,
            HashAlgorithmName.SHA256,
            RSASignaturePadding.Pkcs1);
        var san = new SubjectAlternativeNameBuilder();
        san.AddDnsName("localhost");
        san.AddIpAddress(IPAddress.Loopback);
        serverRequest.CertificateExtensions.Add(san.Build());
        serverRequest.CertificateExtensions.Add(
            new X509BasicConstraintsExtension(false, false, 0, true));
        serverRequest.CertificateExtensions.Add(
            new X509KeyUsageExtension(X509KeyUsageFlags.DigitalSignature, true));
        serverRequest.CertificateExtensions.Add(
            new X509EnhancedKeyUsageExtension(
                new OidCollection { new Oid("1.3.6.1.5.5.7.3.1") },
                false));
        serverRequest.CertificateExtensions.Add(
            X509AuthorityKeyIdentifierExtension.CreateFromCertificate(
                intermediate, true, false));
        byte[] serverSerial = new byte[16];
        RandomNumberGenerator.Fill(serverSerial);
        X509SignatureGenerator generator = X509SignatureGenerator.CreateForRSA(
            intermediateKey, RSASignaturePadding.Pkcs1);
        X509Certificate2 server = serverRequest.Create(
            intermediate.SubjectName,
            generator,
            notBefore,
            leafNotAfter,
            serverSerial);

        return new TestChainPki(
            rootKey, root, intermediateKey, intermediate, serverKey, server);
    }

    public void Dispose()
    {
        ServerCertificate.Dispose();
        IntermediateCertificate.Dispose();
        RootCertificate.Dispose();
        ServerKey.Dispose();
        IntermediateKey.Dispose();
        RootKey.Dispose();
    }
}
