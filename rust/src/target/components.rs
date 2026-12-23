//! ComputeMesh's second set of reductions, `minimize passes=2` (ADR-0066 P3): whole components first, then groups of
//! events that belong together, then single events; then smaller services, and only then shorter gaps.
//!
//! A group is what one thing went through, such as a held disk and its release, or a node's crash and recovery. No
//! step makes a group last longer than it did, so a disk held for 14 s is not explained by one held for 23 s.
//!
//! Every candidate is read and run, so a guess here that is wrong, such as a job's number after a lost submission, is
//! refused or rejected and never kept.

use crate::evidence::Json;
use crate::exploration::minimize::{array_mut, field_mut, k, last_event, len, Key, Search};

const FAULTS: &str = "faults";
const WORK: &str = "workload";

/// An event: the array it is in and its place there.
type Event = (&'static str, usize);

/// The parts of ComputeMesh that events act on, in the order they are tried.
const COMPONENTS: [&str; 5] = ["coordinator", "worker", "disk", "network", "client"];

struct Group {
    component: &'static str,
    /// What its events act on, such as `node n2` or `job 1`.
    subject: String,
    /// In the order they happen.
    events: Vec<Event>,
    /// The job whose submission is in the group; its number goes with it.
    job: Option<i128>,
}

fn entry(json: &Json, (key, i): Event) -> Option<&Json> {
    json.get(key)?.as_array()?.get(i)
}

fn at(json: &Json, event: Event) -> i128 {
    entry(json, event)
        .and_then(|e| e.get("at"))
        .and_then(Json::as_int)
        .unwrap_or(0)
}

/// All events of these arrays in the order they happen; at one tick, faults first, each array in its own order.
fn events(json: &Json, keys: &[&'static str]) -> Vec<Event> {
    let mut all: Vec<Event> = keys
        .iter()
        .flat_map(|&key| (0..len(json, key)).map(move |i| (key, i)))
        .collect();
    all.sort_by_key(|&e| at(json, e));
    all
}

fn field<'a>(e: &'a Json, key: &str) -> Option<&'a str> {
    e.get(key).and_then(Json::as_str)
}

/// The job an event names: a cancel's, an exit's, or a replica fault's.
fn job_of(e: &Json) -> Option<i128> {
    [
        e.get("cancel"),
        e.get("job"),
        e.get("exit").and_then(|x| x.get("job")),
    ]
    .into_iter()
    .flatten()
    .find_map(Json::as_int)
}

/// What a fault acts on, and whether it ends what an earlier one began.
fn fault_subject(e: &Json) -> (&'static str, String, bool) {
    let kind = field(e, "kind").unwrap_or("");
    match kind {
        "commit-hold" | "commit-release" => ("disk", "disk".into(), kind == "commit-release"),
        "partition" | "heal" => ("network", "network".into(), kind == "heal"),
        "replica-exit" | "health-fail" | "health-pass" => {
            let slot = e.get("slot").and_then(Json::as_int).unwrap_or(0);
            let job = job_of(e).unwrap_or(0);
            // A replica runs on a worker. Its exit is one event; failing probes last until they pass.
            let what = if kind == "replica-exit" {
                "exit"
            } else {
                "health"
            };
            let subject = format!("{what} of replica {job}/{slot}");
            ("worker", subject, kind != "health-fail")
        }
        _ => {
            let node = field(e, "node").unwrap_or("");
            let component = if node == "n1" {
                "coordinator"
            } else {
                "worker"
            };
            (component, format!("node {node}"), kind == "recover")
        }
    }
}

/// The faults, grouped: one that begins something, and what follows on the same subject until it ends.
fn fault_groups(json: &Json) -> Vec<Group> {
    let mut groups: Vec<(Group, bool)> = Vec::new();
    for event in events(json, &[FAULTS]) {
        let Some(e) = entry(json, event) else {
            continue;
        };
        let (component, subject, ends) = fault_subject(e);
        match groups
            .iter_mut()
            .find(|(g, open)| *open && g.subject == subject)
        {
            Some((group, open)) => {
                group.events.push(event);
                *open = !ends;
            }
            None => groups.push((
                Group {
                    component,
                    subject,
                    events: vec![event],
                    job: None,
                },
                !ends,
            )),
        }
    }
    groups.into_iter().map(|(g, _)| g).collect()
}

