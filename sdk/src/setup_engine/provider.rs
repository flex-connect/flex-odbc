//! The optional out-of-process setup provider (ADR 0005 §4).
//!
//! One provider process is spawned per invocation with JSON on stdin/stdout
//! and inherited stderr. The command comes only from
//! [`DriverConfig::setup_provider`]; values and secrets travel on stdin and
//! never in argv. A per-invocation Job Object supervises the provider tree, so
//! a helper that inherited stdout is terminated with the provider.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
#[cfg(any(test, feature = "test-seams"))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::config::DriverConfig;
use crate::error::PlatformError;
use crate::platform::{self, CommandSpec, Job};

/// The provider request/response contract id.
pub const SETUP_CONTRACT: &str = "flex-odbc-setup/1";
/// Per-invocation deadline when the caller does not override it.
pub const DEFAULT_PROVIDER_TIMEOUT: Duration = Duration::from_secs(30);
/// Upper bound on the bytes read from provider stdout.
pub const MAX_PROVIDER_RESPONSE_BYTES: usize = 1024 * 1024;

const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Test-only count of provider pipe threads spawned.
#[cfg(test)]
static PIPE_THREADS_SPAWNED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Test-only count of children reaped.
#[cfg(test)]
static CHILDREN_REAPED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Test seam: a non-zero override shortens the deadline used by
/// [`SetupProvider::from_config`] so a conformance test can observe a timeout
/// without waiting for the production default. Production never sets it.
#[cfg(any(test, feature = "test-seams"))]
static TIMEOUT_OVERRIDE_MS: AtomicU64 = AtomicU64::new(0);

/// Replace the provider deadline used by the next [`SetupProvider::from_config`]
/// calls. `0` clears the override. This is a test seam.
#[cfg(any(test, feature = "test-seams"))]
pub fn set_provider_timeout_override(ms: u64) {
    TIMEOUT_OVERRIDE_MS.store(ms, Ordering::Relaxed);
}

#[cfg(any(test, feature = "test-seams"))]
fn timeout_override() -> Option<Duration> {
    let ms = TIMEOUT_OVERRIDE_MS.load(Ordering::Relaxed);
    (ms != 0).then(|| Duration::from_millis(ms))
}

/// The dialog mode a provider runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupMode {
    Add,
    Configure,
    ConnectPrompt,
}

/// The ODBC.INI scope a provider writes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetupScope {
    User,
    System,
}

/// Provider flags for the current invocation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupFlags {
    #[serde(default)]
    pub test: bool,
    /// `SQL_DRIVER_COMPLETE_REQUIRED`: only required controls are editable.
    #[serde(default)]
    pub required_only: bool,
    /// Schema property keys that stay editable under `required_only`.
    #[serde(default)]
    pub editable_keys: Vec<String>,
}

/// A re-invocation request after the host rejected a returned `ok`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupRetry {
    pub reason: String,
    pub keys: Vec<String>,
}

/// The list the host collected for an `enumerate` action.
///
/// It travels on the re-invocation request; `supported` is false when the
/// sidecar has no capability or does not offer the scope, in which case the
/// provider falls back to free text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumerationResult {
    pub supported: bool,
    pub scope: String,
    pub names: Vec<String>,
    pub truncated: bool,
    pub diagnostics: Vec<SetupDiagnostic>,
}

/// A provider's request for a list instead of `ok`/`cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupEnumerateAction {
    pub scope: String,
}

/// The JSON document written to a provider's stdin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupRequest {
    pub contract: String,
    pub mode: SetupMode,
    pub driver: String,
    pub dsn: Option<String>,
    pub scope: SetupScope,
    pub hwnd: Option<String>,
    pub schema: serde_json::Value,
    pub values: BTreeMap<String, String>,
    pub secret_keys: Vec<String>,
    pub flags: SetupFlags,
    pub retry: Option<SetupRetry>,
    /// The host's answer to the provider's previous `enumerate` action; `null`
    /// on the first invocation and after an `ok` or `cancel`.
    #[serde(default)]
    pub enumeration: Option<EnumerationResult>,
}

