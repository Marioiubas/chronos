//! What someone at the console sees at the end of a run, in the form of the older model's outcome.

use super::super::file::LogFile;
use super::host::write;
use super::{Note, Part, RepairedLog};
use crate::network::TraceEvent;
use std::collections::BTreeMap;

/// `1:0 2:killed 3:2 log:valid 0,1`: a status for each command in the workload's order, `-` for one that has not ended,
/// and the log with its entries' sequence numbers. Rebuilt from the notes alone.
pub fn outcome(trace: &[TraceEvent<RepairedLog>], commands: usize) -> String {
    let mut ends: BTreeMap<u64, String> = BTreeMap::new();
    let mut log = LogFile::default();
    let mut before = LogFile::default();
    let (mut numbers, mut numbers_before) = (Vec::new(), 0);
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        match note {
            Note::LogOpened { .. } => log.create(),
            Note::EntryWritten { entry, fresh, part } => {
                (before, numbers_before) = (log.clone(), numbers.len());
                write(&mut log, entry, *fresh, *part);
                if *part != Part::Half {
                    numbers.push(entry.seq.to_string());
                }
            }
            Note::TakenBack { .. } => {
                log = before.clone();
                numbers.truncate(numbers_before);
            }
            Note::Killed { command, .. } => {
                ends.insert(*command, "killed".into());
            }
            Note::Exited { command, code, .. } => {
                ends.insert(*command, code.to_string());
            }
            _ => {}
        }
    }
    let mut parts: Vec<String> = (1..=commands as u64)
        .map(|c| format!("{c}:{}", ends.get(&c).map_or("-", String::as_str)))
        .collect();
    parts.push(format!("log:{}", log.verify().word()));
    if !numbers.is_empty() {
        parts.push(numbers.join(","));
    }
    parts.join(" ")
}
