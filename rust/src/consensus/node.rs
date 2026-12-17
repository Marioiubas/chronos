//! One Raft server (ADR-0008, ADR-0009): leader election, log replication, commitment, and applying committed
//! entries, as Java's `RaftNode` does them, with PreVote (ADR-0012), CheckQuorum (ADR-0013), and clients on the
//! network with implicit sessions (ADR-0016), their reads at the leader, `LOCAL` or `READ_INDEX` (ADR-0018),
//! leadership transfer (ADR-0019), whole snapshots (ADR-0020), membership changes one server at a time with the
//! vote lease (ADR-0021), sessions with floors and reads at followers (ADR-0022), and registered sessions that expire
//! by the log's time (ADR-0023), a leader's lease for reads, timed by its own clock (ADR-0024), and one probe round
//! for many reads (ADR-0027). The methods keep the Java names and order so the two can be read side by side. Since
//! then the port also has joint consensus and catching up ahead, a bound on sessions, snapshots in chunks or anchored
//! (ADR-0034), serializable reads answered by any server from its own state (ADR-0035), reads held, or served by
//! ReadIndex, until a server has applied the index their client has seen (ADR-0036), and a disk (ADR-0038): every
//! durable change is also a write, durable at the sync it starts; persisting first, a server holds what it sends until
//! then, and answering early it halts at the two checks lost writes can reach.

