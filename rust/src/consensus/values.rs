//! Raft's values: roles, states, log entries and positions, memberships, the configuration, what a server notes in
//! the trace, and the messages servers exchange (ADR-0008, ADR-0009). Each `Display` is the Java record's
//! `toString`, since the trace prints them.

use super::snapshot::Snapshot;
use crate::core::NodeId;
use crate::error::{argument, state, Result};
use crate::network::{MessageBody, Protocol};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

/// The Raft protocol on the simulated network: its messages and its notes.
#[derive(Debug)]
pub struct Raft;

impl Protocol for Raft {
    type Body = RaftBody;
    type Note = RaftNote;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Follower,
    PreCandidate,
    Candidate,
    Leader,
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Role::Follower => "FOLLOWER",
            Role::PreCandidate => "PRE_CANDIDATE",
            Role::Candidate => "CANDIDATE",
            Role::Leader => "LEADER",
        })
    }
}

/// Java's `String.valueOf` for an optional node: its name, or `null`.
pub(crate) struct Named(pub Option<NodeId>);

impl fmt::Display for Named {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(node) => write!(f, "{node}"),
            None => f.write_str("null"),
        }
    }
}

/// A server's term, role, vote, and known leader, as it notes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaftState {
    pub term: i64,
    pub role: Role,
    pub voted_for: Option<NodeId>,
    pub leader: Option<NodeId>,
}

impl fmt::Display for RaftState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "RaftState[term={}, role={}, votedFor={}, leader={}]",
            self.term,
            self.role,
            Named(self.voted_for),
            Named(self.leader)
        )
    }
}

/// A client request's identity (ADR-0016): its client and number, and since ADR-0022 the client's acknowledged
/// `floor` when it sent this copy: the lowest number among its writes still without a success reply, or 0 for none.
/// Since ADR-0023 a request names its client's registered `session`, the index of its registration entry, or 0 for
/// the implicit session every client has. Since ADR-0028 a request from a client with FIFO order may name, in
/// `after`, the number of the client's write just before it, in the same session: its [`RequestId::predecessor`]. It
/// prints as `n7#3, session=2, floor=2, after=2`, each part only when set; [`RequestId::identity`] names the request
/// itself, whatever floor, predecessor, and seen index a copy carried. Since ADR-0036 a request from a client that
/// tracks what it has seen carries `seen`, the highest log index the client had seen when it sent this copy, printed
/// as `, seen=12`, last and only when present: the leader that applies the entry then answers with the entry's index.
/// The order is Java's: client, session, number, floor, predecessor, then seen index, absent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RequestId {
    client: NodeId,
    session: i64,
    sequence: i64,
    floor: i64,
    after: i64,
    seen: Option<i64>,
}

impl RequestId {
    pub fn new(client: NodeId, sequence: i64) -> Result<RequestId> {
        RequestId::with_floor(client, sequence, 0)
    }

    /// A request that carries its client's acknowledged floor (ADR-0022).
    pub fn with_floor(client: NodeId, sequence: i64, floor: i64) -> Result<RequestId> {
        RequestId::in_session(client, sequence, floor, 0)
    }

    /// A request in a registered session (ADR-0023), 0 for the implicit one, with Java's checks in its order.
    pub fn in_session(
        client: NodeId,
        sequence: i64,
        floor: i64,
        session: i64,
    ) -> Result<RequestId> {
        RequestId::naming(client, sequence, floor, session, 0)
    }

    /// A request that names the client's write before it, `after`, or 0 for none (ADR-0028), with Java's checks in
    /// its order.
    pub fn naming(
        client: NodeId,
        sequence: i64,
        floor: i64,
        session: i64,
        after: i64,
    ) -> Result<RequestId> {
        if sequence < 1 {
            return argument("Sequence numbers start at 1");
        }
        require_floor(sequence, floor)?;
        if session < 0 {
            return argument(format!(
                "A session is 0 (implicit) or the index that registered it, not {session}"
            ));
        }
        require_after(sequence, floor, after)?;
        Ok(RequestId {
            client,
            session,
            sequence,
            floor,
            after,
            seen: None,
        })
    }

    /// The same request carrying the index its client had seen, or none for a client that does not track (ADR-0036).
    pub fn seeing(self, seen: Option<i64>) -> Result<RequestId> {
        require_seen(seen)?;
        Ok(RequestId { seen, ..self })
    }

    /// The index the client had seen when it sent this copy, for a client that tracks it (ADR-0036).
    pub fn seen(&self) -> Option<i64> {
        self.seen
    }

    /// The number of the write this copy names as the one before it, or 0 for none (ADR-0028).
    pub fn after(&self) -> i64 {
        self.after
    }

    /// ADR-0028: the write this copy names as the one before it, as its identity; `None` when it names none.
    pub fn predecessor(&self) -> Option<RequestId> {
        (self.after != 0).then_some(RequestId {
            client: self.client,
            session: self.session,
            sequence: self.after,
            floor: 0,
            after: 0,
            seen: None,
        })
    }

    /// The registered session the request is in, or 0 for its client's implicit one (ADR-0023).
    pub fn session(&self) -> i64 {
        self.session
    }

    pub fn client(&self) -> NodeId {
        self.client
    }

    pub fn sequence(&self) -> i64 {
        self.sequence
    }

    /// The client's acknowledged floor when it sent this copy, or 0 for none (ADR-0022).
    pub fn floor(&self) -> i64 {
        self.floor
    }

    /// The request itself, whatever floor, predecessor, and seen index this copy carried: client, session, and
    /// number.
    pub fn identity(&self) -> RequestId {
        RequestId {
            floor: 0,
            after: 0,
            seen: None,
            ..*self
        }
    }
}

/// ADR-0036: an index a client has seen is absent, or 0 and above.
pub fn require_seen(seen: Option<i64>) -> Result<()> {
    match seen {
        Some(index) if index < 0 => {
            argument(format!("A client has seen index 0 or above, not {index}"))
        }
        _ => Ok(()),
    }
}

/// `, seen=X` for a present index, nothing otherwise: Java's `toString`s print it last and only when present.
struct Seen(Option<i64>);

impl fmt::Display for Seen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(index) => write!(f, ", seen={index}"),
            None => Ok(()),
        }
    }
}

/// ADR-0028's checks on a predecessor, shared by requests and their identities.
fn require_after(sequence: i64, floor: i64, after: i64) -> Result<()> {
    if after < 0 {
        return argument(format!(
            "A request names no earlier write (0) or its number, not {after} (ADR-0028)"
        ));
    }
    if after > 0 && (after >= sequence || floor < 1 || floor > after) {
        return argument(format!(
            "A request that names write {after} needs a lower number than its {sequence} and a floor from 1 to \
             {after}, not {floor} (ADR-0028)"
        ));
    }
    Ok(())
}

fn require_floor(sequence: i64, floor: i64) -> Result<()> {
    if floor < 0 || floor > sequence {
        return argument(format!(
            "A floor is 0 (none) or between 1 and the sequence number {sequence}, not {floor}"
        ));
    }
    Ok(())
}

impl fmt::Display for RequestId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.client, self.sequence)?;
        if self.session != 0 {
            write!(f, ", session={}", self.session)?;
        }
        if self.floor != 0 {
            write!(f, ", floor={}", self.floor)?;
        }
        if self.after != 0 {
            write!(f, ", after={}", self.after)?;
        }
        write!(f, "{}", Seen(self.seen))
    }
}

/// One log entry: the term its leader appended it in, its command, the client request it came from, if any
/// (ADR-0016), and for a configuration entry its membership (ADR-0021). With a session timeout (ADR-0023) the leader
/// stamps each entry with the tick it appended it at: `time`, 0 for none, printed only when set. A registration entry
/// carries its client's request in no session; a keep-alive entry a request in a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    term: i64,
    command: String,
    request: Option<RequestId>,
    membership: Option<Membership>,
    time: i64,
}

