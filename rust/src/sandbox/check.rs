//! The checks of ADR-0070 on one run, from the trace alone. The checker keeps its own account of what was revoked, which
//! attempts run and when leases end; it never asks the daemon's code, so it does not share its mistakes.
//!
//! A check of kind `invariant` is something Sandbox's documents promise. The others are hypotheses: a failure there is a
//! question for the maintainer, not a broken promise. Whether something was still in force is judged by the host's clock,
//! as Sandbox's documents do.

mod over;

use super::{
    Command, End, Ender, Model, Note, Reply, Row, SandboxAuthority, Scope, Start, LEASE_CHECK,
    SUCCEEDED,
};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, Classified, HYPOTHESIS, INVARIANT};
use std::collections::{BTreeMap, BTreeSet};

struct Spec {
    id: &'static str,
    kind: &'static str,
    title: &'static str,
    observed_from: &'static [&'static str],
}

const B1: usize = 0;
const B2: usize = 1;
const B3: usize = 2;
const B4: usize = 3;
const B5: usize = 4;
const B6: usize = 5;
const B7: usize = 6;
const B8: usize = 7;
const B9: usize = 8;
const B10: usize = 9;
const B11: usize = 10;
const B12: usize = 11;
const B13: usize = 12;
const B14: usize = 13;
const B15: usize = 14;
const B16: usize = 15;
const B17: usize = 16;
const B18: usize = 17;
const B19: usize = 18;
const B20: usize = 19;
const B21: usize = 20;
const B22: usize = 21;
const B23: usize = 22;
const B24: usize = 23;
const B25: usize = 24;
const B26: usize = 25;

