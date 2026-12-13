//! The normalized, credential-free trace fixture.
//!
//! `extract` writes this schema from a raw ODBC Driver Manager trace; `replay`
//! reads it and drives the driver. Every handle is symbolic (`env`, `dbc`,
//! `stmt`); raw addresses never reach the file.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::json;

use flex_odbc_test_harness::convert::types::{SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_TYPE_TIMESTAMP};

use crate::direct;
use crate::trace::{self, Call, Trace};

/// The fixture schema this tool understands.
pub const SCHEMA_VERSION: u32 = 1;

/// The sample-catalog query that stands in for Power BI's quoted `orders`
/// query. The captured SQL stays in `args.sql` for the report.
pub const ORDERS_SAMPLE_SQL: &str = "select order_id, customer_id, revenue, \
    order_ts, discount_rate, quantity, paid from orders order by order_id";

/// The sample-catalog query that stands in for Power BI's quoted `customers`
/// query.
pub const CUSTOMERS_SAMPLE_SQL: &str = "select customer_id, name, country, \
    created_at, credit_limit, active, rating from customers order by customer_id";

/// The sample catalog's full column list for each table, in capture order.
const ORDERS_COLUMNS: &[&str] = &[
    "order_id",
    "customer_id",
    "revenue",
    "order_ts",
    "discount_rate",
    "quantity",
    "paid",
];
const CUSTOMERS_COLUMNS: &[&str] = &[
    "customer_id",
    "name",
    "country",
    "created_at",
    "credit_limit",
    "active",
    "rating",
];

/// A captured application session, replayed in fixture order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fixture {
    pub schema_version: u32,
    #[serde(default)]
    pub captured_with: CapturedWith,
    /// Functions observed in the whole trace that the direct replay does not
    /// support. This is documentation and a report input; it is not a step
    /// list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_missing_functions: Vec<String>,
    pub sessions: Vec<Session>,
}

/// Where the fixture came from.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CapturedWith {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tool: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub application: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mode: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub driver: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub driver_version: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub dbms: String,
    /// The trace threads this fixture was extracted from, in session order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<String>,
}

/// One connection's call sequence. The capture interleaves sessions; the
/// fixture keeps each session's own order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub name: String,
    pub process: String,
    pub thread: String,
    pub steps: Vec<Step>,
}

/// One ODBC call.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub call: String,
    /// The Driver Manager screens this call before the driver; direct replay
    /// reports it PENDING instead of calling the driver.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dm_only: bool,
    /// The trace lost this call (typically a missing allocation) and the
    /// extractor reconstructed it from the handles later calls use. It has no
    /// captured return and is executed to establish state.
    #[serde(default, skip_serializing_if = "is_false")]
    pub synthesized: bool,
    #[serde(default)]
    pub args: Args,
    #[serde(default)]
    pub expect: Expect,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The semantic arguments of a call. Pointer-valued arguments are symbolized
/// or reduced to their scalar value; raw addresses are never stored.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Args {
    /// The symbolic handle the call operates on (`env`, `dbc`, `stmt`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    /// The symbolic parent handle passed to `SQLAllocHandle`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle_type_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attribute: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attribute_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info_type_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function_id: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_type_name: Option<String>,
    /// The 1-based `SQLBindParameter` parameter number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameter: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_output_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_output_type_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_type_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameter_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameter_type_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_size: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimal_digits: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buffer_length: Option<i64>,
    /// The `StringLength` argument for attribute calls.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub string_length: Option<i64>,
    /// A scalar attribute value; strings are placeholders, never pointers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<serde_json::Value>,
    /// The SQL Power BI sent (Power BI's quoted, three-part form).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sql: Option<String>,
    /// The sample-catalog SQL the direct replay executes instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_sql: Option<String>,
    /// The captured connection string, always redacted to `******`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection_string: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub connection_string_redacted: bool,
    /// A catalog function's catalog filter. An omitted field is the null
    /// pointer; an empty string is a valid zero-length filter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pk_catalog_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pk_schema_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pk_table_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fk_catalog_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fk_schema_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fk_table_name: Option<String>,
    /// `SQLGetTypeInfo`'s data type and its captured symbol.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_type_name: Option<String>,
    /// `SQLGetDiagRec`'s 1-based record number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_number: Option<i32>,
}

/// What the capture observed for a call. A missing value means the trace lost
/// the `ENTER` or `EXIT` line; the replay still executes the call but has no
/// expectation to compare.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Expect {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_code: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sql_state: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_count: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numeric_value: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub string_length: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indicator: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_hex: Option<String>,
}

impl Fixture {
    /// Read and validate a fixture.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let fixture: Self =
            serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        fixture.validate()?;
        Ok(fixture)
    }

    /// Write the fixture as pretty JSON with a trailing newline.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|error| format!("serialize fixture: {error}"))?;
        text.push('\n');
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Reject a fixture that cannot be replayed safely. In particular, a raw
    /// pointer (or a credential) must never reach the checked-in file.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported schemaVersion {}; expected {SCHEMA_VERSION}",
                self.schema_version
            ));
        }
        if self.sessions.is_empty() {
            return Err("fixture has no sessions".to_owned());
        }

        let mut names = std::collections::BTreeSet::new();
        let mut threads = std::collections::BTreeSet::new();
        for session in &self.sessions {
            if session.name.trim().is_empty() {
                return Err("a session has an empty name".to_owned());
            }
            if !names.insert(session.name.as_str()) {
                return Err(format!("duplicate session name '{}'", session.name));
            }
            if session.thread.trim().is_empty() {
                return Err(format!("session '{}' has an empty thread", session.name));
            }
            if !threads.insert(session.thread.as_str()) {
                return Err(format!("duplicate session thread '{}'", session.thread));
            }
            if session.steps.is_empty() {
                return Err(format!("session '{}' has no steps", session.name));
            }
            let mut ids = std::collections::BTreeSet::new();
            for step in &session.steps {
                if step.call.trim().is_empty() {
                    return Err(format!(
                        "session '{}' has a step with no call",
                        session.name
                    ));
                }
                if !ids.insert(step.id.as_str()) {
                    return Err(format!(
                        "session '{}' has duplicate step id '{}'",
                        session.name, step.id
                    ));
                }
                validate_symbolic_handle(&session.name, &step.id, step.args.handle.as_deref())?;
                validate_symbolic_handle(
                    &session.name,
                    &step.id,
                    step.args.input_handle.as_deref(),
                )?;
                if let Some(value) = &step.args.value
                    && let Some(text) = value.as_str()
                    && looks_like_pointer(text)
                {
                    return Err(format!(
                        "session '{}' step '{}' stores a raw pointer",
                        session.name, step.id
                    ));
                }
                if let Some(connection_string) = &step.args.connection_string
                    && !connection_string.is_empty()
                    && connection_string != "******"
                {
                    return Err(format!(
                        "session '{}' step '{}' stores an unredacted connection string",
                        session.name, step.id
                    ));
                }
                if step.call == "SQLBindParameter" {
                    validate_bind(&session.name, step)?;
                }
            }
        }
        Ok(())
    }
}

