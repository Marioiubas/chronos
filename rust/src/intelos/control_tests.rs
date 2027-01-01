//! Negative controls for the control plane's checks (ADR-0076): each place in `check.rs` that reports a violation is
//! shown to report one. The traces and the changes to them are written by hand; the model did not produce them. They
//! show that a check speaks when its rule is broken, not that IntelligenceOS or its model can break the rule.

use super::check::check;
use super::ledger::{
    Deployed, Detail, Record, APPROVAL, CHRONOS, CODEPROOF, DECISION, DEPLOYMENT, EVALUATION,
    INTELOS, OUTCOME, REPORT, TRAINING,
};
use super::scenario::ControlScenario;
use super::{
    Answer, Binding, Change, Choice, Claim, Command, Config, Entry, Note, Project, Status, Step,
    Version,
};
use crate::core::{NodeId, SimTime};
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{HYPOTHESIS, INVARIANT};

/// Notes with their ticks.
type Trace = Vec<(u64, Note)>;

const PASS: Status = Status::Pass;
const FAIL: Status = Status::Fail;
const INCONCLUSIVE: Status = Status::Inconclusive;
const REPAIRED: Version = Version::Repaired;

/// Three models: `a`, `b`, and `f`, which was made from `a` and has pinned weights.
fn scenario(version: Version) -> ControlScenario {
    let text = format!(
        r#"{{"schema":"chronos-scenario/1","name":"control","model":"{}","scenario":"control","seed":1,
        "conditions":{{"jitter":0,"loss":0}},
        "cluster":{{"models":[{{"name":"a"}},{{"name":"b"}},{{"name":"f","weights":"w1","base":"a"}}],"max_age":1000}},
        "workload":[{{"at":1,"node":"n1","approve":{{}}}}],"faults":[]}}"#,
        version.model()
    );
    ControlScenario::from_json(&Json::parse(&text).unwrap()).unwrap()
}

fn config() -> Config {
    scenario(REPAIRED).config
}

/// The messages of the failed checks, each after the first part of the check's id.
fn said(version: Version, trace: &Trace) -> Vec<String> {
    let trace: Vec<_> = trace
        .iter()
        .map(|(at, note)| {
            TraceEvent::Observed(
                SimTime::new(*at as i64).unwrap(),
                NodeId::of(1),
                note.clone(),
            )
        })
        .collect();
    let checked = check(&trace, &scenario(version));
    let mut messages = Vec::new();
    for c in checked.checks {
        let id = c.id.split('-').next().unwrap();
        // `t=5 n1: ` comes before what the check says.
        let says = c
            .violations
            .iter()
            .map(|v| v.message.split_once(": ").unwrap().1);
        messages.extend(says.map(|m| format!("{id} {m}")));
    }
    messages
}

/// The trace breaks exactly these rules.
fn breaks(trace: &Trace, words: &[&str]) {
    assert_eq!(said(REPAIRED, trace), words);
}

fn record(
    seq: u64,
    kind: &'static str,
    subject: &str,
    status: Option<Status>,
    detail: Detail,
) -> Record {
    Record {
        seq,
        after: seq - 1,
        at: seq as i64 * 10,
        source: INTELOS.into(),
        subject: subject.into(),
        kind,
        status,
        payload: seq.to_string(),
        claim: Claim::No,
        binding: Binding::Nothing,
        commit: 1,
        detail,
    }
}

fn evaluation(seq: u64, model: &str, status: Status) -> Record {
    let weights = (model == "f").then(|| "w1".to_string());
    let detail = Detail::Evaluation {
        weights,
        data: Some(1),
        part: false,
    };
    record(seq, EVALUATION, &format!("t/{model}"), Some(status), detail)
}

fn training(seq: u64, weights: &str, status: Status, warned: bool) -> Record {
    let weights = weights.into();
    record(
        seq,
        TRAINING,
        "t/f",
        Some(status),
        Detail::Training { weights, warned },
    )
}

fn deployed(model: &str, evaluation: u64) -> Deployed {
    Deployed {
        model: model.into(),
        evaluation: Some(evaluation),
        previous: None,
        rollback_of: None,
        training: None,
        against: None,
    }
}

fn deployment(seq: u64, d: Deployed) -> Record {
    record(seq, DEPLOYMENT, "x", None, Detail::Deployment(d))
}

