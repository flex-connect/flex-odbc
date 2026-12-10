//! A test stub for the out-of-process setup provider contract.
//!
//! It is a fixture, not a real provider. The mode is selected by `--mode` in
//! its own argv; every mode reads stdin to EOF first and writes only the
//! response to stdout.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use flex_odbc::setup_engine::provider::{SETUP_CONTRACT, SetupRequest};

fn main() {
    let args = parse_args();

    let mut input = Vec::new();
    if let Err(error) = std::io::stdin().read_to_end(&mut input) {
        fail(&format!("failed to read stdin: {error}"));
    }

    match args.mode.as_str() {
        "ok" => {
            let request = parse_request(&input, args.expect_hwnd);
            write_stdout(&echo_response(&request, "ok"));
        }
        "cancel" => {
            let request = parse_request(&input, args.expect_hwnd);
            write_stdout(&echo_response(&request, "cancel"));
        }
        "invalid-first" => {
            let request = parse_request(&input, args.expect_hwnd);
            let mut values = request.values.clone();
            if request.retry.is_none() {
                values.insert("__invalid".to_owned(), "x".to_owned());
            } else {
                values.remove("__invalid");
            }
            write_stdout(&ok_response(values, request.dsn.clone()));
        }
        "always-invalid" => {
            let request = parse_request(&input, args.expect_hwnd);
            let mut values = request.values.clone();
            values.insert("__invalid".to_owned(), "x".to_owned());
            write_stdout(&ok_response(values, request.dsn.clone()));
        }
        "rename" => {
            let request = parse_request(&input, args.expect_hwnd);
            let dsn = request.dsn.as_ref().map(|dsn| format!("{dsn}-new"));
            write_stdout(&ok_response(request.values.clone(), dsn));
        }
        "malformed" => write_stdout(b"{not json"),
        "wrong-contract" => write_stdout(
            &serde_json::to_vec(&serde_json::json!({
                "contract": "flex-odbc-setup/2",
                "action": "ok",
                "diagnostics": [],
            }))
            .expect("serialize the stub response"),
        ),
        "unknown-action" => write_stdout(
            &serde_json::to_vec(&serde_json::json!({
                "contract": SETUP_CONTRACT,
                "action": "explode",
                "diagnostics": [],
            }))
            .expect("serialize the stub response"),
        ),
        "exit-3" => {
            write_stdout(&plain_ok());
            std::process::exit(3);
        }
        "slow" => {
            std::thread::sleep(Duration::from_millis(5000));
            write_stdout(&plain_ok());
        }
        "oversize" => stream_oversize(),
        "helper-hold" => {
            let provider_pid = std::process::id();
            let helper_pid = spawn_helper();
            write_pids(&args, provider_pid, helper_pid);
            hold_without_response();
        }
        "helper-oversize" => {
            let provider_pid = std::process::id();
            let helper_pid = spawn_helper();
            write_pids(&args, provider_pid, helper_pid);
            stream_oversize();
        }
        "helper-sleep" => hold_without_response(),
        "empty" => {}
        "stderr" => {
            eprintln!("flex-odbc-stub-provider: diagnostic line");
            write_stdout(&plain_ok());
        }
        other => fail(&format!("unknown mode {other:?}")),
    }
}

struct Args {
    mode: String,
    expect_hwnd: Option<u64>,
    pid_file: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut args = std::env::args().skip(1);
    let mut mode = "ok".to_owned();
    let mut expect_hwnd = None;
    let mut pid_file = None;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--mode" => {
                if let Some(value) = args.next() {
                    mode = value;
                }
            }
            "--expect-hwnd" => {
                let Some(value) = args.next() else {
                    fail("--expect-hwnd needs a decimal handle");
                };
                match value.parse::<u64>() {
                    Ok(handle) => expect_hwnd = Some(handle),
                    Err(_) => fail(&format!("--expect-hwnd is not decimal: {value:?}")),
                }
            }
            "--pid-file" => {
                let Some(value) = args.next() else {
                    fail("--pid-file needs a path");
                };
                pid_file = Some(PathBuf::from(value));
            }
            _ => {}
        }
    }
    Args {
        mode,
        expect_hwnd,
        pid_file,
    }
}

fn parse_request(input: &[u8], expect_hwnd: Option<u64>) -> SetupRequest {
    let request: SetupRequest = match serde_json::from_slice(input) {
        Ok(request) => request,
        Err(error) => fail(&format!("invalid request: {error}")),
    };
    if request.contract != SETUP_CONTRACT {
        fail(&format!(
            "unexpected request contract {:?}",
            request.contract
        ));
    }
    if let Some(expected) = expect_hwnd {
        let actual = request
            .hwnd
            .as_deref()
            .and_then(|hwnd| hwnd.parse::<u64>().ok());
        if actual != Some(expected) {
            fail(&format!(
                "expected hwnd {expected}, request carried {:?}",
                request.hwnd
            ));
        }
    }
    request
}

fn echo_response(request: &SetupRequest, action: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "contract": SETUP_CONTRACT,
        "action": action,
        "dsn": request.dsn,
        "values": request.values,
        "diagnostics": [],
    }))
    .expect("serialize the stub response")
}

fn ok_response(values: BTreeMap<String, String>, dsn: Option<String>) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "contract": SETUP_CONTRACT,
        "action": "ok",
        "dsn": dsn,
        "values": values,
        "diagnostics": [],
    }))
    .expect("serialize the stub response")
}

fn plain_ok() -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "contract": SETUP_CONTRACT,
        "action": "ok",
        "diagnostics": [],
    }))
    .expect("serialize the stub response")
}

/// Stream past the response cap without ever exiting, so only a reader that
/// stops at the cap (and kills the process) can classify it as oversize.
fn stream_oversize() -> ! {
    let mut stdout = std::io::stdout().lock();
    let chunk = [b'x'; 64 * 1024];
    loop {
        if stdout
            .write_all(&chunk)
            .and_then(|()| stdout.flush())
            .is_err()
        {
            // The host kills the process once the response exceeds the cap.
            std::process::exit(0);
        }
    }
}

/// Spawn a child that inherits this process's stdout and then sleeps forever,
/// so the response pipe stays open after a direct-child kill. It survives
/// `TerminateProcess` on this process; only a Job Object terminates both.
fn spawn_helper() -> u32 {
    let program = match std::env::current_exe() {
        Ok(program) => program,
        Err(error) => fail(&format!("failed to locate the stub binary: {error}")),
    };
    match std::process::Command::new(program)
        .args(["--mode", "helper-sleep"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .spawn()
    {
        Ok(child) => child.id(),
        Err(error) => fail(&format!("failed to spawn the helper: {error}")),
    }
}

/// Write the provider pid and the helper pid, one decimal per line, with the
/// provider first. The test parses this to check the whole tree was killed.
fn write_pids(args: &Args, provider_pid: u32, helper_pid: u32) {
    let Some(path) = args.pid_file.as_ref() else {
        fail("helper modes require --pid-file");
    };
    if let Err(error) = std::fs::write(path, format!("{provider_pid}\n{helper_pid}\n")) {
        fail(&format!("failed to write {}: {error}", path.display()));
    }
}

/// Stay alive without writing a response.
fn hold_without_response() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

fn write_stdout(bytes: &[u8]) {
    let mut stdout = std::io::stdout().lock();
    if let Err(error) = stdout.write_all(bytes).and_then(|()| stdout.flush()) {
        fail(&format!("failed to write stdout: {error}"));
    }
}

fn fail(message: &str) -> ! {
    eprintln!("flex-odbc-stub-provider: {message}");
    std::process::exit(64);
}
