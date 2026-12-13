//! Parser for the Windows ODBC Driver Manager's `SQL.LOG` trace.
//!
//! The trace is line-oriented but deeply interleaved: blocks from many
//! process/thread pairs appear between a session's calls, lines can wrap, and
//! an `ENTER` or `EXIT` line can be missing entirely. Calls are therefore
//! keyed by thread (the process prefix can be truncated by the trace
//! formatter) and paired in file order; an unpaired `ENTER` becomes a call
//! without an observed return, and an unpaired `EXIT` becomes a call without
//! observed inputs.
//!
//! Text arguments are the DM's display form. It escapes bytes as `\` followed
//! by two hexadecimal digits, with a space standing in for a leading zero:
//! `\ d\ a` is CR LF (0x0D 0x0A) and `\ 0` is NUL.

use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Labels the DM trace uses for the argument positions this tool understands.
/// Anything else is a wrapped fragment and is ignored.
const ARG_LABELS: &[&str] = &[
    "DIAG",
    "HSTMT",
    "SWORD",
    "SWORD *",
    "UWORD",
    "UWORD *",
    "PTR",
    "SQLLEN",
    "SQLLEN *",
    "SQLULEN",
    "SQLSMALLINT",
    "SQLSMALLINT *",
    "SQLPOINTER",
    "SQLHSTMT",
    "SQLHDBC",
    "SQLHENV",
    "SQLHANDLE",
    "SQLHANDLE *",
    "HDBC",
    "HENV",
    "HWND",
    "SQLINTEGER",
    "SQLINTEGER *",
    "SDWORD",
    "WCHAR *",
    "SQLWCHAR *",
];

/// One traced call after pairing its `ENTER` and `EXIT` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub process: String,
    pub thread: String,
    pub function: String,
    pub line: usize,
    /// The return code from the `EXIT` line, when it was captured.
    pub return_code: Option<i32>,
    pub return_name: Option<String>,
    /// The `EXIT` argument block when present, otherwise the `ENTER` block.
    pub args: Vec<Arg>,
    pub diagnostics: Vec<Diagnostic>,
    pub has_exit: bool,
}

/// One `label value` line from an argument block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arg {
    pub label: String,
    pub value: String,
}

/// One `DIAG [state] message` record on an `EXIT` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub sql_state: String,
    pub message: String,
}

/// A parsed trace.
#[derive(Debug, Clone, Default)]
pub struct Trace {
    calls: Vec<Call>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Enter,
    Exit,
}

#[derive(Debug, Clone)]
struct RawCall {
    process: String,
    thread: String,
    function: String,
    kind: Kind,
    line: usize,
    args: Vec<Arg>,
    diagnostics: Vec<Diagnostic>,
    return_code: Option<i32>,
    return_name: Option<String>,
}

impl Trace {
    /// Parse the trace text.
    pub fn parse(text: &str) -> Self {
        let raw = parse_raw(text);
        let calls = pair(raw);
        Self { calls }
    }

    /// Every call, in file order.
    pub fn calls(&self) -> &[Call] {
        &self.calls
    }

    /// The calls of one thread, in trace order.
    pub fn calls_for(&self, thread: &str) -> Vec<&Call> {
        self.calls
            .iter()
            .filter(|call| call.thread == thread)
            .collect()
    }

    /// The process name seen for a thread.
    pub fn process_for(&self, thread: &str) -> Option<&str> {
        self.calls
            .iter()
            .find(|call| call.thread == thread)
            .map(|call| call.process.as_str())
    }

    /// Function names observed in the trace, sorted and filtered to plausible
    /// ODBC entrypoints (wrapped fragments are not names).
    pub fn observed_functions(&self) -> BTreeSet<String> {
        self.calls
            .iter()
            .map(|call| call.function.clone())
            .filter(|function| is_plausible_function(function))
            .collect()
    }