impl LogEntry {
    pub fn new(term: i64, command: impl Into<String>) -> Result<LogEntry> {
        LogEntry::with_request(term, command, None)
    }

    /// An entry from a client request, or from none.
    pub fn with_request(
        term: i64,
        command: impl Into<String>,
        request: Option<RequestId>,
    ) -> Result<LogEntry> {
        LogEntry::of(term, command, request, None)
    }

    /// A configuration entry (ADR-0021): command `config`, no client request, and the membership it makes.
    pub fn configuration(term: i64, membership: Membership) -> Result<LogEntry> {
        LogEntry::of(term, CONFIG, None, Some(membership))
    }

    /// Any entry, with Java's checks in its order.
    pub fn of(
        term: i64,
        command: impl Into<String>,
        request: Option<RequestId>,
        membership: Option<Membership>,
    ) -> Result<LogEntry> {
        let command = command.into();
        if term < 1 {
            return argument("Log entries are created in terms >= 1");
        }
        if membership.is_some() && (command != CONFIG || request.is_some()) {
            return argument(format!(
                "A configuration entry has command {CONFIG} and no client request"
            ));
        }
        if command == REGISTER && request.is_none_or(|request| request.session() != 0) {
            return argument("A registration entry has the client's request, in no session");
        }
        if command == KEEPALIVE && request.is_none_or(|request| request.session() == 0) {
            return argument("A keep-alive entry has a request in a session");
        }
        Ok(LogEntry {
            term,
            command,
            request,
            membership,
            time: 0,
        })
    }

    /// The same entry stamped with the tick its leader appended it at (ADR-0023).
    pub fn at(mut self, tick: i64) -> Result<LogEntry> {
        if tick < 0 {
            return argument("An entry's time is 0 (none) or the tick its leader appended it at");
        }
        self.time = tick;
        Ok(self)
    }

    /// The tick its leader appended it at, or 0 without a session timeout (ADR-0023).
    pub fn time(&self) -> i64 {
        self.time
    }

    pub fn term(&self) -> i64 {
        self.term
    }

    pub fn command(&self) -> &str {
        &self.command
    }

    pub fn request(&self) -> Option<RequestId> {
        self.request
    }

    /// The membership a configuration entry makes (ADR-0021); none for any other entry.
    pub fn membership(&self) -> Option<&Membership> {
        self.membership.as_ref()
    }
}

impl fmt::Display for LogEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LogEntry[term={}, command={}", self.term, self.command)?;
        if let Some(request) = self.request {
            write!(f, ", request={request}")?;
        }
        if let Some(membership) = &self.membership {
            write!(f, ", membership={membership}")?;
        }
        if self.time != 0 {
            write!(f, ", time={}", self.time)?;
        }
        f.write_str("]")
    }
}

/// Java's `List.toString`: `[a, b]`.
pub(crate) struct Listed<'a, T>(pub &'a [T]);

impl<T: fmt::Display> fmt::Display for Listed<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[")?;
        for (i, item) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{item}")?;
        }
        f.write_str("]")
    }
}

/// The index and term of a log's last entry; (0, 0) for an empty log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogPosition {
    pub index: i64,
    pub term: i64,
}

impl LogPosition {
    pub const EMPTY: LogPosition = LogPosition { index: 0, term: 0 };

    pub fn new(index: i64, term: i64) -> Result<LogPosition> {
        if index < 0 || term < 0 {
            return argument("Log index and term must be non-negative");
        }
        if (index == 0) != (term == 0) {
            return argument("Only an empty log has index 0 and term 0");
        }
        Ok(LogPosition { index, term })
    }

    /// Raft's election restriction (section 5.4.1): a later last term wins, then a longer log.
    pub fn is_at_least_as_up_to_date_as(&self, other: &LogPosition) -> bool {
        if self.term != other.term {
            return self.term > other.term;
        }
        self.index >= other.index
    }
}

/// The servers whose majority decides (ADR-0021): `incoming`, and during a joint change (ADR-0032) `outgoing` too.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Membership {
    incoming: BTreeSet<NodeId>,
    outgoing: BTreeSet<NodeId>,
}

impl Membership {
    pub const EMPTY: Membership = Membership {
        incoming: BTreeSet::new(),
        outgoing: BTreeSet::new(),
    };

    pub fn of(members: impl IntoIterator<Item = NodeId>) -> Membership {
        Membership {
            incoming: members.into_iter().collect(),
            outgoing: BTreeSet::new(),
        }
    }

    /// Every member of either half, in node order.
    pub fn members(&self) -> BTreeSet<NodeId> {
        self.incoming.union(&self.outgoing).copied().collect()
    }

    pub fn is_joint(&self) -> bool {
        !self.outgoing.is_empty()
    }

    pub fn contains(&self, server: NodeId) -> bool {
        self.incoming.contains(&server) || self.outgoing.contains(&server)
    }

    pub fn size(&self) -> usize {
        self.members().len()
    }

    pub fn is_empty(&self) -> bool {
        self.incoming.is_empty()
    }

    /// Whether `servers` hold a majority of the incoming members, and of the outgoing ones if any.
    pub fn is_majority<'a>(&self, servers: impl IntoIterator<Item = &'a NodeId> + Clone) -> bool {
        Self::majority_of(&self.incoming, servers.clone())
            && (self.outgoing.is_empty() || Self::majority_of(&self.outgoing, servers))
    }

    fn majority_of<'a>(
        members: &BTreeSet<NodeId>,
        servers: impl IntoIterator<Item = &'a NodeId>,
    ) -> bool {
        let counted: BTreeSet<&NodeId> = servers
            .into_iter()
            .filter(|s| members.contains(s))
            .collect();
        counted.len() * 2 > members.len()
    }

    /// This simple membership with `server` added; it must not be a member yet.
    pub fn with(&self, server: NodeId) -> Result<Membership> {
        self.require_simple()?;
        if self.contains(server) {
            return argument(format!("{server} is already a member of {self}"));
        }
        let mut added = self.incoming.clone();
        added.insert(server);
        Ok(Membership::of(added))
    }

    /// This simple membership without `server`; it must be a member.
    pub fn without(&self, server: NodeId) -> Result<Membership> {
        self.require_simple()?;
        if !self.contains(server) {
            return argument(format!("{server} is not a member of {self}"));
        }
        let mut removed = self.incoming.clone();
        removed.remove(&server);
        Ok(Membership::of(removed))
    }

    /// True when exactly one server is in one membership and not the other.
    pub fn differs_by_one(&self, other: &Membership) -> bool {
        let mine = self.members();
        let theirs = other.members();
        mine.symmetric_difference(&theirs).count() == 1
    }

    /// Whether a leader may append `next` as the configuration after this one: two simple configurations one server
    /// apart (ADR-0021); a simple one to a joint one that leaves it; or a joint one to its incoming members
    /// (ADR-0032).
    pub fn may_change_to(&self, next: &Membership) -> bool {
        if self.is_joint() {
            return !next.is_joint() && next.incoming == self.incoming;
        }
        if next.is_joint() {
            next.outgoing == self.incoming
        } else {
            self.differs_by_one(next)
        }
    }

    /// The members of C_new, or of a simple configuration.
    pub fn incoming(&self) -> &BTreeSet<NodeId> {
        &self.incoming
    }

    /// The members of C_old during a joint change; empty for a simple configuration.
    pub fn outgoing(&self) -> &BTreeSet<NodeId> {
        &self.outgoing
    }

    /// C_old,new (ADR-0032): the joint configuration from this simple one to `target`, which differs.
    pub fn joint_with(&self, target: &Membership) -> Result<Membership> {
        self.require_simple()?;
        target.require_simple()?;
        Membership::joint(target.incoming.clone(), self.incoming.clone())
    }

    /// A configuration moving from `outgoing` to `incoming`; refused, as in Java, unless `incoming` is another
    /// non-empty set.
    pub fn joint(incoming: BTreeSet<NodeId>, outgoing: BTreeSet<NodeId>) -> Result<Membership> {
        if !outgoing.is_empty() && (incoming.is_empty() || incoming == outgoing) {
            let names = |set: &BTreeSet<NodeId>| {
                set.iter()
                    .map(NodeId::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return argument(format!(
                "A joint configuration moves from [{}] to another non-empty set, not [{}]",
                names(&outgoing),
                names(&incoming)
            ));
        }
        Ok(Membership { incoming, outgoing })
    }

    /// C_new (ADR-0032): the simple configuration this joint one moves to.
    pub fn leaving(&self) -> Result<Membership> {
        if !self.is_joint() {
            return state(format!("{self} is not a joint configuration"));
        }
        Ok(Membership::of(self.incoming.iter().copied()))
    }

    fn require_simple(&self) -> Result<()> {
        if self.is_joint() {
            return state(format!("{self} is a joint configuration"));
        }
        Ok(())
    }
}

/// A request, handed to a leader as scenario input, to change the membership: one server at a time (ADR-0021; Ongaro
/// 2014, chapter 4) or, through joint consensus, to any new membership (ADR-0032, §4.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MembershipChange {
    /// Add the server, after catching it up as a non-voting learner (§4.2.1).
    AddServer(NodeId),
    /// Remove the server, which may be the leader itself (§4.2.2).
    RemoveServer(NodeId),
    /// Move to the target, a non-empty simple membership, in one step: the leader catches every new server up,
    /// appends C_old,new, and once that commits, C_new (ADR-0032). Build it with [`MembershipChange::joint`].
    JointChange(Membership),
}