use super::disk::{Disk, Image, Write};
use super::invariants::AppliedState;
use super::sessions::{Sessions, Verdict};
use super::snapshot::Snapshot;
use super::values::{
    apply_command, disk_restored, query_held, request_held, snapshot_note, transfer_note,
    AbortReason, AutoTransferRefusal, CatchUpRefusal, ChangeRefusal, LogEntry, LogPosition,
    Membership, MembershipChange, Raft, RaftBody, RaftConfig, RaftNote, RaftState, ReadMode,
    RequestId, Role, SnapshotEvent, TransferRefusal, NOOP, REGISTER,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, exact, state, Error, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub const ELECTION_TIMER: &str = "election";
/// When the writes a server made since its last sync become durable (ADR-0038); started only with a disk.
pub const SYNC_TIMER: &str = "sync";
pub const HEARTBEAT_TIMER: &str = "heartbeat";
/// A leader's CheckQuorum period; started only with CheckQuorum (ADR-0013).
pub const QUORUM_TIMER: &str = "quorum";
/// A leader's bound on one leadership transfer (ADR-0019).
pub const TRANSFER_TIMER: &str = "transfer";
/// How long a leader waits for a new server to make progress before aborting its addition (ADR-0021).
pub const CATCHUP_TIMER: &str = "catchup";
/// Catch-up rounds a new server gets before its addition is aborted (Ongaro 2014, §4.2.1).
pub const CATCHUP_ROUNDS: i32 = 10;
/// A follower's bound on one read-index request (ADR-0022).
pub const READ_INDEX_TIMER: &str = "readindex";
/// At most this many entries in one AppendEntries.
pub const MAX_ENTRIES_PER_MESSAGE: usize = 16;

type Context<'a> = NodeContext<'a, Raft>;

/// A pre-vote request, or a grant echoing it: the term is proposed, not held by anyone.
fn is_proposal(body: &RaftBody) -> bool {
    matches!(
        body,
        RaftBody::PreVote { .. } | RaftBody::PreVoteReply { granted: true, .. }
    )
}

/// A client's `READ_INDEX` query a leader holds (ADR-0018), or a follower's read-index request (ADR-0022): until it
/// commits an entry of its term, then until a majority echoes the probe round started for it.
#[derive(Debug, Clone)]
struct PendingRead {
    /// The client that asked, or for a follower's request the follower.
    client: NodeId,
    /// The query's number and key; unused for a follower's request.
    sequence: i64,
    key: String,
    /// A follower's request, which is answered with the read index; none for a client's query.
    forwarded: Option<RequestId>,
    /// The query's mode: a `LEASE` one is answered at once while the leader holds its lease (ADR-0024).
    mode: ReadMode,
    /// The index the query's client has seen, 0 when it does not track (ADR-0036).
    seen: i64,
    /// The probe round started for it; 0 until then.
    round: i64,
    /// The commit index when it was served (step 2 of Ongaro's §6.4).
    read_index: i64,
    /// The peers that echoed its round or a later one.
    confirmed: BTreeSet<NodeId>,
}

/// A query a follower serves (ADR-0022): waiting for a read-index request, in one, or granted and waiting until this
/// server has applied its read index.
#[derive(Debug, Clone)]
struct FollowerRead {
    client: NodeId,
    sequence: i64,
    key: String,
    read_index: i64,
    /// ADR-0036: a `SERIALIZABLE` query held until this server has applied what its client has seen, answered with
    /// this server's hint rather than its leader.
    serializable: bool,
}

/// One server's state: persistent (term, vote, log) and volatile (everything else, reset by a recovery).
#[derive(Debug)]
pub struct RaftNode {
    config: RaftConfig,
    servers: BTreeSet<NodeId>,
    bootstrap: Membership,
    // Persistent state.
    current_term: i64,
    voted_for: Option<NodeId>,
    /// The entries after the snapshot (all of them without one), at absolute indexes from the snapshot index + 1.
    log: Vec<LogEntry>,
    /// The latest snapshot, which replaces every entry up to its index; none until the first (ADR-0020).
    snapshot: Option<Rc<Snapshot>>,
    /// ADR-0038: the stable storage that holds the four fields above as a crash leaves them; none without a disk,
    /// when the fields themselves are what a crash keeps.
    disk: Option<Disk>,
    // Volatile state.
    role: Role,
    leader: Option<NodeId>,
    votes_received: BTreeSet<NodeId>,
    commit_index: i64,
    last_applied: i64,
    /// The membership this server follows and the index of its configuration entry (0 for the bootstrap one).
    membership: Membership,
    membership_index: i64,
    /// The commands executed since the snapshot (all of them without one), in order, and the key-value state the
    /// snapshot and they built (ADR-0018, ADR-0020).
    state_machine: Vec<String>,
    /// How many commands the snapshot had executed; 0 without one.
    snapshot_executed: i64,
    values: BTreeMap<String, String>,
    /// ADR-0016: the numbers each client's session has executed, part of the state machine, so that a retry with
    /// the same number is ignored; since ADR-0022 only numbers at or above the session's floor, every one below it
    /// counting as executed; since ADR-0023 registered sessions too, which can expire.
    sessions: Sessions,
    /// The last time this server heard from a leader, by its own clock.
    last_leader_contact: Option<SimTime>,
    // Leader state.
    next_index: BTreeMap<NodeId, i64>,
    match_index: BTreeMap<NodeId, i64>,
    /// ADR-0034: the highest index this leader sent each peer.
    sent_index: BTreeMap<NodeId, i64>,
    leader_since: Option<SimTime>,
    /// ADR-0033: when this leader last heard an AppendReply of its term from each server; cleared on election.
    last_reply: BTreeMap<NodeId, SimTime>,
    /// ADR-0034: the snapshot this leader sends each peer in chunks, and the records the peer holds of it.
    chunked_transfers: BTreeMap<NodeId, (Rc<Snapshot>, i64)>,
    /// ADR-0034: the most records of a chunked snapshot each peer has held since its match index last grew.
    held_records: BTreeMap<NodeId, i64>,
    /// ADR-0034: the first records of a snapshot this node receives in chunks; volatile, lost on a crash.
    partial_snapshot: Option<Snapshot>,
    /// CheckQuorum (ADR-0013): the servers that answered this leader since its last check.
    heard_since_check: BTreeSet<NodeId>,
    /// ADR-0018: `READ_INDEX` queries waiting for this leader's first commit in its term.
    awaiting_commit: Vec<PendingRead>,
    /// ADR-0018: `READ_INDEX` queries waiting for a majority to confirm their probe round.
    awaiting_confirmation: Vec<PendingRead>,
    /// ADR-0027: with batched reads, reads served while a round is outstanding, waiting for the next round; non-empty
    /// only while `awaiting_confirmation` is.
    awaiting_round: Vec<PendingRead>,
    /// ADR-0030: the most registered sessions open at once, over every incarnation; a measurement.
    peak_sessions: usize,
    /// ADR-0028: client writes held back until the write they name reaches this leader's log, keyed by that write's
    /// identity, each with its command.
    held_writes: BTreeMap<RequestId, (RequestId, String)>,
    /// The latest probe round this incarnation started; rounds only grow.
    probe_round: i64,
    /// ADR-0024: this leader's own reading when each round it may still need for its lease started. The lease fields
    /// describe the latest leadership only: becoming leader clears them, and once this server stops leading,
    /// [`Server::lease_end`] ignores them.
    round_starts: BTreeMap<i64, i64>,
    /// ADR-0024: the latest round each peer echoed in this leader's term.
    echoed_rounds: BTreeMap<NodeId, i64>,
    /// ADR-0024: the reading before which the latest majority's echo lets this leader read under its lease; 0 before
    /// any.
    lease_end: i64,
    /// ADR-0024: a leader that started a transfer holds no lease for the rest of its term.
    lease_given_up: bool,
    /// ADR-0019: the member this leader is handing its leadership to, while it does.
    transfer_target: Option<NodeId>,
    /// Whether the current transfer's `TimeoutNow` has gone out; it is sent once.
    timeout_now_sent: bool,
    /// ADR-0021: the membership change this leader is making, as started (its term and the change); none when none.
    pending_change: Option<(i64, MembershipChange)>,
    /// The servers a change is catching up, until its first configuration entry is appended: an addition's new
    /// server, or a joint change's new servers (ADR-0032); empty otherwise.
    learners: BTreeSet<NodeId>,
    /// ADR-0032: servers this leader catches up ahead of any change, with no rounds and no deadline.
    catching_up: BTreeSet<NodeId>,
    /// The learners' catch-up round, from 1, when it started, and the leader's last index then.
    round: i32,
    round_start: SimTime,
    round_target: i64,
    /// Whether the change may append its configuration entry: a removal at once, an addition once caught up.
    ready: bool,
    /// The index of the change's configuration entry once appended; 0 before.
    change_index: i64,
    /// ADR-0022: follower reads waiting for the next read-index request.
    read_queue: Vec<FollowerRead>,
    /// The follower reads of the outstanding read-index request, and its name; none when none is outstanding.
    read_batch: Vec<FollowerRead>,
    read_request: Option<RequestId>,
    /// Granted follower reads waiting until this server has applied their read index.
    reads_to_apply: Vec<FollowerRead>,
    /// ADR-0038 (Figure 3.1): what this server sent while it had unsynced writes, in order, until the sync. A cell, as
    /// Java's gated context, so that every send, even one from a method that only reads the server, can be held.
    outbox: RefCell<Vec<(NodeId, RaftBody)>>,
    /// ADR-0038: true once this server, answering before its writes were synced, met a state Raft rules out.
    halted: bool,
    last_observed: Option<RaftState>,
}

impl RaftNode {
    /// One of `servers`, starting from `bootstrap` (the initial members) with an existing durable log whose terms
    /// never decrease.
    pub fn new(
        config: RaftConfig,
        servers: &BTreeSet<NodeId>,
        bootstrap: Membership,
        initial_log: Vec<LogEntry>,
    ) -> Result<RaftNode> {
        if servers.is_empty() {
            return argument("Servers must be a non-empty set of distinct nodes");
        }
        if !bootstrap.members().is_subset(servers) {
            return argument(format!(
                "Bootstrap members {bootstrap} must be among the servers {}",
                super::values::Listed(&servers.iter().copied().collect::<Vec<_>>())
            ));
        }
        if initial_log
            .windows(2)
            .any(|pair| pair[1].term() < pair[0].term())
        {
            return argument("Log terms must never decrease");
        }
        let mut node = RaftNode {
            config,
            servers: servers.clone(),
            bootstrap: bootstrap.clone(),
            current_term: 0,
            voted_for: None,
            log: initial_log,
            snapshot: None,
            role: Role::Follower,
            leader: None,
            votes_received: BTreeSet::new(),
            commit_index: 0,
            last_applied: 0,
            membership: bootstrap,
            membership_index: 0,
            state_machine: Vec::new(),
            snapshot_executed: 0,
            values: BTreeMap::new(),
            sessions: Sessions::default(),
            last_leader_contact: None,
            next_index: BTreeMap::new(),
            match_index: BTreeMap::new(),
            sent_index: BTreeMap::new(),
            leader_since: None,
            last_reply: BTreeMap::new(),
            chunked_transfers: BTreeMap::new(),
            held_records: BTreeMap::new(),
            partial_snapshot: None,
            heard_since_check: BTreeSet::new(),
            awaiting_commit: Vec::new(),
            awaiting_confirmation: Vec::new(),
            awaiting_round: Vec::new(),
            held_writes: BTreeMap::new(),
            peak_sessions: 0,
            probe_round: 0,
            round_starts: BTreeMap::new(),
            echoed_rounds: BTreeMap::new(),
            lease_end: 0,
            lease_given_up: false,
            transfer_target: None,
            timeout_now_sent: false,
            pending_change: None,
            learners: BTreeSet::new(),
            catching_up: BTreeSet::new(),
            round: 0,
            round_start: SimTime::ZERO,
            round_target: 0,
            ready: false,
            change_index: 0,
            read_queue: Vec::new(),
            read_batch: Vec::new(),
            read_request: None,
            reads_to_apply: Vec::new(),
            outbox: RefCell::new(Vec::new()),
            halted: false,
            last_observed: None,
            disk: None,
        };
        node.load_membership();
        if node.config.disk_delay > 0 {
            node.disk = Some(Disk::new(node.image()));
        }
        Ok(node)
    }

    /// The current term, role, vote, and known leader.
    pub fn state(&self) -> RaftState {
        RaftState {
            term: self.current_term,
            role: self.role,
            voted_for: self.voted_for,
            leader: self.leader,
        }
    }

    pub fn log(&self) -> &[LogEntry] {
        &self.log
    }

    /// ADR-0038: the entries after the snapshot that this server's disk holds, as a crash now would leave them with no
    /// unsynced write kept; [`RaftNode::log`] without a disk.
    pub fn stored_log(&self) -> &[LogEntry] {
        match &self.disk {
            Some(disk) => &disk.synced().log,
            None => self.log(),
        }
    }

    /// ADR-0038: the snapshot index this server's disk holds, as [`RaftNode::stored_log`]; the snapshot index without
    /// a disk.
    pub fn stored_snapshot_index(&self) -> i64 {
        match &self.disk {
            Some(disk) => disk.synced().snapshot_index(),
            None => self.snapshot_index(),
        }
    }

    /// ADR-0038: how many of this server's writes are not durable yet; 0 without a disk.
    pub fn unsynced_writes(&self) -> usize {
        self.disk.as_ref().map_or(0, Disk::pending)
    }

    /// ADR-0038: how many messages wait for this server's next sync; 0 without a disk, or when it answers early.
    pub fn held_messages(&self) -> usize {
        self.outbox.borrow().len()
    }

    /// ADR-0038: whether this server halted on a state Raft rules out; only ever when it answers before it persists.
    pub fn halted(&self) -> bool {
        self.halted
    }

    /// The durable snapshot, if this server has taken or installed one (ADR-0020).
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_deref()
    }

    /// The index of the last entry the snapshot replaces; 0 without one.
    pub fn snapshot_index(&self) -> i64 {
        self.snapshot
            .as_ref()
            .map_or(0, |snapshot| snapshot.index())
    }

    pub fn last_index(&self) -> i64 {
        self.snapshot_index() + self.log.len() as i64
    }

    pub fn commit_index(&self) -> i64 {
        self.commit_index
    }

    pub fn applied_index(&self) -> i64 {
        self.last_applied
    }

    pub fn applied_commands(&self) -> &[String] {
        &self.state_machine
    }

    /// Commands executed in all, those the snapshot covers included.
    pub fn executed_count(&self) -> i64 {
        self.snapshot_executed + self.state_machine.len() as i64
    }

    pub fn values(&self) -> &BTreeMap<String, String> {
        &self.values
    }

    pub fn membership(&self) -> &Membership {
        &self.membership
    }

    /// ADR-0034: this server's state machine now, for the final-state check.
    pub fn applied_state(&self) -> AppliedState {
        AppliedState {
            values: self.values.clone(),
            sessions: self.sessions.executed(),
            floors: self.sessions.floors(),
            registered: self
                .sessions
                .registered()
                .expect("open sessions are valid snapshot records"),
            executed: self.executed_count(),
        }
    }

    /// The most numbers any session keeps (ADR-0022): with floors, about the client's window.
    pub fn largest_session(&self) -> usize {
        self.sessions.largest()
    }

    /// How many registered client sessions this server's state machine has open (ADR-0023).
    /// ADR-0024: the reading of this server's own clock before which it holds its lease as a leader; 0 when it leads
    /// without a lease bound, gave its lease up, or does not lead. A lease is volatile: a server that steps down,
    /// crashes, or recovers holds none until it leads again.
    pub fn lease_end(&self) -> i64 {
        if self.role == Role::Leader && !self.lease_given_up {
            self.lease_end
        } else {
            0
        }
    }

    pub fn live_sessions(&self) -> usize {
        self.sessions.live()
    }

    /// The most registered client sessions this server's state machine had open at once, in any of its incarnations
    /// (ADR-0030): a measurement, not state that a crash resets.
    pub fn peak_sessions(&self) -> usize {
        self.peak_sessions
    }

    /// The index of the configuration entry the membership comes from, the snapshot's, or 0 (ADR-0021).
    pub fn membership_index(&self) -> i64 {
        self.membership_index
    }

    pub fn on_start(&mut self, context: &mut Context<'_>) -> Result<()> {
        if !self.servers.contains(&context.self_id()) {
            return state(format!(
                "{} is not one of the servers {}",
                context.self_id(),
                super::values::Listed(&self.servers.iter().copied().collect::<Vec<_>>())
            ));
        }
        self.reset_election_timer(context)?;
        self.observe(context);
        Ok(())
    }

    /// Keeps term, vote, log, and snapshot (with a disk, those its disk holds: ADR-0038); resets every volatile field,
    /// then starts as a follower. A halted server stays stopped for the rest of the run.
    pub fn on_recover(&mut self, context: &mut Context<'_>) -> Result<()> {
        if self.halted {
            return Ok(());
        }
        let outcome = self.recover(context);
        self.guarded(context, outcome)
    }

    fn recover(&mut self, context: &mut Context<'_>) -> Result<()> {
        self.outbox.borrow_mut().clear(); // ADR-0038: what waited for a sync was never sent
        if self.disk.is_some() {
            self.restore(context)?;
        }
        self.role = Role::Follower;
        self.votes_received.clear();
        self.leader = None;
        self.last_leader_contact = if self.config.lease_bound > 0 {
            Some(context.now()?)
        } else {
            None
        };
        self.load_snapshot_state();
        self.next_index.clear();
        self.match_index.clear();
        self.heard_since_check.clear();
        self.awaiting_commit.clear();
        self.awaiting_confirmation.clear();
        self.awaiting_round.clear();
        self.held_writes.clear();
        self.probe_round = 0;
        self.transfer_target = None;
        self.clear_change();
        self.catching_up.clear();
        self.read_queue.clear();
        self.read_batch.clear();
        self.read_request = None;
        self.reads_to_apply.clear();
        self.partial_snapshot = None; // ADR-0034: no server loads a partly received snapshot
        self.last_observed = None;
        self.on_start(context)?;
        if let Some(snapshot) = &self.snapshot {
            context.observe(snapshot_note(
                SnapshotEvent::Restored,
                snapshot.index(),
                snapshot.term(),
            )?);
        }
        Ok(())
    }

    pub fn on_timer(&mut self, context: &mut Context<'_>, timer: &str) -> Result<()> {
        if self.halted {
            return Ok(());
        }
        let outcome = self.timer(context, timer);
        self.guarded(context, outcome)
    }

    fn timer(&mut self, context: &mut Context<'_>, timer: &str) -> Result<()> {
        match timer {
            ELECTION_TIMER => {
                if self.role == Role::Leader || !self.stands(context) {
                    return state(format!(
                        "Election timer fired on a {} that {}",
                        self.role,
                        if self.stands(context) {
                            "leads"
                        } else {
                            "may not stand"
                        }
                    ));
                }
                if self.config.pre_vote {
                    self.start_pre_vote(context)?;
                } else {
                    self.start_election(context, false)?;
                }
            }
            HEARTBEAT_TIMER => {
                if self.role != Role::Leader {
                    return state(format!("Heartbeat timer fired on a {}", self.role));
                }
                self.replicate_to_all(context)?;
                context.start_timer(HEARTBEAT_TIMER, self.config.heartbeat_interval)?;
            }
            QUORUM_TIMER => {
                if self.role != Role::Leader {
                    return state(format!("Quorum timer fired on a {}", self.role));
                }
                self.check_quorum(context)?;
            }
            TRANSFER_TIMER => {
                let Some(target) = self.transfer_target.filter(|_| self.role == Role::Leader)
                else {
                    return state(format!(
                        "Transfer timer fired on a {} not transferring",
                        self.role
                    ));
                };
                context.observe(transfer_note(self.current_term, target, false)?);
                self.transfer_target = None;
            }
            CATCHUP_TIMER => {
                if self.role != Role::Leader || self.learners.is_empty() || self.ready {
                    return state(format!(
                        "Catch-up timer fired on a {} catching no server up",
                        self.role
                    ));
                }
                self.abort_change(context, AbortReason::Timeout)?;
            }
            READ_INDEX_TIMER => {
                if self.read_request.is_none() {
                    return state("Read-index timer fired with no request outstanding");
                }
                self.give_up_read_index(context)?;
            }
            SYNC_TIMER => {
                if !self.disk.as_ref().is_some_and(Disk::dirty) {
                    return state("Sync timer fired with nothing to sync");
                }
                self.sync(context)?;
            }
            _ => return argument(format!("Unknown timer {timer}")),
        }
        self.observe(context);
        Ok(())
    }

    pub fn on_message(
        &mut self,
        context: &mut Context<'_>,
        message: &Message<RaftBody>,
    ) -> Result<()> {
        if self.halted {
            return Ok(());
        }
        let outcome = self.receive(context, message);
        self.guarded(context, outcome)
    }

    fn receive(&mut self, context: &mut Context<'_>, message: &Message<RaftBody>) -> Result<()> {
        let body = message.body();
        let sender = message.source();
        match body {
            RaftBody::ClientRequest {
                sequence,
                command,
                floor,
                session,
                after,
                seen,
            } => {
                let request = RequestId::naming(sender, *sequence, *floor, *session, *after)?
                    .seeing(*seen)?;
                return self.on_client_request(context, request, command);
            }
            RaftBody::ClientQuery {
                sequence,
                key,
                mode,
                seen,
            } => {
                return self.on_client_query(context, sender, *sequence, key, *mode, *seen);
            }
            RaftBody::RegisterClient { sequence } => {
                return self.on_register_client(context, sender, *sequence);
            }
            RaftBody::ClientCommand { .. }
            | RaftBody::TransferLeadership { .. }
            | RaftBody::Change(_)
            | RaftBody::CatchUp { .. }
            | RaftBody::AutoTransfer
            | RaftBody::ClientReply { .. }
            | RaftBody::RegisterReply { .. }
            | RaftBody::QueryReply { .. } => {
                return argument(format!("Not a Raft message: {body}"));
            }
            _ => {}
        }
        if !self.servers.contains(&sender) {
            return argument(format!("Message from {sender}, which is not a server"));
        }
        // The vote lease (ADR-0021; Ongaro 2014, §4.2.3): while this server hears from a leader, it neither adopts
        // a candidate's term nor grants its vote, unless a transfer started the election.
        if self.config.vote_lease || self.config.lease_bound > 0 {
            if let RaftBody::RequestVote {
                transfer: false, ..
            } = body
            {
                if self.hears_from_leader(context)? {
                    let reply = RaftBody::VoteReply {
                        term: self.current_term,
                        granted: false,
                    };
                    return self.send(context, sender, reply);
                }
            }
        }
        // Any newer term: adopt it, forget the old vote, and follow. A pre-vote request proposes a term nobody holds
        // yet, and a grant echoes it, so neither counts.
        if body.term() > self.current_term && !is_proposal(body) {
            self.current_term = body.term();
            self.voted_for = None;
            let term = self.current_term;
            self.write(context, || Write::TermAndVote { term, vote: None })?;
            self.step_down(context, None)?;
        }
        match body {
            RaftBody::RequestVote {
                term,
                last_log_index,
                last_log_term,
                ..
            } => self.on_request_vote(
                context,
                sender,
                *term,
                LogPosition::new(*last_log_index, *last_log_term)?,
            )?,
            RaftBody::VoteReply { term, granted } => {
                self.on_vote_reply(context, sender, *term, *granted)?
            }
            RaftBody::PreVote {
                term,
                last_log_index,
                last_log_term,
            } => self.on_pre_vote(
                context,
                sender,
                *term,
                LogPosition::new(*last_log_index, *last_log_term)?,
            )?,
            RaftBody::PreVoteReply { term, .. } => {
                self.on_pre_vote_reply(context, sender, *term)?
            }
            RaftBody::AppendEntries {
                term,
                prev_log_index,
                prev_log_term,
                entries,
                leader_commit,
                probe,
            } => self.on_append_entries(
                context,
                sender,
                *term,
                *prev_log_index,
                *prev_log_term,
                entries,
                *leader_commit,
                *probe,
            )?,
            RaftBody::AppendReply {
                term,
                success,
                match_index,
                probe,
            } => self.on_append_reply(context, sender, *term, *success, *match_index, *probe)?,
            RaftBody::TimeoutNow { term } => self.on_timeout_now(context, *term)?,
            RaftBody::InstallSnapshot {
                term,
                snapshot,
                offset,
                done,
            } => self.on_install_snapshot(context, sender, *term, snapshot, *offset, *done)?,
            RaftBody::SnapshotReply {
                term,
                index,
                received,
            } => self.on_snapshot_reply(context, sender, *term, *index, *received)?,
            RaftBody::ReadIndex { term, read } => {
                self.on_read_index(context, sender, *term, *read)?
            }
            RaftBody::ReadIndexReply {
                read,
                granted,
                read_index,
                ..
            } => self.on_read_index_reply(context, *read, *granted, *read_index)?,
            RaftBody::ClientCommand { .. }
            | RaftBody::TransferLeadership { .. }
            | RaftBody::Change(_)
            | RaftBody::CatchUp { .. }
            | RaftBody::AutoTransfer
            | RaftBody::ClientRequest { .. }
            | RaftBody::ClientReply { .. }
            | RaftBody::RegisterClient { .. }
            | RaftBody::RegisterReply { .. }
            | RaftBody::ClientQuery { .. }
            | RaftBody::QueryReply { .. } => unreachable!("client messages are handled above"),
        }
        self.observe(context);
        Ok(())
    }

    /// A client command handed to this server as input (ADR-0009): a leader that accepts clients appends and
    /// replicates it; anyone else refuses it visibly, naming its hint. A transfer request (ADR-0019) starts a
    /// transfer.
    pub fn on_input(&mut self, context: &mut Context<'_>, input: &RaftBody) -> Result<()> {
        if self.halted {
            return Ok(());
        }
        let outcome = self.input(context, input);
        self.guarded(context, outcome)
    }

    fn input(&mut self, context: &mut Context<'_>, input: &RaftBody) -> Result<()> {
        match input {
            RaftBody::ClientCommand { command } => {
                if !self.accepts_clients() {
                    context.observe(RaftNote::CommandRejected {
                        command: command.clone(),
                        leader_hint: self.hint(),
                    });
                    return Ok(());
                }
                self.append_command(context, command, None)?;
                self.replicate_to_all(context)
            }
            RaftBody::TransferLeadership { target } => self.start_transfer(context, *target),
            RaftBody::Change(change) => self.start_change(context, change.clone()),
            RaftBody::CatchUp { server } => self.start_catch_up(context, *server),
            RaftBody::AutoTransfer => self.start_auto_transfer(context),
            _ => argument(format!(
                "Not a client command, a transfer, a membership change, or a catch-up: {input}"
            )),
        }
    }

    /// ADR-0019: a leader takes client operations only while it is not transferring.
    fn accepts_clients(&self) -> bool {
        self.role == Role::Leader && self.transfer_target.is_none()
    }

    /// Where a refused client should go: the transfer target while transferring, else the known leader.
    fn hint(&self) -> Option<NodeId> {
        self.transfer_target.or(self.leader)
    }

    /// ADR-0019: a leader not already transferring hands its leadership to another member. It stops accepting
    /// client operations, and tells the target to time out once it is caught up; the transfer timer bounds the
    /// wait. Membership changes (ADR-0021), which also make a leader busy, come later (ADR-0041).
    fn start_transfer(&mut self, context: &mut Context<'_>, target: NodeId) -> Result<()> {
        if !self.servers.contains(&target) {
            return argument(format!("Transfer to {target}, which is not a server"));
        }
        let refusal = if self.role != Role::Leader {
            Some(TransferRefusal::NotLeader)
        } else if self.transfer_busy() {
            Some(TransferRefusal::Busy)
        } else if target == context.self_id() {
            Some(TransferRefusal::SelfTarget)
        } else if !self.membership.contains(target) {
            Some(TransferRefusal::NotMember)
        } else {
            None
        };
        if let Some(reason) = refusal {
            context.observe(RaftNote::TransferRejected { target, reason });
            return Ok(());
        }
        self.transfer_target = Some(target);
        self.refuse_held_writes(context, Some(target))?;
        self.timeout_now_sent = false;
        self.lease_given_up = true; // §6.4.1: the target's election is exempt from the vote lease (ADR-0024)
        context.observe(transfer_note(self.current_term, target, true)?);
        context.start_timer(TRANSFER_TIMER, self.config.election_timeout_min)?;
        if self.match_index[&target] < self.last_index() {
            self.send_append_entries(context, target)?; // its reply hands over once it shows the target caught up
        }
        self.hand_over_if_caught_up(context)
    }

    /// ADR-0033: a leader that may transfer chooses its target once, now (`most_caught_up_member`), and transfers
    /// to it as to a named target; with no member to choose it refuses.
    fn start_auto_transfer(&mut self, context: &mut Context<'_>) -> Result<()> {
        if self.role != Role::Leader || self.transfer_busy() {
            let reason = if self.role != Role::Leader {
                AutoTransferRefusal::NotLeader
            } else {
                AutoTransferRefusal::Busy
            };
            context.observe(RaftNote::AutoTransferRejected { reason });
            return Ok(());
        }
        match self.most_caught_up_member(context)? {
            Some(target) => self.start_transfer(context, target),
            None => {
                context.observe(RaftNote::AutoTransferRejected {
                    reason: AutoTransferRefusal::NoTarget,
                });
                Ok(())
            }
        }
    }

    /// ADR-0033 (Ongaro 2014, §3.10: "one of its available followers"): among the members of this leader's
    /// membership other than itself that it heard from within the minimum election timeout, the one with the
    /// highest match index; ties go to the first after this leader in server order, wrapping around. Learners
    /// are not members, so none is chosen. `None` when no member qualifies.
    fn most_caught_up_member(&self, context: &Context<'_>) -> Result<Option<NodeId>> {
        let me = context.self_id();
        let members = self.membership.members();
        let order = members
            .range(me..)
            .chain(members.range(..me))
            .copied()
            .collect::<Vec<_>>();
        let mut best: Option<NodeId> = None;
        for member in order {
            if member == me || !self.heard_from_lately(context, member)? {
                continue;
            }
            if best.is_none_or(|b| self.match_index[&member] > self.match_index[&b]) {
                best = Some(member);
            }
        }
        Ok(best)
    }

    /// ADR-0033: this leader received an AppendReply of its term from `member` within the minimum election timeout,
    /// or has led for less than that and heard nothing from it yet.
    fn heard_from_lately(&self, context: &Context<'_>, member: NodeId) -> Result<bool> {
        let since = self
            .leader_since
            .map_or_else(|| state("A leader without its start"), Ok)?;
        let heard = self.last_reply.get(&member).copied().unwrap_or(since);
        Ok(context.now()?.ticks() as i64 - (heard.ticks() as i64)
            < self.config.election_timeout_min)
    }

    /// A leader already transferring or changing the membership (ADR-0021) accepts no transfer; a joint
    /// configuration, or an uncommitted configuration entry of its own term, is a change in progress too (ADR-0032).
    fn transfer_busy(&self) -> bool {
        self.transfer_target.is_some()
            || self.pending_change.is_some()
            || self.membership.is_joint()
            || self.own_configuration_uncommitted()
    }

    /// ADR-0021: a leader with no change or transfer in progress, and in its own simple membership (ADR-0032), with
    /// no configuration entry of its own uncommitted, starts a change that changes the membership, unless it would
    /// remove the last member. An addition first catches the new server up from the first entry (or the snapshot),
    /// in rounds, and a joint change all its new servers together (ADR-0032); a server caught up ahead keeps its
    /// progress. A removal, or a joint change that adds no server, is ready at once.
    fn start_change(
        &mut self,
        context: &mut Context<'_>,
        requested: MembershipChange,
    ) -> Result<()> {
        for server in requested.named() {
            if !self.servers.contains(&server) {
                return argument(format!(
                    "Membership change for {server}, which is not a server"
                ));
            }
        }
        let refusal = if self.role != Role::Leader {
            Some(ChangeRefusal::NotLeader)
        } else if self.pending_change.is_some()
            || self.transfer_target.is_some()
            || !self.membership.contains(context.self_id())
            || self.membership.is_joint()
            || self.own_configuration_uncommitted()
        {
            Some(ChangeRefusal::Busy)
        } else if !requested.changes(&self.membership) {
            Some(ChangeRefusal::NoChange)
        } else if matches!(requested, MembershipChange::RemoveServer(_))
            && self.membership.size() == 1
        {
            Some(ChangeRefusal::LastMember)
        } else {
            None
        };
        if let Some(reason) = refusal {
            context.observe(RaftNote::MembershipChangeRejected {
                change: requested,
                reason,
            });
            return Ok(());
        }
        let added: Vec<NodeId> = match &requested {
            MembershipChange::AddServer(server) => vec![*server],
            MembershipChange::RemoveServer(_) => Vec::new(),
            MembershipChange::JointChange(target) => target
                .incoming()
                .iter()
                .copied()
                .filter(|server| !self.membership.contains(*server))
                .collect(),
        };
        context.observe(RaftNote::MembershipChangeStarted {
            term: self.current_term,
            change: requested.clone(),
        });
        self.pending_change = Some((self.current_term, requested));
        if added.is_empty() {
            // A removal, or a joint change that adds no server: ready at once.
            self.ready = true;
            if self.append_configuration_if_ready(context)? {
                self.replicate_to_all(context)?;
            }
            return Ok(());
        }
        for &server in &added {
            self.learners.insert(server);
            if !self.catching_up.contains(&server) {
                self.next_index.insert(server, 1); // the leader cannot know its log, so it starts from the beginning
                self.match_index.insert(server, 0);
            }
        }
        self.round = 1;
        self.round_start = context.now()?;
        self.round_target = self.last_index();
        context.start_timer(CATCHUP_TIMER, self.config.election_timeout_min)?;
        for &server in &added {
            self.send_append_entries(context, server)?;
        }
        let last = self.last_index();
        self.catch_up(context, false)?; // a server caught up ahead may hold the round's target already
        if self.last_index() > last {
            self.replicate_to_all(context)?;
        }
        Ok(())
    }

    /// ADR-0032: a leader catches a server that is neither a member nor replicated to up ahead of any change, as a
    /// learner that counts in no majority; it stops when it stops leading.
    fn start_catch_up(&mut self, context: &mut Context<'_>, server: NodeId) -> Result<()> {
        if !self.servers.contains(&server) {
            return argument(format!("Catch-up of {server}, which is not a server"));
        }
        let refusal = if self.role != Role::Leader {
            Some(CatchUpRefusal::NotLeader)
        } else if server == context.self_id()
            || self.membership.contains(server)
            || self.next_index.contains_key(&server)
        {
            Some(CatchUpRefusal::NoChange)
        } else {
            None
        };
        if let Some(reason) = refusal {
            context.observe(RaftNote::CatchUpRejected { server, reason });
            return Ok(());
        }
        self.catching_up.insert(server);
        self.next_index.insert(server, 1);
        self.match_index.insert(server, 0);
        context.observe(RaftNote::CatchUpStarted {
            term: self.current_term,
            server,
        });
        self.send_append_entries(context, server)
    }

    /// ADR-0032 (§4.3, p. 45): this leader's own configuration entry is not committed yet, so its change is in
    /// progress.
    fn own_configuration_uncommitted(&self) -> bool {
        self.membership_index > self.commit_index
            && self
                .term_at(self.membership_index)
                .is_ok_and(|term| term == self.current_term)
    }

    /// The least any learner of the change in progress holds; only while it has learners.
    fn slowest_learner(&self) -> i64 {
        self.learners
            .iter()
            .map(|learner| self.match_index[learner])
            .min()
            .expect("only while the change has learners")
    }

    /// §4.2.1: the learners' progress restarts the catch-up timer: the slowest one's, when a joint change has several
    /// (ADR-0032). A round ends once every learner holds the leader's last index from the round's start: within the
    /// minimum election timeout, the change is ready; otherwise the next round starts, unless this was the last,
    /// which aborts the change.
    fn catch_up(&mut self, context: &mut Context<'_>, progressed: bool) -> Result<()> {
        if self.ready {
            return Ok(()); // caught up; the configuration entry waits for a commit in this term
        }
        if progressed {
            context.start_timer(CATCHUP_TIMER, self.config.election_timeout_min)?;
        }
        while !self.learners.is_empty()
            && !self.ready
            && self.slowest_learner() >= self.round_target
        {
            let elapsed = context.now()?.ticks() - self.round_start.ticks();
            if elapsed < self.config.election_timeout_min as u64 {
                self.ready = true;
                context.cancel_timer(CATCHUP_TIMER)?;
                self.append_configuration_if_ready(context)?;
            } else if self.round == CATCHUP_ROUNDS {
                self.abort_change(context, AbortReason::Timeout)?;
            } else {
                self.round += 1;
                self.round_start = context.now()?;
                self.round_target = self.last_index();
            }
        }
        Ok(())
    }

    /// Appends the change's configuration entry once the change is ready and an entry of this term has committed
    /// (Ongaro, raft-dev, 10 July 2015). The previous configuration entry is then committed too. A removed server gets
    /// no more entries. Returns whether it appended.
    fn append_configuration_if_ready(&mut self, context: &mut Context<'_>) -> Result<bool> {
        let Some((_, change)) = self.pending_change.clone() else {
            return Ok(false);
        };
        if !self.ready
            || self.change_index != 0
            || self.term_at(self.commit_index)? != self.current_term
        {
            return Ok(false);
        }
        if self.membership_index > self.commit_index {
            return state(format!(
                "Configuration entry {} is not committed at {}",
                self.membership_index, self.commit_index
            ));
        }
        let next = change.apply_to(&self.membership)?;
        if let MembershipChange::RemoveServer(removed) = change {
            if removed != context.self_id() {
                self.forget(removed);
            }
        }
        self.learners.clear(); // an added server is a member from now on
        for member in next.members() {
            self.catching_up.remove(&member);
        }
        self.change_index = self.last_index() + 1;
        let entry = LogEntry::configuration(self.current_term, next)?;
        self.append_as_leader(context, entry)?;
        Ok(true)
    }

    /// Ends the change in progress without committing it; its learners are no longer replicated to, except those
    /// caught up ahead (ADR-0032).
    fn abort_change(&mut self, context: &mut Context<'_>, reason: AbortReason) -> Result<()> {
        let (term, change) = self
            .pending_change
            .clone()
            .expect("only a change in progress is aborted");
        context.observe(RaftNote::MembershipChangeAborted {
            term,
            change,
            reason,
        });
        context.cancel_timer(CATCHUP_TIMER)?;
        for learner in std::mem::take(&mut self.learners) {
            if !self.catching_up.contains(&learner) {
                self.forget(learner); // one caught up ahead stays a learner (ADR-0032)
            }
        }
        self.clear_change();
        Ok(())
    }

    /// A server this leader no longer replicates to.
    fn forget(&mut self, server: NodeId) {
        self.next_index.remove(&server);
        self.match_index.remove(&server);
        self.sent_index.remove(&server);
        self.chunked_transfers.remove(&server);
        self.held_records.remove(&server);
    }

    /// ADR-0032 (§4.3): once C_old,new has committed, together with an entry of this leader's term, the leader
    /// appends C_new, whether it started the change or inherited it; the change it is making then ends with C_new.
    /// Servers only in C_old get no more entries.
    fn leave_joint_configuration(&mut self, context: &mut Context<'_>) -> Result<()> {
        let next = self.membership.leaving()?;
        let outgoing: Vec<NodeId> = self.membership.outgoing().iter().copied().collect();
        for server in outgoing {
            if !next.contains(server) && server != context.self_id() {
                self.forget(server);
            }
        }
        if self.pending_change.is_some() {
            self.change_index = self.last_index() + 1;
        }
        let entry = LogEntry::configuration(self.current_term, next)?;
        self.append_as_leader(context, entry)
    }

    fn clear_change(&mut self) {
        self.pending_change = None;
        self.learners.clear();
        self.ready = false;
        self.change_index = 0;
    }

    /// Step 3 of §3.10: once the target stores this leader's whole log, tell it to time out, once.
    fn hand_over_if_caught_up(&mut self, context: &mut Context<'_>) -> Result<()> {
        let target = self
            .transfer_target
            .expect("only a transferring leader hands over");
        if !self.timeout_now_sent && self.match_index[&target] == self.last_index() {
            self.timeout_now_sent = true;
            let body = RaftBody::TimeoutNow {
                term: self.current_term,
            };
            self.send(context, target, body)?;
        }
        Ok(())
    }

    /// ADR-0019: the target of a transfer starts an election at once, exempt from the vote lease and PreVote. A
    /// request from an earlier term is stale, and a node that may not stand ignores it. In its own term this node
    /// can only be a follower or a pre-candidate, so anything else fails.
    fn on_timeout_now(&mut self, context: &mut Context<'_>, term: i64) -> Result<()> {
        if term < self.current_term || !self.stands(context) {
            return Ok(());
        }
        if matches!(self.role, Role::Leader | Role::Candidate) {
            return state(format!(
                "A {} of term {} was told to time out",
                self.role, self.current_term
            ));
        }
        self.start_election(context, true)
    }

    /// ADR-0016: a leader appends the request; anyone else answers with its leader hint.
    fn on_client_request(
        &mut self,
        context: &mut Context<'_>,
        request: RequestId,
        command: &str,
    ) -> Result<()> {
        let client = request.client();
        if self.servers.contains(&client) {
            return argument(format!("Client request from server {client}"));
        }
        if !self.accepts_clients() {
            let reply = RaftBody::ClientReply {
                sequence: request.sequence(),
                applied: false,
                leader_hint: self.hint(),
                expired: false,
                index: 0,
            };
            return self.send(context, client, reply);
        }
        if let Some(predecessor) = request.predecessor() {
            if !self.holds(predecessor) {
                // A newer copy replaces an older one.
                self.held_writes
                    .insert(predecessor, (request, command.to_string()));
                context.observe(request_held(request)?);
                return Ok(());
            }
        }
        self.append_command(context, command, Some(request))?;
        let mut released = request.identity();
        while let Some((next, next_command)) = self.held_writes.remove(&released) {
            self.append_command(context, &next_command, Some(next))?;
            released = next.identity();
        }
        self.replicate_to_all(context)
    }

    /// ADR-0028: whether this server has the request: an entry for it in its log after the snapshot, in any term,
    /// committed or not; or a record in its state machine, which covers the snapshot.
    fn holds(&self, request: RequestId) -> bool {
        self.log
            .iter()
            .any(|entry| entry.request().is_some_and(|own| own.identity() == request))
            || self.sessions.done(request)
    }

    /// ADR-0028: refuses every write this leader holds, with `hint`, in key order.
    fn refuse_held_writes(
        &mut self,
        context: &mut Context<'_>,
        hint: Option<NodeId>,
    ) -> Result<()> {
        for (_, (held, _)) in std::mem::take(&mut self.held_writes) {
            let reply = RaftBody::ClientReply {
                sequence: held.sequence(),
                applied: false,
                leader_hint: hint,
                expired: false,
                index: 0,
            };
            self.send(context, held.client(), reply)?;
        }
        Ok(())
    }

    /// ADR-0023 (Figure 6.1): a leader appends the registration; anyone else refuses with its hint.
    fn on_register_client(
        &mut self,
        context: &mut Context<'_>,
        client: NodeId,
        sequence: i64,
    ) -> Result<()> {
        if self.servers.contains(&client) {
            return argument(format!("Registration from server {client}"));
        }
        if !self.accepts_clients() {
            let reply = RaftBody::RegisterReply {
                sequence,
                session: 0,
                leader_hint: self.hint(),
            };
            return self.send(context, client, reply);
        }
        let request = RequestId::new(client, sequence)?;
        self.append_command(context, REGISTER, Some(request))?;
        self.replicate_to_all(context)
    }

    /// ADR-0018: a non-leader refuses with its hint, unless it serves a follower read (ADR-0022). A leader answers a
    /// `LOCAL` query at once; it holds a `READ_INDEX` or `FOLLOWER` one until it has committed an entry of its term
    /// (step 1 of Ongaro's §6.4) and a majority has confirmed a probe round started for it (steps 2-3).
    fn on_client_query(
        &mut self,
        context: &mut Context<'_>,
        client: NodeId,
        sequence: i64,
        key: &str,
        mode: ReadMode,
        seen: Option<i64>,
    ) -> Result<()> {
        if self.servers.contains(&client) {
            return argument(format!("Client query from server {client}"));
        }
        let seen = seen.unwrap_or(0);
        if mode == ReadMode::Serializable {
            if self.last_applied >= seen {
                // ADR-0035: any server answers at once from its own state, whatever its role, with its hint.
                let reply = RaftBody::QueryReply {
                    sequence,
                    answered: true,
                    value: self.values.get(key).cloned(),
                    index: self.last_applied,
                    leader_hint: self.hint(),
                    lease: false,
                };
                return self.send(context, client, reply);
            }
            // ADR-0036: a follower read whose index the client named; answer_applied_reads answers it.
            self.reads_to_apply.push(FollowerRead {
                client,
                sequence,
                key: key.to_string(),
                read_index: seen,
                serializable: true,
            });
            context.observe(query_held(client, sequence, mode, seen, self.last_applied)?);
            return Ok(());
        }
        if mode == ReadMode::Follower && self.role != Role::Leader {
            return self.serve_at_follower(context, client, sequence, key);
        }
        if !self.accepts_clients() {
            let reply = RaftBody::QueryReply {
                sequence,
                answered: false,
                value: None,
                index: 0,
                leader_hint: self.hint(),
                lease: false,
            };
            return self.send(context, client, reply);
        }
        let read = PendingRead {
            client,
            sequence,
            key: key.to_string(),
            forwarded: None,
            mode,
            seen,
            round: 0,
            read_index: 0,
            confirmed: BTreeSet::new(),
        };
        if mode == ReadMode::Local && self.last_applied >= seen {
            return self.answer(context, &read);
        }
        if mode == ReadMode::Local {
            // ADR-0036: this leader has applied less than its client has seen, so it confirms its leadership first.
            context.observe(query_held(client, sequence, mode, seen, self.last_applied)?);
        }
        if self.term_at(self.commit_index)? != self.current_term {
            self.awaiting_commit.push(read);
            Ok(())
        } else {
            self.serve(context, vec![read])
        }
    }

    /// After a commit in this term: a `LEASE` query is answered at once while this leader holds its lease
    /// (ADR-0024) and has applied the index its client has seen (ADR-0036); every other read has its index fixed now
    /// (step 2) and waits for a round, the next one when batched (ADR-0027).
    fn serve(&mut self, context: &mut Context<'_>, reads: Vec<PendingRead>) -> Result<()> {
        let mut probed = Vec::new();
        for mut read in reads {
            if read.forwarded.is_none()
                && read.mode == ReadMode::Lease
                && self.holds_lease(context)?
            {
                if self.last_applied >= read.seen {
                    self.answer_with(context, &read, true)?;
                    continue;
                }
                context.observe(query_held(
                    read.client,
                    read.sequence,
                    read.mode,
                    read.seen,
                    self.last_applied,
                )?);
            }
            read.read_index = self.commit_index;
            probed.push(read);
        }
        if probed.is_empty() {
            Ok(())
        } else {
            self.probe_or_queue(context, probed)
        }
    }

    /// ADR-0027: with read batching, reads served while a round is outstanding wait for the next one. The outstanding
    /// round is first judged again against the current membership, which may have shrunk since its last echo, to this
    /// leader alone at the extreme; the reads wait only if it is still outstanding. Without batching every read starts
    /// a round of its own, as before.
    fn probe_or_queue(&mut self, context: &mut Context<'_>, reads: Vec<PendingRead>) -> Result<()> {
        if self.config.batch_reads && !self.awaiting_confirmation.is_empty() {
            let me = context.self_id();
            self.confirm_reads(context, me, 0)?;
            if !self.awaiting_confirmation.is_empty() {
                self.awaiting_round.extend(reads);
                return Ok(());
            }
        }
        self.start_probe(context, reads)
    }

    /// Whether this leader may answer a lease read now: its lease, which it has not given up, still runs.
    fn holds_lease(&self, context: &Context<'_>) -> Result<bool> {
        Ok(ticks(context.now()?)? < self.lease_end())
    }

    /// ADR-0024: each broadcast starts a round at this leader's own reading.
    fn start_lease_round(&mut self, context: &Context<'_>) -> Result<()> {
        self.probe_round += 1;
        self.round_starts
            .insert(self.probe_round, ticks(context.now()?)?);
        self.extend_lease(context);
        Ok(())
    }

    /// Figure 6.3: the lease runs for [`RaftConfig::lease_ticks`] from the start of the latest round a majority
    /// echoed, this leader counting with its newest round; starts before it are no longer needed. An echoed round
    /// whose start is gone extends nothing, so the lease never shrinks.
    fn extend_lease(&mut self, context: &Context<'_>) {
        let mut rounds: BTreeSet<i64> = self.echoed_rounds.values().copied().collect();
        rounds.insert(self.probe_round);
        for round in rounds.into_iter().rev() {
            let mut echoed = BTreeSet::from([context.self_id()]);
            for (peer, latest) in &self.echoed_rounds {
                if *latest >= round {
                    echoed.insert(*peer);
                }
            }
            if self.membership.is_majority(&echoed) {
                if let Some(start) = self.round_starts.get(&round).copied() {
                    self.lease_end = start + self.config.lease_ticks();
                    self.round_starts = self.round_starts.split_off(&round);
                }
                return;
            }
        }
    }

    /// A new leader starts without a lease: nothing echoed, nothing given up.
    fn clear_lease(&mut self) {
        self.round_starts.clear();
        self.echoed_rounds.clear();
        self.lease_end = 0;
        self.lease_given_up = false;
    }

    /// Step 3: start a new round for these reads and send it to every peer.
    fn start_probe(&mut self, context: &mut Context<'_>, reads: Vec<PendingRead>) -> Result<()> {
        self.probe_round += 1;
        for mut read in reads {
            read.round = self.probe_round;
            self.awaiting_confirmation.push(read);
        }
        let me = context.self_id();
        self.confirm_reads(context, me, 0)?; // answers at once when this leader alone is a majority
        if !self.awaiting_confirmation.is_empty() {
            self.replicate_to_all(context)?;
        }
        Ok(())
    }

    /// A reply in this leader's term echoing round `probe` confirms every waiting query of that round or earlier; a
    /// query confirmed by a majority, counting this leader if a member (ADR-0021), is answered.
    fn confirm_reads(&mut self, context: &mut Context<'_>, peer: NodeId, probe: i64) -> Result<()> {
        let me = context.self_id();
        let mut answered = Vec::new();
        let mut waiting = Vec::new();
        for mut read in std::mem::take(&mut self.awaiting_confirmation) {
            if read.round <= probe {
                read.confirmed.insert(peer);
            }
            let mut confirmed = read.confirmed.clone();
            confirmed.insert(me);
            if self.membership.is_majority(&confirmed) {
                answered.push(read);
            } else {
                waiting.push(read);
            }
        }
        self.awaiting_confirmation = waiting;
        for read in &answered {
            self.answer(context, read)?;
        }
        if self.awaiting_confirmation.is_empty() && !self.awaiting_round.is_empty() {
            // Taken before start_probe, whose own confirm_reads may answer at once (ADR-0027).
            let next = std::mem::take(&mut self.awaiting_round);
            self.start_probe(context, next)?;
        }
        Ok(())
    }

    /// Steps 4 and 5: this leader applies as it commits, so its state is already at the read index. A follower's
    /// request is answered with the read index instead, for the follower to apply.
    fn answer(&self, context: &mut Context<'_>, read: &PendingRead) -> Result<()> {
        self.answer_with(context, read, false)
    }

    /// `under_lease`: answered at once under this leader's lease (ADR-0024).
    fn answer_with(
        &self,
        context: &mut Context<'_>,
        read: &PendingRead,
        under_lease: bool,
    ) -> Result<()> {
        if self.last_applied < read.read_index {
            return state(format!(
                "Applied index {} is behind read index {}",
                self.last_applied, read.read_index
            ));
        }
        if let Some(forwarded) = read.forwarded {
            let reply = RaftBody::ReadIndexReply {
                term: self.current_term,
                read: forwarded,
                granted: true,
                read_index: read.read_index,
            };
            return self.send(context, read.client, reply);
        }
        let reply = RaftBody::QueryReply {
            sequence: read.sequence,
            answered: true,
            value: self.values.get(&read.key).cloned(),
            index: self.last_applied,
            leader_hint: Some(context.self_id()),
            lease: under_lease,
        };
        self.send(context, read.client, reply)
    }

    /// A read this leader can no longer serve: a client's query is refused with no hint, its successor not known yet,
    /// and a follower's request is refused.
    fn refuse(&self, context: &mut Context<'_>, read: &PendingRead) -> Result<()> {
        if let Some(forwarded) = read.forwarded {
            let reply = RaftBody::ReadIndexReply {
                term: self.current_term,
                read: forwarded,
                granted: false,
                read_index: 0,
            };
            return self.send(context, read.client, reply);
        }
        let reply = RaftBody::QueryReply {
            sequence: read.sequence,
            answered: false,
            value: None,
            index: 0,
            leader_hint: None,
            lease: false,
        };
        self.send(context, read.client, reply)
    }

    /// ADR-0022 (Ongaro 2014, §6.4): a follower that knows its leader serves a follower read by asking for a read
    /// index; anyone else refuses with its hint.
    fn serve_at_follower(
        &mut self,
        context: &mut Context<'_>,
        client: NodeId,
        sequence: i64,
        key: &str,
    ) -> Result<()> {
        if self.role != Role::Follower || self.leader.is_none() {
            let reply = RaftBody::QueryReply {
                sequence,
                answered: false,
                value: None,
                index: 0,
                leader_hint: self.hint(),
                lease: false,
            };
            return self.send(context, client, reply);
        }
        self.read_queue.push(FollowerRead {
            client,
            sequence,
            key: key.to_string(),
            read_index: 0,
            serializable: false,
        });
        self.request_read_index(context)
    }

    /// Unless a request is outstanding, asks the leader for a read index for every waiting follower read, naming the
    /// request after the first. An index chosen before a read arrived could miss writes acknowledged before it, so
    /// reads that arrive meanwhile wait for the next request. A server that no longer follows a known leader refuses
    /// the waiting reads instead.
    fn request_read_index(&mut self, context: &mut Context<'_>) -> Result<()> {
        if self.read_request.is_some() || self.read_queue.is_empty() {
            return Ok(());
        }
        let leader = match self.leader {
            Some(leader) if self.role == Role::Follower => leader,
            _ => {
                let reads = std::mem::take(&mut self.read_queue);
                return self.refuse_follower_reads(context, reads);
            }
        };
        self.read_batch.append(&mut self.read_queue);
        let first = &self.read_batch[0];
        let request = RequestId::new(first.client, first.sequence)?;
        self.read_request = Some(request);
        let body = RaftBody::ReadIndex {
            term: self.current_term,
            read: request,
        };
        self.send(context, leader, body)?;
        context.start_timer(READ_INDEX_TIMER, self.config.election_timeout_min)
    }

    /// The leader's side: a follower's request from this leader's term is held like one of its own `READ_INDEX`
    /// queries; from an earlier term, or while not accepting client operations, it is refused.
    fn on_read_index(
        &mut self,
        context: &mut Context<'_>,
        follower: NodeId,
        term: i64,
        request: RequestId,
    ) -> Result<()> {
        if term < self.current_term || !self.accepts_clients() {
            let reply = RaftBody::ReadIndexReply {
                term: self.current_term,
                read: request,
                granted: false,
                read_index: 0,
            };
            return self.send(context, follower, reply);
        }
        let read = PendingRead {
            client: follower,
            sequence: 0,
            key: String::new(),
            forwarded: Some(request),
            mode: ReadMode::ReadIndex,
            seen: 0,
            round: 0,
            read_index: 0,
            confirmed: BTreeSet::new(),
        };
        if self.term_at(self.commit_index)? != self.current_term {
            self.awaiting_commit.push(read);
            Ok(())
        } else {
            self.serve(context, vec![read])
        }
    }

    /// The follower's side: a grant stays valid whatever happened since (ADR-0022, item 10), so its reads wait until
    /// the index is applied (step 4); a refusal refuses them. Then the reads that waited go out in the next request.
    fn on_read_index_reply(
        &mut self,
        context: &mut Context<'_>,
        read: RequestId,
        granted: bool,
        read_index: i64,
    ) -> Result<()> {
        if self.read_request != Some(read) {
            return Ok(()); // the answer to a request given up
        }
        context.cancel_timer(READ_INDEX_TIMER)?;
        self.read_request = None;
        let batch = std::mem::take(&mut self.read_batch);
        if granted {
            for mut read in batch {
                read.read_index = read_index;
                self.reads_to_apply.push(read);
            }
            self.answer_applied_reads(context)?;
        } else {
            self.refuse_follower_reads(context, batch)?;
        }
        self.request_read_index(context)
    }

    /// The read-index timer: the request went unanswered, so its reads are refused and the waiting ones sent.
    fn give_up_read_index(&mut self, context: &mut Context<'_>) -> Result<()> {
        self.read_request = None;
        let batch = std::mem::take(&mut self.read_batch);
        self.refuse_follower_reads(context, batch)?;
        self.request_read_index(context)
    }

    /// Refuses these follower reads with this server's hint.
    fn refuse_follower_reads(
        &self,
        context: &mut Context<'_>,
        reads: Vec<FollowerRead>,
    ) -> Result<()> {
        for read in reads {
            let reply = RaftBody::QueryReply {
                sequence: read.sequence,
                answered: false,
                value: None,
                index: 0,
                leader_hint: self.hint(),
                lease: false,
            };
            self.send(context, read.client, reply)?;
        }
        Ok(())
    }

    /// Steps 4 and 5 at a follower: a granted read whose index this server has applied is answered from its own
    /// state, with its leader as hint.
    fn answer_applied_reads(&mut self, context: &mut Context<'_>) -> Result<()> {
        let (answered, waiting): (Vec<FollowerRead>, Vec<FollowerRead>) =
            std::mem::take(&mut self.reads_to_apply)
                .into_iter()
                .partition(|read| read.read_index <= self.last_applied);
        self.reads_to_apply = waiting;
        for read in answered {
            let reply = RaftBody::QueryReply {
                sequence: read.sequence,
                answered: true,
                value: self.values.get(&read.key).cloned(),
                index: self.last_applied,
                leader_hint: if read.serializable {
                    self.hint()
                } else {
                    self.leader
                },
                lease: false,
            };
            self.send(context, read.client, reply)?;
        }
        Ok(())
    }

    fn on_request_vote(
        &mut self,
        context: &mut Context<'_>,
        candidate: NodeId,
        term: i64,
        candidate_log: LogPosition,
    ) -> Result<()> {
        let grant = term == self.current_term
            && (self.voted_for.is_none() || self.voted_for == Some(candidate))
            && candidate_log.is_at_least_as_up_to_date_as(&self.last()?);
        if grant {
            if self.voted_for.is_none() {
                self.voted_for = Some(candidate);
                let term = self.current_term;
                self.write(context, || Write::TermAndVote {
                    term,
                    vote: Some(candidate),
                })?;
            }
            if self.role == Role::PreCandidate {
                self.step_down(context, None)?; // it now backs a candidate of its own term
            }
            self.reset_election_timer(context)?;
        }
        let reply = RaftBody::VoteReply {
            term: self.current_term,
            granted: grant,
        };
        self.send(context, candidate, reply)
    }

    fn on_vote_reply(
        &mut self,
        context: &mut Context<'_>,
        voter: NodeId,
        term: i64,
        granted: bool,
    ) -> Result<()> {
        // Only grants for the election this candidate is running now; voters count once.
        if self.role != Role::Candidate || term != self.current_term || !granted {
            return Ok(());
        }
        self.votes_received.insert(voter);
        if self.has_majority() {
            self.become_leader(context)?;
        }
        Ok(())
    }

    /// Answers a pre-vote without changing anything here: not the term, not the vote, not the election timer
    /// (ADR-0012). A grant needs a higher proposed term, a log at least as up-to-date as ours, and no leader heard
    /// from within the minimum timeout.
    fn on_pre_vote(
        &mut self,
        context: &mut Context<'_>,
        candidate: NodeId,
        term: i64,
        candidate_log: LogPosition,
    ) -> Result<()> {
        let grant = term > self.current_term
            && candidate_log.is_at_least_as_up_to_date_as(&self.last()?)
            && !self.hears_from_leader(context)?;
        let reply = RaftBody::PreVoteReply {
            term: if grant { term } else { self.current_term },
            granted: grant,
        };
        self.send(context, candidate, reply)
    }

    /// Only grants for this pre-candidate's current proposal (current term + 1) count, once per voter. A refusal
    /// cannot pass this check: it carries the voter's own term, which is either not above ours or was adopted above
    /// (a newer term), which made this node a follower.
    fn on_pre_vote_reply(
        &mut self,
        context: &mut Context<'_>,
        voter: NodeId,
        term: i64,
    ) -> Result<()> {
        if self.role != Role::PreCandidate || Some(term) != self.current_term.checked_add(1) {
            return Ok(());
        }
        self.votes_received.insert(voter);
        if self.has_majority() {
            self.start_election(context, false)?;
        }
        Ok(())
    }

    fn hears_from_leader(&self, context: &Context<'_>) -> Result<bool> {
        Ok(self.role == Role::Leader
            || match self.last_leader_contact {
                Some(contact) => {
                    (context.now()?.ticks() - contact.ticks())
                        < self.config.election_timeout_min as u64
                }
                None => false,
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn on_append_entries(
        &mut self,
        context: &mut Context<'_>,
        sender: NodeId,
        term: i64,
        prev_log_index: i64,
        prev_log_term: i64,
        entries: &[LogEntry],
        leader_commit: i64,
        probe: i64,
    ) -> Result<()> {
        if term < self.current_term {
            // No echo: this refuses the sender as leader.
            return self.send(
                context,
                sender,
                RaftBody::AppendReply {
                    term: self.current_term,
                    success: false,
                    match_index: 0,
                    probe: 0,
                },
            );
        }
        self.follow_leader(context, sender)?;
        let stood = self.stands(context);
        // Consistency check: our log must contain the entry the leader's new entries follow.
        if !self.has_entry(prev_log_index, prev_log_term)? {
            return self.send(
                context,
                sender,
                RaftBody::AppendReply {
                    term: self.current_term,
                    success: false,
                    match_index: 0,
                    probe,
                },
            );
        }
        let mut index = prev_log_index;
        let mut reconfigured = false;
        for entry in entries {
            index += 1;
            if index <= self.snapshot_index() {
                continue; // committed and compacted here, so the leader's entry is the same
            }
            if index <= self.last_index() {
                if self.term_at(index)? == entry.term() {
                    continue; // already present; never truncate a matching entry
                }
                reconfigured |= self.membership_index >= index; // falls back to an earlier membership
                self.truncate_from(context, index)?;
            }
            self.log.push(entry.clone());
            self.write(context, || Write::Append(entry.clone()))?;
            reconfigured |= entry.membership().is_some();
        }
        if reconfigured {
            self.reload_membership(context);
        }
        let last_new_index = prev_log_index + entries.len() as i64;
        if leader_commit > self.commit_index {
            self.commit_index = self.commit_index.max(leader_commit.min(last_new_index));
            self.apply(context)?;
        }
        self.restand(context, stood)?;
        self.send(
            context,
            sender,
            RaftBody::AppendReply {
                term: self.current_term,
                success: true,
                match_index: last_new_index,
                probe,
            },
        )
    }

    /// ADR-0020 (Figure 5.3): a leader's snapshot is accepted like an AppendEntries of its term. If it covers more
    /// than this node committed, the node keeps the entries after the snapshot when it holds the snapshot's last
    /// entry, else discards its whole log, and loads the snapshot's state. The reply's match index is the snapshot's
    /// index either way. A chunk (ADR-0034) is leader contact too; until the last chunk completes the snapshot, the
    /// node answers how many of its records it holds.
    fn on_install_snapshot(
        &mut self,
        context: &mut Context<'_>,
        sender: NodeId,
        term: i64,
        part: &Rc<Snapshot>,
        offset: i64,
        done: bool,
    ) -> Result<()> {
        if term < self.current_term {
            return self.send(
                context,
                sender,
                RaftBody::AppendReply {
                    term: self.current_term,
                    success: false,
                    match_index: 0,
                    probe: 0,
                },
            );
        }
        self.follow_leader(context, sender)?;
        let stood = self.stands(context);
        if part.index() > self.commit_index {
            let Some(offered) = self.receive_snapshot(part, offset, done)? else {
                // An incomplete chunk changes neither the membership nor the commit index, so standing is unchanged.
                let received = self.received(part);
                return self.send(
                    context,
                    sender,
                    RaftBody::SnapshotReply {
                        term: self.current_term,
                        index: part.index(),
                        received,
                    },
                );
            };
            let offered = Rc::new(offered);
            self.store_snapshot(context, Rc::clone(&offered))?;
            self.load_snapshot_state();
            context.observe(snapshot_note(
                SnapshotEvent::Installed,
                offered.index(),
                offered.term(),
            )?);
            self.reload_membership(context);
            self.answer_applied_reads(context)?; // the snapshot may reach a granted follower read's index
        }
        self.restand(context, stood)?;
        self.send(
            context,
            sender,
            RaftBody::AppendReply {
                term: self.current_term,
                success: true,
                match_index: part.index(),
                probe: 0,
            },
        )
    }

    /// ADR-0034 (Figure 5.3, steps 2-4): takes a whole snapshot, or a chunk, into the partial snapshot: a chunk of the
    /// snapshot it holds records of (the same index and term) only right after them, and a first chunk (offset 0) of
    /// another snapshot instead of them; any other chunk changes nothing. Returns the complete snapshot once the last
    /// chunk is in.
    fn receive_snapshot(
        &mut self,
        part: &Snapshot,
        offset: i64,
        done: bool,
    ) -> Result<Option<Snapshot>> {
        let same = self.partial_snapshot.as_ref().is_some_and(|partial| {
            partial.index() == part.index() && partial.term() == part.term()
        });
        if same {
            let partial = self.partial_snapshot.as_ref().expect("checked above");
            if offset != partial.records() {
                return Ok(None); // a chunk already held, or one beyond a gap
            }
            self.partial_snapshot = Some(partial.append(part)?);
        } else if offset == 0 {
            self.partial_snapshot = Some(part.clone());
        } else {
            return Ok(None); // a later chunk of another snapshot
        }
        if !done {
            return Ok(None);
        }
        Ok(self.partial_snapshot.take())
    }

    /// ADR-0034: how many records of `part`'s snapshot this node holds: its partial snapshot's, or 0.
    fn received(&self, part: &Snapshot) -> i64 {
        self.partial_snapshot
            .as_ref()
            .filter(|partial| partial.index() == part.index() && partial.term() == part.term())
            .map_or(0, Snapshot::records)
    }

    /// ADR-0034: a follower holds the first records of the snapshot this leader sends it in chunks. A reply of this
    /// term is hearing from it, like an AppendReply. One that moves the transfer's offset sends the chunk at the new
    /// offset at once, and is progress for a change's slowest learner once that learner holds more records than it
    /// ever held since its match index last grew (ADR-0021's catch-up timer, ADR-0032's slowest learner).
    fn on_snapshot_reply(
        &mut self,
        context: &mut Context<'_>,
        follower: NodeId,
        term: i64,
        index: i64,
        received: i64,
    ) -> Result<()> {
        if self.role != Role::Leader
            || term != self.current_term
            || !self.next_index.contains_key(&follower)
        {
            return Ok(()); // stale, as for an AppendReply
        }
        self.heard_since_check.insert(follower); // the follower accepted this leader
        self.last_reply.insert(follower, context.now()?); // ADR-0033's "heard from lately" too
        let Some((snapshot, offset)) = self.chunked_transfers.get(&follower).cloned() else {
            return Ok(()); // an answer to a transfer that ended
        };
        if snapshot.index() != index || offset == received {
            return Ok(()); // about another snapshot, or no news
        }
        if received >= snapshot.records() {
            return state(format!(
                "{follower} holds {received} records of a snapshot of {} without having installed it",
                snapshot.records()
            ));
        }
        let learning = self.learners.contains(&follower);
        let slowest = if learning {
            self.slowest_learner_records()
        } else {
            0
        };
        self.chunked_transfers
            .insert(follower, (snapshot, received));
        let held = self
            .held_records
            .get(&follower)
            .map_or(received, |&before| before.max(received));
        self.held_records.insert(follower, held);
        if learning && self.slowest_learner_records() > slowest {
            self.catch_up(context, true)?;
            if !self.next_index.contains_key(&follower) {
                return Ok(()); // its change was aborted
            }
        }
        self.send_append_entries(context, follower)
    }

    /// ADR-0034: among the learners with the lowest match index, the fewest records any has held of a snapshot this
    /// leader sends it in chunks since its match index last grew (0 for one that has held none). Only while the
    /// change has learners.
    fn slowest_learner_records(&self) -> i64 {
        let slowest = self.slowest_learner();
        self.learners
            .iter()
            .filter(|learner| self.match_index[*learner] == slowest)
            .map(|learner| self.held_records.get(learner).copied().unwrap_or(0))
            .min()
            .expect("only while the change has learners")
    }

    /// The sender leads this node's term: a candidate or pre-candidate steps down, and the election timer restarts.
    fn follow_leader(&mut self, context: &mut Context<'_>, sender: NodeId) -> Result<()> {
        if self.role == Role::Leader || self.leader.is_some_and(|known| known != sender) {
            // ADR-0038: a state Raft rules out; a server answering early halts on it, any other fails the run.
            let first = if self.role == Role::Leader {
                context.self_id()
            } else {
                self.leader.expect("checked above")
            };
            return impossible(format!(
                "Two leaders in term {}: {first} and {sender}",
                self.current_term
            ));
        }
        if self.role == Role::Candidate || self.role == Role::PreCandidate {
            self.step_down(context, Some(sender))?;
        }
        self.leader = Some(sender);
        self.last_leader_contact = Some(context.now()?);
        self.reset_election_timer(context)
    }

    fn on_append_reply(
        &mut self,
        context: &mut Context<'_>,
        follower: NodeId,
        term: i64,
        success: bool,
        reply_match: i64,
        probe: i64,
    ) -> Result<()> {
        if self.role != Role::Leader
            || term != self.current_term
            || !self.next_index.contains_key(&follower)
        {
            return Ok(()); // stale: from an earlier term or role
        }
        self.heard_since_check.insert(follower); // a refusal counts too: the follower accepted this leader
        self.last_reply.insert(follower, context.now()?); // ADR-0033: so does it for an automatic transfer's choice
        self.confirm_reads(context, follower, probe)?;
        if self.config.lease_bound > 0 {
            let latest = self
                .echoed_rounds
                .get(&follower)
                .map_or(probe, |&before| before.max(probe));
            self.echoed_rounds.insert(follower, latest);
            self.extend_lease(context);
        }
        if success {
            let before = self.match_index[&follower];
            let learning = self.learners.contains(&follower);
            let slowest = if learning { self.slowest_learner() } else { 0 };
            let matched = before.max(reply_match);
            self.match_index.insert(follower, matched);
            if self
                .chunked_transfers
                .get(&follower)
                .is_some_and(|(snapshot, _)| snapshot.index() <= matched)
            {
                self.chunked_transfers.remove(&follower); // ADR-0034: it holds what the transfer was sending
            }
            if matched > before {
                self.held_records.remove(&follower); // ADR-0034: its progress is its match index again
            }
            let next = self.next_index[&follower].max(matched + 1);
            self.next_index.insert(follower, next);
            let last = self.last_index();
            self.advance_commit_index(context)?;
            if self.role != Role::Leader {
                return Ok(()); // it committed a membership without itself and stepped down (ADR-0021)
            }
            if learning {
                let progressed = self.slowest_learner() > slowest;
                self.catch_up(context, progressed)?;
                if !self.next_index.contains_key(&follower) {
                    return Ok(()); // its change was aborted
                }
            }
            if self.last_index() > last {
                self.replicate_to_all(context)?; // a configuration entry was appended (ADR-0021)
            } else if self.next_index[&follower] <= self.last_index() {
                self.send_append_entries(context, follower)?;
            } else if self.transfer_target == Some(follower) {
                self.hand_over_if_caught_up(context)?;
            }
        } else {
            // Back off one entry and retry, never below what the follower already matches.
            let matched = self.match_index[&follower];
            let next = (matched + 1).max(self.next_index[&follower] - 1);
            self.next_index.insert(follower, next);
            self.sent_index.insert(follower, matched); // ADR-0034: it may lack what this leader sent it
            self.send_append_entries(context, follower)?;
        }
        Ok(())
    }

    /// PreVote (ADR-0012): ask whether a majority would vote for the next term, keeping the term and the vote; only
    /// a majority of grants starts the election.
    fn start_pre_vote(&mut self, context: &mut Context<'_>) -> Result<()> {
        self.role = Role::PreCandidate;
        self.leader = None;
        self.votes_received.clear();
        self.votes_received.insert(context.self_id());
        self.reset_election_timer(context)?;
        if self.has_majority() {
            return self.start_election(context, false);
        }
        let last = self.last()?;
        let proposed = exact(self.current_term.checked_add(1))?;
        for peer in self.voters(context) {
            self.send(
                context,
                peer,
                RaftBody::PreVote {
                    term: proposed,
                    last_log_index: last.index,
                    last_log_term: last.term,
                },
            )?;
        }
        Ok(())
    }

    /// Raise the term, vote for this node, and ask the other members for votes; `transfer` marks an election a
    /// leadership transfer started (ADR-0019).
    fn start_election(&mut self, context: &mut Context<'_>, transfer: bool) -> Result<()> {
        self.current_term = exact(self.current_term.checked_add(1))?;
        self.role = Role::Candidate;
        self.voted_for = Some(context.self_id());
        let (term, vote) = (self.current_term, self.voted_for);
        self.write(context, || Write::TermAndVote { term, vote })?;
        self.votes_received.clear();
        self.votes_received.insert(context.self_id());
        self.leader = None;
        self.reset_election_timer(context)?;
        if self.has_majority() {
            // ADR-0038: its own vote counts once its disk holds it; otherwise it leads at the sync.
            if self.persists_at_once() {
                self.become_leader(context)?;
            }
            return Ok(());
        }
        let last = self.last()?;
        for peer in self.voters(context) {
            self.send(
                context,
                peer,
                RaftBody::RequestVote {
                    term: self.current_term,
                    last_log_index: last.index,
                    last_log_term: last.term,
                    transfer,
                },
            )?;
        }
        Ok(())
    }

    fn become_leader(&mut self, context: &mut Context<'_>) -> Result<()> {
        self.role = Role::Leader;
        self.leader = Some(context.self_id());
        self.leader_since = Some(context.now()?);
        self.last_reply.clear();
        self.sent_index.clear(); // ADR-0034: a new leadership has sent nothing yet
        self.chunked_transfers.clear();
        self.held_records.clear();
        context.cancel_timer(ELECTION_TIMER)?;
        self.next_index.clear();
        self.match_index.clear();
        for peer in self.voters(context) {
            self.next_index.insert(peer, self.last_index() + 1);
            self.match_index.insert(peer, 0);
        }
        self.clear_lease();
        self.append_command(context, NOOP, None)?;
        self.replicate_to_all(context)?;
        context.start_timer(HEARTBEAT_TIMER, self.config.heartbeat_interval)?;
        self.heard_since_check.clear();
        if self.config.check_quorum {
            context.start_timer(QUORUM_TIMER, self.config.election_timeout_min)?;
        }
        Ok(())
    }

    /// CheckQuorum (ADR-0013): with replies from a majority (counting this leader if a member) since the last
    /// check, check again after another minimum timeout; otherwise step down in this term, keeping the vote, so
    /// later commands are refused instead of silently lost.
    fn check_quorum(&mut self, context: &mut Context<'_>) -> Result<()> {
        let mut heard = self.heard_since_check.clone();
        heard.insert(context.self_id());
        if self.membership.is_majority(&heard) {
            self.heard_since_check.clear();
            context.start_timer(QUORUM_TIMER, self.config.election_timeout_min)
        } else {
            self.step_down(context, None)
        }
    }

    /// Become a follower; a former leader stops heartbeats and needs an election timer again if it may stand.
    fn step_down(&mut self, context: &mut Context<'_>, new_leader: Option<NodeId>) -> Result<()> {
        if self.role == Role::Leader {
            context.cancel_timer(HEARTBEAT_TIMER)?;
            context.cancel_timer(QUORUM_TIMER)?;
            context.cancel_timer(TRANSFER_TIMER)?;
            self.transfer_target = None;
            self.catching_up.clear();
            self.refuse_held_writes(context, None)?;
            if self.pending_change.is_some() {
                self.abort_change(context, AbortReason::LeadershipLost)?;
            }
            self.reset_election_timer(context)?;
            self.next_index.clear();
            self.match_index.clear();
            // A leader steps down on seeing a higher term, before its successor's first message: no hint yet.
            for read in std::mem::take(&mut self.awaiting_commit) {
                self.refuse(context, &read)?;
            }
            for read in std::mem::take(&mut self.awaiting_confirmation) {
                self.refuse(context, &read)?;
            }
            for read in std::mem::take(&mut self.awaiting_round) {
                self.refuse(context, &read)?;
            }
        }
        self.role = Role::Follower;
        self.votes_received.clear();
        self.leader = new_leader;
        Ok(())
    }

    /// Appends a command of this term, from a client request or from none.
    fn append_command(
        &mut self,
        context: &mut Context<'_>,
        command: &str,
        request: Option<RequestId>,
    ) -> Result<()> {
        let entry = LogEntry::with_request(self.current_term, command, request)?;
        self.append_as_leader(context, entry)
    }

    /// Appends an entry of this term, notes it, and commits it at once if this leader alone is a majority; a
    /// configuration entry's membership takes effect at once (ADR-0021). With a session timeout, the entry carries
    /// this leader's reading, or the time of the entry before it if that is later, so the log's time never runs
    /// backwards (ADR-0023, ADR-0024).
    fn append_as_leader(&mut self, context: &mut Context<'_>, entry: LogEntry) -> Result<()> {
        let entry = if self.config.session_timeout > 0 {
            let now = i64::try_from(context.now()?.ticks())
                .map_err(|_| crate::error::Error::State("A tick beyond i64".into()))?;
            let tick = now.max(self.last_time());
            entry.at(tick)?
        } else {
            entry
        };
        let membership = entry.membership().cloned();
        context.observe(RaftNote::Appended {
            index: self.last_index() + 1,
            term: self.current_term,
            command: entry.command().to_string(),
            membership: membership.clone(),
        });
        self.log.push(entry);
        let appended = self.log.last().expect("just appended").clone();
        self.write(context, || Write::Append(appended))?;
        if let Some(membership) = membership {
            self.membership = membership;
            self.membership_index = self.last_index();
            context.observe(RaftNote::MembershipAdopted {
                index: self.membership_index,
                membership: self.membership.clone(),
            });
        }
        self.advance_commit_index(context)
    }

    /// The time of the last entry, or of the snapshot's last entry once the log is empty; 0 without either.
    fn last_time(&self) -> i64 {
        match (self.log.last(), &self.snapshot) {
            (Some(entry), _) => entry.time(),
            (None, Some(snapshot)) => snapshot.time(),
            (None, None) => 0,
        }
    }

    /// To every server this leader replicates to: the other members, and its learners (ADR-0021, ADR-0032).
    fn replicate_to_all(&mut self, context: &mut Context<'_>) -> Result<()> {
        if self.config.lease_bound > 0 {
            self.start_lease_round(context)?;
        }
        let peers: Vec<NodeId> = self.next_index.keys().copied().collect();
        for peer in peers {
            self.send_append_entries(context, peer)?;
        }
        Ok(())
    }

    /// Entries from the peer's next index (at most a batch), after the entry they must follow; the snapshot instead
    /// when the peer needs entries it replaced (ADR-0020), whole or a chunk of it (ADR-0034). With the anchor
    /// (ADR-0034), entries anchored at the snapshot instead for a peer `anchors_at_snapshot` trusts to hold its last
    /// entry.
    fn send_append_entries(&mut self, context: &mut Context<'_>, peer: NodeId) -> Result<()> {
        if self.next_index[&peer] <= self.snapshot_index()
            && !self.anchors_at_snapshot(context, peer)?
        {
            return self.send_snapshot(context, peer);
        }
        let previous = (self.next_index[&peer] - 1).max(self.snapshot_index());
        let from = (previous - self.snapshot_index()) as usize;
        let to = self.log.len().min(from + MAX_ENTRIES_PER_MESSAGE);
        let entries = self.log[from..to].to_vec();
        // ADR-0018: the round reads wait for; with a lease bound every broadcast is a round (ADR-0024).
        let probe = if self.config.lease_bound > 0 || !self.awaiting_confirmation.is_empty() {
            self.probe_round
        } else {
            0
        };
        let sent = previous + entries.len() as i64;
        let highest = self
            .sent_index
            .get(&peer)
            .map_or(sent, |&before| before.max(sent));
        self.sent_index.insert(peer, highest);
        let body = RaftBody::AppendEntries {
            term: self.current_term,
            prev_log_index: previous,
            prev_log_term: self.term_at(previous)?,
            entries,
            leader_commit: self.commit_index,
            probe,
        };
        self.send(context, peer, body)
    }

    /// ADR-0034: whether a peer whose next entry the snapshot replaced is one reply behind rather than far behind:
    /// this leader already sent it the snapshot's last entry in this term, has had no refusal from it since (a refusal
    /// sets `sent_index` back to its match index, below the snapshot), and heard from it within the minimum election
    /// timeout. An AppendEntries anchored at the snapshot's index and term then passes its consistency check if it
    /// holds that entry; if not, it refuses, and the snapshot follows.
    fn anchors_at_snapshot(&self, context: &Context<'_>, peer: NodeId) -> Result<bool> {
        Ok(self.config.snapshot_anchor
            && self.sent_index.get(&peer).copied().unwrap_or(0) >= self.snapshot_index()
            && self.heard_from_lately(context, peer)?)
    }

    /// The snapshot to a peer that needs it: whole in one message (ADR-0020), or with a chunk size the next chunk of
    /// the snapshot this leader is sending it (ADR-0034). Once the peer holds part of a snapshot, the transfer keeps
    /// it until the peer has it all or no longer needs it; a transfer the peer holds nothing of yet takes this
    /// leader's latest snapshot.
    fn send_snapshot(&mut self, context: &mut Context<'_>, peer: NodeId) -> Result<()> {
        let Some(snapshot) = self.snapshot.clone() else {
            return state(format!("No snapshot to send {peer}"));
        };
        if self.config.snapshot_chunk == 0 {
            let body = RaftBody::InstallSnapshot {
                term: self.current_term,
                snapshot,
                offset: 0,
                done: true,
            };
            return self.send(context, peer, body);
        }
        let renew = match self.chunked_transfers.get(&peer) {
            None => true,
            Some((sending, offset)) => {
                sending.index() < self.next_index[&peer]
                    || (*offset == 0 && sending.index() != snapshot.index())
            }
        };
        if renew {
            self.chunked_transfers.insert(peer, (snapshot, 0));
        }
        let (sending, from) = self.chunked_transfers[&peer].clone();
        let records = sending.records();
        let to = records.min(from + i64::from(self.config.snapshot_chunk));
        let body = RaftBody::InstallSnapshot {
            term: self.current_term,
            snapshot: Rc::new(sending.slice(from, to)?),
            offset: from,
            done: to == records,
        };
        self.send(context, peer, body)
    }

    /// Commit the highest entry of the current term stored on a majority of the membership, counting this leader
    /// if a member (Raft section 5.4.2). Earlier-term entries commit only underneath it.
    fn advance_commit_index(&mut self, context: &mut Context<'_>) -> Result<()> {
        let mut n = self.last_index();
        while n > self.commit_index && self.term_at(n)? == self.current_term {
            let mut stored = BTreeSet::new();
            if self.stores_durably(n)? {
                stored.insert(context.self_id());
            }
            for (&peer, &matched) in &self.match_index {
                if matched >= n {
                    stored.insert(peer);
                }
            }
            if self.membership.is_majority(&stored) {
                self.commit_index = n;
                self.apply(context)?;
                if !self.awaiting_commit.is_empty() {
                    let reads = std::mem::take(&mut self.awaiting_commit);
                    self.serve(context, reads)?;
                }
                return self.after_commit(context);
            }
            n -= 1;
        }
        Ok(())
    }

    /// ADR-0021: a committed joint configuration is left (ADR-0032); the change whose configuration entry committed
    /// ends; a leader outside its committed membership steps down (§4.2.2); and a change waiting for a commit in this
    /// term appends its entry.
    fn after_commit(&mut self, context: &mut Context<'_>) -> Result<()> {
        if self.membership.is_joint() && self.membership_index <= self.commit_index {
            self.leave_joint_configuration(context)?;
        }
        if let Some((term, change)) = self.pending_change.clone() {
            if self.change_index != 0 && self.change_index <= self.commit_index {
                context.observe(RaftNote::MembershipChangeCommitted {
                    term,
                    change,
                    index: self.change_index,
                });
                self.clear_change();
            }
        }
        if !self.membership.contains(context.self_id())
            && self.membership_index <= self.commit_index
        {
            return self.step_down(context, None);
        }
        self.append_configuration_if_ready(context)?;
        Ok(())
    }

    /// Apply committed entries in index order to the state machine, noting each. First the registered sessions the
    /// entry's time leaves idle too long expire (ADR-0023). A registration opens its client's session, unless it is
    /// a copy of the registration of a session still open, which it then names (ADR-0030). A request its session has
    /// already executed, or that lies below the session's floor, is ignored (ADR-0016, ADR-0022); one in a session
    /// without a record does not run. The leader that appended a request's entry, which is an entry of its own term,
    /// answers the client. Then compact, if the threshold is reached (ADR-0020).
    fn apply(&mut self, context: &mut Context<'_>) -> Result<()> {
        while self.last_applied < self.commit_index {
            self.last_applied += 1;
            let index = self.last_applied;
            let entry = self.entry_at(index)?.clone();
            let expired = self
                .sessions
                .expire(entry.time(), self.config.session_timeout);
            for (session, client) in expired {
                if session < 1 || session >= index {
                    return argument(format!(
                        "A session opened at an index below the one that expires it, not {session} at {index}"
                    ));
                }
                context.observe(RaftNote::SessionExpired {
                    index,
                    client,
                    session,
                    evicted: false,
                });
            }
            let mut verdict = Verdict::Runs;
            let mut session = 0;
            if entry.command() == REGISTER {
                let Some(request) = entry.request() else {
                    return state("A registration entry has the client's request, in no session");
                };
                let evicted;
                (session, evicted) = self.sessions.register(
                    index,
                    request,
                    entry.time(),
                    self.config.max_sessions,
                )?;
                for (gone, client) in evicted {
                    context.observe(RaftNote::SessionExpired {
                        index,
                        client,
                        session: gone,
                        evicted: true,
                    });
                }
                if session != index {
                    verdict = Verdict::Duplicate;
                }
                self.peak_sessions = self.peak_sessions.max(self.sessions.live());
            } else if let Some(request) = entry.request() {
                verdict = self.sessions.execute(request, entry.time(), index);
            }
            if verdict == Verdict::Runs {
                self.state_machine.push(entry.command().to_string());
                apply_command(&mut self.values, entry.command());
            }
            context.observe(RaftNote::Applied {
                index,
                term: entry.term(),
                command: entry.command().to_string(),
                request: entry.request(),
                duplicate: verdict == Verdict::Duplicate,
                membership: entry.membership().cloned(),
                expired: verdict == Verdict::Expired,
                time: entry.time(),
            });
            if let Some(request) = entry.request() {
                if self.role == Role::Leader && entry.term() == self.current_term {
                    let leader = Some(context.self_id());
                    let reply = if entry.command() == REGISTER {
                        RaftBody::RegisterReply {
                            sequence: request.sequence(),
                            session,
                            leader_hint: leader,
                        }
                    } else {
                        let applied = verdict != Verdict::Expired;
                        RaftBody::ClientReply {
                            sequence: request.sequence(),
                            applied,
                            leader_hint: leader,
                            expired: !applied,
                            // ADR-0036: a success names the index its entry ran at, for a request that carried
                            // what its client had seen; a duplicate copy's is that copy's.
                            index: if applied && request.seen().is_some() {
                                index
                            } else {
                                0
                            },
                        }
                    };
                    self.send(context, request.client(), reply)?;
                }
            }
        }
        self.answer_applied_reads(context)?;
        self.compact_if_due(context)
    }

    /// Whether the request runs in its client's session, recorded as at time and index 0: the floor logic of
    /// ADR-0022 alone, for tests.
    #[cfg(test)]
    pub(super) fn execute(&mut self, request: RequestId) -> bool {
        self.sessions.execute(request, 0, 0) == Verdict::Runs
    }

    /// ADR-0020: once the snapshot threshold of entries were applied since the last snapshot, take one at the
    /// applied index and discard every entry up to it.
    fn compact_if_due(&mut self, context: &mut Context<'_>) -> Result<()> {
        let threshold = i64::from(self.config.snapshot_threshold);
        if threshold == 0 || self.last_applied - self.snapshot_index() < threshold {
            return Ok(());
        }
        let taken = Snapshot::new(
            self.last_applied,
            self.term_at(self.last_applied)?,
            self.values.clone(),
            self.sessions.executed(),
            self.executed_count(),
            self.configuration_at(self.last_applied)?,
            self.entry_at(self.last_applied)?.time(),
        )?
        .with_floors(self.sessions.floors())?
        .with_registered(self.sessions.registered()?)?;
        self.snapshot_executed = taken.executed();
        let (index, term) = (taken.index(), taken.term());
        self.store_snapshot(context, Rc::new(taken))?;
        self.state_machine.clear();
        context.observe(snapshot_note(SnapshotEvent::Taken, index, term)?);
        Ok(())
    }

    /// The state machine as the snapshot left it (empty without one), applied and committed through its index.
    fn load_snapshot_state(&mut self) {
        self.values.clear();
        self.sessions.clear();
        self.state_machine.clear();
        if let Some(snapshot) = &self.snapshot {
            self.values.clone_from(snapshot.values());
            self.sessions.load(snapshot);
            self.peak_sessions = self.peak_sessions.max(self.sessions.live());
        }
        self.snapshot_executed = self
            .snapshot
            .as_ref()
            .map_or(0, |snapshot| snapshot.executed());
        self.commit_index = self.snapshot_index();
        self.last_applied = self.snapshot_index();
    }

    /// The membership of the latest configuration entry at or below `index`, kept or compacted; none if none.
    fn configuration_at(&self, index: i64) -> Result<Option<Membership>> {
        let mut i = index;
        while i > self.snapshot_index() {
            if let Some(membership) = self.entry_at(i)?.membership() {
                return Ok(Some(membership.clone()));
            }
            i -= 1;
        }
        Ok(self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.membership().cloned()))
    }

    /// Stores `stored` as this server's snapshot and drops the entries it covers: those after its last entry stay
    /// when the log holds that entry (a compaction, or a leader's snapshot of a prefix of this log), and the whole log
    /// goes otherwise (Figure 5.3).
    fn store_snapshot(&mut self, context: &mut Context<'_>, stored: Rc<Snapshot>) -> Result<()> {
        if stored.index() <= self.last_index() && self.term_at(stored.index())? == stored.term() {
            let covered = (stored.index() - self.snapshot_index()) as usize;
            self.log.drain(..covered);
        } else {
            self.log.clear();
        }
        self.snapshot = Some(Rc::clone(&stored));
        self.write(context, || Write::Install(stored))
    }

    /// The latest membership in the log, else the snapshot's, else the bootstrap's, and where it comes from.
    fn load_membership(&mut self) {
        let first = self.snapshot_index() + 1;
        for (offset, entry) in self.log.iter().enumerate().rev() {
            if let Some(membership) = entry.membership() {
                self.membership = membership.clone();
                self.membership_index = first + offset as i64;
                return;
            }
        }
        match self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.membership().map(|m| (m.clone(), snapshot.index())))
        {
            Some((membership, index)) => {
                self.membership = membership;
                self.membership_index = index;
            }
            None => {
                self.membership = self.bootstrap.clone();
                self.membership_index = 0;
            }
        }
    }

    /// Loads the membership again after the log or snapshot changed, observing it if it changed.
    fn reload_membership(&mut self, context: &mut Context<'_>) {
        let before = self.membership.clone();
        let before_index = self.membership_index;
        self.load_membership();
        if self.membership != before || self.membership_index != before_index {
            context.observe(RaftNote::MembershipAdopted {
                index: self.membership_index,
                membership: self.membership.clone(),
            });
        }
    }

    /// Whether this server may start elections (ADR-0021): it knows a membership, and is a member or does not know
    /// that membership to be committed.
    fn stands(&self, context: &Context<'_>) -> bool {
        !self.membership.is_empty()
            && (self.membership.contains(context.self_id())
                || self.membership_index > self.commit_index)
    }

    /// A follower whose standing changed while handling a message starts or cancels its election timer.
    fn restand(&mut self, context: &mut Context<'_>, stood: bool) -> Result<()> {
        if self.stands(context) != stood {
            self.reset_election_timer(context)?;
        }
        Ok(())
    }

    /// Whether this log holds the entry at `index` with `term`.
    fn has_entry(&self, index: i64, term: i64) -> Result<bool> {
        Ok(index < self.snapshot_index()
            || (index <= self.last_index() && self.term_at(index)? == term))
    }

    fn entry_at(&self, index: i64) -> Result<&LogEntry> {
        if index <= self.snapshot_index() || index > self.last_index() {
            return state(format!(
                "No entry {index} in a log holding {}..{}",
                self.snapshot_index() + 1,
                self.last_index()
            ));
        }
        Ok(&self.log[(index - self.snapshot_index() - 1) as usize])
    }

    /// The term at `index`: the snapshot's at its own index (0 at 0 without one), else the entry's.
    fn term_at(&self, index: i64) -> Result<i64> {
        if index == self.snapshot_index() {
            return Ok(self.snapshot.as_ref().map_or(0, |snapshot| snapshot.term()));
        }
        Ok(self.entry_at(index)?.term())
    }

    /// The position of the last entry.
    pub fn last(&self) -> Result<LogPosition> {
        if self.last_index() == 0 {
            return Ok(LogPosition::EMPTY);
        }
        LogPosition::new(self.last_index(), self.term_at(self.last_index())?)
    }

    /// Drop the entry at `index` and everything after it; committed entries are never dropped.
    fn truncate_from(&mut self, context: &mut Context<'_>, index: i64) -> Result<()> {
        if index <= self.commit_index {
            return impossible(format!("Refusing to truncate committed entry {index}"));
        }
        self.log
            .truncate((index - self.snapshot_index() - 1) as usize);
        self.write(context, || Write::Truncate(index))
    }

    fn has_majority(&self) -> bool {
        self.membership.is_majority(&self.votes_received)
    }

    /// A fresh timeout drawn uniformly from [min, max] on this node's own stream; none, and no draw, for a node
    /// that may not stand (ADR-0021).
    fn reset_election_timer(&mut self, context: &mut Context<'_>) -> Result<()> {
        if !self.stands(context) {
            return context.cancel_timer(ELECTION_TIMER);
        }
        let spread = self.config.election_timeout_max - self.config.election_timeout_min + 1;
        let delay = self.config.election_timeout_min + context.draw(spread)?;
        context.start_timer(ELECTION_TIMER, delay)
    }

    /// The members other than this node: whom it asks for votes.
    fn voters(&self, context: &Context<'_>) -> Vec<NodeId> {
        let me = context.self_id();
        self.membership
            .members()
            .into_iter()
            .filter(|&member| member != me)
            .collect()
    }

    /// Sends `body`, or, with a disk and the rule that a server persists before it answers, holds it while this server
    /// has unsynced writes, in order, until they are synced (ADR-0038; Figure 3.1: persistent state is "Updated on
    /// stable storage before responding to RPCs"). Java wraps the context in a `Gate`; the port holds here, where
    /// every send goes through.
    fn send(&self, context: &mut Context<'_>, destination: NodeId, body: RaftBody) -> Result<()> {
        let body = body.checked()?;
        if !self.config.persist_later && self.disk.as_ref().is_some_and(Disk::dirty) {
            self.outbox.borrow_mut().push((destination, body));
            return Ok(());
        }
        context.send(destination, body)
    }

    /// ADR-0038: the durable state in memory, as the disk should hold it once synced.
    fn image(&self) -> Image {
        Image {
            term: self.current_term,
            vote: self.voted_for,
            snapshot: self.snapshot.clone(),
            log: self.log.clone(),
        }
    }

    /// ADR-0038: records a change to the durable state on the disk, if any; the first write since a sync starts one.
    /// The write is built only with a disk.
    fn write(&mut self, context: &mut Context<'_>, write: impl FnOnce() -> Write) -> Result<()> {
        if let Some(disk) = &mut self.disk {
            if disk.write(write()) {
                context.start_timer(SYNC_TIMER, i64::from(self.config.disk_delay))?;
            }
        }
        Ok(())
    }

    /// ADR-0038: whether this server's writes count as durable as soon as made: without a disk, when it answers before
    /// it persists, or when it has nothing unsynced.
    fn persists_at_once(&self) -> bool {
        self.config.persist_later || self.disk.as_ref().is_none_or(|disk| !disk.dirty())
    }

    /// ADR-0038: the sync completes. Every write so far is durable; the messages held for it leave, in order; a leader
    /// that counts itself only for synced entries (§10.2.1) may now commit more; and a candidate whose own vote, now
    /// synced, is a majority of its membership leads.
    fn sync(&mut self, context: &mut Context<'_>) -> Result<()> {
        let image = self.image();
        self.disk
            .as_mut()
            .expect("a sync needs a disk")
            .sync(&image)?;
        let held = std::mem::take(&mut *self.outbox.borrow_mut());
        for (destination, body) in held {
            self.send(context, destination, body)?;
        }
        if self.role == Role::Leader && !self.config.persist_later {
            self.advance_commit_index(context)?;
        }
        if self.role == Role::Candidate && self.has_majority() {
            self.become_leader(context)?;
        }
        Ok(())
    }

    /// §10.2.1 (ADR-0038): whether this leader counts itself as storing the entry at `index` of its term: once its disk
    /// holds the entry; at once without a disk, or when it answers before it persists.
    fn stores_durably(&self, index: i64) -> Result<bool> {
        Ok(match &self.disk {
            Some(disk) if !self.config.persist_later => {
                disk.synced().holds(index, self.term_at(index)?)
            }
            _ => true,
        })
    }

    /// ADR-0038: after a crash, the durable state is what the disk holds, with none of the unsynced writes or, with torn
    /// writes, a prefix of them of a length drawn uniformly from none to all; observed when there were any.
    fn restore(&mut self, context: &mut Context<'_>) -> Result<()> {
        let unsynced = self.unsynced_writes();
        if unsynced == 0 {
            return Ok(());
        }
        let kept = if self.config.torn_writes {
            context.draw_disk(unsynced as i64 + 1)? as usize
        } else {
            0
        };
        let restored = self
            .disk
            .as_mut()
            .expect("unsynced writes need a disk")
            .restore(kept)?
            .clone();
        self.current_term = restored.term;
        self.voted_for = restored.vote;
        self.snapshot = restored.snapshot;
        self.log = restored.log;
        context.observe(disk_restored(
            kept as i64,
            (unsynced - kept) as i64,
            self.current_term,
            self.voted_for,
            self.last_index(),
        )?);
        self.reload_membership(context);
        Ok(())
    }

    /// ADR-0038 (item 6): the end of a callback. A server that answers before it persists halts when the callback met
    /// one of the two states Raft rules out that lost writes can lead it into ([`Error::Impossible`]); every other
    /// failure, and under the rule or without a disk every failure, fails the run.
    fn guarded(&mut self, context: &mut Context<'_>, outcome: Result<()>) -> Result<()> {
        match outcome {
            Err(Error::Impossible(reason)) if self.config.persist_later => {
                self.halt(context, reason)
            }
            other => other,
        }
    }

    /// ADR-0038: stops for the rest of the run, noting the check's message: no timers, no role, nothing more done.
    fn halt(&mut self, context: &mut Context<'_>, reason: String) -> Result<()> {
        self.halted = true;
        for timer in [
            ELECTION_TIMER,
            HEARTBEAT_TIMER,
            QUORUM_TIMER,
            TRANSFER_TIMER,
            CATCHUP_TIMER,
            READ_INDEX_TIMER,
            SYNC_TIMER,
        ] {
            context.cancel_timer(timer)?;
        }
        self.role = Role::Follower;
        self.leader = None;
        context.observe(RaftNote::Halted(reason));
        self.observe(context);
        Ok(())
    }

    /// Notes the state when it differs from the last one noted.
    fn observe(&mut self, context: &mut Context<'_>) {
        let current = self.state();
        if self.last_observed != Some(current) {
            context.observe(RaftNote::State(current));
            self.last_observed = Some(current);
        }
    }
}

/// A server on the network, shared with its cluster, which reads its state between runs.
pub(crate) struct Server(pub Rc<RefCell<RaftNode>>);

impl NodeBehavior<Raft> for Server {
    fn on_start(&mut self, context: &mut NodeContext<'_, Raft>) -> Result<()> {
        self.0.borrow_mut().on_start(context)
    }

    fn on_message(
        &mut self,
        context: &mut NodeContext<'_, Raft>,
        message: &Message<RaftBody>,
    ) -> Result<()> {
        self.0.borrow_mut().on_message(context, message)
    }

    fn on_timer(&mut self, context: &mut NodeContext<'_, Raft>, timer: &str) -> Result<()> {
        self.0.borrow_mut().on_timer(context, timer)
    }

    fn on_recover(&mut self, context: &mut NodeContext<'_, Raft>) -> Result<()> {
        self.0.borrow_mut().on_recover(context)
    }

    fn on_input(&mut self, context: &mut NodeContext<'_, Raft>, input: &RaftBody) -> Result<()> {
        self.0.borrow_mut().on_input(context, input)
    }
}

/// A state Raft rules out, met at one of the two checks lost writes can reach (ADR-0038).
fn impossible<T>(message: String) -> Result<T> {
    Err(Error::Impossible(message))
}

/// A reading as Java's `long` ticks.
fn ticks(time: SimTime) -> Result<i64> {
    i64::try_from(time.ticks()).map_err(|_| crate::error::Error::State("A tick beyond i64".into()))
}
