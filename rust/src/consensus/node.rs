//! One Raft server (ADR-0008, ADR-0009): leader election, log replication, commitment, and applying committed
//! entries, as Java's `RaftNode` does them, with PreVote (ADR-0012), CheckQuorum (ADR-0013), and clients on the
//! network with implicit sessions (ADR-0016), their reads at the leader, `LOCAL` or `READ_INDEX` (ADR-0018),
//! leadership transfer (ADR-0019), whole snapshots (ADR-0020), and membership changes one server at a time with the
//! vote lease (ADR-0021). The methods keep the Java names and order so the two can be read side by side; the other
//! options (snapshots in chunks or anchored, joint consensus and catching up ahead, registered sessions, follower,
//! lease, batched, and serializable reads, disks) come with the milestones that port them (ADR-0041).

use super::invariants::AppliedState;
use super::snapshot::Snapshot;
use super::values::{
    apply_command, snapshot_note, transfer_note, AbortReason, ChangeRefusal, LogEntry, LogPosition,
    Membership, MembershipChange, Raft, RaftBody, RaftConfig, RaftNote, RaftState, ReadMode,
    RequestId, Role, SnapshotEvent, TransferRefusal, NOOP,
};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, exact, state, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub const ELECTION_TIMER: &str = "election";
pub const HEARTBEAT_TIMER: &str = "heartbeat";
/// A leader's CheckQuorum period; started only with CheckQuorum (ADR-0013).
pub const QUORUM_TIMER: &str = "quorum";
/// A leader's bound on one leadership transfer (ADR-0019).
pub const TRANSFER_TIMER: &str = "transfer";
/// How long a leader waits for a new server to make progress before aborting its addition (ADR-0021).
pub const CATCHUP_TIMER: &str = "catchup";
/// Catch-up rounds a new server gets before its addition is aborted (Ongaro 2014, §4.2.1).
pub const CATCHUP_ROUNDS: i32 = 10;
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