impl MembershipChange {
    /// A joint change to `target`, refused unless it is a non-empty simple membership, as Java's record refuses it.
    pub fn joint(target: Membership) -> Result<MembershipChange> {
        if target.is_joint() || target.is_empty() {
            return argument(format!(
                "A joint change moves to a non-empty simple membership, not {target}"
            ));
        }
        Ok(MembershipChange::JointChange(target))
    }

    /// Every server the change names: the one it adds or removes, or every member of a joint change's target.
    pub fn named(&self) -> Vec<NodeId> {
        match self {
            MembershipChange::AddServer(server) | MembershipChange::RemoveServer(server) => {
                vec![*server]
            }
            MembershipChange::JointChange(target) => target.members().into_iter().collect(),
        }
    }

    /// Whether this change changes `membership`, a simple one: adding a non-member, removing a member, or another set.
    pub fn changes(&self, membership: &Membership) -> bool {
        match self {
            MembershipChange::AddServer(server) => !membership.contains(*server),
            MembershipChange::RemoveServer(server) => membership.contains(*server),
            MembershipChange::JointChange(target) => membership.incoming() != target.incoming(),
        }
    }

    /// The configuration a leader appends first for this change from `membership`, which it must change.
    pub fn apply_to(&self, membership: &Membership) -> Result<Membership> {
        match self {
            MembershipChange::AddServer(server) => membership.with(*server),
            MembershipChange::RemoveServer(server) => membership.without(*server),
            MembershipChange::JointChange(target) => membership.joint_with(target),
        }
    }
}

impl fmt::Display for MembershipChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MembershipChange::AddServer(server) => write!(f, "AddServer[server={server}]"),
            MembershipChange::RemoveServer(server) => write!(f, "RemoveServer[server={server}]"),
            MembershipChange::JointChange(target) => write!(f, "JointChange[target={target}]"),
        }
    }
}

/// Why a leader refused to catch a server up ahead (ADR-0032).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatchUpRefusal {
    /// The server does not lead.
    NotLeader,
    /// The server is itself, a member, or already replicated to.
    NoChange,
}

impl fmt::Display for CatchUpRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CatchUpRefusal::NotLeader => "NOT_LEADER",
            CatchUpRefusal::NoChange => "NO_CHANGE",
        })
    }
}

/// Why a server refused an automatic transfer (ADR-0033); no target was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoTransferRefusal {
    /// The server does not lead.
    NotLeader,
    /// The leader is transferring already, or changing the membership (as for a named transfer).
    Busy,
    /// No other member was heard from within the minimum election timeout.
    NoTarget,
}

impl fmt::Display for AutoTransferRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            AutoTransferRefusal::NotLeader => "NOT_LEADER",
            AutoTransferRefusal::Busy => "BUSY",
            AutoTransferRefusal::NoTarget => "NO_TARGET",
        })
    }
}

/// Why a leader gave a membership change up (ADR-0021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortReason {
    /// The new server did not catch up in time.
    Timeout,
    /// The leader stopped leading.
    LeadershipLost,
}

impl fmt::Display for AbortReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            AbortReason::Timeout => "TIMEOUT",
            AbortReason::LeadershipLost => "LEADERSHIP_LOST",
        })
    }
}

/// Why a server refused a membership change (ADR-0021), in the order it checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeRefusal {
    NotLeader,
    Busy,
    NoChange,
    LastMember,
}

impl fmt::Display for ChangeRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ChangeRefusal::NotLeader => "NOT_LEADER",
            ChangeRefusal::Busy => "BUSY",
            ChangeRefusal::NoChange => "NO_CHANGE",
            ChangeRefusal::LastMember => "LAST_MEMBER",
        })
    }
}

impl fmt::Display for Membership {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn names(f: &mut fmt::Formatter<'_>, members: &BTreeSet<NodeId>) -> fmt::Result {
            if members.is_empty() {
                return f.write_str("-");
            }
            let joined: Vec<String> = members.iter().map(NodeId::to_string).collect();
            f.write_str(&joined.join(","))
        }
        if !self.outgoing.is_empty() {
            names(f, &self.outgoing)?;
            f.write_str("->")?;
        }
        names(f, &self.incoming)
    }
}

/// Raft's timing and options (ADR-0008 onwards), with the Java checks and messages. Every option off is the core
/// algorithm; options are parsed and checked here as in Java, and the port runs a configuration only once the
/// milestone that ports its options is done ([`RaftConfig::unported`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaftConfig {
    pub election_timeout_min: i64,
    pub election_timeout_max: i64,
    pub heartbeat_interval: i64,
    pub pre_vote: bool,
    pub check_quorum: bool,
    pub snapshot_threshold: i32,
    pub vote_lease: bool,
    pub session_timeout: i64,
    pub lease_bound: i32,
    pub batch_reads: bool,
    pub max_sessions: i32,
    pub snapshot_chunk: i32,
    pub snapshot_anchor: bool,
    pub disk_delay: i32,
    pub persist_later: bool,
    pub torn_writes: bool,
}

impl RaftConfig {
    /// The timing alone, every option off.
    pub fn new(
        election_timeout_min: i64,
        election_timeout_max: i64,
        heartbeat_interval: i64,
    ) -> Result<RaftConfig> {
        RaftConfig {
            election_timeout_min,
            election_timeout_max,
            heartbeat_interval,
            pre_vote: false,
            check_quorum: false,
            snapshot_threshold: 0,
            vote_lease: false,
            session_timeout: 0,
            lease_bound: 0,
            batch_reads: false,
            max_sessions: 0,
            snapshot_chunk: 0,
            snapshot_anchor: false,
            disk_delay: 0,
            persist_later: false,
            torn_writes: false,
        }
        .checked()
    }

