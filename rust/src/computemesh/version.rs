//! Which ComputeMesh revision a scenario is read against, and the table of rules that revision selects (ADR-0063).
//!
//! There is one scheduler, coordinator, worker and checker. A version name selects one row of [`Rules`]; the rest of
//! the model asks for a rule and never for a version. Each row is written as the row before it plus what that
//! candidate changed, so the table is also the history of the changes.
//!
//! A name's rules never change once a prediction names it: a better reading gets a new name, as
//! `computemesh-1.3.0-rc.3+m2` did.

use super::restart_check::RestartContract;

/// The model's name in a `chronos-scenario/1` file, for ComputeMesh 1.2.1.
pub const MODEL: &str = "computemesh-1.2.1";
/// The source the model was read from.
pub const MODEL_SOURCE: &str = "computemesh@4108eea9b005a4f7e371ad1a6b31079a436375e6 (v1.2.1)";
/// The model's name for ComputeMesh 1.3.0-rc.3 (ADR-0053 E1), a campaign research pin, never an acceptance pin.
pub const MODEL_RC3: &str = "computemesh-1.3.0-rc.3";
/// The source the 1.3.0-rc.3 reading was made from.
pub const MODEL_RC3_SOURCE: &str =
    "computemesh@101532e42e9cbb011858aa4f836abb805122bd1b (1.3.0-rc.3)";
/// Model revision 2 of the same 1.3.0-rc.3 reading (ADR-0054): s1 also judges the replicas a coordinator restart
/// stopped. Its source is `MODEL_RC3_SOURCE`; `computemesh-1.3.0-rc.3` stays as it was.
pub const MODEL_RC3_M2: &str = "computemesh-1.3.0-rc.3+m2";
/// Model revision 2 of the 1.3.0-rc.9 reading (ADR-0064): rc.9's rules with rc.3's reading of health, endpoints and
/// stops. Its source is rc.9's; `computemesh-1.3.0-rc.9` stays as it was.
pub const MODEL_RC9_M2: &str = "computemesh-1.3.0-rc.9+m2";
/// The model's name for the released ComputeMesh 1.3.0 (ADR-0065), a campaign research pin, never an acceptance pin.
pub const MODEL_1_3_0: &str = "computemesh-1.3.0";
/// Model revision 2 of the 1.3.0 reading (ADR-0067): i7 remembers cancels across a coordinator restart. Its source is
/// 1.3.0's; `computemesh-1.3.0` stays as it was.
pub const MODEL_1_3_0_M2: &str = "computemesh-1.3.0+m2";
/// Model revision 3 of the 1.3.0 reading (ADR-0068): s5 counts the report of a replica that ends in the tick it starts.
pub const MODEL_1_3_0_M3: &str = "computemesh-1.3.0+m3";
/// The model's name for the released ComputeMesh 1.7.0 (ADR-0078), a campaign research pin, never an acceptance pin.
pub const MODEL_1_7_0: &str = "computemesh-1.7.0";

/// Which ComputeMesh revision a scenario is read against (ADR-0053 E1, ADR-0063).
///
/// Every version runs the same batch rules: each recorded re-read found that the changes since 1.2.1 which touch
/// scheduling, leases, losses or cancellation are gated on a service. The version also names the revision a
/// prediction claims to describe, so that `compare` accepts only observations of that revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    V1_2_1,
    V1_3_0Rc3,
    /// Model revision 2 of 1.3.0-rc.3 (ADR-0054): the same target, the same trace, s1 judged at restarts.
    V1_3_0Rc3M2,
    /// 1.3.0-rc.4: a replica's start is stored, and `restarts` counts losses.
    V1_3_0Rc4,
    /// 1.3.0-rc.5: rc.4 with the CM13-04 fix.
    V1_3_0Rc5,
    /// 1.3.0-rc.6: rc.5 with the CM13-05 fix.
    V1_3_0Rc6,
    /// 1.3.0-rc.7: rc.6 with the CM13-06 fix.
    V1_3_0Rc7,
    /// 1.3.0-rc.9 (ADR-0062): rc.7's code (`git diff aceac04 e4a7c96 -- src` changes comments only) under rc.9's
    /// documentation, which counts a restart when it becomes due and so bounds `restarts` in two levels.
    V1_3_0Rc9,
    /// Model revision 2 of 1.3.0-rc.9 (ADR-0064): the same target with the checks s1 to s6, and the errors of the rc.5
    /// to rc.9 rows that the table names corrected.
    V1_3_0Rc9M2,
    /// 1.3.0 as released (ADR-0065), read as rc.9+m2: `git diff e4a7c96 95f7339 -- src` leaves the coordinator, worker,
    /// persister and service files alone, and in the scheduler changes one message and adds a count of ready replicas
    /// for services without a port, which this model does not have.
    V1_3_0,
    /// Model revision 2 of 1.3.0 (ADR-0067): the same target and the same traces, i7 judged across restarts.
    V1_3_0M2,
    /// Model revision 3 of 1.3.0 (ADR-0068): the same target and the same traces, s5 right for a run of no length.
    V1_3_0M3,
    /// 1.7.0 as released (ADR-0078), the newest release when it was read: 1.3.0 as `+m3` reads it, with what
    /// `git diff 95f7339 88b176e -- src` changes of restores, saving, retries and a silent coordinator.
    V1_7_0,
}

