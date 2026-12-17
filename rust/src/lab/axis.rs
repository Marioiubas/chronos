//! A lab run's history on a time axis (ADR-0037), the port of Java's `TimeAxis`: derived from the trace and the
//! recorded actions only, like the experiment timeline (ADR-0014). For every server, the spans of ticks at whose end it
//! had the same status and term; the partitions (cuts); the actions; and a mark for each trace note of a closed list
//! of kinds. Every value is what the laboratory's view would have shown at the end of that tick.

use super::script::LabAction;
use super::session::LabSession;
use super::setup::LabSetup;
use super::view::{answer_text, Status};
use crate::consensus::{MembershipChange, RaftNote, Role};
use crate::core::NodeId;
use crate::error::{argument, Result};
use crate::network::{trace_format, Protocol, TraceEvent};
use std::collections::BTreeMap;

/// The first line of [`TimeAxis::format`].
pub const SCHEMA: &str = "chronos-axis/1";

/// Ticks `from` to `to`, both included, at whose end a server had this status and term.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub from: i64,
    pub to: i64,
    pub status: Status,
    pub term: i64,
}

impl Span {
    /// For example `L1 27-126`: the status's letter, the term, and the ticks.
    pub fn text(&self) -> String {
        format!(
            "{}{} {}-{}",
            self.status.letter(),
            self.term,
            self.from,
            self.to
        )
    }
}

/// One row of the axis: a server with its spans and its region letter (empty without regions), or a client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lane {
    pub node: NodeId,
    pub server: bool,
    pub region: String,
    pub spans: Vec<Span>,
}

impl Lane {
    /// The lane's name: the node, then its region when it has one, for example `n2 b`.
    pub fn label(&self) -> String {
        if self.region.is_empty() {
            self.node.to_string()
        } else {
            format!("{} {}", self.node, self.region)
        }
    }
}

/// A partition: from `from` to `to`, both included, `side` could not reach the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cut {
    pub from: i64,
    pub to: i64,
    pub side: Vec<NodeId>,
}

/// What a mark records; every other trace note makes none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Transfer,
    Membership,
    Snapshot,
    Held,
    Refused,
    Done,
    Abandoned,
    Session,
    Disk,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Transfer => "transfer",
            Kind::Membership => "membership",
            Kind::Snapshot => "snapshot",
            Kind::Held => "held",
            Kind::Refused => "refused",
            Kind::Done => "done",
            Kind::Abandoned => "abandoned",
            Kind::Session => "session",
            Kind::Disk => "disk",
        }
    }
}

/// A trace note at the end of `tick`, on the lane of the node that noted it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub tick: i64,
    pub node: NodeId,
    pub kind: Kind,
    pub text: String,
}

