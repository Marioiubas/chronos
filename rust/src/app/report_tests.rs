//! Tests of `report`, `charts`, and `axis-check PLAN DIR` (ADR-0042), ported from Java's `ExperimentCommandsTest` where
//! a case applies, and of the evidence bundles they write.

use super::experiments::{self, Loaded};
use super::report::*;
use crate::chart::png;
use crate::evidence::json::Json;
use crate::evidence::verify::{manifests, verify};
use crate::experiment::{summarize, Metric, Series};
use crate::provenance::{self, BuildProvenance};
use std::fs;
use std::path::{Path, PathBuf};

const SMOKE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../src/test/fixtures/experiment-smoke.plan"
);
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../src/test/fixtures/lab-session.script"
);

/// A fresh directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chronos-report-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_plan(dir: &Path, name: &str, text: &str) -> String {
    let file = dir.join(format!("{name}.plan"));
    fs::write(&file, text).unwrap();
    file.to_string_lossy().to_string()
}

/// A build that would be release evidence: a known revision and a clean tree.
fn clean_build() -> BuildProvenance {
    let mut build = provenance::current();
    build.revision = "0123456789abcdef0123456789abcdef01234567";
    build.tree = "clean";
    build
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn json(path: &Path) -> Json {
    Json::parse(&text(path)).unwrap()
}

/// Java's `reportWritesTablesWithProvenanceAndCharts`: the tables below the provenance line are `experiment`'s CSV and
/// the summary; one chart per `chart` line; a chart of eleven groups is wider.
#[test]
fn report_writes_tables_with_provenance_charts_and_evidence() {
    let dir = scratch("smoke");
    let loaded = experiments::open(SMOKE).unwrap();
    let build = clean_build();
    let out = dir.to_string_lossy().to_string();
    let lines = report(&loaded, &out, &build).unwrap();
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0], format!("# wrote {out}/smoke-runs.csv (16 runs)"));
    assert_eq!(
        lines[1],
        format!("# wrote {out}/smoke-summary.csv (8 groups)")
    );
    assert_eq!(
        lines[2],
        format!("# wrote {out}/smoke-final_term.png (chart of final_term)")
    );
    assert_eq!(
        lines[4],
        format!("# wrote {out}/smoke-report-evidence.json (evidence manifest)")
    );
    let runs = text(&dir.join("smoke-runs.csv"));
    let header = format!(
        "# chronos-results/1 experiment=smoke runs=16 revision={} tree=clean sources={} rust={}\n",
        build.revision, build.sources, build.rustc_release
    );
    assert_eq!(
        runs,
        format!("{header}{}", experiments::csv(&loaded).unwrap())
    );
    let summary = text(&dir.join("smoke-summary.csv"));
    assert_eq!(summary.lines().count(), 1 + 1 + 8);
    assert!(summary
        .lines()
        .nth(1)
        .unwrap()
        .starts_with("scenario,jitter,loss,runs,events_n,events_mean,"));
    let image = png::decode(&fs::read(dir.join("smoke-final_term.png")).unwrap()).unwrap();
    assert_eq!((image.width, image.height), (CHART_WIDTH, CHART_HEIGHT));
    assert!(dir.join("smoke-accepted_not_applied.png").exists());
    // The manifest verifies, as release evidence too for a clean build, and leaves no staging directory behind.
    let manifest = dir.join("smoke-report-evidence.json");
    let verdict = verify(&manifest, true).unwrap();
    assert!(verdict.problems.is_empty(), "{:?}", verdict.problems);
    assert_eq!(verdict.files, 4);
    assert_eq!(manifests(&dir).unwrap().1, Vec::<String>::new());
    let recorded = json(&manifest);
    let runs = recorded.get("results").and_then(|r| r.get("runs")).unwrap();
    assert_eq!(runs.get("expected").and_then(Json::as_int), Some(16));
    assert_eq!(runs.get("completed").and_then(Json::as_int), Some(16));
    let invariants = recorded
        .get("results")
        .and_then(|r| r.get("invariants"))
        .unwrap();
    assert_eq!(
        invariants
            .get("runs_with_violations")
            .and_then(Json::as_int),
        Some(0)
    );
    // Eleven groups: the chart is drawn wider, so every bar keeps its slot.
    let mut plan = String::from("# chronos-experiment/1 name=wide\nscenario raft\nseeds 1\n");
    for loss in 0..=10 {
        plan.push_str(&format!("conditions jitter=0 loss={loss}\n"));
    }
    plan.push_str("chart final_term\n");
    let wide = experiments::open(&write_plan(&dir, "wide", &plan)).unwrap();
    report(&wide, &out, &build).unwrap();
    let image = png::decode(&fs::read(dir.join("wide-final_term.png")).unwrap()).unwrap();
    assert_eq!(image.width, chart_width(11));
    // Two bundles share the directory, and each verifies on its own.
    assert_eq!(manifests(&dir).unwrap().0.len(), 2);
    fs::remove_dir_all(&dir).unwrap();
}

