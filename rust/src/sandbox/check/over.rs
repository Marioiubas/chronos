//! What Sandbox promises since `4ede5de` for an attempt that is over (its ADR-077 to ADR-082): `b17` to `b23`; and what
//! it promises since `169912a` (its ADR-088): `b24` and `b25`, and since `5cf2305` `b26`. As in the rest of the checker,
//! everything comes from the trace.

use super::{
    soon, Given, Moment, Revocation, Run, Tally, View, B17, B18, B19, B20, B21, B22, B23, B24, B25,
    B26,
};
use crate::sandbox::{End, Scope, Start, Step, AFTER_END, REFUSED_REVOKED, REVOKED, SUCCEEDED};

/// Why an attempt is over, apart from its lease and its caller.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Why {
    Revoked,
    /// By a revocation that could not be recorded.
    Stopped,
    Superseded,
}

impl Why {
    fn word(self) -> &'static str {
        match self {
            Why::Revoked => "revoked",
            Why::Stopped => "stopped",
            Why::Superseded => "superseded",
        }
    }
}

pub(super) fn why(written: bool) -> Why {
    match written {
        true => Why::Revoked,
        false => Why::Stopped,
    }
}

/// What the checker keeps of an attempt for these checks.
#[derive(Default)]
pub(super) struct Fate {
    /// The first event since its `session.start` row that took its authority, and when.
    over: Option<(Why, i64)>,
    /// It was stopped or superseded before a row said how it ended.
    not_to_succeed: Option<Why>,
    pub(super) caller_died: Option<i64>,
    /// How long the start itself, and no other command, was held up since then.
    pub(super) held_since: i64,
    pub(super) ended_at: Option<i64>,
    pub(super) by_itself: bool,
    /// Since when its outputs are read, and its MCP server runs.
    pub(super) reading: Option<i64>,
    pub(super) serving: Option<i64>,
    /// The daemon wrote a row for its end, or tried to.
    pub(super) row: bool,
    /// Its daemon died. Nothing here is promised for what that daemon left.
    orphan: bool,
}

impl View {
    /// Something takes the authority of the attempts it `covers`, from their `session.start` row on. What is `for_good`,
    /// a higher fence or a revoked capability, also takes it from one that was requested and has no row yet: if the
    /// daemon had already admitted it, it may still start, but not go on. Anything else may be over by its admission.
    pub(super) fn now_over(
        &mut self,
        now: Moment,
        why: Why,
        for_good: bool,
        covers: impl Fn(&Run) -> bool,
    ) {
        for run in self.runs.values_mut() {
            let there = for_good || run.start_row.is_some();
            if run.host == now.node && there && covers(run) {
                let fate = &mut run.fate;
                fate.over = fate.over.or(Some((why, now.tick)));
                if why != Why::Revoked && !fate.row {
                    fate.not_to_succeed = fate.not_to_succeed.or(Some(why));
                }
            }
        }
    }
}

impl View {
    /// This fence was taken: what has a lower one, or none, is superseded.
    pub(super) fn supersede(&mut self, now: Moment, fence: u64) {
        let above = |start: &Start| start.fence.is_none_or(|own| fence > own);
        self.now_over(now, Why::Superseded, true, |run| above(&run.start));
    }
}

/// Why and since when an attempt has no authority any more, whatever came first.
pub(super) fn known(view: &View, run: &Run, now: Moment) -> Option<(&'static str, i64)> {
    let lease = view
        .over_since(run, now.tick)
        .map(|t| ("past its lease", t));
    let event = run.fate.over.map(|(why, t)| (why.word(), t));
    [event, lease].into_iter().flatten().min_by_key(|(_, t)| *t)
}

/// `b17`: an `approval.granted` row for a run. A lease may lapse while the row is written, so only one that was over
/// when the grant was asked for counts.
pub(super) fn granted(tally: &mut Tally, view: &View, command: u64, run: u64, now: Moment) {
    let own = &view.runs[&run];
    let lapsed = |t: &i64| *t <= view.asked_at[&command];
    let lease = view.over_since(own, now.tick).filter(lapsed);
    let why = own.fate.over.map(|(why, _)| why.word());
    if let Some(why) = why.or(lease.map(|_| "past its lease")) {
        let says = format!("grant {command} went to attempt {run}, which was {why}");
        tally.fail(B17, now, says);
    }
}

