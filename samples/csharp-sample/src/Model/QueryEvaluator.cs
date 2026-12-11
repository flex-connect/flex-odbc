using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>Applies a query spec to the loaded fixture data.</summary>
public sealed class QueryEvaluator
{
    private readonly SampleData data;

    public QueryEvaluator(SampleData data)
    {
        this.data = data;
    }

    /// <summary>
    /// Apply <paramref name="spec"/>, observing <paramref name="token"/>
    /// before every scanned source row. <c>null</c> means the call was
    /// cancelled before the rows were complete.
    /// </summary>
    public QuerySelection? Evaluate(QuerySpec spec, ICancelToken token)
    {
        IReadOnlyList<DataRow>? rows = spec.Kind switch
        {
            QueryKind.Empty or QueryKind.NonQuery or QueryKind.NoRows => new List<DataRow>(),
            QueryKind.CustomerIds => CustomerIdRows(token),
            QueryKind.CustomerNames => NameRows(token),
            QueryKind.CustomerNameById => CustomerNameByIdRows(spec.CustomerId, token),
            QueryKind.CustomerIdAndName => CustomerIdNameRows(token),
            QueryKind.CustomerIdsFirstTwo => CustomerIdRows(token)?.Take(2).ToList(),
            QueryKind.CustomerIdNameFirstTwo => CustomerIdNameRows(token)?.Take(2).ToList(),
            QueryKind.OrderIdsFirstThree => OrderTypeRows(token)?
                .Take(3)
                .Select(row => new DataRow(row.Cells.Take(1).ToList()))
                .ToList(),
            QueryKind.OrderIdsCustomersRevenueFirstThree => OrderTypeRows(token)?
                .Take(3)
                .Select(row => new DataRow(row.Cells.Take(3).ToList()))
                .ToList(),
            QueryKind.NullableValue => new List<DataRow> { DataRow.Of(DataCell.Null) },
            QueryKind.NullableValues => Scan(
                token,
                data.Customers
                    .OrderBy(customer => customer.CustomerId)
                    .Select(_ => DataRow.Of(DataCell.Null))),
            QueryKind.UnnamedExpression => new List<DataRow> { Row(DataCell.FromInteger(2)) },
            QueryKind.CustomerTypes => CustomerTypeRows(token),
            QueryKind.OrderTypes => OrderTypeRows(token),
            QueryKind.OrderRevenues => OrderRevenueRows(token),
            QueryKind.CountryRevenue => CountryRevenueRows(token),
            QueryKind.CreditLimits => SingleCustomerColumn(customer => DataCell.FromDecimal(customer.CreditLimit), token),
            QueryKind.Ratings => SingleCustomerColumn(customer => DataCell.FromDouble(customer.Rating), token),
            QueryKind.ActiveFlags => SingleCustomerColumn(customer => DataCell.FromBit(customer.Active), token),
            QueryKind.CreatedAtValues => SingleCustomerColumn(customer => DataCell.FromTimestamp(customer.CreatedAt), token),
            QueryKind.Countries => SingleCustomerColumn(customer => DataCell.FromText(customer.Country), token),
            QueryKind.CustomerMetadata => CustomerMetadataRows(token),
            QueryKind.BinaryValue => new List<DataRow>
            {
                Row(DataCell.FromBinary(new byte[] { 0x00, 0x01, 0xff })),
            },
            QueryKind.GuidValue => new List<DataRow> { Row(DataCell.FromBinary(GuidBytes)) },
            QueryKind.NumericText => new List<DataRow> { Row(DataCell.FromText("1234.56")) },
            QueryKind.InvalidNumericText => new List<DataRow> { Row(DataCell.FromText("12x")) },
            QueryKind.DateText => new List<DataRow> { Row(DataCell.FromText("2023-01-15")) },
            QueryKind.TimeText => new List<DataRow> { Row(DataCell.FromText("10:30:00")) },
            QueryKind.TimestampText => new List<DataRow>
            {
                Row(DataCell.FromText("2023-01-15 10:30:00")),
            },
            QueryKind.InvalidTemporalText => new List<DataRow> { Row(DataCell.FromText("2023-13-45")) },
            QueryKind.IntervalOverflowText => new List<DataRow>
            {
                Row(DataCell.FromText("INTERVAL '163' YEAR")),
            },
            QueryKind.IntervalInvalidText => new List<DataRow>
            {
                Row(DataCell.FromText("INTERVAL 'abc' YEAR")),
            },
            QueryKind.IntervalLiterals => new List<DataRow> { IntervalLiteralsRow() },
            _ => new List<DataRow>(),
        };
        return rows is null ? null : new QuerySelection(spec.Schema, rows);
    }

