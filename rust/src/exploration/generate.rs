//! ADR-0066 P4: the `generate` block of a `chronos-space/2` file. It names events, ticks, and at most how many events a
//! schedule holds; every combination is a schedule, in a fixed order, or a seeded sample of them is.

#[cfg(test)]
use super::Space;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::simulation::SplitMix64;

/// Counting stops here: a space that large says too little about what it wants to try.
pub const MAX_COMBINATIONS: u64 = 5_000_000;
/// The key of the stream that draws a sample.
const SAMPLE_KEY: i64 = 40;

/// Whether an event ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lasts {
    /// It is one moment; `for` is refused.
    Moment,
    /// `for` gives its lengths in ticks.
    Always,
    /// `for` gives its lengths in ticks, and `null` for one that does not end.
    MayStay,
}

/// A kind of event a target can place in its scenarios.
#[derive(Debug)]
pub struct EventKind {
    pub name: &'static str,
    /// What `on` names, such as `a worker`; `None` when there is only one thing it can act on.
    pub on: Option<&'static str>,
    pub lasts: Lasts,
    /// Two events that occupy the same thing at once are not combined: the second would do nothing, or would end with
    /// the first. `None` when they do not disturb each other.
    pub occupies: Option<fn(&str) -> String>,
    pub place: fn(&mut Json, &Placement) -> Result<()>,
}

/// One event at one tick.
#[derive(Debug, Clone)]
pub struct Placement {
    pub kind: &'static EventKind,
    /// The place of its entry in the file.
    entry: usize,
    pub on: String,
    pub at: i64,
    pub until: Option<i64>,
}

impl Placement {
    /// `worker-crash:n2@40+10`: what, on what, when, and for how long; `+stays` for an event that does not end.
    pub fn label(&self) -> String {
        let on = match self.on.as_str() {
            "" => String::new(),
            on => format!(":{on}"),
        };
        let length = match (self.kind.lasts, self.until) {
            (Lasts::Moment, _) => String::new(),
            (_, Some(until)) => format!("+{}", until - self.at),
            (_, None) => "+stays".into(),
        };
        format!("{}{on}@{}{length}", self.kind.name, self.at)
    }

    /// Whether the two occupy the same thing at some tick, the first and the last included.
    fn overlaps(&self, other: &Placement) -> bool {
        let thing = |p: &Placement| p.kind.occupies.map(|f| f(&p.on));
        let end = |p: &Placement| p.until.unwrap_or(i64::MAX);
        thing(self).is_some()
            && thing(self) == thing(other)
            && self.at <= end(other)
            && other.at <= end(self)
    }
}

/// A `generate` block, read, with the schedules it gives.
#[derive(Debug, Clone)]
pub struct Generate {
    placements: Vec<Placement>,
    /// How many combinations there are, of which `schedules` are all or a sample.
    pub combinations: u64,
    schedules: Vec<Vec<usize>>,
}

fn whole(json: &Json, key: &str, low: i64) -> Result<i64> {
    match json.get(key).and_then(Json::as_int) {
        Some(v) if (i128::from(low)..=1_000_000_000).contains(&v) => Ok(v as i64),
        _ => argument(format!(
            "generate: {key} must be a whole number from {low} up"
        )),
    }
}

fn only(json: &Json, keys: &[&str], what: &str) -> Result<()> {
    let Json::Object(fields) = json else {
        return argument(format!("generate: {what} must be an object"));
    };
    match fields.iter().find(|(k, _)| !keys.contains(&k.as_str())) {
        Some((key, _)) => argument(format!(
            "generate: unknown key {key} in {what}; the keys are {}",
            keys.join(", ")
        )),
        None => Ok(()),
    }
}