fn report(seq: u64, id: &str, status: Status) -> Record {
    Record {
        source: CODEPROOF.into(),
        payload: id.into(),
        ..record(seq, REPORT, "app", Some(status), Detail::Evidence)
    }
}

fn approval(seq: u64) -> Record {
    record(seq, APPROVAL, "policy", None, Detail::Approval(config()))
}

fn read(status: Status) -> Command {
    Command::Read {
        subject: "app".into(),
        report: "r1".into(),
        commit: 1,
        result: status,
    }
}

fn evaluate(model: &str) -> Command {
    Command::Evaluate {
        model: model.into(),
        result: PASS,
        part: false,
    }
}

fn deploy(model: &str) -> Command {
    Command::Deploy {
        alias: "x".into(),
        model: model.into(),
        waive: false,
        api: false,
    }
}

fn rollback(saw: Option<u64>, names: bool) -> Command {
    Command::Rollback {
        alias: "x".into(),
        saw,
        names,
        api: false,
    }
}

fn gate(requires: &[&str]) -> Command {
    Command::Gate {
        requires: requires.iter().map(|r| r.to_string()).collect(),
    }
}

/// Everything that a program notes before it decides, at the tick `at`; it has read up to `newest`.
fn sees(at: u64, command: u64, line: Command, newest: u64) -> Trace {
    let step = |step| {
        (
            at,
            Note::Read {
                command,
                step,
                newest,
            },
        )
    };
    vec![
        (at, Note::Started { command, line }),
        (
            at,
            Note::Configured {
                command,
                config: config(),
            },
        ),
        (at, Note::Checked { command, data: 1 }),
        step(Step::ReadEvaluations),
        step(Step::CheckInputs),
    ]
}

fn says(at: u64, command: u64, answer: Answer, code: i64) -> (u64, Note) {
    (
        at,
        Note::Said {
            command,
            answer,
            code,
        },
    )
}

fn appended(at: u64, command: u64, record: Record) -> (u64, Note) {
    (at, Note::Appended { command, record })
}

/// A program that records this and says so, at the tick at which the record says that it was made.
fn records(command: u64, line: Command, r: Record) -> Trace {
    let at = r.at as u64;
    let status = r.status;
    let mut trace = sees(at, command, line, r.seq - 1);
    let code = match status {
        Some(FAIL) => 1,
        Some(INCONCLUSIVE) => 3,
        _ => 0,
    };
    let answer = Answer::Recorded(r.seq, status);
    trace.extend([appended(at, command, r), says(at, command, answer, code)]);
    trace
}

fn all(parts: impl IntoIterator<Item = Trace>) -> Trace {
    parts.into_iter().flatten().collect()
}

/// An approved policy, and an evaluation of each model. The next record is the fifth.
fn ready() -> Trace {
    all([
        records(1, Command::Approve, approval(1)),
        records(2, evaluate("a"), evaluation(2, "a", PASS)),
        records(3, evaluate("b"), evaluation(3, "b", PASS)),
        records(4, evaluate("f"), evaluation(4, "f", PASS)),
    ])
}

/// The same with another record in the place of the second.
fn ready_with(second: Record) -> Trace {
    let mut trace = ready();
    for (_, note) in &mut trace {
        match note {
            Note::Appended { record, .. } if record.seq == 2 => *record = second.clone(),
            Note::Said {
                command: 2,
                answer,
                code,
            } => {
                *answer = Answer::Recorded(2, second.status);
                *code = i64::from(second.status == Some(FAIL));
            }
            _ => {}
        }
    }
    trace
}

fn then(mut trace: Trace, more: Trace) -> Trace {
    trace.extend(more);
    trace
}

fn a_is_deployed() -> Trace {
    records(5, deploy("a"), deployment(5, deployed("a", 2)))
}

/// `b` replaces `a`.
fn b_follows() -> Trace {
    let d = Deployed {
        previous: Some(("a".into(), 5)),
        ..deployed("b", 3)
    };
    records(6, deploy("b"), deployment(6, d))
}

fn back_to_a(saw: Option<u64>, names: bool, undoes: u64) -> Trace {
    let d = Deployed {
        previous: Some(("b".into(), 6)),
        rollback_of: Some(undoes),
        ..deployed("a", 2)
    };
    records(7, rollback(saw, names), deployment(7, d))
}