/// Java's `chartsShowEachGroupsMeanAndRange`.
#[test]
fn charts_show_each_groups_mean_and_range() {
    let loaded = experiments::open(SMOKE).unwrap();
    let plan = &loaded.plan;
    let summary = summarize(plan, &loaded.runner.run(plan).unwrap()).unwrap();
    let data = bar_data(plan, &summary, Metric::FinalTerm, None).unwrap();
    assert_eq!(data.title, "smoke: final_term");
    assert_eq!(data.bars.len(), 8);
    assert_eq!(data.bars[0].label, "raft\njitter 0\nloss 0‰");
    assert_eq!(data.bars[1].label, "raft\njitter 2\nloss 50‰");
    assert_eq!(
        wrap("script:elections-only-prevote.script"),
        "script:\nelections-only-\nprevote.script"
    );
    assert_eq!(
        wrap("script:elections-only.script"),
        "script:\nelections-\nonly.script"
    );
    assert_eq!(
        wrap("partition-majority-leader-prevote"),
        "partition-\nmajority-leader-\nprevote"
    );
    assert_eq!(
        wrap("partition-minority-leader"),
        "partition-\nminority-leader"
    );
    assert_eq!(
        wrap("averyverylongnamewithoutbreaks"),
        "averyverylongnamewithoutbreaks"
    );
    assert_eq!(wrap(""), "");
    assert_eq!(chart_width(1), CHART_WIDTH);
    assert_eq!(chart_width(10), CHART_WIDTH);
    assert_eq!(chart_width(12), 1320);
    assert_eq!(chart_width(20), 2200);
    let first = &data.bars[0];
    assert_eq!(
        first.value,
        summary.column("final_term_mean").unwrap()[0]
            .parse::<f64>()
            .unwrap()
    );
    assert_eq!(
        first.low,
        summary.column("final_term_min").unwrap()[0]
            .parse::<f64>()
            .unwrap()
    );
    assert_eq!(
        first.high,
        summary.column("final_term_max").unwrap()[0]
            .parse::<f64>()
            .unwrap()
    );
    let empty = crate::experiment::ResultTable::new(
        [
            "scenario",
            "jitter",
            "loss",
            "first_leader_tick_mean",
            "first_leader_tick_min",
            "first_leader_tick_max",
        ]
        .map(String::from)
        .to_vec(),
        vec![["s", "0", "0", "", "", ""].map(String::from).to_vec()],
    )
    .unwrap();
    let bars = bar_data(plan, &empty, Metric::FirstLeaderTick, None)
        .unwrap()
        .bars;
    assert_eq!(bars[0].label, "s\njitter 0\nloss 0‰\n(no data)");
    assert_eq!(bars[0].value, 0.0);
}

