//! ADR-0049: shrinking a scenario while one check keeps failing. The passes and their order are fixed; each candidate
//! is tested by a caller-supplied run, so this module never runs a simulation itself.

use crate::evidence::Json;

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

struct Search<'a, F: FnMut(&Json) -> Result<usize, String>> {
    current: Json,
    test: &'a mut F,
    steps: Vec<Step>,
    budget: usize,
}

impl<F: FnMut(&Json) -> Result<usize, String>> Search<'_, F> {
    fn out_of_budget(&self) -> bool {
        self.steps.len() >= self.budget
    }

    /// Tests a candidate; keeps it when the target still fails.
    fn try_candidate(&mut self, pass: &'static str, change: String, candidate: Json) -> bool {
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
    fn shrink(&mut self, pass: &'static str, path: &[Key], lo: i128) -> bool {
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
    fn remove_each(&mut self, pass: &'static str, key: &str) -> bool {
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

fn k(name: &str) -> Key {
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

fn field_mut<'a>(json: &'a mut Json, key: &str) -> Option<&'a mut Json> {
    match json {
        Json::Object(fields) => fields.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

fn set(json: &mut Json, path: &[Key], value: Json) -> bool {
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

fn len(json: &Json, key: &str) -> usize {
    json.get(key)
        .and_then(Json::as_array)
        .map_or(0, <[Json]>::len)
}

/// Gives a ComputeMesh scenario an explicit horizon and worker count, so that both can be reduced.
fn explicit(mut json: Json) -> Json {
    if json.get("horizon").is_none() {
        set(
            &mut json,
            &[k("horizon")],
            Json::int(crate::computemesh::scenario::DEFAULT_HORIZON),
        );
    }
    if json.get("cluster").is_none() {
        set(&mut json, &[k("cluster")], Json::Object(Vec::new()));
    }
    if json.get("cluster").and_then(|c| c.get("workers")).is_none() {
        let workers = crate::computemesh::Config::default().workers;
        set(&mut json, &[k("cluster"), k("workers")], Json::int(workers));
    }
    json
}

/// The last tick any fault or workload entry names.
fn last_event(json: &Json) -> i128 {
    ["faults", "workload"]
        .iter()
        .flat_map(|key| json.get(key).and_then(Json::as_array).unwrap_or(&[]).iter())
        .filter_map(|e| e.get("at").and_then(Json::as_int))
        .max()
        .unwrap_or(0)
}

/// Shrinks `scenario` (a whole `chronos-scenario/1` object) while `test` reports violations of the target. `test`
/// returns the target's violations in a candidate's run, or an error for a candidate the reader refuses.
pub fn minimize<F>(scenario: Json, budget: usize, mut test: F) -> Minimized
where
    F: FnMut(&Json) -> Result<usize, String>,
{
    let raft = scenario.get("model").and_then(Json::as_str) == Some("raft");
    let start = if raft { scenario } else { explicit(scenario) };
    let mut search = Search {
        current: start,
        test: &mut test,
        steps: Vec::new(),
        budget,
    };
    loop {
        let mut changed = false;
        if raft {
            changed |= raft_round(&mut search);
        } else {
            changed |= mesh_round(&mut search);
        }
        if !changed || search.out_of_budget() {
            break;
        }
    }
    let budget_spent = search.out_of_budget();
    Minimized {
        scenario: search.current,
        steps: search.steps,
        budget_spent,
    }
}

fn mesh_round<F: FnMut(&Json) -> Result<usize, String>>(s: &mut Search<'_, F>) -> bool {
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

fn raft_round<F: FnMut(&Json) -> Result<usize, String>>(s: &mut Search<'_, F>) -> bool {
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

fn cluster_tokens(json: &Json) -> Vec<String> {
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