/// How long a dead caller's attempt may go on: its connection's loop has to begin first, and is held up with it.
fn soon_unheard(run: &Run, jitter: i64) -> i64 {
    soon(jitter) + 2 * (1 + jitter) + run.fate.held_since
}

/// Something of an attempt goes on since `from`: whether that is too long after the attempt was over.
fn too_late(view: &View, run: &Run, from: i64, now: Moment, jitter: i64) -> Option<(String, i64)> {
    // One that had already ended by itself had a normal end, whoever is left to hear of it.
    let died = run.fate.caller_died;
    let died = died.filter(|died| run.fate.ended_at.is_none_or(|ended| *died < ended));
    let over = known(view, run, now).map(|(why, t)| (why, t, soon(jitter)));
    let unheard = died.map(|t| ("left by its caller", t, soon_unheard(run, jitter)));
    let mut all = [over, unheard].into_iter().flatten();
    all.find_map(|(why, since, soon)| {
        let late = now.tick - since.max(from);
        (late > soon).then(|| (why.to_string(), late))
    })
}

/// `b18`: the process ends, or runs at the end of the trace. `b6` looks at its lease.
pub(super) fn process_kept(tally: &mut Tally, view: &View, command: u64, now: Moment, jitter: i64) {
    let run = &view.runs[&command];
    let fate = &run.fate;
    if fate.orphan || (fate.over.is_none() && fate.caller_died.is_none()) {
        return;
    }
    tally.saw(B18);
    let from = run.launched_at.expect("it ran");
    if let Some((why, late)) =
        too_late(view, run, from, now, jitter).filter(|(w, _)| w != "past its lease")
    {
        let says = format!("attempt {command} still ran {late} ticks after it was {why}");
        tally.fail(B18, now, says);
    }
}

/// `b20`: the MCP server ends, or works at the end of the trace.
pub(super) fn server_kept(tally: &mut Tally, view: &View, command: u64, now: Moment, jitter: i64) {
    let run = &view.runs[&command];
    let Some(from) = run.fate.serving.filter(|_| !run.fate.orphan) else {
        return;
    };
    tally.saw(B20);
    // Only a normal end leaves it a while. One that was killed, for whatever reason, takes it along.
    let after = run.fate.ended_at.map(|t| match run.fate.by_itself {
        true => ("at its end", now.tick - t, AFTER_END + soon(jitter)),
        false => ("killed", now.tick - t.max(from), soon(jitter)),
    });
    let too_long = after.filter(|(_, late, most)| late > most);
    let too_long = too_long.map(|(why, late, _)| (why.to_string(), late));
    if let Some((why, late)) = too_late(view, run, from, now, jitter).or(too_long) {
        let says = format!(
            "the MCP server of attempt {command} still worked {late} ticks after that was {why}"
        );
        tally.fail(B20, now, says);
    }
}

/// `b20`: the daemon decides to start an MCP server. It may run only later, and then the enforcing thread ends it.
pub(super) fn server_asked(tally: &mut Tally, view: &View, command: u64, now: Moment) {
    let run = &view.runs[&command];
    let over = known(view, run, now).filter(|(_, since)| *since < now.tick);
    if let Some((why, _)) = over {
        let says =
            format!("an MCP server was started for attempt {command} although that was {why}");
        tally.fail(B20, now, says);
    }
}

/// `b20`: a fenced attempt starts.
pub(super) fn launched(tally: &mut Tally, view: &View, command: u64, now: Moment) {
    let serves = |r: &Run| r.host == now.node && r.fate.serving.is_some();
    let mut others = view
        .runs
        .iter()
        .filter(|(c, r)| **c != command && serves(r));
    let fenced = view.runs[&command].start.fence.is_some();
    if let Some((other, _)) = others.next().filter(|_| fenced) {
        let says =
            format!("attempt {command} started while the MCP server of attempt {other} works");
        tally.fail(B20, now, says);
    }
}

