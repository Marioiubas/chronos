//! `campaign FILE OBSERVATIONS DIR` (ADR-0066 P6): compares every real run of a campaign with its predictions at once.
//! The campaign file states what must be there. A run that is missing, extra, inconclusive or refused is listed, and
//! the campaign is then `incomplete`, whatever the other runs say. No status of a campaign accepts anything.

use super::files;
use super::strict::Reader;
use crate::differential::campaign::{status, NOTHING, REPORT, REPORT_2};
use crate::differential::{
    self, can_be_unseen, observed_class, unseen, Observation, ObservedRun, PredictedProperty,
    Prediction, Unseen, Verdict,
};
use crate::digest::sha256;
use crate::error::{Error, Result};
use crate::evidence::bundle::{Artifact, Bundle, Runs, CAMPAIGN_REPORT_KIND, CAMPAIGN_TABLE_KIND};
use crate::evidence::Json;
use crate::experiment::ResultTable;
use crate::provenance::BuildProvenance;
use crate::target;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path};

pub const SCHEMA: &str = "chronos-campaign/1";
/// The same, except that a commit's name may also have 64 digits: a repository that uses SHA-256 (ADR-0074).
pub const SCHEMA_2: &str = "chronos-campaign/2";
/// Version 2 and `not_seen`: what the harness cannot see, said in advance. Anything else that is not seen is a gap.
pub const SCHEMA_3: &str = "chronos-campaign/3";
const NOT_SEEN: &str = "not_seen";
/// In `not_seen`: every platform, or every scenario whose prediction has it.
const ALL: &str = "all";
/// The only value of `pins`: they say what was tested, not what may be released.
const RESEARCH: &str = "research";
const BEFORE: &str = "before any run";
const AFTERWARDS: &str = "afterwards";
/// The directive's default retention. A campaign may keep its evidence longer, not shorter.
const MIN_RETENTION_DAYS: i128 = 30;
const MAX_RUNS: i128 = 1000;

const KEYS: [&str; 15] = [
    "schema",
    "name",
    "title",
    "evidence_class",
    "accepts",
    "pins",
    "written",
    "target",
    "harness",
    "platforms",
    "runs_per_scenario",
    "scenarios",
    "evidence",
    "review",
    "limitations",
];

const REPORT_LIMITATIONS: [&str; 4] = [
    "No status accepts a release or replaces a review. The reviews the campaign requires are not recorded here.",
    "agrees means that every stated run is there and none differs from its prediction. It is not a proof.",
    "A binary's digest is what the harness wrote in the observation. Nothing here ran or hashed a binary.",
    "Observed runs are implementation tests on the stated platforms, not production observations or benchmarks.",
];

struct Platform {
    name: String,
    /// Below the observations directory, `SCENARIO/run-N.json` within it.
    directory: String,
    binary: String,
    archive: String,
}

struct Planned {
    name: String,
    scenario_sha256: String,
    has_faults: bool,
    prediction: Prediction,
}

/// An item of `not_seen`: a check, a measurement or `exit-code` that the harness cannot see there.
struct Excused {
    what: String,
    /// By their place in the campaign.
    platforms: BTreeSet<usize>,
    scenarios: BTreeSet<usize>,
    /// As the report repeats it.
    json: Json,
    why: String,
}

impl Excused {
    fn covers(&self, platform: usize, scenario: usize) -> bool {
        self.platforms.contains(&platform) && self.scenarios.contains(&scenario)
    }
}

struct Campaign {
    /// 1, 2 or 3.
    version: u8,
    name: String,
    text: String,
    system: &'static dyn target::Target,
    revision: String,
    harness: (String, String),
    platforms: Vec<Platform>,
    runs: u64,
    scenarios: Vec<Planned>,
    not_seen: Vec<Excused>,
    /// As the report repeats them.
    written: Json,
    afterwards: bool,
    review: Json,
    reviewers: Vec<String>,
}

/// Something that keeps a campaign from being complete.
struct Gap {
    kind: &'static str,
    file: String,
    why: String,
}

/// What `campaign` printed and its exit status: 0 for `agrees`, else 1.
#[derive(Debug)]
pub struct Done {
    pub lines: Vec<String>,
    pub status: i32,
}

/// A name that is safe as part of a file's name.
fn plain(text: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
    !text.starts_with('.') && !text.is_empty() && text.bytes().all(allowed)
}

fn items<'j>(r: &Reader, json: &'j Json, key: &str) -> Result<&'j [Json]> {
    match json.get(key).and_then(Json::as_array) {
        Some(items) if !items.is_empty() => Ok(items),
        _ => r.refuse(format!("{key} is not a list of at least one item")),
    }
}

/// A field with one allowed value, so that the file says it and cannot say anything else.
fn fixed(r: &mut Reader, json: &Json, key: &str, value: &str) -> Result<()> {
    let found = r.known(json, "the campaign", key)?;
    if found == value {
        return Ok(());
    }
    r.refuse(format!("{key} is {found:?}, but it can only be {value:?}"))
}

fn digest(r: &mut Reader, json: &Json, place: &str, key: &str, length: usize) -> Result<String> {
    let text = r.known(json, place, key)?;
    r.hex(&text, &format!("{key} in {place}"), length)?;
    Ok(text)
}

fn commit(r: &mut Reader, json: &Json, place: &str, sha256: bool) -> Result<String> {
    let text = r.known(json, place, "revision")?;
    r.commit(&text, &format!("revision in {place}"), sha256)?;
    Ok(text)
}

