//! Negative controls for the run record's checks (ADR-0066 P1, ADR-0073): each place in `check.rs` that reports a
//! violation is shown to report one. The valid trace and the change to it are written by hand; the model did not
//! produce them. They show that a check speaks when its rule is broken, not that NeuralSurgeon or its model can break
//! the rule.

use super::check::check;
use super::{
    Cause, Command, Content, Dropped, End, Finding, Meta, Note, Rate, Record, RunRecords,
    Scheduler, Settings, Status, Step, Trained, Training, Unfinished, Version, When, Why,
};
use crate::core::{NodeId, SimTime};
use crate::network::TraceEvent;
use crate::scenario::report::{Check, HYPOTHESIS, INVARIANT};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

type Trace = Vec<Note>;

/// What a training with the cosine schedule does at a step, written out.
fn did(step: i64) -> Trained {
    let changes: [&[i64]; 4] = [&[], &[1], &[1, 2], &[1, 2, 3]];
    Trained {
        data: step,
        rate: Rate::Changed(changes[step as usize].to_vec()),
        random: step,
    }
}

/// Writes a file under a temporary name and renames it.
fn puts(trace: &mut Trace, command: u64, path: &str, content: Content) {
    let temporary = format!("{path}.{command}.tmp");
    trace.extend([
        Note::Opened {
            command,
            path: temporary.clone(),
        },
        Note::Wrote {
            command,
            path: temporary.clone(),
            content,
            ok: true,
        },
        Note::Renamed {
            command,
            from: temporary,
            to: path.into(),
            ok: true,
        },
    ]);
}

fn started(trace: &mut Trace, command: u64, line: Command) {
    trace.push(Note::Started { command, line });
}

fn exited(trace: &mut Trace, command: u64, why: Why) {
    let code = 0;
    trace.push(Note::Exited { command, code, why });
}

fn snapshot(command: u64, step: i64) -> Content {
    Content::Snapshot {
        command,
        step,
        saved: Rc::new(Training {
            weights: (0..=step).map(did).collect(),
            rate: did(step).rate,
            calls: step,
            random: step + 1,
        }),
    }
}

/// The end of a training: its numbers, `meta.json`, the detectors and what they found.
fn closes(trace: &mut Trace, command: u64, dir: &str, first: i64, findings: Vec<Finding>) {
    for kind in ["stats", "scalars"] {
        let rows = Content::Rows {
            command,
            first,
            last: 3,
        };
        puts(trace, command, &format!("runs/{dir}/{kind}/part-0"), rows);
    }
    let meta = Meta {
        command,
        status: Status::Ok,
        steps: 4,
        dropped: Dropped::default(),
    };
    let path = format!("runs/{dir}/meta.json");
    puts(trace, command, &path, Content::Meta(meta));
    trace.push(Note::Analyzed {
        command,
        dir: dir.into(),
        findings: findings.clone(),
    });
    let path = format!("runs/{dir}/findings.json");
    puts(trace, command, &path, Content::Findings(findings));
    exited(trace, command, Why::Done);
}

fn registers(trace: &mut Trace, command: u64, adapter: &str, version: i64) {
    let line = Command::Register {
        adapter: adapter.into(),
        name: Some("a".into()),
    };
    started(trace, command, line);
    let temporary = format!("registry/files/{adapter}.tmp");
    trace.extend([
        Note::CopyMade {
            command,
            path: temporary.clone(),
            ok: true,
        },
        Note::CopyFilled {
            command,
            path: temporary.clone(),
            adapter: adapter.into(),
            ok: true,
        },
        Note::Renamed {
            command,
            from: temporary,
            to: format!("registry/files/{adapter}"),
            ok: true,
        },
    ]);
    let record = Record {
        adapter: adapter.into(),
        name: Some("a".into()),
        version: Some(version),
    };
    let path = format!("registry/adapters/{adapter}.json");
    puts(trace, command, &path, Content::Record(record.clone()));
    exited(trace, command, Why::Registered(record));
}

