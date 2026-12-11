using System;
using System.Net;
using System.Text;
using System.Threading.Tasks;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Server;
using Grpc.Core;
using Grpc.Net.Client;
using Xunit;
using ProtoSidecar = FlexConnect.Odbc.Proto.Sidecar;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public sealed class GrpcServerTests
{
    [Fact]
    public async Task HandshakeAllocEnvAndFreeEnvOverTls()
    {
        using TestPki pki = TestPki.Generate();
        var factory = new RouterSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            factory);
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);
        var client = connection.Client;

        Response hello = await GrpcTestSupport.Call(
            client, GrpcTestSupport.Hello(1), GrpcTestSupport.Token);
        Assert.Equal("csharp-sidecar", hello.Hello.Implementation);
        Assert.True(hello.Hello.SupportsCancel);

        Response alloc = await GrpcTestSupport.Call(
            client, GrpcTestSupport.AllocEnv(2), GrpcTestSupport.Token);
        Assert.True(alloc.Operation.Success);

        Response free = await GrpcTestSupport.Call(
            client, GrpcTestSupport.FreeEnv(3), GrpcTestSupport.Token);
        Assert.True(free.Operation.Success);
        Assert.Equal(1, factory.Closes);

        RpcException error = await Assert.ThrowsAsync<RpcException>(
            () => GrpcTestSupport.Call(
                client, GrpcTestSupport.AllocEnv(4), GrpcTestSupport.Token));
        Assert.Equal(StatusCode.FailedPrecondition, error.StatusCode);
        Assert.Equal(1, factory.Closes);
    }

    [Fact]
    public async Task MutualTlsRequiresATrustedClientCertificate()
    {
        using TestPki pki = TestPki.Generate();
        using TestPki untrusted = TestPki.Generate();
        var factory = new TestSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, token: null, mutualTls: true),
            factory);
        TimeSpan deadline = TimeSpan.FromSeconds(2);

        using (TestConnection withoutCertificate =
            GrpcTestSupport.Connect(bound, pki))
        {
            await Assert.ThrowsAsync<RpcException>(
                () => GrpcTestSupport.Call(
                    withoutCertificate.Client,
                    GrpcTestSupport.Hello(1),
                    null,
                    deadline));
        }
        Assert.Equal(0, factory.Metrics.Creates);
        Assert.Equal(0, factory.Metrics.Closes);

        TestConnection trusted = GrpcTestSupport.Connect(
            bound, pki, clientCertificate: pki.ClientCertificate);
        try
        {
            Response hello = await GrpcTestSupport.Call(
                trusted.Client, GrpcTestSupport.Hello(2), null, deadline);
            Assert.True(hello.Hello.SupportsCancel);
            Assert.True((await GrpcTestSupport.Call(
                trusted.Client, GrpcTestSupport.AllocEnv(3), null, deadline))
                .Operation.Success);
            Assert.True((await GrpcTestSupport.Call(
                trusted.Client, GrpcTestSupport.FreeEnv(4), null, deadline))
                .Operation.Success);
            Assert.Equal(1, factory.Metrics.Creates);
        }
        finally
        {
            trusted.Dispose();
        }
        await GrpcTestSupport.WaitFor(
            () => factory.Metrics.Closes == 1,
            "the trusted session closes");

        using (TestConnection untrustedConnection = GrpcTestSupport.Connect(
            bound, pki, clientCertificate: untrusted.ClientCertificate))
        {
            await Assert.ThrowsAsync<RpcException>(
                () => GrpcTestSupport.Call(
                    untrustedConnection.Client,
                    GrpcTestSupport.Hello(5),
                    null,
                    deadline));
        }
        Assert.Equal(1, factory.Metrics.Creates);
        Assert.Equal(1, factory.Metrics.Closes);
    }

    [Fact]
    public async Task SessionIsCreatedPerChannel()
    {
        using TestPki pki = TestPki.Generate();
        var factory = new TestSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            factory);
        TestConnection firstConnection = GrpcTestSupport.Connect(bound, pki);
        TestConnection secondConnection = GrpcTestSupport.Connect(bound, pki);
        try
        {
            var first = firstConnection.Client;
            var second = secondConnection.Client;

            Response firstHello = await GrpcTestSupport.Call(
                first, GrpcTestSupport.Hello(1), GrpcTestSupport.Token);
            Response secondHello = await GrpcTestSupport.Call(
                second, GrpcTestSupport.Hello(2), GrpcTestSupport.Token);

            Assert.Equal(1UL, firstHello.RequestId);
            Assert.Equal(2UL, secondHello.RequestId);
            Assert.True(firstHello.Hello.SupportsCancel);
            Assert.True(secondHello.Hello.SupportsCancel);
            Assert.NotEqual(
                firstHello.Hello.Implementation,
                secondHello.Hello.Implementation);

            await GrpcTestSupport.WaitFor(
                () => bound.LiveConnections == 2,
                "both channels are live");
            Assert.Equal(2, factory.Metrics.Creates);
        }
        finally
        {
            firstConnection.Dispose();
            secondConnection.Dispose();
        }

        await GrpcTestSupport.WaitFor(
            () => bound.LiveConnections == 0,
            "closing both channels returns the count to zero");
        Assert.Equal(2, factory.Metrics.Closes);
    }

    [Fact]
    public async Task MissingOrWrongTokenIsUnauthenticated()
    {
        using TestPki pki = TestPki.Generate();
        var factory = new TestSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            factory);
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);
        var client = connection.Client;

        RpcException missing = await Assert.ThrowsAsync<RpcException>(
            () => GrpcTestSupport.Call(
                client, GrpcTestSupport.Hello(1), null));
        Assert.Equal(StatusCode.Unauthenticated, missing.StatusCode);

        RpcException wrong = await Assert.ThrowsAsync<RpcException>(
            () => GrpcTestSupport.Call(
                client, GrpcTestSupport.Hello(2), "wrong-token"));
        Assert.Equal(StatusCode.Unauthenticated, wrong.StatusCode);
        Assert.Equal(0, factory.Metrics.Calls);

        await GrpcTestSupport.Call(
            client, GrpcTestSupport.Hello(3), GrpcTestSupport.Token);
        Assert.Equal(1, factory.Metrics.Calls);
    }

    [Fact]
    public void NoCredentialOrBadPemIsRejectedAndTokenIsRedacted()
    {
        using TestPki pki = TestPki.Generate();
        using GrpcServerConfig anonymous = GrpcTestSupport.Config(pki, null);
        Assert.Throws<GrpcConfigException>(() => anonymous.Validate());

        using var bad = new GrpcServerConfig
        {
            Bind = new IPEndPoint(IPAddress.Loopback, 0),
            Tls = new TlsIdentity(
                Encoding.UTF8.GetBytes("not a certificate"),
                Encoding.UTF8.GetBytes(pki.ServerKeyPem),
                null),
            Token = AuthToken.FromFirstLine(
                Encoding.UTF8.GetBytes("super-secret-token")),
            IdleTimeout = TimeSpan.Zero,
        };
        GrpcConfigException error = Assert.Throws<GrpcConfigException>(
            () => bad.Validate());
        Assert.DoesNotContain("super-secret-token", error.Message);
        Assert.DoesNotContain("super-secret-token", bad.ToString());

        Assert.Throws<GrpcConfigException>(
            () => AuthToken.FromFirstLine(Array.Empty<byte>()));
        Assert.Throws<GrpcConfigException>(
            () => AuthToken.FromFirstLine(Encoding.UTF8.GetBytes("   \r\n")));

        using AuthToken token = AuthToken.FromFirstLine(
            Encoding.UTF8.GetBytes("  a-token \r\nsecond line"));
        Assert.True(token.Authorizes("Bearer a-token"));
        Assert.Equal("AuthToken(***)", token.ToString());
    }

    [Fact]
    public async Task CancelWinsAndReportsHy008()
    {
        using TestPki pki = TestPki.Generate();
        var gate = new TestGate();
        var factory = new TestSessionFactory(TestMode.BlockOperations, gate);
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            factory);
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);
        var client = connection.Client;

        Response hello = await GrpcTestSupport.Call(
            client, GrpcTestSupport.Hello(1), GrpcTestSupport.Token);
        Assert.True(hello.Hello.SupportsCancel);

        Task<Response> original = GrpcTestSupport.Call(
            client, GrpcTestSupport.AllocEnv(2), GrpcTestSupport.Token);
        gate.WaitStarted(TimeSpan.FromSeconds(2));

        Response cancelled = await GrpcTestSupport.Call(
            client, GrpcTestSupport.Cancel(3, 2), GrpcTestSupport.Token);
        Assert.True(cancelled.Cancel.Accepted);
        Assert.True(cancelled.Cancel.Success);

        Response originalResponse = await original;
        Assert.False(originalResponse.Operation.Success);
        Assert.Equal("HY008", originalResponse.Operation.SqlState);

        gate.Release();
        Response later = await GrpcTestSupport.Call(
            client, GrpcTestSupport.AllocEnv(4), GrpcTestSupport.Token);
        Assert.True(later.Operation.Success);
    }

    [Fact]
    public void GrpcFlagsRequireTlsAndCredential()
    {
        Assert.Throws<GrpcUsageException>(
            () => GrpcOptions.Parse(Array.Empty<string>()));
        Assert.Throws<GrpcUsageException>(
            () => GrpcOptions.Parse(new[]
            {
                "--tls-cert", "cert.pem", "--tls-key", "key.pem",
            }));
        Assert.Throws<GrpcUsageException>(
            () => GrpcOptions.Parse(new[]
            {
                "--tls-cert", "cert.pem", "--tls-key", "key.pem",
                "--unknown", "value",
            }));
        Assert.Throws<GrpcUsageException>(
            () => GrpcOptions.Parse(new[] { "--tls-cert" }));
        Assert.Throws<GrpcUsageException>(
            () => GrpcOptions.Parse(new[]
            {
                "--grpc", "--tls-cert", "cert.pem", "--tls-key", "key.pem",
                "--token-file", "token",
            }));

        GrpcOptions parsed = GrpcOptions.Parse(new[]
        {
            "--tls-cert", "cert.pem",
            "--tls-key", "key.pem",
            "--bind", "127.0.0.1:0",
            "--client-ca", "ca.pem",
            "--token-file", "token",
            "--idle-timeout-ms", "1234",
        });
        Assert.Equal(0, parsed.Bind.Port);
        Assert.Equal(IPAddress.Loopback, parsed.Bind.Address);
        Assert.Equal("cert.pem", parsed.TlsCertPath);
        Assert.Equal("key.pem", parsed.TlsKeyPath);
        Assert.Equal("ca.pem", parsed.ClientCaPath);
        Assert.Equal("token", parsed.TokenFilePath);
        Assert.Equal(1234, parsed.IdleTimeoutMs);
        Assert.False(parsed.UseOdbc);

        GrpcOptions defaults = GrpcOptions.Parse(new[]
        {
            "--tls-cert", "cert.pem", "--tls-key", "key.pem",
            "--token-file", "token",
        });
        Assert.Equal(8443, defaults.Bind.Port);
        Assert.Equal(300000, defaults.IdleTimeoutMs);
    }

    [Fact]
    public async Task OversizeRequestIsRejectedBeforeDispatch()
    {
        // Pin the literal so lowering the constant cannot make this pass.
        Assert.Equal(64 * 1024 * 1024, GrpcLimits.MaxMessageSize);
        using TestPki pki = TestPki.Generate();
        var factory = new TestSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            factory);
        using TestConnection connection = GrpcTestSupport.Connect(
            bound, pki, maxSendMessageSize: GrpcLimits.MaxMessageSize + 1024);
        var client = connection.Client;

        var oversize = new Request
        {
            ProtocolVersion = 1,
            RequestId = 1,
            Connect = new ConnectRequest
            {
                ConnectionId = 0,
                ConnectionString = new string('x', GrpcLimits.MaxMessageSize + 1),
            },
        };

        RpcException error = await Assert.ThrowsAsync<RpcException>(
            () => GrpcTestSupport.Call(
                client,
                oversize,
                GrpcTestSupport.Token,
                TimeSpan.FromSeconds(10)));
        Assert.True(
            error.StatusCode == StatusCode.ResourceExhausted
                || error.StatusCode == StatusCode.OutOfRange,
            $"unexpected status: {error.StatusCode}");
        Assert.Equal(0, factory.Metrics.Calls);
    }

    [Fact]
    public async Task PlaintextClientCannotReachTheListener()
    {
        using TestPki pki = TestPki.Generate();
        var factory = new TestSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            factory);

        using GrpcChannel plaintext = GrpcChannel.ForAddress(
            $"http://{bound.LocalAddress}");
        var client = new ProtoSidecar.SidecarClient(plaintext);

        await Assert.ThrowsAsync<RpcException>(
            () => GrpcTestSupport.Call(
                client,
                GrpcTestSupport.Hello(1),
                GrpcTestSupport.Token,
                TimeSpan.FromSeconds(2)));
        Assert.Equal(0, factory.Metrics.Calls);

        // Positive control: the same bound serves TLS, so the failure above is
        // the plaintext channel, not a broken address.
        using TestConnection tls = GrpcTestSupport.Connect(bound, pki);
        await GrpcTestSupport.Call(
            tls.Client, GrpcTestSupport.Hello(2), GrpcTestSupport.Token);
        Assert.Equal(1, factory.Metrics.Calls);
    }

    [Fact]
    public async Task IdleChannelIsClosedAndCleanedUpOnce()
    {
        using TestPki pki = TestPki.Generate();
        var factory = new TestSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(
                pki,
                GrpcTestSupport.Token,
                idle: TimeSpan.FromMilliseconds(200)),
            factory);
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);
        var client = connection.Client;

        await GrpcTestSupport.Call(
            client, GrpcTestSupport.Hello(1), GrpcTestSupport.Token);
        await GrpcTestSupport.WaitFor(
            () => bound.LiveConnections == 1,
            "the channel is live");
        await GrpcTestSupport.WaitFor(
            () => bound.LiveConnections == 0,
            "the idle channel is closed");
        Assert.Equal(1, factory.Metrics.Creates);
        Assert.Equal(1, factory.Metrics.Closes);
    }
}

/// <summary>The sample router over fixture data, counting session cleanup.</summary>
internal sealed class RouterSessionFactory : ISessionFactory
{
    public int Closes { get; private set; }

    public ISessionHandler Create()
    {
        return new CountingSession(new RouterSession(FixtureData.Backend()), this);
    }

    private sealed class CountingSession : ISessionHandler
    {
        private readonly ISessionHandler inner;
        private readonly RouterSessionFactory factory;

        public CountingSession(ISessionHandler inner, RouterSessionFactory factory)
        {
            this.inner = inner;
            this.factory = factory;
        }

        public SessionReply Call(Request request)
        {
            return inner.Call(request);
        }

        public void Close()
        {
            factory.Closes++;
            inner.Close();
        }
    }
}
