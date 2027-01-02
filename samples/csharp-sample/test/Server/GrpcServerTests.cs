using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Model;
using FlexOdbc.Sidecar.CSharp.Server;
using ServerAuthMethod = FlexOdbc.Sidecar.CSharp.Server.AuthMethod;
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
    public async Task ServerPresentsIntermediateFromChainPem()
    {
        using TestChainPki pki = TestChainPki.Generate();
        var factory = new RouterSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            factory);
        using TestConnection connection =
            GrpcTestSupport.ConnectTrustingOnlyRoot(
                bound, pki.RootCertificate);
        TimeSpan deadline = TimeSpan.FromSeconds(5);

        Response hello = await GrpcTestSupport.Call(
            connection.Client,
            GrpcTestSupport.Hello(1),
            GrpcTestSupport.Token,
            deadline);
        Assert.Equal("csharp-sidecar", hello.Hello.Implementation);
        Assert.True(hello.Hello.SupportsCancel);

        Response alloc = await GrpcTestSupport.Call(
            connection.Client,
            GrpcTestSupport.AllocEnv(2),
            GrpcTestSupport.Token,
            deadline);
        Assert.True(alloc.Operation.Success);
    }

    [Fact]
    public async Task LeafOnlyServerFailsForRootOnlyClient()
    {
        using TestChainPki pki = TestChainPki.Generate();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(
                pki, GrpcTestSupport.Token, pki.LeafOnlyCertPem),
            new TestSessionFactory());
        using TestConnection connection =
            GrpcTestSupport.ConnectTrustingOnlyRoot(
                bound, pki.RootCertificate);

        await Assert.ThrowsAsync<RpcException>(
            () => GrpcTestSupport.Call(
                connection.Client,
                GrpcTestSupport.Hello(1),
                GrpcTestSupport.Token,
                TimeSpan.FromSeconds(5)));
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
    public async Task CancelForTargetNotInFlightReportsAcceptedSuccess()
    {
        using TestPki pki = TestPki.Generate();
        var factory = new TestSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            factory);
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);
        var client = connection.Client;

        Response hello = await GrpcTestSupport.Call(
            client, GrpcTestSupport.Hello(1), GrpcTestSupport.Token);
        Assert.True(hello.Hello.SupportsCancel);

        Response neverSeen = await GrpcTestSupport.Call(
            client, GrpcTestSupport.Cancel(2, 99), GrpcTestSupport.Token);
        Assert.True(neverSeen.Cancel.Accepted);
        Assert.True(neverSeen.Cancel.Success);
        Assert.Equal(string.Empty, neverSeen.Cancel.SqlState);
        Assert.Equal(string.Empty, neverSeen.Cancel.ErrorMessage);

        Response finished = await GrpcTestSupport.Call(
            client, GrpcTestSupport.Cancel(3, 1), GrpcTestSupport.Token);
        Assert.True(finished.Cancel.Accepted);
        Assert.True(finished.Cancel.Success);
        Assert.Equal(string.Empty, finished.Cancel.SqlState);
        Assert.Equal(string.Empty, finished.Cancel.ErrorMessage);

        Response later = await GrpcTestSupport.Call(
            client, GrpcTestSupport.AllocEnv(4), GrpcTestSupport.Token);
        Assert.True(later.Operation.Success);
    }

    [Fact]
    public async Task SecondDataRequestWhileOneIsInFlightIsHy010()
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

        Task<Response> first = GrpcTestSupport.Call(
            client, GrpcTestSupport.AllocEnv(2), GrpcTestSupport.Token);
        gate.WaitStarted(TimeSpan.FromSeconds(2));
        try
        {
            Task<Response> second = GrpcTestSupport.Call(
                client,
                GrpcTestSupport.AllocEnv(3),
                GrpcTestSupport.Token,
                TimeSpan.FromSeconds(5));
            Task completed = await Task.WhenAny(
                second, Task.Delay(TimeSpan.FromSeconds(2)));
            int callsWhileGated = factory.Metrics.Calls;

            gate.Release();
            Response firstResponse = await first;
            Response secondResponse = await second;
            Assert.True(
                firstResponse.Operation.Success,
                "the first call completes normally after the gate releases");
            Assert.True(
                ReferenceEquals(second, completed),
                "the second data request must answer promptly instead of queueing behind the first");
            Assert.False(
                secondResponse.Operation.Success,
                "a second in-flight data request is rejected");
            Assert.Equal("HY010", secondResponse.Operation.SqlState);
            Assert.Equal(2, callsWhileGated);
            Assert.Equal(2, factory.Metrics.Calls);

            Response third = await LaterDataRequest(client, 4);
            Assert.True(third.Operation.Success);
            Assert.Equal(3, factory.Metrics.Calls);
        }
        finally
        {
            gate.Release();
        }
    }

    [Fact]
    public async Task CancelKeepsTheDataSlotBusyUntilTheHandlerReturns()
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
            client,
            GrpcTestSupport.AllocEnv(2),
            GrpcTestSupport.Token,
            TimeSpan.FromSeconds(5));
        gate.WaitStarted(TimeSpan.FromSeconds(2));
        try
        {
            Response cancelled = await GrpcTestSupport.Call(
                client, GrpcTestSupport.Cancel(3, 2), GrpcTestSupport.Token);
            Assert.True(cancelled.Cancel.Accepted);
            Assert.True(cancelled.Cancel.Success);
            Response originalResponse = await original;
            Assert.False(originalResponse.Operation.Success);
            Assert.Equal("HY008", originalResponse.Operation.SqlState);

            Task<Response> second = GrpcTestSupport.Call(
                client,
                GrpcTestSupport.AllocEnv(4),
                GrpcTestSupport.Token,
                TimeSpan.FromSeconds(5));
            Task completed = await Task.WhenAny(
                second, Task.Delay(TimeSpan.FromSeconds(2)));
            int callsWhileGated = factory.Metrics.Calls;

            Response secondCancel = await GrpcTestSupport.Call(
                client, GrpcTestSupport.Cancel(5, 2), GrpcTestSupport.Token);
            Assert.True(secondCancel.Cancel.Accepted);
            Assert.True(secondCancel.Cancel.Success);

            gate.Release();
            Response secondResponse = await second;
            Assert.True(
                ReferenceEquals(second, completed),
                "a second data request must answer HY010 while the cancelled handler still runs");
            Assert.False(secondResponse.Operation.Success);
            Assert.Equal("HY010", secondResponse.Operation.SqlState);
            Assert.Equal(2, callsWhileGated);
            Assert.Equal(2, factory.Metrics.Calls);

            Response later = await LaterDataRequest(client, 6);
            Assert.True(later.Operation.Success);
            Assert.Equal(3, factory.Metrics.Calls);
        }
        finally
        {
            gate.Release();
        }
    }

    [Fact]
    public async Task CancelOfInFlightBrowseConnectReportsHy008BrowseConnectReply()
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
            client,
            RequestBrowseConnect(2, 5),
            GrpcTestSupport.Token,
            TimeSpan.FromSeconds(5));
        gate.WaitStarted(TimeSpan.FromSeconds(2));
        try
        {
            Response cancelled = await GrpcTestSupport.Call(
                client, GrpcTestSupport.Cancel(3, 2), GrpcTestSupport.Token);
            Assert.True(cancelled.Cancel.Accepted);
            Assert.True(cancelled.Cancel.Success);

            Response originalResponse = await original;
            gate.Release();
            Assert.Equal(
                Response.BodyOneofCase.BrowseConnect,
                originalResponse.BodyCase);
            BrowseConnectResponse browse = originalResponse.BrowseConnect;
            Assert.False(browse.Success);
            Assert.Equal("HY008", browse.SqlState);
            Assert.False(browse.Complete);
            Assert.Equal(string.Empty, browse.OutConnectionString);
            Assert.Empty(browse.Diagnostics);
        }
        finally
        {
            gate.Release();
        }
    }

    [Fact]
    public async Task SecondDataRequestWhileBrowseConnectIsInFlightIsHy010BrowseConnectReply()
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

        Task<Response> first = GrpcTestSupport.Call(
            client,
            GrpcTestSupport.AllocEnv(2),
            GrpcTestSupport.Token,
            TimeSpan.FromSeconds(5));
        gate.WaitStarted(TimeSpan.FromSeconds(2));
        try
        {
            Task<Response> second = GrpcTestSupport.Call(
                client,
                RequestBrowseConnect(3, 5),
                GrpcTestSupport.Token,
                TimeSpan.FromSeconds(5));
            Task completed = await Task.WhenAny(
                second, Task.Delay(TimeSpan.FromSeconds(2)));
            int callsWhileGated = factory.Metrics.Calls;

            gate.Release();
            Response firstResponse = await first;
            Response secondResponse = await second;
            Assert.True(
                firstResponse.Operation.Success,
                "the first call completes normally after the gate releases");
            Assert.True(
                ReferenceEquals(second, completed),
                "the second data request must answer promptly instead of queueing behind the first");
            Assert.Equal(
                Response.BodyOneofCase.BrowseConnect,
                secondResponse.BodyCase);
            BrowseConnectResponse browse = secondResponse.BrowseConnect;
            Assert.False(
                browse.Success,
                "a second in-flight data request is rejected");
            Assert.Equal("HY010", browse.SqlState);
            Assert.False(browse.Complete);
            Assert.Equal(string.Empty, browse.OutConnectionString);
            Assert.Empty(browse.Diagnostics);
            Assert.Equal(2, callsWhileGated);
        }
        finally
        {
            gate.Release();
        }
    }

    [Fact]
    public async Task CancelOfInFlightAuthConfigReportsHy008AuthConfigReply()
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
            client,
            RequestAuthConfig(2, 5),
            GrpcTestSupport.Token,
            TimeSpan.FromSeconds(5));
        gate.WaitStarted(TimeSpan.FromSeconds(2));
        try
        {
            Response cancelled = await GrpcTestSupport.Call(
                client, GrpcTestSupport.Cancel(3, 2), GrpcTestSupport.Token);
            Assert.True(cancelled.Cancel.Accepted);
            Assert.True(cancelled.Cancel.Success);

            Response originalResponse = await original;
            gate.Release();
            Assert.Equal(
                Response.BodyOneofCase.AuthConfig,
                originalResponse.BodyCase);
            AuthConfigResponse auth = originalResponse.AuthConfig;
            Assert.False(auth.Success);
            Assert.Equal("HY008", auth.SqlState);
            Assert.Empty(auth.Methods);
            Assert.Empty(auth.Diagnostics);
        }
        finally
        {
            gate.Release();
        }
    }

    [Fact]
    public async Task SecondDataRequestWhileAuthConfigIsInFlightIsHy010AuthConfigReply()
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

        Task<Response> first = GrpcTestSupport.Call(
            client,
            GrpcTestSupport.AllocEnv(2),
            GrpcTestSupport.Token,
            TimeSpan.FromSeconds(5));
        gate.WaitStarted(TimeSpan.FromSeconds(2));
        try
        {
            Task<Response> second = GrpcTestSupport.Call(
                client,
                RequestAuthConfig(3, 5),
                GrpcTestSupport.Token,
                TimeSpan.FromSeconds(5));
            Task completed = await Task.WhenAny(
                second, Task.Delay(TimeSpan.FromSeconds(2)));
            int callsWhileGated = factory.Metrics.Calls;

            gate.Release();
            Response firstResponse = await first;
            Response secondResponse = await second;
            Assert.True(
                firstResponse.Operation.Success,
                "the first call completes normally after the gate releases");
            Assert.True(
                ReferenceEquals(second, completed),
                "the second data request must answer promptly instead of queueing behind the first");
            Assert.Equal(
                Response.BodyOneofCase.AuthConfig,
                secondResponse.BodyCase);
            AuthConfigResponse auth = secondResponse.AuthConfig;
            Assert.False(
                auth.Success,
                "a second in-flight data request is rejected");
            Assert.Equal("HY010", auth.SqlState);
            Assert.Empty(auth.Methods);
            Assert.Empty(auth.Diagnostics);
            Assert.Equal(2, callsWhileGated);
        }
        finally
        {
            gate.Release();
        }
    }

    [Fact]
    public async Task ClientRpcCancellationKeepsTheDataSlotBusyUntilTheHandlerReturns()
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

        using CancellationTokenSource rpcCancel = new();
        Task<Response> abandoned = GrpcTestSupport.Call(
            client,
            GrpcTestSupport.AllocEnv(2),
            GrpcTestSupport.Token,
            TimeSpan.FromSeconds(30),
            rpcCancel.Token);
        gate.WaitStarted(TimeSpan.FromSeconds(2));
        try
        {
            rpcCancel.Cancel();
            Exception? failure = await Record.ExceptionAsync(() => abandoned);
            Assert.NotNull(failure);
            Assert.True(
                failure is OperationCanceledException
                    || (failure is RpcException rpc
                        && rpc.StatusCode == StatusCode.Cancelled),
                $"unexpected client cancellation failure: {failure}");

            Task<Response> second = GrpcTestSupport.Call(
                client,
                GrpcTestSupport.AllocEnv(3),
                GrpcTestSupport.Token,
                TimeSpan.FromSeconds(5));
            Task completed = await Task.WhenAny(
                second, Task.Delay(TimeSpan.FromSeconds(2)));
            int callsWhileGated = factory.Metrics.Calls;

            gate.Release();
            Response secondResponse = await second;
            Assert.True(
                ReferenceEquals(second, completed),
                "a second data request must answer HY010 while the dropped handler still runs");
            Assert.False(secondResponse.Operation.Success);
            Assert.Equal("HY010", secondResponse.Operation.SqlState);
            Assert.Equal(2, callsWhileGated);
            Assert.Equal(2, factory.Metrics.Calls);

            Response later = await LaterDataRequest(client, 4);
            Assert.True(later.Operation.Success);
            Assert.Equal(3, factory.Metrics.Calls);
        }
        finally
        {
            gate.Release();
        }
    }

    [Fact]
    public async Task ExemptEntriesAreAdmittedWhileADataCallIsInFlight()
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

        Task<Response> first = GrpcTestSupport.Call(
            client,
            GrpcTestSupport.AllocEnv(2),
            GrpcTestSupport.Token,
            TimeSpan.FromSeconds(10));
        gate.WaitStarted(TimeSpan.FromSeconds(2));
        try
        {
            Task<Response> second = GrpcTestSupport.Call(
                client,
                GrpcTestSupport.AllocEnv(3),
                GrpcTestSupport.Token,
                TimeSpan.FromSeconds(5));
            Task secondCompleted = await Task.WhenAny(
                second, Task.Delay(TimeSpan.FromSeconds(2)));

            Request[] exemptRequests =
            {
                GrpcTestSupport.Hello(4),
                GrpcTestSupport.FreeStmt(5),
                GrpcTestSupport.Disconnect(6, 1),
                GrpcTestSupport.FreeConnect(7, 1),
                GrpcTestSupport.FreeEnv(8),
            };
            Task<Response>[] exempt = exemptRequests
                .Select(request => GrpcTestSupport.Call(
                    client,
                    request,
                    GrpcTestSupport.Token,
                    TimeSpan.FromSeconds(10)))
                .ToArray();
            Task<Response[]> all = Task.WhenAll(exempt);
            Task completed = await Task.WhenAny(
                all, Task.Delay(TimeSpan.FromMilliseconds(500)));
            int callsWhileGated = factory.Metrics.Calls;

            gate.Release();
            Response firstResponse = await first;
            Response secondResponse = await second;
            Response[] exemptResponses = await all;
            Assert.True(firstResponse.Operation.Success);
            Assert.True(
                ReferenceEquals(second, secondCompleted),
                "alloc_env is a data request and must be rejected promptly");
            Assert.False(secondResponse.Operation.Success);
            Assert.Equal("HY010", secondResponse.Operation.SqlState);
            Assert.False(
                ReferenceEquals(all, completed),
                "exempt entries serialize on the handler mutex behind the data call");
            Assert.NotNull(exemptResponses[0].Hello);
            for (int index = 1; index < exemptResponses.Length; index++)
            {
                Assert.True(exemptResponses[index].Operation.Success);
            }
            Assert.Equal(2, callsWhileGated);
            Assert.Equal(7, factory.Metrics.Calls);
        }
        finally
        {
            gate.Release();
        }
    }

    [Fact]
    public async Task DuplicateInFlightRequestIdIsStillFailedPrecondition()
    {
        using TestPki pki = TestPki.Generate();
        var gate = new TestGate();
        var factory = new TestSessionFactory(TestMode.BlockOperations, gate);
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            factory);
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);
        var client = connection.Client;

        await GrpcTestSupport.Call(
            client, GrpcTestSupport.Hello(1), GrpcTestSupport.Token);
        Task<Response> first = GrpcTestSupport.Call(
            client,
            GrpcTestSupport.AllocEnv(2),
            GrpcTestSupport.Token,
            TimeSpan.FromSeconds(10));
        gate.WaitStarted(TimeSpan.FromSeconds(2));
        try
        {
            RpcException error = await Assert.ThrowsAsync<RpcException>(
                () => GrpcTestSupport.Call(
                    client,
                    GrpcTestSupport.AllocEnv(2),
                    GrpcTestSupport.Token,
                    TimeSpan.FromSeconds(2)));
            Assert.Equal(StatusCode.FailedPrecondition, error.StatusCode);
            Assert.Equal(2, factory.Metrics.Calls);
        }
        finally
        {
            gate.Release();
        }
        Assert.True((await first).Operation.Success);
    }

    private static async Task<Response> LaterDataRequest(
        ProtoSidecar.SidecarClient client,
        ulong firstRequestId)
    {
        DateTime deadline = DateTime.UtcNow.AddSeconds(2);
        ulong requestId = firstRequestId;
        while (true)
        {
            Response response = await GrpcTestSupport.Call(
                client,
                GrpcTestSupport.AllocEnv(requestId),
                GrpcTestSupport.Token);
            if (response.Operation.Success)
            {
                return response;
            }
            Assert.Equal("HY010", response.Operation.SqlState);
            Assert.True(
                DateTime.UtcNow < deadline,
                "the data slot was not released after the handler returned");
            await Task.Delay(10);
            requestId++;
        }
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

        // The ODBC backend flag was removed; it is an unknown flag now.
        GrpcUsageException odbc = Assert.Throws<GrpcUsageException>(
            () => GrpcOptions.Parse(new[]
            {
                "--odbc", "--tls-cert", "cert.pem", "--tls-key", "key.pem",
                "--token-file", "token",
            }));
        Assert.Contains("unknown flag: --odbc", odbc.Message);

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
        for (int attempt = 1; ; attempt++)
        {
            var factory = new TestSessionFactory();
            using GrpcBoundServer bound = GrpcBoundServer.Bind(
                GrpcTestSupport.Config(
                    pki,
                    GrpcTestSupport.Token,
                    idle: TimeSpan.FromMilliseconds(200)),
                factory);
            using TestConnection connection = GrpcTestSupport.Connect(bound, pki);
            var client = connection.Client;

            if (!await FirstCallSucceeded(
                    client, attempt, GrpcTestSupport.Hello(1)))
            {
                continue;
            }
            await GrpcTestSupport.WaitFor(
                () => bound.LiveConnections == 1,
                "the channel is live");
            await GrpcTestSupport.WaitFor(
                () => bound.LiveConnections == 0,
                "the idle channel is closed");
            Assert.Equal(1, factory.Metrics.Creates);
            Assert.Equal(1, factory.Metrics.Closes);
            return;
        }
    }

    [Fact]
    public async Task ConnectedChannelIsNotIdleClosed()
    {
        using TestPki pki = TestPki.Generate();
        for (int attempt = 1; ; attempt++)
        {
            var factory = new RouterSessionFactory();
            using GrpcBoundServer bound = GrpcBoundServer.Bind(
                GrpcTestSupport.Config(
                    pki,
                    GrpcTestSupport.Token,
                    idle: TimeSpan.FromMilliseconds(200)),
                factory);
            using TestConnection connection = GrpcTestSupport.Connect(bound, pki);
            var client = connection.Client;

            if (!await FirstCallSucceeded(
                    client, attempt, GrpcTestSupport.Hello(1)))
            {
                continue;
            }
            await GrpcTestSupport.Call(
                client, GrpcTestSupport.AllocConnect(2), GrpcTestSupport.Token);
            await GrpcTestSupport.Call(
                client,
                GrpcTestSupport.Connect(3, 1, "csv"),
                GrpcTestSupport.Token);
            await GrpcTestSupport.WaitFor(
                () => bound.LiveConnections == 1,
                "the channel is live");

            await Task.Delay(800);
            Assert.Equal(1, bound.LiveConnections);
            Assert.Equal(0, factory.Closes);

            await GrpcTestSupport.Call(
                client, GrpcTestSupport.Disconnect(4, 1), GrpcTestSupport.Token);
            await GrpcTestSupport.WaitFor(
                () => bound.LiveConnections == 0,
                "the disconnected channel is closed");
            Assert.Equal(1, factory.Closes);
            return;
        }
    }

    /// <summary>
    /// Run the scenario's first call, returning false when it lost the idle
    /// race on a loaded runner and another attempt remains.
    /// </summary>
    private static async Task<bool> FirstCallSucceeded(
        ProtoSidecar.SidecarClient client,
        int attempt,
        Request request)
    {
        try
        {
            await GrpcTestSupport.Call(
                client, request, GrpcTestSupport.Token);
            return true;
        }
        catch (RpcException error) when (
            attempt < GrpcTestSupport.FirstCallAttempts
            && GrpcTestSupport.IsFirstCallIdleRace(error))
        {
            return false;
        }
    }

    // --- server-side authorization policy ---------------------------------

    private const string Denied =
        "Request denied by the server authorization policy";

    [Fact]
    public async Task PolicyAllowObservesIdentityAndContext()
    {
        using (TestPki tokenPki = TestPki.Generate())
        {
            RecordingPolicy policy = RecordingPolicy.AllowAll();
            List<Response> responses = await RunWithPolicy(
                tokenPki,
                GrpcTestSupport.Token,
                policy,
                mutualTls: false,
                "service-a",
                RequestConnect(1, 5, "DSN=sentinel;UID=u;PWD=secret"),
                RequestPrepare(2, 5, 9),
                RequestGetInfo(3, 5));
            Assert.All(responses, response => Assert.True(response.Operation.Success));

            IReadOnlyList<RequestContext> contexts = policy.Contexts;
            Assert.Equal(3, contexts.Count);
            Assert.Equal(ServerAuthMethod.BearerToken, contexts[0].Method);
            Assert.Equal("service-a", contexts[0].Principal);
            Assert.Equal("connect", contexts[0].Operation);
            Assert.Equal(5UL, contexts[0].ConnectionId!.Value);
            Assert.Null(contexts[0].StatementId);
            Assert.Equal(
                "DSN=sentinel;UID=u;PWD=secret",
                contexts[0].ConnectionString);
            Assert.Equal("prepare", contexts[1].Operation);
            Assert.Equal(5UL, contexts[1].ConnectionId!.Value);
            Assert.Equal(9UL, contexts[1].StatementId!.Value);
            Assert.Null(contexts[1].ConnectionString);
            Assert.Equal("get_info", contexts[2].Operation);
            Assert.Equal(5UL, contexts[2].ConnectionId!.Value);
            Assert.Null(contexts[2].StatementId);
        }

        using (TestPki caPki = TestPki.Generate())
        {
            RecordingPolicy policy = RecordingPolicy.AllowAll();
            List<Response> responses = await RunWithPolicy(
                caPki,
                null,
                policy,
                mutualTls: true,
                "sidecar",
                RequestConnect(1, 6, "DSN=ca"),
                RequestGetInfo(2, 6));
            Assert.All(responses, response => Assert.True(response.Operation.Success));
            Assert.Equal(ServerAuthMethod.MutualTls, policy.Contexts[0].Method);
            Assert.Equal("sidecar", policy.Contexts[0].Principal);
            Assert.Equal(6UL, policy.Contexts[0].ConnectionId!.Value);
        }

        using (TestPki bothPki = TestPki.Generate())
        {
            RecordingPolicy policy = RecordingPolicy.AllowAll();
            await RunWithPolicy(
                bothPki,
                GrpcTestSupport.Token,
                policy,
                mutualTls: true,
                "both",
                RequestPrepare(1, 7, 8));
            RequestContext context = policy.Contexts[0];
            Assert.Equal(ServerAuthMethod.BearerTokenAndMutualTls, context.Method);
            Assert.Equal("both", context.Principal);
            Assert.Equal("prepare", context.Operation);
            Assert.Equal(7UL, context.ConnectionId!.Value);
            Assert.Equal(8UL, context.StatementId!.Value);
            Assert.Null(context.ConnectionString);
        }
    }

    [Fact]
    public async Task PolicyDenyConnectReturns42000OperationReply()
    {
        using TestPki pki = TestPki.Generate();
        Response response = await RunDenied(pki, RequestConnect(7, 5, "DSN=x"));
        Assert.Equal(7UL, response.RequestId);
        Assert.Equal(1U, response.ProtocolVersion);
        OperationResponse operation = response.Operation;
        Assert.False(operation.Success);
        Assert.Equal(OperationStatus.Error, operation.Status);
        Assert.Equal("42000", operation.SqlState);
        Assert.Equal(Denied, operation.ErrorMessage);
        Assert.Equal(0UL, operation.ConnectionId);
        Assert.Null(operation.Result);
        Assert.Null(operation.Page);
    }

    [Fact]
    public async Task PolicyDenyGetInfoReturns42000GetInfoReply()
    {
        using TestPki pki = TestPki.Generate();
        Response response = await RunDenied(pki, RequestGetInfo(8, 5));
        GetInfoResponse info = response.GetInfo;
        Assert.False(info.Success);
        Assert.Equal("42000", info.SqlState);
        Assert.Equal(Denied, info.ErrorMessage);
        Assert.Equal(GetInfoResponse.ValueOneofCase.None, info.ValueCase);
    }

    [Fact]
    public async Task PolicyDenyDescribeParamReturns42000DescribeParamReply()
    {
        using TestPki pki = TestPki.Generate();
        Response response = await RunDenied(pki, RequestDescribeParam(9, 5, 6));
        DescribeParamResponse describe = response.DescribeParam;
        Assert.False(describe.Success);
        Assert.Equal("42000", describe.SqlState);
        Assert.Equal(Denied, describe.ErrorMessage);
        Assert.Null(describe.Parameter);
    }

    [Fact]
    public async Task PolicyDenySetAttributeReturns42000AttributeReply()
    {
        using TestPki pki = TestPki.Generate();
        Response response = await RunDenied(pki, RequestSetAttribute(10, 5));
        AttributeResponse attribute = response.Attribute;
        Assert.False(attribute.Success);
        Assert.Equal(OperationStatus.Error, attribute.Status);
        Assert.Equal("42000", attribute.SqlState);
        Assert.Equal(Denied, attribute.ErrorMessage);
        Assert.Equal(AttributeResponse.ValueOneofCase.None, attribute.ValueCase);
    }

    [Fact]
    public async Task PolicyDenyRefreshAuthReturns42000RefreshAuthReply()
    {
        using TestPki pki = TestPki.Generate();
        Response response = await RunDenied(pki, RequestRefreshAuth(11, 5));
        RefreshAuthResponse refresh = response.RefreshAuth;
        Assert.False(refresh.Success);
        Assert.Equal("42000", refresh.SqlState);
        Assert.Equal(Denied, refresh.ErrorMessage);
    }

    [Fact]
    public async Task PolicyDenyBrowseConnectReturns42000BrowseConnectReply()
    {
        using TestPki pki = TestPki.Generate();
        Response response = await RunDenied(pki, RequestBrowseConnect(12, 5));
        Assert.Equal(12UL, response.RequestId);
        Assert.Equal(Response.BodyOneofCase.BrowseConnect, response.BodyCase);
        BrowseConnectResponse browse = response.BrowseConnect;
        Assert.False(browse.Success);
        Assert.Equal("42000", browse.SqlState);
        Assert.Equal(Denied, browse.ErrorMessage);
        Assert.False(browse.Complete);
        Assert.Equal(string.Empty, browse.OutConnectionString);
        Assert.Empty(browse.Diagnostics);
    }

    [Fact]
    public async Task PolicyDenyBrowseConnectNeverExposesBasicMaterial()
    {
        const string sentinel = "browse-material-sentinel";
        using TestPki pki = TestPki.Generate();
        RecordingPolicy policy = RecordingPolicy.DenyAll();
        Request request = RequestBrowseConnect(
            15,
            5,
            new AuthMaterial
            {
                Basic = new BasicAuth
                {
                    User = "alice",
                    Password = sentinel,
                },
            });
        TextWriter original = Console.Error;
        var captured = new StringWriter();
        Console.SetError(captured);
        Response response;
        try
        {
            List<Response> responses = await RunWithPolicy(
                pki,
                GrpcTestSupport.Token,
                policy,
                mutualTls: false,
                "sidecar",
                request);
            response = responses[0];
        }
        finally
        {
            Console.SetError(original);
        }

        BrowseConnectResponse browse = response.BrowseConnect;
        Assert.False(browse.Success);
        Assert.Equal("42000", browse.SqlState);
        Assert.Equal(Denied, browse.ErrorMessage);
        Assert.False(browse.Complete);
        Assert.Equal(string.Empty, browse.OutConnectionString);
        Assert.Empty(browse.Diagnostics);
        RequestContext context = policy.Contexts[0];
        Assert.Equal("browse_connect", context.Operation);
        Assert.Equal("DSN=x", context.ConnectionString);
        Assert.DoesNotContain(sentinel, context.ToString());
        string audit = captured.ToString();
        Assert.Contains("operation=browse_connect", audit);
        Assert.DoesNotContain(sentinel, audit);
    }

    [Fact]
    public async Task PolicyDeniesSetPosWith42000()
    {
        using TestPki pki = TestPki.Generate();
        RecordingPolicy policy = RecordingPolicy.DenyAll();
        TextWriter original = Console.Error;
        var captured = new StringWriter();
        Console.SetError(captured);
        Response response;
        try
        {
            List<Response> responses = await RunWithPolicy(
                pki,
                GrpcTestSupport.Token,
                policy,
                mutualTls: false,
                "sidecar",
                RequestSetPos(12, 5, 6));
            response = responses[0];
        }
        finally
        {
            Console.SetError(original);
        }

        OperationResponse operation = response.Operation;
        Assert.False(operation.Success);
        Assert.Equal(OperationStatus.Error, operation.Status);
        Assert.Equal("42000", operation.SqlState);
        Assert.Equal(Denied, operation.ErrorMessage);
        RequestContext context = policy.Contexts[0];
        Assert.Equal("set_pos", context.Operation);
        Assert.Equal(5UL, context.ConnectionId!.Value);
        Assert.Equal(6UL, context.StatementId!.Value);
        string audit = captured.ToString();
        Assert.Contains("operation=set_pos", audit);
        Assert.Contains("connection_id=5", audit);
        Assert.Contains("statement_id=6", audit);
    }

    [Fact]
    public async Task PolicyDeniesMoreResultsWith42000()
    {
        using TestPki pki = TestPki.Generate();
        RecordingPolicy policy = RecordingPolicy.DenyAll();
        TextWriter original = Console.Error;
        var captured = new StringWriter();
        Console.SetError(captured);
        Response response;
        try
        {
            List<Response> responses = await RunWithPolicy(
                pki,
                GrpcTestSupport.Token,
                policy,
                mutualTls: false,
                "sidecar",
                RequestMoreResults(13, 5, 6));
            response = responses[0];
        }
        finally
        {
            Console.SetError(original);
        }

        OperationResponse operation = response.Operation;
        Assert.False(operation.Success);
        Assert.Equal(OperationStatus.Error, operation.Status);
        Assert.Equal("42000", operation.SqlState);
        Assert.Equal(Denied, operation.ErrorMessage);
        RequestContext context = policy.Contexts[0];
        Assert.Equal("more_results", context.Operation);
        Assert.Equal(5UL, context.ConnectionId!.Value);
        Assert.Equal(6UL, context.StatementId!.Value);
        string audit = captured.ToString();
        Assert.Contains("operation=more_results", audit);
        Assert.Contains("connection_id=5", audit);
        Assert.Contains("statement_id=6", audit);
    }

    [Fact]
    public async Task PolicyDeniesEnumerateWith42000()
    {
        using TestPki pki = TestPki.Generate();
        RecordingPolicy policy = RecordingPolicy.DenyAll();
        TextWriter original = Console.Error;
        var captured = new StringWriter();
        Console.SetError(captured);
        Response response;
        try
        {
            List<Response> responses = await RunWithPolicy(
                pki,
                GrpcTestSupport.Token,
                policy,
                mutualTls: false,
                "sidecar",
                RequestEnumerate(14, 5));
            response = responses[0];
        }
        finally
        {
            Console.SetError(original);
        }

        EnumerateResponse enumerate = response.Enumerate;
        Assert.True(enumerate.Supported);
        Assert.False(enumerate.Success);
        Assert.Equal("42000", enumerate.SqlState);
        Assert.Equal(Denied, enumerate.ErrorMessage);
        Assert.Empty(enumerate.Names);
        Assert.False(enumerate.Truncated);
        RequestContext context = policy.Contexts[0];
        Assert.Equal("enumerate", context.Operation);
        Assert.Equal(5UL, context.ConnectionId!.Value);
        Assert.Null(context.StatementId);
        string audit = captured.ToString();
        Assert.Contains("operation=enumerate", audit);
        Assert.Contains("connection_id=5", audit);
        Assert.Contains("statement_id=-", audit);
    }

    [Fact]
    public async Task PolicyRejectsANoneBodyWithInvalidArgument()
    {
        using TestPki pki = TestPki.Generate();
        RecordingPolicy policy = RecordingPolicy.AllowAll();
        var factory = new TestSessionFactory();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token, policy: policy),
            factory);
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);
        var empty = new Request { ProtocolVersion = 1, RequestId = 15 };

        TextWriter original = Console.Error;
        var captured = new StringWriter();
        Console.SetError(captured);
        RpcException error;
        try
        {
            error = await Assert.ThrowsAsync<RpcException>(
                () => GrpcTestSupport.Call(
                    connection.Client, empty, GrpcTestSupport.Token));
        }
        finally
        {
            Console.SetError(original);
        }

        Assert.Equal(StatusCode.InvalidArgument, error.StatusCode);
        Assert.Equal(0, factory.Metrics.Calls);
        Assert.Equal(0, policy.Consultations);
        Assert.DoesNotContain("authorization decision", captured.ToString());
    }

    [Fact]
    public async Task PolicyDenyLeavesTheSessionUsable()
    {
        using TestPki pki = TestPki.Generate();
        RecordingPolicy policy = RecordingPolicy.Denying("connect");
        List<Response> responses = await RunWithPolicy(
            pki,
            GrpcTestSupport.Token,
            policy,
            mutualTls: false,
            "sidecar",
            RequestConnect(5, 5, "DSN=x"),
            RequestPrepare(5, 5, 9));
        Assert.False(responses[0].Operation.Success);
        Assert.Equal("42000", responses[0].Operation.SqlState);
        Assert.True(
            responses[1].Operation.Success,
            "the next allowed governed call reuses the denied request id");
        Assert.Equal(2, policy.Consultations);
    }

    [Fact]
    public async Task ExemptEntriesDispatchWithoutPolicy()
    {
        using TestPki pki = TestPki.Generate();
        RecordingPolicy policy = RecordingPolicy.AllowAll();
        var requests = new[]
        {
            GrpcTestSupport.Hello(1),
            GrpcTestSupport.AllocEnv(2),
            GrpcTestSupport.FreeEnv(3),
            new Request { ProtocolVersion = 1, RequestId = 4, SetEnvAttr = new SetEnvAttrRequest() },
            new Request { ProtocolVersion = 1, RequestId = 5, AllocConnect = new AllocConnectRequest() },
            new Request { ProtocolVersion = 1, RequestId = 6, Disconnect = new DisconnectRequest() },
            new Request { ProtocolVersion = 1, RequestId = 7, FreeConnect = new FreeConnectRequest() },
            new Request { ProtocolVersion = 1, RequestId = 8, FreeStmt = new FreeStmtRequest() },
            new Request { ProtocolVersion = 1, RequestId = 9, FreeCursor = new FreeCursorRequest() },
            new Request { ProtocolVersion = 1, RequestId = 10, AuthConfig = new AuthConfigRequest() },
            GrpcTestSupport.Cancel(11, 99),
        };
        List<Response> responses = await RunWithPolicy(
            pki,
            GrpcTestSupport.Token,
            policy,
            mutualTls: false,
            "sidecar",
            requests);
        Assert.Equal(0, policy.Consultations);
        Assert.Empty(policy.Contexts);
        for (int index = 0; index < responses.Count; index++)
        {
            Assert.Equal((ulong)(index + 1), responses[index].RequestId);
        }
    }

    [Fact]
    public async Task WithoutPolicyGovernedRequestsAreAllowed()
    {
        using TestPki pki = TestPki.Generate();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token),
            new TestSessionFactory());
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);

        TextWriter original = Console.Error;
        var captured = new StringWriter();
        Console.SetError(captured);
        try
        {
            Response connect = await GrpcTestSupport.Call(
                connection.Client,
                RequestConnect(1, 5, "DSN=x"),
                GrpcTestSupport.Token);
            Response prepare = await GrpcTestSupport.Call(
                connection.Client,
                RequestPrepare(2, 5, 9),
                GrpcTestSupport.Token);
            Response info = await GrpcTestSupport.Call(
                connection.Client,
                RequestGetInfo(3, 5),
                GrpcTestSupport.Token);
            Assert.True(connect.Operation.Success);
            Assert.True(prepare.Operation.Success);
            Assert.True(info.Operation.Success);
        }
        finally
        {
            Console.SetError(original);
        }
        Assert.Equal(string.Empty, captured.ToString());
    }

    [Fact]
    public async Task UnauthenticatedCallNeverReachesThePolicy()
    {
        using TestPki pki = TestPki.Generate();
        RecordingPolicy policy = RecordingPolicy.AllowAll();
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(pki, GrpcTestSupport.Token, policy: policy),
            new TestSessionFactory());
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);

        RpcException missing = await Assert.ThrowsAsync<RpcException>(
            () => GrpcTestSupport.Call(
                connection.Client, RequestConnect(1, 5, "DSN=x"), null));
        Assert.Equal(StatusCode.Unauthenticated, missing.StatusCode);
        RpcException wrong = await Assert.ThrowsAsync<RpcException>(
            () => GrpcTestSupport.Call(
                connection.Client, RequestConnect(2, 5, "DSN=x"), "wrong-token"));
        Assert.Equal(StatusCode.Unauthenticated, wrong.StatusCode);
        Assert.Equal(0, policy.Consultations);

        Response allowed = await GrpcTestSupport.Call(
            connection.Client,
            RequestConnect(3, 5, "DSN=x"),
            GrpcTestSupport.Token);
        Assert.True(allowed.Operation.Success);
        Assert.Equal(1, policy.Consultations);
    }

    [Fact]
    public void PolicyAuditLineIsFixedAndRedactsSecrets()
    {
        var context = new RequestContext(
            ServerAuthMethod.BearerTokenAndMutualTls,
            "cli ent\nname",
            "connect",
            7,
            null,
            "DSN=sentinel;PWD=pem-key-bytes");
        string allow = AuditFormatter.FormatAuditLine(Decision.Allow(), context);
        Assert.Equal(
            "csharp-sidecar authorization decision=allow principal=cli?ent?name method=bearer_token+mutual_tls operation=connect connection_id=7 statement_id=- reason=-",
            allow);
        string deny = AuditFormatter.FormatAuditLine(
            Decision.Deny("denied\tfor\rreason"), context);
        Assert.Equal(
            "csharp-sidecar authorization decision=deny principal=cli?ent?name method=bearer_token+mutual_tls operation=connect connection_id=7 statement_id=- reason=denied?for?reason",
            deny);
        foreach (string secret in new[]
        {
            "test-token", "DSN=sentinel", "pem-key-bytes", "BEGIN PRIVATE KEY",
        })
        {
            Assert.DoesNotContain(secret, allow);
            Assert.DoesNotContain(secret, deny);
        }

        var empty = new RequestContext(
            ServerAuthMethod.BearerToken, string.Empty, "get_info", null, null, null);
        Assert.Equal(
            "csharp-sidecar authorization decision=allow principal=- method=bearer_token operation=get_info connection_id=- statement_id=- reason=-",
            AuditFormatter.FormatAuditLine(Decision.Allow(), empty));

        var longContext = new RequestContext(
            ServerAuthMethod.MutualTls,
            new string('p', 200),
            "get_info",
            null,
            null,
            null);
        Assert.Equal(
            "csharp-sidecar authorization decision=deny principal="
                + new string('p', 128)
                + " method=mutual_tls operation=get_info connection_id=- statement_id=- reason="
                + new string('r', 128),
            AuditFormatter.FormatAuditLine(
                Decision.Deny(new string('r', 200)), longContext));

        var astral = new RequestContext(
            ServerAuthMethod.BearerToken,
            string.Concat(Enumerable.Repeat("\U0001F600", 200)),
            "get_info",
            null,
            null,
            null);
        string astralLine = AuditFormatter.FormatAuditLine(
            Decision.Deny(string.Concat(Enumerable.Repeat("\U0001F601", 200))),
            astral);
        Assert.Equal(
            "csharp-sidecar authorization decision=deny principal="
                + string.Concat(Enumerable.Repeat("\U0001F600", 128))
                + " method=bearer_token operation=get_info connection_id=- statement_id=- reason="
                + string.Concat(Enumerable.Repeat("\U0001F601", 128)),
            astralLine);
    }

    [Fact]
    public async Task PolicyPanicFailsClosed()
    {
        using TestPki pki = TestPki.Generate();
        RecordingPolicy policy = RecordingPolicy.Panicking("connect");
        TextWriter original = Console.Error;
        var captured = new StringWriter();
        Console.SetError(captured);
        Response response;
        try
        {
            List<Response> responses = await RunWithPolicy(
                pki,
                GrpcTestSupport.Token,
                policy,
                mutualTls: false,
                "sidecar",
                RequestConnect(7, 5, "DSN=x"));
            response = responses[0];
        }
        finally
        {
            Console.SetError(original);
        }

        OperationResponse operation = response.Operation;
        Assert.False(operation.Success);
        Assert.Equal(OperationStatus.Error, operation.Status);
        Assert.Equal("42000", operation.SqlState);
        Assert.Equal(
            "Request denied by the server authorization policy",
            operation.ErrorMessage);
        string audit = captured.ToString();
        Assert.Contains("decision=deny", audit);
        Assert.Contains("reason=policy panicked", audit);
        Assert.Equal(1, policy.Consultations);
    }

    private static async Task<List<Response>> RunWithPolicy(
        TestPki pki,
        string? token,
        RecordingPolicy policy,
        bool mutualTls,
        string principal,
        params Request[] requests)
    {
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            GrpcTestSupport.Config(
                pki,
                token,
                mutualTls: mutualTls,
                policy: policy,
                principal: principal),
            new TestSessionFactory());
        using TestConnection connection = GrpcTestSupport.Connect(
            bound, pki, withClientCertificate: mutualTls);
        var responses = new List<Response>();
        foreach (Request request in requests)
        {
            responses.Add(
                await GrpcTestSupport.Call(connection.Client, request, token));
        }
        return responses;
    }

    private static async Task<Response> RunDenied(TestPki pki, Request request)
    {
        List<Response> responses = await RunWithPolicy(
            pki,
            GrpcTestSupport.Token,
            RecordingPolicy.DenyAll(),
            mutualTls: false,
            "sidecar",
            request);
        return responses[0];
    }

    private static Request RequestConnect(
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

    private static Request RequestPrepare(
        ulong requestId,
        ulong connectionId,
        ulong statementId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            Prepare = new PrepareRequest
            {
                ConnectionId = connectionId,
                StatementId = statementId,
                Query = "SELECT 1",
            },
        };
    }

    private static Request RequestGetInfo(ulong requestId, ulong connectionId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            GetInfo = new GetInfoRequest
            {
                ConnectionId = connectionId,
                InfoType = 6,
            },
        };
    }

    private static Request RequestDescribeParam(
        ulong requestId,
        ulong connectionId,
        ulong statementId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            DescribeParam = new DescribeParamRequest
            {
                ConnectionId = connectionId,
                StatementId = statementId,
                ParameterNumber = 1,
            },
        };
    }

    private static Request RequestSetAttribute(ulong requestId, ulong connectionId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            SetAttribute = new SetAttributeRequest
            {
                ConnectionId = connectionId,
            },
        };
    }

    private static Request RequestRefreshAuth(ulong requestId, ulong connectionId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            RefreshAuth = new RefreshAuthRequest
            {
                ConnectionId = connectionId,
            },
        };
    }

    private static Request RequestBrowseConnect(
        ulong requestId,
        ulong connectionId,
        AuthMaterial? auth = null)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            BrowseConnect = new BrowseConnectRequest
            {
                ConnectionId = connectionId,
                InConnectionString = "DSN=x",
                Auth = auth,
            },
        };
    }

    private static Request RequestAuthConfig(ulong requestId, ulong connectionId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            AuthConfig = new AuthConfigRequest
            {
                ConnectionId = connectionId,
                ConnectionString = "DSN=x",
            },
        };
    }

    private static Request RequestSetPos(
        ulong requestId,
        ulong connectionId,
        ulong statementId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            SetPos = new SetPosRequest
            {
                ConnectionId = connectionId,
                StatementId = statementId,
                RowNumber = 1,
                Operation = SetPosOperation.Refresh,
            },
        };
    }

    private static Request RequestMoreResults(
        ulong requestId,
        ulong connectionId,
        ulong statementId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            MoreResults = new MoreResultsRequest
            {
                ConnectionId = connectionId,
                StatementId = statementId,
            },
        };
    }

    private static Request RequestEnumerate(ulong requestId, ulong connectionId)
    {
        return new Request
        {
            ProtocolVersion = 1,
            RequestId = requestId,
            Enumerate = new EnumerateRequest
            {
                ConnectionId = connectionId,
                Scope = EnumerateScope.Databases,
            },
        };
    }

    private sealed class RecordingPolicy : IAuthorizationPolicy
    {
        private readonly object gate = new();
        private readonly List<RequestContext> contexts = new();
        private readonly HashSet<string> deny;
        private readonly HashSet<string> panicOn;
        private readonly bool denyAll;
        private int consulted;

        private RecordingPolicy(
            bool denyAll,
            IEnumerable<string> deny,
            IEnumerable<string> panicOn)
        {
            this.denyAll = denyAll;
            this.deny = new HashSet<string>(deny, StringComparer.Ordinal);
            this.panicOn = new HashSet<string>(panicOn, StringComparer.Ordinal);
        }

        public static RecordingPolicy AllowAll()
        {
            return new RecordingPolicy(
                false, Array.Empty<string>(), Array.Empty<string>());
        }

        public static RecordingPolicy DenyAll()
        {
            return new RecordingPolicy(
                true, Array.Empty<string>(), Array.Empty<string>());
        }

        public static RecordingPolicy Denying(params string[] operations)
        {
            return new RecordingPolicy(false, operations, Array.Empty<string>());
        }

        public static RecordingPolicy Panicking(params string[] operations)
        {
            return new RecordingPolicy(
                false,
                Array.Empty<string>(),
                operations.Length == 0 ? new[] { "connect" } : operations);
        }

        public int Consultations
        {
            get
            {
                lock (gate)
                {
                    return consulted;
                }
            }
        }

        public IReadOnlyList<RequestContext> Contexts
        {
            get
            {
                lock (gate)
                {
                    return contexts.ToArray();
                }
            }
        }

        public Decision Decide(RequestContext context)
        {
            lock (gate)
            {
                consulted++;
                contexts.Add(context);
            }
            if (panicOn.Contains(context.Operation))
            {
                throw new InvalidOperationException("test policy panic");
            }
            return denyAll || deny.Contains(context.Operation)
                ? Decision.Deny("policy denial")
                : Decision.Allow();
        }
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

        public int ConnectedCount => inner.ConnectedCount;

        public SessionReply Call(Request request, ICancelToken token)
        {
            return inner.Call(request, token);
        }

        public void Close()
        {
            factory.Closes++;
            inner.Close();
        }
    }
}