/// Command 1 trains four steps in `r`, with a snapshot at 1 and one at 2 that has no second file. Command 2 goes on
/// from 1 in `q`, and says so; its detectors find something. Commands 3 and 4 register two adapters.
fn valid() -> Trace {
    let mut trace = Trace::new();
    let made = true;
    started(
        &mut trace,
        1,
        Command::Train {
            run: "r".into(),
            end: None,
        },
    );
    let dir = "r".to_string();
    trace.push(Note::DirReady {
        command: 1,
        dir,
        made,
    });
    for step in 0..4 {
        let with = did(step);
        trace.push(Note::Stepped {
            command: 1,
            step,
            with,
        });
        if step == 1 || step == 2 {
            let path = format!("runs/r/snapshots/step-{step}");
            puts(&mut trace, 1, &path, snapshot(1, step));
        }
        if step == 1 {
            let state = Content::State {
                command: 1,
                step,
                calls: 2,
                rate: Some(did(2).rate),
                unfinished: None,
            };
            puts(&mut trace, 1, "runs/r/snapshots/state-1", state);
        }
    }
    closes(&mut trace, 1, "r", 0, Vec::new());

    let line = Command::Resume {
        from: "r".into(),
        step: None,
        run: "q".into(),
        end: None,
    };
    started(&mut trace, 2, line);
    trace.extend([
        Note::Listed {
            command: 2,
            run: "r".into(),
            asked: None,
            chosen: Some(1),
            warned: true,
        },
        Note::Loaded {
            command: 2,
            path: "runs/r/snapshots/step-1".into(),
            ok: true,
        },
        Note::Loaded {
            command: 2,
            path: "runs/r/snapshots/state-1".into(),
            ok: true,
        },
        Note::DirReady {
            command: 2,
            dir: "q".into(),
            made,
        },
    ]);
    for step in 2..4 {
        let with = did(step);
        trace.push(Note::Stepped {
            command: 2,
            step,
            with,
        });
    }
    closes(&mut trace, 2, "q", 2, vec![Finding::BadStep(3)]);

    registers(&mut trace, 3, "x", 1);
    registers(&mut trace, 4, "y", 2);
    trace
}

fn checks_at(trace: Trace, version: Version) -> Vec<Check> {
    let settings = Settings {
        version,
        steps: 4,
        scheduler: Scheduler::Cosine,
        snapshot_every: 1,
        keep_snapshots: 9,
        flush_every: 9,
        queue: 9,
        bad_step: Some(3),
    };
    let events: Vec<TraceEvent<RunRecords>> = trace
        .into_iter()
        .enumerate()
        .map(|(i, note)| TraceEvent::Observed(SimTime::at(i as u64), NodeId::of(1), note))
        .collect();
    check(&events, &settings, 0).checks
}

fn checks(trace: Trace) -> Vec<Check> {
    checks_at(trace, Version::Repaired)
}

fn failures(checks: &[Check]) -> BTreeMap<&'static str, Vec<String>> {
    checks
        .iter()
        .filter(|c| !c.violations.is_empty())
        .map(|c| {
            let messages = c.violations.iter().map(|v| v.message.clone());
            (c.id, messages.collect())
        })
        .collect()
}

/// Changes every note that `change` takes; there must be one.
fn alter(trace: &mut Trace, mut change: impl FnMut(&mut Note) -> bool) {
    let changed = trace.iter_mut().filter_map(|n| change(n).then_some(()));
    assert!(changed.count() > 0, "nothing to change");
}

/// Changes what one file says when it is written.
fn rewrite(trace: &mut Trace, of: &str, change: impl Fn(&mut Content)) {
    alter(trace, |note| match note {
        Note::Wrote { path, content, .. } if path.starts_with(of) => {
            change(content);
            true
        }
        _ => false,
    });
}

/// The check, a part of its message, the other checks that must fail with it, and the change.
type Control = (
    &'static str,
    &'static str,
    &'static [&'static str],
    fn(&mut Trace),
);

const CONTROLS: [Control; 10] = [
    (
        "n1-final-name-is-complete",
        "runs/q/findings.json is not complete",
        &[],
        |t| {
            let start = "runs/q/findings.json";
            t.retain(|n| !matches!(n, Note::Wrote { path, .. } if path.starts_with(start)));
        },
    ),
    // The snapshot holds the weights of a training that did step 1 with the first rate.
    (
        "n2-resumed-as-uninterrupted",
        "not what the first 2 steps of an uninterrupted training give",
        &[],
        |t| {
            rewrite(t, "runs/r/snapshots/step-1", |content| {
                if let Content::Snapshot { saved, .. } = content {
                    Rc::make_mut(saved).weights[1].rate = did(0).rate;
                }
            })
        },
    ),
    // T1: the first step after the snapshot has the rate from before the scheduler's step.
    (
        "n2-resumed-as-uninterrupted",
        "command 2 goes on from snapshot 1 and does step 2",
        &[],
        |t| {
            alter(t, |note| match note {
                Note::Stepped {
                    command: 2,
                    step: 2,
                    with,
                } => {
                    with.rate = did(1).rate;
                    true
                }
                _ => false,
            })
        },
    ),
    (
        "n3-newest-complete-snapshot",
        "used snapshot 1 of r and said nothing; the newest is 2, the newest complete one 1",
        &[],
        |t| {
            alter(t, |note| match note {
                Note::Listed { warned, .. } => {
                    *warned = false;
                    true
                }
                _ => false,
            })
        },
    ),
    (
        "n4-missing-steps-are-counted",
        "the numbers of 1 step (3) are missing from q, and its meta.json counts 0",
        &[],
        |t| {
            rewrite(t, "runs/q/scalars/", |content| {
                if let Content::Rows { last, .. } = content {
                    *last = 2;
                }
            })
        },
    ),
    // The detectors read the run before its numbers are written.
    (
        "n5-clean-means-all-was-seen",
        "r is ok and has no findings, and its detectors never saw 4 steps (0-3)",
        &[],
        |t| {
            let at = |t: &Trace, want: fn(&Note) -> bool| t.iter().position(want).unwrap();
            let analyzed = at(t, |n| matches!(n, Note::Analyzed { command: 1, .. }));
            let note = t.remove(analyzed);
            let rows = at(
                t,
                |n| matches!(n, Note::Opened { path, .. } if path.starts_with("runs/r/stats/")),
            );
            t.insert(rows, note);
        },
    ),
    (
        "n6-one-run-per-directory",
        "commands 1 and 2 both record in r",
        &[],
        |t| {
            alter(t, |note| match note {
                Note::DirReady {
                    command: 2, dir, ..
                }
                | Note::Analyzed {
                    command: 2, dir, ..
                } => {
                    *dir = "r".into();
                    true
                }
                _ => false,
            })
        },
    ),
    (
        "n7-registered-is-there",
        "a@1=y and a@1=x have the same name and version",
        &[],
        |t| {
            t.truncate(
                t.iter()
                    .position(|n| matches!(n, Note::Started { command: 4, .. }))
                    .unwrap(),
            );
            registers(t, 4, "y", 1);
        },
    ),
    (
        "n7-registered-is-there",
        "command 3 reported a@3=x, and the registry does not have it",
        &[],
        |t| {
            alter(t, |note| match note {
                Note::Exited {
                    command: 3,
                    why: Why::Registered(record),
                    ..
                } => {
                    record.version = Some(3);
                    true
                }
                _ => false,
            })
        },
    ),
    (
        "n8-adapter-has-its-files",
        "a@2=y is registered, and its files are not there",
        &[],
        |t| {
            t.push(Note::Removed {
                command: 4,
                path: "registry/files/y".into(),
                there: true,
            })
        },
    ),
];

