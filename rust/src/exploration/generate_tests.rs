//! `chronos-space/2` files, their schedules, and what the runs of one covered (ADR-0066 P4).

use super::*;
use crate::app::explore_run::explore;
use crate::provenance;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

/// A space of one replica on `model`, with this `generate` block.
fn space(name: &str, model: &str, cluster: &str, generate: &str) -> String {
    format!(
        r#"{{"schema":"chronos-space/2","name":"{name}","base":{{"model":"{model}","scenario":"generated",
        "conditions":{{"jitter":0,"loss":0}},"cluster":{{"workers":2,"slots":1,"sync":"full"{cluster}}},
        "horizon":300,"workload":[{{"at":5,"service":{{"replicas":1}}}}],"faults":[]}},
        "seeds":{{"from":1,"to":1}},"generate":{generate},"target":"invariants"}}"#
    )
}

fn read(generate: &str) -> Result<Space> {
    Space::parse(&space("small", "computemesh-1.3.0+m2", "", generate))
}

fn schedules(space: &Space) -> Vec<String> {
    let points = space.points();
    points.iter().map(|p| space.schedule(p).unwrap()).collect()
}

fn refusal(generate: &str) -> String {
    match read(generate) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("accepted: {generate}"),
    }
}

const TWO: &str = r#"{"events":[{"event":"cancel","on":[1]},{"event":"worker-crash","on":["n2","n3"],"for":[10,null]}],
    "ticks":{"from":20,"to":30,"step":10},"at_most":2}"#;

#[test]
fn every_combination_is_a_schedule_fewer_events_first() {
    let space = read(TWO).unwrap();
    let all = schedules(&space);
    // 2 cancels and 8 crashes; one of each kind at most.
    assert_eq!(all.len(), 1 + 10 + 2 * 8);
    assert_eq!(space.generate.as_ref().unwrap().combinations, 27);
    assert_eq!(
        all[..6],
        [
            "none",
            "cancel:1@20",
            "cancel:1@30",
            "worker-crash:n2@20+10",
            "worker-crash:n2@30+10",
            "worker-crash:n2@20+stays"
        ]
    );
    assert_eq!(all[11], "cancel:1@20 worker-crash:n2@20+10");
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len());
    let twice = TWO.replace(r#""for":[10,null]"#, r#""for":[10,null],"at_most":2"#);
    assert_eq!(schedules(&read(&twice).unwrap()).len(), 27 + 8 * 7 / 2);
}

