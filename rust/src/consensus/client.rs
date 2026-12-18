//! A client of the cluster on its own node (ADR-0016), as Java's `RaftClient`: it sends its writes in order from tick
//! `start`, first to the first server, then wherever answers point it. A success completes a write; a refusal from the server it asked, or no answer within `timeout` ticks, leads to
//! a retry, or, at most once, to giving up. Answers about writes no longer outstanding are ignored. It is never a
//! member, keeps nothing on disk, and does not recover from a crash.
//!
//! A client also reads (ADR-0018): an operation `?key` is sent as a query in the policy's read mode, at the leader
//! (`LOCAL` or `READ_INDEX`), and is always retried with a new number.
//!
//! Since ADR-0022 its policy says how it works. With a window above 1 it keeps that many operations outstanding, each
//! in a slot with its own retry timer, and sends with each write its acknowledged floor. With `FOLLOWER` reads each
//! read goes first to the policy's home server. A window of 1 behaves exactly as before.
//!
//! Since ADR-0023 a client whose policy has a [`SessionPolicy`] registers at its start tick, retrying like a write,
//! and starts its operations once registered; its writes then name its session. Each keep-alive interval that passes
//! with nothing outstanding, it sends a keep-alive, which is not retried: an unanswered one only moves its guess at
//! the leader. Until it is answered, its number holds the floor that writes carry. Told its session expired, it
//! stops, abandoning every operation it has not finished and any handed to it later, or registers again and resends
//! its outstanding operations in the new session.
//!
//! Since ADR-0024 it may read under the leader's lease; since ADR-0028 an exactly-once client may keep FIFO order,
//! each write naming its outstanding predecessor; since ADR-0030 a session policy may retry its registrations and
//! keep-alives with their numbers; since ADR-0035 it may read serializably at a home server; since ADR-0036 it may
//! track the highest index any answer has given it and send it with every query, write, and keep-alive. The methods keep the Java names and order, and the paths those features take are left
//! out rather than imitated.

use super::values::{
    require_key, server_made, Listed, QueryAnswered, Raft, RaftBody, RaftNote, ReadMode, KEEPALIVE,
};
use crate::core::NodeId;
use crate::error::{argument, state, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

/// Fires once, at the start tick.
pub const START_TIMER: &str = "start";
/// The retry timeout of the outstanding request, for a client with a window of 1; with a window, slot `s` uses
/// `request-s` (ADR-0022).
pub const REQUEST_TIMER: &str = "request";
/// The retry timeout of an outstanding registration (ADR-0023).
pub const REGISTER_TIMER: &str = "register";
/// Fires every keep-alive interval while the client holds a session (ADR-0023).
pub const KEEPALIVE_TIMER: &str = "keepalive";
/// The retry timeout of an outstanding keep-alive, with retried session requests (ADR-0030).
pub const KEEPALIVE_RETRY_TIMER: &str = "keepalive-retry";
/// The prefix of an operation that reads a key (ADR-0018).
pub const READ_PREFIX: &str = "?";

type Context<'a> = NodeContext<'a, Raft>;

/// What the client does when a request is refused or unanswered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Never retries: a refusal or a timeout abandons the command.
    AtMostOnce,
    /// Retries with a new sequence number, so the cluster cannot tell a retry from a new command.
    AtLeastOnce,
    /// Retries with the same sequence number, so the sessions ignore a second appearance.
    ExactlyOnce,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::AtMostOnce, Mode::AtLeastOnce, Mode::ExactlyOnce];

    /// `at-most-once`, `at-least-once`, or `exactly-once`.
    pub fn label(self) -> &'static str {
        match self {
            Mode::AtMostOnce => "at-most-once",
            Mode::AtLeastOnce => "at-least-once",
            Mode::ExactlyOnce => "exactly-once",
        }
    }

    /// The mode with this label.
    pub fn parse(label: &str) -> Result<Mode> {
        match Mode::ALL.into_iter().find(|mode| mode.label() == label) {
            Some(mode) => Ok(mode),
            None => argument(format!(
                "Expected at-most-once, at-least-once, or exactly-once but got {label}"
            )),
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// What a client does once told its session expired (ADR-0023).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterExpiry {
    /// Gives up every operation outstanding or waiting, and any handed to it later (LogCabin crashes the client).
    Stop,
    /// Registers again and resends its outstanding operations in the new session, with new numbers: a command that
    /// ran before the expiry may run twice.
    Reregister,
}

impl AfterExpiry {
    pub const ALL: [AfterExpiry; 2] = [AfterExpiry::Stop, AfterExpiry::Reregister];

    /// `stop` or `reregister`.
    pub fn label(self) -> &'static str {
        match self {
            AfterExpiry::Stop => "stop",
            AfterExpiry::Reregister => "reregister",
        }
    }

    /// The choice with this label.
    pub fn parse(label: &str) -> Result<AfterExpiry> {
        match AfterExpiry::ALL
            .into_iter()
            .find(|choice| choice.label() == label)
        {
            Some(choice) => Ok(choice),
            None => argument(format!("Expected stop or reregister but got {label}")),
        }
    }
}

