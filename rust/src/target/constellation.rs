//! Constellation's executor and the task that writes its results, as read from its source at the commits in
//! `constellation::Version` (ADR-0075). A real system stands beside the model, and
//! the harness that runs it is in Constellation's repository (EXP-0109).

use super::exec_strikes::{strikes, EVENTS};
use super::{Outputs, Predictable, Round, Scenario, Target, Widened};
use crate::app::run_file::Provenance;
use crate::constellation::outcome::outcome;
use crate::constellation::scenario::{
    self as exec, ExecScenario, DEFAULT_DEVICES, DEFAULT_HORIZON, DEFAULT_RECOVERIES,
};
use crate::constellation::Version;
use crate::differential::ModelRun;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::EventKind;
use crate::exploration::minimize::{array_mut, field_mut, k, last_event, len, set, Key, Search};
use crate::scenario::trace_json;

pub struct Executor;

impl Target for Executor {
    fn name(&self) -> &'static str {
        "constellation"
    }

    fn title(&self) -> &'static str {
        "Constellation"
    }

    fn models(&self) -> Vec<&'static str> {
        Version::ALL.map(Version::model).to_vec()
    }

    fn source(&self, model: &str) -> Option<&'static str> {
        Version::named(model).map(Version::source)
    }

    fn outcome_is(&self) -> &'static str {
        "The outcome is what each command answered: for a run ok or its error, its report, and the devices in \
         quarantine then; for a restore its error; for a task its exit status, and at the end the files of the folder."
    }

    fn check(&self, text: &str) -> Result<()> {
        ExecScenario::from_json(&Json::parse(text)?).map(|_| ())
    }

    fn open(&self, _file: &str, text: &str) -> Result<Box<dyn Scenario>> {
        Ok(Box::new(ExecScenario::from_json(&Json::parse(text)?)?))
    }

    fn explicit(&self, mut json: Json) -> Json {
        if json.get("horizon").is_none() {
            set(&mut json, &[k("horizon")], Json::int(DEFAULT_HORIZON));
        }
        for (key, value) in [
            ("devices", DEFAULT_DEVICES),
            ("recoveries", DEFAULT_RECOVERIES),
        ] {
            if json.get("cluster").is_some_and(|c| c.get(key).is_none()) {
                set(&mut json, &[k("cluster"), k(key)], Json::int(value));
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

/// `passes=1`: faults, commands, operations and values one at a time.
fn one_by_one(s: &mut Search<'_>) -> bool {
    let mut changed = s.remove_each("fewer-faults", "faults");
    changed |= s.remove_each("fewer-work", "workload");
    for key in ["operations", "outputs"] {
        changed |= fewer_in_cluster(s, key);
    }
    for i in 0..len(&s.current, "faults") {
        for (pass, key, floor) in [
            ("earlier-faults", "at", 1),
            ("earlier-calls", "number", 0),
            ("fewer-strikes", "times", 1),
            ("shorter-hangs", "waits", 1),
        ] {
            changed |= s.shrink(pass, &[k("faults"), Key::Index(i), k(key)], floor);
        }
    }
    for i in 0..len(&s.current, "workload") {
        changed |= s.shrink("earlier-work", &[k("workload"), Key::Index(i), k("at")], 1);
    }
    changed |= s.shrink("fewer-devices", &[k("cluster"), k("devices")], 2);
    let floor = last_event(&s.current) + 1;
    changed |= s.shrink("shorter-horizon", &[k("horizon")], floor);
    changed |= s.shrink("even-steps", &[k("conditions"), k("jitter")], 0);
    changed
}

/// Leaves out one entry after the other of a list in `cluster`, from its end. Without an operation, what it made is an
/// input for those that use it.
fn fewer_in_cluster(s: &mut Search<'_>, key: &str) -> bool {
    let mut changed = false;
    let count = s.current.get("cluster").map_or(0, |c| len(c, key));
    for i in (0..count).rev() {
        let mut candidate = s.current.clone();
        let entries = field_mut(&mut candidate, "cluster").and_then(|c| array_mut(c, key));
        if let Some(entries) = entries.filter(|e| e.len() > 1) {
            entries.remove(i);
            changed |= s.try_candidate("smaller-graph", format!("{key}[{i}] removed"), candidate);
        }
    }
    changed
}

impl Scenario for ExecScenario {
    fn name(&self) -> &str {
        &self.name
    }

    fn run(&self, _provenance: &Provenance) -> Result<Outputs> {
        let run = exec::run(self)?;
        let trace = run.network.trace();
        let trace_json = trace_json::lines(
            &trace_json::Header {
                name: &self.name,
                model: self.version.model(),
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
            strikes: strikes(trace, &self.faults),
            trace_sha256: run.trace_sha256,
            report: run.report,
        })
    }

    fn identity(&self) -> Vec<(&'static str, Json)> {
        vec![
            ("resolved", self.resolved()),
            ("model_source", Json::str(self.version.source())),
            (
                "randomness",
                Json::str("SplitMix64 keyed streams, seeded from the run's seed (ADR-0007): one for the ticks of each calculation, one for the order in which memory is freed"),
            ),
            (
                "scheduler",
                Json::str("logical ticks, each one call to a device or one use of a file and no length of time; events ordered by (time, insertion sequence), ties in insertion order (ADR-0001, ADR-0075)"),
            ),
        ]
    }

    fn predictable(&self) -> Option<&dyn Predictable> {
        Some(self)
    }
}

impl Predictable for ExecScenario {
    fn model(&self) -> &'static str {
        self.version.model()
    }

    fn source(&self) -> &'static str {
        self.version.source()
    }

    fn sweep(&self, runs: u64) -> Result<Vec<ModelRun>> {
        let mut out = Vec::with_capacity(runs as usize);
        for i in 0..runs as i64 {
            let mut scenario = self.clone();
            scenario.seed = self
                .seed
                .checked_add(i)
                .ok_or_else(|| Error::Argument("The seeds of the sweep overflow".into()))?;
            let run = exec::run(&scenario)?;
            let outcome = outcome(run.network.trace(), self.workload.len());
            out.push(ModelRun::of(&run.report, outcome));
        }
        Ok(out)
    }

    /// The same file under the other commit's model.
    fn read_as(&self, text: &str, model: &str) -> Result<Box<dyn Predictable>> {
        if Version::named(model).is_none() {
            return argument(format!(
                "model= names no Constellation model this build knows: {model}"
            ));
        }
        let mut json = Json::parse(text)?;
        set(&mut json, &[k("model")], Json::str(model));
        Ok(Box::new(ExecScenario::from_json(&json)?))
    }

    /// A sweep file moves a fault in time. Here a fault names the call it strikes, so there is no time to move.
    fn widen(&self, _sweep: &str, _file: &str, _sha256: &str) -> Result<Widened> {
        argument("A Constellation fault names its call, so sweep= has nothing to move")
    }
}
