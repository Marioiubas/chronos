//! `chronos-invariants/1` (ADR-0046): a run's invariant checks as a report. The checks themselves, and their messages,
//! are Java's (`consensus::invariants`, `RaftCluster::violations`). This module classifies each message into an
//! invariant family by its template, counts what each family could examine in the trace, and gives each family a
//! status: `fail` with a violation, `pass` with none after examining something, `not_exercised` with nothing to
//! examine. A message no rule knows goes to an `unclassified` check that fails, so it is never lost.

use super::{kind_of, EVIDENCE_CLASS};
use crate::consensus::{invariants, Raft, RaftNote, Role};
use crate::evidence::Json;
use crate::network::TraceEvent;
use std::collections::BTreeMap;

pub const SCHEMA: &str = "chronos-invariants/1";

/// What a family counts as an observation: a note kind, or one of these refinements.
const LEADER_TERMS: &str = "leader terms";
const VOTES: &str = "RaftState with a vote";
const PRE_CANDIDATES: &str = "RaftState as pre-candidate";
const REQUESTS: &str = "EntryApplied with a request";
const CONFIGURATIONS: &str = "EntryAppended with a membership";
const NOTES: &str = "every note";

/// An invariant family: its id, what it states, and what in the trace it examines.
pub struct Family {
    pub id: &'static str,
    pub title: &'static str,
    pub observed_from: &'static [&'static str],
}

pub const FAMILIES: [Family; 19] = [
    Family {
        id: "election-safety",
        title: "At most one leader per term",
        observed_from: &[LEADER_TERMS],
    },
    Family {
        id: "election-quorum",
        title: "Every leader was observed to hold votes from a majority of its configuration",
        observed_from: &[LEADER_TERMS],
    },
    Family {
        id: "term-monotonicity",
        title: "No server's term decreases",
        observed_from: &["RaftState"],
    },
    Family {
        id: "one-vote-per-term",
        title: "A server votes for at most one candidate per term",
        observed_from: &[VOTES],
    },
    Family {
        id: "one-leadership-per-term",
        title: "A server leads a term at most once",
        observed_from: &[LEADER_TERMS],
    },
    Family {
        id: "prevote",
        title: "A pre-candidate does not advance its term",
        observed_from: &[PRE_CANDIDATES],
    },
    Family {
        id: "transfers",
        title: "A transfer starts at the leader of its term, to another member, and nothing is appended while it lasts",
        observed_from: &[
            "TransferStarted",
            "TransferAborted",
            "TransferRejected",
            "AutoTransferRejected",
        ],
    },
    Family {
        id: "apply-order",
        title: "Each server applies indexes in order, without gaps",
        observed_from: &["EntryApplied"],
    },
    Family {
        id: "state-machine-safety",
        title: "No two servers apply different entries at the same index",
        observed_from: &["EntryApplied"],
    },
    Family {
        id: "client-requests",
        title: "A client request executes at most once, after the requests it follows",
        observed_from: &[REQUESTS],
    },
    Family {
        id: "sessions",
        title: "Registered sessions open, expire, and are evicted alike on every server",
        observed_from: &["SessionOpened", "SessionExpired", "SessionLost"],
    },
    Family {
        id: "snapshots",
        title: "A snapshot is taken at the last applied index, and installed or restored with what was applied there",
        observed_from: &["SnapshotTaken", "SnapshotInstalled", "SnapshotRestored"],
    },
    Family {
        id: "reads",
        title: "A read returns the log's value and misses no write its mode promises to show",
        observed_from: &["QueryAnswered"],
    },
    Family {
        id: "configuration-changes",
        title: "Configuration entries follow one another as allowed steps, after an entry of the leader's term",
        observed_from: &[CONFIGURATIONS],
    },
    Family {
        id: "log-matching",
        title: "Logs that hold the same term at an index hold the same entries up to it",
        observed_from: &["EntryAppended"],
    },
    Family {
        id: "committed-durability",
        title: "Every applied entry is stored on a majority of the committed configuration",
        observed_from: &["EntryApplied"],
    },
    Family {
        id: "leader-completeness",
        title: "The last leader's log holds every applied entry",
        observed_from: &["EntryApplied"],
    },
    Family {
        id: "equal-state-machines",
        title: "Servers that applied through the same index hold the same state",
        observed_from: &["EntryApplied"],
    },
    Family {
        id: "halts",
        title: "No server halted on finding a state Raft rules out",
        observed_from: &[NOTES],
    },
];

/// The family id of a message no rule matches.
pub const UNCLASSIFIED: &str = "unclassified";

