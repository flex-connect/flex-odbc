using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Connections;
using Microsoft.AspNetCore.Connections.Features;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Hosting.Server;
using Microsoft.AspNetCore.Hosting.Server.Features;
using Microsoft.AspNetCore.Server.Kestrel.Core;
using Microsoft.AspNetCore.Server.Kestrel.Https;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Hosting;
using Microsoft.Extensions.Logging;

namespace FlexOdbc.Sidecar.CSharp.Server;

/// <summary>The live session for each accepted channel, keyed by connection id.</summary>
internal sealed class SessionRegistry
{
    private readonly ConcurrentDictionary<string, SessionSlot> sessions = new();

    public int Count => sessions.Count;

    public void Add(string connectionId, SessionSlot slot)
    {
        sessions[connectionId] = slot;
    }

    public SessionSlot? Remove(string connectionId)
    {
        return sessions.TryRemove(connectionId, out SessionSlot? slot) ? slot : null;
    }

    public SessionSlot? Get(string connectionId)
    {
        return sessions.TryGetValue(connectionId, out SessionSlot? slot) ? slot : null;
    }
}

/// <summary>A validated configuration bound to a live TLS listener.</summary>
internal sealed class GrpcBoundServer : IDisposable
{
    private readonly WebApplication app;
    private readonly SessionRegistry registry;
    private readonly ListenerMaterial material;
    private int stopped;

    private GrpcBoundServer(
        WebApplication app,
        SessionRegistry registry,
        ListenerMaterial material,
        IPEndPoint localAddress)
    {
        this.app = app;
        this.registry = registry;
        this.material = material;
        LocalAddress = localAddress;
    }

    /// <summary>The bound address, including an ephemeral port.</summary>
    public IPEndPoint LocalAddress { get; }

    /// <summary>Accepted channels that are still open.</summary>
    public int LiveConnections => registry.Count;

    /// <summary>
    /// Validate before binding, start the TLS listener, and expose the
    /// bound address and live-connection count.
    /// </summary>
    public static GrpcBoundServer Bind(GrpcServerConfig config, ISessionFactory factory)
    {
        config.Validate();
        var registry = new SessionRegistry();
        ListenerMaterial? material = null;
        WebApplication? app = null;
        try
        {
            ListenerMaterial owned = ListenerMaterial.Create(config.Tls);
            material = owned;

            WebApplicationBuilder builder = WebApplication.CreateSlimBuilder(
                new WebApplicationOptions { Args = Array.Empty<string>() });
            builder.Logging.ClearProviders();
            builder.Services.Configure<HostOptions>(
                options => options.ShutdownTimeout = TimeSpan.FromSeconds(5));
            builder.Services.AddRouting();
            builder.Services.AddGrpc(options =>
            {
                options.MaxReceiveMessageSize = GrpcLimits.MaxMessageSize;
                options.MaxSendMessageSize = GrpcLimits.MaxMessageSize;
            });
            builder.Services.AddSingleton(registry);
            builder.Services.AddSingleton(config);
            builder.Services.AddSingleton<GrpcSidecarService>();

            builder.WebHost.ConfigureKestrel(kestrel =>
            {
                kestrel.AddServerHeader = false;
                kestrel.Listen(config.Bind, listen =>
                {
                    listen.Protocols = HttpProtocols.Http2;
                    listen.UseHttps(https =>
                    {
                        https.ServerCertificate = owned.Leaf;
                        if (owned.Chain.Count > 0)
                        {
                            https.ServerCertificateChain = owned.Chain;
                        }
                        if (owned.ClientCa.Count > 0)
                        {
                            https.ClientCertificateMode =
                                ClientCertificateMode.RequireCertificate;
                            https.ClientCertificateValidation =
                                (client, chain, errors) => ValidateClient(client, owned.ClientCa);
                        }
                        else
                        {
                            https.ClientCertificateMode =
                                ClientCertificateMode.NoCertificate;
                        }
                    });
                    listen.Use(next => connection =>
                        ServeConnection(connection, next, registry, factory, config.IdleTimeout));
                });
            });

            app = builder.Build();
            app.MapGrpcService<GrpcSidecarService>();
            app.StartAsync().GetAwaiter().GetResult();
        }
        catch
        {
            try
            {
                if (app is not null)
                {
                    app.DisposeAsync().AsTask().GetAwaiter().GetResult();
                }
            }
            finally
            {
                material?.Dispose();
            }
            throw;
        }

        IPEndPoint local = ResolveLocalAddress(app!, config.Bind);
        return new GrpcBoundServer(app, registry, material!, local);
    }

