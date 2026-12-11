using System;
using FlexOdbc.Sidecar.CSharp.Model;

namespace FlexOdbc.Sidecar.CSharp.Backend;

/// <summary>One open data-source connection: it opens forward row readers.</summary>
internal interface IBackendConnection : IDisposable
{
    string ServerVersion { get; }

    /// <summary>Execute a query and return its forward row reader.</summary>
    IRowReader Execute(string query);
}
