//! CodeProof's transparency log, as read from its source at the commit in `codeproof::MODEL_SOURCE` (ADR-0069) and, after
//! its repair, at the one in `codeproof::repaired::MODEL_SOURCE` (ADR-0077). A real system stands beside the models, and
//! the harnesses that run it are in CodeProof's repository.

use super::log_strikes::{Struck, EVENTS};
use super::{Outputs, Predictable, Round, Scenario, Target, Widened};
use crate::app::run_file::Provenance;
use crate::codeproof::repaired;
use crate::codeproof::scenario::{
    self as log, LogScenario, Model, DEFAULT_HORIZON, DEFAULT_LOCK_WAIT, DEFAULT_WRITERS,
};
use crate::codeproof::writer;
use crate::differential::ModelRun;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::EventKind;
use crate::exploration::minimize::{k, last_event, len, set, Key, Search};
use crate::scenario::trace_json;

pub struct Log;

/// What strikes the writers of each model.
type First = writer::Strike;
type Repaired = repaired::writer::Strike;

/// A scenario file under the model it names.
fn read(text: &str) -> Result<Box<dyn Both>> {
    let json = Json::parse(text)?;
    Ok(match json.get("model").and_then(Json::as_str) {
        Some(Repaired::NAME) => Box::new(LogScenario::<Repaired>::read(&json)?),
        _ => Box::new(LogScenario::<First>::read(&json)?),
    })
}

trait Both: Scenario + Predictable {
    fn scenario(self: Box<Self>) -> Box<dyn Scenario>;
    fn predictable(self: Box<Self>) -> Box<dyn Predictable>;
}

impl<S: Model + Struck> Both for LogScenario<S> {
    fn scenario(self: Box<Self>) -> Box<dyn Scenario> {
        self
    }

    fn predictable(self: Box<Self>) -> Box<dyn Predictable> {
        self
    }
}

impl Target for Log {
    fn name(&self) -> &'static str {
        "codeproof"
    }

    fn title(&self) -> &'static str {
        "CodeProof"
    }

    fn models(&self) -> Vec<&'static str> {
        vec![First::NAME, Repaired::NAME]
    }

    fn source(&self, model: &str) -> Option<&'static str> {
        match model {
            First::NAME => Some(First::SOURCE),
            Repaired::NAME => Some(Repaired::SOURCE),
            _ => None,
        }
    }

    fn outcome_is(&self) -> &'static str {
        "The outcome is each command's exit status, what audit verify-log would say of the log, and its entries' \
         sequence numbers, rebuilt from the trace's notes."
    }

    fn check(&self, text: &str) -> Result<()> {
        read(text).map(|_| ())
    }

    fn open(&self, _file: &str, text: &str) -> Result<Box<dyn Scenario>> {
        Ok(read(text)?.scenario())
    }

    fn explicit(&self, mut json: Json) -> Json {
        if json.get("horizon").is_none() {
            set(&mut json, &[k("horizon")], Json::int(DEFAULT_HORIZON));
        }
        if json.get("cluster").is_none() {
            set(&mut json, &[k("cluster")], Json::Object(Vec::new()));
        }
        for (key, value) in [
            ("writers", DEFAULT_WRITERS),
            ("lock_wait", DEFAULT_LOCK_WAIT),
        ] {
            if json.get("cluster").and_then(|c| c.get(key)).is_none() {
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

/// `passes=1`: faults, commands and values one at a time.
fn one_by_one(s: &mut Search<'_>) -> bool {
    let mut changed = s.remove_each("fewer-faults", "faults");
    changed |= s.remove_each("fewer-work", "workload");
    for i in 0..len(&s.current, "faults") {
        changed |= s.shrink("earlier-faults", &[k("faults"), Key::Index(i), k("at")], 1);
        let ticks = [k("faults"), Key::Index(i), k("ticks")];
        changed |= s.shrink("shorter-pauses", &ticks, 1);
    }
    for i in 0..len(&s.current, "workload") {
        changed |= s.shrink("earlier-work", &[k("workload"), Key::Index(i), k("at")], 1);
    }
    let floor = last_event(&s.current) + 1;
    changed |= s.shrink("shorter-horizon", &[k("horizon")], floor);
    changed |= s.shrink("fewer-writers", &[k("cluster"), k("writers")], 1);
    changed |= s.shrink("shorter-lock-wait", &[k("cluster"), k("lock_wait")], 0);
    changed |= s.shrink("even-steps", &[k("conditions"), k("jitter")], 0);
    changed
}

impl<S: Model + Struck> Scenario for LogScenario<S> {
    fn name(&self) -> &str {
        &self.name
    }

    fn run(&self, _provenance: &Provenance) -> Result<Outputs> {
        let run = log::run(self)?;
        let trace = run.network.trace();
        let trace_json = trace_json::lines(
            &trace_json::Header {
                name: &self.name,
                model: S::NAME,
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
            strikes: S::strikes(trace),
            trace_sha256: run.trace_sha256,
            report: run.report,
        })
    }

    fn identity(&self) -> Vec<(&'static str, Json)> {
        vec![
            ("resolved", self.resolved()),
            ("model_source", Json::str(S::SOURCE)),
            (
                "randomness",
                Json::str("SplitMix64 keyed streams, one per writer, seeded from the run's seed (ADR-0007): the extra ticks of each step"),
            ),
            (
                "scheduler",
                Json::str("logical ticks, each one step of a writer and no length of time; events ordered by (time, insertion sequence), ties in insertion order (ADR-0001, ADR-0069)"),
            ),
        ]
    }

    fn predictable(&self) -> Option<&dyn Predictable> {
        Some(self)
    }
}

impl<S: Model + Struck> Predictable for LogScenario<S> {
    fn model(&self) -> &'static str {
        S::NAME
    }

    fn source(&self) -> &'static str {
        S::SOURCE
    }

    fn sweep(&self, runs: u64) -> Result<Vec<ModelRun>> {
        let mut out = Vec::with_capacity(runs as usize);
        for i in 0..runs as i64 {
            let mut scenario = self.clone();
            scenario.seed = self
                .seed
                .checked_add(i)
                .ok_or_else(|| Error::Argument("The seeds of the sweep overflow".into()))?;
            let run = log::run(&scenario)?;
            let outcome = S::outcome(run.network.trace(), self.workload.len());
            out.push(ModelRun::of(&run.report, outcome));
        }
        Ok(out)
    }

    /// The same file under the other model. It refuses a file with a step that its CodeProof does not have.
    fn read_as(&self, text: &str, model: &str) -> Result<Box<dyn Predictable>> {
        if Log.source(model).is_none() {
            return argument(format!(
                "model= names no CodeProof model this build knows: {model}"
            ));
        }
        let mut json = Json::parse(text)?;
        set(&mut json, &[k("model")], Json::str(model));
        Ok(read(&json.pretty())?.predictable())
    }

    /// A sweep file moves a fault in time. Here a fault names the step it strikes, so there is no time to move.
    fn widen(&self, _sweep: &str, _file: &str, _sha256: &str) -> Result<Widened> {
        argument("A CodeProof fault names its step, so sweep= has nothing to move")
    }
}