/// A message template: its id, its family, and whether a message (without its `t=N node: ` prefix) is of it.
pub struct Rule {
    pub id: &'static str,
    pub family: &'static str,
    pub matches: fn(&str) -> bool,
}

/// One rule per message template of `consensus::invariants`, most specific first; each has an example in the tests.
pub const RULES: [Rule; 40] = [
    Rule {
        id: "second-leader",
        family: "election-safety",
        matches: |m| m.starts_with("second leader in term "),
    },
    Rule {
        id: "leader-without-majority",
        family: "election-quorum",
        matches: |m| m.starts_with("leader in term ") && m.contains(" observed votes of "),
    },
    Rule {
        id: "term-decreased",
        family: "term-monotonicity",
        matches: |m| m.starts_with("term decreased from "),
    },
    Rule {
        id: "vote-changed",
        family: "one-vote-per-term",
        matches: |m| m.starts_with("changed its term-") && m.contains(" vote from "),
    },
    Rule {
        id: "leadership-resumed",
        family: "one-leadership-per-term",
        matches: |m| {
            m.starts_with("leads term ")
                && m.ends_with(" again after its leadership of that term ended")
        },
    },
    Rule {
        id: "pre-candidate-advanced",
        family: "prevote",
        matches: |m| m.starts_with("became a pre-candidate in term "),
    },
    Rule {
        id: "transfer-to-itself",
        family: "transfers",
        matches: |m| m == "started a transfer to itself",
    },
    Rule {
        id: "transfer-without-leading",
        family: "transfers",
        matches: |m| m.starts_with("started a transfer to ") && m.ends_with(" without leading it"),
    },
    Rule {
        id: "transfer-outside-membership",
        family: "transfers",
        matches: |m| {
            m.starts_with("started a transfer to ") && m.contains(", outside its membership ")
        },
    },
    Rule {
        id: "append-while-transferring",
        family: "transfers",
        matches: |m| m.starts_with("appended entry ") && m.contains(" while transferring to "),
    },
    Rule {
        id: "apply-gap",
        family: "apply-order",
        matches: |m| m.starts_with("applied index ") && m.contains(" but its next index was "),
    },
    Rule {
        id: "different-entry-applied",
        family: "state-machine-safety",
        matches: |m| m.starts_with("applied ") && m.ends_with(" was applied before"),
    },
    Rule {
        id: "request-in-closed-session",
        family: "sessions",
        matches: |m| {
            (m.starts_with("executed request ") || m.starts_with("ignored request "))
                && m.contains(" in session ")
                && m.ends_with(", which was not open")
        },
    },
    Rule {
        id: "request-executed-again",
        family: "client-requests",
        matches: |m| m.starts_with("executed request ") && m.contains(" again at index "),
    },
    Rule {
        id: "request-out-of-order",
        family: "client-requests",
        matches: |m| {
            m.starts_with("executed request ") && m.contains(" before the request it follows, ")
        },
    },
    Rule {
        id: "request-ignored-unexecuted",
        family: "client-requests",
        matches: |m| {
            m.starts_with("ignored request ") && m.ends_with(" without having executed it")
        },
    },
    Rule {
        id: "request-answered-expired",
        family: "sessions",
        matches: |m| m.starts_with("answered request ") && m.contains(" as expired in "),
    },
    Rule {
        id: "registration-answered-expired",
        family: "sessions",
        matches: |m| m.starts_with("answered registration ") && m.ends_with(" as expired"),
    },
    Rule {
        id: "registration-disagreement",
        family: "sessions",
        matches: |m| {
            (m.starts_with("opened a session for registration ")
                || m.starts_with("ignored registration "))
                && m.contains(" where the first node to apply it ")
        },
    },
    Rule {
        id: "registration-ignored-without-session",
        family: "sessions",
        matches: |m| {
            m.starts_with("ignored registration ") && m.ends_with(" with no session it opened open")
        },
    },
    Rule {
        id: "session-expired-not-open",
        family: "sessions",
        matches: |m| m.starts_with("expired session ") && m.ends_with(", which was not open"),
    },
    Rule {
        id: "session-expired-out-of-order",
        family: "sessions",
        matches: |m| m.starts_with("expired session ") && m.contains(" but its next index was "),
    },
    Rule {
        id: "sessions-expired-differently",
        family: "sessions",
        matches: |m| m.starts_with("expired sessions ") && m.ends_with(" were expired before"),
    },
    Rule {
        id: "eviction-without-registration",
        family: "sessions",
        matches: |m| m.starts_with("evicted sessions [") && m.ends_with(", which opens no session"),
    },
    Rule {
        id: "eviction-not-least-recent",
        family: "sessions",
        matches: |m| m.starts_with("evicted session ") && m.ends_with(" was less recently used"),
    },
    Rule {
        id: "session-opened-twice",
        family: "sessions",
        matches: |m| m.starts_with("opened session ") && m.ends_with(" was open"),
    },
    Rule {
        id: "snapshot-beyond-applied",
        family: "snapshots",
        matches: |m| {
            m.starts_with("took a snapshot at index ") && m.contains(" after applying through ")
        },
    },
    Rule {
        id: "snapshot-differs-from-applied",
        family: "snapshots",
        matches: |m| {
            m.contains(" a snapshot at index ")
                && m.contains(" of term ")
                && m.ends_with(" was applied")
        },
    },
    Rule {
        id: "linearizable-read-stale",
        family: "reads",
        matches: |m| m.starts_with("linearizable read of ") && m.ends_with(" before it began"),
    },
    Rule {
        id: "read-missed-own-write",
        family: "reads",
        matches: |m| m.starts_with("read of ") && m.contains(" missed its own write at index "),
    },
    Rule {
        id: "read-went-back",
        family: "reads",
        matches: |m| m.starts_with("read of ") && m.contains(" went back from index "),
    },
    Rule {
        id: "read-wrong-value",
        family: "reads",
        matches: |m| m.starts_with("read ") && m.contains(" where the log gives "),
    },
    Rule {
        id: "configuration-before-term-entry",
        family: "configuration-changes",
        matches: |m| {
            m.starts_with("appended configuration entry ")
                && m.ends_with(" before applying an entry of that term")
        },
    },
    Rule {
        id: "configuration-before-previous-applied",
        family: "configuration-changes",
        matches: |m| {
            m.starts_with("appended configuration entry ") && m.contains(" having applied through ")
        },
    },
    Rule {
        id: "configuration-invalid-step",
        family: "configuration-changes",
        matches: |m| {
            m.starts_with("appended configuration ") && m.contains(", which may not follow ")
        },
    },
    Rule {
        id: "logs-diverge",
        family: "log-matching",
        matches: |m| m.starts_with("logs of ") && m.contains(" have the same term at index "),
    },
    Rule {
        id: "applied-not-on-majority",
        family: "committed-durability",
        matches: |m| m.starts_with("applied entry ") && m.contains(" is stored on only "),
    },
    Rule {
        id: "applied-missing-from-leader",
        family: "leader-completeness",
        matches: |m| m.starts_with("applied entry ") && m.contains(" is missing from the log of "),
    },
    Rule {
        id: "state-differs",
        family: "equal-state-machines",
        matches: |m| m.contains(" applied through index ") && m.contains(" but holds the state "),
    },
    Rule {
        id: "halted",
        family: "halts",
        matches: |m| m.starts_with("halted: "),
    },
];

