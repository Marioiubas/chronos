//! IntelligenceOS evidence envelopes v1 from Chronos bundles (ADR-0050).
//!
//! The envelope is IntelligenceOS's format (`schemas/evidence-envelope.v1.schema.json` at `cc06e28`): `source`,
//! `subject`, `kind`, `status`, `title`, and a free `detail`. Chronos's part is the `detail`, versioned as
//! [`SPEC`]. Everything here is pure: the caller has already verified the bundle and read its files.

use crate::error::{Error, Result};
use crate::evidence::Json;

/// The version of Chronos's `detail` shape.
pub const SPEC: &str = "chronos.simulation-evidence/1";
/// The envelope's `source`.
pub const SOURCE: &str = "chronos";
/// The IntelligenceOS revision whose envelope v1 and status rules this follows.
pub const INTELLIGENCEOS: &str = "intelligenceos@cc06e28f1fc6f5f0f4f87f2bedb70ef25d19914f14fb518b625caaef8ed860c7 (evidence envelope v1)";

const SIMULATED: &str = "Simulated result: a seeded run of a model in logical time, not an observation of a deployed system";

/// What one bundle gives the envelope, read by the caller after `verify-evidence` passed.
pub struct Input<'a> {
    /// The manifest's file name.
    pub manifest_file: &'a str,
    pub manifest_sha256: &'a str,
    pub manifest: &'a Json,
    /// A `scenario` bundle's invariant report.
    pub invariants: Option<&'a Json>,
    /// An `explore` bundle's cells table, as written (provenance line first).
    pub cells: Option<&'a str>,
    /// `bind=REPO`: the absolute repository path and the manifest's absolute path.
    pub bind: Option<(&'a str, &'a str)>,
}

/// The envelope's `status` values, as IntelligenceOS spells them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    Inconclusive,
    Info,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Fail => "fail",
            Status::Inconclusive => "inconclusive",
            Status::Info => "info",
        }
    }
}

fn s(json: Option<&Json>) -> String {
    json.and_then(Json::as_str).unwrap_or("").to_string()
}

fn i(json: Option<&Json>) -> i128 {
    json.and_then(Json::as_int).unwrap_or(0)
}

fn field(json: &Json, path: &[&str]) -> Option<Json> {
    let mut at = json;
    for key in path {
        at = at.get(key)?;
    }
    Some(at.clone())
}

/// `1 invariant`, `2 invariants`.
fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