/// `b22`: the reading ends, or goes on at the end of the trace. That its caller died is not noticed in it.
pub(super) fn reading_kept(tally: &mut Tally, view: &View, command: u64, now: Moment, jitter: i64) {
    let run = &view.runs[&command];
    let Some(from) = run.fate.reading.filter(|_| !run.fate.orphan) else {
        return;
    };
    let Some((why, since)) = known(view, run, now) else {
        return;
    };
    tally.saw(B22);
    let late = now.tick - since.max(from);
    if late > soon(jitter) {
        let says = format!(
            "the outputs of attempt {command} were still read {late} ticks after it was {why}"
        );
        tally.fail(B22, now, says);
    }
}

/// `b19`: its result is decided.
pub(super) fn settled(tally: &mut Tally, view: &View, command: u64, end: End, now: Moment) {
    if view.over_since(&view.runs[&command], now.tick).is_none() {
        return;
    }
    tally.saw(B19);
    if end == SUCCEEDED {
        let says = format!("attempt {command} was decided to have succeeded after its lease");
        tally.fail(B19, now, says);
    }
}

/// `b19`: it succeeded, on record or in its caller's eyes.
pub(super) fn succeeded(tally: &mut Tally, run: &Run, command: u64, now: Moment) {
    if let Some(why) = run.fate.not_to_succeed {
        let says = format!(
            "attempt {command} succeeded although it had been {}",
            why.word()
        );
        tally.fail(B19, now, says);
    }
}

/// `b21`: nothing more will be said about the attempt.
fn has_row(tally: &mut Tally, run: &Run, command: u64, now: Moment) {
    if run.launched_at.is_none() || run.fate.orphan {
        return;
    }
    tally.saw(B21);
    if !run.fate.row {
        let says = format!("attempt {command} ended and its daemon wrote no row for that");
        tally.fail(B21, now, says);
    }
}

pub(super) fn answered(tally: &mut Tally, run: &Run, command: u64, now: Moment) {
    if run.fate.not_to_succeed.is_some() {
        tally.saw(B19);
    }
    has_row(tally, run, command, now);
}

/// `b24`: something of an attempt runs from now on. Since its first row the daemon has asked once more.
pub(super) fn was_over(tally: &mut Tally, view: &View, command: u64, what: &str, now: Moment) {
    let run = &view.runs[&command];
    let offset = view.hosts.get(&run.host).map_or(0, |h| h.offset);
    let lapsed = run.lease_ends.filter(|ends| *ends <= now.tick + offset);
    let event = run.fate.over.filter(|(_, since)| *since < now.tick);
    let why = event.map(|(why, _)| why.word());
    tally.saw(B24);
    if let Some(why) = why.or(lapsed.map(|_| "past its lease")) {
        let says = format!("the {what} of start {command} was launched although that was {why}");
        tally.fail(B24, now, says);
    }
}

/// `b18`, `b20`, `b24`: the attempt has its first row, and a revocation that is on record is still in force.
pub(super) fn started(view: &mut View, command: u64, now: Moment) {
    let run = &view.runs[&command];
    let counts = |r: &Revocation| (!view.tells || r.told.is_some()) && run.there_for(r, true);
    if view.revocations.iter().any(counts) {
        let run = view.runs.get_mut(&command).expect("it has a row");
        run.fate.over = run.fate.over.or(Some((Why::Revoked, now.tick)));
    }
}

/// A revocation without a row.
#[derive(Clone, Copy)]
pub(super) struct Waiting {
    since: i64,
    /// How long something else than a file held it up, or may have, and up to when that is counted.
    excused: i64,
    counted: i64,
    now: Moment,
    /// It has its row and nobody has been told of it yet.
    recorded: bool,
}

impl Waiting {
    /// Two delays at the same time excuse no more than one.
    fn excuse(&mut self, from: i64, until: i64) {
        self.excused += (until - from.max(self.counted)).max(0);
        self.counted = self.counted.max(until);
    }
}

/// `b25`: it was asked for. Since `5cf2305` it waits once more, from its row to its telling.
pub(super) fn waits(view: &mut View, command: u64, recorded: bool, now: Moment) {
    let held = view.host(now.node).held_until;
    let mut waiting = Waiting {
        since: now.tick,
        excused: 0,
        counted: now.tick,
        now,
        recorded,
    };
    waiting.excuse(now.tick, held);
    view.waiting.insert(command, waiting);
}

