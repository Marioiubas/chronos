//! The host: it does one command after the other, and tells the trace each step at its tick.

use super::device::Machine;
use super::executor::Executor;
use super::graph::Graph;
use super::scenario::ExecScenario;
use super::task::Task;
use super::{Command, Execution, Note, Order, Version};
use crate::error::{state, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
use std::collections::VecDeque;

pub struct Host {
    version: Version,
    graph: Graph,
    recoveries: i64,
    machine: Machine,
    executor: Executor,
    /// What has happened up to the end of the last command, and is not in the trace yet.
    to_tell: VecDeque<(i64, Note)>,
}

type Context<'a> = NodeContext<'a, Execution>;

impl Host {
    pub fn new(scenario: &ExecScenario) -> Host {
        Host {
            version: scenario.version,
            graph: scenario.graph.clone(),
            recoveries: scenario.recoveries,
            machine: Machine::new(scenario.seed, scenario.jitter, &scenario.faults),
            executor: Executor::new(scenario.version),
            to_tell: VecDeque::new(),
        }
    }

    fn execute(&mut self, order: &Order) -> Result<()> {
        let machine = &mut self.machine;
        let command = order.command;
        machine.begin(order.at)?;
        machine.note(Note::Started {
            command,
            line: order.line.clone(),
        });
        match &order.line {
            Command::Run { devices } => {
                let ending = self
                    .executor
                    .run(machine, &self.graph, devices, self.recoveries)?;
                machine.step()?;
                machine.note(Note::RunEnded {
                    command,
                    ending,
                    quarantined: self.executor.quarantined.iter().copied().collect(),
                });
            }
            Command::Restore { device } => {
                let failed = self.executor.restore(machine, *device)?;
                machine.step()?;
                machine.note(Note::Restored {
                    command,
                    device: *device,
                    failed,
                    quarantined: self.executor.quarantined.iter().copied().collect(),
                });
            }
            Command::Task { devices, ready } => {
                let task = Task {
                    version: self.version,
                    command,
                    devices,
                    ready: *ready,
                    recoveries: self.recoveries,
                };
                task.run(machine, &self.graph)?;
            }
        }
        self.to_tell.extend(machine.take_notes());
        Ok(())
    }

    /// Tells what has happened by now, and sets the clock for the next step.
    fn tell(&mut self, context: &mut Context<'_>) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        while let Some((_, note)) = self.to_tell.pop_front_if(|(at, _)| *at <= now) {
            context.observe(note);
        }
        match self.to_tell.front() {
            Some((at, _)) => context.start_timer("step", at - now),
            None => Ok(()),
        }
    }
}

impl NodeBehavior<Execution> for Host {
    fn on_message(&mut self, _context: &mut Context<'_>, _message: &Message<Order>) -> Result<()> {
        state("There is one host, and nobody sends it messages")
    }

    fn on_input(&mut self, context: &mut Context<'_>, order: &Order) -> Result<()> {
        self.execute(order)?;
        self.tell(context)
    }

    fn on_timer(&mut self, context: &mut Context<'_>, _name: &str) -> Result<()> {
        self.tell(context)
    }
}
