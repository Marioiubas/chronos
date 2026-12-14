//! The simulated network (ADR-0006, ADR-0007): one scheduler drives every node's callbacks, deliveries, timers,
//! faults, and inputs, and records each in the trace.
//!
//! Ownership replaces two of the Java runtime checks. A [`NodeContext`] exists only during its own node's
//! callback, so a node cannot act for another node or outside its callback; and the scenario controls are
//! methods of [`SimulatedNetwork`], which a callback cannot reach. During a callback the node's behavior is taken
//! out of the network and put back afterwards, so the callback can borrow the rest of the network mutably.

use super::clock::{self, NodeClock};
use super::values::{
    Control, DropReason, Message, MessageBody, NetworkConditions, Protocol, StreamDraws, TraceEvent,
};
use super::{Topology, CLOCK_DOMAIN, DISK_DOMAIN, LINK_DOMAIN, NODE_DOMAIN};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, exact, state, Error, Result};
use crate::simulation::{DeterministicScheduler, SplitMix64};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// What one node does when it starts, receives a message, sees a timer fire, recovers, or is handed a client
/// input. An error fails the run and freezes the network.
pub trait NodeBehavior<P: Protocol> {
    fn on_start(&mut self, _context: &mut NodeContext<'_, P>) -> Result<()> {
        Ok(())
    }

    fn on_message(
        &mut self,
        context: &mut NodeContext<'_, P>,
        message: &Message<P::Body>,
    ) -> Result<()>;

    fn on_timer(&mut self, _context: &mut NodeContext<'_, P>, _timer: &str) -> Result<()> {
        Ok(())
    }

    /// After a crash the node starts again; its own state is whatever it chose to keep.
    fn on_recover(&mut self, context: &mut NodeContext<'_, P>) -> Result<()> {
        self.on_start(context)
    }

    fn on_input(&mut self, context: &mut NodeContext<'_, P>, input: &P::Body) -> Result<()> {
        state(format!(
            "{} accepts no client input: {input}",
            context.self_id()
        ))
    }
}

type Scheduler<P> = DeterministicScheduler<Net<P>>;

#[derive(Debug, Clone, Copy)]
struct PendingTimer {
    generation: i64,
    due: i64,
}

/// The network's state apart from its scheduler: the scheduler's actions receive both.
pub struct Net<P: Protocol> {
    topology: Topology,
    conditions: NetworkConditions,
    behaviors: BTreeMap<NodeId, Option<Box<dyn NodeBehavior<P>>>>,
    link_streams: BTreeMap<(NodeId, NodeId), SplitMix64>,
    node_streams: BTreeMap<NodeId, SplitMix64>,
    clock_streams: BTreeMap<NodeId, SplitMix64>,
    disk_streams: BTreeMap<NodeId, SplitMix64>,
    timers: BTreeMap<NodeId, BTreeMap<String, PendingTimer>>,
    clocks: BTreeMap<NodeId, NodeClock>,
    crashed: BTreeSet<NodeId>,
    partition_side: BTreeSet<NodeId>,
    trace: Vec<TraceEvent<P>>,
    next_message_id: i64,
    next_timer_generation: i64,
}

/// A network of nodes on a topology, under seeded conditions, run by one deterministic scheduler.
pub struct SimulatedNetwork<P: Protocol> {
    scheduler: Scheduler<P>,
    net: Net<P>,
    controls: Vec<Control<P>>,
    events: u64,
    unreplayable: Option<String>,
    started: bool,
    drifted: bool,
}

impl<P: Protocol> SimulatedNetwork<P> {
    /// A network with one behavior per node, built in node order.
    pub fn new(
        topology: Topology,
        mut behaviors: impl FnMut(NodeId) -> Box<dyn NodeBehavior<P>>,
        conditions: NetworkConditions,
    ) -> SimulatedNetwork<P> {
        let mut net = Net {
            topology,
            conditions,
            behaviors: BTreeMap::new(),
            link_streams: BTreeMap::new(),
            node_streams: BTreeMap::new(),
            clock_streams: BTreeMap::new(),
            disk_streams: BTreeMap::new(),
            timers: BTreeMap::new(),
            clocks: BTreeMap::new(),
            crashed: BTreeSet::new(),
            partition_side: BTreeSet::new(),
            trace: Vec::new(),
            next_message_id: 1,
            next_timer_generation: 1,
        };
        for id in net.topology.nodes().to_vec() {
            net.behaviors.insert(id, Some(behaviors(id)));
            net.clocks.insert(id, NodeClock::default());
        }
        SimulatedNetwork {
            scheduler: DeterministicScheduler::new(),
            net,
            controls: Vec::new(),
            events: 0,
            unreplayable: None,
            started: false,
            drifted: false,
        }
    }