fn platform(r: &mut Reader, json: &Json, place: &str) -> Result<Platform> {
    let keys = ["name", "observations", "binary_sha256", "archive_sha256"];
    r.object(json, place, &keys)?;
    let name = r.known(json, place, "name")?;
    let directory = r.known(json, place, "observations")?;
    let inside = Path::new(&directory)
        .components()
        .all(|c| matches!(c, Component::Normal(_)));
    if !plain(&name) || !inside {
        return r.refuse(format!(
            "{place} needs a plain name and a directory below the observations"
        ));
    }
    Ok(Platform {
        name,
        directory: directory.trim_end_matches('/').to_string(),
        binary: digest(r, json, place, "binary_sha256", 64)?,
        archive: digest(r, json, place, "archive_sha256", 64)?,
    })
}

fn planned(r: &mut Reader, json: &Json, place: &str) -> Result<Planned> {
    r.object(json, place, &["name", "scenario", "prediction"])?;
    let name = r.known(json, place, "name")?;
    let scenario = json.get("scenario").unwrap();
    let path = r.pinned(scenario, &format!("scenario in {place}"))?;
    let text = files::read_text("scenario", &path.to_string_lossy())?;
    let faults = Json::parse(&text)?;
    let faults = faults.get("faults").and_then(Json::as_array);
    let has_faults = faults.is_some_and(|f| !f.is_empty());
    let path = r.pinned(
        json.get("prediction").unwrap(),
        &format!("prediction in {place}"),
    )?;
    let text = files::read_text("prediction", &path.to_string_lossy())?;
    let prediction = match Prediction::parse(&text) {
        Ok(prediction) => prediction,
        Err(e) => return r.refuse(format!("prediction in {place}: {e}")),
    };
    let scenario_sha256 = r.known(scenario, place, "sha256")?;
    if prediction.name != name || !plain(&name) {
        return r.refuse(format!(
            "{place} is named {name}, but its prediction is {}",
            prediction.name
        ));
    }
    if prediction.scenario_sha256 != scenario_sha256 {
        return r.refuse(format!(
            "{place}: the prediction was made from another scenario file"
        ));
    }
    Ok(Planned {
        name,
        scenario_sha256,
        has_faults,
        prediction,
    })
}

/// The places of what `key` names in an item of `not_seen`: `"all"` for each that `fits`, or a list of names.
fn places(
    r: &Reader,
    item: &Json,
    (place, key): (&str, &str),
    names: &[&str],
    fits: impl Fn(usize) -> Result<bool>,
) -> Result<BTreeSet<usize>> {
    let mut found = BTreeSet::new();
    match item.get(key) {
        Some(Json::Str(text)) if text == ALL => {
            for n in 0..names.len() {
                if fits(n)? {
                    found.insert(n);
                }
            }
        }
        Some(Json::Array(items)) => {
            for name in items {
                let known = name.as_str();
                let known = known.and_then(|name| names.iter().position(|n| *n == name));
                let Some(n) = known else {
                    return r.refuse(format!("{key} in {place} has a name the campaign has not"));
                };
                if !fits(n)? {
                    return r.refuse(format!("{place}: no run of {} can have it", names[n]));
                }
                if !found.insert(n) {
                    return r.refuse(format!("{} is given twice in {place}", names[n]));
                }
            }
        }
        _ => {
            return r.refuse(format!(
                "{key} in {place} is neither {ALL:?} nor a list of names"
            ))
        }
    }
    if found.is_empty() {
        return r.refuse(format!("{place} fits nothing in {key}"));
    }
    Ok(found)
}

fn excused(
    r: &mut Reader,
    json: &Json,
    platforms: &[Platform],
    planned: &[Planned],
) -> Result<Vec<Excused>> {
    let Some(items) = json.get(NOT_SEEN).and_then(Json::as_array) else {
        return r.refuse(format!("{NOT_SEEN} is not a list"));
    };
    let platforms: Vec<&str> = platforms.iter().map(|p| p.name.as_str()).collect();
    let names: Vec<&str> = planned.iter().map(|s| s.name.as_str()).collect();
    let mut all: Vec<Excused> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let place = format!("{NOT_SEEN}[{i}]");
        r.object(item, &place, &["what", "platforms", "scenarios", "why"])?;
        let what = r.known(item, &place, "what")?;
        let why = r.known(item, &place, "why")?;
        let new = Excused {
            platforms: places(r, item, (&place, "platforms"), &platforms, |_| Ok(true))?,
            scenarios: places(r, item, (&place, "scenarios"), &names, |s| {
                can_be_unseen(&planned[s].prediction, &what)
            })?,
            json: item.clone(),
            what,
            why,
        };
        let twice = |e: &Excused| {
            e.what == new.what
                && !e.platforms.is_disjoint(&new.platforms)
                && !e.scenarios.is_disjoint(&new.scenarios)
        };
        if all.iter().any(twice) {
            return r.refuse(format!("{} is given twice in {NOT_SEEN}", new.what));
        }
        all.push(new);
    }
    Ok(all)
}