/// How a client keeps a registered session (ADR-0023; Ongaro 2014, §6.3): it registers before its first operation,
/// sends a keep-alive each `keep_alive` ticks that pass with nothing outstanding (0 for none), and after its session
/// expires does what `after_expiry` says. Retried registrations and keep-alives (ADR-0030) come with their milestone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionPolicy {
    keep_alive: i64,
    after_expiry: AfterExpiry,
    retried: bool,
}

impl SessionPolicy {
    /// A policy whose registrations and keep-alives are retried as before ADR-0030.
    pub fn new(keep_alive: i64, after_expiry: AfterExpiry) -> Result<SessionPolicy> {
        if keep_alive < 0 {
            return argument(format!(
                "A keep-alive interval is 0 (none) or a number of ticks, not {keep_alive}"
            ));
        }
        Ok(SessionPolicy {
            keep_alive,
            after_expiry,
            retried: false,
        })
    }

    /// The same policy with its session requests retried like an exactly-once write (ADR-0030), or as before: every
    /// attempt of one registration carries the same number, and a keep-alive is sent again with its number until it
    /// is answered.
    pub fn with_retries(self, enabled: bool) -> SessionPolicy {
        SessionPolicy {
            retried: enabled,
            ..self
        }
    }

    /// Whether its session requests are retried with their numbers (ADR-0030).
    pub fn retried(&self) -> bool {
        self.retried
    }

    pub fn keep_alive(&self) -> i64 {
        self.keep_alive
    }

    pub fn after_expiry(&self) -> AfterExpiry {
        self.after_expiry
    }
}

/// How the client works (Java's `ClientPolicy`): its mode, its read mode, the home server it sends each read to
/// first, only for reads at a home (ADR-0022, ADR-0035), how many operations it keeps outstanding, its start tick, its
/// retry timeout, its session policy, none for the implicit session (ADR-0023), FIFO order (ADR-0028), and whether it
/// tracks the highest index it has seen and sends it with every query, write, and keep-alive (ADR-0036).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientPolicy {
    mode: Mode,
    read_mode: ReadMode,
    home: Option<NodeId>,
    window: i32,
    start: i64,
    timeout: i64,
    session: Option<SessionPolicy>,
    fifo: bool,
    seen: bool,
}

impl ClientPolicy {
    /// A policy with `READ_INDEX` reads, as Java's `ClientPolicy.of`.
    pub fn of(mode: Mode, start: i64, timeout: i64) -> Result<ClientPolicy> {
        ClientPolicy::checked(ClientPolicy {
            mode,
            read_mode: ReadMode::ReadIndex,
            home: None,
            window: 1,
            start,
            timeout,
            session: None,
            fifo: false,
            seen: false,
        })
    }

    /// Every field given, with Java's checks (ADR-0039 reads a policy back from a run file this way).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mode: Mode,
        read_mode: ReadMode,
        home: Option<NodeId>,
        window: i32,
        start: i64,
        timeout: i64,
        session: Option<SessionPolicy>,
        fifo: bool,
        seen: bool,
    ) -> Result<ClientPolicy> {
        ClientPolicy::checked(ClientPolicy {
            mode,
            read_mode,
            home,
            window,
            start,
            timeout,
            session,
            fifo,
            seen,
        })
    }

    /// Java's compact constructor: the same checks in the same order.
    fn checked(policy: ClientPolicy) -> Result<ClientPolicy> {
        if policy.read_mode.reads_at_home() != policy.home.is_some() {
            return argument(
                "A client has a home server exactly when it reads at followers or serializably",
            );
        }
        if policy.window < 1 {
            return argument(format!(
                "A client keeps at least one operation outstanding, not {}",
                policy.window
            ));
        }
        if policy.start < 1 || policy.timeout < 1 {
            return argument("Start and timeout are at least one tick");
        }
        if policy.fifo && policy.mode != Mode::ExactlyOnce {
            return argument(format!(
                "FIFO order needs retries that keep their numbers (ADR-0028), not {}",
                policy.mode.label()
            ));
        }
        Ok(policy)
    }

    /// The same policy reading at the leader in `read_mode`: `LOCAL`, `READ_INDEX`, or `LEASE` (ADR-0024); reads at
    /// a home server need one (ADR-0022, ADR-0035).
    pub fn with_reads(self, read_mode: ReadMode) -> Result<ClientPolicy> {
        ClientPolicy::checked(ClientPolicy {
            read_mode,
            home: None,
            ..self
        })
    }

    /// The same policy with follower reads, each sent first to `server` (ADR-0022).
    pub fn reading_at(self, server: NodeId) -> Result<ClientPolicy> {
        self.reading_at_in(server, ReadMode::Follower)
    }

    /// The same policy reading in `reads`, a mode that reads at a home (`FOLLOWER` or `SERIALIZABLE`), with each read
    /// sent first to `server` (ADR-0035).
    pub fn reading_at_in(self, server: NodeId, reads: ReadMode) -> Result<ClientPolicy> {
        ClientPolicy::checked(ClientPolicy {
            read_mode: reads,
            home: Some(server),
            ..self
        })
    }

    /// The same policy with up to `operations` outstanding at once (ADR-0022).
    pub fn with_window(self, operations: i32) -> Result<ClientPolicy> {
        ClientPolicy::checked(ClientPolicy {
            window: operations,
            ..self
        })
    }

    /// The same policy registering and keeping its session as `policy` says; none never registers (ADR-0023).
    pub fn with_session(self, policy: Option<SessionPolicy>) -> Result<ClientPolicy> {
        ClientPolicy::checked(ClientPolicy {
            session: policy,
            ..self
        })
    }

    /// The same policy with FIFO order for its writes (ADR-0028), or without it.
    pub fn with_fifo(self, ordered: bool) -> Result<ClientPolicy> {
        ClientPolicy::checked(ClientPolicy {
            fifo: ordered,
            ..self
        })
    }

    /// Whether its writes keep the order it issued them (ADR-0028).
    pub fn fifo(&self) -> bool {
        self.fifo
    }

    /// The same policy keeping the highest index it has seen and sending it with every request (ADR-0036), or not.
    pub fn with_seen(self, tracking: bool) -> Result<ClientPolicy> {
        ClientPolicy::checked(ClientPolicy {
            seen: tracking,
            ..self
        })
    }

    /// Whether it tracks the highest index it has seen (ADR-0036).
    pub fn seen(&self) -> bool {
        self.seen
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn read_mode(&self) -> ReadMode {
        self.read_mode
    }

    /// How the client keeps a registered session; none for the implicit one (ADR-0023).
    pub fn session(&self) -> Option<SessionPolicy> {
        self.session
    }

    /// The server each read goes to first, for follower reads; none otherwise.
    pub fn home(&self) -> Option<NodeId> {
        self.home
    }

    pub fn window(&self) -> i32 {
        self.window
    }

    pub fn start(&self) -> i64 {
        self.start
    }

    pub fn timeout(&self) -> i64 {
        self.timeout
    }
}