    /// Draws the clock rate of each given node from 1000 ± the conditions' drift (ADR-0029), once, before the
    /// start, in node order, each from its own clock stream. A rate other than 1000 leads the trace.
    pub fn drift_clocks(&mut self, nodes: &[NodeId]) -> Result<()> {
        if self.started || self.drifted {
            return state("Clocks drift from the start: draw their rates once, before the start");
        }
        let ordered: BTreeSet<NodeId> = nodes.iter().copied().collect();
        for &node in &ordered {
            self.net.require_known(node)?;
        }
        self.drifted = true;
        let drift = self.net.conditions.max_drift_per_mille() as i64;
        if drift == 0 {
            return Ok(());
        }
        for node in ordered {
            let mut stream = SplitMix64::stream(
                self.net.conditions.seed(),
                &[CLOCK_DOMAIN, node.number() as i64],
            );
            let rate = clock::EXACT as i64 - drift + stream.next_bounded(2 * drift + 1)?;
            self.net.clock_streams.insert(node, stream);
            if rate != clock::EXACT as i64 {
                let rate = rate as u32;
                self.net.clock_mut(node)?.set_rate(0, rate)?;
                self.net
                    .trace
                    .push(TraceEvent::ClockChanged(SimTime::ZERO, node, rate));
            }
        }
        Ok(())
    }

    /// Schedules every node's start at tick 0, in ascending node order.
    pub fn start(&mut self) -> Result<()> {
        if self.started {
            return state("Network already started");
        }
        self.started = true;
        for id in self.net.topology.nodes().to_vec() {
            self.scheduler
                .schedule(SimTime::ZERO, move |scheduler, net| {
                    if net.crashed.contains(&id) {
                        return Ok(());
                    }
                    net.run_as(scheduler, id, |behavior, context| {
                        behavior.on_start(context)
                    })
                })?;
        }
        Ok(())
    }

    /// Runs until no event remains, under a budget; returns the events processed.
    pub fn run_until_idle(&mut self, max_events: i64) -> Result<u64> {
        self.require_started()?;
        require_budget(max_events)?;
        let result = self.scheduler.run_until_idle(max_events, &mut self.net);
        self.ran(result)
    }

    /// Runs every event at or before `horizon`, under a budget, then sets the time to the horizon.
    pub fn run_until(&mut self, horizon: SimTime, max_events: i64) -> Result<u64> {
        self.require_started()?;
        if horizon < self.now() {
            return argument("Horizon is in the past");
        }
        require_budget(max_events)?;
        let result = self.scheduler.run_until(horizon, max_events, &mut self.net);
        self.ran(result)
    }

    fn ran(&mut self, result: Result<u64>) -> Result<u64> {
        match result {
            Ok(processed) => {
                self.events = self
                    .events
                    .checked_add(processed)
                    .ok_or_else(|| Error::Argument("long overflow".into()))?;
                if matches!(self.controls.last(), Some(Control::Run(_))) {
                    self.controls.pop();
                }
                self.controls.push(Control::Run(self.scheduler.now()));
                Ok(processed)
            }
            Err(error) => {
                if self.unreplayable.is_none() {
                    self.unreplayable = Some(format!(
                        "A run stopped early at t={} (a callback failed or the event budget ran out); its calls do not reproduce it",
                        self.now().ticks()
                    ));
                }
                Err(error)
            }
        }
    }

    /// The node crashes at `at`: it loses its timers and receives nothing until it recovers.
    pub fn schedule_crash(&mut self, at: SimTime, node: NodeId) -> Result<()> {
        self.net.require_known(node)?;
        self.scheduler.schedule(at, move |scheduler, net| {
            if net.crashed.insert(node) {
                net.timers.remove(&node);
                net.trace.push(TraceEvent::Crashed(scheduler.now(), node));
            }
            Ok(())
        })?;
        self.given(Control::Crash(at, node));
        Ok(())
    }

