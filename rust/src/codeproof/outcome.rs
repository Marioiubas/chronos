//! What someone at the console sees at the end of a run: each command's exit status, and what `audit verify-log` says
//! of the log with its entries' sequence numbers.

use super::file::LogFile;
use super::{CodeProofLog, Note};
use crate::network::TraceEvent;
use std::collections::BTreeMap;

/// `1:0 2:killed 3:2 log:INVALID 0,1,1`: a status for each command in the workload's order, `-` for one that has not
/// ended, and the log. Rebuilt from the notes alone.
pub fn outcome(trace: &[TraceEvent<CodeProofLog>], commands: usize) -> String {
    let mut ends: BTreeMap<u64, String> = BTreeMap::new();
    let mut log = LogFile::default();
    let mut numbers = Vec::new();
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        match note {
            Note::EntryWritten { entry, whole } => {
                log.write_entry(entry.clone(), *whole);
                if *whole {
                    numbers.push(entry.seq.to_string());
                }
            }
            Note::NewlineWritten { .. } => log.write_newline(),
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
