//! Ported from Java's `HandoverScenarioTest` (R8, ADR-0019): a leader going down for maintenance, with or without a
//! transfer first. The automatic-target cases (ADR-0033) come with that milestone, and the transfer metrics in
//! experiments with the experiment runner's (ADR-0041).

use super::handover::{self, Run, Variant, MAINTENANCE_AT, RUN_AFTER};
use super::raft;
use crate::consensus::{
    transfers, RaftBody, RaftConfig, RaftNote, TransferOutcome, TransferResult,
};
use crate::core::{NodeId, SimTime};
use crate::error::Error;
use crate::experiment::{TimeMetric, Timeline};
use crate::network::{Mesh, NetworkConditions, TraceEvent};

const N1: NodeId = NodeId::of(1);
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

fn mesh() -> Mesh {
    Mesh::uniform(raft::LATENCY).unwrap()
}

fn conditions(seed: i64, jitter: i64, loss: i32) -> NetworkConditions {
    NetworkConditions::seeded(seed, jitter, loss).unwrap()
}

fn run(variant: Variant, config: RaftConfig, conditions: NetworkConditions) -> Run {
    handover::run(variant, raft::NODES, &mesh(), config, conditions).unwrap()
}

fn unavailable(run: &Run) -> i64 {
    let network = run.cluster.network();
    Timeline::of(
        network.trace(),
        &run.cluster.members(),
        network.now().ticks(),
        run.cluster.config().election_timeout_min,
    )
    .unwrap()
    .metric(TimeMetric::UnavailableTicks)
    .unwrap()
}

fn outcomes(run: &Run) -> Vec<TransferOutcome> {
    transfers(run.cluster.network().trace()).unwrap()
}

/// Ticks at which `from` sent a message whose text starts with `kind`.
fn sent(run: &Run, from: NodeId, kind: &str) -> Vec<u64> {
    run.cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Sent(time, message)
                if message.source() == from
                    && message.body().to_string().starts_with(&format!("{kind}[")) =>
            {
                Some(time.ticks())
            }
            _ => None,
        })
        .collect()
}

/// Whether n1 sent a refused client reply hinting n2 at a tick `during` accepts.
fn refused_toward_target(run: &Run, during: impl Fn(u64) -> bool) -> bool {
    run.cluster.network().trace().iter().any(|event| {
        matches!(event, TraceEvent::Sent(time, message) if during(time.ticks()) && message.source() == N1
            && matches!(message.body(), RaftBody::ClientReply { applied: false, leader_hint: Some(hint), .. } if *hint == N2))
    })
}

fn no_violations(run: &Run) {
    assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
}

#[test]
fn a_transfer_hands_over_within_one_vote_round() {
    let run = run(Variant::Transfer, raft::config(), NetworkConditions::FIXED);
    assert_eq!(run.leader, N1);
    assert_eq!(run.target, N2);
    assert_eq!(run.client, NodeId::of(6));
    assert_eq!(run.delay, 0);
    // n2 was caught up, so TimeoutNow left at t=120; n2 stood at t=122, n1 stepped down at t=124 and was crashed at
    // t=125; n2 led at t=126. Only n2's vote round was without an available leader.
    assert_eq!(
        outcomes(&run),
        vec![TransferOutcome {
            started_at: SimTime::at(120),
            leader: N1,
            term: 1,
            target: N2,
            result: TransferResult::Completed,
            ended_at: Some(SimTime::at(126)),
        }]
    );
    assert_eq!(run.crash_at, SimTime::at(125));
    assert_eq!(unavailable(&run), 4);
    assert_eq!(handover::completed(&run.cluster), 20);
    assert!(run.cluster.converged().unwrap());
    no_violations(&run);
    // The write sent at t=120 was refused with the target as hint.
    assert!(refused_toward_target(&run, |tick| tick == 122));
    // With PreVote the target still stands at once with a real vote request, and never pre-votes.
    let pre_vote = self::run(
        Variant::Transfer,
        RaftConfig {
            pre_vote: true,
            ..raft::config()
        },
        NetworkConditions::FIXED,
    );
    assert_eq!(outcomes(&pre_vote)[0].result, TransferResult::Completed);
    let mut stood = sent(&pre_vote, N2, "RequestVote");
    stood.dedup();
    assert_eq!(stood, vec![122]);
    assert_eq!(sent(&pre_vote, N2, "PreVote"), Vec::<u64>::new());
}