/// What became of an operation so far (ADR-0022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Not started: it waits for a free slot or the start tick.
    Waiting,
    /// Sent, with no success yet.
    Outstanding,
    /// A write acknowledged or a read answered.
    Completed,
    /// A write given up at most once, or any operation of a client that stopped after its session expired.
    Abandoned,
}

/// An operation in progress, in its slot: its current sequence number, attempts, and where it went.
#[derive(Debug, Clone)]
struct Outstanding {
    operation: usize,
    slot: usize,
    sequence: i64,
    attempts: i32,
    /// The server its latest request went to.
    target: NodeId,
    /// Where a follower read goes next: its home first, then wherever answers point it (ADR-0022).
    next: NodeId,
    /// The tick of its first request.
    invoked_at: i64,
}

#[derive(Debug)]
pub struct RaftClient {
    servers: Vec<NodeId>,
    operations: Vec<String>,
    policy: ClientPolicy,
    /// Whether the client performs operations yet: from its start tick, or at once if it had none.
    begun: bool,
    /// The first operation not started yet; `operations.len()` when all have started.
    next_operation: usize,
    next_sequence: i64,
    /// The operations in progress, by slot from 1 to the window.
    slots: BTreeMap<usize, Outstanding>,
    /// Which operation each sequence number was for.
    operation_of: BTreeMap<i64, usize>,
    /// Sequence numbers of writes sent without a success yet: the lowest is the floor (ADR-0022), sent only with a
    /// window above 1.
    unanswered: BTreeSet<i64>,
    /// The client's guess at the leader, where writes go.
    guess: NodeId,
    /// How each finished operation ended, by position.
    finished: BTreeMap<usize, Outcome>,
    /// The answers to completed reads, by position.
    answers: BTreeMap<usize, QueryAnswered>,
    /// The registered session the client works in (ADR-0023); 0 before it registers, after it lost one, or never.
    session: i64,
    /// The first sequence number of the current session: an answer to an earlier number is about an older one.
    session_since: i64,
    /// Whether a registration is outstanding; its latest attempt's number, where that went, and attempts so far.
    registering: bool,
    register_sequence: i64,
    register_target: NodeId,
    register_attempts: i32,
    /// Whether the client stopped after its session expired: it starts nothing more.
    stopped: bool,
    /// The latest keep-alive without an answer, and where it went; 0 when none.
    keep_alive_sequence: i64,
    keep_alive_target: NodeId,
    /// ADR-0036: the highest log index an answer has given this client; 0 before any. Sent only when it tracks.
    seen: i64,
}

