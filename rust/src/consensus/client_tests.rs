//! Tests ported from Java's `RaftClientTest` (R6, ADR-0016; R7, reads at the leader, ADR-0018): one real client (n4)
//! against scripted servers n1 to n3 that answer by plan, every link of latency 1; R11 adds the cases for windows,
//! floors, and follower reads (ADR-0022); R15 FIFO order (ADR-0028). The cases for sessions and serializable reads
//! come with the milestones that port those features (ADR-0041).

use super::client::Client;
use super::tests::{Peer, Planned};
use super::*;
use crate::core::{NodeId, SimTime};
use crate::error::{Error, Result};
use crate::network::{NetworkConditions, NodeBehavior, SimulatedNetwork, Topology, TraceEvent};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const N1: NodeId = NodeId::of(1);
const N2: NodeId = NodeId::of(2);
const N3: NodeId = NodeId::of(3);
const N4: NodeId = NodeId::of(4);
const N5: NodeId = NodeId::of(5);
const SERVERS: [NodeId; 3] = [N1, N2, N3];

struct Setup {
    network: SimulatedNetwork<Raft>,
    client: Rc<RefCell<RaftClient>>,
    servers: BTreeMap<NodeId, Rc<RefCell<Vec<String>>>>,
}

impl Setup {
    fn run_until(&mut self, ticks: u64) -> Result<u64> {
        self.network.run_until(SimTime::at(ticks), 1000)
    }

    /// What every server received, as `nX t=T body`, in server order.
    fn requests(&self) -> Vec<String> {
        self.servers
            .iter()
            .flat_map(|(id, received)| {
                received
                    .borrow()
                    .iter()
                    .map(|line| format!("{id} {line}"))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The client's observations, with their tick.
    fn notes(&self) -> Vec<String> {
        self.network
            .trace()
            .iter()
            .filter_map(|event| match event {
                TraceEvent::Observed(time, node, note) if *node == N4 => {
                    Some(format!("t={} {note}", time.ticks()))
                }
                _ => None,
            })
            .collect()
    }

    /// The client's timer firings, as `t=T name`.
    fn timers(&self) -> Vec<String> {
        self.network
            .trace()
            .iter()
            .filter_map(|event| match event {
                TraceEvent::TimerFired(time, node, name) if *node == N4 => {
                    Some(format!("t={} {name}", time.ticks()))
                }
                _ => None,
            })
            .collect()
    }

    fn outcomes(&self) -> Vec<Outcome> {
        let client = self.client.borrow();
        (0..client.operations().len())
            .map(|position| client.outcome(position).unwrap())
            .collect()
    }
}

/// n4 is the client; every other node of `size` is scripted.
fn setup(size: i32, client: RaftClient, plans: Vec<(NodeId, Vec<Planned>)>) -> Setup {
    let client = Rc::new(RefCell::new(client));
    let mut plans: BTreeMap<NodeId, Vec<Planned>> = plans.into_iter().collect();
    let mut servers = BTreeMap::new();
    let mut network = SimulatedNetwork::new(
        Topology::full_mesh(size, 1).unwrap(),
        |id| -> Box<dyn NodeBehavior<Raft>> {
            if id == N4 {
                return Box::new(Client(Rc::clone(&client)));
            }
            let received = Rc::new(RefCell::new(Vec::new()));
            servers.insert(id, Rc::clone(&received));
            Box::new(Peer {
                plan: plans.remove(&id).unwrap_or_default(),
                received,
            })
        },
        NetworkConditions::FIXED,
    );
    network.start().unwrap();
    Setup {
        network,
        client,
        servers,
    }
}

fn client(mode: Mode, timeout: i64, commands: &[&str]) -> RaftClient {
    RaftClient::new(
        &SERVERS,
        commands,
        ClientPolicy::of(mode, 1, timeout).unwrap(),
    )
    .unwrap()
}

fn refused(sequence: i64, hint: Option<NodeId>) -> RaftBody {
    RaftBody::ClientReply {
        index: 0,
        expired: false,
        sequence,
        applied: false,
        leader_hint: hint,
    }
}

fn applied(sequence: i64, leader: NodeId) -> RaftBody {
    RaftBody::ClientReply {
        index: 0,
        expired: false,
        sequence,
        applied: true,
        leader_hint: Some(leader),
    }
}

fn strings(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

fn reader(
    mode: Mode,
    read_mode: ReadMode,
    start: i64,
    timeout: i64,
    operations: &[&str],
) -> RaftClient {
    let policy = ClientPolicy::of(mode, start, timeout)
        .unwrap()
        .with_reads(read_mode)
        .unwrap();
    RaftClient::new(&SERVERS, operations, policy).unwrap()
}

fn answer(sequence: i64, value: Option<&str>, index: i64, leader: NodeId) -> RaftBody {
    RaftBody::QueryReply {
        lease: false,
        sequence,
        answered: true,
        value: value.map(str::to_string),
        index,
        leader_hint: Some(leader),
    }
}

fn query_refused(sequence: i64, hint: Option<NodeId>) -> RaftBody {
    RaftBody::QueryReply {
        lease: false,
        sequence,
        answered: false,
        value: None,
        index: 0,
        leader_hint: hint,
    }
}

#[test]
fn completes_in_order_and_follows_the_leader() {
    // n2, not the server asked, answers that the leader (n2) applied it: the next command goes to n2.
    let mut s = setup(
        4,
        client(Mode::ExactlyOnce, 10, &["a", "b"]),
        vec![(N2, vec![(3, N4, applied(1, N2)), (6, N4, applied(2, N2))])],
    );
    s.run_until(40).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a]",
            "n2 t=5 ClientRequest[sequence=2, command=b]",
        ])
    );
    assert_eq!(
        s.notes(),
        strings(&[
            "t=4 CommandCompleted[command=a, attempts=1]",
            "t=7 CommandCompleted[command=b, attempts=1]",
        ])
    );
}

#[test]
fn refusals_follow_the_hint_or_the_next_server() {
    // n1 points to n3; n3 knows no leader, so the client goes on to the server after n3: n1.
    let mut s = setup(
        4,
        client(Mode::ExactlyOnce, 10, &["a"]),
        vec![
            (
                N1,
                vec![(2, N4, refused(1, Some(N3))), (6, N4, applied(1, N1))],
            ),
            (N3, vec![(4, N4, refused(1, None))]),
        ],
    );
    s.run_until(40).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a]",
            "n1 t=6 ClientRequest[sequence=1, command=a]",
            "n3 t=4 ClientRequest[sequence=1, command=a]",
        ])
    );
    assert_eq!(
        s.notes(),
        strings(&["t=7 CommandCompleted[command=a, attempts=3]"])
    );
}

#[test]
fn timeouts_try_the_next_server_with_the_same_number() {
    let mut s = setup(4, client(Mode::ExactlyOnce, 5, &["a"]), vec![]);
    s.run_until(18).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a]",
            "n1 t=17 ClientRequest[sequence=1, command=a]",
            "n2 t=7 ClientRequest[sequence=1, command=a]",
            "n3 t=12 ClientRequest[sequence=1, command=a]",
        ])
    );
    assert_eq!(s.notes(), Vec::<String>::new());
}