/// The jobs, each with everything that names it. The coordinator numbers submissions from 1 in the order they arrive.
fn job_groups(json: &Json) -> Vec<Group> {
    let mut number = 0;
    let mut groups = Vec::new();
    for event in events(json, &[WORK]) {
        let submits = entry(json, event)
            .is_some_and(|e| e.get("submit").is_some() || e.get("service").is_some());
        if submits {
            number += 1;
            let mut all = events(json, &[FAULTS, WORK]);
            all.retain(|&e| e == event || entry(json, e).and_then(job_of) == Some(number));
            groups.push(Group {
                component: "client",
                subject: format!("job {number}"),
                events: all,
                job: Some(number),
            });
        }
    }
    groups
}

fn groups(json: &Json) -> Vec<Group> {
    let mut all = fault_groups(json);
    all.extend(job_groups(json));
    all
}

/// The scenario without these events. Without a job's submission, the later jobs move up one number.
fn without(json: &Json, events: &[Event], job: Option<i128>) -> Json {
    let mut out = json.clone();
    for key in [FAULTS, WORK] {
        let Some(items) = array_mut(&mut out, key) else {
            continue;
        };
        let mut i = 0;
        items.retain(|_| {
            i += 1;
            !events.contains(&(key, i - 1))
        });
        let Some(gone) = job else {
            continue;
        };
        for e in items {
            for name in ["cancel", "job"] {
                renumber(e, name, gone);
            }
            if let Some(exit) = field_mut(e, "exit") {
                renumber(exit, "job", gone);
            }
        }
    }
    out
}

fn renumber(e: &mut Json, name: &str, gone: i128) {
    if let Some(Json::Int(job)) = field_mut(e, name) {
        if *job > gone {
            *job -= 1;
        }
    }
}

/// The scenario with these events `by` ticks earlier.
fn earlier(json: &Json, events: &[Event], by: i128) -> Json {
    let mut out = json.clone();
    for &(key, i) in events {
        if let Some(Json::Int(at)) = array_mut(&mut out, key)
            .and_then(|items| items.get_mut(i))
            .and_then(|e| field_mut(e, "at"))
        {
            *at -= by;
        }
    }
    out
}

/// One round: true if anything was kept.
pub fn round(s: &mut Search<'_>) -> bool {
    let mut changed = remove_components(s);
    changed |= remove_groups(s);
    changed |= remove_events(s);
    changed |= smaller_work(s);
    changed |= shorter_gaps(s);
    changed |= earlier_groups(s);
    let floor = last_event(&s.current) + 1;
    changed |= s.shrink("shorter-horizon", &[k("horizon")], floor);
    changed |= s.shrink("fewer-workers", &[k("cluster"), k("workers")], 1);
    changed |= s.shrink("calmer-network", &[k("conditions"), k("loss")], 0);
    changed |= s.shrink("calmer-network", &[k("conditions"), k("jitter")], 0);
    changed
}

/// Everything that happens to one component, when that is more than one group.
fn remove_components(s: &mut Search<'_>) -> bool {
    let mut changed = false;
    for component in COMPONENTS {
        let mut of = groups(&s.current);
        of.retain(|g| g.component == component);
        if of.len() < 2 {
            continue;
        }
        let events: Vec<Event> = of.into_iter().flat_map(|g| g.events).collect();
        let candidate = without(&s.current, &events, None);
        changed |= s.try_candidate(
            "fewer-components",
            format!("remove everything on the {component}"),
            candidate,
        );
    }
    changed
}

fn remove_groups(s: &mut Search<'_>) -> bool {
    let (mut changed, mut i) = (false, 0);
    loop {
        let all = groups(&s.current);
        let Some(g) = all.get(i) else {
            return changed;
        };
        let candidate = without(&s.current, &g.events, g.job);
        let ticks: Vec<String> = g
            .events
            .iter()
            .map(|&e| at(&s.current, e).to_string())
            .collect();
        let change = format!(
            "remove {} at {} ({})",
            g.subject,
            ticks.join(" "),
            g.component
        );
        if s.try_candidate("fewer-groups", change, candidate) {
            changed = true;
        } else {
            i += 1;
        }
    }
}

/// Single events of the groups that have several; a group of one was tried above. A submission stays with its group.
fn remove_events(s: &mut Search<'_>) -> bool {
    let (mut changed, mut i) = (false, 0);
    loop {
        let mut events: Vec<Event> = Vec::new();
        for g in groups(&s.current) {
            if g.events.len() < 2 {
                continue;
            }
            for e in g.events {
                let submits = entry(&s.current, e).is_some_and(|x| x.get("kind").is_none())
                    && entry(&s.current, e).and_then(job_of).is_none();
                if !submits && !events.contains(&e) {
                    events.push(e);
                }
            }
        }
        let Some(&event) = events.get(i) else {
            return changed;
        };
        let text = entry(&s.current, event).map_or(String::new(), Json::compact);
        let candidate = without(&s.current, &[event], None);
        if s.try_candidate("fewer-events", format!("remove {text}"), candidate) {
            changed = true;
        } else {
            i += 1;
        }
    }
}

