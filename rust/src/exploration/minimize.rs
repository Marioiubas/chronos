//! ADR-0049: shrinking a scenario while one check keeps failing. The passes and their order are fixed; each candidate
//! is tested by a caller-supplied run, so this module never runs a simulation itself.

use crate::evidence::Json;
use crate::target::{Round, Target};

/// The default number of candidate runs.
pub const BUDGET: usize = 2_000;

/// One candidate and what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub step: usize,
    pub pass: &'static str,
    pub change: String,
    /// `kept`, `rejected`, or `invalid`.
    pub result: &'static str,
    /// The target's violations in the candidate's run; 0 for an invalid candidate.
    pub violations: usize,
}

/// The outcome of a minimization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Minimized {
    pub scenario: Json,
    pub steps: Vec<Step>,
    pub budget_spent: bool,
}

/// Tests a candidate: the target check's violations in its run, or an error for one the reader refuses.
type Test<'a> = dyn FnMut(&Json) -> Result<usize, String> + 'a;

/// A search for a smaller scenario. A target's reductions use it to try candidates.
pub struct Search<'a> {
    pub current: Json,
    test: &'a mut Test<'a>,
    steps: Vec<Step>,
    budget: usize,
}

impl Search<'_> {
    fn out_of_budget(&self) -> bool {
        self.steps.len() >= self.budget
    }

    /// Tests a candidate; keeps it when the target still fails.
    pub fn try_candidate(&mut self, pass: &'static str, change: String, candidate: Json) -> bool {
        if self.out_of_budget() || candidate == self.current {
            return false;
        }
        let (result, violations) = match (self.test)(&candidate) {
            Err(_) => ("invalid", 0),
            Ok(0) => ("rejected", 0),
            Ok(n) => ("kept", n),
        };
        self.steps.push(Step {
            step: self.steps.len() + 1,
            pass,
            change,
            result,
            violations,
        });
        if result == "kept" {
            self.current = candidate;
            true
        } else {
            false
        }
    }

    /// Lowers the whole number at `path` towards `lo`: the bound, then half, then one less, until none is kept.
    pub fn shrink(&mut self, pass: &'static str, path: &[Key], lo: i128) -> bool {
        let mut any = false;
        loop {
            let Some(x) = get(&self.current, path).and_then(Json::as_int) else {
                return any;
            };
            let mut tries = vec![lo, x / 2, x - 1];
            tries.retain(|&v| v >= lo && v < x);
            tries.dedup();
            let mut kept = false;
            for v in tries {
                let mut candidate = self.current.clone();
                if !set(&mut candidate, path, Json::Int(v)) {
                    break;
                }
                if self.try_candidate(pass, format!("{} {x} -> {v}", describe(path)), candidate) {
                    kept = true;
                    any = true;
                    break;
                }
            }
            if !kept {
                return any;
            }
        }
    }

    /// Removes each element of the array at `key`, in turn.
    pub fn remove_each(&mut self, pass: &'static str, key: &str) -> bool {
        let mut any = false;
        let mut i = 0;
        loop {
            let Some(items) = self.current.get(key).and_then(Json::as_array) else {
                return any;
            };
            if i >= items.len() {
                return any;
            }
            let removed = items[i].compact();
            let mut candidate = self.current.clone();
            if let Some(Json::Array(list)) = field_mut(&mut candidate, key) {
                list.remove(i);
            }
            if self.try_candidate(pass, format!("remove {key}[{i}] {removed}"), candidate) {
                any = true;
            } else {
                i += 1;
            }
        }
    }
}

/// A step in a path: an object key or an array index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Field(String),
    Index(usize),
}

pub fn k(name: &str) -> Key {
    Key::Field(name.to_string())
}

fn describe(path: &[Key]) -> String {
    let mut out = String::new();
    for key in path {
        match key {
            Key::Field(f) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(f);
            }
            Key::Index(i) => out.push_str(&format!("[{i}]")),
        }
    }
    out
}

