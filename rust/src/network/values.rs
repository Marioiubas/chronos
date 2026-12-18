//! The network's immutable values: links, messages, conditions, drop reasons, trace events, controls, and the
//! draw counts by stream domain.

use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use std::fmt;
use std::rc::Rc;

/// What one protocol's nodes send and note: one body type for messages and client inputs, one note type for
/// observations. The Java network takes any `MessageBody` and any `Observation`.
pub trait Protocol: 'static {
    type Body: MessageBody;
    type Note: fmt::Display + fmt::Debug + 'static;
}

/// An immutable message or client-input payload, shown in the trace by its `Display`.
pub trait MessageBody: fmt::Display + fmt::Debug + 'static {
    /// The records the message carries across a link (ADR-0034); 0 for a message that carries none.
    fn payload(&self) -> i64 {
        0
    }
}

/// A one-way link with a latency of at least one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    from: NodeId,
    to: NodeId,
    latency_ticks: i64,
}

impl Link {
    pub fn new(from: NodeId, to: NodeId, latency_ticks: i64) -> Result<Link> {
        if from == to {
            return argument("A link must join two different nodes");
        }
        if latency_ticks < 1 {
            return argument("Link latency must be at least one tick");
        }
        Ok(Link {
            from,
            to,
            latency_ticks,
        })
    }

    /// Both directions of a link, with one latency.
    pub fn bidirectional(first: NodeId, second: NodeId, latency_ticks: i64) -> Result<[Link; 2]> {
        Ok([
            Link::new(first, second, latency_ticks)?,
            Link::new(second, first, latency_ticks)?,
        ])
    }

    pub fn from(&self) -> NodeId {
        self.from
    }

    pub fn to(&self) -> NodeId {
        self.to
    }

    pub fn latency_ticks(&self) -> i64 {
        self.latency_ticks
    }
}

impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Link[from={}, to={}, latencyTicks={}]",
            self.from, self.to, self.latency_ticks
        )
    }
}

/// One message on the network. Ids start at 1 and follow send order; the body is shared, never copied.
#[derive(Debug)]
pub struct Message<B> {
    id: i64,
    source: NodeId,
    destination: NodeId,
    sent_at: SimTime,
    body: Rc<B>,
}

impl<B> Clone for Message<B> {
    fn clone(&self) -> Self {
        Message {
            id: self.id,
            source: self.source,
            destination: self.destination,
            sent_at: self.sent_at,
            body: Rc::clone(&self.body),
        }
    }
}

impl<B> Message<B> {
    pub fn new(
        id: i64,
        source: NodeId,
        destination: NodeId,
        sent_at: SimTime,
        body: Rc<B>,
    ) -> Result<Self> {
        if id < 1 {
            return argument("Message ids start at 1");
        }
        if source == destination {
            return argument("A node cannot send a message to itself");
        }
        Ok(Message {
            id,
            source,
            destination,
            sent_at,
            body,
        })
    }

    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn source(&self) -> NodeId {
        self.source
    }

    pub fn destination(&self) -> NodeId {
        self.destination
    }

    pub fn sent_at(&self) -> SimTime {
        self.sent_at
    }

    pub fn body(&self) -> &B {
        &self.body
    }
}

/// Seeded link conditions (ADR-0007): jitter and loss drawn per link, clock drift (ADR-0029), and bandwidth in
/// records per tick (ADR-0034, 0 for no limit). The fixed conditions draw nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkConditions {
    seed: i64,
    max_jitter_ticks: i64,
    loss_per_mille: i32,
    max_drift_per_mille: i32,
    bandwidth: i32,
}

impl NetworkConditions {
    pub const FIXED: NetworkConditions = NetworkConditions {
        seed: 0,
        max_jitter_ticks: 0,
        loss_per_mille: 0,
        max_drift_per_mille: 0,
        bandwidth: 0,
    };
    pub const MAX_DRIFT: i32 = 999;

