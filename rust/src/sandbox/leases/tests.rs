use super::check::{flagged, Kind, PROPERTIES};
use super::explore::{counterexample_json, explore, replay, summary_json, Exploration};
use super::model::{Config, Event, Policy, Receiver, SKEW_BOUND};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The five standard explorations, computed once for the whole test binary.
fn standard() -> &'static Vec<Exploration> {
    static RUNS: OnceLock<Vec<Exploration>> = OnceLock::new();
    RUNS.get_or_init(|| Config::standard().into_iter().map(explore).collect())
}

fn run(name: &str) -> &'static Exploration {
    standard()
        .iter()
        .find(|x| x.config.name() == name)
        .expect("a standard configuration")
}

fn violated(x: &Exploration) -> Vec<&'static str> {
    x.counterexamples().map(|(p, _)| p.id).collect()
}

fn reached(x: &Exploration) -> BTreeSet<&'static str> {
    x.paths.keys().map(|p| p.id).collect()
}

const X1: &str = "X1-one-attempt-across-hosts";
const P1: &str = "P1-one-attempt-per-host";
const E1: &str = "E1-no-stale-effect-accepted";

fn labels(path: &[Event]) -> Vec<String> {
    path.iter().map(|e| e.label()).collect()
}

#[test]
fn the_standard_configurations_are_the_documented_five() {
    let names: Vec<String> = Config::standard().iter().map(|c| c.name()).collect();
    assert_eq!(
        names,
        [
            "rule",
            "rule+fenced-receiver",
            "early-reassign",
            "rule+skew-beyond-bound",
            "rule+fences-only",
        ]
    );
}

#[test]
fn each_configuration_violates_exactly_the_expected_invariants() {
    for (name, expected) in [
        ("rule", vec![E1]),
        ("rule+fenced-receiver", vec![]),
        ("early-reassign", vec![X1, E1]),
        ("rule+skew-beyond-bound", vec![X1, E1]),
        ("rule+fences-only", vec![X1, E1]),
    ] {
        let mut want = expected.clone();
        want.sort_unstable();
        assert_eq!(violated(run(name)), want, "{name}");
    }
}

#[test]
fn under_the_rule_one_attempt_runs_across_hosts_and_the_model_is_not_vacuous() {
    for name in ["rule", "rule+fenced-receiver"] {
        let r = reached(run(name));
        assert!(!r.contains(X1) && !r.contains(P1), "{name}");
        // The reassigned attempt runs, renewals extend leases, and a partitioned host ends its attempt on lapse:
        // the invariant holds with all three happening, not because none can.
        for w in [
            "W1-reassigned-attempt-runs",
            "W2-renewal-extends-a-lease",
            "W3-partitioned-attempt-ends-on-lapse",
        ] {
            assert!(r.contains(w), "{name} never reaches {w}");
        }
    }
}

#[test]
fn each_ingredient_of_the_rule_is_needed() {
    // Drop one margin, let the real skew exceed the assumed bound, or stop hosts ending lapsed attempts:
    // each brings back two attempts running at once.
    let r = Config::RULE;
    for c in [
        Config {
            policy: Policy::NoSkewMargin,
            ..r
        },
        Config {
            policy: Policy::NoTeardownMargin,
            ..r
        },
        Config {
            policy: Policy::AtExpiry,
            ..r
        },
        Config {
            actual_skew: SKEW_BOUND + 1,
            ..r
        },
        Config {
            host_lapse: false,
            ..r
        },
    ] {
        assert!(
            reached(&explore(c)).contains(X1),
            "{} should violate X1",
            c.name()
        );
    }
}

#[test]
fn the_fences_only_counterexample_is_the_partition_hazard() {
    // The scheduler loses the host, waits out lease + skew + teardown, and reassigns; the host never ends its
    // attempt, so the same workload runs on two machines.
    let x = run("rule+fences-only");
    let (_, path) = x.counterexamples().find(|(p, _)| p.id == X1).unwrap();
    let l = labels(path);
    assert!(l.contains(&"partition:h1".to_string()), "{l:?}");
    assert!(l.contains(&"reassign:h2".to_string()), "{l:?}");
    assert!(!l.iter().any(|e| e.starts_with("lapse")), "{l:?}");
    let end = replay(x.config, path).unwrap().pop().unwrap();
    let hosts: BTreeSet<u8> = end
        .procs
        .iter()
        .filter(|p| p.alive())
        .map(|p| p.host)
        .collect();
    assert_eq!(hosts.len(), 2);
}

