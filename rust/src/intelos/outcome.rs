//! What someone at the console sees at the end of a scenario: what each command answered, and which model each name
//! serves then. The model does not read this.

use super::ledger::{Detail, Record, DEPLOYMENT};
use super::{Answer, Command, Control, Note, Status};
use crate::network::TraceEvent;
use std::collections::BTreeSet;

/// The newest deployment under this name.
pub fn in_force<'a>(records: &'a [Record], alias: &str) -> Option<&'a Record> {
    let of = |r: &&Record| r.kind == DEPLOYMENT && r.subject == alias;
    records.iter().rev().find(of)
}

/// `1:recorded 2:recorded:fail 3:refused:policy 4:served:a 5:killed x=a`: the answer of each command in the order of
/// the file, or what became of it, and the deployments in force. A change of a file has no answer and is left out.
pub fn outcome(trace: &[TraceEvent<Control>], commands: usize) -> String {
    let mut ends: Vec<Option<String>> = vec![Some("-".to_string()); commands];
    let mut records = Vec::new();
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        let mut end = |command: &u64, what| ends[*command as usize - 1] = what;
        match note {
            Note::Started {
                command,
                line: Command::Change(_),
            } => end(command, None),
            Note::Started { command, .. } => end(command, Some("running".into())),
            Note::Said {
                command, answer, ..
            } => {
                let more = match answer {
                    Answer::Recorded(_, Some(status)) if *status != Status::Pass => {
                        format!(":{status}")
                    }
                    _ => String::new(),
                };
                end(command, Some(format!("{answer}{more}")));
            }
            Note::Killed { commands, .. } => {
                for command in commands {
                    end(command, Some("killed".into()));
                }
            }
            Note::Appended { record, .. } => records.push(record.clone()),
            _ => {}
        }
    }
    let mut words: Vec<String> = ends
        .into_iter()
        .enumerate()
        .filter_map(|(i, end)| Some(format!("{}:{}", i + 1, end?)))
        .collect();
    let deployments = records.iter().filter(|r| r.kind == DEPLOYMENT);
    let names: BTreeSet<&str> = deployments.map(|r| r.subject.as_str()).collect();
    for name in names {
        if let Some(Detail::Deployment(d)) = in_force(&records, name).map(|r| &r.detail) {
            words.push(format!("{name}={}", d.model));
        }
    }
    words.join(" ")
}
