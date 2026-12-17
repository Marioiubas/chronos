//! The power-loss demo (R22, ADR-0038), from Java's `PowerLossScenarioTest`: five servers on a uniform mesh of latency
//! 2 and an exactly-once writer, every server losing power at once and back 20 ticks later. The demo's command line,
//! and its fixtures, are in `tests/parity.rs`; the server's disk, one message at a time, in
//! `consensus/tests/disk.rs`.

use super::client;
use super::power_loss::{self, Run, Variant};
use super::raft;
use crate::consensus::{RaftConfig, RaftNote};
use crate::network::{Mesh, NetworkConditions, TraceEvent};
use crate::simulation::SplitMix64;

fn disk() -> RaftConfig {
    RaftConfig {
        disk_delay: power_loss::DISK,
        ..raft::config()
    }
    .checked()
    .unwrap()
}

fn later(config: RaftConfig) -> RaftConfig {
    RaftConfig {
        persist_later: true,
        ..config
    }
    .checked()
    .unwrap()
}

fn run(variant: Variant, config: RaftConfig, seed: i64) -> Run {
    let conditions = NetworkConditions::new(seed, 0, 0, 0, 0).unwrap();
    power_loss::run(
        variant,
        raft::NODES,
        &Mesh::uniform(raft::LATENCY).unwrap(),
        config,
        conditions,
    )
    .unwrap()
}

/// Each server's `DiskRestored` notes, as `t=83 n2 kept=0 lost=1 term=1 last=3`.
fn restores(run: &Run) -> Vec<String> {
    run.cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Observed(
                time,
                node,
                RaftNote::DiskRestored {
                    kept,
                    lost,
                    term,
                    last_index,
                    ..
                },
            ) => Some(format!(
                "t={} {node} kept={kept} lost={lost} term={term} last={last_index}",
                time.ticks()
            )),
            _ => None,
        })
        .collect()
}

