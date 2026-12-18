//! A Raft run driven by lab controls that can always be replayed (ADR-0010), the port of Java's `LabSession` without
//! its views: time moves only through [`advance_to`](LabSession::advance_to), and each control applies at the current
//! tick: it is scheduled at now, run at once, and recorded. Invalid controls fail explicitly and are not recorded.
//!
//! With clients (ADR-0022) a command handed to a client is one of its operations, and a read (`?key`) can only go to
//! a client. A client can be partitioned but not crashed: it does not recover.

use super::script::{LabAction, LabScript};
use super::setup::LabSetup;
use super::view::ClusterView;
use crate::consensus::{is_read, MembershipChange, RaftBody, RaftCluster};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, state, Result};
use crate::network::TraceEvent;

/// Event budget for one advance; a five-node run uses a few hundred events per 100 ticks.
pub const EVENT_BUDGET: i64 = 1_000_000;

pub struct LabSession {
    setup: LabSetup,
    cluster: RaftCluster,
    actions: Vec<LabAction>,
    events: u64,
}

impl LabSession {
    pub fn new(setup: LabSetup) -> Result<LabSession> {
        let cluster = setup.cluster()?;
        Ok(LabSession {
            setup,
            cluster,
            actions: Vec::new(),
            events: 0,
        })
    }

    /// Runs a script headlessly from tick 0: [`follow`](Self::follow) it to its end.
    pub fn replay(script: &LabScript) -> Result<LabSession> {
        let mut session = LabSession::new(script.setup.clone())?;
        session.follow(script, script.end)?;
        Ok(session)
    }

    /// Continues this session along `run`, a recorded run it is the beginning of (ADR-0037): advances to each of the
    /// run's later actions at or before `tick`, applies it, and then advances to `tick`. Fails, changing nothing,
    /// unless the run has this session's setup, this session's actions are the run's first actions, the run's other
    /// actions come no earlier than now, and `tick` lies from now to the run's end.
    pub fn follow(&mut self, run: &LabScript, tick: SimTime) -> Result<()> {
        if run.setup != self.setup {
            return argument("The run has another setup than this session");
        }
        if tick < self.now() || tick > run.end {
            return argument(format!(
                "Cannot follow the run to t={} from t={}; it ends at t={}",
                tick.ticks(),
                self.now().ticks(),
                run.end.ticks()
            ));
        }
        let recorded = &run.actions;
        let done = self.actions.len();
        if recorded.len() < done
            || recorded[..done] != self.actions[..]
            || (recorded.len() > done && recorded[done].at() < self.now())
        {
            return argument("This session is not the beginning of the run");
        }
        for action in &recorded[done..] {
            if action.at() > tick {
                break;
            }
            self.advance_to(action.at())?;
            self.apply(action.clone())?;
        }
        self.advance_to(tick)
    }

    /// A fresh session re-executed up to `tick` with the actions recorded so far at or before it. Later actions are
    /// dropped: what follows is a new branch.
    pub fn rewound_to(&self, tick: SimTime) -> Result<LabSession> {
        if tick > self.now() {
            return argument(format!("Cannot rewind forward to t={}", tick.ticks()));
        }
        let kept: Vec<LabAction> = self
            .actions
            .iter()
            .filter(|action| action.at() <= tick)
            .cloned()
            .collect();
        LabSession::replay(&LabScript::new(self.setup.clone(), kept, tick)?)
    }

    /// Everything needed to reproduce this run, ending at the current tick.
    pub fn script(&self) -> Result<LabScript> {
        LabScript::new(self.setup.clone(), self.actions.clone(), self.now())
    }

    /// True after a node callback failed; the run cannot continue, but can be rewound.
    pub fn failed(&self) -> bool {
        self.cluster.network().failed()
    }

    /// A snapshot of the cluster now.
    pub fn view(&self) -> Result<ClusterView> {
        ClusterView::of(&self.cluster)
    }

    pub fn setup(&self) -> &LabSetup {
        &self.setup
    }

    pub fn now(&self) -> SimTime {
        self.cluster.network().now()
    }

    /// The scheduler events processed so far.
    pub fn events(&self) -> u64 {
        self.events
    }

    /// The recorded actions, in the order they were applied.
    pub fn actions(&self) -> &[LabAction] {
        &self.actions
    }

    pub fn cluster(&self) -> &RaftCluster {
        &self.cluster
    }

    /// The cluster to change directly, as Java's tests do through `cluster().network()`: a control given otherwise
    /// than through an action, so that a run file shows what the laboratory would not have done.
    #[cfg(test)]
    pub(crate) fn cluster_mut(&mut self) -> &mut RaftCluster {
        &mut self.cluster
    }

