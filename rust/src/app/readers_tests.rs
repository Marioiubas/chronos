//! Batched read rounds (R14, ADR-0027): reads that arrive while a probe round is outstanding wait for the next one,
//! and like every linearizable read they are never stale, with or without lost messages.

use super::raft;
use super::readers;
use crate::consensus::{RaftConfig, ReadMode, ReadOutcome, Reads};
use crate::network::{Mesh, NetworkConditions};

fn batched() -> RaftConfig {
    RaftConfig {
        batch_reads: true,
        ..raft::config()
    }
}

fn run(mode: ReadMode, config: RaftConfig, conditions: NetworkConditions) -> readers::Run {
    let mesh = Mesh::uniform(raft::LATENCY).unwrap();
    readers::run(mode, raft::NODES, &mesh, config, conditions).unwrap()
}

#[test]
fn batched_reads_complete_without_faults() {
    for mode in [ReadMode::ReadIndex, ReadMode::Follower] {
        let run = run(mode, batched(), NetworkConditions::FIXED);
        let reads = Reads::of(run.cluster.network().trace());
        assert_eq!(reads.len(), readers::READERS as usize * readers::READS);
        assert!(!reads.iter().any(ReadOutcome::stale));
        assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
    }
}

#[test]
fn batched_reads_are_never_stale_over_seeds() {
    for mode in [ReadMode::ReadIndex, ReadMode::Follower] {
        for loss in [0, 100, 300] {
            for seed in 1..=8 {
                let conditions = NetworkConditions::seeded(seed, 1, loss).unwrap();
                let run = run(mode, batched(), conditions);
                let reads = Reads::of(run.cluster.network().trace());
                assert!(
                    !reads.iter().any(ReadOutcome::stale),
                    "{mode:?} seed {seed} loss {loss}"
                );
                assert!(reads.iter().all(ReadOutcome::value_matches));
                assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
            }
        }
    }
}

/// Serializable reads (R20, ADR-0035), from Java's `RegionsScenarioTest`: a read is answered by its home at once, 4
/// ticks there and back on the home's region links, so 36 reads take 144 ticks at every distance and with every
/// leader. Some are stale, and none is a violation.
#[test]
fn serializable_reads_take_only_the_trip_home() {
    for far in [2, 4, 8] {
        let mesh = Mesh::placed(2, "abbaa", far).unwrap();
        for seed in 0..=2 {
            let conditions = NetworkConditions::seeded(seed, 0, 0).unwrap();
            let run = readers::run(
                ReadMode::Serializable,
                raft::NODES,
                &mesh,
                raft::config(),
                conditions,
            )
            .unwrap();
            let reads = Reads::of(run.cluster.network().trace());
            assert_eq!(144, reads.iter().map(ReadOutcome::ticks).sum::<i64>());
            assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
        }
    }
    let mesh = Mesh::placed(2, "abbaa", 8).unwrap();
    let run = readers::run(
        ReadMode::Serializable,
        raft::NODES,
        &mesh,
        raft::config(),
        NetworkConditions::FIXED,
    )
    .unwrap();
    assert!(Reads::of(run.cluster.network().trace())
        .iter()
        .any(ReadOutcome::stale));
}
