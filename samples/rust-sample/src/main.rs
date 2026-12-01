//! Example flex-odbc sidecar backed by the fixture CSV files.
//!
//! The host spawns one of these per ODBC environment and speaks
//! `[u32 little-endian length][Request/Response protobuf]` frames over
//! stdin/stdout. stdout carries frames only; diagnostics go to stderr.
//!
//! The sidecar loads `customers.csv` and `orders.csv` from the directory named
//! by `FLEX_ODBC_SAMPLE_DATA` at startup; a missing variable, file, or malformed
//! file is a startup failure. A small normalized-SQL dispatch answers the
//! fixture queries used by the function replay and the harness query tier.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use flex_odbc_proto::{
    Cell, Column, HelloResponse, OperationResponse, Page, Request, Response, Result as ResultMeta,
    Row, request, response,
};
use prost::Message;

/// Must match the host's frame limit.
const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
const PROTOCOL_VERSION: u32 = 1;
const SQL_ATTR_ODBC_VERSION: i32 = 200;
/// The fixture data directory read by the CSV backend.
const SAMPLE_DATA_ENV: &str = "FLEX_ODBC_SAMPLE_DATA";
/// Rows per page unless the caller asks for a smaller non-zero page.
const PAGE_ROWS: usize = 2;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rust-sidecar: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    let mut backend =
        CsvBackend::load().map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    eprintln!("rust-sidecar: ready, waiting for frames");

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut output = stdout.lock();

    serve(&mut backend, &mut input, &mut output)
}

/// The implementer surface. [`CsvBackend`] answers the fixture queries.
pub trait Backend {
    /// Initialize the environment (load client libraries, read configuration).
    fn alloc_env(&mut self) -> OperationResponse {
        success(0)
    }

    /// Release the environment.
    fn free_env(&mut self) {}

    /// Apply an environment attribute such as `SQL_ATTR_ODBC_VERSION`.
    fn set_env_attr(&mut self, attribute: i32, value: i64) -> OperationResponse;

    /// Create a connection object. The returned `connection_id` must be unique.
    fn alloc_connect(&mut self) -> OperationResponse;

    /// Open the data source for an allocated connection object.
    fn connect(&mut self, connection_id: u64, connection_string: &str) -> OperationResponse;

    /// Close the data source, keeping the connection object allocated.
    fn disconnect(&mut self, connection_id: u64) -> OperationResponse;

    /// Release a connection object.
    fn free_connect(&mut self, connection_id: u64) -> OperationResponse;