/// One violation, classified: the tick and node its message starts with, if it does, the rule and family it matches
/// (or [`UNCLASSIFIED`] twice), and Java's message unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classified {
    pub tick: Option<i64>,
    pub node: Option<String>,
    pub rule: &'static str,
    pub family: &'static str,
    pub message: String,
}

/// Classifies one violation message by the first rule that matches it.
pub fn classify(message: &str) -> Classified {
    let (tick, node, rest) = split_prefix(message);
    let rule = RULES.iter().find(|rule| (rule.matches)(rest));
    Classified {
        tick,
        node,
        rule: rule.map_or(UNCLASSIFIED, |rule| rule.id),
        family: rule.map_or(UNCLASSIFIED, |rule| rule.family),
        message: message.to_string(),
    }
}

/// `t=N node: message` as the tick, the node, and the message; a message without that prefix as it is.
fn split_prefix(message: &str) -> (Option<i64>, Option<String>, &str) {
    let parsed = message.strip_prefix("t=").and_then(|rest| {
        let (tick, rest) = rest.split_once(' ')?;
        let tick: i64 = tick.parse().ok()?;
        let (node, rest) = rest.split_once(": ")?;
        (!node.is_empty() && !node.contains(' ')).then(|| (tick, node.to_string(), rest))
    });
    match parsed {
        Some((tick, node, rest)) => (Some(tick), Some(node), rest),
        None => (None, None, message),
    }
}

