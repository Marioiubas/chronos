//! The laboratory's read model (ADR-0010), the port of Java's `ClusterView`, `NodeView`, `ClientView`, `EntryView`,
//! and `MessageView`: an immutable snapshot of a Raft cluster, rebuilt after every change, that the window draws and
//! the time axis check (ADR-0037) compares. Since ADR-0022 it shows the clients after the servers, and since ADR-0026
//! the committed membership, in node order.

use super::session::partition_side;
use crate::consensus::{Outcome, QueryAnswered, RaftBody, RaftCluster, RaftNode, ReadMode, Role};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::{trace_format, Message, TraceEvent};
use std::collections::BTreeMap;

/// How many trace lines a view keeps.
pub const RECENT_EVENTS: usize = 200;

/// A view concept, not a Raft role: it merges the role with the crash state, because a crashed node is drawn the
/// same whatever role it last had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Leader,
    Candidate,
    PreCandidate,
    Follower,
    Down,
}

impl Status {
    /// The status of a node with this role, or [`Status::Down`] when it is crashed.
    pub fn of(role: Role, down: bool) -> Status {
        if down {
            return Status::Down;
        }
        match role {
            Role::Leader => Status::Leader,
            Role::Candidate => Status::Candidate,
            Role::PreCandidate => Status::PreCandidate,
            Role::Follower => Status::Follower,
        }
    }

    /// The one-letter name of a status: L, C, P (pre-candidate), F, or D (down).
    pub fn letter(self) -> char {
        match self {
            Status::Leader => 'L',
            Status::Candidate => 'C',
            Status::PreCandidate => 'P',
            Status::Follower => 'F',
            Status::Down => 'D',
        }
    }
}

/// One log entry as a node holds it; `committed` is relative to that node's commit index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryView {
    pub index: i64,
    pub term: i64,
    pub command: String,
    pub committed: bool,
}

/// A message in flight: sent, not yet delivered or dropped. `progress` is elapsed ticks over the link latency,
/// clamped to [0, 1]; with jitter the message may still be travelling at 1.
#[derive(Debug, Clone, PartialEq)]
pub struct MessageView {
    pub id: i64,
    pub source: NodeId,
    pub destination: NodeId,
    pub kind: String,
    pub sent_at: SimTime,
    pub progress: f64,
}

/// What the laboratory shows about one node at one tick (see Java's `NodeView`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeView {
    pub id: NodeId,
    pub status: Status,
    pub term: i64,
    pub voted_for: Option<NodeId>,
    pub leader: Option<NodeId>,
    pub log: Vec<EntryView>,
    pub commit_index: i64,
    pub applied: i64,
    pub snapshot_index: i64,
    pub clock: i64,
    pub rate: u32,
    pub lease_end: i64,
    pub members: Vec<NodeId>,
}

/// What became of a client's operation: a view concept, merging the client's outcome with a read's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationStatus {
    Waiting,
    Outstanding,
    Done,
    Abandoned,
}

/// One operation (`x=1`, or `?x` to read), its status, and a completed read's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub text: String,
    pub status: OperationStatus,
    pub answer: Option<String>,
}

/// What the laboratory shows about one client at one tick (ADR-0022, ADR-0023, ADR-0035).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientView {
    pub id: NodeId,
    pub reads: ReadMode,
    pub home: Option<NodeId>,
    pub window: i32,
    pub operations: Vec<Operation>,
    pub registers: bool,
    pub session: i64,
    pub stopped: bool,
}

impl ClientView {
    /// The session as the laboratory shows it: `-` without registration, else its number, `none`, or `expired`.
    pub fn session_text(&self) -> String {
        if !self.registers {
            "-".into()
        } else if self.stopped {
            "expired".into()
        } else if self.session == 0 {
            "none".into()
        } else {
            self.session.to_string()
        }
    }
}

