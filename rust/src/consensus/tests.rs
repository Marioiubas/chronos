//! Tests ported from the Java Raft tests: `RaftNodeTest` (one real server, n1, against scripted peers) for the core
//! algorithm with client commands (R4), PreVote and CheckQuorum (R5), client requests (R6), reads (R7), snapshots (R9), and
//! membership changes (R10, from `MembershipTest`), `RaftValuesTest` for
//! the values and the invariant monitor, and sweeps of the election, replication, partition, and stale-leader demos.
//! The client's own cases are in `client_tests.rs`. Cases for options and later features come with
//! the milestones that port them; Java's case of a foreign message body has no Rust form, since a server's messages
//! are one closed type.

use super::invariants::{self, AppliedState};
use super::node::Server;
use super::*;
use crate::core::{NodeId, SimTime};
use crate::error::Error;
use crate::network::{
    Message, NetworkConditions, NodeBehavior, NodeContext, SimulatedNetwork, Topology, TraceEvent,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

const N1: NodeId = NodeId::of(1);
const N2: NodeId = NodeId::of(2);
const N3: NodeId = NodeId::of(3);
const N4: NodeId = NodeId::of(4);

fn config(min: i64, max: i64, heartbeat: i64) -> RaftConfig {
    RaftConfig::new(min, max, heartbeat).unwrap()
}

fn patient() -> RaftConfig {
    config(50, 60, 10)
}

/// n1 times out at exactly t=6 after any reset and heartbeats every 4 ticks as leader.
fn prompt() -> RaftConfig {
    config(6, 6, 4)
}

fn e(term: i64, command: &str) -> LogEntry {
    LogEntry::new(term, command).unwrap()
}

fn entries(commands: &[&str]) -> Vec<LogEntry> {
    commands.iter().map(|command| e(1, command)).collect()
}

fn request_vote(term: i64, last_log_index: i64, last_log_term: i64) -> RaftBody {
    RaftBody::RequestVote {
        term,
        last_log_index,
        last_log_term,
        transfer: false,
    }
}

fn vote_reply(term: i64, granted: bool) -> RaftBody {
    RaftBody::VoteReply { term, granted }
}

fn append(
    term: i64,
    prev_log_index: i64,
    prev_log_term: i64,
    entries: Vec<LogEntry>,
    leader_commit: i64,
) -> RaftBody {
    RaftBody::AppendEntries {
        term,
        prev_log_index,
        prev_log_term,
        entries,
        leader_commit,
        probe: 0,
    }
}

fn append_reply(term: i64, success: bool, match_index: i64) -> RaftBody {
    RaftBody::AppendReply {
        term,
        success,
        match_index,
        probe: 0,
    }
}

/// A message a scripted peer sends at tick `at` (at >= 1).
pub(super) type Planned = (i64, NodeId, RaftBody);

/// Sends its plan via timers and records what it receives.
pub(super) struct Peer {
    pub(super) plan: Vec<Planned>,
    pub(super) received: Rc<RefCell<Vec<String>>>,
}

impl NodeBehavior<Raft> for Peer {
    fn on_start(&mut self, context: &mut NodeContext<'_, Raft>) -> crate::error::Result<()> {
        for (i, (at, _, _)) in self.plan.iter().enumerate() {
            context.start_timer(&format!("send-{i}"), *at)?;
        }
        Ok(())
    }

    fn on_timer(
        &mut self,
        context: &mut NodeContext<'_, Raft>,
        timer: &str,
    ) -> crate::error::Result<()> {
        let (_, to, body) = &self.plan[timer["send-".len()..].parse::<usize>().unwrap()];
        context.send(*to, body.clone())
    }

    fn on_message(
        &mut self,
        context: &mut NodeContext<'_, Raft>,
        message: &Message<RaftBody>,
    ) -> crate::error::Result<()> {
        let line = format!("t={} {}", context.now()?.ticks(), message.body());
        self.received.borrow_mut().push(line);
        Ok(())
    }
}

struct Cluster {
    network: SimulatedNetwork<Raft>,
    subject: Rc<RefCell<RaftNode>>,
    peers: BTreeMap<NodeId, Rc<RefCell<Vec<String>>>>,
}

impl Cluster {
    fn run_until(&mut self, ticks: u64) -> crate::error::Result<u64> {
        self.network.run_until(SimTime::at(ticks), 1000)
    }

    fn received(&self, peer: NodeId) -> Vec<String> {
        self.peers[&peer].borrow().clone()
    }

    fn state(&self) -> RaftState {
        self.subject.borrow().state()
    }

    fn log(&self) -> Vec<LogEntry> {
        self.subject.borrow().log().to_vec()
    }

    fn applied(&self) -> Vec<String> {
        self.subject.borrow().applied_commands().to_vec()
    }

    fn commit(&self) -> i64 {
        self.subject.borrow().commit_index()
    }

    /// The notes of one kind, as the trace prints them.
    fn observed(&self, kind: fn(&RaftNote) -> bool) -> Vec<String> {
        self.network
            .trace()
            .iter()
            .filter_map(|event| match event {
                TraceEvent::Observed(time, _, note) if kind(note) => {
                    Some(format!("t={} {note}", time.ticks()))
                }
                _ => None,
            })
            .collect()
    }
}

fn applied_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::Applied { .. })
}

fn appended_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::Appended { .. })
}

/// n1 is the RaftNode under test, a server among `members`; n2..nN are scripted peers. All links have latency 1.
fn cluster_of(
    size: i32,
    members: &[NodeId],
    config: RaftConfig,
    log: Vec<LogEntry>,
    plans: Vec<(NodeId, Vec<Planned>)>,
) -> Cluster {
    let servers: BTreeSet<NodeId> = members.iter().copied().collect();
    let node = RaftNode::new(
        config,
        &servers,
        Membership::of(servers.iter().copied()),
        log,
    )
    .unwrap();
    cluster_with(size, node, plans)
}

/// n1 is the prepared `node`; n2..nN are scripted peers. All links have latency 1.
fn cluster_with(size: i32, node: RaftNode, plans: Vec<(NodeId, Vec<Planned>)>) -> Cluster {
    let subject = Rc::new(RefCell::new(node));
    let mut plans: BTreeMap<NodeId, Vec<Planned>> = plans.into_iter().collect();
    let mut peers = BTreeMap::new();
    let mut network = SimulatedNetwork::new(
        Topology::full_mesh(size, 1).unwrap(),
        |id| -> Box<dyn NodeBehavior<Raft>> {
            if id == N1 {
                return Box::new(Server(Rc::clone(&subject)));
            }
            let received = Rc::new(RefCell::new(Vec::new()));
            peers.insert(id, Rc::clone(&received));
            Box::new(Peer {
                plan: plans.remove(&id).unwrap_or_default(),
                received,
            })
        },
        NetworkConditions::FIXED,
    );
    network.start().unwrap();
    Cluster {
        network,
        subject,
        peers,
    }
}

fn cluster(
    size: i32,
    config: RaftConfig,
    log: Vec<LogEntry>,
    plans: Vec<(NodeId, Vec<Planned>)>,
) -> Cluster {
    let members: Vec<NodeId> = (1..=size as u32).map(NodeId::of).collect();
    cluster_of(size, &members, config, log, plans)
}

fn state(term: i64, role: Role, voted_for: Option<NodeId>, leader: Option<NodeId>) -> RaftState {
    RaftState {
        term,
        role,
        voted_for,
        leader,
    }
}

fn strings(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

/// The tick a received line starts with.
fn tick(line: &str) -> u64 {
    line[2..line.find(' ').unwrap()].parse().unwrap()
}

#[test]
fn grants_at_most_one_vote_per_term() {
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![
            (N2, vec![(1, N1, request_vote(1, 0, 0))]),
            (N3, vec![(2, N1, request_vote(1, 0, 0))]),
        ],
    );
    c.run_until(10).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&["t=3 VoteReply[term=1, granted=true]"])
    );
    assert_eq!(
        c.received(N3),
        strings(&["t=4 VoteReply[term=1, granted=false]"])
    );
    assert_eq!(c.state(), state(1, Role::Follower, Some(N2), None));
}

#[test]
fn refuses_stale_terms_and_reports_its_own_term() {
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![
            (N2, vec![(1, N1, request_vote(5, 0, 0))]),
            (
                N3,
                vec![
                    (2, N1, request_vote(3, 0, 0)),
                    (3, N1, append(4, 0, 0, vec![], 0)),
                ],
            ),
        ],
    );
    c.run_until(10).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&["t=3 VoteReply[term=5, granted=true]"])
    );
    assert_eq!(
        c.received(N3),
        strings(&[
            "t=4 VoteReply[term=5, granted=false]",
            "t=5 AppendReply[term=5, success=false, matchIndex=0]"
        ])
    );
    assert_eq!(c.state(), state(5, Role::Follower, Some(N2), None));
}

#[test]
fn refuses_candidates_with_less_up_to_date_logs() {
    // n1's log ends at (index 1, term 2).
    let mut c = cluster(
        3,
        patient(),
        vec![e(2, "x")],
        vec![
            (N2, vec![(1, N1, request_vote(3, 5, 1))]),
            (N3, vec![(2, N1, request_vote(3, 1, 2))]),
        ],
    );
    c.run_until(10).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&["t=3 VoteReply[term=3, granted=false]"])
    );
    assert_eq!(
        c.received(N3),
        strings(&["t=4 VoteReply[term=3, granted=true]"])
    );
    assert_eq!(c.state(), state(3, Role::Follower, Some(N3), None));
}

#[test]
fn candidate_steps_down_for_same_term_leader() {
    // n1 times out at t=3 (term 1); n2 claims leadership of term 1 at t=4.
    let mut c = cluster(
        3,
        config(3, 3, 1),
        vec![],
        vec![(N2, vec![(4, N1, append(1, 0, 0, vec![], 0))])],
    );
    c.run_until(5).unwrap();
    // Still voted for itself in term 1 (a vote lasts the whole term), now following n2.
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), Some(N2)));
    c.run_until(6).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&[
            "t=4 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]",
            "t=6 AppendReply[term=1, success=true, matchIndex=0]"
        ])
    );
}

#[test]
fn leader_steps_down_on_higher_term_and_stops_heartbeats() {
    // n1 times out at t=3, n2's vote arrives at t=5 (2 of 3), n3 starts term 7 at t=9 with a log as up to date as
    // n1's (which holds the term-1 no-op).
    let mut c = cluster(
        3,
        config(3, 3, 1),
        vec![],
        vec![
            (N2, vec![(4, N1, vote_reply(1, true))]),
            (N3, vec![(8, N1, request_vote(7, 1, 1))]),
        ],
    );
    c.run_until(5).unwrap();
    assert_eq!(c.state().role, Role::Leader);
    c.run_until(11).unwrap();
    assert_eq!(c.state(), state(7, Role::Follower, Some(N3), None));
    let mut last_heartbeat = 0;
    for line in c.received(N2) {
        if line.contains("AppendEntries") {
            assert!(line.contains("AppendEntries[term=1"));
            last_heartbeat = tick(&line);
        }
    }
    // Heartbeats every tick from t=5 arrive one tick later; none are sent after stepping down at t=9.
    assert!((9..=10).contains(&last_heartbeat));
}

#[test]
fn stale_and_duplicate_votes_do_not_count() {
    // Five members: n1 needs 3 distinct votes. It becomes a candidate at t=5.
    let mut c = cluster(
        5,
        config(5, 5, 1),
        vec![],
        vec![
            (
                N2,
                vec![(6, N1, vote_reply(1, true)), (7, N1, vote_reply(1, true))],
            ),
            (N3, vec![(6, N1, vote_reply(0, true))]),
        ],
    );
    c.run_until(9).unwrap();
    assert_eq!(c.state(), state(1, Role::Candidate, Some(N1), None));
}

#[test]
fn majority_of_distinct_votes_elects_and_heartbeats_at_once() {
    let mut c = cluster(
        5,
        config(5, 5, 1),
        vec![],
        vec![
            (N2, vec![(6, N1, vote_reply(1, true))]),
            (N3, vec![(6, N1, vote_reply(1, true))]),
        ],
    );
    c.run_until(8).unwrap();
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    // The new leader's first AppendEntries already carries its term-1 no-op.
    assert_eq!(c.log(), vec![e(1, NOOP)]);
    assert!(c.received(N4).contains(&format!(
        "t=8 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[{}], leaderCommit=0]",
        e(1, NOOP)
    )));
}

#[test]
fn half_of_an_even_cluster_is_not_a_majority() {
    // Four members: self + n2 is 2 of 4, a tie, not a majority; n3's vote at t=8 makes 3 of 4.
    let mut c = cluster(
        4,
        config(5, 5, 1),
        vec![],
        vec![
            (N2, vec![(6, N1, vote_reply(1, true))]),
            (N3, vec![(8, N1, vote_reply(1, true))]),
        ],
    );
    c.run_until(8).unwrap();
    assert_eq!(c.state(), state(1, Role::Candidate, Some(N1), None));
    c.run_until(9).unwrap();
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
}

#[test]
fn rejects_non_members_and_outsiders() {
    let mut outsider = cluster_of(
        3,
        &[N1, N2],
        patient(),
        vec![],
        vec![(N3, vec![(1, N1, request_vote(1, 0, 0))])],
    );
    assert_eq!(
        outsider.run_until(5),
        Err(Error::Argument(
            "Message from n3, which is not a server".into()
        ))
    );
    assert!(outsider.network.failed());
    let only_n2: BTreeSet<NodeId> = [N2].into();
    let mut not_a_member = SimulatedNetwork::new(
        Topology::full_mesh(2, 1).unwrap(),
        |_| -> Box<dyn NodeBehavior<Raft>> {
            let node = RaftNode::new(patient(), &only_n2, Membership::of([N2]), vec![]).unwrap();
            Box::new(Server(Rc::new(RefCell::new(node))))
        },
        NetworkConditions::FIXED,
    );
    not_a_member.start().unwrap();
    assert_eq!(
        not_a_member.run_until(SimTime::at(5), 100),
        Err(Error::State("n1 is not one of the servers [n2]".into()))
    );
}

#[test]
fn follower_checks_consistency_before_appending() {
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![(
            N2,
            vec![
                (1, N1, append(1, 0, 0, entries(&["a"]), 0)),
                // A gap: n1 has no entry 2 yet.
                (2, N1, append(1, 2, 1, entries(&["c"]), 0)),
                // A term mismatch: n1's entry 1 has term 1, not 2.
                (3, N1, append(1, 1, 2, entries(&["c"]), 0)),
                (4, N1, append(1, 1, 1, entries(&["b"]), 0)),
            ],
        )],
    );
    c.run_until(10).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&[
            "t=3 AppendReply[term=1, success=true, matchIndex=1]",
            "t=4 AppendReply[term=1, success=false, matchIndex=0]",
            "t=5 AppendReply[term=1, success=false, matchIndex=0]",
            "t=6 AppendReply[term=1, success=true, matchIndex=2]"
        ])
    );
    assert_eq!(c.log(), entries(&["a", "b"]));
    assert_eq!(c.state(), state(1, Role::Follower, None, Some(N2)));
}

#[test]
fn conflicts_are_replaced_but_reordered_messages_erase_nothing() {
    // n1's durable log ends with an uncommitted term-2 entry that the term-3 leader lacks.
    let initial = vec![e(1, "a"), e(1, "b"), e(2, "c")];
    let mut c = cluster(
        3,
        patient(),
        initial,
        vec![(
            N2,
            vec![
                (1, N1, append(3, 1, 1, vec![e(1, "b"), e(3, "x")], 0)),
                // An older message delayed in the network: its entries are a prefix of the log.
                (2, N1, append(3, 1, 1, vec![e(1, "b")], 0)),
            ],
        )],
    );
    c.run_until(10).unwrap();
    assert_eq!(c.log(), vec![e(1, "a"), e(1, "b"), e(3, "x")]);
    assert_eq!(
        c.received(N2),
        strings(&[
            "t=3 AppendReply[term=3, success=true, matchIndex=3]",
            "t=4 AppendReply[term=3, success=true, matchIndex=2]"
        ])
    );
}

#[test]
fn follower_commit_is_bounded_by_the_last_new_entry() {
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![(
            N2,
            vec![
                (1, N1, append(1, 0, 0, entries(&["a", "b", "c"]), 0)),
                // leaderCommit 3, but this message only vouches for entries up to index 1.
                (2, N1, append(1, 1, 1, vec![], 3)),
                (3, N1, append(1, 3, 1, vec![], 3)),
                // A late, lower leaderCommit never moves commitIndex back.
                (4, N1, append(1, 0, 0, vec![], 1)),
            ],
        )],
    );
    c.run_until(3).unwrap();
    assert_eq!(c.commit(), 1);
    assert_eq!(c.applied(), strings(&["a"]));
    c.run_until(10).unwrap();
    assert_eq!(c.commit(), 3);
    assert_eq!(c.applied(), strings(&["a", "b", "c"]));
    assert_eq!(
        c.observed(applied_notes),
        strings(&[
            "t=3 EntryApplied[index=1, term=1, command=a]",
            "t=4 EntryApplied[index=2, term=1, command=b]",
            "t=4 EntryApplied[index=3, term=1, command=c]"
        ])
    );
}

#[test]
fn refuses_to_truncate_committed_entries() {
    // A faulty term-2 "leader" contradicts an entry n1 already committed.
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![(
            N2,
            vec![
                (1, N1, append(1, 0, 0, entries(&["a"]), 1)),
                (2, N1, append(2, 0, 0, vec![e(2, "z")], 0)),
            ],
        )],
    );
    // A state Raft rules out (ADR-0038): without a disk it fails the run all the same.
    assert_eq!(
        c.run_until(10),
        Err(Error::Impossible(
            "Refusing to truncate committed entry 1".into()
        ))
    );
    assert!(c.network.failed());
    assert_eq!(c.log(), entries(&["a"]));
}

#[test]
fn leader_commits_earlier_terms_only_through_its_noop() {
    // n2 leads term 1 and gives n1 one entry, then falls silent. n1 times out at t=8, n3's vote makes it leader of
    // term 2 at t=10, and n3 acknowledges in two steps.
    let mut c = cluster(
        3,
        prompt(),
        vec![],
        vec![
            (
                N2,
                vec![
                    (1, N1, append(1, 0, 0, entries(&["old"]), 0)),
                    // A stale term-1 acknowledgement that must not count in term 2.
                    (11, N1, append_reply(1, true, 2)),
                ],
            ),
            (
                N3,
                vec![
                    (9, N1, vote_reply(2, true)),
                    (11, N1, append_reply(2, true, 1)),
                    (12, N1, append_reply(2, true, 2)),
                ],
            ),
        ],
    );
    c.run_until(12).unwrap();
    assert_eq!(c.state(), state(2, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(c.log(), vec![e(1, "old"), e(2, NOOP)]);
    // Index 1 is on a majority (n1, n3) but from term 1, so it cannot commit by counting.
    assert_eq!(c.commit(), 0);
    c.run_until(13).unwrap();
    assert_eq!(c.commit(), 2);
    assert_eq!(c.applied(), strings(&["old", NOOP]));
    c.run_until(15).unwrap();
    let to_n2 = c.received(N2);
    assert!(to_n2.contains(&"t=9 RequestVote[term=2, lastLogIndex=1, lastLogTerm=1]".to_string()));
    // The heartbeat at t=14 carries the new commit index to n2, which never acknowledged.
    assert!(to_n2.contains(&format!(
        "t=15 AppendEntries[term=2, prevLogIndex=1, prevLogTerm=1, entries=[{}], leaderCommit=2]",
        e(2, NOOP)
    )));
    assert_eq!(
        c.observed(appended_notes),
        strings(&["t=10 EntryAppended[index=2, term=2, command=noop]"])
    );
}

fn command(text: &str) -> RaftBody {
    RaftBody::ClientCommand {
        command: text.to_string(),
    }
}

fn rejected_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::CommandRejected { .. })
}

#[test]
fn leader_batches_entries_and_continues_after_replies() {
    // n1 leads term 1 from t=8; twenty commands arrive at t=9; n2 acknowledges one batch.
    let mut c = cluster(
        3,
        prompt(),
        vec![],
        vec![(
            N2,
            vec![
                (7, N1, vote_reply(1, true)),
                (
                    10,
                    N1,
                    append_reply(1, true, MAX_ENTRIES_PER_MESSAGE as i64),
                ),
            ],
        )],
    );
    let mut commands = vec![NOOP.to_string()];
    for i in 1..=20 {
        commands.push(format!("c{i}"));
        c.network
            .schedule_input(SimTime::at(9), N1, command(&format!("c{i}")))
            .unwrap();
    }
    c.run_until(12).unwrap();
    let to_n2 = c.received(N2);
    let listed = |from: usize, to: usize| {
        let batch: Vec<String> = commands[from..to]
            .iter()
            .map(|c| e(1, c).to_string())
            .collect();
        format!("[{}]", batch.join(", "))
    };
    assert_eq!(
        to_n2
            .iter()
            .rfind(|line| line.starts_with("t=10 "))
            .unwrap(),
        &format!(
            "t=10 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries={}, leaderCommit=0]",
            listed(0, 16)
        )
    );
    // The reply at t=11 commits the first batch and immediately triggers the rest.
    assert!(to_n2.contains(&format!(
        "t=12 AppendEntries[term=1, prevLogIndex=16, prevLogTerm=1, entries={}, leaderCommit=16]",
        listed(16, 21)
    )));
    assert_eq!(c.commit(), 16);
    assert_eq!(c.applied(), commands[..16].to_vec());
    assert_eq!(c.log().len(), 21);
}

#[test]
fn non_leaders_reject_commands_visibly() {
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![(N2, vec![(1, N1, append(1, 0, 0, vec![], 0))])],
    );
    c.network
        .schedule_input(SimTime::at(1), N1, command("early"))
        .unwrap();
    c.network
        .schedule_input(SimTime::at(3), N1, command("late"))
        .unwrap();
    // Java's foreign input is a Note; here, a server message handed over as input.
    c.network
        .schedule_input(SimTime::at(4), N1, vote_reply(1, true))
        .unwrap();
    c.run_until(3).unwrap();
    assert_eq!(
        c.observed(rejected_notes),
        strings(&[
            "t=1 CommandRejected[command=early, leaderHint=null]",
            "t=3 CommandRejected[command=late, leaderHint=n2]",
        ])
    );
    assert!(c.log().is_empty());
    assert!(matches!(c.run_until(5), Err(Error::Argument(_))));
}

#[test]
fn a_client_command_is_no_server_message() {
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![(N2, vec![(1, N1, command("x=1"))])],
    );
    assert!(matches!(c.run_until(3), Err(Error::Argument(_))));
}

#[test]
fn convergence_and_leaders_among_a_side() {
    let mut cluster = RaftCluster::new(
        Topology::full_mesh(5, 2).unwrap(),
        RaftConfig::new(20, 40, 8).unwrap(),
        NetworkConditions::FIXED,
    )
    .unwrap();
    cluster
        .network_mut()
        .run_until(SimTime::at(60), 100_000)
        .unwrap();
    let leader = cluster.current_leader().unwrap();
    let others: Vec<NodeId> = cluster
        .members()
        .into_iter()
        .filter(|&id| id != leader)
        .collect();
    assert_eq!(
        cluster.current_leader_among(&[leader]).unwrap(),
        Some(leader)
    );
    assert_eq!(cluster.current_leader_among(&others).unwrap(), None);
    assert!(cluster.current_leader_among(&[NodeId::of(9)]).is_err());
    cluster
        .network_mut()
        .schedule_input(SimTime::at(60), leader, command("x=1"))
        .unwrap();
    // The entry is on the leader alone right after it is appended, then everywhere and applied.
    cluster
        .network_mut()
        .run_until(SimTime::at(60), 100_000)
        .unwrap();
    assert!(!cluster.converged().unwrap());
    cluster
        .network_mut()
        .run_until(SimTime::at(100), 100_000)
        .unwrap();
    assert!(cluster.converged().unwrap());
    assert_eq!(cluster.violations().unwrap(), Vec::<String>::new());
}

#[test]
fn leader_backs_off_one_entry_but_never_below_match() {
    // n1 holds [a, b], leads term 1 from t=8, and appends its no-op at index 3.
    let mut c = cluster(
        3,
        prompt(),
        entries(&["a", "b"]),
        vec![(
            N2,
            vec![
                (7, N1, vote_reply(1, true)),
                (9, N1, append_reply(1, false, 0)),
                (10, N1, append_reply(1, false, 0)),
                (11, N1, append_reply(1, false, 0)),
                (12, N1, append_reply(1, true, 3)),
                // An older success and a failure, both delayed past the success: neither may lower the match, so the
                // failure cannot push nextIndex below 4.
                (13, N1, append_reply(1, true, 1)),
                (14, N1, append_reply(1, false, 0)),
            ],
        )],
    );
    c.run_until(18).unwrap();
    let to_n2 = c.received(N2);
    let listed = |commands: &[&str]| super::values::Listed(&entries(commands)).to_string();
    assert!(to_n2.contains(&format!(
        "t=11 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries={}, leaderCommit=0]",
        listed(&["b", NOOP])
    )));
    assert!(to_n2.contains(&format!(
        "t=12 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries={}, leaderCommit=0]",
        listed(&["a", "b", NOOP])
    )));
    assert!(to_n2.contains(
        &"t=16 AppendEntries[term=1, prevLogIndex=3, prevLogTerm=1, entries=[], leaderCommit=3]"
            .to_string()
    ));
    for line in &to_n2 {
        if line.contains("AppendEntries") && tick(line) >= 14 {
            assert!(line.contains("prevLogIndex=3"), "{line}");
        }
    }
    assert_eq!(c.commit(), 3);
    assert_eq!(c.applied(), strings(&["a", "b", NOOP]));
}

#[test]
fn recovery_keeps_durable_state_and_rebuilds_the_state_machine() {
    // n1 votes for n3 in term 1, then n2 (term-1 leader) replicates and commits two entries.
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![
            (N3, vec![(1, N1, request_vote(1, 0, 0))]),
            (
                N2,
                vec![
                    (2, N1, append(1, 0, 0, entries(&["a", "b"]), 2)),
                    (8, N1, append(1, 2, 1, vec![], 2)),
                ],
            ),
        ],
    );
    c.network.schedule_crash(SimTime::at(5), N1).unwrap();
    c.network.schedule_recover(SimTime::at(7), N1).unwrap();
    c.run_until(4).unwrap();
    assert_eq!(c.applied(), strings(&["a", "b"]));
    c.run_until(7).unwrap();
    // Durable: term, vote, log. Volatile: role, leader, commit, and the state machine.
    assert_eq!(c.state(), state(1, Role::Follower, Some(N3), None));
    assert_eq!(c.log(), entries(&["a", "b"]));
    assert_eq!(c.commit(), 0);
    assert!(c.applied().is_empty());
    c.run_until(10).unwrap();
    assert_eq!(c.applied(), strings(&["a", "b"]));
    assert_eq!(
        c.observed(applied_notes),
        strings(&[
            "t=3 EntryApplied[index=1, term=1, command=a]",
            "t=3 EntryApplied[index=2, term=1, command=b]",
            "t=9 EntryApplied[index=1, term=1, command=a]",
            "t=9 EntryApplied[index=2, term=1, command=b]"
        ])
    );
    assert!(violations(c.network.trace(), 3).is_empty());
}

#[test]
fn recovered_leader_returns_as_a_follower() {
    // n1 leads term 1 from t=8, crashes at t=9, and recovers at t=10.
    let mut c = cluster(
        3,
        prompt(),
        vec![],
        vec![(N2, vec![(7, N1, vote_reply(1, true))])],
    );
    c.network.schedule_crash(SimTime::at(9), N1).unwrap();
    c.network.schedule_recover(SimTime::at(10), N1).unwrap();
    c.run_until(8).unwrap();
    assert_eq!(c.state().role, Role::Leader);
    c.run_until(10).unwrap();
    // The vote and log are durable; leadership is not.
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), None));
    assert_eq!(c.log(), vec![e(1, NOOP)]);
    // With no heartbeats it times out at t=16 like any follower and runs for term 2.
    c.run_until(17).unwrap();
    assert!(!c.network.failed());
    assert_eq!(c.state(), state(2, Role::Candidate, Some(N1), None));
    for line in c.received(N2) {
        assert!(
            !(tick(&line) > 10 && line.contains("AppendEntries")),
            "{line}"
        );
    }
}

#[test]
fn half_of_an_even_cluster_cannot_commit() {
    // Four members: n1 leads term 1 from t=8 with votes from n2 and n3 (3 of 4). n2's acknowledgement makes 2 of 4
    // copies of the no-op, a tie; n3's makes 3 of 4.
    let mut c = cluster(
        4,
        prompt(),
        vec![],
        vec![
            (
                N2,
                vec![
                    (7, N1, vote_reply(1, true)),
                    (9, N1, append_reply(1, true, 1)),
                ],
            ),
            (
                N3,
                vec![
                    (7, N1, vote_reply(1, true)),
                    (10, N1, append_reply(1, true, 1)),
                ],
            ),
        ],
    );
    c.run_until(10).unwrap();
    assert_eq!(c.state().role, Role::Leader);
    assert_eq!(c.commit(), 0);
    c.run_until(11).unwrap();
    assert_eq!(c.commit(), 1);
    assert_eq!(c.applied(), strings(&[NOOP]));
}

// RaftValuesTest

#[test]
fn log_position_implements_the_up_to_date_rule() {
    let empty = LogPosition::EMPTY;
    let short_old = LogPosition::new(1, 1).unwrap();
    let long_old = LogPosition::new(5, 1).unwrap();
    let short_new = LogPosition::new(1, 2).unwrap();
    assert!(empty.is_at_least_as_up_to_date_as(&empty));
    assert!(short_old.is_at_least_as_up_to_date_as(&empty));
    assert!(!empty.is_at_least_as_up_to_date_as(&short_old));
    assert!(short_new.is_at_least_as_up_to_date_as(&long_old));
    assert!(!long_old.is_at_least_as_up_to_date_as(&short_new));
    assert!(long_old.is_at_least_as_up_to_date_as(&short_old));
    assert!(!short_old.is_at_least_as_up_to_date_as(&long_old));
    assert!(long_old.is_at_least_as_up_to_date_as(&LogPosition::new(5, 1).unwrap()));
}