/// Check a `SQLBindParameter` step's fields and synthesized typed value.
fn validate_bind(session: &str, step: &Step) -> Result<(), String> {
    let context = format!("session '{session}' step '{}'", step.id);
    let parameter = step
        .args
        .parameter
        .ok_or_else(|| format!("{context} has no parameter number"))?;
    if parameter < 1 {
        return Err(format!(
            "{context} parameter number {parameter} is not 1-based"
        ));
    }
    for (name, present) in [
        ("inputOutputType", step.args.input_output_type.is_some()),
        ("valueType", step.args.value_type.is_some()),
        ("parameterType", step.args.parameter_type.is_some()),
        ("columnSize", step.args.column_size.is_some()),
        ("decimalDigits", step.args.decimal_digits.is_some()),
        ("bufferLength", step.args.buffer_length.is_some()),
    ] {
        if !present {
            return Err(format!("{context} has no {name}"));
        }
    }
    let Some(value) = step.args.value.as_ref() else {
        return Err(format!("{context} has no typed value"));
    };
    let Some(object) = value.as_object() else {
        return Err(format!("{context} value is not a typed object"));
    };
    let mut entries = object.iter();
    let Some((variant, _)) = entries.next() else {
        return Err(format!("{context} value names no variant"));
    };
    if entries.next().is_some() {
        return Err(format!("{context} value names more than one variant"));
    }
    let expected = match step.args.value_type.map(|value| value as i16) {
        Some(SQL_C_SLONG) => "integer",
        Some(SQL_C_DOUBLE) => "double",
        Some(SQL_C_TYPE_TIMESTAMP) => "timestamp",
        Some(other) => {
            return Err(format!(
                "{context} uses unsupported C value type {other}; \
                 only SQL_C_SLONG, SQL_C_DOUBLE, and SQL_C_TYPE_TIMESTAMP are extracted"
            ));
        }
        None => unreachable!("valueType checked above"),
    };
    if variant != expected {
        return Err(format!(
            "{context} value variant '{variant}' does not match C value type {expected}"
        ));
    }
    Ok(())
}

fn validate_symbolic_handle(session: &str, step: &str, handle: Option<&str>) -> Result<(), String> {
    let Some(handle) = handle else {
        return Ok(());
    };
    if looks_like_pointer(handle) {
        return Err(format!(
            "session '{session}' step '{step}' stores a raw pointer handle"
        ));
    }
    Ok(())
}

fn looks_like_pointer(text: &str) -> bool {
    let text = text.trim();
    text.starts_with("0x") || text.starts_with("0X")
}

/// Whether a captured statement reads a table (rather than metadata or a
/// scalar probe). The extractor uses this to pick the final import sessions for
/// any application, not just Power BI.
pub fn is_table_select(sql: &str) -> bool {
    let normalized = sql
        .to_ascii_lowercase()
        .replace("\r\n", " ")
        .replace(['\r', '\n'], " ");
    normalized.contains(" from ")
        && (normalized.contains("\"dbo\"") || normalized.contains(".dbo."))
}

/// Map a captured Power BI SQL statement to the equivalent sample-catalog
/// query, if the statement is exactly one of the two imported table loads.
///
/// Only the simple import shape maps: a single `SELECT` (optionally `TOP n`) of
/// the table's complete column list from one three-part quoted name. Analytics
/// statements — joins, grouping, aggregates, `CONVERT`, `CASE`, `DISTINCT`,
/// filters, or a different column list — keep their captured SQL so direct
/// replay sends it to the mock unchanged.
pub fn sample_sql_for(sql: &str) -> Option<&'static str> {
    // The trace keeps the argument's trailing NUL and its CRLF line breaks;
    // callers may pass the raw text or the normalized text.
    let normalized = sql
        .trim_end_matches(|character: char| character == '\0' || character.is_whitespace())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    if normalized.contains(" join ")
        || normalized.contains(" group by ")
        || normalized.contains(" having ")
        || normalized.contains(" where ")
        || normalized.contains(" distinct ")
        || normalized.contains(" convert(")
        || normalized.contains(" case ")
        || normalized.starts_with("select case ")
        || ["count(", "sum(", "avg(", "min(", "max("]
            .iter()
            .any(|aggregate| normalized.contains(aggregate))
    {
        return None;
    }

    let mut rest = normalized.strip_prefix("select ")?;
    if let Some(top) = rest.strip_prefix("top ") {
        let (count, tail) = top.split_once(' ')?;
        if count.parse::<u32>().is_err() {
            return None;
        }
        rest = tail;
    }
    let (columns, from) = rest.split_once(" from ")?;
    if from.contains(" from ") {
        return None;
    }
    let mut tail = from.split_whitespace();
    let table_reference = tail.next()?;
    let trailing: Vec<&str> = tail.collect();
    let table = qualified_table(table_reference)?;
    let expected = match table {
        "orders" => ORDERS_COLUMNS,
        "customers" => CUSTOMERS_COLUMNS,
        _ => return None,
    };
    // The import statement ends with `order by "<first column>"`; any other
    // clause keeps the captured SQL for direct replay.
    let primary_key = format!("\"{}\"", expected[0]);
    let ends_with_primary_key_order = trailing.is_empty()
        || (trailing.len() == 3
            && trailing[0] == "order"
            && trailing[1] == "by"
            && trailing[2] == primary_key.as_str());
    if !ends_with_primary_key_order {
        return None;
    }
    let selected: Vec<&str> = columns
        .split(',')
        .map(|column| column.trim().trim_matches('"'))
        .collect();
    if selected != expected {
        return None;
    }
    match table {
        "orders" => Some(ORDERS_SAMPLE_SQL),
        _ => Some(CUSTOMERS_SAMPLE_SQL),
    }
}