impl SetupRequest {
    /// Build a request for `mode` with the required fields filled in.
    pub fn new(mode: SetupMode, driver: impl Into<String>, schema: serde_json::Value) -> Self {
        Self {
            contract: SETUP_CONTRACT.to_owned(),
            mode,
            driver: driver.into(),
            dsn: None,
            scope: SetupScope::User,
            hwnd: None,
            schema,
            values: BTreeMap::new(),
            secret_keys: Vec::new(),
            flags: SetupFlags::default(),
            retry: None,
            enumeration: None,
        }
    }
}

/// The provider's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetupAction {
    Ok,
    Cancel,
    /// The provider asks the host for a database or schema list.
    Enumerate,
}

/// A provider message shown to the user or logged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupDiagnostic {
    pub severity: String,
    pub message: String,
}

/// The JSON document read from a provider's stdout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupResponse {
    pub contract: String,
    pub action: SetupAction,
    #[serde(default)]
    pub dsn: Option<String>,
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    #[serde(default)]
    pub diagnostics: Vec<SetupDiagnostic>,
    /// Present only on an `enumerate` action.
    #[serde(default)]
    pub enumeration: Option<SetupEnumerateAction>,
}

/// A provider discovery, spawn, or protocol failure.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("invalid setup provider command: {0}")]
    Command(#[from] PlatformError),
    #[error("the setup provider program failed the launch-path check: {reason}")]
    LaunchPath { reason: &'static str },
    #[error("failed to serialize the setup provider request: {0}")]
    RequestEncoding(#[source] serde_json::Error),
    #[error("the setup provider did not expose stdin/stdout pipes")]
    MissingStdio,
    #[error("failed to spawn the setup provider: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("could not pin the host module for the setup provider: {0}")]
    ModulePin(#[source] PlatformError),
    #[error("failed to write the setup provider request: {0}")]
    Write(#[source] std::io::Error),
    #[error("failed to read the setup provider response: {0}")]
    Read(#[source] std::io::Error),
    #[error("the setup provider exited with {code:?}")]
    Exit { code: Option<i32> },
    #[error("the setup provider timed out")]
    Timeout,
    #[error("the setup provider response exceeded {limit} bytes")]
    ResponseTooLarge { limit: usize },
    #[error("the setup provider response is not valid UTF-8")]
    Encoding,
    #[error("the setup provider response is not valid JSON: {0}")]
    Malformed(#[source] serde_json::Error),
    #[error("unexpected setup provider contract {found:?}")]
    Contract { found: String },
    #[error("setup request contract {found:?}, expected {expected:?}")]
    RequestContract {
        found: String,
        expected: &'static str,
    },
    #[error("the setup provider sent an invalid enumerate action")]
    EnumerateAction,
    #[error("the setup provider exceeded the enumeration round-trip limit")]
    EnumerateLimit,
}

/// A configured provider command and its per-invocation deadline.
pub struct SetupProvider {
    command: CommandSpec,
    timeout: Duration,
    sha256: Option<[u8; 32]>,
}

impl SetupProvider {
    /// `None` when the driver config has no non-empty `setup_provider`.
    pub fn from_config(config: &DriverConfig) -> Result<Option<Self>, ProviderError> {
        let Some(raw) = config.setup_provider.as_deref() else {
            return Ok(None);
        };
        if raw.trim().is_empty() {
            return Ok(None);
        }
        let mut provider = Self::from_command(raw)?;
        provider.sha256 = config.setup_provider_sha256;
        #[cfg(any(test, feature = "test-seams"))]
        let provider = match timeout_override() {
            Some(timeout) => provider.with_timeout(timeout),
            None => provider,
        };
        Ok(Some(provider))
    }

    /// Parse an absolute provider command line with the default timeout.
    pub fn from_command(raw: &str) -> Result<Self, ProviderError> {
        Ok(Self {
            command: CommandSpec::parse_absolute(raw)?,
            timeout: DEFAULT_PROVIDER_TIMEOUT,
            sha256: None,
        })
    }

    /// Replace the per-invocation deadline.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn command(&self) -> &CommandSpec {
        &self.command
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    pub fn sha256(&self) -> Option<[u8; 32]> {
        self.sha256
    }

    /// Spawn one provider process and exchange the request and response.
    #[allow(clippy::too_many_lines)]
    pub fn invoke(&self, request: &SetupRequest) -> Result<SetupResponse, ProviderError> {
        if request.contract != SETUP_CONTRACT {
            return Err(ProviderError::RequestContract {
                found: request.contract.clone(),
                expected: SETUP_CONTRACT,
            });
        }
        let payload = serde_json::to_vec(request).map_err(ProviderError::RequestEncoding)?;
        let deadline = Instant::now().checked_add(self.timeout);

        #[cfg(windows)]
        let guard = crate::platform::security::check_launch_path_dacl_guard(&self.command.program)
            .map_err(|reason| ProviderError::LaunchPath { reason })?;
        if let Some(expected) = self.sha256 {
            // Hash the held executable handle on Windows (ADR 0042 decision
            // 4); the path is only reopened on non-Windows builds.
            #[cfg(windows)]
            let digest_result = guard.sha256();
            #[cfg(not(windows))]
            let digest_result = crate::platform::file_sha256(&self.command.program);
            let digest = digest_result.map_err(|_| ProviderError::LaunchPath {
                reason: "the file could not be read for the SHA-256 check",
            })?;
            if digest != expected {
                return Err(ProviderError::LaunchPath {
                    reason: "the file's SHA-256 does not match SetupProviderSha256",
                });
            }
        }
        let spawn_result = Command::new(&self.command.program)
            .args(&self.command.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn();
        #[cfg(windows)]
        drop(guard);
        let mut child = spawn_result.map_err(ProviderError::Spawn)?;

        // Best-effort: the host may already be in a job that refuses nesting.
        if let Err(error) = platform::keep_child_on_host_exit(&child) {
            crate::trace::warn(format_args!(
                "flex-odbc: could not bind the setup provider to the host job: {error}"
            ));
        }
        // A per-invocation job supervises this call's provider tree, so a helper
        // that inherited stdout dies with the provider instead of keeping the
        // pipe open. The host-exit job above stays the outer safety net. On
        // failure the call still reaps the direct child and detaches any thread
        // blocked on a surviving pipe, so the deadline holds.
        let job = match Job::create() {
            Ok(job) => match job.assign(&child) {
                Ok(()) => Some(job),
                Err(error) => {
                    crate::trace::warn(format_args!(
                        "flex-odbc: could not assign the setup provider to its job: {error}"
                    ));
                    None
                }
            },
            Err(error) => {
                crate::trace::warn(format_args!(
                    "flex-odbc: could not create the setup provider job: {error}"
                ));
                None
            }
        };

        let Some(stdin) = child.stdin.take() else {
            reap(&mut child);
            return Err(ProviderError::MissingStdio);
        };
        let Some(stdout) = child.stdout.take() else {
            reap(&mut child);
            return Err(ProviderError::MissingStdio);
        };

        // Pin the module before either pipe thread can outlive this call: when
        // the per-invocation job is unavailable, `stop_provider` drops the
        // thread handles without a join, so a detached thread runs this DLL's
        // code and must keep it mapped if the DLL is unloaded.
        #[cfg(windows)]
        if let Err(error) = platform::pin_module(platform::PinSite::Provider) {
            if let Some(job) = job.as_ref() {
                job.terminate();
            }
            reap(&mut child);
            return Err(ProviderError::ModulePin(error));
        }

        // Each pipe gets its own thread and result channel so the deadline
        // covers the write as well as the read, and neither is joined blindly.
        #[cfg(test)]
        PIPE_THREADS_SPAWNED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (write_tx, write_rx) = mpsc::channel();
        let writer = thread::spawn(move || {
            drop(write_tx.send(write_request(stdin, &payload)));
        });
        #[cfg(test)]
        PIPE_THREADS_SPAWNED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (read_tx, read_rx) = mpsc::channel();
        let reader = thread::spawn(move || {
            drop(read_tx.send(read_bounded(stdout)));
        });

        let mut read_result: Option<ReadOutcome> = None;
        let mut write_result: Option<std::io::Result<()>> = None;
        let mut status: Option<ExitStatus> = None;

        // Poll both pipes and the child until all three report. The deadline
        // is checked first, so a child that exits or a read that becomes
        // oversize just past it still yields `Timeout`.
        let outcome = loop {
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                break Outcome::TimedOut;
            }

            if read_result.is_none() {
                match read_rx.try_recv() {
                    Ok(outcome) => read_result = Some(outcome),
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => {
                        read_result = Some(ReadOutcome::Failed(std::io::Error::other(
                            "the setup provider reader stopped",
                        )));
                    }
                }
            }

            if write_result.is_none() {
                match write_rx.try_recv() {
                    Ok(result) => write_result = Some(result),
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => {
                        write_result = Some(Err(std::io::Error::other(
                            "the setup provider writer stopped",
                        )));
                    }
                }
            }

            if status.is_none() {
                match child.try_wait() {
                    Ok(Some(exit)) => status = Some(exit),
                    Ok(None) => {}
                    Err(error) => break Outcome::WaitFailed(error),
                }
            }

            if matches!(read_result, Some(ReadOutcome::TooLarge)) {
                break Outcome::TooLarge;
            }

            if status.is_some() && read_result.is_some() && write_result.is_some() {
                break Outcome::Complete;
            }

            thread::sleep(POLL_INTERVAL);
        };

        // On failure terminate the provider tree (closing a helper's inherited
        // pipe), reap the direct child, and join both pipe threads. Without the
        // per-invocation job a helper may still hold a pipe open, so the threads
        // are detached to keep the deadline bounded.
        match outcome {
            Outcome::TimedOut => {
                stop_provider(&mut child, job.as_ref(), writer, reader);
                return Err(ProviderError::Timeout);
            }
            Outcome::TooLarge => {
                stop_provider(&mut child, job.as_ref(), writer, reader);
                return Err(ProviderError::ResponseTooLarge {
                    limit: MAX_PROVIDER_RESPONSE_BYTES,
                });
            }
            Outcome::WaitFailed(error) => {
                stop_provider(&mut child, job.as_ref(), writer, reader);
                return Err(ProviderError::Read(error));
            }
            Outcome::Complete => {
                // Both pipes reached EOF, so both threads have finished.
                drop(writer.join());
                drop(reader.join());
            }
        }

        // The child exited and both pipes reached EOF. First match wins:
        // oversize, nonzero exit, write, then decode.
        let Some(read_result) = read_result else {
            return Err(ProviderError::Read(std::io::Error::other(
                "the setup provider produced no read outcome",
            )));
        };
        let bytes = match read_result {
            ReadOutcome::Done(bytes) => bytes,
            ReadOutcome::TooLarge => {
                return Err(ProviderError::ResponseTooLarge {
                    limit: MAX_PROVIDER_RESPONSE_BYTES,
                });
            }
            ReadOutcome::Failed(error) => return Err(ProviderError::Read(error)),
        };
        let Some(status) = status else {
            return Err(ProviderError::Exit { code: None });
        };
        if !status.success() {
            return Err(ProviderError::Exit {
                code: status.code(),
            });
        }
        if let Some(Err(error)) = write_result {
            return Err(ProviderError::Write(error));
        }

        let text = std::str::from_utf8(&bytes).map_err(|_| ProviderError::Encoding)?;
        let response: SetupResponse =
            serde_json::from_str(text).map_err(ProviderError::Malformed)?;
        if response.contract != SETUP_CONTRACT {
            return Err(ProviderError::Contract {
                found: response.contract,
            });
        }
        Ok(response)
    }
}

fn reap(child: &mut Child) {
    #[cfg(test)]
    CHILDREN_REAPED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    drop(child.kill());
    drop(child.wait());
}

/// End a failed invocation. With the per-invocation job, terminate the whole
/// provider tree so an inherited pipe closes, then reap the direct child and
/// join both pipe threads. Without a job, reap the direct child and let a
/// thread that may still be blocked on a surviving pipe detach.
fn stop_provider(
    child: &mut Child,
    job: Option<&Job>,
    writer: thread::JoinHandle<()>,
    reader: thread::JoinHandle<()>,
) {
    let Some(job) = job else {
        reap(child);
        return;
    };
    job.terminate();
    reap(child);
    drop(writer.join());
    drop(reader.join());
}

fn write_request(mut stdin: std::process::ChildStdin, payload: &[u8]) -> std::io::Result<()> {
    stdin.write_all(payload)?;
    stdin.flush()
}

enum Outcome {
    Complete,
    TooLarge,
    TimedOut,
    WaitFailed(std::io::Error),
}

enum ReadOutcome {
    Done(Vec<u8>),
    TooLarge,
    Failed(std::io::Error),
}

fn read_bounded(mut stdout: ChildStdout) -> ReadOutcome {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match stdout.read(&mut chunk) {
            Ok(0) => return ReadOutcome::Done(buffer),
            Ok(read) => {
                if buffer.len() + read > MAX_PROVIDER_RESPONSE_BYTES {
                    return ReadOutcome::TooLarge;
                }
                buffer.extend_from_slice(&chunk[..read]);
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return ReadOutcome::Failed(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contract_constants_are_pinned() {
        assert_eq!(SETUP_CONTRACT, "flex-odbc-setup/1");
        assert_eq!(DEFAULT_PROVIDER_TIMEOUT, Duration::from_secs(30));
        assert_eq!(MAX_PROVIDER_RESPONSE_BYTES, 1024 * 1024);
    }

    #[test]
    fn new_request_fills_the_defaults() {
        let schema = serde_json::json!({"version": 1});
        let request = SetupRequest::new(SetupMode::Add, "flex-odbc", schema.clone());

        assert_eq!(request.contract, SETUP_CONTRACT);
        assert_eq!(request.mode, SetupMode::Add);
        assert_eq!(request.driver, "flex-odbc");
        assert_eq!(request.schema, schema);
        assert_eq!(request.scope, SetupScope::User);
        assert!(request.dsn.is_none());
        assert!(request.hwnd.is_none());
        assert!(request.values.is_empty());
        assert!(request.secret_keys.is_empty());
        assert_eq!(request.flags, SetupFlags::default());
        assert!(request.retry.is_none());
        assert!(request.enumeration.is_none());
    }

    #[test]
    fn setup_flags_serialize_test_and_required_only() {
        assert!(!SetupFlags::default().test);
        assert!(!SetupFlags::default().required_only);
        assert!(SetupFlags::default().editable_keys.is_empty());

        let flags = SetupFlags {
            test: true,
            required_only: true,
            editable_keys: vec!["PWD".to_owned()],
        };
        assert_eq!(
            serde_json::to_value(&flags).expect("serialize flags"),
            serde_json::json!({
                "test": true,
                "required_only": true,
                "editable_keys": ["PWD"],
            })
        );

        let parsed: SetupFlags =
            serde_json::from_str(r#"{"test": true, "required_only": false, "future_flag": 1}"#)
                .expect("parse flags");
        assert!(parsed.test);
        assert!(!parsed.required_only);
        assert!(parsed.editable_keys.is_empty());
        assert_eq!(
            serde_json::from_str::<SetupFlags>("{}").expect("parse defaults"),
            SetupFlags::default()
        );

        // The engine, not the constructor, turns Test on.
        let request = SetupRequest::new(SetupMode::Add, "flex-odbc", serde_json::json!({}));
        assert!(!request.flags.test);
    }

    #[test]
    fn a_request_serializes_every_key() {
        let mut request =
            SetupRequest::new(SetupMode::Configure, "flex-odbc", serde_json::json!({}));
        request.scope = SetupScope::System;
        request
            .values
            .insert("Server".to_owned(), "localhost".to_owned());
        request.secret_keys.push("Password".to_owned());

        let value = serde_json::to_value(&request).expect("serialize");
        let object = value.as_object().expect("an object");

        for key in [
            "contract",
            "mode",
            "driver",
            "dsn",
            "scope",
            "hwnd",
            "schema",
            "values",
            "secret_keys",
            "flags",
            "retry",
            "enumeration",
        ] {
            assert!(object.contains_key(key), "missing {key}");
        }
        assert_eq!(value["contract"], serde_json::json!(SETUP_CONTRACT));
        assert_eq!(value["mode"], serde_json::json!("configure"));
        assert_eq!(value["scope"], serde_json::json!("system"));
        assert_eq!(value["dsn"], serde_json::Value::Null);
        assert_eq!(value["hwnd"], serde_json::Value::Null);
        assert_eq!(value["retry"], serde_json::Value::Null);
        assert_eq!(value["enumeration"], serde_json::Value::Null);
        assert_eq!(value["values"], serde_json::json!({"Server": "localhost"}));
        assert_eq!(value["secret_keys"], serde_json::json!(["Password"]));

        assert_eq!(
            serde_json::to_value(SetupMode::Add).expect("serialize"),
            serde_json::json!("add")
        );
        assert_eq!(
            serde_json::to_value(SetupMode::ConnectPrompt).expect("serialize"),
            serde_json::json!("connect_prompt")
        );
        assert_eq!(
            serde_json::to_value(SetupScope::User).expect("serialize"),
            serde_json::json!("user")
        );
    }

    #[test]
    fn a_response_parses_with_defaulted_and_present_members() {
        let minimal: SetupResponse =
            serde_json::from_str(r#"{"contract":"flex-odbc-setup/1","action":"ok"}"#)
                .expect("parse minimal");
        assert_eq!(minimal.contract, SETUP_CONTRACT);
        assert_eq!(minimal.action, SetupAction::Ok);
        assert_eq!(minimal.dsn, None);
        assert!(minimal.values.is_empty());
        assert!(minimal.diagnostics.is_empty());
        assert!(minimal.enumeration.is_none());

        let full: SetupResponse = serde_json::from_str(
            r#"{"contract":"flex-odbc-setup/1","action":"cancel","dsn":"MyDSN",
                "values":{"Server":"localhost"},
                "diagnostics":[{"severity":"warning","message":"check the port"}]}"#,
        )
        .expect("parse full");
        assert_eq!(full.action, SetupAction::Cancel);
        assert_eq!(full.dsn.as_deref(), Some("MyDSN"));
        assert_eq!(
            full.values.get("Server").map(String::as_str),
            Some("localhost")
        );
        assert_eq!(full.diagnostics.len(), 1);
        assert_eq!(full.diagnostics[0].severity, "warning");
        assert_eq!(full.diagnostics[0].message, "check the port");
    }

    #[test]
    fn an_unknown_action_fails_and_a_wrong_contract_parses() {
        assert!(
            serde_json::from_str::<SetupResponse>(
                r#"{"contract":"flex-odbc-setup/1","action":"explode"}"#
            )
            .is_err()
        );

        let response: SetupResponse =
            serde_json::from_str(r#"{"contract":"flex-odbc-setup/2","action":"ok"}"#)
                .expect("a wrong contract still parses");
        assert_ne!(response.contract, SETUP_CONTRACT);
    }

    #[test]
    fn an_enumerate_action_parses_with_its_scope() {
        let response: SetupResponse = serde_json::from_str(
            r#"{"contract":"flex-odbc-setup/1","action":"enumerate",
                "enumeration":{"scope":"databases"}}"#,
        )
        .expect("parse");
        assert_eq!(response.action, SetupAction::Enumerate);
        assert_eq!(
            response.enumeration,
            Some(SetupEnumerateAction {
                scope: "databases".to_owned()
            })
        );
        assert_eq!(
            serde_json::to_value(SetupAction::Enumerate).expect("serialize"),
            serde_json::json!("enumerate")
        );

        let unscoped: SetupResponse =
            serde_json::from_str(r#"{"contract":"flex-odbc-setup/1","action":"enumerate"}"#)
                .expect("parse");
        assert_eq!(unscoped.action, SetupAction::Enumerate);
        assert!(unscoped.enumeration.is_none());
    }

    #[test]
    fn an_enumeration_result_round_trips_every_field() {
        let result = EnumerationResult {
            supported: true,
            scope: "schemas".to_owned(),
            names: vec!["dbo".to_owned()],
            truncated: true,
            diagnostics: vec![SetupDiagnostic {
                severity: "error".to_owned(),
                message: "08001: connection refused".to_owned(),
            }],
        };
        let value = serde_json::to_value(&result).expect("serialize");
        assert_eq!(
            value,
            serde_json::json!({
                "supported": true,
                "scope": "schemas",
                "names": ["dbo"],
                "truncated": true,
                "diagnostics": [{"severity": "error", "message": "08001: connection refused"}],
            })
        );
        assert_eq!(
            serde_json::from_value::<EnumerationResult>(value).expect("parse"),
            result
        );
    }

    use crate::config::GrpcAuthKeys;

    fn request() -> SetupRequest {
        SetupRequest::new(
            SetupMode::Configure,
            "flex-odbc",
            serde_json::json!({"version": 1}),
        )
    }

    fn provider_config(program: &std::path::Path, sha256: Option<[u8; 32]>) -> DriverConfig {
        let mut config = DriverConfig::test_grpc("https://127.0.0.1:443", GrpcAuthKeys::default());
        config.setup_provider = Some(format!("\"{}\"", program.display()));
        config.setup_provider_sha256 = sha256;
        config
    }

    #[test]
    fn from_config_copies_the_pin_and_from_command_has_none() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("provider.exe");
        std::fs::write(&path, b"").expect("write");
        let digest = [0x11_u8; 32];

        let from_command =
            SetupProvider::from_command(&format!("\"{}\"", path.display())).expect("from_command");
        assert_eq!(from_command.sha256(), None);

        let config = provider_config(&path, Some(digest));
        let from_config = SetupProvider::from_config(&config)
            .expect("from_config")
            .expect("some provider");
        assert_eq!(from_config.sha256(), Some(digest));
    }

    #[cfg(windows)]
    fn executable_with_dacl(dir: &std::path::Path, sddl: &str) -> std::path::PathBuf {
        let dir = crate::platform::security::long_temp_path(dir);
        let path = dir.join("provider.exe");
        std::fs::write(&path, b"not a portable executable").expect("write");
        assert!(crate::platform::security::set_test_dacl(&path, sddl));
        path
    }

    #[cfg(windows)]
    fn file_digest(path: &std::path::Path) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        let bytes = std::fs::read(path).expect("read the provider");
        let digest = Sha256::digest(&bytes);
        let mut out = [0_u8; 32];
        out.copy_from_slice(&digest);
        out
    }

    #[cfg(windows)]
    #[test]
    fn invoke_refuses_a_provider_program_writable_by_everyone() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = executable_with_dacl(temp.path(), "D:P(A;;FA;;;OW)(A;;FA;;;WD)");
        let provider =
            SetupProvider::from_command(&format!("\"{}\"", path.display())).expect("provider");
        let error = provider
            .invoke(&request())
            .expect_err("a foreign write ACE is refused before spawn");
        assert!(
            matches!(
                &error,
                ProviderError::LaunchPath { reason }
                    if *reason == "the file grants write access to another principal"
            ),
            "{error:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn invoke_refuses_a_provider_whose_sha256_does_not_match_the_pin() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = executable_with_dacl(temp.path(), "D:P(A;;FA;;;OW)");
        let mut pin = file_digest(&path);
        pin[0] ^= 0xFF;
        let config = provider_config(&path, Some(pin));
        let provider = SetupProvider::from_config(&config)
            .expect("from_config")
            .expect("some provider");
        let error = provider
            .invoke(&request())
            .expect_err("a mismatched pin is refused before spawn");
        assert!(
            matches!(
                &error,
                ProviderError::LaunchPath { reason }
                    if *reason == "the file's SHA-256 does not match SetupProviderSha256"
            ),
            "{error:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn invoke_accepts_a_matching_sha256_pin_and_reaches_spawn() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = executable_with_dacl(temp.path(), "D:P(A;;FA;;;OW)");
        let digest = file_digest(&path);
        let config = provider_config(&path, Some(digest));
        let provider = SetupProvider::from_config(&config)
            .expect("from_config")
            .expect("some provider");
        match provider.invoke(&request()) {
            Err(ProviderError::Spawn(_)) => {}
            other => panic!("expected Spawn after the pin check passed, got {other:?}"),
        }
    }

    #[cfg(windows)]
    fn launchable_cmd(dir: &std::path::Path) -> std::path::PathBuf {
        let dir = crate::platform::security::long_temp_path(dir);
        let source = std::env::var_os("SystemRoot")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
            .join("System32")
            .join("cmd.exe");
        let target = dir.join("cmd.exe");
        std::fs::copy(source, &target).expect("copy cmd.exe");
        target
    }

    #[cfg(windows)]
    #[test]
    fn invoke_pins_the_module_before_spawning_the_pipe_threads() {
        let temp = tempfile::tempdir().expect("tempdir");
        let cmd = launchable_cmd(temp.path());
        let script = temp.path().join("respond.cmd");
        std::fs::write(
            &script,
            "@echo {\"contract\":\"flex-odbc-setup/1\",\"action\":\"ok\"}\r\n",
        )
        .expect("write the stub provider script");
        let provider = SetupProvider::from_command(&format!(
            "\"{}\" /c \"{}\"",
            cmd.display(),
            script.display()
        ))
        .expect("provider");
        let response = provider
            .invoke(&request())
            .expect("the stub provider returns a valid response");
        assert_eq!(response.action, SetupAction::Ok);
        assert!(
            crate::platform::pinned_sites() & (1 << crate::platform::PinSite::Provider as u32) != 0,
            "invoke pins the module before spawning the provider pipe threads"
        );
    }

    #[cfg(windows)]
    #[test]
    fn invoke_aborts_without_pipe_threads_when_the_module_pin_fails() {
        use std::sync::atomic::Ordering;

        use crate::platform::{Job, PinSite};

        let temp = tempfile::tempdir().expect("tempdir");
        let cmd = launchable_cmd(temp.path());
        let script = temp.path().join("respond.cmd");
        std::fs::write(&script, "@ping -n 60 127.0.0.1 >nul\r\n")
            .expect("write the stub provider script");
        let provider = SetupProvider::from_command(&format!(
            "\"{}\" /c \"{}\"",
            cmd.display(),
            script.display()
        ))
        .expect("provider");

        let terminations_before = Job::terminations_for_test();
        let spawns_before = PIPE_THREADS_SPAWNED.load(Ordering::Relaxed);
        let reaps_before = CHILDREN_REAPED.load(Ordering::Relaxed);

        let error = {
            let _guard = PinSite::Provider.force_failure_for_test();
            let error = provider
                .invoke(&request())
                .expect_err("a failed module pin aborts the invocation");
            assert_eq!(
                crate::platform::pinned_sites() & (1 << PinSite::Provider as u32),
                0,
                "a failed pin does not set the Provider pin bit"
            );
            error
        };

        assert!(
            matches!(error, ProviderError::ModulePin(_)),
            "expected ModulePin, got {error:?}"
        );
        assert_eq!(
            Job::terminations_for_test(),
            terminations_before + 1,
            "the per-invocation job is terminated"
        );
        assert_eq!(
            CHILDREN_REAPED.load(Ordering::Relaxed),
            reaps_before + 1,
            "the child is reaped"
        );
        assert_eq!(
            PIPE_THREADS_SPAWNED.load(Ordering::Relaxed),
            spawns_before,
            "no pipe thread is spawned"
        );
    }

    #[cfg(windows)]
    #[test]
    fn invoke_with_an_accepted_dacl_and_no_pin_reaches_spawn() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = executable_with_dacl(temp.path(), "D:P(A;;FA;;;OW)");
        let provider =
            SetupProvider::from_command(&format!("\"{}\"", path.display())).expect("provider");
        match provider.invoke(&request()) {
            Err(ProviderError::Spawn(_)) => {}
            other => panic!("expected Spawn with no pin, got {other:?}"),
        }
    }
}
