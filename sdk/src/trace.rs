//! Best-effort diagnostic output for the host.
//!
//! Messages go to the file named by `FLEX_ODBC_TRACE_FILE` when it is set to a
//! non-empty path, and to stderr otherwise. A file failure is ignored: tracing
//! must never panic or recurse into another diagnostic.

use std::fmt::Arguments;
use std::fs::OpenOptions;
use std::io::Write;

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
