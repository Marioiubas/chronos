//! Small cases of their own for what the committed scenarios do not touch (EXP-0114): most of them were found by the
//! review, which damaged the model in places where no test noticed. Every run here is a simulated result.

use super::ledger::{Detail, Record};
use super::outcome::outcome;
use super::scenario::{run, ControlRun, ControlScenario};
use super::{Answer, Note, Version};
use crate::evidence::Json;
use crate::network::TraceEvent;

/// A run of these commands on `a`, `b`, and `f`, which was made from `a`. Each command is `TICK JSON`.
fn case(version: Version, max_age: Option<i64>, work: &[&str], faults: &str) -> ControlRun {
    let work: Vec<String> = work
        .iter()
        .map(|w| {
            let (at, command) = w.split_once(' ').unwrap();
            format!(r#"{{"at":{at},"node":"n1",{command}}}"#)
        })
        .collect();
    let age = max_age.map_or(String::new(), |age| format!(r#","max_age":{age}"#));
    let text = format!(
        r#"{{"schema":"chronos-scenario/1","name":"n","model":"{}","scenario":"n","seed":1,"horizon":2000,
        "conditions":{{"jitter":0,"loss":0}},"cluster":{{"models":[{MODELS}]{age}}},
        "workload":[{}],"faults":[{faults}]}}"#,
        version.model(),
        work.join(",")
    );
    run(&ControlScenario::from_json(&Json::parse(&text).unwrap()).unwrap()).unwrap()
}

const MODELS: &str = r#"{"name":"a"},{"name":"b"},{"name":"f","weights":"w1","base":"a"}"#;
const APPROVE: &str = r#"1 "approve":{}"#;
const A_PASSES: &str = r#"20 "evaluate":{"model":"a","result":"pass"}"#;
const B_PASSES: &str = r#"40 "evaluate":{"model":"b","result":"pass"}"#;
const F_PASSES: &str = r#"40 "evaluate":{"model":"f","result":"pass"}"#;

fn notes(run: &ControlRun) -> impl Iterator<Item = &Note> {
    run.network.trace().iter().filter_map(|e| match e {
        TraceEvent::Observed(_, _, note) => Some(note),
        _ => None,
    })
}

fn ended(run: &ControlRun) -> String {
    let of = |note: &Note| match note {
        Note::Started { command, .. } => Some(*command as usize),
        _ => None,
    };
    let commands = notes(run).filter_map(of).max();
    outcome(run.network.trace(), commands.unwrap())
}

fn code_of(run: &ControlRun, of: u64) -> i64 {
    let said = |note: &Note| match note {
        Note::Said { command, code, .. } if *command == of => Some(*code),
        _ => None,
    };
    notes(run).find_map(said).unwrap()
}

fn records(run: &ControlRun) -> Vec<&Record> {
    notes(run)
        .filter_map(|note| match note {
            Note::Appended { record, .. } => Some(record),
            _ => None,
        })
        .collect()
}

fn failed(run: &ControlRun) -> Vec<String> {
    let bad = run.report.checks.iter().flat_map(|c| &c.violations);
    bad.map(|v| v.message.split_once(": ").unwrap().1.to_string())
        .collect()
}

/// `policy::document` holds the models and not `[posture]`: who changes only the age changes no policy.
#[test]
fn how_old_evidence_may_be_is_no_part_of_the_policy() {
    let edit = format!(r#"30 "edit":{{"models":[{MODELS}],"max_age":900}}"#);
    let deploy = r#"60 "deploy":{"model":"a"}"#;
    for version in Version::ALL {
        let run = case(version, Some(500), &[APPROVE, A_PASSES, &edit, deploy], "");
        assert!(ended(&run).contains("4:recorded"), "{}", ended(&run));
        assert_eq!(failed(&run), [""; 0]);
    }
}

/// `report` in `src/lib.rs`: an error ends with 2, a refusal by a rule with 1.
#[test]
fn a_name_that_nobody_has_deployed() {
    for version in Version::ALL {
        let work = [
            APPROVE,
            A_PASSES,
            r#"40 "rollback":{}"#,
            r#"60 "rollback":{"via":"api"}"#,
            r#"80 "promote":{"model":"a"}"#,
            r#"100 "deploy":{"model":"b"}"#,
        ];
        let run = case(version, None, &work, "");
        let not = "refused:not-deployed";
        let all = format!("1:recorded 2:recorded 3:{not} 4:{not} 5:{not} 6:refused:evaluation");
        assert_eq!(ended(&run), all);
        assert_eq!([3, 4, 5, 6].map(|c| code_of(&run, c)), [2, 404, 1, 1]);
        assert_eq!(failed(&run), [""; 0]);
    }
}

/// A second gateway is another program: when it is killed while it starts, the first one goes on.
#[test]
fn the_end_of_a_second_gateway() {
    let work = [
        APPROVE,
        A_PASSES,
        r#"40 "deploy":{"model":"a"}"#,
        r#"60 "serve":{}"#,
        r#"80 "serve":{}"#,
        r#"100 "ask":{"model":"x"}"#,
    ];
    for before in ["open", "read-evaluations", "say"] {
        let kill = format!(r#"{{"at":1,"kind":"kill","command":5,"before":"{before}"}}"#);
        for version in Version::ALL {
            let run = case(version, None, &work, &kill);
            let end = "4:serving 5:killed 6:served:a x=a";
            assert!(ended(&run).ends_with(end), "{before} {}", ended(&run));
        }
    }
}

/// The running gateway is one program: with it end all the requests that it is working on.
#[test]
fn the_end_of_the_gateway() {
    let work = [
        APPROVE,
        A_PASSES,
        r#"40 "deploy":{"model":"a"}"#,
        r#"60 "serve":{}"#,
        r#"100 "ask":{"model":"x"}"#,
        r#"101 "ask":{"model":"x"}"#,
        r#"160 "ask":{"model":"x"}"#,
    ];
    let faults = r#"{"at":1,"kind":"pause","command":5,"before":"write-outcome","ticks":30},
        {"at":1,"kind":"kill","command":6,"before":"write-outcome"}"#;
    for version in Version::ALL {
        let run = case(version, None, &work, faults);
        let end = "5:killed 6:killed 7:unreachable x=a";
        assert!(ended(&run).ends_with(end), "{}", ended(&run));
    }
}

/// `evidence::posture` takes the time and then asks for the evidence. A program that is held up between the two judges
/// the age by the earlier time.
#[test]
fn the_clock_is_read_before_the_evidence() {
    let work = [
        APPROVE,
        A_PASSES,
        r#"40 "deploy":{"model":"a"}"#,
        r#"300 "approve":{}"#,
        r#"500 "gate":{}"#,
    ];
    let held = |command: u64, before: &str| {
        format!(r#"{{"at":1,"kind":"pause","command":{command},"before":"{before}","ticks":400}}"#)
    };
    for version in Version::ALL {
        for before in ["open", "read-approval"] {
            let run = case(version, Some(100), &work, &held(3, before));
            assert!(ended(&run).contains("3:refused:evaluation"), "{before}");
        }
        let run = case(version, Some(100), &work, &held(3, "read-evaluations"));
        assert!(ended(&run).contains("3:recorded"), "{}", ended(&run));
        let why = "was recorded when its newest evaluation #2 is too old";
        assert_eq!(failed(&run), [format!("deployment #3 of a {why}")]);

        let gate = [APPROVE, A_PASSES, r#"40 "gate":{}"#];
        let run = case(version, Some(100), &gate, &held(3, "open"));
        assert!(ended(&run).ends_with("3:inconclusive"), "{}", ended(&run));
        let run = case(version, Some(100), &gate, &held(3, "read-evaluations"));
        assert!(ended(&run).ends_with("3:pass"), "{}", ended(&run));
        assert_eq!(failed(&run), [""; 0]);
    }
}

/// A gateway looks at the clock before it opens the ledger, and what it finds there may be too old when it answers.
#[test]
fn a_gateway_that_starts_slowly() {
    let work = [
        APPROVE,
        A_PASSES,
        r#"40 "deploy":{"model":"a"}"#,
        r#"100 "serve":{}"#,
        r#"320 "ask":{"model":"x","task":true}"#,
    ];
    let held = |before: &str| {
        format!(r#"{{"at":1,"kind":"pause","command":4,"before":"{before}","ticks":210}}"#)
    };
    for version in Version::ALL {
        let run = case(version, Some(200), &work, &held("open"));
        assert!(ended(&run).ends_with("5:served:a x=a"), "{}", ended(&run));
        let run = case(version, Some(200), &work, &held("read-config"));
        assert!(!ended(&run).contains("served"), "{}", ended(&run));
    }
}

/// A clock that jumps there and back while a gate looks. Whatever it showed in between may have been looked at.
#[test]
fn a_clock_that_goes_there_and_back() {
    let jumps = |by: i64| {
        format!(
            r#"{{"at":100,"kind":"pause","command":3,"before":"open","ticks":20}},
            {{"at":110,"kind":"clock","by":{by}}},
            {{"at":101,"kind":"pause","command":3,"before":"read-evaluations","ticks":40}},
            {{"at":141,"kind":"clock","by":{}}}"#,
            -by
        )
    };
    let passes = r#"20 "envelope":{"source":"bench","subject":"s","id":"e1","result":"pass"}"#;
    let fails = r#"60 "envelope":{"source":"chronos","subject":"simulation:s","id":"e2","result":"fail","simulation":"valid"}"#;
    for version in Version::ALL {
        let work = [passes, fails, r#"100 "gate":{}"#];
        let run = case(version, Some(1000), &work, &jumps(9000));
        assert!(ended(&run).ends_with("3:inconclusive"), "{}", ended(&run));
        assert_eq!(failed(&run), [""; 0]);
        // The same the other way round: the envelope is good only by the clock in between.
        let ahead = format!(r#"{{"at":50,"kind":"clock","by":9000}},{}"#, jumps(-9000));
        let run = case(version, Some(1000), &work, &ahead);
        assert!(ended(&run).ends_with("3:pass"), "{}", ended(&run));
        assert_eq!(failed(&run), [""; 0]);
    }
}

/// The moment right after a jump counts as well: the envelope is good then, and too old before the jump and at the read.
#[test]
fn a_clock_that_is_set_back_in_time() {
    let work = [
        r#"20 "envelope":{"source":"bench","subject":"s","id":"e1","result":"pass"}"#,
        r#"100 "gate":{}"#,
    ];
    let faults = r#"{"at":50,"kind":"clock","by":9000},
        {"at":100,"kind":"pause","command":2,"before":"open","ticks":20},
        {"at":110,"kind":"clock","by":-9000},
        {"at":101,"kind":"pause","command":2,"before":"read-evaluations","ticks":40}"#;
    for version in Version::ALL {
        let run = case(version, Some(120), &work, faults);
        assert!(ended(&run).ends_with("2:pass"), "{}", ended(&run));
        assert_eq!(failed(&run), [""; 0]);
    }
}

/// `auto` asks the gateway to choose, also when a deployment has that name.
#[test]
fn a_deployment_that_is_called_auto() {
    let work = [
        APPROVE,
        A_PASSES,
        B_PASSES,
        r#"60 "deploy":{"alias":"auto","model":"b"}"#,
        r#"80 "serve":{}"#,
        r#"100 "ask":{"model":"auto","task":true}"#,
        r#"120 "ask":{"model":"auto"}"#,
        r#"140 "ask":{"model":"b"}"#,
    ];
    for version in Version::ALL {
        let run = case(version, None, &work, "");
        let end = "6:served:a 7:served:a 8:served:b auto=b";
        assert!(ended(&run).ends_with(end), "{}", ended(&run));
        let of_requests = |r: &&&Record| matches!(r.detail, Detail::Request { .. });
        let all = records(&run);
        let mut subjects: Vec<&str> = all
            .iter()
            .filter(of_requests)
            .map(|r| &r.subject[..])
            .collect();
        subjects.dedup();
        assert_eq!(subjects, ["t", "untasked"]);
    }
}

/// What a deployment says about the one before it, about its training run, and about a waiver.
#[test]
fn what_the_deployments_say() {
    let work = [
        APPROVE,
        A_PASSES,
        F_PASSES,
        r#"60 "deploy":{"model":"a"}"#,
        r#"80 "train":{"model":"f","weights":"w1","result":"warned"}"#,
        r#"100 "deploy":{"model":"f","waive":true}"#,
        r#"120 "rollback":{}"#,
        r#"140 "train":{"model":"f","weights":"w1","result":"pass"}"#,
        r#"160 "deploy":{"model":"f"}"#,
        r#"180 "deploy":{"alias":"y","model":"f","waive":true}"#,
        r#"200 "deploy":{"alias":"y","model":"f"}"#,
    ];
    for version in Version::ALL {
        let run = case(version, None, &work, "");
        let end = "9:recorded 10:refused:training 11:recorded x=f y=f";
        assert!(ended(&run).ends_with(end), "{}", ended(&run));
        let said = |r: &&Record| match &r.detail {
            Detail::Deployment(d) => Some((r.seq, d.previous.clone(), d.rollback_of, d.training)),
            _ => None,
        };
        let said: Vec<_> = records(&run).iter().filter_map(said).collect();
        let before = |m: &str, seq| Some((m.to_string(), seq));
        // NeuralSurgeon's record of each training has the number before it.
        let (one, two) = if version.reviewed() { (1, 2) } else { (0, 0) };
        assert_eq!(
            said,
            [
                (4, None, None, None),
                (6 + one, before("a", 4), None, Some((5 + one, true))),
                (7 + one, before("f", 6 + one), Some(6 + one), None),
                (9 + two, before("a", 7 + one), None, Some((8 + two, false))),
                (10 + two, None, None, Some((8 + two, false))),
            ]
        );
        assert_eq!(failed(&run), [""; 0]);
    }
}

/// The waiver comes from the newest deployment that names a training run (`control.rs`), and one from the time when `f`
/// was no fine-tune names none.
#[test]
fn a_waiver_before_a_deployment_without_a_training_run() {
    let other = r#"{"name":"a"},{"name":"b"},{"name":"f","weights":"w1"}"#;
    let without = format!(r#"140 "edit":{{"models":[{other}]}}"#);
    let with = format!(r#"220 "edit":{{"models":[{MODELS}]}}"#);
    let work = [
        APPROVE,
        A_PASSES,
        F_PASSES,
        r#"60 "train":{"model":"f","weights":"w1","result":"warned"}"#,
        r#"80 "deploy":{"model":"f","waive":true}"#,
        r#"100 "deploy":{"model":"a"}"#,
        &without,
        r#"141 "approve":{}"#,
        r#"160 "deploy":{"model":"f"}"#,
        r#"180 "deploy":{"model":"a"}"#,
        &with,
        r#"221 "approve":{}"#,
        r#"240 "rollback":{}"#,
    ];
    for version in Version::ALL {
        let run = case(version, None, &work, "");
        assert!(ended(&run).ends_with("13:recorded x=f"), "{}", ended(&run));
        assert_eq!(failed(&run), [""; 0]);
    }
}

/// A decision that is made again at `f9a021b` still undoes the deployment that it looked at first.
#[test]
fn a_rollback_that_decides_again() {
    let work = [
        APPROVE,
        A_PASSES,
        B_PASSES,
        r#"60 "deploy":{"model":"a"}"#,
        r#"80 "deploy":{"model":"b"}"#,
        r#"100 "rollback":{}"#,
        r#"110 "evaluate":{"model":"a","result":"pass"}"#,
    ];
    let held = r#"{"at":1,"kind":"pause","command":6,"before":"append","ticks":40}"#;
    let run = case(Version::Repaired, None, &work, held);
    assert!(ended(&run).ends_with("6:recorded 7:recorded x=a"));
    let all = records(&run);
    let Detail::Deployment(d) = &all.last().unwrap().detail else {
        panic!("{all:?}");
    };
    assert_eq!((d.evaluation, d.rollback_of), (Some(6), Some(5)));
    assert_eq!(d.previous, Some(("b".into(), 5)));
}

/// A simulation that failed is no reason for a gate without requirements to fail, and it is for one that asks for it.
#[test]
fn a_gate_that_only_a_simulation_keeps_from_passing() {
    let simulated = r#"60 "envelope":{"source":"chronos","subject":"simulation:s","id":"e1","result":"fail","simulation":"valid"}"#;
    for version in Version::ALL {
        let run = case(version, None, &[A_PASSES, simulated, r#"80 "gate":{}"#], "");
        assert!(ended(&run).ends_with("3:pass"), "{}", ended(&run));
        let asked = r#"80 "gate":{"requires":["chronos"]}"#;
        let run = case(version, None, &[A_PASSES, simulated, asked], "");
        assert!(ended(&run).ends_with("3:fail"), "{}", ended(&run));
        assert_eq!(failed(&run), [""; 0]);
    }
}

/// Every answer with the number that a program or a service gives with it.
#[test]
fn the_numbers_of_the_answers() {
    use super::machine::code;
    use super::{Command, Reason};
    let rollback = |api| Command::Rollback {
        alias: "x".into(),
        saw: None,
        names: false,
        api,
    };
    let numbers = |answer: Answer| [false, true].map(|api| code(&rollback(api), &answer));
    assert_eq!(numbers(Answer::Refused(Reason::NotDeployed)), [2, 404]);
    assert_eq!(numbers(Answer::Refused(Reason::NothingEarlier)), [1, 409]);
    assert_eq!(numbers(Answer::Error), [2, 500]);
    assert_eq!(numbers(Answer::Recorded(1, None)), [0, 201]);
    assert_eq!(numbers(Answer::Unchanged), [0, 200]);
}

/// EXP-0115: a program takes the time of its record before it waits for its turn to write. Evidence that was held there
/// is as old as the program says, and not as the ledger's last write would.
#[test]
fn a_record_is_as_old_as_its_program_was_held() {
    let deploy = r#"400 "deploy":{"model":"a"}"#;
    let held = r#"{"at":1,"kind":"pause","command":2,"before":"append","ticks":200}"#;
    for version in Version::ALL {
        let run = case(version, Some(300), &[APPROVE, A_PASSES, deploy], held);
        // Its step before the write is at 24, and the write at 225.
        let (at, ends) = match version.dates_as_read() {
            true => (20, "1:recorded 2:recorded 3:refused:evaluation"),
            false => (225, "1:recorded 2:recorded 3:recorded x=a"),
        };
        assert_eq!((records(&run)[1].at, ended(&run).as_str()), (at, ends));
        // And each says so of itself.
        let says = run.report.extra.as_ref().unwrap().limitations.join(" ");
        assert_eq!(
            [
                says.contains("record's time is exact"),
                says.contains("cut to whole seconds. Here ten")
            ],
            [!version.dates_as_read(), version.dates_as_read()]
        );
    }
}

/// The clock of that moment, not of the write: it may have been set since. Whole seconds also before the clock's start.
#[test]
fn a_clock_that_is_set_while_a_program_waits_to_write() {
    for (clock, at, first) in [(100, 20, 325), (-100, 20, 125)] {
        let faults = format!(
            r#"{{"at":1,"kind":"pause","command":2,"before":"append","ticks":200}},
            {{"at":60,"kind":"clock","by":{clock}}}"#
        );
        for version in Version::ALL {
            let run = case(version, None, &[APPROVE, A_PASSES], &faults);
            let want = if version.dates_as_read() { at } else { first };
            assert_eq!(records(&run)[1].at, want);
        }
    }
    let run = case(
        Version::RepairedM2,
        None,
        &[APPROVE, A_PASSES],
        r#"{"at":10,"kind":"clock","by":-31}"#,
    );
    assert_eq!(records(&run)[1].at, -10);
}

/// The gateway's ledger is behind one lock. Who waits for it takes the time when it has it.
#[test]
fn a_request_that_waits_for_the_ledger_is_dated_after_that() {
    let work = [
        APPROVE,
        A_PASSES,
        r#"60 "deploy":{"model":"a"}"#,
        r#"80 "serve":{}"#,
        r#"133 "ask":{"model":"x"}"#,
        r#"135 "ask":{"model":"x"}"#,
    ];
    // The second request reads the evidence again, and is held while it does. The first one still has to write.
    let held = r#"{"at":1,"kind":"pause","command":6,"before":"read-deployments","ticks":40}"#;
    let run = case(Version::RepairedM2, None, &work, held);
    let of = |request: u64| -> Vec<i64> {
        let mine = records(&run)
            .into_iter()
            .filter(|r| r.payload == format!("request {request}"));
        mine.map(|r| r.at).collect()
    };
    assert_eq!((of(5), of(6)), (vec![130, 170], vec![180, 180]));
}

/// The ends of one schedule under the second and the third revision of both models. What the third one says is what the
/// real programs did with the scenario of the harness in IntelligenceOS that is named beside it (EXP-0117).
fn revised(work: &[&str], faults: &str) -> [[String; 2]; 2] {
    [
        [Version::FoundM2, Version::FoundM3],
        [Version::RepairedM2, Version::RepairedM3],
    ]
    .map(|pair| pair.map(|version| ended(&case(version, None, work, faults))))
}

/// `api-first-come`: two requests wait for the control API, and the first one gets it.
#[test]
fn who_comes_first_to_the_control_api_is_served_first() {
    let work = [
        APPROVE,
        A_PASSES,
        B_PASSES,
        r#"61 "deploy":{"model":"b"}"#,
        r#"91 "deploy":{"model":"a","via":"api"}"#,
        r#"92 "deploy":{"model":"a","alias":"y","via":"api"}"#,
        r#"93 "rollback":{"saw":4,"names":true,"via":"api"}"#,
    ];
    let faults = r#"{"at":1,"kind":"pause","command":5,"before":"read-evaluations","ticks":30},
        {"at":1,"kind":"kill","command":7,"before":"say"}"#;
    let all = "1:recorded 2:recorded 3:recorded 4:recorded 5:recorded";
    let [found, repaired] = revised(&work, faults);
    assert_eq!(found[0], format!("{all} 6:killed 7:killed x=b"));
    assert_eq!(found[1], format!("{all} 6:recorded 7:killed x=b y=a"));
    assert_eq!(repaired[0], format!("{all} 6:killed 7:killed x=a"));
    assert_eq!(repaired[1], format!("{all} 6:recorded 7:killed x=a y=a"));
    // A program that is gone keeps nobody waiting.
    let killed = r#"{"at":1,"kind":"pause","command":5,"before":"read-evaluations","ticks":30},
        {"at":1,"kind":"kill","command":5,"before":"append"}"#;
    for version in [Version::FoundM3, Version::RepairedM3] {
        let run = case(version, None, &work, killed);
        assert!(ended(&run).starts_with("1:recorded 2:recorded 3:recorded 4:recorded 5:killed"));
        let over = run
            .report
            .extra
            .as_ref()
            .unwrap()
            .measurements
            .get("commands_not_over");
        assert_eq!(over, Some(&Json::int(0)));
    }
}

/// The one prediction of the campaign that was not met (EXP-0118): a change is made, and its answer is held up. A request
/// that comes then goes in at once. One that was waiting already is let in when the one right before it has answered, and
/// an older answer that is still held up has nothing to do with it.
#[test]
fn the_control_api_is_free_before_the_answer_is_out() {
    let of = |version, work: &[&str], faults: &str| -> Vec<(u64, i64)> {
        let run = case(version, None, work, faults);
        let said = |e: &TraceEvent<super::Control>| match e {
            TraceEvent::Observed(at, _, Note::Said { command, .. }) => {
                Some((*command, at.ticks() as i64))
            }
            _ => None,
        };
        let all: Vec<(u64, i64)> = run.network.trace().iter().filter_map(said).collect();
        all.into_iter().filter(|(c, _)| *c > 3).collect()
    };
    let begin = [
        APPROVE,
        A_PASSES,
        B_PASSES,
        r#"61 "deploy":{"model":"b","via":"api"}"#,
    ];
    let held = r#"{"at":1,"kind":"pause","command":4,"before":"say","ticks":90}"#;
    let later = [
        r#"81 "deploy":{"model":"a","via":"api"}"#,
        r#"84 "deploy":{"model":"b","via":"api"}"#,
    ];
    let late = [&begin[..], &later[..]].concat();
    // At the older commit each of these deployments takes one step less.
    assert_eq!(
        of(Version::RepairedM4, &late, held),
        [(5, 91), (6, 101), (4, 161)]
    );
    assert_eq!(
        of(Version::FoundM4, &late, held),
        [(5, 90), (6, 99), (4, 160)]
    );
    assert_eq!(
        of(Version::RepairedM3, &late, held),
        [(4, 161), (5, 170), (6, 180)]
    );
    // It waits since 64, while command 4 still works.
    let early = [&begin[..], &[r#"63 "deploy":{"model":"a","via":"api"}"#]].concat();
    for version in [Version::RepairedM3, Version::RepairedM4] {
        assert_eq!(of(version, &early, held), [(4, 161), (5, 170)]);
    }
}

/// `trained-again-and-a-gate`: NeuralSurgeon's record of a failed training stays the newest of its run.
#[test]
fn a_second_training_does_not_replace_the_record_of_the_first() {
    let work = [
        APPROVE,
        r#"21 "train":{"model":"f","weights":"w1","result":"fail"}"#,
        r#"41 "gate":{}"#,
        r#"61 "train":{"model":"f","weights":"w1","result":"pass"}"#,
        r#"81 "gate":{}"#,
        r#"101 "evaluate":{"model":"f","result":"pass"}"#,
        r#"121 "deploy":{"model":"f"}"#,
    ];
    for [before, now] in revised(&work, "") {
        let of = |gate: &str| {
            format!(
                "1:recorded 2:recorded:fail 3:fail 4:recorded 5:{gate} 6:recorded 7:recorded x=f"
            )
        };
        assert_eq!([before, now], [of("pass"), of("fail")]);
    }
    let run = case(Version::RepairedM3, None, &work, "");
    let sources: Vec<(&str, &str)> = records(&run)
        .iter()
        .filter(|r| r.kind == super::ledger::TRAINING)
        .map(|r| (r.source.as_str(), r.subject.as_str()))
        .collect();
    let one = |run| [("neuralsurgeon", run), ("intelos", "t/f")];
    assert_eq!(sources, [one("run-2"), one("run-4")].concat());
    // The harness does not count them, and neither does the report.
    let counted = run
        .report
        .extra
        .as_ref()
        .unwrap()
        .measurements
        .get("records")
        .cloned();
    assert_eq!(counted, Some(Json::int(5)));
    assert_eq!(records(&run).len(), 7);
}

/// `rollback-names-what-is-to-come`: the number is an argument of the program, so it is there when the program starts.
#[test]
fn a_rollback_knows_from_its_start_which_deployment_it_names() {
    let work = [
        APPROVE,
        A_PASSES,
        B_PASSES,
        r#"61 "deploy":{"model":"a"}"#,
        r#"81 "deploy":{"model":"b"}"#,
        r#"101 "rollback":{"saw":5,"names":true}"#,
    ];
    let held = r#"{"at":1,"kind":"pause","command":5,"before":"append","ticks":13}"#;
    let all = "1:recorded 2:recorded 3:recorded 4:recorded 5:recorded";
    let ends = |version| ended(&case(version, None, &work, held));
    assert_eq!(ends(Version::RepairedM2), format!("{all} 6:recorded x=a"));
    let refused = format!("{all} 6:refused:another-one x=b");
    assert_eq!(ends(Version::RepairedM3), refused);
}

/// `unreadable-at-the-approval` and `unreadable-at-the-inputs`: a command that reads its policy refuses if it cannot, and
/// the evaluation that it found is fetched once more.
#[test]
fn a_ledger_that_cannot_be_read_while_a_command_decides() {
    let work = [
        APPROVE,
        A_PASSES,
        r#"61 "deploy":{"model":"a"}"#,
        r#"101 "gate":{}"#,
    ];
    let steps = |version: Version| {
        let run = case(version, None, &work, "");
        let of = |e: &TraceEvent<super::Control>| match e {
            TraceEvent::Observed(
                at,
                _,
                Note::Read {
                    command: 3, step, ..
                },
            ) => Some((step.word(), at.ticks())),
            _ => None,
        };
        run.network
            .trace()
            .iter()
            .filter_map(of)
            .collect::<Vec<_>>()
    };
    for (version, approval, inputs) in [
        (Version::FoundM2, "error", "recorded"),
        (Version::FoundM3, "refused:ledger", "error"),
        (Version::RepairedM2, "error", "recorded"),
        (Version::RepairedM3, "refused:ledger", "error"),
    ] {
        for (step, want) in [("read-approval", approval), ("check-inputs", inputs)] {
            let steps = steps(version);
            let at = steps.iter().find(|s| s.0 == step).unwrap().1;
            let until = at + 1;
            let fault = format!(r#"{{"at":{at},"kind":"unreadable","until":{until}}}"#);
            let ends = ended(&case(version, None, &work, &fault));
            assert!(
                ends.contains(&format!("3:{want}")),
                "{version:?} {step}: {ends}"
            );
        }
    }
}
