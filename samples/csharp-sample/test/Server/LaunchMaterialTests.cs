using System;
using System.IO;
using System.Linq;
using System.Net;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using System.Threading.Tasks;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Server;
using Grpc.Core;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

/// <summary>
/// Launch material delivered over stdin: the three-block framing, the key
/// match, token legality, the bare flag, and a server start from a stream.
/// All material is minted here; no key is checked in.
/// </summary>
public sealed class LaunchMaterialTests
{
    private const string Token = "launch-material-token";

    [Fact]
    public void ParseValidPayloadRoundTrips()
    {
        using TestPki pki = TestPki.Generate();
        byte[] payload = Payload(Blocks(pki, Token));

        using LaunchMaterial material = LaunchMaterial.Parse(payload);

        Assert.Equal(1024 * 1024, LaunchMaterial.MaxBytes);
        Assert.Equal(Encoding.UTF8.GetBytes(pki.ServerCertPem), material.CertPem);
        Assert.Equal(Encoding.UTF8.GetBytes(pki.ServerKeyPem), material.KeyPem);
        Assert.True(material.Token.Authorizes($"Bearer {Token}"));
    }

    [Fact]
    public void ParseRejectsTruncatedLengthPrefixForEachBlock()
    {
        using TestPki pki = TestPki.Generate();
        byte[][] blocks = Blocks(pki, Token);
        byte[] payload = Payload(blocks);
        for (int index = 0; index < blocks.Length; index++)
        {
            for (int prefixBytes = 0; prefixBytes < 4; prefixBytes++)
            {
                int cut = BlockOffset(blocks, index) + prefixBytes;
                Assert.Throws<GrpcConfigException>(
                    () => LaunchMaterial.Parse(payload[..cut]));
            }
        }
    }

    [Fact]
    public void ParseRejectsTruncatedBodyForEachBlock()
    {
        using TestPki pki = TestPki.Generate();
        byte[][] blocks = Blocks(pki, Token);
        byte[] payload = Payload(blocks);
        for (int index = 0; index < blocks.Length; index++)
        {
            int cut = BlockOffset(blocks, index) + 4 + blocks[index].Length - 1;
            Assert.Throws<GrpcConfigException>(
                () => LaunchMaterial.Parse(payload[..cut]));
        }
    }

    [Fact]
    public void ParseRejectsTrailingBytes()
    {
        using TestPki pki = TestPki.Generate();
        byte[] payload = Payload(Blocks(pki, Token)).Append((byte)'x').ToArray();
        Assert.Throws<GrpcConfigException>(() => LaunchMaterial.Parse(payload));
    }

    [Fact]
    public void ParseRejectsZeroLengthBlockForEachBlock()
    {
        using TestPki pki = TestPki.Generate();
        for (int index = 0; index < 3; index++)
        {
            byte[][] blocks = Blocks(pki, Token);
            blocks[index] = Array.Empty<byte>();
            Assert.Throws<GrpcConfigException>(
                () => LaunchMaterial.Parse(Payload(blocks)));
        }
    }

    [Fact]
    public void ParseRejectsEmptyInput()
    {
        Assert.Throws<GrpcConfigException>(
            () => LaunchMaterial.Parse(Array.Empty<byte>()));
    }

    [Fact]
    public void ParseRejectsOversizedLengthPrefix()
    {
        foreach (uint length in new[] { uint.MaxValue, (uint)LaunchMaterial.MaxBytes + 1 })
        {
            byte[] prefix = Prefix(length);
            Assert.Throws<GrpcConfigException>(() => LaunchMaterial.Parse(prefix));
        }
    }

    [Fact]
    public void ParseRejectsLengthExceedingRemainingBytes()
    {
        Assert.Throws<GrpcConfigException>(
            () => LaunchMaterial.Parse(Prefix((uint)LaunchMaterial.MaxBytes)));
    }

