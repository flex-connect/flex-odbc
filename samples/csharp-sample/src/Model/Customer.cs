namespace FlexOdbc.Sidecar.CSharp.Model
{
    public sealed class Customer
    {
        public ulong CustomerId { get; init; }
        public string Name { get; init; } = string.Empty;
        public string Country { get; init; } = string.Empty;

        /// <summary>ISO-8601 UTC timestamp (YYYY-MM-DDTHH:MM:SSZ).</summary>
        public string CreatedAt { get; init; } = string.Empty;

        public double CreditLimit { get; init; }
        public bool Active { get; init; }
        public double Rating { get; init; }
    }
}
