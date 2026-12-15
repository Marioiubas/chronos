//! Ported from Java's `MembershipScenarioTest` (R10, ADR-0021): a spare added, a follower removed, and a leader
//! removing itself. The membership metrics in experiments come with the experiment runner (ADR-0041), and the
//! add-ahead, replace, and replace-joint cases with joint consensus and catching up ahead (ADR-0032).

use super::membership::{self, Run, Variant};
use super::raft;
use crate::consensus::{
    Membership, MembershipChange, RaftBody, RaftCluster, RaftConfig, RaftNote, Role,
};
use crate::core::{NodeId, SimTime};
use crate::error::Error;
use crate::network::{Mesh, NetworkConditions, Topology, TraceEvent};
use std::collections::BTreeMap;

const N1: NodeId = NodeId::of(1);
const N2: NodeId = NodeId::of(2);
const N3: NodeId = NodeId::of(3);
const N4: NodeId = NodeId::of(4);
const N5: NodeId = NodeId::of(5);

fn mesh() -> Mesh {
    Mesh::uniform(raft::LATENCY).unwrap()
}

fn leased() -> RaftConfig {
    RaftConfig {
        vote_lease: true,
        ..raft::config()
    }
}

fn run(variant: Variant, config: RaftConfig, conditions: NetworkConditions) -> Run {
    membership::run(variant, raft::NODES, &mesh(), config, conditions).unwrap()
}

fn last_line(variant: Variant, config: RaftConfig) -> String {
    membership::render(variant, &mesh(), config, NetworkConditions::FIXED)
        .unwrap()
        .pop()
        .unwrap()
}

/// Roles `node` was observed in from tick `from` on.
fn roles_of(cluster: &RaftCluster, node: NodeId, from: u64) -> Vec<Role> {
    cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Observed(time, at, RaftNote::State(state))
                if time.ticks() >= from && *at == node =>
            {
                Some(state.role)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_spare_is_caught_up_and_added() {
    let run = run(Variant::Add, raft::config(), NetworkConditions::FIXED);
    let cluster = &run.cluster;
    assert_eq!(run.leader, N1);
    assert_eq!(run.change, MembershipChange::AddServer(N5));
    assert_eq!(run.at, SimTime::at(60));
    assert_eq!(*cluster.bootstrap(), Membership::of([N1, N2, N3, N4]));
    // n5 stood for nothing before it was a member, and follows from then on.
    let mut roles = roles_of(cluster, N5, 0);
    roles.dedup();
    assert_eq!(roles, vec![Role::Follower]);
    let everyone = Membership::of(cluster.members());
    assert_eq!(cluster.committed_membership(), everyone);
    assert_eq!(*cluster.node(N5).unwrap().membership(), everyone);
    assert_eq!(
        cluster.node(N1).unwrap().log(),
        cluster.node(N5).unwrap().log()
    );
    assert!(cluster.converged().unwrap());
    assert_eq!(cluster.violations().unwrap(), Vec::<String>::new());
    // One change, committed 8 ticks after it started.
    assert_eq!(
        membership::changes(cluster).unwrap(),
        "n1:add-n5@60:committed@68"
    );
}

#[test]
fn a_removed_server_disrupts_unless_the_lease_or_pre_vote_stops_it() {
    // n2 is removed before it receives the new configuration, so it keeps standing, in ever higher terms.
    let plain = membership::render(
        Variant::Remove,
        &mesh(),
        raft::config(),
        NetworkConditions::FIXED,
    )
    .unwrap();
    assert_eq!(
        plain.last().unwrap(),
        "# membership variant=remove request=remove-n2@60 changes=n1:remove-n2@60:committed@64 \
         membership=n1,n3,n4,n5 unavailable=92 final-term=10 writes=24/30 \
         leaders=term1:n1,term3:n4,term5:n1,term7:n3,term9:n5 converged=no invariants=ok"
    );
    // The lease keeps its terms from reaching the members; PreVote keeps it from raising its term at all.
    assert_eq!(
        last_line(Variant::Remove, leased()),
        "# membership variant=remove request=remove-n2@60 changes=n1:remove-n2@60:committed@64 \
         membership=n1,n3,n4,n5 unavailable=0 final-term=10 writes=30/30 leaders=term1:n1 converged=yes \
         invariants=ok"
    );
    let pre_vote = RaftConfig {
        pre_vote: true,
        ..raft::config()
    };
    assert_eq!(
        last_line(Variant::Remove, pre_vote),
        "# membership variant=remove request=remove-n2@60 changes=n1:remove-n2@60:committed@64 \
         membership=n1,n3,n4,n5 unavailable=0 final-term=1 writes=30/30 leaders=term1:n1 converged=yes \
         invariants=ok"
    );
    assert!(plain[0].contains("scenario=raft-membership-remove "));
    let with_lease =
        membership::render(Variant::Remove, &mesh(), leased(), NetworkConditions::FIXED).unwrap();
    assert!(with_lease[0].contains("scenario=raft-membership-remove-leasevote "));
    // The removed server's log stops where it was cut off: it never learns that it was removed.
    let run = run(Variant::Remove, leased(), NetworkConditions::FIXED);
    assert_eq!(run.change, MembershipChange::RemoveServer(N2));
    let removed = run.cluster.node(N2).unwrap();
    assert_eq!(removed.log().len(), 3);
    assert!(removed.membership().contains(N2));
}

#[test]
fn the_leader_removes_itself_and_never_stands_again() {
    let run = run(
        Variant::RemoveLeader,
        raft::config(),
        NetworkConditions::FIXED,
    );
    let cluster = &run.cluster;
    assert_eq!(run.change, MembershipChange::RemoveServer(N1));
    // From its removal's commit at t=64, n1 only follows.
    assert_eq!(roles_of(cluster, N1, 64), vec![Role::Follower]);
    assert_eq!(
        cluster.committed_membership(),
        Membership::of([N2, N3, N4, N5])
    );
    assert_eq!(cluster.current_leader(), Some(N4));
    assert!(cluster.converged().unwrap());
    assert_eq!(
        last_line(Variant::RemoveLeader, raft::config()),
        "# membership variant=remove-leader request=remove-n1@60 changes=n1:remove-n1@60:committed@64 \
         membership=n2,n3,n4,n5 unavailable=28 final-term=2 writes=30/30 leaders=term1:n1,term2:n4 \
         converged=yes invariants=ok"
    );
}

#[test]
fn every_ported_variant_over_seeds_and_configurations() {
    // Safety in every configuration under jitter and loss; liveness is not claimed, so no counts here.
    let core = raft::config();
    let mut configs = Vec::new();
    for (pre_vote, check_quorum, vote_lease) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, false),
        (false, false, true),
        (true, false, true),
    ] {
        for snapshot_threshold in [0, 4] {
            configs.push(RaftConfig {
                pre_vote,
                check_quorum,
                vote_lease,
                snapshot_threshold,
                ..core
            });
        }
    }
    for variant in Variant::ALL
        .into_iter()
        .filter(|variant| variant.is_ported())
    {
        for &config in &configs {
            for seed in 1..=3 {
                let conditions = NetworkConditions::seeded(seed, 2, 100).unwrap();
                let run = run(variant, config, conditions);
                assert_eq!(
                    run.cluster.violations().unwrap(),
                    Vec::<String>::new(),
                    "{} {config:?} seed={seed}",
                    variant.label()
                );
            }
        }
    }
}