    /// Java's compact constructor: the same checks in the same order.
    pub fn checked(self) -> Result<RaftConfig> {
        if self.heartbeat_interval < 1
            || self.heartbeat_interval >= self.election_timeout_min
            || self.election_timeout_min > self.election_timeout_max
        {
            return argument(
                "Require 1 <= heartbeatInterval < electionTimeoutMin <= electionTimeoutMax",
            );
        }
        if self.snapshot_threshold < 0 {
            return argument("The snapshot threshold is 0 (never) or a number of entries");
        }
        if self.session_timeout < 0 {
            return argument("The session timeout is 0 (never) or a number of ticks");
        }
        if self.lease_bound != 0 && self.lease_bound < 1000 {
            return argument(format!(
                "The lease bound is 0 (no lease) or at least 1000 per thousand, not {}",
                self.lease_bound
            ));
        }
        if self.lease_bound != 0 && !self.vote_lease && !self.pre_vote {
            return argument("A lease needs the vote lease or PreVote (ADR-0024)");
        }
        if self.max_sessions < 0 {
            return argument(format!(
                "The bound on open sessions is 0 (none) or a number of sessions, not {}",
                self.max_sessions
            ));
        }
        if self.snapshot_chunk < 0 {
            return argument(format!(
                "A snapshot chunk is 0 (whole snapshots) or a number of records, not {}",
                self.snapshot_chunk
            ));
        }
        if self.disk_delay < 0 {
            return argument(format!(
                "A disk delay is 0 (every write durable at once) or a number of ticks, not {}",
                self.disk_delay
            ));
        }
        if self.disk_delay == 0 && (self.persist_later || self.torn_writes) {
            return argument(
                "Answering before a write is synced, and torn writes, need a disk delay (ADR-0038)",
            );
        }
        Ok(self)
    }

    /// Whether every option is off, the configuration the port runs so far; options come with later milestones
    /// (ADR-0041).
    pub fn is_core(&self) -> bool {
        let timing = RaftConfig::new(
            self.election_timeout_min,
            self.election_timeout_max,
            self.heartbeat_interval,
        );
        timing.as_ref() == Ok(self)
    }

    /// The lease's length in the leader's own ticks (Figure 6.3: election timeout / clock drift bound); 0 without one.
    pub fn lease_ticks(&self) -> i64 {
        if self.lease_bound == 0 {
            0
        } else {
            self.election_timeout_min * 1000 / i64::from(self.lease_bound)
        }
    }

    /// True when every option this configuration turns on is one the port runs (ADR-0041): PreVote (v1.1),
    /// CheckQuorum (v1.2), whole snapshots (v1.9), the vote lease (v1.10), session expiry (v1.12), the lease bound
    /// (v1.13), batched reads (v1.16), chunks and the anchor (v1.23), and the disk (v1.27) so far.
    pub fn is_ported(&self) -> bool {
        RaftConfig {
            pre_vote: false,
            check_quorum: false,
            snapshot_threshold: 0,
            vote_lease: false,
            session_timeout: 0,
            lease_bound: 0,
            batch_reads: false,
            snapshot_chunk: 0,
            snapshot_anchor: false,
            disk_delay: 0,
            persist_later: false,
            torn_writes: false,
            ..*self
        }
        .is_core()
    }
}

/// How a client reads (ADR-0018): at the leader at once (`LOCAL`, possibly stale), or after the leader confirms it
/// still leads (`READ_INDEX`, Ongaro 2014, §6.4), at a follower that asks the leader (`FOLLOWER`, ADR-0022), or under
/// the leader's lease (`LEASE`, ADR-0024), or at once by a home server from its own state, possibly stale
/// (`SERIALIZABLE`, ADR-0035).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReadMode {
    Local,
    ReadIndex,
    Follower,
    Lease,
    Serializable,
}

impl ReadMode {
    pub const ALL: [ReadMode; 5] = [
        ReadMode::Local,
        ReadMode::ReadIndex,
        ReadMode::Follower,
        ReadMode::Lease,
        ReadMode::Serializable,
    ];

    /// Java's enum name, which records print: `LOCAL`, `READ_INDEX`, and so on.
    pub fn name(self) -> &'static str {
        match self {
            ReadMode::Local => "LOCAL",
            ReadMode::ReadIndex => "READ_INDEX",
            ReadMode::Follower => "FOLLOWER",
            ReadMode::Lease => "LEASE",
            ReadMode::Serializable => "SERIALIZABLE",
        }
    }

    /// The name in lower case with `-` for `_`: `local`, `read-index`, and so on.
    pub fn label(self) -> &'static str {
        match self {
            ReadMode::Local => "local",
            ReadMode::ReadIndex => "read-index",
            ReadMode::Follower => "follower",
            ReadMode::Lease => "lease",
            ReadMode::Serializable => "serializable",
        }
    }

    /// Whether a read in this mode must see every write acknowledged before it began.
    pub fn linearizable(self) -> bool {
        self != ReadMode::Local && self != ReadMode::Serializable
    }

    /// Whether a client sends a read in this mode first to its home server.
    pub fn reads_at_home(self) -> bool {
        self == ReadMode::Follower || self == ReadMode::Serializable
    }

    pub fn parse(label: &str) -> Result<ReadMode> {
        match ReadMode::ALL.into_iter().find(|mode| mode.label() == label) {
            Some(mode) => Ok(mode),
            None => argument(format!(
                "Expected local, read-index, follower, lease, or serializable but got {label}"
            )),
        }
    }
}

impl fmt::Display for ReadMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Fails unless `key` is a non-empty name without `=` (ADR-0018).
pub fn require_key(key: &str) -> Result<()> {
    if key.is_empty() || key.contains('=') {
        return argument(format!("A key is a non-empty name without '=': {key}"));
    }
    Ok(())
}

/// The value the commands give `key`: the part after `key=` of the last command setting it, if any.
pub fn value_of<'a>(
    commands: impl DoubleEndedIterator<Item = &'a str>,
    key: &str,
) -> Option<String> {
    let prefix = format!("{key}=");
    commands
        .rev()
        .find_map(|command| command.strip_prefix(prefix.as_str()))
        .map(str::to_string)
}

/// A client's read answered (ADR-0018): the key, the value (none for an unset key), the leader's applied index, the
/// mode, the tick of the first query, and how many queries it took; `lease` marks an answer the leader gave under its
/// lease (ADR-0024).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryAnswered {
    pub key: String,
    pub value: Option<String>,
    pub index: i64,
    pub mode: ReadMode,
    pub invoked_at: i64,
    pub attempts: i32,
    pub lease: bool,
}

impl QueryAnswered {
    /// Java's record checks, in its order.
    pub fn checked(self) -> Result<QueryAnswered> {
        require_key(&self.key)?;
        if self.index < 0 || self.invoked_at < 0 {
            return argument("Indexes and ticks are non-negative");
        }
        if self.attempts < 1 {
            return argument("An answered read took at least one query");
        }
        if self.lease && self.mode != ReadMode::Lease {
            return argument("Only a lease read is answered under a lease");
        }
        Ok(self)
    }
}

impl fmt::Display for QueryAnswered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "QueryAnswered[key={}, value={}, index={}, mode={}, invokedAt={}, attempts={}{}]",
            self.key,
            Text(self.value.as_deref()),
            self.index,
            self.mode,
            self.invoked_at,
            self.attempts,
            if self.lease { ", lease=true" } else { "" }
        )
    }
}

/// Java's `String.valueOf` for an optional string: the text, or `null`.
pub(crate) struct Text<'a>(pub Option<&'a str>);

impl fmt::Display for Text<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.unwrap_or("null"))
    }
}

