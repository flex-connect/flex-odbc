using System;
using System.Buffers.Binary;
using System.IO;
using System.Text.Json;
using FlexOdbc.Sidecar.CSharp.Transport;
using Google.Protobuf;
using Google.Protobuf.Reflection;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class FrameCodecTests
{
    private sealed class VectorCase
    {
        public required byte[]? Payload { get; init; }

        public required byte[] Wire { get; init; }

        public required string Expect { get; init; }
    }

    /// <summary>
    /// Test-local protobuf message whose serialized form is exactly the vector payload.
    /// </summary>
    private sealed class PayloadMessage : IMessage
    {
        private readonly byte[] payload;

        public PayloadMessage(byte[] payload)
        {
            this.payload = payload;
        }

        public MessageDescriptor Descriptor => throw new NotSupportedException();

        public int CalculateSize() => payload.Length;

        public void MergeFrom(CodedInputStream input) => throw new NotSupportedException();

        public void WriteTo(CodedOutputStream output)
        {
            // WriteRawBytes is not public in this Google.Protobuf build;
            // WriteRawTag emits one raw byte, so this writes the payload as-is.
            foreach (byte value in payload)
            {
                output.WriteRawTag(value);
            }
        }
    }

    [Fact]
    public void ConformanceVectorLengthRoundTrips()
    {
        VectorCase vectorCase = ConformanceCase("length");
        Assert.Equal("roundtrip", vectorCase.Expect);

        Assert.Equal(
            vectorCase.Payload,
            FrameCodec.Read(new MemoryStream(vectorCase.Wire)));
        Assert.Equal(vectorCase.Wire, Encode(vectorCase.Payload!));
    }

    [Fact]
    public void ConformanceVectorEndiannessRoundTrips()
    {
        VectorCase vectorCase = ConformanceCase("endianness");
        Assert.Equal("roundtrip", vectorCase.Expect);
        Assert.Equal(256, vectorCase.Payload!.Length);
        Assert.Equal(
            256u,
            BinaryPrimitives.ReadUInt32LittleEndian(vectorCase.Wire.AsSpan(0, 4)));

        Assert.Equal(
            vectorCase.Payload,
            FrameCodec.Read(new MemoryStream(vectorCase.Wire)));
        Assert.Equal(vectorCase.Wire, Encode(vectorCase.Payload));
    }

    [Fact]
    public void ConformanceVectorEmptyFrameIsRejected()
    {
        VectorCase vectorCase = ConformanceCase("empty-frame");
        Assert.Equal("reject-empty", vectorCase.Expect);

        // null is this codec's rejection sentinel; the call must not throw.
        Assert.Null(FrameCodec.Read(new MemoryStream(vectorCase.Wire)));
    }

    [Fact]
    public void ConformanceVectorOversizeIsRejected()
    {
        VectorCase vectorCase = ConformanceCase("64-mib-oversize");
        Assert.Equal("reject-too-large", vectorCase.Expect);

        // null is this codec's rejection sentinel; the call must not throw.
        Assert.Null(FrameCodec.Read(new MemoryStream(vectorCase.Wire)));
    }

    [Fact]
    public void ConformanceVectorTruncatedFrameIsRejected()
    {
        VectorCase vectorCase = ConformanceCase("truncated-frame");
        Assert.Equal("reject-truncated", vectorCase.Expect);

        // null is this codec's rejection sentinel; the call must not throw.
        Assert.Null(FrameCodec.Read(new MemoryStream(vectorCase.Wire)));
    }

    private static byte[] Encode(byte[] payload)
    {
        var stream = new MemoryStream();
        FrameCodec.Write(stream, new PayloadMessage(payload));
        return stream.ToArray();
    }

    private static VectorCase ConformanceCase(string name)
    {
        using JsonDocument document = JsonDocument.Parse(File.ReadAllText(VectorPath()));
        JsonElement root = document.RootElement;
        Assert.Equal(1, root.GetProperty("format").GetInt32());
        foreach (JsonElement element in root.GetProperty("cases").EnumerateArray())
        {
            if (element.GetProperty("name").GetString() == name)
            {
                return new VectorCase
                {
                    Payload = element.TryGetProperty("payload_hex", out JsonElement payload)
                        ? HexBytes(payload.GetString()!)
                        : null,
                    Wire = HexBytes(element.GetProperty("wire_hex").GetString()!),
                    Expect = element.GetProperty("expect").GetString()!,
                };
            }
        }
        throw new InvalidOperationException($"missing vector case {name}");
    }

    private static string VectorPath()
    {
        var directory = new DirectoryInfo(AppContext.BaseDirectory);
        while (directory is not null)
        {
            string candidate = Path.Combine(
                directory.FullName,
                "test-data",
                "frame-conformance-vector.json");
            if (File.Exists(candidate))
            {
                return candidate;
            }
            directory = directory.Parent;
        }
        throw new FileNotFoundException(
            $"frame conformance vector not found above {AppContext.BaseDirectory}");
    }

    private static byte[] HexBytes(string hex)
    {
        if (hex.Length % 2 != 0)
        {
            throw new ArgumentException("hex has an odd number of digits", nameof(hex));
        }
        var bytes = new byte[hex.Length / 2];
        for (int i = 0; i < bytes.Length; i++)
        {
            bytes[i] = Convert.ToByte(hex.Substring(2 * i, 2), 16);
        }
        return bytes;
    }
}
