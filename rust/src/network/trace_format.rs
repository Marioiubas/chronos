//! The `chronos-trace/4` text format: one line per trace event, a header naming the scenario and conditions, and
//! a footer with the counts. Golden fixtures pin it byte for byte.

use super::{NetworkConditions, Protocol, SimulatedNetwork, Topology, TraceEvent};
use crate::core::{NodeId, SimTime};
use crate::simulation::SplitMix64;
use std::fmt::Display;

pub const SCHEMA: &str = "chronos-trace/4";

/// One event as one line.
pub fn line<P: Protocol>(event: &TraceEvent<P>) -> String {
    match event {
        TraceEvent::Sent(time, message) => message_line(*time, "SENT", message),
        TraceEvent::Delivered(time, message) => message_line(*time, "DELIVERED", message),
        TraceEvent::Dropped(time, message, reason) => {
            format!(
                "{} {}",
                message_line(*time, "DROPPED", message),
                reason.label()
            )
        }
        TraceEvent::TimerFired(time, node, timer) => {
            format!("t={} TIMER {node} {timer}", time.ticks())
        }
        TraceEvent::Observed(time, node, note) => format!("t={} NOTE {node} {note}", time.ticks()),
        TraceEvent::Crashed(time, node) => format!("t={} CRASH {node}", time.ticks()),
        TraceEvent::Recovered(time, node) => format!("t={} RECOVER {node}", time.ticks()),
        TraceEvent::Partitioned(time, side, rest) => {
            format!(
                "t={} PARTITION {} | {}",
                time.ticks(),
                names(side),
                names(rest)
            )
        }
        TraceEvent::Healed(time) => format!("t={} HEAL", time.ticks()),
        TraceEvent::ClockChanged(time, node, rate) => {
            format!("t={} CLOCK {node} rate={rate}", time.ticks())
        }
        TraceEvent::Input(time, node, input, delivered) => format!(
            "t={} INPUT {node} {input}{}",
            time.ticks(),
            if *delivered { "" } else { " node-down" }
        ),
    }
}

fn names(nodes: &[NodeId]) -> String {
    nodes
        .iter()
        .map(NodeId::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn message_line<B: Display>(time: SimTime, kind: &str, message: &super::Message<B>) -> String {
    format!(
        "t={} {kind} #{} {}->{} {}",
        time.ticks(),
        message.id(),
        message.source(),
        message.destination(),
        message.body()
    )
}

/// The first line: schema, scenario, topology size, generator, and conditions; drift and bandwidth only when set.
pub fn header(scenario: &str, topology: &Topology, conditions: &NetworkConditions) -> String {
    let mut header = format!(
        "# {SCHEMA} scenario={scenario} nodes={} links={} rng={} seed={} jitter={} loss={}",
        topology.nodes().len(),
        topology.links().len(),
        SplitMix64::IDENTITY,
        conditions.seed(),
        conditions.max_jitter_ticks(),
        conditions.loss_per_mille()
    );
    if conditions.max_drift_per_mille() > 0 {
        header.push_str(&format!(" drift={}", conditions.max_drift_per_mille()));
    }
    if conditions.bandwidth() > 0 {
        header.push_str(&format!(" bandwidth={}", conditions.bandwidth()));
    }
    header
}

/// The last line: why the run stopped, the time, the events processed, and the trace's counts by kind.
pub fn footer<P: Protocol>(network: &SimulatedNetwork<P>, stop: &str, events: u64) -> String {
    let (mut sent, mut delivered, mut dropped, mut timers, mut notes, mut inputs, mut faults) =
        (0, 0, 0, 0, 0, 0, 0);
    for event in network.trace() {
        match event {
            TraceEvent::Sent(..) => sent += 1,
            TraceEvent::Delivered(..) => delivered += 1,
            TraceEvent::Dropped(..) => dropped += 1,
            TraceEvent::TimerFired(..) => timers += 1,
            TraceEvent::Observed(..) => notes += 1,
            TraceEvent::Input(..) => inputs += 1,
            _ => faults += 1,
        }
    }
    format!(
        "# {stop} t={} events={events} sent={sent} delivered={delivered} dropped={dropped} timers={timers} notes={notes} inputs={inputs} faults={faults} draws={}",
        network.now().ticks(),
        network.draws()
    )
}
