using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>The fixture data loaded at startup.</summary>
    public sealed class SampleData
    {
        public IReadOnlyList<Customer> Customers { get; init; } = new List<Customer>();
        public IReadOnlyList<Order> Orders { get; init; } = new List<Order>();
    }
}
