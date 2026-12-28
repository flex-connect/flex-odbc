//! Best-effort diagnostic output for the host.
//!
//! Two independent channels live here:
//!
//! - [`warn`] is the host-warning channel: messages go to the file named by
//!   `FLEX_ODBC_TRACE_FILE` when it is set to a non-empty path, and to stderr
//!   otherwise. A file failure is ignored: tracing must never panic or recurse
//!   into another diagnostic.
//! - The driver-owned ODBC call trace (ADR 0030): an opt-in, per-environment
//!   diagnostic enabled by the `TraceFile`/`TraceMaxBytes` registry values. It
//!   writes one bounded line per exported ODBC call after the call returns,
//!   with single-backup rotation and a process-global writer mutex. It never
//!   changes ODBC behavior, posts a diagnostic, or panics.

use std::cell::RefCell;
use std::fmt::Arguments;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::Mutex;
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::connstr::Schema;
use crate::odbc_types::{
    SQL_ERROR, SQL_INVALID_HANDLE, SQL_NEED_DATA, SQL_NO_DATA, SQL_NTS, SQL_SUCCESS,
    SQL_SUCCESS_WITH_INFO, SQLCHAR, SQLRETURN, SQLWCHAR,
};
#[cfg(test)]
use crate::platform::decode_ansi;
use crate::redact::trace_redact_connection_string;
#[cfg(test)]
use crate::sync::MutexExt;

/// The default active-file cap: 10 MiB.
pub(crate) const DEFAULT_TRACE_MAX_BYTES: usize = 10 * 1024 * 1024;
/// The smallest effective active-file cap.
pub(crate) const MIN_TRACE_MAX_BYTES: usize = 1024;
/// The largest effective active-file cap: 1 GiB.
pub(crate) const MAX_TRACE_MAX_BYTES: usize = 1024 * 1024 * 1024;
/// The maximum line length including the trailing newline.
pub(crate) const MAX_TRACE_LINE_BYTES: usize = 4096;
/// The maximum string argument length in UTF-8 bytes (or `SQLWCHAR` units for
/// the wide input scan).
pub(crate) const MAX_TRACE_STRING_BYTES: usize = 512;

/// Write one diagnostic line to the configured trace file or stderr.
pub(crate) fn warn(args: Arguments<'_>) {
    let message = args.to_string();
    if let Ok(path) = std::env::var("FLEX_ODBC_TRACE_FILE")
        && !path.is_empty()
    {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
            drop(writeln!(file, "{message}"));
        }
        return;
    }
    let mut stderr = std::io::stderr().lock();
    drop(writeln!(stderr, "{message}"));
}

/// The per-environment call trace configuration (ADR 0030 decision 1).
///
/// `file` is the resolved trace path; `None` or an empty path disables the
/// trace. `max_bytes` is the effective active-file cap, clamped to
/// `1024..=1_073_741_824`. `schema` is the resolved driver's setup schema
/// parsed once at environment allocation, used by the connection-string
/// redactor; `None` falls back to the seven reserved secret keys.
#[derive(Debug, Clone)]
pub(crate) struct TraceConfig {
    pub(crate) file: Option<PathBuf>,
    pub(crate) max_bytes: usize,
    pub(crate) schema: Option<Schema>,
}

impl TraceConfig {
    /// Build a trace configuration, clamping `max_bytes` to the effective
    /// range. A non-positive value is the default 10 MiB.
    pub(crate) fn new(file: Option<PathBuf>, max_bytes: usize, schema: Option<Schema>) -> Self {
        let max_bytes = if max_bytes == 0 {
            DEFAULT_TRACE_MAX_BYTES
        } else {
            max_bytes.clamp(MIN_TRACE_MAX_BYTES, MAX_TRACE_MAX_BYTES)
        };
        Self {
            file,
            max_bytes,
            schema,
        }
    }

    /// A disabled trace configuration.
    #[cfg(test)]
    pub(crate) fn disabled() -> Self {
        Self {
            file: None,
            max_bytes: DEFAULT_TRACE_MAX_BYTES,
            schema: None,
        }
    }

    /// Whether the trace is enabled (a non-empty file path).
    pub(crate) fn is_enabled(&self) -> bool {
        self.file
            .as_ref()
            .is_some_and(|path| !path.as_os_str().is_empty())
    }
}

/// Parse `TraceMaxBytes` leniently.
///
/// Absent, empty, invalid, or non-positive is the default 10 MiB; a value
/// below 1024 is clamped to 1024 and a value above 1 GiB is clamped to 1 GiB.
/// This never fails: a malformed value must never cause `IM001`.
pub(crate) fn parse_trace_max_bytes(raw: Option<&str>) -> usize {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return DEFAULT_TRACE_MAX_BYTES;
    };
    let Ok(value) = text.parse::<i128>() else {
        return DEFAULT_TRACE_MAX_BYTES;
    };
    if value <= 0 {
        return DEFAULT_TRACE_MAX_BYTES;
    }
    if value < MIN_TRACE_MAX_BYTES as i128 {
        return MIN_TRACE_MAX_BYTES;
    }
    if value > MAX_TRACE_MAX_BYTES as i128 {
        return MAX_TRACE_MAX_BYTES;
    }
    value as usize
}

/// The handle kind in a trace line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HandleKind {
    Env,
    Dbc,
    Stmt,
    Desc,
    None,
}

impl HandleKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Env => "env",
            Self::Dbc => "dbc",
            Self::Stmt => "stmt",
            Self::Desc => "desc",
            Self::None => "none",
        }
    }
}

/// Format `<kind>:<token>`; `None` is `null` for `SQL_NULL_HANDLE`.
pub(crate) fn format_handle(kind: HandleKind, token: Option<usize>) -> String {
    match token {
        Some(token) => format!("{}:{token}", kind.as_str()),
        None => format!("{}:null", kind.as_str()),
    }
}

/// Format a return code as its ODBC name or `SQL_<decimal>`.
pub(crate) fn format_return_code(return_code: SQLRETURN) -> String {
    match return_code {
        SQL_SUCCESS => "SQL_SUCCESS".to_owned(),
        SQL_SUCCESS_WITH_INFO => "SQL_SUCCESS_WITH_INFO".to_owned(),
        SQL_NO_DATA => "SQL_NO_DATA".to_owned(),
        SQL_ERROR => "SQL_ERROR".to_owned(),
        SQL_INVALID_HANDLE => "SQL_INVALID_HANDLE".to_owned(),
        SQL_NEED_DATA => "SQL_NEED_DATA".to_owned(),
        other => format!("SQL_{other}"),
    }
}

/// Format the first diagnostic record's SQLSTATE, or `-` when there is none.
pub(crate) fn format_sqlstate(sql_state: Option<&str>) -> String {
    match sql_state {
        Some(state) if state.len() == 5 => state.to_owned(),
        _ => "-".to_owned(),
    }
}