/// An immutable snapshot of a Raft cluster for the laboratory (ADR-0010).
#[derive(Debug, Clone, PartialEq)]
pub struct ClusterView {
    pub now: SimTime,
    pub nodes: Vec<NodeView>,
    pub clients: Vec<ClientView>,
    pub partition_side: Vec<NodeId>,
    pub in_flight: Vec<MessageView>,
    pub recent_events: Vec<String>,
    pub leader: Option<NodeId>,
    pub failed: bool,
    pub membership: Vec<NodeId>,
}

impl ClusterView {
    /// The view of a cluster at its network's current tick.
    pub fn of(cluster: &RaftCluster) -> Result<ClusterView> {
        let network = cluster.network();
        let trace = network.trace();
        let mut nodes = Vec::new();
        for id in cluster.members() {
            nodes.push(node_view(
                id,
                &*cluster.node(id)?,
                network.is_crashed(id),
                network.clock_reading(id)?.ticks() as i64,
                network.clock_rate(id)?,
            ));
        }
        let mut clients = Vec::new();
        for (id, client) in cluster.clients() {
            let mut operations = Vec::new();
            for (i, text) in client.operations().iter().enumerate() {
                let status = match client.outcome(i)? {
                    Outcome::Waiting => OperationStatus::Waiting,
                    Outcome::Outstanding => OperationStatus::Outstanding,
                    Outcome::Completed => OperationStatus::Done,
                    Outcome::Abandoned => OperationStatus::Abandoned,
                };
                operations.push(Operation {
                    text: text.clone(),
                    status,
                    answer: client.answer(i).map(answer_text),
                });
            }
            let policy = client.policy();
            clients.push(ClientView {
                id,
                reads: client.read_mode(),
                home: policy.home(),
                window: policy.window(),
                operations,
                registers: policy.session().is_some(),
                session: client.session(),
                stopped: client.stopped(),
            });
        }
        let recent = trace[trace.len().saturating_sub(RECENT_EVENTS)..]
            .iter()
            .map(trace_format::line)
            .collect();
        Ok(ClusterView {
            now: network.now(),
            nodes,
            clients,
            partition_side: partition_side(trace),
            in_flight: in_flight(cluster)?,
            recent_events: recent,
            leader: cluster.current_leader(),
            failed: network.failed(),
            membership: cluster
                .committed_membership()
                .members()
                .into_iter()
                .collect(),
        })
    }

    /// The view of one member.
    pub fn node(&self, id: NodeId) -> Result<&NodeView> {
        match self.nodes.iter().find(|node| node.id == id) {
            Some(node) => Ok(node),
            None => argument(format!("Unknown node {id}")),
        }
    }

    /// The view of one client.
    pub fn client(&self, id: NodeId) -> Result<&ClientView> {
        match self.clients.iter().find(|client| client.id == id) {
            Some(client) => Ok(client),
            None => argument(format!("Unknown client {id}")),
        }
    }

    /// True for a server of this view, false for a client or an unknown node.
    pub fn is_server(&self, id: NodeId) -> bool {
        self.nodes.iter().any(|node| node.id == id)
    }

    /// Whether a server is outside the membership that counts now (ADR-0026): the leader's own, or the committed one
    /// when no server leads. A view without a membership has every server inside.
    pub fn outside_membership(&self, id: NodeId) -> Result<bool> {
        let current = match self.leader {
            Some(leading) => &self.node(leading)?.members,
            None => &self.membership,
        };
        Ok(self.is_server(id) && !current.is_empty() && !current.contains(&id))
    }
}

/// A read's answer as `1 @3`: the value (`-` for none) at the applied index it was read at.
pub fn answer_text(answered: &QueryAnswered) -> String {
    format!(
        "{} @{}",
        answered.value.as_deref().unwrap_or("-"),
        answered.index
    )
}