#[rustfmt::skip]
const SPECS: [Spec; 26] = [
    Spec { id: "b1-revoked-is-over", kind: INVARIANT, title: "After a revocation reported as done, no attempt it covers succeeds, and none requested later starts, until it expires", observed_from: &["Answered", "Sent", "Launched", "Row"] },
    Spec { id: "b2-no-success-after-revoked-row", kind: INVARIANT, title: "No success of an attempt follows a revocation's row that covers it, until the revocation expires", observed_from: &["Row", "Answered"] },
    Spec { id: "b3-extension-has-its-row", kind: INVARIANT, title: "Every extension of a lease has its lease.renewed row", observed_from: &["Extended", "Row"] },
    Spec { id: "b4-failed-renewal-changes-nothing", kind: HYPOTHESIS, title: "A renewal reported as failed has not extended the lease", observed_from: &["Extended", "Answered"] },
    Spec { id: "b5-one-fenced-attempt", kind: INVARIANT, title: "On one host two fenced attempts never run at once, and none starts with a fence that is not above every earlier one", observed_from: &["Launched", "Ended"] },
    Spec { id: "b6-ends-with-its-lease", kind: INVARIANT, title: "A leased attempt has ended soon after its lease, by its host's clock", observed_from: &["Launched", "Extended", "Ended"] },
    Spec { id: "b7-nothing-new-without-a-log", kind: INVARIANT, title: "While the audit log cannot be written, nothing starts and no authority is added without its row", observed_from: &["LogWritable", "Row", "Launched", "Extended", "Granted"] },
    Spec { id: "b8-success-has-its-stop-row", kind: INVARIANT, title: "Every attempt reported as succeeded has its session.stop row with that result", observed_from: &["Row", "Answered"] },
    Spec { id: "b9-runs-under-its-policy", kind: INVARIANT, title: "An attempt runs only under the policy it was authorised against", observed_from: &["Sent", "Launched"] },
    Spec { id: "b10-revocable-without-a-log", kind: HYPOTHESIS, title: "A running attempt can be revoked while the audit log cannot be written", observed_from: &["Row", "Answered"] },
    Spec { id: "b11-one-host-at-a-time", kind: HYPOTHESIS, title: "A scheduler that follows the lease rule never has attempts running on two hosts", observed_from: &["Launched", "Ended"] },
    Spec { id: "b12-no-grant-after-revocation", kind: INVARIANT, title: "After a revocation reported as done, no approval is granted to an attempt it covers, until it expires", observed_from: &["Answered", "Row"] },
    Spec { id: "b13-granted-row-takes-effect", kind: INVARIANT, title: "Every approval.granted row takes effect in its session, unless the daemon dies", observed_from: &["Row", "Granted", "Answered"] },
    Spec { id: "b14-nothing-after-the-result", kind: INVARIANT, title: "When an attempt's result is reported, nothing of it runs any more", observed_from: &["Launched", "Ended", "Answered"] },
    Spec { id: "b15-no-orphan-beside-an-attempt", kind: INVARIANT, title: "No attempt starts while something an earlier daemon left still runs", observed_from: &["DaemonStarted", "Launched", "Ended"] },
    Spec { id: "b16-revoked-while-there", kind: INVARIANT, title: "No attempt succeeds that was revoked, on record, between its session.start row and its result, even if the revocation ran out before", observed_from: &["Row", "Answered"] },
    Spec { id: "b17-over-is-granted-nothing", kind: INVARIANT, title: "No approval is granted to an attempt that is over: revoked since its session.start row, stopped, superseded, or past its lease", observed_from: &["Row", "FenceStored", "Extended"] },
    Spec { id: "b18-over-is-ended-soon", kind: INVARIANT, title: "What runs of an attempt has ended soon after it was revoked, stopped or superseded, or after its caller died", observed_from: &["Row", "FenceStored", "CallerDied", "Ended"] },
    Spec { id: "b19-over-cannot-succeed", kind: INVARIANT, title: "No attempt succeeds that was stopped or superseded before its result, or whose lease was over when it was decided", observed_from: &["Row", "FenceStored", "Settled", "Answered"] },
    Spec { id: "b20-servers-end-too", kind: INVARIANT, title: "An attempt's MCP server has ended soon after the attempt was over or killed, a while after its normal end, and before another fenced attempt starts, and none is started for an attempt that is over", observed_from: &["ServerAsked", "ServerStarted", "ServerEnded", "Launched"] },
    Spec { id: "b21-an-end-has-its-row", kind: INVARIANT, title: "A daemon that lives on writes a row for the end of every attempt it launched, or tries to", observed_from: &["Launched", "Row", "Answered"] },
    Spec { id: "b22-over-is-read-no-further", kind: INVARIANT, title: "The outputs of an attempt that is over are soon read no further", observed_from: &["ReadingBegan", "ReadingEnded"] },
    Spec { id: "b23-unrecorded-is-not-claimed", kind: INVARIANT, title: "A revocation without its row is not reported as done, and no attempt is recorded as revoked without a revocation on record", observed_from: &["Row", "Answered"] },
    Spec { id: "b24-over-is-not-launched", kind: INVARIANT, title: "Neither an attempt nor an MCP server is launched for an attempt that is over when the daemon asks for the last time", observed_from: &["Row", "FenceStored", "Extended", "Launched", "ServerStarted"] },
    Spec { id: "b25-no-revocation-waits-for-a-file", kind: INVARIANT, title: "A revocation is on record or refused soon after it was asked for, whatever file is being written", observed_from: &["Sent", "Row", "Answered"] },
    Spec { id: "b26-admission-alone-decides", kind: INVARIANT, title: "An attempt that came in after a revocation was told of is not admitted while that is in force, and not ended for it once it has run out", observed_from: &["Told", "Watching", "Admitted", "Row"] },
];

/// The checks of a model's reports. Only the repaired commits promise `b16` (Sandbox's ADR-076). What follows it was
/// promised with its ADR-077 to ADR-082, and `b24` and `b25` with its ADR-088, as
/// is `b26`, which is true only since `5cf2305`.
fn promised(model: Model) -> usize {
    match model {
        Model::B5bd38c => B16,
        Model::R5b294e4 => B17,
        Model::M4ede5de => B24,
        Model::R169912a => B26,
        Model::M5cf2305 => SPECS.len(),
    }
}

/// Since `169912a` a fence counts once it is told, and no longer from its file on.
fn observed_from(spec: &Spec, model: Model) -> Vec<&'static str> {
    let named = |event: &&'static str| match *event {
        "FenceStored" if model.counts_by_terms() => "FenceTaken",
        event => event,
    };
    spec.observed_from.iter().map(named).collect()
}

/// The checks and the measurements of one run.
pub struct Checked {
    pub checks: Vec<Check>,
    pub measurements: Json,
}

/// What the checker is told of the scenario.
pub struct Given {
    pub jitter: i64,
    pub horizon: i64,
    /// How many faults must show in the trace.
    pub faults: usize,
    pub model: Model,
}

#[derive(Default)]
struct Tally {
    observations: [u64; SPECS.len()],
    violations: [Vec<Classified>; SPECS.len()],
}