/// The table name of a three-part `"<catalog>"."dbo"."<table>"` reference.
fn qualified_table(from: &str) -> Option<&str> {
    let mut parts = from.split('.');
    let catalog = parts.next()?;
    let schema = parts.next()?;
    let table = parts.next()?;
    if parts.next().is_some()
        || !catalog.starts_with('"')
        || !catalog.ends_with('"')
        || catalog.len() < 2
        || schema != "\"dbo\""
    {
        return None;
    }
    let table = table.strip_prefix('"')?.strip_suffix('"')?;
    Some(table)
}

/// Whether a `SQL_DESC_*` field is character-valued. Anything else is numeric.
pub fn is_character_field(field: u16) -> bool {
    matches!(
        field,
        14 // SQL_DESC_TYPE_NAME
            | 15 // SQL_DESC_TABLE_NAME
            | 16 // SQL_DESC_SCHEMA_NAME
            | 17 // SQL_DESC_CATALOG_NAME
            | 18 // SQL_DESC_LABEL
            | 22 // SQL_DESC_BASE_COLUMN_NAME
            | 23 // SQL_DESC_BASE_TABLE_NAME
            | 27 // SQL_DESC_LITERAL_PREFIX
            | 28 // SQL_DESC_LITERAL_SUFFIX
            | 29 // SQL_DESC_LOCAL_TYPE_NAME
            | 1011 // SQL_DESC_NAME
    )
}

/// Build a fixture for the selected threads.
///
/// The trace's interleaving is discarded here: each session keeps its own call
/// order. Handle values become symbolic names, the connection string is
/// redacted, and unsupported calls stay in the step list so replay can report
/// them PENDING.
pub fn build(
    trace: &Trace,
    threads: &[String],
    captured_with: CapturedWith,
) -> Result<Fixture, String> {
    if threads.is_empty() {
        return Err("no sessions selected".to_owned());
    }

    let mut used_names = HashSet::new();
    let mut sessions = Vec::new();
    for thread in threads {
        let calls = trace.calls_for(thread);
        if calls.is_empty() {
            return Err(format!("thread '{thread}' has no calls"));
        }
        let process = calls[0].process.clone();
        let name = session_name(&calls, thread, &mut used_names);
        let mut handles: HashMap<u64, String> = HashMap::new();
        let mut steps = Vec::new();
        for (index, call) in calls.iter().enumerate() {
            steps.extend(build_step(call, index, &mut handles)?);
        }
        sessions.push(Session {
            name,
            process,
            thread: thread.clone(),
            steps,
        });
    }

    let known_missing_functions = trace
        .observed_functions()
        .into_iter()
        .filter(|function| !direct::supports_call(function))
        .collect();

    let fixture = Fixture {
        schema_version: SCHEMA_VERSION,
        captured_with,
        known_missing_functions,
        sessions,
    };
    fixture.validate()?;
    Ok(fixture)
}

/// Derive the `capturedWith` block from the trace. `application` and `mode`
/// override the defaults; the driver/dbms values come from `SQLGetInfoW`.
pub fn captured_with(trace: &Trace, application: Option<&str>, mode: Option<&str>) -> CapturedWith {
    let processes: HashSet<&str> = trace
        .calls()
        .iter()
        .map(|call| call.process.as_str())
        .collect();
    let application = application.map(str::to_owned).unwrap_or_else(|| {
        if processes
            .iter()
            .any(|process| process.contains("Mashu") || process.contains("pbidesktop"))
        {
            "Power BI Desktop".to_owned()
        } else {
            let mut names: Vec<&str> = processes.into_iter().collect();
            names.sort_unstable();
            names.join(", ")
        }
    });

    let driver = get_info_text(trace, 6).unwrap_or_default();
    let driver_version = get_info_text(trace, 7).unwrap_or_default();
    let dbms_name = get_info_text(trace, 17).unwrap_or_default();
    let dbms_version = get_info_text(trace, 18).unwrap_or_default();
    let dbms = [dbms_name, dbms_version]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    CapturedWith {
        tool: "client-simulator/1".to_owned(),
        application,
        mode: mode.unwrap_or("import").to_owned(),
        driver,
        driver_version,
        dbms,
        threads: Vec::new(),
    }
}

fn get_info_text(trace: &Trace, info_type: i64) -> Option<String> {
    trace.calls().iter().find_map(|call| {
        if call.function != "SQLGetInfoW"
            || call
                .args
                .get(1)
                .and_then(|arg| trace::leading_integer(&arg.value))
                != Some(info_type)
        {
            return None;
        }
        call.args
            .get(2)
            .and_then(|arg| trace::quoted(&arg.value))
            .map(|(_, text)| text)
    })
}

fn session_name(calls: &[&Call], thread: &str, used: &mut HashSet<String>) -> String {
    let base = calls
        .iter()
        .find_map(|call| {
            if !matches!(call.function.as_str(), "SQLExecDirect" | "SQLExecDirectW") {
                return None;
            }
            let sql = normalize_sql(&trace::call_sql(call)?);
            let sample = sample_sql_for(&sql)?;
            Some(if sample == ORDERS_SAMPLE_SQL {
                "orders"
            } else {
                "customers"
            })
        })
        .unwrap_or(thread);
    uniquify(base, used)
}

