//! Ported from Java's `StaleReadScenarioTest` (R7, ADR-0018): a reader cut off with the old leader while a writer
//! writes elsewhere. Its metrics case (ADR-0018's read columns in experiments) comes with the experiment runner's
//! milestone (ADR-0041).

use super::raft;
use super::stale_read::{self, Run, DEADLINE, HEAL_AT, MODES, SECOND};
use crate::consensus::{RaftConfig, RaftNote, ReadMode, ReadOutcome, Reads};
use crate::core::{NodeId, SimTime};
use crate::error::Error;
use crate::network::{Mesh, NetworkConditions, TraceEvent};

fn all() -> [RaftConfig; 4] {
    let core = raft::config();
    [
        core,
        RaftConfig {
            pre_vote: true,
            ..core
        },
        RaftConfig {
            check_quorum: true,
            ..core
        },
        RaftConfig {
            pre_vote: true,
            check_quorum: true,
            ..core
        },
    ]
}

fn mesh() -> Mesh {
    Mesh::uniform(raft::LATENCY).unwrap()
}

fn conditions(seed: i64, jitter: i64, loss: i32) -> NetworkConditions {
    NetworkConditions::seeded(seed, jitter, loss).unwrap()
}

fn run(mode: ReadMode, config: RaftConfig, conditions: NetworkConditions) -> Run {
    stale_read::run(mode, raft::NODES, &mesh(), config, conditions).unwrap()
}

fn reads(run: &Run) -> Vec<ReadOutcome> {
    Reads::of(run.cluster.network().trace())
}

fn no_violations(run: &Run) {
    assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
}

#[test]
fn the_cut_off_leader_serves_a_stale_local_read() {
    let run = run(ReadMode::Local, raft::config(), NetworkConditions::FIXED);
    assert_eq!(run.old_leader, NodeId::of(1));
    assert_eq!(run.writer, NodeId::of(6));
    assert_eq!(run.reader, NodeId::of(7));
    assert_eq!(run.delay, 0);
    // x=2 was acknowledged at t=133; the reader asked the old leader at t=134 and heard x=1, at index 2.
    assert!(stale_read::completed(&run.cluster, SECOND));
    assert_eq!(run.second_read_at, SimTime::at(134));
    let reads = reads(&run);
    let values: Vec<Option<&str>> = reads.iter().map(|o| o.read.value.as_deref()).collect();
    assert_eq!(values, vec![Some("1"), Some("1")]);
    assert_eq!(
        reads.iter().map(ReadOutcome::stale).collect::<Vec<_>>(),
        vec![false, true]
    );
    assert_eq!(reads[1].acknowledged_index, 4);
    // A stale LOCAL read breaks linearizability but no Raft invariant.
    no_violations(&run);
    // Without loss the story is the same for every seed tried.
    for seed in 1..=20 {
        let other = self::run(ReadMode::Local, raft::config(), conditions(seed, 0, 0));
        assert!(self::reads(&other).last().unwrap().stale(), "seed {seed}");
    }
}

#[test]
fn a_read_index_read_waits_for_the_heal_and_sees_the_write() {
    let run = run(
        ReadMode::ReadIndex,
        raft::config(),
        NetworkConditions::FIXED,
    );
    let reads = reads(&run);
    assert_eq!(reads.len(), 2);
    let second = &reads[1];
    assert_eq!(second.read.value.as_deref(), Some("2"));
    assert!(!second.stale());
    // It was first sent at the second-read tick and answered only after the heal, by the new leader.
    assert_eq!(second.read.invoked_at, run.second_read_at.ticks() as i64);
    assert!(second.answered_at > HEAL_AT);
    no_violations(&run);
    // With CheckQuorum the old leader has stepped down before the second read, so even a LOCAL read is refused.
    let checked = self::run(
        ReadMode::Local,
        RaftConfig {
            check_quorum: true,
            ..raft::config()
        },
        NetworkConditions::FIXED,
    );
    let last = self::reads(&checked).pop().unwrap();
    assert!(!last.stale());
    assert_eq!(last.read.value.as_deref(), Some("2"));
}