    /// Consumes the session for its cluster, as a scenario run does.
    pub fn into_cluster(self) -> RaftCluster {
        self.cluster
    }

    pub fn advance_to(&mut self, tick: SimTime) -> Result<()> {
        self.require_running()?;
        self.events += self.cluster.network_mut().run_until(tick, EVENT_BUDGET)?;
        Ok(())
    }

    /// Schedules the action at the current tick, records it, and runs it at once.
    pub fn apply(&mut self, action: LabAction) -> Result<()> {
        self.require_running()?;
        let now = self.now();
        match &action {
            LabAction::Crash(_, node) => {
                self.require_known(*node)?;
                if self.setup.is_client(*node) {
                    return state(format!(
                        "{node} is a client, which does not recover from a crash"
                    ));
                }
                if self.cluster.network().is_crashed(*node) {
                    return state(format!("{node} is already down"));
                }
                self.cluster.network_mut().schedule_crash(now, *node)?;
            }
            LabAction::Recover(_, node) => {
                self.require_known(*node)?;
                if !self.cluster.network().is_crashed(*node) {
                    return state(format!("{node} is not down"));
                }
                self.cluster.network_mut().schedule_recover(now, *node)?;
            }
            LabAction::Partition(_, side) => {
                self.cluster.network_mut().schedule_partition(now, side)?;
            }
            LabAction::Heal(_) => {
                if partition_side(self.cluster.network().trace()).is_empty() {
                    return state("There is no partition to heal");
                }
                self.cluster.network_mut().schedule_heal(now)?;
            }
            // The network rejects input for an unknown node; a transfer's target it cannot know about.
            LabAction::Command(_, node, command) => {
                if self.setup.is_client(*node) {
                    let clients = self.cluster.clients();
                    if let Some(client) = clients.get(node) {
                        client.require_new(command)?;
                    }
                } else if is_read(command) {
                    return argument(format!("Only a client reads: hand {command} to a client"));
                }
                self.cluster.network_mut().schedule_input(
                    now,
                    *node,
                    RaftBody::ClientCommand {
                        command: command.clone(),
                    },
                )?;
            }
            LabAction::Transfer(_, node, target) => {
                self.require_known(*target)?;
                if self.setup.is_client(*node) || self.setup.is_client(*target) {
                    return argument("Only servers transfer leadership, not a client");
                }
                self.cluster.network_mut().schedule_input(
                    now,
                    *node,
                    RaftBody::TransferLeadership { target: *target },
                )?;
            }
            LabAction::AutoTransfer(_, node) => {
                if self.setup.is_client(*node) {
                    return argument("Only servers transfer leadership, not a client");
                }
                self.cluster
                    .network_mut()
                    .schedule_input(now, *node, RaftBody::AutoTransfer)?;
            }
            LabAction::AddServer(_, node, server) => {
                self.require_servers(*node, *server)?;
                self.cluster.network_mut().schedule_input(
                    now,
                    *node,
                    RaftBody::Change(MembershipChange::AddServer(*server)),
                )?;
            }
            LabAction::RemoveServer(_, node, server) => {
                self.require_servers(*node, *server)?;
                self.cluster.network_mut().schedule_input(
                    now,
                    *node,
                    RaftBody::Change(MembershipChange::RemoveServer(*server)),
                )?;
            }
            LabAction::Clock(_, node, rate) => {
                self.require_known(*node)?;
                if self.setup.is_client(*node) {
                    return argument("Only a server's clock is set here, not a client's");
                }
                if self.cluster.network().clock_rate(*node)? as i64 == *rate as i64 {
                    return state(format!("{node}'s clock already runs at {rate}"));
                }
                self.cluster
                    .network_mut()
                    .schedule_clock_rate(now, *node, *rate as u32)?;
            }
        }
        self.actions.push(action);
        self.events += self.cluster.network_mut().run_until(now, EVENT_BUDGET)?;
        Ok(())
    }

    /// A membership change names two servers: the one it is handed to and the one it adds or removes.
    fn require_servers(&self, node: NodeId, server: NodeId) -> Result<()> {
        self.require_known(node)?;
        self.require_known(server)?;
        if self.setup.is_client(node) || self.setup.is_client(server) {
            return argument("Only servers change the membership, not a client");
        }
        Ok(())
    }

    fn require_known(&self, node: NodeId) -> Result<()> {
        if !self.cluster.network().topology().contains(node) {
            return argument(format!("Unknown node {node}"));
        }
        Ok(())
    }

    fn require_running(&self) -> Result<()> {
        if self.cluster.network().failed() {
            return state("The run failed; rewind or start a new session");
        }
        Ok(())
    }
}