#[test]
fn the_valid_trace_exercises_every_check_and_breaks_none() {
    let checks = checks(valid());
    assert_eq!(failures(&checks), BTreeMap::new());
    for check in &checks {
        assert!(check.observations > 0, "{} is not exercised", check.id);
    }
}

#[test]
fn every_check_fails_on_a_trace_changed_to_break_it() {
    for (id, says, also, change) in CONTROLS {
        let mut trace = valid();
        change(&mut trace);
        let failed = failures(&checks(trace));
        let own = failed.get(id).cloned().unwrap_or_default();
        let hits = own.iter().filter(|m| m.contains(says)).count();
        assert_eq!(hits, 1, "{id}: {says:?} in {failed:?}");
        let expected: BTreeSet<&str> = also.iter().copied().chain([id]).collect();
        let ids: BTreeSet<&str> = failed.keys().copied().collect();
        assert_eq!(ids, expected, "{says}: {failed:?}");
    }
}

#[test]
fn no_check_and_no_reporting_place_is_without_a_control() {
    let covered: BTreeSet<&str> = CONTROLS.iter().map(|c| c.0).collect();
    let reported: BTreeSet<&str> = checks(valid()).iter().map(|c| c.id).collect();
    assert_eq!(covered, reported);
    let source: String = include_str!("check.rs").split_whitespace().collect();
    // The two more are in `n2_asks_whether_the_warning_was_needed` and `n2_asks_whether_the_user_was_told`.
    assert_eq!(source.matches("tally.fail(").count(), CONTROLS.len() + 2);
}

/// Files of another adapter are not an adapter's own.
#[test]
fn an_adapter_with_the_files_of_another_breaks_n8() {
    let mut trace = valid();
    alter(&mut trace, |note| match note {
        Note::CopyFilled {
            command: 4,
            adapter,
            ..
        } => {
            *adapter = "x".into();
            true
        }
        _ => false,
    });
    let failed = failures(&checks(trace));
    assert_eq!(
        failed.keys().collect::<Vec<_>>(),
        [&"n8-adapter-has-its-files"]
    );
}

/// A run that counts what it lost breaks nothing, and neither does one that says itself that it is not over.
#[test]
fn n4_asks_only_what_a_run_says_of_itself() {
    for (steps, status, fails) in [
        (0, Status::Ok, true),
        (0, Status::Error, true),
        (1, Status::Ok, false),
        (0, Status::Running, false),
    ] {
        let mut trace = valid();
        rewrite(&mut trace, "runs/q/scalars/", |content| {
            if let Content::Rows { last, .. } = content {
                *last = 2;
            }
        });
        rewrite(&mut trace, "runs/q/meta.json", |content| {
            if let Content::Meta(meta) = content {
                meta.dropped.steps = steps;
                meta.status = status;
            }
        });
        let failed = failures(&checks(trace));
        assert_eq!(
            failed.contains_key("n4-missing-steps-are-counted"),
            fails,
            "{steps} {status:?}"
        );
    }
}

