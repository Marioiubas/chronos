//! The systems this build has a model of, behind one interface (ADR-0066 P2). A command asks the registry for the
//! target a scenario or an observation names, and never matches on a model itself.
//!
//! The interface holds only what Raft and ComputeMesh already share. A target adds no file format: scenarios,
//! observations, predictions and reports are the shared ones, and a target that needs more proposes a new version of
//! them. A harness for a real system stays in that system's repository; Chronos starts no process.

mod authority_strikes;
mod codeproof;
mod components;
mod computemesh;
mod constellation;
mod control_strikes;
mod exec_strikes;
mod intelos;
mod log_strikes;
mod neuralsurgeon;
mod raft;
mod run_strikes;
mod sandbox;
mod strikes;

#[cfg(test)]
mod tests;

use crate::app::run_file::Provenance;
use crate::differential::ModelRun;
use crate::error::{Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::EventKind;
use crate::exploration::minimize::Search;
use crate::scenario::InvariantReport;

/// The targets of this build. Models are listed in this order.
pub static ALL: Targets = Targets(&[
    &raft::Raft,
    &computemesh::Mesh,
    &codeproof::Log,
    &sandbox::Authority,
    &neuralsurgeon::RunRecord,
    &constellation::Executor,
    &intelos::ControlPlane,
]);

/// What the outcome of a target that runs jobs is.
pub const JOB_OUTCOME: &str =
    "The outcome is the final status of each task as a client would list it, rebuilt from the trace's notes.";

/// One round of a set of reductions; true if any candidate was kept.
pub type Round = fn(&mut Search<'_>) -> bool;

/// A system with a model in Chronos.
pub trait Target: Sync {
    /// The name an observation's `system.name` gives, such as `computemesh`.
    fn name(&self) -> &'static str;

    /// The name in sentences and in the evidence class of its observations, such as `ComputeMesh`.
    fn title(&self) -> &'static str;

    /// The names a scenario may give as its `model`, oldest first.
    fn models(&self) -> Vec<&'static str>;

    /// The source revision a model was read from; `None` for a model that reads no other system's source.
    fn source(&self, model: &str) -> Option<&'static str>;

    /// Whether there is a real system beside the model, so that harnesses may observe it and `predict` may be asked
    /// about it. The scenarios of such a target are [`Predictable`].
    fn observable(&self) -> bool {
        self.models().into_iter().any(|m| self.source(m).is_some())
    }

    /// What a prediction's `outcome` is, for the prediction's limitations.
    fn outcome_is(&self) -> &'static str {
        JOB_OUTCOME
    }

    /// The documented exit status of the target's own wait command for one job's part of an outcome, if it has such a
    /// command. Without one, observations of the target may not report `exit_codes`.
    fn exit_code_of(&self) -> Option<fn(&str) -> Option<i64>> {
        None
    }

    /// Reads a scenario and refuses an invalid one, without reading any other file.
    fn check(&self, text: &str) -> Result<()>;

    /// Reads a scenario ready to run. `file` names it, and places the files it may refer to.
    fn open(&self, file: &str, text: &str) -> Result<Box<dyn Scenario>>;

    /// A scenario with every value written out that a reduction may lower.
    fn explicit(&self, scenario: Json) -> Json {
        scenario
    }

    /// The sets of reductions `minimize` may use: `passes=1` is the first. A set never changes once a result names it;
    /// a better one is added after it.
    fn reductions(&self) -> &'static [Round];

    /// The events a `chronos-space/2` file may place in this target's scenarios (ADR-0066 P4).
    fn events(&self) -> &'static [EventKind] {
        &[]
    }

    /// What the later sets print about a scenario's size, beside what every target's scenario has.
    fn size(&self, _scenario: &Json) -> String {
        String::new()
    }
}

/// A scenario of some target, read and checked.
pub trait Scenario {
    fn name(&self) -> &str;

    /// Runs it once.
    fn run(&self, provenance: &Provenance) -> Result<Outputs>;

    /// What the evidence manifest records beside the scenario file itself: the resolved values, the source, the order.
    fn identity(&self) -> Vec<(&'static str, Json)>;

    /// For the scenarios of an [`observable`](Target::observable) target.
    fn predictable(&self) -> Option<&dyn Predictable> {
        None
    }
}

/// What `predict` needs of a scenario.
pub trait Predictable {
    fn model(&self) -> &'static str;

    fn source(&self) -> &'static str;

    /// The runs of the seeds `seed`, `seed + 1`, ..., everything else as written.
    fn sweep(&self, runs: u64) -> Result<Vec<ModelRun>>;

    /// The same scenario text read under another model of the same source (ADR-0054).
    fn read_as(&self, text: &str, model: &str) -> Result<Box<dyn Predictable>>;

    /// The scenario at each offset a `chronos-sweep/1` file declares for it (ADR-0055).
    fn widen(&self, sweep: &str, file: &str, sha256: &str) -> Result<Widened>;
}

/// A sweep file applied to its scenario.
pub struct Widened {
    pub decision: String,
    pub reason: String,
    pub fault: Json,
    /// Each offset with the scenario it gives.
    pub variants: Vec<(i64, Box<dyn Predictable>)>,
}

/// What a run gives, before anything is written: built from the run alone, so the same scenario gives the same bytes
/// on every build but for the run file's provenance line and seal. Only Raft has a run file (ADR-0047).
pub struct Outputs {
    pub run_file: Option<String>,
    pub trace_lines: usize,
    pub trace_sha256: String,
    pub trace_json: String,
    pub events: usize,
    pub report: InvariantReport,
    /// Empty for a target without [`events`](Target::events).
    pub strikes: Vec<Strike>,
}

/// An event of a run, and the state it struck, in the target's own words.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Strike {
    pub event: &'static str,
    pub state: String,
}

impl Strike {
    pub fn new(event: &'static str, state: String) -> Strike {
        Strike { event, state }
    }
}

/// A list of targets. Commands use [`ALL`]; tests also use lists of their own.
#[derive(Clone, Copy)]
pub struct Targets(pub &'static [&'static dyn Target]);

impl Targets {
    pub fn models(&self) -> Vec<&'static str> {
        self.0.iter().flat_map(|t| t.models()).collect()
    }

    /// The target with this model.
    pub fn of_model(&self, model: &str) -> Option<&'static dyn Target> {
        let has = |t: &&&'static dyn Target| t.models().contains(&model);
        self.0.iter().find(has).copied()
    }

    /// The targets with a real system.
    pub fn observable(&self) -> impl Iterator<Item = &'static dyn Target> {
        self.0.iter().copied().filter(|t| t.observable())
    }

    /// The target whose real system has this name.
    pub fn observed(&self, system: &str) -> Option<&'static dyn Target> {
        self.observable().find(|t| t.name() == system)
    }

    /// The target of a scenario file. One without a `model` goes to the first target, whose reader says what is
    /// missing.
    pub fn of_scenario(&self, text: &str) -> Result<&'static dyn Target> {
        let json = Json::parse(text)?;
        match json.get("model") {
            Some(Json::Str(model)) => self
                .of_model(model)
                .ok_or_else(|| Error::Argument(self.unknown(model))),
            _ => Ok(self.0[0]),
        }
    }

    /// The refusal of a model no target has.
    pub fn unknown(&self, model: &str) -> String {
        format!(
            "Unknown model {model}; this build knows {}",
            self.models().join(", ")
        )
    }
}
