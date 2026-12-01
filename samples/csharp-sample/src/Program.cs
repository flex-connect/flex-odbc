using FlexConnect.Odbc.Proto;
using Google.Protobuf;
using System.Buffers.Binary;

namespace FlexOdbc.Sidecar.CSharp
{
    internal static class Program
    {
        private const uint MaxFrameBytes = 64 * 1024 * 1024;

        private static int Main(string[] args)
        {
            ISidecarBackend backend;
            try
            {
                backend = args.Contains("--odbc")
                    ? new OdbcBackend()
                    : CsvBackend.LoadFromEnvironment();
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine($"C# sidecar: {ex.Message}");
                return 1;
            }

            Console.Error.WriteLine("C# sidecar started. Waiting for commands...");
            try
            {
                using var input = Console.OpenStandardInput();
                using var output = Console.OpenStandardOutput();

                while (true)
                {
                    byte[]? frame = ReadFrame(input);
                    if (frame is null)
                    {
                        break;
                    }

                    Request request;
                    try
                    {
                        request = Request.Parser.ParseFrom(frame);
                    }
                    catch (InvalidProtocolBufferException ex)
                    {
                        Console.Error.WriteLine($"Could not decode the request: {ex.Message}");
                        break;
                    }

                    Response response = SidecarServer.Handle(request, backend, out bool close);
                    WriteFrame(output, response);
                    if (close)
                    {
                        break;
                    }
                }
            }
            finally
            {
                if (backend is IDisposable disposable)
                {
                    disposable.Dispose();
                }
            }

            Console.Error.WriteLine("C# sidecar exiting.");
            return 0;
        }

        private static byte[]? ReadFrame(Stream input)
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

        private static void WriteFrame(Stream output, IMessage message)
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
