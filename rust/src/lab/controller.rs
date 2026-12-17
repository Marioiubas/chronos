//! The time-axis part of the laboratory's controller (ADR-0037), the port of what Java's `ui.LabController` does
//! without Swing and without its selection buttons: Step, Rewind, Reset, a click on the time axis ([`go_to`]), the
//! recording a click back keeps ahead, and opening a recorded run ([`following`]). `axis-check` drives it as a student
//! clicking the axis would.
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
use super::script::LabScript;
use super::session::LabSession;
use super::view::ClusterView;
use crate::core::SimTime;
use crate::error::{argument, Error, Result};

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

pub struct LabController<'a> {
    session: Held<'a>,
    /// The run left by the latest click back on the axis, or none.
    ahead: Option<Held<'a>>,
    view: ClusterView,
    message: String,
}

impl<'a> LabController<'a> {
    pub fn new(session: LabSession) -> Result<LabController<'static>> {
        let view = session.view()?;
        Ok(LabController {
            session: Held::Owned(Box::new(session)),
            ahead: None,
            view,
            message: String::new(),
        })
    }

    /// A controller over `session`, which it reads but never moves.
    pub fn over(session: &'a LabSession) -> Result<LabController<'a>> {
        Ok(LabController {
            session: Held::Borrowed(session),
            ahead: None,
            view: session.view()?,
            message: String::new(),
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
