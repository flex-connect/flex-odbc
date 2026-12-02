//! Per-call outcomes and the PASS/DIFF/PENDING/FAIL report.

use std::collections::BTreeMap;

/// How one captured call fared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Pass,
    Diff,
    Pending,
    Fail,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Diff => "DIFF",
            Self::Pending => "PENDING",
            Self::Fail => "FAIL",
        }
    }
}

/// The result of replaying one fixture step.
#[derive(Debug, Clone)]
pub struct StepOutcome {
    pub session: String,
    pub id: String,
    pub call: String,
    /// Arguments shown next to the call, such as `column=2 field=SQL_DESC_NAME`.
    pub detail: Option<String>,
    pub status: Status,
    /// The trace lost the EXIT record, so the call executed without a captured
    /// expectation to compare against.
    pub unasserted: bool,
    pub expected: String,
    pub actual: String,
    pub note: Option<String>,
    pub original_sql: Option<String>,
    pub sample_sql: Option<String>,
}

/// The result of replaying a fixture.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub backend: String,
    pub outcomes: Vec<StepOutcome>,
    /// Set when DM mode could not start because the DSN/driver is missing.
    pub skipped: Option<String>,
    /// Number of sessions in the capture; >1 means the source trace interleaved
    /// concurrent connections even though replay is sequential.
    pub captured_sessions: usize,
    pub known_missing_functions: Vec<String>,
}

/// The four status counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub pass: usize,
    /// Subset of `pass + diff` calls whose captured EXIT record was lost, so
    /// they were executed but not asserted.
    pub unasserted: usize,
    pub diff: usize,
    pub pending: usize,
    pub fail: usize,
}

impl Report {
    pub fn new(backend: impl Into<String>) -> Self {
        Self {
            backend: backend.into(),
            outcomes: Vec::new(),
            skipped: None,
            captured_sessions: 0,
            known_missing_functions: Vec::new(),
        }
    }

    pub fn push(&mut self, outcome: StepOutcome) {
        self.outcomes.push(outcome);
    }

    pub fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        for outcome in &self.outcomes {
            match outcome.status {
                Status::Pass => counts.pass += 1,
                Status::Diff => counts.diff += 1,
                Status::Pending => counts.pending += 1,
                Status::Fail => counts.fail += 1,
            }
            if outcome.unasserted && matches!(outcome.status, Status::Pass | Status::Diff) {
                counts.unasserted += 1;
            }
        }
        counts
    }

    /// Pending calls grouped by the captured function name.
    pub fn pending_functions(&self) -> BTreeMap<String, usize> {
        let mut groups = BTreeMap::new();
        for outcome in &self.outcomes {
            if outcome.status == Status::Pending {
                *groups.entry(outcome.call.clone()).or_insert(0) += 1;
            }
        }
        groups
    }

    /// Exit status: FAIL always fails; DIFF fails only under `--strict`.
    pub fn has_failures(&self, strict: bool) -> bool {
        let counts = self.counts();
        counts.fail > 0 || (strict && counts.diff > 0)
    }

    /// Print the report. `summary_only` suppresses per-call lines.
    pub fn print(&self, summary_only: bool) {
        if let Some(reason) = &self.skipped {
            println!("DM mode skipped: {reason}");
        }
        if !summary_only {
            let mut session = "";
            for outcome in &self.outcomes {
                if outcome.session != session {
                    session = &outcome.session;
                    println!("\n=== {session} ===");
                }
                let detail = outcome
                    .detail
                    .as_deref()
                    .map(|detail| format!(" ({detail})"))
                    .unwrap_or_default();
                println!(
                    "[{}] {} {}{} expected={} actual={}",
                    outcome.status.label(),
                    outcome.id,
                    outcome.call,
                    detail,
                    outcome.expected,
                    outcome.actual
                );
                if let Some(sql) = &outcome.original_sql {
                    println!("        original: {sql}");
                }
                if let Some(sql) = &outcome.sample_sql
                    && outcome.original_sql.as_deref() != Some(sql.as_str())
                {
                    println!("        sample:   {sql}");
                }
                if let Some(note) = &outcome.note {
                    println!("        note: {note}");
                }
            }
        }

        let counts = self.counts();
        println!("\n=== summary ===");
        println!("backend: {}", self.backend);
        if self.captured_sessions > 1 {
            println!(
                "capture: {} sessions replayed sequentially (the source trace interleaves them)",
                self.captured_sessions
            );
        }
        println!(
            "PASS {} ({} unasserted: captured EXIT lost)  DIFF {}  PENDING {}  FAIL {}",
            counts.pass, counts.unasserted, counts.diff, counts.pending, counts.fail
        );
        let pending = self.pending_functions();
        if !pending.is_empty() {
            println!("pending functions:");
            for (function, count) in pending {
                println!("  {function} ({count})");
            }
        }
        if !self.known_missing_functions.is_empty() {
            println!(
                "known missing or undispatched functions observed in the trace: {}",
                self.known_missing_functions.join(", ")
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(status: Status, call: &str) -> StepOutcome {
        StepOutcome {
            session: "orders".to_owned(),
            id: "001".to_owned(),
            call: call.to_owned(),
            detail: None,
            status,
            unasserted: false,
            expected: "-".to_owned(),
            actual: "-".to_owned(),
            note: None,
            original_sql: None,
            sample_sql: None,
        }
    }

    #[test]
    fn counts_and_pending_groups_are_reported() {
        let mut report = Report::new("library");
        report.push(outcome(Status::Pass, "SQLFetch"));
        let mut unasserted = outcome(Status::Pass, "SQLFetch");
        unasserted.unasserted = true;
        report.push(unasserted);
        report.push(outcome(Status::Pending, "SQLGetInfoW"));
        report.push(outcome(Status::Pending, "SQLGetInfoW"));
        report.push(outcome(Status::Diff, "SQLFetch"));
        let counts = report.counts();
        assert_eq!(
            counts,
            Counts {
                pass: 2,
                unasserted: 1,
                diff: 1,
                pending: 2,
                fail: 0
            }
        );
        assert_eq!(report.pending_functions()["SQLGetInfoW"], 2);
        assert!(!report.has_failures(false));
        assert!(report.has_failures(true));
    }
}
