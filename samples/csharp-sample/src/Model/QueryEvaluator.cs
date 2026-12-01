using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>Applies a query spec to the loaded fixture data.</summary>
    public sealed class QueryEvaluator
    {
        private readonly SampleData data;

        public QueryEvaluator(SampleData data)
        {
            this.data = data;
        }

        public QuerySelection Evaluate(QuerySpec spec)
        {
            IReadOnlyList<DataRow> rows = spec.Kind switch
            {
                QueryKind.Empty or QueryKind.NoRows => new List<DataRow>(),
                QueryKind.CustomerIds => CustomerIdRows(),
                QueryKind.CustomerNames => NameRows(),
                QueryKind.CustomerIdAndName => CustomerIdNameRows(),
                QueryKind.NullableValue => new List<DataRow> { DataRow.Of(DataCell.Null) },
                QueryKind.CustomerTypes => CustomerTypeRows(),
                QueryKind.OrderTypes => OrderTypeRows(),
                QueryKind.CountryRevenue => CountryRevenueRows(),
                _ => new List<DataRow>(),
            };
            return new QuerySelection(spec.Schema, rows);
        }

        private List<DataRow> CustomerIdRows()
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => TextRow(customer.CustomerId.ToString(CultureInfo.InvariantCulture)))
                .ToList();
        }

        private List<DataRow> NameRows()
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => TextRow(customer.Name))
                .ToList();
        }

        private List<DataRow> CustomerIdNameRows()
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => TextRow(
                    customer.CustomerId.ToString(CultureInfo.InvariantCulture),
                    customer.Name))
                .ToList();
        }

        private List<DataRow> CustomerTypeRows()
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => TextRow(
                    customer.CustomerId.ToString(CultureInfo.InvariantCulture),
                    customer.Name,
                    customer.Country,
                    customer.CreatedAt,
                    customer.CreditLimit.ToString("0.00", CultureInfo.InvariantCulture),
                    customer.Active ? "true" : "false",
                    customer.Rating.ToString(CultureInfo.InvariantCulture)))
                .ToList();
        }

        private List<DataRow> OrderTypeRows()
        {
            return data.Orders
                .OrderBy(order => order.OrderId)
                .Select(order => TextRow(
                    order.OrderId.ToString(CultureInfo.InvariantCulture),
                    order.CustomerId.ToString(CultureInfo.InvariantCulture),
                    Money.FormatCents(order.RevenueCents),
                    order.OrderTs,
                    order.DiscountRate.ToString(CultureInfo.InvariantCulture),
                    order.Quantity.ToString(CultureInfo.InvariantCulture),
                    order.Paid ? "true" : "false"))
                .ToList();
        }

        private List<DataRow> CountryRevenueRows()
        {
            var totals = new SortedDictionary<string, long>(System.StringComparer.Ordinal);
            foreach (Order order in data.Orders)
            {
                Customer? customer = data.Customers.FirstOrDefault(
                    candidate => candidate.CustomerId == order.CustomerId);
                if (customer is null)
                {
                    continue;
                }
                totals.TryGetValue(customer.Country, out long total);
                totals[customer.Country] = total + order.RevenueCents;
            }
            return totals
                .Select(entry => TextRow(entry.Key, Money.FormatCents(entry.Value)))
                .ToList();
        }

        private static DataRow TextRow(params string[] values)
        {
            var cells = new DataCell[values.Length];
            for (int index = 0; index < values.Length; index++)
            {
                cells[index] = DataCell.FromText(values[index]);
            }
            return new DataRow(cells);
        }
    }
}
