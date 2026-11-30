using FlexConnect.Odbc.Proto;
using Google.Protobuf;
using System.Data.Odbc; // For local SQL server connection

namespace FlexOdbc.Sidecar.CSharp
{
    class Program
    {
        // Must match the host's MAX_FRAME_BYTES.
        private const uint MaxFrameBytes = 64 * 1024 * 1024;

        static void Main(string[] args)
        {
            // stdout carries the framed protobuf stream, so every diagnostic
            // message must go to stderr.
            Console.Error.WriteLine("C# Sidecar started. Waiting for commands...");

            using (var stdin = Console.OpenStandardInput())
            using (var stdout = Console.OpenStandardOutput())
            {
                while (true)
                {
                    byte[] lengthBytes = new byte[4];
                    try
                    {
                        // Stream.Read may return fewer bytes than requested;
                        // ReadExactly loops until the buffer is full.
                        stdin.ReadExactly(lengthBytes, 0, 4);
                    }
                    catch (EndOfStreamException)
                    {
                        Console.Error.WriteLine("Parent process disconnected. Exiting.");
                        break;
                    }

                    uint messageLength = BitConverter.ToUInt32(lengthBytes, 0);
                    if (messageLength > MaxFrameBytes)
                    {
                        Console.Error.WriteLine($"Frame of {messageLength} bytes exceeds the limit. Exiting.");
                        break;
                    }

                    byte[] messageBytes = new byte[messageLength];
                    if (messageLength > 0)
                    {
                        try
                        {
                            stdin.ReadExactly(messageBytes, 0, (int)messageLength);
                        }
                        catch (EndOfStreamException)
                        {
                            Console.Error.WriteLine("Unexpected end of stream in the payload.");
                            break;
                        }
                    }

                    // There is no message envelope. The protocol is ordered and
                    // DisconnectRequest{} encodes to zero bytes, so an empty
                    // frame is a disconnect; anything else is a connect.
                    if (messageLength == 0)
                    {
                        Console.Error.WriteLine("Received DisconnectRequest.");
                        SendProtobufMessage(stdout, new DisconnectResponse { Success = true });
                        break;
                    }

                    DriverConnectRequest connectRequest;
                    try
                    {
                        connectRequest = DriverConnectRequest.Parser.ParseFrom(messageBytes);
                    }
                    catch (InvalidProtocolBufferException)
                    {
                        Console.Error.WriteLine("Received unknown Protobuf message type. Exiting.");
                        break;
                    }

                    Console.Error.WriteLine($"Received DriverConnectRequest: {connectRequest.ConnectionString}");
                    SendProtobufMessage(stdout, HandleDriverConnect(connectRequest));
                }
            }
        }

        static DriverConnectResponse HandleDriverConnect(DriverConnectRequest request)
        {
            try
            {
                using (OdbcConnection connection = new OdbcConnection(request.ConnectionString))
                {
                    connection.Open();
                    return new DriverConnectResponse
                    {
                        Success = true,
                        SqlState = "00000", // Success
                        ErrorMessage = "Connection successful."
                    };
                }
            }
            catch (OdbcException ex)
            {
                // Get SQLState from the first OdbcError, or default to a general error
                string sqlState = "HY000";
                if (ex.Errors.Count > 0)
                {
                    sqlState = ex.Errors[0].SQLState;
                }
                return new DriverConnectResponse
                {
                    Success = false,
                    SqlState = sqlState,
                    ErrorMessage = ex.Message
                };
            }
            catch (Exception ex)
            {
                return new DriverConnectResponse
                {
                    Success = false,
                    SqlState = "HY000", // General Error
                    ErrorMessage = ex.Message
                };
            }
        }

        static void SendProtobufMessage(Stream outputStream, IMessage message)
        {
            byte[] serializedMessage = message.ToByteArray();
            uint messageLength = (uint)serializedMessage.Length;

            // Write the length prefix and the payload together: the host reads
            // one frame at a time from a stream.
            byte[] lengthBytes = BitConverter.GetBytes(messageLength);
            outputStream.Write(lengthBytes, 0, 4);
            outputStream.Write(serializedMessage, 0, serializedMessage.Length);
            outputStream.Flush();
        }
    }
}