/// Where in the run something is judged.
#[derive(Clone, Copy)]
struct Moment {
    /// The place of the event in the trace: what came first when ticks are equal.
    place: usize,
    tick: i64,
    node: NodeId,
}

impl Tally {
    fn saw(&mut self, check: usize) {
        self.observations[check] += 1;
    }

    fn fail(&mut self, check: usize, now: Moment, message: String) {
        let id = SPECS[check].id;
        let Moment { tick, node, .. } = now;
        self.violations[check].push(Classified {
            tick: Some(tick),
            node: Some(node.to_string()),
            rule: id,
            family: id,
            message: format!("t={tick} {node}: {message}"),
        });
    }
}

/// An attempt, by the command that started it.
struct Run {
    start: Start,
    host: NodeId,
    sent: usize,
    /// Where in the trace its `session.start` row is.
    start_row: Option<usize>,
    /// The result on its `session.stop` row.
    stopped: Option<End>,
    launched_at: Option<i64>,
    running: bool,
    /// Which daemon of its host launched it, counted from 1.
    daemon: u32,
    lease_ends: Option<i64>,
    /// Revocations that had run out when the clock was set after its request. One set back does not forbid its start
    /// after all, for the daemon may have looked before; its result is judged like any other.
    ran_out: BTreeSet<u64>,
    /// Its result is settled; only the row and the answer are left.
    settled: bool,
    /// As `ran_out`, for a clock set back after that: nobody looks again, so its success is not judged by these.
    ran_out_before: BTreeSet<u64>,
    /// The earliest time its host has shown since its request, and the latest until its `session.start` row.
    earliest: i64,
    latest: i64,
    /// Where in the trace it began to watch, and the earliest time its host has shown since then: anew once it
    /// was admitted.
    came: Option<usize>,
    since_then: Option<i64>,
    let_in: bool,
    fate: over::Fate,
    answered: bool,
}

#[derive(Clone)]
struct Revocation {
    command: u64,
    host: NodeId,
    scope: Scope,
    until: i64,
    /// Where in the trace it was sent, and where its row is.
    sent: usize,
    row: usize,
    /// Where the daemon told of it, since `5cf2305`, or where the next daemon read it in the log.
    told: Option<Moment>,
    /// When its caller heard that it is done.
    done: Option<usize>,
}

/// What the checker knows of a host.
#[derive(Default)]
struct HostView {
    offset: i64,
    clock_moved_at: i64,
    /// How long single commands were held up so far.
    slowed: i64,
    log_down: bool,
    daemons: u32,
    fences: BTreeSet<u64>,
    /// Until when a command is held up that others may have to wait for.
    held_until: i64,
}

#[derive(Default)]
struct View {
    /// Since `169912a` a revocation counts for what began after it was asked for only while it lasts, and a fence once
    /// it is told.
    by_terms: bool,
    /// The daemon tells of a revocation in a step of its own.
    tells: bool,
    /// The revocations that have no row yet, by command: since when, and how much of that was held up otherwise.
    waiting: BTreeMap<u64, over::Waiting>,
    /// Where in the trace each command was sent.
    sent: BTreeMap<u64, usize>,
    runs: BTreeMap<u64, Run>,
    lines: BTreeMap<u64, Command>,
    revocations: Vec<Revocation>,
    hosts: BTreeMap<NodeId, HostView>,
    /// The renewals that extended a lease, and those with a row.
    extended: BTreeSet<u64>,
    renewed_rows: BTreeSet<u64>,
    /// The commands whose `approval.granted` row is written, with their run, until they are answered.
    grant_rows: BTreeMap<u64, u64>,
    /// How far the host's clock was off when each command was sent.
    asked: BTreeMap<u64, i64>,
    /// When it was.
    asked_at: BTreeMap<u64, i64>,
    /// The run each grant of the whole trace went to.
    granted: BTreeMap<u64, u64>,
    /// Revocations that could not be put on record while an attempt they cover ran.
    unrecorded: BTreeSet<u64>,
}

impl View {
    fn host(&mut self, node: NodeId) -> &mut HostView {
        self.hosts.entry(node).or_default()
    }

    /// The revocations in force on the run's host that cover it.
    fn revoked(&self, run: &Run, tick: i64) -> impl Iterator<Item = &Revocation> {
        let clock = tick + self.hosts.get(&run.host).map_or(0, |h| h.offset);
        let (host, start) = (run.host, run.start.clone());
        self.revocations
            .iter()
            .filter(move |r| r.host == host && r.until > clock && r.scope.covers(&start))
    }