#[test]
fn a_sample_keeps_the_order_and_depends_only_on_its_seed() {
    let sampled = |seed: u32, size: u32| {
        let sample = format!(r#""sample":{{"schedules":{size},"seed":{seed}}},"at_most""#);
        schedules(&read(&TWO.replace(r#""at_most""#, &sample)).unwrap())
    };
    let all = schedules(&read(TWO).unwrap());
    let one = sampled(1, 9);
    assert_eq!(one.len(), 9);
    assert_eq!(one, sampled(1, 9));
    assert_ne!(one, sampled(2, 9));
    let places: Vec<usize> = one
        .iter()
        .map(|s| all.iter().position(|a| a == s).unwrap())
        .collect();
    assert!(places.windows(2).all(|w| w[0] < w[1]), "{places:?}");
    // A sample larger than the space is the space, whatever the seed.
    assert_eq!(sampled(1, 500), all);
    // Every schedule can be drawn.
    let drawn: BTreeSet<String> = (0..60).flat_map(|seed| sampled(seed, 3)).collect();
    assert_eq!(drawn.len(), all.len());
}

#[test]
fn a_mistake_in_the_block_is_refused() {
    let with = |events: &str| {
        format!(r#"{{"events":{events},"ticks":{{"from":0,"to":9,"step":1}},"at_most":1}}"#)
    };
    for (events, why) in [
        ("[]", "at least one event"),
        (
            r#"[{"event":"flood"}]"#,
            "unknown event \"flood\"; this model has coordinator-crash",
        ),
        (
            r#"[{"event":"cancel"}]"#,
            "cancel needs on, an array naming a job",
        ),
        (r#"[{"event":"cancel","on":[true]}]"#, "cancel needs on"),
        (
            r#"[{"event":"cancel","on":[1],"for":[1]}]"#,
            "cancel takes no for",
        ),
        (
            r#"[{"event":"disk-hold","for":[null]}]"#,
            "lengths from 1 tick up",
        ),
        (
            r#"[{"event":"disk-hold","for":[0]}]"#,
            "lengths from 1 tick up",
        ),
        (
            r#"[{"event":"disk-hold","on":["n1"],"for":[1]}]"#,
            "disk-hold takes no on",
        ),
        (
            r#"[{"event":"cancel","on":[1,1]}]"#,
            "cancel:1@0 is given twice",
        ),
        (
            r#"[{"event":"cancel","on":[1],"at":3}]"#,
            "unknown key at in an event",
        ),
    ] {
        let e = refusal(&with(events));
        assert!(e.contains(why), "{e}");
    }
    let many = r#"{"events":[{"event":"cancel","on":[1,2,3],"at_most":4}],"ticks":{"from":1,"to":100,"step":1},"at_most":"#;
    let e = refusal(&format!("{many}2}}"));
    assert!(
        e.contains("45151 schedules of 45151 combinations") && e.contains("add a sample"),
        "{e}"
    );
    assert!(refusal(&format!("{many}4}}")).contains("5000000 combinations or more"));
    // `/1` has no block, and Raft has no events.
    let one = space("small", "computemesh-1.3.0", "", TWO).replace("space/2", "space/1");
    let e = Space::parse(&one).err().unwrap().to_string();
    assert!(e.contains("Unknown key generate"), "{e}");
    let raft = space("small", "raft", "", TWO);
    let e = Space::parse(&raft).err().unwrap().to_string();
    assert!(e.contains("this model has none"), "{e}");
}

fn run(name: &str, text: &str) -> (Result<Vec<String>>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("chronos-generate-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("space.json");
    fs::write(&file, text).unwrap();
    let out = dir.join("out");
    let lines = explore(
        file.to_str().unwrap(),
        out.to_str().unwrap(),
        &provenance::current(),
    );
    (lines, out)
}

/// The rows of a table, without the provenance line and the header.
fn rows(file: PathBuf) -> Vec<Vec<String>> {
    let text = fs::read_to_string(file).unwrap();
    let cells = |l: &str| l.split(',').map(String::from).collect();
    text.lines().skip(2).map(cells).collect()
}

const C1_1: &str = r#"{"events":[{"event":"coordinator-crash","for":[10]},{"event":"disk-hold","for":[50]},
    {"event":"cancel","on":[1]}],"ticks":{"from":10,"to":130,"step":15},"at_most":3}"#;

#[test]
fn an_exhausted_space_finds_c1_1_and_says_what_it_covered() {
    let text = space("stops", "computemesh-1.3.0+m2", "", C1_1);
    let (lines, out) = run("c1-1", &text);
    let lines = lines.unwrap();
    let runs = rows(out.join("stops-runs.csv"));
    let found: Vec<&Vec<String>> = runs.iter().filter(|r| r[5 + 1] == "1").collect();
    assert!(!found.is_empty(), "{lines:?}");
    // Nothing but C1-1: the stop that was not saved, which needs all three events.
    assert!(
        found.iter().all(|r| r[7] == "s1-replicas-stay-up"),
        "{found:?}"
    );
    assert!(
        found.iter().all(|r| r[2].split(' ').count() == 3),
        "{found:?}"
    );
    let skipped = rows(out.join("stops-skipped.csv"));
    assert!(
        !skipped.is_empty()
            && skipped
                .iter()
                .all(|r| r[2].contains("while its disk is held"))
    );
    // 10 ticks for each of three events: 1 + 27 + 3 * 81 + 729.
    assert_eq!(runs.len() + skipped.len(), 1000);
    let coverage = rows(out.join("stops-coverage.csv"));
    let row = |item: &str, name: &str, state: &str| {
        let is = |r: &&Vec<String>| r[0] == item && r[1] == name && r[2] == state;
        coverage
            .iter()
            .find(is)
            .map(|r| (r[3].clone(), r[4].clone()))
    };
    let count = |n: usize| Some((n.to_string(), String::new()));
    assert_eq!(row("space", "combinations", ""), count(1000));
    assert_eq!(row("space", "skipped-runs", ""), count(skipped.len()));
    let traces: BTreeSet<&String> = runs.iter().map(|r| &r[8]).collect();
    assert_eq!(row("space", "distinct-traces", ""), count(traces.len()));
    let all_found = found.len().to_string();
    assert_eq!(
        row("space", "runs", ""),
        Some((runs.len().to_string(), all_found))
    );
    // No batch job, so no publication: a check that examined nothing is listed with 0.
    assert_eq!(
        row("check-exercised", "i11-no-late-candidates", ""),
        Some(("0".into(), "0".into()))
    );
    assert!(
        row("event-struck", "coordinator-crash", "stop-being-saved").is_some()
            || row(
                "event-struck",
                "coordinator-crash",
                "disk-held+stop-being-saved"
            )
            .is_some(),
        "{coverage:?}"
    );
    assert!(lines
        .iter()
        .any(|l| l.contains("coverage is not correctness")));
    // The same file gives the same tables.
    let (_, again) = run("c1-1-again", &text);
    for table in ["runs", "cells", "coverage", "skipped"] {
        let name = format!("stops-{table}.csv");
        assert_eq!(rows(out.join(&name)), rows(again.join(&name)), "{table}");
    }
}

/// CM13-04, CM13-05 and CM13-06: the generated schedules fail the version that has the defect and pass the next one.
#[test]
fn generated_schedules_tell_a_defect_from_its_fix() {
    let crashes = |event: &str| {
        format!(r#"{{"events":[{event}],"ticks":{{"from":10,"to":100,"step":5}},"at_most":1}}"#)
    };
    let coordinator = crashes(r#"{"event":"coordinator-crash","for":[10]}"#);
    let worker = crashes(r#"{"event":"worker-crash","on":["n2"],"for":[50]}"#);
    let start = crashes(r#"{"event":"start-failure"}"#);
    for (before, after, block) in [
        ("rc.4", "rc.5", coordinator),
        ("rc.5", "rc.6", worker),
        ("rc.6", "rc.7", start),
    ] {
        let found = |version: &str| {
            let name = version.replace('.', "");
            let model = format!("computemesh-1.3.0-{version}");
            let text = space(&name, &model, r#","commit":10"#, &block);
            let (lines, out) = run(&format!("{name}-{before}"), &text);
            lines.unwrap();
            let runs = rows(out.join(format!("{name}-runs.csv")));
            runs.iter().filter(|r| r[6] == "1").count()
        };
        assert!(found(before) > 0, "{before}");
        assert_eq!(found(after), 0, "{after}");
    }
}

#[test]
fn an_event_that_is_invalid_everywhere_and_a_bad_base_are_refused() {
    let worker = r#"{"events":[{"event":"cancel","on":[1]},{"event":"worker-crash","on":["n9"],"for":[5]}],
        "ticks":{"from":10,"to":20,"step":10},"at_most":2}"#;
    let (refused, _) = run("no-worker", &space("bad", "computemesh-1.3.0", "", worker));
    let e = refused.unwrap_err().to_string();
    assert!(
        e.contains("worker-crash:n9 is invalid at every tick"),
        "{e}"
    );
    // rc.7 knows no held disk.
    let (refused, _) = run("no-hold", &space("bad", "computemesh-1.3.0-rc.7", "", C1_1));
    let e = refused.unwrap_err().to_string();
    assert!(e.contains("disk-hold is invalid at every tick"), "{e}");
    let (refused, _) = run(
        "base",
        &space("bad", "computemesh-1.3.0", r#","slots":0"#, TWO),
    );
    assert!(refused.unwrap_err().to_string().contains("slots"));
}

#[test]
fn two_events_on_one_thing_at_once_are_skipped() {
    let block = r#"{"events":[{"event":"coordinator-crash","for":[10]},{"event":"coordinator-power-loss","for":[10]}],
        "ticks":{"from":10,"to":40,"step":10},"at_most":2}"#;
    let (lines, out) = run("overlap", &space("twice", "computemesh-1.3.0", "", block));
    lines.unwrap();
    let skipped = rows(out.join("twice-skipped.csv"));
    // Pairs 0 or 10 ticks apart: 4 + 3 + 3. One that starts when the other ends overlaps too.
    assert_eq!(skipped.len(), 10);
    assert!(
        skipped.iter().all(|r| r[2].ends_with("overlap")),
        "{skipped:?}"
    );
}
