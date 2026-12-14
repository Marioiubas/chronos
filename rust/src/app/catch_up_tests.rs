//! Ported from Java's `CatchUpScenarioTest` (R9, ADR-0020): a server that falls far behind, caught up with the
//! missed entries or with the leader's snapshot. The metrics Java reads through `RunMetrics` are counted here as the
//! demo counts them (snapshots sent and installed from the trace); the experiment runner comes later (ADR-0041).

use super::catch_up::{self, command, entries_sent, max_log, snapshots_taken, Run};
use super::{handover, raft};
use crate::consensus::{RaftBody, RaftConfig, RaftNote};
use crate::core::{NodeId, SimTime};
use crate::error::Error;
use crate::network::{Mesh, NetworkConditions, TraceEvent};

const N2: NodeId = NodeId::of(2);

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

fn with_threshold(config: RaftConfig, threshold: i32) -> RaftConfig {
    RaftConfig {
        snapshot_threshold: threshold,
        ..config
    }
    .checked()
    .unwrap()
}

fn compacting() -> RaftConfig {
    with_threshold(raft::config(), 8)
}

fn mesh(latency: i64) -> Mesh {
    Mesh::uniform(latency).unwrap()
}

fn run(config: RaftConfig, conditions: NetworkConditions) -> Run {
    catch_up::run(raft::NODES, &mesh(raft::LATENCY), config, conditions).unwrap()
}

/// Indexes `node` applied from tick `from` on, in trace order.
fn applied_by(run: &Run, node: NodeId, from: u64) -> Vec<i64> {
    run.cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Observed(time, at, RaftNote::Applied { index, .. })
                if time.ticks() >= from && *at == node =>
            {
                Some(*index)
            }
            _ => None,
        })
        .collect()
}

/// Java's SNAPSHOTS_TAKEN, SNAPSHOTS_SENT, SNAPSHOTS_INSTALLED, ENTRIES_SENT, and MAX_LOG.
fn metrics(run: &Run) -> Vec<usize> {
    let trace = run.cluster.network().trace();
    let sent = trace
        .iter()
        .filter(|event| {
            matches!(event, TraceEvent::Sent(_, message)
                if matches!(message.body(), RaftBody::InstallSnapshot { .. }))
        })
        .count();
    let installed = trace
        .iter()
        .filter(|event| {
            matches!(
                event,
                TraceEvent::Observed(_, _, RaftNote::SnapshotInstalled { .. })
            )
        })
        .count();
    vec![
        snapshots_taken(&run.cluster),
        sent,
        installed,
        entries_sent(&run.cluster),
        max_log(&run.cluster),
    ]
}

#[test]
fn without_snapshots_the_missed_entries_are_resent() {
    let run = run(raft::config(), NetworkConditions::FIXED);
    assert_eq!(run.leader, NodeId::of(1));
    assert_eq!(run.crashed, N2);
    assert_eq!(run.crash_at, SimTime::at(60));
    // n2 stored three entries before its crash and applies all 37 again after recovering at t=300.
    let applied = applied_by(&run, N2, 300);
    assert_eq!(applied.len(), 37);
    assert_eq!(applied[0], 1);
    assert!(run.cluster.converged().unwrap());
    assert!(run.cluster.violations().unwrap().is_empty());
    assert_eq!(handover::completed(&run.cluster), 36);
    // Hand-checked: no snapshot, 881 entries carried (most to n2 while it was down), and full logs.
    assert_eq!(metrics(&run), vec![0, 0, 0, 881, 37]);
}