#[test]
fn a_good_history_breaks_nothing() {
    let first = then(ready(), a_is_deployed());
    for (saw, names) in [(None, false), (Some(6), false), (Some(6), true)] {
        let trace = all([first.clone(), b_follows(), back_to_a(saw, names, 6)]);
        for version in Version::ALL {
            assert_eq!(said(version, &trace), Vec::<String>::new());
        }
    }
}

#[test]
fn what_was_not_promised_is_a_hypothesis() {
    for (version, hypotheses) in [(Version::Found, 6), (Version::Repaired, 2)] {
        let checks = check(&[], &scenario(version)).checks;
        assert_eq!(checks.len(), 18);
        let of = |kind| checks.iter().filter(|c| c.kind == kind).count();
        assert_eq!(
            (of(HYPOTHESIS), of(INVARIANT)),
            (hypotheses, 18 - hypotheses)
        );
        assert!(checks.iter().all(|c| c.status() == "not_exercised"));
    }
}

/// `w1` when it is recorded, and `w6` for what the program saw.
#[test]
fn an_evaluation_that_is_worth_nothing() {
    let e = evaluation(2, "a", PASS);
    let data = |data| Detail::Evaluation {
        weights: None,
        data,
        part: false,
    };
    for (bad, why) in [
        (evaluation(2, "a", FAIL), "does not pass"),
        (
            Record {
                claim: Claim::False,
                source: CHRONOS.into(),
                ..e.clone()
            },
            "claims to be a simulation and is none",
        ),
        (
            Record {
                at: -951,
                ..e.clone()
            },
            "is too old",
        ),
        (
            Record {
                at: 3051,
                ..e.clone()
            },
            "is from the future",
        ),
        (
            Record {
                detail: data(Some(7)),
                ..e.clone()
            },
            "was made with data 7",
        ),
        (
            Record {
                binding: Binding::Wrong,
                ..e.clone()
            },
            "is bound to something that nobody can read",
        ),
        (
            Record {
                binding: Binding::Commit,
                commit: 2,
                ..e.clone()
            },
            "is about commit 2",
        ),
    ] {
        let w1 = format!("w1 deployment #5 of a was recorded when its newest evaluation #2 {why}");
        let w6 = format!("w6 deployment #5 of a rests on evaluation #2, which {why}");
        let claims = bad.claim == Claim::False;
        let trace = ready_with(bad);
        let w9 = "w9 deployment #5 of a rests on evaluation #2, which is a simulation";
        let broken = [&w1, &w6, w9];
        let broken = &broken[..2 + usize::from(claims)];
        breaks(&then(trace.clone(), a_is_deployed()), broken);
        // A gate that passes has looked at the same things.
        let mut trace = then(trace, sees(50, 5, gate(&[]), 4));
        trace.push(says(50, 5, Answer::Verdict(PASS), 0));
        breaks(
            &trace,
            &[&format!("w6 command 5 said pass although #2 {why}")],
        );
    }
    // The reader refuses such a record. If one gets here, the checks see what it is by its source or its subject.
    for bad in [
        Record {
            source: CHRONOS.into(),
            ..e.clone()
        },
        Record {
            subject: "simulation:s".into(),
            ..report(2, "e1", PASS)
        },
    ] {
        let mut trace = then(ready_with(bad), sees(50, 5, gate(&[]), 4));
        trace.push(says(50, 5, Answer::Verdict(PASS), 0));
        let w6 = "w6 command 5 said pass although #2 claims to be a simulation and is none";
        breaks(&trace, &[w6]);
    }
    for good in [
        Record {
            at: -950,
            ..e.clone()
        },
        Record {
            at: 3050,
            ..e.clone()
        },
        Record {
            detail: data(None),
            ..e.clone()
        },
        Record {
            binding: Binding::Commit,
            ..e
        },
    ] {
        breaks(&then(ready_with(good), a_is_deployed()), &[]);
    }
}

