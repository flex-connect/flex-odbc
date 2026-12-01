using FlexConnect.Odbc.Proto;
using Google.Protobuf;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;

namespace FlexOdbc.Sidecar.CSharp
{
    /// <summary>A backend that answers the fixture queries from the source CSVs.</summary>
    public sealed class CsvBackend : ISidecarBackend
    {
        private const int SqlAttrOdbcVersion = 200;
        private const int PageRows = 2;
        private const string SampleDataEnv = "FLEX_ODBC_SAMPLE_DATA";

        private readonly List<Customer> customers;
        private readonly List<Order> orders;
        private readonly Dictionary<ulong, bool> connections = new();
        private readonly Dictionary<(ulong Connection, ulong Statement), Cursor> cursors = new();
        private ulong nextConnectionId = 1;

        private CsvBackend(List<Customer> customers, List<Order> orders)
        {
            this.customers = customers;
            this.orders = orders;
        }

        /// <summary>Load from <c>FLEX_ODBC_SAMPLE_DATA</c> at startup.</summary>
        public static CsvBackend LoadFromEnvironment()
        {
            string? directory = Environment.GetEnvironmentVariable(SampleDataEnv);
            if (string.IsNullOrWhiteSpace(directory))
            {
                throw new InvalidOperationException($"{SampleDataEnv} is not set");
            }
            return Load(directory);
        }

        /// <summary>Load from an explicit directory (also used by unit tests).</summary>
        public static CsvBackend Load(string directory)
        {
            return new CsvBackend(LoadCustomers(directory), LoadOrders(directory));
        }

        public OperationResponse AllocEnv()
        {
            return SidecarServer.Success();
        }

        public OperationResponse FreeEnv()
        {
            connections.Clear();
            cursors.Clear();
            return SidecarServer.Success();
        }

        public OperationResponse SetEnvAttr(int attribute, long value)
        {
            if (attribute != SqlAttrOdbcVersion)
            {
                return SidecarServer.Failure("HY092", "unsupported environment attribute");
            }
            if (value != 2 && value != 3)
            {
                return SidecarServer.Failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
            }
            return SidecarServer.Success();
        }

        public OperationResponse AllocConnect()
        {
            ulong connectionId = nextConnectionId++;
            connections[connectionId] = false;
            return SidecarServer.Success(connectionId);
        }

        public OperationResponse Connect(ulong connectionId, string connectionString)
        {
            if (!connections.ContainsKey(connectionId))
            {
                return SidecarServer.Failure("HY000", "unknown connection id");
            }
            if (string.IsNullOrWhiteSpace(connectionString))
            {
                return SidecarServer.Failure("08001", "the connection string is empty");
            }
            if (connectionString.Contains("FAIL"))
            {
                return SidecarServer.Failure(
                    "28000",
                    "the CSV backend rejects connection strings containing FAIL");
            }
            connections[connectionId] = true;
            return SidecarServer.Success(connectionId);
        }

        public OperationResponse Disconnect(ulong connectionId)
        {
            if (connections.TryGetValue(connectionId, out bool connected) && connected)
            {
                connections[connectionId] = false;
                DropCursors(connectionId);
                return SidecarServer.Success(connectionId);
            }
            return SidecarServer.Failure("08003", "connection not open");
        }

        public OperationResponse FreeConnect(ulong connectionId)
        {
            connections.Remove(connectionId);
            DropCursors(connectionId);
            return SidecarServer.Success(connectionId);
        }

        public OperationResponse FreeStmt(ulong connectionId, ulong statementId)
        {
            cursors.Remove((connectionId, statementId));
            return SidecarServer.Success(connectionId);
        }

        public OperationResponse ExecDirect(
            ulong connectionId,
            ulong statementId,
            string query,
            uint maxRows)
        {
            if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
            {
                return SidecarServer.Failure("08003", "connection not open");
            }

            var selected = Select(Normalize(query));
            if (selected is null)
            {
                return SidecarServer.Failure("HY000", "unknown query");
            }

            (Result result, List<Row> rows) = selected.Value;
            var cursor = new Cursor(rows);
            Page page = cursor.TakePage(maxRows);
            cursors[(connectionId, statementId)] = cursor;
            return SidecarServer.Success(connectionId, result, page);
        }

        public OperationResponse Fetch(ulong connectionId, ulong statementId, uint maxRows)
        {
            if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
            {
                return SidecarServer.Failure("08003", "connection not open");
            }
            Page page = cursors.TryGetValue((connectionId, statementId), out Cursor? cursor)
                ? cursor.TakePage(maxRows)
                : new Page();
            return SidecarServer.SuccessWithPage(connectionId, page);
        }