fn obj(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn strs(items: &[&str]) -> Json {
    Json::Array(items.iter().map(|t| Json::str(*t)).collect())
}

/// Whether the build can be rebuilt from its revision: a clean tree and a full commit id.
fn rebuildable(build: &Json) -> bool {
    let revision = s(build.get("revision"));
    s(build.get("tree")) == "clean"
        && revision.len() == 40
        && revision
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// IntelligenceOS's name rule for `source` and `kind`, and the subject rule.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'))
}

/// The input file a bundle names in its identity (`scenario_file` or `space_file`): name, SHA-256, and text.
fn input_file(identity: &Json, key: &str) -> Result<(String, String, Json)> {
    let file = identity
        .get(key)
        .ok_or_else(|| Error::Argument(format!("the manifest's identity has no {key}")))?;
    let text = s(file.get("text"));
    Ok((
        s(file.get("file")),
        s(file.get("sha256")),
        Json::parse(&text)?,
    ))
}

/// One envelope for one verified bundle, or a refusal for a bundle this command does not convert.
pub fn envelope(input: &Input) -> Result<Json> {
    let manifest = input.manifest;
    let command = s(manifest.get("command"));
    let identity = manifest
        .get("identity")
        .ok_or_else(|| Error::Argument(format!("{} has no identity", input.manifest_file)))?;
    let build = manifest.get("build").cloned().unwrap_or(Json::Null);
    let experiment = s(manifest.get("experiment"));
    let (kind, status, title, mut detail, model) = match command.as_str() {
        "scenario" => run(input, identity, &build, &experiment)?,
        "explore" => exploration(input, identity, &experiment)?,
        "minimize" => minimization(manifest, identity, &experiment)?,
        other => {
            return Err(Error::Argument(format!(
                "{} was written by {other:?}; envelopes are written for scenario, explore, and minimize bundles (ADR-0050)",
                input.manifest_file
            )))
        }
    };
    let subject = format!("simulation:{model}/{experiment}");
    if model.is_empty() || experiment.is_empty() || !valid_name(kind) {
        return Err(Error::Argument(format!(
            "{} gives no model or name for the subject",
            input.manifest_file
        )));
    }
    let mut provenance = vec![
        ("revision", Json::str(s(build.get("revision")))),
        ("tree", Json::str(s(build.get("tree")))),
        ("sources", Json::str(s(build.get("sources")))),
        ("rust", Json::str(s(build.get("rustc_release")))),
    ];
    if !rebuildable(&build) {
        provenance.push((
            "note",
            Json::str("not rebuildable from a revision: the tree was not clean or the revision is unknown"),
        ));
    }
    let mut common = vec![
        ("spec", Json::str(SPEC)),
        ("evidence_class", Json::str("simulated result")),
        ("follows", Json::str(INTELLIGENCEOS)),
        (
            "bundle",
            obj(vec![
                ("command", Json::str(&command)),
                ("manifest", Json::str(input.manifest_file)),
                ("manifest_sha256", Json::str(input.manifest_sha256)),
                ("identity_sha256", Json::str(s(manifest.get("identity_sha256")))),
                ("results_sha256", Json::str(s(manifest.get("results_sha256")))),
                ("verify", Json::str(format!("chronos verify-evidence {}", input.manifest_file))),
            ]),
        ),
        ("build", obj(provenance)),
        (
            "time",
            Json::str("logical ticks; a tick is not a measured second unless a cited calibration maps it to one"),
        ),
    ];
    if let Some((repo, manifest_path)) = input.bind {
        if !rebuildable(&build) {
            return Err(Error::Argument(format!(
                "{}: bind= needs a build from a clean tree with a known revision, so that the git binding names the code that ran",
                input.manifest_file
            )));
        }
        common.push((
            "binds",
            obj(vec![
                (
                    "git",
                    obj(vec![
                        ("repo", Json::str(repo)),
                        ("commit", Json::str(s(build.get("revision")))),
                    ]),
                ),
                (
                    "files",
                    Json::Object(vec![(
                        manifest_path.to_string(),
                        Json::str(input.manifest_sha256),
                    )]),
                ),
            ]),
        ));
    }
    if let Json::Object(fields) = &mut detail {
        let mut all: Vec<(String, Json)> = common
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        all.append(fields);
        *fields = all;
    }
    Ok(obj(vec![
        ("source", Json::str(SOURCE)),
        ("subject", Json::str(subject)),
        ("kind", Json::str(kind)),
        ("status", Json::str(status.word())),
        ("title", Json::str(title)),
        ("detail", detail),
    ]))
}

type Parts = (&'static str, Status, String, Json, String);

fn run(input: &Input, identity: &Json, build: &Json, name: &str) -> Result<Parts> {
    let (file, sha, scenario) = input_file(identity, "scenario_file")?;
    let model = s(scenario.get("model"));
    let seed = i(scenario.get("seed"));
    let report = input.invariants.ok_or_else(|| {
        Error::Argument(format!("{} has no invariant report", input.manifest_file))
    })?;
    let checks = report.get("checks").and_then(Json::as_array).unwrap_or(&[]);
    let is_hypothesis = |c: &Json| s(c.get("kind")) == "hypothesis";
    let count = |hypothesis: bool, status: &str| {
        checks
            .iter()
            .filter(|c| is_hypothesis(c) == hypothesis && s(c.get("status")) == status)
            .count()
    };
    let (passed, failed, unexercised) = (
        count(false, "pass"),
        count(false, "fail"),
        count(false, "not_exercised"),
    );
    let hypotheses_failed = count(true, "fail");
    let failing: Vec<Json> = checks
        .iter()
        .filter(|c| s(c.get("status")) == "fail")
        .map(|c| {
            let violations = c.get("violations").and_then(Json::as_array).unwrap_or(&[]);
            obj(vec![
                ("id", Json::str(s(c.get("id")))),
                (
                    "kind",
                    Json::str(if is_hypothesis(c) {
                        "hypothesis"
                    } else {
                        "invariant"
                    }),
                ),
                ("violations", Json::int(violations.len() as i128)),
                (
                    "first",
                    violations
                        .first()
                        .map_or(Json::Null, |v| Json::str(s(v.get("message")))),
                ),
            ])
        })
        .collect();
    let clean = rebuildable(build);
    let (status, verdict) = if failed > 0 {
        (Status::Fail, "FAIL")
    } else if passed == 0 || !clean {
        (Status::Inconclusive, "INCONCLUSIVE")
    } else {
        (Status::Pass, "PASS")
    };
    let mut title = format!("Chronos {verdict} · simulation of {model} · {name} · seed {seed} · ");
    title += &if failed > 0 {
        format!("{} failed", plural(failed, "invariant"))
    } else if passed == 0 {
        "no invariant exercised".to_string()
    } else {
        format!(
            "{} held, {unexercised} not exercised",
            plural(passed, "invariant")
        )
    };
    if hypotheses_failed > 0 {
        title += &format!(
            " · {} failed (reported only)",
            if hypotheses_failed == 1 {
                "1 hypothesis".to_string()
            } else {
                format!("{hypotheses_failed} hypotheses")
            }
        );
    }
    if failed == 0 && passed > 0 && !clean {
        title += " · built from an unclean tree";
    }
    title += " · simulated, not observed";
    let artifacts = field(input.manifest, &["results", "artifacts"]).unwrap_or(Json::Array(vec![]));
    let of_kind = |kind: &str| {
        artifacts
            .as_array()
            .unwrap_or(&[])
            .iter()
            .find(|a| s(a.get("kind")) == kind)
            .cloned()
    };
    let trace = of_kind("trace-json-lines");
    let run_file = of_kind("run-file");
    let replay = match &run_file {
        Some(r) => format!("chronos replay {}", s(r.get("path"))),
        None => format!("chronos scenario {file} DIR"),
    };
    let mut scenario_detail = vec![
        ("name", Json::str(name)),
        ("catalog", Json::str(s(scenario.get("scenario")))),
        ("file", Json::str(&file)),
        ("sha256", Json::str(&sha)),
        ("seed", Json::int(seed)),
    ];
    if let Some(source) = identity.get("model_source") {
        scenario_detail.push(("model_source", source.clone()));
    }
    let detail = obj(vec![
        ("model", Json::str(&model)),
        ("scenario", obj(scenario_detail)),
        (
            "threshold",
            obj(vec![
                ("max_invariant_violations", Json::int(0)),
                ("runs", Json::int(1)),
                ("min_exercised", Json::int(1)),
            ]),
        ),
        (
            "invariants",
            obj(vec![
                ("verdict", Json::str(s(report.get("verdict")))),
                ("passed", Json::int(passed as i128)),
                ("failed", Json::int(failed as i128)),
                ("not_exercised", Json::int(unexercised as i128)),
                ("hypotheses_failed", Json::int(hypotheses_failed as i128)),
                ("failing", Json::Array(failing)),
            ]),
        ),
        (
            "trace",
            obj(vec![
                ("file", Json::str(trace.as_ref().map(|t| s(t.get("path"))).unwrap_or_default())),
                ("sha256", Json::str(trace.as_ref().map(|t| s(t.get("sha256"))).unwrap_or_default())),
                ("events", Json::int(trace.as_ref().map_or(0, |t| i(t.get("events"))))),
            ]),
        ),
        ("replay", Json::str(replay)),
        (
            "limitations",
            strs(&[
                SIMULATED,
                "One seeded run: zero violations is not zero risk, and it says nothing about seeds or schedules not run",
                "Hypotheses are reported and never change the status",
                "The bundle is unsealed: anyone who can write its files can recompute its digests",
            ]),
        ),
    ]);
    Ok(("simulation_run", status, title, detail, model))
}

fn exploration(input: &Input, identity: &Json, name: &str) -> Result<Parts> {
    let (file, sha, space) = input_file(identity, "space_file")?;
    let model = s(space.get("base").and_then(|b| b.get("model")));
    let target = s(identity.get("target"));
    let runs = i(field(input.manifest, &["results", "runs", "completed"]).as_ref());
    let found = i(field(input.manifest, &["results", "invariants", "found"]).as_ref());
    let text = input
        .cells
        .ok_or_else(|| Error::Argument(format!("{} has no cells table", input.manifest_file)))?;
    let mut lines = text.lines().skip(1);
    let header: Vec<&str> = lines.next().unwrap_or("").split(',').collect();
    let mut cells = Vec::new();
    for line in lines.filter(|l| !l.is_empty()) {
        let values: Vec<&str> = line.split(',').collect();
        if values.len() != header.len() {
            return Err(Error::Argument(format!(
                "{}: a cells row does not have {} fields: {line}",
                input.manifest_file,
                header.len()
            )));
        }
        cells.push(Json::Object(
            header
                .iter()
                .zip(values)
                .map(|(k, v)| (k.to_string(), Json::str(v)))
                .collect(),
        ));
    }
    let seeds = space.get("seeds").cloned().unwrap_or(Json::Null);
    let kept: Vec<Json> = field(input.manifest, &["results", "artifacts"])
        .and_then(|a| a.as_array().map(<[Json]>::to_vec))
        .unwrap_or_default()
        .into_iter()
        .filter(|a| s(a.get("kind")) == "scenario-file")
        .map(|a| {
            obj(vec![
                ("file", Json::str(s(a.get("path")))),
                ("sha256", Json::str(s(a.get("sha256")))),
                ("failing_checks", Json::str(s(a.get("failing_checks")))),
            ])
        })
        .collect();
    let title = format!(
        "Chronos INFO · exploration of {model} · {name} · {target} found in {found} of {runs} runs · simulated, not observed"
    );
    let mut limitations = vec![
        SIMULATED.to_string(),
        "Only the listed schedules and seeds were explored: a cell that found nothing is not a proof".into(),
        "Exploration is info: a failure that should gate is saved as a contract (ADR-0048)".into(),
    ];
    let count = |key| i(field(input.manifest, &["results", "invariants", key]).as_ref());
    if space.get("generate").is_some() {
        limitations.push(format!(
            "The schedules were generated: {} of {} combinations were tried and {} runs were skipped as invalid. Coverage is not correctness (ADR-0066)",
            count("schedules"),
            count("combinations"),
            count("skipped_runs")
        ));
    }
    let detail = obj(vec![
        ("model", Json::str(&model)),
        (
            "space",
            obj(vec![
                ("file", Json::str(&file)),
                ("sha256", Json::str(&sha)),
                ("target", Json::str(&target)),
                ("seeds", seeds),
                (
                    "order",
                    identity.get("order").cloned().unwrap_or(Json::Null),
                ),
            ]),
        ),
        (
            "explored",
            obj(vec![("runs", Json::int(runs)), ("found", Json::int(found))]),
        ),
        ("cells", Json::Array(cells)),
        ("kept", Json::Array(kept)),
        (
            "limitations",
            Json::Array(limitations.into_iter().map(Json::str).collect()),
        ),
    ]);
    Ok(("simulation_exploration", Status::Info, title, detail, model))
}

fn minimization(manifest: &Json, identity: &Json, name: &str) -> Result<Parts> {
    let (file, sha, scenario) = input_file(identity, "scenario_file")?;
    let model = s(scenario.get("model"));
    let target = s(identity.get("target"));
    let candidates = i(field(manifest, &["results", "runs", "completed"]).as_ref());
    let kept = i(field(manifest, &["results", "invariants", "kept"]).as_ref());
    let minimized = field(manifest, &["results", "artifacts"])
        .and_then(|a| a.as_array().map(<[Json]>::to_vec))
        .unwrap_or_default()
        .into_iter()
        .find(|a| s(a.get("kind")) == "scenario-file")
        .unwrap_or(Json::Null);
    let title = format!(
        "Chronos INFO · minimization of {model} · {name} · {target} still fails · {candidates} candidates, {kept} kept · simulated, not observed"
    );
    let detail = obj(vec![
        ("model", Json::str(&model)),
        (
            "from",
            obj(vec![
                ("file", Json::str(&file)),
                ("sha256", Json::str(&sha)),
            ]),
        ),
        (
            "to",
            obj(vec![
                ("file", Json::str(s(minimized.get("path")))),
                ("sha256", Json::str(s(minimized.get("sha256")))),
            ]),
        ),
        ("target", Json::str(&target)),
        ("seed", Json::int(i(scenario.get("seed")))),
        ("candidates", Json::int(candidates)),
        ("kept", Json::int(kept)),
        (
            "budget_spent",
            field(manifest, &["results", "invariants", "budget_spent"]).unwrap_or(Json::Null),
        ),
        (
            "limitations",
            strs(&[
                SIMULATED,
                "1-minimal for the fixed passes of ADR-0049, not the smallest scenario that fails",
            ]),
        ),
    ]);
    Ok((
        "simulation_minimization",
        Status::Info,
        title,
        detail,
        model,
    ))
}

#[cfg(test)]
mod tests;