impl RaftClient {
    /// A client with `operations` in order, among `servers`, working as `policy` says.
    pub fn new(
        servers: &[NodeId],
        operations: &[&str],
        policy: ClientPolicy,
    ) -> Result<RaftClient> {
        let distinct: BTreeSet<NodeId> = servers.iter().copied().collect();
        if distinct.is_empty() || distinct.len() != servers.len() {
            return argument("Servers must be a non-empty set of distinct nodes");
        }
        let servers: Vec<NodeId> = distinct.into_iter().collect();
        let guess = servers[0];
        let mut client = RaftClient {
            servers,
            operations: Vec::new(),
            policy,
            begun: false,
            next_operation: 0,
            next_sequence: 1,
            slots: BTreeMap::new(),
            operation_of: BTreeMap::new(),
            unanswered: BTreeSet::new(),
            guess,
            finished: BTreeMap::new(),
            answers: BTreeMap::new(),
            session: 0,
            session_since: 0,
            registering: false,
            register_sequence: 0,
            register_target: guess,
            register_attempts: 0,
            stopped: false,
            keep_alive_sequence: 0,
            keep_alive_target: guess,
            seen: 0,
        };
        for operation in operations {
            client.add(operation)?;
        }
        if let Some(home) = policy.home.filter(|home| !client.servers.contains(home)) {
            return argument(format!(
                "Home {home} is not one of the servers {}",
                Listed(&client.servers)
            ));
        }
        Ok(client)
    }

    pub fn servers(&self) -> &[NodeId] {
        &self.servers
    }

    /// Every operation so far, inputs included, in order.
    pub fn operations(&self) -> &[String] {
        &self.operations
    }

    pub fn policy(&self) -> ClientPolicy {
        self.policy
    }

    pub fn mode(&self) -> Mode {
        self.policy.mode
    }

    pub fn read_mode(&self) -> ReadMode {
        self.policy.read_mode
    }

    /// The operations that write, in order.
    pub fn commands(&self) -> Vec<&str> {
        self.operations
            .iter()
            .map(String::as_str)
            .filter(|operation| !is_read(operation))
            .collect()
    }

    /// The registered session the client works in now; 0 when it has none (ADR-0023).
    pub fn session(&self) -> i64 {
        self.session
    }

    /// True once the client stopped after its session expired (ADR-0023).
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// ADR-0036: the highest log index an answer has given this client so far; 0 before any.
    pub fn seen(&self) -> i64 {
        self.seen
    }

    /// The answer to the read at `position`, once it completed.
    pub fn answer(&self, position: usize) -> Option<&QueryAnswered> {
        self.answers.get(&position)
    }

    /// The operations in progress now, by their position in [`operations`](Self::operations), in order.
    pub fn outstanding(&self) -> Vec<usize> {
        let mut positions: Vec<usize> = self.slots.values().map(|o| o.operation).collect();
        positions.sort_unstable();
        positions
    }

    /// How many operations have started.
    pub fn started(&self) -> usize {
        self.next_operation
    }

    /// What became of the operation at `position` so far.
    pub fn outcome(&self, position: usize) -> Result<Outcome> {
        if position >= self.operations.len() {
            return argument(format!(
                "No operation {position} among {}",
                self.operations.len()
            ));
        }
        if let Some(&outcome) = self.finished.get(&position) {
            return Ok(outcome);
        }
        Ok(if position < self.next_operation {
            Outcome::Outstanding
        } else {
            Outcome::Waiting
        })
    }

    /// Fails as handing this client `operation` would: a read of an invalid key, a write it already has, or a
    /// command reserved for servers and keep-alives (ADR-0023).
    pub fn require_new(&self, operation: &str) -> Result<()> {
        if is_read(operation) {
            return require_key(key_of(operation));
        }
        if server_made(operation) || operation == KEEPALIVE {
            return argument(format!(
                "A client's commands exclude the reserved {operation}"
            ));
        }
        if self.operations.iter().any(|known| known == operation) {
            return argument(format!("A client's commands must be distinct: {operation}"));
        }
        Ok(())
    }

    pub fn on_start(&mut self, context: &mut Context<'_>) -> Result<()> {
        if self.servers.contains(&context.self_id()) {
            return state(format!("{} cannot be its own server", context.self_id()));
        }
        if self.operations.is_empty() && self.policy.session.is_none() {
            self.begun = true;
            Ok(())
        } else {
            context.start_timer(START_TIMER, self.policy.start)
        }
    }

    /// A further operation from the scenario: started at once if a slot is free, else queued. A client that stopped
    /// abandons it (ADR-0023).
    pub fn on_input(&mut self, context: &mut Context<'_>, input: &RaftBody) -> Result<()> {
        let RaftBody::ClientCommand { command } = input else {
            return argument(format!("Not a client operation: {input}"));
        };
        self.add(command)?;
        if self.stopped {
            self.abandon_waiting(context);
            Ok(())
        } else {
            self.fill(context)
        }
    }