        private void DropCursors(ulong connectionId)
        {
            foreach (var key in cursors.Keys.Where(key => key.Connection == connectionId).ToList())
            {
                cursors.Remove(key);
            }
        }

        private (Result Result, List<Row> Rows)? Select(string query)
        {
            switch (query)
            {
                case "":
                case "select 1":
                    return (new Result(), new List<Row>());
                case "select customer_id from customers order by customer_id":
                    return (CustomerIdResult(), CustomerIdRows());
                case "select name from customers order by customer_id":
                    return (NameResult(), NameRows());
                case "select customer_id, name from customers order by customer_id":
                    return (CustomerIdNameResult(), CustomerIdNameRows());
                case "select cast(null as int) as nullable_value":
                    {
                        var row = new Row();
                        row.Cells.Add(new Cell { Null = true });
                        return (NullableResult(), new List<Row> { row });
                    }
                case "select customer_id from customers where 1 = 0":
                    return (CustomerIdResult(), new List<Row>());
                case "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id":
                    return (CustomerTypesResult(), CustomerTypeRows());
                case "select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id":
                    return (OrderTypesResult(), OrderTypeRows());
                case "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country":
                    return (CountryRevenueResult(), CountryRevenueRows());
                default:
                    return null;
            }
        }

        private List<Row> CustomerIdRows()
        {
            return customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => TextRow(customer.CustomerId.ToString(CultureInfo.InvariantCulture)))
                .ToList();
        }