#[test]
fn values_reject_invalid_fields() {
    assert!(LogPosition::new(0, 1).is_err());
    assert!(LogPosition::new(1, 0).is_err());
    assert!(LogPosition::new(-1, -1).is_err());
    assert!(LogEntry::new(0, "x").is_err());
    assert!(RaftConfig::new(10, 20, 10).is_err());
    assert!(RaftConfig::new(10, 9, 5).is_err());
    assert!(RaftConfig::new(10, 20, 0).is_err());
    assert!(request_vote(0, 0, 0).checked().is_err());
    assert!(request_vote(1, 2, 0).checked().is_err());
    assert!(vote_reply(-1, true).checked().is_err());
    assert!(append(1, 0, 0, vec![], -1).checked().is_err());
    assert!(append_reply(1, true, -1).checked().is_err());
    let members: BTreeSet<NodeId> = [N1, N2].into();
    let ok = config(10, 20, 5);
    assert!(RaftNode::new(ok, &BTreeSet::new(), Membership::EMPTY, vec![]).is_err());
    assert_eq!(
        RaftNode::new(ok, &members, Membership::of([N3]), vec![]).unwrap_err(),
        Error::Argument("Bootstrap members n3 must be among the servers [n1, n2]".into())
    );
    assert!(RaftNode::new(
        ok,
        &members,
        Membership::of([N1, N2]),
        vec![e(2, "a"), e(1, "b")]
    )
    .is_err());
    // Options are checked as in Java, with its messages.
    let lease_alone = RaftConfig {
        lease_bound: 1500,
        ..ok
    };
    assert_eq!(
        lease_alone.checked().unwrap_err(),
        Error::Argument("A lease needs the vote lease or PreVote (ADR-0024)".into())
    );
    assert!(ok.is_core());
    assert!(!RaftConfig {
        pre_vote: true,
        ..ok
    }
    .is_core());
}

#[test]
fn memberships_count_only_members() {
    let three = Membership::of([N1, N2, N3]);
    assert!(three.is_majority(&[N1, N2]));
    assert!(!three.is_majority(&[N1, N4]));
    assert!(!Membership::of([N1, N2, N3, N4]).is_majority(&[N1, N2]));
    assert_eq!(three.to_string(), "n1,n2,n3");
    assert_eq!(Membership::EMPTY.to_string(), "-");
    assert!(Membership::EMPTY.is_empty());
}

fn observed(tick: u64, node: u32, note: RaftNote) -> TraceEvent<Raft> {
    TraceEvent::Observed(SimTime::at(tick), NodeId::of(node), note)
}

/// A RaftState observation; 0 means "none" for the vote and leader.
fn noted(
    tick: u64,
    node: u32,
    term: i64,
    role: Role,
    voted_for: u32,
    leader: u32,
) -> TraceEvent<Raft> {
    let some = |n: u32| if n == 0 { None } else { Some(NodeId::of(n)) };
    observed(
        tick,
        node,
        RaftNote::State(state(term, role, some(voted_for), some(leader))),
    )
}

fn applied(tick: u64, node: u32, index: i64, term: i64, command: &str) -> TraceEvent<Raft> {
    observed(
        tick,
        node,
        RaftNote::Applied {
            expired: false,
            time: 0,
            index,
            term,
            command: command.to_string(),
            request: None,
            duplicate: false,
            membership: None,
        },
    )
}

fn recovered(tick: u64, node: u32) -> TraceEvent<Raft> {
    TraceEvent::Recovered(SimTime::at(tick), NodeId::of(node))
}

/// Java's `RaftInvariants.violations(trace, size)`: every node n1..n`size` a member from the start.
fn violations(trace: &[TraceEvent<Raft>], size: u32) -> Vec<String> {
    let members = Membership::of((1..=size).map(NodeId::of));
    let bootstraps = (1..=size)
        .map(|n| (NodeId::of(n), members.clone()))
        .collect();
    invariants::violations(trace, &bootstraps).unwrap()
}

fn assert_single_violation(fragment: &str, trace: Vec<TraceEvent<Raft>>) {
    let found = violations(&trace, 5);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains(fragment), "{found:?}");
}

fn legitimate() -> Vec<TraceEvent<Raft>> {
    vec![
        noted(1, 1, 1, Role::Candidate, 1, 0),
        noted(2, 2, 1, Role::Follower, 1, 0),
        noted(2, 3, 1, Role::Follower, 1, 0),
        noted(3, 1, 1, Role::Leader, 1, 1),
    ]
}

fn with(mut trace: Vec<TraceEvent<Raft>>, extra: TraceEvent<Raft>) -> Vec<TraceEvent<Raft>> {
    trace.push(extra);
    trace
}

#[test]
fn monitor_accepts_a_legitimate_election() {
    let trace = with(legitimate(), noted(4, 2, 1, Role::Follower, 1, 1));
    assert!(violations(&trace, 5).is_empty());
    assert_eq!(invariants::leaders(&trace), BTreeMap::from([(1, N1)]));
}

#[test]
fn monitor_reports_each_fabricated_violation() {
    assert_single_violation(
        "second leader in term 1",
        with(legitimate(), noted(4, 4, 1, Role::Leader, 4, 4)),
    );
    assert_single_violation(
        "term decreased from 1 to 0",
        with(legitimate(), noted(4, 2, 0, Role::Follower, 0, 0)),
    );
    assert_single_violation(
        "changed its term-1 vote from n1 to n4",
        with(legitimate(), noted(4, 3, 1, Role::Follower, 4, 0)),
    );
    // PreVote (ADR-0012): a pre-candidate keeps the term of its previous state.
    assert!(violations(
        &with(legitimate(), noted(4, 2, 1, Role::PreCandidate, 1, 0)),
        5
    )
    .is_empty());
    assert_single_violation(
        "became a pre-candidate in term 2 after term 1",
        with(legitimate(), noted(4, 2, 2, Role::PreCandidate, 0, 0)),
    );
    assert_single_violation(
        "became a pre-candidate in term 1 without an earlier state",
        with(legitimate(), noted(4, 4, 1, Role::PreCandidate, 0, 0)),
    );
    // CheckQuorum (ADR-0013): a leader may step down in its own term, but never lead it again, not even after a
    // crash and recovery.
    let stepped_down = with(legitimate(), noted(4, 1, 1, Role::Follower, 1, 0));
    assert!(violations(&stepped_down, 5).is_empty());
    assert_single_violation(
        "leads term 1 again after its leadership of that term ended",
        with(stepped_down, noted(5, 1, 1, Role::Leader, 1, 1)),
    );
    let recovered_leader = with(
        with(legitimate(), recovered(4, 1)),
        noted(4, 1, 1, Role::Follower, 1, 0),
    );
    assert_single_violation(
        "leads term 1 again after its leadership of that term ended",
        with(recovered_leader, noted(5, 1, 1, Role::Leader, 1, 1)),
    );
    // Leading the next term after an election is fine.
    let next_term = vec![
        noted(1, 1, 1, Role::Candidate, 1, 0),
        noted(2, 2, 1, Role::Follower, 1, 0),
        noted(2, 3, 1, Role::Follower, 1, 0),
        noted(3, 1, 1, Role::Leader, 1, 1),
        noted(4, 1, 1, Role::Follower, 1, 0),
        noted(5, 1, 2, Role::Candidate, 1, 0),
        noted(6, 2, 2, Role::Follower, 1, 0),
        noted(6, 3, 2, Role::Follower, 1, 0),
        noted(7, 1, 2, Role::Leader, 1, 1),
    ];
    assert!(violations(&next_term, 5).is_empty());
    let tie = || {
        vec![
            noted(1, 1, 1, Role::Candidate, 1, 0),
            noted(2, 2, 1, Role::Follower, 1, 0),
            noted(3, 1, 1, Role::Leader, 1, 1),
        ]
    };
    assert_single_violation("with only 2 observed votes of 5", tie());
    // Half of an even cluster is a tie, not a majority.
    let found = violations(&tie(), 4);
    assert_eq!(
        found,
        vec!["t=3 n1: leader in term 1 with only 2 observed votes of 4".to_string()]
    );
}

#[test]
fn monitor_accepts_ordered_apply_and_restart_after_recovery() {
    let trace = vec![
        applied(1, 1, 1, 1, "a"),
        applied(2, 2, 1, 1, "a"),
        applied(3, 1, 2, 1, "b"),
        recovered(4, 1),
        applied(5, 1, 1, 1, "a"),
        applied(6, 1, 2, 1, "b"),
    ];
    assert!(violations(&trace, 3).is_empty());
}

#[test]
fn monitor_reports_state_machine_and_apply_order_violations() {
    assert_single_violation(
        "applied LogEntry[term=1, command=z] at index 1 where LogEntry[term=1, command=a]",
        vec![applied(1, 1, 1, 1, "a"), applied(2, 2, 1, 1, "z")],
    );
    assert_single_violation(
        "applied LogEntry[term=2, command=a] at index 1 where LogEntry[term=1, command=a]",
        vec![applied(1, 1, 1, 1, "a"), applied(2, 2, 1, 2, "a")],
    );
    assert_single_violation(
        "applied index 2 but its next index was 1",
        vec![applied(1, 1, 2, 1, "b")],
    );
    assert_single_violation(
        "applied index 1 but its next index was 2",
        vec![applied(1, 1, 1, 1, "a"), applied(2, 1, 1, 1, "a")],
    );
    // A recovery of another node does not restart this one.
    assert_single_violation(
        "applied index 1 but its next index was 2",
        vec![
            applied(1, 1, 1, 1, "a"),
            recovered(2, 2),
            applied(3, 1, 1, 1, "a"),
        ],
    );
}

/// Final logs of n1, n2, n3, ... in argument order, each starting at index 1.
fn logs(
    logs: Vec<Vec<LogEntry>>,
) -> (
    BTreeMap<NodeId, Vec<LogEntry>>,
    BTreeMap<NodeId, i64>,
    Membership,
) {
    let by_node: BTreeMap<NodeId, Vec<LogEntry>> = logs
        .into_iter()
        .enumerate()
        .map(|(i, log)| (NodeId::of(i as u32 + 1), log))
        .collect();
    let offsets = by_node.keys().map(|&id| (id, 0)).collect();
    let members = Membership::of(by_node.keys().copied());
    (by_node, offsets, members)
}

fn log_violations(
    final_logs: Vec<Vec<LogEntry>>,
    trace: Vec<TraceEvent<Raft>>,
) -> crate::error::Result<Vec<String>> {
    let (by_node, offsets, members) = logs(final_logs);
    invariants::log_violations(&by_node, &offsets, &members, &trace)
}

#[test]
fn log_monitor_accepts_consistent_final_logs() {
    let trace = vec![
        noted(1, 1, 1, Role::Leader, 1, 1),
        applied(2, 1, 1, 1, "a"),
        applied(3, 2, 2, 1, "b"),
    ];
    // n3 holds an uncommitted entry x after the shared prefix [a]: allowed, since b is still on a majority (n1, n2)
    // and in the last leader's log (n1).
    let found = log_violations(
        vec![
            vec![e(1, "a"), e(1, "b")],
            vec![e(1, "a"), e(1, "b")],
            vec![e(1, "a"), e(2, "x")],
        ],
        trace,
    );
    assert_eq!(found, Ok(vec![]));
}

#[test]
fn log_monitor_reports_each_fabricated_violation() {
    let leader = || noted(1, 1, 1, Role::Leader, 1, 1);
    assert_eq!(
        log_violations(
            vec![
                vec![e(1, "a"), e(2, "b")],
                vec![e(1, "x"), e(2, "b")],
                vec![]
            ],
            vec![leader()]
        )
        .unwrap(),
        strings(&[
            "logs of n1 and n2 have the same term at index 2 but different entries up to it"
        ])
    );
    assert_eq!(
        log_violations(
            vec![vec![e(1, "a")], vec![], vec![]],
            vec![leader(), applied(2, 1, 1, 1, "a")]
        )
        .unwrap(),
        strings(&["applied entry 1 LogEntry[term=1, command=a] is stored on only 1 of 3 logs"])
    );
    // Half of an even cluster is not a majority.
    assert_eq!(
        log_violations(
            vec![vec![e(1, "a")], vec![e(1, "a")], vec![], vec![]],
            vec![leader(), applied(2, 1, 1, 1, "a")]
        )
        .unwrap(),
        strings(&["applied entry 1 LogEntry[term=1, command=a] is stored on only 2 of 4 logs"])
    );
    // A log holds an entry only if the entry itself matches, not just the log's length.
    assert_eq!(
        log_violations(
            vec![vec![e(1, "a")], vec![e(1, "x")], vec![e(1, "x")]],
            vec![noted(1, 2, 1, Role::Leader, 2, 2), applied(2, 1, 1, 1, "a")]
        )
        .unwrap(),
        strings(&[
            "logs of n1 and n2 have the same term at index 1 but different entries up to it",
            "logs of n1 and n3 have the same term at index 1 but different entries up to it",
            "applied entry 1 LogEntry[term=1, command=a] is stored on only 1 of 3 logs",
            "applied entry 1 LogEntry[term=1, command=a] is missing from the log of n2, leader of term 1"
        ])
    );
    assert_eq!(
        log_violations(vec![vec![], vec![e(1, "a")], vec![e(1, "a")]], vec![leader(), applied(2, 2, 1, 1, "a")])
            .unwrap(),
        strings(&["applied entry 1 LogEntry[term=1, command=a] is missing from the log of n1, leader of term 1"])
    );
    let without_leader_log = BTreeMap::from([(N2, vec![])]);
    let offsets = BTreeMap::from([(N2, 0)]);
    assert!(invariants::log_violations(
        &without_leader_log,
        &offsets,
        &Membership::of([N2]),
        &[leader()]
    )
    .is_err());
}

#[test]
fn state_monitor_compares_servers_at_the_same_index() {
    let state = |values: &[(&str, &str)], executed| AppliedState {
        registered: std::collections::BTreeMap::new(),
        values: values
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        sessions: BTreeMap::new(),
        floors: BTreeMap::new(),
        executed,
    };
    let applied = BTreeMap::from([(N1, 2), (N2, 2), (N3, 1)]);
    let agreeing = BTreeMap::from([
        (N1, state(&[("x", "1")], 2)),
        (N2, state(&[("x", "1")], 2)),
        (N3, state(&[], 1)),
    ]);
    assert_eq!(
        invariants::state_violations(&applied, &agreeing),
        Ok(vec![])
    );
    let differing = BTreeMap::from([
        (N1, state(&[("x", "1")], 2)),
        (N2, state(&[("x", "2")], 2)),
        (N3, state(&[], 1)),
    ]);
    assert_eq!(
        invariants::state_violations(&applied, &differing).unwrap(),
        strings(&["n2 applied through index 2 like n1 but holds the state AppliedState[values={x=2}, sessions={}, \
                   floors={}, registered={}, executed=2] where n1 holds AppliedState[values={x=1}, sessions={}, \
                   floors={}, registered={}, executed=2]"])
    );
}

// The election demo, across seeds and faults: every run keeps the invariants and repeats exactly.

#[test]
fn election_demo_keeps_the_invariants_across_seeds_and_repeats() {
    let mesh = crate::network::Mesh::uniform(2).unwrap();
    for seed in 0..40 {
        for (jitter, loss) in [(0, 0), (3, 150), (6, 400)] {
            let conditions = NetworkConditions::seeded(seed, jitter, loss).unwrap();
            let first =
                crate::app::raft::render(&mesh, crate::app::raft::config(), conditions).unwrap();
            let verdict = first.last().unwrap();
            assert!(
                verdict.ends_with("invariants=ok"),
                "seed={seed} jitter={jitter} loss={loss}: {verdict}"
            );
            let again =
                crate::app::raft::render(&mesh, crate::app::raft::config(), conditions).unwrap();
            assert_eq!(first, again);
        }
    }
}

type Render = fn(&crate::network::Mesh, NetworkConditions) -> crate::error::Result<Vec<String>>;

/// The R4 demos over seeds and faults: every run that finds a leader keeps the invariants and repeats exactly;
/// a run with no leader to place its fault around fails with the state error Java throws, never a violation.
#[test]
fn replication_demos_keep_the_invariants_across_seeds_and_repeat() {
    use crate::app::{partition, raft, replicate, stale_leader};
    let mesh = crate::network::Mesh::uniform(2).unwrap();
    let demos: [(&str, Render); 4] = [
        ("replicate", |m, c| replicate::render(m, raft::config(), c)),
        ("minority-leader", |m, c| {
            partition::render(partition::Placement::MinorityLeader, m, raft::config(), c)
        }),
        ("majority-leader", |m, c| {
            partition::render(partition::Placement::MajorityLeader, m, raft::config(), c)
        }),
        ("stale-leader", |m, c| {
            stale_leader::render(m, raft::config(), c)
        }),
    ];
    let mut leaderless = 0;
    for (name, render) in demos {
        for seed in 0..25 {
            for (jitter, loss) in [(0, 0), (3, 150), (6, 400)] {
                let conditions = NetworkConditions::seeded(seed, jitter, loss).unwrap();
                let first = match render(&mesh, conditions) {
                    Ok(lines) => lines,
                    Err(Error::State(message)) if message.starts_with("No leader from") => {
                        leaderless += 1;
                        continue;
                    }
                    Err(other) => panic!("{name} seed={seed} jitter={jitter} loss={loss}: {other}"),
                };
                let verdict = first.last().unwrap();
                assert!(
                    verdict.ends_with("invariants=ok"),
                    "{name} seed={seed} jitter={jitter} loss={loss}: {verdict}"
                );
                assert_eq!(first, render(&mesh, conditions).unwrap());
            }
        }
    }
    // Heavy loss can leave a window without a leader, but rarely.
    assert!(leaderless < 20, "{leaderless} leaderless runs");
}

// ---- PreVote (ADR-0012) and CheckQuorum (ADR-0013), ported with R5 from RaftNodeTest ----

fn with_pre_vote(config: RaftConfig) -> RaftConfig {
    RaftConfig {
        pre_vote: true,
        ..config
    }
    .checked()
    .unwrap()
}

fn pre_prompt() -> RaftConfig {
    with_pre_vote(prompt())
}

fn pre_patient() -> RaftConfig {
    with_pre_vote(patient())
}

/// Timeouts of exactly 5 ticks, heartbeats every tick, and CheckQuorum.
fn checking() -> RaftConfig {
    RaftConfig {
        check_quorum: true,
        ..config(5, 5, 1)
    }
    .checked()
    .unwrap()
}

fn pre_vote(term: i64, last_log_index: i64, last_log_term: i64) -> RaftBody {
    RaftBody::PreVote {
        term,
        last_log_index,
        last_log_term,
    }
}

fn pre_vote_reply(term: i64, granted: bool) -> RaftBody {
    RaftBody::PreVoteReply { term, granted }
}

/// A vote for n1 in term 1 at t=6, then the answers.
fn vote_then_answer(answers: Vec<Planned>) -> Vec<Planned> {
    let mut plan = vec![(6, N1, vote_reply(1, true))];
    plan.extend(answers);
    plan
}

fn state_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::State(_))
}

impl Cluster {
    /// What `peer` received of one message kind.
    fn received_of_kind(&self, peer: NodeId, kind: &str) -> Vec<String> {
        self.received(peer)
            .into_iter()
            .filter(|line| {
                line.split_once(' ')
                    .is_some_and(|(_, body)| body.starts_with(&format!("{kind}[")))
            })
            .collect()
    }

    /// The ticks n1's quorum timer fired.
    fn quorum_checks(&self) -> Vec<u64> {
        self.network
            .trace()
            .iter()
            .filter_map(|event| match event {
                TraceEvent::TimerFired(time, node, timer)
                    if *node == N1 && timer == QUORUM_TIMER =>
                {
                    Some(time.ticks())
                }
                _ => None,
            })
            .collect()
    }
}

#[test]
fn majority_of_pre_votes_starts_the_real_election() {
    // n1 times out at t=6 and asks for pre-votes for term 1; n2's grant arrives at t=8 (2 of 3).
    let mut c = cluster(
        3,
        pre_prompt(),
        vec![],
        vec![(N2, vec![(7, N1, pre_vote_reply(1, true))])],
    );
    c.run_until(7).unwrap();
    // The term and the vote are unchanged, and nobody has been asked for a real vote.
    assert_eq!(c.state(), state(0, Role::PreCandidate, None, None));
    c.run_until(9).unwrap();
    assert_eq!(c.state(), state(1, Role::Candidate, Some(N1), None));
    assert_eq!(
        c.received(N3),
        strings(&[
            "t=7 PreVote[term=1, lastLogIndex=0, lastLogTerm=0]",
            "t=9 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]",
        ])
    );
    assert_eq!(
        c.observed(state_notes),
        strings(&[
            "t=0 RaftState[term=0, role=FOLLOWER, votedFor=null, leader=null]",
            "t=6 RaftState[term=0, role=PRE_CANDIDATE, votedFor=null, leader=null]",
            "t=8 RaftState[term=1, role=CANDIDATE, votedFor=n1, leader=null]",
        ])
    );
    assert!(violations(c.network.trace(), 3).is_empty());
}

#[test]
fn granting_a_pre_vote_changes_nothing() {
    // n2 asks at t=1 whether n1 would vote for it in term 1; n1 has heard from no leader.
    let mut c = cluster(
        3,
        pre_prompt(),
        vec![],
        vec![(N2, vec![(1, N1, pre_vote(1, 0, 0))])],
    );
    c.run_until(5).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&["t=3 PreVoteReply[term=1, granted=true]"])
    );
    // Not the term, not the vote, and not the timer: a reset at t=2 would move the timeout to t=8.
    assert_eq!(c.state(), state(0, Role::Follower, None, None));
    c.run_until(6).unwrap();
    assert_eq!(c.state(), state(0, Role::PreCandidate, None, None));
}

#[test]
fn voter_refuses_each_pre_vote_condition_alone() {
    // The proposed term is not above n1's: n2's real election already moved n1 to term 3.
    let mut not_higher = cluster(
        3,
        pre_patient(),
        vec![],
        vec![
            (N2, vec![(1, N1, request_vote(3, 0, 0))]),
            (
                N3,
                vec![(2, N1, pre_vote(3, 0, 0)), (3, N1, pre_vote(4, 0, 0))],
            ),
        ],
    );
    not_higher.run_until(10).unwrap();
    assert_eq!(
        not_higher.received(N3),
        strings(&[
            "t=4 PreVoteReply[term=3, granted=false]",
            "t=5 PreVoteReply[term=4, granted=true]",
        ])
    );
    // The log is behind: n1's last entry has term 2; the same request with term 2 is granted.
    let mut behind = cluster(
        3,
        pre_patient(),
        vec![e(2, "x")],
        vec![(
            N3,
            vec![(1, N1, pre_vote(5, 1, 1)), (2, N1, pre_vote(5, 1, 2))],
        )],
    );
    behind.run_until(10).unwrap();
    assert_eq!(
        behind.received(N3),
        strings(&[
            "t=3 PreVoteReply[term=0, granted=false]",
            "t=4 PreVoteReply[term=5, granted=true]",
        ])
    );
    // A leader was heard: n2's heartbeat reaches n1 at t=2, and the minimum timeout is 50, so a pre-vote arriving
    // at t=51 is refused and one arriving at t=52 is granted.
    let mut lease = cluster(
        3,
        pre_patient(),
        vec![],
        vec![
            (N2, vec![(1, N1, append(1, 0, 0, vec![], 0))]),
            (
                N3,
                vec![(50, N1, pre_vote(2, 0, 0)), (51, N1, pre_vote(2, 0, 0))],
            ),
        ],
    );
    lease.run_until(53).unwrap();
    assert_eq!(
        lease.received_of_kind(N3, "PreVoteReply"),
        strings(&[
            "t=52 PreVoteReply[term=1, granted=false]",
            "t=53 PreVoteReply[term=2, granted=true]",
        ])
    );
    // A leader refuses: n1 leads term 1 from t=7 (it uses no PreVote itself).
    let mut leading = cluster(
        5,
        config(5, 5, 1),
        vec![],
        vec![
            (N2, vec![(6, N1, vote_reply(1, true))]),
            (N3, vec![(6, N1, vote_reply(1, true))]),
            (N4, vec![(8, N1, pre_vote(2, 1, 1))]),
        ],
    );
    leading.run_until(10).unwrap();
    assert_eq!(leading.state().role, Role::Leader);
    assert_eq!(
        leading.received_of_kind(N4, "PreVoteReply"),
        strings(&["t=10 PreVoteReply[term=1, granted=false]"])
    );
}

#[test]
fn refusal_with_a_higher_term_is_adopted_but_grants_are_not() {
    // n1 asks for term 1 at t=6. A grant for another proposal (term 5) is neither counted nor adopted; a refusal
    // from a voter already in term 4 makes n1 a follower of term 4.
    let mut c = cluster(
        3,
        pre_prompt(),
        vec![],
        vec![
            (N2, vec![(7, N1, pre_vote_reply(5, true))]),
            (N3, vec![(8, N1, pre_vote_reply(4, false))]),
        ],
    );
    c.run_until(8).unwrap();
    assert_eq!(c.state(), state(0, Role::PreCandidate, None, None));
    c.run_until(9).unwrap();
    assert_eq!(c.state(), state(4, Role::Follower, None, None));
}

#[test]
fn stale_and_duplicate_pre_votes_do_not_count() {
    // Five members: n1 needs 3 pre-votes for term 1. n2 grants twice and n3 grants another proposal (term 2); only
    // n4's grant at t=10 makes the third.
    let mut c = cluster(
        5,
        pre_prompt(),
        vec![],
        vec![
            (
                N2,
                vec![
                    (7, N1, pre_vote_reply(1, true)),
                    (8, N1, pre_vote_reply(1, true)),
                ],
            ),
            (N3, vec![(7, N1, pre_vote_reply(2, true))]),
            (N4, vec![(9, N1, pre_vote_reply(1, true))]),
        ],
    );
    c.run_until(9).unwrap();
    assert_eq!(c.state(), state(0, Role::PreCandidate, None, None));
    c.run_until(10).unwrap();
    assert_eq!(c.state(), state(1, Role::Candidate, Some(N1), None));
}

#[test]
fn pre_candidate_follows_its_terms_leader_and_ignores_late_grants() {
    // n1 votes for n2 in term 1 at t=2, so its timer next fires at t=8: a pre-candidate in term 1, still backing
    // n2. n2, now leader of term 1, reaches it at t=10. Two grants for n1's proposal arrive at t=11, when it is a
    // follower again, and change nothing.
    let mut c = cluster(
        3,
        pre_prompt(),
        vec![],
        vec![
            (
                N2,
                vec![
                    (1, N1, request_vote(1, 0, 0)),
                    (9, N1, append(1, 0, 0, vec![], 0)),
                    (10, N1, pre_vote_reply(2, true)),
                ],
            ),
            (N3, vec![(10, N1, pre_vote_reply(2, true))]),
        ],
    );
    c.run_until(9).unwrap();
    assert_eq!(c.state(), state(1, Role::PreCandidate, Some(N2), None));
    c.run_until(12).unwrap();
    assert_eq!(c.state(), state(1, Role::Follower, Some(N2), Some(N2)));
    assert!(violations(c.network.trace(), 3).is_empty());
}

#[test]
fn pre_candidate_that_grants_a_real_vote_follows() {
    // n2's refusal carries term 1, so n1 follows term 1 without a vote. Its timer still fires at t=6, making it a
    // pre-candidate of term 1. n3, a candidate of term 1, asks for its vote at t=7: n1 grants it and backs n3.
    let mut c = cluster(
        3,
        pre_prompt(),
        vec![],
        vec![
            (N2, vec![(1, N1, vote_reply(1, false))]),
            (N3, vec![(6, N1, request_vote(1, 0, 0))]),
        ],
    );
    c.run_until(6).unwrap();
    assert_eq!(c.state(), state(1, Role::PreCandidate, None, None));
    c.run_until(8).unwrap();
    assert_eq!(c.state(), state(1, Role::Follower, Some(N3), None));
    assert_eq!(
        c.received_of_kind(N3, "VoteReply"),
        strings(&["t=8 VoteReply[term=1, granted=true]"])
    );
}

#[test]
fn split_election_restarts_with_a_pre_vote() {
    // n1 passes its pre-vote at t=8 but wins no votes. At t=14 it times out as a candidate of term 1 and asks for
    // pre-votes for term 2, keeping its term-1 vote for itself.
    let mut c = cluster(
        3,
        pre_prompt(),
        vec![],
        vec![(N2, vec![(7, N1, pre_vote_reply(1, true))])],
    );
    c.run_until(14).unwrap();
    assert_eq!(c.state(), state(1, Role::PreCandidate, Some(N1), None));
    c.run_until(15).unwrap();
    assert_eq!(
        c.received_of_kind(N3, "PreVote"),
        strings(&[
            "t=7 PreVote[term=1, lastLogIndex=0, lastLogTerm=0]",
            "t=15 PreVote[term=2, lastLogIndex=0, lastLogTerm=0]",
        ])
    );
    assert!(violations(c.network.trace(), 3).is_empty());
}

#[test]
fn recovery_forgets_leader_contact() {
    // n2's heartbeat reaches n1 at t=2. n1 crashes at t=3 and recovers at t=4 without that memory, so n3's pre-vote
    // arriving at t=6 (well within the 50-tick minimum) is granted.
    let mut c = cluster(
        3,
        pre_patient(),
        vec![],
        vec![
            (N2, vec![(1, N1, append(1, 0, 0, vec![], 0))]),
            (N3, vec![(5, N1, pre_vote(2, 0, 0))]),
        ],
    );
    c.network.schedule_crash(SimTime::at(3), N1).unwrap();
    c.network.schedule_recover(SimTime::at(4), N1).unwrap();
    c.run_until(10).unwrap();
    assert_eq!(
        c.received_of_kind(N3, "PreVoteReply"),
        strings(&["t=7 PreVoteReply[term=2, granted=true]"])
    );
}

#[test]
fn pre_candidate_forgets_its_leader() {
    // n2 leads term 1 and reaches n1 at t=2, then falls silent; n1 times out at t=8 and, as a pre-candidate, no
    // longer names n2 (a refused command would point nowhere).
    let mut c = cluster(
        3,
        pre_prompt(),
        vec![],
        vec![(N2, vec![(1, N1, append(1, 0, 0, vec![], 0))])],
    );
    c.run_until(7).unwrap();
    assert_eq!(c.state(), state(1, Role::Follower, None, Some(N2)));
    c.run_until(8).unwrap();
    assert_eq!(c.state(), state(1, Role::PreCandidate, None, None));
}

