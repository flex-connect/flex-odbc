namespace FlexOdbc.Sidecar.CSharp.Model
{
    public sealed class Customer
    {
        public long CustomerId { get; init; }
        public string Name { get; init; } = string.Empty;
        public string Country { get; init; } = string.Empty;

        public TimestampValue CreatedAt { get; init; } = new(0, 0, 0, 0, 0, 0, 0);

        public DecimalValue CreditLimit { get; init; } = new(0, 2);

        public bool Active { get; init; }
        public double Rating { get; init; }
    }
}
