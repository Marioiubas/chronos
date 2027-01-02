//! EXP-0069 as a campaign, and the same campaign with one thing wrong at a time.

use super::campaign_run::{campaign, Done};
use super::differential_run::predict_as;
use crate::digest::sha256;
use crate::error::Result;
use crate::evidence::{verify, Json};
use crate::exploration::set_path;
use crate::provenance;
use std::fs;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const FILE: &str = "campaigns/computemesh-1.3.0-services.json";
const DATA: &str = "../docs/06-experiments/data/exp-0069";
const NAME: &str = "computemesh-1.3.0-services";

fn at(path: &str) -> PathBuf {
    Path::new(ROOT).join(path)
}

/// A directory of this test's own, removed at its end.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = at("target").join(format!("campaign-{}-{name}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn run(file: &Path, observations: &Path, out: &Path) -> Result<Done> {
    let text = |p: &Path| p.to_string_lossy().to_string();
    let build = provenance::current();
    campaign(&text(file), &text(observations), &text(out), &build)
}

fn report(out: &Path) -> Json {
    let file = out.join(format!("{NAME}-campaign.json"));
    Json::parse(&fs::read_to_string(file).unwrap()).unwrap()
}

/// A small campaign: two scenarios with two runs each on both platforms, in a directory where they can be changed.
fn small(name: &str) -> (Dir, PathBuf) {
    let dir = Dir::new(name);
    let mut json = Json::parse(&fs::read_to_string(at(FILE)).unwrap()).unwrap();
    let Json::Object(fields) = &mut json else {
        panic!()
    };
    for (key, value) in fields.iter_mut() {
        match (key.as_str(), value) {
            ("runs_per_scenario", v) => *v = Json::int(2u64),
            ("scenarios", Json::Array(items)) => items.retain(|s| {
                let name = s.get("name").and_then(Json::as_str).unwrap();
                ["service-stop", "service-stop-not-saved"].contains(&name)
            }),
            _ => {}
        }
    }
    let text = json
        .pretty()
        .replace("\"../../docs", "\"../../../docs")
        .replace("\"../differential", "\"../../differential");
    let file = dir.file("campaign.json");
    fs::write(&file, text).unwrap();
    for host in ["linux", "macos"] {
        for scenario in ["service-stop", "service-stop-not-saved"] {
            let within = format!("{host}/observations/{scenario}");
            let to = dir.file("runs").join(&within);
            fs::create_dir_all(&to).unwrap();
            for run in ["run-1.json", "run-2.json"] {
                fs::copy(at(DATA).join(&within).join(run), to.join(run)).unwrap();
            }
        }
    }
    (dir, file)
}

const RUN: &str = "linux/observations/service-stop/run-2.json";

fn edit(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{from}");
    fs::write(path, text.replacen(from, to, 1)).unwrap();
}

/// Changes the small campaign, compares it, and returns its status and its gaps as `kind file: why`.
fn gaps(name: &str, change: impl Fn(&Path)) -> (String, Vec<String>) {
    let (dir, file) = small(name);
    change(&dir.file("runs"));
    let done = run(&file, &dir.file("runs"), &dir.file("out")).unwrap();
    let report = report(&dir.file("out"));
    let status = report.get("status").and_then(Json::as_str).unwrap();
    assert_eq!(done.status, i32::from(status != "agrees"));
    assert!(done.lines.last().unwrap().starts_with(status));
    let text = |g: &Json, key: &str| g.get(key).and_then(Json::as_str).unwrap().to_string();
    let gaps = report.get("gaps").and_then(Json::as_array).unwrap();
    let gaps: Vec<String> = gaps
        .iter()
        .map(|g| {
            format!(
                "{} {}: {}",
                text(g, "kind"),
                text(g, "file"),
                text(g, "why")
            )
        })
        .collect();
    for gap in &gaps {
        assert!(done.lines.contains(gap), "{gap} is not printed");
    }
    (status.to_string(), gaps)
}

fn one_gap(name: &str, change: impl Fn(&Path)) -> String {
    let (status, gaps) = gaps(name, change);
    assert_eq!(status, "incomplete");
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    gaps[0].clone()
}

/// The rows of a table without its provenance line and header.
fn rows(file: &Path) -> Vec<String> {
    let text = fs::read_to_string(file).unwrap();
    text.lines().skip(2).map(String::from).collect()
}

/// ADR-0066 P6: the 8,350 verdicts per host that EXP-0069 recorded, row for row.
#[test]
fn exp_0069_is_reproduced() {
    let dir = Dir::new("exp-0069");
    let done = run(&at(FILE), &at(DATA), &dir.0).unwrap();
    assert_eq!(done.status, 0, "{:#?}", done.lines);
    let said = |what: &str| done.lines.iter().any(|l| l.contains(what));
    assert!(said(
        "agrees: 460 of 460 runs compared, 0 gaps, 0 discrepancies"
    ));
    assert!(said("was written afterwards"));
    assert!(said("this accepts nothing"));
    let all = rows(&dir.file(&format!("{NAME}-verdicts.csv")));
    assert_eq!(all.len(), 16_700);
    for (host, platform) in [("linux", "linux-x86_64,"), ("macos", "macos-arm64,")] {
        // A campaign's row is `compare`'s with the platform and the scenario before it.
        let mut now: Vec<&str> = all
            .iter()
            .filter_map(|r| r.strip_prefix(platform))
            .map(|r| r.split_once(',').unwrap().1)
            .collect();
        let mut recorded = Vec::new();
        for item in fs::read_dir(at(DATA).join(host).join("differentials")).unwrap() {
            let path = item.unwrap().path();
            if path.extension().is_some_and(|e| e == "csv") {
                recorded.extend(rows(&path));
            }
        }
        now.sort_unstable();
        recorded.sort_unstable();
        assert_eq!(now.len(), 8350);
        assert!(now == recorded, "{host} differs");
    }
}

#[test]
fn one_observation_removed_makes_it_incomplete() {
    let gap = one_gap("missing", |runs| fs::remove_file(runs.join(RUN)).unwrap());
    assert_eq!(gap, format!("missing {RUN}: there is no such file"));
    let (status, gaps) = gaps("no-platform", |runs| {
        fs::remove_dir_all(runs.join("macos")).unwrap()
    });
    assert_eq!((status.as_str(), gaps.len()), ("incomplete", 4));
}