#[test]
fn with_snapshots_one_install_replaces_them() {
    let run = run(compacting(), NetworkConditions::FIXED);
    // The same schedule: n2 recovers at t=300, and the snapshot the leader sent at t=299 arrives at t=301.
    assert_eq!(run.crashed, N2);
    let installs: Vec<String> = run
        .cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Observed(time, node, note @ RaftNote::SnapshotInstalled { .. }) => {
                Some(format!("t={} {node} {note}", time.ticks()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        installs,
        vec!["t=301 n2 SnapshotInstalled[index=24, term=1]"]
    );
    // It never applies what the snapshot covers.
    let applied = applied_by(&run, N2, 300);
    assert_eq!(applied[0], 25);
    assert_eq!(applied.len(), 13);
    // Every server keeps the same four keys, from its own snapshot at 32 and the five entries after it.
    for member in run.cluster.members() {
        let node = run.cluster.node(member).unwrap();
        assert_eq!(node.snapshot_index(), 32);
        assert_eq!(node.log().len(), 5);
        assert_eq!(node.executed_count(), 37);
    }
    assert_eq!(
        run.cluster
            .node(N2)
            .unwrap()
            .snapshot()
            .unwrap()
            .values()
            .len(),
        4
    );
    assert!(run.cluster.converged().unwrap());
    assert!(run.cluster.violations().unwrap().is_empty());
    assert_eq!(handover::completed(&run.cluster), 36);
    // Hand-checked: four snapshots on each server but n2, which took one; 45 InstallSnapshots, all to n2 from
    // t=107 to t=302 (one per heartbeat or new write while it lagged); 282 entries carried; logs of five.
    assert_eq!(metrics(&run), vec![17, 45, 1, 282, 5]);
}

#[test]
fn every_threshold_over_seeds_and_configurations() {
    for config in all() {
        for threshold in [0, 1, 8] {
            for seed in 1..=6 {
                for (jitter, loss) in [(0, 0), (2, 100)] {
                    let conditions = NetworkConditions::seeded(seed, jitter, loss).unwrap();
                    let run = run(with_threshold(config, threshold), conditions);
                    assert!(
                        run.cluster.violations().unwrap().is_empty(),
                        "{config:?} threshold={threshold} seed={seed} loss={loss}"
                    );
                    if loss == 0 {
                        assert!(run.cluster.converged().unwrap());
                        assert_eq!(handover::completed(&run.cluster), 36);
                    }
                }
            }
        }
    }
}

#[test]
fn runs_on_other_cluster_sizes_and_timings() {
    let timing = RaftConfig::new(30, 50, 10).unwrap();
    let three = catch_up::run(
        3,
        &mesh(3),
        with_threshold(timing, 4),
        NetworkConditions::FIXED,
    )
    .unwrap();
    assert_eq!(three.cluster.members().len(), 3);
    assert_eq!(three.client, NodeId::of(4));
    assert!(three.cluster.violations().unwrap().is_empty());
    // At latency 3 a write takes longer than the ten ticks between writes, so the writer is still behind at the
    // end, with or without snapshots; compaction changes where the logs start, not how far they reach.
    let uncompacted = catch_up::run(3, &mesh(3), timing, NetworkConditions::FIXED).unwrap();
    for member in three.cluster.members() {
        let compacted = three.cluster.node(member).unwrap();
        let plain = uncompacted.cluster.node(member).unwrap();
        assert_eq!(plain.last_index(), compacted.last_index());
        assert_eq!(plain.applied_index(), compacted.applied_index());
    }
    assert_eq!(
        three.cluster.node(three.crashed).unwrap().snapshot_index(),
        32
    );
    let seven = catch_up::run(
        7,
        &mesh(2),
        with_threshold(raft::config(), 4),
        NetworkConditions::FIXED,
    )
    .unwrap();
    assert_eq!(seven.cluster.members().len(), 7);
    assert!(seven.cluster.converged().unwrap());
    // Two servers cannot lose one and keep a majority.
    assert_eq!(
        catch_up::run(2, &mesh(2), raft::config(), NetworkConditions::FIXED).err(),
        Some(Error::Argument(
            "raft-catch-up needs at least 3 nodes, not 2".to_string()
        ))
    );
}

#[test]
fn rendering_repeats_and_summarizes() {
    assert_eq!(
        (0..5).map(command).collect::<Vec<_>>(),
        vec!["a=1", "b=2", "c=3", "d=4", "a=5"]
    );
    let render =
        |config| catch_up::render(&mesh(raft::LATENCY), config, NetworkConditions::FIXED).unwrap();
    let first = render(compacting());
    assert_eq!(first, render(compacting()));
    assert!(first[0].contains(" scenario=raft-catch-up-snapshot8 nodes=6 "));
    assert_eq!(
        first.last().unwrap(),
        "# catch-up leader=n1 crash=n2@60 recover=n2@300 snapshots-taken=17 installed=n2@301:24 entries-sent=282 \
         max-log=5 writes=36/36 leaders=term1:n1 converged=yes invariants=ok"
    );
    assert!(first.contains(
        &"# node n2 up term=1 role=FOLLOWER commit=37 applied=37 snapshot=Snapshot[index=32, term=1, values={a=29, \
          b=30, c=31, d=28}, sessions={n6:1-31}, executed=32] log=1:d=32,1:a=33,1:b=34,1:c=35,1:d=36"
            .to_string()
    ));
    let plain = render(RaftConfig {
        pre_vote: true,
        ..raft::config()
    });
    assert!(plain[0].contains(" scenario=raft-catch-up-prevote nodes=6 "));
    assert!(plain
        .last()
        .unwrap()
        .contains(" snapshots-taken=0 installed=none "));
    assert!(!plain
        .iter()
        .any(|line| line.starts_with("# node") && line.contains("snapshot=")));
}