#[test]
fn an_evaluation_that_became_worthless_before_the_record() {
    // The program saw a good one; a newer one failed, or the data changed, before it recorded.
    let d = || deployment(6, deployed("a", 2));
    let mut late = sees(41, 5, deploy("a"), 4);
    late.extend(records(6, evaluate("a"), evaluation(5, "a", FAIL)));
    late.extend([
        appended(60, 5, d()),
        says(60, 5, Answer::Recorded(6, None), 0),
    ]);
    let w1 = "w1 deployment #6 of a was recorded when its newest evaluation #5 does not pass";
    breaks(&then(ready(), late), &[w1]);

    let mut late = sees(41, 5, deploy("a"), 4);
    let line = Command::Change(Change::Data(2));
    late.push((42, Note::Started { command: 6, line }));
    let d = deployment(5, deployed("a", 2));
    late.extend([
        appended(50, 5, d),
        says(50, 5, Answer::Recorded(5, None), 0),
    ]);
    let w1 =
        "w1 deployment #5 of a was recorded when its newest evaluation #2 was made with data 1";
    breaks(&then(ready(), late), &[w1]);
}

#[test]
fn a_commit_that_nobody_can_read() {
    let bound = Record {
        binding: Binding::Commit,
        ..report(2, "r1", PASS)
    };
    let now = Project {
        commit: 1,
        readable: false,
    };
    let line = Command::Change(Change::Project {
        name: "app".into(),
        now,
    });
    let mut trace = ready_with(bound);
    trace.push((45, Note::Started { command: 5, line }));
    trace.extend(sees(50, 6, gate(&["codeproof/app"]), 4));
    trace.push(says(50, 6, Answer::Verdict(PASS), 0));
    breaks(
        &trace,
        &["w6 command 6 said pass although #2 is about a commit that cannot be checked"],
    );
}

#[test]
fn a_deployment_without_an_evaluation() {
    let none = Deployed {
        evaluation: None,
        ..deployed("a", 2)
    };
    let trace = then(ready(), records(5, deploy("a"), deployment(5, none)));
    breaks(&trace, &["w6 deployment #5 of a rests on no evaluation"]);
    // Nobody has evaluated `z`.
    let trace = then(
        ready(),
        records(5, deploy("z"), deployment(5, deployed("z", 2))),
    );
    breaks(&trace, &["w1 deployment #5 of z has no evaluation"]);
}

fn f_is_deployed(seq: u64, waive: bool, training: Option<(u64, bool)>) -> Trace {
    let line = Command::Deploy {
        alias: "x".into(),
        model: "f".into(),
        waive,
        api: false,
    };
    let d = Deployed {
        training,
        ..deployed("f", 4)
    };
    records(seq, line, deployment(seq, d))
}

#[test]
fn a_fine_tune_and_its_training() {
    let train = |r: Record| {
        let line = Command::Train {
            model: "f".into(),
            weights: "w1".into(),
            result: super::Trained::Passed,
        };
        records(5, line, r)
    };
    let with =
        |r: Record, waive| all([ready(), train(r), f_is_deployed(6, waive, Some((5, waive)))]);
    let bad = |why: &str| format!("w2 deployment #6 of f has the training run #5, which {why}");
    breaks(&with(training(5, "w1", PASS, false), false), &[]);
    breaks(&with(training(5, "w1", FAIL, true), true), &[]);
    breaks(
        &with(training(5, "w1", FAIL, true), false),
        &[&bad("did not pass")],
    );
    breaks(
        &with(training(5, "w1", FAIL, false), true),
        &[&bad("did not pass")],
    );
    breaks(
        &with(training(5, "w9", PASS, false), false),
        &[&bad("made other weights")],
    );
    let none = then(ready(), f_is_deployed(5, false, None));
    breaks(&none, &["w2 deployment #5 of f has no training run"]);

    // A rollback repeats the waiver of an earlier deployment of the same run, and only that.
    let waived = with(training(5, "w1", FAIL, true), true);
    let d = Deployed {
        previous: Some(("f".into(), 6)),
        ..deployed("a", 2)
    };
    let away = records(7, deploy("a"), deployment(7, d));
    let back = |seq: u64, run: u64| {
        let d = Deployed {
            previous: Some(("a".into(), 7)),
            rollback_of: Some(7),
            training: Some((run, true)),
            ..deployed("f", 4)
        };
        records(seq, rollback(None, false), deployment(seq, d))
    };
    breaks(&all([waived.clone(), away.clone(), back(8, 5)]), &[]);
    let line = Command::Train {
        model: "f".into(),
        weights: "w1".into(),
        result: super::Trained::Warned,
    };
    let again = records(8, line, training(8, "w1", FAIL, true));
    let w2 = "w2 deployment #9 of f has the training run #8, which did not pass";
    breaks(
        &all([waived.clone(), away.clone(), again, back(9, 8)]),
        &[w2],
    );

    // A waiver is for the name that was deployed under.
    let of_y = |mut trace: Trace| {
        for (_, note) in &mut trace {
            if let Note::Appended { record, .. } = note {
                if record.seq == 6 {
                    record.subject = "y".into();
                }
            }
        }
        trace
    };
    let d = Deployed {
        previous: None,
        ..deployed("a", 2)
    };
    let away = records(7, deploy("a"), deployment(7, d));
    let w2 = "w2 deployment #8 of f has the training run #5, which did not pass";
    breaks(&all([of_y(waived), away, back(8, 5)]), &[w2]);
}