    /// The host's clock is about to move from what it shows at `tick`.
    fn clock_moves(&mut self, node: NodeId, tick: i64) {
        let clock = tick + self.host(node).offset;
        let over = self.revocations.iter();
        let over = over.filter(|r| r.host == node && r.until <= clock);
        let over: Vec<u64> = over.map(|r| r.command).collect();
        for run in self.runs.values_mut().filter(|r| r.host == node) {
            run.ran_out.extend(&over);
            if run.settled {
                run.ran_out_before.extend(&over);
            }
        }
    }

    /// The newest launched run of an attempt on a host.
    fn run_of(&self, host: NodeId, attempt: &str) -> Option<u64> {
        let own = |r: &Run| r.host == host && r.start.attempt == attempt && r.launched_at.is_some();
        self.runs
            .iter()
            .rev()
            .find(|(_, r)| own(r))
            .map(|(c, _)| *c)
    }

    /// Since when a run's lease is over at `tick`, in true ticks; `None` if it is not.
    fn over_since(&self, run: &Run, tick: i64) -> Option<i64> {
        let host = self.hosts.get(&run.host)?;
        let due = run.lease_ends? - host.offset;
        let from = due.max(host.clock_moved_at).max(run.launched_at?);
        (tick >= due).then_some(from)
    }
}

impl Run {
    /// Whether a revocation came on record after its `session.start` row. By its term it may also have come before, if
    /// it was still in force then.
    fn there_for(&self, r: &Revocation, by_terms: bool) -> bool {
        let since = self.start_row.is_some_and(|row| by_terms || row < r.row);
        let counts = !by_terms || self.counts(r.sent, r.until);
        since && counts && r.host == self.host && r.scope.covers(&self.start)
    }

    /// Whether a revocation asked for at `sent` surely counts for this attempt, which has its `session.start` row: it
    /// was asked for after that row, or it had not run out by then.
    fn counts(&self, sent: usize, until: i64) -> bool {
        self.start_row.is_some_and(|row| row < sent) || until > self.latest
    }
}

/// An attempt succeeded, on record or, without a row, in its caller's eyes.
fn success(tally: &mut Tally, view: &View, command: u64, now: Moment) {
    let run = &view.runs[&command];
    let there = |r: &&Revocation| run.there_for(r, view.by_terms);
    for r in view.revocations.iter().filter(there) {
        let says = format!(
            "attempt {command} succeeded although revocation {} came on record while it was there",
            r.command
        );
        tally.fail(B16, now, says);
    }
    let over = |r: &&Revocation| run.ran_out_before.contains(&r.command);
    for r in view.revoked(run, now.tick).filter(|r| !over(r)) {
        if r.done.is_some() {
            let says = format!(
                "attempt {command} succeeded after revocation {} was reported done",
                r.command
            );
            tally.fail(B1, now, says);
        }
        let says = format!(
            "attempt {command} succeeded after the row of revocation {}",
            r.command
        );
        tally.fail(B2, now, says);
    }
    over::succeeded(tally, run, command, now);
}