    private List<DataRow>? SingleCustomerColumn(
        System.Func<Customer, DataCell> cell,
        ICancelToken token)
    {
        return Scan(
            token,
            data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(cell(customer))));
    }

    private List<DataRow>? CustomerMetadataRows(ICancelToken token)
    {
        return Scan(
            token,
            data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(
                    DataCell.FromTimestamp(customer.CreatedAt),
                    DataCell.FromBit(customer.Active),
                    DataCell.FromDouble(customer.Rating))));
    }

    private List<DataRow>? CustomerIdRows(ICancelToken token)
    {
        return Scan(
            token,
            data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(DataCell.FromInteger(customer.CustomerId))));
    }

    private List<DataRow>? NameRows(ICancelToken token)
    {
        return Scan(
            token,
            data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(DataCell.FromText(customer.Name))));
    }

    private List<DataRow>? CustomerNameByIdRows(long? id, ICancelToken token)
    {
        if (id is null)
        {
            return new List<DataRow>();
        }
        return Scan(
            token,
            data.Customers
                .Where(customer => customer.CustomerId == id.Value)
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(DataCell.FromText(customer.Name))));
    }

    private List<DataRow>? CustomerIdNameRows(ICancelToken token)
    {
        return Scan(
            token,
            data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(
                    DataCell.FromInteger(customer.CustomerId),
                    DataCell.FromText(customer.Name))));
    }

    private List<DataRow>? CustomerTypeRows(ICancelToken token)
    {
        return Scan(
            token,
            data.Customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => Row(
                    DataCell.FromInteger(customer.CustomerId),
                    DataCell.FromText(customer.Name),
                    DataCell.FromText(customer.Country),
                    DataCell.FromTimestamp(customer.CreatedAt),
                    DataCell.FromDecimal(customer.CreditLimit),
                    DataCell.FromBit(customer.Active),
                    DataCell.FromDouble(customer.Rating))));
    }

    private List<DataRow>? OrderTypeRows(ICancelToken token)
    {
        return Scan(
            token,
            data.Orders
                .OrderBy(order => order.OrderId)
                .Select(order => Row(
                    DataCell.FromInteger(order.OrderId),
                    DataCell.FromInteger(order.CustomerId),
                    DataCell.FromDecimal(order.Revenue),
                    DataCell.FromTimestamp(order.OrderTs),
                    DataCell.FromDouble(order.DiscountRate),
                    DataCell.FromInteger(order.Quantity),
                    DataCell.FromBit(order.Paid))));
    }

    private List<DataRow>? OrderRevenueRows(ICancelToken token)
    {
        return Scan(
            token,
            data.Orders
                .OrderBy(order => order.OrderId)
                .Select(order => Row(DataCell.FromDecimal(order.Revenue))));
    }

    private List<DataRow>? CountryRevenueRows(ICancelToken token)
    {
        var totals = new SortedDictionary<string, long>(System.StringComparer.Ordinal);
        foreach (Order order in data.Orders)
        {
            if (token.IsCancelled)
            {
                return null;
            }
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

    /// <summary>
    /// Collect <paramref name="items"/>, observing
    /// <paramref name="token"/> before each one. <c>null</c> means the call was
    /// cancelled before the scan finished.
    /// </summary>
    private static List<T>? Scan<T>(ICancelToken token, IEnumerable<T> items)
    {
        var collected = new List<T>();
        foreach (T item in items)
        {
            if (token.IsCancelled)
            {
                return null;
            }
            collected.Add(item);
        }
        return collected;
    }

    private static DataRow Row(params DataCell[] cells)
    {
        return new DataRow(cells);
    }

    private static DataRow IntervalLiteralsRow()
    {
        return Row(
            DataCell.FromText("INTERVAL '63' YEAR"),
            DataCell.FromText("INTERVAL '11' MONTH"),
            DataCell.FromText("INTERVAL '63' DAY"),
            DataCell.FromText("INTERVAL '12' HOUR"),
            DataCell.FromText("INTERVAL '39' MINUTE"),
            DataCell.FromText("INTERVAL '59.163' SECOND(3)"),
            DataCell.FromText("INTERVAL '63-11' YEAR TO MONTH"),
            DataCell.FromText("INTERVAL '63 12' DAY TO HOUR"),
            DataCell.FromText("INTERVAL '63 12:39' DAY TO MINUTE"),
            DataCell.FromText("INTERVAL '63 12:39:59.163' DAY TO SECOND(3)"),
            DataCell.FromText("INTERVAL '12:39' HOUR TO MINUTE"),
            DataCell.FromText("INTERVAL '12:39:59.163' HOUR TO SECOND(3)"),
            DataCell.FromText("INTERVAL '39:59.163' MINUTE TO SECOND(3)"));
    }

    /// <summary>The canonical 16 GUID bytes the fixture's `uniqueidentifier` literal names.</summary>
    private static readonly byte[] GuidBytes =
    {
        0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64, 0xff,
    };
}