#[test]
fn weights_that_nobody_evaluated() {
    let other = Detail::Evaluation {
        weights: Some("w9".into()),
        data: Some(1),
        part: false,
    };
    let mut trace = ready();
    for (_, note) in &mut trace {
        if let Note::Appended { record, .. } = note {
            if record.seq == 4 {
                record.detail = other.clone();
            }
        }
    }
    let run = records(5, evaluate("f"), training(5, "w1", PASS, false));
    let trace = all([trace, run, f_is_deployed(6, false, Some((5, false)))]);
    let w1 = "w1 deployment #6 of f was recorded when its newest evaluation #4 is not of the pinned weights w1";
    breaks(&trace, &[w1]);

    // The same for the one that a promotion compares with.
    let d = Deployed {
        previous: Some(("f".into(), 6)),
        against: Some(4),
        ..deployed("a", 2)
    };
    let line = Command::Promote {
        alias: "x".into(),
        model: "a".into(),
        better: true,
        waive: false,
    };
    let nothing = Deployed {
        against: Some(1),
        ..d.clone()
    };
    let last = records(7, line.clone(), deployment(7, nothing));
    let none = "w16 deployment #7 of a was compared with evaluation #1, which is no evaluation";
    breaks(&then(trace.clone(), last), &[w1, none]);
    let trace = then(trace, records(7, line, deployment(7, d)));
    let w16 = "w16 deployment #7 of a was compared with evaluation #4, which is not of the pinned weights w1";
    breaks(&trace, &[w1, w16]);
}

#[test]
fn a_policy_that_is_not_the_approved_one() {
    let mut trace = then(ready(), a_is_deployed());
    let without = |trace: &mut Trace, with: Option<Detail>| {
        for (_, note) in trace {
            if let Note::Appended { record, .. } = note {
                if record.seq == 1 {
                    match &with {
                        Some(detail) => record.detail = detail.clone(),
                        None => record.kind = REPORT,
                    }
                }
            }
        }
    };
    let mut other = config();
    other.models.insert(
        "z".into(),
        Entry {
            weights: None,
            base: None,
        },
    );
    without(&mut trace, Some(Detail::Approval(other)));
    breaks(
        &trace,
        &["w3 deployment #5 of a follows a policy that is not the approved one"],
    );
    // How old evidence may be is no part of it.
    let other = Config {
        max_age: Some(7),
        ..config()
    };
    without(&mut trace, Some(Detail::Approval(other)));
    breaks(&trace, &[]);
    without(&mut trace, None);
    breaks(
        &trace,
        &["w3 deployment #5 of a follows a policy that nobody approved"],
    );
}

#[test]
fn what_a_deployment_replaces_and_undoes() {
    let first = then(ready(), a_is_deployed());
    let wrong = records(6, deploy("b"), deployment(6, deployed("b", 3)));
    let w8 = "w8 deployment #6 of b says that it replaces none but #5 was in force";
    breaks(&then(first.clone(), wrong), &[w8]);
    let undone = |saw, names| all([first.clone(), b_follows(), back_to_a(saw, names, 6)]);
    let why = "deployment #7 of a undoes #6 and its operator meant #5";
    breaks(&undone(Some(5), true), &[&format!("w17 {why}")]);
    breaks(&undone(Some(5), false), &[&format!("w18 {why}")]);
}