/// Java's `seriesPlansAlsoWriteTimelinesSeriesAndLineCharts`, and its file names with clusters and drifts.
#[test]
fn series_plans_write_timelines_series_and_line_charts() {
    let dir = scratch("series");
    let out = dir.to_string_lossy().to_string();
    let file = write_plan(
        &dir,
        "timed",
        "# chronos-experiment/1 name=timed\nscenario raft\nscenario replicate\nseeds 1-2\n\
         conditions jitter=0 loss=0\nconditions jitter=2 loss=50\nseries available\nseries term\n",
    );
    let loaded = experiments::open(&file).unwrap();
    let lines = report(&loaded, &out, &provenance::current()).unwrap();
    assert_eq!(lines.len(), 2 + 3 + 2 * 2 + 1);
    let timeline = text(&dir.join("timed-timeline.csv"));
    assert_eq!(
        timeline.split_once('\n').unwrap().1,
        experiments::timeline_csv(&loaded).unwrap()
    );
    let series = text(&dir.join("timed-series.csv"));
    assert_eq!(
        series.lines().nth(1),
        Some("scenario,jitter,loss,series,tick,runs,mean,min,max")
    );
    for name in [
        "timed-available-j0-l0.png",
        "timed-available-j2-l50.png",
        "timed-term-j0-l0.png",
        "timed-term-j2-l50.png",
    ] {
        let image = png::decode(&fs::read(dir.join(name)).unwrap()).unwrap();
        assert_eq!(image.width, CHART_WIDTH, "{name}");
    }
    let results = loaded.runner.execute(&loaded.plan).unwrap();
    let data = line_data(
        &loaded.plan,
        &results.series,
        Series::Term,
        loaded.plan.variations[0],
        None,
    )
    .unwrap();
    assert_eq!(data.title, "timed: term");
    assert_eq!(
        data.lines
            .iter()
            .map(|l| l.label.as_str())
            .collect::<Vec<_>>(),
        ["raft", "replicate"]
    );
    let raft = &data.lines[0].points;
    assert_eq!(raft[0].x, 0.0);
    assert_eq!(raft[1].x - raft[0].x, 10.0);
    assert_eq!(raft.last().unwrap().x, 160.0);
    let means: Vec<f64> = results
        .series
        .rows()
        .iter()
        .filter(|row| row[..4] == ["raft", "0", "0", "term"])
        .map(|row| row[6].parse().unwrap())
        .collect();
    assert_eq!(raft.iter().map(|p| p.y).collect::<Vec<_>>(), means);
    // More scenarios than a line chart has lines: refused before anything runs or is written.
    let mut wide = String::from("# chronos-experiment/1 name=wide\n");
    for demo in [
        "raft",
        "replicate",
        "partition-minority-leader",
        "partition-majority-leader",
        "stale-leader",
        "raft-prevote",
        "replicate-prevote",
        "stale-leader-prevote",
        "stale-leader-checkquorum",
    ] {
        wide.push_str(&format!("scenario {demo}\n"));
    }
    wide.push_str("seeds 1\nconditions jitter=0 loss=0\nseries term\n");
    let refused = experiments::open(&write_plan(&dir, "wide", &wide)).unwrap();
    assert!(report(&refused, &out, &provenance::current()).is_err());
    assert!(!dir.join("wide-runs.csv").exists());
    // Clusters and drifts name the files as Java does.
    let file = write_plan(
        &dir,
        "shaped",
        "# chronos-experiment/1 name=shaped\nscenario raft\n\
         cluster nodes=3 timeout=20-40 heartbeat=8 latency=1\ncluster nodes=3 timeout=20-40 heartbeat=8 latency=4\n\
         seeds 1-2\nconditions jitter=0 loss=100 drift=300\nchart leader_terms\nseries available\n",
    );
    let shaped = experiments::open(&file).unwrap();
    let lines = report(&shaped, &out, &provenance::current()).unwrap();
    assert_eq!(lines.len(), 2 + 2 + 3 + 2 + 1);
    for name in [
        "shaped-leader_terms-n3-t20-40-h8-lat1.png",
        "shaped-leader_terms-n3-t20-40-h8-lat4.png",
        "shaped-available-n3-t20-40-h8-lat1-j0-l100-d300.png",
        "shaped-available-n3-t20-40-h8-lat4-j0-l100-d300.png",
    ] {
        assert!(dir.join(name).exists(), "{name}");
    }
    let results = shaped.runner.execute(&shaped.plan).unwrap();
    let slow = Some(&shaped.plan.clusters[1]);
    let bars = bar_data(
        &shaped.plan,
        &summarize(&shaped.plan, &results.runs).unwrap(),
        Metric::LeaderTerms,
        slow,
    )
    .unwrap();
    assert_eq!(bars.bars.len(), 1);
    assert!(bars
        .value_label
        .starts_with("cluster nodes=3 timeout=20-40 heartbeat=8 latency=4; mean per group"));
    assert!(bars.bars[0].label.ends_with("\nloss 100‰\ndrift 300‰"));
    let lines = line_data(
        &shaped.plan,
        &results.series,
        Series::Available,
        shaped.plan.variations[0],
        slow,
    )
    .unwrap();
    assert!(lines.subtitle.starts_with(
        "cluster nodes=3 timeout=20-40 heartbeat=8 latency=4; jitter 0, loss 100‰, drift 300‰"
    ));
    fs::remove_dir_all(&dir).unwrap();
}