    /// Execute SQL text directly on a statement.
    fn exec_direct(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the next page of rows for a statement's open cursor.
    fn fetch(&mut self, connection_id: u64, statement_id: u64, max_rows: u32) -> OperationResponse;

    /// Release a statement and any pending results it owns.
    fn free_stmt(&mut self, connection_id: u64, statement_id: u64) -> OperationResponse;
}

fn success(connection_id: u64) -> OperationResponse {
    success_with(connection_id, None, None)
}

fn success_with_page(connection_id: u64, page: Page) -> OperationResponse {
    success_with(connection_id, None, Some(page))
}

fn success_with_result(connection_id: u64, result: ResultMeta, page: Page) -> OperationResponse {
    success_with(connection_id, Some(result), Some(page))
}

fn success_with(
    connection_id: u64,
    result: Option<ResultMeta>,
    page: Option<Page>,
) -> OperationResponse {
    OperationResponse {
        success: true,
        sql_state: String::new(),
        error_message: String::new(),
        connection_id,
        result,
        page,
    }
}

fn failure(sql_state: &str, message: &str) -> OperationResponse {
    OperationResponse {
        success: false,
        sql_state: sql_state.to_owned(),
        error_message: message.to_owned(),
        connection_id: 0,
        result: None,
        page: None,
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Customer {
    customer_id: u64,
    name: String,
    country: String,
    /// ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
    created_at: String,
    credit_limit: f64,
    active: bool,
    rating: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct Order {
    order_id: u64,
    customer_id: u64,
    /// Revenue in cents, so sums are exact.
    revenue_cents: i64,
    /// ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
    order_ts: String,
    discount_rate: f64,
    quantity: i64,
    paid: bool,
}

/// One statement's ordered result rows and the index of the next page.
#[derive(Debug)]
struct Cursor {
    rows: Vec<Row>,
    next: usize,
}

impl Cursor {
    fn take_page(&mut self, max_rows: u32) -> Page {
        let size = page_size(max_rows);
        let end = (self.next + size).min(self.rows.len());
        let rows = self.rows[self.next..end].to_vec();
        self.next = end;
        Page {
            rows,
            has_more: self.next < self.rows.len(),
        }
    }
}

fn page_size(max_rows: u32) -> usize {
    if max_rows != 0 && (max_rows as usize) < PAGE_ROWS {
        max_rows as usize
    } else {
        PAGE_ROWS
    }
}

/// A CSV-backed backend with an in-memory connection table.
#[derive(Debug)]
pub struct CsvBackend {
    next_connection_id: u64,
    connections: HashMap<u64, bool>,
    customers: Vec<Customer>,
    orders: Vec<Order>,
    cursors: HashMap<(u64, u64), Cursor>,
}

impl CsvBackend {
    /// Load the fixture data from `FLEX_ODBC_SAMPLE_DATA`.
    pub fn load() -> Result<Self, String> {
        let dir = std::env::var_os(SAMPLE_DATA_ENV)
            .map(PathBuf::from)
            .ok_or_else(|| format!("{SAMPLE_DATA_ENV} is not set"))?;
        Self::load_from(&dir)
    }

    /// Load the fixture data from an explicit directory (used by unit tests).
    pub fn load_from(dir: &Path) -> Result<Self, String> {
        Ok(Self {
            next_connection_id: 1,
            connections: HashMap::new(),
            customers: load_customers(dir)?,
            orders: load_orders(dir)?,
            cursors: HashMap::new(),
        })
    }

    /// Resolve a normalized SQL string to its column metadata and full rows.
    fn select(&self, query: &str) -> Option<(ResultMeta, Vec<Row>)> {
        match query {
            "" | "select 1" => Some((ResultMeta::default(), Vec::new())),
            "select customer_id from customers order by customer_id" => {
                Some((customer_id_result(), self.customer_id_rows()))
            }
            "select name from customers order by customer_id" => {
                Some((name_result(), self.name_rows()))
            }
            "select customer_id, name from customers order by customer_id" => {
                Some((customer_id_name_result(), self.customer_id_name_rows()))
            }
            "select cast(null as int) as nullable_value" => Some((
                nullable_result(),
                vec![Row {
                    cells: vec![Cell {
                        null: true,
                        ..Default::default()
                    }],
                }],
            )),
            "select customer_id from customers where 1 = 0" => {
                Some((customer_id_result(), Vec::new()))
            }
            "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id" => {
                Some((customer_types_result(), self.customer_type_rows()))
            }
            "select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id" => {
                Some((order_types_result(), self.order_type_rows()))
            }
            "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country" => {
                Some((country_revenue_result(), self.country_revenue_rows()))
            }
            _ => None,
        }
    }

    fn sorted_customers(&self) -> Vec<&Customer> {
        let mut customers: Vec<&Customer> = self.customers.iter().collect();
        customers.sort_by_key(|customer| customer.customer_id);
        customers
    }

    fn customer_id_rows(&self) -> Vec<Row> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| text_row(&[customer.customer_id.to_string()]))
            .collect()
    }

    fn name_rows(&self) -> Vec<Row> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| text_row(std::slice::from_ref(&customer.name)))
            .collect()
    }