#[test]
fn an_extra_run_makes_it_incomplete_wherever_it_is() {
    for (name, extra) in [
        ("more", "linux/observations/service-stop/run-3.json"),
        ("other", "linux/observations/replica-crash/run-1.json"),
        ("notes", "macos/observations/notes.txt"),
        ("platform", "windows/observations/service-stop/run-1.json"),
        ("hidden", "linux/kept/run-9.json"),
    ] {
        let gap = one_gap(name, |runs| {
            let to = runs.join(extra);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(runs.join(RUN), to).unwrap();
        });
        assert!(gap.starts_with(&format!("extra {extra}: ")), "{gap}");
    }
    let (status, _) = gaps("beside", |runs| {
        fs::write(runs.join("linux/summary.txt"), "not a run").unwrap()
    });
    assert_eq!(status, "agrees");
}

#[test]
fn an_inconclusive_run_makes_it_incomplete() {
    let gap = one_gap("ended", |runs| {
        let run = runs.join(RUN);
        edit(
            &run,
            "\"run_status\": \"success\"",
            "\"run_status\": \"inconclusive\"",
        );
        edit(
            &run,
            "\"inconclusive_because\": []",
            "\"inconclusive_because\": [\"the stop was saved\"]",
        );
    });
    let why = "the harness ended it as inconclusive: the stop was saved";
    assert_eq!(gap, format!("inconclusive {RUN}: {why}"));
    // A harness that says success but saw nothing.
    let gap = one_gap("empty", |runs| {
        let run = runs.join(RUN);
        let mut json = Json::parse(&fs::read_to_string(&run).unwrap()).unwrap();
        let empty = [
            ("run", Json::int(1u64)),
            ("outcome", Json::Null),
            ("properties", Json::Object(vec![])),
            ("measurements", Json::Object(vec![])),
        ];
        let Json::Object(fields) = &mut json else {
            panic!()
        };
        let runs = fields.iter_mut().find(|(k, _)| k == "runs").unwrap();
        runs.1 = Json::Array(vec![Json::object(empty)]);
        fs::write(&run, json.pretty()).unwrap();
    });
    assert_eq!(gap, format!("inconclusive {RUN}: it holds no result"));
}

#[test]
fn a_run_of_something_else_is_refused() {
    let class = "implementation test (ComputeMesh, local host)";
    for (name, from, to, why) in [
        ("binary", "1628cc34", "1628cc35", "its binary is 1628cc35"),
        ("archive", "30ab149e", "30ab149f", "its archive is 30ab149f"),
        (
            "harness",
            "4aeee344",
            "4aeee345",
            "its harness revision is 4aeee345",
        ),
        (
            "revision",
            "95f7339c",
            "95f7339d",
            "its revision is 95f7339d",
        ),
        (
            "scenario",
            "d8da1136",
            "d8da1137",
            "its scenario is d8da1137",
        ),
        (
            "class",
            class,
            "fixture (hand-written, no real run)",
            "its evidence class is",
        ),
        (
            "number",
            "\"harness_run\": 2",
            "\"harness_run\": 3",
            "it is another run",
        ),
        ("json", "{", "[", ""),
    ] {
        let gap = one_gap(name, |runs| edit(&runs.join(RUN), from, to));
        assert!(gap.starts_with(&format!("refused {RUN}: {why}")), "{gap}");
    }
    let copied = |from: &'static str| {
        move |runs: &Path| {
            fs::copy(runs.join(from), runs.join(RUN)).unwrap();
        }
    };
    let gap = one_gap("copy", copied("linux/observations/service-stop/run-1.json"));
    assert!(gap.contains("it is a copy of linux/observations/service-stop/run-1.json"));
    let gap = one_gap("named", |runs| {
        edit(
            &runs.join(RUN),
            "service-stop-run2-observed",
            "service-stop-run1-observed",
        )
    });
    assert!(gap.contains("another run is also named"), "{gap}");
}

/// A run that differs is a discrepancy when everything is there. With a gap as well, `incomplete` comes first.
#[test]
fn a_discrepancy_differs_and_never_hides_a_gap() {
    let differ = |runs: &Path| {
        edit(
            &runs.join(RUN),
            "\"s6-cancel-stops-service\": \"pass\"",
            "\"s6-cancel-stops-service\": \"fail\"",
        )
    };
    let (status, gaps_found) = gaps("differs", differ);
    assert_eq!((status.as_str(), gaps_found.len()), ("differs", 0));
    let gap = one_gap("both", |runs| {
        differ(runs);
        fs::remove_file(runs.join("linux/observations/service-stop/run-1.json")).unwrap();
    });
    assert!(gap.starts_with("missing"), "{gap}");
}

/// Reads the small campaign with one text of its file changed.
fn refusal(name: &str, from: &str, to: &str) -> String {
    let (dir, file) = small(name);
    edit(&file, from, to);
    let out = dir.file("out");
    let refused = run(&file, &dir.file("runs"), &out).unwrap_err().to_string();
    assert!(!out.exists(), "a refused campaign writes nothing");
    refused
}

#[test]
fn a_campaign_file_that_claims_or_omits_something_is_refused() {
    for (name, from, to, why) in [
        (
            "accepts",
            "\"accepts\": \"nothing\"",
            "\"accepts\": \"1.3.0\"",
            "it can only be \"nothing\"",
        ),
        (
            "pins",
            "\"pins\": \"research\"",
            "\"pins\": \"release\"",
            "it can only be \"research\"",
        ),
        (
            "class",
            "implementation test (",
            "production observation (",
            "evidence_class is",
        ),
        (
            "when",
            "\"when\": \"afterwards\"",
            "\"when\": \"in time\"",
            "neither \"before any run\"",
        ),
        (
            "unknown",
            "\"title\"",
            "\"reviewed_by\": \"someone\",\n  \"title\"",
            "unknown key reviewed_by",
        ),
        (
            "omitted",
            "\"pins\": \"research\",",
            "",
            "the campaign has no pins",
        ),
        (
            "kept",
            "\"retention_days\": 90",
            "\"retention_days\": 29",
            "at least 30",
        ),
        (
            "runs",
            "\"runs_per_scenario\": 2",
            "\"runs_per_scenario\": 0",
            "runs_per_scenario is not",
        ),
        (
            "system",
            "\"system\": \"computemesh\"",
            "\"system\": \"raft\"",
            "raft is no real system",
        ),
        (
            "target",
            "\"revision\": \"95f7339c",
            "\"revision\": \"95f7339d",
            "not the target",
        ),
        (
            "scenario",
            "\"sha256\": \"d8da1136",
            "\"sha256\": \"d8da1137",
            "has the SHA-256 d8da1136",
        ),
        (
            "platform",
            "\"macos/observations\"",
            "\"linux/observations\"",
            "shares its name or directory",
        ),
        (
            "outside",
            "\"macos/observations\"",
            "\"../macos\"",
            "a directory below the observations",
        ),
        (
            "twice",
            "\"name\": \"service-stop-not-saved\"",
            "\"name\": \"service-stop\"",
            "but its prediction is",
        ),
    ] {
        let refused = refusal(name, from, to);
        assert!(refused.contains(why), "{name}: {refused}");
    }
}