    /// Select the last two sessions that execute a table `SELECT`.
    ///
    /// A session is a process/thread pair. "Table SELECT" means an
    /// `SQLExecDirect` statement that names a quoted `dbo` table. When
    /// `requested` is non-empty it is returned as-is, after validating that the
    /// thread exists.
    pub fn select_sessions(&self, requested: &[String]) -> Result<Vec<String>, String> {
        if !requested.is_empty() {
            for thread in requested {
                if self.process_for(thread).is_none() {
                    return Err(format!("thread '{thread}' does not appear in the trace"));
                }
            }
            return Ok(requested.to_vec());
        }

        // For each thread, the line of its last table SELECT.
        let mut last_select: BTreeMap<String, usize> = BTreeMap::new();
        for call in &self.calls {
            if !matches!(call.function.as_str(), "SQLExecDirect" | "SQLExecDirectW") {
                continue;
            }
            let Some(sql) = call_sql(call) else {
                continue;
            };
            if crate::fixture::is_table_select(&sql) {
                let entry = last_select.entry(call.thread.clone()).or_insert(call.line);
                *entry = (*entry).max(call.line);
            }
        }

        let mut sessions: Vec<(usize, String)> = last_select
            .into_iter()
            .map(|(thread, line)| (line, thread))
            .collect();
        sessions.sort();
        if sessions.len() < 2 {
            return Err(format!(
                "found {} session(s) that execute a table SELECT; expected at least 2",
                sessions.len()
            ));
        }
        Ok(sessions[sessions.len() - 2..]
            .iter()
            .map(|(_, thread)| thread.clone())
            .collect())
    }
}

fn parse_raw(text: &str) -> Vec<RawCall> {
    let mut raw = Vec::new();
    let mut current: Option<RawCall> = None;

    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        if let Some(header) = parse_header(line, line_number) {
            if let Some(previous) = current.take() {
                raw.push(previous);
            }
            current = Some(header);
            continue;
        }

        let Some(call) = current.as_mut() else {
            continue;
        };

        let Some(rest) = line.strip_prefix("\t\t") else {
            // A blank line or a wrapped fragment. Keep the block open until
            // the next header: the DM repeats a call's arguments across the
            // blank lines that separate diagnostics.
            continue;
        };

        if rest.starts_with("DIAG [")
            && let Some(diagnostic) = parse_diagnostic(rest)
        {
            call.diagnostics.push(diagnostic);
            continue;
        }

        if let Some(arg) = parse_arg(rest)
            && ARG_LABELS.contains(&arg.label.as_str())
        {
            call.args.push(arg);
        }
    }

    if let Some(call) = current {
        raw.push(call);
    }
    raw
}

fn parse_header(line: &str, line_number: usize) -> Option<RawCall> {
    let tab = line.find('\t')?;
    let prefix = &line[..tab];
    let rest = line[tab + 1..].trim_end();

    let thread = prefix.split_whitespace().last()?;
    if !is_thread(thread) {
        return None;
    }
    let process = prefix[..prefix.len() - thread.len()].trim_end().to_owned();

    let (kind, rest) = if let Some(rest) = rest.strip_prefix("ENTER") {
        (Kind::Enter, rest.trim())
    } else {
        let rest = rest.strip_prefix("EXIT")?;
        (Kind::Exit, rest.trim())
    };

    let (function, return_code, return_name) = if kind == Kind::Enter {
        (rest.trim().to_owned(), None, None)
    } else {
        let (function, codes) = rest.split_once(" with return code ")?;
        let (code, name) = parse_return_code(codes.trim())?;
        (function.trim().to_owned(), Some(code), Some(name))
    };

    if function.is_empty() {
        return None;
    }

    Some(RawCall {
        process,
        thread: thread.to_owned(),
        function,
        kind,
        line: line_number,
        args: Vec::new(),
        diagnostics: Vec::new(),
        return_code,
        return_name,
    })
}

fn parse_return_code(text: &str) -> Option<(i32, String)> {
    let open = text.find('(')?;
    let close = text[open..].find(')')? + open;
    let code: i32 = text[..open].trim().parse().ok()?;
    let name = text[open + 1..close].trim().to_owned();
    Some((code, name))
}

fn parse_arg(rest: &str) -> Option<Arg> {
    let rest = rest.trim_end();
    let mut split = None;
    let bytes: Vec<char> = rest.chars().collect();
    for index in 0..bytes.len().saturating_sub(1) {
        if bytes[index] == ' ' && bytes[index + 1] == ' ' {
            split = Some(index);
            break;
        }
    }
    let split = split?;
    let label: String = bytes[..split].iter().collect();
    let value: String = bytes[split..].iter().collect();
    let label = label.trim().to_owned();
    let value = value.trim().to_owned();
    if label.is_empty() {
        return None;
    }
    Some(Arg { label, value })
}

fn parse_diagnostic(rest: &str) -> Option<Diagnostic> {
    let rest = rest.strip_prefix("DIAG [")?;
    let close = rest.find(']')?;
    let sql_state = rest[..close].trim().to_owned();
    let message = rest[close + 1..].trim().to_owned();
    Some(Diagnostic { sql_state, message })
}