/// What of a service the model reads, which also decides how its runs are worded in a trace. The two readings were
/// made separately and each has recorded predictions, so neither wording changed when they were joined (ADR-0063).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// The rc.3 reading (ADR-0053 E4), also rc.9+m2's (ADR-0064): health checks, reports to the coordinator, endpoints, a restart backoff limit
    /// and replicas that exit by themselves.
    Endpoints,
    /// The rc.4 to rc.9 reading: replicas and their `restarts` only. Health and endpoints are not modelled, so no
    /// report is sent and none is checked.
    Restarts,
}

/// Where a replica's run is timed, for the 60 s that reset its crash streak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunTimed {
    /// From the process start to its end, as ComputeMesh's worker reports it (`TaskResult::duration_ms`).
    AtWorker,
    /// From the dispatch to the result at the coordinator: a recorded approximation of the rc.4 to rc.9 reading, longer
    /// by the messages' latency.
    SinceDispatch,
}

/// One row of the version table (ADR-0063 section 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    /// The reading of services; `None` for a version that has none.
    pub services: Option<Reading>,
    /// `restarts` adds the replicas' losses (lost workers, coordinator restarts) to their attempts.
    pub restarts_count_losses: bool,
    /// A dispatched replica is stored as running, and a restored running replica counts a loss.
    pub start_recorded: bool,
    /// CM13-04's fix: a replica's `Assign` is held until its start record commits.
    pub start_held: bool,
    /// CM13-05's fix: a worker lost before a held `Assign` was sent counts no restart.
    pub unsent_uncounted: bool,
    /// CM13-06's fix: an attempt whose process never started counts no restart. It still backs off.
    pub unstarted_uncounted: bool,
    pub run_timed: RunTimed,
    /// s1 also judges the replicas a coordinator restart stopped (ADR-0054).
    pub s1_at_restarts: bool,
    /// The documented contract `restarts` is judged by; `None` leaves it to the hypothesis s8.
    pub restart_contract: Option<RestartContract>,
    /// A prediction includes the exit code of `cmesh wait` (ADR-0053 E3).
    pub exit_code: bool,
    /// A held `Assign` is sent only if its task is still running, as `Scheduler::running_lease` requires. Without it,
    /// a service stopped while its start is held is started anyway: an error of the rc.5 to rc.9 rows, kept because
    /// predictions name them. No recorded scenario reaches it (ADR-0064).
    pub held_start_rechecked: bool,
    /// Only a replica's own starts count as a service's starts. Without it, so do those of a batch job that got the id
    /// of a service a power loss took: a flaw of the rc.4 to rc.9 rows, kept likewise (EXP-0066).
    pub replica_starts_only: bool,
    /// The corrections of ADR-0064 to the service checks. s4 expects a stopped service's reports to be refused. s1 and
    /// s2 expect no restart from a coordinator that is down, and none for a service a power loss erased. Without them,
    /// correct behaviour can be reported as a violation: an error of the rc.3 rows, kept likewise.
    pub service_checks_revised: bool,
    /// Scenarios may hold the coordinator's disk (`commit-hold`, `commit-release`; ADR-0065). It adds a fault, not a
    /// behaviour of ComputeMesh, so the earlier names refuse it only to keep reading exactly what they read before.
    pub disk_holds: bool,
    /// i7 also covers a job restored as cancelled. Without it, i7 forgets every cancel when the coordinator restarts and
    /// misses a later assignment: an error of all the earlier rows, kept because predictions name them (EXP-0070).
    pub i7_across_restarts: bool,
    /// s5 counts the report a replica makes at its start even when it ends in that tick. Without it, s5 expects the
    /// report and leaves it out, so it fails such a run: an error of the earlier rows, kept as predictions name them
    /// (EXP-0072).
    pub s5_counts_first_report: bool,
    /// C1-1's repair (1.4.1, `c5da8ee`; ADR-0078): a task stored as cancelled, in a job whose cancel and finish mark the
    /// disk does not hold, is restored as interrupted and runs again. A finish mark is taken over only if the restored
    /// job is finished.
    pub lost_cancel_undone: bool,
    /// What `s1` asks of that repair: a replica that only a lost stop had ended is placed again after the restart. The
    /// earlier checks asked it only of replicas that were live at the crash, or had been owed a start then.
    pub s1_owes_undone_stops: bool,
    /// The same repair, for a dispatch whose process never started: after a cancel it is stored as pending, so a
    /// restart that finds no cancel starts it without counting a restart.
    pub unstarted_stored_pending: bool,
    /// 1.4.1's and 1.5.0's persister (ADR-0078): a change that already happened in memory and cannot be saved is tried
    /// again every second until it is, and nothing later of the same job overtakes it. A held disk fails a whole round
    /// after one wait. A repeated cancel sends a finish mark again that has not committed.
    pub saves_retried: bool,
    /// The epoch's transaction is always synced, and with it everything before it.
    pub epoch_synced: bool,
    /// A batch task that failed is placed on a worker it has not failed on, while one could take it.
    pub retries_elsewhere: bool,
    /// A worker leaves a silent coordinator when `WORKER_IDLE` has passed, not at the heartbeat after that.
    pub idle_to_the_tick: bool,
}

