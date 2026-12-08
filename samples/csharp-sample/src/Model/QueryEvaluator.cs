using System.Collections.Generic;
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
                QueryKind.Empty or QueryKind.NonQuery or QueryKind.NoRows => new List<DataRow>(),
                QueryKind.CustomerIds => CustomerIdRows(),
                QueryKind.CustomerNames => NameRows(),
                QueryKind.CustomerNameById => CustomerNameByIdRows(spec.CustomerId),
                QueryKind.CustomerIdAndName => CustomerIdNameRows(),
                QueryKind.NullableValue => new List<DataRow> { DataRow.Of(DataCell.Null) },
                QueryKind.NullableValues => data.Customers
                    .OrderBy(customer => customer.CustomerId)
                    .Select(_ => DataRow.Of(DataCell.Null))
                    .ToList(),
                QueryKind.CustomerTypes => CustomerTypeRows(),
                QueryKind.OrderTypes => OrderTypeRows(),
                QueryKind.OrderRevenues => OrderRevenueRows(),
                QueryKind.CountryRevenue => CountryRevenueRows(),
                QueryKind.CreditLimits => SingleCustomerColumn(customer => DataCell.FromDecimal(customer.CreditLimit)),
                QueryKind.Ratings => SingleCustomerColumn(customer => DataCell.FromDouble(customer.Rating)),
                QueryKind.ActiveFlags => SingleCustomerColumn(customer => DataCell.FromBit(customer.Active)),
                QueryKind.CreatedAtValues => SingleCustomerColumn(customer => DataCell.FromTimestamp(customer.CreatedAt)),
                QueryKind.Countries => SingleCustomerColumn(customer => DataCell.FromText(customer.Country)),
                QueryKind.CustomerMetadata => CustomerMetadataRows(),
                _ => new List<DataRow>(),
            };
            return new QuerySelection(spec.Schema, rows);
        }

        private List<DataRow> SingleCustomerColumn(System.Func<Customer, DataCell> cell)
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(cell(customer)))
                .ToList();
        }

        private List<DataRow> CustomerMetadataRows()
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(
                    DataCell.FromTimestamp(customer.CreatedAt),
                    DataCell.FromBit(customer.Active),
                    DataCell.FromDouble(customer.Rating)))
                .ToList();
        }

        private List<DataRow> CustomerIdRows()
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(DataCell.FromInteger(customer.CustomerId)))
                .ToList();
        }

        private List<DataRow> NameRows()
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(DataCell.FromText(customer.Name)))
                .ToList();
        }

        private List<DataRow> CustomerNameByIdRows(long? id)
        {
            if (id is null)
            {
                return new List<DataRow>();
            }
            return data.Customers
                .Where(customer => customer.CustomerId == id.Value)
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(DataCell.FromText(customer.Name)))
                .ToList();
        }

        private List<DataRow> CustomerIdNameRows()
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(
                    DataCell.FromInteger(customer.CustomerId),
                    DataCell.FromText(customer.Name)))
                .ToList();
        }

        private List<DataRow> CustomerTypeRows()
        {
            return data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(
                    DataCell.FromInteger(customer.CustomerId),
                    DataCell.FromText(customer.Name),
                    DataCell.FromText(customer.Country),
                    DataCell.FromTimestamp(customer.CreatedAt),
                    DataCell.FromDecimal(customer.CreditLimit),
                    DataCell.FromBit(customer.Active),
                    DataCell.FromDouble(customer.Rating)))
                .ToList();
        }

        private List<DataRow> OrderTypeRows()
        {
            return data.Orders
                .OrderBy(order => order.OrderId)
                .Select(order => Row(
                    DataCell.FromInteger(order.OrderId),
                    DataCell.FromInteger(order.CustomerId),
                    DataCell.FromDecimal(order.Revenue),
                    DataCell.FromTimestamp(order.OrderTs),
                    DataCell.FromDouble(order.DiscountRate),
                    DataCell.FromInteger(order.Quantity),
                    DataCell.FromBit(order.Paid)))
                .ToList();
        }

        private List<DataRow> OrderRevenueRows()
        {
            return data.Orders
                .OrderBy(order => order.OrderId)
                .Select(order => Row(DataCell.FromDecimal(order.Revenue)))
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
                totals[customer.Country] = total + order.Revenue.Unscaled;
            }
            return totals
                .Select(entry => Row(
                    DataCell.FromText(entry.Key),
                    DataCell.FromDecimal(new DecimalValue(entry.Value, 2))))
                .ToList();
        }

        private static DataRow Row(params DataCell[] cells)
        {
            return new DataRow(cells);
        }
    }
}
