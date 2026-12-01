namespace FlexOdbc.Sidecar.CSharp.Model
{
    public sealed class Order
    {
        public ulong OrderId { get; init; }
        public ulong CustomerId { get; init; }

        /// <summary>Revenue in cents, so sums are exact.</summary>
        public long RevenueCents { get; init; }

        /// <summary>ISO-8601 UTC timestamp (YYYY-MM-DDTHH:MM:SSZ).</summary>
        public string OrderTs { get; init; } = string.Empty;

        public double DiscountRate { get; init; }
        public long Quantity { get; init; }
        public bool Paid { get; init; }
    }
}
