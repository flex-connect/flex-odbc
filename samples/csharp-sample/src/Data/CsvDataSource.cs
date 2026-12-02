using System;
using System.Collections.Generic;
using System.IO;
using FlexOdbc.Sidecar.CSharp.Model;

namespace FlexOdbc.Sidecar.CSharp.Data
{
    /// <summary>Loads the fixture CSVs named by <c>FLEX_ODBC_SAMPLE_DATA</c>.</summary>
    public static class CsvDataSource
    {
        public const string SampleDataEnv = "FLEX_ODBC_SAMPLE_DATA";

        /// <summary>Load from <c>FLEX_ODBC_SAMPLE_DATA</c> at startup.</summary>
        public static SampleData LoadFromEnvironment()
        {
            string? directory = Environment.GetEnvironmentVariable(SampleDataEnv);
            if (string.IsNullOrWhiteSpace(directory))
            {
                throw new InvalidOperationException($"{SampleDataEnv} is not set");
            }
            return Load(directory);
        }

        /// <summary>Load from an explicit directory.</summary>
        public static SampleData Load(string directory)
        {
            return new SampleData
            {
                Customers = LoadCustomers(directory),
                Orders = LoadOrders(directory),
            };
        }

        private static List<Customer> LoadCustomers(string directory)
        {
            string file = "customers.csv";
            string path = Path.Combine(directory, file);
            string[] header =
            {
                "customer_id",
                "name",
                "country",
                "created_at",
                "credit_limit",
                "active",
                "rating",
            };
            var customers = new List<Customer>();
            foreach (CsvRow row in CsvReader.Read(directory, file, header))
            {
                try
                {
                    customers.Add(new Customer
                    {
                        CustomerId = ValueParsers.ParseI64(row.Fields[0]),
                        Name = row.Fields[1],
                        Country = row.Fields[2],
                        CreatedAt = ValueParsers.ParseTimestamp(row.Fields[3]),
                        CreditLimit = Money.ParseDecimal(row.Fields[4], 2),
                        Active = ValueParsers.ParseBool(row.Fields[5]),
                        Rating = ValueParsers.ParseF64(row.Fields[6]),
                    });
                }
                catch (Exception ex) when (ex is FormatException or OverflowException)
                {
                    throw new InvalidOperationException($"{path}:{row.Line}: {ex.Message}");
                }
            }
            return customers;
        }

        private static List<Order> LoadOrders(string directory)
        {
            string file = "orders.csv";
            string path = Path.Combine(directory, file);
            string[] header =
            {
                "order_id",
                "customer_id",
                "revenue",
                "order_ts",
                "discount_rate",
                "quantity",
                "paid",
            };
            var orders = new List<Order>();
            foreach (CsvRow row in CsvReader.Read(directory, file, header))
            {
                try
                {
                    orders.Add(new Order
                    {
                        OrderId = ValueParsers.ParseI64(row.Fields[0]),
                        CustomerId = ValueParsers.ParseI64(row.Fields[1]),
                        Revenue = Money.ParseDecimal(row.Fields[2], 2),
                        OrderTs = ValueParsers.ParseTimestamp(row.Fields[3]),
                        DiscountRate = ValueParsers.ParseF64(row.Fields[4]),
                        Quantity = ValueParsers.ParseI64(row.Fields[5]),
                        Paid = ValueParsers.ParseBool(row.Fields[6]),
                    });
                }
                catch (Exception ex) when (ex is FormatException or OverflowException)
                {
                    throw new InvalidOperationException($"{path}:{row.Line}: {ex.Message}");
                }
            }
            return orders;
        }
    }
}
