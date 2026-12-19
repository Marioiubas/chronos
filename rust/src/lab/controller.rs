//! The laboratory's controller, the port of Java's `ui.LabController` without Swing (ADR-0010, ADR-0037, ADR-0039,
//! ADR-0044): the time axis's Step, Rewind, Reset, a click on the axis ([`go_to`]), the recording a click back keeps
//! ahead, and opening a recorded run ([`following`]), which `axis-check` drives as a student clicking the axis would;
//! and, since R28, the node selection and the controls on it (crash, recover, partition, heal, commands, clocks,
//! transfers, membership changes), with the checks that enable each, and Save run through a saver the laboratory was
//! given. The terminal laboratory (`app::lab_terminal`) and `render` drive it.
//!
//! A rejected control does not fail the caller, as in Java: its reason becomes the message and nothing changes.
//!
//! Java's controller can hold the very session it was given and move it. In Rust it may instead be given a borrowed
//! session ([`LabController::over`]), which it never moves: the first change that would move it replays its script
//! into a session of the controller's own, the same run by determinism.
//!
//! [`go_to`]: LabController::go_to
//! [`following`]: LabController::following

use super::axis::TimeAxis;
use super::script::LabAction;
use super::script::LabScript;
use super::session::LabSession;
use super::view::{ClusterView, Status};
use crate::core::{NodeId, SimTime};
use crate::error::{argument, Error, Result};
use std::collections::BTreeSet;

/// The end of a message whose control dropped the recording ahead (ADR-0037).
pub const DROPPED: &str = "; the run ahead was dropped";

enum Held<'a> {
    Borrowed(&'a LabSession),
    Owned(Box<LabSession>),
}

impl Held<'_> {
    fn get(&self) -> &LabSession {
        match self {
            Held::Borrowed(session) => session,
            Held::Owned(session) => session,
        }
    }
}

/// Writes a run where the laboratory was told to save it and says where (ADR-0039); file I/O stays in the caller.
pub type Saver<'a> = Box<dyn FnMut(&LabSession) -> Result<String> + 'a>;

pub struct LabController<'a> {
    session: Held<'a>,
    /// The run left by the latest click back on the axis, or none.
    ahead: Option<Held<'a>>,
    view: ClusterView,
    message: String,
    selection: BTreeSet<NodeId>,
    saver: Option<Saver<'a>>,
}