    /// <summary>Wait until shutdown, then close every live session.</summary>
    public void ServeBlocking()
    {
        app.WaitForShutdown();
    }

    /// <summary>Stop the listener and wait for every live session to close.</summary>
    public void Stop()
    {
        if (Interlocked.Exchange(ref stopped, 1) != 0)
        {
            return;
        }
        try
        {
            app.StopAsync(TimeSpan.FromSeconds(5)).GetAwaiter().GetResult();
        }
        finally
        {
            try
            {
                app.DisposeAsync().AsTask().GetAwaiter().GetResult();
            }
            finally
            {
                material.Dispose();
            }
        }
    }

    public void Dispose()
    {
        Stop();
    }

    /// <summary>
    /// Every certificate object the listener owns: the leaf with its key, the
    /// intermediate chain the server presents, and the trusted client-CA
    /// roots. Disposing it releases all of them exactly once.
    /// </summary>
    private sealed class ListenerMaterial : IDisposable
    {
        private readonly X509Certificate2 leaf;
        private readonly X509Certificate2Collection chain;
        private readonly X509Certificate2Collection clientCa;
        private int disposed;

        private ListenerMaterial(
            X509Certificate2 leaf,
            X509Certificate2Collection chain,
            X509Certificate2Collection clientCa)
        {
            this.leaf = leaf;
            this.chain = chain;
            this.clientCa = clientCa;
        }

        public X509Certificate2 Leaf => leaf;

        public X509Certificate2Collection Chain => chain;

        public X509Certificate2Collection ClientCa => clientCa;

        /// <summary>
        /// Parse the leaf, its chain, and the client-CA roots. A partial
        /// failure releases whatever was already created.
        /// </summary>
        public static ListenerMaterial Create(TlsIdentity tls)
        {
            (X509Certificate2 leaf, X509Certificate2Collection chain) =
                BuildServerCertificate(tls);
            X509Certificate2Collection clientCa;
            try
            {
                clientCa = LoadClientCa(tls);
            }
            catch
            {
                leaf.Dispose();
                foreach (X509Certificate2 intermediate in chain)
                {
                    intermediate.Dispose();
                }
                throw;
            }
            return new ListenerMaterial(leaf, chain, clientCa);
        }

        public void Dispose()
        {
            if (Interlocked.Exchange(ref disposed, 1) != 0)
            {
                return;
            }
            leaf.Dispose();
            foreach (X509Certificate2 intermediate in chain)
            {
                intermediate.Dispose();
            }
            foreach (X509Certificate2 trusted in clientCa)
            {
                trusted.Dispose();
            }
        }
    }

    private static async Task ServeConnection(
        ConnectionContext connection,
        ConnectionDelegate next,
        SessionRegistry registry,
        ISessionFactory factory,
        TimeSpan idleTimeout)
    {
        ISessionHandler session;
        try
        {
            session = factory.Create();
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine(
                $"csharp-sidecar: session creation failed: {ex.Message}");
            return;
        }

        var slot = new SessionSlot(session);
        registry.Add(connection.ConnectionId, slot);
        using var stop = new CancellationTokenSource();
        Task idle = WatchIdle(slot, idleTimeout, connection, stop.Token);
        try
        {
            await next(connection).ConfigureAwait(false);
        }
        finally
        {
            stop.Cancel();
            try
            {
                await idle.ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
            }
            registry.Remove(connection.ConnectionId);
            slot.CloseOnce();
        }
    }