impl Generate {
    /// Reads the block. A sample is drawn only when there are more combinations than it asks for, and `limit` is how
    /// many schedules the space has room for.
    pub fn parse(json: &Json, events: &'static [EventKind], limit: u64) -> Result<Generate> {
        only(json, &["events", "ticks", "at_most", "sample"], "generate")?;
        let ticks = json.get("ticks").cloned().unwrap_or(Json::Null);
        only(&ticks, &["from", "to", "step"], "ticks")?;
        let (from, to) = (whole(&ticks, "from", 0)?, whole(&ticks, "to", 0)?);
        let step = whole(&ticks, "step", 1)?;
        if to < from {
            return argument(format!("generate: ticks run from {from} to {to}"));
        }
        let at_most = whole(json, "at_most", 1)? as usize;
        let entries = json.get("events").and_then(Json::as_array).unwrap_or(&[]);
        if entries.is_empty() {
            return argument("generate: events must be an array of at least one event");
        }
        let mut placements: Vec<Placement> = Vec::new();
        let mut limits = Vec::new();
        for (entry, json) in entries.iter().enumerate() {
            only(json, &["event", "on", "for", "at_most"], "an event")?;
            let kind = kind_of(json, events)?;
            limits.push(match json.get("at_most") {
                None => 1,
                Some(_) => whole(json, "at_most", 1)? as usize,
            });
            for on in things(json, kind)? {
                for length in lengths(json, kind)? {
                    for at in (from..=to).step_by(step as usize) {
                        placements.push(Placement {
                            kind,
                            entry,
                            on: on.clone(),
                            at,
                            until: length.map(|l| at + l),
                        });
                    }
                }
            }
        }
        for (i, p) in placements.iter().enumerate() {
            if placements[..i].iter().any(|q| q.label() == p.label()) {
                return argument(format!("generate: {} is given twice", p.label()));
            }
        }
        let mut combinations = 0u64;
        let whole_count = walk(&placements, &limits, at_most, &mut |_| {
            combinations += 1;
            combinations < MAX_COMBINATIONS
        });
        if !whole_count {
            return argument(format!(
                "generate: {MAX_COMBINATIONS} combinations or more; use fewer events or ticks"
            ));
        }
        let sample = match json.get("sample") {
            None => None,
            Some(sample) => {
                only(sample, &["schedules", "seed"], "sample")?;
                let size = whole(sample, "schedules", 1)? as u64;
                Some((size, whole(sample, "seed", 0)?))
            }
        };
        let wanted = sample.map_or(combinations, |(size, _)| size.min(combinations));
        if wanted > limit {
            return argument(format!(
                "generate: {wanted} schedules of {combinations} combinations, and there is room for {limit}; {}",
                if sample.is_some() { "sample fewer" } else { "add a sample" }
            ));
        }
        // Each combination in turn is kept with the chance that leaves every sample of this size equally likely.
        let mut random = sample.map(|(_, seed)| SplitMix64::stream(seed, &[SAMPLE_KEY]));
        let mut schedules = Vec::with_capacity(wanted as usize);
        let mut seen = 0u64;
        let mut failed = None;
        walk(&placements, &limits, at_most, &mut |schedule| {
            let missing = wanted - schedules.len() as u64;
            let keep = match &mut random {
                Some(random) if wanted < combinations => {
                    match random.next_bounded((combinations - seen) as i64) {
                        Ok(drawn) => (drawn as u64) < missing,
                        Err(e) => {
                            failed = Some(e);
                            return false;
                        }
                    }
                }
                _ => true,
            };
            seen += 1;
            if keep {
                schedules.push(schedule.to_vec());
            }
            (schedules.len() as u64) < wanted
        });
        if let Some(error) = failed {
            return Err(error);
        }
        Ok(Generate {
            placements,
            combinations,
            schedules,
        })
    }

    pub fn len(&self) -> usize {
        self.schedules.len()
    }

    /// Never: the schedule without events is always a combination.
    pub fn is_empty(&self) -> bool {
        self.schedules.is_empty()
    }

    fn events(&self, schedule: usize) -> impl Iterator<Item = &Placement> {
        self.schedules[schedule]
            .iter()
            .map(|&i| &self.placements[i])
    }

    /// The events of a schedule in the order of the file, joined by spaces; `none` without any.
    pub fn label(&self, schedule: usize) -> String {
        let labels: Vec<String> = self.events(schedule).map(Placement::label).collect();
        if labels.is_empty() {
            "none".into()
        } else {
            labels.join(" ")
        }
    }

    /// What each event of a schedule is and what it acts on, without its time: `worker-crash:n2`.
    pub fn kinds(&self, schedule: usize) -> Vec<String> {
        self.events(schedule)
            .map(|p| p.label().split('@').next().unwrap_or("").to_string())
            .collect()
    }