/// `charts` draws from the tables alone the same charts `report` drew while running: same data, same bytes.
#[test]
fn charts_from_tables_match_the_reports_charts() {
    let dir = scratch("charts");
    let reported = dir.join("reported");
    let drawn = dir.join("drawn");
    let file = write_plan(
        &dir,
        "both",
        "# chronos-experiment/1 name=both\nscenario raft\nscenario replicate\nseeds 1-2\n\
         conditions jitter=0 loss=0\nchart final_term\nseries term\n",
    );
    let loaded = experiments::open(&file).unwrap();
    let build = provenance::current();
    report(&loaded, &reported.to_string_lossy(), &build).unwrap();
    let lines = charts(
        &loaded,
        &reported.to_string_lossy(),
        &drawn.to_string_lossy(),
        &build,
    )
    .unwrap();
    assert_eq!(lines.len(), 3);
    for name in ["both-final_term.png", "both-term-j0-l0.png"] {
        assert_eq!(
            fs::read(reported.join(name)).unwrap(),
            fs::read(drawn.join(name)).unwrap(),
            "{name}"
        );
    }
    let manifest = drawn.join("both-charts-evidence.json");
    assert!(verify(&manifest, false).unwrap().problems.is_empty());
    // The tables it read are inputs of its identity.
    let inputs = json(&manifest)
        .get("identity")
        .and_then(|i| i.get("inputs"))
        .cloned()
        .unwrap();
    let files: Vec<&str> = inputs
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i.get("file")?.as_str())
        .collect();
    assert_eq!(files, ["both-summary.csv", "both-series.csv"]);
    // Missing tables are refused.
    assert!(charts(
        &loaded,
        &dir.join("none").to_string_lossy(),
        &drawn.to_string_lossy(),
        &build
    )
    .is_err());
    fs::remove_dir_all(&dir).unwrap();
}