#[test]
fn a_simulation_and_a_part() {
    let e = evaluation(2, "a", PASS);
    let simulated = Record {
        claim: Claim::Valid,
        source: CHRONOS.into(),
        ..e.clone()
    };
    let trace = then(ready_with(simulated), a_is_deployed());
    breaks(
        &trace,
        &["w9 deployment #5 of a rests on evaluation #2, which is a simulation"],
    );
    let detail = Detail::Evaluation {
        weights: None,
        data: Some(1),
        part: true,
    };
    let trace = then(ready_with(Record { detail, ..e }), a_is_deployed());
    let w15 =
        "w15 deployment #5 of a rests on evaluation #2, which measured only a part of the data";
    breaks(&trace, &[w15]);
}

#[test]
fn a_gate_without_evidence() {
    let simulated = Record {
        claim: Claim::Valid,
        source: CHRONOS.into(),
        ..report(1, "e1", PASS)
    };
    let passes = |r: Record, requires: &[&str]| {
        let mut trace = records(1, read(PASS), r);
        trace.extend(sees(20, 2, gate(requires), 1));
        trace.push(says(20, 2, Answer::Verdict(PASS), 0));
        trace
    };
    let none = "w6 command 2 said pass although the gate has no evidence";
    let alone = "w9 command 2 said pass on 1 simulations alone";
    breaks(&passes(simulated.clone(), &[]), &[none, alone]);
    breaks(&passes(simulated.clone(), &["chronos"]), &[]);
    breaks(&passes(report(1, "r1", PASS), &["codeproof"]), &[]);
    let none = "w6 command 2 said pass although bench has no evidence";
    breaks(&passes(simulated.clone(), &["bench"]), &[none]);

    // The reverse: everything else is good, and the gate does not pass.
    let fails = |other: Record, requires: &[&str]| {
        let simulated = Record {
            status: Some(FAIL),
            ..simulated.clone()
        };
        let other = Record { seq: 2, ..other };
        let mut trace = records(1, read(FAIL), simulated);
        trace.extend(records(2, read(other.status.unwrap()), other));
        trace.extend(sees(30, 3, gate(requires), 2));
        trace.push(says(30, 3, Answer::Verdict(FAIL), 1));
        trace
    };
    let only = "w9 command 3 said fail for its simulations alone";
    breaks(&fails(report(2, "r1", PASS), &[]), &[only]);
    breaks(&fails(report(2, "r1", PASS), &["chronos"]), &[]);
    breaks(&fails(report(2, "r1", FAIL), &[]), &[]);
    breaks(&fails(report(2, "r1", INCONCLUSIVE), &[]), &[only]);
    let inconclusive = "w9 command 3 said inconclusive for its simulations alone";
    for (other, broken) in [
        (report(2, "r1", PASS), vec![inconclusive]),
        (report(2, "r1", INCONCLUSIVE), vec![]),
    ] {
        let mut trace = fails(other, &[]);
        trace.pop();
        trace.push(says(30, 3, Answer::Verdict(INCONCLUSIVE), 3));
        breaks(&trace, &broken);
    }
    let failing = Record {
        status: Some(FAIL),
        ..simulated.clone()
    };
    let mut nothing_else = records(1, read(FAIL), failing);
    nothing_else.extend(sees(30, 3, gate(&[]), 1));
    let says_so = |verdict, code| says(30, 3, Answer::Verdict(verdict), code);
    let trace = [nothing_else.clone(), vec![says_so(FAIL, 1)]].concat();
    breaks(&trace, &[only]);
    let trace = [nothing_else, vec![says_so(INCONCLUSIVE, 3)]].concat();
    breaks(&trace, &[]);
    let claims = Record {
        claim: Claim::False,
        ..report(2, "r1", PASS)
    };
    breaks(&fails(claims, &[]), &[]);
}

