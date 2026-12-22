//! Dev-only forwarding proxy for the Windows ODBC Driver Manager.
//!
//! Loaded by odbc32.dll in place of the real driver (point a scratch DSN's
//! `Driver` registry value at this DLL). Forwards every exported call to the
//! target driver and appends one line per call to a log file:
//! `NAME args=[hex...] -> SQLRETURN`. Arguments are logged as raw values
//! only (pointers are not dereferenced), so connection strings and secrets
//! never reach the log.
//!
//! Environment variables:
//!   FLEX_ODBC_DM_PROXY_TARGET_DLL  real driver DLL (default: installed flex_odbc.dll)
//!   FLEX_ODBC_DM_PROXY_LOG         log file (default: %TEMP%\flex_odbc_dm_proxy.log)
//!   FLEX_ODBC_DM_PROXY_SHIM_DIAG_FIELDS=1  diagnostic experiment: answer
//!                       SQL_DIAG_SUBCLASS_ORIGIN with the class origin and
//!                       CONNECTION_NAME/SERVER_NAME with an empty string.
//!                       Off by default; the proxy is a pure forwarder.
#![allow(non_snake_case)]
// C ABI exports called by the Driver Manager; arguments mirror the ODBC
// signatures and are forwarded verbatim.
#![allow(clippy::missing_safety_doc)]
use std::ffi::c_void;
use std::sync::OnceLock;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

const DEFAULT_DLL: &str = r"C:\Program Files\flex-odbc\flex_odbc.dll";

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn target_dll() -> String {
    env_or("FLEX_ODBC_DM_PROXY_TARGET_DLL", DEFAULT_DLL)
}

fn log_path() -> String {
    let default = std::env::temp_dir().join("flex_odbc_dm_proxy.log");
    env_or("FLEX_ODBC_DM_PROXY_LOG", &default.to_string_lossy())
}

fn shim_diag_fields() -> bool {
    env_or("FLEX_ODBC_DM_PROXY_SHIM_DIAG_FIELDS", "") == "1"
}

fn module() -> *mut c_void {
    static MODULE: OnceLock<usize> = OnceLock::new();
    *MODULE.get_or_init(|| {
        let wide: Vec<u16> = target_dll()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe { LoadLibraryW(wide.as_ptr()) as usize }
    }) as *mut c_void
}

fn proc(name: &str) -> *mut c_void {
    let mut bytes: Vec<u8> = name.bytes().collect();
    bytes.push(0);
    unsafe { GetProcAddress(module(), bytes.as_ptr()) }
}

fn log_line(text: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = writeln!(f, "{text}");
    }
}

unsafe fn forward_n(name: &str, args: &[usize]) -> isize {
    let p = proc(name);
    if p.is_null() {
        log_line(&format!("{name}: MISSING EXPORT"));
        return -1;
    }
    let n = args.len();
    let a = |i: usize| args.get(i).copied().unwrap_or(0);
    // SAFETY: `p` is a live export address obtained from the target DLL; the
    // caller forwards the same argument list the Driver Manager passed to the
    // matching ODBC export.
    let f: unsafe extern "system" fn(usize, ...) -> isize = unsafe { std::mem::transmute(p) };
    // SAFETY: the argument count and values mirror the ODBC export's signature
    // for this call.
    unsafe {
        match n {
            1 => f(a(0)),
            2 => f(a(0), a(1)),
            3 => f(a(0), a(1), a(2)),
            4 => f(a(0), a(1), a(2), a(3)),
            5 => f(a(0), a(1), a(2), a(3), a(4)),
            6 => f(a(0), a(1), a(2), a(3), a(4), a(5)),
            7 => f(a(0), a(1), a(2), a(3), a(4), a(5), a(6)),
            8 => f(a(0), a(1), a(2), a(3), a(4), a(5), a(6), a(7)),
            9 => f(a(0), a(1), a(2), a(3), a(4), a(5), a(6), a(7), a(8)),
            10 => f(a(0), a(1), a(2), a(3), a(4), a(5), a(6), a(7), a(8), a(9)),
            11 => f(
                a(0),
                a(1),
                a(2),
                a(3),
                a(4),
                a(5),
                a(6),
                a(7),
                a(8),
                a(9),
                a(10),
            ),
            12 => f(
                a(0),
                a(1),
                a(2),
                a(3),
                a(4),
                a(5),
                a(6),
                a(7),
                a(8),
                a(9),
                a(10),
                a(11),
            ),
            13 => f(
                a(0),
                a(1),
                a(2),
                a(3),
                a(4),
                a(5),
                a(6),
                a(7),
                a(8),
                a(9),
                a(10),
                a(11),
                a(12),
            ),
            _ => {
                log_line(&format!("{name}: unsupported arity {n}"));
                -1
            }
        }
    }
}

/// The real return is an SQLRETURN (16-bit); the upper bits of the register
/// are garbage, so log only the signed 16-bit value.
fn ret16(r: isize) -> i16 {
    r as u16 as i16
}

macro_rules! fwd {
    ($name:ident, $($arg:ident),*) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn $name($($arg: usize),*) -> isize {
            let args = [$($arg),*];
            let r = unsafe { forward_n(stringify!($name), &args) };
            log_line(&format!("{} args={:x?} -> {}", stringify!($name), args, ret16(r)));
            r
        }
    };
}

