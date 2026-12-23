//! ADR-0046: the scenario file's reading and refusals, the classification of every invariant message template, and the
//! report's statuses. Whole runs are tested in `app::scenario_run_tests`.

use super::report::{classify, Rule, RULES, UNCLASSIFIED};
use super::*;
use crate::consensus::Raft;
use crate::network::TraceEvent;
use crate::target;

/// One example of each message template, as `consensus::invariants` words it, with the rule it must match.
const EXAMPLES: [(&str, &str); 40] = [
    ("second-leader", "t=40 n3: second leader in term 2 (first: n1)"),
    ("leader-without-majority", "t=40 n3: leader in term 2 with only 2 observed votes of 5"),
    ("term-decreased", "t=12 n2: term decreased from 3 to 2"),
    ("vote-changed", "t=12 n2: changed its term-3 vote from n1 to n4"),
    ("leadership-resumed", "t=81 n2: leads term 1 again after its leadership of that term ended"),
    ("pre-candidate-advanced", "t=9 n1: became a pre-candidate in term 4 after term 3"),
    ("transfer-to-itself", "t=50 n1: started a transfer to itself"),
    ("transfer-without-leading", "t=50 n1: started a transfer to n2 in term 3 without leading it"),
    ("transfer-outside-membership", "t=50 n1: started a transfer to n6, outside its membership [n1, n2, n3]"),
    ("append-while-transferring", "t=51 n1: appended entry 7 while transferring to n2"),
    ("apply-gap", "t=60 n4: applied index 9 but its next index was 8"),
    ("different-entry-applied", "t=60 n4: applied LogEntry[term=2, command=x=1] at index 5 where LogEntry[term=3, command=x=2] was applied before"),
    ("request-in-closed-session", "t=70 n2: executed request n7#4 at index 12 in session 3, which was not open"),
    ("request-executed-again", "t=70 n2: executed request n7#4 again at index 12"),
    ("request-out-of-order", "t=70 n2: executed request n7#5 at index 12 before the request it follows, n7#4"),
    ("request-ignored-unexecuted", "t=70 n2: ignored request n7#4 at index 12 without having executed it"),
    ("request-answered-expired", "t=70 n2: answered request n7#4 at index 12 as expired in open session 3"),
    ("registration-answered-expired", "t=70 n2: answered registration n7#1 at index 12 as expired"),
    ("registration-disagreement", "t=70 n2: opened a session for registration n7#1 at index 12 where the first node to apply it ignored it"),
    ("registration-ignored-without-session", "t=70 n2: ignored registration n7#1 at index 12 with no session it opened open"),
    ("session-expired-not-open", "t=70 n2: expired session 3, which was not open"),
    ("session-expired-out-of-order", "t=70 n2: expired session 3 before index 12 but its next index was 11"),
    ("sessions-expired-differently", "t=70 n2: expired sessions [3] before index 12 where [4] were expired before"),
    ("eviction-without-registration", "t=70 n2: evicted sessions [3] before index 12, which opens no session"),
    ("eviction-not-least-recent", "t=70 n2: evicted session 3 before index 12 while session 4 was less recently used"),
    ("session-opened-twice", "t=70 n2: opened session 12 for registration n7#1 while session 5, which it opened, was open"),
    ("snapshot-beyond-applied", "t=80 n1: took a snapshot at index 9 after applying through 8"),
    ("snapshot-differs-from-applied", "t=80 n1: installed a snapshot at index 9 of term 2 where an entry of term 3 was applied"),
    ("linearizable-read-stale", "t=90 n6: linearizable read of x at index 4 missed a write acknowledged at index 5 before it began"),
    ("read-missed-own-write", "t=90 n6: read of x at index 4 missed its own write at index 5, acknowledged before it sent the query"),
    ("read-went-back", "t=90 n6: read of x at index 4 went back from index 5, read before it sent the query"),
    ("read-wrong-value", "t=90 n6: read x=1 at index 4 where the log gives 2"),
    ("configuration-before-term-entry", "t=95 n1: appended configuration entry 6 in term 3 before applying an entry of that term"),
    ("configuration-before-previous-applied", "t=95 n1: appended configuration entry 8 having applied through 5, before its configuration entry 6"),
    ("configuration-invalid-step", "t=95 n1: appended configuration [n1, n4] at index 6, which may not follow [n1, n2, n3]"),
    ("logs-diverge", "logs of n1 and n2 have the same term at index 4 but different entries up to it"),
    ("applied-not-on-majority", "applied entry 3 LogEntry[term=1, command=x=1] is stored on only 2 of 5 logs"),
    ("applied-missing-from-leader", "applied entry 3 LogEntry[term=1, command=x=1] is missing from the log of n4, leader of term 3"),
    ("state-differs", "n2 applied through index 6 like n1 but holds the state AppliedState[values={x=2}] where n1 holds AppliedState[values={x=1}]"),
    ("halted", "t=30 n3: halted: its disk holds a vote for n2 in term 4 but its state says term 3"),
];

