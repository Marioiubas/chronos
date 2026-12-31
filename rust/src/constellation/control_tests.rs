//! Negative controls for the executor's checks (ADR-0075): each place in `check.rs` that reports a violation is shown to
//! report one. The valid traces and the changes to them are written by hand; the model did not produce them. They show
//! that a check speaks when its rule is broken, not that Constellation or its model can break the rule.

use super::check::check;
use super::scenario::ExecScenario;
use super::task::Step;
use super::{
    Answer, Buffer, Call, Cause, Command, Content, Device, Ending, FaultEvent, File, Note, Ticket,
    Trouble, Value, Version,
};
use crate::core::{NodeId, SimTime};
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, HYPOTHESIS, INVARIANT};

type Trace = Vec<Note>;

const D0: Device = Device(0);
const D1: Device = Device(1);
const OK: Answer = Answer::Ok;
const ERROR: Answer = Answer::Refused(Trouble::DeviceError);
const LATE: Answer = Answer::Refused(Trouble::Timeout);
const NO_MEMORY: Answer = Answer::Refused(Trouble::OutOfMemory);

/// `c` is made from `a`, and is the output.
fn scenario(version: Version, recoveries: i64) -> ExecScenario {
    let text = format!(
        r#"{{"schema":"chronos-scenario/1","name":"control","model":"{}","scenario":"control","seed":1,
        "conditions":{{"jitter":0,"loss":0}},
        "cluster":{{"devices":2,"recoveries":{recoveries},"operations":[{{"makes":"c","from":["a"],"on":["d0"]}}],"outputs":["c"]}},
        "workload":[{{"at":1,"node":"n1","run":{{}}}}],"faults":[]}}"#,
        version.model()
    );
    ExecScenario::from_json(&Json::parse(&text).unwrap()).unwrap()
}

fn called(device: Device, call: Call, answer: Answer) -> Note {
    Note::Called {
        device,
        call,
        answer,
    }
}

fn reserve(device: Device, buffer: u64) -> Note {
    let buffer = Some(Buffer(buffer));
    called(device, Call::Reserve { buffer }, OK)
}

fn copy_in(device: Device, buffer: u64) -> Note {
    let (buffer, tensor) = (Buffer(buffer), "a".into());
    called(device, Call::CopyIn { buffer, tensor }, OK)
}

fn submit(device: Device, ticket: u64, input: u64, output: u64) -> Note {
    let call = Call::Submit {
        ticket: Some(Ticket(ticket)),
        makes: "c".into(),
        inputs: vec![Buffer(input)],
        output: Buffer(output),
    };
    called(device, call, OK)
}

fn wait(device: Device, ticket: u64, answer: Answer) -> Note {
    let ticket = Ticket(ticket);
    called(device, Call::Wait { ticket }, answer)
}

fn copy_out(device: Device, buffer: u64, answer: Answer) -> Note {
    let (buffer, tensor) = (Buffer(buffer), "c".into());
    called(device, Call::CopyOut { buffer, tensor }, answer)
}

fn free(device: Device, buffer: u64, answer: Answer) -> Note {
    let buffer = Buffer(buffer);
    called(device, Call::Free { buffer }, answer)
}

fn abandon(device: Device, ticket: u64) -> Note {
    let ticket = Ticket(ticket);
    called(device, Call::Abandon { ticket }, OK)
}

fn started(command: u64, line: Command) -> Note {
    Note::Started { command, line }
}

fn both() -> Command {
    Command::Run {
        devices: vec![D0, D1],
    }
}

fn planned(recovery: i64, device: Device) -> Note {
    let places = vec![("c".into(), device)];
    Note::Planned { recovery, places }
}

fn c() -> Value {
    Value::made("c", &[Value::given("a")], true)
}

fn event(device: Device, trouble: Trouble, sticky: bool) -> FaultEvent {
    FaultEvent {
        device,
        trouble,
        sticky,
        again: vec!["c".into()],
    }
}

fn ran(command: u64, report: Vec<FaultEvent>, quarantined: &[Device]) -> Note {
    Note::RunEnded {
        command,
        ending: Ending::Ran {
            outputs: vec![c()],
            report,
        },
        quarantined: quarantined.to_vec(),
    }
}

/// `c` is made on a device, with the next two buffers.
fn makes(device: Device, ticket: u64, buffer: u64) -> Trace {
    vec![
        reserve(device, buffer),
        copy_in(device, buffer),
        reserve(device, buffer + 1),
        submit(device, ticket, buffer, buffer + 1),
        wait(device, ticket, OK),
        copy_out(device, buffer + 1, OK),
    ]
}

/// A run without a fault.
fn calm() -> Trace {
    let mut trace = vec![started(1, both()), planned(0, D0)];
    trace.extend(makes(D0, 1, 1));
    trace.extend([free(D0, 1, OK), free(D0, 2, OK), ran(1, vec![], &[])]);
    trace
}

