using System;
using System.IO;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;

namespace FlexOdbc.Sidecar.CSharp.Server;

/// <summary>
/// Launch material delivered over an inherited stdin channel: three
/// length-prefixed blocks (certificate chain PEM, private-key PEM, bearer
/// token). The material is held in memory only and never logged.
/// </summary>
internal sealed class LaunchMaterial : IDisposable
{
    private static readonly string[] KeyLabels =
    {
        "PRIVATE KEY",
        "RSA PRIVATE KEY",
        "EC PRIVATE KEY",
    };

    private LaunchMaterial(byte[] certPem, byte[] keyPem, AuthToken token)
    {
        CertPem = certPem;
        KeyPem = keyPem;
        Token = token;
    }

    /// <summary>The whole payload cap: 1 MiB.</summary>
    public const int MaxBytes = 1024 * 1024;

    /// <summary>Server certificate chain PEM, leaf first.</summary>
    public byte[] CertPem { get; }

    /// <summary>Unencrypted private-key PEM (PKCS#8, PKCS#1, or SEC1).</summary>
    public byte[] KeyPem { get; }

    /// <summary>The bearer token the listener requires.</summary>
    public AuthToken Token { get; }

    /// <summary>
    /// Parse the three-block payload, validate the PEM material, check that
    /// the key matches the leaf certificate, and validate the token.
    /// </summary>
    public static LaunchMaterial Parse(byte[] payload)
    {
        ArgumentNullException.ThrowIfNull(payload);
        if (payload.Length > MaxBytes)
        {
            throw new GrpcConfigException(
                "the launch material payload exceeds the 1048576-byte cap");
        }
        var blocks = new byte[3][];
        int offset = 0;
        for (int index = 0; index < blocks.Length; index++)
        {
            blocks[index] = NextBlock(payload, ref offset);
        }
        if (offset != payload.Length)
        {
            throw new GrpcConfigException(
                "the launch material has trailing bytes after the token block");
        }

        ValidateCertificate(blocks[0]);
        ValidateKeyMatch(blocks[0], blocks[1]);
        AuthToken token = AuthToken.FromBlock(blocks[2]);
        return new LaunchMaterial(blocks[0], blocks[1], token);
    }

    /// <summary>Read the stream to EOF within the cap and parse the payload.</summary>
    public static LaunchMaterial Read(Stream input)
    {
        ArgumentNullException.ThrowIfNull(input);
        using var buffer = new MemoryStream();
        byte[] chunk = new byte[8192];
        int read;
        while ((read = input.Read(chunk, 0, chunk.Length)) > 0)
        {
            if (buffer.Length + read > MaxBytes)
            {
                throw new GrpcConfigException(
                    "the launch material payload exceeds the 1048576-byte cap");
            }
            buffer.Write(chunk, 0, read);
        }
        return Parse(buffer.ToArray());
    }

    /// <summary>
    /// Best-effort zeroization of the key and token buffers. Idempotent, so
    /// disposing the config that shares these arrays is also safe.
    /// </summary>
    public void Dispose()
    {
        CryptographicOperations.ZeroMemory(KeyPem);
        Token.Dispose();
    }

    private static byte[] NextBlock(byte[] payload, ref int offset)
    {
        if (payload.Length - offset < 4)
        {
            throw new GrpcConfigException(
                "the launch material payload ended inside a length prefix");
        }
        uint length = (uint)(payload[offset]
            | (payload[offset + 1] << 8)
            | (payload[offset + 2] << 16)
            | (payload[offset + 3] << 24));
        offset += 4;
        if (length > MaxBytes)
        {
            throw new GrpcConfigException(
                "a launch material block length exceeds the 1048576-byte cap");
        }
        if (length > (uint)(payload.Length - offset))
        {
            throw new GrpcConfigException(
                "a launch material block length exceeds the bytes remaining");
        }
        if (length == 0)
        {
            throw new GrpcConfigException("a launch material block is empty");
        }
        byte[] block = payload.AsSpan(offset, (int)length).ToArray();
        offset += (int)length;
        return block;
    }

    private static void ValidateCertificate(byte[] certPem)
    {
        try
        {
            var certificates = new X509Certificate2Collection();
            try
            {
                certificates.ImportFromPem(Encoding.UTF8.GetString(certPem));
                if (certificates.Count == 0)
                {
                    throw new GrpcConfigException(
                        "the launch material certificate PEM contained no certificate");
                }
            }
            finally
            {
                foreach (X509Certificate2 parsed in certificates)
                {
                    parsed.Dispose();
                }
            }
        }
        catch (CryptographicException)
        {
            throw new GrpcConfigException(
                "the launch material certificate PEM could not be parsed");
        }
    }

    private static void ValidateKeyMatch(byte[] certPem, byte[] keyPem)
    {
        string keyText = Encoding.UTF8.GetString(keyPem);
        string label = PemLabel(keyText);
        if (Array.IndexOf(KeyLabels, label) < 0)
        {
            throw new GrpcConfigException(
                "the launch material private-key PEM has an unsupported label");
        }
        try
        {
            using X509Certificate2 certificate = X509Certificate2.CreateFromPem(
                Encoding.UTF8.GetString(certPem), keyText);
            if (!certificate.HasPrivateKey)
            {
                throw new GrpcConfigException(
                    "the launch material private key does not match the leaf certificate");
            }
        }
        catch (CryptographicException)
        {
            throw new GrpcConfigException(
                "the launch material private key does not match the leaf certificate");
        }
    }

    private static string PemLabel(string pem)
    {
        const string begin = "-----BEGIN ";
        int start = pem.IndexOf(begin, StringComparison.Ordinal);
        if (start < 0)
        {
            throw new GrpcConfigException(
                "the launch material private-key PEM could not be parsed");
        }
        start += begin.Length;
        int end = pem.IndexOf("-----", start, StringComparison.Ordinal);
        if (end < 0)
        {
            throw new GrpcConfigException(
                "the launch material private-key PEM could not be parsed");
        }
        return pem[start..end];
    }
}