    /// The node recovers at `at` and starts again through `on_recover`.
    pub fn schedule_recover(&mut self, at: SimTime, node: NodeId) -> Result<()> {
        self.net.require_known(node)?;
        self.scheduler.schedule(at, move |scheduler, net| {
            if net.crashed.remove(&node) {
                net.trace.push(TraceEvent::Recovered(scheduler.now(), node));
                net.run_as(scheduler, node, |behavior, context| {
                    behavior.on_recover(context)
                })?;
            }
            Ok(())
        })?;
        self.given(Control::Recover(at, node));
        Ok(())
    }

    /// From `at`, messages between `side` and the rest are dropped on delivery until a heal.
    pub fn schedule_partition(&mut self, at: SimTime, side: &[NodeId]) -> Result<()> {
        let copy: BTreeSet<NodeId> = side.iter().copied().collect();
        for &node in &copy {
            self.net.require_known(node)?;
        }
        if copy.is_empty() || copy.len() == self.net.topology.nodes().len() {
            return argument("A partition side must be a non-empty proper subset of the nodes");
        }
        let listed: Vec<NodeId> = copy.iter().copied().collect();
        self.scheduler.schedule(at, move |scheduler, net| {
            let rest = net
                .topology
                .nodes()
                .iter()
                .copied()
                .filter(|node| !copy.contains(node))
                .collect();
            let side = copy.iter().copied().collect();
            net.partition_side = copy;
            net.trace
                .push(TraceEvent::Partitioned(scheduler.now(), side, rest));
            Ok(())
        })?;
        self.given(Control::Partition(at, listed));
        Ok(())
    }

    /// Ends the partition at `at`, if there is one.
    pub fn schedule_heal(&mut self, at: SimTime) -> Result<()> {
        self.scheduler.schedule(at, |scheduler, net| {
            if !net.partition_side.is_empty() {
                net.partition_side.clear();
                net.trace.push(TraceEvent::Healed(scheduler.now()));
            }
            Ok(())
        })?;
        self.given(Control::Heal(at));
        Ok(())
    }

    /// At `at` the node's clock runs at `rate` per thousand (ADR-0024); its pending timers are timed again, in
    /// name order, for the new rate.
    pub fn schedule_clock_rate(&mut self, at: SimTime, node: NodeId, rate: u32) -> Result<()> {
        self.net.require_known(node)?;
        clock::require_rate(rate as i64)?;
        self.scheduler.schedule(at, move |scheduler, net| {
            net.change_clock(scheduler, node, rate)
        })?;
        self.given(Control::Clock(at, node, rate));
        Ok(())
    }

    /// At `at` a client hands the node `input`; a node that is down never sees it.
    pub fn schedule_input(&mut self, at: SimTime, node: NodeId, input: P::Body) -> Result<()> {
        self.net.require_known(node)?;
        let input = Rc::new(input);
        let shared = Rc::clone(&input);
        self.scheduler.schedule(at, move |scheduler, net| {
            let up = !net.crashed.contains(&node);
            net.trace.push(TraceEvent::Input(
                scheduler.now(),
                node,
                Rc::clone(&shared),
                up,
            ));
            if up {
                net.run_as(scheduler, node, |behavior, context| {
                    behavior.on_input(context, &shared)
                })?;
            }
            Ok(())
        })?;
        self.given(Control::Input(at, node, input));
        Ok(())
    }

    /// Every control given after the start, in order (ADR-0039); refused when the calls cannot reproduce the run.
    pub fn controls(&self) -> Result<&[Control<P>]> {
        match &self.unreplayable {
            Some(reason) => state(reason.clone()),
            None => Ok(&self.controls),
        }
    }

    /// Events processed by every run so far.
    pub fn events(&self) -> u64 {
        self.events
    }

    pub fn stream_draws(&self) -> StreamDraws {
        let sum =
            |streams: &BTreeMap<NodeId, SplitMix64>| streams.values().map(SplitMix64::draws).sum();
        StreamDraws {
            link: self.net.link_streams.values().map(SplitMix64::draws).sum(),
            node: sum(&self.net.node_streams),
            clock: sum(&self.net.clock_streams),
            disk: sum(&self.net.disk_streams),
        }
    }