impl<'a> LabController<'a> {
    pub fn new(session: LabSession) -> Result<LabController<'static>> {
        let view = session.view()?;
        Ok(LabController {
            session: Held::Owned(Box::new(session)),
            ahead: None,
            view,
            message: String::new(),
            selection: BTreeSet::new(),
            saver: None,
        })
    }

    /// A controller over `session`, which it reads but never moves.
    pub fn over(session: &'a LabSession) -> Result<LabController<'a>> {
        Ok(LabController {
            session: Held::Borrowed(session),
            ahead: None,
            view: session.view()?,
            message: String::new(),
            selection: BTreeSet::new(),
            saver: None,
        })
    }

    /// A controller at tick 0 of a recorded `run`, with the rest of the run as the recording ahead (ADR-0039).
    pub fn following(run: &LabScript) -> Result<LabController<'static>> {
        let recorded = LabSession::replay(run)?;
        if run.end.ticks() == 0 {
            let mut controller = LabController::new(recorded)?;
            controller.changed("Opened a run that ends at t=0")?;
            return Ok(controller);
        }
        let mut controller = LabController::new(recorded.rewound_to(SimTime::ZERO)?)?;
        controller.ahead = Some(Held::Owned(Box::new(recorded)));
        controller.changed(&format!(
            "Opened a run to t={}: step, play, or click the time axis to follow it",
            run.end.ticks()
        ))?;
        Ok(controller)
    }

    pub fn view(&self) -> &ClusterView {
        &self.view
    }

    /// The last outcome worth telling the user, for example why a control was refused.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The current session.
    pub fn session(&self) -> &LabSession {
        self.session.get()
    }

    /// The current session's script as text.
    pub fn script(&self) -> Result<String> {
        Ok(self.session.get().script()?.format())
    }

    /// The run the time axis shows: the recording ahead if there is one, else the session's own run.
    pub fn axis(&self) -> Result<TimeAxis> {
        TimeAxis::of_session(self.ahead.as_ref().unwrap_or(&self.session).get())
    }

    /// The last tick of the recording ahead, if a click back left one.
    pub fn ahead_to(&self) -> Option<i64> {
        self.ahead
            .as_ref()
            .map(|ahead| ahead.get().now().ticks() as i64)
    }

    /// Advances `ticks`; along the recording ahead, if there is one, re-executing its actions.
    pub fn step(&mut self, ticks: i64) -> Result<()> {
        let outcome = if ticks < 0 {
            argument("Cannot advance by a negative number of ticks")
        } else {
            let target = self.session.get().now().ticks() as i64 + ticks;
            self.forward_to(target)
        };
        self.attempt(outcome, "")
    }

    /// Re-executes the run up to `ticks` earlier; later actions are dropped, and so is any recording ahead.
    pub fn rewind(&mut self, ticks: i64) -> Result<()> {
        let target = (self.session.get().now().ticks() as i64 - ticks).max(0);
        let dropped = if self.ahead.is_some() { DROPPED } else { "" };
        let outcome = SimTime::new(target)
            .and_then(|tick| self.session.get().rewound_to(tick))
            .map(|rewound| {
                self.session = Held::Owned(Box::new(rewound));
                self.ahead = None;
            });
        self.attempt(outcome, &format!("Rewound to t={target}{dropped}"))
    }

    /// Moves the run to `tick`, as a click on the time axis does (ADR-0037). Back: re-executes the recorded run up to
    /// that tick and keeps it as the recording ahead. Forward: re-executes the recording ahead up to that tick, and
    /// then, or without a recording, advances without actions.
    pub fn go_to(&mut self, tick: i64) -> Result<()> {
        if tick < 0 {
            return argument(format!("Ticks are not negative: {tick}"));
        }
        let now = self.session.get().now().ticks() as i64;
        if tick < now {
            let recorded_end = self
                .ahead
                .as_ref()
                .unwrap_or(&self.session)
                .get()
                .now()
                .ticks();
            let outcome = SimTime::new(tick)
                .and_then(|at| {
                    self.ahead
                        .as_ref()
                        .unwrap_or(&self.session)
                        .get()
                        .rewound_to(at)
                })
                .map(|rewound| {
                    let left = std::mem::replace(&mut self.session, Held::Owned(Box::new(rewound)));
                    if self.ahead.is_none() {
                        self.ahead = Some(left);
                    }
                });
            self.attempt(
                outcome,
                &format!("Back at t={tick}; the run to t={recorded_end} is kept ahead"),
            )
        } else if tick > now {
            let kept = match self.ahead_to() {
                Some(end) if tick < end => format!("; the run to t={end} is kept ahead"),
                _ => String::new(),
            };
            let outcome = self.forward_to(tick);
            self.attempt(outcome, &format!("At t={tick}{kept}"))
        } else {
            Ok(())
        }
    }

    /// A new run with the same setup and no actions; any recording ahead is dropped.
    pub fn reset(&mut self) -> Result<()> {
        let dropped = if self.ahead.is_some() { DROPPED } else { "" };
        self.session = Held::Owned(Box::new(LabSession::new(
            self.session.get().setup().clone(),
        )?));
        self.ahead = None;
        self.changed(&format!("New run{dropped}"))
    }

    // ---- Save run (ADR-0039) ----

    /// Lets Save run write the run the laboratory holds through `saver`, which returns the message to show.
    pub fn save_with(&mut self, saver: Saver<'a>) -> Result<()> {
        self.saver = Some(saver);
        let message = self.message.clone();
        self.changed(&message)
    }

    /// True when the laboratory was told where to save runs.
    pub fn can_save(&self) -> bool {
        self.saver.is_some()
    }

    /// Saves the run the laboratory holds: the recording ahead if any, else the session's run so far. A saver that
    /// cannot write says why, and the reason becomes the message.
    pub fn save(&mut self) -> Result<()> {
        let Some(saver) = self.saver.as_mut() else {
            return self.changed("Start the laboratory with out=FILE to save its runs");
        };
        let run = self.ahead.as_ref().unwrap_or(&self.session).get();
        let outcome = match saver(run) {
            Ok(said) => said,
            Err(Error::Argument(reason)) | Err(Error::State(reason)) => reason,
            Err(other) => return Err(other),
        };
        self.changed(&outcome)
    }

    // ---- The selection and its controls (ADR-0010) ----

    /// The selected nodes, in order.
    pub fn selection(&self) -> &BTreeSet<NodeId> {
        &self.selection
    }

    /// Selects one node, or with `extend` toggles it in a multi-node selection.
    pub fn select(&mut self, node: NodeId, extend: bool) -> Result<()> {
        if !extend {
            self.selection.clear();
            self.selection.insert(node);
        } else if !self.selection.remove(&node) {
            self.selection.insert(node);
        }
        self.changed("")
    }

    pub fn clear_selection(&mut self) -> Result<()> {
        self.selection.clear();
        self.changed("")
    }

    pub fn can_crash(&self) -> bool {
        self.single().is_some_and(|node| {
            self.view.is_server(node) && self.status(node) != Some(Status::Down)
        }) && !self.view.failed
    }

    pub fn crash_selected(&mut self) -> Result<()> {
        let text = self.selection_text();
        let action = self.only().map(|node| LabAction::Crash(self.now(), node));
        self.act(action, &format!("Crashed {text}"))
    }

    pub fn can_recover(&self) -> bool {
        self.single().is_some_and(|node| {
            self.view.is_server(node) && self.status(node) == Some(Status::Down)
        }) && !self.view.failed
    }

    pub fn recover_selected(&mut self) -> Result<()> {
        let text = self.selection_text();
        let action = self.only().map(|node| LabAction::Recover(self.now(), node));
        self.act(action, &format!("Recovered {text}"))
    }

    /// True when the selection is a non-empty proper subset of the nodes, clients included.
    pub fn can_partition(&self) -> bool {
        !self.selection.is_empty()
            && self.selection.len() < self.view.nodes.len() + self.view.clients.len()
            && !self.view.failed
    }

    pub fn partition_selected(&mut self) -> Result<()> {
        let text = self.selection_text();
        let side: Vec<NodeId> = self.selection.iter().copied().collect();
        let action = LabAction::partition(self.now(), &side);
        self.act(action, &format!("Partitioned {text} from the rest"))
    }

    pub fn can_heal(&self) -> bool {
        !self.view.partition_side.is_empty() && !self.view.failed
    }

    pub fn heal(&mut self) -> Result<()> {
        let action = Ok(LabAction::Heal(self.now()));
        self.act(action, "Healed")
    }

    /// Sends to whichever node leads now and records that node; refuses if nobody leads.
    pub fn send_to_leader(&mut self, command: &str) -> Result<()> {
        match self.view.leader {
            None => self.changed("No leader now: select a node to send the command anyway"),
            Some(leader) => self.send(leader, command),
        }
    }

    pub fn can_send_to_selected(&self) -> bool {
        self.single().is_some() && !self.view.failed
    }

    pub fn send_to_selected(&mut self, command: &str) -> Result<()> {
        match self.single() {
            None => self.changed("Select exactly one node first"),
            Some(node) => self.send(node, command),
        }
    }

    /// True when one server is selected (ADR-0024): its clock can be set, down or up.
    pub fn can_set_clock(&self) -> bool {
        self.single().is_some_and(|node| self.view.is_server(node)) && !self.view.failed
    }

    /// Sets the selected server's clock rate from the text typed, in parts per thousand (ADR-0024).
    pub fn set_clock_of_selected(&mut self, rate_text: &str) -> Result<()> {
        let Some(node) = self.single().filter(|node| self.view.is_server(*node)) else {
            return self.changed("Select exactly one server first");
        };
        let Ok(rate) = java_parse_int(super::text::strip(rate_text)) else {
            return self.changed("Type a rate from 1 to 4000 per thousand, for example 500");
        };
        let action = LabAction::clock(self.now(), node, rate);
        self.act(action, &format!("{node}'s clock runs at {rate}/1000"))
    }

    pub fn can_transfer_to_selected(&self) -> bool {
        self.single().is_some_and(|node| self.view.is_server(node))
            && self.view.leader.is_some()
            && !self.view.failed
    }

    /// ADR-0033: an automatic transfer needs no selection, only a leader.
    pub fn can_transfer_auto(&self) -> bool {
        self.view.leader.is_some() && !self.view.failed
    }

    /// Whether the selected node is a server outside the leader's membership, which it could add (ADR-0026).
    pub fn can_add_selected(&self) -> bool {
        self.single().is_some_and(|node| {
            self.view.is_server(node) && self.view.outside_membership(node).unwrap_or(false)
        }) && self.view.leader.is_some()
            && !self.view.failed
    }

    /// Whether the selected node is a member of the leader's membership, which it could remove (ADR-0026).
    pub fn can_remove_selected(&self) -> bool {
        self.single().is_some_and(|node| {
            self.view.is_server(node) && !self.view.outside_membership(node).unwrap_or(true)
        }) && self.view.leader.is_some()
            && !self.view.failed
    }

    /// Asks whichever node leads now to add the selected server (ADR-0026).
    pub fn add_selected(&mut self) -> Result<()> {
        self.change_membership(true)
    }

    /// Asks whichever node leads now to remove the selected server (ADR-0026).
    pub fn remove_selected(&mut self) -> Result<()> {
        self.change_membership(false)
    }

    fn change_membership(&mut self, add: bool) -> Result<()> {
        let Some(leader) = self.view.leader else {
            return self.changed("No leader now to change the membership");
        };
        let Some(server) = self.single() else {
            return self.changed("Select exactly one node first");
        };
        let now = self.now();
        if add {
            self.act(
                Ok(LabAction::AddServer(now, leader, server)),
                &format!("Asked {leader} to add {server}"),
            )
        } else {
            self.act(
                Ok(LabAction::RemoveServer(now, leader, server)),
                &format!("Asked {leader} to remove {server}"),
            )
        }
    }

    /// Asks whichever node leads now to hand its leadership to the selected node (ADR-0019).
    pub fn transfer_to_selected(&mut self) -> Result<()> {
        let Some(leader) = self.view.leader else {
            return self.changed("No leader now to transfer from");
        };
        let Some(target) = self.single() else {
            return self.changed("Select exactly one node first");
        };
        let action = Ok(LabAction::Transfer(self.now(), leader, target));
        self.act(action, &format!("Asked {leader} to transfer to {target}"))
    }

    /// Asks whichever node leads now to hand its leadership to a target it chooses (ADR-0033).
    pub fn transfer_auto(&mut self) -> Result<()> {
        let Some(leader) = self.view.leader else {
            return self.changed("No leader now to transfer from");
        };
        let action = Ok(LabAction::AutoTransfer(self.now(), leader));
        self.act(
            action,
            &format!("Asked {leader} to transfer to a target it chooses"),
        )
    }

    fn send(&mut self, node: NodeId, command: &str) -> Result<()> {
        let text = super::text::strip(command).to_string();
        if text.is_empty() {
            return self.changed("Type a command first, for example x=1");
        }
        let success = if self.view.is_server(node) {
            format!("Sent {text} to {node}")
        } else {
            format!("Handed {text} to client {node}")
        };
        let action = LabAction::command(self.now(), node, &text);
        self.act(action, &success)
    }

    fn now(&self) -> SimTime {
        self.session.get().now()
    }

    fn status(&self, node: NodeId) -> Option<Status> {
        self.view.node(node).ok().map(|view| view.status)
    }

    fn single(&self) -> Option<NodeId> {
        if self.selection.len() == 1 {
            self.selection.first().copied()
        } else {
            None
        }
    }

    fn only(&self) -> Result<NodeId> {
        self.single()
            .ok_or_else(|| Error::State("Select exactly one node first".into()))
    }

    /// The selection as Java's `TreeSet.toString()` without its brackets, for example `n1, n3`.
    fn selection_text(&self) -> String {
        self.selection
            .iter()
            .map(NodeId::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// A control: like [`attempt`](Self::attempt); a control the session recorded starts a new branch and drops any
    /// recording ahead, even if the run then failed in it (ADR-0037). A control refused before it was recorded, or
    /// one that could not be built, keeps the recording.
    fn act(&mut self, action: Result<LabAction>, success: &str) -> Result<()> {
        let dropped = if self.ahead.is_some() { DROPPED } else { "" };
        let outcome = match action {
            Err(refused) => Err(refused),
            Ok(action) => match self.owned() {
                Err(failed) => Err(failed),
                Ok(()) => {
                    let Held::Owned(session) = &mut self.session else {
                        unreachable!("owned() replaced a lent session")
                    };
                    let applied = session.actions().len();
                    let outcome = session.apply(action);
                    if session.actions().len() != applied {
                        self.ahead = None;
                    }
                    outcome
                }
            },
        };
        self.attempt(outcome, &format!("{success}{dropped}"))
    }

    /// Along the recording ahead up to its end, then without actions; drops the recording once it is reached.
    fn forward_to(&mut self, tick: i64) -> Result<()> {
        self.owned()?;
        let Held::Owned(session) = &mut self.session else {
            unreachable!("owned() replaced a lent session")
        };
        if let Some(ahead) = &self.ahead {
            let ahead = ahead.get();
            let end = ahead.now().ticks() as i64;
            let along = tick.min(end);
            session.follow(&ahead.script()?, SimTime::new(along)?)?;
            if along == end {
                self.ahead = None;
            }
        }
        session.advance_to(SimTime::new(tick)?)
    }

    /// The session to move, replayed into one of the controller's own if it was only lent.
    fn owned(&mut self) -> Result<()> {
        if let Held::Borrowed(lent) = self.session {
            self.session = Held::Owned(Box::new(LabSession::replay(&lent.script()?)?));
        }
        Ok(())
    }

    /// A refused control becomes the message, as Java's `attempt` catches its two exceptions; other failures pass.
    fn attempt(&mut self, outcome: Result<()>, success: &str) -> Result<()> {
        match outcome {
            Ok(()) => self.changed(success),
            Err(Error::Argument(reason)) | Err(Error::State(reason)) => self.changed(&reason),
            Err(other) => Err(other),
        }
    }

    fn changed(&mut self, message: &str) -> Result<()> {
        self.message = message.to_string();
        self.view = self.session.get().view()?;
        Ok(())
    }
}

/// Java's `Integer.parseInt`: an optional sign and decimal digits within `i32`.
fn java_parse_int(text: &str) -> std::result::Result<i32, ()> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(());
    }
    text.parse::<i32>().map_err(|_| ())
}