    pub fn on_timer(&mut self, context: &mut Context<'_>, timer: &str) -> Result<()> {
        match timer {
            START_TIMER => {
                self.begun = true;
                return if self.policy.session.is_some() {
                    self.register(context)
                } else {
                    self.fill(context)
                };
            }
            REGISTER_TIMER => {
                self.guess = self.after(self.register_target);
                return self.send_registration(context);
            }
            KEEPALIVE_TIMER => return self.keep_alive(context),
            KEEPALIVE_RETRY_TIMER => {
                self.guess = self.after(self.keep_alive_target);
                return self.send_keep_alive(context);
            }
            _ => {}
        }
        let Some(slot) = self
            .slots
            .values()
            .filter(|candidate| self.timer_of(candidate) == timer)
            .map(|candidate| candidate.slot)
            .next_back()
        else {
            return state(format!(
                "Timer {timer} fired with no request outstanding in its slot"
            ));
        };
        let next = self.after(self.slots[&slot].target);
        if !self.follower_read(&self.slots[&slot]) {
            self.guess = next;
        }
        self.slots.get_mut(&slot).expect("the slot is taken").next = next;
        self.retry_or_abandon(context, slot)
    }

    pub fn on_message(
        &mut self,
        context: &mut Context<'_>,
        message: &Message<RaftBody>,
    ) -> Result<()> {
        let source = message.source();
        if !self.servers.contains(&source) {
            return argument(format!("Reply from non-server {source}"));
        }
        if self.policy.seen {
            // ADR-0036: every index an answer names has been seen, whatever becomes of the answer below.
            if let RaftBody::ClientReply { index, .. } | RaftBody::QueryReply { index, .. } =
                message.body()
            {
                self.seen = self.seen.max(*index);
            }
        }
        match message.body() {
            RaftBody::RegisterReply {
                sequence,
                session,
                leader_hint,
            } => {
                return self.on_register_reply(context, source, *sequence, *session, *leader_hint);
            }
            RaftBody::ClientReply {
                sequence,
                expired: true,
                ..
            } => return self.on_session_expired(context, *sequence),
            RaftBody::ClientReply {
                sequence,
                applied,
                leader_hint,
                ..
            } if self.keep_alive_sequence != 0 && *sequence == self.keep_alive_sequence => {
                return self.on_keep_alive_reply(
                    context,
                    source,
                    *sequence,
                    *applied,
                    *leader_hint,
                );
            }
            _ => {}
        }
        let (reply_sequence, success, hint) = match message.body() {
            RaftBody::ClientReply {
                sequence,
                applied,
                leader_hint,
                ..
            } => {
                if *applied {
                    self.unanswered.remove(sequence);
                }
                (*sequence, *applied, *leader_hint)
            }
            RaftBody::QueryReply {
                sequence,
                answered,
                leader_hint,
                ..
            } => (*sequence, *answered, *leader_hint),
            body => return argument(format!("Not a client reply: {body}")),
        };
        if success
            && self.policy.fifo
            && matches!(message.body(), RaftBody::ClientReply { .. })
            && reply_sequence < self.session_since
        {
            return Ok(()); // ADR-0028: a success from before this session; the write was resent in it, completes there
        }
        let operation = self.operation_of.get(&reply_sequence).copied();
        let Some(slot) = self
            .slots
            .values()
            .filter(|candidate| Some(candidate.operation) == operation)
            .map(|candidate| candidate.slot)
            .next_back()
        else {
            return Ok(()); // an answer about an operation no longer outstanding
        };
        let outstanding = self.slots[&slot].clone();
        let text = self.operations[outstanding.operation].clone();
        let query = match message.body() {
            RaftBody::QueryReply {
                value,
                index,
                lease,
                ..
            } => Some((value.clone(), *index, *lease)),
            _ => None,
        };
        if is_read(&text) != query.is_some() {
            return argument(format!("A {} does not answer {text}", message.body()));
        }
        if success {
            context.cancel_timer(&self.timer_of(&outstanding))?;
            if let Some((value, index, lease)) = query {
                let answered = QueryAnswered {
                    key: key_of(&text).to_string(),
                    value,
                    index,
                    mode: self.policy.read_mode,
                    invoked_at: outstanding.invoked_at,
                    attempts: outstanding.attempts,
                    lease,
                }
                .checked()?;
                self.answers.insert(outstanding.operation, answered.clone());
                context.observe(RaftNote::QueryAnswered(answered));
            } else {
                context.observe(RaftNote::CommandCompleted {
                    command: text,
                    attempts: outstanding.attempts,
                });
            }
            self.finished
                .insert(outstanding.operation, Outcome::Completed);
            if let Some(hint) = hint {
                self.guess = hint;
            }
            return self.finish(context, slot);
        }
        if source != outstanding.target || reply_sequence != outstanding.sequence || !self.working()
        {
            return Ok(()); // a refusal of a request the client no longer waits on
        }
        context.cancel_timer(&self.timer_of(&outstanding))?;
        let useful = hint.is_some_and(|hint| self.servers.contains(&hint));
        let next = match hint {
            Some(hint) if useful => hint,
            _ => self.after(source),
        };
        if !self.follower_read(&outstanding) || useful {
            self.guess = next;
        }
        self.slots.get_mut(&slot).expect("the slot is taken").next = next;
        self.retry_or_abandon(context, slot)
    }

