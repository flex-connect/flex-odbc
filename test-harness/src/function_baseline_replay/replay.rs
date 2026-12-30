use super::policy::*;
use super::step::execute_step;
use super::*;
/// The connection string the replay uses for "default"/"given" connect steps.
/// The capture never records the SQL Server connection string (credentials),
/// so replay connects with its own; setup steps are not asserted, and every
/// assert step checks return code and SQLSTATE, not the string.
pub(super) const DEFAULT_REPLAY_CONNECTION_STRING: &str = crate::DEFAULT_REPLAY_CONNECTION_STRING;

/// The scenario whose connect needs a registered `replay` user DSN so that
/// `DSN=replay;` resolves to a completed string longer than its output buffer.
#[cfg(windows)]
pub(super) const REPLAY_DSN_SCENARIO: &str = "driver_connect_registered_dsn_truncated_output";

/// A temporary user DSN seeded under [`ODBCINI_ROOT_ENV`] for one scenario.
///
/// The fixture is installed before the scenario runs and restores the previous
/// root (and removes its registry tree) when it drops, so no other scenario
/// observes the data source.
#[cfg(windows)]
mod dsn_fixture {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use flex_odbc::platform::registry::{self, Root};
    use flex_odbc::setup_engine::dsn::ConnectionString;
    use flex_odbc::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};

    const DEFAULT_NAME: &str = "replay";
    const DEFAULT_DRIVER: &str = "flex-odbc";

    pub(crate) struct Fixture {
        previous: Option<OsString>,
        root: String,
    }

    impl Fixture {
        // Test fixture setup: a failure to seed the throwaway DSN means the
        // test environment is broken, so panicking is the intended report.
        #[allow(clippy::expect_used, clippy::panic)]
        pub(crate) fn install(configured: &str) -> Option<Self> {
            let parsed = ConnectionString::parse_lenient(configured);
            let name = parsed
                .get("DSN")
                .filter(|value| !value.is_empty())
                .unwrap_or(DEFAULT_NAME)
                .to_owned();
            let driver = parsed
                .get("DRIVER")
                .filter(|value| !value.is_empty())
                .unwrap_or(DEFAULT_DRIVER)
                .to_owned();
            let values: BTreeMap<String, String> = parsed
                .iter()
                .filter(|(key, _)| {
                    !key.eq_ignore_ascii_case("DSN") && !key.eq_ignore_ascii_case("DRIVER")
                })
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
            if OdbcIni::from_env().read_dsn(&name).ok().flatten().is_some() {
                return None;
            }

            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = format!(
                r"SOFTWARE\FlexOdbcTests\replay-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let previous = std::env::var_os(ODBCINI_ROOT_ENV);
            // SAFETY: the replay runner executes one scenario at a time in this
            // process, and the fixture restores the variable when it drops.
            unsafe { std::env::set_var(ODBCINI_ROOT_ENV, &root) };

            if OdbcIni::from_env()
                .write_dsn(Scope::User, &name, &driver, &values)
                .is_err()
            {
                registry::delete(Root::CurrentUser, &root).unwrap_or(());
                // SAFETY: as in the set above.
                unsafe {
                    match previous.as_ref() {
                        Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                        None => std::env::remove_var(ODBCINI_ROOT_ENV),
                    }
                }
                panic!("could not seed the replay DSN");
            }

            Some(Self { previous, root })
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            registry::delete(Root::CurrentUser, &self.root).unwrap_or(());
            // SAFETY: as in `install`.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                    None => std::env::remove_var(ODBCINI_ROOT_ENV),
                }
            }
        }
    }
}
/// Replay controls for `--allow-unsupported` and connection configuration.
pub struct ReplayOptions<'a> {
    pub allow_unsupported: bool,
    pub declared: &'a [String],
    pub connection_string: &'a str,
}

/// Result of replaying the whole baseline.
#[derive(Debug, Default)]
pub struct ReplaySummary {
    pub passed: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub pending: Vec<(String, String)>,
    pub skipped: Vec<Skipped>,
    pub exercised: BTreeSet<String>,
}

/// Replay every policy-admitted scenario of a document, with skips disabled.
pub fn replay_document(driver: &dyn DriverApi, document: &BaselineDocument) -> ReplaySummary {
    replay_document_with(
        driver,
        document,
        &ReplayOptions {
            allow_unsupported: false,
            declared: &[],
            connection_string: DEFAULT_REPLAY_CONNECTION_STRING,
        },
    )
}

