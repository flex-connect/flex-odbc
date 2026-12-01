using System;
using System.IO;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Controller;
using FlexOdbc.Sidecar.CSharp.Transport;
using Google.Protobuf;

namespace FlexOdbc.Sidecar.CSharp.Server
{
    /// <summary>Reads frames, routes requests, and writes responses until close or EOF.</summary>
    internal static class SidecarServer
    {
        public static void Serve(Stream input, Stream output, ISidecarBackend backend)
        {
            while (true)
            {
                byte[]? frame = FrameCodec.Read(input);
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

                RoutingResult result = RequestRouter.Route(request, backend);
                FrameCodec.Write(output, result.Response);
                if (result.Close)
                {
                    break;
                }
            }
        }
    }
}
