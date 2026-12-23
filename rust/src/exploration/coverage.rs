//! ADR-0066 P4: what the runs of a `chronos-space/2` space covered. It says which cases were tried in the model. It is
//! not a measure of correctness, so it gives counts and never a share.

use super::{Outcome, Space};
use crate::error::Result;
use crate::experiment::ResultTable;
use std::collections::{BTreeMap, BTreeSet};

/// A combination that is not a valid scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub run: String,
    pub schedule: String,
    pub reason: String,
}

/// One row per skipped run.
pub fn skipped_table<'a>(skipped: impl Iterator<Item = &'a Skipped>) -> Result<ResultTable> {
    ResultTable::new(
        ["run", "schedule", "reason"].map(String::from).to_vec(),
        skipped
            .map(|s| {
                let reason = s.reason.replace([',', '"', '\n'], ";");
                vec![s.run.clone(), s.schedule.clone(), reason]
            })
            .collect(),
    )
}

pub fn distinct_traces(outcomes: &[Outcome]) -> usize {
    let traces: BTreeSet<&str> = outcomes.iter().map(|o| o.trace_sha256.as_str()).collect();
    traces.len()
}

/// The counts of the space, then each check with the runs that exercised it, then each event with each state it struck
/// in at least one run. `found` counts those runs that found the target.
pub fn table(space: &Space, outcomes: &[Outcome], skipped: usize) -> Result<ResultTable> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut add = |item: &str, name: &str, state: &str, runs: u64, found: Option<u64>| {
        rows.push(vec![
            item.into(),
            name.into(),
            state.into(),
            runs.to_string(),
            found.map_or(String::new(), |f| f.to_string()),
        ]);
    };
    let found = |o: &Outcome| u64::from(o.found);
    if let Some(generate) = &space.generate {
        add("space", "combinations", "", generate.combinations, None);
        add("space", "schedules", "", generate.len() as u64, None);
    }
    add("space", "skipped-runs", "", skipped as u64, None);
    let total = outcomes.iter().map(found).sum();
    add("space", "runs", "", outcomes.len() as u64, Some(total));
    let traces = distinct_traces(outcomes) as u64;
    add("space", "distinct-traces", "", traces, None);
    // Checks in the order of the report.
    let mut order: Vec<&str> = Vec::new();
    let mut checks: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    let mut events: BTreeMap<(&str, &str), (u64, u64)> = BTreeMap::new();
    for o in outcomes {
        for (id, exercised) in &o.exercised {
            if !checks.contains_key(id.as_str()) {
                order.push(id);
            }
            let count = checks.entry(id).or_default();
            if *exercised {
                *count = (count.0 + 1, count.1 + found(o));
            }
        }
        for strike in &o.strikes {
            let count = events.entry((strike.event, &strike.state)).or_default();
            *count = (count.0 + 1, count.1 + found(o));
        }
    }
    for id in order {
        let (runs, found) = checks[id];
        add("check-exercised", id, "", runs, Some(found));
    }
    for ((event, state), (runs, found)) in events {
        add("event-struck", event, state, runs, Some(found));
    }
    ResultTable::new(
        ["item", "name", "state", "runs", "found"]
            .map(String::from)
            .to_vec(),
        rows,
    )
}