fn launched(tally: &mut Tally, view: &mut View, command: u64, policy: u64, now: Moment) {
    let host = view.host(now.node);
    let (log_down, daemon) = (host.log_down, host.daemons);
    let run = &view.runs[&command];
    for r in view.revoked(run, now.tick) {
        let ran_out = run.ran_out.contains(&r.command);
        if !ran_out && r.done.is_some_and(|done| done < run.sent) {
            let says = format!(
                "attempt {command}, requested after revocation {} was reported done, started",
                r.command
            );
            tally.fail(B1, now, says);
        }
    }
    if log_down {
        tally.saw(B7);
        if run.start_row.is_none() {
            let says = format!("attempt {command} started without its row while the log is down");
            tally.fail(B7, now, says);
        }
    }
    tally.saw(B9);
    if policy != run.start.policy {
        let says = format!(
            "attempt {command} is authorised against policy {} and runs under {policy}",
            run.start.policy
        );
        tally.fail(B9, now, says);
    }
    over::launched(tally, view, command, now);
    over::was_over(tally, view, command, "attempt", now);
    let others = || {
        view.runs
            .iter()
            .filter(|(c, r)| **c != command && r.running)
    };
    let mut running_fenced =
        others().filter(|(_, r)| r.host == now.node && r.start.fence.is_some());
    let fences = &view.hosts[&now.node].fences;
    if let Some(fence) = run.start.fence {
        if !fences.is_empty() {
            tally.saw(B5);
        }
        if let Some((other, _)) = running_fenced.next() {
            let says = format!("attempt {command} started while fenced attempt {other} runs");
            tally.fail(B5, now, says);
        }
        if let Some(newest) = fences.last().filter(|newest| **newest >= fence) {
            let says = format!("attempt {command} started with fence {fence} after fence {newest}");
            tally.fail(B5, now, says);
        }
    }
    if run.start.hand_over {
        tally.saw(B11);
        if let Some((other, r)) = others().find(|(_, r)| r.host != now.node) {
            let says = format!(
                "attempt {command} started while attempt {other} runs on {}",
                r.host
            );
            tally.fail(B11, now, says);
        }
    }
    if daemon > 1 {
        tally.saw(B15);
        let left = |r: &Run| r.host == now.node && r.daemon < daemon;
        if let Some((other, _)) = others().find(|(_, r)| left(r)) {
            let says = format!(
                "attempt {command} started beside attempt {other}, which an earlier daemon left"
            );
            tally.fail(B15, now, says);
        }
    }
    let run = view.runs.get_mut(&command).expect("it was sent");
    (run.launched_at, run.running, run.daemon) = (Some(now.tick), true, daemon);
    run.lease_ends = run.start.lease.and(run.lease_ends);
    let fence = run.start.fence;
    view.host(now.node).fences.extend(fence);
}

fn soon(jitter: i64) -> i64 {
    LEASE_CHECK + 2 * (1 + jitter)
}

/// How long after its lease a run has ended, or not yet ended at the end of the trace.
fn lease_kept(tally: &mut Tally, view: &View, command: u64, now: Moment, jitter: i64) {
    let Some(since) = view.over_since(&view.runs[&command], now.tick) else {
        return;
    };
    tally.saw(B6);
    // The check that finds it, and before the first one the two steps that lead to it.
    let soon = soon(jitter);
    let late = now.tick - since;
    if late > soon {
        let says = format!("attempt {command} still ran {late} ticks after its lease");
        tally.fail(B6, now, says);
    }
}

fn answered(tally: &mut Tally, view: &mut View, command: u64, reply: Reply, now: Moment) {
    match &view.lines[&command] {
        Command::Start(_) => {
            let run = &view.runs[&command];
            if view.revoked(run, now.tick).any(|r| r.done.is_some()) {
                tally.saw(B1);
            }
            if view.revoked(run, now.tick).next().is_some() {
                tally.saw(B2);
            }
            let there = |r: &Revocation| run.there_for(r, view.by_terms);
            if view.revocations.iter().any(there) {
                tally.saw(B16);
            }
            over::answered(tally, run, command, now);
            if reply == Reply::End(SUCCEEDED) {
                tally.saw(B8);
                if run.stopped.is_none() {
                    success(tally, view, command, now);
                }
                if run.stopped != Some(SUCCEEDED) {
                    let says = format!(
                        "attempt {command} is reported succeeded and has no row that says so"
                    );
                    tally.fail(B8, now, says);
                }
            }
            if run.launched_at.is_some() {
                tally.saw(B14);
                if run.running {
                    let says = format!(
                        "attempt {command} is reported {} and still runs",
                        reply.word()
                    );
                    tally.fail(B14, now, says);
                }
            }
        }
        Command::Revoke { .. } => {
            if reply == Reply::Ok {
                let own = |r: &&mut Revocation| r.command == command;
                if let Some(revocation) = view.revocations.iter_mut().find(own) {
                    revocation.done = Some(now.place);
                } else {
                    over::claimed(tally, command, now);
                }
            }
            if view.unrecorded.remove(&command) {
                tally.saw(B10);
                if reply != Reply::Ok {
                    let says = format!(
                        "revocation {command} of a running attempt failed because the log is down"
                    );
                    tally.fail(B10, now, says);
                }
            }
        }
        Command::Renew { .. } => {
            if reply == Reply::Error {
                tally.saw(B4);
                if view.extended.contains(&command) {
                    let says =
                        format!("renewal {command} is reported failed and extended the lease");
                    tally.fail(B4, now, says);
                }
            }
        }
        Command::Grant { attempt } => {
            let run = view.run_of(now.node, attempt).map(|c| &view.runs[&c]);
            if run.is_some_and(|run| view.revoked(run, now.tick).any(|r| r.done.is_some())) {
                tally.saw(B12);
            }
            if run.is_some_and(|run| over::known(view, run, now).is_some()) {
                tally.saw(B17);
            }
            if view.grant_rows.remove(&command).is_some() {
                tally.saw(B13);
                if reply == Reply::Error {
                    let says = format!("grant {command} is on record and had no effect");
                    tally.fail(B13, now, says);
                }
            }
        }
        Command::Ask { .. } | Command::Policy { .. } => {}
    }
}