/// Two checks were not promised at the older commit, and one at neither; a failure of them there was a question, not a broken promise.
#[test]
fn a_check_is_an_invariant_only_where_the_documents_promise_it() {
    let kinds = |version| -> Vec<bool> {
        let checks = checks_at(valid(), version);
        assert!(checks
            .iter()
            .all(|c| [INVARIANT, HYPOTHESIS].contains(&c.kind)));
        checks.iter().map(|c| c.kind == INVARIANT).collect()
    };
    assert_eq!(
        kinds(Version::Found),
        [true, true, true, false, false, false, true, true]
    );
    assert_eq!(
        kinds(Version::Repaired),
        [true, true, true, true, false, true, true, true]
    );
    assert_eq!(kinds(Version::Settled), [true; 8]);
    assert_eq!(kinds(Version::Kept), [true; 8]);
}

/// One place in `check.rs` can have several reasons to speak. These are the ones that no control above uses.
#[test]
fn every_reason_of_n2_and_n7_is_enough() {
    let fails = |change: fn(&mut Trace)| {
        let mut trace = valid();
        change(&mut trace);
        failures(&checks(trace))
    };
    // The step is skipped, and with it goes nothing else that is wrong.
    let failed = fails(|t| {
        t.retain(|n| {
            !matches!(
                n,
                Note::Stepped {
                    command: 2,
                    step: 2,
                    ..
                }
            )
        })
    });
    assert!(
        failed["n2-resumed-as-uninterrupted"][0].contains("does step 3"),
        "{failed:?}"
    );
    // Only the random numbers are others, and only the data.
    for change in [
        |with: &mut Trained| with.random += 1,
        |with: &mut Trained| with.data += 1,
    ] {
        let mut trace = valid();
        alter(&mut trace, |note| match note {
            Note::Stepped {
                command: 2,
                step: 3,
                with,
            } => {
                change(with);
                true
            }
            _ => false,
        });
        let failed = failures(&checks(trace));
        assert_eq!(
            failed.keys().collect::<Vec<_>>(),
            [&"n2-resumed-as-uninterrupted"]
        );
    }
    // An adapter that was reported is gone when the next record is written.
    let failed = fails(|t| {
        let next = "registry/adapters/x.json";
        let other = Record {
            adapter: "x".into(),
            name: Some("a".into()),
            version: Some(7),
        };
        puts(t, 5, next, Content::Record(other));
    });
    assert!(
        failed["n7-registered-is-there"][0]
            .contains("command 3 reported a@1=x, and the registry does not have it"),
        "{failed:?}"
    );
}

/// A run is analyzed while it goes on, and what was found then is still there when it has ended.
#[test]
fn findings_from_before_the_end_break_n5_when_the_process_is_gone() {
    let mut trace = valid();
    let stepped = |n: &Note| {
        matches!(
            n,
            Note::Stepped {
                command: 1,
                step: 1,
                ..
            }
        )
    };
    let at = trace.iter().position(stepped).unwrap();
    let mut live = Trace::new();
    started(&mut live, 5, Command::Analyze { run: "r".into() });
    let dir = "r".to_string();
    let findings = Vec::new();
    live.push(Note::Analyzed {
        command: 5,
        dir,
        findings,
    });
    let path = "runs/r/findings.json";
    puts(&mut live, 5, path, Content::Findings(Vec::new()));
    exited(&mut live, 5, Why::Done);
    trace.splice(at..at, live);
    // The run's own findings replace the old ones.
    assert_eq!(failures(&checks(trace.clone())), BTreeMap::new());
    let last = |n: &Note| matches!(n, Note::Renamed { command: 1, to, .. } if to == path);
    trace.remove(trace.iter().position(last).unwrap());
    let failed = failures(&checks(trace));
    assert_eq!(
        failed.keys().collect::<Vec<_>>(),
        [&"n5-clean-means-all-was-seen"]
    );
}

/// Since the last repair a warning is enough for `n2`, but only this one, only for the rate, only for whom it was given
/// and what goes on from there, and only if the training that ended was too short to tell.
#[test]
fn n2_is_silent_only_after_the_warning_that_nothing_tells() {
    let changed = |left: Option<Unfinished>, of: u64, change: fn(&mut Trained)| {
        let mut trace = valid();
        alter(&mut trace, |note| match note {
            Note::Stepped {
                command: 2,
                step: 2,
                with,
            } => {
                change(with);
                true
            }
            _ => false,
        });
        let loaded = |n: &Note| matches!(n, Note::Loaded { command: 2, .. });
        let at = trace.iter().position(loaded).unwrap();
        trace.splice(
            at..at,
            left.map(|left| Note::EndedEarly {
                command: of,
                step: 1,
                left,
                rate: did(1).rate,
            }),
        );
        trace
    };
    let fails = |trace| {
        failures(&checks_at(trace, Version::Settled)).contains_key("n2-resumed-as-uninterrupted")
    };
    let rate: fn(&mut Trained) = |with| with.rate = did(1).rate;
    let unknown = Some(Unfinished::Unknown);
    assert!(fails(changed(None, 2, rate)));
    assert!(fails(changed(Some(Unfinished::Missing), 2, rate)));
    assert!(!fails(changed(unknown, 2, rate)));
    assert!(fails(changed(unknown, 2, |with| with.data = 1)));
    assert!(fails(changed(unknown, 2, |with| with.random = 1)));
    // One call was missing, and no more.
    assert!(fails(changed(unknown, 2, |with| with.rate = did(0).rate)));
    assert!(fails(changed(unknown, 2, |with| with.rate = did(3).rate)));
    // Command 1 made the snapshot that command 2 goes on from; command 3 has nothing to do with it.
    assert!(!fails(changed(unknown, 1, rate)));
    assert!(fails(changed(unknown, 3, rate)));
}