#[test]
fn at_least_once_retries_with_new_numbers_and_accepts_any_of_them() {
    // Request 1 times out at t=6; request 2 goes to n2. The late success for request 1 completes the command, and
    // n2's success for request 2 is then an answer about an earlier command.
    let mut s = setup(
        4,
        client(Mode::AtLeastOnce, 5, &["a"]),
        vec![
            (N1, vec![(8, N4, applied(1, N1))]),
            (N2, vec![(9, N4, applied(2, N2))]),
        ],
    );
    s.run_until(40).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a]",
            "n2 t=7 ClientRequest[sequence=2, command=a]",
        ])
    );
    assert_eq!(
        s.notes(),
        strings(&["t=9 CommandCompleted[command=a, attempts=2]"])
    );
}

#[test]
fn at_most_once_gives_up_on_a_refusal_or_a_timeout() {
    let mut s = setup(
        4,
        client(Mode::AtMostOnce, 5, &["a", "b", "c"]),
        vec![
            (N1, vec![(2, N4, refused(1, Some(N2)))]),
            (N3, vec![(10, N4, applied(3, N3))]),
        ],
    );
    s.run_until(40).unwrap();
    // a is refused (go to the hint, n2), b times out (go to the next server, n3), c succeeds.
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a]",
            "n2 t=4 ClientRequest[sequence=2, command=b]",
            "n3 t=9 ClientRequest[sequence=3, command=c]",
        ])
    );
    assert_eq!(
        s.notes(),
        strings(&[
            "t=3 CommandAbandoned[command=a]",
            "t=8 CommandAbandoned[command=b]",
            "t=11 CommandCompleted[command=c, attempts=1]",
        ])
    );
}

#[test]
fn stale_answers_are_ignored() {
    // Request 1 to n1 times out at t=6 and goes to n2. n1's late refusal (pointing to n3) no longer matters, and a
    // second success for request 1 arrives after the client has moved on to b.
    let mut s = setup(
        4,
        client(Mode::ExactlyOnce, 5, &["a", "b"]),
        vec![
            (N1, vec![(7, N4, refused(1, Some(N3)))]),
            (N2, vec![(8, N4, applied(1, N2)), (10, N4, applied(1, N2))]),
        ],
    );
    s.run_until(12).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a]",
            "n2 t=7 ClientRequest[sequence=1, command=a]",
            "n2 t=10 ClientRequest[sequence=2, command=b]",
        ])
    );
    assert_eq!(
        s.notes(),
        strings(&["t=9 CommandCompleted[command=a, attempts=2]"])
    );
}

#[test]
fn validates_its_setup_and_what_reaches_it() {
    let policy = ClientPolicy::of(Mode::ExactlyOnce, 1, 5).unwrap();
    let distinct = Err(Error::Argument(
        "Servers must be a non-empty set of distinct nodes".into(),
    ));
    assert_eq!(RaftClient::new(&[], &["a"], policy).map(|_| ()), distinct);
    assert_eq!(
        RaftClient::new(&[N1, N1], &["a"], policy).map(|_| ()),
        distinct
    );
    assert_eq!(
        RaftClient::new(&SERVERS, &["a", "a"], policy).map(|_| ()),
        Err(Error::Argument(
            "A client's commands must be distinct: a".into()
        ))
    );
    for reserved in [NOOP, "config", "register", KEEPALIVE] {
        assert_eq!(
            RaftClient::new(&SERVERS, &[reserved], policy).map(|_| ()),
            Err(Error::Argument(format!(
                "A client's commands exclude the reserved {reserved}"
            )))
        );
    }
    let ticks = Err(Error::Argument(
        "Start and timeout are at least one tick".into(),
    ));
    assert_eq!(ClientPolicy::of(Mode::ExactlyOnce, 0, 5), ticks);
    assert_eq!(ClientPolicy::of(Mode::ExactlyOnce, 1, 0), ticks);
    let sorted = RaftClient::new(&[N3, N1, N2], &["a"], policy).unwrap();
    assert_eq!(sorted.servers(), &SERVERS);
    assert_eq!(sorted.operations(), &strings(&["a"]));
    assert_eq!(sorted.mode(), Mode::ExactlyOnce);
    // A client with nothing to send stays silent.
    let mut idle = setup(4, client(Mode::ExactlyOnce, 5, &[]), vec![]);
    idle.run_until(20).unwrap();
    assert_eq!(idle.requests(), Vec::<String>::new());
    // A client may not be one of its own servers.
    let own = RaftClient::new(&[N1, N4], &["a"], policy).unwrap();
    let mut own_server = setup(4, own, vec![]);
    assert_eq!(
        own_server.run_until(1),
        Err(Error::State("n4 cannot be its own server".into()))
    );
    // It keeps nothing on disk, so it refuses to recover.
    let mut crashed = setup(4, client(Mode::ExactlyOnce, 5, &["a"]), vec![]);
    crashed.network.schedule_crash(SimTime::at(3), N4).unwrap();
    crashed
        .network
        .schedule_recover(SimTime::at(4), N4)
        .unwrap();
    assert_eq!(
        crashed.run_until(5),
        Err(Error::State(
            "A client does not recover from a crash (ADR-0016)".into()
        ))
    );
    // Only replies from its servers reach it.
    let mut foreign = setup(
        4,
        client(Mode::ExactlyOnce, 5, &["a"]),
        vec![(
            N1,
            vec![(
                1,
                N4,
                RaftBody::ClientRequest {
                    seen: None,
                    after: 0,
                    session: 0,
                    sequence: 1,
                    command: "x".into(),
                    floor: 0,
                },
            )],
        )],
    );
    assert_eq!(
        foreign.run_until(3),
        Err(Error::Argument(
            "Not a client reply: ClientRequest[sequence=1, command=x]".into()
        ))
    );
    let mut stranger = setup(
        5,
        client(Mode::ExactlyOnce, 5, &["a"]),
        vec![(N5, vec![(1, N4, applied(1, N5))])],
    );
    assert_eq!(
        stranger.run_until(3),
        Err(Error::Argument("Reply from non-server n5".into()))
    );
    assert_eq!(
        Mode::parse("twice"),
        Err(Error::Argument(
            "Expected at-most-once, at-least-once, or exactly-once but got twice".into()
        ))
    );
    for mode in Mode::ALL {
        assert_eq!(Mode::parse(mode.label()), Ok(mode));
    }
}

#[test]
fn inputs_queue_behind_the_current_operation() {
    // Before the start tick an input only queues; after it, inputs wait for the operation in progress.
    let policy = ClientPolicy::of(Mode::ExactlyOnce, 5, 10)
        .unwrap()
        .with_reads(ReadMode::Local)
        .unwrap();
    let mut s = setup(
        4,
        RaftClient::new(&SERVERS, &["a"], policy).unwrap(),
        vec![(
            N1,
            vec![
                (6, N4, applied(1, N1)),
                (8, N4, answer(2, Some("b"), 2, N1)),
                (10, N4, applied(3, N1)),
            ],
        )],
    );
    let input = |command: &str| RaftBody::ClientCommand {
        command: command.into(),
    };
    s.network
        .schedule_input(SimTime::at(2), N4, input("?x"))
        .unwrap();
    s.network
        .schedule_input(SimTime::at(6), N4, input("b"))
        .unwrap();
    s.run_until(40).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=6 ClientRequest[sequence=1, command=a]",
            "n1 t=8 ClientQuery[sequence=2, key=x, mode=LOCAL]",
            "n1 t=10 ClientRequest[sequence=3, command=b]",
        ])
    );
    // An idle client sends an input at once.
    let mut idle = setup(4, RaftClient::new(&SERVERS, &[], policy).unwrap(), vec![]);
    idle.network
        .schedule_input(SimTime::at(3), N4, input("?y"))
        .unwrap();
    idle.run_until(4).unwrap();
    assert_eq!(
        idle.requests(),
        strings(&["n1 t=4 ClientQuery[sequence=1, key=y, mode=LOCAL]"])
    );
    // A write may not come twice, as input either.
    let mut twice = setup(
        4,
        RaftClient::new(&SERVERS, &["a"], policy).unwrap(),
        vec![],
    );
    twice
        .network
        .schedule_input(SimTime::at(2), N4, input("a"))
        .unwrap();
    assert_eq!(
        twice.run_until(3),
        Err(Error::Argument(
            "A client's commands must be distinct: a".into()
        ))
    );
}