    /// Total generator draws so far across every stream; recorded in trace footers.
    pub fn draws(&self) -> u64 {
        self.stream_draws().total()
    }

    pub fn now(&self) -> SimTime {
        self.scheduler.now()
    }

    pub fn failed(&self) -> bool {
        self.scheduler.failed()
    }

    /// The node's clock reading now.
    pub fn clock_reading(&self, node: NodeId) -> Result<SimTime> {
        self.net.require_known(node)?;
        self.net.reading(node, self.scheduler.now())
    }

    /// The node's clock rate in parts per thousand of true time; 1000 unless a clock fault changed it.
    pub fn clock_rate(&self, node: NodeId) -> Result<u32> {
        self.net.require_known(node)?;
        Ok(self.net.clocks[&node].rate())
    }

    pub fn is_crashed(&self, node: NodeId) -> bool {
        self.net.crashed.contains(&node)
    }

    pub fn topology(&self) -> &Topology {
        &self.net.topology
    }

    pub fn conditions(&self) -> &NetworkConditions {
        &self.net.conditions
    }

    /// Every observation so far, in recording order.
    pub fn trace(&self) -> &[TraceEvent<P>] {
        &self.net.trace
    }

    fn require_started(&self) -> Result<()> {
        if !self.started {
            return state("Start the network before running it");
        }
        Ok(())
    }

    fn given(&mut self, control: Control<P>) {
        if !self.started && self.unreplayable.is_none() {
            self.unreplayable = Some(
                "A control was given before the start; a network built again starts first".into(),
            );
        }
        self.controls.push(control);
    }
}

fn require_budget(max_events: i64) -> Result<()> {
    if max_events <= 0 {
        return argument("Event budget must be positive");
    }
    Ok(())
}

impl<P: Protocol> Net<P> {
    fn require_known(&self, node: NodeId) -> Result<()> {
        if !self.topology.contains(node) {
            return argument(format!("Unknown node {node}"));
        }
        Ok(())
    }

    fn clock_mut(&mut self, node: NodeId) -> Result<&mut NodeClock> {
        match self.clocks.get_mut(&node) {
            Some(clock) => Ok(clock),
            None => argument(format!("Unknown node {node}")),
        }
    }

    fn reading(&self, node: NodeId, now: SimTime) -> Result<SimTime> {
        SimTime::new(self.clocks[&node].reading(now.ticks() as i64)?)
    }

    fn separated(&self, first: NodeId, second: NodeId) -> bool {
        !self.partition_side.is_empty()
            && self.partition_side.contains(&first) != self.partition_side.contains(&second)
    }