#[test]
fn a_crash_waits_for_an_election_timeout() {
    let run = run(Variant::Crash, raft::config(), NetworkConditions::FIXED);
    assert_eq!(run.crash_at, SimTime::at(120));
    assert_eq!(outcomes(&run), Vec::new());
    assert_eq!(unavailable(&run), 21);
    assert!(run.cluster.converged().unwrap());
    no_violations(&run);
}

#[test]
fn a_lost_target_aborts_after_the_minimum_timeout() {
    let run = run(
        Variant::LostTarget,
        raft::config(),
        NetworkConditions::FIXED,
    );
    // TimeoutNow went out at once, to a node that was already down; n1 aborted 20 ticks later.
    assert_eq!(sent(&run, N1, "TimeoutNow"), vec![120]);
    assert_eq!(outcomes(&run)[0].result, TransferResult::Aborted);
    assert_eq!(outcomes(&run)[0].ended_at, Some(SimTime::at(140)));
    assert_eq!(run.crash_at, SimTime::at(141));
    // n1 kept leading term 1 throughout (no state change until its crash), refusing the writer with the lost target
    // as hint.
    assert!(!run.cluster.network().trace().iter().any(|event| matches!(event,
        TraceEvent::Observed(time, node, RaftNote::State(_)) if *node == N1 && time.ticks() > 120 && time.ticks() < 141)));
    assert!(refused_toward_target(&run, |tick| tick > 120 && tick < 140));
    // With two servers down the three left must all agree: n4 and n5 split term 2, and n3 led term 3 at t=207.
    assert_eq!(unavailable(&run), 66);
    assert_eq!(raft::leaders(&run.cluster), "term1:n1,term3:n3");
    assert_eq!(handover::completed(&run.cluster), 20);
    assert!(run.cluster.converged().unwrap());
    no_violations(&run);
}

#[test]
fn every_variant_over_seeds_and_configurations() {
    for config in all() {
        for seed in 1..=8 {
            let conditions = conditions(seed, 1, 0);
            let transfer = run(Variant::Transfer, config, conditions);
            let crash = run(Variant::Crash, config, conditions);
            let lost = run(Variant::LostTarget, config, conditions);
            for run in [&transfer, &crash, &lost] {
                no_violations(run);
                assert_eq!(handover::completed(&run.cluster), 20);
            }
            assert_eq!(outcomes(&transfer)[0].result, TransferResult::Completed);
            assert_eq!(outcomes(&lost)[0].result, TransferResult::Aborted);
            // The abort timer bounds the wait: the crash comes one tick after the minimum timeout.
            assert_eq!(
                lost.crash_at.ticks() as i64,
                lost.delay + MAINTENANCE_AT.ticks() as i64 + config.election_timeout_min + 1
            );
        }
    }
    // With loss the transfer can abort too, and the monitors still pass.
    for seed in 1..=8 {
        let lossy = run(Variant::Transfer, raft::config(), conditions(seed, 1, 200));
        no_violations(&lossy);
        assert_eq!(outcomes(&lossy).len(), 1);
    }
}