    pub fn new(
        seed: i64,
        max_jitter_ticks: i64,
        loss_per_mille: i32,
        max_drift_per_mille: i32,
        bandwidth: i32,
    ) -> Result<NetworkConditions> {
        if max_jitter_ticks < 0 || max_jitter_ticks == i64::MAX {
            return argument("Jitter must be within 0..Long.MAX_VALUE - 1 ticks");
        }
        if !(0..=1000).contains(&loss_per_mille) {
            return argument("Loss must be within 0..1000 per mille");
        }
        if !(0..=Self::MAX_DRIFT).contains(&max_drift_per_mille) {
            return argument(format!(
                "Clock drift must be within 0..{} per mille, not {max_drift_per_mille}",
                Self::MAX_DRIFT
            ));
        }
        if bandwidth < 0 {
            return argument(format!(
                "Bandwidth is 0 (no limit) or a number of records per tick, not {bandwidth}"
            ));
        }
        Ok(NetworkConditions {
            seed,
            max_jitter_ticks,
            loss_per_mille,
            max_drift_per_mille,
            bandwidth,
        })
    }

    /// Jitter and loss alone, with no drift and no bandwidth limit.
    pub fn seeded(
        seed: i64,
        max_jitter_ticks: i64,
        loss_per_mille: i32,
    ) -> Result<NetworkConditions> {
        Self::new(seed, max_jitter_ticks, loss_per_mille, 0, 0)
    }

    pub fn with_bandwidth(&self, records: i32) -> Result<NetworkConditions> {
        Self::new(
            self.seed,
            self.max_jitter_ticks,
            self.loss_per_mille,
            self.max_drift_per_mille,
            records,
        )
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    pub fn max_jitter_ticks(&self) -> i64 {
        self.max_jitter_ticks
    }

    pub fn loss_per_mille(&self) -> i32 {
        self.loss_per_mille
    }

    pub fn max_drift_per_mille(&self) -> i32 {
        self.max_drift_per_mille
    }

    pub fn bandwidth(&self) -> i32 {
        self.bandwidth
    }

    /// True when links draw nothing: no jitter and no loss.
    pub fn is_fixed(&self) -> bool {
        self.max_jitter_ticks == 0 && self.loss_per_mille == 0
    }

    /// The ticks a payload of `payload` records takes to cross a link at the bandwidth (ADR-0034), rounded down.
    pub fn transmission_ticks(&self, payload: i64) -> Result<i64> {
        if payload < 0 {
            return argument(format!("A payload is a number of records, not {payload}"));
        }
        Ok(if self.bandwidth == 0 {
            0
        } else {
            payload / self.bandwidth as i64
        })
    }
}

/// Why a message was not delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DropReason {
    NoLink,
    Lost,
    NodeDown,
    Partitioned,
}

impl DropReason {
    pub fn label(self) -> &'static str {
        match self {
            DropReason::NoLink => "no-link",
            DropReason::Lost => "lost",
            DropReason::NodeDown => "node-down",
            DropReason::Partitioned => "partitioned",
        }
    }
}

/// One observation in the trace, in recording order.
#[derive(Debug)]
pub enum TraceEvent<P: Protocol> {
    Sent(SimTime, Message<P::Body>),
    Delivered(SimTime, Message<P::Body>),
    Dropped(SimTime, Message<P::Body>, DropReason),
    TimerFired(SimTime, NodeId, String),
    Observed(SimTime, NodeId, P::Note),
    Crashed(SimTime, NodeId),
    Recovered(SimTime, NodeId),
    /// A partition: one side and the rest, each in node order.
    Partitioned(SimTime, Vec<NodeId>, Vec<NodeId>),
    Healed(SimTime),
    /// A node's clock now runs at `rate` per thousand of true time.
    ClockChanged(SimTime, NodeId, u32),
    /// A client input handed to a node; `delivered` is false when the node was down.
    Input(SimTime, NodeId, Rc<P::Body>, bool),
}

