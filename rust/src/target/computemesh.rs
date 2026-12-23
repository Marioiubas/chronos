//! ComputeMesh, as read from its source at the revisions in `computemesh::version`. The one target with a real system
//! beside it: its predictions are compared with what harnesses in ComputeMesh's repository observed.

use super::{components, strikes, Outputs, Predictable, Round, Scenario, Target, Widened};
use crate::app::run_file::Provenance;
use crate::computemesh::outcome::{exit_code, exit_code_of, outcome};
use crate::computemesh::scenario::{self as mesh, CmScenario, DEFAULT_HORIZON};
use crate::computemesh::sweep::SweepFile;
use crate::computemesh::{Config, Version};
use crate::differential::{ModelRun, EXIT_CODE, WAIT_EXIT_CODE};
use crate::error::{Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::EventKind;
use crate::exploration::minimize::{k, last_event, len, set, Key, Search};
use crate::scenario::trace_json;

pub struct Mesh;

impl Target for Mesh {
    fn name(&self) -> &'static str {
        "computemesh"
    }

    fn title(&self) -> &'static str {
        "ComputeMesh"
    }

    fn models(&self) -> Vec<&'static str> {
        Version::ALL.map(Version::name).to_vec()
    }

    fn source(&self, model: &str) -> Option<&'static str> {
        Version::named(model).map(Version::source)
    }

    /// `cmesh wait` (ADR-0053 §2).
    fn exit_code_of(&self) -> Option<fn(&str) -> Option<i64>> {
        Some(exit_code_of)
    }

    fn check(&self, text: &str) -> Result<()> {
        CmScenario::from_json(&Json::parse(text)?).map(|_| ())
    }

    fn open(&self, _file: &str, text: &str) -> Result<Box<dyn Scenario>> {
        Ok(Box::new(CmScenario::from_json(&Json::parse(text)?)?))
    }

    /// Makes the horizon and the worker count explicit, so that both can be reduced.
    fn explicit(&self, mut json: Json) -> Json {
        if json.get("horizon").is_none() {
            set(&mut json, &[k("horizon")], Json::int(DEFAULT_HORIZON));
        }
        if json.get("cluster").is_none() {
            set(&mut json, &[k("cluster")], Json::Object(Vec::new()));
        }
        if json.get("cluster").and_then(|c| c.get("workers")).is_none() {
            let workers = Config::default().workers;
            set(&mut json, &[k("cluster"), k("workers")], Json::int(workers));
        }
        json
    }

    fn reductions(&self) -> &'static [Round] {
        &[one_by_one, components::round]
    }

    fn events(&self) -> &'static [EventKind] {
        &strikes::EVENTS
    }

    fn size(&self, scenario: &Json) -> String {
        components::size(scenario)
    }
}

/// `passes=1` (ADR-0049): events, values and conditions one at a time.
fn one_by_one(s: &mut Search<'_>) -> bool {
    let mut changed = s.remove_each("fewer-faults", "faults");
    changed |= s.remove_each("fewer-work", "workload");
    for i in 0..len(&s.current, "faults") {
        changed |= s.shrink("earlier-faults", &[k("faults"), Key::Index(i), k("at")], 0);
    }
    for i in 0..len(&s.current, "workload") {
        changed |= s.shrink(
            "fewer-tasks",
            &[k("workload"), Key::Index(i), k("submit"), k("tasks")],
            1,
        );
    }
    let floor = last_event(&s.current) + 1;
    changed |= s.shrink("shorter-horizon", &[k("horizon")], floor);
    changed |= s.shrink("fewer-workers", &[k("cluster"), k("workers")], 1);
    changed |= s.shrink("calmer-network", &[k("conditions"), k("loss")], 0);
    changed |= s.shrink("calmer-network", &[k("conditions"), k("jitter")], 0);
    changed
}

impl Scenario for CmScenario {
    fn name(&self) -> &str {
        &self.name
    }

