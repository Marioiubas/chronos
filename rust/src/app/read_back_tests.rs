//! Reads that follow what a client has seen (R21, ADR-0036), from Java's `ReadBackScenarioTest` and the property of
//! `SeenTest`. Four clients, n6 to n9, each write their own key and read it back six times; on servers in regions
//! abbaa (n1, n4, n5 in a; n2, n3 in b) each client sits with its home. A read at the leader from a client `d` ticks
//! away takes `2d` plus the leader's round to its nearest majority: with a leader in a, `24f + 144` read ticks in all;
//! with one in b, `72f + 48`. A serializable read is answered by its home at once, 4 ticks, unless the home has not
//! applied what its client has seen. The command line's handling of `seen=` is in `tests/parity.rs`.

use super::raft;
use super::read_back::{self, Run};
use crate::consensus::{
    is_read, ClientPolicy, Mode, RaftBody, RaftClient, RaftCluster, RaftConfig, RaftNote, ReadMode,
    ReadOutcome, Reads,
};
use crate::core::{NodeId, SimTime};
use crate::network::{trace_format, Mesh, NetworkConditions, Topology, TraceEvent};
use std::collections::BTreeMap;

const FIXED: NetworkConditions = NetworkConditions::FIXED;

fn far(ticks: i64) -> Mesh {
    Mesh::placed(2, "abbaa", ticks).unwrap()
}

fn uniform() -> Mesh {
    Mesh::uniform(2).unwrap()
}

fn run(mode: ReadMode, seen: bool, mesh: &Mesh, conditions: NetworkConditions) -> Run {
    read_back::run(mode, seen, raft::NODES, mesh, raft::config(), conditions).unwrap()
}

fn reads(run: &Run) -> Vec<ReadOutcome> {
    Reads::of(run.cluster.network().trace())
}

fn read_ticks(run: &Run) -> i64 {
    reads(run).iter().map(ReadOutcome::ticks).sum()
}

fn missed(run: &Run) -> usize {
    reads(run)
        .iter()
        .filter(|read| read.missed_own_write())
        .count()
}

fn lines(run: &Run) -> Vec<String> {
    run.cluster
        .network()
        .trace()
        .iter()
        .map(trace_format::line)
        .collect()
}

/// The first leader, as the trace's first leader note names it.
fn first_leader(run: &Run) -> NodeId {
    run.cluster
        .network()
        .trace()
        .iter()
        .find_map(|event| match event {
            TraceEvent::Observed(_, node, RaftNote::State(state))
                if state.leader == Some(*node) =>
            {
                Some(*node)
            }
            _ => None,
        })
        .unwrap()
}

#[test]
fn reads_at_the_leader_cost_the_trip_to_it_and_its_round() {
    assert_eq!(
        192,
        read_ticks(&run(ReadMode::ReadIndex, false, &uniform(), FIXED))
    );
    for f in [2, 4, 8] {
        let run = run(ReadMode::ReadIndex, false, &far(f), FIXED);
        assert_eq!(NodeId::of(1), first_leader(&run));
        assert_eq!(24 * f + 144, read_ticks(&run));
        assert_eq!(24, reads(&run).len());
        assert_eq!(0, missed(&run));
    }
    // Seed 10 at far 8: n3 leads, in b: 72f + 48.
    let b = run(
        ReadMode::ReadIndex,
        false,
        &far(8),
        NetworkConditions::seeded(10, 0, 0).unwrap(),
    );
    assert_eq!(NodeId::of(3), first_leader(&b));
    assert_eq!(72 * 8 + 48, read_ticks(&b));
}