#[test]
fn a_report_that_is_read_again() {
    let first = records(1, read(PASS), report(1, "r1", PASS));
    let again = |command, seq, found| {
        let mut trace = sees(90, command, read(found), 9);
        trace.push(says(90, command, Answer::Already(seq), 0));
        trace
    };
    breaks(&then(first.clone(), again(2, 1, PASS)), &[]);
    let w7 = "w7 command 2 found fail and the ledger keeps pass in #1";
    breaks(&then(first.clone(), again(2, 1, FAIL)), &[w7]);
    let second = records(2, read(FAIL), report(2, "r2", FAIL));
    let w7 = "w7 command 3 found pass again as in #1, but #2 counts";
    breaks(&all([first, second, again(3, 1, PASS)]), &[w7]);
}

#[test]
fn what_is_said_and_what_is_left() {
    let mut trace = ready();
    trace.extend(sees(50, 5, deploy("a"), 4));
    trace.push(appended(50, 5, deployment(5, deployed("a", 2))));
    let refused = Answer::Refused(super::Reason::Training);
    trace.push(says(50, 5, refused, 1));
    breaks(
        &trace,
        &["w11 command 5 said refused:training and left 1 records"],
    );
    let mut trace = ready();
    trace.extend(sees(50, 5, deploy("a"), 4));
    trace.push(says(50, 5, Answer::Recorded(4, None), 0));
    breaks(&trace, &["w11 command 5 said recorded and left 0 records"]);
    let mut trace = ready();
    trace.extend(sees(50, 5, gate(&[]), 4));
    trace.push(says(50, 5, Answer::Verdict(FAIL), 0));
    breaks(&trace, &["w11 command 5 said fail with 0 instead of 1"]);
}

#[test]
fn what_the_ledger_keeps() {
    let keeps = |records: &[u64], intact| {
        let mut trace = ready();
        trace.push((
            99,
            Note::Kept {
                records: records.to_vec(),
                intact,
            },
        ));
        trace
    };
    breaks(&keeps(&[1, 2, 3, 4], true), &[]);
    let lost = "w10 command 4 reported #4, which is not there";
    breaks(
        &keeps(&[1, 2, 3], true),
        &[lost, "w10 the ledger has 3 records, and 4 were appended"],
    );
    breaks(
        &keeps(&[1, 2, 3, 4], false),
        &["w10 a record does not follow the one before it"],
    );
}

/// A gateway that has its evidence since the tick 60, and a request for `x` at 70.
fn request(model: &str, evaluation: Option<u64>, looked: i64, refreshed: i64) -> Trace {
    let mut trace = then(ready(), a_is_deployed());
    trace.extend(sees(60, 6, Command::Serve, 5));
    trace.extend([
        (60, Note::Refreshed { command: 6 }),
        says(60, 6, Answer::Serving, 0),
    ]);
    let line = Command::Ask {
        model: "x".into(),
        task: false,
    };
    trace.push((70, Note::Started { command: 7, line }));
    let choice = Choice::Model {
        model: model.into(),
        evaluation,
    };
    trace.push((
        70,
        Note::Routed {
            command: 7,
            choice,
            looked,
            refreshed,
        },
    ));
    trace
}

fn audit(seq: u64, kind: &'static str, refused: bool) -> Record {
    let detail = Detail::Request {
        command: 7,
        refused,
    };
    Record {
        at: 70,
        ..record(seq, kind, "t", None, detail)
    }
}

fn sent(model: &str) -> (u64, Note) {
    (
        70,
        Note::Sent {
            command: 7,
            model: model.into(),
        },
    )
}

/// The request is recorded, sent, and answered.
fn served(model: &str, evaluation: Option<u64>, looked: i64, refreshed: i64) -> Trace {
    let mut trace = request(model, evaluation, looked, refreshed);
    let answer = Answer::Served(model.into());
    trace.extend([appended(70, 7, audit(6, DECISION, false)), sent(model)]);
    trace.extend([
        appended(71, 7, audit(7, OUTCOME, false)),
        says(71, 7, answer, 200),
    ]);
    trace
}