/// The evidence manifest is checked by `verify-evidence`, which also derives the status again from the report.
#[test]
fn the_report_cannot_be_edited_into_agreement() {
    let (dir, file) = small("edited");
    fs::remove_file(dir.file("runs").join(RUN)).unwrap();
    let out = dir.file("out");
    run(&file, &dir.file("runs"), &out).unwrap();
    let manifest = out.join(format!("{NAME}-campaign-evidence.json"));
    assert_eq!(verify(&manifest, false).unwrap().problems, [""; 0]);
    let report = out.join(format!("{NAME}-campaign.json"));
    edit(
        &report,
        "\"status\": \"incomplete\"",
        "\"status\": \"agrees\"",
    );
    let problems = verify(&manifest, false).unwrap().problems;
    let status = "status should be incomplete, from its gaps and discrepancies";
    assert!(problems.iter().any(|p| p.contains(status)), "{problems:?}");
}

/// Real runs never become simulation evidence: `envelope` takes no campaign.
#[test]
fn a_campaign_gets_no_simulation_envelope() {
    let (dir, file) = small("envelope");
    let out = dir.file("out");
    run(&file, &dir.file("runs"), &out).unwrap();
    let text = |p: &Path| p.to_string_lossy().to_string();
    let refused = super::envelope_run::envelope(&text(&out), &text(&dir.file("envelopes")), None);
    let refused = refused.err().unwrap().to_string();
    assert!(refused.contains("was written by \"campaign\""), "{refused}");
}

/// ADR-0069 L3: CodeProof's campaign, written before its runs. It covers every scenario that has a committed
/// prediction, and without its runs it is incomplete.
#[test]
fn the_codeproof_campaign_states_every_scenario_and_waits_for_its_runs() {
    let file = at("campaigns/codeproof-1.0.0-rc.5-log.json");
    let json = Json::parse(&fs::read_to_string(&file).unwrap()).unwrap();
    let text = |j: &Json, key: &str| j.get(key).and_then(Json::as_str).unwrap().to_string();
    assert_eq!(text(json.get("written").unwrap(), "when"), "before any run");
    assert_eq!(json.get("runs_per_scenario"), Some(&Json::int(10u64)));
    let scenarios = json.get("scenarios").and_then(Json::as_array).unwrap();
    let mut stated: Vec<String> = scenarios.iter().map(|s| text(s, "name")).collect();
    let mut there: Vec<String> = fs::read_dir(at("differential/codeproof-1.0.0-rc.5"))
        .unwrap()
        .map(|f| f.unwrap().file_name().to_string_lossy().to_string())
        .filter_map(|f| f.strip_suffix(".json").map(String::from))
        .collect();
    stated.sort();
    there.sort();
    assert_eq!(stated, there);
    assert_eq!(stated.len(), 33);

    let dir = Dir::new("codeproof-waits");
    fs::create_dir(dir.file("no-runs")).unwrap();
    let done = run(&file, &dir.file("no-runs"), &dir.file("out")).unwrap();
    assert_eq!(done.status, 1);
    let last = done.lines.last().unwrap();
    assert!(
        last.starts_with("incomplete: 0 of 330 runs compared, 330 gaps"),
        "{last}"
    );
}

/// ADR-0069 L4: the 330 runs of CodeProof that EXP-0077 recorded.
#[test]
fn exp_0077_is_reproduced() {
    let file = at("campaigns/codeproof-1.0.0-rc.5-log.json");
    let data = at("../docs/06-experiments/data/exp-0077");
    let dir = Dir::new("exp-0077");
    let done = run(&file, &data, &dir.0).unwrap();
    assert_eq!(done.status, 0, "{:#?}", done.lines);
    let said = |what: &str| done.lines.iter().any(|l| l.contains(what));
    assert!(said(
        "5280 verdicts: 3868 agree, 242 reproduced, 0 discrepancy, 0 not_observable, 1170 not_exercised"
    ));
    assert!(said(
        "no-delay-takeovers: l3-log-stays-valid reproduced in 1 runs"
    ));
    assert!(said("this accepts nothing"));
    let last = done.lines.last().unwrap();
    assert_eq!(
        last,
        "agrees: 330 of 330 runs compared, 0 gaps, 0 discrepancies"
    );
}