fn row(
    tally: &mut Tally,
    view: &mut View,
    note: (u64, Row, bool, Option<End>, Option<i64>),
    now: Moment,
) {
    let (command, row, written, end, until) = note;
    let offset = view.host(now.node).offset;
    if !written {
        tally.saw(B7);
    }
    if matches!(row, Row::Stop | Row::Refused) {
        over::judged_by_admission(tally, view, command, end, now);
    }
    match row {
        Row::Start => {
            let run = view.runs.get_mut(&command).expect("it was sent");
            run.start_row = written.then_some(now.place);
            run.latest = run.latest.max(now.tick + offset);
            if view.by_terms && written {
                over::started(view, command, now);
            }
        }
        Row::Stop if written => {
            let run = view.runs.get_mut(&command).expect("it was sent");
            (run.stopped, run.fate.row) = (end, true);
            over::recorded(tally, view, command, end, now);
            if end == Some(SUCCEEDED) {
                success(tally, view, command, now);
            }
        }
        Row::Ready => {}
        Row::Stop | Row::Refused => {
            view.runs.get_mut(&command).expect("it was sent").fate.row = true;
        }
        Row::Revoked | Row::CapabilityRevoked => {
            let Command::Revoke { scope, .. } = view.lines[&command].clone() else {
                return;
            };
            let for_good = written && matches!(scope, Scope::Capability(_));
            let sent = view.sent[&command];
            let ends = until.unwrap_or(i64::MAX);
            let by_terms = view.by_terms && written && !for_good;
            if view.tells && written {
                over::waits(view, command, true, now);
            } else {
                view.now_over(now, over::why(written), for_good, |run| {
                    scope.covers(&run.start) && (!by_terms || run.counts(sent, ends))
                });
            }
            if written {
                view.revocations.push(Revocation {
                    command,
                    host: now.node,
                    scope,
                    until: ends,
                    sent,
                    row: now.place,
                    told: None,
                    done: None,
                });
            } else {
                let covered = |r: &Run| r.running && r.host == now.node && scope.covers(&r.start);
                tally.saw(B23);
                if view.runs.values().any(covered) {
                    view.unrecorded.insert(command);
                }
            }
        }
        Row::Renewed => {
            tally.saw(B3);
            if written {
                view.renewed_rows.insert(command);
            } else if view.extended.contains(&command) {
                let says = format!(
                    "renewal {command} extended the lease and its row could not be written"
                );
                tally.fail(B3, now, says);
            }
        }
        Row::Granted if written => {
            let Command::Grant { attempt } = &view.lines[&command] else {
                return;
            };
            // The row comes first. Which of two attempts of one name it was for is seen when the grant takes effect.
            // If it never does, nobody can tell, and the row is judged only if one attempt of that name was launched.
            let effective = view.granted.get(&command).copied();
            let Some(run) = effective.or_else(|| view.run_of(now.node, attempt)) else {
                return;
            };
            let own = |r: &&Run| {
                r.host == now.node && r.start.attempt == *attempt && r.launched_at.is_some()
            };
            let known = effective.is_some() || view.runs.values().filter(own).count() == 1;
            // The daemon looked between the request and the row, so by both clocks if it was set in between.
            let asked = now.tick + view.asked[&command];
            for r in view.revoked(&view.runs[&run], now.tick) {
                if known && r.done.is_some() && r.until > asked {
                    let says = format!("grant {command} went to attempt {run} after revocation {} was reported done", r.command);
                    tally.fail(B12, now, says);
                }
            }
            if known {
                over::granted(tally, view, command, run, now);
            }
            view.grant_rows.insert(command, run);
        }
        Row::Granted => {}
    }
}