    /// Runs one callback of `node`'s behavior with a context for that node.
    fn run_as(
        &mut self,
        scheduler: &mut Scheduler<P>,
        node: NodeId,
        callback: impl FnOnce(&mut dyn NodeBehavior<P>, &mut NodeContext<'_, P>) -> Result<()>,
    ) -> Result<()> {
        let mut behavior = match self.behaviors.get_mut(&node).and_then(Option::take) {
            Some(behavior) => behavior,
            None => return state(format!("{node} is already in a callback")),
        };
        let result = {
            let mut context = NodeContext {
                net: self,
                scheduler,
                node,
            };
            callback(behavior.as_mut(), &mut context)
        };
        self.behaviors.insert(node, Some(behavior));
        result
    }

    fn send(
        &mut self,
        scheduler: &mut Scheduler<P>,
        source: NodeId,
        destination: NodeId,
        body: P::Body,
    ) -> Result<()> {
        if !self.topology.contains(destination) {
            return argument(format!("Unknown destination {destination}"));
        }
        let now = scheduler.now();
        let message = Message::new(
            self.next_message_id,
            source,
            destination,
            now,
            Rc::new(body),
        )?;
        self.next_message_id = exact(self.next_message_id.checked_add(1))?;
        self.trace.push(TraceEvent::Sent(now, message.clone()));
        let Some(latency) = self.topology.latency(source, destination)? else {
            self.trace
                .push(TraceEvent::Dropped(now, message, DropReason::NoLink));
            return Ok(());
        };
        let Some(delay) = self.seeded_delay(source, destination, latency)? else {
            self.trace
                .push(TraceEvent::Dropped(now, message, DropReason::Lost));
            return Ok(());
        };
        // ADR-0034: the records a message carries cross the link at the bandwidth's pace; no draws, no queue.
        let transmission = self
            .conditions
            .transmission_ticks(message.body().payload())?;
        let arrival = now.plus(exact(delay.checked_add(transmission))?)?;
        scheduler.schedule(arrival, move |scheduler, net| {
            net.deliver(scheduler, message)
        })
    }

    /// Link latency plus seeded jitter, or `None` when the seeded loss draw drops the message. Draw order on the
    /// link's own stream (ADR-0007): loss first (if any), then jitter.
    fn seeded_delay(
        &mut self,
        source: NodeId,
        destination: NodeId,
        latency: i64,
    ) -> Result<Option<i64>> {
        if self.conditions.is_fixed() {
            return Ok(Some(latency));
        }
        let seed = self.conditions.seed();
        let stream = self
            .link_streams
            .entry((source, destination))
            .or_insert_with(|| {
                SplitMix64::stream(
                    seed,
                    &[
                        LINK_DOMAIN,
                        source.number() as i64,
                        destination.number() as i64,
                    ],
                )
            });
        let loss = self.conditions.loss_per_mille() as i64;
        if loss > 0 && stream.next_bounded(1000)? < loss {
            return Ok(None);
        }
        let jitter_bound = self.conditions.max_jitter_ticks();
        let jitter = if jitter_bound == 0 {
            0
        } else {
            stream.next_bounded(jitter_bound + 1)?
        };
        Ok(Some(exact(latency.checked_add(jitter))?))
    }

    fn deliver(&mut self, scheduler: &mut Scheduler<P>, message: Message<P::Body>) -> Result<()> {
        let now = scheduler.now();
        let destination = message.destination();
        if self.crashed.contains(&destination) {
            self.trace
                .push(TraceEvent::Dropped(now, message, DropReason::NodeDown));
            return Ok(());
        }
        if self.separated(message.source(), destination) {
            self.trace
                .push(TraceEvent::Dropped(now, message, DropReason::Partitioned));
            return Ok(());
        }
        self.trace.push(TraceEvent::Delivered(now, message.clone()));
        self.run_as(scheduler, destination, |behavior, context| {
            behavior.on_message(context, &message)
        })
    }

    fn start_timer(
        &mut self,
        scheduler: &mut Scheduler<P>,
        node: NodeId,
        name: &str,
        delay_ticks: i64,
    ) -> Result<()> {
        require_timer_name(name)?;
        if delay_ticks < 1 {
            return argument("Timer delay must be at least one tick");
        }
        let reading = self.clocks[&node].reading(scheduler.now().ticks() as i64)?;
        let due = exact(reading.checked_add(delay_ticks))?;
        self.schedule_timer(scheduler, node, name.to_string(), due)
    }

    /// A new generation of the named timer, firing when the node's clock reaches `due`.
    fn schedule_timer(
        &mut self,
        scheduler: &mut Scheduler<P>,
        node: NodeId,
        name: String,
        due: i64,
    ) -> Result<()> {
        let generation = self.next_timer_generation;
        self.next_timer_generation = exact(generation.checked_add(1))?;
        self.timers
            .entry(node)
            .or_default()
            .insert(name.clone(), PendingTimer { generation, due });
        let tick = self.clocks[&node].tick_at(due, scheduler.now().ticks() as i64)?;
        scheduler.schedule(SimTime::new(tick)?, move |scheduler, net| {
            net.fire_timer(scheduler, node, name, generation)
        })
    }

    fn cancel_timer(&mut self, node: NodeId, name: &str) -> Result<()> {
        require_timer_name(name)?;
        if let Some(pending) = self.timers.get_mut(&node) {
            pending.remove(name);
        }
        Ok(())
    }

    /// Ignores stale firings (superseded, cancelled, or after a crash); otherwise calls the node.
    fn fire_timer(
        &mut self,
        scheduler: &mut Scheduler<P>,
        node: NodeId,
        name: String,
        generation: i64,
    ) -> Result<()> {
        let Some(pending) = self.timers.get_mut(&node) else {
            return Ok(());
        };
        match pending.get(&name) {
            Some(current) if current.generation == generation => {}
            _ => return Ok(()),
        }
        pending.remove(&name);
        self.trace
            .push(TraceEvent::TimerFired(scheduler.now(), node, name.clone()));
        self.run_as(scheduler, node, |behavior, context| {
            behavior.on_timer(context, &name)
        })
    }

    fn draw(&mut self, node: NodeId, bound: i64) -> Result<i64> {
        let seed = self.conditions.seed();
        self.node_streams
            .entry(node)
            .or_insert_with(|| SplitMix64::stream(seed, &[NODE_DOMAIN, node.number() as i64]))
            .next_bounded(bound)
    }

    fn draw_disk(&mut self, node: NodeId, bound: i64) -> Result<i64> {
        let seed = self.conditions.seed();
        self.disk_streams
            .entry(node)
            .or_insert_with(|| SplitMix64::stream(seed, &[DISK_DOMAIN, node.number() as i64]))
            .next_bounded(bound)
    }

    /// Re-times the node's pending timers, in name order, for the new rate.
    fn change_clock(
        &mut self,
        scheduler: &mut Scheduler<P>,
        node: NodeId,
        rate: u32,
    ) -> Result<()> {
        if self.clocks[&node].rate() == rate {
            return Ok(());
        }
        let now = scheduler.now();
        self.clock_mut(node)?.set_rate(now.ticks() as i64, rate)?;
        self.trace.push(TraceEvent::ClockChanged(now, node, rate));
        let pending: Vec<(String, i64)> = match self.timers.get(&node) {
            Some(timers) => timers
                .iter()
                .map(|(name, timer)| (name.clone(), timer.due))
                .collect(),
            None => Vec::new(),
        };
        for (name, due) in pending {
            self.schedule_timer(scheduler, node, name, due)?;
        }
        Ok(())
    }
}

fn require_timer_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return argument("Timer name must not be blank");
    }
    Ok(())
}