/// ADR-0077: the 820 runs of the repaired CodeProof. The harness could not judge one of them, so the campaign stays incomplete.
/// The comparison says nothing about a measurement that is missing, so this looks for each one itself.
#[test]
fn exp_0121_is_reproduced() {
    let file = at("campaigns/codeproof-1.0.0-rc.14-log.json");
    let data = at("../docs/06-experiments/data/exp-0121");
    let dir = Dir::new("exp-0121");
    let done = run(&file, &data, &dir.0).unwrap();
    assert_eq!(done.status, 1);
    let said = |what: &str| done.lines.iter().any(|l| l.contains(what));
    assert!(said(
        "15561 verdicts: 10706 agree, 30 reproduced, 0 discrepancy, 0 not_observable, 4825 not_exercised"
    ));
    assert!(said(
        "inconclusive linux/observations/no-delay-nameless/run-9.json"
    ));
    let last = done.lines.last().unwrap();
    assert_eq!(
        last,
        "incomplete: 819 of 820 runs compared, 1 gaps, 0 discrepancies"
    );

    let read = |p: PathBuf| Json::parse(&fs::read_to_string(p).unwrap()).unwrap();
    let mut complete = 0;
    for scenario in fs::read_dir(data.join("linux/observations")).unwrap() {
        let scenario = scenario.unwrap();
        let name = scenario.file_name().into_string().unwrap();
        let predicted =
            format!("../docs/06-experiments/data/exp-0120/predictions/{name}-prediction.json");
        let predicted = read(at(&predicted));
        let wanted = predicted
            .get("measurements")
            .and_then(Json::as_array)
            .unwrap();
        for observed in fs::read_dir(scenario.path()).unwrap() {
            let observed = read(observed.unwrap().path());
            let run = &observed.get("runs").and_then(Json::as_array).unwrap()[0];
            let seen = run.get("measurements").unwrap();
            let there = |m: &Json| {
                seen.get(m.get("name").and_then(Json::as_str).unwrap())
                    .is_some()
            };
            complete += usize::from(wanted.iter().all(there));
        }
    }
    assert_eq!(complete, 819);
}

/// ADR-0078: the 310 runs of ComputeMesh 1.7.0. The harness could not judge one of them, so the campaign stays incomplete.
/// Ten measurements exist only in the model, and the comparison says nothing about them. No other one is missing.
#[test]
fn exp_0123_is_reproduced() {
    let file = at("campaigns/computemesh-1.7.0-services.json");
    let data = at("../docs/06-experiments/data/exp-0123");
    let dir = Dir::new("exp-0123");
    let done = run(&file, &data, &dir.0).unwrap();
    assert_eq!(done.status, 1);
    let said = |what: &str| done.lines.iter().any(|l| l.contains(what));
    assert!(said(
        "11263 verdicts: 5739 agree, 20 reproduced, 0 discrepancy, 4486 not_observable, 1018 not_exercised"
    ));
    assert!(said(
        "inconclusive linux/observations/service-stop-not-saved-short-hold/run-9.json"
    ));
    let last = done.lines.last().unwrap();
    assert_eq!(
        last,
        "incomplete: 309 of 310 runs compared, 1 gaps, 0 discrepancies"
    );

    let read = |p: PathBuf| Json::parse(&fs::read_to_string(p).unwrap()).unwrap();
    let mut missing = std::collections::BTreeSet::new();
    let mut judged = 0;
    for scenario in fs::read_dir(data.join("linux/observations")).unwrap() {
        let scenario = scenario.unwrap();
        let name = scenario.file_name().into_string().unwrap();
        let predicted =
            format!("../docs/06-experiments/data/exp-0122/predictions/{name}-prediction.json");
        let predicted = read(at(&predicted));
        let wanted = predicted.get("measurements").and_then(Json::as_array);
        for observed in fs::read_dir(scenario.path()).unwrap() {
            let observed = read(observed.unwrap().path());
            let run = &observed.get("runs").and_then(Json::as_array).unwrap()[0];
            // A run that could not be judged has no outcome and no measurements.
            if run.get("outcome").and_then(Json::as_str).is_none() {
                continue;
            }
            let seen = run.get("measurements").unwrap();
            judged += 1;
            for m in wanted.unwrap() {
                let name = m.get("name").and_then(Json::as_str).unwrap();
                if seen.get(name).is_none() {
                    missing.insert(name.to_string());
                }
            }
        }
    }
    assert_eq!(judged, 309);
    let missing: Vec<_> = missing.iter().map(String::as_str).collect();
    assert_eq!(
        missing,
        [
            "health_kills",
            "longest_overlap_ticks",
            "overlap_ticks",
            "replica_exits",
            "replica_losses",
            "replica_restarts",
            "replica_starts_while_failing",
            "replicas_stopped_by_restarts",
            "results_lost_to_restarts",
            "service_restarts_while_failing",
        ]
    );
}

/// The same runs with one log called invalid where every prediction says valid: that is a discrepancy.
#[test]
fn a_changed_codeproof_outcome_is_a_discrepancy() {
    let file = at("campaigns/codeproof-1.0.0-rc.5-log.json");
    let dir = Dir::new("codeproof-changed");
    let from = at("../docs/06-experiments/data/exp-0077/linux/observations");
    for scenario in fs::read_dir(from).unwrap() {
        let scenario = scenario.unwrap();
        let to = dir.file("linux/observations").join(scenario.file_name());
        fs::create_dir_all(&to).unwrap();
        for item in fs::read_dir(scenario.path()).unwrap() {
            let item = item.unwrap();
            fs::copy(item.path(), to.join(item.file_name())).unwrap();
        }
    }
    let one = dir.file("linux/observations/control-two-appends/run-4.json");
    let text = fs::read_to_string(&one).unwrap();
    assert!(text.contains("log:valid 0,1"));
    fs::write(&one, text.replace("log:valid 0,1", "log:INVALID 0,1")).unwrap();
    let done = run(&file, &dir.0, &dir.file("out")).unwrap();
    assert_eq!(done.status, 1);
    let last = done.lines.last().unwrap();
    assert_eq!(
        last,
        "differs: 330 of 330 runs compared, 0 gaps, 1 discrepancies"
    );
}

const REAL: &str = "../docs/06-experiments/data/exp-0100/observations";