fn parse(file: &Path) -> Result<Campaign> {
    let text = files::read_text("campaign", &file.to_string_lossy())?;
    let json = Json::parse(&text)?;
    let mut reader = Reader {
        file,
        what: "campaign",
        files: 0,
        not_recorded: 0,
    };
    let r = &mut reader;
    let version = match json.get("schema").and_then(Json::as_str) {
        Some(SCHEMA) => 1,
        Some(SCHEMA_2) => 2,
        Some(SCHEMA_3) => 3,
        _ => {
            return r.refuse(format!(
                "schema is neither {SCHEMA}, {SCHEMA_2} nor {SCHEMA_3}"
            ))
        }
    };
    let sha256 = version > 1;
    let top = "the campaign";
    let mut keys = KEYS.to_vec();
    if version == 3 {
        keys.push(NOT_SEEN);
    }
    r.object(&json, top, &keys)?;
    let name = r.known(&json, top, "name")?;
    if !plain(&name) {
        return r.refuse(format!("the name {name:?} is not plain"));
    }
    r.known(&json, top, "title")?;
    fixed(r, &json, "accepts", NOTHING)?;
    fixed(r, &json, "pins", RESEARCH)?;

    let written = json.get("written").unwrap();
    r.object(written, "written", &["when", "note"])?;
    let when = r.known(written, "written", "when")?;
    r.known(written, "written", "note")?;
    if ![BEFORE, AFTERWARDS].contains(&when.as_str()) {
        return r.refuse(format!(
            "when in written is neither {BEFORE:?} nor {AFTERWARDS:?}"
        ));
    }

    let about = json.get("target").unwrap();
    r.object(
        about,
        "target",
        &["system", "repository", "version", "revision"],
    )?;
    let system = r.known(about, "target", "system")?;
    r.known(about, "target", "repository")?;
    r.known(about, "target", "version")?;
    let revision = commit(r, about, "target", sha256)?;
    let Some(system) = target::ALL.observed(&system) else {
        return r.refuse(format!(
            "{system} is no real system this build has a model of"
        ));
    };
    fixed(r, &json, "evidence_class", &observed_class(system))?;

    let harness = json.get("harness").unwrap();
    r.object(harness, "harness", &["repository", "name", "revision"])?;
    r.known(harness, "harness", "repository")?;
    let harness = (
        r.known(harness, "harness", "name")?,
        commit(r, harness, "harness", sha256)?,
    );

    let mut platforms: Vec<Platform> = Vec::new();
    for (i, item) in items(r, &json, "platforms")?.iter().enumerate() {
        let new = platform(r, item, &format!("platforms[{i}]"))?;
        let clash = |p: &Platform| {
            let (a, b) = (Path::new(&p.directory), Path::new(&new.directory));
            p.name == new.name || a.starts_with(b) || b.starts_with(a)
        };
        if platforms.iter().any(clash) {
            return r.refuse(format!(
                "platforms[{i}] shares its name or directory with another platform"
            ));
        }
        platforms.push(new);
    }
    let runs = match json.get("runs_per_scenario").and_then(Json::as_int) {
        Some(n) if (1..=MAX_RUNS).contains(&n) => n as u64,
        _ => return r.refuse(format!("runs_per_scenario is not from 1 to {MAX_RUNS}")),
    };
    let mut scenarios: Vec<Planned> = Vec::new();
    for (i, item) in items(r, &json, "scenarios")?.iter().enumerate() {
        let place = format!("scenarios[{i}]");
        let new = planned(r, item, &place)?;
        if scenarios.iter().any(|s| s.name == new.name) {
            return r.refuse(format!("{} is given twice in scenarios", new.name));
        }
        let modelled = differential::predicted_system(&new.prediction, target::ALL)?;
        if modelled.name() != system.name() || new.prediction.system_revision != revision {
            return r.refuse(format!(
                "{place}: the prediction is about {} {}, not the target",
                modelled.name(),
                new.prediction.system_revision
            ));
        }
        scenarios.push(new);
    }

    let not_seen = match version {
        3 => excused(r, &json, &platforms, &scenarios)?,
        _ => Vec::new(),
    };

    let evidence = json.get("evidence").unwrap();
    r.object(evidence, "evidence", &["retention_days", "kept_in"])?;
    r.known(evidence, "evidence", "kept_in")?;
    match evidence.get("retention_days").and_then(Json::as_int) {
        Some(days) if days >= MIN_RETENTION_DAYS => {}
        _ => {
            return r.refuse(format!(
                "retention_days in evidence is not a number of at least {MIN_RETENTION_DAYS}"
            ))
        }
    }
    let mut reviewers = Vec::new();
    for (i, item) in items(r, &json, "review")?.iter().enumerate() {
        let place = format!("review[{i}]");
        r.object(item, &place, &["who", "what"])?;
        reviewers.push(r.known(item, &place, "who")?);
        r.known(item, &place, "what")?;
    }
    for item in items(r, &json, "limitations")? {
        if item.as_str().is_none_or(|t| t.trim().is_empty()) {
            return r.refuse("limitations holds something that is not a text");
        }
    }
    Ok(Campaign {
        version,
        name,
        system,
        revision,
        harness,
        platforms,
        runs,
        scenarios,
        not_seen,
        written: written.clone(),
        afterwards: when == AFTERWARDS,
        review: json.get("review").unwrap().clone(),
        reviewers,
        text,
    })
}