impl Rules {
    /// Whether scenarios may use rc.4's spellings: the workload entry `exit` and the cluster key `start_fails_until`.
    pub const fn rc4_spellings(&self) -> bool {
        self.restart_contract.is_some()
    }
}

const R1_2_1: Rules = Rules {
    services: None,
    restarts_count_losses: false,
    start_recorded: false,
    start_held: false,
    unsent_uncounted: false,
    unstarted_uncounted: false,
    run_timed: RunTimed::AtWorker,
    s1_at_restarts: false,
    restart_contract: None,
    exit_code: false,
    held_start_rechecked: false,
    replica_starts_only: false,
    service_checks_revised: false,
    disk_holds: false,
    i7_across_restarts: false,
    s5_counts_first_report: false,
    lost_cancel_undone: false,
    s1_owes_undone_stops: false,
    unstarted_stored_pending: false,
    saves_retried: false,
    epoch_synced: false,
    retries_elsewhere: false,
    idle_to_the_tick: false,
};
const R1_3_0_RC3: Rules = Rules {
    services: Some(Reading::Endpoints),
    ..R1_2_1
};
const R1_3_0_RC3_M2: Rules = Rules {
    s1_at_restarts: true,
    ..R1_3_0_RC3
};
const R1_3_0_RC4: Rules = Rules {
    services: Some(Reading::Restarts),
    restarts_count_losses: true,
    start_recorded: true,
    run_timed: RunTimed::SinceDispatch,
    restart_contract: Some(RestartContract::Exact),
    exit_code: true,
    ..R1_3_0_RC3
};
const R1_3_0_RC5: Rules = Rules {
    start_held: true,
    restart_contract: Some(RestartContract::Bound),
    ..R1_3_0_RC4
};
const R1_3_0_RC6: Rules = Rules {
    unsent_uncounted: true,
    ..R1_3_0_RC5
};
const R1_3_0_RC7: Rules = Rules {
    unstarted_uncounted: true,
    ..R1_3_0_RC6
};
const R1_3_0_RC9: Rules = Rules {
    restart_contract: Some(RestartContract::DueBound),
    ..R1_3_0_RC7
};
const R1_3_0_RC9_M2: Rules = Rules {
    services: Some(Reading::Endpoints),
    run_timed: RunTimed::AtWorker,
    s1_at_restarts: true,
    held_start_rechecked: true,
    replica_starts_only: true,
    service_checks_revised: true,
    ..R1_3_0_RC9
};
const R1_3_0: Rules = Rules {
    disk_holds: true,
    ..R1_3_0_RC9_M2
};
const R1_3_0_M2: Rules = Rules {
    i7_across_restarts: true,
    ..R1_3_0
};
const R1_3_0_M3: Rules = Rules {
    s5_counts_first_report: true,
    ..R1_3_0_M2
};
const R1_7_0: Rules = Rules {
    lost_cancel_undone: true,
    s1_owes_undone_stops: true,
    unstarted_stored_pending: true,
    saves_retried: true,
    epoch_synced: true,
    retries_elsewhere: true,
    idle_to_the_tick: true,
    ..R1_3_0_M3
};