#[test]
fn serializable_reads_miss_their_clients_own_writes() {
    // At far 8, seed 0, the first: n9's write d=2 runs at index 7 at t=58 and n9 hears of it at t=60; its read reaches
    // its home n4 at t=62, before n1's next heartbeat (t=63) has told n4 the commit, so n4 answers d=1 from index 5.
    let uniform = run(ReadMode::Serializable, false, &uniform(), FIXED);
    assert_eq!(96, read_ticks(&uniform));
    assert_eq!(3, missed(&uniform));
    let placed = run(ReadMode::Serializable, false, &far(8), FIXED);
    assert_eq!(96, read_ticks(&placed));
    assert_eq!(5, missed(&placed));
    assert!(placed.cluster.violations().unwrap().is_empty());
    let lines = lines(&placed);
    assert!(lines.contains(
        &"t=58 NOTE n1 EntryApplied[index=7, term=1, command=d=2, request=n9#3, duplicate=false]"
            .to_string()
    ));
    assert!(lines.contains(&"t=60 NOTE n9 CommandCompleted[command=d=2, attempts=1]".to_string()));
    assert!(lines.iter().any(|line| line.starts_with("t=62 SENT ")
        && line.ends_with(
            " n4->n9 QueryReply[sequence=4, answered=true, value=1, index=5, leaderHint=n1]"
        )));
}