/// The warning that nothing tells is wrong for a training that did three steps, unless its loop was left in a way that
/// looks like a normal end. A `break` within the first two steps is silent, as the README says; an error is not. At
/// `afa2700` the README says that after a later error it only warns, however many steps there were.
#[test]
fn n2_asks_whether_the_warning_was_needed() {
    let fails = |version, by: Cause, done: i64, warned: bool, rate: i64| {
        let after = done - 1;
        let line = |command: u64, line| Note::Started { command, line };
        let run = || "r".to_string();
        let mut trace = vec![line(
            1,
            Command::Train {
                run: run(),
                end: Some(End { after, by }),
            },
        )];
        let made = Note::DirReady {
            command: 1,
            dir: run(),
            made: true,
        };
        trace.push(made);
        let stepped = |command, step, with| Note::Stepped {
            command,
            step,
            with,
        };
        trace.extend((0..done).map(|k| stepped(1, k, did(k))));
        let saved = Training {
            weights: (0..done).map(did).collect(),
            rate: did(after).rate,
            calls: after,
            random: done,
        };
        let path = format!("runs/r/snapshots/step-{after}");
        let snapshot = Content::Snapshot {
            command: 1,
            step: after,
            saved: Rc::new(saved),
        };
        puts(&mut trace, 1, &path, snapshot);
        let from = run();
        trace.push(line(
            2,
            Command::Resume {
                from,
                step: None,
                run: "q".into(),
                end: None,
            },
        ));
        trace.push(Note::Loaded {
            command: 2,
            path,
            ok: true,
        });
        trace.extend(warned.then(|| Note::EndedEarly {
            command: 2,
            step: after,
            left: Unfinished::Unknown,
            rate: did(after).rate,
        }));
        let with = Trained {
            rate: did(rate).rate,
            ..did(done)
        };
        trace.push(stepped(2, done, with));
        !failures(&checks_at(trace, version)).is_empty()
    };
    for (version, by) in [Version::Settled, Version::Kept]
        .into_iter()
        .flat_map(|v| Cause::ALL.map(|by| (v, by)))
    {
        let fails = |done, warned, rate| fails(version, by, done, warned, rate);
        let warns = by == Cause::Break || version.kept() && by == Cause::LateError;
        // Exact, and nothing said.
        assert!(!fails(3, false, 3), "{by:?}");
        // Not exact: the warning excuses it, and its absence only for an early `break`.
        assert!(!fails(2, true, 1), "{by:?}");
        assert_eq!(fails(2, false, 1), by != Cause::Break, "{by:?}");
        assert!(fails(3, false, 2), "{by:?}");
        // Three steps are enough to tell.
        assert_eq!(fails(3, true, 2), !warns, "{version:?} {by:?}");
    }
}

/// If the second file of a snapshot says that the loop was cut short, who goes on from it has to be told: they would make
/// the step themselves. And a `break` excuses only what goes on from its own last snapshot.
#[test]
fn n2_asks_whether_the_user_was_told() {
    let fails = |written: Option<Unfinished>, said: Option<Unfinished>, version| {
        let mut trace = valid();
        rewrite(
            &mut trace,
            "runs/r/snapshots/state-1",
            |content| match content {
                Content::State { unfinished, .. } => *unfinished = written,
                _ => unreachable!(),
            },
        );
        let loaded = |n: &Note| matches!(n, Note::Loaded { command: 2, .. });
        let at = trace.iter().position(loaded).unwrap() + 1;
        trace.splice(
            at..at,
            said.map(|left| Note::EndedEarly {
                command: 2,
                step: 1,
                left,
                rate: did(2).rate,
            }),
        );
        failures(&checks_at(trace, version))
            .into_keys()
            .collect::<Vec<_>>()
    };
    let missing = Some(Unfinished::Missing);
    let settled = Version::Settled;
    assert_eq!(fails(None, None, settled), [""; 0]);
    assert_eq!(fails(missing, missing, settled), [""; 0]);
    assert_eq!(
        fails(missing, None, settled),
        ["n2-resumed-as-uninterrupted"]
    );

    // Command 1 is left by a `break` after its second step. Command 2 goes on from step 1, or from step 0.
    let from = |snapshot: i64| {
        let mut trace = valid();
        let end = Some(End {
            after: 1,
            by: Cause::Break,
        });
        let line = Command::Train {
            run: "r".into(),
            end,
        };
        trace[0] = Note::Started { command: 1, line };
        trace.retain(|n| {
            !matches!(
                n,
                Note::Stepped {
                    command: 1,
                    step: 2..,
                    ..
                }
            )
        });
        if snapshot == 0 {
            let at = trace
                .iter()
                .position(|n| matches!(n, Note::Loaded { command: 2, .. }))
                .unwrap();
            trace[at] = Note::Loaded {
                command: 2,
                path: "runs/r/snapshots/step-0".into(),
                ok: true,
            };
            let mut made = Trace::new();
            puts(
                &mut made,
                1,
                "runs/r/snapshots/step-0",
                self::snapshot(1, 0),
            );
            trace.splice(at..at, made);
            let with = did(1);
            trace.insert(
                at + 5,
                Note::Stepped {
                    command: 2,
                    step: 1,
                    with,
                },
            );
        }
        let late = |n: &mut Note| match n {
            Note::Stepped {
                command: 2,
                step: 3,
                with,
            } => {
                with.rate = did(2).rate;
                true
            }
            _ => false,
        };
        alter(&mut trace, late);
        failures(&checks_at(trace, settled)).contains_key("n2-resumed-as-uninterrupted")
    };
    assert!(!from(1));
    assert!(from(0));
}

