//! What someone at the console sees at the end of a scenario: what each command answered, and which files a task left.

use super::{Command, Content, Ending, Execution, File, Note};
use crate::network::TraceEvent;

/// The folder of the tasks, rebuilt from the notes. The checks and the outcome read it; the model does not.
#[derive(Debug, Clone, Default)]
pub struct Folder {
    /// `result.json`.
    pub result: Option<Content>,
    /// The task that wrote `report.txt`, if it is there.
    pub report: Option<u64>,
    /// The files that still have their temporary name.
    pub unfinished: Vec<File>,
    command: u64,
}

impl Folder {
    pub fn follow(&mut self, note: &Note) {
        match note {
            Note::Started { command, .. } => self.command = *command,
            Note::Cleared { file: File::Result } => self.result = None,
            Note::Cleared { file: File::Report } => self.report = None,
            Note::Wrote { file, .. } => {
                self.unfinished.retain(|f| f != file);
                self.unfinished.push(*file);
            }
            Note::Discarded { file } => self.unfinished.retain(|f| f != file),
            Note::Renamed { file, content } => {
                self.unfinished.retain(|f| f != file);
                match file {
                    File::Result => self.result = content.clone(),
                    File::Report => self.report = Some(self.command),
                }
            }
            _ => {}
        }
    }
}

/// `1:ok/d0:device-error:quarantined:c&d/d0 2:restored/none/none 3:failed:no-device/d0`: for a run what it returned, its
/// report and which devices are in quarantine then; for a restore its error. `1:0 2:killed result.json:1:ok report.txt`:
/// for a task its exit status, and at the end the files. What the outputs hold is for `k1` and `k8` to judge.
pub fn outcome(trace: &[TraceEvent<Execution>], commands: usize) -> String {
    let mut ends = vec!["-".to_string(); commands];
    let mut folder = Folder::default();
    let mut task = false;
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        folder.follow(note);
        let quarantined = |q: &[super::Device]| super::joined(q);
        match note {
            Note::Started { command, line } => {
                task = matches!(line, Command::Task { .. });
                ends[*command as usize - 1] = "running".into();
            }
            Note::RunEnded {
                command,
                ending,
                quarantined: q,
            } if !task => {
                ends[*command as usize - 1] = match ending {
                    Ending::Ran { report, .. } => {
                        // Two devices that fail to free their memory are in the order of a hash map.
                        let mut report: Vec<String> =
                            report.iter().map(|e| e.to_string()).collect();
                        report.sort();
                        format!("ok/{}/{}", super::joined(&report), quarantined(q))
                    }
                    Ending::Failed(cause) => format!("failed:{cause}/{}", quarantined(q)),
                }
            }
            Note::Restored {
                command,
                failed,
                quarantined: q,
                ..
            } => {
                let failed = failed.map_or("none", super::Trouble::word);
                ends[*command as usize - 1] = format!("restored/{failed}/{}", quarantined(q));
            }
            Note::Exited { command, code } => ends[*command as usize - 1] = code.to_string(),
            Note::Killed { command, .. } => ends[*command as usize - 1] = "killed".into(),
            _ => {}
        }
    }
    let mut out: Vec<String> = ends
        .iter()
        .enumerate()
        .map(|(i, end)| format!("{}:{end}", i + 1))
        .collect();
    if let Some(result) = &folder.result {
        let ok = if result.ok { "ok" } else { "failed" };
        out.push(format!("result.json:{}:{ok}", result.command));
    }
    if folder.report.is_some() {
        out.push("report.txt".into());
    }
    folder.unfinished.sort();
    out.extend(
        folder
            .unfinished
            .iter()
            .map(|f| format!("{}.tmp", f.word())),
    );
    out.join(" ")
}