/// The runs of EXP-0100 at one commit of NeuralSurgeon as a campaign of version 2, which it was not. The predictions are
/// made here, and the digests of what ran are put where a campaign has them.
fn known_runs(commit: &str) -> (Dir, PathBuf) {
    let dir = Dir::new(&format!("known-{commit}"));
    let runs = dir.file("runs/linux/observations");
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    let binary = format!(
        r#""volatile": {{ "binary": {{ "binary_sha256": "{a}", "archive_sha256": "{b}" }},"#
    );
    let (mut scenarios, mut about) = (Vec::new(), None);
    for item in fs::read_dir(at(REAL).join(commit)).unwrap() {
        let path = item.unwrap().path();
        let short = path.file_stem().unwrap().to_str().unwrap().to_string();
        let scenario = at("scenarios/neuralsurgeon").join(format!("{short}.json"));
        let text = |p: &Path| p.to_string_lossy().to_string();
        let model = format!("neuralsurgeon-run-{commit}");
        let build = provenance::current();
        predict_as(&text(&scenario), &text(&dir.0), 2, Some(&model), &build).unwrap();
        let name = format!("neuralsurgeon-{short}");
        let to = runs.join(&name);
        fs::create_dir_all(&to).unwrap();
        let seen = fs::read_to_string(&path).unwrap();
        assert!(seen.contains("\"volatile\": {"));
        fs::write(
            to.join("run-1.json"),
            seen.replace("\"volatile\": {", &binary),
        )
        .unwrap();
        let seen = Json::parse(&seen).unwrap();
        let of = |a: &str, b: &str| {
            let field = seen.get(a).and_then(|f| f.get(b));
            field.and_then(Json::as_str).unwrap().to_string()
        };
        about = Some((of("system", "revision"), of("harness", "revision")));
        let pinned = |file: &str, path: &Path| {
            let sha = sha256::hex_digest(&fs::read(path).unwrap());
            Json::object([("file", Json::str(file)), ("sha256", Json::str(sha))])
        };
        // A campaign names its files from where it lies.
        let prediction = format!("{name}-prediction.json");
        let copy = format!("{name}.json");
        fs::copy(&scenario, dir.file(&copy)).unwrap();
        scenarios.push(Json::object([
            ("name", Json::str(&name)),
            ("scenario", pinned(&copy, &scenario)),
            ("prediction", pinned(&prediction, &dir.file(&prediction))),
        ]));
    }
    let (revision, harness) = about.unwrap();
    let mut json =
        Json::parse(&fs::read_to_string(at("campaigns/neuralsurgeon-run-6f4e202.json")).unwrap())
            .unwrap();
    for (path, value) in [
        ("target.revision", Json::str(revision)),
        ("harness.revision", Json::str(harness)),
        ("runs_per_scenario", Json::int(1u64)),
        ("scenarios", Json::Array(scenarios)),
        ("name", Json::str(NAME)),
        (
            "platforms",
            Json::Array(vec![Json::object([
                ("name", Json::str("linux")),
                ("observations", Json::str("linux/observations")),
                ("binary_sha256", Json::str(a)),
                ("archive_sha256", Json::str(b)),
            ])]),
        ),
    ] {
        let path: Vec<String> = path.split('.').map(String::from).collect();
        set_path(&mut json, &path, value).unwrap();
    }
    let file = dir.file("campaign.json");
    fs::write(&file, json.pretty()).unwrap();
    (dir, file)
}