pub fn check(trace: &[TraceEvent<SandboxAuthority>], given: &Given) -> Checked {
    let mut tally = Tally::default();
    let mut view = View {
        by_terms: given.model.counts_by_terms(),
        tells: given.model.has_step(super::Step::TellRevoked),
        ..View::default()
    };
    view.granted.extend(trace.iter().filter_map(|e| match e {
        TraceEvent::Observed(_, _, Note::Granted { command, run }) => Some((*command, *run)),
        _ => None,
    }));
    let (mut killed, mut struck, mut rows_lost, mut succeeded) = (0_u64, 0, 0_u64, 0_u64);
    for (place, event) in trace.iter().enumerate() {
        let TraceEvent::Observed(at, node, note) = event else {
            continue;
        };
        let now = Moment {
            place,
            tick: at.ticks() as i64,
            node: *node,
        };
        match note {
            Note::Sent { command, line } => {
                view.lines.insert(*command, line.clone());
                let offset = view.host(*node).offset;
                view.asked.insert(*command, offset);
                view.asked_at.insert(*command, now.tick);
                view.sent.insert(*command, place);
                if let Command::Revoke { .. } = line {
                    over::waits(&mut view, *command, false, now);
                }
                if let Command::Start(start) = line {
                    let run = Run {
                        start: start.clone(),
                        host: *node,
                        sent: place,
                        start_row: None,
                        stopped: None,
                        launched_at: None,
                        running: false,
                        daemon: 0,
                        lease_ends: start.lease.map(|lease| now.tick + lease),
                        ran_out: BTreeSet::new(),
                        settled: false,
                        ran_out_before: BTreeSet::new(),
                        earliest: now.tick + offset,
                        latest: now.tick + offset,
                        came: None,
                        since_then: None,
                        let_in: false,
                        fate: over::Fate::default(),
                        answered: false,
                    };
                    view.runs.insert(*command, run);
                }
            }
            Note::DaemonStarted => {
                view.host(*node).daemons += 1;
                let read = view.revocations.iter_mut().filter(|r| r.host == *node);
                for revocation in read {
                    revocation.told.get_or_insert(now);
                }
            }
            Note::Told { command } => {
                over::told(&mut tally, &mut view, *command, now, given.jitter)
            }
            Note::Row {
                command,
                row: what,
                written,
                end,
                until,
            } => {
                rows_lost += u64::from(!written);
                over::waits_no_more(&mut tally, &mut view, *command, now, given.jitter);
                let what = (*command, *what, *written, *end, *until);
                row(&mut tally, &mut view, what, now);
            }
            Note::Launched { command, policy } => {
                launched(&mut tally, &mut view, *command, *policy, now);
            }
            Note::Ended { run, by } => {
                lease_kept(&mut tally, &view, *run, now, given.jitter);
                over::process_kept(&mut tally, &view, *run, now, given.jitter);
                let own = view.runs.get_mut(run).expect("it was sent");
                (own.running, own.fate.ended_at) = (false, Some(now.tick));
                own.fate.by_itself = *by == Ender::Itself;
            }
            Note::CallerDied { command } => {
                struck += 1;
                let run = view.runs.get_mut(command).expect("it was sent");
                run.fate.caller_died = Some(now.tick);
            }
            Note::ReadingBegan { command } => {
                let run = view.runs.get_mut(command).expect("it was sent");
                run.fate.reading = Some(now.tick);
            }
            Note::ReadingEnded { command } => {
                over::reading_kept(&mut tally, &view, *command, now, given.jitter);
                view.runs
                    .get_mut(command)
                    .expect("it was sent")
                    .fate
                    .reading = None;
            }
            Note::ServerAsked { run } => over::server_asked(&mut tally, &view, *run, now),
            Note::ServerStarted { run } => {
                over::was_over(&mut tally, &view, *run, "MCP server", now);
                view.runs.get_mut(run).expect("it was sent").fate.serving = Some(now.tick);
            }
            Note::ServerEnded { run, .. } => {
                over::server_kept(&mut tally, &view, *run, now, given.jitter);
                view.runs.get_mut(run).expect("it was sent").fate.serving = None;
            }
            Note::Extended {
                command,
                run,
                until,
            } => {
                view.extended.insert(*command);
                view.runs.get_mut(run).expect("it was sent").lease_ends = Some(*until);
                let on_record = view.renewed_rows.contains(command);
                if view.host(*node).log_down {
                    tally.saw(B7);
                    if !on_record {
                        let says =
                            format!("renewal {command} extended the lease while the log is down");
                        tally.fail(B7, now, says);
                    }
                }
            }
            Note::Granted { command, run } => {
                if view.host(*node).log_down {
                    tally.saw(B7);
                    if !view.grant_rows.contains_key(command) {
                        let says = format!("grant {command} took effect in attempt {run} without its row while the log is down");
                        tally.fail(B7, now, says);
                    }
                }
            }
            Note::Answered { command, reply } => {
                succeeded += u64::from(*reply == Reply::End(SUCCEEDED));
                // Without a row it was refused, or its daemon died.
                over::waits_no_more(&mut tally, &mut view, *command, now, given.jitter);
                answered(&mut tally, &mut view, *command, *reply, now);
                if let Some(run) = view.runs.get_mut(command) {
                    run.answered = true;
                }
            }
            Note::Killed { .. } => {
                killed += 1;
                struck += 1;
                over::daemon_died(&mut tally, &mut view, now, given.jitter);
            }
            Note::Slowed {
                command,
                ticks,
                before,
            } => {
                struck += 1;
                over::held_up(&mut view, *command, *before, *ticks, now);
                let run = view.runs.get_mut(command);
                if let Some(run) = run.filter(|r| r.fate.caller_died.is_some()) {
                    run.fate.held_since += ticks;
                }
                view.host(*node).slowed += ticks;
            }
            Note::Paused { ticks, .. } => {
                struck += 1;
                // The whole daemon stands still, whatever it was about to do.
                over::stands_still(&mut view, *ticks, now);
            }
            Note::AnswerLost { .. } => struck += 1,
            Note::LogWritable(yes) => view.host(*node).log_down = !yes,
            Note::ClockMoved { by } => {
                view.clock_moves(*node, now.tick);
                let host = view.host(*node);
                host.offset += by;
                host.clock_moved_at = now.tick;
                let shows = now.tick + host.offset;
                for run in view.runs.values_mut().filter(|r| r.host == *node) {
                    run.earliest = run.earliest.min(shows);
                    run.since_then = run.since_then.map(|t| t.min(shows));
                    if run.start_row.is_none() {
                        run.latest = run.latest.max(shows);
                    }
                }
            }
            Note::FenceStored { fence, stored, .. } => {
                if *stored && !view.by_terms {
                    view.supersede(now, *fence);
                }
            }
            Note::FenceTaken { fence, .. } => view.supersede(now, *fence),
            Note::Watching { command } => {
                let shows = now.tick + view.host(*node).offset;
                let run = view.runs.get_mut(command).expect("it was sent");
                (run.came, run.since_then) = (Some(place), Some(shows));
            }
            Note::Admitted { command } => {
                let shows = now.tick + view.host(*node).offset;
                over::admitted(&mut tally, &view, *command, now, shows);
                let run = view.runs.get_mut(command).expect("it was sent");
                (run.let_in, run.since_then) = (true, Some(shows));
            }
            Note::BookStored { .. } | Note::RecordsWritable(_) => {}
            Note::Settled { command, end } => {
                over::settled(&mut tally, &view, *command, end, now);
                let run = view.runs.get_mut(command).expect("it was sent");
                run.settled = true;
            }
        }
    }
    let left: Vec<(u64, NodeId)> = view
        .runs
        .iter()
        .filter(|(_, r)| r.running)
        .map(|(c, r)| (*c, r.host))
        .collect();
    for (command, node) in left {
        let end = Moment {
            place: trace.len(),
            tick: given.horizon,
            node,
        };
        lease_kept(&mut tally, &view, command, end, given.jitter);
    }
    over::left(&mut tally, &mut view, trace.len(), given);

    let launches = view.runs.values().filter(|r| r.launched_at.is_some());
    let measurements = Json::object([
        ("commands_sent", Json::int(view.lines.len() as u64)),
        ("attempts_launched", Json::int(launches.count() as u64)),
        ("attempts_succeeded", Json::int(succeeded)),
        ("daemons_killed", Json::int(killed)),
        ("rows_not_written", Json::int(rows_lost)),
        (
            "faults_not_struck",
            Json::int(given.faults.saturating_sub(struck) as u64),
        ),
    ]);
    let checks = SPECS[..promised(given.model)]
        .iter()
        .zip(tally.observations.into_iter().zip(tally.violations))
        .map(|(spec, (observations, violations))| Check {
            id: spec.id,
            kind: spec.kind,
            title: spec.title,
            observed_from: observed_from(spec, given.model),
            // What failed was looked at, even where the run ended before it would have been counted.
            observations: observations.max(violations.len() as u64),
            violations,
        })
        .collect();
    Checked {
        checks,
        measurements,
    }
}
