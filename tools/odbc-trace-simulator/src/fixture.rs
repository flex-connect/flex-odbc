//! The normalized, credential-free trace fixture.
//!
//! `extract` writes this schema from a raw ODBC Driver Manager trace; `replay`
//! reads it and drives the driver. Every handle is symbolic (`env`, `dbc`,
//! `stmt`); raw addresses never reach the file.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::json;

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
                    && !connection_string.starts_with("******")
                    && !connection_string.is_empty()
                {
                    return Err(format!(
                        "session '{}' step '{}' stores an unredacted connection string",
                        session.name, step.id
                    ));
                }
            }
        }
        Ok(())
    }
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
/// query, if the statement is one of the two imported tables. The original SQL
/// is never changed; the mapping is only what direct replay executes.
pub fn sample_sql_for(sql: &str) -> Option<&'static str> {
    let lower = sql.to_ascii_lowercase();
    let orders = lower.contains("orders");
    let customers = lower.contains("customers");
    match (orders, customers) {
        (true, false) => Some(ORDERS_SAMPLE_SQL),
        (false, true) => Some(CUSTOMERS_SAMPLE_SQL),
        _ => None,
    }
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
        tool: "odbc-trace-simulator/1".to_owned(),
        application,
        mode: mode.unwrap_or("import").to_owned(),
        driver,
        driver_version,
        dbms,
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
            let sql = trace::call_sql(call)?;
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
        "SQLSetConnectAttrW" => {
            args.handle = symbol_for(call, 0, handles);
            args.attribute = arg_integer(call, 1).and_then(|value| i32::try_from(value).ok());
            args.attribute_name = arg_angle_name(call, 1);
            args.value = attribute_value(call, 2);
            args.string_length = arg_integer(call, 3);
        }
        "SQLSetStmtAttrW" => {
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
        "SQLMoreResults" => "more_results".to_owned(),
        "SQLDisconnect" => "disconnect".to_owned(),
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
    fn sample_sql_maps_the_two_import_queries() {
        assert_eq!(
            sample_sql_for("select \"order_id\" from \"flex_odbc_test\".\"dbo\".\"orders\""),
            Some(ORDERS_SAMPLE_SQL)
        );
        assert_eq!(
            sample_sql_for("select \"customer_id\" from \"flex_odbc_test\".\"dbo\".\"customers\""),
            Some(CUSTOMERS_SAMPLE_SQL)
        );
        assert_eq!(sample_sql_for("select 1"), None);
        // A join names both tables, so it is not a single-table mapping.
        assert_eq!(
            sample_sql_for("select * from customers c join orders o on 1 = 1"),
            None
        );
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
