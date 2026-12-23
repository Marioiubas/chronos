//! ADR-0063 U4: the 14 scenario pairs of EXP-0064. Each pair is one run written twice, once for the rc.3 reading and once
//! for rc.4's. The two models were compared on them before the merge; these tests keep the comparison for the merged
//! model. `tests/baseline.rs` keeps each version's outputs unchanged, and this file keeps two versions alike where
//! only the way `restarts` counts may differ.

use chronos::computemesh::outcome::outcome;
use chronos::computemesh::scenario::{run, CmRun, CmScenario};
use chronos::computemesh::{ComputeMesh, Note, Version};
use chronos::core::NodeId;
use chronos::differential::ModelRun;
use chronos::evidence::json::Json;
use chronos::network::TraceEvent;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The seeds of EXP-0064's sweep: `seed`, `seed + 1`, ...
const SEEDS: i64 = 20;
/// The one pair where rc.4 misses a stop too: the coordinator died before the start was on disk (CM13-04).
const START_NOT_ON_DISK: &str = "b-service-coordinator-kill-before-commit";

fn data() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../docs/06-experiments/data/exp-0064")
}

/// The recorded rows both models can express, by name: starts and `restarts` under rc.3 and rc.4.
fn recorded() -> BTreeMap<String, [String; 4]> {
    let text = std::fs::read_to_string(data().join("services-compared.tsv")).unwrap();
    text.lines()
        .skip(1)
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|f| f[8] == "-")
        .map(|f| (f[0].into(), [2, 3, 4, 5].map(|i| f[i].to_string())))
        .collect()
}

fn read(name: &str, side: &str) -> Json {
    let path = data().join("inputs").join(format!("{name}.{side}.json"));
    Json::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// What a file asks for, whatever its version: the fields but `model`, with rc.4's `exit` workload entries written as
/// rc.3's `replica-exit` faults, in a fixed order.
fn request(file: &Json) -> Vec<(String, String)> {
    let Json::Object(fields) = file else {
        panic!("a scenario is an object")
    };
    let list = |key: &str| file.get(key).and_then(Json::as_array).unwrap_or(&[]);
    let (exits, workload): (Vec<&Json>, Vec<&Json>) = list("workload")
        .iter()
        .partition(|e| e.get("exit").is_some());
    let mut faults: Vec<String> = list("faults").iter().map(Json::compact).collect();
    faults.extend(exits.iter().map(|e| {
        let exit = e.get("exit").unwrap();
        Json::object([
            ("at", e.get("at").unwrap().clone()),
            ("kind", Json::str("replica-exit")),
            ("job", exit.get("job").unwrap().clone()),
            ("slot", exit.get("slot").unwrap().clone()),
        ])
        .compact()
    }));
    faults.sort();
    let mut request: Vec<(String, String)> = fields
        .iter()
        .filter(|(k, _)| !["model", "workload", "faults"].contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.compact()))
        .collect();
    request.sort();
    let workload: Vec<String> = workload.iter().map(|e| e.compact()).collect();
    request.push(("workload".into(), workload.join("\n")));
    request.push(("faults".into(), faults.join("\n")));
    request
}

/// A replica's start: tick, node, job, slot, lease.
type Start = (u64, NodeId, u64, usize, u64);

struct Seen {
    starts: Vec<Start>,
    run: ModelRun,
}

impl Seen {
    fn of(run: &CmRun) -> Seen {
        let trace: &[TraceEvent<ComputeMesh>] = run.network.trace();
        let starts = trace
            .iter()
            .filter_map(|e| match e {
                TraceEvent::Observed(
                    t,
                    node,
                    Note::ReplicaStarted {
                        job, slot, lease, ..
                    },
                ) => Some((t.ticks(), *node, *job, *slot, *lease)),
                _ => None,
            })
            .collect();
        Seen {
            starts,
            run: ModelRun::of(&run.report, outcome(trace)),
        }
    }

    fn measured(&self, name: &str) -> i128 {
        let found = self.run.measurements.iter().find(|(n, _)| n == name);
        found.unwrap_or_else(|| panic!("no {name}")).1
    }
}