/// What a server notes in the trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RaftNote {
    State(RaftState),
    /// A leader appended an entry at `index`; a configuration entry's with its membership (ADR-0021).
    Appended {
        index: i64,
        term: i64,
        command: String,
        membership: Option<Membership>,
    },
    /// A server applied the entry at `index`: it ran the command unless the entry's request was a duplicate its
    /// session had already executed (ADR-0016), or `expired`, in a session it had no record of (ADR-0023); a
    /// configuration entry's with its membership (ADR-0021), and the entry's time, 0 for none (ADR-0023).
    Applied {
        index: i64,
        term: i64,
        command: String,
        request: Option<RequestId>,
        duplicate: bool,
        membership: Option<Membership>,
        expired: bool,
        time: i64,
    },
    /// A server expired `client`'s registered `session` just before applying the entry at `index` (ADR-0023): its
    /// last activity was earlier than that entry's time minus the session timeout. Since ADR-0030 a session can also
    /// be `evicted`: the entry at `index` is a registration that found `max_sessions` registered sessions open, and
    /// this one was the least recently used. Printed only when set.
    SessionExpired {
        index: i64,
        client: NodeId,
        session: i64,
        evicted: bool,
    },
    /// A client's registration opened `session` after `attempts` requests (ADR-0023).
    SessionOpened {
        session: i64,
        attempts: i32,
    },
    /// A client was told its `session` expired (ADR-0023).
    SessionLost {
        session: i64,
    },
    /// A server now follows `membership`, from the configuration entry at `index`, or the snapshot's or bootstrap's
    /// (ADR-0021).
    MembershipAdopted {
        index: i64,
        membership: Membership,
    },
    /// A leader of `term` started a membership change (ADR-0021).
    MembershipChangeStarted {
        term: i64,
        change: MembershipChange,
    },
    /// The change a leader of `term` started committed its configuration entry at `index`.
    MembershipChangeCommitted {
        term: i64,
        change: MembershipChange,
        index: i64,
    },
    /// The change a leader of `term` started ended without committing.
    MembershipChangeAborted {
        term: i64,
        change: MembershipChange,
        reason: AbortReason,
    },
    /// A server refused a membership change.
    MembershipChangeRejected {
        change: MembershipChange,
        reason: ChangeRefusal,
    },
    /// The leader of `term` began replicating to `server` as a learner, ahead of any change (ADR-0032).
    CatchUpStarted {
        term: i64,
        server: NodeId,
    },
    /// A server refused to catch `server` up (ADR-0032).
    CatchUpRejected {
        server: NodeId,
        reason: CatchUpRefusal,
    },
    /// A server refused an automatic transfer (ADR-0033).
    AutoTransferRejected {
        reason: AutoTransferRefusal,
    },
    /// A non-leader refused a client command; `leader_hint` is the leader it knows.
    CommandRejected {
        command: String,
        leader_hint: Option<NodeId>,
    },
    /// A client's write succeeded after `attempts` requests (ADR-0016).
    CommandCompleted {
        command: String,
        attempts: i32,
    },
    /// A client gave a write up, at most once (ADR-0016).
    CommandAbandoned {
        command: String,
    },
    /// A client's read was answered (ADR-0018).
    QueryAnswered(QueryAnswered),
    /// A leader held a client's write back until the write it names reaches its log (ADR-0028); build it with
    /// [`request_held`].
    RequestHeld(RequestId),
    /// A server did not answer a client's query at once: it had applied only through `applied`, below the index
    /// `seen` the client had seen (ADR-0036); build it with [`query_held`].
    QueryHeld {
        client: NodeId,
        sequence: i64,
        mode: ReadMode,
        seen: i64,
        applied: i64,
    },
    /// A leader of `term` began handing its leadership to `target` (ADR-0019).
    TransferStarted {
        term: i64,
        target: NodeId,
    },
    /// A leader of `term` gave its transfer to `target` up when the transfer timer fired (ADR-0019).
    TransferAborted {
        term: i64,
        target: NodeId,
    },
    /// A server refused a transfer to `target` (ADR-0019).
    TransferRejected {
        target: NodeId,
        reason: TransferRefusal,
    },
    /// A server compacted its log through `index`, the last entry it applied, of `term` (ADR-0020).
    SnapshotTaken {
        index: i64,
        term: i64,
    },
    /// A follower replaced its state with a leader's snapshot through `index` (ADR-0020).
    SnapshotInstalled {
        index: i64,
        term: i64,
    },
    /// A recovered server started again from its snapshot through `index` (ADR-0020).
    SnapshotRestored {
        index: i64,
        term: i64,
    },
    /// A recovered server started from what its disk held (ADR-0038): `kept` of its unsynced writes survived the
    /// crash and `lost` did not, leaving it at `term` with `vote` and its last entry at `last_index`; build it with
    /// [`disk_restored`].
    DiskRestored {
        kept: i64,
        lost: i64,
        term: i64,
        vote: Option<NodeId>,
        last_index: i64,
    },
    /// A server answering before its writes were synced met a state Raft rules out and stopped for the rest of the
    /// run (ADR-0038).
    Halted(String),
}

/// A disk-restored note, with the Java record's checks in their order (ADR-0038).
pub fn disk_restored(
    kept: i64,
    lost: i64,
    term: i64,
    vote: Option<NodeId>,
    last_index: i64,
) -> Result<RaftNote> {
    if kept < 0 || lost < 0 || kept + lost == 0 {
        return argument(format!(
            "A restore follows at least one unsynced write: kept={kept}, lost={lost}"
        ));
    }
    if term < 0 || last_index < 0 {
        return argument("A term and an index are non-negative");
    }
    Ok(RaftNote::DiskRestored {
        kept,
        lost,
        term,
        vote,
        last_index,
    })
}

/// A held-write note, with the Java record's check: only a write that names the one before it is held (ADR-0028).
pub fn request_held(request: RequestId) -> Result<RaftNote> {
    if request.after() == 0 {
        return argument(format!(
            "Only a write that names the one before it is held: {request}"
        ));
    }
    Ok(RaftNote::RequestHeld(request))
}

/// A held-query note, with the Java record's checks in their order (ADR-0036).
pub fn query_held(
    client: NodeId,
    sequence: i64,
    mode: ReadMode,
    seen: i64,
    applied: i64,
) -> Result<RaftNote> {
    if sequence < 1 {
        return argument("Sequence numbers start at 1");
    }
    if applied < 0 || seen <= applied {
        return argument(format!(
            "A query is held only below the index its client has seen: seen={seen}, applied={applied}"
        ));
    }
    if !matches!(
        mode,
        ReadMode::Serializable | ReadMode::Local | ReadMode::Lease
    ) {
        return argument(format!(
            "Only a query answered from a server's own state at once is held, not {}",
            mode.label()
        ));
    }
    Ok(RaftNote::QueryHeld {
        client,
        sequence,
        mode,
        seen,
        applied,
    })
}

/// Which of the three snapshot notes (ADR-0020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotEvent {
    Taken,
    Installed,
    Restored,
}

/// A snapshot note, with the Java records' check.
pub fn snapshot_note(event: SnapshotEvent, index: i64, term: i64) -> Result<RaftNote> {
    if index < 1 || term < 1 {
        return argument("A snapshot covers at least one entry, of a term >= 1");
    }
    Ok(match event {
        SnapshotEvent::Taken => RaftNote::SnapshotTaken { index, term },
        SnapshotEvent::Installed => RaftNote::SnapshotInstalled { index, term },
        SnapshotEvent::Restored => RaftNote::SnapshotRestored { index, term },
    })
}

/// Why a server refused a transfer (ADR-0019), in the order it checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRefusal {
    /// It does not lead.
    NotLeader,
    /// It is transferring already, or changing the membership (ADR-0021).
    Busy,
    /// The target is the leader itself.
    SelfTarget,
    /// The target is not a member.
    NotMember,
}

impl fmt::Display for TransferRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TransferRefusal::NotLeader => "NOT_LEADER",
            TransferRefusal::Busy => "BUSY",
            TransferRefusal::SelfTarget => "SELF",
            TransferRefusal::NotMember => "NOT_MEMBER",
        })
    }
}

