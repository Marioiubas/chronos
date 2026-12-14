//! A client of the cluster on its own node (ADR-0016), as Java's `RaftClient` is for a client with one operation at
//! a time: it sends its writes in order from tick `start`, first to the first server, then wherever answers point
//! it. A success completes a write; a refusal from the server it asked, or no answer within `timeout` ticks, leads to
//! a retry, or, at most once, to giving up. Answers about writes no longer outstanding are ignored. It is never a
//! member, keeps nothing on disk, and does not recover from a crash.
//!
//! The Java client's later features (reads, ADR-0018; windows and floors, ADR-0022; sessions, ADR-0023 and ADR-0030;
//! FIFO order, ADR-0028; seen indexes, ADR-0036) come with the milestones that port them (ADR-0041). The methods keep
//! the Java names and order, and the paths those features take are left out rather than imitated.

use super::values::{server_made, Raft, RaftBody, RaftNote, KEEPALIVE};
use crate::core::NodeId;
use crate::error::{argument, state, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

/// Fires once, at the start tick.
pub const START_TIMER: &str = "start";
/// The retry timeout of the outstanding request, for a client with a window of 1.
pub const REQUEST_TIMER: &str = "request";
/// How many operations a client keeps outstanding: one, until windows are ported (ADR-0022).
const WINDOW: usize = 1;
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

/// How the client works (Java's `ClientPolicy` with linearizable reads, a window of 1, no session, no FIFO order,
/// and nothing seen): its mode, its start tick, and its retry timeout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientPolicy {
    mode: Mode,
    start: i64,
    timeout: i64,
}

impl ClientPolicy {
    pub fn of(mode: Mode, start: i64, timeout: i64) -> Result<ClientPolicy> {
        if start < 1 || timeout < 1 {
            return argument("Start and timeout are at least one tick");
        }
        Ok(ClientPolicy {
            mode,
            start,
            timeout,
        })
    }

    pub fn mode(&self) -> Mode {
        self.mode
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
    /// A write acknowledged.
    Completed,
    /// A write given up at most once.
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
    /// The operations in progress, by slot from 1 to the window (here, 1).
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
}

impl RaftClient {
    /// A client with one write at a time, `operations` in order, among `servers`.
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
        };
        for operation in operations {
            client.add(operation)?;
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

    /// Fails as handing this client `operation` would: a write it already has, or a command reserved for servers
    /// and keep-alives (ADR-0023). Reads (ADR-0018) are not ported yet.
    pub fn require_new(&self, operation: &str) -> Result<()> {
        if is_read(operation) {
            return state(format!(
                "Reads by clients come with ADR-0018's milestone (ADR-0041): {operation}"
            ));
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
        if self.operations.is_empty() {
            self.begun = true;
            Ok(())
        } else {
            context.start_timer(START_TIMER, self.policy.start)
        }
    }

    /// A further operation from the scenario: started at once if a slot is free, else queued.
    pub fn on_input(&mut self, context: &mut Context<'_>, input: &RaftBody) -> Result<()> {
        let RaftBody::ClientCommand { command } = input else {
            return argument(format!("Not a client operation: {input}"));
        };
        self.add(command)?;
        self.fill(context)
    }

    pub fn on_timer(&mut self, context: &mut Context<'_>, timer: &str) -> Result<()> {
        if timer == START_TIMER {
            self.begun = true;
            return self.fill(context);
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
        self.guess = next;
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
        let RaftBody::ClientReply {
            sequence: reply_sequence,
            applied: success,
            leader_hint: hint,
        } = *message.body()
        else {
            return argument(format!("Not a client reply: {}", message.body()));
        };
        if success {
            self.unanswered.remove(&reply_sequence);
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
        if success {
            context.cancel_timer(self.timer_of(&outstanding))?;
            context.observe(RaftNote::CommandCompleted {
                command: self.operations[outstanding.operation].clone(),
                attempts: outstanding.attempts,
            });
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
        context.cancel_timer(self.timer_of(&outstanding))?;
        let next = match hint {
            Some(hint) if self.servers.contains(&hint) => hint,
            _ => self.after(source),
        };
        self.guess = next;
        self.retry_or_abandon(context, slot)
    }

    /// Abandoned at most once, and otherwise sent again with a new number (at least once) or the same one (exactly
    /// once).
    fn retry_or_abandon(&mut self, context: &mut Context<'_>, slot: usize) -> Result<()> {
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

    /// Starts operations in order while slots are free (one, here).
    fn fill(&mut self, context: &mut Context<'_>) -> Result<()> {
        if !self.working() {
            return Ok(());
        }
        while self.next_operation < self.operations.len() && self.slots.len() < WINDOW {
            let mut slot = 1;
            while self.slots.contains_key(&slot) {
                slot += 1;
            }
            let outstanding = Outstanding {
                operation: self.next_operation,
                slot,
                sequence: 0,
                attempts: 0,
                target: self.guess,
            };
            self.next_operation += 1;
            self.slots.insert(slot, outstanding);
            self.send(context, slot, true)?;
        }
        Ok(())
    }

    /// Sends the operation in `slot` to the guess, with a new number or its current one, and starts its timer.
    fn send(&mut self, context: &mut Context<'_>, slot: usize, new_sequence: bool) -> Result<()> {
        let guess = self.guess;
        if new_sequence {
            let sequence = self.next_sequence;
            self.next_sequence += 1;
            let operation = self.slots[&slot].operation;
            self.operation_of.insert(sequence, operation);
            self.unanswered.insert(sequence);
            self.slots
                .get_mut(&slot)
                .expect("the slot is taken")
                .sequence = sequence;
        }
        let timer = self.timer_of(&self.slots[&slot]);
        let outstanding = self.slots.get_mut(&slot).expect("the slot is taken");
        outstanding.target = guess;
        outstanding.attempts += 1;
        let request = RaftBody::ClientRequest {
            sequence: outstanding.sequence,
            command: self.operations[outstanding.operation].clone(),
        }
        .checked()?;
        context.send(guess, request)?;
        context.start_timer(timer, self.policy.timeout)
    }

    fn working(&self) -> bool {
        self.begun
    }

    fn abandon(&mut self, context: &mut Context<'_>, position: usize) {
        self.finished.insert(position, Outcome::Abandoned);
        context.observe(RaftNote::CommandAbandoned {
            command: self.operations[position].clone(),
        });
    }

    /// Each slot's retry timer; with a window of 1, the one request timer (windows come with ADR-0022).
    fn timer_of(&self, _outstanding: &Outstanding) -> &'static str {
        REQUEST_TIMER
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