/// Replay every policy-admitted scenario, optionally skipping declared gaps.
///
/// A scenario skips only when its first failing step satisfies
/// [`skip_for_unsupported`]. Every other failure stays a failure.
pub fn replay_document_with(
    driver: &dyn DriverApi,
    document: &BaselineDocument,
    options: &ReplayOptions<'_>,
) -> ReplaySummary {
    let skips_enabled = options.allow_unsupported && !options.declared.is_empty();
    let mut summary = ReplaySummary::default();
    for scenario in &document.scenarios {
        if !replay_policy_allows(scenario) {
            continue;
        }
        match classify_scenario(scenario) {
            Err(error) => summary.failed.push((scenario.name.clone(), error)),
            Ok(ReplayStatus::Pending(reason)) => {
                summary.pending.push((scenario.name.clone(), reason))
            }
            Ok(ReplayStatus::Replayable) => {
                let ScenarioReplay { failure, exercised } =
                    replay_scenario_detailed(driver, scenario, options.connection_string);
                summary.exercised.extend(exercised);
                match failure {
                    None => summary.passed.push(scenario.name.clone()),
                    Some(failure) => {
                        if skips_enabled
                            && let Some(step) = failure.step
                            && skip_for_unsupported(
                                options.declared,
                                &step.call,
                                step.expects_success,
                                step.return_code,
                                step.sql_state.as_deref(),
                            )
                        {
                            summary.skipped.push(Skipped {
                                name: scenario.name.clone(),
                                call: step.call,
                                sql_state: step.sql_state.unwrap_or_default(),
                            });
                            continue;
                        }
                        summary.failed.push((scenario.name.clone(), failure.error));
                    }
                }
            }
        }
    }
    summary
}

/// The handles a replayed scenario holds. Capture scenarios use one env, one
/// dbc, up to two statements, and one explicit descriptor, named
/// "env"/"dbc"/"stmt"/"stmt2"/"desc" in step args.
#[derive(Default)]
pub(super) struct ReplayState {
    pub(super) env: SQLHENV,
    pub(super) dbc: SQLHDBC,
    pub(super) stmt: SQLHSTMT,
    pub(super) stmt2: SQLHSTMT,
    pub(super) desc: SQLHDESC,
    pub(super) dst: SQLHDESC,
    pub(super) ard: SQLHDESC,
    pub(super) ard2: SQLHDESC,
    pub(super) apd: SQLHDESC,
    pub(super) ird: SQLHDESC,
    pub(super) ipd: SQLHDESC,
    pub(super) ipd2: SQLHDESC,
}

impl ReplayState {
    pub(super) fn handle(&self, name: &str) -> Result<SQLHANDLE, String> {
        match name {
            "env" => Ok(self.env),
            "dbc" => Ok(self.dbc),
            "stmt" => Ok(self.stmt),
            "stmt2" => Ok(self.stmt2),
            // The first explicit descriptor is "desc" in single-descriptor
            // scenarios and "src" in the copy scenarios; "dst" is the second.
            "desc" | "src" => Ok(self.desc),
            "dst" => Ok(self.dst),
            "ard" => Ok(self.ard),
            "ard2" => Ok(self.ard2),
            "apd" => Ok(self.apd),
            "ird" => Ok(self.ird),
            "ipd" => Ok(self.ipd),
            "ipd2" => Ok(self.ipd2),
            // The capture names null and bogus handles in `dm` scenarios;
            // both go to the driver, which returns SQL_INVALID_HANDLE.
            "null" | "bogus" => Ok(std::ptr::null_mut()),
            other => Err(format!("unknown handle name '{other}'")),
        }
    }

    pub(super) fn handle_of_type(&self, handle_type: &str) -> Result<SQLHANDLE, String> {
        match handle_type {
            "SQL_HANDLE_ENV" => Ok(self.env),
            "SQL_HANDLE_DBC" => Ok(self.dbc),
            "SQL_HANDLE_STMT" => Ok(self.stmt),
            "SQL_HANDLE_DESC" => Ok(self.desc),
            other => Err(format!("unknown handle type '{other}'")),
        }
    }

    pub(super) fn remember_env(&mut self, env: SQLHENV) -> Result<(), String> {
        if !self.env.is_null() {
            return Err(self.second_allocation("env"));
        }
        self.env = env;
        Ok(())
    }

    pub(super) fn remember_dbc(&mut self, dbc: SQLHDBC) -> Result<(), String> {
        if !self.dbc.is_null() {
            return Err(self.second_allocation("dbc"));
        }
        self.dbc = dbc;
        Ok(())
    }

    /// Remember a statement handle in the next free slot. The capture's second
    /// `alloc_stmt` step carries no label, so allocation order decides whether
    /// it is `stmt` or `stmt2`.
    pub(super) fn remember_stmt(&mut self, stmt: SQLHSTMT) -> Result<(), String> {
        if self.stmt.is_null() {
            self.stmt = stmt;
            return Ok(());
        }
        if self.stmt2.is_null() {
            self.stmt2 = stmt;
            return Ok(());
        }
        Err(self.second_allocation("statement"))
    }

    pub(super) fn remember_desc(&mut self, desc: SQLHDESC) -> Result<(), String> {
        if self.desc.is_null() {
            self.desc = desc;
            return Ok(());
        }
        if self.dst.is_null() {
            self.dst = desc;
            return Ok(());
        }
        Err(self.second_allocation("descriptor"))
    }

