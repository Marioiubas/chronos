//! CodeProof's transparency log, as read from its source at the commit in `codeproof::MODEL_SOURCE` (ADR-0069). A real
//! system stands beside the model, but no harness has run it yet.

use super::log_strikes::{strikes, EVENTS};
use super::{Outputs, Predictable, Round, Scenario, Target, Widened};
use crate::app::run_file::Provenance;
use crate::codeproof::outcome::outcome;
use crate::codeproof::scenario::{
    self as log, LogScenario, DEFAULT_HORIZON, DEFAULT_LOCK_WAIT, DEFAULT_WRITERS,
};
use crate::codeproof::{MODEL, MODEL_SOURCE};
use crate::differential::ModelRun;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::EventKind;
use crate::exploration::minimize::{k, last_event, len, set, Key, Search};
use crate::scenario::trace_json;

pub struct Log;

impl Target for Log {
    fn name(&self) -> &'static str {
        "codeproof"
    }

    fn title(&self) -> &'static str {
        "CodeProof"
    }

    fn models(&self) -> Vec<&'static str> {
        vec![MODEL]
    }

    fn source(&self, model: &str) -> Option<&'static str> {
        (model == MODEL).then_some(MODEL_SOURCE)
    }

    fn outcome_is(&self) -> &'static str {
        "The outcome is each command's exit status, what audit verify-log would say of the log, and its entries' \
         sequence numbers, rebuilt from the trace's notes."
    }

    fn check(&self, text: &str) -> Result<()> {
        LogScenario::from_json(&Json::parse(text)?).map(|_| ())
    }

    fn open(&self, _file: &str, text: &str) -> Result<Box<dyn Scenario>> {
        Ok(Box::new(LogScenario::from_json(&Json::parse(text)?)?))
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

impl Scenario for LogScenario {
    fn name(&self) -> &str {
        &self.name
    }

    fn run(&self, _provenance: &Provenance) -> Result<Outputs> {
        let run = log::run(self)?;
        let trace = run.network.trace();
        let trace_json = trace_json::lines(
            &trace_json::Header {
                name: &self.name,
                model: MODEL,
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
            ("model_source", Json::str(MODEL_SOURCE)),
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

impl Predictable for LogScenario {
    fn model(&self) -> &'static str {
        MODEL
    }

    fn source(&self) -> &'static str {
        MODEL_SOURCE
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
            let outcome = outcome(run.network.trace(), self.workload.len());
            out.push(ModelRun::of(&run.report, outcome));
        }
        Ok(out)
    }

    fn read_as(&self, text: &str, model: &str) -> Result<Box<dyn Predictable>> {
        if model != MODEL {
            return argument(format!(
                "model= names no CodeProof model this build knows: {model}"
            ));
        }
        Ok(Box::new(LogScenario::from_json(&Json::parse(text)?)?))
    }

    /// A sweep file moves a fault in time. Here a fault names the step it strikes, so there is no time to move.
    fn widen(&self, _sweep: &str, _file: &str, _sha256: &str) -> Result<Widened> {
        argument("A CodeProof fault names its step, so sweep= has nothing to move")
    }
}