#[test]
fn runs_on_other_cluster_sizes_and_timings() {
    for nodes in [3, 7] {
        let run = handover::run(
            Variant::Transfer,
            nodes,
            &mesh(),
            raft::config(),
            conditions(1, 0, 0),
        )
        .unwrap();
        assert_eq!(run.cluster.members().len(), nodes as usize);
        assert_eq!(run.client, NodeId::of(nodes as u32 + 1));
        assert_eq!(outcomes(&run)[0].result, TransferResult::Completed);
        no_violations(&run);
    }
    // The target is the server after the leader, wrapping around: on three servers, n3's is n1.
    let wrapped = handover::run(
        Variant::Crash,
        3,
        &mesh(),
        raft::config(),
        conditions(4, 0, 0),
    )
    .unwrap();
    assert_eq!(wrapped.target, NodeId::of(wrapped.leader.number() % 3 + 1));
    // A late leader moves the maintenance: some lossy runs had no leader at t=120.
    let mut late = 0;
    for seed in 1..=30 {
        let lossy = run(Variant::Transfer, raft::config(), conditions(seed, 0, 300));
        assert_eq!(
            outcomes(&lossy)[0].started_at.ticks() as i64,
            MAINTENANCE_AT.ticks() as i64 + lossy.delay
        );
        if lossy.delay > 0 {
            late += 1;
        }
    }
    assert!(late > 0);
    // A long timeout keeps the recovery after the crash: both are counted from the crash.
    let slow = handover::run(
        Variant::LostTarget,
        5,
        &Mesh::uniform(3).unwrap(),
        RaftConfig::new(100, 150, 30).unwrap(),
        NetworkConditions::FIXED,
    )
    .unwrap();
    assert_eq!(outcomes(&slow)[0].result, TransferResult::Aborted);
    assert_eq!(
        slow.cluster.network().now().ticks() as i64,
        slow.crash_at.ticks() as i64 + RUN_AFTER
    );
    no_violations(&slow);
    // A lost target needs five servers, so that three are left; the others need three.
    assert_eq!(Variant::ALL.map(Variant::minimum_nodes), [3, 3, 5, 3, 5, 5]);
    let two = handover::run(
        Variant::Transfer,
        2,
        &Mesh::uniform(2).unwrap(),
        raft::config(),
        NetworkConditions::FIXED,
    );
    assert!(matches!(two, Err(Error::Argument(_))));
    match handover::run(
        Variant::LostTarget,
        4,
        &Mesh::uniform(2).unwrap(),
        raft::config(),
        NetworkConditions::FIXED,
    ) {
        Err(Error::Argument(message)) => {
            assert_eq!(
                message,
                "raft-handover-lost-target needs at least 5 nodes, not 4"
            )
        }
        _ => panic!("Expected a rejected size"),
    }
    for variant in Variant::ALL {
        assert_eq!(Variant::parse(variant.label()).unwrap(), variant);
    }
    assert_eq!(Variant::LostTarget.label(), "lost-target");
    assert!(matches!(
        Variant::parse("LOST_TARGET"),
        Err(Error::Argument(_))
    ));
}

#[test]
fn rendering_repeats_and_summarizes() {
    let render = |variant| {
        handover::render(variant, &mesh(), raft::config(), NetworkConditions::FIXED).unwrap()
    };
    let lines = render(Variant::Transfer);
    assert_eq!(lines, render(Variant::Transfer));
    assert_eq!(
        lines.last().unwrap(),
        "# handover variant=transfer maintenance=n1@120 crash=n1@125 transfers=n1->n2@120:completed@126 \
         unavailable=4 writes=20/20 leaders=term1:n1,term2:n2 converged=yes invariants=ok"
    );
    assert!(lines[0].contains("raft-handover-transfer"));
    assert_eq!(
        render(Variant::Crash).last().unwrap(),
        "# handover variant=crash maintenance=n1@120 crash=n1@120 transfers=none unavailable=21 writes=20/20 \
         leaders=term1:n1,term2:n2 converged=yes invariants=ok"
    );
}

#[test]
fn automatic_targets_are_refused_until_their_milestone() {
    for variant in [Variant::Auto, Variant::DownTarget, Variant::DownAuto] {
        assert!(!variant.is_ported());
        assert!(matches!(
            handover::run(
                variant,
                raft::NODES,
                &mesh(),
                raft::config(),
                NetworkConditions::FIXED
            ),
            Err(Error::State(_))
        ));
    }
}