#[test]
fn outcomes_follow_each_operation() {
    // At most once, one at a time: n1 refuses a (t=3, abandoned), n2 answers the read (t=5), and b goes unanswered
    // until its timer, still named request with a window of 1, fires at t=10 and abandons it.
    let mut s = setup(
        4,
        client(Mode::AtMostOnce, 5, &["a", "?x", "b"]),
        vec![
            (N1, vec![(2, N4, refused(1, Some(N2)))]),
            (N2, vec![(4, N4, answer(2, Some("7"), 4, N2))]),
        ],
    );
    use Outcome::*;
    assert_eq!(s.outcomes(), vec![Waiting, Waiting, Waiting]);
    s.run_until(2).unwrap();
    assert_eq!(s.outcomes(), vec![Outstanding, Waiting, Waiting]);
    assert_eq!(s.client.borrow().outstanding(), vec![0]);
    s.run_until(12).unwrap();
    assert_eq!(s.outcomes(), vec![Abandoned, Completed, Abandoned]);
    assert_eq!(s.client.borrow().answer(0), None);
    let read = s.client.borrow().answer(1).cloned().unwrap();
    assert_eq!((read.value.as_deref(), read.index), (Some("7"), 4));
    assert_eq!(s.client.borrow().started(), 3);
    assert_eq!(s.timers(), strings(&["t=1 start", "t=10 request"]));
    assert_eq!(
        s.client.borrow().outcome(3),
        Err(Error::Argument("No operation 3 among 3".into()))
    );
}

#[test]
fn reads_are_queries_observed_with_their_answer() {
    // A write, then a read of x: the read is a query in the client's mode, never a request.
    let mut s = setup(
        4,
        reader(Mode::ExactlyOnce, ReadMode::Local, 1, 10, &["a", "?x"]),
        vec![(
            N1,
            vec![
                (2, N4, applied(1, N1)),
                (5, N4, answer(2, Some("1"), 3, N1)),
            ],
        )],
    );
    s.run_until(40).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a]",
            "n1 t=4 ClientQuery[sequence=2, key=x, mode=LOCAL]",
        ])
    );
    assert_eq!(
        s.notes(),
        strings(&[
            "t=3 CommandCompleted[command=a, attempts=1]",
            "t=6 QueryAnswered[key=x, value=1, index=3, mode=LOCAL, invokedAt=3, attempts=1]",
        ])
    );
}

#[test]
fn reads_are_retried_in_every_mode_with_new_numbers() {
    // Even at most once: a timeout and a refusal each lead to a new query; the first query's tick is kept.
    let mut s = setup(
        4,
        reader(Mode::AtMostOnce, ReadMode::ReadIndex, 1, 5, &["?x"]),
        vec![
            (N2, vec![(7, N4, query_refused(2, Some(N3)))]),
            (N3, vec![(9, N4, answer(3, None, 0, N3))]),
        ],
    );
    s.run_until(40).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 ClientQuery[sequence=1, key=x, mode=READ_INDEX]",
            "n2 t=7 ClientQuery[sequence=2, key=x, mode=READ_INDEX]",
            "n3 t=9 ClientQuery[sequence=3, key=x, mode=READ_INDEX]",
        ])
    );
    assert_eq!(
        s.notes(),
        strings(&["t=10 QueryAnswered[key=x, value=null, index=0, mode=READ_INDEX, invokedAt=1, attempts=3]"])
    );
}

#[test]
fn validates_reads_and_which_reply_answers_them() {
    let client = reader(
        Mode::ExactlyOnce,
        ReadMode::ReadIndex,
        1,
        5,
        &["a", "?x", "?x", "b"],
    );
    assert_eq!(client.operations(), &strings(&["a", "?x", "?x", "b"]));
    assert_eq!(client.commands(), vec!["a", "b"]);
    assert_eq!(client.read_mode(), ReadMode::ReadIndex);
    assert_eq!(
        self::client(Mode::ExactlyOnce, 5, &["a"]).read_mode(),
        ReadMode::ReadIndex
    );
    let policy = ClientPolicy::of(Mode::ExactlyOnce, 1, 5).unwrap();
    for bad in ["?", "?x=1"] {
        assert_eq!(
            RaftClient::new(&SERVERS, &[bad], policy).map(|_| ()),
            Err(Error::Argument(format!(
                "A key is a non-empty name without '=': {}",
                &bad[1..]
            )))
        );
    }
    // Reads at a home server need one; lease reads (ADR-0024) read at the leader.
    for mode in [ReadMode::Follower, ReadMode::Serializable] {
        assert_eq!(
            policy.with_reads(mode),
            Err(Error::Argument(
                "A client has a home server exactly when it reads at followers or serializably"
                    .into()
            ))
        );
    }
    assert_eq!(
        ReadMode::Lease,
        policy.with_reads(ReadMode::Lease).unwrap().read_mode()
    );
    // A query's answer to a write, or a write's answer to a read, is a server bug.
    let mut write = setup(
        4,
        self::client(Mode::ExactlyOnce, 10, &["a"]),
        vec![(N1, vec![(2, N4, answer(1, None, 0, N1))])],
    );
    assert_eq!(
        write.run_until(4),
        Err(Error::Argument(
            "A QueryReply[sequence=1, answered=true, value=null, index=0, leaderHint=n1] does not answer a".into()
        ))
    );
    let mut read = setup(
        4,
        reader(Mode::ExactlyOnce, ReadMode::Local, 1, 10, &["?x"]),
        vec![(N1, vec![(2, N4, applied(1, N1))])],
    );
    assert_eq!(
        read.run_until(4),
        Err(Error::Argument(
            "A ClientReply[sequence=1, applied=true, leaderHint=n1] does not answer ?x".into()
        ))
    );
}

// ADR-0022 (R11): windows, floors, and follower reads.

fn policy(mode: Mode) -> ClientPolicy {
    ClientPolicy::of(mode, 1, 5).unwrap()
}

fn unhinted_answer(sequence: i64, value: &str, index: i64) -> RaftBody {
    RaftBody::QueryReply {
        lease: false,
        sequence,
        answered: true,
        value: Some(value.to_string()),
        index,
        leader_hint: None,
    }
}