/// The side of the current partition, or empty when the network is whole.
pub fn partition_side<P: crate::network::Protocol>(trace: &[TraceEvent<P>]) -> Vec<NodeId> {
    let mut side = Vec::new();
    for event in trace {
        match event {
            TraceEvent::Partitioned(_, partitioned, _) => side = partitioned.clone(),
            TraceEvent::Healed(_) => side = Vec::new(),
            _ => {}
        }
    }
    side
}

#[cfg(test)]
mod tests {
    //! Ported from Java's `LabSessionTest`, for what the headless session does without its read model (ADR-0010).
    use super::*;
    use crate::error::Error;
    use crate::lab::LabScript;
    use crate::network::trace_format;

    const HEADER: &str =
        "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0";

    fn n(number: i64) -> NodeId {
        NodeId::new(number).unwrap()
    }

    fn t(ticks: i64) -> SimTime {
        SimTime::new(ticks).unwrap()
    }

    fn session(header: &str) -> LabSession {
        LabSession::new(
            LabScript::parse(&format!("{header}\nt=0 end"))
                .unwrap()
                .setup,
        )
        .unwrap()
    }

    fn script(session: &LabSession) -> LabScript {
        LabScript::new(
            session.setup().clone(),
            session.actions().to_vec(),
            session.now(),
        )
        .unwrap()
    }

    fn trace(session: &LabSession) -> Vec<String> {
        session
            .cluster()
            .network()
            .trace()
            .iter()
            .map(trace_format::line)
            .collect()
    }

    fn replayed(session: &LabSession) -> LabSession {
        LabSession::replay(&LabScript::parse(&script(session).format()).unwrap()).unwrap()
    }

    fn advance_in_steps(session: &mut LabSession, to: i64, step: i64) {
        while (session.now().ticks() as i64) < to {
            let next = (session.now().ticks() as i64 + step).min(to);
            session.advance_to(t(next)).unwrap();
        }
    }

    fn story(step: i64) -> LabSession {
        let mut session = session(HEADER);
        advance_in_steps(&mut session, 40, step);
        let leader = session.cluster().current_leader().unwrap();
        session
            .apply(LabAction::Command(t(40), leader, "x=1".into()))
            .unwrap();
        advance_in_steps(&mut session, 50, step);
        session
            .apply(LabAction::partition(t(50), &[n(1), n(2)]).unwrap())
            .unwrap();
        advance_in_steps(&mut session, 55, step);
        session
            .apply(LabAction::Command(t(55), n(1), "lost=1".into()))
            .unwrap();
        advance_in_steps(&mut session, 100, step);
        let leader = session.cluster().current_leader().unwrap();
        session
            .apply(LabAction::Command(t(100), leader, "y=2".into()))
            .unwrap();
        advance_in_steps(&mut session, 110, step);
        session.apply(LabAction::Crash(t(110), n(5))).unwrap();
        advance_in_steps(&mut session, 120, step);
        session.apply(LabAction::Heal(t(120))).unwrap();
        advance_in_steps(&mut session, 150, step);
        session.apply(LabAction::Recover(t(150), n(5))).unwrap();
        advance_in_steps(&mut session, 200, step);
        session
    }

    #[test]
    fn controls_apply_at_the_current_tick_and_are_recorded() {
        let mut session = session(HEADER);
        session.advance_to(t(30)).unwrap();
        session.apply(LabAction::Crash(t(30), n(2))).unwrap();
        assert_eq!(t(30), session.now());
        assert!(session.cluster().network().is_crashed(n(2)));
        assert_eq!("t=30 CRASH n2", trace(&session).last().unwrap());
        session
            .apply(LabAction::Command(t(30), n(1), "x=1".into()))
            .unwrap();
        assert_eq!(
            vec![
                LabAction::Crash(t(30), n(2)),
                LabAction::Command(t(30), n(1), "x=1".into())
            ],
            session.actions()
        );
        // n1 leads term 1 from t=27, so it accepts the command at once.
        assert_eq!(
            "x=1",
            session.cluster().logs()[&n(1)].last().unwrap().command()
        );
    }