/// `d0` hangs, `d1` does its work, and `d0` comes back before the end of the run, which frees its memory.
fn hung() -> Trace {
    let mut trace = calm();
    trace.truncate(6);
    trace.extend([wait(D0, 1, LATE), abandon(D0, 1), planned(1, D1)]);
    trace.extend(makes(D1, 2, 3));
    trace.extend([free(D1, 3, OK), free(D1, 4, OK), wait(D0, 1, OK)]);
    trace.extend([free(D0, 1, OK), free(D0, 2, OK)]);
    trace.push(ran(1, vec![event(D0, Trouble::Timeout, true)], &[D0]));
    trace
}

/// `d0` hangs until it is restored, and the restore frees its memory.
fn restored() -> Trace {
    let mut trace = hung();
    let end = trace.pop().unwrap();
    trace.truncate(trace.len() - 3);
    trace.extend([wait(D0, 1, LATE), end]);
    trace.extend([started(2, Command::Restore { device: D0 }), wait(D0, 1, OK)]);
    trace.extend([free(D0, 1, OK), free(D0, 2, OK), answers(None, &[])]);
    trace
}

fn answers(failed: Option<Trouble>, quarantined: &[Device]) -> Note {
    Note::Restored {
        command: 2,
        device: D0,
        failed,
        quarantined: quarantined.to_vec(),
    }
}

/// A task that writes both files, and a second one, in the order of `f38e3d1`.
fn tasks() -> Trace {
    let mut trace = Trace::new();
    for command in [1, 2] {
        let line = Command::Task {
            devices: vec![D0, D1],
            ready: true,
        };
        trace.extend([
            started(command, line),
            Note::Cleared { file: File::Result },
            Note::Cleared { file: File::Report },
            Note::Prepared { ready: true },
        ]);
        trace.extend(calm().into_iter().skip(1));
        trace.pop();
        trace.push(ran(command, vec![], &[]));
        for file in [File::Report, File::Result] {
            let content = (file == File::Result).then(|| content(command, vec![Some(c())]));
            trace.push(Note::Wrote { file, whole: true });
            trace.push(Note::Renamed { file, content });
        }
        trace.push(Note::Exited { command, code: 0 });
    }
    trace
}

fn content(command: u64, outputs: Vec<Option<Value>>) -> Content {
    Content {
        command,
        ok: true,
        outputs,
    }
}

fn checked(version: Version, recoveries: i64, trace: Trace) -> Vec<Check> {
    let at = |i: usize| SimTime::new(i as i64 + 1).unwrap();
    let observed = |(i, note)| TraceEvent::Observed(at(i), NodeId::of(1), note);
    let trace: Vec<_> = trace.into_iter().enumerate().map(observed).collect();
    check(&trace, &scenario(version, recoveries)).checks
}

/// Every message of the checks that fail, with the first word of the check's id before it.
fn said(version: Version, recoveries: i64, trace: Trace) -> Vec<String> {
    let checks = checked(version, recoveries, trace);
    let messages = checks.iter().flat_map(|c| {
        let id = c.id.split('-').next().unwrap();
        let of = move |v: &crate::scenario::report::Classified| format!("{id} {}", v.message);
        c.violations.iter().map(of)
    });
    messages.collect()
}

/// The trace with a change breaks exactly these checks, each with these words.
fn breaks(version: Version, trace: Trace, expected: &[&str]) {
    breaks_with(version, 2, trace, expected);
}

fn breaks_with(version: Version, recoveries: i64, trace: Trace, expected: &[&str]) {
    let said = said(version, recoveries, trace);
    let as_expected = said.len() == expected.len()
        && said.iter().zip(expected).all(|(message, words)| {
            let (id, words) = words.split_once(' ').unwrap();
            message.starts_with(&format!("{id} ")) && message.contains(words)
        });
    assert!(as_expected, "{version:?}: {said:#?} is not {expected:#?}");
}

/// The place of the first note that is this one.
fn at(trace: &Trace, note: &Note) -> usize {
    trace.iter().position(|n| n == note).unwrap()
}

/// Puts another note in the place of the first one like it.
fn instead(mut trace: Trace, old: Note, new: Note) -> Trace {
    let i = at(&trace, &old);
    trace[i] = new;
    trace
}

fn without(mut trace: Trace, note: Note) -> Trace {
    let i = at(&trace, &note);
    trace.remove(i);
    trace
}

/// Puts a note right before the first one like another.
fn before(mut trace: Trace, next: Note, note: Note) -> Trace {
    let i = at(&trace, &next);
    trace.insert(i, note);
    trace
}

const REPAIRED: Version = Version::Repaired;
const FOUND: Version = Version::Found;