/// Format a UTC timestamp as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
pub(crate) fn format_timestamp(time: SystemTime) -> String {
    let duration = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = duration.as_secs();
    let millis = duration.subsec_millis();
    let days = (seconds / 86_400) as i64;
    let seconds_of_day = seconds % 86_400;
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// Convert days since 1970-01-01 to a proleptic Gregorian `(year, month, day)`.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}

/// Escape and bound a string to 512 UTF-8 bytes at a character boundary.
///
/// Returns the escaped text and whether the raw text was truncated. The bound
/// applies to the raw UTF-8 text before escaping; the line bound bounds the
/// final line.
fn escape_and_bound(text: &str) -> (String, bool) {
    let mut end = text.len().min(MAX_TRACE_STRING_BYTES);
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let truncated = end < text.len();
    let mut escaped = String::with_capacity(end + 8);
    for character in text[..end].chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            control if (control as u32) < 0x20 || control == '\x7f' => {
                escaped.push_str(&format!("\\x{:02x}", control as u32));
            }
            other => escaped.push(other),
        }
    }
    (escaped, truncated)
}

/// Format a string argument as `"<escaped>"`, bounded to 512 UTF-8 bytes with
/// `...` inside the quotes when truncated.
pub(crate) fn format_string(text: &str) -> String {
    let (escaped, truncated) = escape_and_bound(text);
    if truncated {
        format!("\"{escaped}...\"")
    } else {
        format!("\"{escaped}\"")
    }
}

/// Format an ANSI string from raw bytes: scan at most 512 bytes, decode
/// lossily with the active code page, then escape and bound to 512 UTF-8 bytes.
#[cfg(test)]
pub(crate) fn format_ansi_bytes(bytes: &[u8]) -> String {
    let scan = &bytes[..bytes.len().min(MAX_TRACE_STRING_BYTES)];
    let decoded = decode_ansi(scan);
    let (escaped, truncated_text) = escape_and_bound(&decoded);
    if bytes.len() > MAX_TRACE_STRING_BYTES || truncated_text {
        format!("\"{escaped}...\"")
    } else {
        format!("\"{escaped}\"")
    }
}

/// Format a wide string from raw `SQLWCHAR` units: scan at most 512 units,
/// decode from UTF-16LE lossily, then escape and bound to 512 UTF-8 bytes.
#[cfg(test)]
pub(crate) fn format_wide_units(units: &[SQLWCHAR]) -> String {
    let scan = &units[..units.len().min(MAX_TRACE_STRING_BYTES)];
    let decoded = String::from_utf16_lossy(scan);
    let (escaped, truncated_text) = escape_and_bound(&decoded);
    if units.len() > MAX_TRACE_STRING_BYTES || truncated_text {
        format!("\"{escaped}...\"")
    } else {
        format!("\"{escaped}\"")
    }
}

/// Format a pointer argument as `null` or `ptr` without dereferencing it.
pub(crate) fn pointer_presence<T>(pointer: *const T) -> &'static str {
    if pointer.is_null() { "null" } else { "ptr" }
}

/// Format a string argument from the per-call trace context.
///
/// A null pointer is `null`; a negative length other than `SQL_NTS` is
/// `invalid-length`; a string the entrypoint noted is quoted, escaped, and
/// bounded; a string the entrypoint did not read is `ptr`. The formatter never
/// dereferences the pointer.
pub(crate) fn format_ansi_arg(pointer: *const SQLCHAR, length: i32, key: &str) -> String {
    if pointer.is_null() {
        return "null".to_owned();
    }
    if length < 0 && length != i32::from(SQL_NTS) {
        return "invalid-length".to_owned();
    }
    match take_note(key) {
        Some(text) => format_string(&text),
        None => "ptr".to_owned(),
    }
}

/// Format a wide string argument from the per-call trace context.
pub(crate) fn format_wide_arg(pointer: *const SQLWCHAR, length: i32, key: &str) -> String {
    if pointer.is_null() {
        return "null".to_owned();
    }
    if length < 0 && length != i32::from(SQL_NTS) {
        return "invalid-length".to_owned();
    }
    match take_note(key) {
        Some(text) => format_string(&text),
        None => "ptr".to_owned(),
    }
}

/// Format a string argument whose pointer is non-null as `***` (for
/// `SQLConnect`'s authentication argument) or `null`.
pub(crate) fn format_secret_presence<T>(pointer: *const T) -> &'static str {
    if pointer.is_null() { "null" } else { "***" }
}

/// Format a complete call line without the trailing newline.
pub(crate) fn format_call_line(
    timestamp: &str,
    thread_id: u32,
    function: &str,
    handle: &str,
    args: &str,
    return_code: SQLRETURN,
    sql_state: Option<&str>,
) -> String {
    format!(
        "{timestamp} tid={thread_id} {function} handle={handle} args=[{args}] rc={} sqlstate={}",
        format_return_code(return_code),
        format_sqlstate(sql_state)
    )
}

/// Bound a line to `min(4096, max_bytes)` bytes including the trailing newline.
///
/// A longer line is truncated at a UTF-8 character boundary and ends with
/// `...` before the newline.
pub(crate) fn bound_line(line: &str, max_bytes: usize) -> String {
    let cap = max_bytes.min(MAX_TRACE_LINE_BYTES);
    if line.len() < cap {
        return format!("{line}\n");
    }
    // Reserve the newline and the `...` suffix.
    let budget = cap.saturating_sub(4);
    let mut end = line.len().min(budget);
    while end > 0 && !line.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...\n", &line[..end])
}

/// Maximum number of call lines queued for the trace writer thread.
const WRITER_QUEUE_CAPACITY: usize = 1024;

/// One item queued for the dedicated trace writer thread.
enum WriterMessage {
    Line {
        path: PathBuf,
        cap: u64,
        bounded: String,
    },
    #[cfg(any(test, feature = "test-trust-roots"))]
    Flush(std::sync::mpsc::Sender<()>),
}

/// The process-global trace writer queue, started lazily on the first line.
static WRITER_SENDER: OnceLock<Option<std::sync::mpsc::SyncSender<WriterMessage>>> =
    OnceLock::new();

/// Return the lazily started writer queue, spawning the writer thread.
fn writer_sender() -> Option<&'static std::sync::mpsc::SyncSender<WriterMessage>> {
    WRITER_SENDER
        .get_or_init(|| {
            let (sender, receiver) =
                std::sync::mpsc::sync_channel::<WriterMessage>(WRITER_QUEUE_CAPACITY);
            match std::thread::Builder::new()
                .name("flex-odbc-trace-writer".to_owned())
                .spawn(move || writer_loop(&receiver))
            {
                Ok(_) => Some(sender),
                Err(_) => None,
            }
        })
        .as_ref()
}

/// Enqueue one bounded line without blocking; a full or closed queue drops it.
fn enqueue_line(path: &Path, cap: u64, bounded: String) {
    let Some(sender) = writer_sender() else {
        return;
    };
    try_enqueue(
        sender,
        WriterMessage::Line {
            path: path.to_path_buf(),
            cap,
            bounded,
        },
    );
}

/// Try to enqueue without blocking, dropping the item on a full or closed queue.
fn try_enqueue(sender: &std::sync::mpsc::SyncSender<WriterMessage>, message: WriterMessage) {
    drop(sender.try_send(message));
}

