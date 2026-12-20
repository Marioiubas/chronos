//! What must hold in every reachable state. Each property is an invariant (a violation is a candidate defect for
//! Sandbox to confirm) or a hypothesis (a documented limit the model shows the edge of).

use super::model::{Approval, State};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Invariant,
    Hypothesis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Property {
    pub id: &'static str,
    pub kind: Kind,
    pub statement: &'static str,
}

pub const PROPERTIES: [Property; 9] = [
    Property {
        id: "L2-no-success-after-revocation",
        kind: Kind::Invariant,
        statement: "no result is `succeeded` when a matching revocation, still active, was recorded before it",
    },
    Property {
        id: "L3-nothing-runs-after-result",
        kind: Kind::Invariant,
        statement: "once a session's result is reported, no process of that session runs",
    },
    Property {
        id: "L4-no-orphan-beside-a-session",
        kind: Kind::Invariant,
        statement: "no process the daemon has lost track of runs while the daemon supervises a session of the workload",
    },
    Property {
        id: "A1-no-grant-after-revocation",
        kind: Kind::Invariant,
        statement: "no `approval.granted` row follows an active revocation that covers the approval's session",
    },
    Property {
        id: "A2-no-grant-row-without-grant",
        kind: Kind::Invariant,
        statement: "every `approval.granted` row is followed by the grant taking effect",
    },
    Property {
        id: "A3-deny-is-final",
        kind: Kind::Invariant,
        statement: "no `approval.granted` row follows an `approval.denied` row for the same session",
    },
    Property {
        id: "H1-revoked-attempt-never-runs-again",
        kind: Kind::Hypothesis,
        statement: "an attempt revoked once is never launched again (expected to fail: revocations expire)",
    },
    Property {
        id: "H2-launch-under-revocation-is-caught",
        kind: Kind::Hypothesis,
        statement: "no workload is launched while a matching revocation is active (expected to fail: admission and \
                    launch are separate steps; the loop's first check is meant to end such a run at once)",
    },
    Property {
        id: "H3-one-attempt-at-a-time",
        kind: Kind::Hypothesis,
        statement: "two attempts of the workload never run at once (expected to fail: Sandbox does not fence attempts; \
                    a scheduler that sends a stale lease again must fence them itself)",
    },
];

fn set(s: &mut State, id: &str) {
    let k = PROPERTIES.iter().position(|p| p.id == id).expect("known");
    s.flags |= 1 << k;
}

/// A revocation recorded no later than `t`, still active at `t`, that covers `session` of `attempt`.
fn covered(s: &State, attempt: u8, session: u8, t: u8) -> bool {
    s.revocations
        .iter()
        .any(|&(scope, at, not_after)| at <= t && not_after > t && scope.matches(attempt, session))
}

/// At a launch: is a matching revocation active now, and was the attempt ever revoked?
pub fn on_launch(s: &mut State, attempt: u8) {
    let session = s.runs[attempt as usize].session;
    if s.revoked(attempt, session) {
        set(s, "H2-launch-under-revocation-is-caught");
    }
    if s.revocations
        .iter()
        .any(|&(scope, ..)| scope.matches(attempt, 0))
    {
        set(s, "H1-revoked-attempt-never-runs-again");
    }
}

/// A `succeeded` result: was a revocation covering it already on record and active?
pub fn on_success(s: &mut State, attempt: u8, session: u8) {
    if covered(s, attempt, session, s.now) {
        set(s, "L2-no-success-after-revocation");
    }
}

/// An `approval.granted` row: after an active revocation of its session, or after a denial?
pub fn on_grant(s: &mut State, session: u8) {
    let attempt = super::model::owner(s, session);
    if covered(s, attempt, session, s.now) {
        set(s, "A1-no-grant-after-revocation");
    }
    if s.denied & (1 << session) != 0 {
        set(s, "A3-deny-is-final");
    }
}

/// State properties, checked after every step.
pub fn after_step(s: &mut State) {
    if s.procs
        .iter()
        .any(|p| p.session > 0 && s.reported & (1 << p.session) != 0)
    {
        set(s, "L3-nothing-runs-after-result");
    }
    let supervised = s.procs.iter().filter(|p| !p.orphan).count();
    if supervised > 0 && s.procs.iter().any(|p| p.orphan) {
        set(s, "L4-no-orphan-beside-a-session");
    }
    if supervised > 1 {
        set(s, "H3-one-attempt-at-a-time");
    }
    if s.approval == Approval::Void {
        set(s, "A2-no-grant-row-without-grant");
    }
}

/// The properties `s` has violated so far.
pub fn violations(s: &State) -> Vec<Property> {
    PROPERTIES
        .iter()
        .enumerate()
        .filter(|(k, _)| s.flags & (1 << k) != 0)
        .map(|(_, p)| *p)
        .collect()
}