#[test]
fn a_window_keeps_several_outstanding_each_retried_on_its_own() {
    // A window of 3 sends a, b, and c at once. n1 applies b (t=3), which frees slot 2 for d, then a (t=5). c's timer
    // in slot 3 fires at t=6 and d's in slot 2 at t=8: each is retried on its own, with its number.
    let windowed = policy(Mode::ExactlyOnce).with_window(3).unwrap();
    let mut s = setup(
        4,
        RaftClient::new(&SERVERS, &["a", "b", "c", "d"], windowed).unwrap(),
        vec![(N1, vec![(2, N4, applied(2, N1)), (4, N4, applied(1, N1))])],
    );
    s.run_until(10).unwrap();
    assert_eq!(
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a, floor=1]",
            "n1 t=2 ClientRequest[sequence=2, command=b, floor=1]",
            "n1 t=2 ClientRequest[sequence=3, command=c, floor=1]",
            "n1 t=4 ClientRequest[sequence=4, command=d, floor=1]",
            "n2 t=7 ClientRequest[sequence=3, command=c, floor=3]",
            "n2 t=9 ClientRequest[sequence=4, command=d, floor=3]"
        ]),
        s.requests()
    );
    assert_eq!(
        strings(&[
            "t=3 CommandCompleted[command=b, attempts=1]",
            "t=5 CommandCompleted[command=a, attempts=1]"
        ]),
        s.notes()
    );
    assert_eq!(
        strings(&["t=1 start", "t=6 request-3", "t=8 request-2"]),
        s.timers()
    );
}

#[test]
fn the_floor_is_the_lowest_write_without_a_success() {
    // At least once: a times out at t=6 and goes out again as request 4 while request 1 has no success, so the floor
    // stays 1. Reads take no part. The late success for request 1 (t=7) completes a; b, retried at t=8 as request 5,
    // then sends the lowest number still without a success: its own first one, 3.
    let windowed = policy(Mode::AtLeastOnce).with_window(2).unwrap();
    let mut s = setup(
        4,
        RaftClient::new(&SERVERS, &["a", "?x", "b"], windowed).unwrap(),
        vec![(
            N1,
            vec![(2, N4, answer(2, None, 0, N1)), (6, N4, applied(1, N1))],
        )],
    );
    s.run_until(10).unwrap();
    assert_eq!(
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a, floor=1]",
            "n1 t=2 ClientQuery[sequence=2, key=x, mode=READ_INDEX]",
            "n1 t=4 ClientRequest[sequence=3, command=b, floor=1]",
            "n2 t=7 ClientRequest[sequence=4, command=a, floor=1]",
            "n2 t=9 ClientRequest[sequence=5, command=b, floor=3]"
        ]),
        s.requests()
    );
    assert_eq!(
        strings(&[
            "t=3 QueryAnswered[key=x, value=null, index=0, mode=READ_INDEX, invokedAt=1, attempts=1]",
            "t=7 CommandCompleted[command=a, attempts=2]"
        ]),
        s.notes()
    );
    // A client with a window and no writes has no floor to send, and needs none.
    let windowed = policy(Mode::ExactlyOnce).with_window(2).unwrap();
    let mut reads = setup(
        4,
        RaftClient::new(&SERVERS, &["?x", "?y"], windowed).unwrap(),
        vec![],
    );
    reads.run_until(2).unwrap();
    assert_eq!(
        strings(&[
            "n1 t=2 ClientQuery[sequence=1, key=x, mode=READ_INDEX]",
            "n1 t=2 ClientQuery[sequence=2, key=y, mode=READ_INDEX]"
        ]),
        reads.requests()
    );
    // A window of 1 sends no floor, as before ADR-0022.
    let mut one = setup(4, client(Mode::ExactlyOnce, 5, &["a"]), vec![]);
    one.run_until(2).unwrap();
    assert_eq!(
        strings(&["n1 t=2 ClientRequest[sequence=1, command=a]"]),
        one.requests()
    );
}

#[test]
fn follower_reads_start_at_home_and_retry_like_any_read() {
    // Home is n3. It refuses the first read with n2 as hint, so the client goes to n2, which also becomes its leader
    // guess for the write. The next read starts at home again; unanswered, it goes on to n1, and the leader guess
    // stays n2.
    let home = policy(Mode::ExactlyOnce).reading_at(N3).unwrap();
    let mut s = setup(
        4,
        RaftClient::new(&SERVERS, &["?x", "w", "?x", "v"], home).unwrap(),
        vec![
            (N3, vec![(2, N4, query_refused(1, Some(N2)))]),
            (
                N2,
                vec![
                    (4, N4, answer(2, Some("1"), 5, N2)),
                    (6, N4, applied(3, N2)),
                ],
            ),
            (N1, vec![(13, N4, unhinted_answer(5, "1", 6))]),
        ],
    );
    s.run_until(15).unwrap();
    assert_eq!(
        strings(&[
            "n1 t=13 ClientQuery[sequence=5, key=x, mode=FOLLOWER]",
            "n2 t=4 ClientQuery[sequence=2, key=x, mode=FOLLOWER]",
            "n2 t=6 ClientRequest[sequence=3, command=w]",
            "n2 t=15 ClientRequest[sequence=6, command=v]",
            "n3 t=2 ClientQuery[sequence=1, key=x, mode=FOLLOWER]",
            "n3 t=8 ClientQuery[sequence=4, key=x, mode=FOLLOWER]"
        ]),
        s.requests()
    );
    // An answer without a hint (its follower knew no leader) leaves the guess as it was.
    assert_eq!(
        strings(&[
            "t=5 QueryAnswered[key=x, value=1, index=5, mode=FOLLOWER, invokedAt=1, attempts=2]",
            "t=7 CommandCompleted[command=w, attempts=1]",
            "t=14 QueryAnswered[key=x, value=1, index=6, mode=FOLLOWER, invokedAt=7, attempts=2]"
        ]),
        s.notes()
    );
    // A refusal without a hint sends the read on to the next server, n2, but says nothing about the leader: the write
    // still goes to the guess, n1.
    let home = policy(Mode::ExactlyOnce).reading_at(N1).unwrap();
    let mut unhinted = setup(
        4,
        RaftClient::new(&SERVERS, &["?x", "w"], home).unwrap(),
        vec![
            (N1, vec![(2, N4, query_refused(1, None))]),
            (N2, vec![(4, N4, unhinted_answer(2, "1", 5))]),
        ],
    );
    unhinted.run_until(6).unwrap();
    assert_eq!(
        strings(&[
            "n1 t=2 ClientQuery[sequence=1, key=x, mode=FOLLOWER]",
            "n1 t=6 ClientRequest[sequence=3, command=w]",
            "n2 t=4 ClientQuery[sequence=2, key=x, mode=FOLLOWER]"
        ]),
        unhinted.requests()
    );
    // A refusal's hint is a leader, so it moves the guess even when the answer that follows names none.
    let home = policy(Mode::ExactlyOnce).reading_at(N3).unwrap();
    let mut hinted = setup(
        4,
        RaftClient::new(&SERVERS, &["?x", "w"], home).unwrap(),
        vec![
            (N3, vec![(2, N4, query_refused(1, Some(N2)))]),
            (N2, vec![(4, N4, unhinted_answer(2, "1", 5))]),
        ],
    );
    hinted.run_until(6).unwrap();
    assert_eq!(
        strings(&[
            "n2 t=4 ClientQuery[sequence=2, key=x, mode=FOLLOWER]",
            "n2 t=6 ClientRequest[sequence=3, command=w]",
            "n3 t=2 ClientQuery[sequence=1, key=x, mode=FOLLOWER]"
        ]),
        hinted.requests()
    );
}