/// Every entry below `directory` that is not a directory, as a path from it with `/`. Links are not followed.
fn walk(directory: &Path, below: &str, found: &mut BTreeSet<String>) -> Result<()> {
    let cannot = |e| Error::Argument(format!("Cannot read {}: {e}", directory.display()));
    for item in fs::read_dir(directory).map_err(cannot)? {
        let item = item.map_err(cannot)?;
        let name = format!("{below}{}", item.file_name().to_string_lossy());
        if item.file_type().map_err(cannot)?.is_dir() {
            walk(&item.path(), &format!("{name}/"), found)?;
        } else {
            found.insert(name);
        }
    }
    Ok(())
}

/// Whether a file is named as a run is: `run-N.json`.
fn is_run(file: &str) -> bool {
    let name = file.rsplit('/').next().unwrap_or(file);
    let number = name
        .strip_prefix("run-")
        .and_then(|n| n.strip_suffix(".json"));
    number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// What the harness wrote beside the results, which `compare` does not read: the binary it ran, and how the run ended.
struct Noted {
    binary: String,
    archive: String,
    run: Option<i128>,
    inconclusive: Option<String>,
}

fn noted(json: &Json) -> Noted {
    let volatile = json.get("volatile");
    let binary = volatile.and_then(|v| v.get("binary"));
    let digest = |key: &str| {
        let text = binary.and_then(|b| b.get(key)).and_then(Json::as_str);
        text.unwrap_or("none").to_string()
    };
    let inconclusive = match volatile.and_then(|v| v.get("run_status")) {
        None => None,
        Some(Json::Str(ended)) if ended == "success" => None,
        Some(ended) => {
            let reasons = volatile.and_then(|v| v.get("inconclusive_because"));
            let because: Vec<&str> = reasons
                .and_then(Json::as_array)
                .unwrap_or(&[])
                .iter()
                .filter_map(Json::as_str)
                .collect();
            let ended = ended.as_str().unwrap_or("unreadable");
            Some(match because.as_slice() {
                [] => format!("the harness ended it as {ended}"),
                some => format!("the harness ended it as {ended}: {}", some.join("; ")),
            })
        }
    };
    Noted {
        binary: digest("binary_sha256"),
        archive: digest("archive_sha256"),
        run: volatile
            .and_then(|v| v.get("harness_run"))
            .and_then(Json::as_int),
        inconclusive,
    }
}

type Refusal = (&'static str, String);

/// What a check says in this run, if it says anything.
fn status_of<'a>(run: &'a ObservedRun, id: &str) -> Option<&'a str> {
    let found = run.properties.iter().find(|(p, _)| p == id);
    found.map(|(_, status)| status.as_str())
}

/// The checks that the model judged, in every run or only in some, and that had nothing to judge in this one.
fn idle<'a>(p: &'a Prediction, run: &ObservedRun, always: bool) -> Vec<&'a str> {
    let judged = |q: &&PredictedProperty| {
        q.pass + q.fail > 0
            && (q.not_exercised == 0) == always
            && status_of(run, &q.id) == Some("not_exercised")
    };
    let checks = p.properties.iter().filter(judged);
    checks.map(|q| q.id.as_str()).collect()
}

/// The outcome and the faults, which no campaign file can excuse, if this run lacks them.
fn not_even(planned: &Planned, o: &Observation) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if o.runs[0].outcome.is_none() && !planned.prediction.outcomes.is_empty() {
        missing.push("an outcome");
    }
    if planned.has_faults && o.injected.is_empty() {
        missing.push("a fault that was injected");
    }
    missing
}

/// Why a run leaves a gap although it is compared (from version 2 of the format on). A check that has gone silent agrees
/// with everything, so a harness that lost it would look as good as one that has it. In version 2 that is what the model
/// always shows and this run does not. In version 3 it is also everything else that was not seen, unless the campaign
/// file says that it cannot be.
fn silent(
    c: &Campaign,
    (p, s): (usize, usize),
    o: &Observation,
    not_seen: &[Unseen],
) -> Option<String> {
    let (planned, seen) = (&c.scenarios[s], &o.runs[0]);
    let prediction = &planned.prediction;
    let mut missing: Vec<&str> = Vec::new();
    let what = if c.version == 3 {
        missing.extend(idle(prediction, seen, true));
        let excused = |u: &&Unseen| {
            let mut items = c.not_seen.iter();
            items.any(|e| e.what == u.what && e.covers(p, s))
        };
        let wanted = not_seen.iter().filter(|u| !excused(u));
        missing.extend(wanted.map(|u| u.what.as_str()));
        "the prediction has these, and the run does not show them"
    } else {
        let lacks = |q: &&PredictedProperty| {
            q.not_exercised == 0
                && q.pass + q.fail > 0
                && [None, Some("not_exercised")].contains(&status_of(seen, &q.id))
        };
        let checks = prediction.properties.iter().filter(lacks);
        missing.extend(checks.map(|q| q.id.as_str()));
        "the model always has these here, and the run does not"
    };
    missing.extend(not_even(planned, o));
    (!missing.is_empty()).then(|| format!("{what}: {}", missing.join(", ")))
}

/// A run that counts.
struct Judged {
    verdicts: Vec<Verdict>,
    /// Why it leaves a gap all the same.
    silent: Option<String>,
    not_seen: Vec<Unseen>,
    told: Told,
}

/// What a run lacks that leaves no gap, or not in every version.
#[derive(Default)]
struct Told {
    /// What version 2 would count: checks that the model always judged and that had nothing to judge, the outcome, the
    /// faults.
    always: Vec<String>,
    /// Checks that only some runs of the model judged, and that had nothing to judge. That can be right.
    sometimes: Vec<String>,
}

