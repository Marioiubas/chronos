//! The complete input of a lab run (ADR-0010), the port of Java's `LabScript` and `LabAction`: the setup, the actions
//! in tick order, and the tick the run ends at, in the line-based `chronos-lab/1` format, for example
//!
//! ```text
//! # chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0
//! t=50 partition n1,n2
//! t=120 heal
//! t=150 transfer n3 n4
//! t=200 end
//! ```
//!
//! The header's optional fields come in Java's order (see [`header`]); each refusal is Java's, with its line number.

use super::setup::LabSetup;
use super::text;
use crate::app::options::number;
use crate::consensus::{RaftConfig, ReadMode};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Result};
use crate::network::NetworkConditions;
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA: &str = "chronos-lab/1";
const HEADER_KEYS: [&str; 7] = [
    "nodes",
    "latency",
    "timeout",
    "heartbeat",
    "seed",
    "jitter",
    "loss",
];
const OPTIONAL_KEYS: [&str; 23] = [
    "drift",
    "bandwidth",
    "regions",
    "far",
    "prevote",
    "checkquorum",
    "leasevote",
    "snapshot",
    "chunk",
    "expiry",
    "maxsessions",
    "lease",
    "batchreads",
    "anchor",
    "disk",
    "persist",
    "torn",
    "clients",
    "reads",
    "window",
    "fifo",
    "seen",
    "spares",
];

/// One control a lab user applied at a tick (ADR-0010).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabAction {
    Crash(SimTime, NodeId),
    Recover(SimTime, NodeId),
    /// Separates the side, kept sorted and distinct, from every other node.
    Partition(SimTime, Vec<NodeId>),
    Heal(SimTime),
    /// A client command handed to a node; non-empty text without surrounding whitespace or line breaks.
    Command(SimTime, NodeId, String),
    /// The node is asked to transfer its leadership to the target (ADR-0019).
    Transfer(SimTime, NodeId, NodeId),
    /// The node is asked to transfer its leadership to a target it chooses (ADR-0033): `transfer NODE auto`.
    AutoTransfer(SimTime, NodeId),
    /// `AddServer(server)` handed to the node (ADR-0026).
    AddServer(SimTime, NodeId, NodeId),
    /// `RemoveServer(server)` handed to the node (ADR-0026).
    RemoveServer(SimTime, NodeId, NodeId),
    /// From now on the node's clock runs at the rate in parts per thousand (ADR-0024), 1 to 4000.
    Clock(SimTime, NodeId, i32),
}

impl LabAction {
    pub fn partition(at: SimTime, side: &[NodeId]) -> Result<LabAction> {
        let side: Vec<NodeId> = side
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if side.is_empty() {
            return argument("A partition side must not be empty");
        }
        Ok(LabAction::Partition(at, side))
    }

    pub fn command(at: SimTime, node: NodeId, command: &str) -> Result<LabAction> {
        if command.is_empty()
            || command != text::strip(command)
            || command.contains('\n')
            || command.contains('\r')
        {
            return argument(
                "A command is non-empty text without surrounding whitespace or line breaks",
            );
        }
        Ok(LabAction::Command(at, node, command.to_string()))
    }

    pub fn clock(at: SimTime, node: NodeId, rate: i32) -> Result<LabAction> {
        if !(1..=4000).contains(&rate) {
            return argument(format!(
                "A clock rate is 1 to 4000 per thousand, not {rate}"
            ));
        }
        Ok(LabAction::Clock(at, node, rate))
    }

    pub fn at(&self) -> SimTime {
        match self {
            LabAction::Crash(at, _)
            | LabAction::Recover(at, _)
            | LabAction::Partition(at, _)
            | LabAction::Heal(at)
            | LabAction::Command(at, _, _)
            | LabAction::Transfer(at, _, _)
            | LabAction::AutoTransfer(at, _)
            | LabAction::AddServer(at, _, _)
            | LabAction::RemoveServer(at, _, _)
            | LabAction::Clock(at, _, _) => *at,
        }
    }