#[test]
fn policies_check_windows_and_homes_as_in_java() {
    let base = policy(Mode::ExactlyOnce);
    assert_eq!(
        Err(Error::Argument(
            "A client keeps at least one operation outstanding, not 0".into()
        )),
        base.with_window(0)
    );
    assert_eq!(
        Err(Error::Argument(
            "A client has a home server exactly when it reads at followers or serializably".into()
        )),
        base.with_reads(ReadMode::Follower)
    );
    // Reading at the leader again drops the home.
    let home = base.reading_at(N2).unwrap();
    assert_eq!(Some(N2), home.home());
    assert_eq!(None, home.with_reads(ReadMode::Local).unwrap().home());
    assert_eq!(
        Some(Error::Argument(
            "Home n5 is not one of the servers [n1, n2, n3]".into()
        )),
        RaftClient::new(&SERVERS, &["?x"], base.reading_at(N5).unwrap()).err()
    );
}

// Ported from Java's ClientScenarioTest. Its snapshot case (ADR-0020), metrics case (ADR-0016's columns in
// experiments), and the even-cluster case, which starts servers from given logs, come with the milestones that port
// those features (ADR-0041).

mod scenario {
    use crate::app::client::{self, COMMANDS};
    use crate::app::raft;
    use crate::consensus::{Mode, RaftConfig, RaftNote};
    use crate::core::NodeId;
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

    fn mesh(latency: i64) -> Mesh {
        Mesh::uniform(latency).unwrap()
    }

    fn seeded(seed: i64) -> NetworkConditions {
        NetworkConditions::seeded(seed, 0, 0).unwrap()
    }

    fn run(mode: Mode, config: RaftConfig, seed: i64) -> client::Run {
        client::run(
            mode,
            raft::NODES,
            &mesh(raft::LATENCY),
            config,
            seeded(seed),
        )
        .unwrap()
    }

    fn executions(run: &client::Run) -> Vec<usize> {
        COMMANDS
            .iter()
            .map(|command| client::executions(&run.cluster, command))
            .collect()
    }

    fn outcomes(run: &client::Run) -> Vec<&'static str> {
        COMMANDS
            .iter()
            .map(|command| client::outcome(&run.cluster, command))
            .collect()
    }

    fn ignored_copy_of_the_third_command(run: &client::Run) -> bool {
        run.cluster.network().trace().iter().any(|event| {
            matches!(event, TraceEvent::Observed(_, _, RaftNote::Applied { command, duplicate: true, .. })
                if command == COMMANDS[2])
        })
    }

    #[test]
    fn the_leader_crashes_before_it_learns_of_the_majority() {
        for mode in Mode::ALL {
            for seed in 0..=4 {
                let run = run(mode, raft::config(), seed);
                let crashed = run.crashed.unwrap();
                assert!(run.cluster.network().is_crashed(crashed));
                // It held x=3 and never committed it.
                assert_eq!(run.client, NodeId::of(6));
                let node = run.cluster.node(crashed).unwrap();
                let index = 1 + node
                    .log()
                    .iter()
                    .position(|entry| entry.command() == COMMANDS[2])
                    .unwrap() as i64;
                assert!(node.commit_index() < index);
                drop(node);
                assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
            }
        }
        // The default seed, checked by hand: x=3 reaches n1 at t=58 and the followers at t=60.
        let run = run(Mode::ExactlyOnce, raft::config(), 0);
        assert_eq!(run.crashed, Some(NodeId::of(1)));
        assert_eq!(run.crash_at.ticks(), 61);
    }

    #[test]
    fn exactly_once_executes_every_command_once() {
        for config in all() {
            for seed in 0..=4 {
                let run = run(Mode::ExactlyOnce, config, seed);
                assert_eq!(executions(&run), vec![1; 6]);
                assert_eq!(outcomes(&run), vec!["completed"; 6]);
                // The retry reached the new leader and was ignored there.
                assert!(ignored_copy_of_the_third_command(&run));
                assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
            }
        }
    }

    #[test]
    fn at_least_once_executes_the_unanswered_command_twice() {
        for config in all() {
            for seed in 0..=4 {
                let run = run(Mode::AtLeastOnce, config, seed);
                assert_eq!(executions(&run), vec![1, 1, 2, 1, 1, 1]);
                assert_eq!(outcomes(&run), vec!["completed"; 6]);
                assert!(!ignored_copy_of_the_third_command(&run));
                assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
            }
        }
    }

    #[test]
    fn at_most_once_abandons_what_it_cannot_confirm() {
        for config in all() {
            for seed in 0..=4 {
                let run = run(Mode::AtMostOnce, config, seed);
                // x=3 was executed, but the client gave up on it; nothing ran twice.
                assert_eq!(outcomes(&run)[2], "abandoned");
                assert_eq!(executions(&run)[2], 1);
                assert!(executions(&run).iter().all(|&count| count <= 1));
                assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
            }
        }
        let run = run(Mode::AtMostOnce, raft::config(), 0);
        assert_eq!(
            outcomes(&run),
            vec![
                "completed",
                "completed",
                "abandoned",
                "abandoned",
                "abandoned",
                "completed"
            ]
        );
        assert_eq!(executions(&run), vec![1, 1, 1, 0, 0, 1]);
    }

    #[test]
    fn runs_on_other_cluster_sizes() {
        for nodes in [3, 7] {
            let run = client::run(
                Mode::AtLeastOnce,
                nodes,
                &mesh(raft::LATENCY),
                raft::config(),
                seeded(1),
            )
            .unwrap();
            assert_eq!(run.cluster.members().len(), nodes as usize);
            assert_eq!(run.client, NodeId::of(nodes as u32 + 1));
            assert_eq!(executions(&run), vec![1, 1, 2, 1, 1, 1]);
            assert_eq!(run.cluster.violations().unwrap(), Vec::<String>::new());
        }
        assert_eq!(
            client::run(
                Mode::ExactlyOnce,
                2,
                &mesh(raft::LATENCY),
                raft::config(),
                seeded(0)
            )
            .map(|_| ()),
            Err(Error::Argument(
                "raft-client needs at least 3 nodes, not 2".into()
            ))
        );
    }

    #[test]
    fn rendering_repeats_and_summarizes() {
        let render =
            |mode, config| client::render(mode, &mesh(raft::LATENCY), config, seeded(0)).unwrap();
        let first = render(Mode::AtLeastOnce, raft::config());
        assert_eq!(first, render(Mode::AtLeastOnce, raft::config()));
        assert!(first[0].starts_with("# chronos-trace/"));
        assert!(first[0].contains(" scenario=raft-client-at-least-once nodes=6 "));
        assert_eq!(
            first.last().unwrap(),
            "# client n6 mode=at-least-once crash=n1@61 commands=x=1:completed:executed=1,\
             x=2:completed:executed=1,x=3:completed:executed=2,x=4:completed:executed=1,x=5:completed:executed=1,\
             x=6:completed:executed=1 leaders=term1:n1,term2:n2 converged=no invariants=ok"
        );
        let options = render(Mode::ExactlyOnce, all()[3]);
        assert!(options[0].contains(" scenario=raft-client-exactly-once-prevote-checkquorum "));
        // Only members get a node line; the client has its own summary.
        assert_eq!(
            first
                .iter()
                .filter(|line| line.starts_with("# node "))
                .count(),
            5
        );
    }

    /// ADR-0017: the crash comes one tick after a majority stores the third command. With one tick of latency the
    /// followers' acknowledgements arrive at that tick and are delivered first, so the leader commits and answers
    /// before it crashes and nothing is retried twice. From two ticks up the crash wins, as the demo intends.
    #[test]
    fn the_crash_rule_needs_two_ticks_of_latency() {
        for seed in 1..=6 {
            let fast = client::run(
                Mode::AtLeastOnce,
                raft::NODES,
                &mesh(1),
                raft::config(),
                seeded(seed),
            )
            .unwrap();
            assert_eq!(client::executions(&fast.cluster, "x=3"), 1);
            assert_eq!(client::outcome(&fast.cluster, "x=3"), "completed");
            assert!(fast.crashed.is_some());
            for latency in [2, 3] {
                let slow = client::run(
                    Mode::AtLeastOnce,
                    raft::NODES,
                    &mesh(latency),
                    raft::config(),
                    seeded(seed),
                )
                .unwrap();
                assert_eq!(client::executions(&slow.cluster, "x=3"), 2);
                assert_eq!(slow.cluster.violations().unwrap(), Vec::<String>::new());
            }
        }
    }

    /// Beyond Java's cases: every mode over seeds and faults keeps the invariants and repeats exactly.
    #[test]
    fn the_client_demo_keeps_the_invariants_across_seeds_and_repeats() {
        for mode in Mode::ALL {
            for seed in 0..15 {
                for (jitter, loss) in [(0, 0), (3, 150), (6, 400)] {
                    let conditions = NetworkConditions::seeded(seed, jitter, loss).unwrap();
                    let render =
                        || client::render(mode, &mesh(raft::LATENCY), raft::config(), conditions);
                    let first = render().unwrap();
                    let verdict = first.last().unwrap();
                    assert!(
                        verdict.ends_with("invariants=ok"),
                        "{mode} seed={seed} jitter={jitter} loss={loss}: {verdict}"
                    );
                    assert_eq!(first, render().unwrap());
                }
            }
        }
    }

    /// ADR-0020: compaction removes applied commands from the logs, but the snapshots still store them.
    #[test]
    fn a_snapshot_covering_the_command_counts_as_storing_it() {
        use crate::consensus::{RaftBody, RaftCluster};
        use crate::core::SimTime;
        use crate::network::Topology;
        let threshold_one = RaftConfig {
            snapshot_threshold: 1,
            ..raft::config()
        };
        for mode in Mode::ALL {
            let compacting = client::run(
                mode,
                raft::NODES,
                &mesh(raft::LATENCY),
                threshold_one,
                NetworkConditions::FIXED,
            )
            .unwrap();
            let cluster = &compacting.cluster;
            assert!(cluster
                .logs()
                .values()
                .all(|log| log.iter().all(|entry| entry.command() != "x=1")));
            assert!(client::stored_on_majority(cluster, "x=1").unwrap());
            assert!(!client::stored_on_majority(cluster, "x=9").unwrap());
            // The rule keeps its meaning: the leader is crashed at the same tick as without snapshots.
            assert_eq!(run(mode, raft::config(), 0).crash_at, compacting.crash_at);
            assert_eq!(cluster.violations().unwrap(), Vec::<String>::new());
        }
        // A snapshot that ends exactly at the command's index stores it too.
        let mut exact = RaftCluster::new(
            Topology::full_mesh(3, 2).unwrap(),
            threshold_one,
            NetworkConditions::FIXED,
        )
        .unwrap();
        exact
            .network_mut()
            .run_until(SimTime::at(60), 100_000)
            .unwrap();
        let leader = exact.current_leader().unwrap();
        exact
            .network_mut()
            .schedule_input(
                SimTime::at(61),
                leader,
                RaftBody::ClientCommand {
                    command: "x=1".to_string(),
                },
            )
            .unwrap();
        exact
            .network_mut()
            .run_until(SimTime::at(120), 100_000)
            .unwrap();
        for member in exact.members() {
            let node = exact.node(member).unwrap();
            assert_eq!(node.snapshot_index(), 2);
            assert!(node.log().is_empty());
        }
        assert!(client::stored_on_majority(&exact, "x=1").unwrap());
    }
}

