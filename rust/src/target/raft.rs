//! The educational Raft of `consensus`. It is Chronos's own model and stands for no real system, so nothing can be
//! predicted for it or compared with it. Its scenarios are one-run plans and may name scripts, which `app` reads.

use super::{Outputs, Scenario, Target};
use crate::app::catalog;
use crate::app::experiments::Loaded;
use crate::app::report::input_json;
use crate::app::run_commands::Scenarios;
use crate::app::run_file::Provenance;
use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::evidence::Json;
use crate::exploration::minimize::{cluster_tokens, field_mut, k, set, Search};
use crate::scenario::{trace_json, InvariantReport, ScenarioFile};

pub struct Raft;

impl Target for Raft {
    fn name(&self) -> &'static str {
        "raft"
    }

    fn title(&self) -> &'static str {
        "Raft"
    }

    fn models(&self) -> Vec<&'static str> {
        vec!["raft"]
    }

    fn source(&self, _model: &str) -> Option<&'static str> {
        None
    }

    fn check(&self, text: &str) -> Result<()> {
        ScenarioFile::parse(text).map(|_| ())
    }

    fn open(&self, file: &str, text: &str) -> Result<Box<dyn Scenario>> {
        let scenario = ScenarioFile::parse(text)?;
        let (runner, inputs) = catalog::runner_and_inputs(&scenario.plan, file)?;
        let loaded = Loaded {
            plan: scenario.plan.clone(),
            runner,
            file: file.to_string(),
            text: scenario.plan_text.clone(),
            inputs,
        };
        Ok(Box::new(RaftScenario { scenario, loaded }))
    }

    fn reduce(&self, s: &mut Search<'_>) -> bool {
        let mut changed = s.shrink("calmer-network", &[k("conditions"), k("loss")], 0);
        changed |= s.shrink("calmer-network", &[k("conditions"), k("jitter")], 0);
        if s.current
            .get("conditions")
            .and_then(|c| c.get("drift"))
            .is_some()
        {
            let mut candidate = s.current.clone();
            if let Some(Json::Object(fields)) = field_mut(&mut candidate, "conditions") {
                fields.retain(|(k, _)| k != "drift");
            }
            if s.try_candidate(
                "calmer-network",
                "remove conditions.drift".into(),
                candidate,
            ) {
                changed = true;
            } else {
                changed |= s.shrink("calmer-network", &[k("conditions"), k("drift")], 0);
            }
        }
        // The cluster line: drop each token, then lower each whole-number value.
        let mut i = 0;
        loop {
            let tokens = cluster_tokens(&s.current);
            if i >= tokens.len() {
                break;
            }
            let mut rest = tokens.clone();
            let removed = rest.remove(i);
            let mut candidate = s.current.clone();
            set(&mut candidate, &[k("cluster")], Json::str(rest.join(" ")));
            if s.try_candidate(
                "fewer-options",
                format!("remove cluster token {removed}"),
                candidate,
            ) {
                changed = true;
            } else {
                i += 1;
            }
        }
        for i in 0..cluster_tokens(&s.current).len() {
            loop {
                let tokens = cluster_tokens(&s.current);
                let Some((key, value)) = tokens[i].split_once('=') else {
                    break;
                };
                let Ok(x) = value.parse::<i128>() else {
                    break;
                };
                let mut tries = vec![1, x / 2, x - 1];
                tries.retain(|&v| v >= 1 && v < x);
                tries.dedup();
                let mut kept = false;
                for v in tries {
                    let mut next = tokens.clone();
                    next[i] = format!("{key}={v}");
                    let mut candidate = s.current.clone();
                    set(&mut candidate, &[k("cluster")], Json::str(next.join(" ")));
                    if s.try_candidate(
                        "smaller-values",
                        format!("cluster {key}={x} -> {v}"),
                        candidate,
                    ) {
                        kept = true;
                        changed = true;
                        break;
                    }
                }
                if !kept {
                    break;
                }
            }
        }
        changed
    }
}

/// A scenario file with the one-run plan it stands for and the scripts that plan reads.
struct RaftScenario {
    scenario: ScenarioFile,
    loaded: Loaded,
}

impl Scenario for RaftScenario {
    fn name(&self) -> &str {
        &self.scenario.name
    }

    fn run(&self, provenance: &Provenance) -> Result<Outputs> {
        let (scenario, loaded) = (&self.scenario, &self.loaded);
        let runs = loaded.plan.runs();
        let [spec] = runs.as_slice() else {
            return Err(Error::State(format!(
                "A scenario is one run, not {}",
                runs.len()
            )));
        };
        let executed = Scenarios::of(loaded)?.execute(spec)?;
        let file = executed.file(provenance, true)?;
        let trace = executed.run.cluster.network().trace();
        let violations = executed.run.cluster.violations()?;
        let report = InvariantReport::of(
            &scenario.name,
            &scenario.model,
            &scenario.scenario,
            scenario.seed,
            &file.trace_digest,
            trace,
            &violations,
        );
        let trace_json = trace_json::lines(
            &trace_json::Header {
                name: &scenario.name,
                model: &scenario.model,
                seed: scenario.seed,
                trace_sha256: &file.trace_digest,
                trace_lines: file.trace_lines,
            },
            trace,
        );
        Ok(Outputs {
            run_file: Some(file.format()?),
            trace_lines: file.trace_lines,
            trace_sha256: file.trace_digest.clone(),
            trace_json,
            events: trace.len(),
            report,
        })
    }

    fn identity(&self) -> Vec<(&'static str, Json)> {
        let (scenario, loaded) = (&self.scenario, &self.loaded);
        let plan = &loaded.plan;
        vec![
            (
                "plan",
                Json::object([
                    ("file", Json::Null),
                    ("bytes", Json::int(loaded.text.len() as u64)),
                    (
                        "sha256",
                        Json::str(sha256::hex_digest(loaded.text.as_bytes())),
                    ),
                    ("text", Json::str(&loaded.text)),
                ]),
            ),
            (
                "inputs",
                Json::Array(loaded.inputs.iter().map(input_json).collect()),
            ),
            ("resolved", scenario.resolved()),
            ("canonical", Json::str(plan.format())),
            (
                "randomness",
                Json::str("SplitMix64 keyed streams, one per independent consumer, seeded from the run's seed (ADR-0007)"),
            ),
            (
                "scheduler",
                Json::str("logical ticks; events ordered by (time, insertion sequence), ties in insertion order (ADR-0001)"),
            ),
        ]
    }
}