/// Tampering with any file, the manifest, or the plan inside it fails verification; a manifest that is not one is
/// refused; a directory without a manifest, or with a staging directory, is incomplete.
#[test]
fn modified_or_incomplete_bundles_fail_verification() {
    let dir = scratch("tamper");
    let loaded = experiments::open(SMOKE).unwrap();
    let out = dir.to_string_lossy().to_string();
    report(&loaded, &out, &provenance::current()).unwrap();
    let manifest = dir.join("smoke-report-evidence.json");
    let original = fs::read(&manifest).unwrap();
    let problems = |release: bool| verify(&manifest, release).unwrap().problems;
    assert!(problems(false).is_empty());
    // A changed cell.
    let runs = dir.join("smoke-runs.csv");
    let saved = fs::read(&runs).unwrap();
    fs::write(&runs, text(&runs).replacen(",0,", ",1,", 1)).unwrap();
    assert!(
        problems(false)
            .iter()
            .any(|p| p.contains("smoke-runs.csv differs")),
        "{:?}",
        problems(false)
    );
    fs::write(&runs, &saved).unwrap();
    // A changed pixel: the digest catches it before the decoder does.
    let chart = dir.join("smoke-final_term.png");
    let picture = fs::read(&chart).unwrap();
    let mut damaged = picture.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 1;
    fs::write(&chart, &damaged).unwrap();
    let found = problems(false);
    assert!(
        found
            .iter()
            .any(|p| p.contains("smoke-final_term.png differs")),
        "{found:?}"
    );
    assert!(found.iter().any(|p| p.contains("Not a PNG")), "{found:?}");
    fs::write(&chart, &picture).unwrap();
    // A missing file.
    fs::remove_file(&runs).unwrap();
    assert!(problems(false)
        .iter()
        .any(|p| p.contains("smoke-runs.csv cannot be read")));
    fs::write(&runs, &saved).unwrap();
    // A changed manifest: the plan inside it, a recorded digest, a run count.
    let manifest_text = String::from_utf8(original.clone()).unwrap();
    fs::write(
        &manifest,
        manifest_text.replacen("seeds 1-2", "seeds 1-3", 1),
    )
    .unwrap();
    let found = problems(false);
    assert!(
        found.iter().any(|p| p.contains("identity does not match")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|p| p.contains("plan's text does not match")),
        "{found:?}"
    );
    fs::write(
        &manifest,
        manifest_text.replacen("\"completed\": 16", "\"completed\": 15", 1),
    )
    .unwrap();
    let found = problems(false);
    assert!(
        found
            .iter()
            .any(|p| p.contains("not every expected run completed")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|p| p.contains("results do not match")),
        "{found:?}"
    );
    // Not a manifest at all.
    fs::write(&manifest, "{\"schema\": ").unwrap();
    assert!(verify(&manifest, false).is_err());
    fs::write(&manifest, "{\"schema\": \"other/1\"}").unwrap();
    assert!(verify(&manifest, false).is_err());
    // No manifest: incomplete. A staging directory: an interrupted write.
    fs::remove_file(&manifest).unwrap();
    assert!(manifests(&dir).unwrap().1[0].starts_with("no evidence manifest"));
    fs::write(&manifest, &original).unwrap();
    fs::create_dir(dir.join(".smoke-report-evidence.json.staging")).unwrap();
    assert!(manifests(&dir).unwrap().1[0].contains("interrupted write"));
    fs::remove_dir_all(&dir).unwrap();
}