#[test]
fn a_fifo_write_names_its_outstanding_predecessor_and_skips_reads() {
    // ADR-0028: a window of 3 sends a, the read, and b at t=1; b names a, the write before it, skipping the read. a's
    // success (t=3) frees a slot for c, which names b. b's timer fires at t=6: its retry, at n2 by t=7, names none,
    // a having succeeded.
    let ordered = policy(Mode::ExactlyOnce)
        .with_window(3)
        .unwrap()
        .with_fifo(true)
        .unwrap();
    let mut s = setup(
        4,
        RaftClient::new(&SERVERS, &["a", "?x", "b", "c"], ordered).unwrap(),
        vec![(N1, vec![(2, N4, applied(1, N1))])],
    );
    s.run_until(8).unwrap();
    assert_eq!(
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a, floor=1]",
            "n1 t=2 ClientQuery[sequence=2, key=x, mode=READ_INDEX]",
            "n1 t=2 ClientRequest[sequence=3, command=b, floor=1, after=1]",
            "n1 t=4 ClientRequest[sequence=4, command=c, floor=3, after=3]",
            "n2 t=7 ClientQuery[sequence=5, key=x, mode=READ_INDEX]",
            "n2 t=7 ClientRequest[sequence=3, command=b, floor=3]"
        ]),
        s.requests()
    );
    // A window of 1 never names one.
    let one = policy(Mode::ExactlyOnce).with_fifo(true).unwrap();
    let mut single = setup(
        4,
        RaftClient::new(&SERVERS, &["a", "b"], one).unwrap(),
        vec![(N1, vec![(2, N4, applied(1, N1))])],
    );
    single.run_until(4).unwrap();
    assert_eq!(
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a]",
            "n1 t=4 ClientRequest[sequence=2, command=b]"
        ]),
        single.requests()
    );
}

// R16 (ADR-0030): retried registrations and keep-alives, as Java's `SessionClientTest`.

fn to4(at: i64, body: RaftBody) -> Planned {
    (at, N4, body)
}

fn registered(sequence: i64, session: i64, leader: NodeId) -> RaftBody {
    RaftBody::RegisterReply {
        sequence,
        session,
        leader_hint: Some(leader),
    }
}

fn session_expired(sequence: i64, leader: NodeId) -> RaftBody {
    RaftBody::ClientReply {
        index: 0,
        expired: true,
        sequence,
        applied: false,
        leader_hint: Some(leader),
    }
}

fn command(command: &str) -> RaftBody {
    RaftBody::ClientCommand {
        command: command.into(),
    }
}

/// An exactly-once client from t=1 with a retry timeout of 10, a keep-alive every 5 ticks, and retried session
/// requests, stopping after an expiry; `window` writes at once.
fn retried_client(window: i32, after_expiry: AfterExpiry, commands: &[&str]) -> RaftClient {
    let policy = ClientPolicy::of(Mode::ExactlyOnce, 1, 10)
        .unwrap()
        .with_window(window)
        .unwrap()
        .with_session(Some(
            SessionPolicy::new(5, after_expiry)
                .unwrap()
                .with_retries(true),
        ))
        .unwrap();
    RaftClient::new(&SERVERS, commands, policy).unwrap()
}