    /// Remember an implicit descriptor token under the captured output name.
    pub(super) fn remember_descriptor(
        &mut self,
        name: &str,
        descriptor: SQLHDESC,
    ) -> Result<(), String> {
        let slot = match name {
            "ard" => &mut self.ard,
            "ard2" => &mut self.ard2,
            "apd" => &mut self.apd,
            "ird" => &mut self.ird,
            "ipd" => &mut self.ipd,
            "ipd2" => &mut self.ipd2,
            other => return Err(format!("unknown descriptor output name '{other}'")),
        };
        *slot = descriptor;
        Ok(())
    }

    pub(super) fn second_allocation(&self, kind: &str) -> String {
        format!(
            "the scenario allocates a second {kind}; the replay runner supports \
             one env, one dbc, two statements, and two descriptors per scenario \
             (what the capture catalog writes today)"
        )
    }
}

/// Replay one scenario: execute every step in order and assert the `match`
/// fields of each assert step. Handles are torn down afterwards, mirroring
/// the capture tool's `Cleanup()`.
pub fn replay_scenario(driver: &dyn DriverApi, scenario: &Scenario) -> Result<(), String> {
    replay_scenario_detailed(driver, scenario, DEFAULT_REPLAY_CONNECTION_STRING)
        .failure
        .map_or(Ok(()), |failure| Err(failure.error))
}

/// One replayed scenario's outcome, including the calls it exercised.
pub(super) struct ScenarioReplay {
    failure: Option<ScenarioFailure>,
    exercised: Vec<String>,
}

/// Replay one scenario and report its first failure, if any, including the
/// failing step. A scenario that replays green returns `None`.
pub fn replay_scenario_failure(
    driver: &dyn DriverApi,
    scenario: &Scenario,
) -> Option<ScenarioFailure> {
    replay_scenario_detailed(driver, scenario, DEFAULT_REPLAY_CONNECTION_STRING).failure
}

/// The first failing step of a scenario, when it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioFailure {
    pub error: String,
    /// Set when the failure came from a matched step, not a runner error.
    pub step: Option<FailingStep>,
}

/// The call and live outcome of the first failing step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailingStep {
    pub call: String,
    pub expects_success: bool,
    pub return_code: i16,
    pub sql_state: Option<String>,
}

/// Replay one scenario, reporting the first failing step and every call the
/// scenario executed.
pub(super) fn replay_scenario_detailed(
    driver: &dyn DriverApi,
    scenario: &Scenario,
    connection_string: &str,
) -> ScenarioReplay {
    // The DSN-resolution scenario needs a registered `replay` user DSN; the
    // fixture restores the environment and registry when the scenario ends.
    #[cfg(windows)]
    let _dsn_fixture = (scenario.name == REPLAY_DSN_SCENARIO)
        .then(|| dsn_fixture::Fixture::install(connection_string))
        .flatten();

    let connection = ReplayConnection::new(connection_string);
    let mut state = ReplayState::default();
    let mut exercised = Vec::new();
    let failure = (|| {
        for step in &scenario.steps {
            let outcome = match execute_step(driver, &mut state, step, &connection) {
                Ok(outcome) => outcome,
                Err(error) => {
                    return Some(ScenarioFailure { error, step: None });
                }
            };
            exercised.push(step.call.clone());
            if let Err(error) = step_matches(step, &outcome) {
                return Some(ScenarioFailure {
                    error: format!("scenario '{}': {error}", scenario.name),
                    step: Some(FailingStep {
                        call: step.call.clone(),
                        expects_success: baseline_expects_success(step.return_code),
                        return_code: outcome.return_code,
                        sql_state: outcome.sql_state,
                    }),
                });
            }
        }
        None
    })();
    teardown(driver, &state);
    ScenarioReplay { failure, exercised }
}

pub(super) fn teardown(driver: &dyn DriverApi, state: &ReplayState) {
    if !state.dst.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_DESC, state.dst);
    }
    if !state.desc.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_DESC, state.desc);
    }
    if !state.stmt2.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_STMT, state.stmt2);
    }
    if !state.stmt.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_STMT, state.stmt);
    }
    if !state.dbc.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_DBC, state.dbc);
    }
    if !state.env.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_ENV, state.env);
    }
}

/// The configured replay connection string split into the driver-connect
/// bytes and the SQLConnect `provided` DSN/UID/PWD values.
pub(super) struct ReplayConnection {
    pub(super) input: Vec<u8>,
    pub(super) dsn: String,
    pub(super) user: String,
    pub(super) pwd: String,
}

impl ReplayConnection {
    pub(super) fn new(connection_string: &str) -> Self {
        let parsed =
            flex_odbc::setup_engine::dsn::ConnectionString::parse_lenient(connection_string);
        let mut input = connection_string.as_bytes().to_vec();
        input.push(0);
        Self {
            input,
            dsn: parsed
                .get("DSN")
                .filter(|value| !value.is_empty())
                .unwrap_or("replay")
                .to_owned(),
            user: parsed
                .get("UID")
                .filter(|value| !value.is_empty())
                .unwrap_or("user")
                .to_owned(),
            pwd: parsed
                .get("PWD")
                .filter(|value| !value.is_empty())
                .unwrap_or("secret")
                .to_owned(),
        }
    }

    pub(super) fn nts(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }
}