/// A transfer note's checks, as Java's records make them.
pub fn transfer_note(term: i64, target: NodeId, started: bool) -> Result<RaftNote> {
    if term < 1 {
        return argument("Leaders exist only in terms >= 1");
    }
    Ok(if started {
        RaftNote::TransferStarted { term, target }
    } else {
        RaftNote::TransferAborted { term, target }
    })
}

impl fmt::Display for RaftNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RaftNote::State(state) => write!(f, "{state}"),
            RaftNote::CommandRejected {
                command,
                leader_hint,
            } => write!(
                f,
                "CommandRejected[command={command}, leaderHint={}]",
                Named(*leader_hint)
            ),
            RaftNote::Appended {
                index,
                term,
                command,
                membership,
            } => {
                write!(
                    f,
                    "EntryAppended[index={index}, term={term}, command={command}"
                )?;
                if let Some(membership) = membership {
                    write!(f, ", membership={membership}")?;
                }
                f.write_str("]")
            }
            RaftNote::Applied {
                index,
                term,
                command,
                request,
                duplicate,
                membership,
                expired,
                time,
            } => {
                write!(
                    f,
                    "EntryApplied[index={index}, term={term}, command={command}"
                )?;
                if let Some(request) = request {
                    write!(f, ", request={request}, duplicate={duplicate}")?;
                }
                if *expired {
                    f.write_str(", expired=true")?;
                }
                if let Some(membership) = membership {
                    write!(f, ", membership={membership}")?;
                }
                if *time != 0 {
                    write!(f, ", time={time}")?;
                }
                f.write_str("]")
            }
            RaftNote::SessionExpired {
                index,
                client,
                session,
                evicted,
            } => write!(
                f,
                "SessionExpired[index={index}, client={client}, session={session}{}]",
                if *evicted { ", evicted=true" } else { "" }
            ),
            RaftNote::SessionOpened { session, attempts } => {
                write!(f, "SessionOpened[session={session}, attempts={attempts}]")
            }
            RaftNote::SessionLost { session } => write!(f, "SessionLost[session={session}]"),
            RaftNote::MembershipAdopted { index, membership } => {
                write!(
                    f,
                    "MembershipAdopted[index={index}, membership={membership}]"
                )
            }
            RaftNote::MembershipChangeStarted { term, change } => {
                write!(f, "MembershipChangeStarted[term={term}, change={change}]")
            }
            RaftNote::MembershipChangeCommitted {
                term,
                change,
                index,
            } => write!(
                f,
                "MembershipChangeCommitted[term={term}, change={change}, index={index}]"
            ),
            RaftNote::MembershipChangeAborted {
                term,
                change,
                reason,
            } => write!(
                f,
                "MembershipChangeAborted[term={term}, change={change}, reason={reason}]"
            ),
            RaftNote::MembershipChangeRejected { change, reason } => {
                write!(
                    f,
                    "MembershipChangeRejected[change={change}, reason={reason}]"
                )
            }
            RaftNote::CatchUpStarted { term, server } => {
                write!(f, "CatchUpStarted[term={term}, server={server}]")
            }
            RaftNote::CatchUpRejected { server, reason } => {
                write!(f, "CatchUpRejected[server={server}, reason={reason}]")
            }
            RaftNote::AutoTransferRejected { reason } => {
                write!(f, "AutoTransferRejected[reason={reason}]")
            }
            RaftNote::CommandCompleted { command, attempts } => {
                write!(
                    f,
                    "CommandCompleted[command={command}, attempts={attempts}]"
                )
            }
            RaftNote::CommandAbandoned { command } => {
                write!(f, "CommandAbandoned[command={command}]")
            }
            RaftNote::QueryAnswered(answered) => write!(f, "{answered}"),
            RaftNote::RequestHeld(request) => write!(f, "RequestHeld[request={request}]"),
            RaftNote::QueryHeld {
                client,
                sequence,
                mode,
                seen,
                applied,
            } => write!(
                f,
                "QueryHeld[client={client}, sequence={sequence}, mode={mode}, seen={seen}, applied={applied}]"
            ),
            RaftNote::TransferStarted { term, target } => {
                write!(f, "TransferStarted[term={term}, target={target}]")
            }
            RaftNote::TransferAborted { term, target } => {
                write!(f, "TransferAborted[term={term}, target={target}]")
            }
            RaftNote::TransferRejected { target, reason } => {
                write!(f, "TransferRejected[target={target}, reason={reason}]")
            }
            RaftNote::SnapshotTaken { index, term } => {
                write!(f, "SnapshotTaken[index={index}, term={term}]")
            }
            RaftNote::SnapshotInstalled { index, term } => {
                write!(f, "SnapshotInstalled[index={index}, term={term}]")
            }
            RaftNote::SnapshotRestored { index, term } => {
                write!(f, "SnapshotRestored[index={index}, term={term}]")
            }
            RaftNote::DiskRestored {
                kept,
                lost,
                term,
                vote,
                last_index,
            } => write!(
                f,
                "DiskRestored[kept={kept}, lost={lost}, term={term}, vote={}, lastIndex={last_index}]",
                Named(*vote)
            ),
            RaftNote::Halted(reason) => write!(f, "Halted[reason={reason}]"),
        }
    }
}

/// The messages servers exchange (Raft's Figure 2). The probe (ADR-0018) is 0 until reads come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RaftBody {
    RequestVote {
        term: i64,
        last_log_index: i64,
        last_log_term: i64,
        transfer: bool,
    },
    VoteReply {
        term: i64,
        granted: bool,
    },
    /// PreVote (ADR-0012): would the receiver vote for this candidate in `term`, a term nobody holds yet?
    PreVote {
        term: i64,
        last_log_index: i64,
        last_log_term: i64,
    },
    /// A pre-vote answer: a grant echoes the proposed term; a refusal carries the voter's current term.
    PreVoteReply {
        term: i64,
        granted: bool,
    },
    AppendEntries {
        term: i64,
        prev_log_index: i64,
        prev_log_term: i64,
        entries: Vec<LogEntry>,
        leader_commit: i64,
        probe: i64,
    },
    AppendReply {
        term: i64,
        success: bool,
        match_index: i64,
        probe: i64,
    },
    /// A client's command, handed to a node as scenario input (ADR-0009); only a leader accepts it.
    ClientCommand {
        command: String,
    },
    /// A client on the network asks for a write (ADR-0016), with its acknowledged floor, 0 for none (ADR-0022), in
    /// its registered session, 0 for none (ADR-0023), naming with FIFO order the client's previous write while that
    /// has no success, 0 for none (ADR-0028), with the highest index a tracking client has seen (ADR-0036).
    ClientRequest {
        sequence: i64,
        command: String,
        floor: i64,
        session: i64,
        after: i64,
        seen: Option<i64>,
    },
    /// A server's answer to a client request: applied by the leader that names itself, or refused with the leader
    /// the server knows. `expired` (ADR-0023) is Figure 6.1's `SESSION_EXPIRED`: the leader that appended the
    /// request found no record of its session, so it did not run. `index` (ADR-0036) is the index a success ran at,
    /// for a request that carried what its client had seen; 0 names none.
    ClientReply {
        sequence: i64,
        applied: bool,
        leader_hint: Option<NodeId>,
        expired: bool,
        index: i64,
    },
    /// A client asks to register (ADR-0023; Ongaro 2014, Figure 6.1); `sequence` tells this attempt's answer from
    /// another's.
    RegisterClient {
        sequence: i64,
    },
    /// The answer: the session the leader that appended the registration opened, the entry's index, with itself as
    /// hint; or a refusal, session 0, with the leader the server knows.
    RegisterReply {
        sequence: i64,
        session: i64,
        leader_hint: Option<NodeId>,
    },
    /// A client reads a key in a mode (ADR-0018), with the highest index a tracking client has seen (ADR-0036): a
    /// server answers it only from a state at least that far.
    ClientQuery {
        sequence: i64,
        key: String,
        mode: ReadMode,
        seen: Option<i64>,
    },
    /// A server's answer to a query: the value (none for an unset key) at its applied index, from the leader that
    /// names itself, or a refusal with the leader the server knows; `lease` marks an answer a leader gave under its
    /// lease, without a round (ADR-0024).
    QueryReply {
        sequence: i64,
        answered: bool,
        value: Option<String>,
        index: i64,
        leader_hint: Option<NodeId>,
        lease: bool,
    },
    /// A request, handed to a server as scenario input (ADR-0019), to transfer its leadership to `target`.
    TransferLeadership {
        target: NodeId,
    },
    /// A membership change, handed to a server as scenario input (ADR-0021).
    Change(MembershipChange),
    /// Catch the server up ahead of any membership change, handed to a server as scenario input (ADR-0032).
    CatchUp {
        server: NodeId,
    },
    /// A transfer whose target the leader chooses, handed to a server as scenario input (ADR-0033).
    AutoTransfer,
    /// A leader tells its caught-up transfer target to start an election at once (ADR-0019; Ongaro 2014, §3.10).
    TimeoutNow {
        term: i64,
    },
    /// A leader's snapshot for a peer that needs entries it replaced (ADR-0020; Figure 5.3): whole, with offset 0
    /// and `done`, or a chunk (ADR-0034), whose `snapshot` holds only the chunk's records under the whole
    /// snapshot's header, `offset` the position of its first record, and `done` marking the last chunk.
    InstallSnapshot {
        term: i64,
        snapshot: Rc<Snapshot>,
        offset: i64,
        done: bool,
    },
    /// ADR-0034: a follower's answer to a chunk of the snapshot at `index` that did not complete it: it holds that
    /// snapshot's first `received` records, and the leader resumes from there (0: start again). The last chunk is
    /// answered like a whole snapshot, with an AppendReply.
    SnapshotReply {
        term: i64,
        index: i64,
        received: i64,
    },
    /// A follower asks its leader for a read index for the reads it holds (ADR-0022): `read` names the first.
    ReadIndex {
        term: i64,
        read: RequestId,
    },
    /// A leader's answer: granted with the commit index it confirmed, or refused with index 0.
    ReadIndexReply {
        term: i64,
        read: RequestId,
        granted: bool,
        read_index: i64,
    },
}