/// A client's `READ_INDEX` query a leader holds (ADR-0018): until it commits an entry of its term, then until a
/// majority echoes the probe round started for it. Follower reads (ADR-0022) come later.
#[derive(Debug, Clone)]
struct PendingRead {
    client: NodeId,
    sequence: i64,
    key: String,
    /// The probe round started for it; 0 until then.
    round: i64,
    /// The commit index when it was served (step 2 of Ongaro's §6.4).
    read_index: i64,
    /// The peers that echoed its round or a later one.
    confirmed: BTreeSet<NodeId>,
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
    /// ADR-0016: the numbers each client's implicit session has executed, part of the state machine, so that a
    /// retry with the same number is ignored. Floors (ADR-0022) and registered sessions (ADR-0023) come later.
    sessions: BTreeMap<NodeId, BTreeSet<i64>>,
    /// The last time this server heard from a leader, by its own clock.
    last_leader_contact: Option<SimTime>,
    // Leader state.
    next_index: BTreeMap<NodeId, i64>,
    match_index: BTreeMap<NodeId, i64>,
    /// ADR-0034: the highest index this leader sent each peer.
    sent_index: BTreeMap<NodeId, i64>,
    leader_since: Option<SimTime>,
    /// CheckQuorum (ADR-0013): the servers that answered this leader since its last check.
    heard_since_check: BTreeSet<NodeId>,
    /// ADR-0018: `READ_INDEX` queries waiting for this leader's first commit in its term.
    awaiting_commit: Vec<PendingRead>,
    /// ADR-0018: `READ_INDEX` queries waiting for a majority to confirm their probe round.
    awaiting_confirmation: Vec<PendingRead>,
    /// The latest probe round this incarnation started; rounds only grow.
    probe_round: i64,
    /// ADR-0019: the member this leader is handing its leadership to, while it does.
    transfer_target: Option<NodeId>,
    /// Whether the current transfer's `TimeoutNow` has gone out; it is sent once.
    timeout_now_sent: bool,
    /// ADR-0021: the membership change this leader is making, as started (its term and the change); none when none.
    pending_change: Option<(i64, MembershipChange)>,
    /// The server an addition is catching up, until its configuration entry is appended; empty otherwise. A set, as
    /// in Java, where a joint change (ADR-0032, a later milestone) catches several up together.
    learners: BTreeSet<NodeId>,
    /// The learners' catch-up round, from 1, when it started, and the leader's last index then.
    round: i32,
    round_start: SimTime,
    round_target: i64,
    /// Whether the change may append its configuration entry: a removal at once, an addition once caught up.
    ready: bool,
    /// The index of the change's configuration entry once appended; 0 before.
    change_index: i64,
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
            sessions: BTreeMap::new(),
            last_leader_contact: None,
            next_index: BTreeMap::new(),
            match_index: BTreeMap::new(),
            sent_index: BTreeMap::new(),
            leader_since: None,
            heard_since_check: BTreeSet::new(),
            awaiting_commit: Vec::new(),
            awaiting_confirmation: Vec::new(),
            probe_round: 0,
            transfer_target: None,
            timeout_now_sent: false,
            pending_change: None,
            learners: BTreeSet::new(),
            round: 0,
            round_start: SimTime::ZERO,
            round_target: 0,
            ready: false,
            change_index: 0,
            last_observed: None,
        };
        node.load_membership();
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

    /// The log as the disk holds it: the log itself, without a disk (ADR-0038).
    pub fn stored_log(&self) -> &[LogEntry] {
        self.log()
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
            sessions: self.sessions.clone(),
            executed: self.executed_count(),
        }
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

    /// Keeps term, vote, and log; resets every volatile field, then starts as a follower.
    pub fn on_recover(&mut self, context: &mut Context<'_>) -> Result<()> {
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
        self.probe_round = 0;
        self.transfer_target = None;
        self.clear_change();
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
        let body = message.body();
        let sender = message.source();
        match body {
            RaftBody::ClientRequest { sequence, command } => {
                return self.on_client_request(context, sender, *sequence, command);
            }
            RaftBody::ClientQuery {
                sequence,
                key,
                mode,
            } => {
                return self.on_client_query(context, sender, *sequence, key, *mode);
            }
            RaftBody::ClientCommand { .. }
            | RaftBody::TransferLeadership { .. }
            | RaftBody::Change(_)
            | RaftBody::ClientReply { .. }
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
                    return context.send(sender, reply);
                }
            }
        }
        // Any newer term: adopt it, forget the old vote, and follow. A pre-vote request proposes a term nobody holds
        // yet, and a grant echoes it, so neither counts.
        if body.term() > self.current_term && !is_proposal(body) {
            self.current_term = body.term();
            self.voted_for = None;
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
            RaftBody::InstallSnapshot { term, snapshot } => {
                self.on_install_snapshot(context, sender, *term, snapshot)?
            }
            RaftBody::ClientCommand { .. }
            | RaftBody::TransferLeadership { .. }
            | RaftBody::Change(_)
            | RaftBody::ClientRequest { .. }
            | RaftBody::ClientReply { .. }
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
            RaftBody::Change(change) => self.start_change(context, *change),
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
        self.timeout_now_sent = false;
        context.observe(transfer_note(self.current_term, target, true)?);
        context.start_timer(TRANSFER_TIMER, self.config.election_timeout_min)?;
        if self.match_index[&target] < self.last_index() {
            self.send_append_entries(context, target)?; // its reply hands over once it shows the target caught up
        }
        self.hand_over_if_caught_up(context)
    }

    /// A leader already transferring or changing the membership (ADR-0021) accepts no transfer; a joint
    /// configuration, or an uncommitted configuration entry of its own term, is a change in progress too (ADR-0032).
    fn transfer_busy(&self) -> bool {
        self.transfer_target.is_some()
            || self.pending_change.is_some()
            || self.membership.is_joint()
            || self.own_configuration_uncommitted()
    }

    /// ADR-0021: a leader with no change or transfer in progress, and in its own simple membership, with no
    /// configuration entry of its own uncommitted, starts a change that changes the membership, unless it would remove
    /// the last member. An addition first catches the new server up from the first entry (or the snapshot), in
    /// rounds; a removal is ready at once.
    fn start_change(
        &mut self,
        context: &mut Context<'_>,
        requested: MembershipChange,
    ) -> Result<()> {
        let server = requested.server();
        if !self.servers.contains(&server) {
            return argument(format!(
                "Membership change for {server}, which is not a server"
            ));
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
        self.pending_change = Some((self.current_term, requested));
        context.observe(RaftNote::MembershipChangeStarted {
            term: self.current_term,
            change: requested,
        });
        let MembershipChange::AddServer(added) = requested else {
            // A removal: ready at once.
            self.ready = true;
            if self.append_configuration_if_ready(context)? {
                self.replicate_to_all(context)?;
            }
            return Ok(());
        };
        self.learners.insert(added);
        self.next_index.insert(added, 1); // the leader cannot know its log, so it starts from the beginning
        self.match_index.insert(added, 0);
        self.round = 1;
        self.round_start = context.now()?;
        self.round_target = self.last_index();
        context.start_timer(CATCHUP_TIMER, self.config.election_timeout_min)?;
        self.send_append_entries(context, added)?;
        let last = self.last_index();
        self.catch_up(context, false)?;
        if self.last_index() > last {
            self.replicate_to_all(context)?;
        }
        Ok(())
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

    /// §4.2.1: the learner's progress restarts the catch-up timer. A round ends once the learner holds the leader's
    /// last index from the round's start: within the minimum election timeout, the change is ready; otherwise the
    /// next round starts, unless this was the last, which aborts the change.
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
        let Some((_, change)) = self.pending_change else {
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
        self.change_index = self.last_index() + 1;
        let entry = LogEntry::configuration(self.current_term, next)?;
        self.append_as_leader(context, entry)?;
        Ok(true)
    }

    /// Ends the change in progress without committing it; its learner is no longer replicated to.
    fn abort_change(&mut self, context: &mut Context<'_>, reason: AbortReason) -> Result<()> {
        let (term, change) = self
            .pending_change
            .expect("only a change in progress is aborted");
        context.observe(RaftNote::MembershipChangeAborted {
            term,
            change,
            reason,
        });
        context.cancel_timer(CATCHUP_TIMER)?;
        for learner in std::mem::take(&mut self.learners) {
            self.forget(learner);
        }
        self.clear_change();
        Ok(())
    }

    /// A server this leader no longer replicates to.
    fn forget(&mut self, server: NodeId) {
        self.next_index.remove(&server);
        self.match_index.remove(&server);
        self.sent_index.remove(&server);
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
        client: NodeId,
        sequence: i64,
        command: &str,
    ) -> Result<()> {
        if self.servers.contains(&client) {
            return argument(format!("Client request from server {client}"));
        }
        if !self.accepts_clients() {
            let reply = RaftBody::ClientReply {
                sequence,
                applied: false,
                leader_hint: self.hint(),
            };
            return self.send(context, client, reply);
        }
        let id = RequestId::new(client, sequence)?;
        self.append_command(context, command, Some(id))?;
        self.replicate_to_all(context)
    }

    /// ADR-0018: a non-leader refuses with its hint. A leader answers a `LOCAL` query at once; it holds a `READ_INDEX`
    /// one until it has committed an entry of its term (step 1 of Ongaro's §6.4) and a majority has confirmed a probe
    /// round started for it (steps 2-3).
    fn on_client_query(
        &mut self,
        context: &mut Context<'_>,
        client: NodeId,
        sequence: i64,
        key: &str,
        mode: ReadMode,
    ) -> Result<()> {
        if self.servers.contains(&client) {
            return argument(format!("Client query from server {client}"));
        }
        if !matches!(mode, ReadMode::Local | ReadMode::ReadIndex) {
            return state(format!(
                "{} reads come with later milestones (ADR-0041); the Java program serves them",
                mode.label()
            ));
        }
        if !self.accepts_clients() {
            let reply = RaftBody::QueryReply {
                sequence,
                answered: false,
                value: None,
                index: 0,
                leader_hint: self.hint(),
            };
            return self.send(context, client, reply);
        }
        let read = PendingRead {
            client,
            sequence,
            key: key.to_string(),
            round: 0,
            read_index: 0,
            confirmed: BTreeSet::new(),
        };
        if mode == ReadMode::Local {
            return self.answer(context, &read);
        }
        if self.term_at(self.commit_index)? != self.current_term {
            self.awaiting_commit.push(read);
            Ok(())
        } else {
            self.serve(context, vec![read])
        }
    }

    /// After a commit in this term: each read has its index fixed now (step 2) and waits for a round. Lease reads
    /// (ADR-0024) and batched rounds (ADR-0027) come later.
    fn serve(&mut self, context: &mut Context<'_>, mut reads: Vec<PendingRead>) -> Result<()> {
        for read in &mut reads {
            read.read_index = self.commit_index;
        }
        self.start_probe(context, reads)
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
        Ok(())
    }

    /// Steps 4 and 5: this leader applies as it commits, so its state is already at the read index.
    fn answer(&self, context: &mut Context<'_>, read: &PendingRead) -> Result<()> {
        if self.last_applied < read.read_index {
            return state(format!(
                "Applied index {} is behind read index {}",
                self.last_applied, read.read_index
            ));
        }
        let reply = RaftBody::QueryReply {
            sequence: read.sequence,
            answered: true,
            value: self.values.get(&read.key).cloned(),
            index: self.last_applied,
            leader_hint: Some(context.self_id()),
        };
        self.send(context, read.client, reply)
    }

    /// A read this leader can no longer serve is refused, with no hint: its successor is not known yet.
    fn refuse(&self, context: &mut Context<'_>, read: &PendingRead) -> Result<()> {
        let reply = RaftBody::QueryReply {
            sequence: read.sequence,
            answered: false,
            value: None,
            index: 0,
            leader_hint: None,
        };
        self.send(context, read.client, reply)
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
        context.send(candidate, reply)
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
                self.truncate_from(index)?;
            }
            self.log.push(entry.clone());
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
    /// index either way.
    fn on_install_snapshot(
        &mut self,
        context: &mut Context<'_>,
        sender: NodeId,
        term: i64,
        offered: &Rc<Snapshot>,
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
        if offered.index() > self.commit_index {
            self.store_snapshot(Rc::clone(offered))?;
            self.load_snapshot_state();
            context.observe(snapshot_note(
                SnapshotEvent::Installed,
                offered.index(),
                offered.term(),
            )?);
            self.reload_membership(context);
        }
        self.restand(context, stood)?;
        self.send(
            context,
            sender,
            RaftBody::AppendReply {
                term: self.current_term,
                success: true,
                match_index: offered.index(),
                probe: 0,
            },
        )
    }

    /// The sender leads this node's term: a candidate or pre-candidate steps down, and the election timer restarts.
    fn follow_leader(&mut self, context: &mut Context<'_>, sender: NodeId) -> Result<()> {
        if self.role == Role::Leader || self.leader.is_some_and(|known| known != sender) {
            // ADR-0038: a state Raft rules out; without a disk it fails the run.
            let first = if self.role == Role::Leader {
                context.self_id()
            } else {
                self.leader.expect("checked above")
            };
            return state(format!(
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
        self.confirm_reads(context, follower, probe)?;
        if success {
            let before = self.match_index[&follower];
            let learning = self.learners.contains(&follower);
            let slowest = if learning { self.slowest_learner() } else { 0 };
            let matched = before.max(reply_match);
            self.match_index.insert(follower, matched);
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
        self.votes_received.clear();
        self.votes_received.insert(context.self_id());
        self.leader = None;
        self.reset_election_timer(context)?;
        if self.has_majority() {
            return self.become_leader(context);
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
        self.sent_index.clear(); // ADR-0034: a new leadership has sent nothing yet
        context.cancel_timer(ELECTION_TIMER)?;
        self.next_index.clear();
        self.match_index.clear();
        for peer in self.voters(context) {
            self.next_index.insert(peer, self.last_index() + 1);
            self.match_index.insert(peer, 0);
        }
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
    /// configuration entry's membership takes effect at once (ADR-0021).
    fn append_as_leader(&mut self, context: &mut Context<'_>, entry: LogEntry) -> Result<()> {
        let membership = entry.membership().cloned();
        context.observe(RaftNote::Appended {
            index: self.last_index() + 1,
            term: self.current_term,
            command: entry.command().to_string(),
            membership: membership.clone(),
        });
        self.log.push(entry);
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

    /// To every server this leader replicates to: the other members, and its learner (ADR-0021).
    fn replicate_to_all(&mut self, context: &mut Context<'_>) -> Result<()> {
        let peers: Vec<NodeId> = self.next_index.keys().copied().collect();
        for peer in peers {
            self.send_append_entries(context, peer)?;
        }
        Ok(())
    }

    /// Entries from the peer's next index (at most a batch), after the entry they must follow; the snapshot instead
    /// when the peer needs entries it replaced (ADR-0020).
    fn send_append_entries(&mut self, context: &mut Context<'_>, peer: NodeId) -> Result<()> {
        if self.next_index[&peer] <= self.snapshot_index() {
            return self.send_snapshot(context, peer);
        }
        let previous = (self.next_index[&peer] - 1).max(self.snapshot_index());
        let from = (previous - self.snapshot_index()) as usize;
        let to = self.log.len().min(from + MAX_ENTRIES_PER_MESSAGE);
        let entries = self.log[from..to].to_vec();
        // ADR-0018: the round reads wait for; lease rounds (ADR-0024) come later.
        let probe = if self.awaiting_confirmation.is_empty() {
            0
        } else {
            self.probe_round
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

    /// The snapshot, whole in one message, to a peer that needs it (ADR-0020); chunks (ADR-0034) come later.
    fn send_snapshot(&mut self, context: &mut Context<'_>, peer: NodeId) -> Result<()> {
        let Some(snapshot) = &self.snapshot else {
            return state(format!("No snapshot to send {peer}"));
        };
        let body = RaftBody::InstallSnapshot {
            term: self.current_term,
            snapshot: Rc::clone(snapshot),
        };
        self.send(context, peer, body)
    }

    /// Commit the highest entry of the current term stored on a majority of the membership, counting this leader
    /// if a member (Raft section 5.4.2). Earlier-term entries commit only underneath it.
    fn advance_commit_index(&mut self, context: &mut Context<'_>) -> Result<()> {
        let mut n = self.last_index();
        while n > self.commit_index && self.term_at(n)? == self.current_term {
            let mut stored = BTreeSet::new();
            stored.insert(context.self_id()); // without a disk, every write is durable at once (ADR-0038)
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

    /// ADR-0021: the change whose configuration entry committed ends; a leader outside its committed membership
    /// steps down (§4.2.2); and a change waiting for a commit in this term appends its entry. Leaving a committed
    /// joint configuration (ADR-0032) comes with its milestone.
    fn after_commit(&mut self, context: &mut Context<'_>) -> Result<()> {
        if self.membership.is_joint() && self.membership_index <= self.commit_index {
            return state(format!(
                "Joint configuration {} committed; joint consensus comes with a later milestone (ADR-0041)",
                self.membership
            ));
        }
        if let Some((term, change)) = self.pending_change {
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

    /// Apply committed entries in index order to the state machine, noting each. A request its client's session has
    /// already executed is ignored (ADR-0016). The leader that appended a request's entry, which is an entry of its
    /// own term, answers the client. Then compact, if the threshold is reached (ADR-0020).
    fn apply(&mut self, context: &mut Context<'_>) -> Result<()> {
        while self.last_applied < self.commit_index {
            self.last_applied += 1;
            let index = self.last_applied;
            let entry = self.entry_at(index)?.clone();
            let runs = match entry.request() {
                Some(request) => self
                    .sessions
                    .entry(request.client())
                    .or_default()
                    .insert(request.sequence()),
                None => true,
            };
            if runs {
                self.state_machine.push(entry.command().to_string());
                apply_command(&mut self.values, entry.command());
            }
            context.observe(RaftNote::Applied {
                index,
                term: entry.term(),
                command: entry.command().to_string(),
                request: entry.request(),
                duplicate: !runs,
                membership: entry.membership().cloned(),
            });
            if let Some(request) = entry.request() {
                if self.role == Role::Leader && entry.term() == self.current_term {
                    let reply = RaftBody::ClientReply {
                        sequence: request.sequence(),
                        applied: true,
                        leader_hint: Some(context.self_id()),
                    };
                    self.send(context, request.client(), reply)?;
                }
            }
        }
        self.compact_if_due(context)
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
            self.sessions.clone(),
            self.executed_count(),
            self.configuration_at(self.last_applied)?,
            0,
        )?;
        self.snapshot_executed = taken.executed();
        let (index, term) = (taken.index(), taken.term());
        self.store_snapshot(Rc::new(taken))?;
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
            self.sessions.clone_from(snapshot.sessions());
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
    fn store_snapshot(&mut self, stored: Rc<Snapshot>) -> Result<()> {
        if stored.index() <= self.last_index() && self.term_at(stored.index())? == stored.term() {
            let covered = (stored.index() - self.snapshot_index()) as usize;
            self.log.drain(..covered);
        } else {
            self.log.clear();
        }
        self.snapshot = Some(stored);
        Ok(())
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
    fn truncate_from(&mut self, index: i64) -> Result<()> {
        if index <= self.commit_index {
            return state(format!("Refusing to truncate committed entry {index}"));
        }
        self.log
            .truncate((index - self.snapshot_index() - 1) as usize);
        Ok(())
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

    fn send(&self, context: &mut Context<'_>, destination: NodeId, body: RaftBody) -> Result<()> {
        context.send(destination, body.checked()?)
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