#[test]
fn the_valid_traces_break_nothing() {
    for version in Version::ALL {
        for (name, trace) in [
            ("calm", calm()),
            ("hung", hung()),
            ("restored", restored()),
            ("tasks", tasks()),
        ] {
            // The older documents forbid what the repair allows: freeing after the work came back.
            let expected: &[&str] = match (name, version) {
                ("hung", Version::Found) => &["k4 d0 had a device fault in this run"],
                _ => &[],
            };
            breaks(version, trace, expected);
        }
    }
}

#[test]
fn the_kinds_and_what_was_not_exercised() {
    for version in Version::ALL {
        let checks = checked(version, 2, calm());
        let kinds: Vec<&str> = checks.iter().map(|c| c.kind).collect();
        let late = match version {
            Version::Found => HYPOTHESIS,
            Version::Repaired => INVARIANT,
        };
        assert_eq!(kinds[..7], [INVARIANT; 7]);
        assert_eq!(kinds[7..9], [late; 2]);
        assert_eq!(kinds[9..], [INVARIANT]);
        let seen: Vec<bool> = checks.iter().map(|c| c.observations > 0).collect();
        let expected = [
            true, true, false, false, true, true, false, false, false, false,
        ];
        assert_eq!(seen, expected);
    }
    let all = |trace| {
        let checks = checked(REPAIRED, 2, trace);
        let seen = checks.iter().filter(|c| c.observations > 0);
        seen.map(|c| c.id.split('-').next().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        all(hung()),
        ["k1", "k2", "k3", "k4", "k5", "k6", "k7", "k9"]
    );
    assert_eq!(all(tasks()), ["k1", "k2", "k5", "k6", "k8", "k10"]);
}

#[test]
fn k1_a_result_made_from_something_else() {
    for (outputs, words) in [
        (vec![Value::garbage()], "k1 returned ?(?)"),
        (vec![Value::given("a")], "k1 returned a(a)"),
        (vec![], "k1 returned none"),
    ] {
        let mut trace = calm();
        let end = Note::RunEnded {
            command: 1,
            ending: Ending::Ran {
                outputs,
                report: vec![],
            },
            quarantined: vec![],
        };
        *trace.last_mut().unwrap() = end;
        breaks(REPAIRED, trace, &[words]);
    }
}

#[test]
fn k1_a_late_result_that_is_used() {
    // `d0` comes back at the end of the run, and its result is read.
    let trace = before(hung(), free(D0, 1, OK), copy_out(D0, 2, OK));
    let words = "k1 b2 on d0 was read, the result of work that was given up on";
    breaks(REPAIRED, trace, &[words]);
    // The same in the next run.
    let mut trace = hung();
    trace.extend([started(2, both()), planned(0, D1), copy_out(D0, 2, OK)]);
    trace.push(ran(2, vec![], &[D0]));
    breaks(REPAIRED, trace, &[words]);
}

#[test]
fn k2_memory_that_unfinished_work_may_use() {
    // The input and the output are freed before the wait.
    for buffer in [1, 2] {
        let trace = without(calm(), free(D0, buffer, OK));
        let trace = before(trace, wait(D0, 1, OK), free(D0, buffer, OK));
        breaks(
            REPAIRED,
            trace,
            &[&format!(
                "k2 b{buffer} on d0 was freed, and t1 may still use it"
            )],
        );
    }
    // Both are written, and the output is read. An input may be read.
    for (note, expected) in [
        (copy_in(D0, 1), Some("k2 b1 on d0 was written")),
        (copy_in(D0, 2), Some("k2 b2 on d0 was written")),
        (copy_out(D0, 2, OK), Some("k2 b2 on d0 was read")),
        (copy_out(D0, 1, OK), None),
    ] {
        let trace = before(calm(), wait(D0, 1, OK), note);
        breaks(REPAIRED, trace, expected.as_slice());
    }
    // The device says no to a wait, and the memory is freed as if the work were over.
    let trace = without(hung(), wait(D0, 1, OK));
    let words = "k2 b1 on d0 was freed, and t1 may still use it";
    let other = "k2 b2 on d0 was freed, and t1 may still use it";
    let left = "k4 d0 had a device fault in this run, and then b1 was freed";
    breaks(REPAIRED, trace, &[words, other, left]);
    // Another device's work does not count.
    let trace = before(calm(), wait(D0, 1, OK), reserve(D1, 9));
    let trace = before(trace, wait(D0, 1, OK), free(D1, 9, OK));
    breaks(REPAIRED, trace, &[]);
}

#[test]
fn k3_a_run_that_gives_up_too_early() {
    let gives_up = |cause| {
        let mut trace = hung();
        *trace.last_mut().unwrap() = Note::RunEnded {
            command: 1,
            ending: Ending::Failed(cause),
            quarantined: vec![D0],
        };
        trace
    };
    let words = "k3 although d1 had no fault (with a fault: d0)";
    let no_device = Cause::NoDevice(Some(Trouble::Timeout));
    breaks(REPAIRED, gives_up(no_device), &[words]);
    let limit = Cause::TooManyRecoveries(Trouble::Timeout);
    breaks_with(REPAIRED, 1, gives_up(limit), &[words]);
    // Without a second try it has to end so, if it may not recover or may use no other device.
    let one_try = |cause| {
        let mut trace = gives_up(cause);
        let i = at(&trace, &planned(1, D1));
        trace.drain(i..i + 9);
        trace
    };
    breaks_with(REPAIRED, 0, one_try(limit), &[]);
    let mut trace = one_try(no_device);
    trace[0] = started(1, Command::Run { devices: vec![D0] });
    breaks(REPAIRED, trace, &[]);
}

#[test]
fn k3_a_run_that_gives_up_for_no_reason() {
    // Nothing failed.
    let ends = |command, cause| Note::RunEnded {
        command,
        ending: Ending::Failed(cause),
        quarantined: vec![],
    };
    let words = "k3 although d0+d1 had no fault (with a fault: none)";
    let mut trace = calm();
    *trace.last_mut().unwrap() = ends(1, Cause::TooManyRecoveries(Trouble::Timeout));
    breaks(REPAIRED, trace, &[words]);
    let mut trace = calm();
    trace.extend([started(2, both()), ends(2, Cause::NoDevice(None))]);
    breaks(REPAIRED, trace, &[words]);
    // A device that failed before the first try costs no recovery, so there is one left for nothing at all.
    let mut trace = restored();
    trace.truncate(at(&trace, &started(2, Command::Restore { device: D0 })) + 1);
    trace.extend([wait(D0, 1, LATE), answers(None, &[]), started(3, both())]);
    trace.extend([planned(0, D0), wait(D0, 1, ERROR), planned(0, D1)]);
    let limit = Cause::TooManyRecoveries(Trouble::DeviceError);
    trace.push(Note::RunEnded {
        command: 3,
        ending: Ending::Failed(limit),
        quarantined: vec![D0],
    });
    let words = "k3 although d1 had no fault (with a fault: d0)";
    // Command 1 needed a recovery and had none, which is no fault of command 3.
    breaks_with(REPAIRED, 0, trace, &[words]);
}

#[test]
fn k3_two_devices_that_fail_in_one_try() {
    // Both of the first two fail before the work is planned again. That is one recovery.
    let line = Command::Run {
        devices: vec![D0, D1, Device(2)],
    };
    let mut trace = vec![started(1, line), planned(0, D0), reserve(D0, 1)];
    for device in [D0, D1] {
        trace.push(called(device, Call::Reserve { buffer: None }, NO_MEMORY));
    }
    trace.push(free(D0, 1, OK));
    trace.push(Note::RunEnded {
        command: 1,
        ending: Ending::Failed(Cause::TooManyRecoveries(Trouble::OutOfMemory)),
        quarantined: vec![],
    });
    let words = "k3 although d2 had no fault (with a fault: d0+d1)";
    breaks_with(REPAIRED, 1, trace.clone(), &[words]);
    breaks_with(REPAIRED, 0, trace, &[]);
}

#[test]
fn k4_a_device_that_is_used_after_its_fault() {
    let words = "k4 d0 had a device fault in this run, and then";
    for (note, what) in [
        (copy_in(D0, 1), "b1 was written"),
        (submit(D0, 9, 1, 2), "c was submitted"),
        (free(D0, 1, OK), "b1 was freed"),
    ] {
        let trace = before(hung(), planned(1, D1), note.clone());
        let said = said(REPAIRED, 2, trace);
        let found = said
            .iter()
            .any(|m| m.starts_with(&words[..2]) && m.contains(what));
        assert!(found, "{note}: {said:?}");
    }
    let trace = before(hung(), planned(1, D1), reserve(D0, 9));
    let trace = before(trace, free(D0, 1, OK), free(D0, 9, OK));
    breaks(REPAIRED, trace, &[&format!("{words} memory was reserved")]);
    // A read is allowed: what can be saved is saved. Too little memory is no device fault.
    let trace = before(hung(), planned(1, D1), copy_out(D0, 1, OK));
    breaks(REPAIRED, trace, &[]);
    let none = Call::Reserve { buffer: None };
    let mut trace = vec![started(1, both()), planned(0, D0), reserve(D0, 1)];
    trace.extend([called(D0, none, NO_MEMORY), planned(1, D1)]);
    trace.extend(makes(D1, 1, 2));
    trace.extend([free(D1, 2, OK), free(D1, 3, OK), free(D0, 1, OK)]);
    trace.push(ran(1, vec![event(D0, Trouble::OutOfMemory, false)], &[]));
    for version in Version::ALL {
        breaks(version, trace.clone(), &[]);
    }
}

#[test]
fn k5_quarantine_without_a_fault_and_a_fault_without_it() {
    let mut trace = calm();
    *trace.last_mut().unwrap() = ran(1, vec![], &[D1]);
    breaks(
        REPAIRED,
        trace,
        &["k5 d1 is in quarantine, and it had no device fault"],
    );
    let mut trace = hung();
    *trace.last_mut().unwrap() = ran(1, vec![event(D0, Trouble::Timeout, true)], &[]);
    breaks(
        REPAIRED,
        trace,
        &["k5 d0 had a device fault, and it is not in quarantine"],
    );
    // A restore ends it, and only for its device.
    let trace = instead(restored(), answers(None, &[]), answers(None, &[D0]));
    breaks(
        REPAIRED,
        trace,
        &["k5 d0 is in quarantine, and it had no device fault"],
    );
    let trace = instead(
        restored(),
        started(2, Command::Restore { device: D0 }),
        started(2, both()),
    );
    let trace = instead(trace, answers(None, &[]), ran(2, vec![], &[]));
    let trace = before(trace, wait(D0, 1, OK), planned(0, D1));
    let said = said(REPAIRED, 2, trace);
    assert!(
        said[0].contains("d0 had a device fault, and it is not in quarantine"),
        "{said:?}"
    );
    // A wait that says "too little memory" is a device fault since the repair, and was none before.
    let mut trace = instead(hung(), wait(D0, 1, LATE), wait(D0, 1, NO_MEMORY));
    *trace.last_mut().unwrap() = ran(1, vec![event(D0, Trouble::OutOfMemory, true)], &[D0]);
    breaks(REPAIRED, trace.clone(), &[]);
    breaks(
        FOUND,
        trace,
        &["k5 d0 is in quarantine, and it had no device fault"],
    );
}

#[test]
fn k6_memory_that_is_forgotten() {
    let words = "k6 b2 on d0, taken by command 1, was not freed";
    breaks(REPAIRED, without(calm(), free(D0, 2, OK)), &[words]);
    // After the work came back, in the run and in the restore.
    breaks(REPAIRED, without(hung(), free(D0, 2, OK)), &[words]);
    breaks(REPAIRED, without(restored(), free(D0, 2, OK)), &[words]);
    // A device that refuses is asked again in the next command, and not for ever let off.
    let mut trace = instead(calm(), free(D0, 2, OK), free(D0, 2, ERROR));
    *trace.last_mut().unwrap() = ran(1, vec![event(D0, Trouble::DeviceError, true)], &[D0]);
    breaks(REPAIRED, trace.clone(), &[]);
    trace.push(started(2, Command::Restore { device: D0 }));
    let mut asked = trace.clone();
    asked.extend([free(D0, 2, OK), answers(None, &[])]);
    breaks(REPAIRED, asked, &[]);
    trace.push(answers(None, &[]));
    breaks(REPAIRED, trace, &[words]);
}

#[test]
fn k3_a_run_that_gives_up_in_its_last_try() {
    let limit = |command| Note::RunEnded {
        command,
        ending: Ending::Failed(Cause::TooManyRecoveries(Trouble::DeviceError)),
        quarantined: vec![],
    };
    // Two recoveries were allowed, and the third device was never asked.
    let line = Command::Run {
        devices: vec![D0, D1, Device(2)],
    };
    let mut trace = vec![started(1, line)];
    for (n, device) in [(0, D0), (1, D1)] {
        let none = Call::Reserve { buffer: None };
        trace.extend([planned(n, device), called(device, none, NO_MEMORY)]);
    }
    let mut gives_up = trace.clone();
    gives_up.push(limit(1));
    let words = "k3 although d2 had no fault (with a fault: d0+d1)";
    breaks(REPAIRED, gives_up, &[words]);
    trace.extend([planned(2, Device(2)), limit(1)]);
    breaks(REPAIRED, trace, &[words]);
    // All is done, and the only device fails while its memory is freed. The documents say that the run succeeds.
    let mut trace = calm();
    trace[0] = started(1, Command::Run { devices: vec![D0] });
    let i = at(&trace, &free(D0, 1, OK));
    trace[i] = free(D0, 1, ERROR);
    trace.truncate(i + 1);
    trace.push(Note::RunEnded {
        command: 1,
        ending: Ending::Failed(Cause::NoDevice(Some(Trouble::DeviceError))),
        quarantined: vec![D0],
    });
    let words = "k3 although its last try did not fail";
    for recoveries in [0, 2] {
        breaks_with(REPAIRED, recoveries, trace.clone(), &[words]);
    }
    // The only device fails while old memory is freed, before anything was done. Then the run has to end.
    let mut early = instead(calm(), free(D0, 2, OK), free(D0, 2, NO_MEMORY));
    *early.last_mut().unwrap() = ran(1, vec![event(D0, Trouble::OutOfMemory, false)], &[]);
    early.push(started(2, Command::Run { devices: vec![D0] }));
    early.extend([planned(0, D0), free(D0, 2, ERROR)]);
    early.push(Note::RunEnded {
        command: 2,
        ending: Ending::Failed(Cause::NoDevice(Some(Trouble::DeviceError))),
        quarantined: vec![D0],
    });
    breaks(REPAIRED, early, &[]);
    // The other device is healthy, and no recovery is left. A failed `free` is no failed try.
    trace[0] = started(1, both());
    let words = "k3 although d1 had no fault (with a fault: d0)";
    breaks_with(REPAIRED, 0, trace, &[words]);
}

#[test]
fn k6_memory_that_waits_for_a_later_try() {
    // Command 1 cannot free `b2`, and command 2 tries it once, at its start. It is refused, and the device does its work
    // after that. The documents say that it is tried again in the next command, and that nobody is told.
    let mut trace = instead(calm(), free(D0, 2, OK), free(D0, 2, NO_MEMORY));
    *trace.last_mut().unwrap() = ran(1, vec![event(D0, Trouble::OutOfMemory, false)], &[]);
    trace.extend([started(2, both()), planned(0, D0), free(D0, 2, NO_MEMORY)]);
    trace.extend(makes(D0, 2, 3));
    let own = [free(D0, 3, OK), free(D0, 4, OK)];
    let end = [
        ran(2, vec![], &[]),
        started(3, Command::Restore { device: D0 }),
    ];
    let mut good = trace.clone();
    good.extend(own.into_iter().chain(end.clone()));
    let mut forgotten = good.clone();
    good.extend([free(D0, 2, OK), answers(None, &[])]);
    breaks(REPAIRED, good, &[]);
    forgotten.push(answers(None, &[]));
    let words = "k6 b2 on d0, taken by command 1, was not freed";
    breaks(REPAIRED, forgotten, &[words]);
    // It is no excuse for the memory of command 2 itself.
    trace.extend([free(D0, 3, OK), end[0].clone()]);
    let words = "k6 b4 on d0, taken by command 2, was not freed";
    breaks(REPAIRED, trace, &[words]);
}

#[test]
fn k7_a_device_in_quarantine_or_without_memory() {
    // `d0` failed in command 1 and nobody restored it.
    let mut trace = hung();
    trace.extend([started(2, both()), planned(0, D0)]);
    trace.extend(makes(D0, 3, 5));
    trace.extend([free(D0, 5, OK), free(D0, 6, OK), ran(2, vec![], &[D0])]);
    let words = "k7 c was planned on d0, which was in quarantine";
    breaks(REPAIRED, trace.clone(), &[words]);
    let i = trace.iter().rposition(|n| *n == planned(0, D0)).unwrap();
    trace[i] = planned(0, D1);
    breaks(
        REPAIRED,
        trace,
        &["k7 d0 was used, which was in quarantine"],
    );
    // The recovery goes to it.
    let none = Call::Reserve { buffer: None };
    let mut trace = hung();
    trace.extend([started(2, both()), planned(0, D1)]);
    trace.extend([called(D1, none, NO_MEMORY), planned(1, D0)]);
    trace.extend(makes(D0, 7, 11));
    trace.extend([free(D0, 11, OK), free(D0, 12, OK)]);
    trace.push(ran(2, vec![event(D1, Trouble::OutOfMemory, false)], &[D0]));
    let words = "k7 c was planned on d0, which was in quarantine";
    breaks(REPAIRED, trace, &[words]);
    // Work of an earlier run has too little memory. That is no reason to leave the device alone in this one.
    let mut trace = hung();
    let i = at(&trace, &wait(D0, 1, OK));
    trace.drain(i..i + 3);
    trace.extend([
        started(2, Command::Restore { device: D0 }),
        wait(D0, 1, LATE),
    ]);
    trace.extend([
        answers(None, &[]),
        started(3, both()),
        wait(D0, 1, NO_MEMORY),
    ]);
    trace.push(planned(0, D0));
    trace.extend(makes(D0, 7, 11));
    trace.extend([free(D0, 11, OK), free(D0, 12, OK), ran(3, vec![], &[])]);
    let says = said(FOUND, 2, trace);
    assert!(!says.iter().any(|m| m.starts_with("k7")), "{says:?}");
    // It ran out of memory, and the same run uses it again.
    let mut trace = vec![started(1, both()), planned(0, D0)];
    let none = Call::Reserve { buffer: None };
    trace.extend([called(D0, none, NO_MEMORY), planned(1, D0)]);
    trace.extend(makes(D0, 1, 1));
    trace.extend([free(D0, 1, OK), free(D0, 2, OK)]);
    trace.push(ran(1, vec![event(D0, Trouble::OutOfMemory, false)], &[]));
    let words = "k7 c was planned on d0, which ran out of memory in this run";
    for version in Version::ALL {
        breaks(version, trace.clone(), &[words]);
    }
    let trace = instead(trace, planned(1, D0), planned(1, D1));
    let words = "k7 d0 was used, which ran out of memory in this run";
    breaks(REPAIRED, trace, &[words]);
}

#[test]
fn k7_a_device_that_was_not_allowed() {
    let mut trace = hung();
    trace[0] = started(1, Command::Run { devices: vec![D0] });
    let planned_there = "k7 c was planned on d1, which the caller did not allow";
    breaks(REPAIRED, trace.clone(), &[planned_there]);
    let i = at(&trace, &planned(1, D1));
    trace[i] = planned(1, D0);
    breaks(
        REPAIRED,
        trace,
        &["k7 d1 was used, which the caller did not allow"],
    );
}

#[test]
fn k8_a_result_file_that_is_not_of_this_task() {
    let last = |trace: &Trace, note: &Note| trace.iter().rposition(|n| n == note).unwrap();
    // The second task fails, and the first one's file is still there.
    let mut trace = tasks();
    let i = last(&trace, &Note::Cleared { file: File::Result });
    trace.remove(i);
    trace.truncate(i + 1);
    trace.push(Note::Prepared { ready: false });
    let failed = |code| Note::Exited { command: 2, code };
    let old = "k8 task 2 is over, and result.json says ok and belongs to task 1";
    let with = |end: Note| {
        let mut trace = trace.clone();
        trace.push(end);
        trace
    };
    breaks(REPAIRED, with(failed(1)), &[old]);
    let before = Step::Run;
    breaks(REPAIRED, with(Note::Killed { command: 2, before }), &[old]);
    // One that was killed before it did anything has nothing to answer for.
    let mut nothing = with(Note::Killed { command: 2, before });
    let started = nothing.len() - 3;
    nothing.drain(started..started + 2);
    breaks(REPAIRED, nothing, &[]);
    // The file does not hold what the run returned.
    let renamed = |outputs| Note::Renamed {
        file: File::Result,
        content: Some(content(1, outputs)),
    };
    for (outputs, words) in [
        (vec![None], "k8 says ok and holds null"),
        (vec![], "k8 says ok and holds none"),
        (vec![Some(Value::garbage())], "k8 says ok and holds ?(?)"),
    ] {
        let trace = instead(tasks(), renamed(vec![Some(c())]), renamed(outputs));
        breaks(REPAIRED, trace, &[words]);
    }
    // The exit status says something else.
    let exited = |code| Note::Exited { command: 1, code };
    let trace = instead(tasks(), exited(0), exited(1));
    breaks(
        REPAIRED,
        trace,
        &["k8 task 1 ended with exit status 1, and result.json says ok"],
    );
    let trace = without(tasks(), renamed(vec![Some(c())]));
    let words = "k8 task 1 ended with exit status 0, and result.json does not say ok";
    breaks(REPAIRED, trace, &[words]);
}

#[test]
fn k8_an_older_report_that_stays() {
    // The second task fails before its run. It has removed the older result and not the older report.
    let mut trace = tasks();
    let last = |trace: &Trace, note: &Note| trace.iter().rposition(|n| n == note).unwrap();
    let i = last(&trace, &Note::Cleared { file: File::Report });
    trace.truncate(i);
    let ends = |note: Note| {
        let mut trace = trace.clone();
        trace.push(note);
        trace
    };
    let words = "k8 task 2 is over, and an earlier task's report.txt is still there";
    let exited = Note::Exited {
        command: 2,
        code: 1,
    };
    breaks(REPAIRED, ends(exited), &[words]);
    // A kill may come before the task has removed it, and not later.
    let killed = |before| ends(Note::Killed { command: 2, before });
    breaks(REPAIRED, killed(Step::ClearReport), &[]);
    breaks(REPAIRED, killed(Step::Prepare), &[words]);
    // The task goes on to its end, with either exit status, and has never touched the older report.
    let mut trace = tasks();
    let i = last(&trace, &Note::Cleared { file: File::Report });
    trace.remove(i);
    let is_report = |n: &Note| matches!(n, Note::Renamed { file, .. } if *file == File::Report);
    let i = trace.iter().rposition(is_report).unwrap();
    trace.remove(i);
    breaks(REPAIRED, trace.clone(), &[words]);
    let is_result = |n: &Note| matches!(n, Note::Renamed { file, .. } if *file == File::Result);
    let i = trace.iter().rposition(is_result).unwrap();
    trace.remove(i);
    *trace.last_mut().unwrap() = Note::Exited {
        command: 2,
        code: 1,
    };
    breaks(REPAIRED, trace, &[words]);
}

#[test]
fn k10_an_exit_status_that_says_too_much() {
    // The run of the first task fails, and the task says that all is well.
    let failed = Note::RunEnded {
        command: 1,
        ending: Ending::Failed(Cause::NoDevice(None)),
        quarantined: vec![],
    };
    let status = "k10 task 1 ended with exit status 0, and its run did not succeed";
    let file = "k8 result.json of task 1 says ok and holds";
    let gives_up = "k3 the run ended with no-device";
    for version in Version::ALL {
        let trace = instead(tasks(), ran(1, vec![], &[]), failed.clone());
        breaks(version, trace, &[gives_up, file, status]);
    }
    // An output is infinite, which `result.json` cannot hold. The older documents do not speak of it.
    let infinite = Value::made("c", &[Value::given("a")], false);
    let ending = Ending::Ran {
        outputs: vec![c(), infinite],
        report: vec![],
    };
    let quarantined = vec![];
    let ran_so = Note::RunEnded {
        command: 1,
        ending,
        quarantined,
    };
    let trace = instead(tasks(), ran(1, vec![], &[]), ran_so);
    let words = "k10 task 1 ended with exit status 0, and an output cannot be written";
    let with_k10 = said(REPAIRED, 2, trace.clone());
    assert!(
        with_k10.iter().any(|m| m.contains(&words[4..])),
        "{with_k10:?}"
    );
    let without = said(FOUND, 2, trace);
    assert!(!without.iter().any(|m| m.starts_with("k10")), "{without:?}");
}

#[test]
fn k9_a_fault_that_nobody_is_told() {
    let ends = |report| {
        let mut trace = hung();
        *trace.last_mut().unwrap() = ran(1, report, &[D0]);
        trace
    };
    let (timeout, memory) = (Trouble::Timeout, Trouble::OutOfMemory);
    let missing = "k9 in command 1, d0 had a device fault, and the report does not name it";
    breaks(REPAIRED, ends(vec![]), &[missing]);
    let weak = "k9 in command 1, d0 had a device fault, and the report says only";
    breaks(REPAIRED, ends(vec![event(D0, timeout, false)]), &[weak]);
    let invented = "k9 in command 1, the report names d1, which had no fault";
    let report = vec![event(D0, timeout, true), event(D1, memory, false)];
    breaks(REPAIRED, ends(report), &[invented]);
    // Another fault than the one that it had. Before the repair nothing was promised about that.
    let other = "k9 in command 1, d0 had a device fault, and the report names another one";
    breaks(REPAIRED, ends(vec![event(D0, memory, true)]), &[other]);
    let says = said(FOUND, 2, ends(vec![event(D0, memory, true)]));
    assert!(!says.iter().any(|m| m.starts_with("k9")), "{says:?}");
    // It was only out of memory, and the report makes a device fault of it.
    let none = called(D1, Call::Reserve { buffer: None }, NO_MEMORY);
    let mut trace = before(calm(), free(D0, 1, OK), none);
    let more = "k9 in command 1, d1 was only out of memory, and the report says that it failed";
    for told in [event(D1, memory, true), event(D1, timeout, false)] {
        *trace.last_mut().unwrap() = ran(1, vec![told], &[]);
        breaks(REPAIRED, trace.clone(), &[more]);
    }
    // Too little memory.
    let trace = before(
        calm(),
        free(D0, 1, OK),
        called(D1, Call::Reserve { buffer: None }, NO_MEMORY),
    );
    let words = "k9 in command 1, d1 was out of memory, and the report does not name it";
    breaks(REPAIRED, trace, &[words]);
    // A restore answers for the device, and not for nothing.
    let fails = |failed, quarantined: &[Device]| {
        let trace = instead(restored(), wait(D0, 1, OK), wait(D0, 1, ERROR));
        let i = at(&trace, &started(2, Command::Restore { device: D0 }));
        let mut trace = trace;
        trace.truncate(i + 2);
        trace[i + 1] = wait(D0, 1, ERROR);
        trace.push(answers(failed, quarantined));
        trace
    };
    breaks(REPAIRED, fails(Some(Trouble::DeviceError), &[D0]), &[]);
    let silent = "k9 d0 failed again while it was restored, and command 2 answered ok";
    breaks(REPAIRED, fails(None, &[D0]), &[silent]);
    let another = "k9 command 2 answered timeout, and d0 had another fault";
    breaks(REPAIRED, fails(Some(timeout), &[D0]), &[another]);
    // Also if another device had that fault.
    let freed = called(
        D1,
        Call::Free { buffer: Buffer(90) },
        Answer::Refused(timeout),
    );
    let mut trace = fails(Some(timeout), &[D0, D1]);
    let end = trace.len() - 1;
    trace.insert(end, freed);
    let says = said(REPAIRED, 2, trace);
    assert!(says.iter().any(|m| m.contains(&another[3..])), "{says:?}");
    let trace = instead(restored(), answers(None, &[]), answers(Some(timeout), &[]));
    breaks(
        REPAIRED,
        trace,
        &["k9 command 2 answered timeout, and d0 had no fault"],
    );
    // Work that is still not back is no news.
    let mut trace = restored();
    let i = at(&trace, &started(2, Command::Restore { device: D0 }));
    trace.truncate(i + 1);
    trace.extend([wait(D0, 1, LATE), answers(None, &[])]);
    breaks(REPAIRED, trace, &[]);
}
