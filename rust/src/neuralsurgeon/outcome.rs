//! What someone at the console sees at the end of a run: how each command ended, what each run directory says of
//! itself, and what is registered.

use super::rebuilt::Rebuilt;
use super::{findings_text, ranges, Note, RunRecords, Why};
use crate::network::TraceEvent;

/// `1:0 2:killed 3:passed r:ok/0-19/lost-0/none a@1=x`, for a workload of `commands` commands. A run directory has its
/// status, the steps with recorded numbers, how many it counts as lost, and its findings; `-` is for what is not there.
pub fn outcome(trace: &[TraceEvent<RunRecords>], commands: usize) -> String {
    let mut ends = vec!["-".to_string(); commands];
    let mut disk = Rebuilt::default();
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        disk.follow(note);
        match note {
            Note::Started { command, .. } => ends[*command as usize - 1] = "running".into(),
            Note::Killed { command, .. } => ends[*command as usize - 1] = "killed".into(),
            Note::Exited { command, code, why } => {
                ends[*command as usize - 1] = match why {
                    Why::Judged(verdict) => verdict.word().into(),
                    _ => code.to_string(),
                }
            }
            _ => {}
        }
    }
    let mut out: Vec<String> = ends
        .iter()
        .enumerate()
        .map(|(i, end)| format!("{}:{end}", i + 1))
        .collect();
    for dir in disk.dirs() {
        let missing = || "-".to_string();
        let (mut status, mut rows, mut lost) = (missing(), missing(), missing());
        if let Some(meta) = disk.meta(dir) {
            status = meta.status.word().into();
            let steps: Vec<i64> = disk.rows(dir, meta.command).into_iter().collect();
            if !steps.is_empty() {
                rows = ranges(&steps);
            }
            lost = format!("lost-{}", meta.dropped.steps);
        }
        let findings = disk.findings(dir).map_or_else(missing, findings_text);
        out.push(format!("{dir}:{status}/{rows}/{lost}/{findings}"));
    }
    out.extend(disk.records().map(|record| record.to_string()));
    out.join(" ")
}
