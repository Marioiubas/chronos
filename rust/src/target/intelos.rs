//! IntelligenceOS's decisions from its ledger, as read from its source at the commits in `intelos::Version` (ADR-0076).
//! A real system stands beside the model. The harness that will run it belongs in IntelligenceOS's repository.

use super::control_strikes::{strikes, EVENTS};
use super::{Outputs, Predictable, Round, Scenario, Target, Widened};
use crate::app::run_file::Provenance;
use crate::differential::ModelRun;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::EventKind;
use crate::exploration::minimize::{array_mut, field_mut, k, last_event, len, set, Key, Search};
use crate::intelos::outcome::outcome;
use crate::intelos::scenario::{self as control, ControlScenario, DEFAULT_HORIZON};
use crate::intelos::Version;
use crate::scenario::trace_json;

pub struct ControlPlane;

impl Target for ControlPlane {
    fn name(&self) -> &'static str {
        "intelligenceos"
    }

    fn title(&self) -> &'static str {
        "IntelligenceOS"
    }

    fn models(&self) -> Vec<&'static str> {
        Version::ALL.map(Version::model).to_vec()
    }

    fn source(&self, model: &str) -> Option<&'static str> {
        Version::named(model).map(Version::source)
    }

    fn outcome_is(&self) -> &'static str {
        "The outcome is what each command answered: recorded, unchanged, refused with its reason, a verdict, or for a \
         request the model that served it or why none did; and at the end which model each deployment name serves."
    }

    fn check(&self, text: &str) -> Result<()> {
        ControlScenario::from_json(&Json::parse(text)?).map(|_| ())
    }

    fn open(&self, _file: &str, text: &str) -> Result<Box<dyn Scenario>> {
        Ok(Box::new(ControlScenario::from_json(&Json::parse(text)?)?))
    }

    fn explicit(&self, mut json: Json) -> Json {
        if json.get("horizon").is_none() {
            set(&mut json, &[k("horizon")], Json::int(DEFAULT_HORIZON));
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
    changed |= fewer_commands(s);
    for i in 0..len(&s.current, "faults") {
        for (pass, key, floor) in [
            ("earlier-faults", "at", 1),
            ("earlier-steps", "number", 0),
            ("shorter-pauses", "ticks", 1),
        ] {
            changed |= s.shrink(pass, &[k("faults"), Key::Index(i), k(key)], floor);
        }
    }
    for i in 0..len(&s.current, "workload") {
        changed |= s.shrink("earlier-work", &[k("workload"), Key::Index(i), k("at")], 1);
    }
    let floor = last_event(&s.current) + 1;
    changed |= s.shrink("shorter-horizon", &[k("horizon")], floor);
    changed |= s.shrink("even-steps", &[k("conditions"), k("jitter")], 0);
    changed
}

/// Leaves out one command after the other, from the last. Faults and rollbacks name commands by their number: those of
/// later ones move with them, and a command that something names stays.
fn fewer_commands(s: &mut Search<'_>) -> bool {
    let mut changed = false;
    for i in (0..len(&s.current, "workload")).rev() {
        let mut candidate = s.current.clone();
        if let Some(entries) = array_mut(&mut candidate, "workload") {
            entries.remove(i);
        }
        if without(&mut candidate, i as i128 + 1) {
            changed |= s.try_candidate("fewer-work", format!("workload[{i}] removed"), candidate);
        }
    }
    changed
}

/// Moves the numbers of the commands after this one, or says that something names it.
fn without(json: &mut Json, gone: i128) -> bool {
    let mut free = true;
    let mut moved = |entry: Option<&mut Json>, key: &str| {
        if let Some(Json::Int(number)) = entry.and_then(|e| field_mut(e, key)) {
            free &= *number != gone;
            *number -= i128::from(*number > gone);
        }
    };
    for fault in array_mut(json, "faults").into_iter().flatten() {
        moved(Some(fault), "command");
    }
    for work in array_mut(json, "workload").into_iter().flatten() {
        moved(field_mut(work, "rollback"), "saw");
    }
    free
}

impl Scenario for ControlScenario {
    fn name(&self) -> &str {
        &self.name
    }

    fn run(&self, _provenance: &Provenance) -> Result<Outputs> {
        let run = control::run(self)?;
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
                Json::str("SplitMix64 keyed streams, seeded from the run's seed (ADR-0007): one for the ticks of each step"),
            ),
            (
                "scheduler",
                Json::str("logical ticks, each one step of a program and no length of time; events ordered by (time, insertion sequence), ties in insertion order (ADR-0001, ADR-0076)"),
            ),
        ]
    }

    fn predictable(&self) -> Option<&dyn Predictable> {
        Some(self)
    }
}

