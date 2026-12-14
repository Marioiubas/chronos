//! The five-node flood (ADR-0006): n1 sends a rumor to its neighbors at tick 0; every node forwards the first
//! copy it receives to every neighbor but the sender and ignores the rest.

use crate::core::NodeId;
use crate::error::{argument, Result};
use crate::network::{
    trace_format, Link, Message, MessageBody, NetworkConditions, NodeBehavior, NodeContext,
    Protocol, SimulatedNetwork, Topology,
};
use std::fmt;

pub const NAME: &str = "flood-once";
const ORIGIN: NodeId = NodeId::of(1);
const EVENT_BUDGET: i64 = 100;

/// The flood's one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rumor {
    pub text: String,
    pub hops: i32,
}

impl fmt::Display for Rumor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Rumor[text={}, hops={}]", self.text, self.hops)
    }
}

impl MessageBody for Rumor {}

/// The flood notes nothing.
#[derive(Debug)]
pub enum NoNote {}

impl fmt::Display for NoNote {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {}
    }
}

#[derive(Debug)]
pub struct Flood;

impl Protocol for Flood {
    type Body = Rumor;
    type Note = NoNote;
}

struct FloodOnce {
    origin: bool,
    seen: bool,
}

impl NodeBehavior<Flood> for FloodOnce {
    fn on_start(&mut self, context: &mut NodeContext<'_, Flood>) -> Result<()> {
        if self.origin {
            self.seen = true;
            for neighbor in context.neighbors() {
                context.send(
                    neighbor,
                    Rumor {
                        text: "hello".into(),
                        hops: 1,
                    },
                )?;
            }
        }
        Ok(())
    }

    fn on_message(
        &mut self,
        context: &mut NodeContext<'_, Flood>,
        message: &Message<Rumor>,
    ) -> Result<()> {
        if self.seen {
            return Ok(());
        }
        self.seen = true;
        let rumor = message.body();
        for neighbor in context.neighbors() {
            if neighbor != message.source() {
                context.send(
                    neighbor,
                    Rumor {
                        text: rumor.text.clone(),
                        hops: rumor.hops + 1,
                    },
                )?;
            }
        }
        Ok(())
    }
}

/// Five nodes and six bidirectional links of latencies 1 to 4.
pub fn topology() -> Result<Topology> {
    let n: Vec<NodeId> = (1..=5).map(NodeId::of).collect();
    let mut links = Vec::new();
    for (a, b, latency) in [
        (0, 1, 1),
        (0, 2, 4),
        (1, 2, 2),
        (1, 3, 3),
        (2, 4, 1),
        (3, 4, 2),
    ] {
        links.extend(Link::bidirectional(n[a], n[b], latency)?);
    }
    Topology::of(&n, &links)
}

/// Runs the flood to idle under the conditions.
pub fn run(conditions: NetworkConditions) -> Result<(SimulatedNetwork<Flood>, u64)> {
    let mut network = SimulatedNetwork::new(
        topology()?,
        |id| {
            Box::new(FloodOnce {
                origin: id == ORIGIN,
                seen: false,
            })
        },
        conditions,
    );
    network.start()?;
    let events = network.run_until_idle(EVENT_BUDGET)?;
    Ok((network, events))
}

/// The flood's trace: header, one line per event, and footer.
pub fn render(conditions: NetworkConditions) -> Result<Vec<String>> {
    let (network, events) = run(conditions)?;
    let mut lines = vec![trace_format::header(
        NAME,
        network.topology(),
        network.conditions(),
    )];
    lines.extend(network.trace().iter().map(trace_format::line));
    lines.push(trace_format::footer(&network, "idle", events));
    Ok(lines)
}

/// The flood demo's options: the conditions, without drift or bandwidth.
pub fn conditions(options: &[String]) -> Result<NetworkConditions> {
    let conditions = super::options::conditions(options)?;
    if conditions.max_drift_per_mille() > 0 {
        return argument(
            "The flood demo has no clocks to drift; drift=PER_MILLE is for the Raft demos and lab",
        );
    }
    if conditions.bandwidth() > 0 {
        return argument("The flood demo's notes carry no records; bandwidth=RECORDS is for the Raft demos and lab");
    }
    Ok(conditions)
}