    /// <summary>
    /// Close a quiet channel after the timeout, but never while a call is in
    /// flight or a connection under the session is connected. A zero timeout
    /// disables the idle close.
    /// </summary>
    private static async Task WatchIdle(
        SessionSlot slot,
        TimeSpan timeout,
        ConnectionContext connection,
        CancellationToken stop)
    {
        if (timeout <= TimeSpan.Zero)
        {
            return;
        }
        IConnectionLifetimeFeature? lifetime =
            connection.Features.Get<IConnectionLifetimeFeature>();
        while (!stop.IsCancellationRequested)
        {
            if (slot.InFlightCount > 0 || slot.ConnectedCount > 0)
            {
                await Task.Delay(10, stop).ConfigureAwait(false);
                continue;
            }
            TimeSpan idle = slot.TimeSinceActivity;
            if (idle >= timeout)
            {
                lifetime?.Abort();
                return;
            }
            await Task.Delay(timeout - idle, stop).ConfigureAwait(false);
        }
    }

    /// <summary>
    /// Load the leaf with its key and return the remaining certificates from
    /// the configured PEM as the chain the server presents. The leaf is the
    /// first certificate in the PEM.
    /// </summary>
    private static (X509Certificate2 Leaf, X509Certificate2Collection Chain)
        BuildServerCertificate(TlsIdentity tls)
    {
        var parsed = new X509Certificate2Collection();
        try
        {
            parsed.ImportFromPem(Encoding.UTF8.GetString(tls.CertPem));
        }
        catch
        {
            foreach (X509Certificate2 certificate in parsed)
            {
                certificate.Dispose();
            }
            throw;
        }
        X509Certificate2 leaf;
        try
        {
            using X509Certificate2 pem = X509Certificate2.CreateFromPem(
                Encoding.UTF8.GetString(tls.CertPem),
                Encoding.UTF8.GetString(tls.KeyPem));
            // Re-import so SslStream gets a key it can use for a server
            // handshake; an ephemeral PEM key is not usable on every platform.
            byte[] pfx = pem.Export(X509ContentType.Pkcs12);
            leaf = X509CertificateLoader.LoadPkcs12(pfx, null);
        }
        catch
        {
            foreach (X509Certificate2 certificate in parsed)
            {
                certificate.Dispose();
            }
            throw;
        }

        var chain = new X509Certificate2Collection();
        for (int index = 0; index < parsed.Count; index++)
        {
            if (index == 0)
            {
                parsed[index].Dispose();
                continue;
            }
            chain.Add(parsed[index]);
        }
        return (leaf, chain);
    }

    private static X509Certificate2Collection LoadClientCa(TlsIdentity tls)
    {
        var collection = new X509Certificate2Collection();
        if (tls.ClientCaPem is not null)
        {
            try
            {
                collection.ImportFromPem(Encoding.UTF8.GetString(tls.ClientCaPem));
            }
            catch
            {
                foreach (X509Certificate2 trusted in collection)
                {
                    trusted.Dispose();
                }
                throw;
            }
        }
        return collection;
    }

    /// <summary>
    /// Trust exactly the configured client CA. A client without a
    /// certificate, or one signed by another root, fails the handshake.
    /// </summary>
    private static bool ValidateClient(
        X509Certificate2? certificate,
        X509Certificate2Collection roots)
    {
        if (certificate is null)
        {
            return false;
        }
        using var custom = new X509Chain();
        custom.ChainPolicy.TrustMode = X509ChainTrustMode.CustomRootTrust;
        custom.ChainPolicy.CustomTrustStore.AddRange(roots);
        custom.ChainPolicy.RevocationMode = X509RevocationMode.NoCheck;
        custom.ChainPolicy.VerificationFlags = X509VerificationFlags.NoFlag;
        return custom.Build(certificate);
    }

    private static IPEndPoint ResolveLocalAddress(WebApplication app, IPEndPoint fallback)
    {
        var server = app.Services.GetRequiredService<IServer>();
        IServerAddressesFeature? feature = server.Features.Get<IServerAddressesFeature>();
        string? address = feature?.Addresses.FirstOrDefault();
        if (address is null)
        {
            return fallback;
        }
        var uri = new Uri(address);
        return new IPEndPoint(IPAddress.Parse(uri.Host), uri.Port);
    }
}