    fn customer_id_name_rows(&self) -> Vec<Row> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| text_row(&[customer.customer_id.to_string(), customer.name.clone()]))
            .collect()
    }

    fn customer_type_rows(&self) -> Vec<Row> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| {
                text_row(&[
                    customer.customer_id.to_string(),
                    customer.name.clone(),
                    customer.country.clone(),
                    customer.created_at.clone(),
                    format!("{:.2}", customer.credit_limit),
                    bool_text(customer.active).to_owned(),
                    format!("{}", customer.rating),
                ])
            })
            .collect()
    }

    fn order_type_rows(&self) -> Vec<Row> {
        let mut orders: Vec<&Order> = self.orders.iter().collect();
        orders.sort_by_key(|order| order.order_id);
        orders
            .into_iter()
            .map(|order| {
                text_row(&[
                    order.order_id.to_string(),
                    order.customer_id.to_string(),
                    format_money_cents(order.revenue_cents),
                    order.order_ts.clone(),
                    format!("{}", order.discount_rate),
                    order.quantity.to_string(),
                    bool_text(order.paid).to_owned(),
                ])
            })
            .collect()
    }

    fn country_revenue_rows(&self) -> Vec<Row> {
        let mut totals: BTreeMap<String, i64> = BTreeMap::new();
        for order in &self.orders {
            if let Some(customer) = self
                .customers
                .iter()
                .find(|customer| customer.customer_id == order.customer_id)
            {
                *totals.entry(customer.country.clone()).or_insert(0) += order.revenue_cents;
            }
        }
        totals
            .into_iter()
            .map(|(country, cents)| text_row(&[country, format_money_cents(cents)]))
            .collect()
    }
}

impl Backend for CsvBackend {
    fn set_env_attr(&mut self, attribute: i32, value: i64) -> OperationResponse {
        if attribute != SQL_ATTR_ODBC_VERSION {
            return failure("HY092", "unsupported environment attribute");
        }
        if value != 2 && value != 3 {
            return failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        success(0)
    }

    fn alloc_connect(&mut self) -> OperationResponse {
        let connection_id = self.next_connection_id;
        self.next_connection_id += 1;
        self.connections.insert(connection_id, false);
        success(connection_id)
    }

    fn connect(&mut self, connection_id: u64, connection_string: &str) -> OperationResponse {
        if !self.connections.contains_key(&connection_id) {
            return failure("HY000", "unknown connection id");
        }
        if connection_string.trim().is_empty() {
            return failure("08001", "the connection string is empty");
        }
        // Makes the failure path easy to exercise end to end.
        if connection_string.contains("FAIL") {
            return failure(
                "28000",
                "the CSV backend rejects connection strings containing FAIL",
            );
        }
        self.connections.insert(connection_id, true);
        success(connection_id)
    }

    fn disconnect(&mut self, connection_id: u64) -> OperationResponse {
        match self.connections.get_mut(&connection_id) {
            Some(connected) if *connected => {
                *connected = false;
                self.cursors
                    .retain(|(cursor_connection, _), _| *cursor_connection != connection_id);
                success(connection_id)
            }
            _ => failure("08003", "connection not open"),
        }
    }

    fn free_connect(&mut self, connection_id: u64) -> OperationResponse {
        self.connections.remove(&connection_id);
        self.cursors
            .retain(|(cursor_connection, _), _| *cursor_connection != connection_id);
        success(connection_id)
    }

    fn exec_direct(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return failure("08003", "connection not open");
        }
        let normalized = normalize_query(query);
        let Some((result, rows)) = self.select(&normalized) else {
            return failure("HY000", "unknown query");
        };
        let mut cursor = Cursor { rows, next: 0 };
        let page = cursor.take_page(max_rows);
        self.cursors.insert((connection_id, statement_id), cursor);
        success_with_result(connection_id, result, page)
    }

    fn fetch(&mut self, connection_id: u64, statement_id: u64, max_rows: u32) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return failure("08003", "connection not open");
        }
        let page = self
            .cursors
            .get_mut(&(connection_id, statement_id))
            .map(|cursor| cursor.take_page(max_rows))
            .unwrap_or_default();
        success_with_page(connection_id, page)
    }

    fn free_stmt(&mut self, connection_id: u64, statement_id: u64) -> OperationResponse {
        self.cursors.remove(&(connection_id, statement_id));
        success(connection_id)
    }
}