/// What the trace gave each observation source to examine.
pub fn observations(trace: &[TraceEvent<Raft>]) -> BTreeMap<&'static str, u64> {
    let mut kinds: BTreeMap<String, u64> = BTreeMap::new();
    let (mut votes, mut pre_candidates, mut requests, mut configurations, mut notes) =
        (0, 0, 0, 0, 0);
    for event in trace {
        if let TraceEvent::Observed(_, _, note) = event {
            notes += 1;
            match note {
                RaftNote::State(state) => {
                    *kinds.entry("RaftState".into()).or_default() += 1;
                    if state.voted_for.is_some() {
                        votes += 1;
                    }
                    if state.role == Role::PreCandidate {
                        pre_candidates += 1;
                    }
                }
                RaftNote::Applied { request, .. } => {
                    *kinds.entry("EntryApplied".into()).or_default() += 1;
                    if request.is_some() {
                        requests += 1;
                    }
                }
                RaftNote::Appended { membership, .. } => {
                    *kinds.entry("EntryAppended".into()).or_default() += 1;
                    if membership.is_some() {
                        configurations += 1;
                    }
                }
                other => {
                    *kinds
                        .entry(kind_of(&other.to_string()).to_string())
                        .or_default() += 1;
                }
            }
        }
    }
    let mut sources = BTreeMap::new();
    for family in &FAMILIES {
        for &source in family.observed_from {
            let count = match source {
                LEADER_TERMS => invariants::leaders(trace).len() as u64,
                VOTES => votes,
                PRE_CANDIDATES => pre_candidates,
                REQUESTS => requests,
                CONFIGURATIONS => configurations,
                NOTES => notes,
                kind => kinds.get(kind).copied().unwrap_or(0),
            };
            sources.insert(source, count);
        }
    }
    sources
}

/// One family's check in a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub id: &'static str,
    /// `invariant`, or (ADR-0047) `hypothesis`: a hypothesis is reported but does not decide the verdict.
    pub kind: &'static str,
    pub title: &'static str,
    pub observed_from: Vec<&'static str>,
    pub observations: u64,
    pub violations: Vec<Classified>,
}

impl Check {
    pub fn status(&self) -> &'static str {
        if !self.violations.is_empty() {
            "fail"
        } else if self.observations > 0 {
            "pass"
        } else {
            "not_exercised"
        }
    }
}

/// The report of one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantReport {
    pub name: String,
    pub model: String,
    pub scenario: String,
    pub seed: i64,
    pub trace_sha256: String,
    pub checks: Vec<Check>,
    /// ADR-0047: what a model other than Chronos's own Raft adds. `None` keeps a Raft report's bytes unchanged.
    pub extra: Option<ModelExtra>,
}

/// A modeled system's report fields (ADR-0047): where the model was read from, its own limitations, the kind of
/// each check, and measurements that never pass or fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelExtra {
    pub model_source: String,
    pub limitations: Vec<&'static str>,
    pub measurements: Json,
}

pub const INVARIANT: &str = "invariant";
pub const HYPOTHESIS: &str = "hypothesis";

pub const LIMITATIONS: [&str; 4] = [
    "One finite seeded run of a simulation: evidence about this run, not a proof for all runs.",
    "The checks see only what the trace and the servers' final logs and states record.",
    "A not_exercised check had nothing to examine in this run; it is not a pass.",
    "The model is the educational Raft of Chronos, not a production service; nothing here was measured on hardware.",
];

impl InvariantReport {
    /// Builds the report from a run's trace and its violation messages, in the order the checks gave them.
    pub fn of(
        name: &str,
        model: &str,
        scenario: &str,
        seed: i64,
        trace_sha256: &str,
        trace: &[TraceEvent<Raft>],
        violations: &[String],
    ) -> InvariantReport {
        let observed = observations(trace);
        let classified: Vec<Classified> = violations.iter().map(|m| classify(m)).collect();
        let mut checks: Vec<Check> = FAMILIES
            .iter()
            .map(|family| Check {
                id: family.id,
                kind: INVARIANT,
                title: family.title,
                observed_from: family.observed_from.to_vec(),
                observations: family.observed_from.iter().map(|s| observed[s]).sum(),
                violations: classified
                    .iter()
                    .filter(|v| v.family == family.id)
                    .cloned()
                    .collect(),
            })
            .collect();
        let unclassified: Vec<Classified> = classified
            .iter()
            .filter(|v| v.family == UNCLASSIFIED)
            .cloned()
            .collect();
        if !unclassified.is_empty() {
            checks.push(Check {
                id: UNCLASSIFIED,
                kind: INVARIANT,
                title: "A violation whose message no rule of this report knows",
                observed_from: Vec::new(),
                observations: unclassified.len() as u64,
                violations: unclassified,
            });
        }
        InvariantReport {
            name: name.to_string(),
            model: model.to_string(),
            scenario: scenario.to_string(),
            seed,
            trace_sha256: trace_sha256.to_string(),
            checks,
            extra: None,
        }
    }