        private List<Row> NameRows()
        {
            return customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => TextRow(customer.Name))
                .ToList();
        }

        private List<Row> CustomerIdNameRows()
        {
            return customers
                .OrderBy(customer => customer.CustomerId)
                .Select(customer => TextRow(
                    customer.CustomerId.ToString(CultureInfo.InvariantCulture),
                    customer.Name))
                .ToList();
        }

        private List<Row> CustomerTypeRows()
        {
            return customers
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

        private List<Row> OrderTypeRows()
        {
            return orders
                .OrderBy(order => order.OrderId)
                .Select(order => TextRow(
                    order.OrderId.ToString(CultureInfo.InvariantCulture),
                    order.CustomerId.ToString(CultureInfo.InvariantCulture),
                    FormatMoneyCents(order.RevenueCents),
                    order.OrderTs,
                    order.DiscountRate.ToString(CultureInfo.InvariantCulture),
                    order.Quantity.ToString(CultureInfo.InvariantCulture),
                    order.Paid ? "true" : "false"))
                .ToList();
        }

        private List<Row> CountryRevenueRows()
        {
            var totals = new SortedDictionary<string, long>(StringComparer.Ordinal);
            foreach (Order order in orders)
            {
                Customer? customer = customers.FirstOrDefault(
                    candidate => candidate.CustomerId == order.CustomerId);
                if (customer is null)
                {
                    continue;
                }
                totals.TryGetValue(customer.Country, out long total);
                totals[customer.Country] = total + order.RevenueCents;
            }
            return totals
                .Select(entry => TextRow(entry.Key, FormatMoneyCents(entry.Value)))
                .ToList();
        }

        private static string Normalize(string query)
        {
            string[] parts = query
                .Trim()
                .Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
            return string.Join(" ", parts).ToLowerInvariant();
        }

        private static Row TextRow(params string[] values)
        {
            var row = new Row();
            foreach (string value in values)
            {
                row.Cells.Add(new Cell
                {
                    Null = false,
                    Indicator = Encoding.UTF8.GetByteCount(value),
                    Value = ByteString.CopyFromUtf8(value),
                });
            }
            return row;
        }

        private static Column Column(
            string name,
            int typeCode,
            ulong columnSize,
            int decimalDigits,
            bool nullable)
        {
            return new Column
            {
                Name = name,
                TypeCode = typeCode,
                ColumnSize = columnSize,
                DecimalDigits = decimalDigits,
                Nullable = nullable,
            };
        }

        private static Result ResultWith(params Column[] columns)
        {
            var result = new Result();
            result.Columns.AddRange(columns);
            return result;
        }

        private static Result CustomerIdResult()
        {
            return ResultWith(Column("customer_id", 4, 10, 0, false));
        }

        private static Result NameResult()
        {
            return ResultWith(Column("name", -9, 64, 0, false));
        }

        private static Result CustomerIdNameResult()
        {
            return ResultWith(
                Column("customer_id", 4, 10, 0, false),
                Column("name", -9, 64, 0, false));
        }

        private static Result NullableResult()
        {
            return ResultWith(Column("nullable_value", 4, 10, 0, true));
        }

        private static Result CustomerTypesResult()
        {
            return ResultWith(
                Column("customer_id", 4, 10, 0, false),
                Column("name", -9, 64, 0, false),
                Column("country", 12, 2, 0, false),
                Column("created_at", 93, 23, 3, false),
                Column("credit_limit", 3, 10, 2, false),
                Column("active", -7, 1, 0, false),
                Column("rating", 8, 53, 0, false));
        }

        private static Result OrderTypesResult()
        {
            return ResultWith(
                Column("order_id", 4, 10, 0, false),
                Column("customer_id", 4, 10, 0, false),
                Column("revenue", 3, 10, 2, false),
                Column("order_ts", 93, 23, 3, false),
                Column("discount_rate", 8, 53, 0, false),
                Column("quantity", 4, 10, 0, false),
                Column("paid", -7, 1, 0, false));
        }

        private static Result CountryRevenueResult()
        {
            return ResultWith(
                Column("country", 12, 2, 0, false),
                Column("revenue", 3, 10, 2, false));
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
            foreach (CsvRow row in ReadCsv(directory, file, header))
            {
                try
                {
                    customers.Add(new Customer
                    {
                        CustomerId = ParseU64(row.Fields[0]),
                        Name = row.Fields[1],
                        Country = row.Fields[2],
                        CreatedAt = ParseTimestamp(row.Fields[3]),
                        CreditLimit = ParseF64(row.Fields[4]),
                        Active = ParseBool(row.Fields[5]),
                        Rating = ParseF64(row.Fields[6]),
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
            foreach (CsvRow row in ReadCsv(directory, file, header))
            {
                try
                {
                    orders.Add(new Order
                    {
                        OrderId = ParseU64(row.Fields[0]),
                        CustomerId = ParseU64(row.Fields[1]),
                        RevenueCents = ParseMoneyCents(row.Fields[2]),
                        OrderTs = ParseTimestamp(row.Fields[3]),
                        DiscountRate = ParseF64(row.Fields[4]),
                        Quantity = ParseI64(row.Fields[5]),
                        Paid = ParseBool(row.Fields[6]),
                    });
                }
                catch (Exception ex) when (ex is FormatException or OverflowException)
                {
                    throw new InvalidOperationException($"{path}:{row.Line}: {ex.Message}");
                }
            }
            return orders;
        }

        private static List<CsvRow> ReadCsv(string directory, string file, string[] expectedHeader)
        {
            string path = Path.Combine(directory, file);
            string[] lines;
            try
            {
                lines = File.ReadAllLines(path);
            }
            catch (Exception ex)
            {
                throw new InvalidOperationException($"{path}: {ex.Message}");
            }

            var rows = new List<CsvRow>();
            bool headerSeen = false;
            for (int index = 0; index < lines.Length; index++)
            {
                int lineNumber = index + 1;
                string line = lines[index].Trim();
                if (line.Length == 0 || line.StartsWith("#", StringComparison.Ordinal))
                {
                    continue;
                }
                string[] fields = line.Split(',').Select(field => field.Trim()).ToArray();
                if (!headerSeen)
                {
                    if (!fields.SequenceEqual(expectedHeader))
                    {
                        throw new InvalidOperationException(
                            $"{path}:{lineNumber}: unexpected header [{string.Join(",", fields)}]");
                    }
                    headerSeen = true;
                    continue;
                }
                if (fields.Length != expectedHeader.Length)
                {
                    throw new InvalidOperationException(
                        $"{path}:{lineNumber}: expected {expectedHeader.Length} fields, got {fields.Length}");
                }
                rows.Add(new CsvRow(lineNumber, fields));
            }

            if (!headerSeen)
            {
                throw new InvalidOperationException($"{path}: missing header");
            }
            return rows;
        }

        private static ulong ParseU64(string value)
        {
            return ulong.Parse(value, NumberStyles.Integer, CultureInfo.InvariantCulture);
        }

        private static long ParseI64(string value)
        {
            return long.Parse(value, NumberStyles.Integer, CultureInfo.InvariantCulture);
        }

        private static double ParseF64(string value)
        {
            double parsed = double.Parse(value, NumberStyles.Float, CultureInfo.InvariantCulture);
            if (!double.IsFinite(parsed))
            {
                throw new FormatException($"invalid number {value}");
            }
            return parsed;
        }

        private static bool ParseBool(string value)
        {
            return value.ToLowerInvariant() switch
            {
                "true" or "1" => true,
                "false" or "0" => false,
                _ => throw new FormatException($"invalid boolean {value}"),
            };
        }

        private static string ParseTimestamp(string value)
        {
            string text = value.Trim();
            bool validShape = text.Length == 20
                && text[4] == '-'
                && text[7] == '-'
                && text[10] == 'T'
                && text[13] == ':'
                && text[16] == ':'
                && text[19] == 'Z'
                && IsDigits(text, 0, 4)
                && IsDigits(text, 5, 2)
                && IsDigits(text, 8, 2)
                && IsDigits(text, 11, 2)
                && IsDigits(text, 14, 2)
                && IsDigits(text, 17, 2);
            bool validRanges = false;
            if (validShape)
            {
                int year = Number(text, 0, 4);
                int month = Number(text, 5, 2);
                int day = Number(text, 8, 2);
                int hour = Number(text, 11, 2);
                int minute = Number(text, 14, 2);
                int second = Number(text, 17, 2);
                bool validDate = day >= 1
                    && day <= DaysInMonth(year, month);
                validRanges = validDate
                    && hour <= 23
                    && minute <= 59
                    && second <= 59;
            }
            if (!validShape || !validRanges)
            {
                throw new FormatException($"invalid timestamp {value}; expected YYYY-MM-DDTHH:MM:SSZ");
            }
            return text;
        }

        private static bool IsDigits(string value, int start, int length)
        {
            for (int index = start; index < start + length; index++)
            {
                if (!char.IsAsciiDigit(value[index]))
                {
                    return false;
                }
            }
            return true;
        }

        private static int Number(string value, int start, int length)
        {
            return int.Parse(value.AsSpan(start, length), CultureInfo.InvariantCulture);
        }

        private static bool IsLeapYear(int year)
        {
            return year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        }

        private static int DaysInMonth(int year, int month)
        {
            return month switch
            {
                1 or 3 or 5 or 7 or 8 or 10 or 12 => 31,
                4 or 6 or 9 or 11 => 30,
                2 => IsLeapYear(year) ? 29 : 28,
                _ => 0,
            };
        }

        private static long ParseMoneyCents(string value)
        {
            string text = value.Trim();
            long sign = 1;
            if (text.StartsWith("-", StringComparison.Ordinal))
            {
                sign = -1;
                text = text[1..];
            }
            int dot = text.IndexOf('.');
            string whole = dot >= 0 ? text[..dot] : text;
            string fraction = dot >= 0 ? text[(dot + 1)..] : string.Empty;
            if (fraction.Length > 2)
            {
                throw new FormatException($"invalid money value {value}");
            }
            long wholeValue = whole.Length == 0
                ? 0
                : long.Parse(whole, NumberStyles.Integer, CultureInfo.InvariantCulture);
            long fractionValue = long.Parse(
                fraction.PadRight(2, '0'),
                NumberStyles.Integer,
                CultureInfo.InvariantCulture);
            return checked(sign * (wholeValue * 100 + fractionValue));
        }

        private static string FormatMoneyCents(long cents)
        {
            string sign = cents < 0 ? "-" : string.Empty;
            long value = cents < 0 ? -cents : cents;
            return $"{sign}{value / 100}.{value % 100:00}";
        }

        private sealed class Customer
        {
            public ulong CustomerId { get; init; }
            public string Name { get; init; } = string.Empty;
            public string Country { get; init; } = string.Empty;
            public string CreatedAt { get; init; } = string.Empty;
            public double CreditLimit { get; init; }
            public bool Active { get; init; }
            public double Rating { get; init; }
        }

        private sealed class Order
        {
            public ulong OrderId { get; init; }
            public ulong CustomerId { get; init; }
            public long RevenueCents { get; init; }
            public string OrderTs { get; init; } = string.Empty;
            public double DiscountRate { get; init; }
            public long Quantity { get; init; }
            public bool Paid { get; init; }
        }

        private sealed class CsvRow
        {
            public CsvRow(int line, string[] fields)
            {
                Line = line;
                Fields = fields;
            }

            public int Line { get; }
            public string[] Fields { get; }
        }

        private sealed class Cursor
        {
            private readonly List<Row> rows;
            private int next;

            public Cursor(List<Row> rows)
            {
                this.rows = rows;
            }

            public Page TakePage(uint maxRows)
            {
                int size = maxRows != 0 && maxRows < (uint)PageRows ? (int)maxRows : PageRows;
                int end = Math.Min(next + size, rows.Count);
                var page = new Page { HasMore = end < rows.Count };
                for (int index = next; index < end; index++)
                {
                    page.Rows.Add(rows[index]);
                }
                next = end;
                return page;
            }
        }
    }
}