    /// The trace's text is hashed as a run file's would be, but not written (ADR-0047).
    fn run(&self, _provenance: &Provenance) -> Result<Outputs> {
        let scenario = self;
        let run = mesh::run(scenario)?;
        let trace = run.network.trace();
        let trace_json = trace_json::lines(
            &trace_json::Header {
                name: &scenario.name,
                model: scenario.version.name(),
                seed: scenario.seed,
                trace_sha256: &run.trace_sha256,
                trace_lines: run.trace_lines,
            },
            trace,
        );
        Ok(Outputs {
            run_file: None,
            trace_lines: run.trace_lines,
            trace_sha256: run.trace_sha256.clone(),
            trace_json,
            events: trace.len(),
            strikes: strikes::strikes(scenario, trace),
            report: run.report,
        })
    }

    fn identity(&self) -> Vec<(&'static str, Json)> {
        let scenario = self;
        vec![
            ("resolved", scenario.resolved()),
            (
                "model_source",
                Json::str(scenario.version.source()),
            ),
            (
                "randomness",
                Json::str("SplitMix64 keyed streams, one per independent consumer, seeded from the run's seed (ADR-0007)"),
            ),
            (
                "scheduler",
                Json::str("logical ticks of 250 ms of simulated time; events ordered by (time, insertion sequence), ties in insertion order (ADR-0001, ADR-0047)"),
            ),
        ]
    }

    fn predictable(&self) -> Option<&dyn Predictable> {
        Some(self)
    }
}

impl Predictable for CmScenario {
    fn model(&self) -> &'static str {
        self.version.name()
    }

    fn source(&self) -> &'static str {
        self.version.source()
    }

    fn sweep(&self, runs: u64) -> Result<Vec<ModelRun>> {
        let scenario = self;
        let mut out = Vec::with_capacity(runs as usize);
        for i in 0..runs as i64 {
            let mut s = scenario.clone();
            s.seed = scenario
                .seed
                .checked_add(i)
                .ok_or_else(|| Error::Argument("The seeds of the sweep overflow".into()))?;
            let run = mesh::run(&s)?;
            let outcome = outcome(run.network.trace());
            let mut model_run = ModelRun::of(&run.report, outcome);
            if scenario.version.rules().exit_code {
                let (status, code) = exit_code(&model_run.outcome, !scenario.has_service());
                // An invariant of the documented CLI contract, derived by the model from the outcome.
                model_run
                    .checks
                    .push((EXIT_CODE.into(), "invariant".into(), status.into()));
                if let Some(code) = code {
                    model_run.measurements.push((WAIT_EXIT_CODE.into(), code));
                }
            }
            out.push(model_run);
        }
        Ok(out)
    }

    fn read_as(&self, text: &str, model: &str) -> Result<Box<dyn Predictable>> {
        Ok(Box::new(CmScenario::read_as(
            text,
            model_override(model, self)?,
        )?))
    }

    fn widen(&self, sweep: &str, file: &str, sha256: &str) -> Result<Widened> {
        let declared = SweepFile::parse(sweep)?;
        let variants = declared.apply(self, file, sha256)?;
        Ok(Widened {
            decision: declared.decision,
            reason: declared.reason,
            fault: declared.fault,
            variants: variants
                .into_iter()
                .map(|(offset, s)| (offset, Box::new(s) as Box<dyn Predictable>))
                .collect(),
        })
    }
}

/// The version `model=NAME` asks `predict` to read a scenario with (ADR-0054): a revision of the model of the same
/// source, so that the prediction keeps the scenario file, and its SHA-256, that the real runs realized.
fn model_override(name: &str, scenario: &CmScenario) -> Result<Version> {
    let Some(version) = Version::named(name) else {
        return Err(Error::Argument(format!(
            "model= names no ComputeMesh model this build knows: {name}"
        )));
    };
    if version.source() != scenario.version.source() {
        return Err(Error::Argument(format!(
            "model={name} reads {}, but the scenario's model {} reads {}; a different revision needs its own scenario",
            version.source(),
            scenario.version.name(),
            scenario.version.source()
        )));
    }
    Ok(version)
}