#[test]
fn runs_on_other_cluster_sizes_and_parses_its_variants() {
    let timing = RaftConfig::new(30, 50, 12).unwrap();
    let three = Mesh::uniform(3).unwrap();
    for variant in Variant::ALL {
        if variant.is_ported() {
            for nodes in [3, 7] {
                let run = membership::run(variant, nodes, &three, timing, NetworkConditions::FIXED)
                    .unwrap();
                assert_eq!(run.cluster.members().len(), nodes as usize);
                assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
                assert!(membership::changes(&run.cluster)
                    .unwrap()
                    .contains(":committed@"));
            }
        } else {
            // Joint consensus and catching up ahead come with ADR-0032's milestone.
            assert!(matches!(
                membership::run(variant, 5, &three, timing, NetworkConditions::FIXED),
                Err(Error::State(_))
            ));
        }
        assert!(matches!(
            membership::run(variant, 2, &three, timing, NetworkConditions::FIXED),
            Err(Error::Argument(_))
        ));
        assert_eq!(Variant::parse(variant.label()).unwrap(), variant);
    }
    assert_eq!(Variant::RemoveLeader.label(), "remove-leader");
    assert!(matches!(Variant::parse("swap"), Err(Error::Argument(_))));
    assert_eq!(membership::label(MembershipChange::AddServer(N4)), "add-n4");
    assert_eq!(
        membership::label(MembershipChange::RemoveServer(N2)),
        "remove-n2"
    );
}

#[test]
fn changes_list_refusals_and_aborts() {
    // n3 is a spare that is down: a follower refuses to add it, and the leader's attempt times out.
    let mut cluster = RaftCluster::with_spares(
        Topology::full_mesh(3, 2).unwrap(),
        raft::config(),
        NetworkConditions::FIXED,
        BTreeMap::new(),
        &[N3],
    )
    .unwrap();
    cluster
        .network_mut()
        .run_until(SimTime::at(100), 100_000)
        .unwrap();
    let leader = cluster.current_leader().unwrap();
    let follower = if leader == N1 { N2 } else { N1 };
    let add = RaftBody::Change(MembershipChange::AddServer(N3));
    let network = cluster.network_mut();
    network.schedule_crash(SimTime::at(100), N3).unwrap();
    network
        .schedule_input(SimTime::at(100), follower, add.clone())
        .unwrap();
    network
        .schedule_input(SimTime::at(101), leader, add.clone())
        .unwrap();
    assert_eq!(membership::changes(&cluster).unwrap(), "none");
    cluster
        .network_mut()
        .run_until(SimTime::at(150), 100_000)
        .unwrap();
    assert_eq!(
        membership::changes(&cluster).unwrap(),
        format!(
            "{follower}:add-n3:rejected-not-leader@100,{leader}:add-n3@101:aborted-timeout@121"
        )
    );
    // A change still open when the run ends shows only its start.
    let network = cluster.network_mut();
    network.schedule_recover(SimTime::at(150), N3).unwrap();
    network
        .schedule_input(SimTime::at(151), leader, add)
        .unwrap();
    network.run_until(SimTime::at(151), 100_000).unwrap();
    assert!(membership::changes(&cluster)
        .unwrap()
        .ends_with(&format!(",{leader}:add-n3@151")));
}
