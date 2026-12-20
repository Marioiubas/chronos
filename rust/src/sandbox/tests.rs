use super::check::{violations, Kind, PROPERTIES};
use super::explore::{
    counterexample_json, explore_small_scope, replay, small_budgets, summary_json, Exploration,
};
use super::model::{Budget, Config, Fix, Platform};
use super::scenario::{all, predict, prediction_json};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The four standard explorations, computed once for the whole test binary.
fn standard() -> &'static Vec<Exploration> {
    static RUNS: OnceLock<Vec<Exploration>> = OnceLock::new();
    RUNS.get_or_init(|| Config::all().into_iter().map(explore_small_scope).collect())
}

fn found(x: &Exploration) -> BTreeSet<&'static str> {
    x.counterexamples.keys().map(|p| p.id).collect()
}

fn run(config: Config) -> &'static Exploration {
    standard()
        .iter()
        .find(|x| x.config == config)
        .expect("a standard configuration")
}

const MAC_PIN: Config = Config {
    platform: Platform::Macos,
    fixes: 0,
};
const LINUX_PIN: Config = Config {
    platform: Platform::Linux,
    fixes: 0,
};
const MAC_FIXED: Config = Config {
    platform: Platform::Macos,
    fixes: Config::ALL_FIXES,
};
const LINUX_FIXED: Config = Config {
    platform: Platform::Linux,
    fixes: Config::ALL_FIXES,
};

const HYPOTHESES: [&str; 3] = [
    "H1-revoked-attempt-never-runs-again",
    "H2-launch-under-revocation-is-caught",
    "H3-one-attempt-at-a-time",
];

#[test]
fn small_scope_covers_every_budget_of_up_to_three_actors() {
    // 1 + 5 + 10 + 10 subsets of five actors.
    assert_eq!(small_budgets().len(), 26);
}

#[test]
fn the_pinned_semantics_violate_the_expected_invariants() {
    let mac: Vec<&str> = found(run(MAC_PIN)).into_iter().collect();
    assert_eq!(
        mac,
        [
            "A1-no-grant-after-revocation",
            "A2-no-grant-row-without-grant",
            "H1-revoked-attempt-never-runs-again",
            "H2-launch-under-revocation-is-caught",
            "H3-one-attempt-at-a-time",
            "L2-no-success-after-revocation",
            "L3-nothing-runs-after-result",
            "L4-no-orphan-beside-a-session",
        ]
    );
    // Linux's parent-death signal ends the sandbox with the daemon: no orphans there.
    let linux: Vec<&str> = found(run(LINUX_PIN)).into_iter().collect();
    assert_eq!(
        linux,
        [
            "A1-no-grant-after-revocation",
            "A2-no-grant-row-without-grant",
            "H1-revoked-attempt-never-runs-again",
            "H2-launch-under-revocation-is-caught",
            "H3-one-attempt-at-a-time",
            "L2-no-success-after-revocation",
        ]
    );
}

#[test]
fn with_every_fix_only_the_documented_hypotheses_fail() {
    for c in [MAC_FIXED, LINUX_FIXED] {
        let f: Vec<&str> = found(run(c)).into_iter().collect();
        assert_eq!(f, HYPOTHESES, "{}", c.name());
    }
}

#[test]
fn every_fix_is_needed_on_macos() {
    // Removing any one fix brings back the invariant it exists for.
    for (fix, needed) in [
        (Fix::CliSweep, "L3-nothing-runs-after-result"),
        (Fix::StartSweep, "L4-no-orphan-beside-a-session"),
        (Fix::ResultRecheck, "L2-no-success-after-revocation"),
        (Fix::AtomicGrant, "A1-no-grant-after-revocation"),
        (Fix::AtomicGrant, "A2-no-grant-row-without-grant"),
    ] {
        let x = explore_small_scope(MAC_FIXED.without(fix));
        assert!(
            found(&x).contains(needed),
            "without {} the model should violate {needed}",
            fix.name()
        );
    }
}

#[test]
fn the_sweeps_are_not_needed_where_the_sandbox_dies_with_its_parent() {
    let x = explore_small_scope(LINUX_FIXED.without(Fix::CliSweep).without(Fix::StartSweep));
    let f: Vec<&str> = found(&x).into_iter().collect();
    assert_eq!(f, HYPOTHESES);
}