    /// Adds a schedule's events to a scenario, after its own. Refused when two of them occupy the same thing at once.
    pub fn place(&self, schedule: usize, scenario: &mut Json) -> Result<()> {
        let events: Vec<&Placement> = self.events(schedule).collect();
        for (i, a) in events.iter().enumerate() {
            if let Some(b) = events[..i].iter().find(|b| a.overlaps(b)) {
                return argument(format!("{} and {} overlap", b.label(), a.label()));
            }
        }
        for event in events {
            (event.kind.place)(scenario, event)?;
        }
        Ok(())
    }
}

fn kind_of(json: &Json, events: &'static [EventKind]) -> Result<&'static EventKind> {
    let name = json.get("event").and_then(Json::as_str).unwrap_or("");
    events.iter().find(|k| k.name == name).ok_or_else(|| {
        let known: Vec<&str> = events.iter().map(|k| k.name).collect();
        Error::Argument(format!(
            "generate: unknown event {name:?}; this model has {}",
            if known.is_empty() {
                "none".to_string()
            } else {
                known.join(", ")
            }
        ))
    })
}

fn things(json: &Json, kind: &EventKind) -> Result<Vec<String>> {
    let (Some(what), given) = (kind.on, json.get("on")) else {
        return match json.get("on") {
            None => Ok(vec![String::new()]),
            Some(_) => argument(format!("generate: {} takes no on", kind.name)),
        };
    };
    let on: Vec<String> = given
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|v| match v {
            Json::Str(t) if !t.is_empty() => Some(t.clone()),
            Json::Int(i) => Some(i.to_string()),
            _ => None,
        })
        .collect();
    if on.is_empty() || Some(on.len()) != given.and_then(Json::as_array).map(<[Json]>::len) {
        return argument(format!(
            "generate: {} needs on, an array naming {what} in each value",
            kind.name
        ));
    }
    Ok(on)
}

fn lengths(json: &Json, kind: &EventKind) -> Result<Vec<Option<i64>>> {
    let given = json.get("for");
    if kind.lasts == Lasts::Moment {
        return match given {
            None => Ok(vec![None]),
            Some(_) => argument(format!("generate: {} takes no for", kind.name)),
        };
    }
    let refused = || {
        let stays = if kind.lasts == Lasts::MayStay {
            ", or null for one that stays"
        } else {
            ""
        };
        Error::Argument(format!(
            "generate: {} needs for, an array of lengths from 1 tick up{stays}",
            kind.name
        ))
    };
    let values = given.and_then(Json::as_array).ok_or_else(refused)?;
    if values.is_empty() {
        return Err(refused());
    }
    values
        .iter()
        .map(|v| match v {
            Json::Null if kind.lasts == Lasts::MayStay => Ok(None),
            Json::Int(l) if (1..=1_000_000_000).contains(l) => Ok(Some(*l as i64)),
            _ => Err(refused()),
        })
        .collect()
}

/// Every combination: fewer events first, then in the order of the placements. Stops when `visit` returns false, and
/// says whether it got to the end.
fn walk(
    placements: &[Placement],
    limits: &[usize],
    at_most: usize,
    visit: &mut dyn FnMut(&[usize]) -> bool,
) -> bool {
    fn extend(
        placements: &[Placement],
        limits: &[usize],
        left: usize,
        chosen: &mut Vec<usize>,
        visit: &mut dyn FnMut(&[usize]) -> bool,
    ) -> bool {
        if left == 0 {
            return visit(chosen);
        }
        let next = chosen.last().map_or(0, |i| i + 1);
        for i in next..placements.len() {
            let entry = placements[i].entry;
            let same = chosen.iter().filter(|&&c| placements[c].entry == entry);
            if same.count() < limits[entry] {
                chosen.push(i);
                let more = extend(placements, limits, left - 1, chosen, visit);
                chosen.pop();
                if !more {
                    return false;
                }
            }
        }
        true
    }
    let most = at_most.min(limits.iter().sum());
    (0..=most).all(|size| extend(placements, limits, size, &mut Vec::new(), visit))
}

#[cfg(test)]
#[path = "generate_tests.rs"]
mod tests;