    #[test]
    fn invalid_controls_fail_and_are_not_recorded() {
        let mut session = session(HEADER);
        session.advance_to(t(30)).unwrap();
        session.apply(LabAction::Crash(t(30), n(2))).unwrap();
        let state =
            |result: Result<()>| assert!(matches!(result, Err(Error::State(_))), "{result:?}");
        let argument =
            |result: Result<()>| assert!(matches!(result, Err(Error::Argument(_))), "{result:?}");
        state(session.apply(LabAction::Crash(t(30), n(2))));
        state(session.apply(LabAction::Recover(t(30), n(1))));
        state(session.apply(LabAction::Heal(t(30))));
        argument(
            session.apply(LabAction::partition(t(30), &[n(1), n(2), n(3), n(4), n(5)]).unwrap()),
        );
        argument(session.apply(LabAction::Crash(t(30), n(9))));
        argument(session.apply(LabAction::Command(t(30), n(9), "x".into())));
        argument(session.advance_to(t(29)));
        assert_eq!(vec![LabAction::Crash(t(30), n(2))], session.actions());
        // A command to a down node is allowed: the client's input is traced but not delivered.
        session
            .apply(LabAction::Command(t(30), n(2), "x=1".into()))
            .unwrap();
        assert_eq!(2, session.actions().len());
    }

    #[test]
    fn replaying_the_script_reproduces_the_trace() {
        let interactive = story(1);
        let again = replayed(&interactive);
        assert_eq!(trace(&interactive), trace(&again));
        assert_eq!(interactive.actions(), again.actions());
        assert_eq!(interactive.events(), again.events());
        assert!(interactive.cluster().violations().unwrap().is_empty());
        // Seeded conditions are part of the script too.
        let mut lossy =
            session(&HEADER.replace("seed=0 jitter=0 loss=0", "seed=4 jitter=3 loss=100"));
        lossy.advance_to(t(60)).unwrap();
        lossy
            .apply(LabAction::partition(t(60), &[n(1), n(2)]).unwrap())
            .unwrap();
        lossy.advance_to(t(90)).unwrap();
        lossy.apply(LabAction::Heal(t(90))).unwrap();
        lossy.advance_to(t(120)).unwrap();
        assert_eq!(trace(&lossy), trace(&replayed(&lossy)));
    }

    #[test]
    fn step_size_does_not_change_the_run() {
        let one_tick = story(1);
        let seven_ticks = story(7);
        let jumps = story(1000);
        assert_eq!(trace(&one_tick), trace(&seven_ticks));
        assert_eq!(trace(&one_tick), trace(&jumps));
        assert_eq!(one_tick.events(), jumps.events());
    }

    #[test]
    fn a_transfer_is_recorded_and_replayed() {
        // n1 leads term 1 from t=27; asked at t=40, it hands over to n3, which leads term 2.
        let mut session = session(HEADER);
        session.advance_to(t(40)).unwrap();
        session
            .apply(LabAction::Transfer(t(40), n(1), n(3)))
            .unwrap();
        session.advance_to(t(60)).unwrap();
        assert_eq!(Some(n(3)), session.cluster().current_leader());
        assert!(session.cluster().violations().unwrap().is_empty());
        assert_eq!(trace(&session), trace(&replayed(&session)));
        assert!(session
            .apply(LabAction::Transfer(t(60), n(1), n(9)))
            .is_err());
        assert!(session
            .apply(LabAction::Transfer(t(60), n(9), n(1)))
            .is_err());
        assert_eq!(1, session.actions().len());
    }

    #[test]
    fn an_automatic_transfer_is_recorded_and_replayed() {
        // ADR-0033: n1 finds every member caught up and hands over to the first after it, n2.
        let mut session = session(HEADER);
        session.advance_to(t(40)).unwrap();
        session.apply(LabAction::AutoTransfer(t(40), n(1))).unwrap();
        assert_eq!("t=40 transfer n1 auto", session.actions()[0].line());
        session.advance_to(t(60)).unwrap();
        assert_eq!(Some(n(2)), session.cluster().current_leader());
        let script = LabScript::parse(&script(&session).format()).unwrap();
        assert_eq!(session.actions(), &script.actions[..]);
        assert_eq!(trace(&session), trace(&replayed(&session)));
    }

    #[test]
    fn actions_at_tick_zero_replay() {
        let mut session = session(HEADER);
        session
            .apply(LabAction::Crash(SimTime::ZERO, n(3)))
            .unwrap();
        session
            .apply(LabAction::partition(SimTime::ZERO, &[n(1)]).unwrap())
            .unwrap();
        session.advance_to(t(30)).unwrap();
        let text = script(&session).format();
        assert!(text.contains("\nt=0 crash n3\nt=0 partition n1\nt=30 end\n"));
        let again = replayed(&session);
        assert_eq!(2, again.actions().len());
        assert_eq!(trace(&session), trace(&again));
        assert!(again.cluster().network().is_crashed(n(3)));
        assert_eq!(
            vec![n(1)],
            partition_side(again.cluster().network().trace())
        );
    }
}
