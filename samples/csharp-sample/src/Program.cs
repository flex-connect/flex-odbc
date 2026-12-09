using System;
using FlexOdbc.Sidecar.CSharp.Server;

namespace FlexOdbc.Sidecar.CSharp;

/// <summary>Composition root: run the gRPC server.</summary>
internal static class Program
{
    private static int Main(string[] args)
    {
        return GrpcMode.Run(args);
    }
}