fn pair(raw: Vec<RawCall>) -> Vec<Call> {
    let mut open: HashMap<String, RawCall> = HashMap::new();
    let mut paired: Vec<Call> = Vec::new();

    for call in raw {
        let thread = call.thread.clone();
        match call.kind {
            Kind::Enter => {
                if let Some(previous) = open.remove(&thread) {
                    paired.push(into_call(previous, None));
                }
                open.insert(thread, call);
            }
            Kind::Exit => match open.remove(&thread) {
                Some(previous) if previous.function == call.function => {
                    paired.push(into_call(previous, Some(call)));
                }
                Some(previous) => {
                    paired.push(into_call(previous, None));
                    paired.push(exit_only_call(call));
                }
                None => paired.push(exit_only_call(call)),
            },
        }
    }

    for (_, call) in open {
        paired.push(into_call(call, None));
    }

    paired.sort_by_key(|call| call.line);
    paired
}

/// Combine an `ENTER` with its matching `EXIT` (if any). The `EXIT` block
/// carries the output values and repeats the inputs, so it wins.
fn into_call(enter: RawCall, exit: Option<RawCall>) -> Call {
    let (args, diagnostics, return_code, return_name, has_exit) = match exit {
        Some(exit) => (
            if exit.args.is_empty() {
                enter.args
            } else {
                exit.args
            },
            exit.diagnostics,
            exit.return_code,
            exit.return_name,
            true,
        ),
        None => (enter.args, enter.diagnostics, None, None, false),
    };

    Call {
        process: enter.process,
        thread: enter.thread,
        function: enter.function,
        line: enter.line,
        return_code,
        return_name,
        args,
        diagnostics,
        has_exit,
    }
}

/// An `EXIT` whose matching `ENTER` is missing still carries a return code and
/// the complete argument block.
fn exit_only_call(call: RawCall) -> Call {
    Call {
        process: call.process,
        thread: call.thread,
        function: call.function,
        line: call.line,
        return_code: call.return_code,
        return_name: call.return_name,
        args: call.args,
        diagnostics: call.diagnostics,
        has_exit: true,
    }
}

fn is_thread(text: &str) -> bool {
    // The trace's thread ids are two hexadecimal groups of up to eight digits
    // (`68dc-3d10`, `be4-1f34`, `1d78-96c`).
    let Some((left, right)) = text.split_once('-') else {
        return false;
    };
    !left.is_empty()
        && !right.is_empty()
        && left.len() <= 8
        && right.len() <= 8
        && left.bytes().all(|byte| byte.is_ascii_hexdigit())
        && right.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_plausible_function(function: &str) -> bool {
    function.len() >= 8
        && function.starts_with("SQL")
        && function
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
}

// -------------------------------------------------------------------------
// Argument decoding
// -------------------------------------------------------------------------

/// The leading integer of an argument value (`3 <SQL_OV_ODBC3>`, `-3`, ...).
pub fn leading_integer(value: &str) -> Option<i64> {
    let value = value.trim();
    let end = value
        .char_indices()
        .find(|(index, character)| {
            !(*character == '-' && *index == 0) && !character.is_ascii_digit()
        })
        .map(|(index, _)| index)
        .unwrap_or(value.len());
    value[..end].parse().ok()
}

/// The symbolic name in angle brackets (`3 <SQL_OV_ODBC3>`), if any.
pub fn angle_name(value: &str) -> Option<String> {
    let open = value.find('<')?;
    let close = value[open..].find('>')? + open;
    Some(value[open + 1..close].trim().to_owned())
}

/// A leading `0x...` pointer value, used only for handle lookup.
pub fn pointer_value(value: &str) -> Option<u64> {
    let value = value.trim();
    let rest = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))?;
    let end = rest
        .find(|character: char| !character.is_ascii_hexdigit())
        .unwrap_or(rest.len());
    u64::from_str_radix(&rest[..end], 16).ok()
}

/// The parenthesized output value (`0x... ( 0x...)`, `0x... (7)`).
pub fn output_value(value: &str) -> Option<&str> {
    let open = value.find('(')?;
    let close = value[open..].find(')')? + open;
    Some(value[open + 1..close].trim())
}

/// The parenthesized output value as an integer, accepting `0x` hex.
pub fn output_integer(value: &str) -> Option<i64> {
    let value = output_value(value)?;
    if let Some(hex) = value.strip_prefix("0x") {
        i64::from_str_radix(hex, 16).ok()
    } else {
        value.parse().ok()
    }
}