/// A command is held up before a step. Others have to wait only where it has the gate by then: a revocation before its
/// row, a result until it is answered, and a grant from its look on. A revocation's own delay excuses it too.
pub(super) fn held_up(view: &mut View, command: u64, before: Step, ticks: i64, now: Moment) {
    let start = matches!(view.lines.get(&command), Some(super::Command::Start(_)));
    let gate = match before {
        Step::RevokeRow | Step::TellRevoked | Step::StopRow | Step::GrantRow | Step::Grant => true,
        Step::Answer => start,
        _ => false,
    };
    if gate {
        return stands_still(view, ticks, now);
    }
    if let Some(waiting) = view.waiting.get_mut(&command) {
        waiting.excuse(now.tick, now.tick + ticks);
    }
}

/// Nobody on this host has the gate for so long.
pub(super) fn stands_still(view: &mut View, ticks: i64, now: Moment) {
    let until = now.tick + ticks;
    let own = |w: &&mut Waiting| w.now.node == now.node;
    for waiting in view.waiting.values_mut().filter(own) {
        waiting.excuse(now.tick, until);
    }
    let host = view.host(now.node);
    host.held_until = host.held_until.max(until);
}

/// `b25`: it has its row, or the row could not be written, or it is answered without one, or the trace ends. What decides has the gate for a few steps,
/// and there are not many commands.
pub(super) fn waits_no_more(
    tally: &mut Tally,
    view: &mut View,
    command: u64,
    now: Moment,
    jitter: i64,
) {
    let Some(waiting) = view.waiting.remove(&command) else {
        return;
    };
    tally.saw(B25);
    let late = now.tick - waiting.since - waiting.excused;
    let (steps, what) = match waiting.recorded {
        true => (2, "was not told of"),
        false => (12, "had no row"),
    };
    if late > steps * (1 + jitter) {
        let since = if waiting.recorded {
            "its row"
        } else {
            "it was asked for"
        };
        let says = format!("revocation {command} {what} {late} ticks after {since}");
        tally.fail(B25, now, says);
    }
}

/// `b23`: a revocation without a row is reported as done.
pub(super) fn claimed(tally: &mut Tally, command: u64, now: Moment) {
    let says = format!("revocation {command} is reported done and has no row");
    tally.fail(B23, now, says);
}

/// `b23`: its `session.stop` row is written.
pub(super) fn recorded(
    tally: &mut Tally,
    view: &View,
    command: u64,
    end: Option<End>,
    now: Moment,
) {
    let run = &view.runs[&command];
    if end != Some(REVOKED) {
        return;
    }
    tally.saw(B23);
    // One that had run out before the attempt was requested, by any time its host has shown since, says nothing of it.
    // Since `169912a` its row does not count any more if the attempt was requested between the two and after its end.
    let covers = |r: &Revocation| {
        let came = if view.by_terms { r.sent } else { r.row };
        let could = came > run.sent || r.until > run.earliest;
        could && r.host == run.host && r.scope.covers(&run.start)
    };
    if !view.revocations.iter().any(covers) {
        let says =
            format!("attempt {command} is recorded as revoked and no revocation is on record");
        tally.fail(B23, now, says);
    }
}

/// A revocation on record is told of. Since `5cf2305` that is a step of its own, and what is over for it is over from here
/// on: what asks without the gate may come in between. That it is soon is part of `b25`: if it waited for a file, as in
/// T20, what runs would be ended late.
pub(super) fn told(tally: &mut Tally, view: &mut View, command: u64, now: Moment, jitter: i64) {
    waits_no_more(tally, view, command, now, jitter);
    let own = view.revocations.iter_mut().find(|r| r.command == command);
    let own = own.expect("it is on record");
    own.told = Some(now);
    let Revocation {
        scope, sent, until, ..
    } = own.clone();
    let for_good = matches!(scope, Scope::Capability(_));
    view.now_over(now, Why::Revoked, for_good, |run| {
        scope.covers(&run.start) && (for_good || run.counts(sent, until))
    });
}