#[test]
fn counterexamples_replay_and_are_minimal() {
    for x in standard() {
        for (p, path) in &x.counterexamples {
            let end = replay(x.config, Budget::DEFAULT, path).expect("replays");
            assert!(violations(&end).contains(p), "{} {}", x.config.name(), p.id);
            // Breadth first: no shorter prefix already violates it.
            let before =
                replay(x.config, Budget::DEFAULT, &path[..path.len() - 1]).expect("prefix replays");
            assert!(
                !violations(&before).contains(p),
                "{} {} is not minimal",
                x.config.name(),
                p.id
            );
        }
    }
}

#[test]
fn exploration_is_deterministic() {
    let again = explore_small_scope(MAC_PIN);
    assert_eq!(again.states, run(MAC_PIN).states);
    assert_eq!(again.counterexamples, run(MAC_PIN).counterexamples);
}

#[test]
fn every_scenario_runs_where_its_steps_exist() {
    // A step the fixes remove (applying a grant separately from its row) leaves that scenario not applicable.
    for s in all() {
        for c in Config::all() {
            match predict(c, &s) {
                Ok(_) => {}
                Err(e) => assert!(c.fixes != 0 && e.contains("approval:grant-apply"), "{e}"),
            }
        }
    }
}

#[test]
fn the_crash_scenario_predicts_an_orphan_on_the_pinned_macos_only() {
    let s = all()
        .into_iter()
        .find(|s| s.name == "daemon-crash-while-running")
        .unwrap();
    assert!(predict(MAC_PIN, &s).unwrap().ran_after_result);
    for c in [LINUX_PIN, MAC_FIXED, LINUX_FIXED] {
        assert!(!predict(c, &s).unwrap().ran_after_result, "{}", c.name());
    }
}

#[test]
fn a_crash_of_daemon_and_cli_leaves_an_orphan_only_until_a_daemon_starts() {
    let s = all()
        .into_iter()
        .find(|s| s.name == "daemon-and-cli-crash-then-next-attempt")
        .unwrap();
    let pin = predict(MAC_PIN, &s).unwrap();
    assert_eq!((pin.max_live, pin.live_at_end), (2, 2));
    assert!(pin.violated.contains(&"L4-no-orphan-beside-a-session"));
    for c in [LINUX_PIN, MAC_FIXED, LINUX_FIXED] {
        let p = predict(c, &s).unwrap();
        assert_eq!((p.max_live, p.live_at_end), (1, 1), "{}", c.name());
        assert!(p.violated.is_empty(), "{}", c.name());
    }
}

#[test]
fn properties_are_named_by_their_kind() {
    for p in PROPERTIES {
        let prefix = if p.kind == Kind::Hypothesis {
            "H"
        } else {
            "LA"
        };
        assert!(prefix.contains(&p.id[..1]), "{}", p.id);
    }
}

/// The committed fixtures under `rust/sandbox/` are exactly what the model produces. With
/// `CHRONOS_SANDBOX_WRITE` set, the test writes them instead (then commit the result).
#[test]
fn committed_fixtures_match_the_model() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sandbox");
    let mut files: Vec<(PathBuf, String)> = vec![(
        root.join("exploration.json"),
        summary_json(standard()).pretty(),
    )];
    for x in standard() {
        for (p, path) in &x.counterexamples {
            let name = format!("{}--{}.json", x.config.name(), p.id);
            files.push((
                root.join("counterexamples").join(name),
                counterexample_json(x.config, p, path).pretty(),
            ));
        }
    }
    for s in all() {
        files.push((
            root.join("predictions").join(format!("{}.json", s.name)),
            prediction_json(&s).pretty(),
        ));
    }
    if std::env::var_os("CHRONOS_SANDBOX_WRITE").is_some() {
        for dir in ["counterexamples", "predictions"] {
            let d = root.join(dir);
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
        }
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
    for dir in ["counterexamples", "predictions"] {
        let on_disk = std::fs::read_dir(root.join(dir)).unwrap().count();
        let expected = files
            .iter()
            .filter(|(p, _)| p.parent().unwrap().ends_with(dir))
            .count();
        assert_eq!(
            on_disk, expected,
            "{dir} holds files the model no longer produces"
        );
    }
}