fn uniquify(base: &str, used: &mut HashSet<String>) -> String {
    if used.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut index = 2;
    loop {
        let candidate = format!("{base}-{index}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        index += 1;
    }
}

fn build_step(
    call: &Call,
    index: usize,
    handles: &mut HashMap<u64, String>,
) -> Result<Vec<Step>, String> {
    let mut synthesized = Vec::new();

    // The DM trace can lose an allocation line entirely (the customers session
    // in the checked-in fixture is missing its DBC allocation). Infer the
    // handle from the first call that uses it and synthesize the allocation so
    // the session can be replayed.
    if call.function != "SQLAllocHandle"
        && let Some((raw, label)) = first_handle_arg(call)
        && !handles.contains_key(&raw)
        && let Some((base, parent)) = base_from_label(label)
    {
        let symbol = infer_symbol(base, parent, handles, &mut synthesized, index)?;
        handles.insert(raw, symbol);
    }

    let mut args = Args::default();
    let mut expect = Expect::default();
    if call.has_exit {
        expect.return_code = call.return_code.map(i64::from);
        expect.return_name = call.return_name.clone();
        expect.sql_state = call
            .diagnostics
            .first()
            .map(|diagnostic| diagnostic.sql_state.clone());
        expect.diagnostics = call
            .diagnostics
            .iter()
            .map(|diagnostic| format!("[{}] {}", diagnostic.sql_state, diagnostic.message))
            .collect();
    }

    let mut dm_only = false;
    match call.function.as_str() {
        "SQLAllocHandle" => {
            args.handle_type = arg_integer(call, 0).and_then(|value| i32::try_from(value).ok());
            args.handle_type_name = arg_angle_name(call, 0);
            let input = arg_handle(call, 1);
            args.input_handle = input.and_then(|raw| handles.get(&raw).cloned());
            let base = match args.handle_type {
                Some(1) => "env",
                Some(2) => "dbc",
                Some(3) => "stmt",
                _ => "handle",
            };
            let symbol = unique_symbol(base, handles);
            if let Some(raw) = output_handle(call, 2) {
                handles.insert(raw, symbol.clone());
            }
            args.handle = Some(symbol);
        }
        "SQLFreeHandle" => {
            args.handle_type = arg_integer(call, 0).and_then(|value| i32::try_from(value).ok());
            args.handle_type_name = arg_angle_name(call, 0);
            let raw = arg_handle(call, 1);
            args.handle = raw.and_then(|raw| handles.get(&raw).cloned());
            if args.handle.is_none()
                && let Some(raw) = raw
                && let Some((base, parent)) = args.handle_type.and_then(base_from_handle_type)
            {
                let symbol = infer_symbol(base, parent, handles, &mut synthesized, index)?;
                handles.insert(raw, symbol.clone());
                args.handle = Some(symbol);
            }
            if let Some(raw) = raw {
                handles.remove(&raw);
            }
        }
        "SQLSetEnvAttr" => {
            args.handle = symbol_for(call, 0, handles);
            args.attribute = arg_integer(call, 1).and_then(|value| i32::try_from(value).ok());
            args.attribute_name = arg_angle_name(call, 1);
            args.value = arg_integer(call, 2).map(|value| json!(value));
            dm_only = args.attribute == Some(201);
        }
        "SQLSetConnectAttr" | "SQLSetConnectAttrW" => {
            args.handle = symbol_for(call, 0, handles);
            args.attribute = arg_integer(call, 1).and_then(|value| i32::try_from(value).ok());
            args.attribute_name = arg_angle_name(call, 1);
            args.value = attribute_value(call, 2);
            args.string_length = arg_integer(call, 3);
        }
        "SQLSetStmtAttr" | "SQLSetStmtAttrW" => {
            args.handle = symbol_for(call, 0, handles);
            args.attribute = arg_integer(call, 1).and_then(|value| i32::try_from(value).ok());
            args.attribute_name = arg_angle_name(call, 1);
            args.value = attribute_value(call, 2);
            args.string_length = arg_integer(call, 3);
        }
        "SQLDriverConnectW" => {
            args.handle = symbol_for(call, 0, handles);
            if call
                .args
                .get(2)
                .and_then(|arg| trace::quoted(&arg.value))
                .is_some()
            {
                // The trace already masks the connection string; storing a
                // fixed marker guarantees no credential can be added later.
                args.connection_string = Some("******".to_owned());
                args.connection_string_redacted = true;
            }
        }
        "SQLGetInfoW" => {
            args.handle = symbol_for(call, 0, handles);
            args.info_type = arg_integer(call, 1).and_then(|value| i32::try_from(value).ok());
            args.info_type_name = arg_angle_name(call, 1);
            args.buffer_length = arg_integer(call, 3);
            expect.text = call
                .args
                .get(2)
                .and_then(|arg| trace::quoted(&arg.value))
                .map(|(_, text)| text);
            expect.numeric_value = call
                .args
                .get(2)
                .and_then(|arg| trace::output_integer(&arg.value));
        }
        "SQLTablesW" => {
            args.handle = symbol_for(call, 0, handles);
            args.catalog_name = wide_filter(call, 1);
            args.schema_name = wide_filter(call, 3);
            args.table_name = wide_filter(call, 5);
            args.table_type = wide_filter(call, 7);
        }
        "SQLColumnsW" => {
            args.handle = symbol_for(call, 0, handles);
            args.catalog_name = wide_filter(call, 1);
            args.schema_name = wide_filter(call, 3);
            args.table_name = wide_filter(call, 5);
            args.column_name = wide_filter(call, 7);
        }
        "SQLPrimaryKeysW" => {
            args.handle = symbol_for(call, 0, handles);
            args.catalog_name = wide_filter(call, 1);
            args.schema_name = wide_filter(call, 3);
            args.table_name = wide_filter(call, 5);
        }
        "SQLForeignKeysW" => {
            args.handle = symbol_for(call, 0, handles);
            args.pk_catalog_name = wide_filter(call, 1);
            args.pk_schema_name = wide_filter(call, 3);
            args.pk_table_name = wide_filter(call, 5);
            args.fk_catalog_name = wide_filter(call, 7);
            args.fk_schema_name = wide_filter(call, 9);
            args.fk_table_name = wide_filter(call, 11);
        }
        "SQLGetTypeInfo" | "SQLGetTypeInfoW" => {
            args.handle = symbol_for(call, 0, handles);
            args.data_type = arg_integer(call, 1).and_then(|value| i32::try_from(value).ok());
            args.data_type_name = arg_angle_name(call, 1);
        }
        "SQLGetDiagRecW" => {
            args.handle_type = arg_integer(call, 0).and_then(|value| i32::try_from(value).ok());
            args.handle_type_name = arg_angle_name(call, 0);
            args.handle = symbol_for(call, 1, handles);
            args.record_number = arg_integer(call, 2).and_then(|value| i32::try_from(value).ok());
            // The EXIT line prints the SQLSTATE output buffer. A record that
            // does not exist returns SQL_NO_DATA and writes no state.
            expect.sql_state = arg(call, 3)
                .and_then(trace::quoted)
                .map(|(_, text)| text)
                .filter(|text| !text.is_empty());
        }
        "SQLExecDirectW" => {
            args.handle = symbol_for(call, 0, handles);
            let sql = call
                .args
                .get(1)
                .and_then(|arg| trace::quoted(&arg.value))
                .map(|(_, text)| normalize_sql(&text));
            args.sample_sql = sql.as_deref().and_then(sample_sql_for).map(str::to_owned);
            args.sql = sql;
        }
        "SQLNumResultCols" => {
            args.handle = symbol_for(call, 0, handles);
            expect.column_count =
                output_integer(call, 1).and_then(|value| i32::try_from(value).ok());
        }
        "SQLColAttributeW" => {
            args.handle = symbol_for(call, 0, handles);
            args.column = arg_integer(call, 1).and_then(|value| u16::try_from(value).ok());
            args.field = arg_integer(call, 2).and_then(|value| u16::try_from(value).ok());
            args.field_name = arg_angle_name(call, 2);
            args.buffer_length = arg_integer(call, 4);
            expect.string_length =
                output_integer(call, 5).and_then(|value| i32::try_from(value).ok());
            expect.numeric_value = output_integer(call, 6);
            expect.text = call
                .args
                .get(3)
                .and_then(|arg| trace::quoted(&arg.value))
                .map(|(_, text)| text);
        }
        "SQLGetFunctions" => {
            args.handle = symbol_for(call, 0, handles);
            args.function_id = arg_integer(call, 1).and_then(|value| i32::try_from(value).ok());
            expect.numeric_value = output_integer(call, 2);
            dm_only = true;
        }
        "SQLGetData" => {
            args.handle = symbol_for(call, 0, handles);
            args.column = arg_integer(call, 1).and_then(|value| u16::try_from(value).ok());
            args.target_type = arg_integer(call, 2).and_then(|value| i32::try_from(value).ok());
            args.target_type_name = arg_angle_name(call, 2);
            args.buffer_length = arg_integer(call, 4);
            expect.indicator = output_integer(call, 5);
            expect.text = call
                .args
                .get(3)
                .and_then(|arg| trace::quoted(&arg.value))
                .map(|(_, text)| text);
        }
        "SQLBindParameter" => {
            args.handle = symbol_for(call, 0, handles);
            args.parameter = arg_integer(call, 1).and_then(|value| u16::try_from(value).ok());
            args.input_output_type =
                arg_integer(call, 2).and_then(|value| i32::try_from(value).ok());
            args.input_output_type_name = arg_angle_name(call, 2);
            args.value_type = arg_integer(call, 3).and_then(|value| i32::try_from(value).ok());
            args.value_type_name = arg_angle_name(call, 3);
            args.parameter_type = arg_integer(call, 4).and_then(|value| i32::try_from(value).ok());
            args.parameter_type_name = arg_angle_name(call, 4);
            args.column_size = arg_integer(call, 5);
            args.decimal_digits = arg_integer(call, 6).and_then(|value| i32::try_from(value).ok());
            args.buffer_length = arg_integer(call, 8);
            let value_type = args.value_type.ok_or_else(|| {
                format!(
                    "SQLBindParameter: step {} has no value type; cannot synthesize the bound value",
                    index + 1
                )
            })?;
            args.value = Some(bind_value(value_type, args.value_type_name.as_deref())?);
        }
        "SQLFetch" | "SQLMoreResults" | "SQLDisconnect" => {
            args.handle = symbol_for(call, 0, handles);
        }
        _ => {
            args.handle = symbol_for(call, 0, handles);
        }
    }

    let id = format!("{:03}-{}", index + 1, short_id(call, &args));
    synthesized.push(Step {
        id,
        call: call.function.clone(),
        dm_only,
        synthesized: false,
        args,
        expect,
    });
    Ok(synthesized)
}

/// The DM trace records the bound value as `PTR 0x...`, not its contents, so
/// the extractor synthesizes a representative value by C type. The fixture
/// notes this in the README as a deviation; the value is not a capture oracle.
fn bind_value(value_type: i32, name: Option<&str>) -> Result<serde_json::Value, String> {
    match i16::try_from(value_type) {
        Ok(SQL_C_SLONG) => Ok(json!({"integer": 0})),
        Ok(SQL_C_DOUBLE) => Ok(json!({"double": 0.0})),
        Ok(SQL_C_TYPE_TIMESTAMP) => Ok(json!({"timestamp": "2023-01-01T00:00:00"})),
        _ => Err(format!(
            "SQLBindParameter: unsupported C value type {} ({}); \
             only SQL_C_SLONG, SQL_C_DOUBLE, and SQL_C_TYPE_TIMESTAMP are supported",
            name.unwrap_or("unknown"),
            value_type
        )),
    }
}

fn first_handle_arg(call: &Call) -> Option<(u64, &str)> {
    let arg = call.args.first()?;
    let label = arg.label.as_str();
    if label.contains("HENV") || label.contains("HDBC") || label.contains("HSTMT") {
        trace::pointer_value(&arg.value).map(|raw| (raw, label))
    } else {
        None
    }
}

fn base_from_label(label: &str) -> Option<(&'static str, Option<&'static str>)> {
    if label.contains("HENV") {
        Some(("env", None))
    } else if label.contains("HDBC") {
        Some(("dbc", Some("env")))
    } else if label.contains("HSTMT") {
        Some(("stmt", Some("dbc")))
    } else {
        None
    }
}

fn base_from_handle_type(handle_type: i32) -> Option<(&'static str, Option<&'static str>)> {
    match handle_type {
        1 => Some(("env", None)),
        2 => Some(("dbc", Some("env"))),
        3 => Some(("stmt", Some("dbc"))),
        _ => None,
    }
}

/// Bind a symbol for a handle whose allocation the trace lost, adding the
/// synthesized `SQLAllocHandle` step that creates it.
fn infer_symbol(
    base: &'static str,
    parent: Option<&'static str>,
    handles: &mut HashMap<u64, String>,
    synthesized: &mut Vec<Step>,
    index: usize,
) -> Result<String, String> {
    if let Some(parent) = parent
        && !handles.values().any(|symbol| symbol == parent)
    {
        return Err(format!(
            "cannot reconstruct the {base} allocation: its {parent} parent is not bound"
        ));
    }
    let symbol = unique_symbol(base, handles);
    let handle_type = match base {
        "env" => 1,
        "dbc" => 2,
        _ => 3,
    };
    synthesized.push(Step {
        id: format!("{:03}a-alloc_{base}_synthesized", index + 1),
        call: "SQLAllocHandle".to_owned(),
        dm_only: false,
        synthesized: true,
        args: Args {
            handle: Some(symbol.clone()),
            input_handle: parent.map(str::to_owned),
            handle_type: Some(handle_type),
            handle_type_name: Some(
                match base {
                    "env" => "SQL_HANDLE_ENV",
                    "dbc" => "SQL_HANDLE_DBC",
                    _ => "SQL_HANDLE_STMT",
                }
                .to_owned(),
            ),
            ..Args::default()
        },
        expect: Expect::default(),
    });
    Ok(symbol)
}

fn arg(call: &Call, index: usize) -> Option<&str> {
    call.args.get(index).map(|arg| arg.value.as_str())
}

fn arg_integer(call: &Call, index: usize) -> Option<i64> {
    arg(call, index).and_then(trace::leading_integer)
}

fn arg_angle_name(call: &Call, index: usize) -> Option<String> {
    arg(call, index).and_then(trace::angle_name)
}

/// Read one wide catalog filter. A null pointer is the unconstrained filter
/// (an omitted field); a zero-length buffer is the empty string; otherwise the
/// quoted text is the filter value.
fn wide_filter(call: &Call, index: usize) -> Option<String> {
    let value = arg(call, index)?;
    if value.contains("<null pointer>") {
        return None;
    }
    if value.contains("<zero length>") {
        return Some(String::new());
    }
    trace::quoted(value).map(|(_, text)| text)
}

fn arg_handle(call: &Call, index: usize) -> Option<u64> {
    arg(call, index).and_then(trace::pointer_value)
}

fn output_handle(call: &Call, index: usize) -> Option<u64> {
    arg(call, index)
        .and_then(trace::output_value)
        .and_then(trace::pointer_value)
}

fn output_integer(call: &Call, index: usize) -> Option<i64> {
    arg(call, index).and_then(trace::output_integer)
}

fn symbol_for(call: &Call, index: usize, handles: &HashMap<u64, String>) -> Option<String> {
    arg_handle(call, index).and_then(|raw| handles.get(&raw).cloned())
}

fn unique_symbol(base: &str, handles: &HashMap<u64, String>) -> String {
    let used: HashSet<&str> = handles.values().map(String::as_str).collect();
    if !used.contains(base) {
        return base.to_owned();
    }
    let mut index = 2;
    loop {
        let candidate = format!("{base}{index}");
        if !used.contains(candidate.as_str()) {
            return candidate;
        }
        index += 1;
    }
}

/// Store an attribute's scalar value. A non-null pointer is recorded as a
/// placeholder, never as an address.
fn attribute_value(call: &Call, index: usize) -> Option<serde_json::Value> {
    let value = arg(call, index)?;
    if let Some(integer) = trace::leading_integer(value)
        && !value.trim_start().starts_with("0x")
    {
        return Some(json!(integer));
    }
    if value.trim() == "0x0000000000000000" || value.contains("null pointer") {
        return Some(serde_json::Value::Null);
    }
    Some(json!("<pointer>"))
}

fn short_id(call: &Call, args: &Args) -> String {
    match call.function.as_str() {
        "SQLAllocHandle" => match args.handle_type {
            Some(1) => "alloc_env".to_owned(),
            Some(2) => "alloc_dbc".to_owned(),
            Some(3) => "alloc_stmt".to_owned(),
            _ => "alloc_handle".to_owned(),
        },
        "SQLFreeHandle" => format!(
            "free_{}",
            sanitize(args.handle_type_name.as_deref().unwrap_or("handle"))
        ),
        "SQLSetEnvAttr" => match args.attribute {
            Some(200) => "set_env_odbc_version".to_owned(),
            Some(201) => "set_env_connection_pooling".to_owned(),
            _ => "set_env_attr".to_owned(),
        },
        "SQLDriverConnectW" => "connect".to_owned(),
        "SQLGetInfoW" => {
            let info = args
                .info_type_name
                .clone()
                .or_else(|| args.info_type.map(|value| value.to_string()))
                .unwrap_or_else(|| "unknown".to_owned());
            format!("get_info_{}", sanitize(&info))
        }
        "SQLExecDirectW" => "exec_direct".to_owned(),
        "SQLNumResultCols" => "num_result_cols".to_owned(),
        "SQLColAttributeW" => format!(
            "col_attribute_{}_{}",
            args.column.unwrap_or(0),
            sanitize(args.field_name.as_deref().unwrap_or("field"))
        ),
        "SQLGetFunctions" => "get_functions".to_owned(),
        "SQLSetConnectAttrW" => "set_connect_attr".to_owned(),
        "SQLSetStmtAttrW" => "set_stmt_attr".to_owned(),
        "SQLFetch" => "fetch".to_owned(),
        "SQLGetData" => format!(
            "get_data_{}_{}",
            args.column.unwrap_or(0),
            sanitize(args.target_type_name.as_deref().unwrap_or("target"))
        ),
        "SQLBindParameter" => format!("bind_parameter_{}", args.parameter.unwrap_or(0)),
        "SQLMoreResults" => "more_results".to_owned(),
        "SQLDisconnect" => "disconnect".to_owned(),
        "SQLTablesW" => "tables".to_owned(),
        "SQLColumnsW" => "columns".to_owned(),
        "SQLPrimaryKeysW" => "primary_keys".to_owned(),
        "SQLForeignKeysW" => "foreign_keys".to_owned(),
        "SQLGetTypeInfo" => "get_type_info".to_owned(),
        "SQLGetDiagRecW" => format!("get_diag_rec_{}", args.record_number.unwrap_or(0)),
        other => sanitize(other),
    }
}

/// The DM prints CRLF as `\ d\ a`; the decoded text uses those line breaks.
/// The fixture keeps the statement's semantics and drops the line breaks and
/// trailing NUL so the report is readable.
fn normalize_sql(text: &str) -> String {
    text.trim_end_matches('\0')
        .replace("\r\n", " ")
        .trim()
        .to_owned()
}

fn sanitize(text: &str) -> String {
    text.trim()
        .trim_start_matches("SQL_")
        .to_ascii_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(name: &str, thread: &str, steps: Vec<Step>) -> Session {
        Session {
            name: name.to_owned(),
            process: "test".to_owned(),
            thread: thread.to_owned(),
            steps,
        }
    }

    fn step(id: &str, call: &str) -> Step {
        Step {
            id: id.to_owned(),
            call: call.to_owned(),
            dm_only: false,
            synthesized: false,
            args: Args::default(),
            expect: Expect::default(),
        }
    }

    #[test]
    fn sample_sql_maps_only_the_exact_import_shapes() {
        assert_eq!(
            sample_sql_for(
                "select \"order_id\",     \"customer_id\",     \"revenue\",     \"order_ts\",     \
                 \"discount_rate\",     \"quantity\",     \"paid\" \
                 from \"flex_odbc_test\".\"dbo\".\"orders\""
            ),
            Some(ORDERS_SAMPLE_SQL)
        );
        assert_eq!(
            sample_sql_for(
                "select \"customer_id\",     \"name\",     \"country\",     \"created_at\",     \
                 \"credit_limit\",     \"active\",     \"rating\" \
                 from \"flex_odbc_test\".\"dbo\".\"customers\""
            ),
            Some(CUSTOMERS_SAMPLE_SQL)
        );
        assert_eq!(
            sample_sql_for(
                "select top 10 \"order_id\", \"customer_id\", \"revenue\", \"order_ts\", \
                 \"discount_rate\", \"quantity\", \"paid\" from \"db\".\"dbo\".\"orders\""
            ),
            Some(ORDERS_SAMPLE_SQL)
        );
        assert_eq!(sample_sql_for("select 1"), None);
    }

    #[test]
    fn sample_sql_maps_the_captured_order_by_shape() {
        // The trace's argument is one line ending with the primary-key order
        // and a trailing NUL.
        let orders = "select \"order_id\",     \"customer_id\",     \"revenue\",     \
                      \"order_ts\",     \"discount_rate\",     \"quantity\",     \"paid\" \
                      from \"flex_odbc_test\".\"dbo\".\"orders\" order by \"order_id\"\0";
        assert_eq!(sample_sql_for(orders), Some(ORDERS_SAMPLE_SQL));

        let customers = "select \"customer_id\",     \"name\",     \"country\",     \
                         \"created_at\",     \"credit_limit\",     \"active\",     \"rating\" \
                         from \"flex_odbc_test\".\"dbo\".\"customers\" order by \"customer_id\"\0";
        assert_eq!(sample_sql_for(customers), Some(CUSTOMERS_SAMPLE_SQL));

        // The raw text may still carry the trace's CRLF line breaks.
        let multiline = "select \"order_id\",     \"customer_id\",     \"revenue\",     \
                         \"order_ts\",     \"discount_rate\",     \"quantity\",     \"paid\"\r\n\
                         from \"flex_odbc_test\".\"dbo\".\"orders\"\r\n\
                         order by \"order_id\"\0";
        assert_eq!(sample_sql_for(multiline), Some(ORDERS_SAMPLE_SQL));

        for sql in [
            // The order key is not the table's primary key.
            "select \"order_id\", \"customer_id\", \"revenue\", \"order_ts\", \"discount_rate\", \
             \"quantity\", \"paid\" from \"flex_odbc_test\".\"dbo\".\"orders\" \
             order by \"customer_id\"",
            // A second order key.
            "select \"order_id\", \"customer_id\", \"revenue\", \"order_ts\", \"discount_rate\", \
             \"quantity\", \"paid\" from \"flex_odbc_test\".\"dbo\".\"orders\" \
             order by \"order_id\", \"customer_id\"",
            // A clause after the table.
            "select \"order_id\", \"customer_id\", \"revenue\", \"order_ts\", \"discount_rate\", \
             \"quantity\", \"paid\" from \"flex_odbc_test\".\"dbo\".\"orders\" with (nolock)",
            // A trailing WHERE.
            "select \"order_id\", \"customer_id\", \"revenue\", \"order_ts\", \"discount_rate\", \
             \"quantity\", \"paid\" from \"flex_odbc_test\".\"dbo\".\"orders\" where 1 = 1",
        ] {
            assert_eq!(sample_sql_for(sql), None, "{sql}");
        }
    }

    #[test]
    fn analytics_statements_do_not_map_to_the_sample_catalog() {
        for sql in [
            // A subset of the table's columns is not the import shape.
            "select \"order_id\" from \"flex_odbc_test\".\"dbo\".\"orders\"",
            // Aggregate.
            "select count(?) from \"flex_odbc_test\".\"dbo\".\"orders\"",
            // Group by.
            "select \"country\" from \"flex_odbc_test\".\"dbo\".\"orders\" group by \"country\"",
            // Join.
            "select * from \"flex_odbc_test\".\"dbo\".\"customers\" c join \
             \"flex_odbc_test\".\"dbo\".\"orders\" o on 1 = 1",
            // CASE and CONVERT.
            "select case when 1 = 1 then 1 end from \"flex_odbc_test\".\"dbo\".\"orders\"",
            "select convert(varchar, 1) from \"flex_odbc_test\".\"dbo\".\"orders\"",
            // DISTINCT.
            "select distinct \"country\" from \"flex_odbc_test\".\"dbo\".\"orders\"",
            // WHERE.
            "select \"order_id\" from \"flex_odbc_test\".\"dbo\".\"orders\" where 1 = 1",
            // Two tables without a JOIN keyword.
            "select * from \"flex_odbc_test\".\"dbo\".\"orders\", \
             \"flex_odbc_test\".\"dbo\".\"customers\"",
            // Not catalog-qualified.
            "select \"order_id\" from \"dbo\".\"orders\"",
        ] {
            assert_eq!(sample_sql_for(sql), None, "{sql}");
        }
    }

    #[test]
    fn table_select_detection_tolerates_crlf() {
        assert!(is_table_select(
            "select x\r\nfrom \"flex_odbc_test\".\"dbo\".\"orders\""
        ));
        assert!(is_table_select("select x from \"a\".\"dbo\".\"customers\""));
        assert!(!is_table_select("select 1"));
        assert!(!is_table_select("select * from \"sometable\" where 1 = 1"));
    }

    #[test]
    fn character_fields_match_the_odbc_header() {
        assert!(is_character_field(14));
        assert!(is_character_field(1011));
        assert!(is_character_field(18));
        assert!(!is_character_field(2));
        assert!(!is_character_field(1008));
    }

    fn bind_call(value_type: i32, value_type_name: &str, has_exit: bool) -> Call {
        Call {
            process: "test".to_owned(),
            thread: "1234-5678".to_owned(),
            function: "SQLBindParameter".to_owned(),
            line: 1,
            return_code: has_exit.then_some(0),
            return_name: has_exit.then(|| "SQL_SUCCESS".to_owned()),
            args: vec![
                trace::Arg {
                    label: "HSTMT".to_owned(),
                    value: "0x00000000000000aa".to_owned(),
                },
                trace::Arg {
                    label: "UWORD".to_owned(),
                    value: "1".to_owned(),
                },
                trace::Arg {
                    label: "SWORD".to_owned(),
                    value: "1 <SQL_PARAM_INPUT>".to_owned(),
                },
                trace::Arg {
                    label: "SWORD".to_owned(),
                    value: format!("{value_type} <{value_type_name}>"),
                },
                trace::Arg {
                    label: "SWORD".to_owned(),
                    value: "4 <SQL_INTEGER>".to_owned(),
                },
                trace::Arg {
                    label: "SQLULEN".to_owned(),
                    value: "10".to_owned(),
                },
                trace::Arg {
                    label: "SWORD".to_owned(),
                    value: "0".to_owned(),
                },
                trace::Arg {
                    label: "PTR".to_owned(),
                    value: "0x0000000000001234".to_owned(),
                },
                trace::Arg {
                    label: "SQLLEN".to_owned(),
                    value: "8".to_owned(),
                },
                trace::Arg {
                    label: "SQLLEN *".to_owned(),
                    value: "0x0000000000004321 (0)".to_owned(),
                },
            ],
            diagnostics: Vec::new(),
            has_exit,
        }
    }

    fn build_bind(value_type: i32, value_type_name: &str, has_exit: bool) -> Step {
        let mut handles = HashMap::from([(0xaa, "stmt".to_owned())]);
        let steps = build_step(
            &bind_call(value_type, value_type_name, has_exit),
            0,
            &mut handles,
        )
        .expect("bind step");
        assert_eq!(steps.len(), 1);
        steps.into_iter().next().expect("one step")
    }

    #[test]
    fn bind_extraction_records_the_fields_and_synthesizes_the_value() {
        let slong = build_bind(SQL_C_SLONG as i32, "SQL_C_SLONG", true);
        assert_eq!(slong.call, "SQLBindParameter");
        assert_eq!(slong.args.handle.as_deref(), Some("stmt"));
        assert_eq!(slong.args.parameter, Some(1));
        assert_eq!(slong.args.input_output_type, Some(1));
        assert_eq!(
            slong.args.input_output_type_name.as_deref(),
            Some("SQL_PARAM_INPUT")
        );
        assert_eq!(slong.args.value_type_name.as_deref(), Some("SQL_C_SLONG"));
        assert_eq!(slong.args.parameter_type, Some(4));
        assert_eq!(
            slong.args.parameter_type_name.as_deref(),
            Some("SQL_INTEGER")
        );
        assert_eq!(slong.args.column_size, Some(10));
        assert_eq!(slong.args.decimal_digits, Some(0));
        assert_eq!(slong.args.buffer_length, Some(8));
        assert_eq!(slong.args.value, Some(json!({"integer": 0})));
        assert_eq!(slong.id, "001-bind_parameter_1");

        let double = build_bind(SQL_C_DOUBLE as i32, "SQL_C_DOUBLE", true);
        assert_eq!(double.args.value, Some(json!({"double": 0.0})));

        let timestamp = build_bind(SQL_C_TYPE_TIMESTAMP as i32, "SQL_C_TYPE_TIMESTAMP", true);
        assert_eq!(
            timestamp.args.value,
            Some(json!({"timestamp": "2023-01-01T00:00:00"}))
        );
    }

    #[test]
    fn bind_extraction_tolerates_a_missing_exit() {
        let step = build_bind(SQL_C_SLONG as i32, "SQL_C_SLONG", false);
        assert_eq!(step.expect.return_code, None);
        assert_eq!(step.args.value, Some(json!({"integer": 0})));
    }

    #[test]
    fn bind_extraction_rejects_an_unsupported_c_type() {
        let mut handles = HashMap::from([(0xaa, "stmt".to_owned())]);
        let error = build_step(&bind_call(1, "SQL_C_CHAR", true), 0, &mut handles)
            .expect_err("text binds are not synthesized");
        assert!(error.contains("SQLBindParameter"), "{error}");
        assert!(error.contains("SQL_C_CHAR"), "{error}");
    }

    #[test]
    fn validation_rejects_a_bind_without_its_fields() {
        let fixture = Fixture {
            schema_version: SCHEMA_VERSION,
            captured_with: CapturedWith::default(),
            known_missing_functions: Vec::new(),
            sessions: vec![session("orders", "1234-5678", {
                let mut step = step("001-bind_parameter_1", "SQLBindParameter");
                step.args.parameter = Some(0);
                vec![step]
            })],
        };
        let error = fixture.validate().expect_err("incomplete bind should fail");
        assert!(error.contains("parameter number"), "{error}");
    }

    #[test]
    fn validation_rejects_raw_pointer_handles() {
        let fixture = Fixture {
            schema_version: SCHEMA_VERSION,
            captured_with: CapturedWith::default(),
            known_missing_functions: Vec::new(),
            sessions: vec![session("orders", "1234-5678", {
                let mut step = step("001", "SQLFetch");
                step.args.handle = Some("0x0000000000001234".to_owned());
                vec![step]
            })],
        };
        let error = fixture.validate().expect_err("raw pointer should fail");
        assert!(error.contains("raw pointer"), "{error}");
    }

    #[test]
    fn validation_rejects_unredacted_connection_strings() {
        let fixture = Fixture {
            schema_version: SCHEMA_VERSION,
            captured_with: CapturedWith::default(),
            known_missing_functions: Vec::new(),
            sessions: vec![session("orders", "1234-5678", {
                let mut step = step("001", "SQLDriverConnectW");
                step.args.connection_string = Some("DSN=x;UID=me;PWD=secret".to_owned());
                vec![step]
            })],
        };
        let error = fixture.validate().expect_err("credential should fail");
        assert!(error.contains("unredacted connection string"), "{error}");
    }

    #[test]
    fn validation_rejects_duplicate_session_names() {
        let fixture = Fixture {
            schema_version: SCHEMA_VERSION,
            captured_with: CapturedWith::default(),
            known_missing_functions: Vec::new(),
            sessions: vec![
                session("orders", "1111-1111", vec![step("001", "SQLFetch")]),
                session("orders", "2222-2222", vec![step("001", "SQLFetch")]),
            ],
        };
        let error = fixture.validate().expect_err("duplicate name should fail");
        assert!(error.contains("duplicate session name"), "{error}");
    }

    #[test]
    fn round_trip_preserves_the_fixture() {
        let fixture = Fixture {
            schema_version: SCHEMA_VERSION,
            captured_with: CapturedWith {
                tool: "test".to_owned(),
                ..CapturedWith::default()
            },
            known_missing_functions: vec!["SQLGetInfoW".to_owned()],
            sessions: vec![session(
                "orders",
                "1234-5678",
                vec![step("001", "SQLFetch")],
            )],
        };
        let text = serde_json::to_string(&fixture).expect("serialize");
        let parsed: Fixture = serde_json::from_str(&text).expect("deserialize");
        assert_eq!(parsed.sessions.len(), 1);
        assert_eq!(parsed.known_missing_functions, vec!["SQLGetInfoW"]);
    }
}