impl Version {
    /// Every version, oldest first. None is ever edited or removed once a prediction names it.
    pub const ALL: [Version; 13] = [
        Version::V1_2_1,
        Version::V1_3_0Rc3,
        Version::V1_3_0Rc3M2,
        Version::V1_3_0Rc4,
        Version::V1_3_0Rc5,
        Version::V1_3_0Rc6,
        Version::V1_3_0Rc7,
        Version::V1_3_0Rc9,
        Version::V1_3_0Rc9M2,
        Version::V1_3_0,
        Version::V1_3_0M2,
        Version::V1_3_0M3,
        Version::V1_7_0,
    ];

    /// The name a scenario file gives as its `model`.
    pub const fn name(self) -> &'static str {
        match self {
            Version::V1_2_1 => MODEL,
            Version::V1_3_0Rc3 => MODEL_RC3,
            Version::V1_3_0Rc3M2 => MODEL_RC3_M2,
            Version::V1_3_0Rc4 => "computemesh-1.3.0-rc.4",
            Version::V1_3_0Rc5 => "computemesh-1.3.0-rc.5",
            Version::V1_3_0Rc6 => "computemesh-1.3.0-rc.6",
            Version::V1_3_0Rc7 => "computemesh-1.3.0-rc.7",
            Version::V1_3_0Rc9 => "computemesh-1.3.0-rc.9",
            Version::V1_3_0Rc9M2 => MODEL_RC9_M2,
            Version::V1_3_0 => MODEL_1_3_0,
            Version::V1_3_0M2 => MODEL_1_3_0_M2,
            Version::V1_3_0M3 => MODEL_1_3_0_M3,
            Version::V1_7_0 => MODEL_1_7_0,
        }
    }

    /// The source revision the model was read from.
    pub const fn source(self) -> &'static str {
        match self {
            Version::V1_2_1 => MODEL_SOURCE,
            Version::V1_3_0Rc3 | Version::V1_3_0Rc3M2 => MODEL_RC3_SOURCE,
            Version::V1_3_0Rc4 => {
                "computemesh@0ed3df1a42be0f71a21c2c16446e9127dac5c575 (1.3.0-rc.4)"
            }
            Version::V1_3_0Rc5 => {
                "computemesh@7dfe920a9c07eb8a6747f9e0a356aeb78317a27b (1.3.0-rc.5)"
            }
            Version::V1_3_0Rc6 => {
                "computemesh@f5f01e22b87cca1e3b07bdcba2b449b331be98ba (1.3.0-rc.6)"
            }
            Version::V1_3_0Rc7 => {
                "computemesh@aceac04239ef3ecf24b111331f604a01ceb236d6 (1.3.0-rc.7)"
            }
            Version::V1_3_0Rc9 | Version::V1_3_0Rc9M2 => {
                "computemesh@e4a7c96a4b9391d2a5e4ded294b9ef702e910cd9 (1.3.0-rc.9)"
            }
            Version::V1_3_0 | Version::V1_3_0M2 | Version::V1_3_0M3 => {
                "computemesh@95f7339c7f9099fa372057793c5578b85b93ba39 (1.3.0)"
            }
            Version::V1_7_0 => "computemesh@88b176efd77a075d137f4952217bd346a0bf7f95 (1.7.0)",
        }
    }

    /// The version's row of the table.
    pub const fn rules(self) -> Rules {
        match self {
            Version::V1_2_1 => R1_2_1,
            Version::V1_3_0Rc3 => R1_3_0_RC3,
            Version::V1_3_0Rc3M2 => R1_3_0_RC3_M2,
            Version::V1_3_0Rc4 => R1_3_0_RC4,
            Version::V1_3_0Rc5 => R1_3_0_RC5,
            Version::V1_3_0Rc6 => R1_3_0_RC6,
            Version::V1_3_0Rc7 => R1_3_0_RC7,
            Version::V1_3_0Rc9 => R1_3_0_RC9,
            Version::V1_3_0Rc9M2 => R1_3_0_RC9_M2,
            Version::V1_3_0 => R1_3_0,
            Version::V1_3_0M2 => R1_3_0_M2,
            Version::V1_3_0M3 => R1_3_0_M3,
            Version::V1_7_0 => R1_7_0,
        }
    }

    /// The version a model name stands for, if any.
    pub fn named(name: &str) -> Option<Version> {
        Version::ALL.into_iter().find(|v| v.name() == name)
    }

    /// The names of the versions with this reading of services, joined for a message.
    pub fn names_reading(reading: Reading) -> String {
        Version::ALL
            .into_iter()
            .filter(|v| v.rules().services == Some(reading))
            .map(Version::name)
            .collect::<Vec<_>>()
            .join(", ")
    }
}
