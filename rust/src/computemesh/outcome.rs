//! What a client of ComputeMesh would see at the end of a run: each task's final status, and the exit status of
//! `cmesh wait`. `differential` compares both with what a harness saw.

use super::{ComputeMesh, Note, Status};
use crate::network::TraceEvent;
use std::collections::BTreeMap;

/// The exit status `cmesh wait` gives a job whose tasks end in `letters` (ADR-0053 §2): `None` while a task is
/// pending or running, 0 when every task succeeded, 2 when the job failed or was cancelled. 1 (an error) is never
/// predicted.
pub fn exit_code_of(letters: &str) -> Option<i64> {
    if letters.is_empty() || letters.chars().any(|c| c == 'P' || c == 'R') {
        None
    } else if letters.chars().all(|c| c == 'S') {
        Some(0)
    } else {
        Some(2)
    }
}

/// The `exit-code` check and the `wait_exit_code` measurement of one model run, from its outcome (ADR-0053 E3 as the
/// rc.4 to rc.9 predictions have it). They are exercised only when the run has exactly one job, a batch job
/// (`batch`), and every task of it ended: `cmesh wait` waits on one job, and one still running has no exit code yet.
pub fn exit_code(outcome: &str, batch: bool) -> (&'static str, Option<i128>) {
    let mut jobs = outcome.split(' ');
    let code = match (jobs.next().and_then(|job| job.split_once(':')), jobs.next()) {
        (Some((_, letters)), None) if batch => exit_code_of(letters),
        _ => None,
    };
    match code {
        Some(code) => ("pass", Some(code.into())),
        None => ("not_exercised", None),
    }
}

/// The final status of each task, as `JOB:LETTERS` in job order (`none` without jobs), rebuilt from the notes alone:
/// a start forgets everything but what it restores, a cancel turns a job's unfinished tasks `C` as the client's view
/// does, and every assignment and outcome sets its task's status.
pub fn outcome(trace: &[TraceEvent<ComputeMesh>]) -> String {
    let mut sizes: BTreeMap<u64, usize> = BTreeMap::new();
    let mut statuses: BTreeMap<(u64, usize), Status> = BTreeMap::new();
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        match note {
            Note::Epoch { .. } => {
                sizes.clear();
                statuses.clear();
            }
            Note::RestoredJob {
                job, statuses: s, ..
            } => {
                sizes.insert(*job, s.len());
                for (slot, status) in s.iter().enumerate() {
                    statuses.insert((*job, slot), *status);
                }
            }
            Note::Submitted { job, tasks, .. } => {
                sizes.insert(*job, *tasks as usize);
            }
            Note::Cancelled { job } => {
                let n = sizes.get(job).copied().unwrap_or(0);
                for slot in 0..n {
                    let status = statuses.entry((*job, slot)).or_insert(Status::Pending);
                    if matches!(status, Status::Pending | Status::Running) {
                        *status = Status::Cancelled;
                    }
                }
            }
            Note::Assigned { job, slot, .. } => {
                statuses.insert((*job, *slot), Status::Running);
            }
            Note::Completed {
                job, slot, status, ..
            }
            | Note::Lost {
                job, slot, status, ..
            } => {
                statuses.insert((*job, *slot), *status);
            }
            _ => {}
        }
    }
    if sizes.is_empty() {
        return "none".into();
    }
    sizes
        .iter()
        .map(|(job, n)| {
            let letters: String = (0..*n)
                .map(|slot| {
                    statuses
                        .get(&(*job, slot))
                        .copied()
                        .unwrap_or(Status::Pending)
                        .letter()
                })
                .collect();
            format!("{job}:{letters}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}
