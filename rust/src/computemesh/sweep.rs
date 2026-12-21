//! A `chronos-sweep/1` file (ADR-0055): one declared widening of a ComputeMesh prediction's sweep. It names a
//! scenario by its SHA-256, one fault of it exactly as written, and the tick offsets that fault is also predicted
//! at, with the decision record that allowed it and the reason. `predict ... sweep=FILE` runs every seed at every
//! offset.
//!
//! The file is a reviewed record, not a convenience: everything about it is checked, and anything wider than one
//! tick either way needs its own decision.

use super::scenario::{CmScenario, Fault};
use crate::error::{Error, Result};
use crate::evidence::Json;

pub const SWEEP_SCHEMA: &str = "chronos-sweep/1";

/// The widest offset a sweep file may declare, in ticks either way (ADR-0055, question 2).
pub const MAX_OFFSET: i64 = 1;

const KEYS: [&str; 6] = [
    "schema",
    "scenario",
    "scenario_sha256",
    "perturbations",
    "decision",
    "reason",
];

/// A sweep file, read and checked on its own (before it meets its scenario).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SweepFile {
    /// The scenario's file name, without a directory.
    pub scenario: String,
    pub scenario_sha256: String,
    /// The fault as the scenario writes it.
    pub fault: Json,
    /// Distinct, ascending, with 0 among them.
    pub offsets: Vec<i64>,
    /// `ADR-NNNN`.
    pub decision: String,
    pub reason: String,
}

fn refuse<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Argument(message.into()))
}

fn text(json: &Json, key: &str) -> Result<String> {
    match json.get(key).and_then(Json::as_str) {
        Some(s) if !s.trim().is_empty() => Ok(s.to_string()),
        _ => refuse(format!("A sweep file needs {key} as a non-empty string")),
    }
}

/// The same JSON with every object's keys in order, so two spellings of one fault compare equal.
fn normalized(json: &Json) -> Json {
    match json {
        Json::Object(fields) => {
            let mut fields: Vec<(String, Json)> = fields
                .iter()
                .map(|(k, v)| (k.clone(), normalized(v)))
                .collect();
            fields.sort_by(|a, b| a.0.cmp(&b.0));
            Json::Object(fields)
        }
        Json::Array(items) => Json::Array(items.iter().map(normalized).collect()),
        other => other.clone(),
    }
}

impl SweepFile {
    pub fn parse(text_of_file: &str) -> Result<SweepFile> {
        let json = Json::parse(text_of_file)?;
        let Json::Object(fields) = &json else {
            return refuse(format!("A {SWEEP_SCHEMA} file is one JSON object"));
        };
        for (key, _) in fields {
            if !KEYS.contains(&key.as_str()) {
                return refuse(format!(
                    "Unknown key {key} in a sweep file; the keys are {}",
                    KEYS.join(", ")
                ));
            }
        }
        if json.get("schema").and_then(Json::as_str) != Some(SWEEP_SCHEMA) {
            return refuse(format!("A sweep file's schema must be {SWEEP_SCHEMA}"));
        }
        let scenario = text(&json, "scenario")?;
        if scenario.contains('/') || scenario.contains('\\') {
            return refuse("A sweep file names its scenario by file name, without a directory");
        }
        let scenario_sha256 = text(&json, "scenario_sha256")?;
        if scenario_sha256.len() != 64
            || !scenario_sha256
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        {
            return refuse("A sweep file's scenario_sha256 must be 64 lower-case hex digits");
        }
        let decision = text(&json, "decision")?;
        let digits = decision.strip_prefix("ADR-").unwrap_or("");
        if digits.len() != 4 || !digits.chars().all(|c| c.is_ascii_digit()) {
            return refuse(format!(
                "A sweep file's decision must name the decision record that allowed it, as ADR-NNNN, not {decision}"
            ));
        }
        let reason = text(&json, "reason")?;
        let Some(perturbations) = json.get("perturbations").and_then(Json::as_array) else {
            return refuse("A sweep file needs perturbations as an array");
        };
        let [perturbation] = perturbations else {
            return refuse(format!(
                "A sweep file declares exactly one perturbation, not {}; more than one needs its own decision",
                perturbations.len()
            ));
        };
        let Json::Object(keys) = perturbation else {
            return refuse("A perturbation is an object of fault and offsets");
        };
        for (key, _) in keys {
            if key != "fault" && key != "offsets" {
                return refuse(format!(
                    "Unknown key {key} in a perturbation; the keys are fault and offsets"
                ));
            }
        }
        let fault = match perturbation.get("fault") {
            Some(fault @ Json::Object(_)) => normalized(fault),
            _ => return refuse("A perturbation needs fault as an object"),
        };
        let Some(listed) = perturbation.get("offsets").and_then(Json::as_array) else {
            return refuse("A perturbation needs offsets as an array of whole ticks");
        };
        let mut offsets = Vec::with_capacity(listed.len());
        for entry in listed {
            let Some(offset) = entry.as_int() else {
                return refuse("An offset is a whole number of ticks");
            };
            if offset.abs() > i128::from(MAX_OFFSET) {
                return refuse(format!(
                    "An offset of {offset} ticks is wider than {MAX_OFFSET} either way (ADR-0055); a wider sweep needs its own decision"
                ));
            }
            let offset = offset as i64;
            if offsets.contains(&offset) {
                return refuse(format!("The offset {offset} is listed twice"));
            }
            offsets.push(offset);
        }
        if !offsets.contains(&0) {
            return refuse(
                "A sweep's offsets must include 0: the scenario as written is always predicted",
            );
        }
        if offsets.len() < 2 {
            return refuse("A sweep with only the offset 0 widens nothing; leave it out");
        }
        offsets.sort_unstable();
        Ok(SweepFile {
            scenario,
            scenario_sha256,
            fault,
            offsets,
            decision,
            reason,
        })
    }