fn normalize_query(query: &str) -> String {
    query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn text_row(values: &[String]) -> Row {
    Row {
        cells: values.iter().map(|value| text_cell(value)).collect(),
    }
}

fn text_cell(value: &str) -> Cell {
    Cell {
        null: false,
        indicator: value.len() as i64,
        value: value.as_bytes().to_vec(),
    }
}

fn bool_text(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn column(
    name: &str,
    type_code: i32,
    column_size: u64,
    decimal_digits: i32,
    nullable: bool,
) -> Column {
    Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits,
        nullable,
    }
}

fn customer_id_result() -> ResultMeta {
    ResultMeta {
        columns: vec![column("customer_id", 4, 10, 0, false)],
    }
}

fn name_result() -> ResultMeta {
    ResultMeta {
        columns: vec![column("name", -9, 64, 0, false)],
    }
}

fn customer_id_name_result() -> ResultMeta {
    ResultMeta {
        columns: vec![
            column("customer_id", 4, 10, 0, false),
            column("name", -9, 64, 0, false),
        ],
    }
}

fn nullable_result() -> ResultMeta {
    ResultMeta {
        columns: vec![column("nullable_value", 4, 10, 0, true)],
    }
}

fn customer_types_result() -> ResultMeta {
    ResultMeta {
        columns: vec![
            column("customer_id", 4, 10, 0, false),
            column("name", -9, 64, 0, false),
            column("country", 12, 2, 0, false),
            column("created_at", 93, 23, 3, false),
            column("credit_limit", 3, 10, 2, false),
            column("active", -7, 1, 0, false),
            column("rating", 8, 53, 0, false),
        ],
    }
}

fn order_types_result() -> ResultMeta {
    ResultMeta {
        columns: vec![
            column("order_id", 4, 10, 0, false),
            column("customer_id", 4, 10, 0, false),
            column("revenue", 3, 10, 2, false),
            column("order_ts", 93, 23, 3, false),
            column("discount_rate", 8, 53, 0, false),
            column("quantity", 4, 10, 0, false),
            column("paid", -7, 1, 0, false),
        ],
    }
}

fn country_revenue_result() -> ResultMeta {
    ResultMeta {
        columns: vec![
            column("country", 12, 2, 0, false),
            column("revenue", 3, 10, 2, false),
        ],
    }
}

fn format_money_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    format!("{sign}{}.{:02}", cents / 100, cents % 100)
}

fn read_csv(
    dir: &Path,
    file: &str,
    expected_header: &[&str],
) -> Result<Vec<(usize, Vec<String>)>, String> {
    let path = dir.join(file);
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;

    let mut rows = Vec::new();
    let mut header_seen = false;

    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<String> = line
            .split(',')
            .map(|field| field.trim().to_owned())
            .collect();

        if !header_seen {
            let names: Vec<&str> = fields.iter().map(String::as_str).collect();
            if names.as_slice() != expected_header {
                return Err(format!(
                    "{}:{}: unexpected header {names:?}; expected {expected_header:?}",
                    path.display(),
                    line_number
                ));
            }
            header_seen = true;
            continue;
        }
        if fields.len() != expected_header.len() {
            return Err(format!(
                "{}:{}: expected {} fields, got {}",
                path.display(),
                line_number,
                expected_header.len(),
                fields.len()
            ));
        }
        rows.push((line_number, fields));
    }

    if !header_seen {
        return Err(format!("{}: missing header", path.display()));
    }
    Ok(rows)
}