#[test]
fn a_lease_alone_lets_an_effect_sent_before_lapse_land_after_reassignment() {
    let x = run("rule");
    let (_, path) = x.counterexamples().find(|(p, _)| p.id == E1).unwrap();
    let l = labels(path);
    let at = |prefix: &str| l.iter().position(|e| e.starts_with(prefix)).unwrap();
    assert!(at("effect:h1:f1") < at("lapse:h1:f1"), "{l:?}");
    assert!(at("lapse:h1:f1") < at("reassign:h2"), "{l:?}");
    assert!(at("reassign:h2") < at("land:f1"), "{l:?}");
}

#[test]
fn a_receiver_that_checks_fences_refuses_stale_effects_whatever_the_scheduler_does() {
    let mut configs: Vec<Config> = Config::standard().to_vec();
    configs.push(Config {
        host_lapse: false,
        host_fences: false,
        ..Config::RULE
    });
    for c in configs {
        let c = Config {
            receiver: Receiver::FenceChecked,
            ..c
        };
        let r = reached(&explore(c));
        assert!(!r.contains(E1), "{}", c.name());
        assert!(r.contains("W4-stale-effect-refused"), "{}", c.name());
    }
}

#[test]
fn per_host_fences_matter_where_leases_do_not_end_attempts() {
    // Without lapse and without fences, a workload handed back to its first host runs twice there.
    let none = explore(Config {
        host_lapse: false,
        host_fences: false,
        ..Config::RULE
    });
    assert!(reached(&none).contains(P1));
    assert!(!reached(run("rule+fences-only")).contains(P1));
    // With leases and the rule, the model needs no per-host fence for either exclusion property.
    let no_fences = explore(Config {
        host_fences: false,
        ..Config::RULE
    });
    let r = reached(&no_fences);
    assert!(!r.contains(P1) && !r.contains(X1));
}

#[test]
fn counterexamples_replay_and_are_minimal() {
    for x in standard() {
        for (p, path) in &x.paths {
            let states = replay(x.config, path).expect("replays");
            assert!(
                flagged(states.last().unwrap()).contains(p),
                "{} {}",
                x.config.name(),
                p.id
            );
            let before = &states[states.len() - 2];
            assert!(
                !flagged(before).contains(p),
                "{} {} is not minimal",
                x.config.name(),
                p.id
            );
        }
    }
}

#[test]
fn exploration_is_deterministic() {
    let again = explore(Config::RULE);
    assert_eq!(again.states, run("rule").states);
    assert_eq!(again.paths, run("rule").paths);
}

#[test]
fn properties_are_named_by_their_kind() {
    for p in PROPERTIES {
        let prefixes = if p.kind == Kind::Witness { "W" } else { "XPE" };
        assert!(prefixes.contains(&p.id[..1]), "{}", p.id);
    }
}

/// The committed fixtures under `rust/sandbox/leases/` are exactly what the model produces. With
/// `CHRONOS_SANDBOX_WRITE` set, the test writes them instead (then commit the result).
#[test]
fn committed_lease_fixtures_match_the_model() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("sandbox")
        .join("leases");
    let dir = root.join("counterexamples");
    let mut files: Vec<(PathBuf, String)> = vec![(
        root.join("exploration.json"),
        summary_json(standard()).pretty(),
    )];
    for x in standard() {
        for (p, path) in x.counterexamples() {
            let name = format!("{}--{}.json", x.config.name(), p.id);
            files.push((
                dir.join(name),
                counterexample_json(x.config, p, path).pretty(),
            ));
        }
    }
    if std::env::var_os("CHRONOS_SANDBOX_WRITE").is_some() {
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (path, text) in &files {
            std::fs::write(path, format!("{text}\n")).unwrap();
        }
        return;
    }
    for (path, text) in &files {
        let committed = std::fs::read_to_string(path)
            .unwrap_or_else(|_| panic!("missing fixture {}", path.display()));
        assert_eq!(
            committed,
            format!("{text}\n"),
            "{} is stale; rerun with CHRONOS_SANDBOX_WRITE=1",
            path.display()
        );
    }
    let on_disk = std::fs::read_dir(&dir).unwrap().count();
    assert_eq!(
        on_disk,
        files.len() - 1,
        "counterexamples holds files the model no longer produces"
    );
}