#[test]
fn seen_reads_wait_at_home_for_their_clients_own_writes() {
    // Identical up to t=62, where n4 holds n9's read (seen 7, applied 5); the heartbeat n1 sends at t=63 with commit 7
    // reaches n4 at t=65, which answers d=2 from index 7 (at n9 at t=67): 7 ticks instead of 4. Two more reads are
    // held at t=182, each for one tick: 96 + 3 + 1 + 1 = 101 read ticks, and no read misses its client's write.
    let run = run(ReadMode::Serializable, true, &far(8), FIXED);
    let held: Vec<String> = run
        .cluster
        .network()
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Observed(time, node, note @ RaftNote::QueryHeld { .. }) => {
                Some(format!("t={} {node} {note}", time.ticks()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        vec![
            "t=62 n4 QueryHeld[client=n9, sequence=4, mode=SERIALIZABLE, seen=7, applied=5]",
            "t=182 n2 QueryHeld[client=n7, sequence=12, mode=SERIALIZABLE, seen=24, applied=23]",
            "t=182 n3 QueryHeld[client=n8, sequence=12, mode=SERIALIZABLE, seen=25, applied=23]",
        ],
        held
    );
    assert!(lines(&run).contains(
        &"t=67 NOTE n9 QueryAnswered[key=d, value=2, index=7, mode=SERIALIZABLE, invokedAt=60, attempts=1]"
            .to_string()
    ));
    assert_eq!(101, read_ticks(&run));
    assert_eq!(3, read_back::held_reads(&run.cluster));
    assert_eq!(0, missed(&run));
    assert!(run.cluster.violations().unwrap().is_empty());
    let uniform = run_uniform_seen();
    assert_eq!(3, read_back::held_reads(&uniform.cluster));
    assert_eq!(0, missed(&uniform));
}

fn run_uniform_seen() -> Run {
    run(ReadMode::Serializable, true, &uniform(), FIXED)
}

/// A trace line as a client that does not track what it has seen would have it: no `, seen=N`, and no
/// `, index=N` in a ClientReply.
fn without_seen(line: &str) -> String {
    let mut text = strip(line, ", seen=");
    if let Some(start) = text.find("ClientReply[") {
        let (head, tail) = text.split_at(start);
        text = format!("{head}{}", strip(tail, ", index="));
    }
    text
}

/// `text` without every `marker` followed by digits.
fn strip(text: &str, marker: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(marker) {
        let after = &rest[at + marker.len()..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        out.push_str(&rest[..at]);
        if digits == 0 {
            out.push_str(marker);
        }
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}

#[test]
fn the_linearizable_modes_run_the_same_with_or_without_seen() {
    // A read-index read gets an index at least as high as anything its client has seen, so tracking holds nothing:
    // the runs are the same, event for event, but for the seen and index fields in the messages.
    for mode in [ReadMode::ReadIndex, ReadMode::Follower] {
        for mesh in [uniform(), far(8)] {
            for conditions in [FIXED, NetworkConditions::seeded(5, 1, 50).unwrap()] {
                let plain = run(mode, false, &mesh, conditions);
                let seen = run(mode, true, &mesh, conditions);
                let stripped: Vec<String> =
                    lines(&seen).iter().map(|line| without_seen(line)).collect();
                assert_eq!(lines(&plain), stripped);
                assert_eq!(0, read_back::held_reads(&seen.cluster));
            }
        }
    }
    assert_eq!(
        "ClientReply[sequence=2, applied=true, leaderHint=n1] ClientQuery[sequence=3, key=a, mode=LOCAL]",
        without_seen(
            "ClientReply[sequence=2, applied=true, leaderHint=n1, index=7] ClientQuery[sequence=3, key=a, mode=LOCAL, seen=12]"
        )
    );
}

#[test]
fn a_deposed_leader_serves_a_tracked_local_read_by_read_index() {
    // Five servers, latency 2, seed 0, and one tracking client n6 reading a in local mode after writing a=1. Once n6
    // has seen a=1's success (index 2), the leader n1 is cut off alone (t=41); n5 leads term 2 and answers n6's read
    // from index 3, its no-op (t=93), so n6 has seen 3 while n1, still leading term 1, has applied 2. Then n6 is cut
    // off with n1 (t=93). Each of its reads that reaches n1 (t=115, 215, 315, 415, 515) is not answered from index 2
    // but served by ReadIndex, whose round nobody can confirm: QueryHeld, no answer, no violation.
    let servers: Vec<NodeId> = (1..=5).map(NodeId::of).collect();
    let reader = NodeId::of(6);
    let mut operations = vec!["a=1"];
    operations.extend(["?a"; 80]);
    let policy = ClientPolicy::of(Mode::ExactlyOnce, 1, 20)
        .unwrap()
        .with_reads(ReadMode::Local)
        .unwrap()
        .with_seen(true)
        .unwrap();
    let client = RaftClient::new(&servers, &operations, policy).unwrap();
    let mut cluster = RaftCluster::with_clients(
        Topology::full_mesh(6, 2).unwrap(),
        raft::config(),
        FIXED,
        BTreeMap::from([(reader, client)]),
    )
    .unwrap();
    let mut phase = 0;
    for tick in 1..=600 {
        cluster
            .network_mut()
            .run_until(SimTime::at(tick), 1_000_000)
            .unwrap();
        let seen = cluster.clients()[&reader].seen();
        if phase == 0 && seen > 0 {
            cluster
                .network_mut()
                .schedule_partition(SimTime::at(tick), &[NodeId::of(1)])
                .unwrap();
            assert_eq!(41, tick);
            phase = 1;
        } else if phase == 1 && seen > cluster.node(NodeId::of(1)).unwrap().applied_index() {
            cluster
                .network_mut()
                .schedule_partition(SimTime::at(tick), &[NodeId::of(1), reader])
                .unwrap();
            assert_eq!(93, tick);
            assert_eq!(3, seen);
            phase = 2;
        }
    }
    let held: Vec<String> = cluster
        .network()
        .trace()
        .iter()
        .filter(|event| {
            matches!(
                event,
                TraceEvent::Observed(_, _, RaftNote::QueryHeld { .. })
            )
        })
        .map(trace_format::line)
        .collect();
    let expected: Vec<String> = [115, 215, 315, 415, 515]
        .iter()
        .map(|tick| {
            format!(
                "t={tick} NOTE n1 QueryHeld[client=n6, sequence={}, mode=LOCAL, seen=3, applied=2]",
                8 + (tick - 115) / 20
            )
        })
        .collect();
    assert_eq!(expected, held);
    assert!(!cluster.network().trace().iter().any(|event| matches!(
        event,
        TraceEvent::Sent(_, message)
            if message.source() == NodeId::of(1)
                && matches!(message.body(), RaftBody::QueryReply { answered: true, .. })
    )));
    assert!(cluster.violations().unwrap().is_empty());
    assert_eq!(5, read_back::held_reads(&cluster));
}

/// From Java's `SeenTest`: five servers in regions abbaa, near 1 and far 6. Five tracking clients, n6 to n10, one per
/// read mode (local or lease, read-index, follower at n3, serializable at n4 with FIFO order and a window of 3, and
/// serializable at n5), each writing its own key ten times and reading it after each write, and an extra writer n11
/// that tracks nothing. n4 is down from t=100 to t=104; at t=180 the leader of that tick is cut off with n2 and n7
/// until t=260. Over seeds, jitter, and loss in five configurations: no tracking client's read missed its own
/// acknowledged write or went back, the FIFO client's reads see every write it issued before its latest
/// acknowledged one, and some reads were held.
#[test]
fn tracking_clients_never_miss_what_they_saw_under_faults() {
    let servers: Vec<NodeId> = (1..=5).map(NodeId::of).collect();
    let base_config = raft::config();
    let configs = [
        base_config,
        RaftConfig {
            pre_vote: true,
            ..base_config
        },
        RaftConfig {
            check_quorum: true,
            ..base_config
        },
        RaftConfig {
            pre_vote: true,
            check_quorum: true,
            ..base_config
        },
        RaftConfig {
            pre_vote: true,
            lease_bound: 1100,
            ..base_config
        },
    ];
    let mut held = 0;
    for config in configs {
        let config = config.checked().unwrap();
        for seed in 1..=4i64 {
            let loss = if seed % 2 == 0 { 100 } else { 0 };
            let drift = if config.lease_bound > 0 { 300 } else { 0 };
            let conditions = NetworkConditions::new(seed, seed % 3, loss, drift, 0).unwrap();
            let first = if config.lease_bound > 0 {
                ReadMode::Lease
            } else {
                ReadMode::Local
            };
            let base = ClientPolicy::of(Mode::ExactlyOnce, 30, 40)
                .unwrap()
                .with_seen(true)
                .unwrap();
            let policies = [
                base.with_reads(first).unwrap(),
                base,
                base.reading_at(NodeId::of(3)).unwrap(),
                base.reading_at_in(NodeId::of(4), ReadMode::Serializable)
                    .unwrap()
                    .with_window(3)
                    .unwrap()
                    .with_fifo(true)
                    .unwrap(),
                base.reading_at_in(NodeId::of(5), ReadMode::Serializable)
                    .unwrap(),
            ];
            let mut clients = BTreeMap::new();
            for (i, policy) in policies.into_iter().enumerate() {
                let operations: Vec<String> = (1..=10)
                    .flat_map(|write| [format!("k{i}={write}"), format!("?k{i}")])
                    .collect();
                let operations: Vec<&str> = operations.iter().map(String::as_str).collect();
                clients.insert(
                    NodeId::of(6 + i as u32),
                    RaftClient::new(&servers, &operations, policy).unwrap(),
                );
            }
            let writes: Vec<String> = (1..=10).map(|write| format!("y={write}")).collect();
            let writes: Vec<&str> = writes.iter().map(String::as_str).collect();
            clients.insert(
                NodeId::of(11),
                RaftClient::new(
                    &servers,
                    &writes,
                    ClientPolicy::of(Mode::ExactlyOnce, 30, 40).unwrap(),
                )
                .unwrap(),
            );
            let fifo_operations = clients[&NodeId::of(9)].operations().to_vec();
            let mut cluster = RaftCluster::with_clients(
                Mesh::placed(1, "abbaa", 6)
                    .unwrap()
                    .topology(11, 5)
                    .unwrap(),
                config,
                conditions,
                clients,
            )
            .unwrap();
            let network = cluster.network_mut();
            network
                .schedule_crash(SimTime::at(100), NodeId::of(4))
                .unwrap();
            network
                .schedule_recover(SimTime::at(104), NodeId::of(4))
                .unwrap();
            network.run_until(SimTime::at(180), 200_000).unwrap();
            let leader = cluster.current_leader().unwrap_or(NodeId::of(1));
            let mut side = vec![leader, NodeId::of(2), NodeId::of(7)];
            side.sort();
            side.dedup();
            let network = cluster.network_mut();
            network.schedule_partition(SimTime::at(180), &side).unwrap();
            network.schedule_heal(SimTime::at(260)).unwrap();
            network.run_until(SimTime::at(700), 200_000).unwrap();
            // Drift 300 breaks a bound of 1100 at will, so a lease read may be stale (ADR-0024, ADR-0029): the
            // monitor may report that, and only that, for the lease reader n6.
            let violations: Vec<String> = cluster
                .violations()
                .unwrap()
                .into_iter()
                .filter(|violation| {
                    !(config.lease_bound > 0 && violation.contains(" n6: linearizable read of "))
                })
                .collect();
            assert!(
                violations.is_empty(),
                "{config:?} seed {seed}: {violations:?}"
            );
            let trace = cluster.network().trace();
            let reads = Reads::of(trace);
            assert!(reads.iter().all(ReadOutcome::value_matches));
            assert!(!reads
                .iter()
                .any(|read| read.missed_own_write() || read.went_backward()));
            if loss == 0 {
                assert_eq!(50, reads.len());
            }
            assert_fifo_reads_see_every_earlier_write(trace, NodeId::of(9), &fifo_operations);
            held += trace
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        TraceEvent::Observed(_, _, RaftNote::QueryHeld { .. })
                    )
                })
                .count();
        }
    }
    assert!(held > 0);
}

/// ADR-0036 on top of ADR-0028: with FIFO order, every answered read of `id` is served at or above the first
/// execution of every write the client issued before the latest write whose success it had heard when it sent the
/// query that was answered.
fn assert_fifo_reads_see_every_earlier_write(
    trace: &[TraceEvent<crate::consensus::Raft>],
    id: NodeId,
    operations: &[String],
) {
    let mut first_execution: BTreeMap<String, i64> = BTreeMap::new();
    let mut latest_acknowledged: i64 = -1;
    let mut latest_when_sent: BTreeMap<i64, i64> = BTreeMap::new();
    let mut answering = 0;
    for event in trace {
        match event {
            TraceEvent::Observed(
                _,
                _,
                RaftNote::Applied {
                    index,
                    command,
                    request: Some(request),
                    duplicate: false,
                    expired: false,
                    ..
                },
            ) if request.client() == id => {
                let first = first_execution.entry(command.clone()).or_insert(*index);
                *first = (*first).min(*index);
            }
            TraceEvent::Observed(_, node, RaftNote::CommandCompleted { command, .. })
                if *node == id =>
            {
                let position = operations
                    .iter()
                    .position(|operation| operation == command)
                    .map_or(-1, |position| position as i64);
                latest_acknowledged = latest_acknowledged.max(position);
            }
            TraceEvent::Sent(_, message) if message.source() == id => {
                if let RaftBody::ClientQuery { sequence, .. } = message.body() {
                    latest_when_sent.insert(*sequence, latest_acknowledged);
                }
            }
            TraceEvent::Delivered(_, message) if message.destination() == id => {
                if let RaftBody::QueryReply {
                    sequence,
                    answered: true,
                    ..
                } = message.body()
                {
                    answering = *sequence;
                }
            }
            TraceEvent::Observed(_, node, RaftNote::QueryAnswered(read)) if *node == id => {
                let latest = latest_when_sent.get(&answering).copied().unwrap_or(-1);
                for position in 0..=latest {
                    let operation = &operations[position as usize];
                    if let Some(&index) = first_execution.get(operation) {
                        if !is_read(operation) {
                            assert!(
                                read.index >= index,
                                "read at {} sees {operation} at {index}",
                                read.index
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