#[test]
fn pre_vote_rounds_start_from_self_only() {
    // Five members. n1 passes its first pre-vote at t=8 (n2, n3) and gets one real vote (n2) as candidate of term
    // 1. At t=14 it starts a new pre-vote round for term 2: that vote must not count as a pre-vote, so n4's grant
    // makes only 2 of 5.
    let mut c = cluster(
        5,
        pre_prompt(),
        vec![],
        vec![
            (
                N2,
                vec![
                    (7, N1, pre_vote_reply(1, true)),
                    (9, N1, vote_reply(1, true)),
                ],
            ),
            (N3, vec![(7, N1, pre_vote_reply(1, true))]),
            (N4, vec![(15, N1, pre_vote_reply(2, true))]),
        ],
    );
    c.run_until(10).unwrap();
    assert_eq!(c.state(), state(1, Role::Candidate, Some(N1), None));
    c.run_until(16).unwrap();
    assert_eq!(c.state(), state(1, Role::PreCandidate, Some(N1), None));
}

#[test]
fn single_node_passes_its_own_pre_vote() {
    let mut alone = cluster(1, pre_prompt(), vec![], vec![]);
    alone.run_until(6).unwrap();
    assert_eq!(alone.state(), state(1, Role::Leader, Some(N1), Some(N1)));
}

#[test]
fn leader_without_a_majority_of_replies_steps_down_in_its_term() {
    // Five members. n1 leads term 1 from t=7; by its first quorum check (t=12) only n2 has answered, 2 of 5, so it
    // steps down in term 1, keeping its vote.
    let mut c = cluster(
        5,
        checking(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![(9, N1, append_reply(1, true, 1))]),
            ),
            (N3, vote_then_answer(vec![])),
        ],
    );
    c.network
        .schedule_input(SimTime::at(14), N1, command("refused"))
        .unwrap();
    c.run_until(11).unwrap();
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    c.run_until(16).unwrap();
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), None));
    assert_eq!(c.quorum_checks(), vec![12]);
    // A command after the step-down is refused visibly, with no leader to suggest.
    assert_eq!(
        c.observed(rejected_notes),
        strings(&["t=14 CommandRejected[command=refused, leaderHint=null]"])
    );
    // Heartbeats stopped: the check fires before the t=12 heartbeat, so the last one left at t=11.
    assert!(c
        .received_of_kind(N4, "AppendEntries")
        .last()
        .unwrap()
        .starts_with("t=12 "));
    // Its election timer runs again, so it stands for term 2 at t=17.
    c.run_until(17).unwrap();
    assert_eq!(c.state(), state(2, Role::Candidate, Some(N1), None));
}

#[test]
fn majority_keeps_the_leader_and_each_window_starts_empty() {
    // n2 and n3 answer in the first window (t=7..12]: 3 of 5, so n1 checks again at t=17. In the second window
    // only n2 answers; n3's earlier answer must not count again.
    let mut c = cluster(
        5,
        checking(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![
                    (9, N1, append_reply(1, true, 1)),
                    (14, N1, append_reply(1, true, 1)),
                ]),
            ),
            (
                N3,
                vote_then_answer(vec![(10, N1, append_reply(1, true, 1))]),
            ),
        ],
    );
    c.run_until(16).unwrap();
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    c.run_until(17).unwrap();
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), None));
    assert_eq!(c.quorum_checks(), vec![12, 17]);
}

#[test]
fn refusals_count_but_earlier_term_replies_and_repeats_do_not() {
    // First window: n2 refuses (a log mismatch, but it follows n1) and n3 accepts: 3 of 5. Second window: n2
    // answers twice and n4 answers for term 0: still 2 of 5.
    let mut c = cluster(
        5,
        checking(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![
                    (9, N1, append_reply(1, false, 0)),
                    (13, N1, append_reply(1, true, 1)),
                    (15, N1, append_reply(1, true, 1)),
                ]),
            ),
            (
                N3,
                vote_then_answer(vec![(10, N1, append_reply(1, true, 1))]),
            ),
            (N4, vec![(14, N1, append_reply(0, false, 0))]),
        ],
    );
    c.run_until(16).unwrap();
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    c.run_until(17).unwrap();
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), None));
}

#[test]
fn half_of_an_even_cluster_is_no_quorum() {
    // Four members: n1 leads with n2's, n3's, and n4's votes. Only n2 answers in the first window: 2 of 4, a tie,
    // not a majority, so n1 steps down at t=12.
    let mut c = cluster(
        4,
        checking(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![(9, N1, append_reply(1, true, 1))]),
            ),
            (N3, vote_then_answer(vec![])),
            (N4, vote_then_answer(vec![])),
        ],
    );
    c.run_until(11).unwrap();
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    c.run_until(12).unwrap();
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), None));
}

#[test]
fn without_check_quorum_a_leader_needs_no_replies() {
    let mut c = cluster(
        5,
        config(5, 5, 1),
        vec![],
        vec![
            (N2, vote_then_answer(vec![])),
            (N3, vote_then_answer(vec![])),
        ],
    );
    c.network.run_until(SimTime::at(60), 10_000).unwrap();
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    assert!(c.quorum_checks().is_empty());
}

#[test]
fn single_node_never_steps_down() {
    // Alone, n1 leads from t=5, and every check from t=10 to t=60 counts 1 of 1.
    let mut alone = cluster(1, checking(), vec![], vec![]);
    alone.run_until(60).unwrap();
    assert_eq!(alone.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(
        alone.quorum_checks(),
        (2..=12).map(|i| i * 5).collect::<Vec<u64>>()
    );
    // With timeouts drawn from [5, 9], the window is the minimum: a check every 5 ticks from the tick it became
    // leader, never the maximum.
    let spread_config = RaftConfig {
        check_quorum: true,
        ..config(5, 9, 1)
    };
    let mut spread = cluster(1, spread_config, vec![], vec![]);
    spread.run_until(60).unwrap();
    let elected: u64 = spread
        .observed(state_notes)
        .iter()
        .find(|line| line.contains("role=LEADER"))
        .map(|line| line[2..line.find(' ').unwrap()].parse().unwrap())
        .unwrap();
    let expected: Vec<u64> = (elected + 5..=60).step_by(5).collect();
    assert_eq!(spread.quorum_checks(), expected);
}

#[test]
fn new_leadership_starts_unchecked_and_a_higher_term_cancels_the_check() {
    // n1 leads term 1 from t=7 and hears n2 and n3 at t=9. n4's term-2 RequestVote deposes it at t=10, before its
    // first check: that check must go with the leadership. n1 wins term 3 at t=16 and hears nobody, so it steps
    // down at its first check, t=21: answers from term 1 do not carry over.
    let mut c = cluster(
        5,
        checking(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![
                    (8, N1, append_reply(1, true, 1)),
                    (15, N1, vote_reply(3, true)),
                ]),
            ),
            (
                N3,
                vote_then_answer(vec![
                    (8, N1, append_reply(1, true, 1)),
                    (15, N1, vote_reply(3, true)),
                ]),
            ),
            (N4, vec![(9, N1, request_vote(2, 1, 1))]),
        ],
    );
    c.run_until(11).unwrap();
    assert_eq!(c.state(), state(2, Role::Follower, Some(N4), None));
    c.run_until(20).unwrap();
    assert_eq!(c.state(), state(3, Role::Leader, Some(N1), Some(N1)));
    c.run_until(21).unwrap();
    assert_eq!(c.state(), state(3, Role::Follower, Some(N1), None));
    assert_eq!(c.quorum_checks(), vec![21]);
}

#[test]
fn stepped_down_leader_with_pre_vote_keeps_its_term() {
    // n1 passes its pre-vote at t=7, wins term 1 at t=9, hears nobody, and steps down at t=14. When its timer
    // fires at t=19 it becomes a pre-candidate, still in term 1.
    let both = with_pre_vote(checking());
    let mut c = cluster(
        5,
        both,
        vec![],
        vec![
            (
                N2,
                vec![
                    (6, N1, pre_vote_reply(1, true)),
                    (8, N1, vote_reply(1, true)),
                ],
            ),
            (
                N3,
                vec![
                    (6, N1, pre_vote_reply(1, true)),
                    (8, N1, vote_reply(1, true)),
                ],
            ),
        ],
    );
    c.run_until(13).unwrap();
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    c.run_until(18).unwrap();
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), None));
    c.run_until(19).unwrap();
    assert_eq!(c.state(), state(1, Role::PreCandidate, Some(N1), None));
}

#[test]
fn pre_vote_messages_check_their_fields() {
    assert!(pre_vote(0, 0, 0).checked().is_err());
    assert!(pre_vote(1, 1, 0).checked().is_err());
    assert!(pre_vote_reply(-1, false).checked().is_err());
    assert_eq!(
        pre_vote(2, 1, 1).to_string(),
        "PreVote[term=2, lastLogIndex=1, lastLogTerm=1]"
    );
    assert_eq!(
        pre_vote_reply(2, true).to_string(),
        "PreVoteReply[term=2, granted=true]"
    );
}

/// The election and stale-leader demos with PreVote, CheckQuorum, or both, over seeds and faults: every run keeps
/// the invariants and repeats exactly (a stale-leader run without a leader to cut off fails as Java's does).
#[test]
fn option_demos_keep_the_invariants_across_seeds_and_repeat() {
    use crate::app::{raft, stale_leader};
    let mesh = crate::network::Mesh::uniform(2).unwrap();
    for (pre_vote, check_quorum) in [(true, false), (false, true), (true, true)] {
        let config = RaftConfig {
            pre_vote,
            check_quorum,
            ..raft::config()
        };
        for seed in 0..20 {
            for (jitter, loss) in [(0, 0), (3, 150), (6, 400)] {
                let conditions = NetworkConditions::seeded(seed, jitter, loss).unwrap();
                let first = raft::render(&mesh, config, conditions).unwrap();
                assert!(first.last().unwrap().ends_with("invariants=ok"));
                assert_eq!(first, raft::render(&mesh, config, conditions).unwrap());
                match stale_leader::render(&mesh, config, conditions) {
                    Ok(lines) => {
                        assert!(lines.last().unwrap().ends_with("invariants=ok"));
                        assert_eq!(
                            lines,
                            stale_leader::render(&mesh, config, conditions).unwrap()
                        );
                    }
                    Err(Error::State(message)) if message.starts_with("No leader from") => {}
                    Err(other) => panic!("seed={seed}: {other}"),
                }
            }
        }
    }
}

// ADR-0016 (R6): clients on the network. Ported from RaftNodeTest's client cases; n4 is a scripted client, never a
// server.

const SERVERS: [NodeId; 3] = [N1, N2, N3];

fn from_client(term: i64, command: &str, sequence: i64) -> LogEntry {
    LogEntry::with_request(term, command, Some(RequestId::new(N4, sequence).unwrap())).unwrap()
}

fn client_request(sequence: i64, command: &str) -> RaftBody {
    RaftBody::ClientRequest {
        seen: None,
        after: 0,
        session: 0,
        sequence,
        command: command.to_string(),
        floor: 0,
    }
}

#[test]
fn non_leaders_answer_clients_with_their_hint() {
    let mut c = cluster_of(
        4,
        &SERVERS,
        patient(),
        vec![],
        vec![
            (
                N4,
                vec![
                    (1, N1, client_request(1, "a")),
                    (4, N1, client_request(2, "b")),
                ],
            ),
            (
                N2,
                vec![
                    (2, N1, append(1, 0, 0, vec![], 0)),
                    (7, N1, client_request(1, "c")),
                ],
            ),
        ],
    );
    c.run_until(6).unwrap();
    // No leader known yet, then n2: a refusal carries what n1 knows, and nothing is appended.
    assert_eq!(
        c.received_of_kind(N4, "ClientReply"),
        strings(&[
            "t=3 ClientReply[sequence=1, applied=false, leaderHint=null]",
            "t=6 ClientReply[sequence=2, applied=false, leaderHint=n2]",
        ])
    );
    assert_eq!(c.log(), vec![]);
    assert_eq!(c.observed(rejected_notes), Vec::<String>::new());
    // A member is never a client.
    assert_eq!(
        c.run_until(9),
        Err(Error::Argument("Client request from server n2".into()))
    );
}

#[test]
fn leader_appends_requests_and_sessions_ignore_a_repeat() {
    // n1 leads term 1 from t=7; the client sends request 1 twice, then request 2 with the same command.
    let mut c = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![(12, N1, append_reply(1, true, 4))]),
            ),
            (
                N4,
                vec![
                    (8, N1, client_request(1, "a")),
                    (9, N1, client_request(1, "a")),
                    (10, N1, client_request(2, "a")),
                ],
            ),
        ],
    );
    c.run_until(12).unwrap();
    assert_eq!(
        c.log(),
        vec![
            e(1, NOOP),
            from_client(1, "a", 1),
            from_client(1, "a", 1),
            from_client(1, "a", 2)
        ]
    );
    assert_eq!(c.received_of_kind(N4, "ClientReply"), Vec::<String>::new());
    c.run_until(14).unwrap();
    // Committed at t=13: the repeat of request 1 is ignored; request 2 runs, although its command is the same.
    assert_eq!(c.applied(), strings(&[NOOP, "a", "a"]));
    assert_eq!(c.subject.borrow().applied_index(), 4);
    assert_eq!(
        c.observed(applied_notes),
        strings(&[
            "t=13 EntryApplied[index=1, term=1, command=noop]",
            "t=13 EntryApplied[index=2, term=1, command=a, request=n4#1, duplicate=false]",
            "t=13 EntryApplied[index=3, term=1, command=a, request=n4#1, duplicate=true]",
            "t=13 EntryApplied[index=4, term=1, command=a, request=n4#2, duplicate=false]",
        ])
    );
    // The leader that appended them answers each, the ignored repeat included.
    assert_eq!(
        c.received_of_kind(N4, "ClientReply"),
        strings(&[
            "t=14 ClientReply[sequence=1, applied=true, leaderHint=n1]",
            "t=14 ClientReply[sequence=1, applied=true, leaderHint=n1]",
            "t=14 ClientReply[sequence=2, applied=true, leaderHint=n1]",
        ])
    );
    let state = c.subject.borrow().applied_state();
    assert_eq!(
        state.to_string(),
        "AppliedState[values={}, sessions={n4=[1, 2]}, floors={}, registered={}, executed=3]"
    );
}

#[test]
fn later_leader_commits_a_request_without_answering() {
    // As in leader_commits_earlier_terms_only_through_its_noop, but the term-1 entry came from client n4.
    let mut c = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (
                N2,
                vec![(1, N1, append(1, 0, 0, vec![from_client(1, "old", 1)], 0))],
            ),
            (
                N3,
                vec![
                    (9, N1, vote_reply(2, true)),
                    (12, N1, append_reply(2, true, 2)),
                ],
            ),
        ],
    );
    c.run_until(15).unwrap();
    assert_eq!(c.state(), state(2, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(c.applied(), strings(&["old", NOOP]));
    // n1 never received that request, so it has nobody to answer.
    assert_eq!(c.received(N4), Vec::<String>::new());
}

#[test]
fn followers_apply_silently_and_rebuild_sessions_after_recovery() {
    let mut c = cluster_of(
        4,
        &SERVERS,
        patient(),
        vec![],
        vec![(
            N2,
            vec![
                (
                    2,
                    N1,
                    append(
                        1,
                        0,
                        0,
                        vec![from_client(1, "a", 1), from_client(1, "a", 1)],
                        2,
                    ),
                ),
                (8, N1, append(1, 2, 1, vec![], 2)),
            ],
        )],
    );
    c.network.schedule_crash(SimTime::at(5), N1).unwrap();
    c.network.schedule_recover(SimTime::at(7), N1).unwrap();
    c.run_until(10).unwrap();
    // After the recovery the session is empty again, so the log replays to the same decisions.
    assert_eq!(
        c.observed(applied_notes),
        strings(&[
            "t=3 EntryApplied[index=1, term=1, command=a, request=n4#1, duplicate=false]",
            "t=3 EntryApplied[index=2, term=1, command=a, request=n4#1, duplicate=true]",
            "t=9 EntryApplied[index=1, term=1, command=a, request=n4#1, duplicate=false]",
            "t=9 EntryApplied[index=2, term=1, command=a, request=n4#1, duplicate=true]",
        ])
    );
    assert_eq!(c.applied(), strings(&["a"]));
    assert_eq!(c.subject.borrow().applied_index(), 2);
    assert_eq!(c.received(N4), Vec::<String>::new());
    assert_eq!(violations(c.network.trace(), 3), Vec::<String>::new());
}

#[test]
fn client_values_check_and_print_as_java_does() {
    assert_eq!(
        RequestId::new(N4, 0),
        Err(Error::Argument("Sequence numbers start at 1".into()))
    );
    assert_eq!(RequestId::new(N4, 2).unwrap().to_string(), "n4#2");
    assert!(RequestId::new(N3, 9).unwrap() < RequestId::new(N4, 1).unwrap());
    assert!(RequestId::new(N4, 2).unwrap() < RequestId::new(N4, 3).unwrap());
    assert_eq!(
        from_client(1, "a", 1).to_string(),
        "LogEntry[term=1, command=a, request=n4#1]"
    );
    assert_ne!(from_client(1, "a", 1), e(1, "a"));
    assert_eq!(
        client_request(1, "x=1").checked().unwrap().to_string(),
        "ClientRequest[sequence=1, command=x=1]"
    );
    for (body, message) in [
        (client_request(0, "a"), "Sequence numbers start at 1"),
        (client_request(1, NOOP), "Only servers make noop entries"),
        (
            client_request(1, "register"),
            "Only servers make register entries",
        ),
        (
            client_request(1, KEEPALIVE),
            "Only a registered client keeps its session alive",
        ),
        (
            RaftBody::ClientReply {
                index: 0,
                expired: false,
                sequence: 1,
                applied: true,
                leader_hint: None,
            },
            "An applied or expired request is answered by its leader",
        ),
    ] {
        assert_eq!(body.checked(), Err(Error::Argument(message.into())));
    }
    let refusal = RaftBody::ClientReply {
        index: 0,
        expired: false,
        sequence: 2,
        applied: false,
        leader_hint: None,
    };
    assert_eq!(
        refusal.to_string(),
        "ClientReply[sequence=2, applied=false, leaderHint=null]"
    );
    assert_eq!(refusal.term(), 0);
    assert_eq!(
        RaftNote::CommandCompleted {
            command: "a".into(),
            attempts: 2
        }
        .to_string(),
        "CommandCompleted[command=a, attempts=2]"
    );
    assert_eq!(
        RaftNote::CommandAbandoned {
            command: "a".into()
        }
        .to_string(),
        "CommandAbandoned[command=a]"
    );
}

#[test]
fn the_monitor_catches_a_request_run_twice_or_ignored_unrun() {
    let request = Some(RequestId::new(N4, 1).unwrap());
    let applied = |tick, node, index, duplicate| {
        observed(
            tick,
            node,
            RaftNote::Applied {
                expired: false,
                time: 0,
                index,
                term: 1,
                command: "a".into(),
                request,
                duplicate,
                membership: None,
            },
        )
    };
    let twice = vec![applied(1, 1, 1, false), applied(2, 1, 2, false)];
    assert_eq!(
        violations(&twice, 3),
        strings(&["t=2 n1: executed request n4#1 again at index 2"])
    );
    let unrun = vec![applied(1, 1, 1, true)];
    assert_eq!(
        violations(&unrun, 3),
        strings(&["t=1 n1: ignored request n4#1 at index 1 without having executed it"])
    );
    // A recovered incarnation replays its log from an empty session.
    let replayed = vec![
        applied(1, 1, 1, false),
        recovered(2, 1),
        applied(3, 1, 1, false),
    ];
    assert_eq!(violations(&replayed, 3), Vec::<String>::new());
}

// ADR-0018 (R7): reads at the leader. Ported from RaftNodeTest's read cases and RaftValuesTest's read values and
// monitor cases; n4 (or n5) is a scripted client.

fn query(sequence: i64, mode: ReadMode) -> RaftBody {
    RaftBody::ClientQuery {
        seen: None,
        sequence,
        key: "x".to_string(),
        mode,
    }
}

fn append_probe(term: i64, prev: i64, prev_term: i64, commit: i64, probe: i64) -> RaftBody {
    RaftBody::AppendEntries {
        term,
        prev_log_index: prev,
        prev_log_term: prev_term,
        entries: vec![],
        leader_commit: commit,
        probe,
    }
}

fn echo(term: i64, success: bool, match_index: i64, probe: i64) -> RaftBody {
    RaftBody::AppendReply {
        term,
        success,
        match_index,
        probe,
    }
}

#[test]
fn local_reads_are_answered_at_once_only_by_a_leader() {
    // n1 leads term 1 from t=7 with its no-op uncommitted: a LOCAL read is answered at once from what it applied.
    let mut c = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (N2, vote_then_answer(vec![])),
            (
                N4,
                vec![
                    (3, N1, query(1, ReadMode::Local)),
                    (8, N1, query(2, ReadMode::Local)),
                ],
            ),
        ],
    );
    c.run_until(10).unwrap();
    assert_eq!(
        c.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=5 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]",
            "t=10 QueryReply[sequence=2, answered=true, value=null, index=0, leaderHint=n1]",
        ])
    );
    // A read appends nothing.
    assert_eq!(c.log(), vec![e(1, NOOP)]);
    // A member is never a client.
    let mut member = cluster_of(
        4,
        &SERVERS,
        patient(),
        vec![],
        vec![(N2, vec![(1, N1, query(1, ReadMode::Local))])],
    );
    assert_eq!(
        member.run_until(3),
        Err(Error::Argument("Client query from server n2".into()))
    );
}

#[test]
fn read_index_waits_for_a_commit_then_a_confirmed_round() {
    let mut c = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (N4, vec![(8, N1, query(1, ReadMode::ReadIndex))]),
            (
                N2,
                vote_then_answer(vec![(12, N1, append_reply(1, true, 1))]),
            ),
            (N3, vec![(15, N1, echo(1, true, 1, 1))]),
        ],
    );
    c.run_until(12).unwrap();
    // Step 1: the query arrived at t=9, before n1 committed anything of its term, so no round has started.
    assert_eq!(c.received_of_kind(N4, "QueryReply"), Vec::<String>::new());
    assert!(!c.received(N2).iter().any(|line| line.contains("probe=")));
    c.run_until(16).unwrap();
    // Steps 2-3: n2's reply commits the no-op at t=13, which starts round 1 to every peer at once; the heartbeat
    // at t=15 carries the same round while the query waits.
    let probed: Vec<String> = c
        .received(N2)
        .into_iter()
        .filter(|line| line.contains("probe="))
        .collect();
    assert_eq!(
        probed,
        strings(&[
            "t=14 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1, probe=1]",
            "t=16 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1, probe=1]",
        ])
    );
    c.run_until(17).unwrap();
    // Steps 4-5: n3's echo at t=16 makes a majority with n1, which answers from its state at index 1.
    assert_eq!(
        c.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=17 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"
        ])
    );
    c.run_until(30).unwrap();
    // With no query waiting, the next heartbeat (sent at t=19) has probe 0 and prints as before.
    let at20: Vec<String> = c
        .received_of_kind(N2, "AppendEntries")
        .into_iter()
        .filter(|line| line.starts_with("t=20 "))
        .collect();
    assert_eq!(
        at20,
        strings(&[
            "t=20 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1]"
        ])
    );
}

#[test]
fn only_echoes_of_a_round_confirm_its_reads() {
    // n1 leads from t=7 and commits its no-op at t=9; queries arrive at t=10 (round 1) and t=12 (round 2).
    let mut c = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (
                N4,
                vec![
                    (9, N1, query(1, ReadMode::ReadIndex)),
                    (11, N1, query(2, ReadMode::ReadIndex)),
                ],
            ),
            (
                N2,
                vote_then_answer(vec![
                    (8, N1, append_reply(1, true, 1)),
                    // An answer to a heartbeat without a round confirms nothing.
                    (12, N1, echo(1, true, 1, 0)),
                    // A refusal still accepts the leader: it confirms round 1, so query 1 only.
                    (13, N1, echo(1, false, 0, 1)),
                ]),
            ),
            (
                N3,
                vec![
                    // A reply from an earlier term confirms nothing, whatever it echoes.
                    (14, N1, echo(0, true, 1, 2)),
                    (16, N1, echo(1, true, 1, 2)),
                ],
            ),
        ],
    );
    c.run_until(16).unwrap();
    assert_eq!(
        c.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=15 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"
        ])
    );
    c.run_until(20).unwrap();
    assert_eq!(
        c.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=15 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
            "t=18 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]",
        ])
    );
    // Each query started its own round, sent to every peer at once.
    let mut rounds: Vec<i64> = c
        .received(N3)
        .iter()
        .filter_map(|line| {
            line.find("probe=")
                .map(|at| line[at + 6..line.len() - 1].parse().unwrap())
        })
        .collect();
    rounds.dedup();
    assert_eq!(rounds, vec![1, 2]);
}

#[test]
fn followers_echo_the_probe_only_in_a_term_they_accept() {
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![
            (
                N2,
                vec![
                    (1, N1, append_probe(1, 0, 0, 0, 7)),
                    (3, N1, append_probe(1, 5, 1, 0, 8)),
                    (7, N1, append_probe(1, 0, 0, 0, 9)),
                ],
            ),
            (N3, vec![(5, N1, request_vote(2, 0, 0))]),
        ],
    );
    c.run_until(10).unwrap();
    // Accepted and refused for a missing entry: each echoes its request's round, since the follower accepts the
    // leader. Refused for an earlier term: no round.
    assert_eq!(
        c.received(N2),
        strings(&[
            "t=3 AppendReply[term=1, success=true, matchIndex=0, probe=7]",
            "t=5 AppendReply[term=1, success=false, matchIndex=0, probe=8]",
            "t=9 AppendReply[term=2, success=false, matchIndex=0]",
        ])
    );
}

#[test]
fn leader_that_steps_down_refuses_waiting_reads() {
    // A query waiting for the first commit, then a higher term: refused with no hint.
    let mut early = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (N2, vote_then_answer(vec![])),
            (N4, vec![(7, N1, query(1, ReadMode::ReadIndex))]),
            (N3, vec![(8, N1, request_vote(2, 1, 1))]),
        ],
    );
    early.run_until(12).unwrap();
    assert_eq!(
        early.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=10 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"
        ])
    );
    // A query waiting for its round, then a leader of a higher term: refused, and the next one too.
    let mut late = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![(8, N1, append_reply(1, true, 1))]),
            ),
            (
                N4,
                vec![
                    (9, N1, query(1, ReadMode::ReadIndex)),
                    (13, N1, query(2, ReadMode::ReadIndex)),
                ],
            ),
            (N3, vec![(11, N1, append(2, 1, 1, vec![], 1))]),
        ],
    );
    late.run_until(16).unwrap();
    assert_eq!(
        late.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=13 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]",
            "t=15 QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=n3]",
        ])
    );
    assert_eq!(late.state(), state(2, Role::Follower, None, Some(N3)));
}

#[test]
fn half_of_an_even_cluster_does_not_confirm_a_read() {
    // Four members: n1 leads from t=7 and commits at t=9; the query from client n5 starts round 1 at t=10.
    let n5 = NodeId::of(5);
    let mut c = cluster_of(
        5,
        &[N1, N2, N3, N4],
        prompt(),
        vec![],
        vec![
            (
                N2,
                vec![
                    (6, N1, vote_reply(1, true)),
                    (8, N1, append_reply(1, true, 1)),
                    (11, N1, echo(1, true, 1, 1)),
                ],
            ),
            (
                N3,
                vec![
                    (6, N1, vote_reply(1, true)),
                    (8, N1, append_reply(1, true, 1)),
                    (13, N1, echo(1, true, 1, 1)),
                ],
            ),
            (n5, vec![(9, N1, query(1, ReadMode::ReadIndex))]),
        ],
    );
    c.run_until(14).unwrap();
    // n1 and n2 are two of four: not a majority, so nothing is answered yet.
    assert_eq!(c.received_of_kind(n5, "QueryReply"), Vec::<String>::new());
    c.run_until(15).unwrap();
    assert_eq!(
        c.received_of_kind(n5, "QueryReply"),
        strings(&[
            "t=15 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"
        ])
    );
}

#[test]
fn reads_do_not_outlive_the_leadership_that_took_them() {
    // A read waiting for round 1 when a term-2 leader appears is refused; when n1 leads again in term 3, its
    // heartbeats carry no probe, and a late echo of round 1 answers nothing.
    let mut stepped_down = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![
                    (8, N1, append_reply(1, true, 1)),
                    (18, N1, vote_reply(3, true)),
                    (20, N1, echo(3, true, 2, 1)),
                ]),
            ),
            (N4, vec![(9, N1, query(1, ReadMode::ReadIndex))]),
            (N3, vec![(11, N1, append(2, 1, 1, vec![], 1))]),
        ],
    );
    stepped_down.run_until(25).unwrap();
    assert_eq!(
        stepped_down.state(),
        state(3, Role::Leader, Some(N1), Some(N1))
    );
    assert_eq!(
        stepped_down.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=13 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"
        ])
    );
    assert!(!stepped_down
        .received_of_kind(N2, "AppendEntries")
        .iter()
        .any(|line| line.contains("term=3") && line.contains("probe=")));
    // A crash loses a waiting read: after recovery n1 leads term 2 and answers only the new read.
    let mut crashed = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![
                    (8, N1, append_reply(1, true, 1)),
                    (18, N1, vote_reply(2, true)),
                    (20, N1, append_reply(2, true, 2)),
                    (23, N1, echo(2, true, 2, 1)),
                ]),
            ),
            (
                N4,
                vec![
                    (9, N1, query(1, ReadMode::ReadIndex)),
                    (21, N1, query(2, ReadMode::ReadIndex)),
                ],
            ),
        ],
    );
    crashed.network.schedule_crash(SimTime::at(11), N1).unwrap();
    crashed
        .network
        .schedule_recover(SimTime::at(12), N1)
        .unwrap();
    crashed.run_until(30).unwrap();
    assert_eq!(crashed.state(), state(2, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(
        crashed.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=25 QueryReply[sequence=2, answered=true, value=null, index=2, leaderHint=n1]"
        ])
    );
}

