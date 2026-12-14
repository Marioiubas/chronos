//! Ports of the Java network tests (`src/test/java/chronos/network`), with their expected values. Checks the Java
//! tests make at run time that the port makes impossible by ownership (a node acting through another node's
//! context, a callback calling a scenario control, two nodes sharing a behavior) have no port.

use super::clock::NodeClock;
use super::*;
use crate::core::{NodeId, SimTime};
use crate::error::{Error, Result};
use crate::simulation::SplitMix64;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

const N1: NodeId = NodeId::of(1);
const N2: NodeId = NodeId::of(2);
const N3: NodeId = NodeId::of(3);
const N4: NodeId = NodeId::of(4);
const N5: NodeId = NodeId::of(5);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Body {
    Note(String),
    Load(String, i64),
}

fn note(text: &str) -> Body {
    Body::Note(text.to_string())
}

impl fmt::Display for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Body::Note(text) => write!(f, "Note[text={text}]"),
            Body::Load(name, records) => write!(f, "Load[name={name}, records={records}]"),
        }
    }
}

impl MessageBody for Body {
    fn payload(&self) -> i64 {
        match self {
            Body::Note(_) => 0,
            Body::Load(_, records) => *records,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Mood(String);

impl fmt::Display for Mood {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Mood[mood={}]", self.0)
    }
}

#[derive(Debug)]
struct T;

impl Protocol for T {
    type Body = Body;
    type Note = Mood;
}

type Ctx<'a> = NodeContext<'a, T>;
type Log = Rc<RefCell<Vec<String>>>;
type OnStart = Box<dyn FnMut(&mut Ctx<'_>) -> Result<()>>;
type OnMessage = Box<dyn FnMut(&mut Ctx<'_>, &Message<Body>) -> Result<()>>;
type OnTimer = Box<dyn FnMut(&mut Ctx<'_>, &str) -> Result<()>>;

/// A test behavior: an optional start action, reaction, and timer action, and a log of what it saw: messages as
/// `t=T #id src->self body`, timers as `name@reading`, recoveries as `recover@reading`, inputs as
/// `input@reading body`.
struct Probe {
    start: OnStart,
    react: OnMessage,
    timer: OnTimer,
    custom_recover: bool,
    log: Log,
}

impl Probe {
    fn new(log: &Log) -> Probe {
        Probe {
            start: Box::new(|_| Ok(())),
            react: Box::new(|_, _| Ok(())),
            timer: Box::new(|_, _| Ok(())),
            custom_recover: false,
            log: Rc::clone(log),
        }
    }

    fn passive() -> Box<dyn NodeBehavior<T>> {
        Box::new(Probe::new(&Log::default()))
    }

    fn starting(log: &Log, start: impl FnMut(&mut Ctx<'_>) -> Result<()> + 'static) -> Probe {
        Probe {
            start: Box::new(start),
            ..Probe::new(log)
        }
    }

    fn reacting(
        log: &Log,
        react: impl FnMut(&mut Ctx<'_>, &Message<Body>) -> Result<()> + 'static,
    ) -> Probe {
        Probe {
            react: Box::new(react),
            ..Probe::new(log)
        }
    }

    fn boxed(self) -> Box<dyn NodeBehavior<T>> {
        Box::new(self)
    }
}

impl NodeBehavior<T> for Probe {
    fn on_start(&mut self, context: &mut Ctx<'_>) -> Result<()> {
        (self.start)(context)
    }

    fn on_message(&mut self, context: &mut Ctx<'_>, message: &Message<Body>) -> Result<()> {
        self.log.borrow_mut().push(format!(
            "t={} #{} {}->{} {}",
            context.now()?.ticks(),
            message.id(),
            message.source(),
            context.self_id(),
            message.body()
        ));
        (self.react)(context, message)
    }

    fn on_timer(&mut self, context: &mut Ctx<'_>, timer: &str) -> Result<()> {
        self.log
            .borrow_mut()
            .push(format!("{timer}@{}", context.now()?.ticks()));
        (self.timer)(context, timer)
    }

    fn on_recover(&mut self, context: &mut Ctx<'_>) -> Result<()> {
        if self.custom_recover {
            self.log
                .borrow_mut()
                .push(format!("recover@{}", context.now()?.ticks()));
            Ok(())
        } else {
            self.on_start(context)
        }
    }

    fn on_input(&mut self, context: &mut Ctx<'_>, input: &Body) -> Result<()> {
        self.log
            .borrow_mut()
            .push(format!("input@{} {input}", context.now()?.ticks()));
        Ok(())
    }
}

/// One behavior per node from `probes`, a passive probe for the rest.
fn network(topology: Topology, probes: Vec<(NodeId, Probe)>) -> SimulatedNetwork<T> {
    network_with(topology, probes, NetworkConditions::FIXED)
}

fn network_with(
    topology: Topology,
    probes: Vec<(NodeId, Probe)>,
    conditions: NetworkConditions,
) -> SimulatedNetwork<T> {
    let mut probes: BTreeMap<NodeId, Probe> = probes.into_iter().collect();
    SimulatedNetwork::new(
        topology,
        move |id| match probes.remove(&id) {
            Some(probe) => probe.boxed(),
            None => Probe::passive(),
        },
        conditions,
    )
}

fn topology(nodes: &[NodeId], links: &[(NodeId, NodeId, i64)]) -> Topology {
    let links: Vec<Link> = links
        .iter()
        .map(|&(from, to, latency)| Link::new(from, to, latency).unwrap())
        .collect();
    Topology::of(nodes, &links).unwrap()
}

fn pair(latency: i64) -> Topology {
    topology(&[N1, N2], &[(N1, N2, latency), (N2, N1, latency)])
}

fn lines(network: &SimulatedNetwork<T>) -> Vec<String> {
    network.trace().iter().map(trace_format::line).collect()
}

fn logged(log: &Log) -> Vec<String> {
    log.borrow().clone()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn is_state(result: Result<u64>) -> bool {
    matches!(result, Err(Error::State(_)))
}

// ---- TopologyTest and NetworkValuesTest ----

#[test]
fn topologies_are_validated_and_ordered() {
    let t = topology(&[N3, N1, N2], &[(N2, N1, 4), (N1, N3, 2), (N1, N2, 1)]);
    assert_eq!(t.nodes(), &[N1, N2, N3]);
    let links: Vec<String> = t.links().iter().map(Link::to_string).collect();
    assert_eq!(
        links,
        strings(&[
            "Link[from=n1, to=n2, latencyTicks=1]",
            "Link[from=n1, to=n3, latencyTicks=2]",
            "Link[from=n2, to=n1, latencyTicks=4]"
        ])
    );
    assert_eq!(t.neighbors(N1).unwrap(), vec![N2, N3]);
    assert_eq!(t.latency(N1, N3).unwrap(), Some(2));
    assert_eq!(t.latency(N3, N1).unwrap(), None);
    assert!(t.latency(N1, N5).is_err());
    assert!(t.neighbors(N5).is_err());
    assert!(Topology::of(&[N1, N1], &[]).is_err());
    assert!(Topology::of(&[], &[]).is_err());
    let one = Link::new(N1, N2, 1).unwrap();
    assert!(Topology::of(&[N1, N2], &[one, one]).is_err());
    assert!(Topology::of(&[N1], &[one]).is_err());
    assert!(Link::new(N1, N1, 1).is_err());
    assert!(Link::new(N1, N2, 0).is_err());
    let mesh = Topology::full_mesh(3, 2).unwrap();
    assert_eq!(mesh.links().len(), 6);
    assert!(Topology::full_mesh(0, 1).is_err());
}

#[test]
fn values_are_validated() {
    assert!(Message::new(0, N1, N2, SimTime::ZERO, Rc::new(note("x"))).is_err());
    assert!(Message::new(1, N1, N1, SimTime::ZERO, Rc::new(note("x"))).is_err());
    assert!(NetworkConditions::seeded(0, -1, 0).is_err());
    assert!(NetworkConditions::seeded(0, i64::MAX, 0).is_err());
    assert!(NetworkConditions::seeded(0, 0, -1).is_err());
    assert!(NetworkConditions::seeded(0, 0, 1001).is_err());
    assert!(NetworkConditions::new(0, 0, 0, -1, 0).is_err());
    assert!(NetworkConditions::new(0, 0, 0, 1000, 0).is_err());
    assert!(NetworkConditions::new(0, 0, 0, 0, -1).is_err());
    assert!(NetworkConditions::seeded(77, 0, 0).unwrap().is_fixed());
    assert!(NetworkConditions::new(0, 0, 0, 300, 0).unwrap().is_fixed());
    assert_eq!(
        NetworkConditions::new(5, 1, 2, 0, 0).unwrap(),
        NetworkConditions::seeded(5, 1, 2).unwrap()
    );
    assert_eq!(DropReason::NoLink.label(), "no-link");
    assert_eq!(DropReason::NodeDown.label(), "node-down");
}

#[test]
fn meshes_place_nodes_in_regions() {
    let mesh = Mesh::placed(2, "abbaa", 8).unwrap();
    assert_eq!(mesh.region_of(2, 5).unwrap(), 'b');
    // Node 6 follows node 1, node 7 node 2.
    assert_eq!(mesh.region_of(6, 2).unwrap(), 'a');
    assert_eq!(mesh.region_of(7, 2).unwrap(), 'b');
    assert_eq!(mesh.latency(1, 4, 5).unwrap(), 2);
    assert_eq!(mesh.latency(1, 2, 5).unwrap(), 8);
    let t = mesh.topology(5, 5).unwrap();
    assert_eq!(t.latency(N2, N3).unwrap(), Some(2));
    assert_eq!(t.latency(N3, N4).unwrap(), Some(8));
    assert!(mesh.topology(4, 4).is_err());
    assert_eq!(
        Mesh::uniform(3).unwrap().topology(3, 3).unwrap(),
        Topology::full_mesh(3, 3).unwrap()
    );
    assert!(Mesh::new(0, "", 0).is_err());
    assert!(Mesh::new(2, "aB", 8).is_err());
    assert!(Mesh::new(2, "", 8).is_err());
    assert!(Mesh::new(2, "ab", 1).is_err());
    assert!(Mesh::placed(2, "", 2).is_err());
    assert!(Mesh::uniform(2).unwrap().region_of(1, 1).is_err());
    assert!(mesh.region_of(0, 5).is_err());
    assert!(mesh.region_of(1, 6).is_err());
    assert!(mesh.latency(1, 1, 5).is_err());
}

// ---- SimulatedNetworkTest ----

#[test]
fn validates_the_lifecycle() {
    let mut network = network(Topology::full_mesh(2, 1).unwrap(), vec![]);
    assert!(matches!(network.run_until_idle(1), Err(Error::State(_))));
    network.start().unwrap();
    assert!(matches!(network.start(), Err(Error::State(_))));
    assert!(network.run_until_idle(0).is_err());
    assert_eq!(network.run_until_idle(5).unwrap(), 2);
    assert_eq!(network.now(), SimTime::ZERO);
}

#[test]
fn starts_run_at_tick_zero_in_ascending_node_order() {
    let started = Log::default();
    let log = Rc::clone(&started);
    let mut network = SimulatedNetwork::<T>::new(
        topology(&[N3, N1, N2], &[]),
        move |_| {
            let log = Rc::clone(&log);
            Probe::starting(&Log::default(), move |c| {
                log.borrow_mut()
                    .push(format!("{}@{}", c.self_id(), c.now()?.ticks()));
                Ok(())
            })
            .boxed()
        },
        NetworkConditions::FIXED,
    );
    network.start().unwrap();
    network.run_until_idle(10).unwrap();
    assert_eq!(logged(&started), strings(&["n1@0", "n2@0", "n3@0"]));
}

#[test]
fn delivers_once_at_send_time_plus_latency() {
    let received = Log::default();
    let mut network = network(
        topology(&[N1, N2], &[(N1, N2, 3)]),
        vec![
            (
                N1,
                Probe::starting(&Log::default(), |c| c.send(N2, note("hello"))),
            ),
            (N2, Probe::new(&received)),
        ],
    );
    network.start().unwrap();
    assert_eq!(network.run_until_idle(10).unwrap(), 3);
    assert_eq!(
        logged(&received),
        strings(&["t=3 #1 n1->n2 Note[text=hello]"])
    );
    assert_eq!(
        lines(&network),
        strings(&[
            "t=0 SENT #1 n1->n2 Note[text=hello]",
            "t=3 DELIVERED #1 n1->n2 Note[text=hello]"
        ])
    );
    assert_eq!(network.now(), SimTime::at(3));
}

#[test]
fn same_link_sends_in_one_tick_arrive_in_send_order() {
    let received = Log::default();
    let mut network = network(
        topology(&[N1, N2], &[(N1, N2, 2)]),
        vec![
            (
                N1,
                Probe::starting(&Log::default(), |c| {
                    c.send(N2, note("a"))?;
                    c.send(N2, note("b"))?;
                    c.send(N2, note("c"))
                }),
            ),
            (N2, Probe::new(&received)),
        ],
    );
    network.start().unwrap();
    network.run_until_idle(10).unwrap();
    assert_eq!(
        logged(&received),
        strings(&[
            "t=2 #1 n1->n2 Note[text=a]",
            "t=2 #2 n1->n2 Note[text=b]",
            "t=2 #3 n1->n2 Note[text=c]"
        ])
    );
}

#[test]
fn same_tick_arrivals_from_different_senders_follow_send_order() {
    // n1 and n4 send at tick 0 (start order), n3 relays at tick 1; all three reach n2 at tick 3.
    let received = Log::default();
    let mut network = network(
        topology(
            &[N1, N2, N3, N4],
            &[(N1, N2, 3), (N1, N3, 1), (N4, N2, 3), (N3, N2, 2)],
        ),
        vec![
            (
                N1,
                Probe::starting(&Log::default(), |c| {
                    c.send(N2, note("n1-direct"))?;
                    c.send(N3, note("poke"))
                }),
            ),
            (N2, Probe::new(&received)),
            (
                N3,
                Probe::reacting(&Log::default(), |c, _| c.send(N2, note("n3-relayed"))),
            ),
            (
                N4,
                Probe::starting(&Log::default(), |c| c.send(N2, note("n4-direct"))),
            ),
        ],
    );
    network.start().unwrap();
    network.run_until_idle(20).unwrap();
    assert_eq!(
        logged(&received),
        strings(&[
            "t=3 #1 n1->n2 Note[text=n1-direct]",
            "t=3 #3 n4->n2 Note[text=n4-direct]",
            "t=3 #4 n3->n2 Note[text=n3-relayed]"
        ])
    );
}

#[test]
fn a_missing_link_records_sent_then_dropped() {
    let received = Log::default();
    let mut network = network(
        topology(&[N1, N2], &[]),
        vec![
            (
                N1,
                Probe::starting(&Log::default(), |c| c.send(N2, note("lost"))),
            ),
            (N2, Probe::new(&received)),
        ],
    );
    network.start().unwrap();
    assert_eq!(network.run_until_idle(10).unwrap(), 2);
    assert_eq!(
        lines(&network),
        strings(&[
            "t=0 SENT #1 n1->n2 Note[text=lost]",
            "t=0 DROPPED #1 n1->n2 Note[text=lost] no-link"
        ])
    );
    assert!(logged(&received).is_empty());
    assert!(!network.failed());
}

#[test]
fn invalid_sends_fail_explicitly_and_freeze_the_run() {
    for destination in [N5, N1] {
        let mut network = network(
            topology(&[N1, N2], &[(N1, N2, 1)]),
            vec![(
                N1,
                Probe::starting(&Log::default(), move |c| c.send(destination, note("x"))),
            )],
        );
        network.start().unwrap();
        assert!(matches!(
            network.run_until_idle(10),
            Err(Error::Argument(_))
        ));
        assert!(network.failed());
        assert!(network.trace().is_empty());
        assert!(matches!(network.run_until_idle(10), Err(Error::State(_))));
    }
}

#[test]
fn every_send_has_one_outcome_and_ids_and_times_are_ordered() {
    let t = topology(
        &[N1, N2, N3, N4, N5],
        &[
            (N1, N2, 1),
            (N2, N1, 1),
            (N2, N3, 2),
            (N3, N2, 2),
            (N3, N4, 3),
            (N4, N3, 3),
            (N4, N5, 1),
            (N5, N4, 1),
            (N5, N1, 2),
        ],
    );
    // Every node greets every other node, linked or not: 20 sends over 9 directed links.
    let nodes = t.nodes().to_vec();
    let mut network = SimulatedNetwork::<T>::new(
        t.clone(),
        |_| {
            let nodes = nodes.clone();
            Probe::starting(&Log::default(), move |c| {
                for &other in &nodes {
                    if other != c.self_id() {
                        c.send(other, note(&format!("{}-hello", c.self_id())))?;
                    }
                }
                Ok(())
            })
            .boxed()
        },
        NetworkConditions::FIXED,
    );
    network.start().unwrap();
    network.run_until_idle(100).unwrap();
    let (mut sent, mut outcomes, mut delivered) = (Vec::new(), Vec::new(), 0);
    let mut previous = SimTime::ZERO;
    for event in network.trace() {
        assert!(event.time() >= previous);
        previous = event.time();
        match event {
            TraceEvent::Sent(time, message) => {
                sent.push(message.id());
                assert_eq!(message.sent_at(), *time);
            }
            TraceEvent::Delivered(time, message) => {
                outcomes.push(message.id());
                delivered += 1;
                let latency = t
                    .latency(message.source(), message.destination())
                    .unwrap()
                    .unwrap();
                assert_eq!(message.sent_at().plus(latency).unwrap(), *time);
            }
            TraceEvent::Dropped(time, message, reason) => {
                outcomes.push(message.id());
                assert_eq!(*reason, DropReason::NoLink);
                assert_eq!(
                    t.latency(message.source(), message.destination()).unwrap(),
                    None
                );
                assert_eq!(message.sent_at(), *time);
            }
            _ => {}
        }
    }
    assert_eq!(sent, (1..=20).collect::<Vec<i64>>());
    assert_eq!(outcomes.len(), 20);
    assert_eq!(outcomes.iter().collect::<BTreeSet<_>>().len(), 20);
    assert_eq!(delivered, 9);
}

#[test]
fn a_node_failure_freezes_the_network() {
    let mut network = network(
        topology(&[N1, N2], &[(N1, N2, 1)]),
        vec![
            (
                N1,
                Probe::starting(&Log::default(), |c| c.send(N2, note("x"))),
            ),
            (
                N2,
                Probe::reacting(&Log::default(), |_, _| {
                    Err(Error::State("node failure".into()))
                }),
            ),
        ],
    );
    network.start().unwrap();
    assert_eq!(
        network.run_until_idle(10),
        Err(Error::State("node failure".into()))
    );
    assert!(network.failed());
    assert_eq!(network.now(), SimTime::at(1));
    assert_eq!(network.trace().len(), 2);
    assert!(is_state(network.run_until_idle(10)));
}

#[test]
fn endless_ping_pong_stops_at_the_event_budget() {
    let echo = |c: &mut Ctx<'_>, m: &Message<Body>| c.send(m.source(), m.body().clone());
    let mut ping = Probe::starting(&Log::default(), |c| c.send(N2, note("ping")));
    ping.react = Box::new(echo);
    let mut network = network(
        pair(1),
        vec![(N1, ping), (N2, Probe::reacting(&Log::default(), echo))],
    );
    network.start().unwrap();
    assert!(is_state(network.run_until_idle(50)));
    assert!(!network.failed());
    // 2 starts at tick 0, then one delivery per tick for 48 ticks.
    assert_eq!(network.now(), SimTime::at(48));
}

// ---- SeededNetworkTest ----

/// Each listed node sends its planned notes at tick 0, in order; every node ignores deliveries.
fn seeded(
    t: &Topology,
    conditions: NetworkConditions,
    plans: &[(NodeId, NodeId, &str, usize)],
) -> SimulatedNetwork<T> {
    let mut by_node: BTreeMap<NodeId, Vec<(NodeId, String)>> = BTreeMap::new();
    for &(from, to, prefix, count) in plans {
        for i in 1..=count {
            by_node
                .entry(from)
                .or_default()
                .push((to, format!("{prefix}{i}")));
        }
    }
    let mut network = SimulatedNetwork::<T>::new(
        t.clone(),
        |id| {
            let planned = by_node.get(&id).cloned().unwrap_or_default();
            Probe::starting(&Log::default(), move |c| {
                for (to, text) in &planned {
                    c.send(*to, note(text))?;
                }
                Ok(())
            })
            .boxed()
        },
        conditions,
    );
    network.start().unwrap();
    network.run_until_idle(100_000).unwrap();
    network
}

fn delivery_delays(network: &SimulatedNetwork<T>) -> BTreeMap<i64, u64> {
    let mut delays = BTreeMap::new();
    for event in network.trace() {
        if let TraceEvent::Delivered(time, message) = event {
            delays.insert(message.id(), time.ticks() - message.sent_at().ticks());
        }
    }
    delays
}

fn drop_reasons(network: &SimulatedNetwork<T>) -> Vec<DropReason> {
    network
        .trace()
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Dropped(_, _, reason) => Some(*reason),
            _ => None,
        })
        .collect()
}

/// Body text to outcome ("lost" or the delivery delay) for messages sent to one node.
fn outcomes_to(network: &SimulatedNetwork<T>, destination: NodeId) -> BTreeMap<String, String> {
    let mut outcomes = BTreeMap::new();
    for event in network.trace() {
        match event {
            TraceEvent::Delivered(time, message) if message.destination() == destination => {
                outcomes.insert(
                    message.body().to_string(),
                    format!("delay={}", time.ticks() - message.sent_at().ticks()),
                );
            }
            TraceEvent::Dropped(_, message, reason) if message.destination() == destination => {
                outcomes.insert(message.body().to_string(), reason.label().to_string());
            }
            _ => {}
        }
    }
    outcomes
}

#[test]
fn fixed_conditions_draw_nothing_whatever_the_seed() {
    let t = Topology::full_mesh(3, 2).unwrap();
    let plans = [(N1, N2, "a", 5), (N3, N1, "b", 5)];
    let fixed = seeded(&t, NetworkConditions::FIXED, &plans);
    let seeded_but_fixed = seeded(&t, NetworkConditions::seeded(77, 0, 0).unwrap(), &plans);
    assert_eq!(fixed.draws(), 0);
    assert_eq!(seeded_but_fixed.draws(), 0);
    assert_eq!(lines(&fixed), lines(&seeded_but_fixed));
}

#[test]
fn jitter_stays_within_bounds_and_varies() {
    let t = topology(&[N1, N2], &[(N1, N2, 2)]);
    let network = seeded(
        &t,
        NetworkConditions::seeded(9, 4, 0).unwrap(),
        &[(N1, N2, "m", 50)],
    );
    let delays = delivery_delays(&network);
    assert_eq!(delays.len(), 50);
    assert!(delays.values().all(|d| (2..=6).contains(d)));
    assert!(delays.values().collect::<BTreeSet<_>>().len() > 1);
    assert_eq!(network.draws(), 50);
}

#[test]
fn loss_extremes_lose_everything_or_nothing() {
    let t = topology(&[N1, N2], &[(N1, N2, 1)]);
    let all_lost = seeded(
        &t,
        NetworkConditions::seeded(5, 0, 1000).unwrap(),
        &[(N1, N2, "m", 30)],
    );
    assert!(delivery_delays(&all_lost).is_empty());
    assert_eq!(drop_reasons(&all_lost), vec![DropReason::Lost; 30]);
    assert_eq!(all_lost.draws(), 30);
    let none_lost = seeded(
        &t,
        NetworkConditions::seeded(5, 1, 0).unwrap(),
        &[(N1, N2, "m", 30)],
    );
    assert_eq!(delivery_delays(&none_lost).len(), 30);
    assert!(drop_reasons(&none_lost).is_empty());
}

#[test]
fn loss_rate_is_plausible_and_draw_order_is_loss_then_jitter() {
    let t = topology(&[N1, N2], &[(N1, N2, 1)]);
    let network = seeded(
        &t,
        NetworkConditions::seeded(11, 2, 250).unwrap(),
        &[(N1, N2, "m", 2000)],
    );
    let lost = drop_reasons(&network).len() as u64;
    let delivered = delivery_delays(&network).len() as u64;
    assert_eq!(lost + delivered, 2000);
    assert!(lost > 400 && lost < 600);
    // One loss draw per send, plus one jitter draw per delivered message.
    assert_eq!(network.draws(), 2000 + delivered);
}

#[test]
fn outcomes_match_an_independent_replay_of_the_draw_rules() {
    // Oracle: replay ADR-0007 by hand on the link's own keyed stream, in send order: loss draw
    // next_bounded(1000) < loss, then (if delivered) jitter draw next_bounded(jitter + 1).
    let (seed, jitter) = (31, 3);
    let key = [LINK_DOMAIN, 1, 2];
    // The first loss draw itself is the threshold: draw == threshold must be delivered.
    let loss = SplitMix64::stream(seed, &key).next_bounded(1000).unwrap() as i32;
    assert!(loss > 0);
    let t = topology(&[N1, N2], &[(N1, N2, 2)]);
    let network = seeded(
        &t,
        NetworkConditions::seeded(seed, jitter, loss).unwrap(),
        &[(N1, N2, "m", 200)],
    );
    let mut stream = SplitMix64::stream(seed, &key);
    let mut expected = BTreeMap::new();
    for i in 1..=200 {
        let lost = stream.next_bounded(1000).unwrap() < loss as i64;
        let outcome = if lost {
            "lost".to_string()
        } else {
            format!("delay={}", 2 + stream.next_bounded(jitter + 1).unwrap())
        };
        expected.insert(note(&format!("m{i}")).to_string(), outcome);
    }
    let actual = outcomes_to(&network, N2);
    assert_eq!(actual, expected);
    assert_ne!(actual["Note[text=m1]"], "lost");
    assert_eq!(network.draws(), stream.draws());
}

#[test]
fn same_seed_same_trace_and_different_seed_different_trace() {
    let t = Topology::full_mesh(3, 1).unwrap();
    let plans = [(N1, N2, "a", 20), (N3, N2, "b", 20)];
    let first = lines(&seeded(
        &t,
        NetworkConditions::seeded(1, 3, 200).unwrap(),
        &plans,
    ));
    assert_eq!(
        first,
        lines(&seeded(
            &t,
            NetworkConditions::seeded(1, 3, 200).unwrap(),
            &plans
        ))
    );
    assert_ne!(
        first,
        lines(&seeded(
            &t,
            NetworkConditions::seeded(2, 3, 200).unwrap(),
            &plans
        ))
    );
}

#[test]
fn a_link_stream_ignores_traffic_on_other_links() {
    let t = topology(&[N1, N2, N3], &[(N1, N2, 1), (N1, N3, 1)]);
    let conditions = NetworkConditions::seeded(3, 5, 100).unwrap();
    let alone = seeded(&t, conditions, &[(N1, N2, "x", 20)]);
    let with_other_traffic = seeded(&t, conditions, &[(N1, N3, "other", 20), (N1, N2, "x", 20)]);
    assert_eq!(
        outcomes_to(&alone, N2),
        outcomes_to(&with_other_traffic, N2)
    );
}

#[test]
fn jitter_can_reorder_messages_on_one_link() {
    let t = topology(&[N1, N2], &[(N1, N2, 1)]);
    let reordered = (1..=200).any(|seed| {
        let network = seeded(
            &t,
            NetworkConditions::seeded(seed, 5, 0).unwrap(),
            &[(N1, N2, "m", 2)],
        );
        let ids: Vec<i64> = network
            .trace()
            .iter()
            .filter_map(|e| match e {
                TraceEvent::Delivered(_, m) => Some(m.id()),
                _ => None,
            })
            .collect();
        ids == [2, 1]
    });
    assert!(reordered);
}

#[test]
fn same_tick_deliveries_still_follow_send_order() {
    let t = Topology::full_mesh(3, 1).unwrap();
    let plans = [(N1, N2, "a", 40), (N2, N3, "b", 40), (N3, N1, "c", 40)];
    let network = seeded(&t, NetworkConditions::seeded(21, 3, 100).unwrap(), &plans);
    let (mut previous_time, mut previous_id) = (u64::MAX, 0);
    for event in network.trace() {
        if let TraceEvent::Delivered(time, message) = event {
            if time.ticks() == previous_time {
                assert!(message.id() > previous_id);
            }
            previous_time = time.ticks();
            previous_id = message.id();
        }
    }
}

// ---- NodeFacilitiesTest and DiskStreamTest ----

#[test]
fn timers_fire_after_their_delay_and_a_restart_supersedes() {
    let log = Log::default();
    let mut network = network(
        Topology::full_mesh(1, 1).unwrap(),
        vec![(
            N1,
            Probe::starting(&log, |c| {
                c.start_timer("a", 2)?;
                c.start_timer("b", 3)?;
                c.start_timer("a", 7)
            }),
        )],
    );
    network.start().unwrap();
    network.run_until_idle(10).unwrap();
    assert_eq!(logged(&log), strings(&["b@3", "a@7"]));
    assert_eq!(
        lines(&network),
        strings(&["t=3 TIMER n1 b", "t=7 TIMER n1 a"])
    );
}

#[test]
fn cancelled_timers_never_fire_and_periodic_timers_repeat() {
    let log = Log::default();
    let mut probe = Probe::starting(&log, |c| {
        c.start_timer("gone", 2)?;
        c.cancel_timer("gone")?;
        c.cancel_timer("never-started")?;
        c.start_timer("tick", 3)
    });
    probe.timer = Box::new(|c, name| c.start_timer(name, 3));
    let mut network = network(Topology::full_mesh(1, 1).unwrap(), vec![(N1, probe)]);
    network.start().unwrap();
    network.run_until(SimTime::at(10), 100).unwrap();
    assert_eq!(logged(&log), strings(&["tick@3", "tick@6", "tick@9"]));
    assert_eq!(network.now(), SimTime::at(10));
}

#[test]
fn facility_arguments_are_validated() {
    for start in [
        |c: &mut Ctx<'_>| c.start_timer(" ", 1),
        |c: &mut Ctx<'_>| c.start_timer("t", 0),
        |c: &mut Ctx<'_>| c.cancel_timer(""),
        |c: &mut Ctx<'_>| c.draw(0).map(|_| ()),
        |c: &mut Ctx<'_>| c.draw_disk(-1).map(|_| ()),
    ] {
        let mut network = network(
            Topology::full_mesh(1, 1).unwrap(),
            vec![(N1, Probe::starting(&Log::default(), start))],
        );
        network.start().unwrap();
        assert!(matches!(
            network.run_until_idle(10),
            Err(Error::Argument(_))
        ));
        assert!(network.failed());
    }
}

#[test]
fn draws_come_from_each_nodes_own_keyed_stream() {
    let drawn: Rc<RefCell<BTreeMap<NodeId, Vec<i64>>>> = Rc::default();
    let shared = Rc::clone(&drawn);
    let mut network = SimulatedNetwork::<T>::new(
        Topology::full_mesh(2, 1).unwrap(),
        move |_| {
            let drawn = Rc::clone(&shared);
            Probe::starting(&Log::default(), move |c| {
                for _ in 0..50 {
                    let value = c.draw(1000)?;
                    drawn
                        .borrow_mut()
                        .entry(c.self_id())
                        .or_default()
                        .push(value);
                }
                Ok(())
            })
            .boxed()
        },
        NetworkConditions::seeded(5, 0, 0).unwrap(),
    );
    network.start().unwrap();
    network.run_until_idle(10).unwrap();
    for node in [N1, N2] {
        let mut expected = SplitMix64::stream(5, &[NODE_DOMAIN, node.number() as i64]);
        let want: Vec<i64> = (0..50)
            .map(|_| expected.next_bounded(1000).unwrap())
            .collect();
        assert_eq!(drawn.borrow()[&node], want);
    }
    assert_eq!(network.draws(), 100);
}

#[test]
fn a_disk_stream_is_keyed_by_domain_four_and_counted() {
    let drawn: Rc<RefCell<Vec<i64>>> = Rc::default();
    let shared = Rc::clone(&drawn);
    let mut network = SimulatedNetwork::<T>::new(
        Topology::full_mesh(2, 1).unwrap(),
        move |_| {
            let drawn = Rc::clone(&shared);
            Probe::starting(&Log::default(), move |c| {
                if c.self_id() == N2 {
                    let values = [c.draw_disk(1000)?, c.draw_disk(1000)?, c.draw(1000)?];
                    drawn.borrow_mut().extend(values);
                }
                Ok(())
            })
            .boxed()
        },
        NetworkConditions::seeded(7, 0, 0).unwrap(),
    );
    assert_eq!(network.draws(), 0);
    network.start().unwrap();
    network.run_until(SimTime::at(1), 100).unwrap();
    let mut disk = SplitMix64::stream(7, &[DISK_DOMAIN, 2]);
    let mut own = SplitMix64::stream(7, &[NODE_DOMAIN, 2]);
    let want = vec![
        disk.next_bounded(1000).unwrap(),
        disk.next_bounded(1000).unwrap(),
        own.next_bounded(1000).unwrap(),
    ];
    assert_eq!(*drawn.borrow(), want);
    assert_eq!(DISK_DOMAIN, 4);
    assert_eq!(network.draws(), 3);
}

#[test]
fn observations_are_recorded_in_call_order() {
    let mut network = network(
        Topology::full_mesh(2, 1).unwrap(),
        vec![(
            N1,
            Probe::starting(&Log::default(), |c| {
                c.observe(Mood("before".into()));
                c.send(N2, note("x"))?;
                c.observe(Mood("after".into()));
                Ok(())
            }),
        )],
    );
    network.start().unwrap();
    network.run_until_idle(10).unwrap();
    assert_eq!(
        lines(&network)[..3],
        strings(&[
            "t=0 NOTE n1 Mood[mood=before]",
            "t=0 SENT #1 n1->n2 Note[text=x]",
            "t=0 NOTE n1 Mood[mood=after]"
        ])
    );
}

#[test]
fn a_crash_stops_timers_and_drops_later_deliveries() {
    let (n1, n2) = (Log::default(), Log::default());
    let mut network = network(
        pair(3),
        vec![
            (
                N1,
                Probe::starting(&n1, |c| c.send(N2, note("before-crash"))),
            ),
            (
                N2,
                Probe::starting(&n2, |c| {
                    c.start_timer("t", 5)?;
                    c.send(N1, note("x"))
                }),
            ),
        ],
    );
    network.schedule_crash(SimTime::at(1), N2).unwrap();
    network.start().unwrap();
    network.run_until_idle(10).unwrap();
    assert!(logged(&n2).is_empty());
    assert_eq!(logged(&n1), strings(&["t=3 #2 n2->n1 Note[text=x]"]));
    assert!(network.is_crashed(N2));
    assert_eq!(drop_reasons(&network), vec![DropReason::NodeDown]);
    assert!(lines(&network)
        .contains(&"t=3 DROPPED #1 n1->n2 Note[text=before-crash] node-down".to_string()));
    assert!(!lines(&network).iter().any(|line| line.contains("TIMER")));
    assert!(network.schedule_crash(SimTime::at(20), N5).is_err());
}

// ---- FaultsAndInputsTest ----

#[test]
fn recovery_restarts_the_node_and_resumes_delivery() {
    // n1 sends at t=0 (arrives t=3, n2 down) and at t=6 (arrives t=9, n2 back since t=5).
    let log = Log::default();
    let mut n2 = Probe::new(&log);
    n2.custom_recover = true;
    let mut n1 = Probe::starting(&Log::default(), |c| {
        c.send(N2, note("early"))?;
        c.start_timer("later", 6)
    });
    n1.timer = Box::new(|c, _| c.send(N2, note("late")));
    let mut network = network(Topology::full_mesh(2, 3).unwrap(), vec![(N1, n1), (N2, n2)]);
    network.schedule_crash(SimTime::at(1), N2).unwrap();
    network.schedule_recover(SimTime::at(5), N2).unwrap();
    network.start().unwrap();
    network.run_until_idle(100).unwrap();
    assert_eq!(
        logged(&log),
        strings(&["recover@5", "t=9 #2 n1->n2 Note[text=late]"])
    );
    assert!(!network.is_crashed(N2));
    assert_eq!(drop_reasons(&network), vec![DropReason::NodeDown]);
    assert!(lines(&network).contains(&"t=5 RECOVER n2".to_string()));
}

#[test]
fn default_recovery_starts_again_and_live_recovery_is_a_no_op() {
    let starts = Log::default();
    let shared = Rc::clone(&starts);
    let mut network = SimulatedNetwork::<T>::new(
        pair(1),
        move |_| {
            let log = Rc::clone(&shared);
            Probe::starting(&Log::default(), move |c| {
                log.borrow_mut()
                    .push(format!("{}@{}", c.self_id(), c.now()?.ticks()));
                Ok(())
            })
            .boxed()
        },
        NetworkConditions::FIXED,
    );
    network.schedule_recover(SimTime::at(2), N1).unwrap();
    network.schedule_crash(SimTime::at(3), N2).unwrap();
    network.schedule_crash(SimTime::at(3), N2).unwrap();
    network.schedule_recover(SimTime::at(4), N2).unwrap();
    network.start().unwrap();
    network.run_until_idle(20).unwrap();
    assert_eq!(logged(&starts), strings(&["n1@0", "n2@0", "n2@4"]));
    let faults: Vec<String> = network
        .trace()
        .iter()
        .filter(|e| e.is_fault())
        .map(trace_format::line)
        .collect();
    assert_eq!(faults, strings(&["t=3 CRASH n2", "t=4 RECOVER n2"]));
}

#[test]
fn partitions_drop_at_delivery_time_and_a_heal_restores() {
    let (n2, n3) = (Log::default(), Log::default());
    let mut network = network(
        topology(&[N1, N2, N3], &[(N1, N2, 4), (N1, N3, 2)]),
        vec![
            (
                N1,
                Probe::starting(&Log::default(), |c| {
                    c.send(N2, note("cut"))?;
                    c.send(N3, note("also-cut"))
                }),
            ),
            (N2, Probe::new(&n2)),
            (N3, Probe::new(&n3)),
        ],
    );
    network.schedule_partition(SimTime::at(1), &[N1]).unwrap();
    network.schedule_heal(SimTime::at(3)).unwrap();
    network.start().unwrap();
    network.run_until_idle(20).unwrap();
    assert_eq!(logged(&n2), strings(&["t=4 #1 n1->n2 Note[text=cut]"]));
    assert!(logged(&n3).is_empty());
    assert_eq!(drop_reasons(&network), vec![DropReason::Partitioned]);
    assert!(lines(&network).contains(&"t=1 PARTITION n1 | n2,n3".to_string()));
}

#[test]
fn fault_control_is_validated() {
    let mut network = network(Topology::full_mesh(3, 1).unwrap(), vec![]);
    assert!(network.schedule_partition(SimTime::ZERO, &[]).is_err());
    assert!(network
        .schedule_partition(SimTime::ZERO, &[N1, N2, N3])
        .is_err());
    assert!(network
        .schedule_partition(SimTime::ZERO, &[N1, N5])
        .is_err());
    assert!(network.schedule_recover(SimTime::ZERO, N5).is_err());
    assert!(network
        .schedule_input(SimTime::ZERO, N5, note("x"))
        .is_err());
    // A heal without a partition records nothing.
    network.start().unwrap();
    network.schedule_heal(SimTime::at(1)).unwrap();
    network.run_until_idle(10).unwrap();
    assert!(network.trace().is_empty());
}

#[test]
fn inputs_reach_live_nodes_and_are_traced_for_down_nodes() {
    let (n1, n2) = (Log::default(), Log::default());
    let mut network = network(pair(1), vec![(N1, Probe::new(&n1)), (N2, Probe::new(&n2))]);
    network.schedule_crash(SimTime::at(1), N2).unwrap();
    network.start().unwrap();
    network
        .schedule_input(SimTime::at(2), N1, note("cmd"))
        .unwrap();
    network
        .schedule_input(SimTime::at(2), N2, note("cmd"))
        .unwrap();
    network.run_until_idle(10).unwrap();
    assert_eq!(logged(&n1), strings(&["input@2 Note[text=cmd]"]));
    assert!(logged(&n2).is_empty());
    assert_eq!(
        lines(&network),
        strings(&[
            "t=1 CRASH n2",
            "t=2 INPUT n1 Note[text=cmd]",
            "t=2 INPUT n2 Note[text=cmd] node-down"
        ])
    );
}

#[test]
fn a_node_without_inputs_refuses_one() {
    struct Mute;
    impl NodeBehavior<T> for Mute {
        fn on_message(&mut self, _: &mut Ctx<'_>, _: &Message<Body>) -> Result<()> {
            Ok(())
        }
    }
    let mut network = SimulatedNetwork::<T>::new(
        Topology::full_mesh(1, 1).unwrap(),
        |_| Box::new(Mute),
        NetworkConditions::FIXED,
    );
    network.start().unwrap();
    network
        .schedule_input(SimTime::ZERO, N1, note("x"))
        .unwrap();
    assert_eq!(
        network.run_until_idle(10),
        Err(Error::State(
            "n1 accepts no client input: Note[text=x]".into()
        ))
    );
}

// ---- ClockTest ----

/// A node whose start action is `start`; each timer logs and restarts itself after `period` (0: never).
fn periodic(
    log: &Log,
    period: i64,
    start: impl FnMut(&mut Ctx<'_>) -> Result<()> + 'static,
) -> Probe {
    let mut probe = Probe::starting(log, start);
    probe.timer = Box::new(move |c, name| {
        if period > 0 {
            c.start_timer(name, period)
        } else {
            Ok(())
        }
    });
    probe
}

fn ticking(log: &Log, period: i64) -> Probe {
    periodic(log, period, move |c| c.start_timer("tick", period))
}

fn fired(network: &SimulatedNetwork<T>, node: NodeId) -> Vec<u64> {
    network
        .trace()
        .iter()
        .filter_map(|e| match e {
            TraceEvent::TimerFired(time, at, _) if *at == node => Some(time.ticks()),
            _ => None,
        })
        .collect()
}

#[test]
fn exact_clocks_read_true_time() {
    let log = Log::default();
    let mut network = network(pair(3), vec![(N1, ticking(&log, 4))]);
    network.start().unwrap();
    network.run_until(SimTime::at(13), 100).unwrap();
    assert_eq!(logged(&log), strings(&["tick@4", "tick@8", "tick@12"]));
    assert_eq!(fired(&network, N1), vec![4, 8, 12]);
    assert_eq!(network.clock_reading(N1).unwrap(), SimTime::at(13));
    assert_eq!(network.clock_rate(N1).unwrap(), 1000);
}

#[test]
fn a_slow_clock_reads_less_and_its_timers_fire_later() {
    // From t=10 n1's clock runs at half speed: reading 10 at t=10, then one tick every two.
    let (first, second) = (Log::default(), Log::default());
    let mut network = network(
        pair(3),
        vec![(N1, ticking(&first, 4)), (N2, ticking(&second, 4))],
    );
    network
        .schedule_clock_rate(SimTime::at(10), N1, 500)
        .unwrap();
    network.start().unwrap();
    network.run_until(SimTime::at(31), 100).unwrap();
    assert_eq!(
        logged(&first),
        strings(&["tick@4", "tick@8", "tick@12", "tick@16", "tick@20"])
    );
    assert_eq!(fired(&network, N1), vec![4, 8, 14, 22, 30]);
    assert_eq!(network.clock_reading(N1).unwrap(), SimTime::at(20));
    assert_eq!(network.clock_rate(N1).unwrap(), 500);
    assert_eq!(fired(&network, N2), vec![4, 8, 12, 16, 20, 24, 28]);
    assert_eq!(network.clock_reading(N2).unwrap(), SimTime::at(31));
}

#[test]
fn a_fast_clock_fires_at_the_first_tick_its_reading_is_due() {
    let log = Log::default();
    let mut network = network(pair(3), vec![(N1, ticking(&log, 4))]);
    network
        .schedule_clock_rate(SimTime::at(10), N1, 1500)
        .unwrap();
    network.start().unwrap();
    network.run_until(SimTime::at(16), 100).unwrap();
    assert_eq!(
        logged(&log),
        strings(&["tick@4", "tick@8", "tick@13", "tick@17"])
    );
    assert_eq!(fired(&network, N1), vec![4, 8, 12, 15]);
    assert_eq!(network.clock_reading(N1).unwrap(), SimTime::at(19));
}

#[test]
fn a_due_reading_already_reached_is_due_now() {
    let mut clock = NodeClock::default();
    clock.set_rate(10, 500).unwrap();
    assert_eq!(clock.reading(12).unwrap(), 11);
    assert_eq!(clock.tick_at(14, 12).unwrap(), 18);
    assert_eq!(clock.tick_at(11, 13).unwrap(), 13);
    assert_eq!(clock.tick_at(5, 12).unwrap(), 12);
    assert!(clock.reading(9).is_err());
    assert!(clock.tick_at(14, 9).is_err());
}

#[test]
fn a_pending_timer_keeps_its_due_reading_across_changes() {
    // One timer of 20 started at t=0: half speed from t=10 (reading 10), exact again from t=20 (reading 15), so
    // it fires at t=25. The firings scheduled before each change never arrive.
    let log = Log::default();
    let mut network = network(
        pair(3),
        vec![(N1, periodic(&log, 0, |c| c.start_timer("once", 20)))],
    );
    network
        .schedule_clock_rate(SimTime::at(10), N1, 500)
        .unwrap();
    network
        .schedule_clock_rate(SimTime::at(20), N1, 1000)
        .unwrap();
    network.start().unwrap();
    network.run_until_idle(100).unwrap();
    assert_eq!(logged(&log), strings(&["once@20"]));
    assert_eq!(fired(&network, N1), vec![25]);
    // A cancelled timer is not brought back by a change.
    let cancelled = Log::default();
    let mut quiet = self::network(
        pair(3),
        vec![(
            N1,
            periodic(&cancelled, 0, |c| {
                c.start_timer("gone", 20)?;
                c.cancel_timer("gone")
            }),
        )],
    );
    quiet.schedule_clock_rate(SimTime::at(5), N1, 2000).unwrap();
    quiet.start().unwrap();
    quiet.run_until_idle(100).unwrap();
    assert!(logged(&cancelled).is_empty());
}

#[test]
fn clock_faults_are_traced_validated_and_outlive_crashes() {
    let log = Log::default();
    let mut network = network(pair(3), vec![(N1, ticking(&log, 4))]);
    network
        .schedule_clock_rate(SimTime::at(10), N1, 500)
        .unwrap();
    network
        .schedule_clock_rate(SimTime::at(11), N1, 500)
        .unwrap();
    network.schedule_crash(SimTime::at(12), N1).unwrap();
    network.schedule_recover(SimTime::at(20), N1).unwrap();
    network.start().unwrap();
    network.run_until(SimTime::at(21), 100).unwrap();
    let faults: Vec<String> = network
        .trace()
        .iter()
        .filter(|e| e.is_fault())
        .map(trace_format::line)
        .collect();
    // Setting the rate the clock already runs at is no fault.
    assert_eq!(
        faults,
        strings(&["t=10 CLOCK n1 rate=500", "t=12 CRASH n1", "t=20 RECOVER n1"])
    );
    assert_eq!(network.clock_rate(N1).unwrap(), 500);
    assert_eq!(network.clock_reading(N1).unwrap(), SimTime::at(15));
    assert!(network.schedule_clock_rate(SimTime::at(30), N1, 0).is_err());
    assert!(network
        .schedule_clock_rate(SimTime::at(30), N1, 4001)
        .is_err());
    assert!(network
        .schedule_clock_rate(SimTime::at(30), NodeId::of(9), 500)
        .is_err());
    // A refused change leaves nothing behind.
    network.run_until(SimTime::at(31), 100).unwrap();
    assert!(!network.failed());
    assert_eq!(network.clock_rate(N1).unwrap(), 500);
    assert!(network.clock_rate(NodeId::of(9)).is_err());
}

#[test]
fn seeded_drift_draws_one_rate_per_named_clock() {
    // ADR-0029: at seed 0 and drift 300 each named clock draws once from 700..1300 on its own stream: n1 draws 58
    // (rate 758), n2 draws 13 (rate 713). The rates are traced at t=0, in ascending node order.
    let (first, second) = (Log::default(), Log::default());
    let mut network = network_with(
        pair(3),
        vec![(N1, ticking(&first, 20)), (N2, ticking(&second, 20))],
        NetworkConditions::new(0, 0, 0, 300, 0).unwrap(),
    );
    network.drift_clocks(&[N2, N1]).unwrap();
    network.start().unwrap();
    network.run_until(SimTime::at(60), 100).unwrap();
    assert_eq!(
        lines(&network)[..2],
        strings(&["t=0 CLOCK n1 rate=758", "t=0 CLOCK n2 rate=713"])
    );
    assert_eq!(fired(&network, N1), vec![27, 53]);
    assert_eq!(fired(&network, N2), vec![29, 57]);
    assert_eq!(logged(&first), strings(&["tick@20", "tick@40"]));
    assert_eq!(logged(&second), strings(&["tick@20", "tick@40"]));
    assert_eq!(network.clock_reading(N1).unwrap(), SimTime::at(45));
    assert_eq!(network.clock_rate(N2).unwrap(), 713);
    assert_eq!(network.draws(), 2);
    assert!(
        trace_format::header("x", &pair(3), network.conditions()).ends_with(" loss=0 drift=300")
    );
}

#[test]
fn without_drift_nothing_is_drawn_and_only_named_clocks_drift() {
    let mut exact = network_with(pair(3), vec![], NetworkConditions::seeded(7, 0, 0).unwrap());
    exact.drift_clocks(&[N1, N2]).unwrap();
    assert!(exact.trace().is_empty());
    assert_eq!(exact.draws(), 0);
    assert!(trace_format::header("x", &pair(3), exact.conditions()).ends_with(" loss=0"));
    assert!(matches!(exact.drift_clocks(&[N1]), Err(Error::State(_))));
    let mut one = network_with(
        pair(3),
        vec![],
        NetworkConditions::new(0, 0, 0, 300, 0).unwrap(),
    );
    one.drift_clocks(&[N1]).unwrap();
    assert_eq!(one.clock_rate(N1).unwrap(), 758);
    assert_eq!(one.clock_rate(N2).unwrap(), 1000);
    assert_eq!(one.draws(), 1);
    // A rate drawn at exactly 1000 is no change and is not traced, but its draw counts.
    let mut near = network_with(
        pair(3),
        vec![],
        NetworkConditions::new(3, 0, 0, 1, 0).unwrap(),
    );
    near.drift_clocks(&[N1, N2]).unwrap();
    assert_eq!(lines(&near), strings(&["t=0 CLOCK n2 rate=999"]));
    assert_eq!(near.draws(), 2);
    assert_eq!(near.clock_rate(N1).unwrap(), 1000);
}

#[test]
fn drift_is_drawn_once_before_the_start() {
    let drifting = || NetworkConditions::new(0, 0, 0, 300, 0).unwrap();
    let mut twice = network_with(pair(3), vec![], drifting());
    twice.drift_clocks(&[N1]).unwrap();
    assert!(twice.drift_clocks(&[N2]).is_err());
    assert_eq!(twice.clock_rate(N2).unwrap(), 1000);
    let mut late = network_with(pair(3), vec![], drifting());
    late.start().unwrap();
    assert!(late.drift_clocks(&[N1]).is_err());
    // A call refused for an unknown node draws nothing and leaves the one call allowed.
    let mut unknown = network_with(pair(3), vec![], drifting());
    assert!(unknown.drift_clocks(&[N1, NodeId::of(9)]).is_err());
    assert_eq!(unknown.draws(), 0);
    unknown.drift_clocks(&[N1]).unwrap();
    assert_eq!(unknown.clock_rate(N1).unwrap(), 758);
}

// ---- BandwidthTest ----

fn loaded(conditions: NetworkConditions, loads: &[(&str, i64)]) -> SimulatedNetwork<T> {
    let loads: Vec<(String, i64)> = loads.iter().map(|&(n, r)| (n.to_string(), r)).collect();
    let mut network = network_with(
        Topology::full_mesh(2, 2).unwrap(),
        vec![(
            N1,
            Probe::starting(&Log::default(), move |c| {
                for (name, records) in &loads {
                    c.send(N2, Body::Load(name.clone(), *records))?;
                }
                Ok(())
            }),
        )],
        conditions,
    );
    network.start().unwrap();
    network.run_until_idle(1000).unwrap();
    network
}

fn deliveries(network: &SimulatedNetwork<T>) -> Vec<(String, u64)> {
    network
        .trace()
        .iter()
        .filter_map(|e| match e {
            TraceEvent::Delivered(time, message) => match message.body() {
                Body::Load(name, _) => Some((name.clone(), time.ticks())),
                Body::Note(_) => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn a_message_arrives_later_by_every_full_bandwidth_of_records() {
    // Latency 2, bandwidth 2: floor(records / 2) ticks more. Links do not queue, and b0 and c1 arrive in the same
    // tick, in send order. No draws: the conditions have no jitter or loss.
    let loads = [("a5", 5), ("b0", 0), ("c1", 1), ("d2", 2), ("e16", 16)];
    let network = loaded(NetworkConditions::new(0, 0, 0, 0, 2).unwrap(), &loads);
    let want: Vec<(String, u64)> = [("b0", 2), ("c1", 2), ("d2", 3), ("a5", 4), ("e16", 10)]
        .iter()
        .map(|&(n, t)| (n.to_string(), t))
        .collect();
    assert_eq!(deliveries(&network), want);
    assert_eq!(network.draws(), 0);
    let unlimited = loaded(NetworkConditions::FIXED, &[("a5", 5), ("e16", 16)]);
    assert_eq!(
        deliveries(&unlimited),
        vec![("a5".to_string(), 2), ("e16".to_string(), 2)]
    );
    assert_eq!(note("x").payload(), 0);
}

#[test]
fn bandwidth_makes_no_draws_and_keeps_each_links_draws() {
    let loads = [("a", 0), ("b", 7), ("c", 3), ("d", 12), ("e", 1), ("f", 9)];
    let plain = loaded(NetworkConditions::seeded(4, 3, 200).unwrap(), &loads);
    let limited = loaded(NetworkConditions::new(4, 3, 200, 0, 3).unwrap(), &loads);
    assert_eq!(plain.draws(), limited.draws());
    let plain: BTreeMap<String, u64> = deliveries(&plain).into_iter().collect();
    let limited: BTreeMap<String, u64> = deliveries(&limited).into_iter().collect();
    assert_eq!(
        plain.keys().collect::<Vec<_>>(),
        limited.keys().collect::<Vec<_>>()
    );
    for (name, records) in loads {
        if let Some(tick) = plain.get(name) {
            assert_eq!(limited[name], tick + (records / 3) as u64);
        }
    }
}

#[test]
fn conditions_validate_and_print_the_bandwidth() {
    assert_eq!(NetworkConditions::FIXED.bandwidth(), 0);
    assert_eq!(
        NetworkConditions::FIXED
            .with_bandwidth(4)
            .unwrap()
            .bandwidth(),
        4
    );
    assert_eq!(NetworkConditions::FIXED.transmission_ticks(99).unwrap(), 0);
    assert_eq!(
        NetworkConditions::FIXED
            .with_bandwidth(4)
            .unwrap()
            .transmission_ticks(9)
            .unwrap(),
        2
    );
    assert!(NetworkConditions::FIXED.transmission_ticks(-1).is_err());
    assert_eq!(
        trace_format::header(
            "x",
            &Topology::full_mesh(2, 1).unwrap(),
            &NetworkConditions::FIXED.with_bandwidth(4).unwrap()
        ),
        "# chronos-trace/4 scenario=x nodes=2 links=2 rng=splitmix64 seed=0 jitter=0 loss=0 bandwidth=4"
    );
}

// ---- ControlLogTest ----

fn pinger() -> SimulatedNetwork<T> {
    network(
        pair(2),
        vec![(
            N1,
            Probe::starting(&Log::default(), |c| c.send(N2, note("ping"))),
        )],
    )
}

fn described(network: &SimulatedNetwork<T>) -> Vec<String> {
    network
        .controls()
        .unwrap()
        .iter()
        .map(|control| match control {
            Control::Run(at) => format!("run {}", at.ticks()),
            Control::Crash(at, node) => format!("{} crash {node}", at.ticks()),
            Control::Recover(at, node) => format!("{} recover {node}", at.ticks()),
            Control::Partition(at, side) => format!("{} partition {side:?}", at.ticks()),
            Control::Heal(at) => format!("{} heal", at.ticks()),
            Control::Clock(at, node, rate) => format!("{} clock {node} {rate}", at.ticks()),
            Control::Input(at, node, body) => format!("{} input {node} {body}", at.ticks()),
        })
        .collect()
}

#[test]
fn calls_are_kept_in_order_and_runs_merge() {
    let mut network = pinger();
    network.start().unwrap();
    assert!(network.controls().unwrap().is_empty());
    network
        .schedule_input(SimTime::at(5), N2, note("later"))
        .unwrap();
    network.run_until(SimTime::at(3), 100).unwrap();
    network.run_until(SimTime::at(4), 100).unwrap();
    network.schedule_crash(SimTime::at(4), N1).unwrap();
    network.run_until(SimTime::at(4), 100).unwrap();
    network
        .schedule_partition(SimTime::at(6), &[N2, N2])
        .unwrap();
    network
        .schedule_clock_rate(SimTime::at(6), N2, 500)
        .unwrap();
    network.schedule_heal(SimTime::at(7)).unwrap();
    network.schedule_recover(SimTime::at(8), N1).unwrap();
    // A control in the past is refused by the scheduler and not kept.
    assert!(network.schedule_crash(SimTime::at(3), N2).is_err());
    network.run_until(SimTime::at(10), 100).unwrap();
    assert_eq!(
        described(&network),
        strings(&[
            "5 input n2 Note[text=later]",
            "run 4",
            "4 crash n1",
            "run 4",
            "6 partition [NodeId(2)]",
            "6 clock n2 500",
            "7 heal",
            "8 recover n1",
            "run 10"
        ])
    );
}

#[test]
fn the_given_tick_decides_the_order_within_a_tick() {
    let mut ahead = pinger();
    ahead.start().unwrap();
    ahead.schedule_partition(SimTime::ZERO, &[N1]).unwrap();
    ahead.schedule_heal(SimTime::at(2)).unwrap();
    ahead.run_until(SimTime::at(3), 100).unwrap();
    let mut at_its_tick = pinger();
    at_its_tick.start().unwrap();
    at_its_tick
        .schedule_partition(SimTime::ZERO, &[N1])
        .unwrap();
    at_its_tick.run_until(SimTime::at(2), 100).unwrap();
    at_its_tick.schedule_heal(SimTime::at(2)).unwrap();
    at_its_tick.run_until(SimTime::at(3), 100).unwrap();
    assert_eq!(
        lines(&ahead),
        strings(&[
            "t=0 SENT #1 n1->n2 Note[text=ping]",
            "t=0 PARTITION n1 | n2",
            "t=2 HEAL",
            "t=2 DELIVERED #1 n1->n2 Note[text=ping]"
        ])
    );
    assert_eq!(
        lines(&at_its_tick),
        strings(&[
            "t=0 SENT #1 n1->n2 Note[text=ping]",
            "t=0 PARTITION n1 | n2",
            "t=2 DROPPED #1 n1->n2 Note[text=ping] partitioned",
            "t=2 HEAL"
        ])
    );
    assert_eq!(
        described(&ahead),
        strings(&["0 partition [NodeId(1)]", "2 heal", "run 3"])
    );
    assert_eq!(
        described(&at_its_tick),
        strings(&["0 partition [NodeId(1)]", "run 2", "2 heal", "run 3"])
    );
    // Replaying a record's calls in order on a network built the same way gives the same trace.
    let mut again = pinger();
    again.start().unwrap();
    for control in ahead.controls().unwrap() {
        match control {
            Control::Partition(at, side) => again.schedule_partition(*at, side).unwrap(),
            Control::Heal(at) => again.schedule_heal(*at).unwrap(),
            Control::Run(at) => {
                again.run_until(*at, 100).unwrap();
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(lines(&again), lines(&ahead));
}

#[test]
fn a_run_that_stopped_or_a_control_before_the_start_cannot_be_replayed() {
    let mut early = pinger();
    early.schedule_heal(SimTime::at(1)).unwrap();
    early.start().unwrap();
    early.run_until_idle(10).unwrap();
    assert!(matches!(early.controls(), Err(Error::State(_))));
    let mut stopped = pinger();
    stopped.start().unwrap();
    assert!(stopped.run_until_idle(1).is_err());
    assert_eq!(
        stopped.controls().unwrap_err().to_string(),
        "A run stopped early at t=0 (a callback failed or the event budget ran out); its calls do not reproduce it"
    );
    // A run refused for its arguments is not one that stopped.
    let mut refused = pinger();
    refused.start().unwrap();
    refused.run_until(SimTime::at(3), 100).unwrap();
    assert!(refused.run_until(SimTime::at(1), 100).is_err());
    assert!(refused.run_until_idle(0).is_err());
    assert_eq!(described(&refused), strings(&["run 3"]));
    assert_eq!(refused.events(), 3);
}

#[test]
fn events_and_draws_by_domain_are_counted() {
    let mut network = pinger();
    network.start().unwrap();
    // Two starts at t=0 and the delivery at t=2.
    assert_eq!(network.run_until(SimTime::at(1), 100).unwrap(), 2);
    assert_eq!(network.run_until_idle(100).unwrap(), 1);
    assert_eq!(network.events(), 3);
    assert_eq!(described(&network), strings(&["run 2"]));
    assert_eq!(network.stream_draws(), StreamDraws::default());
    let drawn: Rc<RefCell<Vec<i64>>> = Rc::default();
    let shared = Rc::clone(&drawn);
    let mut seeded = SimulatedNetwork::<T>::new(
        Topology::full_mesh(2, 1).unwrap(),
        move |_| {
            let drawn = Rc::clone(&shared);
            Probe::starting(&Log::default(), move |c| {
                drawn.borrow_mut().push(c.draw(10)?);
                if c.self_id() == N2 {
                    let disk = [c.draw_disk(10)?, c.draw_disk(10)?];
                    drawn.borrow_mut().extend(disk);
                    c.send(N1, note("x"))?;
                }
                Ok(())
            })
            .boxed()
        },
        NetworkConditions::new(3, 1, 0, 50, 0).unwrap(),
    );
    seeded.drift_clocks(&[N1]).unwrap();
    seeded.start().unwrap();
    seeded.run_until(SimTime::at(3), 100).unwrap();
    // Link: one jitter draw for the send; node: one each; clock: one for the drifting n1; disk: two at n2.
    assert_eq!(
        seeded.stream_draws(),
        StreamDraws {
            link: 1,
            node: 2,
            clock: 1,
            disk: 2
        }
    );
    assert_eq!(seeded.draws(), 6);
    assert_eq!(drawn.borrow().len(), 4);
}

// ---- TraceFormatTest ----

#[test]
fn every_event_kind_has_one_line() {
    let message = Message::new(7, N1, N2, SimTime::at(3), Rc::new(note("hi"))).unwrap();
    let events: Vec<TraceEvent<T>> = vec![
        TraceEvent::Sent(SimTime::at(3), message.clone()),
        TraceEvent::Delivered(SimTime::at(4), message.clone()),
        TraceEvent::Dropped(SimTime::at(4), message, DropReason::Lost),
        TraceEvent::TimerFired(SimTime::at(5), N2, "election".into()),
        TraceEvent::Observed(SimTime::at(5), N2, Mood("calm".into())),
        TraceEvent::Crashed(SimTime::at(6), N3),
        TraceEvent::Recovered(SimTime::at(7), N3),
        TraceEvent::Partitioned(SimTime::at(8), vec![N1, N2], vec![N3]),
        TraceEvent::Healed(SimTime::at(9)),
        TraceEvent::ClockChanged(SimTime::at(9), N1, 1500),
        TraceEvent::Input(SimTime::at(10), N1, Rc::new(note("cmd")), true),
        TraceEvent::Input(SimTime::at(10), N3, Rc::new(note("cmd")), false),
    ];
    let lines: Vec<String> = events.iter().map(trace_format::line).collect();
    assert_eq!(
        lines,
        strings(&[
            "t=3 SENT #7 n1->n2 Note[text=hi]",
            "t=4 DELIVERED #7 n1->n2 Note[text=hi]",
            "t=4 DROPPED #7 n1->n2 Note[text=hi] lost",
            "t=5 TIMER n2 election",
            "t=5 NOTE n2 Mood[mood=calm]",
            "t=6 CRASH n3",
            "t=7 RECOVER n3",
            "t=8 PARTITION n1,n2 | n3",
            "t=9 HEAL",
            "t=9 CLOCK n1 rate=1500",
            "t=10 INPUT n1 Note[text=cmd]",
            "t=10 INPUT n3 Note[text=cmd] node-down"
        ])
    );
}

#[test]
fn the_header_and_footer_name_the_run() {
    let mut network = pinger();
    network.start().unwrap();
    let events = network.run_until_idle(10).unwrap();
    assert_eq!(
        trace_format::header(
            "ping",
            network.topology(),
            &NetworkConditions::seeded(9, 2, 30).unwrap()
        ),
        "# chronos-trace/4 scenario=ping nodes=2 links=2 rng=splitmix64 seed=9 jitter=2 loss=30"
    );
    assert_eq!(
        trace_format::footer(&network, "idle", events),
        "# idle t=2 events=3 sent=1 delivered=1 dropped=0 timers=0 notes=0 inputs=0 faults=0 draws=0"
    );
}
