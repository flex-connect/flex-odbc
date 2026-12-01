using System;
using System.Buffers.Binary;
using System.IO;
using Google.Protobuf;

namespace FlexOdbc.Sidecar.CSharp.Transport
{
    /// <summary>Encodes and decodes length-prefixed frames.</summary>
    internal static class FrameCodec
    {
        /// <summary>Must match the host's frame limit.</summary>
        private const uint MaxFrameBytes = 64 * 1024 * 1024;

        /// <summary>Read one frame; <c>null</c> means the host closed the pipe.</summary>
        public static byte[]? Read(Stream input)
        {
            var lengthBytes = new byte[4];
            try
            {
                input.ReadExactly(lengthBytes);
            }
            catch (EndOfStreamException)
            {
                return null;
            }

            uint length = BinaryPrimitives.ReadUInt32LittleEndian(lengthBytes);
            if (length == 0 || length > MaxFrameBytes)
            {
                Console.Error.WriteLine($"Invalid frame length: {length}");
                return null;
            }

            var payload = new byte[length];
            try
            {
                input.ReadExactly(payload);
            }
            catch (EndOfStreamException)
            {
                Console.Error.WriteLine("Unexpected end of stream in the payload.");
                return null;
            }
            return payload;
        }

        /// <summary>Write one frame.</summary>
        public static void Write(Stream output, IMessage message)
        {
            byte[] payload = message.ToByteArray();
            var prefix = new byte[4];
            BinaryPrimitives.WriteUInt32LittleEndian(prefix, (uint)payload.Length);
            output.Write(prefix);
            output.Write(payload);
            output.Flush();
        }
    }
}