    /// A read is always retried with a new number. A write is abandoned at most once, and otherwise sent again with
    /// a new number (at least once) or the same one (exactly once).
    fn retry_or_abandon(&mut self, context: &mut Context<'_>, slot: usize) -> Result<()> {
        if is_read(&self.operations[self.slots[&slot].operation]) {
            return self.send(context, slot, true);
        }
        match self.policy.mode {
            Mode::AtMostOnce => {
                let operation = self.slots[&slot].operation;
                self.abandon(context, operation);
                self.finish(context, slot)
            }
            Mode::AtLeastOnce => self.send(context, slot, true),
            Mode::ExactlyOnce => self.send(context, slot, false),
        }
    }

    /// Frees the slot and starts the next operation in it.
    fn finish(&mut self, context: &mut Context<'_>, slot: usize) -> Result<()> {
        self.slots.remove(&slot);
        self.fill(context)
    }

    /// Starts operations in order while a slot is free, once the client works.
    fn fill(&mut self, context: &mut Context<'_>) -> Result<()> {
        if !self.working() {
            return Ok(());
        }
        while self.next_operation < self.operations.len()
            && self.slots.len() < self.policy.window as usize
        {
            let mut slot = 1;
            while self.slots.contains_key(&slot) {
                slot += 1;
            }
            let mut outstanding = Outstanding {
                operation: self.next_operation,
                slot,
                sequence: 0,
                attempts: 0,
                target: self.guess,
                next: self.guess,
                invoked_at: 0,
            };
            if self.follower_read(&outstanding) {
                outstanding.next = self.policy.home.expect("a follower read has a home");
            }
            self.next_operation += 1;
            self.slots.insert(slot, outstanding);
            self.send(context, slot, true)?;
        }
        Ok(())
    }

    /// Sends the operation in `slot` with a new or the same number: a follower read to where it is due, anything else
    /// to the guessed leader; a write from a client with a window carries the floor. Then starts its timer.
    fn send(&mut self, context: &mut Context<'_>, slot: usize, new_sequence: bool) -> Result<()> {
        let target = if self.follower_read(&self.slots[&slot]) {
            self.slots[&slot].next
        } else {
            self.guess
        };
        let operation = self.slots[&slot].operation;
        let read = is_read(&self.operations[operation]);
        if new_sequence {
            let sequence = self.next_sequence;
            self.next_sequence += 1;
            self.operation_of.insert(sequence, operation);
            if !read {
                self.unanswered.insert(sequence);
            }
            self.slots
                .get_mut(&slot)
                .expect("the slot is taken")
                .sequence = sequence;
        }
        let now = context.now()?.ticks() as i64;
        let timer = self.timer_of(&self.slots[&slot]);
        let after = self.predecessor_of(self.slots[&slot].operation);
        let outstanding = self.slots.get_mut(&slot).expect("the slot is taken");
        if outstanding.attempts == 0 {
            outstanding.invoked_at = now;
        }
        outstanding.target = target;
        outstanding.attempts += 1;
        let text = &self.operations[outstanding.operation];
        let request = if read {
            RaftBody::ClientQuery {
                sequence: outstanding.sequence,
                key: key_of(text).to_string(),
                mode: self.policy.read_mode,
                seen: self.seen_to_send(),
            }
        } else {
            RaftBody::ClientRequest {
                sequence: outstanding.sequence,
                command: text.clone(),
                floor: if self.policy.window > 1 {
                    *self.unanswered.first().expect("this write is unanswered")
                } else {
                    0
                },
                session: self.session,
                after,
                seen: self.seen_to_send(),
            }
        }
        .checked()?;
        context.send(target, request)?;
        context.start_timer(&timer, self.policy.timeout)
    }

    /// ADR-0028: the current number of the write issued just before this one while it is outstanding; 0 when it
    /// succeeded, for the first write, or without FIFO order. Reads in between are skipped.
    fn predecessor_of(&self, operation: usize) -> i64 {
        if !self.policy.fifo {
            return 0;
        }
        let mut previous = operation as i64 - 1;
        while previous >= 0 && is_read(&self.operations[previous as usize]) {
            previous -= 1;
        }
        self.slots
            .values()
            .filter(|candidate| candidate.operation as i64 == previous)
            .map(|candidate| candidate.sequence)
            .next()
            .unwrap_or(0)
    }

    /// Whether the client performs operations now: from its start tick, unless it stopped; and, with a session
    /// policy, only while it holds a session.
    fn working(&self) -> bool {
        self.begun && !self.stopped && (self.policy.session.is_none() || self.session != 0)
    }

    /// ADR-0023: starts a registration; operations wait until it succeeds.
    fn register(&mut self, context: &mut Context<'_>) -> Result<()> {
        self.registering = true;
        self.register_attempts = 0;
        self.register_sequence = 0;
        self.send_registration(context)
    }

    /// Sends a registration attempt to the guessed leader: with a new number, or, with retries (ADR-0030), with the
    /// number of this registration's first attempt.
    fn send_registration(&mut self, context: &mut Context<'_>) -> Result<()> {
        let retried = self.policy.session.is_some_and(|policy| policy.retried);
        if self.register_sequence == 0 || !retried {
            self.register_sequence = self.next_sequence;
            self.next_sequence += 1;
        }
        self.register_target = self.guess;
        self.register_attempts += 1;
        let request = RaftBody::RegisterClient {
            sequence: self.register_sequence,
        }
        .checked()?;
        context.send(self.guess, request)?;
        context.start_timer(REGISTER_TIMER, self.policy.timeout)
    }