    /// A report of checks a model made itself (ADR-0047).
    pub fn from_checks(
        name: &str,
        model: &str,
        scenario: &str,
        seed: i64,
        trace_sha256: &str,
        checks: Vec<Check>,
        extra: ModelExtra,
    ) -> InvariantReport {
        InvariantReport {
            name: name.to_string(),
            model: model.to_string(),
            scenario: scenario.to_string(),
            seed,
            trace_sha256: trace_sha256.to_string(),
            checks,
            extra: Some(extra),
        }
    }

    /// Violations of invariants; a hypothesis's violations are findings and are counted apart.
    pub fn violations(&self) -> usize {
        self.checks
            .iter()
            .filter(|c| c.kind == INVARIANT)
            .map(|c| c.violations.len())
            .sum()
    }

    pub fn hypothesis_violations(&self) -> usize {
        self.checks
            .iter()
            .filter(|c| c.kind == HYPOTHESIS)
            .map(|c| c.violations.len())
            .sum()
    }

    /// `pass` when no invariant check found a violation, else `fail`.
    pub fn verdict(&self) -> &'static str {
        if self.violations() == 0 {
            "pass"
        } else {
            "fail"
        }
    }

    fn count(&self, status: &str) -> u64 {
        self.checks.iter().filter(|c| c.status() == status).count() as u64
    }

    /// The summary a manifest records.
    pub fn summary(&self) -> Json {
        let mut summary = vec![
            ("checks".to_string(), Json::int(self.checks.len() as u64)),
            ("passed".to_string(), Json::int(self.count("pass"))),
            ("failed".to_string(), Json::int(self.count("fail"))),
            (
                "not_exercised".to_string(),
                Json::int(self.count("not_exercised")),
            ),
            (
                "violations".to_string(),
                Json::int(self.violations() as u64),
            ),
        ];
        if self.extra.is_some() {
            summary.push((
                "hypothesis_violations".to_string(),
                Json::int(self.hypothesis_violations() as u64),
            ));
        }
        Json::Object(summary)
    }

    pub fn to_json(&self) -> Json {
        let checks = self
            .checks
            .iter()
            .map(|check| {
                let mut fields = vec![("id".to_string(), Json::str(check.id))];
                if self.extra.is_some() {
                    fields.push(("kind".to_string(), Json::str(check.kind)));
                }
                let Json::Object(rest) = Json::object([
                    ("title", Json::str(check.title)),
                    ("status", Json::str(check.status())),
                    ("observations", Json::int(check.observations)),
                    (
                        "observed_from",
                        Json::Array(check.observed_from.iter().map(|s| Json::str(*s)).collect()),
                    ),
                    (
                        "violations",
                        Json::Array(check.violations.iter().map(violation_json).collect()),
                    ),
                ]) else {
                    unreachable!("an object")
                };
                fields.extend(rest);
                Json::Object(fields)
            })
            .collect();
        let mut fields = vec![
            ("schema".to_string(), Json::str(SCHEMA)),
            ("evidence_class".to_string(), Json::str(EVIDENCE_CLASS)),
            ("name".to_string(), Json::str(&self.name)),
            ("model".to_string(), Json::str(&self.model)),
        ];
        if let Some(extra) = &self.extra {
            fields.push(("model_source".to_string(), Json::str(&extra.model_source)));
        }
        fields.extend([
            ("scenario".to_string(), Json::str(&self.scenario)),
            ("seed".to_string(), Json::int(self.seed)),
            ("trace_sha256".to_string(), Json::str(&self.trace_sha256)),
            ("verdict".to_string(), Json::str(self.verdict())),
            ("summary".to_string(), self.summary()),
            ("checks".to_string(), Json::Array(checks)),
        ]);
        let limitations: Vec<&str> = match &self.extra {
            Some(extra) => extra.limitations.clone(),
            None => LIMITATIONS.to_vec(),
        };
        if let Some(extra) = &self.extra {
            fields.push(("measurements".to_string(), extra.measurements.clone()));
        }
        fields.push((
            "limitations".to_string(),
            Json::Array(limitations.iter().map(|s| Json::str(*s)).collect()),
        ));
        Json::Object(fields)
    }
}

fn violation_json(violation: &Classified) -> Json {
    Json::object([
        ("tick", violation.tick.map_or(Json::Null, Json::int)),
        (
            "node",
            violation.node.as_ref().map_or(Json::Null, Json::str),
        ),
        ("rule", Json::str(violation.rule)),
        ("message", Json::str(&violation.message)),
    ])
}