fn load_customers(dir: &Path) -> Result<Vec<Customer>, String> {
    let file = "customers.csv";
    let path = dir.join(file);
    read_csv(
        dir,
        file,
        &[
            "customer_id",
            "name",
            "country",
            "created_at",
            "credit_limit",
            "active",
            "rating",
        ],
    )?
    .into_iter()
    .map(|(line, fields)| {
        let customer: Result<Customer, String> = (|| {
            Ok(Customer {
                customer_id: parse_u64(&fields[0], "customer_id")?,
                name: fields[1].clone(),
                country: fields[2].clone(),
                created_at: parse_timestamp(&fields[3], "created_at")?,
                credit_limit: parse_f64(&fields[4], "credit_limit")?,
                active: parse_bool_field(&fields[5], "active")?,
                rating: parse_f64(&fields[6], "rating")?,
            })
        })();
        customer.map_err(|error| format!("{}:{line}: {error}", path.display()))
    })
    .collect()
}

fn load_orders(dir: &Path) -> Result<Vec<Order>, String> {
    let file = "orders.csv";
    let path = dir.join(file);
    read_csv(
        dir,
        file,
        &[
            "order_id",
            "customer_id",
            "revenue",
            "order_ts",
            "discount_rate",
            "quantity",
            "paid",
        ],
    )?
    .into_iter()
    .map(|(line, fields)| {
        let order: Result<Order, String> = (|| {
            Ok(Order {
                order_id: parse_u64(&fields[0], "order_id")?,
                customer_id: parse_u64(&fields[1], "customer_id")?,
                revenue_cents: parse_money_cents(&fields[2])?,
                order_ts: parse_timestamp(&fields[3], "order_ts")?,
                discount_rate: parse_f64(&fields[4], "discount_rate")?,
                quantity: parse_i64(&fields[5], "quantity")?,
                paid: parse_bool_field(&fields[6], "paid")?,
            })
        })();
        order.map_err(|error| format!("{}:{line}: {error}", path.display()))
    })
    .collect()
}

fn parse_u64(value: &str, what: &str) -> Result<u64, String> {
    value
        .parse()
        .map_err(|error| format!("invalid {what} {value:?}: {error}"))
}

fn parse_i64(value: &str, what: &str) -> Result<i64, String> {
    value
        .parse()
        .map_err(|error| format!("invalid {what} {value:?}: {error}"))
}

fn parse_f64(value: &str, what: &str) -> Result<f64, String> {
    let value = value.trim();
    let parsed: f64 = value
        .parse()
        .map_err(|error| format!("invalid {what} {value:?}: {error}"))?;
    if !parsed.is_finite() {
        return Err(format!("invalid {what} {value:?}: not finite"));
    }
    Ok(parsed)
}

fn parse_bool_field(value: &str, what: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(format!("invalid {what} {value:?}; expected true or false")),
    }
}

fn parse_timestamp(value: &str, what: &str) -> Result<String, String> {
    let value = value.trim();
    let bytes = value.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes
            .get(range)
            .is_some_and(|part| part.iter().all(u8::is_ascii_digit))
    };
    let number = |start: usize, end: usize| {
        bytes
            .get(start..end)
            .and_then(|part| std::str::from_utf8(part).ok())
            .and_then(|part| part.parse::<u32>().ok())
    };

    let valid_shape = bytes.len() == 20
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes[19] == b'Z'
        && digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && digits(11..13)
        && digits(14..16)
        && digits(17..19);
    let year = number(0, 4);
    let month = number(5, 7);
    let day = number(8, 10);
    let valid_date = matches!(
        (year, month, day),
        (Some(year), Some(month), Some(day))
            if (1..=days_in_month(year, month)).contains(&day)
    );
    let valid_ranges = valid_date
        && number(11, 13).is_some_and(|hour| hour <= 23)
        && number(14, 16).is_some_and(|minute| minute <= 59)
        && number(17, 19).is_some_and(|second| second <= 59);

    if valid_shape && valid_ranges {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "invalid {what} {value:?}; expected YYYY-MM-DDTHH:MM:SSZ"
        ))
    }
}