    /// The first success of any attempt opens the session: the client resends what was outstanding, with new
    /// numbers, and starts what waits. A refusal of the latest attempt sends another to the hint, or else to the next
    /// server.
    fn on_register_reply(
        &mut self,
        context: &mut Context<'_>,
        source: NodeId,
        sequence: i64,
        session: i64,
        hint: Option<NodeId>,
    ) -> Result<()> {
        if !self.registering {
            return Ok(()); // an answer to a registration already settled
        }
        if session > 0 {
            context.cancel_timer(REGISTER_TIMER)?;
            self.registering = false;
            self.session = session;
            self.session_since = self.next_sequence;
            self.guess = hint.expect("a registration is answered by its leader");
            if self.register_attempts < 1 {
                return argument("A registration took at least one request");
            }
            context.observe(RaftNote::SessionOpened {
                session,
                attempts: self.register_attempts,
            });
            let session_policy = self.policy.session.expect("a registering client has one");
            if session_policy.keep_alive > 0 {
                context.start_timer(KEEPALIVE_TIMER, session_policy.keep_alive)?;
            }
            let mut resend: Vec<usize> = self.slots.keys().copied().collect();
            if self.policy.fifo {
                resend.sort_by_key(|slot| self.slots[slot].operation); // ADR-0028: issue order, stable as Java's
            }
            for slot in resend {
                self.send(context, slot, true)?;
            }
            return self.fill(context);
        }
        if source != self.register_target || sequence != self.register_sequence {
            return Ok(()); // a refusal of an attempt the client no longer waits on
        }
        context.cancel_timer(REGISTER_TIMER)?;
        self.guess = match hint {
            Some(hint) if self.servers.contains(&hint) => hint,
            _ => self.after(source),
        };
        self.send_registration(context)
    }

    /// ADR-0023: the current session expired. The client forgets its keep-alive and its outstanding requests'
    /// numbers, and stops or registers again. An answer about an older session changes nothing.
    fn on_session_expired(&mut self, context: &mut Context<'_>, sequence: i64) -> Result<()> {
        if self.session == 0 || sequence < self.session_since {
            return Ok(());
        }
        context.observe(RaftNote::SessionLost {
            session: self.session,
        });
        self.session = 0;
        self.keep_alive_sequence = 0;
        context.cancel_timer(KEEPALIVE_TIMER)?;
        context.cancel_timer(KEEPALIVE_RETRY_TIMER)?;
        self.unanswered.clear();
        let timers: Vec<String> = self
            .slots
            .values()
            .map(|outstanding| self.timer_of(outstanding))
            .collect();
        for timer in timers {
            context.cancel_timer(&timer)?;
        }
        let session_policy = self
            .policy
            .session
            .expect("a client with a session has a policy");
        if session_policy.after_expiry == AfterExpiry::Stop {
            self.stopped = true;
            let positions: Vec<usize> = self.slots.values().map(|o| o.operation).collect();
            for position in positions {
                self.abandon(context, position);
            }
            self.slots.clear();
            self.abandon_waiting(context);
            Ok(())
        } else {
            self.register(context)
        }
    }

    /// Each interval: if the last keep-alive went unanswered and the guess has not moved since, the next server
    /// becomes the guess; with nothing outstanding, a new keep-alive goes to the guess. With retries (ADR-0030) an
    /// outstanding keep-alive is still being retried, and a new one waits for it.
    fn keep_alive(&mut self, context: &mut Context<'_>) -> Result<()> {
        let session_policy = self.policy.session.expect("a keeping client has a policy");
        context.start_timer(KEEPALIVE_TIMER, session_policy.keep_alive)?;
        if session_policy.retried {
            if self.keep_alive_sequence == 0 && self.slots.is_empty() {
                self.keep_alive_sequence = self.next_sequence;
                self.next_sequence += 1;
                self.unanswered.insert(self.keep_alive_sequence); // the floor waits for it until a success (ADR-0030)
                self.send_keep_alive(context)?;
            }
            return Ok(());
        }
        if self.keep_alive_sequence != 0 && self.guess == self.keep_alive_target {
            self.guess = self.after(self.keep_alive_target);
        }
        self.keep_alive_sequence = 0;
        if !self.slots.is_empty() {
            return Ok(());
        }
        self.keep_alive_sequence = self.next_sequence;
        self.next_sequence += 1;
        self.unanswered.insert(self.keep_alive_sequence); // the floor waits for it (ADR-0022, corrected before v1.19)
        self.keep_alive_target = self.guess;
        let request = RaftBody::ClientRequest {
            sequence: self.keep_alive_sequence,
            command: KEEPALIVE.to_string(),
            floor: 0,
            session: self.session,
            after: 0,
            seen: self.seen_to_send(),
        }
        .checked()?;
        context.send(self.guess, request)
    }