fn get<'a>(json: &'a Json, path: &[Key]) -> Option<&'a Json> {
    let mut node = json;
    for key in path {
        node = match key {
            Key::Field(f) => node.get(f)?,
            Key::Index(i) => node.as_array()?.get(*i)?,
        };
    }
    Some(node)
}

pub fn field_mut<'a>(json: &'a mut Json, key: &str) -> Option<&'a mut Json> {
    match json {
        Json::Object(fields) => fields.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

pub fn array_mut<'a>(json: &'a mut Json, key: &str) -> Option<&'a mut Vec<Json>> {
    match field_mut(json, key) {
        Some(Json::Array(items)) => Some(items),
        _ => None,
    }
}

pub fn set(json: &mut Json, path: &[Key], value: Json) -> bool {
    let Some((last, parents)) = path.split_last() else {
        return false;
    };
    let mut node = json;
    for key in parents {
        node = match (key, node) {
            (Key::Field(f), Json::Object(fields)) => {
                match fields.iter_mut().find(|(k, _)| k == f) {
                    Some((_, v)) => v,
                    None => return false,
                }
            }
            (Key::Index(i), Json::Array(items)) => match items.get_mut(*i) {
                Some(v) => v,
                None => return false,
            },
            _ => return false,
        };
    }
    match (last, node) {
        (Key::Field(f), Json::Object(fields)) => {
            match fields.iter_mut().find(|(k, _)| k == f) {
                Some((_, v)) => *v = value,
                None => fields.push((f.clone(), value)),
            }
            true
        }
        (Key::Index(i), Json::Array(items)) if *i < items.len() => {
            items[*i] = value;
            true
        }
        _ => false,
    }
}

pub fn len(json: &Json, key: &str) -> usize {
    json.get(key)
        .and_then(Json::as_array)
        .map_or(0, <[Json]>::len)
}

/// The last tick any fault or workload entry names.
pub fn last_event(json: &Json) -> i128 {
    ["faults", "workload"]
        .iter()
        .flat_map(|key| json.get(key).and_then(Json::as_array).unwrap_or(&[]).iter())
        .filter_map(|e| e.get("at").and_then(Json::as_int))
        .max()
        .unwrap_or(0)
}

/// Shrinks `scenario` (a whole `chronos-scenario/1` object) with one set of the target's reductions while `test` reports
/// violations of the check that must keep failing. `test` returns their number in a candidate's run, or an error for a
/// candidate the reader refuses.
pub fn minimize<F>(
    target: &dyn Target,
    round: Round,
    scenario: Json,
    budget: usize,
    mut test: F,
) -> Minimized
where
    F: FnMut(&Json) -> Result<usize, String>,
{
    let mut search = Search {
        current: target.explicit(scenario),
        test: &mut test,
        steps: Vec::new(),
        budget,
    };
    while round(&mut search) && !search.out_of_budget() {}
    let budget_spent = search.out_of_budget();
    Minimized {
        scenario: search.current,
        steps: search.steps,
        budget_spent,
    }
}

/// The options of a Raft scenario's cluster line.
pub fn cluster_tokens(json: &Json) -> Vec<String> {
    json.get("cluster")
        .and_then(Json::as_str)
        .unwrap_or("")
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// The sizes `minimize` prints before and after.
pub fn size(json: &Json) -> String {
    let tasks: i128 = json
        .get("workload")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|w| {
            w.get("submit")
                .and_then(|s| s.get("tasks"))
                .and_then(Json::as_int)
        })
        .sum();
    let int = |path: &[Key]| {
        get(json, path)
            .and_then(Json::as_int)
            .map_or("-".to_string(), |v| v.to_string())
    };
    format!(
        "faults={} workload={} tasks={tasks} horizon={} workers={} loss={} jitter={} cluster_tokens={}",
        len(json, "faults"),
        len(json, "workload"),
        int(&[k("horizon")]),
        int(&[k("cluster"), k("workers")]),
        int(&[k("conditions"), k("loss")]),
        int(&[k("conditions"), k("jitter")]),
        cluster_tokens(json).len()
    )
}