impl Predictable for ControlScenario {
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
            let run = control::run(&scenario)?;
            let outcome = outcome(run.network.trace(), self.workload.len());
            out.push(ModelRun::of(&run.report, outcome));
        }
        Ok(out)
    }

    /// The same file under the other commit's model.
    fn read_as(&self, text: &str, model: &str) -> Result<Box<dyn Predictable>> {
        if Version::named(model).is_none() {
            return argument(format!(
                "model= names no IntelligenceOS model this build knows: {model}"
            ));
        }
        let mut json = Json::parse(text)?;
        set(&mut json, &[k("model")], Json::str(model));
        Ok(Box::new(ControlScenario::from_json(&json)?))
    }

    /// A sweep file moves a fault in time. Here a kill and a pause name the step they strike.
    fn widen(&self, _sweep: &str, _file: &str, _sha256: &str) -> Result<Widened> {
        argument("An IntelligenceOS fault names its step, so sweep= has nothing to move")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exploration::minimize::minimize;

    fn start() -> Json {
        Json::parse(
            r#"{"schema":"chronos-scenario/1","name":"s","model":"intelos-control-f9a021b","scenario":"s","seed":5,
            "conditions":{"jitter":3,"loss":0},"cluster":{"models":[{"name":"a"},{"name":"b"}]},"workload":[
            {"at":1,"node":"n1","approve":{}},{"at":20,"node":"n1","evaluate":{"model":"a","result":"pass"}},
            {"at":30,"node":"n1","gate":{}},{"at":60,"node":"n1","deploy":{"model":"a"}},
            {"at":80,"node":"n1","gate":{}},{"at":100,"node":"n1","rollback":{"saw":4}}],
            "faults":[{"at":7,"kind":"pause","command":6,"before":"append","number":1,"ticks":9},
            {"at":9,"kind":"clock","by":50},{"at":3,"kind":"kill","command":4,"before":"say"}]}"#,
        )
        .unwrap()
    }

    fn list<'a>(json: &'a Json, key: &str) -> &'a [Json] {
        json.get(key).and_then(Json::as_array).unwrap()
    }

    fn number(json: &Json, key: &str) -> i128 {
        json.get(key).and_then(Json::as_int).unwrap()
    }

    /// What the last command is stays the same through every candidate: a rollback that saw a deployment, and a pause
    /// that strikes it.
    fn still_means_the_same(json: &Json) -> bool {
        let work = list(json, "workload");
        let Some(saw) = work.iter().find_map(|w| w.get("rollback")?.get("saw")) else {
            return false;
        };
        let at = |number: i128| &work[number as usize - 1];
        let pause = list(json, "faults")
            .iter()
            .find(|f| f.get("kind").and_then(Json::as_str) == Some("pause"));
        at(saw.as_int().unwrap()).get("deploy").is_some()
            && pause.is_some_and(|f| at(number(f, "command")).get("rollback").is_some())
    }

    #[test]
    fn the_smallest_file_that_still_means_the_same() {
        let round = ControlPlane.reductions()[0];
        let mut refused = Vec::new();
        let small = minimize(&ControlPlane, round, start(), 500, |json| {
            let read = ControlScenario::from_json(json);
            refused.extend(read.as_ref().err().map(Error::to_string));
            read.map_err(|e| e.to_string())?;
            Ok(usize::from(still_means_the_same(json)))
        });
        assert!(!small.budget_spent);
        // No candidate names a command that is not there.
        assert!(refused.is_empty(), "{refused:?}");
        let work = list(&small.scenario, "workload");
        assert_eq!(work.len(), 2);
        assert_eq!(number(work[1].get("rollback").unwrap(), "saw"), 1);
        let faults = list(&small.scenario, "faults");
        assert_eq!(faults.len(), 1);
        let pause = ["at", "command", "number", "ticks"].map(|key| number(&faults[0], key));
        assert_eq!(pause, [1, 2, 0, 1]);
        assert_eq!(
            number(small.scenario.get("conditions").unwrap(), "jitter"),
            0
        );
        assert!(number(&small.scenario, "horizon") < 100);
    }

    #[test]
    fn the_horizon_is_written_and_the_seeds_follow() {
        let json = ControlPlane.explicit(start());
        assert_eq!(number(&json, "horizon"), i128::from(DEFAULT_HORIZON));
        let scenario = ControlScenario::from_json(&json).unwrap();
        let swept = scenario.sweep(6).unwrap();
        let seeds: Vec<i64> = swept.iter().map(|run| run.seed).collect();
        assert_eq!(seeds, [5, 6, 7, 8, 9, 10]);
    }

    #[test]
    fn a_file_is_read_as_the_other_commit_and_as_nothing_else() {
        let scenario = ControlScenario::from_json(&start()).unwrap();
        let text = start().compact();
        let other = scenario.read_as(&text, "intelos-control-209ae9f").unwrap();
        assert_eq!(other.model(), "intelos-control-209ae9f");
        let refused = scenario.read_as(&text, "intelos-control-1").err().unwrap();
        assert!(refused
            .to_string()
            .contains("names no IntelligenceOS model"));
    }
}
