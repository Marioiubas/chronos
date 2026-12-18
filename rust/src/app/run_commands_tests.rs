//! Java's `RunCommandsTest` (ADR-0039): record, replay, and replay-check on files under `target/`. The laboratory's
//! `lab FILE.run` and `out=FILE` stay Java's (the window), and the command-line selections are checked in
//! `tests/parity.rs` against the binary.

use super::*;
use crate::consensus::{RaftBody, RaftCluster, RaftConfig};
use crate::core::{NodeId, SimTime};
use crate::network::{NetworkConditions, Topology};
use crate::provenance::UNKNOWN;
use std::path::PathBuf;

fn tests() -> Provenance {
    Provenance {
        revision: UNKNOWN.into(),
        source: UNKNOWN.into(),
        java: "25".into(),
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn script_path() -> String {
    root()
        .join("../src/test/fixtures/lab-session.script")
        .display()
        .to_string()
}

fn smoke_path() -> String {
    root()
        .join("../src/test/fixtures/experiment-smoke.plan")
        .display()
        .to_string()
}

/// An empty directory of its own under `target/run-commands-test`, so that tests running at once never share one.
fn fresh(name: &str) -> String {
    let dir = root().join("target/run-commands-test").join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir.display().to_string()
}

fn names(dir: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn read(file: &str) -> String {
    std::fs::read_to_string(file).unwrap()
}

fn write(file: &str, text: &str) {
    std::fs::write(file, text).unwrap();
}

fn refusal<T>(result: Result<T>) -> String {
    match result {
        Err(Error::Argument(message)) => message,
        Err(other) => panic!("expected a refusal, got {other:?}"),
        Ok(_) => panic!("expected a refusal"),
    }
}

fn recordable(input: &str) -> Recordable {
    check_record(input, None, None).unwrap()
}

fn plan(scenario: Option<&str>, seed: Option<i64>) -> Recordable {
    check_record(&smoke_path(), scenario, seed).unwrap()
}

#[test]
fn a_recorded_script_replays_as_script_prints_it() {
    let out = format!("{}/lab-session.run", fresh("script"));
    // A script's run keeps its trace unless told otherwise.
    let printed = record(
        &recordable(&script_path()),
        &out,
        None,
        None,
        None,
        &tests(),
    )
    .unwrap();
    assert_eq!(
        vec![format!("# wrote {out} (15 calls, 606 trace lines)")],
        printed
    );
    let outcome = replay(&out, &tests()).unwrap();
    assert_eq!(0, outcome.status);
    // Everything script FILE prints but its last line, then the comparison.
    let script =
        crate::app::lab::render(&LabScript::parse(&read(&script_path())).unwrap()).unwrap();
    assert_eq!(
        script[..script.len() - 1],
        outcome.lines[..outcome.lines.len() - 1]
    );
    let file = parse(&out).unwrap();
    assert_eq!(
        format!(
            "# replay match: 606 trace lines, sha256 {}; written by a build that cannot be compared (sources unknown)",
            file.trace_digest
        ),
        *outcome.lines.last().unwrap()
    );
    // The trace's SHA-256 is that of the first 606 lines script FILE prints.
    assert_eq!(
        super::super::run_file::sha256_hex(&super::super::run_file::text(&script[..606])),
        file.trace_digest
    );
    assert!(file.trace.is_some());
    assert!(check_record(&script_path(), Some("raft"), None).is_err());
}

#[test]
fn a_plans_runs_are_recorded_one_file_each_and_replayed_together() {
    let dir = fresh("plan");
    // Runs in plan order: raft with each conditions line and seeds 1 and 2, so seed 1 is runs 1 and 3. A plan's runs
    // keep their trace's SHA-256 alone unless told otherwise.
    let printed = record(
        &plan(Some("raft"), Some(1)),
        &dir,
        None,
        Some("raft"),
        Some(1),
        &tests(),
    )
    .unwrap();
    assert_eq!(vec!["smoke-00001.run", "smoke-00003.run"], names(&dir));
    assert!(printed[0].starts_with(&format!("# wrote 2 run files of plan smoke into {dir} (")));
    let first = parse(&format!("{dir}/smoke-00001.run")).unwrap();
    assert_eq!("raft", first.name);
    assert_eq!(None, first.trace);
    assert_eq!(
        "conditions rng=splitmix64 seed=1 jitter=0 loss=0",
        super::super::run_file::setup_lines(&first.cluster).unwrap()[6]
    );
    let outcome = replay(&dir, &tests()).unwrap();
    assert_eq!(0, outcome.status);
    assert_eq!(3, outcome.lines.len());
    assert!(outcome.lines[0].starts_with("smoke-00001.run match: "));
    assert_eq!("# replay 2 of 2 files matched", outcome.lines[2]);
    // A lab script of the plan is recorded with its lab header, so the laboratory can open it.
    let scripts = fresh("plan-script");
    let name = "script:lab-session.script";
    record(
        &plan(Some(name), Some(2)),
        &scripts,
        Some(Trace::Full),
        Some(name),
        Some(2),
        &tests(),
    )
    .unwrap();
    assert_eq!(vec!["smoke-00014.run", "smoke-00016.run"], names(&scripts));
    let lab = parse(&format!("{scripts}/smoke-00014.run")).unwrap();
    assert_eq!(name, lab.name);
    assert_eq!(2, lab.lab.as_ref().unwrap().conditions.seed());
    assert!(lab.trace.is_some());
    assert!(check_record(&smoke_path(), Some("raft"), Some(99)).is_err());
}

#[test]
fn a_changed_or_different_file_is_refused_or_reported_as_a_mismatch() {
    let dir = fresh("changed");
    let out = format!("{dir}/a.run");
    record(
        &recordable(&script_path()),
        &out,
        Some(Trace::Full),
        None,
        None,
        &tests(),
    )
    .unwrap();
    let text = read(&out);
    write(
        &out,
        &text.replace("t=50 partition n1,n2", "t=50 partition n1,n3"),
    );
    assert!(refusal(replay(&out, &tests())).starts_with(&format!("Refused {out}: Line ")));
    assert!(replay(&dir, &tests()).is_err());
    // A file whose recorded trace another run gave is replayed and reported as a mismatch, status 1.
    let file = RunFile::parse(&text).unwrap();
    let mut trace = file.trace.clone().unwrap();
    let last = trace.len() - 2;
    trace[last].push(' ');
    let other = RunFile::new(
        file.name.clone(),
        file.provenance.clone(),
        file.lab.clone(),
        file.cluster.clone(),
        file.controls.clone(),
        file.end,
        file.events,
        file.draws,
        trace.len(),
        super::super::run_file::sha256_hex(&super::super::run_file::text(&trace)),
        Some(trace),
    )
    .unwrap();
    write(&out, &other.format().unwrap());
    let outcome = replay(&out, &tests()).unwrap();
    assert_eq!(1, outcome.status);
    assert!(outcome
        .lines
        .last()
        .unwrap()
        .starts_with(&format!("# replay mismatch at trace line {}: ", last + 1)));
    assert_eq!(1, replay(&dir, &tests()).unwrap().status);
    assert!(replay(&fresh("empty"), &tests()).is_err());
    // A resealed file that could not run is refused as a changed one is.
    let body = &text[..text.rfind("sha256 ").unwrap()];
    let unknown = body.replace("t=50 partition n1,n2", "t=50 partition n1,n9");
    assert!(unknown != body);
    write(
        &out,
        &format!(
            "{unknown}sha256 {}\n",
            super::super::run_file::sha256_hex(&unknown)
        ),
    );
    let refused = refusal(parse(&out));
    assert!(refused.starts_with(&format!("Refused {out}: Line ")));
    assert!(refused.contains(": the setup has no node n9"));
}

fn flag_of(value: bool) -> String {
    (if value { "1" } else { "0" }).to_string()
}

#[test]
fn replay_check_measures_every_run_of_a_plan() {
    let loaded = experiments::open(&smoke_path()).unwrap();
    let checked = checked(&loaded).unwrap();
    let table = &checked.measures;
    assert_eq!(
        vec![
            "scenario",
            "seed",
            "jitter",
            "loss",
            "end_tick",
            "controls",
            "given_ahead",
            "trace_lines",
            "file_bytes",
            "digest_bytes",
            "match",
            "metrics_equal",
            "naive_match",
            "lab_match",
            "corrupted",
            "refused",
            "ahead",
            "ahead_and_differs",
            "none_and_differs"
        ],
        table.columns()
    );
    let rows = table.rows();
    assert_eq!(16, rows.len());
    for row in rows {
        // Every run replays from its file to its trace and its measures, and every corruption is refused.
        assert_eq!(["1", "1"], row[10..12]);
        assert_eq!(["8", "8"], row[14..16]);
    }
    assert_eq!(["raft", "1", "0", "0", "160", "3", "0"], rows[0][..7]);
    assert_eq!(["replicate", "1", "0", "0", "200", "10", "1"], rows[4][..7]);
    assert_eq!("1", rows[8][6]);
    let naive: Vec<&str> = rows.iter().map(|row| row[12].as_str()).collect();
    assert_eq!(
        vec!["1", "1", "1", "1", "1", "0", "0", "0", "0", "0", "0", "1", "1", "1", "1", "1"],
        naive
    );
    for row in rows {
        let ahead = row[6] != "0";
        let differs = row[12] == "0";
        assert_eq!(
            vec![
                flag_of(ahead),
                flag_of(ahead && differs),
                flag_of(!ahead && differs)
            ],
            row[16..19]
        );
    }
    let t = SimTime::at(10);
    let n = NodeId::of;
    let input = Control::Input(
        SimTime::at(5),
        n(1),
        std::rc::Rc::new(RaftBody::ClientCommand {
            command: "x=1".into(),
        }),
    );
    assert_eq!(
        3,
        given_ahead(&[
            input,
            Control::Run(t),
            Control::Crash(SimTime::at(11), n(2)),
            Control::Run(t),
            Control::Crash(t, n(3)),
            Control::Recover(SimTime::at(12), n(2)),
        ])
    );
    assert_eq!(
        0,
        given_ahead(&[
            Control::Run(t),
            Control::Crash(t, n(3)),
            Control::Run(t),
            Control::Crash(SimTime::at(11), n(2)),
            Control::Run(SimTime::at(20)),
        ])
    );
    assert_eq!(
        1,
        given_ahead(&[Control::Heal(SimTime::at(1)), Control::Run(t)])
    );
    assert_eq!(
        0,
        given_ahead(&[Control::Heal(SimTime::ZERO), Control::Run(t)])
    );
    for row in &rows[12..16] {
        assert_eq!(["15", "0"], row[5..7]);
        assert_eq!(["1", "1"], row[12..14]);
    }
    for row in &rows[..12] {
        assert_eq!("", row[13]);
    }
    // A digest-only file is far smaller than one with its trace.
    let digest: u64 = rows[0][9].parse().unwrap();
    let full: u64 = rows[0][8].parse().unwrap();
    assert!(digest * 10 < full);
    // The replayed runs give the plan's run table, row for row, as experiment writes it.
    assert_eq!(
        loaded.runner.run(&loaded.plan).unwrap(),
        checked.replayed_runs
    );
    let dir = fresh("check");
    let build = crate::provenance::current();
    let printed = crate::app::report::replay_check(&loaded, &dir, &build).unwrap();
    assert_eq!(
        vec![
            format!("# wrote {dir}/smoke-replay.csv (16 runs)"),
            format!("# wrote {dir}/smoke-replay-summary.csv (8 groups)"),
            format!("# wrote {dir}/smoke-replayed-runs.csv (16 runs)"),
        ],
        printed[..3]
    );
    let summary = read(&format!("{dir}/smoke-replay-summary.csv"));
    assert!(summary.contains("\nraft,0,0,2,"));
    assert!(summary.contains(
        ",ahead_n,ahead_mean,ahead_min,ahead_max,ahead_and_differs_n,ahead_and_differs_mean,\
         ahead_and_differs_min,ahead_and_differs_max,none_and_differs_n,none_and_differs_mean,\
         none_and_differs_min,none_and_differs_max\n"
    ));
    assert!(
        summary.contains("\nreplicate,2,50,2,")
            && summary.contains(",2,1.00,1,1,2,1.00,1,1,2,0.00,0,0\n")
    );
    assert!(
        summary.contains("\nraft,0,0,2,")
            && summary.contains(",2,0.00,0,0,2,0.00,0,0,2,0.00,0,0\n")
    );
    assert_eq!(
        format!(
            "{}\n{}",
            build.line("smoke", 16),
            checked.replayed_runs.to_csv()
        ),
        read(&format!("{dir}/smoke-replayed-runs.csv"))
    );
}

fn three() -> RaftCluster {
    RaftCluster::new(
        Topology::full_mesh(3, 2).unwrap(),
        RaftConfig::new(20, 40, 8).unwrap(),
        NetworkConditions::FIXED,
    )
    .unwrap()
}

/// The plan audit's M1 counterexample: n1's clock set to 4000 per thousand at t=63 re-times its heartbeat to t=64,
/// and a crash of n1 given in the same gap for t=64, one tick ahead, was queued before it.
#[test]
fn a_control_one_tick_ahead_is_ahead_beside_one_for_its_own_tick() {
    let n1 = NodeId::of(1);
    let mut cluster = three();
    cluster
        .network_mut()
        .run_until(SimTime::at(63), 100_000)
        .unwrap();
    assert_eq!(Some(n1), cluster.current_leader());
    cluster
        .network_mut()
        .schedule_clock_rate(SimTime::at(63), n1, 4000)
        .unwrap();
    cluster
        .network_mut()
        .schedule_crash(SimTime::at(64), n1)
        .unwrap();
    cluster
        .network_mut()
        .run_until(SimTime::at(123), 100_000)
        .unwrap();
    let file = RunFile::of("ahead", &cluster, &tests(), true).unwrap();
    assert_eq!(
        vec![
            Control::Run(SimTime::at(63)),
            Control::Clock(SimTime::at(63), n1, 4000),
            Control::Crash(SimTime::at(64), n1),
            Control::Run(SimTime::at(123)),
        ],
        file.controls
    );
    assert_eq!(1, given_ahead(&file.controls));
    let recorded = file.trace.clone().unwrap();
    assert!(recorded.contains(&"t=59 TIMER n1 heartbeat".to_string()));
    assert!(file.matches(&file.replay().unwrap()));
    let naive = file.replay_at_their_ticks().unwrap();
    assert!(!file.matches(&naive));
    let again = &naive.trace;
    let first = (0..).find(|&i| recorded[i] != again[i]).unwrap();
    assert_eq!(68, first);
    assert_eq!("t=63 CLOCK n1 rate=4000", recorded[first - 1]);
    assert_eq!("t=64 CRASH n1", recorded[first]);
    assert_eq!("t=64 TIMER n1 heartbeat", again[first]);
    assert!(again[first + 1].starts_with("t=64 SENT ") && again[first + 1].contains(" n1->n2 "));
    assert!(again[first..].contains(&"t=64 CRASH n1".to_string()));

    let mut plain = three();
    plain
        .network_mut()
        .run_until(SimTime::at(63), 100_000)
        .unwrap();
    plain
        .network_mut()
        .schedule_crash(SimTime::at(64), n1)
        .unwrap();
    plain
        .network_mut()
        .run_until(SimTime::at(123), 100_000)
        .unwrap();
    let plain_file = RunFile::of("plain", &plain, &tests(), true).unwrap();
    assert_eq!(0, given_ahead(&plain_file.controls));
    assert!(plain_file.matches(&plain_file.replay_at_their_ticks().unwrap()));
}

/// The build audit's B28-m2: a control the run never executed has no line in the trace, and the replay at the
/// controls' ticks leaves it out.
#[test]
fn a_control_that_never_ran_is_not_replayed_at_its_tick() {
    let n1 = NodeId::of(1);
    let n2 = NodeId::of(2);
    let mut last = three();
    last.network_mut()
        .run_until(SimTime::at(100), 100_000)
        .unwrap();
    last.network_mut()
        .schedule_crash(SimTime::at(100), n1)
        .unwrap();
    let after = RunFile::of("after", &last, &tests(), true).unwrap();
    assert_eq!(
        vec![
            Control::Run(SimTime::at(100)),
            Control::Crash(SimTime::at(100), n1)
        ],
        after.controls
    );
    assert!(super::super::run_file::executed(&after.controls).is_empty());
    assert!(!after
        .trace
        .clone()
        .unwrap()
        .contains(&"t=100 CRASH n1".to_string()));
    assert!(after.matches(&after.replay().unwrap()));
    assert_eq!(0, given_ahead(&after.controls));
    assert!(after.matches(&after.replay_at_their_ticks().unwrap()));

    let mut past = three();
    past.network_mut()
        .run_until(SimTime::at(60), 100_000)
        .unwrap();
    past.network_mut()
        .schedule_crash(SimTime::at(60), n2)
        .unwrap();
    past.network_mut()
        .schedule_recover(SimTime::at(300), n2)
        .unwrap();
    past.network_mut()
        .run_until(SimTime::at(100), 100_000)
        .unwrap();
    let beyond = RunFile::of("beyond", &past, &tests(), true).unwrap();
    assert_eq!(
        vec![Control::Crash(SimTime::at(60), n2)],
        super::super::run_file::executed(&beyond.controls)
    );
    assert!(beyond.matches(&beyond.replay().unwrap()));
    assert!(beyond.matches(&beyond.replay_at_their_ticks().unwrap()));

    // A lab file never ends with a control; one that does is not one of the laboratory's runs.
    let setup = lab_script::parse_header(
        "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0",
    )
    .unwrap();
    let mut session = LabSession::new(setup).unwrap();
    session.advance_to(SimTime::at(10)).unwrap();
    session
        .cluster_mut()
        .network_mut()
        .schedule_crash(SimTime::at(10), n1)
        .unwrap();
    let lab = RunFile::of_lab("lab-script", &session, &tests(), true).unwrap();
    assert!(refusal(lab.lab_script()).contains("otherwise than the laboratory does"));
}
