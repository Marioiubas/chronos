//! What the documentation of 1.3.0-rc.4 to rc.9 promises of a service's `restarts`, judged from a run's trace. The
//! contract changed twice, so there are three; a version names the one it documents (`Rules::restart_contract`).
//! `check` collects what this needs while it reads the trace. rc.3 documents no such contract: its `restarts` is the
//! hypothesis s8 of `service_check`.

use super::COORDINATOR;
use crate::scenario::report::{Check, Classified};
use std::collections::{BTreeMap, BTreeSet};

/// Which documented contract a service's `restarts` is judged by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartContract {
    /// rc.4's documentation: every exit, lost worker and coordinator restart while a replica ran, exactly
    /// (`s3-restart-accounting`).
    Exact,
    /// rc.5's documentation, the owner's bound (ADR-0060 §3, ADR-0061): `starts − 1 ≤ restarts ≤ starts − 1 + k`
    /// per replica, `k` the dispatches whose start record committed but whose process never started
    /// (`s3b-restart-bound`).
    Bound,
    /// rc.9's documentation (`failure-semantics.md`, "The bound"; ADR-0062): a restart counts when it becomes due, so
    /// per replica `starts − 1 ≤ restarts ≤ starts − 1 + k` while its latest start runs, or if the service was stopped
    /// while it ran, and `≤ starts + k` while a restart is due but not started, or if the service was stopped in that
    /// gap. A service's value is the sum over its replicas (`s3c-restart-bound`).
    DueBound,
}

/// What the trace says of one service replica, for [`RestartContract::DueBound`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Replica {
    /// The starts its workers recorded.
    pub starts: u64,
    /// Whether a restart became due after its latest start: that run's exit was accepted, its worker was lost, or a
    /// coordinator restart found it running. A stop (cancel) is none of these.
    pub due: bool,
    /// Its dispatches lost between the commit and the spawn.
    pub k: u64,
}

impl Replica {
    /// The `restarts` rc.9 documents for this replica, as an inclusive range.
    pub fn bound(&self) -> (u64, u64) {
        let least = self.starts.saturating_sub(1);
        let most = if self.due { self.starts } else { least };
        (least, most + self.k)
    }
}

/// `s3-restart-accounting` (the rc.4 reading), the service contract read from rc.4's own documentation: a service's
/// `restarts` counts "every exit, every lost worker and every coordinator restart while a replica ran", so once every
/// replica runs again it equals the replica starts the workers recorded, less one for each replica that started. It
/// is judged only at a quiescent end: the coordinator up and every replica running. The starts come from the workers'
/// notes, never from the coordinator's counters, so the check does not read what it checks. Returns the check and,
/// over every service, the starts and the last `restarts` seen.
///
/// Under [`RestartContract::Bound`] (rc.5) the check is `s3b-restart-bound`: `starts − slots ≤ restarts ≤ starts −
/// slots + k`, where `k` counts the leases whose `Assign` was sent after their start record committed but that no
/// worker ever started, also read from the trace, never from the coordinator's counters.
///
/// Under [`RestartContract::DueBound`] (rc.9) the check is `s3c-restart-bound`: `restarts` within the sum of its
/// replicas' [`Replica::bound`]s. That contract covers a waiting or stopped replica too, so it is judged whenever the
/// coordinator is up at the end.
#[allow(clippy::too_many_arguments)]
pub fn restart_accounting(
    services: &BTreeSet<u64>,
    starts: &BTreeMap<u64, BTreeMap<usize, u64>>,
    views: &BTreeMap<u64, (i64, u32, usize, usize)>,
    coordinator_up: bool,
    end: i64,
    contract: RestartContract,
    unstarted: &BTreeMap<u64, u64>,
    by_replica: &BTreeMap<(u64, usize), Replica>,
) -> (Check, u64, u64) {
    let id = match contract {
        RestartContract::Exact => "s3-restart-accounting",
        RestartContract::Bound => "s3b-restart-bound",
        RestartContract::DueBound => "s3c-restart-bound",
    };
    let (mut observations, mut violations) = (0u64, Vec::new());
    let (mut total_starts, mut total_restarts) = (0u64, 0u64);
    for job in services {
        let by_slot = starts.get(job);
        let started: u64 = by_slot.map_or(0, |m| m.values().sum());
        let slots = by_slot.map_or(0, |m| m.len()) as u64;
        total_starts += started;
        let Some(&(_, restarts, running, replicas)) = views.get(job) else {
            continue;
        };
        total_restarts += restarts as u64;
        let quiescent = running == replicas || contract == RestartContract::DueBound;
        if !coordinator_up || !quiescent {
            continue;
        }
        observations += 1;
        let expected = started - slots;
        let k = unstarted.get(job).copied().unwrap_or(0);
        let restarts = restarts as u64;
        let of_job = || by_replica.range((*job, 0)..=(*job, usize::MAX));
        let (least, most) = of_job().fold((0, 0), |(a, b), (_, r)| {
            let (x, y) = r.bound();
            (a + x, b + y)
        });
        let message = match contract {
            RestartContract::Exact if restarts != expected => Some(format!(
                "service {job} reports restarts={restarts}, but its replicas started {started} times over {slots} replicas, so {expected} restarts"
            )),
            RestartContract::Bound if restarts < expected || restarts > expected + k => Some(format!(
                "service {job} reports restarts={restarts}, outside {expected}..={}: its replicas started {started} times over {slots} replicas, and {k} committed dispatches never started",
                expected + k
            )),
            RestartContract::DueBound if restarts < least || restarts > most => Some(format!(
                "service {job} reports restarts={restarts}, outside {least}..={most}: its replicas started {started} times over {slots} replicas, {} of them have a restart due and not started, and {} dispatches were lost before their start",
                of_job().filter(|(_, r)| r.due).count(),
                of_job().map(|(_, r)| r.k).sum::<u64>()
            )),
            _ => None,
        };
        if let Some(message) = message {
            let node = COORDINATOR;
            violations.push(Classified {
                tick: Some(end),
                node: Some(node.to_string()),
                rule: id,
                family: id,
                message: format!("t={end} {node}: {message}"),
            });
        }
    }
    (
        Check {
            id,
            kind: "invariant",
            title: match contract {
                RestartContract::Exact => "A service's restarts equal its replica starts less one per replica (rc.4 docs: every exit, lost worker and coordinator restart while a replica ran)",
                RestartContract::Bound => "A service's restarts are at least its replica starts less one per replica, and at most that plus the committed dispatches that never started (rc.5 docs, the owner's bound)",
                RestartContract::DueBound => "Per replica and summed, a service's restarts are at least its starts less one, and at most that plus its lost dispatches, or one more while a restart is due but not started (rc.9 docs)",
            },
            observed_from: match contract {
                RestartContract::Exact => vec!["Restarts", "TaskStarted"],
                RestartContract::Bound => vec!["Restarts", "TaskStarted", "AssignSent"],
                RestartContract::DueBound => vec![
                    "Restarts",
                    "TaskStarted",
                    "AssignSent",
                    "Completed",
                    "Lost",
                    "RestoredJob",
                ],
            },
            observations,
            violations,
        },
        total_starts,
        total_restarts,
    )
}