fn strings(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

#[test]
fn answering_early_loses_a_committed_write() {
    // Seed 0, persist=later. n1 leads term 1. The client's third write reaches n1 at t=58: n1 appends it at index 4 (its
    // sync due at 62) and sends it at once; the followers append it at t=60 (their syncs due at 64) and answer at once;
    // at t=62 n1 commits and applies it, and its sync makes it durable on n1. The power fails at t=63: every follower
    // loses its one unsynced write. At t=83 they return with logs ending at index 3, three of them elect n3 for term 2
    // against n1's longer log, and n3's no-op takes index 4: applied there where x=3 had been applied (five violations),
    // and at the end x=3 is in no log and not in the leader's (two more).
    let run = run(Variant::Writes, later(disk()), 0);
    assert_eq!(run.off.ticks(), 63);
    assert_eq!(run.on.ticks(), 83);
    assert_eq!(
        restores(&run),
        strings(&[
            "t=83 n2 kept=0 lost=1 term=1 last=3",
            "t=83 n3 kept=0 lost=1 term=1 last=3",
            "t=83 n4 kept=0 lost=1 term=1 last=3",
            "t=83 n5 kept=0 lost=1 term=1 last=3"
        ])
    );
    let violations = run.cluster.violations().unwrap();
    assert_eq!(violations.len(), 7);
    assert_eq!(
        violations[0],
        "t=115 n3: applied LogEntry[term=2, command=noop] at index 4 where LogEntry[term=1, command=x=3, \
         request=n6#3] was applied before"
    );
    assert_eq!(
        violations[5],
        "applied entry 4 LogEntry[term=1, command=x=3, request=n6#3] is stored on only 0 of 5 logs"
    );
    // The client heard that x=3 succeeded (at t=64): acknowledged, then lost.
    assert_eq!(client::outcome(&run.cluster, "x=3"), "completed");
}

#[test]
fn persisting_first_loses_nothing_it_acknowledged() {
    // Seed 0, persisting first. The third write reaches n1 at t=74; n1 sends it only after its sync at 78; the followers
    // get it at 80 and answer after their syncs at 84; n1 commits and applies it at t=86. The power fails at t=87, when
    // the entry is durable on every server; nothing acknowledged is lost, and no server lost a write.
    let run = run(Variant::Writes, disk(), 0);
    assert_eq!(run.off.ticks(), 87);
    assert!(run.cluster.violations().unwrap().is_empty());
    assert!(restores(&run).iter().all(|note| note.contains(" lost=0 ")));
    assert_eq!(power_loss::lost(&run.cluster), "none");
    assert_eq!(power_loss::acknowledged(&run.cluster), 6);
}

#[test]
fn answering_early_elects_a_second_leader_of_a_term() {
    // Seed 1, persist=later. n4 is first observed leading term 1 at t=26; the power fails at t=27, before its voters'
    // syncs: n1, n2, n3, and n5 lose their term 1 and vote (two writes each), n4 keeps term 1 and its own vote and loses
    // its no-op. Back at t=47, n1 stands for term 1 again and n2, n3, and n5, back at term 0, grant it: a second leader
    // of term 1 at t=71.
    let run = run(Variant::Election, later(disk()), 1);
    assert_eq!(run.off.ticks(), 27);
    assert_eq!(
        restores(&run),
        strings(&[
            "t=47 n1 kept=0 lost=2 term=0 last=0",
            "t=47 n2 kept=0 lost=2 term=0 last=0",
            "t=47 n3 kept=0 lost=2 term=0 last=0",
            "t=47 n4 kept=0 lost=1 term=1 last=0",
            "t=47 n5 kept=0 lost=2 term=0 last=0"
        ])
    );
    assert_eq!(
        run.cluster.violations().unwrap(),
        strings(&["t=71 n1: second leader in term 1 (first: n4)"])
    );
    // Persisting first, the same seed elects n4 later (its votes wait for the syncs) and loses nothing it told.
    let first = self::run(Variant::Election, disk(), 1);
    assert!(first.cluster.violations().unwrap().is_empty());
}

#[test]
fn torn_writes_keep_the_prefix_their_draws_give() {
    // Seed 0, persist=later, torn writes: each follower keeps 0 or 1 of its one unsynced write, by the first draw of its
    // disk stream with bound 2 (n2: 1, n3: 1, n4: 0, n5: 0). x=3 survives on n1, n2, and n3, a majority, so no committed
    // entry is lost.
    for node in 2..=5 {
        let expected = if node <= 3 { 1 } else { 0 };
        assert_eq!(
            SplitMix64::stream(0, &[4, node]).next_bounded(2).unwrap(),
            expected
        );
    }
    let torn = RaftConfig {
        torn_writes: true,
        ..later(disk())
    };
    let run = run(Variant::Writes, torn, 0);
    assert_eq!(
        restores(&run),
        strings(&[
            "t=83 n2 kept=1 lost=0 term=1 last=4",
            "t=83 n3 kept=1 lost=0 term=1 last=4",
            "t=83 n4 kept=0 lost=1 term=1 last=3",
            "t=83 n5 kept=0 lost=1 term=1 last=3"
        ])
    );
    assert!(run.cluster.violations().unwrap().is_empty());
    // The summary's lost= names only the servers that lost writes.
    assert_eq!(power_loss::lost(&run.cluster), "n4:1,n5:1");
}

#[test]
fn the_command_line_takes_the_disk_options() {
    let options = |list: &[&str]| {
        raft::raft_options(
            &list
                .iter()
                .map(|option| option.to_string())
                .collect::<Vec<_>>(),
        )
    };
    let named = options(&["disk=3", "persist=later", "torn=on"]).unwrap();
    assert_eq!(named.config.disk_delay, 3);
    assert!(named.config.persist_later && named.config.torn_writes);
    assert!(named.unported.is_empty());
    assert_eq!(
        raft::name("raft-election", &named.config, &named.mesh),
        "raft-election-disk3-later-torn"
    );
    // The order does not matter; answering early or tearing without a disk does.
    assert_eq!(
        options(&["torn=on", "persist=later", "disk=3"])
            .unwrap()
            .config,
        named.config
    );
    // Named without a disk, persist= and torn= are refused, even with the defaults' values.
    for bad in [
        &["persist=later"][..],
        &["torn=on"],
        &["persist=first"],
        &["torn=off"],
        &["disk=0", "persist=first"],
        &["disk=2", "persist=soon"],
    ] {
        assert!(options(bad).is_err(), "{bad:?}");
    }
    // A lease bound after the disk keeps it.
    let leased = options(&[
        "disk=3",
        "persist=later",
        "torn=on",
        "prevote=on",
        "lease=1100",
    ])
    .unwrap();
    assert_eq!(
        (
            leased.config.disk_delay,
            leased.config.persist_later,
            leased.config.torn_writes
        ),
        (3, true, true)
    );
    assert_eq!(leased.config.lease_bound, 1100);
    // The demo keeps a disk it is given and adds its own to none.
    let two = RaftConfig {
        disk_delay: 2,
        ..raft::config()
    };
    assert_eq!(power_loss::with_disk(two).unwrap().disk_delay, 2);
    assert_eq!(power_loss::with_disk(raft::config()).unwrap().disk_delay, 4);
    assert!(Variant::parse("crash").is_err());
    // Without the options every name is as before.
    assert_eq!(
        raft::name("raft-election", &raft::config(), &Mesh::uniform(2).unwrap()),
        "raft-election"
    );
}

#[test]
fn power_loss_needs_three_servers() {
    let conditions = NetworkConditions::new(0, 0, 0, 0, 0).unwrap();
    assert!(power_loss::run(
        Variant::Writes,
        2,
        &Mesh::uniform(2).unwrap(),
        disk(),
        conditions
    )
    .is_err());
}