/// The revocations that an attempt found when it came in, as they had been told of by then, and all others that cover it.
fn found(view: &View, run: &Run, came: usize) -> (Vec<Revocation>, Vec<Revocation>) {
    let covers = |r: &&Revocation| r.host == run.host && r.scope.covers(&run.start);
    let all = view.revocations.iter().filter(covers).cloned();
    all.partition(|r| r.told.is_some_and(|told| told.place < came))
}

/// `b26`, the one half: it is admitted. None that it found is in force, by the clock that its admission reads.
pub(super) fn admitted(tally: &mut Tally, view: &View, command: u64, now: Moment, shows: i64) {
    let run = &view.runs[&command];
    let Some(came) = run.came else {
        return;
    };
    let (found, _) = found(view, run, came);
    if !found.is_empty() {
        tally.saw(B26);
    }
    if let Some(r) = found.iter().find(|r| r.until > shows) {
        let says = format!(
            "attempt {command} was admitted while revocation {} was in force",
            r.command
        );
        tally.fail(B26, now, says);
    }
}

/// `b26`, the other half: how an attempt ended, by the row that says so or could not be written. One that it found and
/// that had run out when it was admitted, by every time the host has shown since, is no reason to end it; nor to refuse
/// it, if that had run out when it came in.
/// This half sees the attempt alone, and only an end that is called revoked: not its MCP server, nor what is recorded as
/// stopped for a revocation.
pub(super) fn judged_by_admission(
    tally: &mut Tally,
    view: &View,
    command: u64,
    end: Option<End>,
    now: Moment,
) {
    let run = &view.runs[&command];
    let (Some(came), Some(since)) = (run.came, run.since_then) else {
        return;
    };
    let (found, others) = found(view, run, came);
    let Some(last) = found.last() else {
        return;
    };
    tally.saw(B26);
    let reason = !others.is_empty() || found.iter().any(|r| r.until > since);
    if matches!(end, Some(REVOKED | REFUSED_REVOKED)) && !reason {
        let says = format!(
            "attempt {command} was ended as revoked, and revocation {} had run out when it {}",
            last.command,
            if run.let_in {
                "was admitted"
            } else {
                "came in"
            }
        );
        tally.fail(B26, now, says);
    }
}

/// What still went on when the daemon died is judged by that moment, and not after it.
pub(super) fn daemon_died(tally: &mut Tally, view: &mut View, now: Moment, jitter: i64) {
    going_on(tally, view, now, jitter, |run| run.host == now.node);
    // The next one reads in the log what it did not get to tell.
    view.waiting
        .retain(|_, w| !w.recorded || w.now.node != now.node);
    for run in view.runs.values_mut().filter(|r| r.host == now.node) {
        run.fate.orphan |= run.launched_at.is_some();
        run.fate.reading = None;
    }
}

fn going_on(tally: &mut Tally, view: &View, now: Moment, jitter: i64, of: impl Fn(&Run) -> bool) {
    for (command, run) in view.runs.iter().filter(|(_, r)| of(r)) {
        let now = Moment {
            node: run.host,
            ..now
        };
        if run.running {
            process_kept(tally, view, *command, now, jitter);
        }
        server_kept(tally, view, *command, now, jitter);
        reading_kept(tally, view, *command, now, jitter);
    }
}

/// The end of the trace.
pub(super) fn left(tally: &mut Tally, view: &mut View, place: usize, given: &Given) {
    let node = crate::core::NodeId::of(1);
    let tick = given.horizon;
    let now = Moment { place, tick, node };
    for (command, waiting) in view.waiting.clone() {
        let node = waiting.now.node;
        waits_no_more(tally, view, command, Moment { node, ..now }, given.jitter);
    }
    going_on(tally, view, now, given.jitter, |_| true);
    for (command, run) in &view.runs {
        // Far more than the steps it takes, with all that held commands up.
        let slowed = view.hosts.get(&run.host).map_or(0, |h| h.slowed);
        let long = 100 * (1 + given.jitter) + run.start.outputs + slowed;
        let due = |ended: i64| tick - ended > long && !run.fate.row && !run.answered;
        if run.fate.ended_at.is_some_and(due) {
            let now = Moment {
                node: run.host,
                ..now
            };
            has_row(tally, run, *command, now);
        }
    }
}
