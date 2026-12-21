//! What must hold in every reachable state, and what must be reachable for the model not to be vacuous. An
//! invariant's violation is a candidate defect (or, for a configuration that drops an ingredient of ADR-071, the
//! evidence that the ingredient is needed). A witness is a state the model must be able to reach: without it, an
//! invariant that holds might hold only because nothing interesting happens.

use super::model::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Invariant,
    Witness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Property {
    pub id: &'static str,
    pub kind: Kind,
    pub statement: &'static str,
}

pub const PROPERTIES: [Property; 7] = [
    Property {
        id: "X1-one-attempt-across-hosts",
        kind: Kind::Invariant,
        statement: "processes of attempts of the workload never run on both hosts at once (cluster-wide exclusion)",
    },
    Property {
        id: "P1-one-attempt-per-host",
        kind: Kind::Invariant,
        statement: "processes of two attempts of the workload never run on one host at once (per-host exclusion)",
    },
    Property {
        id: "E1-no-stale-effect-accepted",
        kind: Kind::Invariant,
        statement: "the receiver never accepts an effect from an attempt after the scheduler gave the workload a \
                    newer fence",
    },
    Property {
        id: "W1-reassigned-attempt-runs",
        kind: Kind::Witness,
        statement: "an attempt the scheduler reassigned runs",
    },
    Property {
        id: "W2-renewal-extends-a-lease",
        kind: Kind::Witness,
        statement: "a renewal extends a running attempt's lease",
    },
    Property {
        id: "W3-partitioned-attempt-ends-on-lapse",
        kind: Kind::Witness,
        statement: "a host the scheduler cannot reach ends its attempt when the lease lapses",
    },
    Property {
        id: "W4-stale-effect-refused",
        kind: Kind::Witness,
        statement: "the receiver refuses an effect carrying a stale fence",
    },
];

/// Record that `s` violates (or, for a witness, reaches) the property `id`.
pub fn reach(s: &mut State, id: &str) {
    let k = PROPERTIES.iter().position(|p| p.id == id).expect("known");
    s.flags |= 1 << k;
}

/// State properties, checked after every step.
pub fn after_step(s: &mut State) {
    let alive_on = |h: u8| s.procs.iter().filter(|p| p.host == h && p.alive()).count();
    let (a, b) = (alive_on(0), alive_on(1));
    if a > 0 && b > 0 {
        reach(s, "X1-one-attempt-across-hosts");
    }
    if a > 1 || b > 1 {
        reach(s, "P1-one-attempt-per-host");
    }
    if s.procs.iter().any(|p| p.fence > 1 && p.alive()) {
        reach(s, "W1-reassigned-attempt-runs");
    }
}

/// The properties `s` has violated or reached so far.
pub fn flagged(s: &State) -> Vec<Property> {
    PROPERTIES
        .iter()
        .enumerate()
        .filter(|(k, _)| s.flags & (1 << k) != 0)
        .map(|(_, p)| *p)
        .collect()
}