fn node_view(id: NodeId, node: &RaftNode, down: bool, clock: i64, rate: u32) -> NodeView {
    let state = node.state();
    let commit = node.commit_index();
    let first = node.snapshot_index() + 1;
    let log = node
        .log()
        .iter()
        .enumerate()
        .map(|(i, entry)| EntryView {
            index: first + i as i64,
            term: entry.term(),
            command: entry.command().to_string(),
            committed: first + i as i64 <= commit,
        })
        .collect();
    NodeView {
        id,
        status: Status::of(state.role, down),
        term: state.term,
        voted_for: state.voted_for,
        leader: state.leader,
        log,
        commit_index: commit,
        applied: node.executed_count(),
        snapshot_index: node.snapshot_index(),
        clock,
        rate,
        lease_end: if down { 0 } else { node.lease_end() },
        members: node.membership().members().into_iter().collect(),
    }
}

/// Sent messages not yet delivered or dropped, in message-id order.
fn in_flight(cluster: &RaftCluster) -> Result<Vec<MessageView>> {
    let network = cluster.network();
    let mut pending: BTreeMap<i64, &Message<RaftBody>> = BTreeMap::new();
    for event in network.trace() {
        match event {
            TraceEvent::Sent(_, message) => {
                pending.insert(message.id(), message);
            }
            TraceEvent::Delivered(_, message) | TraceEvent::Dropped(_, message, _) => {
                pending.remove(&message.id());
            }
            _ => {}
        }
    }
    let now = network.now().ticks() as i64;
    let mut views = Vec::new();
    for message in pending.values() {
        let latency = network
            .topology()
            .latency(message.source(), message.destination())?
            .unwrap_or(1);
        let progress =
            (((now - message.sent_at().ticks() as i64) as f64) / latency as f64).min(1.0);
        views.push(MessageView {
            id: message.id(),
            source: message.source(),
            destination: message.destination(),
            kind: kind(message.body()),
            sent_at: message.sent_at(),
            progress,
        });
    }
    Ok(views)
}

/// The body's type as Java's simple class name, with the entry count for AppendEntries that carry entries.
fn kind(body: &RaftBody) -> String {
    if let RaftBody::AppendEntries { entries, .. } = body {
        if !entries.is_empty() {
            return format!("AppendEntries+{}", entries.len());
        }
    }
    let debug = format!("{body:?}");
    let name: String = debug
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    name
}

#[cfg(test)]
mod tests {
    //! Ported from Java's `ClusterViewTest`.
    use super::*;
    use crate::lab::{LabAction, LabScript, LabSession};

    const HEADER: &str =
        "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0";

    fn n(number: i64) -> NodeId {
        NodeId::new(number).unwrap()
    }

    fn t(ticks: i64) -> SimTime {
        SimTime::new(ticks).unwrap()
    }

    fn session() -> LabSession {
        LabSession::new(
            LabScript::parse(&format!("{HEADER}\nt=0 end"))
                .unwrap()
                .setup,
        )
        .unwrap()
    }

    fn entry(index: i64, command: &str, committed: bool) -> EntryView {
        EntryView {
            index,
            term: 1,
            command: command.into(),
            committed,
        }
    }

    #[test]
    fn statuses_follow_roles_and_crashes() {
        let mut session = session();
        session.advance_to(t(30)).unwrap();
        session.apply(LabAction::Crash(t(30), n(2))).unwrap();
        let view = session.view().unwrap();
        assert_eq!(Status::Leader, view.node(n(1)).unwrap().status);
        assert_eq!(Status::Down, view.node(n(2)).unwrap().status);
        assert_eq!(Status::Follower, view.node(n(3)).unwrap().status);
        assert_eq!(Some(n(1)), view.leader);
        assert!(view.node(n(9)).is_err());
    }

