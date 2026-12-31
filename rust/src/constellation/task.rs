//! A task, which is a process of its own: `constellation cmesh-task` (`cmd_mesh.rs`, and `task.rs` of the ComputeMesh
//! adapter). It runs the graph once and writes two files, each first under a temporary name.
//!
//! The command removes the files of an earlier task before it builds its runtime, and `run_task` does it once more. Here
//! that is one step.

use super::device::Machine;
use super::executor::Executor;
use super::graph::Graph;
use super::scenario::What;
use super::{Content, Device, Ending, File, Note, Value, Version};
use crate::error::Result;

/// What a task does, one after the other. A kill comes before one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    ClearResult,
    ClearReport,
    /// It builds its runtime and reads the graph and the inputs.
    Prepare,
    Run,
    WriteReport,
    RenameReport,
    WriteResult,
    RenameResult,
    Exit,
}

impl Step {
    /// In the order of a task of this version.
    pub fn of(version: Version) -> Vec<Step> {
        use Step::*;
        match version {
            Version::Found => vec![
                Prepare,
                Run,
                WriteResult,
                RenameResult,
                WriteReport,
                RenameReport,
                Exit,
            ],
            Version::Repaired => vec![
                ClearResult,
                ClearReport,
                Prepare,
                Run,
                WriteReport,
                RenameReport,
                WriteResult,
                RenameResult,
                Exit,
            ],
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Step::ClearResult => "clear-result",
            Step::ClearReport => "clear-report",
            Step::Prepare => "prepare",
            Step::Run => "run",
            Step::WriteReport => "write-report",
            Step::RenameReport => "rename-report",
            Step::WriteResult => "write-result",
            Step::RenameResult => "rename-result",
            Step::Exit => "exit",
        }
    }
}

/// What a task is told, beside the graph.
pub struct Task<'a> {
    pub version: Version,
    pub command: u64,
    pub devices: &'a [Device],
    pub ready: bool,
    pub recoveries: i64,
}

impl Task<'_> {
    pub fn run(&self, machine: &mut Machine, graph: &Graph) -> Result<()> {
        let mut content = Content {
            command: self.command,
            ok: false,
            outputs: Vec::new(),
        };
        let mut code = 1;
        for step in Step::of(self.version) {
            if step != Step::Run {
                machine.step()?;
            }
            if self.killed(machine, step) {
                break;
            }
            let goes_on = match step {
                Step::ClearResult => cleared(machine, File::Result),
                Step::ClearReport => cleared(machine, File::Report),
                Step::Prepare => {
                    machine.note(Note::Prepared { ready: self.ready });
                    self.ready
                }
                Step::Run => {
                    let ending = self.execute(machine, graph)?;
                    if let Ending::Ran { outputs, .. } = ending {
                        content.ok = true;
                        content.outputs = outputs.into_iter().map(written).collect();
                    }
                    // T4: before the repair, an output that JSON cannot hold became `null`.
                    if self.version.repaired() && content.outputs.contains(&None) {
                        content.ok = false;
                        content.outputs.clear();
                    }
                    true
                }
                Step::WriteReport => self.write(machine, File::Report),
                Step::RenameReport => renamed(machine, File::Report, None),
                Step::WriteResult => self.write(machine, File::Result),
                Step::RenameResult => renamed(machine, File::Result, Some(content.clone())),
                Step::Exit => {
                    code = if content.ok { 0 } else { 1 };
                    false
                }
            };
            if !goes_on {
                if step != Step::Exit {
                    machine.step()?;
                }
                machine.note(Note::Exited {
                    command: self.command,
                    code,
                });
                break;
            }
        }
        machine.forget();
        Ok(())
    }

    fn killed(&self, machine: &mut Machine, step: Step) -> bool {
        let strike = machine.strikes(|w| matches!(w, What::Kill { before } if *before == step));
        if strike.is_some() {
            machine.note(Note::Killed {
                command: self.command,
                before: step,
            });
        }
        strike.is_some()
    }

    fn execute(&self, machine: &mut Machine, graph: &Graph) -> Result<Ending> {
        let mut executor = Executor::new(self.version);
        let ending = executor.run(machine, graph, self.devices, self.recoveries)?;
        machine.step()?;
        machine.note(Note::RunEnded {
            command: self.command,
            ending: ending.clone(),
            quarantined: executor.quarantined.into_iter().collect(),
        });
        Ok(ending)
    }

    /// `write_atomic`, up to the new name. False if the disk is full: then the task ends with an error.
    fn write(&self, machine: &mut Machine, file: File) -> bool {
        let full = machine.strikes(|w| matches!(w, What::Full { file: f } if *f == file));
        let whole = full.is_none();
        machine.note(Note::Wrote { file, whole });
        if !whole && self.version.repaired() {
            machine.note(Note::Discarded { file });
        }
        whole
    }
}

fn written(value: Value) -> Option<Value> {
    value.finite.then_some(value)
}

fn cleared(machine: &mut Machine, file: File) -> bool {
    machine.note(Note::Cleared { file });
    true
}

fn renamed(machine: &mut Machine, file: File, content: Option<Content>) -> bool {
    machine.note(Note::Renamed { file, content });
    true
}