fn is_leap_year(year: u32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn parse_money_cents(value: &str) -> Result<i64, String> {
    let value = value.trim();
    let (sign, value) = match value.strip_prefix('-') {
        Some(value) => (-1i64, value),
        None => (1i64, value),
    };
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if fraction.len() > 2 {
        return Err(format!("invalid money value {value:?}"));
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole
            .parse()
            .map_err(|error| format!("invalid money value {value:?}: {error}"))?
    };
    let fraction = format!("{fraction:0<2}");
    let fraction: i64 = fraction
        .parse()
        .map_err(|error| format!("invalid money value {value:?}: {error}"))?;
    whole
        .checked_mul(100)
        .and_then(|cents| cents.checked_add(fraction))
        .map(|cents| sign * cents)
        .ok_or_else(|| format!("money value {value:?} is out of range"))
}

fn response(request_id: u64, body: response::Body) -> Response {
    Response {
        protocol_version: PROTOCOL_VERSION,
        request_id,
        body: Some(body),
    }
}

/// Serve requests until EOF or `free_env`.
fn serve<B: Backend, R: Read, W: Write>(
    backend: &mut B,
    reader: &mut R,
    writer: &mut W,
) -> io::Result<()> {
    loop {
        let Some(payload) = read_frame(reader)? else {
            return Ok(());
        };

        let request = match Request::decode(payload.as_slice()) {
            Ok(request) => request,
            Err(error) => {
                eprintln!("rust-sidecar: undecodable request: {error}");
                return Ok(());
            }
        };
        let request_id = request.request_id;

        if request.protocol_version != PROTOCOL_VERSION {
            let reply = response(
                request_id,
                response::Body::Operation(failure("08001", "unsupported protocol version")),
            );
            write_frame(writer, &reply.encode_to_vec())?;
            return Ok(());
        }

        let Some(body) = request.body else {
            let reply = response(
                request_id,
                response::Body::Operation(failure("08001", "request had no body")),
            );
            write_frame(writer, &reply.encode_to_vec())?;
            return Ok(());
        };

        let mut free_env = false;
        let reply = match body {
            request::Body::Hello(_) => response(
                request_id,
                response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "rust-sidecar".to_owned(),
                }),
            ),
            request::Body::AllocEnv(_) => {
                response(request_id, response::Body::Operation(backend.alloc_env()))
            }
            request::Body::FreeEnv(_) => {
                free_env = true;
                backend.free_env();
                response(request_id, response::Body::Operation(success(0)))
            }
            request::Body::SetEnvAttr(attribute) => response(
                request_id,
                response::Body::Operation(
                    backend.set_env_attr(attribute.attribute, attribute.value),
                ),
            ),
            request::Body::AllocConnect(_) => response(
                request_id,
                response::Body::Operation(backend.alloc_connect()),
            ),
            request::Body::Connect(connect) => response(
                request_id,
                response::Body::Operation(
                    backend.connect(connect.connection_id, &connect.connection_string),
                ),
            ),
            request::Body::Disconnect(disconnect) => response(
                request_id,
                response::Body::Operation(backend.disconnect(disconnect.connection_id)),
            ),
            request::Body::FreeConnect(free) => response(
                request_id,
                response::Body::Operation(backend.free_connect(free.connection_id)),
            ),
            request::Body::ExecDirect(exec) => response(
                request_id,
                response::Body::Operation(backend.exec_direct(
                    exec.connection_id,
                    exec.statement_id,
                    &exec.query,
                    exec.max_rows,
                )),
            ),
            request::Body::Fetch(fetch) => response(
                request_id,
                response::Body::Operation(backend.fetch(
                    fetch.connection_id,
                    fetch.statement_id,
                    fetch.max_rows,
                )),
            ),
            request::Body::Prepare(_) | request::Body::Execute(_) => response(
                request_id,
                response::Body::Operation(failure("HY010", "not implemented")),
            ),
            request::Body::FreeStmt(free) => response(
                request_id,
                response::Body::Operation(backend.free_stmt(free.connection_id, free.statement_id)),
            ),
        };

        write_frame(writer, &reply.encode_to_vec())?;

        if free_env {
            return Ok(());
        }
    }
}