/// Since the last repair `n5` speaks when someone reads the wrong findings, and waits for an analysis that may still
/// remove them.
#[test]
fn n5_asks_what_a_reader_finds_and_what_stays() {
    let path = || "runs/r/findings.json".to_string();
    // Command 5 began when the run had done one step, and writes what it found when the run is over.
    let build = |after: Vec<Note>| {
        let mut trace = valid();
        let stepped = |n: &Note| {
            matches!(
                n,
                Note::Stepped {
                    command: 1,
                    step: 1,
                    ..
                }
            )
        };
        let at = trace.iter().position(stepped).unwrap();
        let line = Command::Analyze { run: "r".into() };
        let analyzed = Note::Analyzed {
            command: 5,
            dir: "r".into(),
            findings: Vec::new(),
        };
        trace.splice(at..at, [Note::Started { command: 5, line }, analyzed]);
        let ends = |n: &Note| matches!(n, Note::Exited { command: 1, .. });
        let at = trace.iter().position(ends).unwrap();
        let mut late = Trace::new();
        puts(&mut late, 5, &path(), Content::Findings(Vec::new()));
        trace.splice(at..at, late);
        trace.extend(after);
        trace
    };
    let n5 = "n5-clean-means-all-was-seen";
    let overtaken = |after: Vec<Note>, version| {
        let failed = failures(&checks_at(build(after), version));
        assert!(failed.keys().all(|id| *id == n5));
        !failed.is_empty()
    };
    let reads = |path| Note::ReadBack {
        command: 6,
        path,
        there: true,
    };
    let removed = || Note::Removed {
        command: 5,
        path: path(),
        there: true,
    };
    let killed = || Note::Killed {
        command: 5,
        when: When::Before,
        step: Step::ReadStatus,
        number: 3,
    };
    let settled = Version::Settled;
    assert!(!overtaken(vec![], settled)); // the analysis is still at work
    assert!(!overtaken(vec![removed(), killed()], settled));
    assert!(overtaken(vec![killed()], settled));
    assert!(overtaken(vec![reads(path()), removed(), killed()], settled));
    assert!(!overtaken(vec![reads("runs/r/meta.json".into())], settled));
    assert!(!overtaken(vec![removed(), reads(path())], settled));
    // Before that, whoever ended was the last word.
    assert!(overtaken(vec![], Version::Repaired));
    // The promise is as good for a run that ended in an error, and for findings that are there. Then a step that was
    // never recorded can be one of them.
    for (status, found, recorded, version, fails) in [
        (Status::Ok, true, true, settled, true),
        (Status::Error, false, true, settled, true),
        (Status::Error, true, true, settled, true),
        (Status::Running, false, true, settled, false),
        (Status::Ok, true, false, settled, false), // that they are lost is what it found
        (Status::Ok, false, false, settled, true),
        (Status::Ok, true, true, Version::Repaired, false),
        (Status::Error, false, true, Version::Repaired, false),
    ] {
        let mut trace = build(vec![killed()]);
        rewrite(&mut trace, "runs/r/meta.json", |content| match content {
            Content::Meta(meta) => meta.status = status,
            _ => unreachable!(),
        });
        if found {
            let content = |c: &mut Content| *c = Content::Findings(vec![Finding::LostRecords]);
            rewrite(&mut trace, "runs/r/findings.json.5", content);
        }
        if !recorded {
            trace.retain(|n| !matches!(n, Note::Renamed { to, .. } if to.starts_with("runs/r/s") && to.contains("/part-")));
        }
        let failed = failures(&checks_at(trace, version));
        let what = format!("{status:?} {found} {recorded} {version:?}: {failed:?}");
        assert_eq!(failed.contains_key(n5), fails, "{what}");
    }
    // Another finding does not say that steps are lost.
    let mut trace = build(vec![killed()]);
    trace.retain(|n| !matches!(n, Note::Renamed { to, .. } if to.starts_with("runs/r/s") && to.contains("/part-")));
    let other = |c: &mut Content| *c = Content::Findings(vec![Finding::BadStep(1)]);
    rewrite(&mut trace, "runs/r/findings.json.5", other);
    assert!(failures(&checks_at(trace, settled)).contains_key(n5));
}