    [Fact]
    public void ParseRejectsEncryptedKey()
    {
        using TestPki pki = TestPki.Generate();
        string encrypted = pki.ServerKeyPem
            .Replace("BEGIN PRIVATE KEY", "BEGIN ENCRYPTED PRIVATE KEY")
            .Replace("END PRIVATE KEY", "END ENCRYPTED PRIVATE KEY");
        Assert.Throws<GrpcConfigException>(() => LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes(pki.ServerCertPem),
            Encoding.UTF8.GetBytes(encrypted),
            Encoding.UTF8.GetBytes(Token))));
    }

    [Fact]
    public void ParseRejectsMalformedPem()
    {
        using TestPki pki = TestPki.Generate();
        Assert.Throws<GrpcConfigException>(() => LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes("not a certificate"),
            Encoding.UTF8.GetBytes(pki.ServerKeyPem),
            Encoding.UTF8.GetBytes(Token))));
        Assert.Throws<GrpcConfigException>(() => LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes(pki.ServerCertPem),
            Encoding.UTF8.GetBytes("not a key"),
            Encoding.UTF8.GetBytes(Token))));
    }

    [Fact]
    public void ParseRejectsMismatchedKey()
    {
        using TestPki certificate = TestPki.Generate();
        using TestPki other = TestPki.Generate();
        Assert.Throws<GrpcConfigException>(() => LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes(certificate.ServerCertPem),
            Encoding.UTF8.GetBytes(other.ServerKeyPem),
            Encoding.UTF8.GetBytes(Token))));

        using TestChainPki chain = TestChainPki.Generate();
        Assert.Throws<GrpcConfigException>(() => LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes(chain.ServerChainPem),
            Encoding.UTF8.GetBytes(chain.IntermediateKey.ExportPkcs8PrivateKeyPem()),
            Encoding.UTF8.GetBytes(Token))));
    }

    [Fact]
    public void ParseAcceptsLeafFirstChain()
    {
        using TestChainPki chain = TestChainPki.Generate();
        using LaunchMaterial material = LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes(chain.ServerChainPem),
            Encoding.UTF8.GetBytes(chain.ServerKeyPem),
            Encoding.UTF8.GetBytes(Token)));
        Assert.Equal(Encoding.UTF8.GetBytes(chain.ServerChainPem), material.CertPem);
    }

    [Fact]
    public void ParseAcceptsPkcs1AndSec1Keys()
    {
        using TestPki pki = TestPki.Generate();
        string pkcs1 = pki.ServerKey.ExportRSAPrivateKeyPem();
        using LaunchMaterial rsa = LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes(pki.ServerCertPem),
            Encoding.UTF8.GetBytes(pkcs1),
            Encoding.UTF8.GetBytes(Token)));
        Assert.Equal(Encoding.UTF8.GetBytes(pkcs1), rsa.KeyPem);

        using ECDsa ec = ECDsa.Create(ECCurve.NamedCurves.nistP256);
        var request = new CertificateRequest(
            "CN=localhost", ec, HashAlgorithmName.SHA256);
        var san = new SubjectAlternativeNameBuilder();
        san.AddDnsName("localhost");
        request.CertificateExtensions.Add(san.Build());
        request.CertificateExtensions.Add(
            new X509BasicConstraintsExtension(false, false, 0, true));
        request.CertificateExtensions.Add(
            new X509EnhancedKeyUsageExtension(
                new OidCollection { new Oid("1.3.6.1.5.5.7.3.1") }, false));
        using X509Certificate2 certificate = request.CreateSelfSigned(
            DateTimeOffset.UtcNow.AddMinutes(-5),
            DateTimeOffset.UtcNow.AddHours(1));
        string sec1 = ec.ExportECPrivateKeyPem();
        using LaunchMaterial ecdsa = LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes(certificate.ExportCertificatePem()),
            Encoding.UTF8.GetBytes(sec1),
            Encoding.UTF8.GetBytes(Token)));
        Assert.Equal(Encoding.UTF8.GetBytes(sec1), ecdsa.KeyPem);
    }

    [Fact]
    public void ParseTrimsTheToken()
    {
        using TestPki pki = TestPki.Generate();
        using LaunchMaterial trimmed = LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes(pki.ServerCertPem),
            Encoding.UTF8.GetBytes(pki.ServerKeyPem),
            Encoding.ASCII.GetBytes("  launch-material-token\r\n")));
        Assert.True(trimmed.Token.Authorizes("Bearer launch-material-token"));
        Assert.False(trimmed.Token.Authorizes("Bearer   launch-material-token\r\n"));

        using LaunchMaterial spaced = LaunchMaterial.Parse(Payload(
            Encoding.UTF8.GetBytes(pki.ServerCertPem),
            Encoding.UTF8.GetBytes(pki.ServerKeyPem),
            Encoding.ASCII.GetBytes("two words")));
        Assert.True(spaced.Token.Authorizes("Bearer two words"));
    }

    [Fact]
    public void ParseRejectsIllegalTokens()
    {
        using TestPki pki = TestPki.Generate();
        byte[][] tokens =
        {
            new byte[] { (byte)'a', 0x80 },
            Encoding.ASCII.GetBytes("a\rb"),
            Encoding.ASCII.GetBytes("a\0b"),
            Array.Empty<byte>(),
            Encoding.ASCII.GetBytes("   "),
        };
        foreach (byte[] token in tokens)
        {
            Assert.Throws<GrpcConfigException>(() => LaunchMaterial.Parse(Payload(
                Encoding.UTF8.GetBytes(pki.ServerCertPem),
                Encoding.UTF8.GetBytes(pki.ServerKeyPem),
                token)));
        }
    }

    [Fact]
    public void ParseErrorsContainNoSecret()
    {
        using TestPki certificate = TestPki.Generate();
        using TestPki other = TestPki.Generate();
        const string secret = "s3cret-token-sentinel";
        GrpcConfigException error = Assert.Throws<GrpcConfigException>(
            () => LaunchMaterial.Parse(Payload(
                Encoding.UTF8.GetBytes(certificate.ServerCertPem),
                Encoding.UTF8.GetBytes(other.ServerKeyPem),
                Encoding.UTF8.GetBytes(secret))));
        Assert.Contains("launch material", error.Message);
        Assert.DoesNotContain(secret, error.Message);
        string fragment = KeyFragment(other.ServerKeyPem);
        Assert.False(string.IsNullOrEmpty(fragment));
        Assert.DoesNotContain(fragment, error.Message);
    }

    [Fact]
    public void ReadEnforcesTheCapAndReadsToEnd()
    {
        using TestPki pki = TestPki.Generate();
        using var stream = new MemoryStream(Payload(Blocks(pki, Token)));
        using LaunchMaterial material = LaunchMaterial.Read(stream);
        Assert.True(material.Token.Authorizes($"Bearer {Token}"));

        using var oversized = new MemoryStream(new byte[LaunchMaterial.MaxBytes + 1]);
        Assert.Throws<GrpcConfigException>(() => LaunchMaterial.Read(oversized));
        Assert.Throws<GrpcConfigException>(
            () => LaunchMaterial.Parse(new byte[LaunchMaterial.MaxBytes + 1]));
    }

    [Fact]
    public void DisposeZeroizesTheKeyBuffer()
    {
        using TestPki pki = TestPki.Generate();
        LaunchMaterial material = LaunchMaterial.Parse(Payload(Blocks(pki, Token)));
        byte[] key = material.KeyPem;
        material.Dispose();
        Assert.All(key, value => Assert.Equal((byte)0, value));
    }

    [Fact]
    public void OptionsAcceptTheBareFlagAndRejectFileFlags()
    {
        GrpcOptions options = GrpcOptions.Parse(new[] { "--launch-material-stdin" });
        Assert.True(options.LaunchMaterialStdin);
        Assert.Null(options.TlsCertPath);
        Assert.Null(options.TlsKeyPath);
        Assert.Null(options.ClientCaPath);
        Assert.Null(options.TokenFilePath);
        Assert.Equal(8443, options.Bind.Port);

        GrpcOptions bound = GrpcOptions.Parse(
            new[] { "--launch-material-stdin", "--bind", "127.0.0.1:0" });
        Assert.Equal(0, bound.Bind.Port);

        foreach (string flag in new[]
                 {
                     "--tls-cert", "--tls-key", "--token-file", "--client-ca",
                 })
        {
            GrpcUsageException error = Assert.Throws<GrpcUsageException>(
                () => GrpcOptions.Parse(
                    new[] { "--launch-material-stdin", flag, "value" }));
            Assert.Contains("--launch-material-stdin", error.Message);
            Assert.Contains("cannot be combined", error.Message);
        }

        GrpcUsageException value = Assert.Throws<GrpcUsageException>(
            () => GrpcOptions.Parse(new[] { "--launch-material-stdin", "value" }));
        Assert.Contains("unknown flag", value.Message);
    }

    [Fact]
    public async Task ServerStartsFromStreamMaterialAndAcceptsOneTokenAuthenticatedHello()
    {
        using TestPki pki = TestPki.Generate();
        byte[] payload = Payload(
            Encoding.UTF8.GetBytes(pki.ServerCertPem),
            Encoding.UTF8.GetBytes(pki.ServerKeyPem),
            Encoding.UTF8.GetBytes(Token));
        using var stream = new MemoryStream(payload);
        using LaunchMaterial material = LaunchMaterial.Read(stream);
        using var config = new GrpcServerConfig
        {
            Bind = new IPEndPoint(IPAddress.Loopback, 0),
            Tls = new TlsIdentity(material.CertPem, material.KeyPem, null),
            Token = material.Token,
            IdleTimeout = TimeSpan.Zero,
        };
        using GrpcBoundServer bound = GrpcBoundServer.Bind(
            config, new TestSessionFactory());
        using TestConnection connection = GrpcTestSupport.Connect(bound, pki);

        Response hello = await GrpcTestSupport.Call(
            connection.Client, GrpcTestSupport.Hello(1), Token);
        Assert.Equal("test-session-1", hello.Hello.Implementation);

        await Assert.ThrowsAsync<RpcException>(
            () => GrpcTestSupport.Call(
                connection.Client, GrpcTestSupport.Hello(2), null));
    }

    private static byte[][] Blocks(TestPki pki, string token)
    {
        return new[]
        {
            Encoding.UTF8.GetBytes(pki.ServerCertPem),
            Encoding.UTF8.GetBytes(pki.ServerKeyPem),
            Encoding.UTF8.GetBytes(token),
        };
    }

    private static byte[] Payload(params byte[][] blocks)
    {
        using var buffer = new MemoryStream();
        foreach (byte[] block in blocks)
        {
            buffer.Write(Prefix((uint)block.Length));
            buffer.Write(block);
        }
        return buffer.ToArray();
    }

    private static byte[] Prefix(uint length)
    {
        return new[]
        {
            (byte)length,
            (byte)(length >> 8),
            (byte)(length >> 16),
            (byte)(length >> 24),
        };
    }

    private static int BlockOffset(byte[][] blocks, int index)
    {
        int offset = 0;
        for (int i = 0; i < index; i++)
        {
            offset += 4 + blocks[i].Length;
        }
        return offset;
    }

    private static string KeyFragment(string keyPem)
    {
        string body = keyPem.Split('\n').ElementAtOrDefault(1) ?? string.Empty;
        return body.Length <= 24 ? body : body[..24];
    }
}
