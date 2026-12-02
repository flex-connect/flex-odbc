namespace FlexOdbc.Sidecar.CSharp.Model
{
    public sealed class Order
    {
        public long OrderId { get; init; }
        public long CustomerId { get; init; }

        /// <summary>Revenue as an exact decimal at scale 2, so sums are exact.</summary>
        public DecimalValue Revenue { get; init; } = new(0, 2);

        public TimestampValue OrderTs { get; init; } = new(0, 0, 0, 0, 0, 0, 0);

        public double DiscountRate { get; init; }
        public long Quantity { get; init; }
        public bool Paid { get; init; }
    }
}