#[test]
fn read_values_validate_and_probes_print_only_when_set() {
    for mode in ReadMode::ALL {
        assert_eq!(ReadMode::parse(mode.label()), Ok(mode));
    }
    assert_eq!(ReadMode::ReadIndex.label(), "read-index");
    assert_eq!(ReadMode::ReadIndex.to_string(), "READ_INDEX");
    assert!(ReadMode::parse("READ_INDEX").is_err());
    assert!(query(0, ReadMode::Local).checked().is_err());
    for bad in ["", "x=1"] {
        let body = RaftBody::ClientQuery {
            seen: None,
            sequence: 1,
            key: bad.to_string(),
            mode: ReadMode::Local,
        };
        assert_eq!(
            body.checked(),
            Err(Error::Argument(format!(
                "A key is a non-empty name without '=': {bad}"
            )))
        );
    }
    assert_eq!(
        query(1, ReadMode::Local).to_string(),
        "ClientQuery[sequence=1, key=x, mode=LOCAL]"
    );
    let reply = |answered, value: Option<&str>, index, hint| RaftBody::QueryReply {
        lease: false,
        sequence: 2,
        answered,
        value: value.map(str::to_string),
        index,
        leader_hint: hint,
    };
    assert_eq!(
        reply(false, None, 0, Some(N1)).to_string(),
        "QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=n1]"
    );
    assert!(reply(true, Some("1"), 3, Some(N1)).checked().is_ok());
    // A follower that answers a follower read may know no leader by then (ADR-0022).
    assert!(reply(true, Some("1"), 3, None).checked().is_ok());
    assert!(reply(true, Some("1"), -1, Some(N1)).checked().is_err());
    assert!(reply(false, Some("1"), 0, None).checked().is_err());
    assert!(reply(false, None, 3, None).checked().is_err());
    let answered = |key: &str, index, invoked_at, attempts| QueryAnswered {
        lease: false,
        key: key.to_string(),
        value: None,
        index,
        mode: ReadMode::Local,
        invoked_at,
        attempts,
    };
    assert_eq!(
        answered("x", 0, 4, 1).to_string(),
        "QueryAnswered[key=x, value=null, index=0, mode=LOCAL, invokedAt=4, attempts=1]"
    );
    assert!(answered("x", 0, 4, 0).checked().is_err());
    assert!(answered("x", -1, 4, 1).checked().is_err());
    assert!(answered("x", 0, -1, 1).checked().is_err());
    assert!(answered("", 0, 4, 1).checked().is_err());
    // Probe 0 prints exactly as the records printed before ADR-0018.
    assert_eq!(
        append_probe(2, 1, 1, 1, 3).to_string(),
        "AppendEntries[term=2, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1, probe=3]"
    );
    assert_eq!(
        echo(2, false, 0, 3).to_string(),
        "AppendReply[term=2, success=false, matchIndex=0, probe=3]"
    );
    assert_eq!(
        append_reply(2, true, 4).to_string(),
        "AppendReply[term=2, success=true, matchIndex=4]"
    );
    assert!(append_probe(2, 1, 1, 1, -1).checked().is_err());
    assert!(echo(2, true, 4, -1).checked().is_err());
    assert_eq!(
        value_of(["x=1", "y=2", "x=3"].into_iter(), "x"),
        Some("3".to_string())
    );
    assert_eq!(value_of(["x=1"].into_iter(), "y"), None);
}

/// `client`'s command executed at `index` by n1 (request number 1), as a duplicate or not.
fn write(tick: u64, index: i64, client: u32, command: &str, duplicate: bool) -> TraceEvent<Raft> {
    observed(
        tick,
        1,
        RaftNote::Applied {
            expired: false,
            time: 0,
            index,
            term: 1,
            command: command.to_string(),
            request: Some(RequestId::new(NodeId::of(client), 1).unwrap()),
            duplicate,
            membership: None,
        },
    )
}

fn completed(tick: u64, client: u32, command: &str) -> TraceEvent<Raft> {
    observed(
        tick,
        client,
        RaftNote::CommandCompleted {
            command: command.to_string(),
            attempts: 1,
        },
    )
}

/// Reader n7 hears `key=value` at `index`, read in `mode` from tick `invoked_at`.
fn read(
    tick: u64,
    key: &str,
    value: Option<&str>,
    index: i64,
    mode: ReadMode,
    invoked_at: i64,
) -> TraceEvent<Raft> {
    observed(
        tick,
        7,
        RaftNote::QueryAnswered(QueryAnswered {
            lease: false,
            key: key.to_string(),
            value: value.map(str::to_string),
            index,
            mode,
            invoked_at,
            attempts: 1,
        }),
    )
}

#[test]
fn reads_are_judged_against_acknowledged_writes() {
    // x=1 by n9 at index 1, acknowledged at t=2; x=2 by n8 at index 2, acknowledged at t=4; a copy of x=3 ignored
    // at 3.
    let writes = || {
        vec![
            write(1, 1, 9, "x=1", false),
            completed(2, 9, "x=1"),
            write(3, 2, 8, "x=2", false),
            completed(4, 8, "x=2"),
            write(5, 3, 9, "x=3", true),
        ]
    };
    let mut trace = writes();
    trace.extend([
        read(6, "x", Some("2"), 2, ReadMode::ReadIndex, 5),
        read(7, "x", Some("1"), 1, ReadMode::Local, 5),
        read(8, "x", Some("1"), 1, ReadMode::ReadIndex, 4),
        read(9, "y", None, 3, ReadMode::ReadIndex, 5),
        read(10, "x", Some("2"), 3, ReadMode::ReadIndex, 5),
    ]);
    let outcomes = Reads::of(&trace);
    let map = |f: fn(&ReadOutcome) -> i64| outcomes.iter().map(f).collect::<Vec<_>>();
    assert_eq!(map(|o| o.acknowledged_index), vec![2, 2, 1, 2, 2]);
    // Only the LOCAL read missed a write acknowledged before it began; a write acknowledged at the read's own
    // first tick does not count, and an ignored copy sets nothing.
    assert_eq!(
        outcomes.iter().map(ReadOutcome::stale).collect::<Vec<_>>(),
        vec![false, true, false, false, false]
    );
    assert!(outcomes.iter().all(ReadOutcome::value_matches));
    assert_eq!(map(ReadOutcome::ticks), vec![1, 2, 4, 4, 5]);
    assert_eq!(outcomes[4].expected, Some("2".to_string()));
    assert_eq!(outcomes[0].client, NodeId::of(7));
    // A stale LOCAL read is measured, not a violation.
    assert_eq!(violations(&trace, 3), Vec::<String>::new());
    let stale = "t=11 n7: linearizable read of x at index 1 missed a write acknowledged at index 2 before it began";
    assert_single_violation(
        stale,
        with(
            writes(),
            read(11, "x", Some("1"), 1, ReadMode::ReadIndex, 5),
        ),
    );
    // A follower read is linearizable too (ADR-0022), and so is a lease read (ADR-0024).
    for mode in [ReadMode::Follower, ReadMode::Lease] {
        assert_single_violation(stale, with(writes(), read(11, "x", Some("1"), 1, mode, 5)));
        assert_eq!(
            violations(&with(writes(), read(11, "x", Some("2"), 2, mode, 5)), 3),
            Vec::<String>::new()
        );
    }
    assert_single_violation(
        "t=11 n7: read x=9 at index 2 where the log gives 2",
        with(writes(), read(11, "x", Some("9"), 2, ReadMode::Local, 5)),
    );
    // The highest acknowledged write counts, whichever was acknowledged last.
    let reversed = vec![
        write(1, 1, 9, "x=1", false),
        write(2, 2, 8, "x=2", false),
        completed(3, 8, "x=2"),
        completed(4, 9, "x=1"),
        read(6, "x", Some("1"), 1, ReadMode::Local, 5),
    ];
    assert_eq!(Reads::of(&reversed)[0].acknowledged_index, 2);
    // A command run twice (at least once, under two request numbers) counts from its first execution: a read
    // between the two executions already sees it.
    let twice = vec![
        write(1, 1, 9, "x=1", false),
        write(2, 2, 8, "y=1", false),
        observed(
            3,
            1,
            RaftNote::Applied {
                expired: false,
                time: 0,
                index: 3,
                term: 1,
                command: "x=1".to_string(),
                request: Some(RequestId::new(NodeId::of(9), 2).unwrap()),
                duplicate: false,
                membership: None,
            },
        ),
        completed(4, 9, "x=1"),
        read(6, "x", Some("1"), 2, ReadMode::ReadIndex, 5),
    ];
    assert_eq!(Reads::of(&twice)[0].acknowledged_index, 1);
    assert_eq!(violations(&twice, 3), Vec::<String>::new());
}

// Leadership transfer (ADR-0019), from Java's RaftNodeTest.

fn transfer(target: NodeId) -> RaftBody {
    RaftBody::TransferLeadership { target }
}

fn timeout_now(term: i64) -> RaftBody {
    RaftBody::TimeoutNow { term }
}

fn started_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::TransferStarted { .. })
}

fn aborted_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::TransferAborted { .. })
}

fn transfer_rejected_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::TransferRejected { .. })
}

#[test]
fn transfer_to_a_caught_up_follower_hands_over_once_and_refuses_clients() {
    // n1 leads term 1 from t=7; n2's reply at t=9 shows it stores the no-op, so n2 is caught up.
    let mut c = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![
                    (8, N1, append_reply(1, true, 1)),
                    (12, N1, append_reply(1, true, 1)),
                ]),
            ),
            (
                N4,
                vec![
                    (11, N1, client_request(1, "a")),
                    (12, N1, query(1, ReadMode::ReadIndex)),
                    (16, N1, client_request(2, "c")),
                ],
            ),
        ],
    );
    c.network
        .schedule_input(SimTime::at(10), N1, transfer(N2))
        .unwrap();
    c.network
        .schedule_input(SimTime::at(13), N1, command("b"))
        .unwrap();
    c.network
        .schedule_input(SimTime::at(18), N1, command("d"))
        .unwrap();
    c.run_until(20).unwrap();
    // Step 3 at once, and only once: the later reply from n2 sends nothing more.
    assert_eq!(
        c.observed(started_notes),
        strings(&["t=10 TransferStarted[term=1, target=n2]"])
    );
    assert_eq!(
        c.received_of_kind(N2, "TimeoutNow"),
        strings(&["t=11 TimeoutNow[term=1]"])
    );
    // Step 1: a request, a query, and a command are refused with the target as hint, and nothing is appended.
    assert_eq!(
        c.received_of_kind(N4, "ClientReply"),
        strings(&["t=13 ClientReply[sequence=1, applied=false, leaderHint=n2]"])
    );
    assert_eq!(
        c.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=14 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n2]"
        ])
    );
    assert_eq!(
        c.observed(rejected_notes),
        strings(&["t=13 CommandRejected[command=b, leaderHint=n2]"])
    );
    // n2 never starts an election here, so the transfer aborts after the minimum timeout, 6 ticks; n1 still leads
    // term 1 and accepts operations again.
    assert_eq!(
        c.observed(aborted_notes),
        strings(&["t=16 TransferAborted[term=1, target=n2]"])
    );
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(c.log(), vec![e(1, NOOP), from_client(1, "c", 2), e(1, "d")]);
    // A new transfer after an abort starts afresh: it sends its own TimeoutNow.
    let mut again = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![(
            N2,
            vote_then_answer(vec![(8, N1, append_reply(1, true, 1))]),
        )],
    );
    again
        .network
        .schedule_input(SimTime::at(10), N1, transfer(N2))
        .unwrap();
    again
        .network
        .schedule_input(SimTime::at(17), N1, transfer(N2))
        .unwrap();
    again.run_until(18).unwrap();
    assert_eq!(
        again.observed(started_notes),
        strings(&[
            "t=10 TransferStarted[term=1, target=n2]",
            "t=17 TransferStarted[term=1, target=n2]"
        ])
    );
    assert_eq!(
        again.received_of_kind(N2, "TimeoutNow"),
        strings(&["t=11 TimeoutNow[term=1]", "t=18 TimeoutNow[term=1]"])
    );
}

#[test]
fn lagging_target_is_caught_up_before_it_is_told_to_time_out() {
    // n1 leads from t=7 and appends the client's "a" at t=9; n3 has answered nothing, so it is behind.
    let mut c = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (N2, vote_then_answer(vec![])),
            (
                N3,
                vec![
                    (11, N1, append_reply(1, true, 1)),
                    (13, N1, append_reply(1, true, 2)),
                ],
            ),
            (N4, vec![(8, N1, client_request(1, "a"))]),
        ],
    );
    c.network
        .schedule_input(SimTime::at(10), N1, transfer(N3))
        .unwrap();
    c.run_until(14).unwrap();
    // Step 2 starts at once: an AppendEntries sent at t=10, before the heartbeat at t=11, from n3's nextIndex.
    let at11: Vec<String> = c
        .received_of_kind(N3, "AppendEntries")
        .into_iter()
        .filter(|line| line.starts_with("t=11 "))
        .collect();
    assert_eq!(
        at11,
        vec![format!(
            "t=11 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[{}, {}], leaderCommit=0]",
            e(1, NOOP),
            from_client(1, "a", 1)
        )]
    );
    // A reply that stores only the no-op is not caught up; the one that stores "a" is.
    assert_eq!(c.received_of_kind(N3, "TimeoutNow"), Vec::<String>::new());
    c.run_until(16).unwrap();
    assert_eq!(
        c.received_of_kind(N3, "TimeoutNow"),
        strings(&["t=15 TimeoutNow[term=1]"])
    );
}

#[test]
fn timeout_now_starts_a_real_election_at_once() {
    // n1 follows n2 in term 1 from t=2; n2's TimeoutNow arrives at t=4, long before n1's timeout.
    for config in [patient(), pre_patient()] {
        let mut c = cluster(
            3,
            config,
            vec![],
            vec![(
                N2,
                vec![
                    (1, N1, append(1, 0, 0, vec![], 0)),
                    (3, N1, timeout_now(1)),
                    // A request from an earlier term is stale.
                    (6, N1, timeout_now(1)),
                ],
            )],
        );
        c.run_until(8).unwrap();
        // A candidate of term 2 at once, with a real vote request even under PreVote, flagged as a transfer's.
        assert_eq!(c.state(), state(2, Role::Candidate, Some(N1), None));
        assert_eq!(
            c.received_of_kind(N3, "RequestVote"),
            strings(&["t=5 RequestVote[term=2, lastLogIndex=0, lastLogTerm=0, transfer=true]"])
        );
        assert_eq!(c.received_of_kind(N3, "PreVote"), Vec::<String>::new());
    }
    // A pre-candidate of the term is told too: n1's timer fires at t=8 and the request arrives at t=9.
    let mut pre_candidate = cluster(
        3,
        pre_prompt(),
        vec![],
        vec![(
            N2,
            vec![(1, N1, append(1, 0, 0, vec![], 0)), (8, N1, timeout_now(1))],
        )],
    );
    pre_candidate.run_until(8).unwrap();
    assert_eq!(pre_candidate.state().role, Role::PreCandidate);
    pre_candidate.run_until(9).unwrap();
    assert_eq!(
        pre_candidate.state(),
        state(2, Role::Candidate, Some(N1), None)
    );
    // Only a leader of its own term can send it, so a leader or a candidate of that term fails loudly.
    let mut leader = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (N2, vote_then_answer(vec![])),
            (N3, vec![(8, N1, timeout_now(1))]),
        ],
    );
    assert!(matches!(leader.run_until(10), Err(Error::State(_))));
    let mut candidate = cluster(
        3,
        prompt(),
        vec![],
        vec![(N2, vec![(6, N1, timeout_now(1))])],
    );
    assert!(matches!(candidate.run_until(8), Err(Error::State(_))));
}

#[test]
fn transfer_requests_are_rejected_unless_a_leader_can_hand_over() {
    let mut follower = cluster(3, patient(), vec![], vec![]);
    follower
        .network
        .schedule_input(SimTime::at(1), N1, transfer(N2))
        .unwrap();
    follower.run_until(2).unwrap();
    assert_eq!(
        follower.observed(transfer_rejected_notes),
        strings(&["t=1 TransferRejected[target=n2, reason=NOT_LEADER]"])
    );
    // n1 leads from t=7: to itself, then to n3 (started), then to n2 while still transferring.
    let mut leader = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![(N2, vote_then_answer(vec![]))],
    );
    for (at, target) in [(8, N1), (9, N3), (10, N2)] {
        leader
            .network
            .schedule_input(SimTime::at(at), N1, transfer(target))
            .unwrap();
    }
    leader.run_until(10).unwrap();
    assert_eq!(
        leader.observed(transfer_rejected_notes),
        strings(&[
            "t=8 TransferRejected[target=n1, reason=SELF]",
            "t=10 TransferRejected[target=n2, reason=BUSY]"
        ])
    );
    assert_eq!(
        leader.observed(started_notes),
        strings(&["t=9 TransferStarted[term=1, target=n3]"])
    );
    // A target outside the cluster is invalid input, and so is any other body.
    leader
        .network
        .schedule_input(SimTime::at(11), N1, transfer(N4))
        .unwrap();
    assert!(matches!(leader.run_until(11), Err(Error::Argument(_))));
    let mut other = cluster(3, patient(), vec![], vec![]);
    other
        .network
        .schedule_input(SimTime::at(1), N1, timeout_now(1))
        .unwrap();
    assert!(matches!(other.run_until(1), Err(Error::Argument(_))));
    // A transfer is input, never a message between nodes.
    let mut sent = cluster(
        3,
        patient(),
        vec![],
        vec![(N2, vec![(1, N1, transfer(N3))])],
    );
    assert!(matches!(sent.run_until(3), Err(Error::Argument(_))));
}

#[test]
fn a_transfer_ends_with_its_leadership() {
    // n2 is caught up and told to time out at t=11; its vote request reaches n1 at t=12. n1 steps down and votes
    // for it; the transfer timer is cancelled, so it never fires on a follower (that would fail).
    let mut handed_over = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (
                N2,
                vote_then_answer(vec![
                    (8, N1, append_reply(1, true, 1)),
                    (11, N1, request_vote(2, 1, 1)),
                ]),
            ),
            (N4, vec![(13, N1, client_request(1, "a"))]),
        ],
    );
    handed_over
        .network
        .schedule_input(SimTime::at(10), N1, transfer(N2))
        .unwrap();
    handed_over.run_until(17).unwrap();
    assert_eq!(
        handed_over.state(),
        state(2, Role::Follower, Some(N2), None)
    );
    assert_eq!(
        handed_over.received_of_kind(N2, "VoteReply"),
        strings(&["t=13 VoteReply[term=2, granted=true]"])
    );
    assert_eq!(handed_over.observed(aborted_notes), Vec::<String>::new());
    // The transfer is forgotten too: as a follower that knows no leader yet, n1 refuses with no hint.
    assert_eq!(
        handed_over.received_of_kind(N4, "ClientReply"),
        strings(&["t=15 ClientReply[sequence=1, applied=false, leaderHint=null]"])
    );
    // A crash ends one too: recovered, n1 leads term 2 from t=19 and appends the client's request.
    let mut crashed = cluster_of(
        4,
        &SERVERS,
        prompt(),
        vec![],
        vec![
            (N2, vote_then_answer(vec![(18, N1, vote_reply(2, true))])),
            (N4, vec![(20, N1, client_request(1, "a"))]),
        ],
    );
    crashed
        .network
        .schedule_input(SimTime::at(10), N1, transfer(N3))
        .unwrap();
    crashed.network.schedule_crash(SimTime::at(11), N1).unwrap();
    crashed
        .network
        .schedule_recover(SimTime::at(12), N1)
        .unwrap();
    crashed.run_until(22).unwrap();
    assert_eq!(crashed.state(), state(2, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(crashed.log().last(), Some(&from_client(2, "a", 1)));
    assert_eq!(
        crashed.received_of_kind(N4, "ClientReply"),
        Vec::<String>::new()
    );
}

fn appended(tick: u64, node: u32, index: i64, term: i64, command: &str) -> TraceEvent<Raft> {
    observed(
        tick,
        node,
        RaftNote::Appended {
            index,
            term,
            command: command.to_string(),
            membership: None,
        },
    )
}

fn started(tick: u64, node: u32, term: i64, target: u32) -> TraceEvent<Raft> {
    observed(tick, node, transfer_started(term, target))
}

fn transfer_started(term: i64, target: u32) -> RaftNote {
    RaftNote::TransferStarted {
        term,
        target: NodeId::of(target),
    }
}

fn transfer_aborted(tick: u64, node: u32, term: i64, target: u32) -> TraceEvent<Raft> {
    observed(
        tick,
        node,
        RaftNote::TransferAborted {
            term,
            target: NodeId::of(target),
        },
    )
}

#[test]
fn transfer_values_validate() {
    assert_eq!(
        RaftBody::TimeoutNow { term: 1 }.to_string(),
        "TimeoutNow[term=1]"
    );
    assert_eq!(
        transfer_started(1, 2).to_string(),
        "TransferStarted[term=1, target=n2]"
    );
    assert_eq!(
        RaftNote::TransferRejected {
            target: N2,
            reason: TransferRefusal::Busy
        }
        .to_string(),
        "TransferRejected[target=n2, reason=BUSY]"
    );
    assert_eq!(transfer(N2).to_string(), "TransferLeadership[target=n2]");
    assert!(matches!(
        RaftBody::TimeoutNow { term: 0 }.checked(),
        Err(Error::Argument(_))
    ));
    assert!(matches!(
        values::transfer_note(0, N2, true),
        Err(Error::Argument(_))
    ));
    assert!(matches!(
        values::transfer_note(0, N2, false),
        Err(Error::Argument(_))
    ));
    assert_eq!(
        values::transfer_note(1, N2, false).unwrap().to_string(),
        "TransferAborted[term=1, target=n2]"
    );
    assert_eq!(RaftBody::TimeoutNow { term: 3 }.term(), 3);
    assert_eq!(transfer(N2).term(), 0);
}

#[test]
fn monitor_checks_transfer_discipline() {
    let transferring = with(legitimate(), started(5, 1, 1, 2));
    assert_eq!(violations(&transferring, 5), Vec::<String>::new());
    assert_single_violation(
        "t=6 n1: appended entry 2 while transferring to n2",
        with(transferring_again(), appended(6, 1, 2, 1, "x=1")),
    );
    // An abort ends the transfer, and so does any state not leading its term; then appending is fine.
    let aborted = with(transferring_again(), transfer_aborted(9, 1, 1, 2));
    assert_eq!(
        violations(&with(aborted, appended(10, 1, 2, 1, "x=1")), 5),
        Vec::<String>::new()
    );
    let mut leads_again = with(transferring_again(), noted(9, 1, 2, Role::Follower, 2, 0));
    leads_again.extend([
        noted(20, 1, 3, Role::Candidate, 1, 0),
        noted(21, 3, 3, Role::Follower, 1, 0),
        noted(21, 4, 3, Role::Follower, 1, 0),
        noted(22, 1, 3, Role::Leader, 1, 1),
        appended(22, 1, 2, 3, NOOP),
    ]);
    assert_eq!(violations(&leads_again, 5), Vec::<String>::new());
    // A state of the same term that still leads keeps it going.
    let same_term = with(transferring_again(), noted(7, 1, 1, Role::Leader, 1, 1));
    assert_single_violation(
        "appended entry 2 while transferring to n2",
        with(same_term, appended(8, 1, 2, 1, "x=1")),
    );
    // Only a leader of the term may start one: a follower, and a leader of another term, may not.
    assert_single_violation(
        "t=5 n2: started a transfer to n3 in term 1 without leading it",
        with(legitimate(), started(5, 2, 1, 3)),
    );
    assert_single_violation(
        "t=5 n1: started a transfer to n2 in term 2 without leading it",
        with(legitimate(), started(5, 1, 2, 2)),
    );
    assert_single_violation(
        "t=1 n4: started a transfer to n2 in term 1 without leading it",
        vec![started(1, 4, 1, 2)],
    );
}

/// The legitimate election with n1 transferring to n2 from t=5.
fn transferring_again() -> Vec<TraceEvent<Raft>> {
    with(legitimate(), started(5, 1, 1, 2))
}

#[test]
fn monitor_checks_transfer_targets() {
    assert_single_violation(
        "t=5 n1: started a transfer to itself",
        with(legitimate(), started(5, 1, 1, 1)),
    );
    assert_eq!(
        violations(&with(legitimate(), started(5, 1, 1, 4)), 5),
        Vec::<String>::new()
    );
    // With memberships, to another member: n4 is a server outside the membership n1..n3.
    let three = Membership::of([N1, N2, N3]);
    let bootstraps: BTreeMap<NodeId, Membership> = [N1, N2, N3]
        .into_iter()
        .map(|id| (id, three.clone()))
        .collect();
    let check = |extra| invariants::violations(&with(elected_again(), extra), &bootstraps).unwrap();
    assert_eq!(check(started(5, 1, 1, 3)), Vec::<String>::new());
    assert_eq!(
        check(started(5, 1, 1, 4)),
        strings(&["t=5 n1: started a transfer to n4, outside its membership n1,n2,n3"])
    );
    assert_eq!(
        check(started(5, 1, 1, 1)),
        strings(&["t=5 n1: started a transfer to itself"])
    );
}

/// n1 elected by n2 in a membership of three.
fn elected_again() -> Vec<TraceEvent<Raft>> {
    vec![
        noted(1, 1, 1, Role::Candidate, 1, 0),
        noted(2, 2, 1, Role::Follower, 1, 0),
        noted(3, 1, 1, Role::Leader, 1, 1),
    ]
}

#[test]
fn transfers_are_decided_by_what_happens_first() {
    let outcome =
        |started: u64, leader: u32, term: i64, target: u32, result, ended: Option<u64>| {
            TransferOutcome {
                started_at: SimTime::at(started),
                leader: NodeId::of(leader),
                term,
                target: NodeId::of(target),
                result,
                ended_at: ended.map(SimTime::at),
            }
        };
    // Completed: n2 is the first leader of a later term, 4 ticks after the start.
    let completed = transfers(&[
        noted(3, 1, 1, Role::Leader, 1, 1),
        started(5, 1, 1, 2),
        noted(6, 1, 1, Role::Leader, 1, 1),
        noted(7, 2, 2, Role::Candidate, 2, 0),
        noted(9, 2, 2, Role::Leader, 2, 2),
    ])
    .unwrap();
    assert_eq!(
        completed,
        vec![outcome(5, 1, 1, 2, TransferResult::Completed, Some(9))]
    );
    assert_eq!(completed[0].ticks().unwrap(), 4);
    // Once decided, a transfer stays decided: a leader of a still later term changes nothing.
    assert_eq!(
        transfers(&[
            noted(3, 1, 1, Role::Leader, 1, 1),
            started(5, 1, 1, 2),
            noted(9, 2, 2, Role::Leader, 2, 2),
            noted(30, 3, 3, Role::Leader, 3, 3),
        ])
        .unwrap(),
        completed
    );
    // Aborted before anyone else leads: a later win by the target does not change that.
    let aborted = transfers(&[
        started(5, 1, 1, 3),
        transfer_aborted(11, 1, 1, 3),
        noted(30, 3, 2, Role::Leader, 3, 3),
    ])
    .unwrap();
    assert_eq!(aborted[0].result, TransferResult::Aborted);
    assert_eq!(aborted[0].ticks().unwrap(), 6);
    // Failed: another node led a later term first; or nothing decided it.
    let failed = transfers(&[started(5, 1, 1, 2), noted(9, 3, 2, Role::Leader, 3, 3)]).unwrap();
    assert_eq!(
        failed,
        vec![outcome(5, 1, 1, 2, TransferResult::Failed, Some(9))]
    );
    let undecided = transfers(&[started(5, 1, 1, 2)]).unwrap();
    assert_eq!(undecided[0].result, TransferResult::Failed);
    assert_eq!(undecided[0].ended_at, None);
    assert!(matches!(undecided[0].ticks(), Err(Error::State(_))));
    // Two at once stay in the order they started, whichever is decided first; each abort matches its own term.
    let two = transfers(&[
        started(5, 1, 1, 2),
        started(6, 3, 2, 2),
        transfer_aborted(12, 3, 2, 2),
        noted(14, 2, 3, Role::Leader, 2, 2),
    ])
    .unwrap();
    assert_eq!(
        two.iter().map(|outcome| outcome.leader).collect::<Vec<_>>(),
        vec![N1, N3]
    );
    assert_eq!(
        two.iter().map(|outcome| outcome.result).collect::<Vec<_>>(),
        vec![TransferResult::Completed, TransferResult::Aborted]
    );
    assert!(matches!(
        transfers(&[started(5, 1, 1, 2), transfer_aborted(6, 1, 2, 2)]),
        Err(Error::Argument(_))
    ));
    // A cut-off leader may abort after a later leader was observed: the earlier decision stands.
    assert_eq!(
        transfers(&[
            started(5, 1, 1, 2),
            noted(9, 3, 2, Role::Leader, 3, 3),
            transfer_aborted(25, 1, 1, 2),
        ])
        .unwrap(),
        failed
    );
    assert!(matches!(
        transfers(&[transfer_aborted(6, 1, 1, 2)]),
        Err(Error::Argument(_))
    ));
}

// Snapshots and log compaction (ADR-0020), from Java's `RaftNodeTest` and `RaftValuesTest`.

fn with_threshold(config: RaftConfig, threshold: i32) -> RaftConfig {
    RaftConfig {
        snapshot_threshold: threshold,
        ..config
    }
    .checked()
    .unwrap()
}

/// A snapshot with no sessions.
fn snapshot(index: i64, term: i64, values: &[(&str, &str)], executed: i64) -> Snapshot {
    let values = values
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    Snapshot::new(index, term, values, BTreeMap::new(), executed, None, 0).unwrap()
}

fn install(term: i64, snapshot: Snapshot) -> RaftBody {
    RaftBody::InstallSnapshot {
        term,
        snapshot: Rc::new(snapshot),
        offset: 0,
        done: true,
    }
}

fn taken_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::SnapshotTaken { .. })
}

fn installed_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::SnapshotInstalled { .. })
}

fn restored_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::SnapshotRestored { .. })
}

impl Cluster {
    fn snapshot(&self) -> Option<Snapshot> {
        self.subject.borrow().snapshot().cloned()
    }

    fn snapshot_index(&self) -> i64 {
        self.subject.borrow().snapshot_index()
    }

    fn last_index(&self) -> i64 {
        self.subject.borrow().last_index()
    }
}

#[test]
fn follower_compacts_only_applied_entries_at_the_threshold() {
    // Threshold 2: three entries arrive at t=2, two commit at t=3, the third at t=4.
    let mut c = cluster(
        3,
        with_threshold(patient(), 2),
        vec![],
        vec![(
            N2,
            vec![
                (1, N1, append(1, 0, 0, entries(&["a=1", "b=2", "c=3"]), 0)),
                (2, N1, append(1, 3, 1, vec![], 2)),
                (3, N1, append(1, 3, 1, vec![], 3)),
            ],
        )],
    );
    c.run_until(2).unwrap();
    assert!(c.snapshot().is_none());
    c.run_until(3).unwrap();
    // Two applied entries reach the threshold: the snapshot covers them, not the uncommitted third.
    assert_eq!(
        c.snapshot(),
        Some(snapshot(2, 1, &[("a", "1"), ("b", "2")], 2))
    );
    assert_eq!(c.log(), entries(&["c=3"]));
    assert_eq!(c.snapshot_index(), 2);
    assert_eq!(c.last_index(), 3);
    assert!(c.applied().is_empty());
    c.run_until(10).unwrap();
    // One more applied entry is below the threshold: no second snapshot.
    assert_eq!(
        c.observed(taken_notes),
        strings(&["t=3 SnapshotTaken[index=2, term=1]"])
    );
    assert_eq!(c.applied(), strings(&["c=3"]));
    assert_eq!(c.subject.borrow().executed_count(), 3);
    assert_eq!(c.subject.borrow().applied_index(), 3);
    assert!(violations(c.network.trace(), 3).is_empty());
}

