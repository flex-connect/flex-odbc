//! A test stub for the out-of-process setup provider contract.
//!
//! It is a fixture, not a real provider. The mode is selected by `--mode` in
//! its own argv; every mode reads stdin to EOF first and writes only the
//! response to stdout.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::time::Duration;

use flex_odbc::setup::provider::{SETUP_CONTRACT, SetupRequest};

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
}

fn parse_args() -> Args {
    let mut args = std::env::args().skip(1);
    let mut mode = "ok".to_owned();
    let mut expect_hwnd = None;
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
            _ => {}
        }
    }
    Args { mode, expect_hwnd }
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