/// Write one call line to the configured trace file.
///
/// The line is bounded to `min(4096, max_bytes)` including the newline and
/// enqueued non-blocking for the dedicated trace writer thread, which owns all
/// file I/O. Overflow lines are dropped; the caller never waits on the queue or
/// on file I/O.
pub(crate) fn write_call_line(config: &TraceConfig, line: &str) {
    if !config.is_enabled() {
        return;
    }
    let Some(path) = config.file.as_ref() else {
        return;
    };
    let bounded = bound_line(line, config.max_bytes);
    enqueue_line(path, config.max_bytes as u64, bounded);
}

/// Write one bounded line to the configured trace file on the writer thread.
///
/// The writer opens the file per line (create+append), writes, and closes it.
/// If the active file is non-empty and `size + line.len() > cap`, it removes an
/// existing `<path>.1` (ignoring not-found) and renames `<path>` to
/// `<path>.1`; a failure drops the line. Every file error is ignored.
fn write_line_to_file(path: &Path, cap: u64, bounded: &str) {
    let size = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    if size > 0 && size.saturating_add(bounded.len() as u64) > cap {
        let backup = backup_path(path);
        match std::fs::remove_file(&backup) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return,
        }
        if std::fs::rename(path, &backup).is_err() {
            return;
        }
    }

    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    drop(file.write_all(bounded.as_bytes()));
}

/// Drain the writer queue for the process lifetime.
fn writer_loop(receiver: &std::sync::mpsc::Receiver<WriterMessage>) {
    while let Ok(message) = receiver.recv() {
        #[cfg(test)]
        test_pause_writer_once();
        match message {
            WriterMessage::Line { path, cap, bounded } => write_line_to_file(&path, cap, &bounded),
            #[cfg(any(test, feature = "test-trust-roots"))]
            WriterMessage::Flush(reply) => match reply.send(()) {
                Ok(()) | Err(_) => {}
            },
        }
    }
}

/// Test-only pause gate for the writer thread.
#[cfg(test)]
struct WriterPauseGate {
    entered: std::sync::mpsc::Sender<()>,
    release: Arc<(Mutex<bool>, std::sync::Condvar)>,
}

/// Test-only pause gate slot; set by `WriterPauseGuard` in tests.
#[cfg(test)]
static WRITER_PAUSE_GATE: Mutex<Option<WriterPauseGate>> = Mutex::new(None);

/// Block the writer thread while a test pause gate is installed.
#[cfg(test)]
fn test_pause_writer_once() {
    let release = {
        let guard = WRITER_PAUSE_GATE.lock_recover();
        let Some(gate) = guard.as_ref() else {
            return;
        };
        match gate.entered.send(()) {
            Ok(()) | Err(_) => {}
        }
        Arc::clone(&gate.release)
    };
    let (lock, condvar) = &*release;
    let mut paused = lock.lock_recover();
    while *paused {
        paused = match condvar.wait(paused) {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
    }
}

/// Wait, with a bounded timeout, until every earlier line has been written.
#[cfg(any(test, feature = "test-trust-roots"))]
pub(crate) fn flush_writer() {
    let Some(sender) = WRITER_SENDER.get().and_then(Option::as_ref) else {
        return;
    };
    let (reply_sender, reply_receiver) = std::sync::mpsc::channel();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut message = WriterMessage::Flush(reply_sender);
    loop {
        match sender.try_send(message) {
            Ok(()) => break,
            Err(std::sync::mpsc::TrySendError::Full(returned)) => {
                if std::time::Instant::now() >= deadline {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
                message = returned;
            }
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => return,
        }
    }
    match reply_receiver.recv_timeout(std::time::Duration::from_secs(10)) {
        Ok(()) | Err(_) => {}
    }
}

/// The single-backup path `<path>.1`.
fn backup_path(path: &Path) -> PathBuf {
    let mut backup = path.as_os_str().to_os_string();
    backup.push(".1");
    PathBuf::from(backup)
}

/// The per-call trace context: the trace configuration and the strings the
/// entrypoint validated and noted for the formatter.
struct CallContext {
    config: Arc<TraceConfig>,
    notes: Vec<(&'static str, String)>,
}

thread_local! {
    static CALL_CONTEXT: RefCell<Option<CallContext>> = const { RefCell::new(None) };
}

/// Begin a traced call on the current thread with `config`.
pub(crate) fn begin_call(config: Arc<TraceConfig>) {
    CALL_CONTEXT.with(|cell| {
        *cell.borrow_mut() = Some(CallContext {
            config,
            notes: Vec::new(),
        });
    });
}

/// End the traced call on the current thread, clearing the context.
pub(crate) fn end_call() {
    CALL_CONTEXT.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// Note a validated string argument for the current call's formatter.
///
/// A no-op when no traced call is active on this thread.
pub(crate) fn note_text(key: &'static str, text: &str) {
    CALL_CONTEXT.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(context) = borrow.as_mut() else {
            return;
        };
        context.notes.push((key, text.to_owned()));
    });
}

/// Note a validated connection string argument for the current call's
/// formatter, redacted with the call's setup schema.
///
/// A no-op when no traced call is active on this thread, so the redactor does
/// not run when tracing is off.
pub(crate) fn note_connection_string(key: &'static str, raw: &str) {
    CALL_CONTEXT.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(context) = borrow.as_mut() else {
            return;
        };
        let redacted = trace_redact_connection_string(raw, context.config.schema.as_ref());
        context.notes.push((key, redacted));
    });
}

/// The noted string for `key`, if the entrypoint noted one.
pub(crate) fn noted_string(key: &str) -> Option<String> {
    take_note(key)
}