impl RaftBody {
    pub fn term(&self) -> i64 {
        match self {
            RaftBody::RequestVote { term, .. }
            | RaftBody::VoteReply { term, .. }
            | RaftBody::PreVote { term, .. }
            | RaftBody::PreVoteReply { term, .. }
            | RaftBody::AppendEntries { term, .. }
            | RaftBody::AppendReply { term, .. }
            | RaftBody::TimeoutNow { term }
            | RaftBody::InstallSnapshot { term, .. }
            | RaftBody::SnapshotReply { term, .. }
            | RaftBody::ReadIndex { term, .. }
            | RaftBody::ReadIndexReply { term, .. } => *term,
            RaftBody::TransferLeadership { .. }
            | RaftBody::Change(_)
            | RaftBody::CatchUp { .. }
            | RaftBody::AutoTransfer
            | RaftBody::ClientCommand { .. }
            | RaftBody::ClientRequest { .. }
            | RaftBody::ClientReply { .. }
            | RaftBody::RegisterClient { .. }
            | RaftBody::RegisterReply { .. }
            | RaftBody::ClientQuery { .. }
            | RaftBody::QueryReply { .. } => 0,
        }
    }

    /// Java's record checks, in its order: every message a server builds passes them.
    pub fn checked(self) -> Result<RaftBody> {
        fn require_term(term: i64) -> Result<()> {
            if term < 0 {
                return argument("Terms are non-negative");
            }
            Ok(())
        }
        fn require_probe(probe: i64) -> Result<()> {
            if probe < 0 {
                return argument("Probe rounds are non-negative");
            }
            Ok(())
        }
        match &self {
            RaftBody::RequestVote {
                term,
                last_log_index,
                last_log_term,
                ..
            } => {
                if *term < 1 {
                    return argument("Elections happen in terms >= 1");
                }
                LogPosition::new(*last_log_index, *last_log_term)?;
            }
            RaftBody::VoteReply { term, .. } => require_term(*term)?,
            RaftBody::PreVote {
                term,
                last_log_index,
                last_log_term,
            } => {
                if *term < 1 {
                    return argument("Elections happen in terms >= 1");
                }
                LogPosition::new(*last_log_index, *last_log_term)?;
            }
            RaftBody::PreVoteReply { term, .. } => require_term(*term)?,
            RaftBody::AppendEntries {
                term,
                prev_log_index,
                prev_log_term,
                leader_commit,
                probe,
                ..
            } => {
                if *term < 1 {
                    return argument("Leaders exist only in terms >= 1");
                }
                LogPosition::new(*prev_log_index, *prev_log_term)?;
                if *leader_commit < 0 {
                    return argument("Commit index must be non-negative");
                }
                require_probe(*probe)?;
            }
            RaftBody::AppendReply {
                term,
                match_index,
                probe,
                ..
            } => {
                require_term(*term)?;
                if *match_index < 0 {
                    return argument("Match index must be non-negative");
                }
                require_probe(*probe)?;
            }
            RaftBody::ClientCommand { .. }
            | RaftBody::TransferLeadership { .. }
            | RaftBody::Change(_)
            | RaftBody::CatchUp { .. }
            | RaftBody::AutoTransfer => {}
            RaftBody::TimeoutNow { term } => {
                if *term < 1 {
                    return argument("Leaders exist only in terms >= 1");
                }
            }
            RaftBody::InstallSnapshot {
                term,
                snapshot,
                offset,
                ..
            } => {
                if snapshot.term() > *term {
                    return argument(format!(
                        "A leader of term {term} cannot hold a snapshot of term {}",
                        snapshot.term()
                    ));
                }
                if *offset < 0 {
                    return argument(format!(
                        "A chunk's offset is a number of records, not {offset}"
                    ));
                }
            }
            RaftBody::SnapshotReply {
                term,
                index,
                received,
            } => {
                require_term(*term)?;
                if *index < 1 || *received < 0 {
                    return argument(
                        "A snapshot's index is at least 1 and its records received at least 0",
                    );
                }
            }
            RaftBody::ReadIndex { term, .. } => {
                if *term < 1 {
                    return argument("A follower knows a leader only in terms >= 1");
                }
            }
            RaftBody::ReadIndexReply {
                term,
                granted,
                read_index,
                ..
            } => {
                require_term(*term)?;
                if *read_index < 0 || (!*granted && *read_index != 0) {
                    return argument("A read index is non-negative, and 0 in a refusal");
                }
            }
            RaftBody::ClientRequest {
                sequence,
                command,
                floor,
                session,
                after,
                seen,
            } => {
                if *sequence < 1 {
                    return argument("Sequence numbers start at 1");
                }
                require_floor(*sequence, *floor)?;
                if *session < 0 {
                    return argument(format!(
                        "A session is 0 (none) or the index that registered it, not {session}"
                    ));
                }
                if server_made(command) {
                    return argument(format!("Only servers make {command} entries"));
                }
                if command == KEEPALIVE && *session == 0 {
                    return argument("Only a registered client keeps its session alive");
                }
                require_after(*sequence, *floor, *after)?;
                if *after > 0 && command == KEEPALIVE {
                    return argument("A keep-alive names no earlier write (ADR-0028)");
                }
                require_seen(*seen)?;
            }
            RaftBody::ClientReply {
                sequence,
                applied,
                leader_hint,
                expired,
                index,
            } => {
                if *sequence < 1 {
                    return argument("Sequence numbers start at 1");
                }
                if (*applied || *expired) && leader_hint.is_none() {
                    return argument("An applied or expired request is answered by its leader");
                }
                if *applied && *expired {
                    return argument("A request in an expired session is not applied");
                }
                if *index < 0 || (*index > 0 && !*applied) {
                    return argument(format!(
                        "Only a success names the index it ran at (ADR-0036), not {index}"
                    ));
                }
            }
            RaftBody::RegisterClient { sequence } => {
                if *sequence < 1 {
                    return argument("Sequence numbers start at 1");
                }
            }
            RaftBody::RegisterReply {
                sequence,
                session,
                leader_hint,
            } => {
                if *sequence < 1 {
                    return argument("Sequence numbers start at 1");
                }
                if *session < 0 {
                    return argument(
                        "A session is the index that registered it, or 0 for a refusal",
                    );
                }
                if *session > 0 && leader_hint.is_none() {
                    return argument("A registration is answered by its leader");
                }
            }
            RaftBody::ClientQuery {
                sequence,
                key,
                seen,
                ..
            } => {
                if *sequence < 1 {
                    return argument("Sequence numbers start at 1");
                }
                require_key(key)?;
                require_seen(*seen)?;
            }
            RaftBody::QueryReply {
                sequence,
                answered,
                value,
                index,
                lease,
                ..
            } => {
                if *sequence < 1 {
                    return argument("Sequence numbers start at 1");
                }
                if *index < 0 {
                    return argument("Applied indexes are non-negative");
                }
                if !*answered && (value.is_some() || *index != 0 || *lease) {
                    return argument("A refusal carries no value, index 0, and no lease");
                }
            }
        }
        Ok(self)
    }
}