#[test]
fn consistency_check_works_across_the_snapshot() {
    // As above, n1 holds a snapshot at 2 (term 1) and entry 3 by t=4.
    let mut c = cluster(
        3,
        with_threshold(patient(), 2),
        vec![],
        vec![(
            N2,
            vec![
                (1, N1, append(1, 0, 0, entries(&["a=1", "b=2", "c=3"]), 2)),
                // Follows the snapshot's own index and term: accepted, entry 3 kept, entry 4 added.
                (4, N1, append(1, 2, 1, entries(&["c=3", "d=4"]), 2)),
                // Follows an entry the snapshot replaced: committed here, so the same; entries up to 2 are skipped.
                (5, N1, append(1, 1, 1, entries(&["b=2", "c=3"]), 2)),
                // Claims another term at the snapshot's index: refused like any mismatch.
                (6, N1, append(1, 2, 2, entries(&["x"]), 2)),
                // Starts from the beginning: the entries the snapshot replaced are skipped, the rest match.
                (
                    7,
                    N1,
                    append(1, 0, 0, entries(&["a=1", "b=2", "c=3", "d=4"]), 2),
                ),
            ],
        )],
    );
    c.run_until(10).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&[
            "t=3 AppendReply[term=1, success=true, matchIndex=3]",
            "t=6 AppendReply[term=1, success=true, matchIndex=4]",
            "t=7 AppendReply[term=1, success=true, matchIndex=3]",
            "t=8 AppendReply[term=1, success=false, matchIndex=0]",
            "t=9 AppendReply[term=1, success=true, matchIndex=4]"
        ])
    );
    assert_eq!(c.log(), entries(&["c=3", "d=4"]));
    assert_eq!(c.snapshot_index(), 2);
    assert!(!c.network.failed());
}

#[test]
fn leader_sends_its_snapshot_only_to_peers_that_need_compacted_entries() {
    // n1 holds x=5 and leads term 1 from t=7 with its no-op at 2; threshold 1. n2 acknowledges both at t=9,
    // which commits them, and n1 compacts at once. n3 never answered, so it still needs entry 2.
    let mut c = cluster_of(
        4,
        &SERVERS,
        with_threshold(prompt(), 1),
        vec![e(1, "x=5")],
        vec![
            (
                N2,
                vote_then_answer(vec![(8, N1, append_reply(1, true, 2))]),
            ),
            (N3, vec![(12, N1, append_reply(1, true, 2))]),
            (N4, vec![(10, N1, query(1, ReadMode::Local))]),
        ],
    );
    c.run_until(12).unwrap();
    assert_eq!(
        c.observed(taken_notes),
        strings(&["t=9 SnapshotTaken[index=2, term=1]"])
    );
    assert!(c.log().is_empty());
    // The heartbeat at t=11: n3 gets the snapshot, n2 an AppendEntries anchored on the snapshot's term.
    assert_eq!(
        c.received_of_kind(N3, "InstallSnapshot"),
        strings(&["t=12 InstallSnapshot[term=1, snapshot=Snapshot[index=2, term=1, values={x=5}, sessions={}, executed=2]]"])
    );
    assert!(c.received(N2).contains(
        &"t=12 AppendEntries[term=1, prevLogIndex=2, prevLogTerm=1, entries=[], leaderCommit=2]"
            .to_string()
    ));
    assert!(c.received_of_kind(N2, "InstallSnapshot").is_empty());
    // A read is answered from the snapshot's state.
    assert_eq!(
        c.received_of_kind(N4, "QueryReply"),
        strings(&["t=12 QueryReply[sequence=1, answered=true, value=5, index=2, leaderHint=n1]"])
    );
    // n3's reply, whose match is the snapshot's index, ends the snapshots: the next heartbeat is an AppendEntries.
    c.run_until(16).unwrap();
    assert_eq!(c.received_of_kind(N3, "InstallSnapshot").len(), 1);
    assert!(c.received(N3).contains(
        &"t=16 AppendEntries[term=1, prevLogIndex=2, prevLogTerm=1, entries=[], leaderCommit=2]"
            .to_string()
    ));
}

#[test]
fn install_keeps_a_matching_suffix_and_otherwise_discards_the_log() {
    let offered = snapshot(2, 1, &[("a", "1"), ("b", "2")], 2);
    // n1 holds a, b, c uncommitted; the snapshot ends with its entry 2, so entry 3 stays.
    let mut matching = cluster(
        3,
        patient(),
        entries(&["a=1", "b=2", "c=3"]),
        vec![(N2, vec![(1, N1, install(1, offered.clone()))])],
    );
    matching.run_until(5).unwrap();
    assert_eq!(matching.log(), entries(&["c=3"]));
    assert_eq!(matching.snapshot(), Some(offered.clone()));
    assert_eq!(matching.commit(), 2);
    assert_eq!(matching.subject.borrow().applied_index(), 2);
    assert_eq!(matching.subject.borrow().executed_count(), 2);
    assert_eq!(
        matching.observed(installed_notes),
        strings(&["t=2 SnapshotInstalled[index=2, term=1]"])
    );
    assert_eq!(
        matching.received(N2),
        strings(&["t=3 AppendReply[term=1, success=true, matchIndex=2]"])
    );
    assert_eq!(matching.state(), state(1, Role::Follower, None, Some(N2)));
    // Here n1's entry 2 has term 1 but the term-2 leader's snapshot ends with a term-2 entry: the whole log goes.
    let mut conflicting = cluster(
        3,
        patient(),
        entries(&["a=1", "x=9", "c=3"]),
        vec![(
            N2,
            vec![(
                1,
                N1,
                install(2, snapshot(2, 2, &[("a", "1"), ("b", "2")], 2)),
            )],
        )],
    );
    conflicting.run_until(5).unwrap();
    assert!(conflicting.log().is_empty());
    assert_eq!(conflicting.last_index(), 2);
    // So does a log that ends before the snapshot.
    let mut behind = cluster(
        3,
        patient(),
        entries(&["a=1"]),
        vec![(N2, vec![(1, N1, install(1, offered))])],
    );
    behind.run_until(5).unwrap();
    assert!(behind.log().is_empty());
    assert_eq!(behind.commit(), 2);
}

#[test]
fn covered_or_stale_snapshots_change_nothing() {
    let mut c = cluster(
        3,
        patient(),
        vec![],
        vec![
            (
                N2,
                vec![
                    (1, N1, append(1, 0, 0, entries(&["a=1", "b=2"]), 2)),
                    // n1 already committed index 1: it keeps its log and only acknowledges.
                    (2, N1, install(1, snapshot(1, 1, &[("a", "1")], 1))),
                    // After n3 leads term 2, a term-1 snapshot is refused with the current term.
                    (
                        4,
                        N1,
                        install(1, snapshot(2, 1, &[("a", "1"), ("b", "2")], 2)),
                    ),
                ],
            ),
            (N3, vec![(3, N1, append(2, 2, 1, vec![], 2))]),
        ],
    );
    c.run_until(10).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&[
            "t=3 AppendReply[term=1, success=true, matchIndex=2]",
            "t=4 AppendReply[term=1, success=true, matchIndex=1]",
            "t=6 AppendReply[term=2, success=false, matchIndex=0]"
        ])
    );
    assert!(c.snapshot().is_none());
    assert_eq!(c.log(), entries(&["a=1", "b=2"]));
    assert!(c.observed(installed_notes).is_empty());
    assert_eq!(c.state(), state(2, Role::Follower, None, Some(N3)));
}

#[test]
fn recovery_starts_from_the_snapshot_with_its_sessions() {
    // Threshold 2: client n4's requests 1-3; n1 snapshots at 2 (sessions n4:1-2), applies 3, then crashes.
    let requests = vec![
        from_client(1, "a=1", 1),
        from_client(1, "b=2", 2),
        from_client(1, "c=3", 3),
    ];
    let mut c = cluster_of(
        4,
        &SERVERS,
        with_threshold(patient(), 2),
        vec![],
        vec![(
            N2,
            vec![
                (1, N1, append(1, 0, 0, requests, 2)),
                (2, N1, append(1, 3, 1, vec![], 3)),
                // After the recovery: request 1 again, appended by a retry, commits with entry 3.
                (8, N1, append(1, 3, 1, vec![from_client(1, "a=1", 1)], 4)),
            ],
        )],
    );
    c.network.schedule_crash(SimTime::at(5), N1).unwrap();
    c.network.schedule_recover(SimTime::at(7), N1).unwrap();
    c.run_until(7).unwrap();
    // Restored: the snapshot's state, applied and committed through its index; the log after it kept.
    assert_eq!(
        c.observed(restored_notes),
        strings(&["t=7 SnapshotRestored[index=2, term=1]"])
    );
    assert_eq!(c.commit(), 2);
    assert_eq!(c.subject.borrow().applied_index(), 2);
    assert!(c.applied().is_empty());
    assert_eq!(c.subject.borrow().executed_count(), 2);
    assert_eq!(c.log(), vec![from_client(1, "c=3", 3)]);
    c.run_until(10).unwrap();
    // It applies only the later entries, and its sessions remember request 1 from the snapshot.
    assert_eq!(
        c.observed(applied_notes),
        strings(&[
            "t=2 EntryApplied[index=1, term=1, command=a=1, request=n4#1, duplicate=false]",
            "t=2 EntryApplied[index=2, term=1, command=b=2, request=n4#2, duplicate=false]",
            "t=3 EntryApplied[index=3, term=1, command=c=3, request=n4#3, duplicate=false]",
            "t=9 EntryApplied[index=3, term=1, command=c=3, request=n4#3, duplicate=false]",
            "t=9 EntryApplied[index=4, term=1, command=a=1, request=n4#1, duplicate=true]"
        ])
    );
    // Entries 3 and 4 reach the threshold again: the new snapshot counts the duplicate as applied, not executed.
    assert_eq!(
        c.observed(taken_notes),
        strings(&[
            "t=2 SnapshotTaken[index=2, term=1]",
            "t=9 SnapshotTaken[index=4, term=1]"
        ])
    );
    let values = [("a", "1"), ("b", "2"), ("c", "3")]
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    let mut sessions = BTreeMap::new();
    sessions.insert(N4, BTreeSet::from([1, 2, 3]));
    assert_eq!(
        c.snapshot(),
        Some(Snapshot::new(4, 1, values, sessions, 3, None, 0).unwrap())
    );
    assert!(violations(c.network.trace(), 3).is_empty());
}

#[test]
fn votes_compare_the_last_entry_across_the_snapshot() {
    // Threshold 2: n1 applies a, b, c at t=2 and compacts all three; its last entry is (3, term 1), in the snapshot.
    let mut c = cluster(
        3,
        with_threshold(patient(), 2),
        vec![],
        vec![
            (
                N2,
                vec![(1, N1, append(1, 0, 0, entries(&["a=1", "b=2", "c=3"]), 3))],
            ),
            (
                N3,
                vec![
                    (3, N1, request_vote(2, 1, 1)),
                    (4, N1, request_vote(3, 3, 1)),
                ],
            ),
        ],
    );
    c.run_until(7).unwrap();
    assert!(c.log().is_empty());
    assert_eq!(c.snapshot_index(), 3);
    // A candidate whose log ends at 1 is behind the snapshot; one that ends at 3 is not.
    assert_eq!(
        c.received_of_kind(N3, "VoteReply"),
        strings(&[
            "t=5 VoteReply[term=2, granted=false]",
            "t=6 VoteReply[term=3, granted=true]"
        ])
    );
    // n1's own candidacy names the snapshot's last entry.
    c.run_until(70).unwrap();
    assert!(c.received_of_kind(N2, "RequestVote")[0]
        .ends_with(" RequestVote[term=4, lastLogIndex=3, lastLogTerm=1]"));
}

#[test]
fn conflicts_after_the_snapshot_are_truncated_there() {
    // Threshold 2: n1 holds a snapshot at 2 and two uncommitted entries after it; a term-2 leader replaces them.
    let mut c = cluster(
        3,
        with_threshold(patient(), 2),
        vec![],
        vec![
            (
                N2,
                vec![(
                    1,
                    N1,
                    append(1, 0, 0, entries(&["a=1", "b=2", "c=3", "d=4"]), 2),
                )],
            ),
            (N3, vec![(3, N1, append(2, 2, 1, vec![e(2, "x=9")], 2))]),
        ],
    );
    c.run_until(3).unwrap();
    assert_eq!(c.snapshot_index(), 2);
    assert_eq!(c.log(), entries(&["c=3", "d=4"]));
    c.run_until(6).unwrap();
    assert_eq!(c.log(), vec![e(2, "x=9")]);
    assert_eq!(c.last_index(), 3);
    assert_eq!(
        c.received(N3),
        strings(&["t=5 AppendReply[term=2, success=true, matchIndex=3]"])
    );
}

#[test]
fn snapshot_values_validate_and_print_ranges() {
    let n6 = NodeId::of(6);
    let values: BTreeMap<String, String> = [("a".to_string(), "1".to_string())].into();
    let mut sessions = BTreeMap::new();
    sessions.insert(n6, BTreeSet::from([1, 2, 3, 5, 7, 8]));
    let taken = Snapshot::new(9, 2, values.clone(), sessions.clone(), 7, None, 0).unwrap();
    assert_eq!(
        taken.to_string(),
        "Snapshot[index=9, term=2, values={a=1}, sessions={n6:1-3,5,7-8}, executed=7]"
    );
    assert_eq!(taken.records(), 2);
    let invalid = |index, term, executed| {
        Snapshot::new(
            index,
            term,
            values.clone(),
            sessions.clone(),
            executed,
            None,
            0,
        )
    };
    for (index, term, executed, message) in [
        (
            0,
            1,
            0,
            "A snapshot covers at least one entry, of a term >= 1",
        ),
        (
            1,
            0,
            0,
            "A snapshot covers at least one entry, of a term >= 1",
        ),
        (
            3,
            1,
            4,
            "A snapshot executed between 0 and 3 commands, not 4",
        ),
        (
            3,
            1,
            -1,
            "A snapshot executed between 0 and 3 commands, not -1",
        ),
    ] {
        assert_eq!(
            invalid(index, term, executed),
            Err(Error::Argument(message.to_string()))
        );
    }
    assert_eq!(invalid(3, 1, 3).unwrap().executed(), 3);
    assert_eq!(
        Snapshot::new(1, 1, BTreeMap::new(), BTreeMap::new(), 0, None, -1),
        Err(Error::Argument(
            "A snapshot's time is non-negative".to_string()
        ))
    );
    // With a membership and a time, both print last, as Java's do.
    let kept = Snapshot::new(
        1,
        1,
        BTreeMap::new(),
        BTreeMap::new(),
        1,
        Some(Membership::of([N1, N2])),
        5,
    )
    .unwrap();
    assert_eq!(
        kept.to_string(),
        format!(
            "Snapshot[index=1, term=1, values={{}}, sessions={{}}, executed=1, membership={}, time=5]",
            Membership::of([N1, N2])
        )
    );
    assert_eq!(ranges(&BTreeSet::from([4])), "4");
    assert_eq!(ranges(&BTreeSet::new()), "");
    // A leader cannot hold a snapshot of a later term than its own.
    assert_eq!(
        install(1, taken.clone()).checked(),
        Err(Error::Argument(
            "A leader of term 1 cannot hold a snapshot of term 2".to_string()
        ))
    );
    let message = install(2, taken);
    assert_eq!(message.term(), 2);
    assert!(message.clone().checked().is_ok());
    for (index, term) in [(0, 1), (1, 0)] {
        for event in [
            SnapshotEvent::Taken,
            SnapshotEvent::Installed,
            SnapshotEvent::Restored,
        ] {
            assert_eq!(
                snapshot_note(event, index, term),
                Err(Error::Argument(
                    "A snapshot covers at least one entry, of a term >= 1".to_string()
                ))
            );
        }
    }
    assert_eq!(
        snapshot_note(SnapshotEvent::Restored, 2, 1)
            .unwrap()
            .to_string(),
        "SnapshotRestored[index=2, term=1]"
    );
    assert_eq!(
        RaftConfig {
            snapshot_threshold: -1,
            ..config(20, 40, 8)
        }
        .checked(),
        Err(Error::Argument(
            "The snapshot threshold is 0 (never) or a number of entries".to_string()
        ))
    );
    // The options keep the threshold, and a threshold alone is a configuration the port runs.
    let threshold = with_threshold(config(20, 40, 8), 5);
    assert!(threshold.is_ported() && !threshold.is_core());
    assert!(RaftConfig {
        snapshot_chunk: 4,
        snapshot_anchor: true,
        ..threshold
    }
    .is_ported());
    // Since R22 a disk, answering early, and torn writes are options the port runs too (ADR-0038).
    assert!(RaftConfig {
        disk_delay: 4,
        persist_later: true,
        torn_writes: true,
        ..threshold
    }
    .is_ported());
}

/// An applied entry of client n9's request `sequence`, as Java's `RaftValuesTest.request` builds it.
fn request_applied(
    tick: u64,
    node: u32,
    index: i64,
    sequence: i64,
    duplicate: bool,
) -> TraceEvent<Raft> {
    observed(
        tick,
        node,
        RaftNote::Applied {
            expired: false,
            time: 0,
            index,
            term: 1,
            command: "a".to_string(),
            request: Some(RequestId::new(NodeId::of(9), sequence).unwrap()),
            duplicate,
            membership: None,
        },
    )
}

fn snapshot_event(
    tick: u64,
    node: u32,
    event: SnapshotEvent,
    index: i64,
    term: i64,
) -> TraceEvent<Raft> {
    observed(tick, node, snapshot_note(event, index, term).unwrap())
}

#[test]
fn monitor_checks_snapshots() {
    use SnapshotEvent::{Installed, Restored, Taken};
    // n1 applies 1 and 2 and snapshots at 2; n2 installs it and applies 3; n1 recovers from its snapshot and applies 3.
    let good = vec![
        applied(1, 1, 1, 1, "a"),
        applied(2, 1, 2, 1, "b"),
        snapshot_event(2, 1, Taken, 2, 1),
        snapshot_event(3, 2, Installed, 2, 1),
        applied(4, 1, 3, 1, "c"),
        applied(4, 2, 3, 1, "c"),
        recovered(5, 1),
        snapshot_event(5, 1, Restored, 2, 1),
        applied(6, 1, 3, 1, "c"),
    ];
    assert!(violations(&good, 3).is_empty());
    // A snapshot is taken only at the last applied index.
    assert_single_violation(
        "t=2 n1: took a snapshot at index 1 after applying through 2",
        vec![
            applied(1, 1, 1, 1, "a"),
            applied(2, 1, 2, 1, "b"),
            snapshot_event(2, 1, Taken, 1, 1),
        ],
    );
    // Its term is the applied entry's, and an index nobody applied cannot be covered.
    assert_single_violation(
        "t=2 n1: took a snapshot at index 1 of term 2 where an entry of term 1 was applied",
        vec![applied(1, 1, 1, 1, "a"), snapshot_event(2, 1, Taken, 1, 2)],
    );
    assert_single_violation(
        "t=3 n2: installed a snapshot at index 5 of term 1 where nothing was applied",
        vec![
            applied(1, 1, 1, 1, "a"),
            snapshot_event(3, 2, Installed, 5, 1),
            applied(4, 2, 6, 1, "x"),
        ],
    );
    assert_single_violation(
        "t=3 n1: restored a snapshot at index 1 of term 3 where an entry of term 1 was applied",
        vec![
            applied(1, 1, 1, 1, "a"),
            recovered(2, 1),
            snapshot_event(3, 1, Restored, 1, 3),
        ],
    );
    // After a snapshot at k the next applied index is k + 1, not 1 and not beyond.
    assert_single_violation(
        "t=4 n2: applied index 1 but its next index was 3",
        vec![
            applied(1, 1, 1, 1, "a"),
            applied(2, 1, 2, 1, "b"),
            snapshot_event(3, 2, Installed, 2, 1),
            applied(4, 2, 1, 1, "a"),
        ],
    );
    // Exactly-once: an installed snapshot counts the requests it covers as executed, and only those.
    let covered = || {
        vec![
            request_applied(1, 1, 1, 1, false),
            request_applied(2, 1, 2, 2, false),
            snapshot_event(3, 2, Installed, 1, 1),
        ]
    };
    assert!(violations(&with(covered(), request_applied(4, 2, 2, 2, false)), 3).is_empty());
    assert_single_violation(
        "t=4 n2: ignored request n9#2 at index 2 without having executed it",
        with(covered(), request_applied(4, 2, 2, 2, true)),
    );
    let repeated = || {
        vec![
            request_applied(1, 1, 1, 1, false),
            request_applied(2, 1, 2, 1, true),
            snapshot_event(3, 2, Installed, 1, 1),
        ]
    };
    assert!(violations(&with(repeated(), request_applied(4, 2, 2, 1, true)), 3).is_empty());
    assert_single_violation(
        "t=4 n2: executed request n9#1 again at index 2",
        with(repeated(), request_applied(4, 2, 2, 1, false)),
    );
}

// Membership changes (ADR-0021, R10), from Java's MembershipTest: one real RaftNode (n1) changing or following
// membership, against scripted peers.

fn first_three() -> Membership {
    Membership::of([N1, N2, N3])
}

fn all_four() -> Membership {
    Membership::of([N1, N2, N3, N4])
}

fn servers(nodes: &[NodeId]) -> BTreeSet<NodeId> {
    nodes.iter().copied().collect()
}

/// n1 as one of `nodes`, starting from `bootstrap`, with an empty log.
fn server(config: RaftConfig, nodes: &[NodeId], bootstrap: Membership) -> RaftNode {
    RaftNode::new(config, &servers(nodes), bootstrap, Vec::new()).unwrap()
}

fn noop_1() -> LogEntry {
    e(1, NOOP)
}

fn configuration(term: i64, membership: Membership) -> LogEntry {
    LogEntry::configuration(term, membership).unwrap()
}

/// A plan whose first message n2 sends at t=6: its vote, which reaches n1 as it stands for term 1.
fn vote(then: Vec<Planned>) -> Vec<Planned> {
    let mut plan = vec![(6, N1, vote_reply(1, true))];
    plan.extend(then);
    plan
}

fn ack(at: i64, match_index: i64) -> Planned {
    (at, N1, append_reply(1, true, match_index))
}

fn add(server: NodeId) -> RaftBody {
    RaftBody::Change(MembershipChange::AddServer(server))
}

fn remove(server: NodeId) -> RaftBody {
    RaftBody::Change(MembershipChange::RemoveServer(server))
}

fn adopted_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::MembershipAdopted { .. })
}

fn change_started_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::MembershipChangeStarted { .. })
}

fn change_committed_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::MembershipChangeCommitted { .. })
}

fn change_aborted_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::MembershipChangeAborted { .. })
}

fn change_rejected_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::MembershipChangeRejected { .. })
}

impl Cluster {
    /// The ticks at which n1's `timer` fired.
    fn fired(&self, timer: &str) -> Vec<u64> {
        self.network
            .trace()
            .iter()
            .filter_map(|event| match event {
                TraceEvent::TimerFired(time, node, name) if *node == N1 && name == timer => {
                    Some(time.ticks())
                }
                _ => None,
            })
            .collect()
    }

    /// The ticks at which `peer` received an AppendEntries.
    fn append_ticks(&self, peer: NodeId) -> Vec<u64> {
        self.received_of_kind(peer, "AppendEntries")
            .iter()
            .map(|line| tick(line))
            .collect()
    }

    fn run(&mut self, ticks: u64) {
        self.network.run_until(SimTime::at(ticks), 10_000).unwrap();
    }

    fn input(&mut self, at: u64, body: RaftBody) {
        self.network
            .schedule_input(SimTime::at(at), N1, body)
            .unwrap();
    }

    fn membership(&self) -> Membership {
        self.subject.borrow().membership().clone()
    }
}

#[test]
fn spare_stands_only_once_it_is_a_member() {
    // A spare follows n2 from t=2, and is told to time out at t=16, but stands only after the configuration
    // entry that adds it arrives at t=21: its timer fires at t=27.
    let mut c = cluster_with(
        3,
        server(prompt(), &[N1, N2, N3], Membership::EMPTY),
        vec![(
            N2,
            vec![
                (1, N1, append(1, 0, 0, vec![noop_1()], 0)),
                (15, N1, timeout_now(1)),
                (
                    20,
                    N1,
                    append(1, 1, 1, vec![configuration(1, first_three())], 0),
                ),
            ],
        )],
    );
    c.run(26);
    assert_eq!(c.fired(ELECTION_TIMER), Vec::<u64>::new());
    assert_eq!(c.received_of_kind(N2, "RequestVote"), Vec::<String>::new());
    assert_eq!(c.state(), state(1, Role::Follower, None, Some(N2)));
    assert_eq!(
        c.observed(adopted_notes),
        strings(&["t=21 MembershipAdopted[index=2, membership=n1,n2,n3]"])
    );
    c.run(28);
    assert_eq!(c.fired(ELECTION_TIMER), vec![27]);
    assert_eq!(
        c.received_of_kind(N2, "RequestVote"),
        strings(&["t=28 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"])
    );
    assert_eq!(c.membership(), first_three());
}

#[test]
fn an_empty_membership_never_stands() {
    // No leader can make an empty configuration (the last member cannot be removed), but an initial log can hold
    // one. Uncommitted, it would let an outsider stand; empty, it never does (ADR-0021, decision 5).
    let node = RaftNode::new(
        prompt(),
        &servers(&[N1, N2, N3]),
        first_three(),
        vec![noop_1(), configuration(1, Membership::EMPTY)],
    )
    .unwrap();
    let mut c = cluster_with(3, node, Vec::new());
    c.run(40);
    assert_eq!(c.membership(), Membership::EMPTY);
    assert_eq!(c.fired(ELECTION_TIMER), Vec::<u64>::new());
    assert_eq!(c.received_of_kind(N2, "RequestVote"), Vec::<String>::new());
}

#[test]
fn outsider_stands_uncounted_until_it_knows_its_removal_committed() {
    // n2 tells n1 at t=2 that it is no longer a member, uncommitted: n1 still stands at t=8, asking only n2 and
    // n3. One vote of two members is not enough, and n1's own does not count; the second elects it. Its no-op
    // commits only with both (t=15), and then n1 steps down for good.
    let mut c = cluster_with(
        3,
        server(prompt(), &[N1, N2, N3], first_three()),
        vec![
            (
                N2,
                vec![
                    (
                        1,
                        N1,
                        append(
                            1,
                            0,
                            0,
                            vec![noop_1(), configuration(1, Membership::of([N2, N3]))],
                            0,
                        ),
                    ),
                    (9, N1, vote_reply(2, true)),
                    (13, N1, append_reply(2, true, 3)),
                ],
            ),
            (
                N3,
                vec![
                    (11, N1, vote_reply(2, true)),
                    (14, N1, append_reply(2, true, 3)),
                ],
            ),
        ],
    );
    c.input(13, add(N1));
    c.run(11);
    assert_eq!(c.state(), state(2, Role::Candidate, Some(N1), None));
    assert_eq!(
        c.received_of_kind(N2, "RequestVote"),
        strings(&["t=9 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"])
    );
    c.run(12);
    assert_eq!(c.state(), state(2, Role::Leader, Some(N1), Some(N1)));
    // A leader outside its own membership makes no change.
    c.run(14);
    assert_eq!(
        c.observed(change_rejected_notes),
        strings(&["t=13 MembershipChangeRejected[change=AddServer[server=n1], reason=BUSY]"])
    );
    // n2's acknowledgement at t=14 is one of the two members: nothing commits yet.
    assert_eq!(c.commit(), 0);
    assert_eq!(c.state().role, Role::Leader);
    c.run(60);
    assert_eq!(c.commit(), 3);
    assert_eq!(c.state(), state(2, Role::Follower, Some(N1), None));
    assert_eq!(c.fired(ELECTION_TIMER), vec![8]);
}

#[test]
fn known_removal_never_stands_until_a_recovery_forgets_it() {
    // The removal arrives committed at t=2, so n1 cancels its timer and ignores a TimeoutNow.
    let mut c = cluster_with(
        3,
        server(prompt(), &[N1, N2, N3], first_three()),
        vec![(
            N2,
            vec![
                (
                    1,
                    N1,
                    append(
                        1,
                        0,
                        0,
                        vec![noop_1(), configuration(1, Membership::of([N2, N3]))],
                        2,
                    ),
                ),
                (20, N1, timeout_now(1)),
            ],
        )],
    );
    c.run(59);
    assert_eq!(c.fired(ELECTION_TIMER), Vec::<u64>::new());
    assert_eq!(c.received_of_kind(N3, "RequestVote"), Vec::<String>::new());
    assert_eq!(c.state(), state(1, Role::Follower, None, Some(N2)));
    // A recovered n1 has forgotten the commit (it has no snapshot), so it stands again: at t=66.
    c.network.schedule_crash(SimTime::at(59), N1).unwrap();
    c.network.schedule_recover(SimTime::at(60), N1).unwrap();
    c.run(67);
    assert_eq!(c.fired(ELECTION_TIMER), vec![66]);
    assert_eq!(
        c.received_of_kind(N3, "RequestVote"),
        strings(&["t=67 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"])
    );
}

#[test]
fn votes_and_acknowledgements_count_only_members() {
    // n4 is a server outside the membership: n1 asks it nothing and sends it nothing, and its vote (t=7) and
    // acknowledgement (t=10) do not count; n2's do (t=8, t=11).
    let mut c = cluster_with(
        4,
        server(prompt(), &[N1, N2, N3, N4], first_three()),
        vec![
            (N2, vec![(7, N1, vote_reply(1, true)), ack(10, 1)]),
            (N4, vec![(6, N1, vote_reply(1, true)), ack(9, 1)]),
        ],
    );
    c.run(7);
    assert_eq!(c.state().role, Role::Candidate);
    c.run(8);
    assert_eq!(c.state().role, Role::Leader);
    c.run(10);
    assert_eq!(c.commit(), 0);
    c.run(11);
    assert_eq!(c.commit(), 1);
    c.run(30);
    assert_eq!(c.received_of_kind(N4, "RequestVote"), Vec::<String>::new());
    assert_eq!(
        c.received_of_kind(N4, "AppendEntries"),
        Vec::<String>::new()
    );
    assert_eq!(
        c.received_of_kind(N3, "RequestVote"),
        strings(&["t=7 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]"])
    );
}