unsafe fn synth_empty(ansi: bool, buf: usize, buflen: usize, lenptr: usize) -> isize {
    let blen = (buflen & 0xFFFF) as i16;
    if blen < 0 {
        return -1;
    }
    if blen > 0 && buf != 0 {
        if ansi {
            unsafe {
                *(buf as *mut u8) = 0;
            }
        } else if blen >= 2 {
            unsafe {
                *(buf as *mut u16) = 0;
            }
        }
    }
    if lenptr != 0 {
        unsafe {
            *(lenptr as *mut i16) = 0;
        }
    }
    0
}

#[allow(clippy::too_many_arguments)]
unsafe fn diag_field(
    name: &str,
    ansi: bool,
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
) -> isize {
    let id = (d & 0xFFFF) as i16;
    if shim_diag_fields() && (id == 10 || id == 11) {
        let r = unsafe { synth_empty(ansi, e, f, g) };
        log_line(&format!("{name} id={id} synth empty -> {}", ret16(r)));
        return r;
    }
    let (fid, tag) = if shim_diag_fields() && id == 9 {
        (8usize, " (synth subclass as class)")
    } else {
        (d, "")
    };
    let args = [a, b, c, fid, e, f, g];
    let r = unsafe { forward_n(name, &args) };
    log_line(&format!("{name} args={:x?} -> {}{tag}", args, ret16(r)));
    r
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetDiagField(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
) -> isize {
    unsafe { diag_field("SQLGetDiagField", true, a, b, c, d, e, f, g) }
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetDiagFieldW(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
) -> isize {
    unsafe { diag_field("SQLGetDiagFieldW", false, a, b, c, d, e, f, g) }
}

fwd!(SQLAllocEnv, a);
fwd!(SQLAllocConnect, a, b);
fwd!(SQLFreeConnect, a);
fwd!(SQLFreeEnv, a);
fwd!(SQLAllocStmt, a, b);
fwd!(SQLAllocHandle, a, b, c);
fwd!(SQLFreeHandle, a, b);
fwd!(SQLSetEnvAttr, a, b, c, d);
fwd!(SQLGetEnvAttr, a, b, c, d, e);
fwd!(SQLGetInfo, a, b, c, d, e);
fwd!(SQLGetInfoW, a, b, c, d, e);
fwd!(SQLGetFunctions, a, b, c);
fwd!(SQLDisconnect, a);
fwd!(SQLSetConnectAttr, a, b, c, d);
fwd!(SQLSetConnectAttrW, a, b, c, d);
fwd!(SQLGetConnectAttr, a, b, c, d, e);
fwd!(SQLGetConnectAttrW, a, b, c, d, e);
fwd!(SQLSetConnectOption, a, b, c);
fwd!(SQLSetConnectOptionW, a, b, c);
fwd!(SQLGetConnectOption, a, b, c);
fwd!(SQLGetConnectOptionW, a, b, c);
fwd!(SQLDriverConnect, a, b, c, d, e, f, g, h);
fwd!(SQLDriverConnectW, a, b, c, d, e, f, g, h);
fwd!(SQLConnect, a, b, c, d, e, f, g);
fwd!(SQLConnectW, a, b, c, d, e, f, g);
fwd!(SQLGetDiagRec, a, b, c, d, e, f, g, h);
fwd!(SQLGetDiagRecW, a, b, c, d, e, f, g, h);
fwd!(SQLFreeStmt, a, b);
fwd!(SQLCloseCursor, a);
fwd!(SQLCancel, a);
fwd!(SQLCancelHandle, a, b);
fwd!(SQLGetTypeInfo, a, b);
fwd!(SQLGetTypeInfoW, a, b);
fwd!(SQLNumResultCols, a, b);
fwd!(SQLFetch, a);
fwd!(SQLRowCount, a, b);
fwd!(SQLSetStmtAttr, a, b, c, d);
fwd!(SQLSetStmtAttrW, a, b, c, d);
fwd!(SQLGetStmtAttr, a, b, c, d, e);
fwd!(SQLGetStmtAttrW, a, b, c, d, e);
fwd!(SQLExecDirect, a, b, c);
fwd!(SQLExecDirectW, a, b, c);
fwd!(SQLPrepare, a, b, c);
fwd!(SQLPrepareW, a, b, c);
fwd!(SQLGetData, a, b, c, d, e, f);
fwd!(SQLBindCol, a, b, c, d, e, f);
fwd!(SQLBindParameter, a, b, c, d, e, f, g, h, i, j);
fwd!(SQLDescribeCol, a, b, c, d, e, f, g, h, i, j);
fwd!(SQLDescribeColW, a, b, c, d, e, f, g, h, i, j);
fwd!(SQLColAttribute, a, b, c, d, e, f, g, h, i);
fwd!(SQLColAttributeW, a, b, c, d, e, f, g, h, i);
fwd!(SQLTablesW, a, b, c, d, e, f, g, h, i, j);
fwd!(SQLColumnsW, a, b, c, d, e, f, g, h, i, j, k, l);
fwd!(SQLGetDescFieldW, a, b, c, d, e, f);
fwd!(SQLSetDescFieldW, a, b, c, d, e);
