//! What callers and the audit log show at the end of a run: each command's answer, and the log's rows in order.

use super::{Command, Note, SandboxAuthority};
use crate::network::TraceEvent;
use std::collections::BTreeMap;

/// `1:succeeded 2:error log:1.start,1.ready,2.revoked,1.stop`: an answer for each command in the workload's order, `-`
/// for one without, and each row with the command it belongs to. Rebuilt from the notes alone.
pub fn outcome(trace: &[TraceEvent<SandboxAuthority>], commands: usize) -> String {
    let mut answers: BTreeMap<u64, &str> = BTreeMap::new();
    let mut rows = Vec::new();
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        match note {
            Note::Sent { command, line } => {
                if matches!(line, Command::Ask { .. } | Command::Policy { .. }) {
                    answers.insert(*command, "done");
                }
            }
            Note::Row {
                command,
                row,
                written: true,
                ..
            } => rows.push(format!("{command}.{}", row.word())),
            Note::Answered { command, reply } => {
                answers.insert(*command, reply.word());
            }
            _ => {}
        }
    }
    let mut parts: Vec<String> = (1..=commands as u64)
        .map(|c| format!("{c}:{}", answers.get(&c).unwrap_or(&"-")))
        .collect();
    parts.push(format!("log:{}", rows.join(",")));
    parts.join(" ")
}