/// n1 leads term 1 of n1 to n3 from t=7, n2's acknowledgement commits its no-op at t=9; n4 is a spare.
fn leading(from_n2: Vec<Planned>, from_n4: Vec<Planned>) -> Cluster {
    let mut n2 = vote(vec![ack(8, 1)]);
    n2.extend(from_n2);
    cluster_with(
        4,
        server(prompt(), &[N1, N2, N3, N4], first_three()),
        vec![(N2, n2), (N4, from_n4)],
    )
}

#[test]
fn addition_catches_up_then_appends_and_commits_its_configuration() {
    // Round 1 starts at t=10 with target 1; n4 holds it at t=12, within 6 ticks, so the configuration entry is
    // appended at once (index 2). It commits with three of the four members, at t=15 and not t=14.
    let mut c = leading(vec![ack(13, 2)], vec![ack(11, 1), ack(14, 2)]);
    c.input(10, add(N4));
    c.run(14);
    assert_eq!(
        c.observed(change_started_notes),
        strings(&["t=10 MembershipChangeStarted[term=1, change=AddServer[server=n4]]"])
    );
    assert_eq!(
        c.received_of_kind(N4, "AppendEntries")[0],
        format!(
            "t=11 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[{}], leaderCommit=1]",
            noop_1()
        )
    );
    assert!(c.observed(appended_notes).contains(
        &"t=12 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3,n4]".to_string()
    ));
    assert_eq!(
        c.observed(adopted_notes),
        strings(&["t=12 MembershipAdopted[index=2, membership=n1,n2,n3,n4]"])
    );
    assert!(c.received_of_kind(N2, "AppendEntries").contains(&format!(
        "t=13 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[{}], leaderCommit=1]",
        configuration(1, all_four())
    )));
    assert_eq!(c.commit(), 1);
    c.run(40);
    assert_eq!(c.commit(), 2);
    assert_eq!(
        c.observed(change_committed_notes),
        strings(&["t=15 MembershipChangeCommitted[term=1, change=AddServer[server=n4], index=2]"])
    );
    assert_eq!(c.membership(), all_four());
    assert_eq!(c.fired(CATCHUP_TIMER), Vec::<u64>::new());
    // The next change starts at once.
    c.input(41, remove(N4));
    c.run(41);
    assert_eq!(c.observed(change_started_notes).len(), 2);
}

#[test]
fn ready_addition_waits_for_a_commit_in_its_term() {
    // n4 is caught up at t=10, but no entry of term 1 has committed until n2's acknowledgement at t=13.
    let mut c = cluster_with(
        4,
        server(prompt(), &[N1, N2, N3, N4], first_three()),
        vec![(N2, vote(vec![ack(12, 1)])), (N4, vec![ack(9, 1)])],
    );
    c.input(8, add(N4));
    c.run(12);
    assert_eq!(c.commit(), 0);
    assert_eq!(
        c.observed(appended_notes),
        strings(&["t=7 EntryAppended[index=1, term=1, command=noop]"])
    );
    c.run(30);
    assert_eq!(
        c.observed(appended_notes),
        strings(&[
            "t=7 EntryAppended[index=1, term=1, command=noop]",
            "t=13 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3,n4]"
        ])
    );
    // Ready since t=10, so its catch-up timer was cancelled then (firing on a ready change would fail).
    assert_eq!(c.fired(CATCHUP_TIMER), Vec::<u64>::new());
    assert!(c.received_of_kind(N3, "AppendEntries").contains(&format!(
        "t=14 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[{}, {}], leaderCommit=1]",
        noop_1(),
        configuration(1, all_four())
    )));
    // A command at t=10 reaches n4 while it waits; its progress at t=12 does not restart the cancelled timer.
    let mut progressing = cluster_with(
        4,
        server(prompt(), &[N1, N2, N3, N4], first_three()),
        vec![
            (N2, vote(vec![ack(12, 1)])),
            (N4, vec![ack(9, 1), ack(11, 2)]),
        ],
    );
    progressing.input(8, add(N4));
    progressing.input(10, command("a"));
    progressing.run(30);
    assert_eq!(
        progressing.observed(adopted_notes),
        strings(&["t=13 MembershipAdopted[index=3, membership=n1,n2,n3,n4]"])
    );
    assert_eq!(progressing.fired(CATCHUP_TIMER), Vec::<u64>::new());
}

#[test]
fn a_round_of_a_full_timeout_is_not_fast_enough() {
    // Commands at t=8 and t=9 make round 1's target 3. n4 progresses at t=13 and holds 3 at t=16: exactly 6
    // ticks, not within the timeout, so round 2 starts with the command of t=13 (target 4), done at t=18.
    let mut c = leading(Vec::new(), vec![ack(12, 1), ack(15, 3), ack(17, 4)]);
    for at in [8, 9, 13] {
        c.input(at, command(&format!("c{at}")));
    }
    c.input(10, add(N4));
    c.run(30);
    assert_eq!(
        c.observed(adopted_notes),
        strings(&["t=18 MembershipAdopted[index=5, membership=n1,n2,n3,n4]"])
    );
    assert_eq!(c.fired(CATCHUP_TIMER), Vec::<u64>::new());
}

#[test]
fn slow_rounds_abort_after_the_tenth() {
    // A command at every odd tick from t=9, so at an even tick t the leader's last index is (t - 6) / 2. Round
    // k starts at 10 + 8(k - 1) with that target; n4 progresses 4 ticks in and reaches the target 8 ticks in:
    // never within the timeout, but never 6 ticks without progress. The tenth round ends at t=90.
    let mut from_n4 = Vec::new();
    for round in 1..=10 {
        let start = 10 + 8 * (round - 1);
        let target = (start - 6) / 2;
        from_n4.push(ack(start + 3, target - 1));
        from_n4.push(ack(start + 7, target));
    }
    let mut c = leading(Vec::new(), from_n4);
    for at in (9..=99).step_by(2) {
        c.input(at, command(&format!("c{at}")));
    }
    c.input(10, add(N4));
    c.run(89);
    assert_eq!(c.observed(change_aborted_notes), Vec::<String>::new());
    c.run(120);
    assert_eq!(
        c.observed(change_aborted_notes),
        strings(&[
            "t=90 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"
        ])
    );
    assert_eq!(c.observed(adopted_notes), Vec::<String>::new());
    assert_eq!(c.fired(CATCHUP_TIMER), Vec::<u64>::new());
    // n4 gets nothing sent after the abort.
    assert!(*c.append_ticks(N4).last().unwrap() <= 91);
    assert_eq!(c.membership(), first_three());
}

#[test]
fn learner_without_progress_is_abandoned() {
    // A silent n4: the catch-up timer started at t=10 fires at t=16 and aborts; heartbeats then skip n4.
    let mut silent = leading(Vec::new(), Vec::new());
    silent.input(10, add(N4));
    silent.input(20, add(N4));
    silent.run(19);
    assert_eq!(
        silent.observed(change_aborted_notes),
        strings(&[
            "t=16 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"
        ])
    );
    assert_eq!(silent.append_ticks(N4), vec![11, 12, 16]);
    assert_eq!(silent.fired(CATCHUP_TIMER), vec![16]);
    // It may be asked again.
    silent.run(20);
    assert_eq!(silent.observed(change_started_notes).len(), 2);
    // Progress at t=14 restarts the timer, which then fires at t=20.
    let mut once = leading(Vec::new(), vec![ack(13, 0), ack(13, 0)]);
    once.input(9, command("a"));
    once.input(10, add(N4));
    let mut progressing = leading(Vec::new(), vec![ack(13, 1)]);
    progressing.input(9, command("a"));
    progressing.input(10, add(N4));
    once.run(30);
    progressing.run(30);
    // A reply without progress does not restart it.
    assert_eq!(once.fired(CATCHUP_TIMER), vec![16]);
    assert_eq!(progressing.fired(CATCHUP_TIMER), vec![20]);
}

#[test]
fn removal_is_ready_at_once_and_stops_heartbeats_to_the_removed() {
    // Four members: n2 and n3 elect n1 and commit its no-op. Removing n4 at t=10 appends the new configuration
    // at once; n2's acknowledgement then commits it, two of three. n4's late reply is ignored.
    let mut c = cluster_with(
        4,
        server(prompt(), &[N1, N2, N3, N4], all_four()),
        vec![
            (N2, vote(vec![ack(8, 1), ack(11, 2)])),
            (N3, vec![(6, N1, vote_reply(1, true)), ack(8, 1)]),
            (N4, vec![ack(12, 1)]),
        ],
    );
    c.input(10, remove(N4));
    c.run(40);
    assert!(c.observed(appended_notes).contains(
        &"t=10 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3]".to_string()
    ));
    assert_eq!(
        c.observed(change_committed_notes),
        strings(&[
            "t=12 MembershipChangeCommitted[term=1, change=RemoveServer[server=n4], index=2]"
        ])
    );
    assert_eq!(c.append_ticks(N4), vec![8]);
    let at_11: Vec<String> = c
        .received_of_kind(N2, "AppendEntries")
        .into_iter()
        .filter(|line| line.starts_with("t=11 "))
        .collect();
    assert_eq!(
        at_11,
        vec![format!(
            "t=11 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[{}], leaderCommit=1]",
            configuration(1, first_three())
        )]
    );
    assert_eq!(c.state().role, Role::Leader);
}

#[test]
fn leader_removing_itself_steps_down_once_its_removal_commits() {
    // n1 removes itself at t=10. It no longer counts itself: n2 alone (t=12) does not commit the new
    // configuration, n2 and n3 (t=13) do. Then n1 steps down, and never stands again.
    let mut c = cluster_with(
        3,
        server(prompt(), &[N1, N2, N3], first_three()),
        vec![
            (N2, vote(vec![ack(8, 1), ack(11, 2)])),
            (N3, vec![ack(12, 2)]),
        ],
    );
    c.input(10, remove(N1));
    c.input(11, remove(N2));
    c.run(12);
    assert_eq!(c.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(c.commit(), 1);
    assert_eq!(
        c.observed(change_rejected_notes),
        strings(&["t=11 MembershipChangeRejected[change=RemoveServer[server=n2], reason=BUSY]"])
    );
    c.run(60);
    assert_eq!(c.commit(), 2);
    assert_eq!(
        c.observed(change_committed_notes),
        strings(&[
            "t=13 MembershipChangeCommitted[term=1, change=RemoveServer[server=n1], index=2]"
        ])
    );
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), None));
    assert_eq!(c.fired(ELECTION_TIMER), vec![6]);
    assert_eq!(c.observed(change_aborted_notes), Vec::<String>::new());
    assert_eq!(c.membership(), Membership::of([N2, N3]));
}

#[test]
fn leader_removing_itself_checks_quorum_and_reads_without_itself() {
    // With CheckQuorum, n1 removes itself at t=10, and n4, a client, asks a READ_INDEX query that arrives then.
    // n2 confirms the read's round at t=12, but n1 no longer counts itself: one of two members is not a
    // majority, so the query waits. At the quorum check of t=13, n2 alone is not a majority either: n1 steps
    // down, aborting the removal and refusing the query.
    let checking = RaftConfig {
        check_quorum: true,
        ..prompt()
    }
    .checked()
    .unwrap();
    let mut c = cluster_with(
        4,
        server(checking, &[N1, N2, N3], first_three()),
        vec![
            (
                N2,
                vote(vec![
                    ack(8, 1),
                    (
                        11,
                        N1,
                        RaftBody::AppendReply {
                            term: 1,
                            success: true,
                            match_index: 2,
                            probe: 1,
                        },
                    ),
                ]),
            ),
            (N4, vec![(9, N1, query(1, ReadMode::ReadIndex))]),
        ],
    );
    c.input(10, remove(N1));
    c.run(12);
    assert_eq!(c.membership(), Membership::of([N2, N3]));
    assert_eq!(c.state().role, Role::Leader);
    c.run(14);
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), None));
    assert_eq!(
        c.observed(change_aborted_notes),
        strings(&[
            "t=13 MembershipChangeAborted[term=1, change=RemoveServer[server=n1], reason=LEADERSHIP_LOST]"
        ])
    );
    assert_eq!(
        c.received_of_kind(N4, "QueryReply"),
        strings(&[
            "t=14 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"
        ])
    );
}

#[test]
fn changes_and_transfers_are_refused_unless_a_leader_can_make_them() {
    let mut follower = cluster_with(
        4,
        server(prompt(), &[N1, N2, N3, N4], first_three()),
        Vec::new(),
    );
    follower.input(1, add(N4));
    follower.run(1);
    assert_eq!(
        follower.observed(change_rejected_notes),
        strings(&["t=1 MembershipChangeRejected[change=AddServer[server=n4], reason=NOT_LEADER]"])
    );
    // A leader refuses what changes nothing, a second change, and a change during a transfer, and the reverse.
    let mut leader = leading(Vec::new(), Vec::new());
    leader.input(10, add(N2));
    leader.input(10, remove(N4));
    leader.input(10, transfer(N4));
    leader.input(11, add(N4));
    leader.input(12, remove(N3));
    leader.input(12, transfer(N3));
    leader.run(12);
    assert_eq!(
        leader.observed(change_rejected_notes),
        strings(&[
            "t=10 MembershipChangeRejected[change=AddServer[server=n2], reason=NO_CHANGE]",
            "t=10 MembershipChangeRejected[change=RemoveServer[server=n4], reason=NO_CHANGE]",
            "t=12 MembershipChangeRejected[change=RemoveServer[server=n3], reason=BUSY]"
        ])
    );
    assert_eq!(
        leader.observed(transfer_rejected_notes),
        strings(&[
            "t=10 TransferRejected[target=n4, reason=NOT_MEMBER]",
            "t=12 TransferRejected[target=n3, reason=BUSY]"
        ])
    );
    let mut transferring = leading(Vec::new(), Vec::new());
    transferring.input(10, transfer(N3));
    transferring.input(11, add(N4));
    transferring.run(11);
    assert_eq!(
        transferring.observed(change_rejected_notes),
        strings(&["t=11 MembershipChangeRejected[change=AddServer[server=n4], reason=BUSY]"])
    );
    // The only member cannot be removed; a change for a node that is not a server is invalid input.
    let mut alone = cluster_with(
        2,
        server(prompt(), &[N1, N2], Membership::of([N1])),
        Vec::new(),
    );
    alone.input(7, remove(N1));
    alone.run(7);
    assert_eq!(alone.state().role, Role::Leader);
    assert_eq!(
        alone.observed(change_rejected_notes),
        strings(&[
            "t=7 MembershipChangeRejected[change=RemoveServer[server=n1], reason=LAST_MEMBER]"
        ])
    );
    // One of two can be: the leader alone is then a majority, so the removal commits as it is appended.
    let mut pair = cluster_with(
        2,
        server(prompt(), &[N1, N2], Membership::of([N1, N2])),
        vec![(N2, vote(vec![ack(8, 1)]))],
    );
    pair.input(10, remove(N2));
    pair.run(10);
    assert_eq!(
        pair.observed(change_committed_notes),
        strings(&[
            "t=10 MembershipChangeCommitted[term=1, change=RemoveServer[server=n2], index=2]"
        ])
    );
    let mut outsider = cluster_with(
        4,
        server(prompt(), &[N1, N2, N3], first_three()),
        Vec::new(),
    );
    outsider.input(1, add(N4));
    let refused = outsider
        .network
        .run_until(SimTime::at(1), 10_000)
        .unwrap_err();
    assert!(matches!(refused, Error::Argument(_)), "{refused}");
    assert!(
        refused.to_string().contains("which is not a server"),
        "{refused}"
    );
    // A bootstrap member must be a server.
    assert!(matches!(
        RaftNode::new(prompt(), &servers(&[N1, N2, N3]), all_four(), Vec::new()),
        Err(Error::Argument(_))
    ));
}

#[test]
fn leadership_loss_aborts_the_change_in_its_own_term() {
    // n3's vote request of term 5 reaches the leader at t=13, while n4 is still being caught up.
    let mut n3 = cluster_with(
        4,
        server(prompt(), &[N1, N2, N3, N4], first_three()),
        vec![
            (N2, vote(vec![ack(8, 1)])),
            (N3, vec![(12, N1, request_vote(5, 0, 0))]),
        ],
    );
    n3.input(10, add(N4));
    n3.run(13);
    assert_eq!(
        n3.observed(change_aborted_notes),
        strings(&[
            "t=13 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=LEADERSHIP_LOST]"
        ])
    );
    assert_eq!(n3.state(), state(5, Role::Follower, None, None));
    // Its catch-up timer was cancelled (firing on a follower would fail), though n1 keeps standing.
    n3.run(40);
    assert_eq!(n3.fired(CATCHUP_TIMER), Vec::<u64>::new());
    assert_eq!(n3.observed(change_aborted_notes).len(), 1);
    // A crash forgets the change without an observation: the only member, leading again from t=15 after its
    // recovery, may start another at t=16.
    let mut crashed = cluster_with(
        2,
        server(prompt(), &[N1, N2], Membership::of([N1])),
        Vec::new(),
    );
    crashed.input(7, add(N2));
    crashed.network.schedule_crash(SimTime::at(8), N1).unwrap();
    crashed
        .network
        .schedule_recover(SimTime::at(9), N1)
        .unwrap();
    crashed.input(16, add(N2));
    crashed.run(16);
    assert_eq!(
        crashed.observed(change_started_notes),
        strings(&[
            "t=7 MembershipChangeStarted[term=1, change=AddServer[server=n2]]",
            "t=16 MembershipChangeStarted[term=2, change=AddServer[server=n2]]"
        ])
    );
    assert_eq!(
        crashed.observed(change_rejected_notes),
        Vec::<String>::new()
    );
}

#[test]
fn truncated_configuration_falls_back() {
    // n2 (term 1) adds n4 in n1's log at t=2; n3, leader of term 2, replaces that entry at t=4.
    let mut c = cluster_with(
        4,
        server(patient(), &[N1, N2, N3, N4], first_three()),
        vec![
            (
                N2,
                vec![(
                    1,
                    N1,
                    append(1, 0, 0, vec![noop_1(), configuration(1, all_four())], 0),
                )],
            ),
            (
                N3,
                vec![
                    (3, N1, append(2, 1, 1, vec![e(2, NOOP)], 0)),
                    // A later conflict after the configuration changes nothing about it.
                    (5, N1, append(2, 2, 2, vec![e(2, "a")], 0)),
                ],
            ),
        ],
    );
    c.run(30);
    assert_eq!(
        c.observed(adopted_notes),
        strings(&[
            "t=2 MembershipAdopted[index=2, membership=n1,n2,n3,n4]",
            "t=4 MembershipAdopted[index=0, membership=n1,n2,n3]"
        ])
    );
    assert_eq!(c.membership(), first_three());
    assert_eq!(c.log(), vec![noop_1(), e(2, NOOP), e(2, "a")]);
}

#[test]
fn vote_lease_refuses_unless_a_transfer_started_the_election() {
    // n1 hears n2 lead at t=2. n3's request of term 5 arrives at t=7, within 6 ticks: refused in term 1. n1's
    // timer fires at t=8 (a pre-vote, which keeps its term); term 6 then arrives at t=8, when the lease has run
    // out: adopted and granted.
    let leased = RaftConfig {
        pre_vote: true,
        vote_lease: true,
        ..prompt()
    }
    .checked()
    .unwrap();
    let mut follower = cluster_with(
        3,
        server(leased, &[N1, N2, N3], first_three()),
        vec![
            (N2, vec![(1, N1, append(1, 0, 0, Vec::new(), 0))]),
            (
                N3,
                vec![
                    (6, N1, request_vote(5, 0, 0)),
                    (7, N1, request_vote(6, 0, 0)),
                ],
            ),
        ],
    );
    follower.run(9);
    assert_eq!(
        follower.received_of_kind(N3, "VoteReply"),
        strings(&[
            "t=8 VoteReply[term=1, granted=false]",
            "t=9 VoteReply[term=6, granted=true]"
        ])
    );
    assert_eq!(follower.state(), state(6, Role::Follower, Some(N3), None));
    // A leader with the lease keeps leading through a higher term, unless a transfer started the election.
    let lease_only = RaftConfig {
        vote_lease: true,
        ..prompt()
    }
    .checked()
    .unwrap();
    let mut leader = cluster_with(
        3,
        server(lease_only, &[N1, N2, N3], first_three()),
        vec![
            (N2, vote(Vec::new())),
            (
                N3,
                vec![
                    (9, N1, request_vote(9, 0, 0)),
                    (
                        11,
                        N1,
                        RaftBody::RequestVote {
                            term: 9,
                            last_log_index: 0,
                            last_log_term: 0,
                            transfer: true,
                        },
                    ),
                ],
            ),
        ],
    );
    leader.run(11);
    assert_eq!(
        leader.received_of_kind(N3, "VoteReply"),
        strings(&["t=11 VoteReply[term=1, granted=false]"])
    );
    assert_eq!(leader.state(), state(1, Role::Leader, Some(N1), Some(N1)));
    leader.run(13);
    assert_eq!(leader.state(), state(9, Role::Follower, None, None));
    // Without the lease the first request already deposes it.
    let mut plain = cluster_with(
        3,
        server(prompt(), &[N1, N2, N3], first_three()),
        vec![
            (N2, vote(Vec::new())),
            (N3, vec![(9, N1, request_vote(9, 0, 0))]),
        ],
    );
    plain.run(10);
    assert_eq!(plain.state(), state(9, Role::Follower, None, None));
}

#[test]
fn snapshots_carry_the_latest_compacted_membership() {
    // n1 applies the no-op, n4's addition, and "a" at t=2 and compacts them at threshold 2; then "b" and "c" at
    // t=4, compacting again: both snapshots keep the membership of the entry at index 2.
    let compacting = RaftConfig {
        snapshot_threshold: 2,
        ..patient()
    }
    .checked()
    .unwrap();
    let mut c = cluster_with(
        4,
        server(compacting, &[N1, N2, N3, N4], first_three()),
        vec![(
            N2,
            vec![
                (
                    1,
                    N1,
                    append(
                        1,
                        0,
                        0,
                        vec![noop_1(), configuration(1, all_four()), e(1, "a")],
                        3,
                    ),
                ),
                (3, N1, append(1, 3, 1, vec![e(1, "b"), e(1, "c")], 5)),
            ],
        )],
    );
    c.run(2);
    assert_eq!(c.subject.borrow().snapshot_index(), 3);
    assert_eq!(
        c.subject.borrow().snapshot().unwrap().membership(),
        Some(&all_four())
    );
    c.run(4);
    assert_eq!(c.subject.borrow().snapshot_index(), 5);
    assert_eq!(
        c.subject.borrow().snapshot().unwrap().membership(),
        Some(&all_four())
    );
    assert_eq!(c.membership(), all_four());
    // A spare installing a snapshot with a membership that includes it adopts it and stands; one without a
    // membership leaves it without one.
    let empty = |index: i64, membership: Option<Membership>| {
        Snapshot::new(
            index,
            1,
            BTreeMap::new(),
            BTreeMap::new(),
            index,
            membership,
            0,
        )
        .unwrap()
    };
    let mut spare = cluster_with(
        3,
        server(prompt(), &[N1, N2, N3], Membership::EMPTY),
        vec![(
            N2,
            vec![
                (1, N1, install(1, empty(2, None))),
                (3, N1, install(1, empty(4, Some(first_three())))),
                // As leader of term 2, n2 sends one further on with the same membership.
                (12, N1, install(2, empty(6, Some(first_three())))),
            ],
        )],
    );
    spare.run(3);
    assert_eq!(spare.membership(), Membership::EMPTY);
    assert_eq!(spare.observed(adopted_notes), Vec::<String>::new());
    spare.run(11);
    assert_eq!(
        spare.observed(adopted_notes),
        strings(&["t=4 MembershipAdopted[index=4, membership=n1,n2,n3]"])
    );
    assert_eq!(spare.fired(ELECTION_TIMER), vec![10]);
    // The same membership, now from index 6, is observed again: the monitor checks a configuration entry against
    // where its node's membership comes from.
    spare.run(13);
    assert_eq!(
        spare.observed(adopted_notes),
        strings(&[
            "t=4 MembershipAdopted[index=4, membership=n1,n2,n3]",
            "t=13 MembershipAdopted[index=6, membership=n1,n2,n3]"
        ])
    );
}

// Membership values and the monitor's membership checks (ADR-0021), from Java's RaftValuesTest. Java's checks of
// null fields and of observations' fields have no Rust form: the notes are plain enum variants. Joint
// configurations come with v1.21.

#[test]
fn memberships_count_only_members_and_change_by_one_server() {
    let three = Membership::of([N3, N1, N2]);
    assert_eq!(three.to_string(), "n1,n2,n3");
    assert_eq!(three.size(), 3);
    assert!(three.contains(N2));
    assert!(!three.contains(N4));
    assert!(!three.is_empty());
    let n5 = NodeId::of(5);
    // A majority counts members only: other servers never help, and half of an even membership is a tie.
    assert!(three.is_majority(&[N1, N2]));
    assert!(!three.is_majority(&[N1]));
    assert!(!three.is_majority(&[N1, N4, n5]));
    assert!(three.is_majority(&[N1, N2, N4, n5]));
    let four = three.with(N4).unwrap();
    assert_eq!(four.to_string(), "n1,n2,n3,n4");
    assert!(!four.is_majority(&[N1, N2]));
    assert!(four.is_majority(&[N1, N2, N3]));
    assert!(!Membership::EMPTY.is_majority(&[N1]));
    assert!(Membership::of([N1]).is_majority(&[N1]));
    // Changes: one server, which must change the membership.
    assert_eq!(three.without(N2).unwrap(), Membership::of([N1, N3]));
    assert!(matches!(three.with(N1), Err(Error::Argument(_))));
    assert!(matches!(three.without(N4), Err(Error::Argument(_))));
    assert!(three.differs_by_one(&four));
    assert!(four.differs_by_one(&three));
    assert!(three.differs_by_one(&Membership::of([N1, N2])));
    assert!(!three.differs_by_one(&three));
    assert!(!three.differs_by_one(&Membership::of([N1, N2, N4])));
    assert!(!three.differs_by_one(&four.with(n5).unwrap()));
    assert!(!three.differs_by_one(&Membership::of([N1])));
    // A copy of the given servers.
    let mut source = BTreeSet::from([N1, N2]);
    let copied = Membership::of(source.iter().copied());
    source.insert(N3);
    assert_eq!(copied.to_string(), "n1,n2");
    // The two changes.
    let add = MembershipChange::AddServer(N4);
    assert!(add.changes(&three));
    assert!(!add.changes(&four));
    assert_eq!(add.apply_to(&three).unwrap(), four);
    assert_eq!(add.named(), vec![N4]);
    assert_eq!(add.to_string(), "AddServer[server=n4]");
    let remove = MembershipChange::RemoveServer(N3);
    assert!(remove.changes(&three));
    assert!(!remove.changes(&Membership::of([N1, N2])));
    assert_eq!(remove.apply_to(&three).unwrap(), Membership::of([N1, N2]));
    assert_eq!(remove.to_string(), "RemoveServer[server=n3]");
}

#[test]
fn membership_values_validate_and_print_only_when_set() {
    let two = Membership::of([N1, N2]);
    // Configuration entries carry a membership, and only they print one.
    let config = configuration(2, two.clone());
    assert_eq!(
        config.to_string(),
        "LogEntry[term=2, command=config, membership=n1,n2]"
    );
    assert_eq!(
        LogEntry::of(2, CONFIG, None, Some(two.clone())).unwrap(),
        config
    );
    assert_eq!(e(1, "a").to_string(), "LogEntry[term=1, command=a]");
    assert_eq!(e(1, "a").membership(), None);
    assert!(matches!(
        LogEntry::of(1, "a", None, Some(two.clone())),
        Err(Error::Argument(_))
    ));
    assert!(matches!(
        LogEntry::of(
            1,
            CONFIG,
            Some(RequestId::new(NodeId::of(9), 1).unwrap()),
            Some(two.clone())
        ),
        Err(Error::Argument(_))
    ));
    let appended = |command: &str, membership: Option<Membership>| RaftNote::Appended {
        index: 3,
        term: 2,
        command: command.to_string(),
        membership,
    };
    assert_eq!(
        appended(CONFIG, Some(two.clone())).to_string(),
        "EntryAppended[index=3, term=2, command=config, membership=n1,n2]"
    );
    assert_eq!(
        appended("a", None).to_string(),
        "EntryAppended[index=3, term=2, command=a]"
    );
    let applied = RaftNote::Applied {
        expired: false,
        time: 0,
        index: 3,
        term: 2,
        command: CONFIG.to_string(),
        request: None,
        duplicate: false,
        membership: Some(two.clone()),
    };
    assert_eq!(
        applied.to_string(),
        "EntryApplied[index=3, term=2, command=config, membership=n1,n2]"
    );
    // The transfer flag prints only when set.
    assert_eq!(
        request_vote(2, 1, 1).to_string(),
        "RequestVote[term=2, lastLogIndex=1, lastLogTerm=1]"
    );
    assert_eq!(
        RaftBody::RequestVote {
            term: 2,
            last_log_index: 1,
            last_log_term: 1,
            transfer: true
        }
        .to_string(),
        "RequestVote[term=2, lastLogIndex=1, lastLogTerm=1, transfer=true]"
    );
    // A snapshot keeps the membership of a compacted configuration entry, and prints it only then.
    let values: BTreeMap<String, String> = BTreeMap::from([("x".to_string(), "1".to_string())]);
    let plain = Snapshot::new(2, 1, values.clone(), BTreeMap::new(), 2, None, 0).unwrap();
    assert_eq!(
        plain.to_string(),
        "Snapshot[index=2, term=1, values={x=1}, sessions={}, executed=2]"
    );
    assert_eq!(plain.membership(), None);
    let with_members =
        Snapshot::new(2, 1, values, BTreeMap::new(), 2, Some(two.clone()), 0).unwrap();
    assert_eq!(
        with_members.to_string(),
        "Snapshot[index=2, term=1, values={x=1}, sessions={}, executed=2, membership=n1,n2]"
    );
    assert_eq!(with_members.membership(), Some(&two));
    // The vote lease is off by default.
    assert!(!config_of_defaults().vote_lease);
    // The notes print as Java's records do.
    let change = MembershipChange::AddServer(N3);
    assert_eq!(
        RaftNote::MembershipAdopted {
            index: 0,
            membership: Membership::EMPTY
        }
        .to_string(),
        "MembershipAdopted[index=0, membership=-]"
    );
    assert_eq!(
        RaftNote::MembershipChangeAborted {
            term: 1,
            change: change.clone(),
            reason: AbortReason::Timeout
        }
        .to_string(),
        "MembershipChangeAborted[term=1, change=AddServer[server=n3], reason=TIMEOUT]"
    );
    assert_eq!(
        RaftNote::MembershipChangeRejected {
            change,
            reason: ChangeRefusal::LastMember
        }
        .to_string(),
        "MembershipChangeRejected[change=AddServer[server=n3], reason=LAST_MEMBER]"
    );
}