    /// ADR-0036: the index this client has seen, for a client that tracks it; nothing otherwise.
    fn seen_to_send(&self) -> Option<i64> {
        self.policy.seen.then_some(self.seen)
    }

    /// ADR-0030: sends the outstanding keep-alive, with its number, to the guessed leader, and waits for its answer.
    fn send_keep_alive(&mut self, context: &mut Context<'_>) -> Result<()> {
        self.keep_alive_target = self.guess;
        let request = RaftBody::ClientRequest {
            sequence: self.keep_alive_sequence,
            command: KEEPALIVE.to_string(),
            floor: 0,
            session: self.session,
            after: 0,
            seen: self.seen_to_send(),
        }
        .checked()?;
        context.send(self.guess, request)?;
        context.start_timer(KEEPALIVE_RETRY_TIMER, self.policy.timeout)
    }

    /// A refusal of the latest keep-alive moves the guess to the hint, or else to the next server, unless it moved
    /// already. A success, or without retries a refusal from the server it went to, answers it: its number no longer
    /// holds the floor. With retries (ADR-0030) a success ends the keep-alive and makes the leader that applied it
    /// the guess, and a refusal from where it went sends it again, with its number, to the hint or else to the next
    /// server; its number holds the floor until a success or the session's loss.
    fn on_keep_alive_reply(
        &mut self,
        context: &mut Context<'_>,
        source: NodeId,
        sequence: i64,
        applied: bool,
        hint: Option<NodeId>,
    ) -> Result<()> {
        let retried = self.policy.session.is_some_and(|policy| policy.retried);
        if applied || (!retried && source == self.keep_alive_target) {
            self.unanswered.remove(&sequence); // answered: applied, or refused where it went and not sent again
        }
        if retried {
            if applied {
                self.keep_alive_sequence = 0;
                context.cancel_timer(KEEPALIVE_RETRY_TIMER)?;
                if let Some(leader) = hint.filter(|leader| self.servers.contains(leader)) {
                    self.guess = leader; // the leader that applied it, as a write's success does
                }
            } else if source == self.keep_alive_target {
                self.guess = match hint {
                    Some(hint) if self.servers.contains(&hint) => hint,
                    _ => self.after(source),
                };
                self.send_keep_alive(context)?;
            }
            return Ok(());
        }
        self.keep_alive_sequence = 0;
        if !applied && source == self.keep_alive_target && self.guess == self.keep_alive_target {
            self.guess = match hint {
                Some(hint) if self.servers.contains(&hint) => hint,
                _ => self.after(source),
            };
        }
        Ok(())
    }

    fn abandon(&mut self, context: &mut Context<'_>, position: usize) {
        self.finished.insert(position, Outcome::Abandoned);
        context.observe(RaftNote::CommandAbandoned {
            command: self.operations[position].clone(),
        });
    }

    /// Gives up every operation not started yet.
    fn abandon_waiting(&mut self, context: &mut Context<'_>) {
        while self.next_operation < self.operations.len() {
            let position = self.next_operation;
            self.next_operation += 1;
            self.abandon(context, position);
        }
    }

    /// `request` with a window of 1, as before ADR-0022; else one timer per slot.
    fn timer_of(&self, outstanding: &Outstanding) -> String {
        if self.policy.window == 1 {
            REQUEST_TIMER.to_string()
        } else {
            format!("{REQUEST_TIMER}-{}", outstanding.slot)
        }
    }

    /// A read sent first to the home server: a follower read (ADR-0022).
    fn follower_read(&self, outstanding: &Outstanding) -> bool {
        self.policy.read_mode.reads_at_home() && is_read(&self.operations[outstanding.operation])
    }

    fn add(&mut self, operation: &str) -> Result<()> {
        self.require_new(operation)?;
        self.operations.push(operation.to_string());
        Ok(())
    }

    /// The server after `server` in node order, wrapping around.
    fn after(&self, server: NodeId) -> NodeId {
        let position = self
            .servers
            .iter()
            .position(|&known| known == server)
            .expect("a client's targets are its servers");
        self.servers[(position + 1) % self.servers.len()]
    }
}

/// True for an operation that reads a key (`?key`).
pub fn is_read(operation: &str) -> bool {
    operation.starts_with(READ_PREFIX)
}

/// The key a read names.
fn key_of(read: &str) -> &str {
    &read[READ_PREFIX.len()..]
}

/// A client on the network, shared with its cluster, which reads its state between runs.
pub(crate) struct Client(pub Rc<RefCell<RaftClient>>);

impl NodeBehavior<Raft> for Client {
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

    /// A client keeps nothing on disk, so it cannot resume after a crash.
    fn on_recover(&mut self, _context: &mut NodeContext<'_, Raft>) -> Result<()> {
        state("A client does not recover from a crash (ADR-0016)")
    }

    fn on_input(&mut self, context: &mut NodeContext<'_, Raft>, input: &RaftBody) -> Result<()> {
        self.0.borrow_mut().on_input(context, input)
    }
}
