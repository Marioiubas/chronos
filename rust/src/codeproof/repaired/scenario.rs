//! What strikes the writers of the repaired log, in a `chronos-scenario/1` file. The rest of the file is read as for the
//! older model.

use super::super::check::Checked;
use super::super::scenario::{ticks_of, when_of, LogScenario, Model};
use super::super::When;
use super::check;
use super::host::Host;
use super::writer::{Strike, Writer};
use super::{RepairedLog, Step, MODEL, MODEL_SOURCE};
use crate::core::NodeId;
use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::network::{NodeBehavior, TraceEvent};
use crate::scenario::fields::text;
use std::cell::RefCell;
use std::rc::Rc;

pub const LIMITATIONS: [&str; 8] = [
    "One finite seeded run of a simulation: evidence about this run, not a proof for all runs.",
    "The model is a reading of CodeProof's source at one commit, not its code; a failure here is a reason to read and test the real code, not a finding about it.",
    "A tick is one step, an operation on a file. Ticks give an order and the three waits of the source a length; nothing here says how long a step takes or how likely an order is.",
    "Hashes and signatures are assumed to work. Every logged decision sets a layer's floor, as for a gate without --sign-key.",
    "A writer killed during a write leaves half the text. Losing power, interrupts, links to the log, several hosts, a reused process id and releases up to rc.7 on the same log are not modeled.",
    "An error of the disk strikes one step once. Every gate has a --decision-out of its own.",
    "A revoked key given to a gate is refused as in --log's own check; checkpoints, witnesses and keyrings are not modeled.",
    "A not_exercised check had nothing to examine in this run; it is not a pass. A hypothesis is reported but does not decide the verdict.",
];

fn step_of(entry: &Json, key: &str) -> Result<Step> {
    let name = text(entry, key)?;
    match Step::named(&name) {
        Some(step) => Ok(step),
        None => argument(format!(
            "Unknown step {name}; the steps are {}",
            Step::ALL.map(Step::word).join(", ")
        )),
    }
}

fn words(which: fn(Step) -> bool) -> String {
    let named: Vec<&str> = Step::ALL
        .into_iter()
        .filter(|s| which(*s))
        .map(Step::word)
        .collect();
    named.join(", ")
}

impl Model for Strike {
    type Log = RepairedLog;
    const NAME: &'static str = MODEL;
    const SOURCE: &'static str = MODEL_SOURCE;
    const LIMITATIONS: &'static [&'static str] = &LIMITATIONS;
    const FAULTS: &'static [(&'static str, &'static [&'static str])] = &[
        ("kill", &["at", "kind", "node", "before", "during", "after"]),
        ("pause", &["at", "kind", "node", "before", "ticks"]),
        ("fail", &["at", "kind", "node", "step"]),
    ];

    fn read(kind: &str, entry: &Json, at: i64) -> Result<Strike> {
        let whole = |step: Step, when: When| {
            if step == Step::WriteNewline && (kind, when) != ("kill", When::Before) {
                return argument(
                    "write-newline is the end of one write with the entry: only a kill comes before it",
                );
            }
            Ok(step)
        };
        match kind {
            "pause" => Ok(Strike::Pause {
                at,
                before: whole(step_of(entry, "before")?, When::Before)?,
                ticks: ticks_of(entry)?,
            }),
            "fail" => {
                let step = step_of(entry, "step")?;
                if !step.can_fail() {
                    return argument(format!(
                        "An error of the disk strikes one of {}, not {}",
                        words(Step::can_fail),
                        step.word()
                    ));
                }
                Ok(Strike::Fail { at, step })
            }
            _ => {
                let when = when_of(entry)?;
                let step = whole(step_of(entry, when.word())?, when)?;
                if when == When::During && !step.is_cut_short() {
                    return argument(format!(
                        "Nothing of the step {} can be half done; only {} can",
                        step.word(),
                        words(Step::is_cut_short)
                    ));
                }
                if when == When::After && step == Step::Exit {
                    return argument("After its exit a writer cannot be killed");
                }
                Ok(Strike::Kill { at, when, step })
            }
        }
    }

    fn written(&self) -> (i64, &'static str, Vec<(&'static str, Json)>) {
        match *self {
            Strike::Kill { at, when, step } => {
                (at, "kill", vec![(when.word(), Json::str(step.word()))])
            }
            Strike::Pause { at, before, ticks } => (
                at,
                "pause",
                vec![
                    ("before", Json::str(before.word())),
                    ("ticks", Json::int(ticks)),
                ],
            ),
            Strike::Fail { at, step } => (at, "fail", vec![("step", Json::str(step.word()))]),
        }
    }

    fn writers(
        scenario: &LogScenario<Strike>,
    ) -> impl FnMut(NodeId) -> Box<dyn NodeBehavior<RepairedLog>> + '_ {
        let host = Rc::new(RefCell::new(Host::default()));
        move |id| {
            let own = scenario.strikes().filter(|(node, _)| *node == id);
            Box::new(Writer::new(
                Rc::clone(&host),
                scenario.lock_wait,
                scenario.jitter,
                own.map(|(_, strike)| strike).collect(),
            ))
        }
    }

    fn check(trace: &[TraceEvent<RepairedLog>], scenario: &LogScenario<Strike>) -> Checked {
        check::check(trace, scenario.strikes().count())
    }

    fn outcome(trace: &[TraceEvent<RepairedLog>], commands: usize) -> String {
        super::outcome::outcome(trace, commands)
    }
}