/// The `[ length] "text"` payload of a pointer argument. Returns the decoded
/// text and the length the DM reported.
pub fn quoted(value: &str) -> Option<(Option<i64>, String)> {
    let (length, text) = match (value.find('['), value.rfind('"')) {
        (Some(open), Some(close)) if close > open => {
            let length = value[open + 1..]
                .find(']')
                .and_then(|end| value[open + 1..open + 1 + end].trim().parse().ok());
            (length, &value[open..])
        }
        _ => return None,
    };
    let quote = text.find('"')?;
    let text = &text[quote + 1..];
    let text = text.strip_suffix('"').unwrap_or(text);
    Some((length, unescape(text)))
}

/// Decode the DM's byte escapes and return UTF-8 text.
pub fn unescape(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let characters: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        if character == '\\' && index + 2 < characters.len() {
            let high = if characters[index + 1] == ' ' {
                '0'
            } else {
                characters[index + 1]
            };
            let low = characters[index + 2];
            if let (Some(high), Some(low)) = (high.to_digit(16), low.to_digit(16)) {
                bytes.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        let mut buffer = [0u8; 4];
        bytes.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
        index += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The SQL text of an `SQLExecDirect` call.
pub fn call_sql(call: &Call) -> Option<String> {
    match call.function.as_str() {
        "SQLExecDirect" | "SQLExecDirectW" => call
            .args
            .get(1)
            .and_then(|arg| quoted(&arg.value))
            .map(|(_, text)| text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACE: &str = r#"Microsoft.Mashu 1111-aaaa	ENTER SQLAllocHandle
		SQLSMALLINT                  1 <SQL_HANDLE_ENV>
		SQLHANDLE           0x0000000000000000
		SQLHANDLE *         0x0000000000001000

Microsoft.Mashu 2222-bbbb	ENTER SQLAllocHandle
		SQLSMALLINT                  1 <SQL_HANDLE_ENV>
		SQLHANDLE           0x0000000000000000
		SQLHANDLE *         0x0000000000002000

Microsoft.Mashu 1111-aaaa	EXIT  SQLAllocHandle  with return code 0 (SQL_SUCCESS)
		SQLSMALLINT                  1 <SQL_HANDLE_ENV>
		SQLHANDLE           0x0000000000000000
		SQLHANDLE *         0x0000000000001000 ( 0x00000000000000aa)

Microsoft.Mashu 2222-bbbb	EXIT  SQLAllocHandle  with return code 0 (SQL_SUCCESS)
		SQLSMALLINT                  1 <SQL_HANDLE_ENV>
		SQLHANDLE           0x0000000000000000
		SQLHANDLE *         0x0000000000002000 ( 0x00000000000000bb)

Microsoft.Mashu 1111-aaaa	ENTER SQLExecDirectW
		HSTMT               0x00000000000000aa
		WCHAR *             0x0000000000000100 [      -3] "select 1\ d\ afrom "dbo"."orders"\ 0"
		SDWORD                    -3

Microsoft.Mashu 2222-bbbb	ENTER SQLExecDirectW
		HSTMT               0x00000000000000bb
		WCHAR *             0x0000000000000200 [      -3] "select 1\ d\ afrom "dbo"."customers"\ 0"
		SDWORD                    -3

Microsoft.Mashu 1111-aaaa	EXIT  SQLExecDirectW  with return code 0 (SQL_SUCCESS)
		HSTMT               0x00000000000000aa
		WCHAR *             0x0000000000000100 [      -3] "select 1\ d\ afrom "dbo"."orders"\ 0"
		SDWORD                    -3

Microsoft.Mashu 2222-bbbb	EXIT  SQLExecDirectW  with return code 0 (SQL_SUCCESS)
		HSTMT               0x00000000000000bb
		WCHAR *             0x0000000000000200 [      -3] "select 1\ d\ afrom "dbo"."customers"\ 0"
		SDWORD                    -3
"#;

    #[test]
    fn short_thread_ids_are_parsed() {
        let trace = Trace::parse(
            "Microsoft.Mashu be4-1f34\tENTER SQLFetch \n\
             \t\tHSTMT               0x00000000000000aa\n",
        );
        assert_eq!(trace.calls_for("be4-1f34").len(), 1);
    }

    #[test]
    fn interleaved_sessions_are_paired_per_thread() {
        let trace = Trace::parse(TRACE);
        assert_eq!(trace.calls_for("1111-aaaa").len(), 2);
        assert_eq!(trace.calls_for("2222-bbbb").len(), 2);
        assert_eq!(trace.calls_for("1111-aaaa")[0].function, "SQLAllocHandle");
        assert_eq!(
            trace.calls_for("1111-aaaa")[0].return_name.as_deref(),
            Some("SQL_SUCCESS")
        );
    }

    #[test]
    fn last_table_select_sessions_are_selected_in_issue_order() {
        let trace = Trace::parse(TRACE);
        let sessions = trace.select_sessions(&[]).expect("sessions");
        assert_eq!(sessions, vec!["1111-aaaa", "2222-bbbb"]);
    }

    #[test]
    fn requested_threads_are_validated() {
        let trace = Trace::parse(TRACE);
        let error = trace
            .select_sessions(&["dead-beef".to_owned()])
            .expect_err("missing thread");
        assert!(error.contains("does not appear"), "{error}");
    }

    #[test]
    fn escapes_decode_crlf_and_nul() {
        assert_eq!(unescape("a\\ d\\ a\\ 0"), "a\r\n\0");
        assert_eq!(unescape("caf\\c3\\a9"), "café");
        assert_eq!(unescape("plain"), "plain");
    }

    #[test]
    fn sql_text_is_decoded() {
        let trace = Trace::parse(TRACE);
        let calls = trace.calls_for("1111-aaaa");
        let sql = call_sql(calls[1]).expect("sql");
        assert!(sql.contains("\r\n"));
        assert!(sql.contains("\"orders\""));
    }

    #[test]
    fn wrapped_fragments_and_unknown_labels_are_ignored() {
        let trace = Trace::parse(
            "Microsoft.Mashu 1111-aaaa\tENTER SQLFetch \n\
             \t\tHSTMT               0x00000000000000aa\n\
             \t\tSQLLEN\n\
             QLFetch\n\
             Microsoft.Mashu 1111-aaaa\tEXIT  SQLFetch  with return code 0 (SQL_SUCCESS)\n\
             \t\tHSTMT               0x00000000000000aa\n",
        );
        assert_eq!(trace.calls().len(), 1);
        assert_eq!(trace.calls()[0].args.len(), 1);
    }

    #[test]
    fn missing_enter_and_missing_exit_are_synthesized() {
        let trace = Trace::parse(
            "Microsoft.Mashu 1111-aaaa\tENTER SQLFetch \n\
             \t\tHSTMT               0x00000000000000aa\n\
             Microsoft.Mashu 1111-aaaa\tENTER SQLGetData \n\
             \t\tHSTMT               0x00000000000000aa\n\
             Microsoft.Mashu 1111-aaaa\tEXIT  SQLGetData  with return code 0 (SQL_SUCCESS)\n\
             \t\tHSTMT               0x00000000000000aa\n\
             Microsoft.Mashu 1111-aaaa\tEXIT  SQLCloseCursor  with return code 0 (SQL_SUCCESS)\n\
             \t\tHSTMT               0x00000000000000aa\n",
        );
        let calls = trace.calls();
        assert_eq!(calls.len(), 3);
        let fetch = calls
            .iter()
            .find(|call| call.function == "SQLFetch")
            .unwrap();
        assert!(!fetch.has_exit);
        assert_eq!(fetch.return_code, None);
        let close = calls
            .iter()
            .find(|call| call.function == "SQLCloseCursor")
            .unwrap();
        assert!(close.has_exit);
        assert_eq!(close.return_code, Some(0));
    }

    #[test]
    fn diagnostics_are_parsed_across_blank_lines() {
        let trace = Trace::parse(
            "Microsoft.Mashu 1111-aaaa\tENTER SQLDriverConnectW \n\
             \t\tHDBC                0x00000000000000aa\n\
             Microsoft.Mashu 1111-aaaa\tEXIT  SQLDriverConnectW  with return code 1 (SQL_SUCCESS_WITH_INFO)\n\
             \t\tHDBC                0x00000000000000aa\n\
             \n\
             \t\tDIAG [01000] [Microsoft][ODBC SQL Server Driver]Changed database context. (5701) \n\
             \n\
             \t\tDIAG [01000] [Microsoft][ODBC SQL Server Driver]Changed language setting. (5703) \n\
             \n",
        );
        let call = &trace.calls()[0];
        assert_eq!(call.diagnostics.len(), 2);
        assert_eq!(call.diagnostics[0].sql_state, "01000");
    }
}