#[test]
fn a_request_and_its_evidence() {
    breaks(&served("a", Some(2), 70, 60), &[]);
    breaks(&served("a", None, 70, 60), &[]);
    breaks(&served("a", Some(2), 109, 60), &[]);
    let old = "w4 request 7 rests on evidence that is 50 ticks old";
    breaks(&served("a", Some(2), 110, 60), &[old]);
    let nobody = "w4 request 7 was sent on evidence that nobody read";
    breaks(&served("a", Some(2), 70, 61), &[nobody]);
    let none = "w4 request 7 went to z, which has no evaluation";
    breaks(&served("z", Some(2), 70, 60), &[none]);

    // The gateway had read a newer evaluation, a failed one, or one of other weights.
    let change = |trace: &mut Trace, with: Record| {
        for (_, note) in trace {
            match note {
                Note::Appended { record, .. } if record.seq == with.seq => *record = with.clone(),
                Note::Said {
                    answer: Answer::Recorded(seq, status),
                    code,
                    ..
                } if *seq == with.seq => {
                    *status = with.status;
                    *code = i64::from(with.status == Some(FAIL));
                }
                _ => {}
            }
        }
    };
    let only = |trace: &Trace| -> Vec<String> {
        let w4 = |m: &String| m.starts_with("w4");
        said(REPAIRED, trace).into_iter().filter(w4).collect()
    };
    let mut trace = served("a", Some(2), 70, 60);
    change(&mut trace, evaluation(3, "a", PASS));
    assert_eq!(
        only(&trace),
        ["w4 request 7 rests on evaluation #2, but #3 is newer"]
    );
    let mut trace = served("a", Some(2), 70, 60);
    change(&mut trace, evaluation(2, "a", FAIL));
    assert_eq!(
        only(&trace),
        ["w4 request 7 rests on evaluation #2, which does not pass"]
    );
    let w6 = "w6 request 7 rests on evaluation #2, which does not pass";
    assert!(said(REPAIRED, &trace).contains(&w6.to_string()));
    let mut trace = served("f", Some(4), 70, 60);
    let detail = Detail::Evaluation {
        weights: None,
        data: Some(1),
        part: false,
    };
    change(
        &mut trace,
        Record {
            detail,
            ..evaluation(4, "f", PASS)
        },
    );
    assert_eq!(
        only(&trace),
        ["w4 request 7 rests on evaluation #4, which is not of the pinned weights w1"]
    );

    // It could not read the ledger: three times the refresh is too long then.
    for (looked, words) in [
        (209, None),
        (
            210,
            Some("w12 request 7 was sent on evidence that was 150 ticks old"),
        ),
    ] {
        let mut trace = served("a", Some(2), looked, 60);
        let failed = Note::Failed {
            command: 7,
            step: Step::ReadEvaluations,
        };
        let i = trace
            .iter()
            .position(|(_, n)| matches!(n, Note::Routed { .. }))
            .unwrap();
        trace.insert(i, (70, failed));
        breaks(&trace, &words.into_iter().collect::<Vec<_>>());
    }
}

#[test]
fn a_request_and_its_record() {
    let unrecorded = "w14 request 7 was sent without a record";
    let mut trace = request("a", Some(2), 70, 60);
    trace.extend([sent("a"), says(71, 7, Answer::Served("a".into()), 200)]);
    breaks(
        &trace,
        &["w5 request 7 was answered without a record", unrecorded],
    );
    let mut trace = request("a", Some(2), 70, 60);
    trace.extend([sent("a"), appended(70, 7, audit(6, OUTCOME, true))]);
    trace.push(says(71, 7, Answer::Served("a".into()), 200));
    breaks(&trace, &["w5 request 7 was answered without a record"]);
    let killed = (
        71,
        Note::Killed {
            commands: vec![7],
            gateway: true,
        },
    );
    let mut trace = request("a", Some(2), 70, 60);
    trace.extend([sent("a"), killed.clone()]);
    breaks(&trace, &[unrecorded]);
    let mut trace = request("a", Some(2), 70, 60);
    trace.extend([
        appended(70, 7, audit(6, DECISION, false)),
        sent("a"),
        killed,
    ]);
    breaks(&trace, &[]);
    // A refusal is recorded as one.
    let denied = |record: Option<Record>| {
        let mut trace = request("a", None, 70, 60);
        trace.extend(record.map(|r| appended(70, 7, r)));
        trace.push(says(70, 7, Answer::Denied, 403));
        trace
    };
    breaks(&denied(Some(audit(6, OUTCOME, true))), &[]);
    let w13 = "w13 request 7 was refused without a record";
    breaks(&denied(None), &[w13]);
    breaks(&denied(Some(audit(6, OUTCOME, false))), &[w13]);
}