/// The verdicts of one run and what it does not show, or why it cannot count.
fn judge(
    c: &Campaign,
    (p, s): (usize, usize),
    run: u64,
    text: &str,
    names: &mut BTreeSet<String>,
) -> std::result::Result<Judged, Refusal> {
    let (platform, planned) = (&c.platforms[p], &c.scenarios[s]);
    let refused = |why: String| Err(("refused", why));
    let parsed = Observation::parse(text).and_then(|o| Ok((o, Json::parse(text)?)));
    let (o, json) = match parsed {
        Ok(parsed) => parsed,
        Err(e) => return refused(e.to_string()),
    };
    let noted = noted(&json);
    for (what, found, wanted) in [
        (
            "evidence class",
            &o.evidence_class,
            &observed_class(c.system),
        ),
        ("revision", &o.system_revision, &c.revision),
        ("harness", &o.harness, &c.harness.0),
        ("harness revision", &o.harness_revision, &c.harness.1),
        ("scenario", &o.scenario_sha256, &planned.scenario_sha256),
        ("binary", &noted.binary, &platform.binary),
        ("archive", &noted.archive, &platform.archive),
    ] {
        if found != wanted {
            return refused(format!("its {what} is {found}, not {wanted}"));
        }
    }
    if noted.run.is_some_and(|n| n != i128::from(run)) {
        return refused("it is another run, by the number the harness gave it".into());
    }
    let [seen] = o.runs.as_slice() else {
        return refused(format!("it holds {} runs, not one", o.runs.len()));
    };
    if !names.insert(o.name.clone()) {
        return refused(format!("another run is also named {}", o.name));
    }
    if let Some(why) = noted.inconclusive {
        return Err(("inconclusive", why));
    }
    let judged = |status: &str| ["pass", "fail"].contains(&status);
    let nothing = seen.outcome.is_none()
        && seen.measurements.is_empty()
        && !seen.properties.iter().any(|(_, s)| judged(s))
        && !seen.exit_codes.iter().any(|(_, code)| code.is_some());
    if nothing {
        return Err(("inconclusive", "it holds no result".into()));
    }
    let prediction = &planned.prediction;
    let not_seen = match unseen(prediction, seen) {
        Ok(not_seen) => not_seen,
        Err(e) => return refused(e.to_string()),
    };
    let texts = |all: Vec<&str>| all.into_iter().map(String::from).collect::<Vec<_>>();
    let mut always = idle(prediction, seen, true);
    always.extend(not_even(planned, &o));
    let told = Told {
        always: texts(always),
        sometimes: texts(idle(prediction, seen, false)),
    };
    let silent = (c.version > 1)
        .then(|| silent(c, (p, s), &o, &not_seen))
        .flatten();
    match differential::compare(prediction, &[o]) {
        Ok(compared) => Ok(Judged {
            verdicts: compared.verdicts,
            silent,
            not_seen,
            told,
        }),
        Err(e) => refused(e.to_string()),
    }
}

#[derive(Default)]
struct Compared {
    gaps: Vec<Gap>,
    /// Platform, scenario, verdict.
    verdicts: Vec<(usize, usize, Verdict)>,
    /// Runs compared, by platform and scenario.
    runs: BTreeMap<(usize, usize), u64>,
    /// What those runs do not show, by platform and scenario.
    not_seen: Vec<(usize, usize, Unseen)>,
    told: Told,
    /// Each file that was stated and found, with its SHA-256.
    inputs: Vec<(String, String)>,
    /// Files beside the platforms' directories that are no runs.
    not_read: usize,
}

fn compare_all(c: &Campaign, observations: &Path) -> Result<Compared> {
    let mut all = Compared::default();
    let mut digests: BTreeMap<String, String> = BTreeMap::new();
    for (p, platform) in c.platforms.iter().enumerate() {
        let root = observations.join(&platform.directory);
        let mut found = BTreeSet::new();
        if root.is_dir() {
            walk(&root, "", &mut found)?;
        }
        let mut names = BTreeSet::new();
        for (s, planned) in c.scenarios.iter().enumerate() {
            for run in 1..=c.runs {
                let within = format!("{}/run-{run}.json", planned.name);
                let file = format!("{}/{within}", platform.directory);
                let mut gap = |kind, why: String| {
                    all.gaps.push(Gap {
                        kind,
                        file: file.clone(),
                        why,
                    })
                };
                if !found.remove(&within) {
                    gap("missing", "there is no such file".into());
                    continue;
                }
                let path = root.join(&within);
                let regular = fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
                let text = match files::read_text("observation", &path.to_string_lossy()) {
                    Ok(text) if regular => text,
                    Ok(_) => {
                        gap("refused", "it is not a regular file".into());
                        continue;
                    }
                    Err(e) => {
                        gap("refused", e.to_string());
                        continue;
                    }
                };
                let sha = sha256::hex_digest(text.as_bytes());
                all.inputs.push((file.clone(), sha.clone()));
                if let Some(other) = digests.insert(sha, file.clone()) {
                    gap("refused", format!("it is a copy of {other}"));
                    continue;
                }
                match judge(c, (p, s), run, &text, &mut names) {
                    Err((kind, why)) => gap(kind, why),
                    Ok(judged) => {
                        // The run is compared all the same, so that this hides no discrepancy.
                        if let Some(why) = judged.silent {
                            gap("silent", why);
                        }
                        *all.runs.entry((p, s)).or_default() += 1;
                        let verdicts = judged.verdicts.into_iter().map(|v| (p, s, v));
                        all.verdicts.extend(verdicts);
                        let not_seen = judged.not_seen.into_iter().map(|u| (p, s, u));
                        all.not_seen.extend(not_seen);
                        all.told.always.extend(judged.told.always);
                        all.told.sometimes.extend(judged.told.sometimes);
                    }
                }
            }
        }
        all.gaps.extend(found.into_iter().map(|name| Gap {
            kind: "extra",
            file: format!("{}/{name}", platform.directory),
            why: "the campaign does not state it".into(),
        }));
    }
    // Beside the platforms' directories other files are only counted, but a run there is a run nobody stated.
    let mut beside = BTreeSet::new();
    walk(observations, "", &mut beside)?;
    let within = |file: &String| {
        let directory = |p: &Platform| Path::new(file).starts_with(&p.directory);
        c.platforms.iter().any(directory)
    };
    for file in beside.into_iter().filter(|f| !within(f)) {
        if is_run(&file) {
            all.gaps.push(Gap {
                kind: "extra",
                file,
                why: "it is a run outside every platform of the campaign".into(),
            });
        } else {
            all.not_read += 1;
        }
    }
    Ok(all)
}