fn probe_text(probe: i64) -> String {
    if probe == 0 {
        String::new()
    } else {
        format!(", probe={probe}")
    }
}

impl fmt::Display for RaftBody {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RaftBody::RequestVote {
                term,
                last_log_index,
                last_log_term,
                transfer,
            } => write!(
                f,
                "RequestVote[term={term}, lastLogIndex={last_log_index}, lastLogTerm={last_log_term}{}]",
                if *transfer { ", transfer=true" } else { "" }
            ),
            RaftBody::VoteReply { term, granted } => write!(f, "VoteReply[term={term}, granted={granted}]"),
            RaftBody::PreVote {
                term,
                last_log_index,
                last_log_term,
            } => write!(
                f,
                "PreVote[term={term}, lastLogIndex={last_log_index}, lastLogTerm={last_log_term}]"
            ),
            RaftBody::PreVoteReply { term, granted } => {
                write!(f, "PreVoteReply[term={term}, granted={granted}]")
            }
            RaftBody::AppendEntries {
                term,
                prev_log_index,
                prev_log_term,
                entries,
                leader_commit,
                probe,
            } => write!(
                f,
                "AppendEntries[term={term}, prevLogIndex={prev_log_index}, prevLogTerm={prev_log_term}, entries={}, \
                 leaderCommit={leader_commit}{}]",
                Listed(entries),
                probe_text(*probe)
            ),
            RaftBody::AppendReply {
                term,
                success,
                match_index,
                probe,
            } => write!(
                f,
                "AppendReply[term={term}, success={success}, matchIndex={match_index}{}]",
                probe_text(*probe)
            ),
            RaftBody::ClientCommand { command } => write!(f, "ClientCommand[command={command}]"),
            RaftBody::ClientRequest {
                sequence,
                command,
                floor,
                session,
                after,
                seen,
            } => {
                write!(f, "ClientRequest[sequence={sequence}, command={command}")?;
                if *session != 0 {
                    write!(f, ", session={session}")?;
                }
                if *floor != 0 {
                    write!(f, ", floor={floor}")?;
                }
                if *after != 0 {
                    write!(f, ", after={after}")?;
                }
                write!(f, "{}]", Seen(*seen))
            }
            RaftBody::ClientReply {
                sequence,
                applied,
                leader_hint,
                expired,
                index,
            } => {
                write!(
                    f,
                    "ClientReply[sequence={sequence}, applied={applied}, leaderHint={}",
                    Named(*leader_hint)
                )?;
                if *index > 0 {
                    write!(f, ", index={index}")?;
                }
                write!(f, "{}]", if *expired { ", expired=true" } else { "" })
            }
            RaftBody::RegisterClient { sequence } => write!(f, "RegisterClient[sequence={sequence}]"),
            RaftBody::RegisterReply {
                sequence,
                session,
                leader_hint,
            } => write!(
                f,
                "RegisterReply[sequence={sequence}, session={session}, leaderHint={}]",
                Named(*leader_hint)
            ),
            RaftBody::ClientQuery {
                sequence,
                key,
                mode,
                seen,
            } => write!(
                f,
                "ClientQuery[sequence={sequence}, key={key}, mode={mode}{}]",
                Seen(*seen)
            ),
            RaftBody::QueryReply {
                sequence,
                answered,
                value,
                index,
                leader_hint,
                lease,
            } => write!(
                f,
                "QueryReply[sequence={sequence}, answered={answered}, value={}, index={index}, leaderHint={}{}]",
                Text(value.as_deref()),
                Named(*leader_hint),
                if *lease { ", lease=true" } else { "" }
            ),
            RaftBody::TransferLeadership { target } => write!(f, "TransferLeadership[target={target}]"),
            RaftBody::Change(change) => write!(f, "{change}"),
            RaftBody::CatchUp { server } => write!(f, "CatchUp[server={server}]"),
            RaftBody::AutoTransfer => f.write_str("AutoTransfer[]"),
            RaftBody::TimeoutNow { term } => write!(f, "TimeoutNow[term={term}]"),
            RaftBody::InstallSnapshot {
                term,
                snapshot,
                offset,
                done,
            } => {
                write!(f, "InstallSnapshot[term={term}, snapshot={snapshot}")?;
                if *offset != 0 || !*done {
                    write!(f, ", offset={offset}, done={done}")?;
                }
                f.write_str("]")
            }
            RaftBody::SnapshotReply {
                term,
                index,
                received,
            } => write!(
                f,
                "SnapshotReply[term={term}, index={index}, received={received}]"
            ),
            RaftBody::ReadIndex { term, read } => write!(f, "ReadIndex[term={term}, read={read}]"),
            RaftBody::ReadIndexReply {
                term,
                read,
                granted,
                read_index,
            } => write!(
                f,
                "ReadIndexReply[term={term}, read={read}, granted={granted}, readIndex={read_index}]"
            ),
        }
    }
}

impl MessageBody for RaftBody {
    /// The records a message carries (ADR-0034): an AppendEntries carries its entries.
    fn payload(&self) -> i64 {
        match self {
            RaftBody::AppendEntries { entries, .. } => entries.len() as i64,
            RaftBody::InstallSnapshot { snapshot, .. } => snapshot.records(),
            _ => 0,
        }
    }
}

/// The commands of entries servers make themselves, which no client sends: the no-op, a configuration entry, and
/// a registration (ADR-0023).
pub const NOOP: &str = "noop";
pub const CONFIG: &str = "config";
pub const REGISTER: &str = "register";
/// A registered client's keep-alive (ADR-0023).
pub const KEEPALIVE: &str = "keepalive";

pub fn server_made(command: &str) -> bool {
    command == NOOP || command == CONFIG || command == REGISTER
}

/// The key-value view of applied commands (ADR-0018): `key=value` sets the key named before the first `=`; a
/// command without one, such as the no-op, sets nothing.
pub(crate) fn apply_command(values: &mut BTreeMap<String, String>, command: &str) {
    if let Some((key, value)) = command.split_once('=') {
        values.insert(key.to_string(), value.to_string());
    }
}
