//! NeuralSurgeon's run records and adapter registry, as read from its source at the commits in
//! `neuralsurgeon::Version` (ADR-0073). A real system stands beside the model; the harness that runs it is in NeuralSurgeon's `tests/chronos-run`.

use super::run_strikes::{strikes, EVENTS};
use super::{Outputs, Predictable, Round, Scenario, Target, Widened};
use crate::app::run_file::Provenance;
use crate::differential::ModelRun;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::EventKind;
use crate::exploration::minimize::{k, last_event, len, set, Key, Search};
use crate::neuralsurgeon::outcome::outcome;
use crate::neuralsurgeon::scenario::{
    self as record, RunScenario, CLUSTER, DEFAULT_HORIZON, DEFAULT_SCHEDULER,
};
use crate::neuralsurgeon::Version;
use crate::scenario::trace_json;

pub struct RunRecord;

impl Target for RunRecord {
    fn name(&self) -> &'static str {
        "neuralsurgeon"
    }

    fn title(&self) -> &'static str {
        "NeuralSurgeon"
    }

    fn models(&self) -> Vec<&'static str> {
        Version::ALL.map(Version::model).to_vec()
    }

    fn source(&self, model: &str) -> Option<&'static str> {
        Version::named(model).map(Version::source)
    }

    fn outcome_is(&self) -> &'static str {
        "The outcome is how each command ended, what each run directory says of itself (status, steps with recorded \
         numbers, steps counted as lost, findings), and the registered adapters, rebuilt from the trace's notes."
    }

    fn check(&self, text: &str) -> Result<()> {
        RunScenario::from_json(&Json::parse(text)?).map(|_| ())
    }

    fn open(&self, _file: &str, text: &str) -> Result<Box<dyn Scenario>> {
        Ok(Box::new(RunScenario::from_json(&Json::parse(text)?)?))
    }

    fn explicit(&self, mut json: Json) -> Json {
        if json.get("horizon").is_none() {
            set(&mut json, &[k("horizon")], Json::int(DEFAULT_HORIZON));
        }
        if json.get("cluster").is_none() {
            set(&mut json, &[k("cluster")], Json::Object(Vec::new()));
        }
        let numbers = CLUSTER.map(|(key, _, default)| (key, Json::int(default)));
        let scheduler = [("scheduler", Json::str(DEFAULT_SCHEDULER))];
        for (key, value) in numbers.into_iter().chain(scheduler) {
            if json.get("cluster").and_then(|c| c.get(key)).is_none() {
                set(&mut json, &[k("cluster"), k(key)], value);
            }
        }
        json
    }

    fn reductions(&self) -> &'static [Round] {
        &[one_by_one]
    }

    fn events(&self) -> &'static [EventKind] {
        &EVENTS
    }
}

/// `passes=1`: faults, commands and values one at a time.
fn one_by_one(s: &mut Search<'_>) -> bool {
    let mut changed = s.remove_each("fewer-faults", "faults");
    changed |= s.remove_each("fewer-work", "workload");
    for i in 0..len(&s.current, "faults") {
        changed |= s.shrink("earlier-faults", &[k("faults"), Key::Index(i), k("at")], 1);
        let ticks = [k("faults"), Key::Index(i), k("ticks")];
        changed |= s.shrink("shorter-pauses", &ticks, 1);
        // A place: a step of the training, a snapshot or a part. They move with the training.
        for key in ["number", "until_number"] {
            changed |= s.shrink("earlier-places", &[k("faults"), Key::Index(i), k(key)], 0);
        }
    }
    for i in 0..len(&s.current, "workload") {
        changed |= s.shrink("earlier-work", &[k("workload"), Key::Index(i), k("at")], 1);
        for command in ["train", "resume"] {
            let after = [
                k("workload"),
                Key::Index(i),
                k(command),
                k("end"),
                k("after"),
            ];
            changed |= s.shrink("earlier-ends", &after, 0);
        }
    }
    for (pass, key, floor) in [
        ("fewer-steps", "steps", 1),
        ("fewer-nodes", "nodes", 1),
        ("fewer-snapshots-kept", "keep_snapshots", 1),
    ] {
        changed |= s.shrink(pass, &[k("cluster"), k(key)], floor);
    }
    let floor = last_event(&s.current) + 1;
    changed |= s.shrink("shorter-horizon", &[k("horizon")], floor);
    changed |= s.shrink("even-steps", &[k("conditions"), k("jitter")], 0);
    changed
}

impl Scenario for RunScenario {
    fn name(&self) -> &str {
        &self.name
    }

    fn run(&self, _provenance: &Provenance) -> Result<Outputs> {
        let run = record::run(self)?;
        let trace = run.network.trace();
        let trace_json = trace_json::lines(
            &trace_json::Header {
                name: &self.name,
                model: self.settings.version.model(),
                seed: self.seed,
                trace_sha256: &run.trace_sha256,
                trace_lines: run.trace_lines,
            },
            trace,
        );
        Ok(Outputs {
            run_file: None,
            trace_lines: run.trace_lines,
            trace_json,
            events: trace.len(),
            strikes: strikes(trace),
            trace_sha256: run.trace_sha256,
            report: run.report,
        })
    }

    fn identity(&self) -> Vec<(&'static str, Json)> {
        vec![
            ("resolved", self.resolved()),
            ("model_source", Json::str(self.settings.version.source())),
            (
                "randomness",
                Json::str("SplitMix64 keyed streams, one per program, seeded from the run's seed (ADR-0007): the extra ticks of each step"),
            ),
            (
                "scheduler",
                Json::str("logical ticks, each one step of a thread and no length of time; events ordered by (time, insertion sequence), ties in insertion order (ADR-0001, ADR-0073)"),
            ),
        ]
    }

    fn predictable(&self) -> Option<&dyn Predictable> {
        Some(self)
    }
}

impl Predictable for RunScenario {
    fn model(&self) -> &'static str {
        self.settings.version.model()
    }

    fn source(&self) -> &'static str {
        self.settings.version.source()
    }

    fn sweep(&self, runs: u64) -> Result<Vec<ModelRun>> {
        let mut out = Vec::with_capacity(runs as usize);
        for i in 0..runs as i64 {
            let mut scenario = self.clone();
            scenario.seed = self
                .seed
                .checked_add(i)
                .ok_or_else(|| Error::Argument("The seeds of the sweep overflow".into()))?;
            let run = record::run(&scenario)?;
            let outcome = outcome(run.network.trace(), self.workload.len());
            out.push(ModelRun::of(&run.report, outcome));
        }
        Ok(out)
    }

    /// The same file under the other commit's model.
    fn read_as(&self, text: &str, model: &str) -> Result<Box<dyn Predictable>> {
        if Version::named(model).is_none() {
            return argument(format!(
                "model= names no NeuralSurgeon model this build knows: {model}"
            ));
        }
        let mut json = Json::parse(text)?;
        set(&mut json, &[k("model")], Json::str(model));
        Ok(Box::new(RunScenario::from_json(&json)?))
    }

    /// A sweep file moves a fault in time. Here a fault names the step it strikes, so there is no time to move.
    fn widen(&self, _sweep: &str, _file: &str, _sha256: &str) -> Result<Widened> {
        argument("A NeuralSurgeon fault names its step, so sweep= has nothing to move")
    }
}