/// How often each verdict occurs. `not_modelled` is left out when it does not, as in `chronos-differential/1`.
fn counts<'v>(verdicts: impl Iterator<Item = &'v Verdict>) -> Vec<(&'static str, u64)> {
    let mut counts: Vec<(&'static str, u64)> =
        differential::VERDICTS_2.iter().map(|v| (*v, 0)).collect();
    for v in verdicts {
        if let Some(count) = counts.iter_mut().find(|(name, _)| *name == v.verdict) {
            count.1 += 1;
        }
    }
    counts.retain(|(name, n)| *n > 0 || *name != differential::NOT_MODELLED);
    counts
}

fn counts_json(counts: &[(&str, u64)]) -> Json {
    let field = |(name, n): &(&str, u64)| (name.to_string(), Json::int(*n));
    Json::Object(counts.iter().map(field).collect())
}

fn is_notable(v: &Verdict) -> bool {
    ["discrepancy", "reproduced"].contains(&v.verdict)
        || (v.verdict == differential::NOT_MODELLED && v.observed == "fail")
}

/// One of its verdicts, and every observation that has it.
type Group<'a> = (&'a Verdict, Vec<&'a str>);

/// Everything that is not a plain agreement, one item per platform, scenario, property and observed value.
fn notable(c: &Campaign, all: &Compared) -> Vec<(String, Json)> {
    let mut groups: BTreeMap<(usize, usize, &str, &str), Group> = BTreeMap::new();
    for (p, s, v) in all.verdicts.iter().filter(|(_, _, v)| is_notable(v)) {
        groups
            .entry((*p, *s, &v.property, &v.observed))
            .or_insert((v, Vec::new()))
            .1
            .push(&v.observation);
    }
    let one = |((p, s, property, observed), (v, runs)): (_, Group)| {
        let (p, s): (usize, usize) = (p, s);
        let (platform, scenario) = (&c.platforms[p].name, &c.scenarios[s].name);
        let (property, observed): (&str, &str) = (property, observed);
        let line = format!(
            "# {platform} {scenario}: {property} {} in {} runs (predicted {}, observed {observed})",
            v.verdict,
            runs.len(),
            v.predicted,
        );
        let json = Json::object([
            ("platform", Json::str(platform)),
            ("scenario", Json::str(scenario)),
            ("property", Json::str(property)),
            ("verdict", Json::str(v.verdict)),
            ("predicted", Json::str(&v.predicted)),
            ("observed", Json::str(observed)),
            (
                "observations",
                Json::Array(runs.into_iter().map(Json::str).collect()),
            ),
        ]);
        (line, json)
    };
    groups.into_iter().map(one).collect()
}

/// `N runs`, and in how many of them the model had a failure that nobody could see.
fn unseen_in(runs: usize, failures: usize) -> String {
    match failures {
        0 => format!("{runs} runs"),
        n => format!("{runs} runs, {n} of them with a predicted failure"),
    }
}

/// Each name with the number of times it is there: `a in 3 runs; b in 1 runs`.
fn each_in_runs(names: &[String]) -> String {
    let mut found: BTreeMap<&str, usize> = BTreeMap::new();
    for name in names {
        *found.entry(name).or_default() += 1;
    }
    let each = found.iter().map(|(name, n)| format!("{name} in {n} runs"));
    each.collect::<Vec<_>>().join("; ")
}

/// What leaves no gap and would otherwise pass in silence. In versions 1 and 2 that is everything that was not seen, and
/// in version 1 also what version 2 counts: their recorded results stay the same. In every version it is a check that had
/// nothing to judge and that only some runs of the model judged, because that can be right.
fn passed_over(c: &Campaign, all: &Compared) -> Vec<String> {
    let mut lines = Vec::new();
    for measurement in [false, true] {
        let mut found: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        let these = all.not_seen.iter().map(|(_, _, u)| u);
        for u in these.filter(|u| c.version < 3 && u.measurement == measurement) {
            let count = found.entry(&u.what).or_default();
            count.0 += 1;
            count.1 += usize::from(u.failure);
        }
        if found.is_empty() {
            continue;
        }
        let each: Vec<String> = found
            .iter()
            .map(|(what, (runs, failures))| format!("{what} in {}", unseen_in(*runs, *failures)))
            .collect();
        lines.push(format!(
            "# in the prediction and not seen, which is no gap in version {}: {} {}: {}",
            c.version,
            found.len(),
            if measurement {
                "measurements"
            } else {
                "checks"
            },
            each.join("; ")
        ));
    }
    if c.version == 1 && !all.told.always.is_empty() {
        lines.push(format!(
            "# the model always had these and the run had not, which is no gap in version 1: {}",
            each_in_runs(&all.told.always)
        ));
    }
    if !all.told.sometimes.is_empty() {
        lines.push(format!(
            "# nothing to judge here, as in some runs of the model but not in all: {}",
            each_in_runs(&all.told.sometimes)
        ));
    }
    lines
}

/// Each item of `not_seen` with what came of it, as a line and for the report.
fn excuses(c: &Campaign, all: &Compared) -> Vec<(String, Json)> {
    let one = |e: &Excused| {
        let these = all.not_seen.iter();
        let these = these.filter(|(p, s, u)| u.what == e.what && e.covers(*p, *s));
        let (runs, failures) = these.fold((0, 0), |(runs, failures), (_, _, u)| {
            (runs + 1, failures + usize::from(u.failure))
        });
        let compared = all.runs.iter().filter(|((p, s), _)| e.covers(*p, *s));
        let compared: u64 = compared.map(|(_, n)| n).sum();
        let line = format!(
            "# not seen, as the campaign file says: {} in {} ({compared} compared): {}",
            e.what,
            unseen_in(runs, failures),
            e.why
        );
        let mut json = e.json.clone();
        if let Json::Object(fields) = &mut json {
            for (key, n) in [
                ("runs_compared", compared),
                ("runs_without_it", runs as u64),
                ("predicted_failures_not_seen", failures as u64),
            ] {
                fields.push((key.to_string(), Json::int(n)));
            }
        }
        (line, json)
    };
    c.not_seen.iter().map(one).collect()
}

fn table(c: &Campaign, all: &Compared) -> Result<ResultTable> {
    let columns = [
        "platform",
        "scenario",
        "observation",
        "run",
        "property",
        "kind",
        "predicted",
        "observed",
        "verdict",
    ];
    let row = |(p, s, v): &(usize, usize, Verdict)| {
        vec![
            c.platforms[*p].name.clone(),
            c.scenarios[*s].name.clone(),
            v.observation.clone(),
            v.run.to_string(),
            v.property.clone(),
            v.kind.clone(),
            v.predicted.clone(),
            v.observed.clone(),
            v.verdict.to_string(),
        ]
    };
    ResultTable::new(
        columns.map(String::from).to_vec(),
        all.verdicts.iter().map(row).collect(),
    )
}

/// `campaign FILE OBSERVATIONS DIR`.
pub fn campaign(
    file: &str,
    observations: &str,
    directory: &str,
    build: &BuildProvenance,
) -> Result<Done> {
    let c = parse(Path::new(file))?;
    let all = compare_all(&c, Path::new(observations))?;
    let of = |p: Option<usize>, s: Option<usize>| {
        counts(
            all.verdicts
                .iter()
                .filter(|(vp, vs, _)| p.is_none_or(|p| p == *vp) && s.is_none_or(|s| s == *vs))
                .map(|(_, _, v)| v),
        )
    };
    let discrepancies = all
        .verdicts
        .iter()
        .filter(|(_, _, v)| v.verdict == "discrepancy")
        .count();
    let status = status(all.gaps.len(), discrepancies);
    let per_platform = c.runs * c.scenarios.len() as u64;
    let expected = per_platform * c.platforms.len() as u64;
    let compared: u64 = all.runs.values().sum();
    let notable = notable(&c, &all);

    let mut lines = vec![format!(
        "# campaign {}: {} {}, {} platforms, {} scenarios, {} runs of each: {expected} runs expected",
        c.name,
        c.system.title(),
        c.revision,
        c.platforms.len(),
        c.scenarios.len(),
        c.runs
    )];
    let mut platforms = Vec::new();
    for (p, platform) in c.platforms.iter().enumerate() {
        let runs = |s: usize| all.runs.get(&(p, s)).copied().unwrap_or(0);
        let ran: u64 = (0..c.scenarios.len()).map(runs).sum();
        let seen = of(Some(p), None);
        let shown: Vec<String> = seen.iter().map(|(v, n)| format!("{n} {v}")).collect();
        lines.push(format!(
            "# {}: {ran} of {per_platform} runs compared, {} verdicts: {}",
            platform.name,
            seen.iter().map(|(_, n)| n).sum::<u64>(),
            shown.join(", ")
        ));
        let scenarios = c.scenarios.iter().enumerate().map(|(s, planned)| {
            Json::object([
                ("scenario", Json::str(&planned.name)),
                ("model", Json::str(&planned.prediction.model)),
                ("runs_compared", Json::int(runs(s))),
                ("verdicts", counts_json(&of(Some(p), Some(s)))),
            ])
        });
        platforms.push(Json::object([
            ("platform", Json::str(&platform.name)),
            ("binary_sha256", Json::str(&platform.binary)),
            ("archive_sha256", Json::str(&platform.archive)),
            ("runs_expected", Json::int(per_platform)),
            ("runs_compared", Json::int(ran)),
            ("verdicts", counts_json(&seen)),
            ("scenarios", Json::Array(scenarios.collect())),
        ]));
    }
    lines.extend(notable.iter().map(|(line, _)| line.clone()));
    let excuses = excuses(&c, &all);
    lines.extend(excuses.iter().map(|(line, _)| line.clone()));
    lines.extend(passed_over(&c, &all));
    let gap = |g: &Gap| format!("{} {}: {}", g.kind, g.file, g.why);
    lines.extend(all.gaps.iter().map(gap));

    let campaign_sha256 = sha256::hex_digest(c.text.as_bytes());
    let file_name = Path::new(file).file_name().unwrap_or_default();
    let file_name = file_name.to_string_lossy().to_string();
    let summary = counts_json(&of(None, None));
    let limitations = REPORT_LIMITATIONS.iter().map(|l| Json::str(*l)).collect();
    let schema = if c.version == 3 { REPORT_2 } else { REPORT };
    let mut report = Json::object([
        ("schema", Json::str(schema)),
        ("evidence_class", Json::str(differential::COMPARED_CLASS)),
        ("name", Json::str(&c.name)),
        (
            "campaign",
            Json::object([
                ("file", Json::str(&file_name)),
                ("sha256", Json::str(&campaign_sha256)),
            ]),
        ),
        ("written", c.written.clone()),
        ("accepts", Json::str(NOTHING)),
        ("system", Json::str(c.system.name())),
        ("system_revision", Json::str(&c.revision)),
        ("harness", Json::str(&c.harness.0)),
        ("harness_revision", Json::str(&c.harness.1)),
        ("status", Json::str(status)),
        ("runs_expected", Json::int(expected)),
        ("runs_compared", Json::int(compared)),
        (
            "gaps",
            Json::Array(
                all.gaps
                    .iter()
                    .map(|g| {
                        Json::object([
                            ("kind", Json::str(g.kind)),
                            ("file", Json::str(&g.file)),
                            ("why", Json::str(&g.why)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("verdicts", summary.clone()),
        ("discrepancies", Json::int(discrepancies as u64)),
        (
            "notable",
            Json::Array(notable.into_iter().map(|(_, json)| json).collect()),
        ),
        ("platforms", Json::Array(platforms)),
        ("review_required", c.review.clone()),
        ("limitations", Json::Array(limitations)),
    ]);
    if let (3, Json::Object(fields)) = (c.version, &mut report) {
        let items = excuses.into_iter().map(|(_, json)| json).collect();
        let before = fields.iter().position(|(key, _)| key == "platforms");
        fields.insert(before.unwrap(), (NOT_SEEN.into(), Json::Array(items)));
    }

    let table = table(&c, &all)?;
    let header = build.line(&c.name, compared as usize);
    let input = |(file, sha): &(String, String)| {
        Json::object([("file", Json::str(file)), ("sha256", Json::str(sha))])
    };
    let bundle = Bundle {
        command: "campaign",
        experiment: c.name.clone(),
        identity: Json::object([
            ("command", Json::str("campaign")),
            (
                "campaign_file",
                Json::object([
                    ("file", Json::str(&file_name)),
                    ("bytes", Json::int(c.text.len() as u64)),
                    ("sha256", Json::str(&campaign_sha256)),
                    ("text", Json::str(&c.text)),
                ]),
            ),
            (
                "observation_files",
                Json::Array(all.inputs.iter().map(input).collect()),
            ),
        ]),
        // The runs this command compared. What the campaign lacks is in its report and in `status` below.
        runs: Runs {
            expected: compared as usize,
            completed: compared as usize,
            failed: 0,
            cancelled: 0,
        },
        invariants: Json::object([
            ("measured", Json::Bool(true)),
            ("status", Json::str(status)),
            ("gaps", Json::int(all.gaps.len() as u64)),
            ("summary", summary),
            ("discrepancies", Json::int(discrepancies as u64)),
        ]),
        rendering: Json::Null,
        artifacts: vec![
            Artifact {
                path: format!("{}-campaign.json", c.name),
                kind: CAMPAIGN_REPORT_KIND,
                content: report.pretty().into_bytes(),
                facts: vec![("status".into(), Json::str(status))],
            },
            Artifact {
                path: format!("{}-verdicts.csv", c.name),
                kind: CAMPAIGN_TABLE_KIND,
                content: format!("{header}\n{}", table.to_csv()).into_bytes(),
                facts: vec![("rows".into(), Json::int(table.rows().len() as u64))],
            },
        ],
        build: build.clone(),
        executable: crate::provenance::executable_digest(),
    };
    let out = Path::new(directory);
    let manifest = bundle.commit(out)?;
    for a in &bundle.artifacts {
        lines.push(format!("wrote {}", out.join(&a.path).display()));
    }
    lines.push(format!("wrote {} (evidence manifest)", manifest.display()));
    if all.not_read > 0 {
        lines.push(format!(
            "# {} other files beside the platforms' observations were not read",
            all.not_read
        ));
    }
    if c.afterwards {
        lines.push(
            "# the campaign file was written afterwards: it fixed nothing before the runs".into(),
        );
    }
    lines.push(format!(
        "# this accepts nothing; still to be reviewed by: {}",
        c.reviewers.join("; ")
    ));
    lines.push(format!(
        "{status}: {compared} of {expected} runs compared, {} gaps, {discrepancies} discrepancies",
        all.gaps.len()
    ));
    Ok(Done {
        lines,
        status: i32::from(status != "agrees"),
    })
}