impl Mark {
    /// The kind's word and the text, for example `transfer to n2` or `refused x=1`.
    pub fn describe(&self) -> String {
        format!("{} {}", self.kind.word(), self.text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeAxis {
    pub end: i64,
    pub lanes: Vec<Lane>,
    pub cuts: Vec<Cut>,
    pub actions: Vec<LabAction>,
    pub marks: Vec<Mark>,
}

impl TimeAxis {
    /// The axis of a session's run so far, from tick 0 to its current tick.
    pub fn of_session(session: &LabSession) -> Result<TimeAxis> {
        TimeAxis::of(
            session.setup(),
            session.cluster().network().trace(),
            session.actions(),
            session.now().ticks() as i64,
        )
    }

    /// The axis of a run of `setup` whose trace and actions end no later than `end`. Fails on a trace out of time
    /// order, an event after `end`, or a note of a node the setup does not have.
    pub fn of<P: Protocol<Note = RaftNote>>(
        setup: &LabSetup,
        trace: &[TraceEvent<P>],
        actions: &[LabAction],
        end: i64,
    ) -> Result<TimeAxis> {
        if end < 0 {
            return argument("An axis ends at a tick >= 0");
        }
        let mut builder = Builder::new(setup);
        let mut tick = 0;
        for event in trace {
            let at = event.time().ticks() as i64;
            if at < tick || at > end {
                return argument(format!(
                    "The trace is not in time order up to t={end} at {}",
                    trace_format::line(event)
                ));
            }
            if at > tick {
                builder.end_of_tick(tick);
                tick = at;
            }
            builder.apply(event)?;
        }
        builder.end_of_tick(tick);
        for action in actions {
            if action.at().ticks() as i64 > end {
                return argument(format!("An action after t={end}: {}", action.line()));
            }
        }
        Ok(builder.finish(end, actions))
    }

    /// The lane of `node`.
    pub fn lane(&self, node: NodeId) -> Result<&Lane> {
        match self.lanes.iter().find(|lane| lane.node == node) {
            Some(lane) => Ok(lane),
            None => argument(format!("No lane for {node}")),
        }
    }

    /// The span of a server's lane that holds `tick`.
    pub fn span(&self, server: NodeId, tick: i64) -> Result<&Span> {
        self.require_tick(tick)?;
        match self
            .lane(server)?
            .spans
            .iter()
            .find(|span| span.from <= tick && tick <= span.to)
        {
            Some(span) => Ok(span),
            None => argument(format!("{server} is a client, which has no status")),
        }
    }

    /// A server's status at the end of `tick`.
    pub fn status(&self, server: NodeId, tick: i64) -> Result<Status> {
        Ok(self.span(server, tick)?.status)
    }

    /// A server's term at the end of `tick`; a crashed server keeps the term it had.
    pub fn term(&self, server: NodeId, tick: i64) -> Result<i64> {
        Ok(self.span(server, tick)?.term)
    }

    /// The leader at the end of `tick` by the laboratory's rule: the up server leading the highest term, the first
    /// in node order on a tie.
    pub fn leader(&self, tick: i64) -> Result<Option<NodeId>> {
        let mut best = None;
        let mut best_term = -1;
        for lane in self.lanes.iter().filter(|lane| lane.server) {
            let span = self.span(lane.node, tick)?;
            if span.status == Status::Leader && span.term > best_term {
                best = Some(lane.node);
                best_term = span.term;
            }
        }
        Ok(best)
    }

    /// The side cut off at the end of `tick`, empty while the network is whole.
    pub fn side(&self, tick: i64) -> Result<Vec<NodeId>> {
        self.require_tick(tick)?;
        Ok(self
            .cuts
            .iter()
            .find(|cut| cut.from <= tick && tick <= cut.to)
            .map(|cut| cut.side.clone())
            .unwrap_or_default())
    }

    /// One line about `tick`, for the window's readout, for example
    /// `t=115  leader n1 term 1  down n5  cut n1,n2  crash n5  n1: transfer to n2`.
    pub fn describe(&self, tick: i64) -> Result<String> {
        self.require_tick(tick)?;
        let mut text = format!("t={tick}");
        match self.leader(tick)? {
            Some(node) => text += &format!("  leader {node} term {}", self.term(node, tick)?),
            None => text += "  no leader",
        }
        let mut down = Vec::new();
        for lane in self.lanes.iter().filter(|lane| lane.server) {
            if self.status(lane.node, tick)? == Status::Down {
                down.push(lane.node.to_string());
            }
        }
        if !down.is_empty() {
            text += &format!("  down {}", down.join(","));
        }
        let side = self.side(tick)?;
        if !side.is_empty() {
            text += &format!("  cut {}", names(&side));
        }
        for action in self
            .actions
            .iter()
            .filter(|a| a.at().ticks() as i64 == tick)
        {
            text += &format!("  {}", command(action));
        }
        for mark in self.marks.iter().filter(|mark| mark.tick == tick) {
            text += &format!("  {}: {}", mark.node, mark.describe());
        }
        Ok(text)
    }

    /// The axis as text, the `axis` command's output: a header, one line per lane, one per cut, one per action, and
    /// one per mark.
    pub fn format(&self) -> String {
        let servers = self.lanes.iter().filter(|lane| lane.server).count();
        let mut text = format!(
            "# {SCHEMA} end={} servers={servers} clients={}\n",
            self.end,
            self.lanes.len() - servers
        );
        for lane in &self.lanes {
            if lane.region.is_empty() {
                text += &lane.node.to_string();
            } else {
                text += &format!("{}@{}", lane.node, lane.region);
            }
            if lane.server {
                for span in &lane.spans {
                    text += &format!(" {}", span.text());
                }
            } else {
                text += " client";
            }
            text.push('\n');
        }
        for cut in &self.cuts {
            text += &format!("cut {} {}-{}\n", names(&cut.side), cut.from, cut.to);
        }
        for action in &self.actions {
            text += &format!("action {}\n", action.line());
        }
        for mark in &self.marks {
            text += &format!("mark t={} {} {}\n", mark.tick, mark.node, mark.describe());
        }
        text
    }

    fn require_tick(&self, tick: i64) -> Result<()> {
        if tick < 0 || tick > self.end {
            return argument(format!("Tick {tick} is outside 0..{}", self.end));
        }
        Ok(())
    }
}

/// An action's line without its tick, for example `crash n5`.
pub fn command(action: &LabAction) -> String {
    let line = action.line();
    line[line.find(' ').map_or(0, |space| space + 1)..].to_string()
}

fn names(nodes: &[NodeId]) -> String {
    nodes
        .iter()
        .map(NodeId::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn change(change: &MembershipChange) -> String {
    match change {
        MembershipChange::AddServer(server) => format!("add {server}"),
        MembershipChange::RemoveServer(server) => format!("remove {server}"),
        MembershipChange::JointChange(target) => {
            format!(
                "joint {}",
                names(&target.members().into_iter().collect::<Vec<_>>())
            )
        }
    }
}

/// The mark a trace note makes, if its kind is one the axis shows.
pub fn mark_of(tick: i64, node: NodeId, note: &RaftNote) -> Option<Mark> {
    let (kind, text) = match note {
        RaftNote::TransferStarted { target, .. } => (Kind::Transfer, format!("to {target}")),
        RaftNote::TransferAborted { target, .. } => {
            (Kind::Transfer, format!("to {target} aborted"))
        }
        RaftNote::TransferRejected { target, reason } => {
            (Kind::Refused, format!("transfer to {target} ({reason})"))
        }
        RaftNote::AutoTransferRejected { reason } => {
            (Kind::Refused, format!("transfer (auto) ({reason})"))
        }
        RaftNote::MembershipChangeStarted { change: c, .. } => (Kind::Membership, change(c)),
        RaftNote::MembershipChangeCommitted {
            change: c, index, ..
        } => (
            Kind::Membership,
            format!("{} committed at {index}", change(c)),
        ),
        RaftNote::MembershipChangeAborted {
            change: c, reason, ..
        } => (
            Kind::Membership,
            format!("{} aborted ({reason})", change(c)),
        ),
        RaftNote::MembershipChangeRejected { change: c, reason } => {
            (Kind::Refused, format!("{} ({reason})", change(c)))
        }
        RaftNote::SnapshotTaken { index, .. } => (Kind::Snapshot, format!("taken at {index}")),
        RaftNote::SnapshotInstalled { index, .. } => {
            (Kind::Snapshot, format!("installed at {index}"))
        }
        RaftNote::RequestHeld(request) => (
            Kind::Held,
            format!("{}#{}", request.client(), request.sequence()),
        ),
        RaftNote::QueryHeld {
            client,
            sequence,
            seen,
            ..
        } => (Kind::Held, format!("read {client}#{sequence} until {seen}")),
        RaftNote::CommandRejected { command, .. } => (Kind::Refused, command.clone()),
        RaftNote::CommandCompleted { command, .. } => (Kind::Done, command.clone()),
        RaftNote::QueryAnswered(answered) => (
            Kind::Done,
            format!("?{} = {}", answered.key, answer_text(answered)),
        ),
        RaftNote::CommandAbandoned { command } => (Kind::Abandoned, command.clone()),
        RaftNote::SessionOpened { session, .. } => (Kind::Session, format!("{session} opened")),
        RaftNote::SessionLost { session } => (Kind::Session, format!("{session} lost")),
        RaftNote::DiskRestored { kept, lost, .. } => (
            Kind::Disk,
            format!("{lost} of {} unsynced writes lost", kept + lost),
        ),
        RaftNote::Halted(reason) => (Kind::Disk, format!("halted: {reason}")),
        _ => return None,
    };
    Some(Mark {
        tick,
        node,
        kind,
        text,
    })
}

/// What the trace has shown about one server, and its spans so far.
struct ServerState {
    role: Role,
    term: i64,
    up: bool,
    spans: Vec<Span>,
    open_status: Status,
    open_term: i64,
    open_from: i64,
}

impl ServerState {
    fn status(&self) -> Status {
        Status::of(self.role, !self.up)
    }
}

/// The replay: each server's state and open span, the cut, and the marks so far.
struct Builder<'a> {
    setup: &'a LabSetup,
    servers: BTreeMap<NodeId, ServerState>,
    clients: Vec<NodeId>,
    marks: Vec<Mark>,
    cuts: Vec<Cut>,
    side: Vec<NodeId>,
    open_side: Vec<NodeId>,
    open_cut_from: i64,
}

impl<'a> Builder<'a> {
    fn new(setup: &'a LabSetup) -> Builder<'a> {
        let servers = setup
            .servers()
            .into_iter()
            .map(|server| {
                (
                    server,
                    ServerState {
                        role: Role::Follower,
                        term: 0,
                        up: true,
                        spans: Vec::new(),
                        open_status: Status::Follower,
                        open_term: 0,
                        open_from: 0,
                    },
                )
            })
            .collect();
        Builder {
            setup,
            servers,
            clients: setup.client_nodes(),
            marks: Vec::new(),
            cuts: Vec::new(),
            side: Vec::new(),
            open_side: Vec::new(),
            open_cut_from: 0,
        }
    }

    fn apply<P: Protocol<Note = RaftNote>>(&mut self, event: &TraceEvent<P>) -> Result<()> {
        match event {
            TraceEvent::Observed(time, node, note) => {
                if let RaftNote::State(state) = note {
                    let server = self.server(*node)?;
                    server.role = state.role;
                    server.term = state.term;
                } else {
                    if !self.servers.contains_key(node) && !self.clients.contains(node) {
                        return argument(format!("A note of {node}, which this lab does not have"));
                    }
                    if let Some(mark) = mark_of(time.ticks() as i64, *node, note) {
                        self.marks.push(mark);
                    }
                }
            }
            TraceEvent::Crashed(_, node) => self.server(*node)?.up = false,
            TraceEvent::Recovered(_, node) => self.server(*node)?.up = true,
            TraceEvent::Partitioned(_, side, _) => self.side = side.clone(),
            TraceEvent::Healed(_) => self.side = Vec::new(),
            _ => {}
        }
        Ok(())
    }

    /// Closes a span wherever a server's status or term at the end of `tick` differs from its open span.
    fn end_of_tick(&mut self, tick: i64) {
        for server in self.servers.values_mut() {
            let status = server.status();
            if status != server.open_status || server.term != server.open_term {
                if server.open_from < tick {
                    server.spans.push(Span {
                        from: server.open_from,
                        to: tick - 1,
                        status: server.open_status,
                        term: server.open_term,
                    });
                }
                server.open_status = status;
                server.open_term = server.term;
                server.open_from = tick;
            }
        }
        if self.side != self.open_side {
            if !self.open_side.is_empty() && self.open_cut_from < tick {
                self.cuts.push(Cut {
                    from: self.open_cut_from,
                    to: tick - 1,
                    side: self.open_side.clone(),
                });
            }
            self.open_side = self.side.clone();
            self.open_cut_from = tick;
        }
    }

    fn finish(mut self, end: i64, actions: &[LabAction]) -> TimeAxis {
        let regions: Vec<char> = self.setup.regions.chars().collect();
        let mut lanes = Vec::new();
        for (index, (node, mut server)) in std::mem::take(&mut self.servers).into_iter().enumerate()
        {
            server.spans.push(Span {
                from: server.open_from,
                to: end,
                status: server.open_status,
                term: server.open_term,
            });
            let region = if regions.is_empty() {
                String::new()
            } else {
                regions[index].to_string()
            };
            lanes.push(Lane {
                node,
                server: true,
                region,
                spans: server.spans,
            });
        }
        for &client in &self.clients {
            lanes.push(Lane {
                node: client,
                server: false,
                region: String::new(),
                spans: Vec::new(),
            });
        }
        if !self.open_side.is_empty() {
            self.cuts.push(Cut {
                from: self.open_cut_from,
                to: end,
                side: self.open_side.clone(),
            });
        }
        TimeAxis {
            end,
            lanes,
            cuts: self.cuts,
            actions: actions.to_vec(),
            marks: self.marks,
        }
    }

    fn server(&mut self, node: NodeId) -> Result<&mut ServerState> {
        match self.servers.get_mut(&node) {
            Some(server) => Ok(server),
            None => argument(format!(
                "A server's note or fault for {node}, which is not a server"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    //! Ported from Java's `TimeAxisTest`.
    use super::*;
    use crate::core::SimTime;
    use crate::lab::{LabScript, LabSession};

    fn n(number: i64) -> NodeId {
        NodeId::new(number).unwrap()
    }

    pub(crate) fn fixture(name: &str) -> LabScript {
        let file = format!(
            "{}/../src/test/fixtures/{name}.script",
            env!("CARGO_MANIFEST_DIR")
        );
        LabScript::parse(&std::fs::read_to_string(file).unwrap()).unwrap()
    }

    fn spans(axis: &TimeAxis, node: NodeId) -> Vec<String> {
        axis.lane(node)
            .unwrap()
            .spans
            .iter()
            .map(Span::text)
            .collect()
    }

    fn mark(tick: i64, node: NodeId, kind: Kind, text: &str) -> Mark {
        Mark {
            tick,
            node,
            kind,
            text: text.into(),
        }
    }

    #[test]
    fn the_axis_agrees_with_the_view_at_every_tick() {
        for name in [
            "lab-session",
            "lab-clients",
            "lab-membership",
            "lab-auto-transfer",
        ] {
            let script = fixture(name);
            let mut session = LabSession::new(script.setup.clone()).unwrap();
            let mut views = Vec::new();
            for tick in 0..=script.end.ticks() as i64 {
                session
                    .follow(&script, SimTime::new(tick).unwrap())
                    .unwrap();
                views.push(session.view().unwrap());
            }
            let axis = TimeAxis::of_session(&session).unwrap();
            for (tick, view) in views.iter().enumerate() {
                let tick = tick as i64;
                for node in &view.nodes {
                    assert_eq!(node.status, axis.status(node.id, tick).unwrap());
                    assert_eq!(node.term, axis.term(node.id, tick).unwrap());
                }
                assert_eq!(view.leader, axis.leader(tick).unwrap());
                assert_eq!(view.partition_side, axis.side(tick).unwrap());
            }
        }
    }

    #[test]
    fn marks_sit_on_the_lane_of_the_node_that_noted_them() {
        let transfers =
            TimeAxis::of_session(&LabSession::replay(&fixture("lab-auto-transfer")).unwrap())
                .unwrap();
        assert_eq!(
            vec![
                mark(40, n(1), Kind::Transfer, "to n2"),
                mark(130, n(2), Kind::Transfer, "to n4"),
                mark(150, n(1), Kind::Refused, "transfer (auto) (NOT_LEADER)"),
            ],
            transfers.marks
        );
        assert_eq!(
            vec!["F0 0-24", "F1 25-43", "F2 44-79", "D2 80-200"],
            spans(&transfers, n(3))
        );
        assert_eq!(
            vec!["F0 0-24", "F1 25-41", "C2 42-45", "L2 46-133", "F3 134-200"],
            spans(&transfers, n(2))
        );
        assert_eq!(
            "t=150  leader n4 term 3  down n3  transfer n1 auto  n1: refused transfer (auto) (NOT_LEADER)",
            transfers.describe(150).unwrap()
        );
        let membership =
            TimeAxis::of_session(&LabSession::replay(&fixture("lab-membership")).unwrap()).unwrap();
        assert_eq!(6, membership.lanes.len());
        assert_eq!(vec!["F0 0-41", "F1 42-200"], spans(&membership, n(6)));
        assert_eq!(
            vec![
                mark(40, n(1), Kind::Membership, "add n6"),
                mark(48, n(1), Kind::Membership, "add n6 committed at 2"),
                mark(120, n(1), Kind::Membership, "remove n2"),
                mark(124, n(1), Kind::Membership, "remove n2 committed at 3"),
                mark(125, n(3), Kind::Refused, "add n2 (NOT_LEADER)"),
            ],
            membership.marks
        );
        let clients =
            TimeAxis::of_session(&LabSession::replay(&fixture("lab-clients")).unwrap()).unwrap();
        assert_eq!(7, clients.lanes.len());
        assert!(!clients.lane(n(6)).unwrap().server);
        assert!(clients.lane(n(7)).unwrap().spans.is_empty());
        assert_eq!(
            vec![Cut {
                from: 80,
                to: 159,
                side: vec![n(2), n(7)]
            }],
            clients.cuts
        );
        assert_eq!(
            vec![
                mark(58, n(6), Kind::Done, "x=1"),
                mark(72, n(7), Kind::Done, "?x = 1 @2"),
                mark(90, n(6), Kind::Done, "x=2"),
                mark(210, n(7), Kind::Done, "?x = 2 @4"),
            ],
            clients.marks
        );
        assert_eq!("done ?x = 2 @4", clients.marks.last().unwrap().describe());
        assert!(clients.status(n(6), 10).is_err());
        let header =
            "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0";
        let placed = LabScript::parse(&format!("{header} regions=abbaa far=6\nt=0 end")).unwrap();
        let placed = TimeAxis::of_session(&LabSession::new(placed.setup).unwrap()).unwrap();
        assert_eq!("n2 b", placed.lane(n(2)).unwrap().label());
        assert_eq!(
            "# chronos-axis/1 end=0 servers=5 clients=0\nn1@a F0 0-0\nn2@b F0 0-0\nn3@b F0 0-0\nn4@a F0 0-0\n\
             n5@a F0 0-0\n",
            placed.format()
        );
    }

    #[test]
    fn invalid_input_fails_explicitly() {
        let axis =
            TimeAxis::of_session(&LabSession::replay(&fixture("lab-session")).unwrap()).unwrap();
        assert!(axis.status(n(1), -1).is_err());
        assert!(axis.status(n(1), 201).is_err());
        assert!(axis.lane(n(9)).is_err());
        let script = fixture("lab-session");
        let session = LabSession::replay(&script).unwrap();
        let trace = session.cluster().network().trace();
        assert!(TimeAxis::of(&script.setup, trace, &script.actions, 199).is_err());
        assert!(TimeAxis::of(&script.setup, trace, &script.actions, -1).is_err());
        assert!(TimeAxis::of(&script.setup, &trace[..0], &script.actions, 100).is_err());
    }
}