    /// The scenario at each offset, in the order of the offsets. Refuses a scenario other than the one the file
    /// names (by file name and SHA-256), a fault the scenario does not write exactly, and an offset that moves the
    /// fault outside 1 to the horizon or onto or past another fault with the same target.
    pub fn apply(
        &self,
        scenario: &CmScenario,
        scenario_file: &str,
        scenario_sha256: &str,
    ) -> Result<Vec<(i64, CmScenario)>> {
        if scenario_file != self.scenario {
            return refuse(format!(
                "The sweep file is for the scenario {}, not {scenario_file}",
                self.scenario
            ));
        }
        if scenario_sha256 != self.scenario_sha256 {
            return refuse(format!(
                "The sweep file names the scenario SHA-256 {}, but {scenario_file} has {scenario_sha256}; a changed scenario needs its sweep reviewed again",
                self.scenario_sha256
            ));
        }
        let matching: Vec<usize> = scenario
            .faults
            .iter()
            .enumerate()
            .filter(|(_, f)| normalized(&f.to_json()) == self.fault)
            .map(|(i, _)| i)
            .collect();
        let [index] = matching.as_slice() else {
            return refuse(format!(
                "The sweep's fault {} must be in the scenario exactly once, as written; it is there {} times",
                self.fault.compact(),
                matching.len()
            ));
        };
        let fault: &Fault = &scenario.faults[*index];
        let mut out = Vec::with_capacity(self.offsets.len());
        for &offset in &self.offsets {
            let at = fault.at() + offset;
            if !(1..=scenario.horizon).contains(&at) {
                return refuse(format!(
                    "The offset {offset} moves the fault to tick {at}, outside 1 to the horizon {}",
                    scenario.horizon
                ));
            }
            if let Some(target) = fault.target() {
                for (i, other) in scenario.faults.iter().enumerate() {
                    if i == *index || other.target().as_deref() != Some(target.as_str()) {
                        continue;
                    }
                    let before = other.at().cmp(&fault.at());
                    let after = other.at().cmp(&at);
                    if offset != 0 && (before != after || after == std::cmp::Ordering::Equal) {
                        return refuse(format!(
                            "The offset {offset} moves the fault to tick {at}, onto or past another fault on {target} at tick {}",
                            other.at()
                        ));
                    }
                }
            }
            let mut moved = scenario.clone();
            moved.faults[*index] = fault.with_at(at);
            out.push((offset, moved));
        }
        Ok(out)
    }
}