#[cfg(test)]
mod tests {
    //! The clicks Java's `LabControllerTest` makes on the time axis, without the window.
    use super::*;

    fn fixture() -> LabScript {
        let file = format!(
            "{}/../src/test/fixtures/lab-session.script",
            env!("CARGO_MANIFEST_DIR")
        );
        LabScript::parse(&std::fs::read_to_string(file).unwrap()).unwrap()
    }

    #[test]
    fn a_click_back_keeps_the_run_ahead_and_stepping_follows_it() {
        let run = LabSession::replay(&fixture()).unwrap();
        let mut controller = LabController::over(&run).unwrap();
        controller.go_to(100).unwrap();
        assert_eq!(
            "Back at t=100; the run to t=200 is kept ahead",
            controller.message()
        );
        assert_eq!(Some(200), controller.ahead_to());
        assert_eq!(
            run.rewound_to(SimTime::new(100).unwrap())
                .unwrap()
                .view()
                .unwrap(),
            *controller.view()
        );
        // The axis shows the whole recording while the session is back.
        assert_eq!(
            TimeAxis::of_session(&run).unwrap(),
            controller.axis().unwrap()
        );
        controller.step(30).unwrap();
        assert_eq!(130, controller.view().now.ticks() as i64);
        controller.go_to(200).unwrap();
        assert_eq!(None, controller.ahead_to());
        assert_eq!(run.script().unwrap().format(), controller.script().unwrap());
        assert_eq!(run.view().unwrap(), *controller.view());
        // The lent run never moved.
        assert_eq!(200, run.now().ticks());
    }

    #[test]
    fn refusals_become_the_message_and_rewind_drops_the_recording() {
        let mut controller = LabController::following(&fixture()).unwrap();
        assert_eq!(0, controller.view().now.ticks());
        assert_eq!(Some(200), controller.ahead_to());
        controller.step(-1).unwrap();
        assert_eq!(
            "Cannot advance by a negative number of ticks",
            controller.message()
        );
        assert!(controller.go_to(-1).is_err());
        controller.go_to(60).unwrap();
        assert_eq!(3, controller.session().actions().len());
        controller.rewind(10).unwrap();
        assert_eq!(format!("Rewound to t=50{DROPPED}"), controller.message());
        assert_eq!(None, controller.ahead_to());
        controller.reset().unwrap();
        assert_eq!("New run", controller.message());
        assert!(controller.session().actions().is_empty());
    }
}

#[cfg(test)]
#[path = "controller_tests.rs"]
mod controls_tests;