/// In version 2 a run that lacks what the model always shows leaves a gap. No real run of NeuralSurgeon lacks any of it.
#[test]
fn version_2_notices_what_has_gone_silent() {
    for (commit, wanted) in [
        ("6f4e202", "agrees: 35 of 35 runs compared, 0 gaps"),
        ("de4f368", "agrees: 34 of 34 runs compared, 0 gaps"),
    ] {
        let (dir, file) = known_runs(commit);
        let done = run(&file, &dir.file("runs"), &dir.file("out")).unwrap();
        let last = done.lines.last().unwrap();
        assert!(last.starts_with(wanted), "{commit}: {last}");
    }
    let (dir, file) = known_runs("1c74c4f");
    let changed = "linux/observations/neuralsurgeon-t3-gap/run-1.json";
    let path = dir.file("runs").join(changed);
    let real = fs::read_to_string(&path).unwrap();
    let told = |changes: &[(&str, &str)]| {
        let mut text = real.clone();
        for (from, to) in changes {
            assert_eq!(real.matches(from).count(), 1, "{from}");
            text = text.replace(from, to);
        }
        fs::write(&path, text).unwrap();
        run(&file, &dir.file("runs"), &dir.file("out")).unwrap()
    };
    let same = told(&[]);
    let last = same.lines.last().unwrap();
    assert!(
        last.starts_with("agrees: 37 of 37 runs compared, 0 gaps"),
        "{last}"
    );
    let check = r#""n4-missing-steps-are-counted": "pass","#;
    let outcome = r#""outcome": "1:0 2:failed r:ok/0-19,40-59/lost-20/lost-records""#;
    let i = real.find("\"injected\"").unwrap();
    let injected = &real[i..i + real[i..].find(']').unwrap()];
    for (what, from, to) in [
        ("n4-missing-steps-are-counted", check, ""),
        (
            "n4-missing-steps-are-counted",
            check,
            r#""n4-missing-steps-are-counted": "not_exercised","#,
        ),
        ("an outcome", outcome, r#""outcome": null"#),
        ("a fault that was injected", injected, r#""injected": ["#),
    ] {
        let done = told(&[(from, to)]);
        assert_eq!(done.status, 1, "{what}");
        let gap = format!(
            "silent {changed}: the model always has these here, and the run does not: {what}"
        );
        assert!(done.lines.contains(&gap), "{what}: {:#?}", done.lines);
        let last = done.lines.last().unwrap();
        assert!(
            last.starts_with("incomplete: 37 of 37 runs compared, 1 gaps"),
            "{last}"
        );
    }
    // A harness that cannot see something says so, and that is counted and leaves no gap.
    let said = r#""n4-missing-steps-are-counted": "not_observable","#;
    assert_eq!(told(&[(check, said)]).status, 0);
    // Such a gap does not hide a discrepancy in the same run.
    let done = told(&[(check, ""), (outcome, r#""outcome": "1:0""#)]);
    let last = done.lines.last().unwrap();
    assert!(last.contains("1 gaps, 1 discrepancies"), "{last}");
}

/// Version 2 takes a commit's name of either length (ADR-0074).
#[test]
fn version_2_takes_a_commit_of_64_digits_and_version_1_does_not() {
    let one = "chronos-campaign/1";
    let two = "chronos-campaign/2";
    let (dir, file) = small("version-2");
    let text = fs::read_to_string(&file).unwrap();
    let commits: Vec<String> = ["target", "harness"]
        .iter()
        .map(|key| {
            let json = Json::parse(&text).unwrap();
            let about = json.get(key).unwrap();
            about.get("revision").and_then(Json::as_str).unwrap().into()
        })
        .collect();
    let with = |schema: &str, commit: &str, digits: usize| {
        let long: String = commit.chars().cycle().take(digits).collect();
        fs::write(&file, text.replace(one, schema).replace(commit, &long)).unwrap();
        run(&file, &dir.file("runs"), &dir.file("out"))
    };
    let same = with(two, &commits[0], 40).unwrap();
    let last = same.lines.last().unwrap();
    // These runs leave out what their harness cannot see. In version 2 it would have to say so.
    assert!(
        last.starts_with("incomplete: 8 of 8 runs compared, 8 gaps, 0 disc"),
        "{last}"
    );
    let error = |r: Result<Done>| r.unwrap_err().to_string();
    for commit in &commits {
        assert!(error(with(one, commit, 64)).contains("is not 40 lowercase hex digits"));
        for digits in [39, 41, 63, 65] {
            let e = error(with(two, commit, digits));
            assert!(e.contains("is not 40 or 64 lowercase hex digits"), "{e}");
        }
    }
    // The length is allowed; the predictions are still about another commit, and the runs came from another harness.
    assert!(error(with(two, &commits[0], 64)).contains("not the target"));
    let done = with(two, &commits[1], 64).unwrap();
    assert!(done
        .lines
        .iter()
        .any(|l| l.contains("its harness revision is")));
    assert!(error(with("chronos-campaign/4", &commits[0], 40)).contains("schema is neither"));
}

/// What ComputeMesh's harness cannot see in the two scenarios of [`small`].
const CHECKS: [&str; 14] = [
    "i1-one-holder",
    "i2-capacity",
    "i3-fenced-results",
    "i4-unique-leases",
    "i5-one-outcome",
    "i6-bounded-counters",
    "i8-acks-follow-commits",
    "i9-durable-outcomes-survive",
    "i10-fenced-publication",
    "i11-no-late-candidates",
    "s4-fenced-reports",
    "h1-durable-on-disk",
    "h2-published-matches-record",
    "exit-code",
];
const MEASUREMENTS: [&str; 5] = [
    "replica_exits",
    "replica_losses",
    "replica_restarts",
    "replicas_stopped_by_restarts",
    "results_lost_to_restarts",
];

fn item_on(what: &str, platforms: &str, scenarios: &str) -> String {
    format!(
        r#"{{"what": "{what}", "platforms": {platforms}, "scenarios": {scenarios}, "why": "it is not logged"}}"#
    )
}

fn item(what: &str, scenarios: &str) -> String {
    item_on(what, "\"all\"", scenarios)
}

fn known_items() -> Vec<String> {
    let all = CHECKS.iter().chain(&MEASUREMENTS);
    all.map(|what| item(what, "\"all\"")).collect()
}

/// The small campaign as version 3, with these items in `not_seen`.
fn version_3(name: &str, items: &[String]) -> (Dir, PathBuf) {
    let (dir, file) = small(name);
    let list = format!("\"not_seen\": [{}],\n  \"evidence\": {{", items.join(", "));
    edit(&file, "chronos-campaign/1", "chronos-campaign/3");
    edit(&file, "\"evidence\": {", &list);
    (dir, file)
}

fn last(done: &Done) -> &str {
    done.lines.last().unwrap()
}

/// ADR-0074: what was not seen is a gap, unless the campaign file said so in advance. Then it is counted and told.
#[test]
fn version_3_tells_what_nobody_saw() {
    let (dir, file) = version_3("not-seen-empty", &[]);
    let done = run(&file, &dir.file("runs"), &dir.file("out")).unwrap();
    assert!(last(&done).starts_with("incomplete: 8 of 8 runs compared, 8 gaps, 0 disc"));
    let gap = done
        .lines
        .iter()
        .find(|l| l.starts_with("silent "))
        .unwrap();
    for what in CHECKS.iter().chain(&MEASUREMENTS) {
        let all = done.lines.iter().filter(|l| l.starts_with("silent "));
        assert!(all.clone().any(|l| l.contains(what)), "{what}: {gap}");
    }
    assert!(gap.contains("the prediction has these, and the run does not show them: "));

    let (dir, file) = version_3("not-seen-known", &known_items());
    let out = dir.file("out");
    let told = || run(&file, &dir.file("runs"), &out).unwrap();
    let done = told();
    assert_eq!(done.status, 0, "{:#?}", done.lines);
    assert!(last(&done).starts_with("agrees: 8 of 8 runs compared, 0 gaps, 0 disc"));
    let line = "# not seen, as the campaign file says: replica_exits in 8 runs (8 compared): it is not logged";
    assert!(done.lines.iter().any(|l| l == line), "{:#?}", done.lines);
    let made = report(&out);
    let text = |key: &str| made.get(key).and_then(Json::as_str);
    assert_eq!(text("schema"), Some("chronos-campaign-report/2"));
    let items = made.get("not_seen").and_then(Json::as_array).unwrap();
    assert_eq!(items.len(), CHECKS.len() + MEASUREMENTS.len());
    for (key, n) in [
        ("runs_compared", 8),
        ("runs_without_it", 8),
        ("predicted_failures_not_seen", 0),
    ] {
        assert_eq!(items[0].get(key).and_then(Json::as_int), Some(n), "{key}");
    }
    let manifest = out.join(format!("{NAME}-campaign-evidence.json"));
    assert_eq!(verify(&manifest, false).unwrap().problems, [""; 0]);
    // Somebody who also corrects the digests is still told that the report does not fit the campaign file.
    let file_of = out.join(format!("{NAME}-campaign.json"));
    let as_made = fs::read_to_string(&file_of).unwrap();
    for (from, to, why) in [
        (
            "it is not logged",
            "it was seen",
            "does not repeat what its campaign file says nobody can see",
        ),
        (
            "chronos-campaign-report/2",
            "chronos-campaign-report/1",
            "is not a chronos-campaign-report/2 report",
        ),
    ] {
        edit(&file_of, from, to);
        let problems = verify(&manifest, false).unwrap().problems;
        assert!(problems.iter().any(|p| p.contains(why)), "{problems:?}");
        fs::write(&file_of, &as_made).unwrap();
    }
    // A report that no longer says what was not seen is not one of version 2.
    edit(
        &out.join(format!("{NAME}-campaign.json")),
        "\"not_seen\"",
        "\"seen\"",
    );
    let problems = verify(&manifest, false).unwrap().problems;
    let why = "does not repeat what its campaign file says nobody can see";
    assert!(problems.iter().any(|p| p.contains(why)), "{problems:?}");
}

/// The harness loses one thing in one run.
#[test]
fn version_3_notices_one_thing_lost_in_one_run() {
    let (dir, file) = version_3("not-seen-lost", &known_items());
    let changed = "linux/observations/service-stop-not-saved/run-2.json";
    let path = dir.file("runs").join(changed);
    let real = fs::read_to_string(&path).unwrap();
    let told = |from: &str, to: &str| {
        assert_eq!(real.matches(from).count(), 1, "{from}");
        fs::write(&path, real.replace(from, to)).unwrap();
        run(&file, &dir.file("runs"), &dir.file("out")).unwrap()
    };
    let start = real.find("\"service_restarts\"").unwrap();
    let measurement = &real[start..start + real[start..].find(',').unwrap() + 1];
    let check = r#""s1-replicas-stay-up": "fail""#;
    for (what, from, to) in [
        ("service_restarts", measurement, ""),
        (
            "s1-replicas-stay-up",
            check,
            r#""s1-replicas-stay-up": "not_observable""#,
        ),
        (
            "s1-replicas-stay-up",
            check,
            r#""s1-replicas-stay-up": "not_exercised""#,
        ),
    ] {
        let done = told(from, to);
        let gap = format!(
            "silent {changed}: the prediction has these, and the run does not show them: {what}"
        );
        assert!(done.lines.contains(&gap), "{to}: {:#?}", done.lines);
        assert!(last(&done).starts_with("incomplete: 8 of 8 runs compared, 1 gaps, 0 disc"));
    }

    let i = real.find("\"injected\"").unwrap();
    let injected = &real[i..i + real[i..].find(']').unwrap()];
    for (what, from, to) in [
        ("an outcome", r#""outcome": "1:C""#, r#""outcome": null"#),
        ("a fault that was injected", injected, r#""injected": ["#),
    ] {
        let gap = &format!("the run does not show them: {what}");
        let done = told(from, to);
        let lines = &done.lines;
        assert!(lines.iter().any(|l| l.ends_with(gap)), "{what}: {lines:#?}");
        assert!(last(&done).contains(" 1 gaps, "), "{}", last(&done));
    }

    // Said in advance, the same loss is no gap, but the line names the failure that nobody saw. A check that says it
    // had nothing to judge is never excused.
    let only_there = item("s1-replicas-stay-up", r#"["service-stop-not-saved"]"#);
    let items: Vec<String> = known_items().into_iter().chain([only_there]).collect();
    let (dir, file) = version_3("not-seen-failure", &items);
    let path = dir.file("runs").join(changed);
    let told = |status: &str| {
        let to = format!(r#""s1-replicas-stay-up": "{status}""#);
        fs::write(&path, real.replace(check, &to)).unwrap();
        run(&file, &dir.file("runs"), &dir.file("out")).unwrap()
    };
    let done = told("not_observable");
    assert_eq!(done.status, 0, "{:#?}", done.lines);
    let line = "s1-replicas-stay-up in 1 runs, 1 of them with a predicted failure (4 compared)";
    assert!(
        done.lines.iter().any(|l| l.contains(line)),
        "{:#?}",
        done.lines
    );
    assert!(last(&told("not_exercised")).contains("1 gaps, 0 discrepancies"));
    // And what is excused is compared where it is seen.
    assert!(last(&told("pass")).contains("0 gaps, 1 discrepancies"));
}

/// An excuse holds where it says, and is counted there. The two scenarios on two platforms have two runs each.
#[test]
fn version_3_excuses_only_where_it_says() {
    let check = r#""s6-cancel-stops-service": "pass""#;
    let lost = r#""s6-cancel-stops-service": "not_observable""#;
    for (i, (platforms, scenarios, gaps, compared)) in [
        ("\"all\"", "\"all\"", 0, 8),
        (r#"["macos-arm64"]"#, "\"all\"", 1, 4),
        ("\"all\"", r#"["service-stop"]"#, 1, 4),
        (r#"["linux-x86_64"]"#, r#"["service-stop-not-saved"]"#, 0, 2),
    ]
    .into_iter()
    .enumerate()
    {
        let excuse = item_on("s6-cancel-stops-service", platforms, scenarios);
        let items: Vec<String> = known_items().into_iter().chain([excuse]).collect();
        let (dir, file) = version_3(&format!("not-seen-where-{i}"), &items);
        let changed = "runs/linux/observations/service-stop-not-saved/run-2.json";
        edit(&dir.file(changed), check, lost);
        let done = run(&file, &dir.file("runs"), &dir.file("out")).unwrap();
        let wanted = format!("8 of 8 runs compared, {gaps} gaps, 0 disc");
        assert!(last(&done).contains(&wanted), "{i}: {}", last(&done));
        let line = format!(
            "s6-cancel-stops-service in {} runs ({compared} compared)",
            1 - gaps
        );
        assert!(done.lines.iter().any(|l| l.contains(&line)), "{i}: {line}");
    }
}

/// A check that only some runs of the model judged may have nothing to judge in a real run. It is told all the same.
#[test]
fn what_only_some_runs_of_the_model_judge_is_told() {
    let (dir, file) = version_3("sometimes", &known_items());
    let text = fs::read_to_string(&file).unwrap();
    let from = Json::parse(&text).unwrap();
    let scenarios = from.get("scenarios").and_then(Json::as_array).unwrap();
    let wanted = |s: &&Json| s.get("name").and_then(Json::as_str) == Some("service-stop");
    let pinned = scenarios.iter().find(wanted).unwrap().get("prediction");
    let of = |key: &str| {
        let value = pinned.and_then(|p| p.get(key)).and_then(Json::as_str);
        value.unwrap().to_string()
    };
    let prediction = fs::read_to_string(dir.file(&of("file"))).unwrap();
    let mut json = Json::parse(&prediction).unwrap();
    let Json::Object(fields) = &mut json else {
        panic!()
    };
    let (_, properties) = fields.iter_mut().find(|(k, _)| k == "properties").unwrap();
    let Json::Array(properties) = properties else {
        panic!()
    };
    let id = |p: &&mut Json| p.get("id").and_then(Json::as_str) == Some("s6-cancel-stops-service");
    let check = properties.iter_mut().find(id).unwrap();
    let Json::Object(check) = check else { panic!() };
    for (key, value) in check {
        match key.as_str() {
            "pass" => *value = Json::int(19u64),
            "not_exercised" => *value = Json::int(1u64),
            _ => {}
        }
    }
    let changed = json.pretty();
    fs::write(dir.file("prediction.json"), &changed).unwrap();
    let text = text
        .replace(&of("file"), "prediction.json")
        .replace(&of("sha256"), &sha256::hex_digest(changed.as_bytes()));
    fs::write(&file, text).unwrap();
    edit(
        &dir.file("runs").join(RUN),
        r#""s6-cancel-stops-service": "pass""#,
        r#""s6-cancel-stops-service": "not_exercised""#,
    );
    let done = run(&file, &dir.file("runs"), &dir.file("out")).unwrap();
    assert_eq!(done.status, 0, "{:#?}", done.lines);
    let line = "# nothing to judge here, as in some runs of the model but not in all: \
                s6-cancel-stops-service in 1 runs";
    assert!(done.lines.iter().any(|l| l == line), "{:#?}", done.lines);
}

/// An outcome or a fault cannot be excused, and a name that fits nothing excuses nothing.
#[test]
fn version_3_refuses_an_excuse_that_fits_nothing() {
    let all = "\"all\"";
    let fits_nothing = "not_seen[0] fits nothing in";
    let wrong = [
        (item("replica_exit", all), fits_nothing),
        (item("outcome", all), fits_nothing),
        // No observation may hold a time in ticks, so nobody misses it.
        (item("overlap_ticks", all), fits_nothing),
        (item("replica_exits", "[]"), fits_nothing),
        (item_on("replica_exits", "[]", all), fits_nothing),
        (
            item("replica_exits", "\"some\""),
            "scenarios in not_seen[0] is neither \"all\" nor a list of names",
        ),
        (
            item("replica_exits", r#"["service"]"#),
            "scenarios in not_seen[0] has a name the campaign has not",
        ),
        (
            item_on("replica_exits", r#"["windows"]"#, all),
            "platforms in not_seen[0] has a name the campaign has not",
        ),
        (
            item("replica_exits", r#"["service-stop", "service-stop"]"#),
            "service-stop is given twice in not_seen[0]",
        ),
        (
            item("replica_exit", r#"["service-stop"]"#),
            "no run of service-stop can have it",
        ),
        (
            item("replica_exits", all).replace("it is not logged", " "),
            "why in not_seen[0] is not a text",
        ),
        (
            r#"{"what": "replica_exits", "platforms": "all", "why": "x"}"#.into(),
            "not_seen[0] has no scenarios",
        ),
        (
            [
                item("replica_exits", all),
                item_on(
                    "replica_exits",
                    r#"["linux-x86_64"]"#,
                    r#"["service-stop"]"#,
                ),
            ]
            .join(", "),
            "replica_exits is given twice in not_seen",
        ),
    ];
    for (i, (items, why)) in wrong.into_iter().enumerate() {
        let (dir, file) = version_3(&format!("not-seen-wrong-{i}"), &[items]);
        let refused = run(&file, &dir.file("runs"), &dir.file("out")).unwrap_err();
        assert!(refused.to_string().contains(why), "{why}: {refused}");
    }
    let (dir, file) = version_3("not-seen-version-2", &[]);
    edit(&file, "chronos-campaign/3", "chronos-campaign/2");
    let refused = run(&file, &dir.file("runs"), &dir.file("out")).unwrap_err();
    assert!(refused
        .to_string()
        .contains("unknown key not_seen in the campaign"));
    edit(&file, "chronos-campaign/2", "chronos-campaign/3");
    edit(&file, "\"not_seen\": [],", "");
    let refused = run(&file, &dir.file("runs"), &dir.file("out")).unwrap_err();
    assert!(refused.to_string().contains("the campaign has no not_seen"));
}

/// The older versions leave no gap for it, and their reports stay as recorded. The command says what it passed over.
#[test]
fn the_older_versions_say_what_they_pass_over() {
    for (name, schema) in [
        ("passes-1", "chronos-campaign/1"),
        ("passes-2", "chronos-campaign/2"),
    ] {
        let (dir, file) = small(name);
        edit(&file, "chronos-campaign/1", schema);
        let done = run(&file, &dir.file("runs"), &dir.file("out")).unwrap();
        let version = &schema[schema.len() - 1..];
        for what in [
            format!("# in the prediction and not seen, which is no gap in version {version}: 14 checks: "),
            format!(
                "# in the prediction and not seen, which is no gap in version {version}: 5 measurements: "
            ),
        ] {
            assert!(
                done.lines.iter().any(|l| l.starts_with(&what)),
                "{:#?}",
                done.lines
            );
        }
        let idle =
            "# the model always had these and the run had not, which is no gap in version 1: \
                    s1-replicas-stay-up in 1 runs";
        let run_2 = dir.file("runs/linux/observations/service-stop-not-saved/run-2.json");
        let check = r#""s1-replicas-stay-up": "fail""#;
        edit(&run_2, check, &check.replace("fail", "not_exercised"));
        let done = run(&file, &dir.file("runs"), &dir.file("out")).unwrap();
        let told = done.lines.iter().any(|l| l == idle);
        let gap = done
            .lines
            .iter()
            .any(|l| l.starts_with("silent ") && l.contains("s1-replicas"));
        assert_eq!((told, gap), (version == "1", version == "2"));
        let report = fs::read_to_string(dir.file(&format!("out/{NAME}-campaign.json"))).unwrap();
        assert!(report.contains("chronos-campaign-report/1") && !report.contains("not_seen"));
        // Nor may somebody add a list to it.
        let report = dir.file(&format!("out/{NAME}-campaign.json"));
        edit(
            &report,
            "\"platforms\":",
            "\"not_seen\": [{}], \"platforms\":",
        );
        let manifest = dir.file(&format!("out/{NAME}-campaign-evidence.json"));
        let problems = verify(&manifest, false).unwrap().problems;
        let why = "does not repeat what its campaign file says";
        assert!(problems.iter().any(|p| p.contains(why)), "{problems:?}");
    }
}