#[test]
fn a_retried_registration_keeps_its_number() {
    let client = RaftClient::new(
        &SERVERS,
        &["x=1", "x=2"],
        ClientPolicy::of(Mode::ExactlyOnce, 1, 10)
            .unwrap()
            .with_session(Some(
                SessionPolicy::new(0, AfterExpiry::Stop)
                    .unwrap()
                    .with_retries(true),
            ))
            .unwrap(),
    )
    .unwrap();
    let mut s = setup(
        4,
        client,
        vec![
            (
                N1,
                vec![
                    to4(
                        2,
                        RaftBody::RegisterReply {
                            sequence: 1,
                            session: 0,
                            leader_hint: Some(N2),
                        },
                    ),
                    to4(
                        5,
                        RaftBody::RegisterReply {
                            sequence: 1,
                            session: 0,
                            leader_hint: Some(N1),
                        },
                    ),
                ],
            ),
            (N2, vec![to4(16, registered(1, 5, N2))]),
            (
                N3,
                vec![to4(14, registered(1, 7, N3)), to4(16, applied(2, N3))],
            ),
        ],
    );
    s.run_until(19).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 RegisterClient[sequence=1]",
            "n2 t=4 RegisterClient[sequence=1]",
            "n3 t=14 RegisterClient[sequence=1]",
            "n3 t=16 ClientRequest[sequence=2, command=x=1, session=7]",
            "n3 t=18 ClientRequest[sequence=3, command=x=2, session=7]",
        ])
    );
    assert_eq!(
        s.notes(),
        strings(&[
            "t=15 SessionOpened[session=7, attempts=3]",
            "t=17 CommandCompleted[command=x=1, attempts=1]",
        ])
    );
    assert_eq!(7, s.client.borrow().session());
}

#[test]
fn a_retried_client_registering_again_takes_a_new_number() {
    let mut s = setup(
        4,
        retried_client(1, AfterExpiry::Reregister, &["x=1"]),
        vec![(
            N1,
            vec![
                to4(2, registered(1, 3, N1)),
                to4(4, session_expired(2, N1)),
                to4(6, registered(3, 9, N1)),
            ],
        )],
    );
    s.run_until(7).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 RegisterClient[sequence=1]",
            "n1 t=4 ClientRequest[sequence=2, command=x=1, session=3]",
            "n1 t=6 RegisterClient[sequence=3]",
        ])
    );
    s.run_until(9).unwrap();
    assert_eq!(
        s.requests()[3],
        "n1 t=8 ClientRequest[sequence=4, command=x=1, session=9]"
    );
    assert_eq!(
        s.notes()[..3],
        strings(&[
            "t=3 SessionOpened[session=3, attempts=1]",
            "t=5 SessionLost[session=3]",
            "t=7 SessionOpened[session=9, attempts=1]",
        ])
    );
}

#[test]
fn a_retried_keep_alive_is_sent_again_until_answered() {
    let mut s = setup(
        4,
        retried_client(1, AfterExpiry::Stop, &[]),
        vec![
            (
                N1,
                vec![to4(2, registered(1, 2, N1)), to4(18, refused(2, Some(N3)))],
            ),
            (N2, vec![to4(19, refused(2, Some(N3)))]),
            (N3, vec![to4(21, applied(2, N3))]),
        ],
    );
    s.run_until(25).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 RegisterClient[sequence=1]",
            "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n2 t=19 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n3 t=21 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n3 t=24 ClientRequest[sequence=3, command=keepalive, session=2]",
        ])
    );
    assert_eq!(
        s.timers(),
        strings(&[
            "t=1 start",
            "t=8 keepalive",
            "t=13 keepalive",
            "t=18 keepalive-retry",
            "t=18 keepalive",
            "t=23 keepalive",
        ])
    );
}

/// ADR-0030 item 5: a late success makes the leader that applied the keep-alive the guess.
#[test]
fn a_retried_keep_alives_success_makes_its_leader_the_guess() {
    let mut s = setup(
        4,
        retried_client(1, AfterExpiry::Stop, &[]),
        vec![(
            N1,
            vec![to4(2, registered(1, 2, N1)), to4(19, applied(2, N1))],
        )],
    );
    s.run_until(25).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 RegisterClient[sequence=1]",
            "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n1 t=24 ClientRequest[sequence=3, command=keepalive, session=2]",
            "n2 t=19 ClientRequest[sequence=2, command=keepalive, session=2]",
        ])
    );
}

#[test]
fn a_retried_keep_alive_holds_the_floor_until_a_success() {
    let mut s = setup(
        4,
        retried_client(2, AfterExpiry::Stop, &[]),
        vec![(
            N1,
            vec![to4(2, registered(1, 2, N1)), to4(9, applied(2, N1))],
        )],
    );
    s.network
        .schedule_input(SimTime::at(9), N4, command("x=1"))
        .unwrap();
    s.network
        .schedule_input(SimTime::at(11), N4, command("x=2"))
        .unwrap();
    s.run_until(13).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 RegisterClient[sequence=1]",
            "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n1 t=10 ClientRequest[sequence=3, command=x=1, session=2, floor=2]",
            "n1 t=12 ClientRequest[sequence=4, command=x=2, session=2, floor=3]",
        ])
    );
}

/// Retried, a refused keep-alive goes at once to the hint and may still be appended, so it still holds the floor.
#[test]
fn a_refused_retried_keep_alive_still_holds_the_floor() {
    let mut s = setup(
        4,
        retried_client(2, AfterExpiry::Stop, &[]),
        vec![(
            N1,
            vec![to4(2, registered(1, 2, N1)), to4(9, refused(2, Some(N2)))],
        )],
    );
    s.network
        .schedule_input(SimTime::at(11), N4, command("x=1"))
        .unwrap();
    s.run_until(13).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 RegisterClient[sequence=1]",
            "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n2 t=11 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n2 t=12 ClientRequest[sequence=3, command=x=1, session=2, floor=2]",
        ])
    );
}

#[test]
fn a_refused_retried_keep_alive_goes_to_the_hint() {
    let mut s = setup(
        4,
        retried_client(1, AfterExpiry::Stop, &[]),
        vec![
            (
                N1,
                vec![to4(2, registered(1, 2, N1)), to4(9, refused(2, Some(N3)))],
            ),
            (N3, vec![to4(11, applied(2, N3))]),
        ],
    );
    s.run_until(15).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 RegisterClient[sequence=1]",
            "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n3 t=11 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n3 t=14 ClientRequest[sequence=3, command=keepalive, session=2]",
        ])
    );
    assert_eq!(
        s.timers(),
        strings(&["t=1 start", "t=8 keepalive", "t=13 keepalive"])
    );
}

/// ADR-0030 item 5: the retry timer sends the keep-alive to the server after the one it went to.
#[test]
fn the_keep_alive_retry_timer_moves_on_from_where_it_went() {
    let mut s = setup(
        4,
        retried_client(2, AfterExpiry::Stop, &[]),
        vec![
            (
                N1,
                vec![to4(2, registered(1, 2, N1)), to4(10, refused(3, Some(N3)))],
            ),
            (N3, vec![to4(12, applied(3, N3))]),
        ],
    );
    s.network
        .schedule_input(SimTime::at(9), N4, command("x=1"))
        .unwrap();
    s.run_until(20).unwrap();
    assert_eq!(
        s.requests(),
        strings(&[
            "n1 t=2 RegisterClient[sequence=1]",
            "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n1 t=10 ClientRequest[sequence=3, command=x=1, session=2, floor=2]",
            "n2 t=19 ClientRequest[sequence=2, command=keepalive, session=2]",
            "n3 t=12 ClientRequest[sequence=3, command=x=1, session=2, floor=2]",
        ])
    );
}

