using System;
using System.Net;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;

namespace FlexOdbc.Sidecar.CSharp.Server;

/// <summary>The largest message accepted in either direction (64 MiB).</summary>
internal static class GrpcLimits
{
    public const int MaxMessageSize = 64 * 1024 * 1024;

    public static readonly TimeSpan DefaultIdleTimeout = TimeSpan.FromSeconds(300);
}

/// <summary>
/// Server certificate material: certificate chain PEM, unencrypted private
/// key PEM, and an optional client-CA PEM (leaf first). Never logged.
/// </summary>
internal sealed class TlsIdentity : IDisposable
{
    public TlsIdentity(byte[] certPem, byte[] keyPem, byte[]? clientCaPem)
    {
        CertPem = certPem;
        KeyPem = keyPem;
        ClientCaPem = clientCaPem;
    }

    public byte[] CertPem { get; }

    public byte[] KeyPem { get; }

    public byte[]? ClientCaPem { get; }

    public override string ToString()
    {
        return $"TlsIdentity(cert={CertPem.Length} bytes, key=***, clientCa="
            + (ClientCaPem is null ? "none" : $"{ClientCaPem.Length} bytes")
            + ")";
    }

    public void Dispose()
    {
        CryptographicOperations.ZeroMemory(KeyPem);
    }
}

/// <summary>A bearer token. <see cref="ToString"/> redacts its bytes.</summary>
internal sealed class AuthToken : IDisposable
{
    private const string Prefix = "Bearer ";
    private byte[] token;

    private AuthToken(byte[] token)
    {
        this.token = token;
    }

    /// <summary>Read the first line, ASCII-trimmed; an empty result fails.</summary>
    public static AuthToken FromFirstLine(byte[] bytes)
    {
        int end = Array.IndexOf(bytes, (byte)'\n');
        ReadOnlySpan<byte> line = end < 0 ? bytes : bytes.AsSpan(0, end);
        int start = 0;
        while (start < line.Length && IsAsciiWhitespace(line[start]))
        {
            start++;
        }
        int last = line.Length - 1;
        while (last >= start && IsAsciiWhitespace(line[last]))
        {
            last--;
        }
        if (last < start)
        {
            throw new GrpcConfigException(
                "the token source was empty after trimming");
        }
        return new AuthToken(line.Slice(start, last - start + 1).ToArray());
    }

    /// <summary>
    /// Read a launch-material token block: ASCII-trim both ends, then require
    /// a non-empty remainder of printable ASCII.
    /// </summary>
    public static AuthToken FromBlock(byte[] bytes)
    {
        int start = 0;
        while (start < bytes.Length && IsAsciiWhitespace(bytes[start]))
        {
            start++;
        }
        int last = bytes.Length - 1;
        while (last >= start && IsAsciiWhitespace(bytes[last]))
        {
            last--;
        }
        if (last < start)
        {
            throw new GrpcConfigException(
                "the launch material token was empty after trimming");
        }
        for (int index = start; index <= last; index++)
        {
            if (bytes[index] < 0x20 || bytes[index] > 0x7E)
            {
                throw new GrpcConfigException(
                    "the launch material token contains a non-printable byte");
            }
        }
        return new AuthToken(bytes[start..(last + 1)]);
    }

    /// <summary>Whether an <c>authorization</c> value presents this token.</summary>
    public bool Authorizes(string presented)
    {
        if (!presented.StartsWith(Prefix, StringComparison.Ordinal))
        {
            return false;
        }
        byte[] offered = Encoding.UTF8.GetBytes(presented.Substring(Prefix.Length));
        try
        {
            return CryptographicOperations.FixedTimeEquals(offered, token);
        }
        finally
        {
            CryptographicOperations.ZeroMemory(offered);
        }
    }

    public override string ToString()
    {
        return "AuthToken(***)";
    }

    public void Dispose()
    {
        CryptographicOperations.ZeroMemory(token);
    }

    private static bool IsAsciiWhitespace(byte value)
    {
        return value == (byte)' ' || value == (byte)'\t' || value == (byte)'\r'
            || value == (byte)'\n' || value == (byte)'\f';
    }
}

/// <summary>A validated listener configuration.</summary>
internal sealed class GrpcServerConfig : IDisposable
{
    public required IPEndPoint Bind { get; init; }

    public required TlsIdentity Tls { get; init; }

    public AuthToken? Token { get; init; }

    public TimeSpan IdleTimeout { get; init; } = GrpcLimits.DefaultIdleTimeout;

    /// <summary>
    /// The authenticated client population's name, reported to the policy and
    /// the audit line.
    /// </summary>
    public string Principal { get; init; } = "sidecar";

    /// <summary>
    /// When set, every governed request is decided before dispatch. A null
    /// policy allows every governed request and writes no audit line.
    /// </summary>
    public IAuthorizationPolicy? Policy { get; init; }

    /// <summary>
    /// Parse the certificate and key material and require at least one
    /// credential. A local defect fails here, before the listener accepts.
    /// </summary>
    public void Validate()
    {
        ValidateServerCertificate();
        if (Tls.ClientCaPem is not null)
        {
            ValidateClientCa();
        }
        if (Token is null && Tls.ClientCaPem is null)
        {
            throw new GrpcConfigException(
                "a bearer token or a client CA is required; there is no anonymous mode");
        }
    }

    public override string ToString()
    {
        return $"GrpcServerConfig(bind={Bind}, tls={Tls}, token="
            + (Token is null ? "none" : "AuthToken(***)")
            + $", idle={IdleTimeout}, principal={Principal}, policy="
            + (Policy is null ? "none" : "<set>")
            + ")";
    }

    public void Dispose()
    {
        Tls.Dispose();
        Token?.Dispose();
    }

    private void ValidateServerCertificate()
    {
        if (Tls.CertPem.Length == 0)
        {
            throw new GrpcConfigException("the certificate PEM is empty");
        }
        if (Tls.KeyPem.Length == 0)
        {
            throw new GrpcConfigException("the private-key PEM is empty");
        }
        try
        {
            var certificates = new X509Certificate2Collection();
            try
            {
                certificates.ImportFromPem(Encoding.UTF8.GetString(Tls.CertPem));
            }
            finally
            {
                foreach (X509Certificate2 parsed in certificates)
                {
                    parsed.Dispose();
                }
            }
            if (certificates.Count == 0)
            {
                throw new GrpcConfigException(
                    "the certificate PEM contained no certificate");
            }
            using X509Certificate2 certificate = X509Certificate2.CreateFromPem(
                Encoding.UTF8.GetString(Tls.CertPem),
                Encoding.UTF8.GetString(Tls.KeyPem));
            if (!certificate.HasPrivateKey)
            {
                throw new GrpcConfigException(
                    "the certificate and private key do not match");
            }
        }
        catch (CryptographicException)
        {
            throw new GrpcConfigException(
                "the certificate or private-key PEM could not be parsed");
        }
    }

    private void ValidateClientCa()
    {
        var certificates = new X509Certificate2Collection();
        try
        {
            certificates.ImportFromPem(Encoding.UTF8.GetString(Tls.ClientCaPem!));
        }
        catch (CryptographicException)
        {
            throw new GrpcConfigException(
                "the client-CA PEM could not be parsed");
        }
        if (certificates.Count == 0)
        {
            throw new GrpcConfigException(
                "the client-CA PEM contained no certificate");
        }
    }
}

/// <summary>A configuration or listener error. Never contains a secret.</summary>
internal sealed class GrpcConfigException : Exception
{
    public GrpcConfigException(string message)
        : base($"gRPC server configuration error: {message}")
    {
    }
}