fn config_of_defaults() -> RaftConfig {
    config(20, 40, 8)
}

/// Bootstrap memberships: n1 to n3 are members, n4 and n5 spares.
fn membership_violations(trace: &[TraceEvent<Raft>]) -> Vec<String> {
    let three = first_three();
    let bootstraps = BTreeMap::from([
        (N1, three.clone()),
        (N2, three.clone()),
        (N3, three),
        (N4, Membership::EMPTY),
        (NodeId::of(5), Membership::EMPTY),
    ]);
    invariants::violations(trace, &bootstraps).unwrap()
}

fn adopted(tick: u64, node: u32, index: i64, membership: Membership) -> TraceEvent<Raft> {
    observed(
        tick,
        node,
        RaftNote::MembershipAdopted { index, membership },
    )
}

#[test]
fn monitor_counts_votes_over_the_leaders_own_membership() {
    // n1 leads with its own vote and n2's: two of its three members.
    let elected = vec![
        noted(1, 1, 1, Role::Candidate, 1, 0),
        noted(2, 2, 1, Role::Follower, 1, 0),
        noted(3, 1, 1, Role::Leader, 1, 1),
    ];
    assert_eq!(membership_violations(&elected), Vec::<String>::new());
    // A spare's vote does not count.
    let spare_vote = vec![
        noted(1, 1, 1, Role::Candidate, 1, 0),
        noted(2, 4, 1, Role::Follower, 1, 0),
        noted(3, 1, 1, Role::Leader, 1, 1),
    ];
    assert_eq!(
        membership_violations(&spare_vote),
        strings(&["t=3 n1: leader in term 1 with only 1 observed votes of 3"])
    );
    // Once n4's membership has four members, n4 needs three of their votes; its own counts.
    let two_of_four = vec![
        adopted(1, 4, 2, all_four()),
        noted(2, 4, 2, Role::Candidate, 4, 0),
        noted(3, 1, 2, Role::Follower, 4, 0),
        noted(4, 4, 2, Role::Leader, 4, 4),
    ];
    assert_eq!(
        membership_violations(&two_of_four),
        strings(&["t=4 n4: leader in term 2 with only 2 observed votes of 4"])
    );
    let three_of_four = vec![
        adopted(1, 4, 2, all_four()),
        noted(2, 4, 2, Role::Candidate, 4, 0),
        noted(3, 1, 2, Role::Follower, 4, 0),
        noted(3, 2, 2, Role::Follower, 4, 0),
        noted(4, 4, 2, Role::Leader, 4, 4),
    ];
    assert_eq!(membership_violations(&three_of_four), Vec::<String>::new());
    // A leader outside its own membership: its own vote does not count.
    let outside = vec![
        adopted(1, 1, 2, Membership::of([N2, N3])),
        noted(2, 1, 2, Role::Candidate, 1, 0),
        noted(3, 2, 2, Role::Follower, 1, 0),
        noted(4, 1, 2, Role::Leader, 1, 1),
    ];
    assert_eq!(
        membership_violations(&outside),
        strings(&["t=4 n1: leader in term 2 with only 1 observed votes of 2"])
    );
    // Without a bootstrap for a server, or without any, the monitor refuses to guess.
    assert!(matches!(
        invariants::violations(
            &[noted(1, 6, 1, Role::Leader, 6, 6)],
            &BTreeMap::from([(N1, first_three())])
        ),
        Err(Error::Argument(_))
    ));
    assert!(matches!(
        invariants::violations(&elected, &BTreeMap::new()),
        Err(Error::Argument(_))
    ));
}

/// n1 leads term 1 of n1 to n3 and has applied its no-op at index 1.
fn leading_and_applied() -> Vec<TraceEvent<Raft>> {
    vec![
        noted(1, 1, 1, Role::Candidate, 1, 0),
        noted(2, 2, 1, Role::Follower, 1, 0),
        noted(3, 1, 1, Role::Leader, 1, 1),
        observed(
            3,
            1,
            RaftNote::Appended {
                index: 1,
                term: 1,
                command: NOOP.to_string(),
                membership: None,
            },
        ),
        applied(4, 1, 1, 1, NOOP),
    ]
}

fn config_appended(
    tick: u64,
    node: u32,
    index: i64,
    term: i64,
    membership: Membership,
) -> TraceEvent<Raft> {
    observed(
        tick,
        node,
        RaftNote::Appended {
            index,
            term,
            command: CONFIG.to_string(),
            membership: Some(membership),
        },
    )
}

fn config_applied(tick: u64, node: u32, index: i64, membership: Membership) -> TraceEvent<Raft> {
    observed(
        tick,
        node,
        RaftNote::Applied {
            expired: false,
            time: 0,
            index,
            term: 1,
            command: CONFIG.to_string(),
            request: None,
            duplicate: false,
            membership: Some(membership),
        },
    )
}

#[test]
fn monitor_checks_configuration_discipline() {
    let four = all_four();
    let five = four.with(NodeId::of(5)).unwrap();
    let adding = || {
        with(
            with(
                leading_and_applied(),
                config_appended(5, 1, 2, 1, all_four()),
            ),
            adopted(5, 1, 2, all_four()),
        )
    };
    assert_eq!(membership_violations(&adding()), Vec::<String>::new());
    // Two servers at once.
    assert_eq!(
        membership_violations(&with(leading_and_applied(), config_appended(5, 1, 2, 1, five.clone()))),
        strings(&["t=5 n1: appended configuration n1,n2,n3,n4,n5 at index 2, which may not follow n1,n2,n3"])
    );
    // Before an entry of its term was applied (the 2015 fix): here nothing was applied yet.
    let mut not_applied = leading_and_applied();
    not_applied.truncate(4);
    assert_eq!(
        membership_violations(&with(not_applied, config_appended(5, 1, 2, 1, four.clone()))),
        strings(&["t=5 n1: appended configuration entry 2 in term 1 before applying an entry of that term"])
    );
    // An entry of an earlier term does not count.
    let earlier = vec![
        applied(1, 1, 1, 1, "a"),
        noted(2, 1, 2, Role::Candidate, 1, 0),
        noted(3, 2, 2, Role::Follower, 1, 0),
        noted(4, 1, 2, Role::Leader, 1, 1),
    ];
    assert_eq!(
        membership_violations(&with(earlier, config_appended(5, 1, 2, 2, four.clone()))),
        strings(&["t=5 n1: appended configuration entry 2 in term 2 before applying an entry of that term"])
    );
    // Before applying the entry its membership comes from: a second change while the first is uncommitted.
    assert_eq!(
        membership_violations(&with(adding(), config_appended(6, 1, 3, 1, five.clone()))),
        strings(&[
            "t=6 n1: appended configuration entry 3 having applied through 1, before its configuration entry 2"
        ])
    );
    assert_eq!(
        membership_violations(&with(
            with(adding(), config_applied(6, 1, 2, all_four())),
            config_appended(7, 1, 3, 1, five.clone())
        )),
        Vec::<String>::new()
    );
    // A recovery forgets what the incarnation applied; a snapshot counts as applied, with its term.
    let after_recovery = || with(leading_and_applied(), recovered(5, 1));
    assert_eq!(
        membership_violations(&with(after_recovery(), config_appended(6, 1, 2, 1, four.clone()))),
        strings(&["t=6 n1: appended configuration entry 2 in term 1 before applying an entry of that term"])
    );
    let restored = with(
        after_recovery(),
        observed(5, 1, RaftNote::SnapshotRestored { index: 1, term: 1 }),
    );
    assert_eq!(
        membership_violations(&with(restored, config_appended(6, 1, 2, 1, four.clone()))),
        Vec::<String>::new()
    );
    // Memberships are durable: after a crash n1's is still n1 to n4, so adding n5 is one server apart.
    let adopted_then_crashed = with(
        with(adding(), config_applied(6, 1, 2, all_four())),
        recovered(8, 1),
    );
    let reapplied = with(
        with(adopted_then_crashed, applied(9, 1, 1, 1, NOOP)),
        config_applied(9, 1, 2, four),
    );
    assert_eq!(
        membership_violations(&with(reapplied, config_appended(10, 1, 3, 1, five))),
        Vec::<String>::new()
    );
}

#[test]
fn log_monitor_counts_the_latest_committed_membership() {
    let three = first_three();
    let four = all_four();
    let leader = || noted(1, 1, 1, Role::Leader, 1, 1);
    let traced = || {
        vec![
            leader(),
            applied(2, 1, 1, 1, "a"),
            config_applied(3, 1, 2, all_four()),
            applied(4, 1, 3, 1, "b"),
        ]
    };
    let trace = traced();
    assert_eq!(
        invariants::committed_membership(&[leader(), applied(2, 1, 1, 1, "a")], &three),
        three
    );
    assert_eq!(invariants::committed_membership(&trace, &three), four);
    // A later configuration at a lower index does not replace the highest one.
    let lower = config_applied(5, 2, 1, three.clone());
    assert_eq!(
        invariants::committed_membership(&with(traced(), lower), &Membership::EMPTY),
        four
    );
    let full = vec![e(1, "a"), configuration(1, four), e(1, "b")];
    let stale = vec![e(1, "a")];
    let five_logs = |logs: [&Vec<LogEntry>; 5]| -> BTreeMap<NodeId, Vec<LogEntry>> {
        logs.iter()
            .enumerate()
            .map(|(i, log)| (NodeId::of(i as u32 + 1), (*log).clone()))
            .collect()
    };
    let offsets: BTreeMap<NodeId, i64> = (1..=5).map(|n| (NodeId::of(n), 0)).collect();
    // Three of the four members store entry 3: a majority of the committed membership.
    assert_eq!(
        invariants::log_violations(
            &five_logs([&full, &full, &stale, &full, &stale]),
            &offsets,
            &three,
            &trace
        )
        .unwrap(),
        Vec::<String>::new()
    );
    // Two of four is not, and a spare's log (n5) does not count however complete.
    assert_eq!(
        invariants::log_violations(
            &five_logs([&full, &stale, &stale, &full, &full]),
            &offsets,
            &three,
            &trace
        )
        .unwrap(),
        strings(&[
            "applied entry 2 LogEntry[term=1, command=config, membership=n1,n2,n3,n4] is stored on only 2 of 4 logs",
            "applied entry 3 LogEntry[term=1, command=b] is stored on only 2 of 4 logs"
        ])
    );
    // Every member of the committed membership needs a final log.
    let missing: BTreeMap<NodeId, Vec<LogEntry>> = [N1, N2, N3]
        .into_iter()
        .map(|n| (n, full.clone()))
        .collect();
    let three_offsets: BTreeMap<NodeId, i64> = [N1, N2, N3].into_iter().map(|n| (n, 0)).collect();
    assert!(matches!(
        invariants::log_violations(&missing, &three_offsets, &three, &trace),
        Err(Error::Argument(_))
    ));
}

// ADR-0022 (R11): one real RaftNode (n1) serving follower reads, as a follower or as the leader, against scripted
// peers. Ported from ClientFeaturesTest.

const N5: NodeId = NodeId::of(5);

/// n1 times out after 20 to 40 ticks; a follower's read-index request waits 20.
fn following() -> RaftConfig {
    config(20, 40, 10)
}

fn follower_query(at: i64, sequence: i64) -> Planned {
    (at, N1, query(sequence, ReadMode::Follower))
}

fn read_index_reply(read: RequestId, granted: bool, read_index: i64, term: i64) -> RaftBody {
    RaftBody::ReadIndexReply {
        term,
        read,
        granted,
        read_index,
    }
}

fn grant(at: i64, client: NodeId, sequence: i64, read_index: i64) -> Planned {
    (
        at,
        N1,
        read_index_reply(
            RequestId::new(client, sequence).unwrap(),
            true,
            read_index,
            1,
        ),
    )
}

fn read_index(term: i64, client: NodeId, sequence: i64) -> RaftBody {
    RaftBody::ReadIndex {
        term,
        read: RequestId::new(client, sequence).unwrap(),
    }
}

/// n2 leads term 1 from t=2: its no-op at index 1, uncommitted, then heartbeats at t=11, 21, and 31.
fn leading_n2(then: Vec<Planned>) -> Vec<Planned> {
    let mut plan = vec![(1, N1, append(1, 0, 0, vec![noop_1()], 0))];
    for at in [11, 21, 31] {
        plan.push((at, N1, append(1, 1, 1, vec![], 0)));
    }
    plan.extend(then);
    plan
}

fn reader(config: RaftConfig, plans: Vec<(NodeId, Vec<Planned>)>) -> Cluster {
    cluster_of(5, &SERVERS, config, vec![], plans)
}