#[test]
fn every_rule_has_an_example_and_every_example_matches_exactly_its_rule() {
    for rule in &RULES {
        assert!(
            EXAMPLES.iter().any(|(id, _)| *id == rule.id),
            "no example for {}",
            rule.id
        );
        assert!(
            report::FAMILIES
                .iter()
                .any(|family| family.id == rule.family),
            "rule {} names an unknown family {}",
            rule.id,
            rule.family
        );
    }
    for (id, message) in EXAMPLES {
        let classified = classify(message);
        assert_eq!(classified.rule, id, "{message}");
        let rest = message
            .split_once(": ")
            .filter(|_| message.starts_with("t="))
            .map_or(message, |(_, rest)| rest);
        let matching: Vec<&Rule> = RULES.iter().filter(|rule| (rule.matches)(rest)).collect();
        assert_eq!(matching.len(), 1, "{message} matches {}", matching.len());
    }
}

#[test]
fn rule_ids_are_unique_and_every_family_has_a_rule() {
    let mut ids: Vec<&str> = RULES.iter().map(|rule| rule.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), RULES.len());
    for family in &FAMILIES {
        assert!(
            RULES.iter().any(|rule| rule.family == family.id),
            "{}",
            family.id
        );
    }
}

#[test]
fn the_prefix_gives_the_tick_and_node_and_a_message_without_it_has_neither() {
    let classified =
        classify("t=81 n2: leads term 1 again after its leadership of that term ended");
    assert_eq!(classified.tick, Some(81));
    assert_eq!(classified.node.as_deref(), Some("n2"));
    assert_eq!(classified.family, "one-leadership-per-term");
    let classified =
        classify("logs of n1 and n2 have the same term at index 4 but different entries up to it");
    assert_eq!((classified.tick, classified.node), (None, None));
    let classified = classify("halted: t=3 is not a prefix here");
    assert_eq!((classified.tick, classified.rule), (None, "halted"));
}

#[test]
fn an_unknown_message_is_unclassified_and_fails_the_report() {
    let classified = classify("t=5 n1: something no rule knows");
    assert_eq!(
        (classified.rule, classified.family),
        (UNCLASSIFIED, UNCLASSIFIED)
    );
    let trace: Vec<TraceEvent<Raft>> = Vec::new();
    let report = InvariantReport::of(
        "x",
        "raft",
        "raft",
        1,
        "d",
        &trace,
        &["t=5 n1: something no rule knows".to_string()],
    );
    assert_eq!(report.verdict(), "fail");
    let last = report.checks.last().unwrap();
    assert_eq!((last.id, last.status()), (UNCLASSIFIED, "fail"));
    assert_eq!(report.checks.len(), FAMILIES.len() + 1);
}

#[test]
fn with_nothing_to_examine_every_check_is_not_exercised_and_the_verdict_still_passes() {
    let trace: Vec<TraceEvent<Raft>> = Vec::new();
    let report = InvariantReport::of("x", "raft", "raft", 1, "d", &trace, &[]);
    assert_eq!(report.verdict(), "pass");
    assert_eq!(report.checks.len(), FAMILIES.len());
    assert!(report.checks.iter().all(|c| c.status() == "not_exercised"));
    let json = report.to_json();
    assert_eq!(
        json.get("schema").and_then(|s| s.as_str()),
        Some("chronos-invariants/1")
    );
    assert_eq!(
        json.get("evidence_class").and_then(|s| s.as_str()),
        Some(EVIDENCE_CLASS)
    );
    assert_eq!(
        json.get("summary")
            .and_then(|s| s.get("not_exercised"))
            .and_then(|n| n.as_int()),
        Some(FAMILIES.len() as i128)
    );
}

#[test]
fn kinds_are_the_type_name_before_the_first_bracket_or_space() {
    assert_eq!(kind_of("AppendEntries[term=1]"), "AppendEntries");
    assert_eq!(kind_of("election"), "election");
    assert_eq!(kind_of("a b"), "a");
    assert_eq!(kind_of(""), "");
}