/// What a node may do during one of its callbacks: send, set and cancel timers, draw from its streams, and note
/// observations. It exists only for the callback's duration.
pub struct NodeContext<'a, P: Protocol> {
    net: &'a mut Net<P>,
    scheduler: &'a mut Scheduler<P>,
    node: NodeId,
}

impl<P: Protocol> NodeContext<'_, P> {
    pub fn self_id(&self) -> NodeId {
        self.node
    }

    /// The node's own clock reading, which equals true time unless its clock drifts or was changed.
    pub fn now(&self) -> Result<SimTime> {
        self.net.reading(self.node, self.scheduler.now())
    }

    /// The nodes this node has a link to, in ascending order.
    pub fn neighbors(&self) -> Vec<NodeId> {
        self.net
            .topology
            .neighbors(self.node)
            .expect("a node in a callback is in the topology")
    }

    /// Sends `body` to `destination`; it is recorded as sent at once and delivered, dropped, or lost later.
    pub fn send(&mut self, destination: NodeId, body: P::Body) -> Result<()> {
        self.net.send(self.scheduler, self.node, destination, body)
    }

    /// Starts (or restarts) the named timer to fire after `delay_ticks` ticks of the node's own clock.
    pub fn start_timer(&mut self, name: &str, delay_ticks: i64) -> Result<()> {
        self.net
            .start_timer(self.scheduler, self.node, name, delay_ticks)
    }

    pub fn cancel_timer(&mut self, name: &str) -> Result<()> {
        self.net.cancel_timer(self.node, name)
    }

    /// A seeded draw in `[0, bound)` from the node's own stream (ADR-0008).
    pub fn draw(&mut self, bound: i64) -> Result<i64> {
        self.net.draw(self.node, bound)
    }

    /// A seeded draw in `[0, bound)` from the node's disk stream (ADR-0038).
    pub fn draw_disk(&mut self, bound: i64) -> Result<i64> {
        self.net.draw_disk(self.node, bound)
    }

    /// Records an observation in the trace.
    pub fn observe(&mut self, note: P::Note) {
        self.net
            .trace
            .push(TraceEvent::Observed(self.scheduler.now(), self.node, note));
    }
}