    /// The script line for this action, for example `t=50 partition n1,n2`.
    pub fn line(&self) -> String {
        let tick = self.at().ticks();
        match self {
            LabAction::Crash(_, node) => format!("t={tick} crash {node}"),
            LabAction::Recover(_, node) => format!("t={tick} recover {node}"),
            LabAction::Partition(_, side) => {
                let side: Vec<String> = side.iter().map(NodeId::to_string).collect();
                format!("t={tick} partition {}", side.join(","))
            }
            LabAction::Heal(_) => format!("t={tick} heal"),
            LabAction::Command(_, node, command) => format!("t={tick} command {node} {command}"),
            LabAction::Transfer(_, node, target) => format!("t={tick} transfer {node} {target}"),
            LabAction::AutoTransfer(_, node) => format!("t={tick} transfer {node} auto"),
            LabAction::AddServer(_, node, server) => format!("t={tick} add {node} {server}"),
            LabAction::RemoveServer(_, node, server) => format!("t={tick} remove {node} {server}"),
            LabAction::Clock(_, node, rate) => format!("t={tick} clock {node} {rate}"),
        }
    }

    /// The nodes the action names.
    pub fn nodes(&self) -> Vec<NodeId> {
        match self {
            LabAction::Crash(_, node)
            | LabAction::Recover(_, node)
            | LabAction::Command(_, node, _)
            | LabAction::AutoTransfer(_, node)
            | LabAction::Clock(_, node, _) => vec![*node],
            LabAction::Partition(_, side) => side.clone(),
            LabAction::Heal(_) => Vec::new(),
            LabAction::Transfer(_, node, other)
            | LabAction::AddServer(_, node, other)
            | LabAction::RemoveServer(_, node, other) => vec![*node, *other],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LabScript {
    pub setup: LabSetup,
    pub actions: Vec<LabAction>,
    pub end: SimTime,
}

impl LabScript {
    /// Java's compact constructor: the actions in tick order, every node they name known, and the end after them.
    pub fn new(setup: LabSetup, actions: Vec<LabAction>, end: SimTime) -> Result<LabScript> {
        let mut previous = SimTime::ZERO;
        let known = setup.nodes as i64 + setup.spares as i64 + setup.clients as i64;
        for action in &actions {
            if action.at() < previous {
                return argument(format!("Actions must be in tick order: {}", action.line()));
            }
            previous = action.at();
            for node in action.nodes() {
                if node.number() as i64 > known {
                    return argument(format!("Unknown node {node} in: {}", action.line()));
                }
            }
        }
        if end < previous {
            return argument(format!(
                "The end tick {} precedes the last action",
                end.ticks()
            ));
        }
        Ok(LabScript {
            setup,
            actions,
            end,
        })
    }

    /// The fewest servers these actions can run on: the highest member they name, and at least one.
    pub fn minimum_nodes(&self) -> i32 {
        let mut highest = 1;
        for action in &self.actions {
            for node in action.nodes() {
                if node.number() as i64 <= self.setup.nodes as i64 {
                    highest = highest.max(node.number() as i32);
                }
            }
        }
        highest
    }

    /// The script as text: header, one line per action, and the end line, each ending in a newline.
    pub fn format(&self) -> String {
        let mut text = header(&self.setup);
        text.push('\n');
        for action in &self.actions {
            text += &action.line();
            text.push('\n');
        }
        text + &format!("t={} end\n", self.end.ticks())
    }

    /// Reads a script. Blank lines and `#` comment lines after the header are ignored; every other problem is
    /// reported with its line number.
    pub fn parse(source: &str) -> Result<LabScript> {
        let normalized = source.replace("\r\n", "\n");
        let mut setup: Option<LabSetup> = None;
        let mut actions = Vec::new();
        let mut end: Option<SimTime> = None;
        for (i, line) in text::lines(&normalized).into_iter().enumerate() {
            let parsed = (|| -> Result<()> {
                match &setup {
                    None => {
                        if !text::is_blank(line) {
                            setup = Some(parse_header(line)?);
                        }
                    }
                    Some(_) => {
                        if !text::is_blank(line) && !line.starts_with('#') {
                            if end.is_some() {
                                return argument("Nothing may follow the end line");
                            }
                            let parts = text::split_at_most(line, ' ', 2);
                            let at = parse_tick(parts[0])?;
                            let rest = parts.get(1).copied().unwrap_or("");
                            if rest == "end" {
                                end = Some(at);
                            } else {
                                actions.push(parse_action(at, rest)?);
                            }
                        }
                    }
                }
                Ok(())
            })();
            if let Err(error) = parsed {
                return argument(format!("Line {}: {error}", i + 1));
            }
        }
        let Some(setup) = setup else {
            return argument(format!("Missing the {SCHEMA} header"));
        };
        let Some(end) = end else {
            return argument("Missing the end line, for example t=200 end");
        };
        LabScript::new(setup, actions, end)
    }
}

/// The header line of a script with `setup`, as [`LabScript::format`] writes it.
pub fn header(setup: &LabSetup) -> String {
    let config = &setup.config;
    let conditions = &setup.conditions;
    let mut text = format!(
        "# {SCHEMA} nodes={} latency={} timeout={}-{} heartbeat={} seed={} jitter={} loss={}",
        setup.nodes,
        setup.latency,
        config.election_timeout_min,
        config.election_timeout_max,
        config.heartbeat_interval,
        conditions.seed(),
        conditions.max_jitter_ticks(),
        conditions.loss_per_mille()
    );
    let mut field = |on: bool, value: String| {
        if on {
            text.push(' ');
            text += &value;
        }
    };
    field(
        conditions.max_drift_per_mille() > 0,
        format!("drift={}", conditions.max_drift_per_mille()),
    );
    field(
        conditions.bandwidth() > 0,
        format!("bandwidth={}", conditions.bandwidth()),
    );
    field(
        !setup.regions.is_empty(),
        format!("regions={} far={}", setup.regions, setup.far),
    );
    field(config.pre_vote, "prevote=on".into());
    field(config.check_quorum, "checkquorum=on".into());
    field(config.vote_lease, "leasevote=on".into());
    field(
        config.snapshot_threshold > 0,
        format!("snapshot={}", config.snapshot_threshold),
    );
    field(
        config.snapshot_chunk > 0,
        format!("chunk={}", config.snapshot_chunk),
    );
    field(
        config.session_timeout > 0,
        format!("expiry={}", config.session_timeout),
    );
    field(
        config.max_sessions > 0,
        format!("maxsessions={}", config.max_sessions),
    );
    field(
        config.lease_bound > 0,
        format!("lease={}", config.lease_bound),
    );
    field(config.batch_reads, "batchreads=on".into());
    field(config.snapshot_anchor, "anchor=on".into());
    field(config.disk_delay > 0, format!("disk={}", config.disk_delay));
    field(config.persist_later, "persist=later".into());
    field(config.torn_writes, "torn=on".into());
    field(setup.clients > 0, format!("clients={}", setup.clients));
    field(
        setup.reads != ReadMode::ReadIndex,
        format!("reads={}", setup.reads.label()),
    );
    field(setup.window > 1, format!("window={}", setup.window));
    field(setup.fifo, "fifo=on".into());
    field(setup.seen, "seen=on".into());
    field(setup.spares > 0, format!("spares={}", setup.spares));
    text
}

/// Reads a header line as [`LabScript::parse`] does, with Java's checks in Java's order.
pub fn parse_header(line: &str) -> Result<LabSetup> {
    let tokens = text::split_trimmed(line, ' ');
    if tokens.len() < 2 || tokens[0] != "#" || tokens[1] != SCHEMA {
        return argument(format!("Expected a header starting with # {SCHEMA}"));
    }
    let mut values: BTreeMap<&str, &str> = BTreeMap::new();
    for token in &tokens[2..] {
        let pair = text::split_at_most(token, '=', 2);
        let known =
            pair.len() == 2 && (HEADER_KEYS.contains(&pair[0]) || OPTIONAL_KEYS.contains(&pair[0]));
        if !known || values.insert(pair[0], pair[1]).is_some() {
            return argument(format!("Unexpected or repeated header field {token}"));
        }
    }
    let pre_vote = is_on("prevote", values.remove("prevote"))?;
    let check_quorum = is_on("checkquorum", values.remove("checkquorum"))?;
    let vote_lease = is_on("leasevote", values.remove("leasevote"))?;
    let snapshot = values.remove("snapshot");
    let expiry = values.remove("expiry");
    let max_sessions = values.remove("maxsessions");
    let lease = values.remove("lease");
    let batch_reads = is_on("batchreads", values.remove("batchreads"))?;
    let clients = values.remove("clients");
    let reads = values.remove("reads");
    let window = values.remove("window");
    let fifo = is_on("fifo", values.remove("fifo"))?;
    let seen = is_on("seen", values.remove("seen"))?;
    let spares = values.remove("spares");
    let drift = values.remove("drift");
    let bandwidth = values.remove("bandwidth");
    let chunk = values.remove("chunk");
    let anchor = is_on("anchor", values.remove("anchor"))?;
    let disk = values.remove("disk");
    let persist = values.remove("persist");
    let tears = values.remove("torn");
    let torn = is_on("torn", tears)?;
    let later = match persist.unwrap_or("first") {
        "first" => false,
        "later" => true,
        other => {
            return argument(format!(
                "Expected persist=first or persist=later but got {other}"
            ))
        }
    };
    if persist.is_some() || tears.is_some() {
        let no_disk = match disk {
            None => true,
            Some(disk) => number::<i32>(disk)? == 0,
        };
        if no_disk {
            // ADR-0038: as in cluster lines and on the command line, the rule and the tears need a disk.
            return argument("persist= and torn= follow disk=TICKS of at least 1 (ADR-0038)");
        }
    }
    let regions = values.remove("regions");
    let far = values.remove("far");
    if regions.is_none() != far.is_none() || regions == Some("") {
        return argument("Expected regions=LETTERS and far=TICKS together");
    }
    if values.len() != HEADER_KEYS.len() {
        return argument(format!("The header needs {}", HEADER_KEYS.join(", ")));
    }
    let timeout = text::split_at_most(values["timeout"], '-', 2);
    if timeout.len() != 2 {
        return argument("Expected timeout=MIN-MAX");
    }
    // Java builds the configuration step by step, each step checked, each number read just before its step.
    let mut config = RaftConfig::new(
        number(timeout[0])?,
        number(timeout[1])?,
        number(values["heartbeat"])?,
    )?;
    config = RaftConfig { pre_vote, ..config }.checked()?;
    config = RaftConfig {
        check_quorum,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        vote_lease,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        snapshot_threshold: optional(snapshot, 0)?,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        session_timeout: optional(expiry, 0)?,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        max_sessions: optional(max_sessions, 0)?,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        lease_bound: optional(lease, 0)?,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        batch_reads,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        snapshot_chunk: optional(chunk, 0)?,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        snapshot_anchor: anchor,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        disk_delay: optional(disk, 0)?,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        persist_later: later,
        ..config
    }
    .checked()?;
    config = RaftConfig {
        torn_writes: torn,
        ..config
    }
    .checked()?;
    let conditions = NetworkConditions::new(
        number(values["seed"])?,
        number(values["jitter"])?,
        number(values["loss"])?,
        optional(drift, 0)?,
        optional(bandwidth, 0)?,
    )?;
    let latency: i64 = number(values["latency"])?;
    let nodes: i32 = number(values["nodes"])?;
    let clients: i32 = optional(clients, 0)?;
    let reads = match reads {
        None => ReadMode::ReadIndex,
        Some(reads) => ReadMode::parse(reads)?,
    };
    let window: i32 = optional(window, 1)?;
    let spares: i32 = optional(spares, 0)?;
    let far: i64 = optional(far, latency)?;
    LabSetup {
        nodes,
        latency,
        config,
        conditions,
        clients,
        reads,
        window,
        spares,
        fifo,
        regions: regions.unwrap_or("").to_string(),
        far,
        seen,
    }
    .checked()
}

/// An optional number, or its default when the field is missing.
fn optional<T: std::str::FromStr>(value: Option<&str>, default: T) -> Result<T> {
    match value {
        None => Ok(default),
        Some(value) => number(value),
    }
}

/// An optional field's value: missing or `off` is false, `on` is true.
fn is_on(key: &str, value: Option<&str>) -> Result<bool> {
    match value.unwrap_or("off") {
        "on" => Ok(true),
        "off" => Ok(false),
        other => argument(format!("Expected {key}=on or {key}=off but got {other}")),
    }
}

fn parse_tick(token: &str) -> Result<SimTime> {
    let Some(ticks) = token.strip_prefix("t=") else {
        return argument(format!("Expected t=TICK but got {token}"));
    };
    SimTime::new(number(ticks)?)
}

fn parse_action(at: SimTime, rest: &str) -> Result<LabAction> {
    let words = text::split_at_most(rest, ' ', 2);
    let argument_text = words.get(1).copied().unwrap_or("");
    match words[0] {
        "crash" => Ok(LabAction::Crash(at, parse_node(argument_text)?)),
        "recover" => Ok(LabAction::Recover(at, parse_node(argument_text)?)),
        "heal" => {
            if !argument_text.is_empty() {
                return argument("heal takes no argument");
            }
            Ok(LabAction::Heal(at))
        }
        "partition" => {
            let mut side = Vec::new();
            for node in text::split_all(argument_text, ',') {
                side.push(parse_node(node)?);
            }
            LabAction::partition(at, &side)
        }
        "command" => {
            let target = text::split_at_most(argument_text, ' ', 2);
            if target.len() != 2 {
                return argument("Expected command NODE TEXT");
            }
            LabAction::command(at, parse_node(target[0])?, target[1])
        }
        "transfer" => {
            let pair = text::split_all(argument_text, ' ');
            if pair.len() != 2 {
                return argument("Expected transfer NODE TARGET");
            }
            if pair[1] == "auto" {
                Ok(LabAction::AutoTransfer(at, parse_node(pair[0])?))
            } else {
                Ok(LabAction::Transfer(
                    at,
                    parse_node(pair[0])?,
                    parse_node(pair[1])?,
                ))
            }
        }
        verb @ ("add" | "remove") => {
            let pair = text::split_all(argument_text, ' ');
            if pair.len() != 2 {
                return argument(format!("Expected {verb} NODE SERVER"));
            }
            let (node, server) = (parse_node(pair[0])?, parse_node(pair[1])?);
            Ok(if verb == "add" {
                LabAction::AddServer(at, node, server)
            } else {
                LabAction::RemoveServer(at, node, server)
            })
        }
        "clock" => {
            let pair = text::split_all(argument_text, ' ');
            if pair.len() != 2 {
                return argument("Expected clock NODE RATE");
            }
            let node = parse_node(pair[0])?;
            LabAction::clock(at, node, number(pair[1])?)
        }
        other => argument(format!("Unknown action {other}")),
    }
}

/// A node like `n3`: `n`, then a digit 1 to 9, then digits.
pub(crate) fn parse_node(token: &str) -> Result<NodeId> {
    let digits = token.strip_prefix('n').unwrap_or("");
    let valid = token.starts_with('n')
        && digits.starts_with(|c: char| ('1'..='9').contains(&c))
        && digits.chars().all(|c| c.is_ascii_digit());
    if !valid {
        return argument(format!("Expected a node like n3 but got '{token}'"));
    }
    NodeId::new(number::<i32>(digits)? as i64)
}

#[cfg(test)]
mod tests {
    //! Ported from Java's `LabScriptTest`, through the text format.
    use super::*;
    use crate::error::Error;

    const HEADER: &str =
        "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0";

    fn round_trip(text: &str) {
        let script = LabScript::parse(text).unwrap();
        assert_eq!(text, script.format());
        assert_eq!(script, LabScript::parse(&script.format()).unwrap());
    }

    fn rejected(fragment: &str, text: &str) {
        match LabScript::parse(text) {
            Err(Error::Argument(message)) => {
                assert!(message.contains(fragment), "{message:?} lacks {fragment:?}")
            }
            other => panic!("expected a rejection containing {fragment:?}, got {other:?}"),
        }
    }

    #[test]
    fn formats_and_parses_every_action() {
        let n = |v| NodeId::new(v).unwrap();
        let t = |v| SimTime::new(v).unwrap();
        let script = LabScript::parse(&format!("{HEADER}\nt=200 end")).unwrap();
        let actions = vec![
            LabAction::command(t(40), n(1), "x=1").unwrap(),
            LabAction::partition(t(50), &[n(2), n(1), n(2)]).unwrap(),
            LabAction::command(t(55), n(1), "set key to two words").unwrap(),
            LabAction::Crash(t(110), n(5)),
            LabAction::Heal(t(120)),
            LabAction::Recover(t(120), n(5)),
            LabAction::Transfer(t(150), n(3), n(4)),
            LabAction::clock(t(160), n(2), 250).unwrap(),
        ];
        let script = LabScript::new(script.setup, actions, t(200)).unwrap();
        let text = script.format();
        assert_eq!(
            format!(
                "{HEADER}\nt=40 command n1 x=1\nt=50 partition n1,n2\nt=55 command n1 set key to two words\n\
                 t=110 crash n5\nt=120 heal\nt=120 recover n5\nt=150 transfer n3 n4\nt=160 clock n2 250\nt=200 end\n"
            ),
            text
        );
        assert_eq!(script, LabScript::parse(&text).unwrap());
        round_trip(&format!("{HEADER} prevote=on lease=1200\nt=10 end\n"));
    }

    #[test]
    fn header_carries_the_whole_setup() {
        let base =
            "# chronos-lab/1 nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150";
        round_trip(&format!("{base}\nt=9 end\n"));
        let setup = LabScript::parse(&format!("{base}\nt=9 end")).unwrap().setup;
        assert_eq!(
            setup,
            LabScript::parse(
                "# chronos-lab/1 loss=150 jitter=2 seed=7 heartbeat=10 timeout=30-45 latency=4 nodes=3\nt=9 end"
            )
            .unwrap()
            .setup
        );
        for optional in [
            " prevote=on",
            " checkquorum=on",
            " prevote=on checkquorum=on",
            " prevote=on snapshot=16",
            " checkquorum=on leasevote=on snapshot=4",
            " leasevote=on lease=1100 batchreads=on clients=2",
            " batchreads=on",
            " clients=2 window=4 fifo=on spares=1",
            " clients=2 window=4 spares=1",
        ] {
            round_trip(&format!("{base}{optional}\nt=9 end\n"));
        }
        // "off" and 0 are read too and mean the default.
        for off in [
            "prevote=off",
            "checkquorum=off",
            "snapshot=0",
            "leasevote=off",
            "batchreads=off",
        ] {
            let parsed = LabScript::parse(&format!(
                "# chronos-lab/1 {off} nodes=3 latency=4 timeout=30-45 heartbeat=10 seed=7 jitter=2 loss=150\nt=9 end"
            ))
            .unwrap();
            assert_eq!(setup, parsed.setup, "{off}");
        }
        let compacting =
            LabScript::parse(&format!("{base} prevote=on snapshot=16\nt=9 end")).unwrap();
        assert_eq!(16, compacting.setup.config.snapshot_threshold);
        assert!(
            LabScript::parse(&format!("{base} checkquorum=on leasevote=on\nt=9 end"))
                .unwrap()
                .setup
                .config
                .vote_lease
        );
        assert!(
            LabScript::parse(&format!("{base} batchreads=on\nt=9 end"))
                .unwrap()
                .setup
                .config
                .batch_reads
        );
        let ordered = LabScript::parse(&format!(
            "{base} clients=2 window=4 fifo=on spares=1\nt=9 end"
        ))
        .unwrap();
        assert!(ordered.setup.fifo);
        assert_eq!(
            LabScript::parse(&format!("{base} clients=2 window=4 spares=1\nt=9 end"))
                .unwrap()
                .setup,
            LabScript::parse(&format!(
                "{base} clients=2 window=4 fifo=off spares=1\nt=9 end"
            ))
            .unwrap()
            .setup
        );
        rejected(
            "Line 1: Expected prevote=on or prevote=off but got yes",
            &format!("{HEADER} prevote=yes\nt=1 end"),
        );
        rejected(
            "Line 1: Unexpected or repeated header field prevote=on",
            &format!("{HEADER} prevote=off prevote=on\nt=1 end"),
        );
        rejected(
            "Line 1: The header needs",
            "# chronos-lab/1 prevote=on\nt=1 end",
        );
        rejected(
            "Line 1: Expected checkquorum=on or checkquorum=off but got 1",
            &format!("{HEADER} checkquorum=1\nt=1 end"),
        );
        rejected(
            "Line 1: The snapshot threshold is 0 (never) or a number of entries",
            &format!("{HEADER} snapshot=-1\nt=1 end"),
        );
        rejected(
            "Line 1: For input string",
            &format!("{HEADER} snapshot=many\nt=1 end"),
        );
        rejected(
            "Line 1: Unexpected or repeated header field snapshot=2",
            &format!("{HEADER} snapshot=1 snapshot=2\nt=1 end"),
        );
        rejected(
            "Line 1: Expected leasevote=on or leasevote=off but got yes",
            &format!("{HEADER} leasevote=yes\nt=1 end"),
        );
        rejected(
            "Line 1: Expected batchreads=on or batchreads=off but got maybe",
            &format!("{HEADER} batchreads=maybe\nt=1 end"),
        );
        rejected(
            "Line 1: FIFO order needs clients (ADR-0028)",
            &format!("{HEADER} fifo=on\nt=1 end"),
        );
        rejected(
            "Line 1: Expected fifo=on or fifo=off but got yes",
            &format!("{HEADER} clients=1 fifo=yes\nt=1 end"),
        );
        rejected(
            "Line 1: Unexpected or repeated header field fifo=on",
            &format!("{HEADER} clients=1 fifo=on fifo=on\nt=1 end"),
        );
    }

    #[test]
    fn a_drift_is_written_after_the_loss_only_when_set() {
        round_trip(&format!("{HEADER} drift=300\nt=9 end\n"));
        let drifting = LabScript::parse(&format!("{HEADER} drift=300\nt=9 end")).unwrap();
        assert_eq!(300, drifting.setup.conditions.max_drift_per_mille());
        round_trip(&format!(
            "{HEADER} drift=300 leasevote=on lease=1100\nt=9 end\n"
        ));
        assert_eq!(
            LabScript::parse(&format!("{HEADER}\nt=9 end"))
                .unwrap()
                .setup,
            LabScript::parse(&format!("{HEADER} drift=0\nt=9 end"))
                .unwrap()
                .setup
        );
        rejected(
            "Line 1: Clock drift must be within 0..999 per mille, not 1000",
            &format!("{HEADER} drift=1000\nt=1 end"),
        );
        rejected(
            "Line 1: Unexpected or repeated header field drift=2",
            &format!("{HEADER} drift=1 drift=2\nt=1 end"),
        );
    }

    #[test]
    fn ignores_blank_and_comment_lines() {
        let parsed = LabScript::parse(&format!(
            "\n{HEADER}\r\n\r\n# a comment\r\nt=3 heal\r\n\r\nt=4 end\r\n"
        ))
        .unwrap();
        assert_eq!(
            vec![LabAction::Heal(SimTime::new(3).unwrap())],
            parsed.actions
        );
        assert_eq!(SimTime::new(4).unwrap(), parsed.end);
    }

    #[test]
    fn rejects_malformed_scripts_with_line_numbers() {
        rejected("Missing the chronos-lab/1 header", "");
        rejected(
            "Line 1: Expected a header",
            "# chronos-lab/2 nodes=5\nt=1 end",
        );
        rejected(
            "Line 1: The header needs",
            "# chronos-lab/1 nodes=5\nt=1 end",
        );
        rejected(
            "Line 1: Unexpected or repeated header field nodes=5",
            &format!("{HEADER} nodes=5\nt=1 end"),
        );
        rejected(
            "Line 1: Unexpected or repeated header field speed=3",
            &format!("{}\nt=1 end", HEADER.replace("loss=0", "speed=3")),
        );
        rejected(
            "Line 1: Expected timeout=MIN-MAX",
            &format!("{}\nt=1 end", HEADER.replace("20-40", "20")),
        );
        rejected("Missing the end line", &format!("{HEADER}\nt=1 heal"));
        for (fragment, line) in [
            ("Line 2: Expected t=TICK", "5 heal"),
            ("Line 2: Unknown action explode", "t=5 explode n1"),
            (
                "Line 2: Expected a node like n3 but got 'x3'",
                "t=5 crash x3",
            ),
            ("Line 2: Expected clock NODE RATE", "t=5 clock n1"),
            (
                "Line 2: A clock rate is 1 to 4000 per thousand, not 0",
                "t=5 clock n1 0",
            ),
            (
                "Line 2: Expected a node like n3 but got 'n0'",
                "t=5 crash n0",
            ),
            (
                "Line 2: Expected a node like n3 but got ''",
                "t=5 partition n1,",
            ),
            ("Line 2: heal takes no argument", "t=5 heal n1"),
            ("Line 2: Expected command NODE TEXT", "t=5 command n1"),
            ("Line 2: A command is non-empty text", "t=5 command n1 x=1 "),
            ("Line 2: Expected transfer NODE TARGET", "t=5 transfer n1"),
            (
                "Line 2: Expected transfer NODE TARGET",
                "t=5 transfer n1 n2 n3",
            ),
            (
                "Line 2: Expected a node like n3 but got 'x2'",
                "t=5 transfer n1 x2",
            ),
            ("Line 2: ", "t=-1 heal"),
        ] {
            rejected(fragment, &format!("{HEADER}\n{line}\nt=6 end"));
        }
        rejected(
            "Line 1: A lease needs the vote lease or PreVote",
            &format!("{HEADER} lease=1100\nt=6 end"),
        );
        rejected(
            "Line 3: Nothing may follow the end line",
            &format!("{HEADER}\nt=5 end\nt=6 heal"),
        );
    }

    #[test]
    fn rejects_inconsistent_scripts() {
        rejected(
            "Actions must be in tick order: t=4 heal",
            &format!("{HEADER}\nt=5 heal\nt=4 heal\nt=6 end"),
        );
        rejected(
            "The end tick 4 precedes the last action",
            &format!("{HEADER}\nt=5 heal\nt=4 end"),
        );
        rejected(
            "Unknown node n6 in: t=5 crash n6",
            &format!("{HEADER}\nt=5 crash n6\nt=6 end"),
        );
        let minimum = |body: &str| {
            LabScript::parse(&format!("{HEADER}\n{body}"))
                .unwrap()
                .minimum_nodes()
        };
        assert_eq!(1, minimum("t=5 heal\nt=6 end"));
        assert_eq!(4, minimum("t=5 partition n1,n4\nt=6 crash n2\nt=7 end"));
        assert_eq!(5, minimum("t=5 command n5 x=1\nt=6 recover n3\nt=7 end"));
        assert_eq!(3, minimum("t=5 recover n3\nt=7 end"));
        assert_eq!(4, minimum("t=5 transfer n1 n4\nt=7 end"));
        assert_eq!(4, minimum("t=5 transfer n4 n2\nt=7 end"));
        rejected(
            "Unknown node n6 in: t=5 transfer n1 n6",
            &format!("{HEADER}\nt=5 transfer n1 n6\nt=6 end"),
        );
        let automatic =
            LabScript::parse(&format!("{HEADER}\nt=5 transfer n3 auto\nt=7 end")).unwrap();
        assert_eq!(
            vec![LabAction::AutoTransfer(
                SimTime::new(5).unwrap(),
                NodeId::new(3).unwrap()
            )],
            automatic.actions
        );
        assert_eq!(3, automatic.minimum_nodes());
        assert_eq!(
            format!("{HEADER}\nt=5 transfer n3 auto\nt=7 end\n"),
            automatic.format()
        );
        rejected(
            "Line 2: Expected transfer NODE TARGET",
            &format!("{HEADER}\nt=5 transfer n1 auto n2\nt=6 end"),
        );
        rejected(
            "Line 2: Expected a node like n3 but got 'auto'",
            &format!("{HEADER}\nt=5 transfer auto n1\nt=6 end"),
        );
        assert!(LabAction::partition(SimTime::ZERO, &[]).is_err());
        assert!(LabAction::command(SimTime::ZERO, NodeId::new(1).unwrap(), " x").is_err());
        assert!(LabAction::command(SimTime::ZERO, NodeId::new(1).unwrap(), "a\nb").is_err());
        let mut setup = LabScript::parse(&format!("{HEADER}\nt=1 end"))
            .unwrap()
            .setup;
        setup.nodes = 0;
        assert!(setup.clone().checked().is_err());
        setup.nodes = 5;
        setup.latency = 0;
        assert!(setup.checked().is_err());
    }
}
