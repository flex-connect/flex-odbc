using System;
using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// Builds one bounded page of the <c>customer_types</c> query from the fixture
/// customers, scanning every source row to observe cancellation without
/// retaining the whole result.
/// </summary>
public sealed class CustomerTypesPageProvider : IPageProvider
{
    private readonly SampleData data;

    public CustomerTypesPageProvider(SampleData data)
    {
        this.data = data;
    }

    public int RowCount => data.Customers.Count;

    public DataPage? FetchPage(int start, int size, ICancelToken token)
    {
        List<Customer> customers = data.Customers
            .OrderBy(customer => customer.CustomerId)
            .ToList();
        int total = customers.Count;
        int end = Math.Min(start + size, total);
        var rows = new List<DataRow>();
        for (int index = 0; index < total; index++)
        {
            if (token.IsCancelled)
            {
                return null;
            }
            if (index >= start && index < end)
            {
                rows.Add(BuildRow(customers[index]));
            }
        }
        if (token.IsCancelled)
        {
            return null;
        }
        bool hasMore = start + rows.Count < total;
        return new DataPage(rows, hasMore);
    }

    public DataRow? Row(ulong rowNumber)
    {
        if (rowNumber < 1 || rowNumber > (ulong)data.Customers.Count)
        {
            return null;
        }
        Customer customer = data.Customers
            .OrderBy(customer => customer.CustomerId)
            .ElementAt((int)(rowNumber - 1));
        return BuildRow(customer);
    }

    public void Release()
    {
    }

    private static DataRow BuildRow(Customer customer)
    {
        return new DataRow(new DataCell[]
        {
            DataCell.FromInteger(customer.CustomerId),
            DataCell.FromText(customer.Name),
            DataCell.FromText(customer.Country),
            DataCell.FromTimestamp(customer.CreatedAt),
            DataCell.FromDecimal(customer.CreditLimit),
            DataCell.FromBit(customer.Active),
            DataCell.FromDouble(customer.Rating),
        });
    }
}