const GOOD: &str = r#"{"schema":"chronos-scenario/1","name":"prevote-lossy","model":"raft","scenario":"raft-prevote","seed":7,"conditions":{"jitter":2,"loss":50,"drift":3},"cluster":"nodes=5 timeout=20-40 heartbeat=12","description":"PreVote under loss"}"#;

#[test]
fn a_scenario_file_stands_for_a_one_run_plan() {
    let file = ScenarioFile::parse(GOOD).unwrap();
    assert_eq!(
        file.plan_text,
        "# chronos-experiment/1 name=prevote-lossy\nscenario raft-prevote\ncluster nodes=5 timeout=20-40 heartbeat=12\n\
         seeds 7\nconditions jitter=2 loss=50 drift=3\n"
    );
    assert_eq!(file.plan.runs().len(), 1);
    assert_eq!(file.description.as_deref(), Some("PreVote under loss"));
    let minimal = ScenarioFile::parse(
        r#"{"schema":"chronos-scenario/1","name":"a","model":"raft","scenario":"raft","seed":0,"conditions":{"jitter":0,"loss":0},"cluster":null}"#,
    )
    .unwrap();
    assert_eq!(
        minimal.plan_text,
        "# chronos-experiment/1 name=a\nscenario raft\nseeds 0\nconditions jitter=0 loss=0\n"
    );
    assert_eq!(
        minimal.resolved().compact(),
        r#"{"name":"a","model":"raft","scenario":"raft","seed":0,"conditions":{"jitter":0,"loss":0},"cluster":null}"#
    );
}

fn refused(text: &str) -> String {
    match target::ALL.of_scenario(text).and_then(|t| t.check(text)) {
        Ok(()) => panic!("accepted {text}"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn a_scenario_file_refuses_anything_else() {
    let with = |from: &str, to: &str| GOOD.replace(from, to);
    let cases = [
        (
            with(r#""description":"PreVote under loss""#, r#""faults":[]"#),
            "Unknown key faults",
        ),
        (
            with("chronos-scenario/1", "chronos-scenario/2"),
            "Expected the schema chronos-scenario/1",
        ),
        (
            with(r#""model":"raft""#, r#""model":"paxos""#),
            "Unknown model paxos; this build knows raft, computemesh-1.2.1, computemesh-1.3.0-rc.3",
        ),
        (with(r#""seed":7"#, r#""seed":-7"#), "must not be negative"),
        (
            with(r#""seed":7"#, r#""seed":"7""#),
            "seed must be an integer",
        ),
        (
            with(r#","drift":3"#, r#","drift":3,"bandwidth":2"#),
            "Unknown condition bandwidth",
        ),
        (with(r#""jitter":2,"#, ""), "Missing the key jitter"),
        (
            with(r#""name":"prevote-lossy""#, r#""name":"Prevote""#),
            "A plan name is lowercase words",
        ),
        (
            with(r#""name":"prevote-lossy""#, r#""name":"a b""#),
            "name must be one word",
        ),
        (with("heartbeat=12", "heartbeat=0"), "heartbeat"),
        (with(r#""seed":7"#, r#""seed":7,"seed":8"#), "repeats"),
        ("[]".to_string(), "one JSON object"),
        (
            with(
                r#""cluster":"nodes=5 timeout=20-40 heartbeat=12""#,
                r#""cluster":3"#,
            ),
            "cluster must be text or null",
        ),
    ];
    for (text, expected) in cases {
        let message = refused(&text);
        assert!(
            message.to_lowercase().contains(&expected.to_lowercase()),
            "{expected:?} not in {message:?}"
        );
    }
}

#[test]
fn a_scenario_file_is_read_by_its_model_reader() {
    let target_of = |text: &str| target::ALL.of_scenario(text).unwrap().name();
    assert_eq!(target_of(GOOD), "raft");
    let mesh = r#"{"schema":"chronos-scenario/1","name":"mesh","model":"computemesh-1.2.1","scenario":"x","seed":1,"conditions":{"jitter":0,"loss":0},"workload":[{"at":5,"submit":{"tasks":2}}]}"#;
    assert_eq!(target_of(mesh), "computemesh");
    target::ALL.of_scenario(mesh).unwrap().check(mesh).unwrap();
    let message =
        ScenarioFile::parse(&GOOD.replace(r#""model":"raft""#, r#""model":"computemesh-1.2.1""#))
            .unwrap_err()
            .to_string();
    assert!(message.contains("has its own reader"), "{message}");
    let as_raft = refused(&mesh.replace(
        r#""workload":[{"at":5,"submit":{"tasks":2}}]"#,
        r#""cluster":"nodes=5""#,
    ));
    assert!(as_raft.contains("cluster must be an object"), "{as_raft}");
}