/// The pair's runs, one per seed: rc.3 (model revision 2) and rc.4.
fn runs(name: &str) -> Vec<(Seen, Seen)> {
    let (mut a, mut b) = (
        CmScenario::from_json(&read(name, "a")).unwrap(),
        CmScenario::from_json(&read(name, "b")).unwrap(),
    );
    assert_eq!(
        (Version::V1_3_0Rc3M2, Version::V1_3_0Rc4),
        (a.version, b.version)
    );
    let first = a.seed;
    (first..first + SEEDS)
        .map(|seed| {
            (a.seed, b.seed) = (seed, seed);
            (Seen::of(&run(&a).unwrap()), Seen::of(&run(&b).unwrap()))
        })
        .collect()
}

/// `N`, or `MIN..MAX`, as the recorded table writes a sweep.
fn range(values: impl Iterator<Item = i128> + Clone) -> String {
    let (min, max) = (values.clone().min().unwrap(), values.max().unwrap());
    if min == max {
        min.to_string()
    } else {
        format!("{min}..{max}")
    }
}

/// The inputs are the 14 recorded pairs, and the two files of a pair ask for the same run.
#[test]
fn each_pair_is_one_run_written_twice() {
    let recorded = recorded();
    assert_eq!(14, recorded.len());
    let mut files: Vec<String> = std::fs::read_dir(data().join("inputs"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    let mut expected: Vec<String> = recorded
        .keys()
        .flat_map(|n| ["a", "b"].map(|side| format!("{n}.{side}.json")))
        .collect();
    expected.sort();
    assert_eq!(expected, files);
    for name in recorded.keys() {
        assert_eq!(
            request(&read(name, "a")),
            request(&read(name, "b")),
            "{name}"
        );
    }
}

/// Under both versions, every seed starts the same replicas at the same ticks on the same nodes with the same leases,
/// ends the same way, and gives every measurement and check that both versions have the same value.
#[test]
fn both_versions_run_each_pair_alike() {
    for name in recorded().keys() {
        for (i, (rc3, rc4)) in runs(name).iter().enumerate() {
            let at = format!("{name}, sweep run {i}");
            assert_eq!(rc3.starts, rc4.starts, "{at}");
            assert_eq!(rc3.run.outcome, rc4.run.outcome, "{at}");
            let mut shared = 0;
            for (measurement, value) in &rc3.run.measurements {
                if let Some((_, other)) = rc4.run.measurements.iter().find(|m| m.0 == *measurement)
                {
                    assert_eq!(value, other, "{at}: {measurement}");
                    shared += 1;
                }
            }
            assert_eq!(9, shared, "{at}: shared measurements");
            let mut shared = 0;
            for check in &rc3.run.checks {
                if let Some(other) = rc4.run.checks.iter().find(|c| c.0 == check.0) {
                    assert_eq!(check, other, "{at}");
                    shared += 1;
                }
            }
            assert_eq!(15, shared, "{at}: shared checks");
        }
    }
}

/// The one difference, in every seed: rc.4's `restarts` is rc.3's plus the replicas lost with a worker or stopped by a
/// coordinator restart. Where the start was not on disk yet, rc.4 does not know of it and counts nothing.
#[test]
fn restarts_differ_only_by_the_losses_rc4_counts() {
    let mut differing = 0;
    for (name, recorded) in recorded() {
        let runs = runs(&name);
        for (i, (rc3, rc4)) in runs.iter().enumerate() {
            let stopped =
                rc3.measured("replica_losses") + rc3.measured("replicas_stopped_by_restarts");
            let unknown = if name == START_NOT_ON_DISK { 1 } else { 0 };
            assert_eq!(
                rc3.measured("reported_restarts") + stopped - unknown,
                rc4.measured("service_restarts"),
                "{name}, sweep run {i}"
            );
        }
        let table = [
            range(runs.iter().map(|r| r.0.starts.len() as i128)),
            range(runs.iter().map(|r| r.1.starts.len() as i128)),
            range(runs.iter().map(|r| r.0.measured("reported_restarts"))),
            range(runs.iter().map(|r| r.1.measured("service_restarts"))),
        ];
        assert_eq!(recorded, table, "{name}: the recorded row");
        differing += usize::from(table[2] != table[3]);
    }
    assert_eq!(7, differing);
}