/// Read one length-prefixed frame. `Ok(None)` means the host closed the pipe.
fn read_frame<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut length_bytes = [0u8; 4];
    match reader.read_exact(&mut length_bytes) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }

    let length = u32::from_le_bytes(length_bytes) as usize;
    if length == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "empty frame"));
    }
    if length > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }

    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

/// Write one length-prefixed frame.
fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    writer.write_all(&(payload.len() as u32).to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-harness/data")
    }

    fn backend() -> CsvBackend {
        CsvBackend::load_from(&data_dir()).expect("fixture data loads")
    }

    fn connected() -> (CsvBackend, u64) {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert!(backend.connect(id, "DSN=mock").success);
        (backend, id)
    }

    #[test]
    fn allocates_connects_and_disconnects() {
        let (mut backend, id) = connected();
        assert!(backend.disconnect(id).success);
        assert_eq!(backend.disconnect(id).sql_state, "08003");
        assert!(backend.free_connect(id).success);
    }

    #[test]
    fn rejects_empty_and_failing_connection_strings() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(backend.connect(id, "  ").sql_state, "08001");
        assert_eq!(backend.connect(id, "DSN=FAIL").sql_state, "28000");
    }

    #[test]
    fn rejects_unknown_connections() {
        let mut backend = backend();
        assert_eq!(backend.connect(99, "DSN=mock").sql_state, "HY000");
        assert_eq!(backend.disconnect(99).sql_state, "08003");
    }

    #[test]
    fn validates_environment_attributes() {
        let mut backend = backend();
        assert!(backend.set_env_attr(SQL_ATTR_ODBC_VERSION, 3).success);
        assert_eq!(
            backend.set_env_attr(SQL_ATTR_ODBC_VERSION, 99).sql_state,
            "HY024"
        );
        assert_eq!(backend.set_env_attr(1234, 3).sql_state, "HY092");
    }

    #[test]
    fn exec_direct_returns_the_first_page() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(
            id,
            1,
            "select customer_id from customers order by customer_id",
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        let page = response.page.expect("page");
        assert_eq!(result.columns[0].name, "customer_id");
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);
        assert_eq!(page.rows[0].cells[0].value, b"1");
        assert_eq!(page.rows[1].cells[0].value, b"2");
    }

    #[test]
    fn pages_continue_until_no_rows_remain() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(
            id,
            1,
            "select customer_id from customers order by customer_id",
            0,
        );
        assert_eq!(response.page.expect("page").rows.len(), 2);

        let second = backend.fetch(id, 1, 0);
        assert_eq!(second.page.expect("page").rows.len(), 2);
        let third = backend.fetch(id, 1, 0);
        let third_page = third.page.expect("page");
        assert_eq!(third_page.rows.len(), 2);
        assert!(!third_page.has_more);
        let empty = backend.fetch(id, 1, 0);
        assert!(empty.page.expect("page").rows.is_empty());
    }

    #[test]
    fn exec_direct_returns_no_rows_for_an_empty_result_set() {
        let (mut backend, id) = connected();
        let response =
            backend.exec_direct(id, 1, "select customer_id from customers where 1 = 0", 0);
        assert!(response.success);
        assert_eq!(response.result.expect("result").columns.len(), 1);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn fetch_returns_an_empty_page_for_an_open_connection() {
        let (mut backend, id) = connected();
        let response = backend.fetch(id, 1, 0);
        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn fetch_requires_a_connected_connection() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(backend.fetch(id, 1, 0).sql_state, "08003");
        assert_eq!(backend.fetch(99, 1, 0).sql_state, "08003");
    }

    #[test]
    fn exec_direct_requires_a_connected_connection() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(backend.exec_direct(id, 1, "select 1", 0).sql_state, "08003");
        assert_eq!(backend.exec_direct(99, 1, "select 1", 0).sql_state, "08003");
    }

    #[test]
    fn exec_direct_rejects_unknown_queries() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(id, 1, "select * from nowhere", 0);
        assert!(!response.success);
        assert_eq!(response.sql_state, "HY000");
    }

    #[test]
    fn query_cases_return_the_expected_shapes() {
        let (mut backend, id) = connected();

        let customers = backend.exec_direct(
            id,
            1,
            "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id",
            0,
        );
        let result = customers.result.expect("result");
        assert_eq!(result.columns.len(), 7);
        assert_eq!(result.columns[1].name, "name");
        let page = customers.page.expect("page");
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.rows[0].cells[1].value, b"Alice");
        assert_eq!(page.rows[0].cells[4].value, b"5000.00");
        assert_eq!(page.rows[0].cells[5].value, b"true");

        let revenue = backend.exec_direct(
            id,
            2,
            "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country",
            0,
        );
        let page = revenue.page.expect("page");
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.rows[0].cells[0].value, b"CA");
        assert_eq!(page.rows[0].cells[1].value, b"50.25");
    }

    #[test]
    fn frees_a_statement_and_its_cursor() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(
            id,
            7,
            "select customer_id from customers order by customer_id",
            0,
        );
        assert!(response.success);

        let response = backend.free_stmt(id, 7);
        assert!(response.success);
        assert_eq!(response.connection_id, id);
        assert!(backend.fetch(id, 7, 0).page.expect("page").rows.is_empty());
    }

    #[test]
    fn loading_a_missing_directory_fails() {
        let error = CsvBackend::load_from(Path::new("does-not-exist"))
            .expect_err("a missing data directory is an error");
        assert!(error.contains("customers.csv"), "unexpected error: {error}");
    }

    #[test]
    fn rejects_impossible_calendar_dates() {
        assert!(parse_timestamp("2023-02-31T00:00:00Z", "created_at").is_err());
        assert!(parse_timestamp("2023-02-29T00:00:00Z", "created_at").is_err());
        assert!(parse_timestamp("1900-02-29T00:00:00Z", "created_at").is_err());
        assert!(parse_timestamp("2024-02-29T00:00:00Z", "created_at").is_ok());
        assert!(parse_timestamp("2000-02-29T00:00:00Z", "created_at").is_ok());
        assert!(parse_timestamp("2023-04-31T00:00:00Z", "created_at").is_err());
    }

    #[test]
    fn serve_answers_the_handshake_and_alloc_env() {
        let mut backend = backend();
        let hello = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 1,
            body: Some(request::Body::Hello(Default::default())),
        };
        let alloc_env = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 2,
            body: Some(request::Body::AllocEnv(Default::default())),
        };

        let mut input = Vec::new();
        write_frame(&mut input, &hello.encode_to_vec()).expect("hello frame");
        write_frame(&mut input, &alloc_env.encode_to_vec()).expect("alloc_env frame");

        let mut output = Vec::new();
        serve(&mut backend, &mut input.as_slice(), &mut output).expect("serve");

        let mut cursor = output.as_slice();
        let hello_reply = Response::decode(
            read_frame(&mut cursor)
                .expect("frame")
                .expect("payload")
                .as_slice(),
        )
        .expect("hello reply");
        assert_eq!(hello_reply.request_id, 1);
        assert!(matches!(
            hello_reply.body,
            Some(response::Body::Hello(HelloResponse { version: 1, .. }))
        ));

        let alloc_env_reply = Response::decode(
            read_frame(&mut cursor)
                .expect("frame")
                .expect("payload")
                .as_slice(),
        )
        .expect("alloc_env reply");
        assert_eq!(alloc_env_reply.request_id, 2);
        assert!(matches!(
            alloc_env_reply.body,
            Some(response::Body::Operation(OperationResponse {
                success: true,
                ..
            }))
        ));
    }
}