    #[test]
    fn a_crashed_leader_shows_no_lease() {
        // ADR-0024: a leader holds a lease once a majority heard it; down, the view shows none, whatever it held.
        let script = LabScript::parse(&format!("{HEADER} prevote=on lease=1100\nt=0 end")).unwrap();
        let mut session = LabSession::new(script.setup).unwrap();
        session.advance_to(t(60)).unwrap();
        let leader = session.cluster().current_leader().unwrap();
        assert!(session.view().unwrap().node(leader).unwrap().lease_end > 0);
        assert!(session.cluster().node(leader).unwrap().lease_end() > 0);
        session.apply(LabAction::Crash(t(60), leader)).unwrap();
        assert!(session.cluster().node(leader).unwrap().lease_end() > 0);
        assert_eq!(0, session.view().unwrap().node(leader).unwrap().lease_end);
    }

    #[test]
    fn logs_mark_committed_entries() {
        let mut session = session();
        session.advance_to(t(40)).unwrap();
        session
            .apply(LabAction::Command(t(40), n(1), "x=1".into()))
            .unwrap();
        let view = session.view().unwrap();
        let leader = view.node(n(1)).unwrap();
        assert_eq!(
            vec![entry(1, "noop", true), entry(2, "x=1", false)],
            leader.log
        );
        assert_eq!(1, leader.commit_index);
        assert_eq!(1, leader.applied);
        session.advance_to(t(44)).unwrap();
        let view = session.view().unwrap();
        let leader = view.node(n(1)).unwrap();
        assert_eq!(
            vec![entry(1, "noop", true), entry(2, "x=1", true)],
            leader.log
        );
        assert_eq!(2, leader.applied);
        assert_eq!(1, view.node(n(2)).unwrap().commit_index);
    }

    #[test]
    fn in_flight_messages_progress_along_their_links() {
        let mut session = session();
        session.advance_to(t(23)).unwrap();
        let votes = session.view().unwrap().in_flight;
        assert_eq!(8, votes.len());
        assert!(votes
            .iter()
            .all(|message| message.kind == "RequestVote" && message.progress == 0.0));
        assert_eq!(n(1), votes[0].source);
        session.advance_to(t(24)).unwrap();
        let midway: Vec<MessageView> = session
            .view()
            .unwrap()
            .in_flight
            .into_iter()
            .filter(|message| message.sent_at == t(23))
            .collect();
        assert_eq!(8, midway.len());
        assert!(midway.iter().all(|message| message.progress == 0.5));
        session.advance_to(t(40)).unwrap();
        session
            .apply(LabAction::Command(t(40), n(1), "x=1".into()))
            .unwrap();
        let kinds: Vec<String> = session
            .view()
            .unwrap()
            .in_flight
            .into_iter()
            .map(|m| m.kind)
            .collect();
        assert_eq!(vec!["AppendEntries+1"; 4], kinds);
        session.advance_to(t(42)).unwrap();
        assert!(session
            .view()
            .unwrap()
            .in_flight
            .iter()
            .all(|message| !message.kind.starts_with("AppendEntries+")));
    }

    #[test]
    fn partition_side_and_recent_events_follow_the_trace() {
        let mut session = session();
        session.advance_to(t(50)).unwrap();
        session
            .apply(LabAction::partition(t(50), &[n(2), n(1)]).unwrap())
            .unwrap();
        let view = session.view().unwrap();
        assert_eq!(vec![n(1), n(2)], view.partition_side);
        assert!(view.recent_events.len() <= RECENT_EVENTS);
        assert_eq!(
            trace_format::line(session.cluster().network().trace().last().unwrap()),
            *view.recent_events.last().unwrap()
        );
        session.apply(LabAction::Heal(t(50))).unwrap();
        assert!(session.view().unwrap().partition_side.is_empty());
        assert_eq!(
            "-",
            ClientView {
                id: n(6),
                reads: ReadMode::ReadIndex,
                home: None,
                window: 1,
                operations: Vec::new(),
                registers: false,
                session: 0,
                stopped: false,
            }
            .session_text()
        );
    }
}
