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