/// The README of `afa2700` says that Ctrl-C within `scheduler.step()` is not noticed: the call was counted, and never
/// changed the rate. That excuses this one call, in what goes on from that snapshot, and nothing else.
#[test]
fn n2_excuses_only_the_call_that_was_interrupted() {
    // Command 1 is left after step 1 and its second call; command 2 goes on from there with steps 2 and 3.
    let fails = |version, by: Option<Cause>, after: i64, rates: [&[i64]; 2]| {
        let mut trace = valid();
        let end = by.map(|by| End { after, by });
        let line = Command::Train {
            run: "r".into(),
            end,
        };
        trace[0] = Note::Started { command: 1, line };
        rewrite(
            &mut trace,
            "runs/r/snapshots/state-1",
            |content| match content {
                Content::State { calls, .. } => *calls = 2,
                _ => unreachable!(),
            },
        );
        alter(&mut trace, |n| match n {
            Note::Stepped {
                command: 2,
                step,
                with,
            } => {
                with.rate = Rate::Changed(rates[*step as usize - 2].to_vec());
                true
            }
            _ => false,
        });
        let failed = failures(&checks_at(trace, version));
        assert!(failed.keys().all(|id| id.starts_with("n2")), "{failed:?}");
        !failed.is_empty()
    };
    let (kept, interrupt) = (Version::Kept, Some(Cause::Interrupt));
    let lost: [&[i64]; 2] = [&[1], &[1, 3]];
    assert!(!fails(kept, interrupt, 1, lost));
    assert!(!fails(kept, interrupt, 1, [&[1, 2], &[1, 2, 3]]));
    // Older documents do not say it, and no other end has it.
    assert!(fails(Version::Settled, interrupt, 1, lost));
    assert!(fails(kept, None, 1, lost));
    assert!(fails(kept, Some(Cause::Error), 1, lost));
    // It was interrupted after another step than that of the snapshot.
    assert!(fails(kept, interrupt, 2, lost));
    // Another call is missing, or one more.
    assert!(fails(kept, interrupt, 1, [&[2], &[2, 3]]));
    assert!(fails(kept, interrupt, 1, [&[1], &[1]]));
    assert!(fails(kept, interrupt, 1, [&[], &[3]]));
}