#[test]
fn follower_asks_for_a_read_index_and_answers_once_it_has_applied() {
    // n4's query reaches n1 at t=4, so n1 asks its leader n2 for a read index. n5's two queries arrive while that
    // request is out (t=5, t=6): they wait, and go out together, named after the first, once n2 grants the first at
    // t=7. That grant (index 2) is ahead of n1, which answers n4 only after applying index 2 at t=9 (step 4). The
    // second grant arrives at t=10, already applied: both of n5's queries are answered.
    let mut c = reader(
        following(),
        vec![
            (
                N2,
                vec![
                    (1, N1, append(1, 0, 0, vec![noop_1()], 0)),
                    grant(6, N4, 1, 2),
                    (8, N1, append(1, 1, 1, vec![e(1, "x=1")], 2)),
                    grant(9, N5, 1, 2),
                ],
            ),
            (N4, vec![follower_query(3, 1)]),
            (N5, vec![follower_query(4, 1), follower_query(5, 2)]),
        ],
    );
    c.run(9);
    assert_eq!(
        strings(&[
            "t=5 ReadIndex[term=1, read=n4#1]",
            "t=8 ReadIndex[term=1, read=n5#1]"
        ]),
        c.received_of_kind(N2, "ReadIndex")
    );
    assert!(c.received_of_kind(N4, "QueryReply").is_empty());
    c.run(12);
    assert_eq!(
        strings(&["t=10 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n2]"]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(
        strings(&[
            "t=11 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n2]",
            "t=11 QueryReply[sequence=2, answered=true, value=1, index=2, leaderHint=n2]"
        ]),
        c.received_of_kind(N5, "QueryReply")
    );
    assert!(c.fired(READ_INDEX_TIMER).is_empty());
    // A snapshot can reach the read index too: granted index 3 at t=7, installed at t=9, answered then.
    let snapshot = Snapshot::new(
        3,
        1,
        BTreeMap::from([("x".to_string(), "5".to_string())]),
        BTreeMap::new(),
        2,
        None,
        0,
    )
    .unwrap();
    let mut installed = reader(
        following(),
        vec![
            (
                N2,
                vec![
                    (1, N1, append(1, 0, 0, vec![noop_1()], 0)),
                    grant(6, N4, 1, 3),
                    (8, N1, install(1, snapshot)),
                ],
            ),
            (N4, vec![follower_query(3, 1)]),
        ],
    );
    installed.run(12);
    assert_eq!(
        strings(&["t=10 QueryReply[sequence=1, answered=true, value=5, index=3, leaderHint=n2]"]),
        installed.received_of_kind(N4, "QueryReply")
    );
    // A grant stays valid after a new leader: n3 leads term 2 from t=6, and n2's grant of term 1 arrives at t=8.
    let mut moved = reader(
        following(),
        vec![
            (
                N2,
                vec![
                    (1, N1, append(1, 0, 0, vec![noop_1()], 0)),
                    grant(7, N4, 1, 1),
                ],
            ),
            (N3, vec![(5, N1, append(2, 1, 1, vec![e(2, NOOP)], 2))]),
            (N4, vec![follower_query(3, 1), follower_query(12, 2)]),
        ],
    );
    moved.run(10);
    assert_eq!(
        strings(&["t=9 QueryReply[sequence=1, answered=true, value=null, index=2, leaderHint=n3]"]),
        moved.received_of_kind(N4, "QueryReply")
    );
    // The next query goes to the new leader, in the new term.
    moved.run(15);
    assert_eq!(
        strings(&["t=14 ReadIndex[term=2, read=n4#2]"]),
        moved.received_of_kind(N3, "ReadIndex")
    );
}

#[test]
fn follower_refuses_without_a_leader_a_grant_or_an_answer() {
    // Without a leader, at once, and with no hint.
    let mut alone = reader(following(), vec![(N4, vec![follower_query(1, 1)])]);
    alone.run(4);
    assert_eq!(
        strings(&[
            "t=3 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"
        ]),
        alone.received_of_kind(N4, "QueryReply")
    );
    assert!(alone.received_of_kind(N2, "ReadIndex").is_empty());
    // When the leader refuses the read index, with the leader as hint.
    let refusal = read_index_reply(RequestId::new(N4, 1).unwrap(), false, 0, 1);
    let mut refused = reader(
        following(),
        vec![
            (N2, leading_n2(vec![(6, N1, refusal)])),
            (N4, vec![follower_query(3, 1)]),
        ],
    );
    refused.run(9);
    assert_eq!(
        strings(&[
            "t=8 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n2]"
        ]),
        refused.received_of_kind(N4, "QueryReply")
    );
    // Unanswered for 20 ticks (t=4 to t=24): refused, and the query that waited goes out in a new request. The late
    // grant of the first request (t=27) changes nothing.
    let mut silent = reader(
        following(),
        vec![
            (N2, leading_n2(vec![grant(26, N4, 1, 0)])),
            (N4, vec![follower_query(3, 1)]),
            (N5, vec![follower_query(5, 1)]),
        ],
    );
    silent.run(30);
    assert_eq!(vec![24], silent.fired(READ_INDEX_TIMER));
    assert_eq!(
        strings(&[
            "t=25 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n2]"
        ]),
        silent.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(
        strings(&[
            "t=5 ReadIndex[term=1, read=n4#1]",
            "t=25 ReadIndex[term=1, read=n5#1]"
        ]),
        silent.received_of_kind(N2, "ReadIndex")
    );
    assert!(silent.received_of_kind(N5, "QueryReply").is_empty());
    // A crash loses the request out and the reads waiting (t=6); after the recovery (t=7) and n2's next heartbeat
    // (t=12), a new query gets a request of its own.
    let mut crashed = reader(
        following(),
        vec![
            (N2, leading_n2(vec![])),
            (N4, vec![follower_query(3, 1), follower_query(14, 2)]),
            (N5, vec![follower_query(5, 1)]),
        ],
    );
    crashed.network.schedule_crash(SimTime::at(6), N1).unwrap();
    crashed
        .network
        .schedule_recover(SimTime::at(7), N1)
        .unwrap();
    crashed.run(17);
    assert_eq!(
        strings(&[
            "t=5 ReadIndex[term=1, read=n4#1]",
            "t=16 ReadIndex[term=1, read=n4#2]"
        ]),
        crashed.received_of_kind(N2, "ReadIndex")
    );
    assert!(crashed.received_of_kind(N5, "QueryReply").is_empty());
    // n3's vote request of term 2 (t=7) leaves n1 without a leader while its request is still out: a query arriving
    // then (t=9) is refused at once, not queued behind that request.
    let mut leaderless = reader(
        following(),
        vec![
            (N2, leading_n2(vec![])),
            (N3, vec![(6, N1, request_vote(2, 1, 1))]),
            (N4, vec![follower_query(3, 1)]),
            (N5, vec![follower_query(8, 1)]),
        ],
    );
    leaderless.run(12);
    assert_eq!(
        strings(&[
            "t=10 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"
        ]),
        leaderless.received_of_kind(N5, "QueryReply")
    );
    // n1 asks n2 for n4's read at t=3, and n5's query waits (t=5). n1 times out at t=8 and n2's vote makes it leader
    // at once. When its read-index timer gives the request up (t=9), the leader refuses both reads, with itself as
    // the hint, instead of asking itself.
    let mut elected = reader(
        prompt(),
        vec![
            (
                N2,
                vec![
                    (1, N1, append(1, 0, 0, vec![noop_1()], 0)),
                    (7, N1, vote_reply(2, true)),
                ],
            ),
            (N4, vec![follower_query(2, 1)]),
            (N5, vec![follower_query(4, 1)]),
        ],
    );
    elected.run(11);
    assert_eq!(Role::Leader, elected.state().role);
    assert_eq!(vec![9], elected.fired(READ_INDEX_TIMER));
    for client in [N4, N5] {
        assert_eq!(
            strings(&[
                "t=10 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n1]"
            ]),
            elected.received_of_kind(client, "QueryReply")
        );
    }
}

#[test]
fn leader_holds_a_read_index_request_like_its_own_query() {
    // n1 leads term 1 from t=7. n3's read-index request and n4's follower-mode query reach it at t=9, before anything
    // of its term has committed. n2's acknowledgement at t=10 commits the no-op and starts one probe round for both;
    // n2's echo at t=12 makes a majority, so n3 gets the read index 1 and n4 its answer.
    let mut c = reader(
        prompt(),
        vec![
            (
                N2,
                vec![
                    (6, N1, vote_reply(1, true)),
                    (9, N1, append_reply(1, true, 1)),
                    (11, N1, echo(1, true, 1, 1)),
                ],
            ),
            (N3, vec![(8, N1, read_index(1, N5, 4))]),
            (N4, vec![follower_query(8, 1)]),
        ],
    );
    c.run(11);
    assert!(c.received_of_kind(N3, "ReadIndexReply").is_empty());
    c.run(14);
    assert_eq!(
        strings(&["t=13 ReadIndexReply[term=1, read=n5#4, granted=true, readIndex=1]"]),
        c.received_of_kind(N3, "ReadIndexReply")
    );
    assert_eq!(
        strings(&[
            "t=13 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"
        ]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert!(!c
        .received_of_kind(N2, "AppendEntries")
        .iter()
        .any(|line| line.contains("probe=2")));
    // The read index is the commit index when the probe round started (1), even if a write appended meanwhile (n4's
    // x=1 at index 2) commits before the round is confirmed: n2 acknowledges it at t=12, and echoes the round at t=13.
    let mut moving = reader(
        prompt(),
        vec![
            (
                N2,
                vec![
                    (6, N1, vote_reply(1, true)),
                    (9, N1, append_reply(1, true, 1)),
                    (11, N1, append_reply(1, true, 2)),
                    (12, N1, echo(1, true, 2, 1)),
                ],
            ),
            (N3, vec![(8, N1, read_index(1, N5, 4))]),
            (N4, vec![(9, N1, client_request(1, "x=1"))]),
        ],
    );
    moving.run(15);
    assert_eq!(2, moving.commit());
    assert_eq!(
        strings(&["t=14 ReadIndexReply[term=1, read=n5#4, granted=true, readIndex=1]"]),
        moving.received_of_kind(N3, "ReadIndexReply")
    );
}

#[test]
fn leader_refuses_read_index_requests_it_can_no_longer_serve() {
    // The request waits for a commit when n2's vote request of term 5 deposes n1 at t=11: refused in term 5. A later
    // request from term 1 is refused too, with the newer term.
    let mut c = reader(
        prompt(),
        vec![
            (
                N2,
                vec![
                    (6, N1, vote_reply(1, true)),
                    (10, N1, request_vote(5, 0, 0)),
                ],
            ),
            (
                N3,
                vec![
                    (8, N1, read_index(1, N5, 4)),
                    (13, N1, read_index(1, N5, 6)),
                ],
            ),
        ],
    );
    c.run(16);
    assert_eq!(
        strings(&[
            "t=12 ReadIndexReply[term=5, read=n5#4, granted=false, readIndex=0]",
            "t=15 ReadIndexReply[term=5, read=n5#6, granted=false, readIndex=0]"
        ]),
        c.received_of_kind(N3, "ReadIndexReply")
    );
    // A leader refuses a request from an earlier term: n1's first election (t=6) gets no vote, its second (t=12)
    // makes it leader of term 2 at t=13, and n3's request of term 1 reaches it at t=15.
    let mut later = reader(
        prompt(),
        vec![
            (N2, vec![(12, N1, vote_reply(2, true))]),
            (N3, vec![(14, N1, read_index(1, N5, 4))]),
        ],
    );
    later.run(17);
    assert_eq!(Role::Leader, later.state().role);
    assert_eq!(
        strings(&["t=16 ReadIndexReply[term=2, read=n5#4, granted=false, readIndex=0]"]),
        later.received_of_kind(N3, "ReadIndexReply")
    );
    // A transferring leader takes no client operations, and no read-index request either.
    let mut transferring = reader(
        prompt(),
        vec![
            (N2, vec![(6, N1, vote_reply(1, true))]),
            (N3, vec![(8, N1, read_index(1, N5, 4))]),
        ],
    );
    transferring.input(8, RaftBody::TransferLeadership { target: N2 });
    transferring.run(10);
    assert_eq!(
        strings(&["t=10 ReadIndexReply[term=1, read=n5#4, granted=false, readIndex=0]"]),
        transferring.received_of_kind(N3, "ReadIndexReply")
    );
    // Messages that cannot be.
    let request = RequestId::new(N5, 1).unwrap();
    for (body, message) in [
        (
            read_index(0, N5, 1),
            "A follower knows a leader only in terms >= 1",
        ),
        (
            read_index_reply(request, false, 3, 1),
            "A read index is non-negative, and 0 in a refusal",
        ),
        (
            read_index_reply(request, true, -1, 1),
            "A read index is non-negative, and 0 in a refusal",
        ),
    ] {
        assert_eq!(Err(Error::Argument(message.into())), body.checked());
    }
}

// ADR-0022 (R11): sessions with floors and snapshots that keep them. Ported from RaftValuesTest.

fn floored(client: NodeId, sequence: i64, floor: i64) -> RequestId {
    RequestId::with_floor(client, sequence, floor).unwrap()
}

#[test]
fn sessions_count_everything_below_their_floor_as_executed() {
    let (n6, n7) = (NodeId::of(6), NodeId::of(7));
    let servers = BTreeSet::from([N1]);
    let fresh = || RaftNode::new(patient(), &servers, Membership::of([N1]), vec![]).unwrap();
    let mut node = fresh();
    assert!(node.execute(floored(n6, 1, 0)));
    assert!(!node.execute(floored(n6, 1, 0)));
    assert!(node.execute(floored(n6, 4, 2)));
    // The floor rose to 2: 1 is forgotten, and still counts as executed; 2 and 3 may still run.
    let state = node.applied_state();
    assert_eq!(BTreeMap::from([(n6, BTreeSet::from([4]))]), state.sessions);
    assert_eq!(BTreeMap::from([(n6, 2)]), state.floors);
    assert!(!node.execute(floored(n6, 1, 1)));
    assert!(node.execute(floored(n6, 3, 1)));
    // A lower floor never lowers it; a copy of 4 with a higher floor is a duplicate that still raises it.
    assert_eq!(BTreeMap::from([(n6, 2)]), node.applied_state().floors);
    assert!(!node.execute(floored(n6, 4, 4)));
    let state = node.applied_state();
    assert_eq!(BTreeMap::from([(n6, BTreeSet::from([4]))]), state.sessions);
    assert_eq!(BTreeMap::from([(n6, 4)]), state.floors);
    assert!(!node.execute(floored(n6, 3, 0)));
    // Each client has its own session; the largest is the most numbers one of them keeps.
    assert!(node.execute(floored(n7, 1, 0)));
    assert_eq!(1, node.largest_session());
    assert_eq!(0, fresh().largest_session());
    assert_eq!(
        "AppliedState[values={}, sessions={n6=[4], n7=[1]}, floors={n6=4}, registered={}, executed=0]",
        node.applied_state().to_string()
    );
}

#[test]
fn snapshots_keep_floors_and_print_them_first() {
    let (n6, n7, n8) = (NodeId::of(6), NodeId::of(7), NodeId::of(8));
    let values = BTreeMap::from([("x".to_string(), "1".to_string())]);
    let sessions = BTreeMap::from([
        (n6, BTreeSet::from([5, 6, 7, 9])),
        (n7, BTreeSet::from([1])),
    ]);
    let snapshot = |floors: BTreeMap<NodeId, i64>| {
        Snapshot::new(9, 2, values.clone(), sessions.clone(), 8, None, 0)
            .unwrap()
            .with_floors(floors)
    };
    let kept = snapshot(BTreeMap::from([(n6, 5), (n8, 3)])).unwrap();
    assert_eq!(
        "Snapshot[index=9, term=2, values={x=1}, sessions={n6:<5,5-7,9, n7:1, n8:<3}, executed=8]",
        kept.to_string()
    );
    // ADR-0034: a client with only a floor is a record too.
    assert_eq!(4, kept.records());
    // Without floors a snapshot prints as before.
    let plain = snapshot(BTreeMap::new()).unwrap();
    assert_eq!(
        "Snapshot[index=9, term=2, values={x=1}, sessions={n6:5-7,9, n7:1}, executed=8]",
        plain.to_string()
    );
    assert!(plain.floors().is_empty());
    // A floor is at least 1, and a session keeps nothing below its floor.
    assert_eq!(
        Err(Error::Argument(
            "A floor is at least 1, and a session keeps no number below it: n7 has floor 0 and [1]"
                .into()
        )),
        snapshot(BTreeMap::from([(n7, 0)]))
    );
    assert_eq!(
        Err(Error::Argument(
            "A floor is at least 1, and a session keeps no number below it: n6 has floor 6 and [5, 6, 7, 9]"
                .into()
        )),
        snapshot(BTreeMap::from([(n6, 6)]))
    );
    // A server that loads it keeps the floor: a number below it is a duplicate.
    let servers = BTreeSet::from([N1]);
    let mut node = RaftNode::new(patient(), &servers, Membership::of([N1]), vec![]).unwrap();
    let mut c = cluster_with(
        2,
        RaftNode::new(
            patient(),
            &BTreeSet::from([N1, N2]),
            Membership::of([N1, N2]),
            vec![],
        )
        .unwrap(),
        vec![(N2, vec![(1, N1, install(2, kept.clone()))])],
    );
    c.run(3);
    let state = c.subject.borrow().applied_state();
    assert_eq!(BTreeMap::from([(n6, 5), (n8, 3)]), state.floors);
    assert_eq!(Some(&BTreeSet::new()), state.sessions.get(&n8));
    assert!(!c.subject.borrow_mut().execute(floored(n8, 2, 0)));
    assert!(node.execute(floored(n8, 2, 0)));
}

#[test]
fn requests_check_and_print_their_floor() {
    let n6 = NodeId::of(6);
    assert_eq!("n6#3, floor=2", floored(n6, 3, 2).to_string());
    assert_eq!("n6#3", floored(n6, 3, 0).to_string());
    assert_eq!(floored(n6, 3, 0), floored(n6, 3, 2).identity());
    assert!(floored(n6, 3, 0) < floored(n6, 3, 1));
    assert!(floored(n6, 3, 2) < floored(n6, 4, 1));
    for (sequence, floor) in [(3, 4), (3, -1)] {
        assert_eq!(
            Err(Error::Argument(format!(
                "A floor is 0 (none) or between 1 and the sequence number {sequence}, not {floor}"
            ))),
            RequestId::with_floor(n6, sequence, floor)
        );
        assert_eq!(
            Err(Error::Argument(format!(
                "A floor is 0 (none) or between 1 and the sequence number {sequence}, not {floor}"
            ))),
            RaftBody::ClientRequest {
                seen: None,
                after: 0,
                session: 0,
                sequence,
                command: "x=1".into(),
                floor
            }
            .checked()
        );
    }
    assert_eq!(
        "ClientRequest[sequence=3, command=x=1, floor=2]",
        RaftBody::ClientRequest {
            seen: None,
            after: 0,
            session: 0,
            sequence: 3,
            command: "x=1".into(),
            floor: 2
        }
        .to_string()
    );
    // An entry prints its request's floor.
    assert_eq!(
        "LogEntry[term=1, command=x=1, request=n6#3, floor=2]",
        LogEntry::with_request(1, "x=1", Some(floored(n6, 3, 2)))
            .unwrap()
            .to_string()
    );
}

// ADR-0022 (R11): whole clusters with pipelined clients and follower reads. Ported from RaftClusterTest.

fn demo_configs() -> [RaftConfig; 4] {
    let core = crate::app::raft::config();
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

fn count_notes(cluster: &RaftCluster, kind: fn(&RaftNote) -> bool) -> usize {
    cluster
        .network()
        .trace()
        .iter()
        .filter(|event| matches!(event, TraceEvent::Observed(_, _, note) if kind(note)))
        .count()
}

#[test]
fn pipelined_clients_keep_every_invariant_and_forget_below_their_floors() {
    // Two exactly-once clients, each with four operations in flight: twenty writes and four reads apiece, under
    // jitter, loss, and a follower's crash, with snapshots, in the four configurations. The monitors must find
    // nothing, every operation must complete, and the snapshots must keep sessions below twenty numbers.
    let servers: Vec<NodeId> = (1..=5).map(NodeId::of).collect();
    for config in demo_configs() {
        for seed in 1..=4 {
            let mut clients = BTreeMap::new();
            for number in [6u32, 7] {
                let mut operations = Vec::new();
                for write in 1..=20 {
                    operations.push(format!("x{number}={write}"));
                    if write % 5 == 0 {
                        operations.push(format!("?x{number}"));
                    }
                }
                let operations: Vec<&str> = operations.iter().map(String::as_str).collect();
                let policy = ClientPolicy::of(Mode::ExactlyOnce, 40, 20)
                    .unwrap()
                    .with_window(4)
                    .unwrap();
                clients.insert(
                    NodeId::of(number),
                    RaftClient::new(&servers, &operations, policy).unwrap(),
                );
            }
            let config = RaftConfig {
                snapshot_threshold: 8,
                ..config
            };
            let mut cluster = RaftCluster::with_clients(
                Topology::full_mesh(7, 2).unwrap(),
                config,
                NetworkConditions::seeded(seed, 2, 50).unwrap(),
                clients,
            )
            .unwrap();
            let network = cluster.network_mut();
            network.schedule_crash(SimTime::at(100), N3).unwrap();
            network.schedule_recover(SimTime::at(200), N3).unwrap();
            network.run_until(SimTime::at(800), 1_000_000).unwrap();
            assert_eq!(
                Vec::<String>::new(),
                cluster.violations().unwrap(),
                "seed {seed}"
            );
            let completed = |note: &RaftNote| matches!(note, RaftNote::CommandCompleted { .. });
            let answered = |note: &RaftNote| matches!(note, RaftNote::QueryAnswered(_));
            assert_eq!(40, count_notes(&cluster, completed));
            assert_eq!(8, count_notes(&cluster, answered));
            for id in &servers {
                let node = cluster.node(*id).unwrap();
                let snapshot = node.snapshot().unwrap();
                assert!(!snapshot.floors().is_empty());
                assert!(snapshot.sessions().values().all(|kept| kept.len() < 20));
            }
        }
    }
}

#[test]
fn follower_reads_are_never_stale_under_faults() {
    // A writer and three readers at followers (homes n2 to n4), each reader with four reads in flight, under jitter,
    // loss, and the crash of a home server, in the four configurations. The monitor checks every read against the
    // writes acknowledged before it; reads must be answered, and followers must have served some.
    let servers: Vec<NodeId> = (1..=5).map(NodeId::of).collect();
    let writes: Vec<String> = (1..=12).map(|write| format!("x={write}")).collect();
    let writes: Vec<&str> = writes.iter().map(String::as_str).collect();
    let mut served_by_followers = 0;
    for config in demo_configs() {
        for seed in 1..=4 {
            let mut clients = BTreeMap::new();
            clients.insert(
                NodeId::of(6),
                RaftClient::new(
                    &servers,
                    &writes,
                    ClientPolicy::of(Mode::ExactlyOnce, 40, 20).unwrap(),
                )
                .unwrap(),
            );
            for reader in 0..3 {
                let policy = ClientPolicy::of(Mode::ExactlyOnce, 45, 20)
                    .unwrap()
                    .reading_at(servers[1 + reader])
                    .unwrap()
                    .with_window(4)
                    .unwrap();
                clients.insert(
                    NodeId::of(7 + reader as u32),
                    RaftClient::new(&servers, &["?x"; 12], policy).unwrap(),
                );
            }
            let mut cluster = RaftCluster::with_clients(
                Topology::full_mesh(9, 2).unwrap(),
                config,
                NetworkConditions::seeded(seed, 2, 50).unwrap(),
                clients,
            )
            .unwrap();
            let network = cluster.network_mut();
            network.schedule_crash(SimTime::at(80), N3).unwrap();
            network.schedule_recover(SimTime::at(160), N3).unwrap();
            network.run_until(SimTime::at(700), 1_000_000).unwrap();
            assert_eq!(
                Vec::<String>::new(),
                cluster.violations().unwrap(),
                "seed {seed}"
            );
            let answered = |note: &RaftNote| matches!(note, RaftNote::QueryAnswered(_));
            assert_eq!(36, count_notes(&cluster, answered));
            served_by_followers += cluster
                .network()
                .trace()
                .iter()
                .filter(|event| {
                    matches!(event, TraceEvent::Sent(_, message)
                        if matches!(message.body(), RaftBody::ReadIndexReply { granted: true, .. }))
                })
                .count();
        }
    }
    assert!(served_by_followers > 100, "{served_by_followers}");
}

// R12 (ADR-0023): the session values print as Java's records do and check what Java's constructors check.

#[test]
fn session_values_print_as_in_java() {
    let request = RequestId::in_session(NodeId::of(7), 8, 2, 3).unwrap();
    assert_eq!("n7#8, session=3, floor=2", request.to_string());
    let entry = LogEntry::of(1, "noop", None, None).unwrap().at(27).unwrap();
    assert_eq!("LogEntry[term=1, command=noop, time=27]", entry.to_string());
    assert_eq!(
        "SessionExpired[index=30, client=n8, session=4]",
        RaftNote::SessionExpired {
            index: 30,
            client: NodeId::of(8),
            session: 4,
            evicted: false
        }
        .to_string()
    );
    assert_eq!(
        "SessionOpened[session=2, attempts=1]",
        RaftNote::SessionOpened {
            session: 2,
            attempts: 1
        }
        .to_string()
    );
    assert_eq!(
        "SessionLost[session=3]",
        RaftNote::SessionLost { session: 3 }.to_string()
    );
    assert_eq!(
        "RegisterClient[sequence=1]",
        RaftBody::RegisterClient { sequence: 1 }.to_string()
    );
    assert_eq!(
        "RegisterReply[sequence=1, session=2, leaderHint=n1]",
        RaftBody::RegisterReply {
            sequence: 1,
            session: 2,
            leader_hint: Some(NodeId::of(1))
        }
        .to_string()
    );
    assert_eq!(
        "ClientReply[sequence=8, applied=false, leaderHint=n1, expired=true]",
        RaftBody::ClientReply {
            index: 0,
            sequence: 8,
            applied: false,
            leader_hint: Some(NodeId::of(1)),
            expired: true
        }
        .to_string()
    );
}

#[test]
fn session_values_check_as_in_java() {
    let message = |result: crate::error::Result<_>| match result {
        Err(error) => error.to_string(),
        Ok(_) => "ok".to_string(),
    };
    assert_eq!(
        "A session is 0 (implicit) or the index that registered it, not -1",
        message(RequestId::in_session(NodeId::of(7), 1, 0, -1).map(|_| ()))
    );
    assert_eq!(
        "A registration entry has the client's request, in no session",
        message(LogEntry::of(1, REGISTER, None, None).map(|_| ()))
    );
    let in_session = RequestId::in_session(NodeId::of(7), 1, 0, 3).unwrap();
    assert_eq!(
        "A registration entry has the client's request, in no session",
        message(LogEntry::of(1, REGISTER, Some(in_session), None).map(|_| ()))
    );
    assert_eq!(
        "A keep-alive entry has a request in a session",
        message(
            LogEntry::of(
                1,
                KEEPALIVE,
                Some(RequestId::new(NodeId::of(7), 1).unwrap()),
                None
            )
            .map(|_| ())
        )
    );
    assert_eq!(
        "An entry's time is 0 (none) or the tick its leader appended it at",
        message(
            LogEntry::of(1, "x=1", None, None)
                .unwrap()
                .at(-1)
                .map(|_| ())
        )
    );
    assert_eq!(
        "A request in an expired session is not applied",
        message(
            RaftBody::ClientReply {
                index: 0,
                sequence: 1,
                applied: true,
                leader_hint: Some(NodeId::of(1)),
                expired: true
            }
            .checked()
            .map(|_| ())
        )
    );
    assert_eq!(
        "An applied or expired request is answered by its leader",
        message(
            RaftBody::ClientReply {
                index: 0,
                sequence: 1,
                applied: false,
                leader_hint: None,
                expired: true
            }
            .checked()
            .map(|_| ())
        )
    );
    assert_eq!(
        "Only a registered client keeps its session alive",
        message(
            RaftBody::ClientRequest {
                seen: None,
                sequence: 1,
                command: KEEPALIVE.into(),
                floor: 0,
                after: 0,
                session: 0
            }
            .checked()
            .map(|_| ())
        )
    );
}

// R13 (ADR-0024): an answer under a lease prints and checks as in Java.

#[test]
fn lease_answers_print_and_check_as_in_java() {
    let reply = RaftBody::QueryReply {
        sequence: 3,
        answered: true,
        value: Some("2".into()),
        index: 9,
        leader_hint: Some(NodeId::of(1)),
        lease: true,
    };
    assert_eq!(
        "QueryReply[sequence=3, answered=true, value=2, index=9, leaderHint=n1, lease=true]",
        reply.to_string()
    );
    let refusal = RaftBody::QueryReply {
        sequence: 3,
        answered: false,
        value: None,
        index: 0,
        leader_hint: None,
        lease: true,
    };
    assert_eq!(
        "A refusal carries no value, index 0, and no lease",
        refusal.checked().unwrap_err().to_string()
    );
    let answered = QueryAnswered {
        key: "x".into(),
        value: None,
        index: 4,
        mode: ReadMode::ReadIndex,
        invoked_at: 55,
        attempts: 1,
        lease: true,
    };
    assert_eq!(
        "Only a lease read is answered under a lease",
        answered.clone().checked().unwrap_err().to_string()
    );
    let leased = QueryAnswered {
        mode: ReadMode::Lease,
        ..answered
    }
    .checked()
    .unwrap();
    assert_eq!(
        "QueryAnswered[key=x, value=null, index=4, mode=LEASE, invokedAt=55, attempts=1, lease=true]",
        leased.to_string()
    );
}

/// ADR-0028's values: `after` is printed only when set and checked as Java checks it; identities drop it.
#[test]
fn fifo_values_print_and_check_as_in_java() {
    let request = RequestId::naming(N4, 5, 3, 0, 4).unwrap();
    assert_eq!(request.to_string(), "n4#5, floor=3, after=4");
    assert_eq!(request.identity().to_string(), "n4#5");
    assert_eq!(request.predecessor(), Some(RequestId::new(N4, 4).unwrap()));
    assert_eq!(RequestId::with_floor(N4, 5, 3).unwrap().predecessor(), None);
    let in_session = RequestId::naming(N4, 7, 6, 2, 6).unwrap();
    assert_eq!(in_session.to_string(), "n4#7, session=2, floor=6, after=6");
    assert_eq!(in_session.predecessor().unwrap().session(), 2);
    for (sequence, floor, after) in [(5, 3, 5), (5, 0, 4), (5, 4, 3), (5, 3, -1)] {
        assert!(
            RequestId::naming(N4, sequence, floor, 0, after).is_err(),
            "{sequence} {floor} {after}"
        );
    }
    let body = |after| RaftBody::ClientRequest {
        seen: None,
        sequence: 5,
        command: "x=1".into(),
        floor: 3,
        session: 0,
        after,
    };
    assert_eq!(
        body(4).to_string(),
        "ClientRequest[sequence=5, command=x=1, floor=3, after=4]"
    );
    assert_eq!(
        body(0).to_string(),
        "ClientRequest[sequence=5, command=x=1, floor=3]"
    );
    assert!(body(5).checked().is_err());
    let keep_alive = RaftBody::ClientRequest {
        seen: None,
        sequence: 5,
        command: KEEPALIVE.into(),
        floor: 3,
        session: 2,
        after: 4,
    };
    assert_eq!(
        keep_alive.checked().map(|_| ()),
        Err(Error::Argument(
            "A keep-alive names no earlier write (ADR-0028)".into()
        ))
    );
    assert_eq!(
        request_held(request).unwrap().to_string(),
        "RequestHeld[request=n4#5, floor=3, after=4]"
    );
    assert!(request_held(request.identity()).is_err());
}

/// ADR-0028's monitor check: an incarnation runs a write that names another only after running that one.
#[test]
fn the_monitor_catches_a_write_run_before_the_one_it_follows() {
    let applied = |tick, index, request: RequestId| {
        observed(
            tick,
            1,
            RaftNote::Applied {
                expired: false,
                time: 0,
                index,
                term: 1,
                command: "a".into(),
                request: Some(request),
                duplicate: false,
                membership: None,
            },
        )
    };
    let first = RequestId::with_floor(N4, 1, 1).unwrap();
    let second = RequestId::naming(N4, 2, 1, 0, 1).unwrap();
    assert_eq!(
        violations(&[applied(1, 1, second)], 3),
        strings(&["t=1 n1: executed request n4#2 at index 1 before the request it follows, n4#1"])
    );
    assert!(violations(&[applied(1, 1, first), applied(2, 2, second)], 3).is_empty());
}

// R16 (ADR-0030): registrations that are not run twice while their session is open, and a bound on open sessions that
// evicts the least recently used, on n1 leading alone with scripted clients, as Java's `SessionRetentionTest`.

fn register_at(at: i64, sequence: i64) -> Planned {
    (at, N1, RaftBody::RegisterClient { sequence })
}

fn request_in(at: i64, sequence: i64, command: &str, session: i64) -> Planned {
    (
        at,
        N1,
        RaftBody::ClientRequest {
            seen: None,
            sequence,
            command: command.into(),
            floor: 0,
            session,
            after: 0,
        },
    )
}

/// n1 alone in its membership, so it leads from t=6; n2..n`size` are scripted clients.
fn alone(size: i32, config: RaftConfig, plans: Vec<(NodeId, Vec<Planned>)>) -> Cluster {
    cluster_of(size, &[N1], config, vec![], plans)
}

fn bounded(sessions: i32, timeout: i64) -> RaftConfig {
    let mut config = prompt();
    config.max_sessions = sessions;
    config.session_timeout = timeout;
    config.checked().unwrap()
}

/// n1's applied entries, without their times.
fn applied_entries(c: &Cluster) -> Vec<String> {
    c.observed(applied_notes)
        .into_iter()
        .map(|line| line[line.find(' ').unwrap() + 1..].to_string())
        .collect()
}

fn expiries(c: &Cluster) -> Vec<String> {
    c.observed(|note| matches!(note, RaftNote::SessionExpired { .. }))
}

fn received_kind(c: &Cluster, peer: NodeId, kind: &str) -> Vec<String> {
    c.received(peer)
        .into_iter()
        .filter(|line| line.contains(&format!(" {kind}[")))
        .collect()
}

#[test]
fn a_copy_of_a_registration_opens_nothing_while_its_session_is_open() {
    let mut c = alone(
        4,
        prompt(),
        vec![
            (
                N2,
                vec![
                    register_at(7, 1),
                    register_at(9, 1),
                    register_at(11, 2),
                    request_in(13, 3, "x=1", 2),
                ],
            ),
            (N3, vec![register_at(11, 1)]),
        ],
    );
    c.run_until(20).unwrap();
    assert_eq!(
        applied_entries(&c),
        strings(&[
            "EntryApplied[index=1, term=1, command=noop]",
            "EntryApplied[index=2, term=1, command=register, request=n2#1, duplicate=false]",
            "EntryApplied[index=3, term=1, command=register, request=n2#1, duplicate=true]",
            "EntryApplied[index=4, term=1, command=register, request=n2#2, duplicate=false]",
            "EntryApplied[index=5, term=1, command=register, request=n3#1, duplicate=false]",
            "EntryApplied[index=6, term=1, command=x=1, request=n2#3, session=2, duplicate=false]",
        ])
    );
    assert_eq!(
        received_kind(&c, N2, "RegisterReply"),
        strings(&[
            "t=9 RegisterReply[sequence=1, session=2, leaderHint=n1]",
            "t=11 RegisterReply[sequence=1, session=2, leaderHint=n1]",
            "t=13 RegisterReply[sequence=2, session=4, leaderHint=n1]",
        ])
    );
    assert_eq!(
        received_kind(&c, N3, "RegisterReply"),
        strings(&["t=13 RegisterReply[sequence=1, session=5, leaderHint=n1]"])
    );
    assert_eq!(3, c.subject.borrow().live_sessions());
    assert_eq!(3, c.subject.borrow().peak_sessions());
    assert!(violations(c.network.trace(), 1).is_empty());
}

#[test]
fn a_copy_after_its_session_expired_opens_another() {
    let mut c = alone(
        3,
        bounded(0, 20),
        vec![(N2, vec![register_at(7, 1), register_at(40, 1)])],
    );
    c.run_until(45).unwrap();
    assert_eq!(
        applied_entries(&c)[2],
        "EntryApplied[index=3, term=1, command=register, request=n2#1, duplicate=false, time=41]"
    );
    assert_eq!(
        expiries(&c),
        strings(&["t=41 SessionExpired[index=3, client=n2, session=2]"])
    );
    assert_eq!(
        received_kind(&c, N2, "RegisterReply"),
        strings(&[
            "t=9 RegisterReply[sequence=1, session=2, leaderHint=n1]",
            "t=42 RegisterReply[sequence=1, session=3, leaderHint=n1]",
        ])
    );
    assert_eq!(1, c.subject.borrow().live_sessions());
    assert_eq!(1, c.subject.borrow().peak_sessions());
    assert!(violations(c.network.trace(), 1).is_empty());
}

#[test]
fn the_bound_evicts_the_least_recently_used_session() {
    let mut c = alone(
        5,
        bounded(2, 0),
        vec![
            (
                N2,
                vec![
                    register_at(7, 1),
                    request_in(9, 2, "x=1", 2),
                    register_at(15, 1),
                ],
            ),
            (
                N3,
                vec![
                    register_at(8, 1),
                    request_in(13, 2, "y=1", 3),
                    register_at(17, 3),
                ],
            ),
            (N4, vec![register_at(11, 1)]),
        ],
    );
    c.run_until(25).unwrap();
    assert_eq!(
        expiries(&c),
        strings(&[
            "t=12 SessionExpired[index=5, client=n3, session=3, evicted=true]",
            "t=18 SessionExpired[index=8, client=n4, session=5, evicted=true]",
        ])
    );
    assert_eq!(
        applied_entries(&c)[5],
        "EntryApplied[index=6, term=1, command=y=1, request=n3#2, session=3, duplicate=false, expired=true]"
    );
    assert_eq!(
        received_kind(&c, N3, "ClientReply"),
        strings(&["t=15 ClientReply[sequence=2, applied=false, leaderHint=n1, expired=true]"])
    );
    assert_eq!(
        received_kind(&c, N2, "RegisterReply"),
        strings(&[
            "t=9 RegisterReply[sequence=1, session=2, leaderHint=n1]",
            "t=17 RegisterReply[sequence=1, session=2, leaderHint=n1]",
        ])
    );
    assert_eq!(
        received_kind(&c, N3, "RegisterReply"),
        strings(&[
            "t=10 RegisterReply[sequence=1, session=3, leaderHint=n1]",
            "t=19 RegisterReply[sequence=3, session=8, leaderHint=n1]",
        ])
    );
    assert_eq!(2, c.subject.borrow().live_sessions());
    assert_eq!(2, c.subject.borrow().peak_sessions());
    assert!(violations(c.network.trace(), 1).is_empty());
}

/// ADR-0030 item 8: time expiry first, then the eviction, so a timeout that makes room evicts nothing.
#[test]
fn a_timeout_that_makes_room_evicts_nothing() {
    let mut c = alone(
        5,
        bounded(2, 20),
        vec![
            (N2, vec![register_at(7, 1)]),
            (N3, vec![register_at(20, 1)]),
            (N4, vec![register_at(30, 1)]),
        ],
    );
    c.run_until(35).unwrap();
    assert_eq!(
        expiries(&c),
        strings(&["t=31 SessionExpired[index=4, client=n2, session=2]"])
    );
    assert_eq!(
        applied_entries(&c)[3],
        "EntryApplied[index=4, term=1, command=register, request=n4#1, duplicate=false, time=31]"
    );
    assert_eq!(2, c.subject.borrow().live_sessions());
    assert_eq!(2, c.subject.borrow().peak_sessions());
    assert!(violations(c.network.trace(), 1).is_empty());
}

/// ADR-0030 item 2: a copy of a registration whose session is open is activity there.
#[test]
fn a_copy_is_activity_in_its_session() {
    let mut c = alone(
        4,
        bounded(0, 20),
        vec![
            (N2, vec![register_at(7, 1), register_at(20, 1)]),
            (N3, vec![register_at(35, 1)]),
        ],
    );
    c.run_until(40).unwrap();
    assert_eq!(
        applied_entries(&c)[2],
        "EntryApplied[index=3, term=1, command=register, request=n2#1, duplicate=true, time=21]"
    );
    assert_eq!(
        applied_entries(&c)[3],
        "EntryApplied[index=4, term=1, command=register, request=n3#1, duplicate=false, time=36]"
    );
    assert!(expiries(&c).is_empty());
    assert_eq!(2, c.subject.borrow().live_sessions());
    assert!(violations(c.network.trace(), 1).is_empty());
}

fn entry(index: i64, command: &str, request: Option<RequestId>, duplicate: bool) -> RaftNote {
    RaftNote::Applied {
        index,
        term: 1,
        command: command.into(),
        request,
        duplicate,
        membership: None,
        expired: false,
        time: 0,
    }
}

fn eviction(index: i64, client: u32, session: i64, evicted: bool) -> RaftNote {
    RaftNote::SessionExpired {
        index,
        client: NodeId::of(client),
        session,
        evicted,
    }
}

#[test]
fn the_monitor_checks_registrations_and_evictions_as_in_java() {
    let n6 = NodeId::of(6);
    let n7 = NodeId::of(7);
    let noop = entry(1, NOOP, None, false);
    let register6 = entry(2, "register", Some(RequestId::new(n6, 1).unwrap()), false);
    let register7 = entry(3, "register", Some(RequestId::new(n7, 1).unwrap()), false);
    let write6 = entry(
        4,
        "x=1",
        Some(RequestId::in_session(n6, 2, 0, 2).unwrap()),
        false,
    );
    let copy = entry(5, "register", Some(RequestId::new(n6, 1).unwrap()), true);
    let register8 = entry(
        6,
        "register",
        Some(RequestId::new(NodeId::of(8), 1).unwrap()),
        false,
    );
    let start = || {
        vec![
            observed(1, 1, noop.clone()),
            observed(2, 1, register6.clone()),
            observed(3, 1, register7.clone()),
            observed(4, 1, write6.clone()),
        ]
    };
    // Fine: the copy is a duplicate while session 2 is open; session 3, the least recently used, is evicted just
    // before a registration that opens a session.
    let fine_events = || {
        let mut events = start();
        events.extend([
            observed(5, 1, copy.clone()),
            observed(6, 1, eviction(6, 7, 3, true)),
            observed(6, 1, register8.clone()),
        ]);
        events
    };
    let fine = fine_events();
    assert!(
        violations(&fine, 3).is_empty(),
        "{:?}",
        violations(&fine, 3)
    );
    // Evicting session 2 (latest 5) while session 3 (latest 3) is open.
    let mut wrong = start();
    wrong.extend([
        observed(5, 1, copy.clone()),
        observed(6, 1, eviction(6, 6, 2, true)),
        observed(6, 1, register8.clone()),
    ]);
    assert_eq!(
        violations(&wrong, 3),
        strings(&[
            "t=6 n1: evicted session 2 before index 6 while session 3 was less recently used"
        ])
    );
    // Evicting before an entry that opens no session.
    let mut no_session = start();
    no_session.extend([
        observed(5, 1, copy.clone()),
        observed(6, 1, eviction(6, 7, 3, true)),
        observed(6, 1, entry(6, "y=1", None, false)),
    ]);
    assert_eq!(
        violations(&no_session, 3),
        strings(&["t=6 n1: evicted sessions [3] before index 6, which opens no session"])
    );
    // Evicting before a copy of a registration, which opens no session either.
    let mut before_copy = start();
    before_copy.extend([
        observed(5, 1, eviction(5, 7, 3, true)),
        observed(5, 1, copy.clone()),
    ]);
    assert_eq!(
        violations(&before_copy, 3),
        strings(&["t=5 n1: evicted sessions [3] before index 5, which opens no session"])
    );
    // A second session for one registration while the first is open.
    let reopened = entry(5, "register", Some(RequestId::new(n6, 1).unwrap()), false);
    let mut again = start();
    again.push(observed(5, 1, reopened.clone()));
    assert_eq!(
        violations(&again, 3),
        strings(&["t=5 n1: opened session 5 for registration n6#1 while session 2, which it opened, was open"])
    );
    // A registration ignored as a copy with no session of it open.
    let ignored = vec![
        observed(1, 1, noop.clone()),
        observed(2, 1, register6.clone()),
        observed(
            3,
            1,
            entry(3, "register", Some(RequestId::new(n7, 1).unwrap()), true),
        ),
    ];
    assert_eq!(
        violations(&ignored, 3),
        strings(&["t=3 n1: ignored registration n7#1 at index 3 with no session it opened open"])
    );
    // A registration answered as expired: a registration names no session, so it is never expired.
    let mut answered = entry(3, "register", Some(RequestId::new(n7, 1).unwrap()), false);
    if let RaftNote::Applied { expired, .. } = &mut answered {
        *expired = true;
    }
    let expired_registration = vec![
        observed(1, 1, noop.clone()),
        observed(2, 1, register6.clone()),
        observed(3, 1, answered),
    ];
    assert_eq!(
        violations(&expired_registration, 3),
        strings(&["t=3 n1: answered registration n7#1 at index 3 as expired"])
    );
    // A server restored past a copy: the copy's index names no session.
    let restored = vec![
        observed(1, 1, noop.clone()),
        observed(2, 1, register6.clone()),
        observed(
            3,
            1,
            entry(3, "register", Some(RequestId::new(n6, 1).unwrap()), true),
        ),
        observed(4, 1, entry(4, "y=1", None, false)),
        observed(5, 2, RaftNote::SnapshotRestored { index: 4, term: 1 }),
        observed(
            6,
            2,
            entry(
                5,
                "x=1",
                Some(RequestId::in_session(n6, 2, 0, 3).unwrap()),
                false,
            ),
        ),
    ];
    assert_eq!(
        violations(&restored, 3),
        strings(&[
            "t=6 n2: executed request n6#2, session=3 at index 5 in session 3, which was not open"
        ])
    );
    // Two servers deciding differently on one registration.
    let mut differ = start();
    differ.extend([
        observed(5, 1, eviction(5, 6, 2, false)),
        observed(5, 1, reopened.clone()),
        observed(8, 2, noop.clone()),
        observed(9, 2, register6.clone()),
        observed(10, 2, register7.clone()),
        observed(11, 2, write6.clone()),
        observed(12, 2, eviction(5, 6, 2, false)),
        observed(12, 2, copy.clone()),
    ]);
    assert_eq!(
        violations(&differ, 3),
        strings(&[
            "t=12 n2: ignored registration n6#1 at index 5 with no session it opened open",
            "t=12 n2: ignored registration n6#1 at index 5 where the first node to apply it opened one",
        ])
    );
    // Two servers removing one session before one index, n1 evicting it and n2 expiring it by time.
    let mut two = fine_events();
    two.extend([
        observed(7, 2, noop.clone()),
        observed(8, 2, register6.clone()),
        observed(9, 2, register7.clone()),
        observed(10, 2, write6.clone()),
        observed(11, 2, copy.clone()),
        observed(12, 2, eviction(6, 7, 3, false)),
        observed(12, 2, register8.clone()),
    ]);
    assert_eq!(
        violations(&two, 3),
        strings(&[
            "t=12 n2: expired sessions [3] before index 6 where [3 (evicted)] were expired before"
        ])
    );
}

mod auto;
mod chunks;
mod controls;
mod disk;
mod joint;
mod seen;
mod serializable;