impl<P: Protocol> TraceEvent<P> {
    pub fn time(&self) -> SimTime {
        match self {
            TraceEvent::Sent(t, _)
            | TraceEvent::Delivered(t, _)
            | TraceEvent::Dropped(t, _, _)
            | TraceEvent::TimerFired(t, _, _)
            | TraceEvent::Observed(t, _, _)
            | TraceEvent::Crashed(t, _)
            | TraceEvent::Recovered(t, _)
            | TraceEvent::Partitioned(t, _, _)
            | TraceEvent::Healed(t)
            | TraceEvent::ClockChanged(t, _, _)
            | TraceEvent::Input(t, _, _, _) => *t,
        }
    }

    /// True for the fault events: crash, recovery, partition, heal, and clock change.
    pub fn is_fault(&self) -> bool {
        matches!(
            self,
            TraceEvent::Crashed(..)
                | TraceEvent::Recovered(..)
                | TraceEvent::Partitioned(..)
                | TraceEvent::Healed(..)
                | TraceEvent::ClockChanged(..)
        )
    }
}

/// One call a run's driver made on the network after the start, kept as data in the order it was made
/// (ADR-0039). A `Run` ran every event up to a tick; consecutive runs merge. Every other control takes effect at
/// its own tick.
#[derive(Debug)]
pub enum Control<P: Protocol> {
    Run(SimTime),
    Crash(SimTime, NodeId),
    Recover(SimTime, NodeId),
    /// The side sorted and distinct, as the network keeps it.
    Partition(SimTime, Vec<NodeId>),
    Heal(SimTime),
    Clock(SimTime, NodeId, u32),
    Input(SimTime, NodeId, Rc<P::Body>),
}

impl<P: Protocol> Clone for Control<P> {
    /// The same call; an input's body is shared, as Java's records share theirs.
    fn clone(&self) -> Self {
        match self {
            Control::Run(t) => Control::Run(*t),
            Control::Crash(t, node) => Control::Crash(*t, *node),
            Control::Recover(t, node) => Control::Recover(*t, *node),
            Control::Partition(t, side) => Control::Partition(*t, side.clone()),
            Control::Heal(t) => Control::Heal(*t),
            Control::Clock(t, node, rate) => Control::Clock(*t, *node, *rate),
            Control::Input(t, node, body) => Control::Input(*t, *node, Rc::clone(body)),
        }
    }
}

impl<P: Protocol> PartialEq for Control<P>
where
    P::Body: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Control::Run(a), Control::Run(b)) | (Control::Heal(a), Control::Heal(b)) => a == b,
            (Control::Crash(a, x), Control::Crash(b, y))
            | (Control::Recover(a, x), Control::Recover(b, y)) => a == b && x == y,
            (Control::Partition(a, x), Control::Partition(b, y)) => a == b && x == y,
            (Control::Clock(a, x, r), Control::Clock(b, y, s)) => a == b && x == y && r == s,
            (Control::Input(a, x, m), Control::Input(b, y, n)) => a == b && x == y && m == n,
            _ => false,
        }
    }
}

impl<P: Protocol> Control<P> {
    /// The tick the control takes effect, or, for a run, the tick the network ran to.
    pub fn at(&self) -> SimTime {
        match self {
            Control::Run(t)
            | Control::Crash(t, _)
            | Control::Recover(t, _)
            | Control::Partition(t, _)
            | Control::Heal(t)
            | Control::Clock(t, _, _)
            | Control::Input(t, _, _) => *t,
        }
    }
}

/// The generator draws of a run by stream domain (ADR-0039): links (loss, then jitter), nodes (election
/// timeouts), clocks (drift), and disks (torn writes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreamDraws {
    pub link: u64,
    pub node: u64,
    pub clock: u64,
    pub disk: u64,
}

impl StreamDraws {
    /// Every draw, the trace footer's `draws=`.
    pub fn total(&self) -> u64 {
        self.link + self.node + self.clock + self.disk
    }
}