/// `docs/FORMAT.md` of `afa2700` leaves one moment, and `n5` excuses no other: a run that comes to its last heartbeat
/// without having had one for longer than an analysis waits, and an analysis that found it like that.
#[test]
fn n5_excuses_only_the_moment_that_the_documents_name() {
    let findings = || "runs/r/findings.json".to_string();
    let analysis = |n: Note| vec![n];
    let removed = |command| Note::Removed {
        command,
        path: findings(),
        there: false,
    };
    let killed = |command| Note::Killed {
        command,
        when: When::Before,
        step: Step::RemoveFindings,
        number: 3,
    };
    let left = |command| Note::Exited {
        command,
        code: 0,
        why: Why::Done,
    };
    let read = Note::ReadBack {
        command: 6,
        path: findings(),
        there: true,
    };
    let beat = |ok| Note::Beat {
        command: 1,
        ok,
        taken: None,
    };
    let last_beat = |ok, taken| Note::Beat {
        command: 1,
        ok,
        taken: Some(taken),
    };
    let look = |live| Note::StatusRead {
        command: 5,
        dir: "r".into(),
        status: Status::Running,
        live: Some(live),
    };
    // A note that means nothing here passes the time.
    let still = |ticks: usize| vec![Note::Joined { command: 9 }; ticks];
    let joined = || vec![Note::Joined { command: 1 }];
    // Command 5 saves what it found: nothing.
    let saves = || {
        let mut trace = Vec::new();
        puts(&mut trace, 5, &findings(), Content::Findings(Vec::new()));
        trace
    };
    // Command 5 analyzes the run, which says that it goes on. Then comes `on`, the run's last meta.json, and `then`.
    let excused = |on: &[Vec<Note>], then: &[Vec<Note>]| {
        let mut trace = valid();
        // The run's own findings come after its last meta.json, and are not of interest here.
        let meta = |n: &Note| matches!(n, Note::Renamed { command: 1, to, .. } if to.ends_with("r/meta.json"));
        trace.truncate(trace.iter().rposition(meta).unwrap() + 1);
        let step = |n: &Note| matches!(n, Note::Stepped { command: 1, .. });
        let at = trace.iter().rposition(step).unwrap() + 1;
        let line = Command::Analyze { run: "r".into() };
        let analyzes = [
            Note::Started { command: 5, line },
            Note::Analyzed {
                command: 5,
                dir: "r".into(),
                findings: Vec::new(),
            },
        ];
        trace.splice(at..at, analyzes);
        let last_meta = |n: &Note| matches!(n, Note::Opened { command: 1, path } if path.contains("/meta.json"));
        let at = trace.iter().rposition(last_meta).unwrap();
        trace.splice(at..at, [vec![beat(true)], on.concat()].concat());
        trace.extend(then.concat());
        let checked = checks_at(trace, Version::Kept);
        let failed = failures(&checked);
        assert!(failed.keys().all(|id| id.starts_with("n5")), "{failed:?}");
        let asked = checked.iter().find(|c| c.id.starts_with("n5")).unwrap();
        assert!(asked.observations > 0);
        failed.is_empty()
    };
    let found = || analysis(look(false));
    let last = || [joined(), vec![beat(true)]].concat();
    let ended = || vec![removed(1), left(1)];

    // Saved after the end: read in between and then removed, or there for good because the analysis was killed.
    let on = [still(20), found(), last()];
    assert!(excused(
        &on,
        &[ended(), saves(), vec![read.clone(), removed(5), killed(5)]]
    ));
    assert!(excused(&on, &[ended(), saves(), vec![killed(5)]]));
    // The analysis had to remove them: it was not killed, or it had removed already, or only the run was killed.
    assert!(!excused(&on, &[ended(), saves(), vec![left(5)]]));
    assert!(!excused(
        &on,
        &[ended(), vec![removed(5)], saves(), vec![killed(5)]]
    ));
    assert!(!excused(&on, &[vec![killed(1)], saves(), vec![left(5)]]));
    // Saved before the end: there the run had to.
    let on = [still(20), found(), last(), saves()];
    assert!(excused(&on, &[vec![left(5), killed(1)]]));
    assert!(!excused(&on, &[vec![left(5), left(1)]]));
    assert!(!excused(&on, &[vec![killed(5), left(1)]]));
    // But an analysis that saw the end had to as well, whoever saved first.
    let over = || Note::StatusRead {
        command: 5,
        dir: "r".into(),
        status: Status::Ok,
        live: None,
    };
    assert!(!excused(&on, &[vec![over(), left(5), killed(1)]]));
    assert!(excused(&on, &[vec![over(), killed(5), left(1)]]));

    let dies = || [ended(), saves(), vec![killed(5)]];
    // More than 15 seconds are needed: the look comes one after these.
    let first = (0..30).find(|&t| excused(&[still(t), found(), last()], &dies()));
    assert_eq!(first, Some(15));
    // The heartbeat was seen, and the findings saved all the same.
    assert!(!excused(
        &[still(20), analysis(look(true)), last()],
        &dies()
    ));
    // A run that takes it away before it has ended is what was repaired as T17.
    let taken = vec![Note::HeartbeatGone { command: 1 }];
    assert!(!excused(&[taken, found(), still(20), last()], &dies()));
    // It had one again before the analysis looked. One that found no room is none.
    assert!(!excused(
        &[still(20), vec![beat(true)], found(), last()],
        &dies()
    ));
    assert!(excused(
        &[still(20), vec![beat(false)], found(), last()],
        &dies()
    ));

    // It had one again after that look, and so was only busy (T20). A step alone says nothing, nor does a meta.json.
    let step = |n: &Note| matches!(n, Note::Stepped { command: 1, .. });
    let step = || valid().into_iter().filter(step).take(1).collect::<Vec<_>>();
    let meta = || {
        vec![Note::Renamed {
            command: 1,
            from: "runs/r/meta.json.1".into(),
            to: "runs/r/meta.json".into(),
            ok: false,
        }]
    };
    let again = |what: Vec<Note>| excused(&[still(20), found(), what, last()], &dies());
    assert!(!again(vec![beat(true)]));
    assert!(!again([vec![beat(true)], step()].concat()));
    assert!(again(step()));
    assert!(again(meta()));
    assert!(again(vec![beat(false)]));
    assert!(excused(&[still(20), meta(), found(), last()], &dies()));
    // But then it was still again, and came to its end like that.
    assert!(!again([vec![beat(true)], still(10)].concat()));
    assert!(again([vec![beat(true)], still(20)].concat()));

    // The last heartbeat is missing, and the analysis looked before or after its place. Without room it is excused.
    let bare = |look_first: bool| match look_first {
        true => [still(20), found(), joined()],
        false => [still(20), joined(), found()],
    };
    assert!(!excused(&bare(true), &dies()));
    assert!(!excused(&bare(false), &dies()));
    let no_room = vec![Note::Joined { command: 1 }, beat(false)];
    assert!(excused(&[still(20), no_room.clone(), found()], &dies()));
    assert!(excused(&[still(20), found(), no_room], &dies()));
    // It came to its last one in time and stood still after that.
    assert!(!excused(&[last(), still(10), found()], &dies()));
    assert!(!excused(&[last(), still(20), found()], &dies()));
    // The time in the last one was old when it was written.
    let at = |taken| {
        let last = vec![last_beat(true, taken)];
        [still(20), joined(), last, found()]
    };
    assert!(excused(&at(0), &dies()));
    assert!(!excused(&at(1_000), &dies()));
}
