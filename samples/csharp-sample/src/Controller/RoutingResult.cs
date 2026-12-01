using FlexConnect.Odbc.Proto;

namespace FlexOdbc.Sidecar.CSharp.Controller
{
    /// <summary>A routed response and whether the server should stop serving.</summary>
    internal sealed record RoutingResult(Response Response, bool Close);
}