#[test]
fn read_index_is_never_stale_over_seeds_and_configurations() {
    for config in all() {
        for loss in [0, 100, 300] {
            for seed in 1..=10 {
                let linearizable = run(ReadMode::ReadIndex, config, conditions(seed, 1, loss));
                assert!(!reads(&linearizable).iter().any(ReadOutcome::stale));
                no_violations(&linearizable);
                // LOCAL reads may be stale, but every value still matches the log.
                let local = run(ReadMode::Local, config, conditions(seed, 1, loss));
                assert!(reads(&local).iter().all(ReadOutcome::value_matches));
                no_violations(&local);
            }
        }
    }
}

/// The tick the writer saw x=2 complete, if it did.
fn second_completed_at(run: &Run) -> Option<u64> {
    run.cluster
        .network()
        .trace()
        .iter()
        .find_map(|event| match event {
            TraceEvent::Observed(time, _, RaftNote::CommandCompleted { command, .. })
                if command == SECOND =>
            {
                Some(time.ticks())
            }
            _ => None,
        })
}

#[test]
fn the_deadline_sends_the_second_read_anyway() {
    // At 300 per mille, seed 1: x=2 has not completed by t=200, so the reader reads at t=201.
    let run = run(ReadMode::ReadIndex, raft::config(), conditions(1, 0, 300));
    assert_eq!(run.delay, 0);
    assert_eq!(run.second_read_at, DEADLINE.plus(1).unwrap());
    assert!(second_completed_at(&run).is_none_or(|at| at > DEADLINE.ticks()));
    no_violations(&run);
}

/// The second read comes one tick after x=2 completes or after the deadline, whichever is first, and the deadline
/// moves with a late first leader. Some of these runs need the moved deadline.
#[test]
fn the_deadline_moves_with_a_late_leader() {
    let mut moved = 0;
    for seed in 1..=30 {
        let run = run(
            ReadMode::ReadIndex,
            raft::config(),
            conditions(seed, 0, 300),
        );
        let deadline = DEADLINE.ticks() as i64 + run.delay;
        let completed_at = second_completed_at(&run).map_or(i64::MAX, |at| at as i64);
        assert_eq!(
            run.second_read_at.ticks() as i64,
            completed_at.min(deadline) + 1,
            "seed {seed}"
        );
        if run.delay > 0 && completed_at > DEADLINE.ticks() as i64 {
            moved += 1;
        }
    }
    assert!(moved > 0);
}

#[test]
fn runs_on_other_cluster_sizes() {
    for nodes in [3, 7] {
        for mode in MODES {
            let run =
                stale_read::run(mode, nodes, &mesh(), raft::config(), conditions(1, 0, 0)).unwrap();
            assert_eq!(run.cluster.members().len(), nodes as usize);
            assert_eq!(run.writer, NodeId::of(nodes as u32 + 1));
            assert_eq!(run.reader, NodeId::of(nodes as u32 + 2));
            assert_eq!(reads(&run).last().unwrap().stale(), mode == ReadMode::Local);
            no_violations(&run);
        }
    }
    assert_eq!(
        stale_read::run(
            ReadMode::Local,
            2,
            &mesh(),
            raft::config(),
            NetworkConditions::FIXED
        )
        .map(|_| ()),
        Err(Error::Argument(
            "raft-stale-read needs at least 3 nodes, not 2".into()
        ))
    );
    assert_eq!(
        stale_read::run(
            ReadMode::Follower,
            5,
            &mesh(),
            raft::config(),
            NetworkConditions::FIXED
        )
        .map(|_| ()),
        Err(Error::Argument(
            "raft-stale-read reads at the leader, not in mode follower".into()
        ))
    );
    assert_eq!(
        stale_read::mode("lease"),
        Err(Error::Argument(
            "The stale-read demo reads at the leader: local or read-index, not lease".into()
        ))
    );
}

#[test]
fn rendering_repeats_and_summarizes() {
    let lines = stale_read::render(
        ReadMode::Local,
        &mesh(),
        raft::config(),
        NetworkConditions::FIXED,
    )
    .unwrap();
    assert_eq!(
        lines,
        stale_read::render(
            ReadMode::Local,
            &mesh(),
            raft::config(),
            NetworkConditions::FIXED
        )
        .unwrap()
    );
    assert_eq!(
        lines.last().unwrap(),
        "# stale-read mode=local cut=n1,n7@80 second-read=134 reads=x=1@2:60-64,x=1@2:134-138:stale \
         leaders=term1:n1,term2:n2 converged=yes invariants=ok"
    );
    assert!(lines[0].contains("raft-stale-read-local"));
}