/// Take the noted string for `key`, if the entrypoint noted one.
fn take_note(key: &str) -> Option<String> {
    CALL_CONTEXT.with(|cell| {
        let borrow = cell.borrow();
        let context = borrow.as_ref()?;
        context
            .notes
            .iter()
            .rev()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::current_thread_id;
    use std::time::Duration;

    fn config(path: &Path, max_bytes: usize) -> TraceConfig {
        TraceConfig::new(Some(path.to_path_buf()), max_bytes, None)
    }

    struct WriterPauseGuard {
        release: Arc<(Mutex<bool>, std::sync::Condvar)>,
    }

    impl WriterPauseGuard {
        fn pause() -> (Self, std::sync::mpsc::Receiver<()>) {
            let (entered_sender, entered_receiver) = std::sync::mpsc::channel();
            let release = Arc::new((Mutex::new(true), std::sync::Condvar::new()));
            *WRITER_PAUSE_GATE.lock_recover() = Some(WriterPauseGate {
                entered: entered_sender,
                release: Arc::clone(&release),
            });
            (Self { release }, entered_receiver)
        }
    }

    impl Drop for WriterPauseGuard {
        fn drop(&mut self) {
            {
                let (lock, condvar) = &*self.release;
                let mut paused = lock.lock_recover();
                *paused = false;
                condvar.notify_all();
            }
            *WRITER_PAUSE_GATE.lock_recover() = None;
        }
    }

    #[test]
    fn call_line_has_the_exact_field_order_and_separators() {
        let line = format_call_line(
            "2026-12-21T00:00:00.000Z",
            7,
            "SQLSetEnvAttr",
            "env:7",
            "attr=200 value=3",
            SQL_SUCCESS,
            None,
        );
        assert_eq!(
            line,
            "2026-12-21T00:00:00.000Z tid=7 SQLSetEnvAttr handle=env:7 args=[attr=200 value=3] rc=SQL_SUCCESS sqlstate=-"
        );
        let bounded = bound_line(&line, DEFAULT_TRACE_MAX_BYTES);
        assert!(bounded.ends_with('\n'));
        assert!(!bounded.contains('\r'));
        assert_eq!(bounded.matches('\n').count(), 1);
    }

    #[test]
    fn timestamp_is_utc_iso8601_with_milliseconds() {
        assert_eq!(format_timestamp(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
        // 2024-02-29T00:00:00.000Z (leap day).
        assert_eq!(
            format_timestamp(UNIX_EPOCH + Duration::from_secs(1_709_164_800)),
            "2024-02-29T00:00:00.000Z"
        );
        // 2040-01-01T00:00:00.000Z (post-2038).
        assert_eq!(
            format_timestamp(UNIX_EPOCH + Duration::from_secs(2_208_988_800)),
            "2040-01-01T00:00:00.000Z"
        );
        // A millisecond boundary.
        assert_eq!(
            format_timestamp(UNIX_EPOCH + Duration::from_millis(1_999)),
            "1970-01-01T00:00:01.999Z"
        );
        let now = format_timestamp(SystemTime::now());
        assert_eq!(now.len(), 24, "timestamp shape");
        assert!(now.ends_with('Z'));
        assert_eq!(&now[4..5], "-");
        assert_eq!(&now[7..8], "-");
        assert_eq!(&now[10..11], "T");
        assert_eq!(&now[13..14], ":");
        assert_eq!(&now[16..17], ":");
        assert_eq!(&now[19..20], ".");
    }

    #[test]
    fn thread_id_is_decimal_and_windows_nonzero() {
        let id = current_thread_id();
        #[cfg(windows)]
        {
            assert_ne!(id, 0);
            // SAFETY: GetCurrentThreadId has no preconditions.
            let expected = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
            assert_eq!(id, expected);
        }
        #[cfg(not(windows))]
        assert_eq!(id, 0);
        assert!(id.to_string().chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn handle_kind_and_token_format() {
        assert_eq!(format_handle(HandleKind::Env, Some(7)), "env:7");
        assert_eq!(format_handle(HandleKind::Dbc, Some(8)), "dbc:8");
        assert_eq!(format_handle(HandleKind::Stmt, Some(9)), "stmt:9");
        assert_eq!(format_handle(HandleKind::Desc, Some(10)), "desc:10");
        assert_eq!(format_handle(HandleKind::None, None), "none:null");
        assert_eq!(format_handle(HandleKind::Stmt, None), "stmt:null");
    }

    #[test]
    fn handle_kind_rules_for_alloc_free_cancel_and_endtran() {
        use crate::odbc::ffi::trace::{format_handle_arg, handle_kind};
        use crate::odbc::handles;
        use crate::odbc::{SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV, SQL_HANDLE_STMT};

        assert_eq!(handle_kind(SQL_HANDLE_ENV), Some(HandleKind::Env));
        assert_eq!(handle_kind(SQL_HANDLE_DBC), Some(HandleKind::Dbc));
        assert_eq!(handle_kind(SQL_HANDLE_STMT), Some(HandleKind::Stmt));
        assert_eq!(handle_kind(SQL_HANDLE_DESC), Some(HandleKind::Desc));
        assert_eq!(handle_kind(99), None);

        let env = handles::to_handle(7);
        let dbc = handles::to_handle(8);
        let stmt = handles::to_handle(9);
        let desc = handles::to_handle(10);
        let null = std::ptr::null_mut();

        // SQLAllocHandle uses the input handle kind: env for DBC, dbc for
        // STMT/DESC; a null input handle keeps the kind with a null token.
        assert_eq!(format_handle_arg(SQL_HANDLE_ENV, null), "env:null");
        assert_eq!(format_handle_arg(SQL_HANDLE_ENV, env), "env:7");
        assert_eq!(format_handle_arg(SQL_HANDLE_DBC, dbc), "dbc:8");
        // SQLFreeHandle, SQLCancelHandle, and SQLEndTran use HandleType.
        assert_eq!(format_handle_arg(SQL_HANDLE_STMT, stmt), "stmt:9");
        assert_eq!(format_handle_arg(SQL_HANDLE_DESC, desc), "desc:10");
        assert_eq!(format_handle_arg(SQL_HANDLE_DBC, dbc), "dbc:8");
        assert_eq!(format_handle_arg(SQL_HANDLE_ENV, env), "env:7");
        // SQLCancel logs stmt:<token>.
        assert_eq!(format_handle_arg(SQL_HANDLE_STMT, stmt), "stmt:9");
        // SQLAllocConnect logs env:<token>; SQLFreeConnect logs dbc:<token>;
        // SQLFreeEnv logs env:<token>.
        assert_eq!(format_handle_arg(SQL_HANDLE_ENV, env), "env:7");
        assert_eq!(format_handle_arg(SQL_HANDLE_DBC, dbc), "dbc:8");

        // SQLAllocHandle(ENV) and SQLAllocEnv have no input handle and log
        // `none:null` through `traced_alloc_env`.
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let env_id = handles::alloc_env();
        let env_object = handles::get_env(env_id).expect("env");
        let mut driver_config = crate::config::DriverConfig::test_grpc(
            "https://127.0.0.1:1",
            crate::config::GrpcAuthKeys::default(),
        );
        driver_config.trace_file = Some(path.clone());
        driver_config.trace_max_bytes = DEFAULT_TRACE_MAX_BYTES;
        env_object.install_trace_config(&driver_config);
        let mut output = handles::to_handle(env_id.get());
        assert_eq!(
            crate::odbc::ffi::trace::traced_alloc_env(
                "SQLAllocHandle",
                &mut output,
                || SQL_SUCCESS,
                || "output_handle=ptr".to_owned(),
            ),
            SQL_SUCCESS
        );
        flush_writer();
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(
            text.contains(" SQLAllocHandle handle=none:null "),
            "SQLAllocHandle line has the none:null handle"
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn return_code_names_and_unknown_decimal() {
        assert_eq!(format_return_code(SQL_SUCCESS), "SQL_SUCCESS");
        assert_eq!(
            format_return_code(SQL_SUCCESS_WITH_INFO),
            "SQL_SUCCESS_WITH_INFO"
        );
        assert_eq!(format_return_code(SQL_NO_DATA), "SQL_NO_DATA");
        assert_eq!(format_return_code(SQL_ERROR), "SQL_ERROR");
        assert_eq!(format_return_code(SQL_INVALID_HANDLE), "SQL_INVALID_HANDLE");
        assert_eq!(format_return_code(SQL_NEED_DATA), "SQL_NEED_DATA");
        assert_eq!(format_return_code(42), "SQL_42");
        assert_eq!(format_return_code(-7), "SQL_-7");
    }

    #[test]
    fn sqlstate_is_five_chars_or_dash() {
        assert_eq!(format_sqlstate(Some("HY010")), "HY010");
        assert_eq!(format_sqlstate(None), "-");
        assert_eq!(format_sqlstate(Some("")), "-");
        assert_eq!(format_sqlstate(Some("HY01")), "-");

        // Only the first diagnostic record's SQLSTATE is used, and the message
        // text is never logged.
        let sink = crate::odbc::diag::DiagSink::new();
        assert_eq!(crate::odbc::ffi::trace::first_sqlstate(&sink), None);
        sink.push(
            crate::odbc::diag::Severity::Warning,
            "01004",
            0,
            "SENTINEL_MESSAGE_TEXT",
        );
        sink.push(
            crate::odbc::diag::Severity::Warning,
            "01000",
            0,
            "second record",
        );
        let state = crate::odbc::ffi::trace::first_sqlstate(&sink);
        assert_eq!(state.as_deref(), Some("01004"));
        let line = format_call_line(
            "2026-12-21T00:00:00.000Z",
            7,
            "SQLGetInfo",
            "dbc:8",
            "info_type=0",
            SQL_SUCCESS_WITH_INFO,
            state.as_deref(),
        );
        assert!(
            line.contains("sqlstate=01004"),
            "first record SQLSTATE logged"
        );
        assert!(
            !line.contains("SENTINEL_MESSAGE_TEXT"),
            "diagnostic message text is not logged"
        );
        assert!(
            !line.contains("second record"),
            "only the first record is used"
        );
    }

    #[test]
    fn string_escaping_covers_backslash_quote_newline_cr_tab_and_controls() {
        let formatted = format_string("a\\b\"c\nd\re\tf\u{0}g\u{1b}h\u{7f}i");
        assert_eq!(formatted, "\"a\\\\b\\\"c\\nd\\re\\tf\\x00g\\x1bh\\x7fi\"");
        assert!(!formatted.chars().any(|c| c.is_control()));
        let unicode = format_string("é 日本語 😀");
        assert_eq!(unicode, "\"é 日本語 😀\"");
    }

    #[test]
    fn string_is_quoted_and_bounded_to_512_utf8_bytes() {
        let long = "a".repeat(600);
        let formatted = format_string(&long);
        assert!(formatted.starts_with('"'));
        assert!(formatted.ends_with("...\""));
        let inner = &formatted[1..formatted.len() - 4];
        assert_eq!(inner.len(), 512);
        assert!(inner.chars().all(|c| c == 'a'));

        let multi = "é".repeat(400);
        let formatted = format_string(&multi);
        assert!(formatted.ends_with("...\""));
        let inner = &formatted[1..formatted.len() - 4];
        assert!(inner.len() <= 512);
        assert!(inner.is_char_boundary(inner.len()));
        assert!(std::str::from_utf8(inner.as_bytes()).is_ok());
    }

    #[test]
    fn ansi_string_is_decoded_lossily_before_bounding() {
        let bytes = [b'a', 0xFF, b'b'];
        let decoded = crate::platform::decode_ansi(&bytes);
        let formatted = format_ansi_bytes(&bytes);
        assert_eq!(formatted, format_string(&decoded));
        assert!(formatted.starts_with('"'));
        assert!(formatted.ends_with('"'));
        // A byte the active code page rejects becomes U+FFFD. CP1252 defines
        // every byte, so on that code page there is no invalid single byte and
        // the equality above is the lossy-decode check.
        if let Some(invalid) =
            (0x80u8..=0xFF).find(|&byte| crate::platform::decode_ansi_strict(&[byte]).is_none())
        {
            let formatted = format_ansi_bytes(&[b'a', invalid, b'b']);
            assert!(formatted.contains('\u{FFFD}'), "{formatted}");
        }
    }

    #[test]
    fn wide_string_is_decoded_from_utf16le_before_bounding() {
        let units: Vec<u16> = "café".encode_utf16().collect();
        assert_eq!(format_wide_units(&units), "\"café\"");
        // A surrogate pair is kept.
        let emoji: Vec<u16> = "😀".encode_utf16().collect();
        assert_eq!(format_wide_units(&emoji), "\"😀\"");
        // A lone surrogate is handled without panic.
        let lone = format_wide_units(&[0xD800]);
        assert!(lone.contains('\u{FFFD}'), "{lone}");
        // The 512-unit bound counts SQLWCHAR units.
        let long: Vec<u16> = "a".repeat(600).encode_utf16().collect();
        let formatted = format_wide_units(&long);
        assert!(formatted.ends_with("...\""));
        let inner = &formatted[1..formatted.len() - 4];
        assert_eq!(inner.len(), 512);
    }

    #[test]
    fn null_string_pointer_logs_null_and_invalid_length_logs_invalid_length() {
        let null: *const SQLCHAR = std::ptr::null();
        assert_eq!(format_ansi_arg(null, 0, "x"), "null");
        let pointer = std::ptr::dangling::<SQLCHAR>();
        assert_eq!(format_ansi_arg(pointer, -1, "x"), "invalid-length");
        assert_eq!(format_ansi_arg(pointer, i32::from(SQL_NTS), "x"), "ptr");
    }

    #[test]
    fn unread_string_logs_ptr_null_or_not_read() {
        let pointer = std::ptr::dangling::<SQLCHAR>();
        assert_eq!(format_ansi_arg(pointer, 4, "unread"), "ptr");
        let wide = std::ptr::dangling::<SQLWCHAR>();
        assert_eq!(format_wide_arg(wide, 4, "unread"), "ptr");
    }

    #[test]
    fn formatter_never_dereferences_application_pointers() {
        let pointer = std::ptr::dangling::<SQLCHAR>();
        assert_eq!(format_ansi_arg(pointer, 100, "x"), "ptr");
        let wide = std::ptr::dangling::<SQLWCHAR>();
        assert_eq!(format_wide_arg(wide, 100, "x"), "ptr");
        assert_eq!(pointer_presence(pointer), "ptr");
        assert_eq!(pointer_presence(std::ptr::null::<SQLCHAR>()), "null");
    }

    #[test]
    fn per_call_trace_context_notes_validated_strings_and_clears_between_calls() {
        let config = Arc::new(TraceConfig::disabled());
        begin_call(Arc::clone(&config));
        note_text("statement_text", "SELECT 1");
        assert_eq!(
            format_ansi_arg(std::ptr::dangling::<SQLCHAR>(), 8, "statement_text"),
            "\"SELECT 1\""
        );
        end_call();
        assert_eq!(
            format_ansi_arg(std::ptr::dangling::<SQLCHAR>(), 8, "statement_text"),
            "ptr"
        );

        // Two threads do not see each other's notes.
        begin_call(Arc::clone(&config));
        note_text("k", "main");
        let other = std::thread::spawn(|| {
            begin_call(Arc::new(TraceConfig::disabled()));
            note_text("k", "other");
            let value = format_ansi_arg(std::ptr::dangling::<SQLCHAR>(), 1, "k");
            end_call();
            value
        })
        .join()
        .expect("thread");
        assert_eq!(other, "\"other\"");
        assert_eq!(
            format_ansi_arg(std::ptr::dangling::<SQLCHAR>(), 1, "k"),
            "\"main\""
        );
        end_call();
    }

    #[test]
    fn formatter_runs_only_when_tracing_is_enabled() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let disabled = TraceConfig::disabled();
        assert!(!disabled.is_enabled());
        write_call_line(&disabled, "line");
        let empty = TraceConfig::new(Some(PathBuf::new()), DEFAULT_TRACE_MAX_BYTES, None);
        assert!(!empty.is_enabled());
        write_call_line(&empty, "line");
        flush_writer();
        assert!(!path.exists());
    }

    #[test]
    fn disabled_or_empty_config_writes_nothing() {
        let temp = tempfile::tempdir().expect("tempdir");
        write_call_line(&TraceConfig::disabled(), "not-written");
        write_call_line(
            &TraceConfig::new(Some(PathBuf::new()), DEFAULT_TRACE_MAX_BYTES, None),
            "not-written",
        );
        flush_writer();
        let entries: Vec<_> = std::fs::read_dir(temp.path())
            .expect("read dir")
            .map(|entry| entry.expect("entry").path())
            .collect();
        assert!(entries.is_empty(), "{entries:?}");
    }

    #[test]
    fn line_is_bounded_to_4096_bytes_including_newline() {
        let line = "a".repeat(5000);
        let bounded = bound_line(&line, DEFAULT_TRACE_MAX_BYTES);
        assert!(bounded.len() <= MAX_TRACE_LINE_BYTES);
        assert!(bounded.ends_with("...\n"));
        assert_eq!(bounded.len(), MAX_TRACE_LINE_BYTES);
    }

    #[test]
    fn line_is_bounded_to_trace_max_bytes() {
        let line = "a".repeat(5000);
        let bounded = bound_line(&line, 1024);
        assert!(bounded.len() <= 1024);
        assert!(bounded.ends_with("...\n"));
        assert_eq!(bounded.len(), 1024);
    }

    #[test]
    fn line_truncation_never_splits_a_utf8_character() {
        let line = "é".repeat(3000);
        let bounded = bound_line(&line, 4096);
        assert!(bounded.len() <= 4096);
        assert!(bounded.ends_with("...\n"));
        let prefix = &bounded[..bounded.len() - 4];
        assert!(prefix.is_char_boundary(prefix.len()));
        assert!(std::str::from_utf8(prefix.as_bytes()).is_ok());
    }

    #[test]
    fn writer_creates_the_file_lazily_on_the_first_traced_call() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let trace_config = config(&path, DEFAULT_TRACE_MAX_BYTES);
        assert!(!path.exists());
        write_call_line(&trace_config, "first");
        flush_writer();
        assert!(path.exists());
        let missing = temp.path().join("missing").join("trace.log");
        let trace_config = config(&missing, DEFAULT_TRACE_MAX_BYTES);
        write_call_line(&trace_config, "ignored");
        flush_writer();
        assert!(!missing.exists());
    }

    #[test]
    fn writer_opens_appends_and_closes_per_line() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let config = config(&path, DEFAULT_TRACE_MAX_BYTES);
        write_call_line(&config, "one");
        write_call_line(&config, "two");
        flush_writer();
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "one\ntwo\n");
        // The file is not held open between writes: it can be renamed.
        let moved = temp.path().join("moved.log");
        std::fs::rename(&path, &moved).expect("rename");
        write_call_line(&config, "three");
        flush_writer();
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "three\n");
    }

    #[test]
    fn rotation_removes_existing_backup_and_renames_active() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let backup = backup_path(&path);
        std::fs::write(&path, "old-active\n").expect("write");
        std::fs::write(&backup, "old-backup\n").expect("write");
        let config = config(&path, 1024);
        let line = "x".repeat(1020);
        write_call_line(&config, &line);
        flush_writer();
        assert_eq!(
            std::fs::read_to_string(&backup).expect("read"),
            "old-active\n"
        );
        let active = std::fs::read_to_string(&path).expect("read");
        assert!(active.starts_with(&line));
        assert!(!active.contains("old-backup"));
    }

    #[test]
    fn rotation_ignores_a_missing_backup() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        std::fs::write(&path, "old-active\n").expect("write");
        let config = config(&path, 1024);
        let line = "x".repeat(1020);
        write_call_line(&config, &line);
        flush_writer();
        assert_eq!(
            std::fs::read_to_string(backup_path(&path)).expect("read"),
            "old-active\n"
        );
        assert!(
            std::fs::read_to_string(&path)
                .expect("read")
                .starts_with(&line)
        );
    }

    #[test]
    fn rotation_failure_drops_the_line_rather_than_exceeding_the_cap() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        std::fs::write(&path, "old-active\n").expect("write");
        std::fs::create_dir(backup_path(&path)).expect("create backup dir");
        let config = config(&path, 1024);
        let line = "x".repeat(1020);
        write_call_line(&config, &line);
        flush_writer();
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "old-active\n"
        );
    }

    #[test]
    fn rotation_does_not_rotate_an_empty_active_file() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        std::fs::write(&path, "").expect("write");
        let config = config(&path, 1024);
        let line = "x".repeat(2000);
        write_call_line(&config, &line);
        flush_writer();
        assert!(!backup_path(&path).exists());
        let active = std::fs::read_to_string(&path).expect("read");
        assert!(active.len() <= 1024);
        assert!(active.ends_with("...\n"));
    }

    #[test]
    fn rotation_uses_saturating_or_checked_arithmetic() {
        // The size check uses saturating arithmetic: a huge existing size plus
        // a bounded line never overflows and is treated as exceeding the cap.
        let cap = 1024u64;
        let bounded_len = bound_line(&"x".repeat(5000), 1024).len() as u64;
        assert!(u64::MAX.saturating_add(bounded_len) > cap);
        // `bound_line` with a huge cap still caps at 4096 bytes.
        let bounded = bound_line(&"x".repeat(5000), usize::MAX);
        assert_eq!(bounded.len(), MAX_TRACE_LINE_BYTES);
        // A huge line rotates the active file and stays within the cap.
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        std::fs::write(&path, "old-active\n").expect("write");
        let config = config(&path, 1024);
        let line = "x".repeat(5000);
        write_call_line(&config, &line);
        flush_writer();
        assert!(std::fs::read_to_string(&path).expect("read").len() <= 1024);
        assert_eq!(
            std::fs::read_to_string(backup_path(&path)).expect("backup"),
            "old-active\n"
        );
    }

    #[test]
    fn total_disk_usage_is_at_most_twice_the_cap() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let config = config(&path, 1024);
        for index in 0..50 {
            write_call_line(&config, &format!("line-{index}-{}", "x".repeat(200)));
        }
        flush_writer();
        let active = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let backup = std::fs::metadata(backup_path(&path))
            .map(|m| m.len())
            .unwrap_or(0);
        assert!(active <= 1024);
        assert!(backup <= 1024);
        assert!(active + backup <= 2048);
    }

    #[test]
    fn backup_is_not_rotated_further_and_the_next_rotation_replaces_it() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let config = config(&path, 1024);
        for index in 0..20 {
            write_call_line(&config, &format!("line-{index}-{}", "x".repeat(300)));
        }
        flush_writer();
        assert!(!temp.path().join("trace.log.2").exists());
        assert!(backup_path(&path).exists());
    }

    #[test]
    fn file_error_is_ignored() {
        let temp = tempfile::tempdir().expect("tempdir");
        let dir_path = temp.path().join("trace-dir");
        std::fs::create_dir(&dir_path).expect("create dir");
        let config = config(&dir_path, DEFAULT_TRACE_MAX_BYTES);
        write_call_line(&config, "line");
        flush_writer();
        assert!(dir_path.is_dir());
    }

    #[test]
    fn writer_failures_are_ignored_and_callers_do_not_panic() {
        let temp = tempfile::tempdir().expect("tempdir");
        let dir_path = temp.path().join("trace-dir");
        std::fs::create_dir(&dir_path).expect("create dir");
        // Writing to a directory path fails when the writer opens it; the
        // caller never panics and the line is dropped.
        let dir_config = config(&dir_path, DEFAULT_TRACE_MAX_BYTES);
        write_call_line(&dir_config, "line-into-directory");
        // A missing parent directory also fails to open.
        let missing = config(
            &dir_path.join("missing").join("trace.log"),
            DEFAULT_TRACE_MAX_BYTES,
        );
        write_call_line(&missing, "line-into-missing-parent");
        flush_writer();
        assert!(dir_path.is_dir());

        // A queue whose receiver has been dropped drops lines safely.
        let (sender, receiver) = std::sync::mpsc::sync_channel::<WriterMessage>(1);
        drop(receiver);
        try_enqueue(
            &sender,
            WriterMessage::Line {
                path: dir_path.join("dropped.log"),
                cap: DEFAULT_TRACE_MAX_BYTES as u64,
                bounded: "dropped\n".to_owned(),
            },
        );
        assert!(!dir_path.join("dropped.log").exists());
    }

    #[test]
    fn caller_enqueue_is_non_blocking_and_overflow_lines_are_dropped() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let config = config(&path, DEFAULT_TRACE_MAX_BYTES);
        let (guard, entered) = WriterPauseGuard::pause();
        write_call_line(&config, "paused-first");
        entered
            .recv_timeout(Duration::from_secs(5))
            .expect("writer paused on the first line");

        let capacity = WRITER_QUEUE_CAPACITY;
        assert!(capacity >= 4, "fixed queue capacity");
        let started = std::time::Instant::now();
        for index in 0..capacity {
            write_call_line(&config, &format!("fill-{index}"));
        }
        for index in 0..8 {
            write_call_line(&config, &format!("overflow-{index}"));
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "write_call_line must not block on a full queue"
        );

        drop(guard);
        flush_writer();
        let text = std::fs::read_to_string(&path).expect("read");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), capacity + 1);
        assert_eq!(lines[0], "paused-first");
        for (index, line) in lines[1..].iter().enumerate() {
            assert_eq!(*line, format!("fill-{index}"));
        }
        assert!(!text.contains("overflow-"));
    }

    #[test]
    fn concurrent_writes_do_not_interleave_lines() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let config = Arc::new(config(&path, DEFAULT_TRACE_MAX_BYTES));
        let threads = 8;
        let lines = 20;
        let mut handles = Vec::new();
        for thread in 0..threads {
            let config = Arc::clone(&config);
            handles.push(std::thread::spawn(move || {
                for index in 0..lines {
                    write_call_line(
                        &config,
                        &format!("thread-{thread}-line-{index}-{}", "x".repeat(200)),
                    );
                }
            }));
        }
        for handle in handles {
            handle.join().expect("join");
        }
        flush_writer();
        let text = std::fs::read_to_string(&path).expect("read");
        let recorded: Vec<&str> = text.lines().collect();
        assert_eq!(recorded.len(), threads * lines);
        for line in recorded {
            assert!(line.starts_with("thread-"), "torn line prefix");
            assert!(line.contains("-line-"), "torn line body");
            assert!(line.ends_with('x'), "torn line suffix");
        }
    }

    #[test]
    fn concurrent_rotation_keeps_the_file_bounded() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let config = Arc::new(config(&path, 1024));
        let mut handles = Vec::new();
        for thread in 0..8 {
            let config = Arc::clone(&config);
            handles.push(std::thread::spawn(move || {
                for index in 0..20 {
                    write_call_line(
                        &config,
                        &format!("thread-{thread}-line-{index}-{}", "x".repeat(100)),
                    );
                }
            }));
        }
        for handle in handles {
            handle.join().expect("join");
        }
        flush_writer();
        let active = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let backup = std::fs::metadata(backup_path(&path))
            .map(|m| m.len())
            .unwrap_or(0);
        assert!(active <= 1024);
        assert!(backup <= 1024);
        for file in [&path, &backup_path(&path)] {
            if let Ok(text) = std::fs::read_to_string(file) {
                for line in text.lines() {
                    assert!(line.starts_with("thread-"), "torn line prefix");
                    assert!(line.ends_with('x'), "torn line suffix");
                }
            }
        }
    }

    #[test]
    fn writer_mutex_is_not_held_across_the_odbc_call() {
        // The trace line is enqueued only after the entrypoint body returns.
        // A traced call whose body blocks does not prevent another thread from
        // enqueueing a trace line.
        use crate::odbc::SQL_HANDLE_ENV;
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("trace.log");
        let env_id = crate::odbc::handles::alloc_env();
        let env = crate::odbc::handles::get_env(env_id).expect("env");
        let mut driver_config = crate::config::DriverConfig::test_grpc(
            "https://127.0.0.1:1",
            crate::config::GrpcAuthKeys::default(),
        );
        driver_config.trace_file = Some(path.clone());
        driver_config.trace_max_bytes = DEFAULT_TRACE_MAX_BYTES;
        env.install_trace_config(&driver_config);
        let handle = crate::odbc::handles::to_handle(env_id.get()) as usize;

        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let body = std::thread::spawn(move || {
            crate::odbc::ffi::trace::traced_handle(
                "SQLTest",
                SQL_HANDLE_ENV,
                handle as crate::odbc::SQLHANDLE,
                || {
                    started_tx.send(()).expect("started");
                    release_rx.recv().expect("release");
                    SQL_SUCCESS
                },
                || "x=1".to_owned(),
            )
        });
        started_rx.recv().expect("body started");

        // While the body is blocked, another thread writes a trace line. If
        // the writer mutex were held across the body, this would block.
        let writer_path = path.clone();
        let (written_tx, written_rx) = std::sync::mpsc::channel();
        let writer = std::thread::spawn(move || {
            let config = TraceConfig::new(Some(writer_path), DEFAULT_TRACE_MAX_BYTES, None);
            write_call_line(&config, "from-other-thread");
            written_tx.send(()).expect("written");
        });
        written_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the writer mutex is not held across the ODBC call");
        writer.join().expect("writer");

        release_tx.send(()).expect("release");
        assert_eq!(body.join().expect("body"), SQL_SUCCESS);
        flush_writer();
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(
            text.contains("from-other-thread"),
            "the other thread's line is present"
        );
        assert!(
            text.contains("SQLTest"),
            "the traced call's line is present"
        );
        assert_eq!(
            crate::odbc::handles::free(
                SQL_HANDLE_ENV,
                crate::odbc::handles::to_handle(env_id.get())
            ),
            SQL_SUCCESS
        );
    }

    #[test]
    fn trace_config_absent_or_empty_disables_tracing() {
        assert!(!TraceConfig::disabled().is_enabled());
        assert!(!TraceConfig::new(None, DEFAULT_TRACE_MAX_BYTES, None).is_enabled());
        assert!(
            !TraceConfig::new(Some(PathBuf::new()), DEFAULT_TRACE_MAX_BYTES, None).is_enabled()
        );
        assert!(
            TraceConfig::new(Some(PathBuf::from("x.log")), DEFAULT_TRACE_MAX_BYTES, None)
                .is_enabled()
        );
    }

    #[test]
    fn trace_config_max_bytes_defaults_and_clamps() {
        assert_eq!(parse_trace_max_bytes(None), DEFAULT_TRACE_MAX_BYTES);
        assert_eq!(parse_trace_max_bytes(Some("")), DEFAULT_TRACE_MAX_BYTES);
        assert_eq!(parse_trace_max_bytes(Some("abc")), DEFAULT_TRACE_MAX_BYTES);
        assert_eq!(parse_trace_max_bytes(Some("-1")), DEFAULT_TRACE_MAX_BYTES);
        assert_eq!(parse_trace_max_bytes(Some("0")), DEFAULT_TRACE_MAX_BYTES);
        assert_eq!(parse_trace_max_bytes(Some("1")), MIN_TRACE_MAX_BYTES);
        assert_eq!(parse_trace_max_bytes(Some("1023")), MIN_TRACE_MAX_BYTES);
        assert_eq!(parse_trace_max_bytes(Some("1024")), MIN_TRACE_MAX_BYTES);
        assert_eq!(
            parse_trace_max_bytes(Some("1073741825")),
            MAX_TRACE_MAX_BYTES
        );
        assert_eq!(
            parse_trace_max_bytes(Some("999999999999")),
            MAX_TRACE_MAX_BYTES
        );
        assert_eq!(
            parse_trace_max_bytes(Some("1073741824")),
            MAX_TRACE_MAX_BYTES
        );
        assert_eq!(parse_trace_max_bytes(Some("4096")), 4096);
        assert_eq!(parse_trace_max_bytes(Some("10485760")), 10_485_760);
        assert_eq!(
            TraceConfig::new(None, 1, None).max_bytes,
            MIN_TRACE_MAX_BYTES
        );
        assert_eq!(
            TraceConfig::new(None, usize::MAX, None).max_bytes,
            MAX_TRACE_MAX_BYTES
        );
    }

    #[test]
    fn trace_config_carries_the_parsed_setup_schema() {
        let schema = Schema::parse(
            r#"{"version":1,"groups":[{"name":"Connection","properties":[
                {"key":"MyToken","label":"Token","type":"string","secret":true}
            ]}]}"#,
        )
        .expect("schema");
        let config = TraceConfig::new(Some(PathBuf::from("x.log")), 4096, Some(schema));
        assert!(config.schema.is_some());
        let redacted = trace_redact_connection_string(
            "UID=u;MyToken=secret-sentinel;DATABASE=db",
            config.schema.as_ref(),
        );
        assert!(redacted.contains("MyToken=***"));
        assert!(!redacted.contains("secret-sentinel"));
        // A missing schema falls back to the seven reserved keys.
        let redacted =
            trace_redact_connection_string("UID=u;PWD=secret-sentinel;MyToken=kept", None);
        assert!(redacted.contains("PWD=***"));
        assert!(redacted.contains("MyToken=kept"));
    }

    #[test]
    #[ignore = "helper run in a child process by warn_is_unchanged_and_independent_of_trace_config"]
    fn warn_stderr_child_helper() {
        if std::env::var_os("FLEX_ODBC_WARN_STDERR_CHILD").is_none() {
            return;
        }
        warn(format_args!("stderr-warning-line"));
    }

    #[test]
    fn warn_is_unchanged_and_independent_of_trace_config() {
        let temp = tempfile::tempdir().expect("tempdir");
        let warning_path = temp.path().join("warnings.log");
        let trace_path = temp.path().join("trace.log");
        let previous = std::env::var_os("FLEX_ODBC_TRACE_FILE");
        // SAFETY: the SDK tests run with --test-threads=1.
        unsafe { std::env::set_var("FLEX_ODBC_TRACE_FILE", &warning_path) };
        warn(format_args!("warning-line"));
        // Append, create, no rotation: a second warning appends and no backup
        // is created even for a large message.
        warn(format_args!("second-warning-{}", "x".repeat(5000)));
        // SAFETY: as above.
        unsafe {
            match previous {
                Some(value) => std::env::set_var("FLEX_ODBC_TRACE_FILE", value),
                None => std::env::remove_var("FLEX_ODBC_TRACE_FILE"),
            }
        }
        let warnings = std::fs::read_to_string(&warning_path).expect("read");
        assert!(
            warnings.starts_with("warning-line\nsecond-warning-"),
            "{warnings}"
        );
        assert!(!backup_path(&warning_path).exists());
        // Setting TraceFile does not redirect warn.
        let config = config(&trace_path, DEFAULT_TRACE_MAX_BYTES);
        write_call_line(&config, "call-line");
        flush_writer();
        assert_eq!(
            std::fs::read_to_string(&warning_path).expect("read"),
            warnings
        );
        assert_eq!(
            std::fs::read_to_string(&trace_path).expect("read"),
            "call-line\n"
        );
        // Setting FLEX_ODBC_TRACE_FILE does not enable the call trace: a
        // disabled trace config writes nothing to the warning file.
        let disabled = TraceConfig::disabled();
        write_call_line(&disabled, "not-written");
        assert_eq!(
            std::fs::read_to_string(&warning_path).expect("read"),
            warnings
        );
        // With FLEX_ODBC_TRACE_FILE unset, warn writes to stderr.
        let output = std::process::Command::new(std::env::current_exe().expect("current exe"))
            .args([
                "--exact",
                "trace::tests::warn_stderr_child_helper",
                "--ignored",
                "--nocapture",
            ])
            .env_remove("FLEX_ODBC_TRACE_FILE")
            .env("FLEX_ODBC_WARN_STDERR_CHILD", "1")
            .output()
            .expect("run child");
        assert!(
            output.status.success(),
            "child failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("stderr-warning-line"), "stderr: {stderr}");
    }
}