/// Fewer replicas and tasks, and services without what they can do without.
fn smaller_work(s: &mut Search<'_>) -> bool {
    let mut changed = false;
    for i in 0..len(&s.current, WORK) {
        let of = |what: &str, name: &str| [k(WORK), Key::Index(i), k(what), k(name)];
        changed |= s.shrink("fewer-replicas", &of("service", "replicas"), 1);
        for option in ["health", "run_ticks", "max_backoff"] {
            let mut candidate = s.current.clone();
            let service = array_mut(&mut candidate, WORK)
                .and_then(|items| items.get_mut(i))
                .and_then(|e| field_mut(e, "service"));
            if let Some(Json::Object(fields)) = service {
                fields.retain(|(name, _)| name != option);
                let change = format!("remove {WORK}[{i}].service.{option}");
                changed |= s.try_candidate("plainer-services", change, candidate);
            }
        }
        changed |= s.shrink("fewer-tasks", &of("submit", "tasks"), 1);
    }
    changed
}

/// Lowers a whole number from `from` as [`Search::shrink`] does; `candidate` gives the scenario with a value.
fn lower(
    s: &mut Search<'_>,
    (pass, what): (&'static str, &str),
    from: i128,
    low: i128,
    candidate: impl Fn(&Json, i128) -> Json,
) -> bool {
    let (mut x, mut changed) = (from, false);
    loop {
        let mut tries = vec![low, x / 2, x - 1];
        tries.retain(|&v| v >= low && v < x);
        tries.dedup();
        let kept = tries.into_iter().find(|&v| {
            let next = candidate(&s.current, x - v);
            s.try_candidate(pass, format!("{what} {x} -> {v}"), next)
        });
        match kept {
            Some(v) => (x, changed) = (v, true),
            None => return changed,
        }
    }
}

/// Shortens the time before each event, moving everything after it as well: no other gap changes.
fn shorter_gaps(s: &mut Search<'_>) -> bool {
    let mut changed = false;
    for i in 0..len(&s.current, FAULTS) + len(&s.current, WORK) {
        let all = events(&s.current, &[FAULTS, WORK]);
        let before = if i == 0 {
            0
        } else {
            at(&s.current, all[i - 1])
        };
        let gap = at(&s.current, all[i]) - before;
        let what = format!("gap before event {}", i + 1);
        changed |= lower(s, ("shorter-gaps", &what), gap, 1, |json, by| {
            earlier(json, &all[i..], by)
        });
    }
    changed
}

/// Moves each group earlier as a whole, then the end of each closer to its beginning.
fn earlier_groups(s: &mut Search<'_>) -> bool {
    let mut changed = false;
    let mut all: Vec<(String, Vec<Event>)> = fault_groups(&s.current)
        .into_iter()
        .map(|g| (g.subject, g.events))
        .collect();
    all.extend(
        events(&s.current, &[WORK])
            .into_iter()
            .map(|e| (format!("{WORK}[{}]", e.1), vec![e])),
    );
    for (subject, group) in all {
        let start = at(&s.current, group[0]);
        changed |= lower(s, ("earlier-groups", &subject), start, 1, |json, by| {
            earlier(json, &group, by)
        });
        for i in 1..group.len() {
            let span = at(&s.current, group[i]) - at(&s.current, group[i - 1]);
            let what = format!("{subject}, time to event {}", i + 1);
            changed |= lower(s, ("shorter-groups", &what), span, 1, |json, by| {
                earlier(json, &group[i..], by)
            });
        }
    }
    changed
}

/// What `minimize passes=2` adds to the sizes it prints.
pub fn size(json: &Json) -> String {
    let services: Vec<i128> = json
        .get(WORK)
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|w| w.get("service")?.get("replicas")?.as_int())
        .collect();
    let longest = |subject: &str| {
        fault_groups(json)
            .iter()
            .filter(|g| g.component == subject)
            .filter_map(|g| Some(at(json, *g.events.last()?) - at(json, *g.events.first()?)))
            .max()
            .map_or("-".to_string(), |t| t.to_string())
    };
    format!(
        "services={} replicas={} longest_hold={}",
        services.len(),
        services.iter().sum::<i128>(),
        longest("disk")
    )
}