/// A write that fails part way publishes no manifest, so the directory never passes for a complete report.
#[test]
fn a_failed_write_publishes_no_manifest() {
    let dir = scratch("failed");
    let loaded = experiments::open(SMOKE).unwrap();
    let out = dir.to_string_lossy().to_string();
    // An earlier complete report, then a directory where a chart must go: the rename onto it fails.
    report(&loaded, &out, &provenance::current()).unwrap();
    fs::remove_file(dir.join("smoke-accepted_not_applied.png")).unwrap();
    fs::create_dir(dir.join("smoke-accepted_not_applied.png")).unwrap();
    fs::write(dir.join("smoke-accepted_not_applied.png/keep"), "x").unwrap();
    assert!(report(&loaded, &out, &provenance::current()).is_err());
    assert!(
        !dir.join("smoke-report-evidence.json").exists(),
        "the old manifest is withdrawn first"
    );
    let (found, problems) = manifests(&dir).unwrap();
    assert!(found.is_empty());
    assert!(
        problems.iter().any(|p| p.contains("no evidence manifest")),
        "{problems:?}"
    );
    // Once the obstacle is gone, the next report completes and verifies, clearing what the failed one left.
    fs::remove_dir_all(dir.join("smoke-accepted_not_applied.png")).unwrap();
    report(&loaded, &out, &provenance::current()).unwrap();
    assert_eq!(manifests(&dir).unwrap().1, Vec::<String>::new());
    assert!(verify(&dir.join("smoke-report-evidence.json"), false)
        .unwrap()
        .problems
        .is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

/// The logical identity changes with the plan and with each script it reads, and not with the build; the build
/// changes the files' provenance lines but not the results.
#[test]
fn identity_follows_plan_and_inputs_not_the_build() {
    let dir = scratch("identity");
    fs::copy(SCRIPT, dir.join("s.script")).unwrap();
    let plan = "# chronos-experiment/1 name=id\nscenario script:s.script\nseeds 1-2\nconditions jitter=0 loss=0\n";
    let file = write_plan(&dir, "id", plan);
    let identity_of = |loaded: &Loaded, build: &BuildProvenance, out: &str| -> (String, String) {
        let path = Path::new(out);
        report(loaded, out, build).unwrap();
        let manifest = json(&path.join("id-report-evidence.json"));
        let get = |key: &str| {
            manifest
                .get(key)
                .and_then(Json::as_str)
                .unwrap()
                .to_string()
        };
        (get("identity_sha256"), get("results_sha256"))
    };
    let first = identity_of(
        &experiments::open(&file).unwrap(),
        &provenance::current(),
        &dir.join("a").to_string_lossy(),
    );
    let other_build = identity_of(
        &experiments::open(&file).unwrap(),
        &clean_build(),
        &dir.join("b").to_string_lossy(),
    );
    assert_eq!(
        first, other_build,
        "the build changes neither the identity nor the results"
    );
    assert_ne!(
        text(&dir.join("a/id-runs.csv")),
        text(&dir.join("b/id-runs.csv")),
        "but it changes provenance"
    );
    // A plan change.
    let changed = write_plan(&dir, "id", &plan.replace("seeds 1-2", "seeds 1-3"));
    let replanned = identity_of(
        &experiments::open(&changed).unwrap(),
        &provenance::current(),
        &dir.join("c").to_string_lossy(),
    );
    assert_ne!(replanned.0, first.0);
    // A script change, even one that changes no result.
    write_plan(&dir, "id", plan);
    fs::write(
        dir.join("s.script"),
        text(&dir.join("s.script")).replace("t=200 end", "t=201 end"),
    )
    .unwrap();
    let rescripted = identity_of(
        &experiments::open(&file).unwrap(),
        &provenance::current(),
        &dir.join("d").to_string_lossy(),
    );
    assert_ne!(rescripted.0, first.0);
    fs::remove_dir_all(&dir).unwrap();
}

/// Unknown or uncommitted provenance is not release evidence, though the files still verify.
#[test]
fn unknown_provenance_is_not_release_evidence() {
    let dir = scratch("release");
    let loaded = experiments::open(SMOKE).unwrap();
    let out = dir.to_string_lossy().to_string();
    let mut build = clean_build();
    build.revision = provenance::UNKNOWN;
    build.tree = provenance::UNKNOWN;
    report(&loaded, &out, &build).unwrap();
    let manifest = dir.join("smoke-report-evidence.json");
    assert!(verify(&manifest, false).unwrap().problems.is_empty());
    let problems = verify(&manifest, true).unwrap().problems;
    assert!(
        problems.iter().any(|p| p.contains("known revision")),
        "{problems:?}"
    );
    assert!(
        problems.iter().any(|p| p.contains("clean tree")),
        "{problems:?}"
    );
    let mut dirty = clean_build();
    dirty.tree = "dirty";
    report(&loaded, &out, &dirty).unwrap();
    assert_eq!(
        verify(&manifest, true).unwrap().problems,
        ["release evidence needs a clean tree, not dirty"]
    );
    fs::remove_dir_all(&dir).unwrap();
}

/// Java's `axis-check PLAN DIR`: the axis table under its provenance line, as `NAME-axis.csv`.
#[test]
fn axis_check_writes_its_table_with_evidence() {
    let dir = scratch("axis");
    fs::copy(SCRIPT, dir.join("s.script")).unwrap();
    let file = write_plan(
        &dir,
        "axes",
        "# chronos-experiment/1 name=axes\nscenario script:s.script\nseeds 1-2\nconditions jitter=0 loss=0\n",
    );
    let loaded = experiments::open(&file).unwrap();
    let out = dir.join("out").to_string_lossy().to_string();
    let lines = axis_check(&loaded, &out, &provenance::current()).unwrap();
    assert_eq!(lines[0], format!("# wrote {out}/axes-axis.csv (2 runs)"));
    let table = text(&dir.join("out/axes-axis.csv"));
    let expected = super::axis_check::table(&loaded.plan, &file)
        .unwrap()
        .to_csv();
    assert_eq!(table.split_once('\n').unwrap().1, expected);
    assert!(
        verify(&dir.join("out/axes-axis-check-evidence.json"), false)
            .unwrap()
            .problems
            .is_empty()
    );
    fs::remove_dir_all(&dir).unwrap();
}