#[test]
fn an_expired_keep_alive_is_not_retried() {
    let mut s = setup(
        4,
        retried_client(1, AfterExpiry::Stop, &[]),
        vec![(
            N1,
            vec![to4(2, registered(1, 2, N1)), to4(9, session_expired(2, N1))],
        )],
    );
    s.run_until(30).unwrap();
    assert_eq!(
        s.notes(),
        strings(&[
            "t=3 SessionOpened[session=2, attempts=1]",
            "t=10 SessionLost[session=2]",
        ])
    );
    assert_eq!(s.timers(), strings(&["t=1 start", "t=8 keepalive"]));
    assert!(s.client.borrow().stopped());
}

// ADR-0035 (R20): serializable reads, from Java's `SerializableReadTest`.

#[test]
fn a_serializable_client_reads_at_its_home_and_retries_at_the_next_server() {
    // Home is n3, which answers at once with n2 as hint: the client's guess for writes. The write goes to n2. The
    // second read goes home again and is not answered; at t=10 it goes, with a new number, to the server after n3,
    // n1. A client that sent its reads to its guess would ask n2 first.
    let home = policy(Mode::ExactlyOnce)
        .reading_at_in(N3, ReadMode::Serializable)
        .unwrap();
    let mut s = setup(
        4,
        RaftClient::new(&SERVERS, &["?x", "w", "?x"], home).unwrap(),
        vec![
            (N3, vec![(2, N4, answer(1, Some("1"), 4, N2))]),
            (N2, vec![(4, N4, applied(2, N2))]),
            (N1, vec![(11, N4, unhinted_answer(4, "2", 6))]),
        ],
    );
    s.run_until(13).unwrap();
    assert_eq!(
        strings(&[
            "n1 t=11 ClientQuery[sequence=4, key=x, mode=SERIALIZABLE]",
            "n2 t=4 ClientRequest[sequence=2, command=w]",
            "n3 t=2 ClientQuery[sequence=1, key=x, mode=SERIALIZABLE]",
            "n3 t=6 ClientQuery[sequence=3, key=x, mode=SERIALIZABLE]"
        ]),
        s.requests()
    );
    assert_eq!(
        strings(&[
            "t=3 QueryAnswered[key=x, value=1, index=4, mode=SERIALIZABLE, invokedAt=1, attempts=1]",
            "t=5 CommandCompleted[command=w, attempts=1]",
            "t=12 QueryAnswered[key=x, value=2, index=6, mode=SERIALIZABLE, invokedAt=5, attempts=2]"
        ]),
        s.notes()
    );
}

/// A success naming the index its request ran at (ADR-0036).
fn applied_at(sequence: i64, leader: NodeId, index: i64) -> RaftBody {
    RaftBody::ClientReply {
        index,
        expired: false,
        sequence,
        applied: true,
        leader_hint: Some(leader),
    }
}

/// An idle registered client tracking what it has seen, its keep-alives retried with their numbers or not; n1
/// registers it in session 2 (at t=3) and answers its first keep-alive with index 5 (at t=10).
fn idle_tracking_client(retried: bool) -> (Setup, Rc<RefCell<RaftClient>>) {
    let idle = RaftClient::new(
        &SERVERS,
        &[],
        ClientPolicy::of(Mode::ExactlyOnce, 1, 10)
            .unwrap()
            .with_session(Some(
                SessionPolicy::new(5, AfterExpiry::Stop)
                    .unwrap()
                    .with_retries(retried),
            ))
            .unwrap()
            .with_seen(true)
            .unwrap(),
    )
    .unwrap();
    let s = setup(
        4,
        idle,
        vec![(
            N1,
            vec![
                (
                    2,
                    N4,
                    RaftBody::RegisterReply {
                        sequence: 1,
                        session: 2,
                        leader_hint: Some(N1),
                    },
                ),
                (9, N4, applied_at(2, N1, 5)),
            ],
        )],
    );
    let client = Rc::clone(&s.client);
    (s, client)
}

#[test]
fn a_tracking_client_sends_the_highest_index_any_answer_gave_it() {
    // From Java's SeenTest: a client n4 with home n3, timeout 5, tracking what it has seen; operations a=1, ?a, ?a.
    // Its write goes to its guess n1 with seen=0 (t=2); n1's success names index 7 (at t=3), so the read goes home
    // with seen=7 (t=4); its answer from index 9 (at t=5) makes it 9 for the next read (t=6). A late second answer to
    // the first read, from index 12 (at t=8), completes nothing but is seen too; a third, from index 10 (at t=9),
    // lowers nothing: the next read, retried at t=10 at the server after n3, n1, carries seen=12.
    let tracking = ClientPolicy::of(Mode::ExactlyOnce, 1, 5)
        .unwrap()
        .reading_at_in(N3, ReadMode::Serializable)
        .unwrap()
        .with_seen(true)
        .unwrap();
    let mut s = setup(
        4,
        RaftClient::new(&SERVERS, &["a=1", "?a", "?a"], tracking).unwrap(),
        vec![
            (
                N1,
                vec![
                    (2, N4, applied_at(1, N1, 7)),
                    (11, N4, answer(4, Some("1"), 12, N1)),
                ],
            ),
            (
                N3,
                vec![
                    (4, N4, answer(2, Some("1"), 9, N1)),
                    (7, N4, answer(2, Some("1"), 12, N1)),
                    (8, N4, answer(2, Some("1"), 10, N1)),
                ],
            ),
        ],
    );
    s.run_until(13).unwrap();
    assert_eq!(
        strings(&[
            "n1 t=2 ClientRequest[sequence=1, command=a=1, seen=0]",
            "n1 t=11 ClientQuery[sequence=4, key=a, mode=SERIALIZABLE, seen=12]",
            "n3 t=4 ClientQuery[sequence=2, key=a, mode=SERIALIZABLE, seen=7]",
            "n3 t=6 ClientQuery[sequence=3, key=a, mode=SERIALIZABLE, seen=9]"
        ]),
        s.requests()
    );
    assert_eq!(
        strings(&[
            "t=3 CommandCompleted[command=a=1, attempts=1]",
            "t=5 QueryAnswered[key=a, value=1, index=9, mode=SERIALIZABLE, invokedAt=3, attempts=1]",
            "t=12 QueryAnswered[key=a, value=1, index=12, mode=SERIALIZABLE, invokedAt=5, attempts=2]"
        ]),
        s.notes()
    );
    assert_eq!(12, s.client.borrow().seen());
    // Keep-alives carry it too, with or without retries (ADR-0030); the registration carries nothing.
    for retried in [false, true] {
        let (mut kept, idle) = idle_tracking_client(retried);
        kept.run_until(15).unwrap();
        assert_eq!(
            strings(&[
                "n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2, seen=0]",
                "n1 t=14 ClientRequest[sequence=3, command=keepalive, session=2, seen=5]"
            ]),
            kept.requests()
        );
        assert_eq!(5, idle.borrow().seen());
    }
}
