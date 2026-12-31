//! The executor, function by function as in `executor.rs`, `executor_run.rs`, `executor_attempt.rs`,
//! `executor_salvage.rs`, `executor_leftovers.rs` and `runtime.rs`. Each function here names the one it is a reading of.
//!
//! Left out are the errors that are neither too little memory nor a device's fault, because no fault of a scenario gives
//! one, and the generation that each calculation carries. In the source it makes sure that a result of a retired
//! generation is recognised. With one run at a time it only counts those results: a calculation that was given up on is
//! never taken for a running one, because it is no longer in the queue of its run.

use super::device::Machine;
use super::graph::{slots, Graph, Rest, Slots, Tensor};
use super::{Answer, Buffer, Cause, Device, Ending, FaultEvent, Note, Ticket, Trouble};
use super::{Value, Version};
use crate::error::{state, Result};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// A device faulted or ran out of memory (`Stop::Fault`).
#[derive(Debug, Clone, Copy)]
struct Stop {
    device: Device,
    trouble: Trouble,
    /// It goes into quarantine. Otherwise the rest of the run does without it.
    sticky: bool,
}

/// `is_device_fault`: too little memory is none.
fn device_fault(trouble: Trouble) -> bool {
    trouble != Trouble::OutOfMemory
}

/// `classify`.
fn classify(device: Device, trouble: Trouble) -> Stop {
    Stop {
        device,
        trouble,
        sticky: device_fault(trouble),
    }
}

/// `Ok`, or why the attempt stops.
type Go<T> = std::result::Result<T, Stop>;

/// Continues with the value, or returns the stop from a function that gives `Result<Go<_>>`.
macro_rules! go {
    ($result:expr) => {
        match $result? {
            Ok(value) => value,
            Err(stop) => return Ok(Err(stop)),
        }
    };
}

/// What lasts from run to run in one process: which devices are in quarantine, and what earlier runs left behind.
#[derive(Debug, Clone)]
pub struct Executor {
    version: Version,
    pub quarantined: BTreeSet<Device>,
    /// Calculations that were given up on and have not come back.
    abandoned: Vec<(Device, Ticket)>,
    /// Memory that waits for them, or for a device that would not free it.
    deferred: Vec<(Device, Buffer)>,
}

/// What a run has while it lasts (`Ctx`).
struct Run<'a> {
    version: Version,
    machine: &'a mut Machine,
    graph: &'a Graph,
    /// The tensors that the host has.
    host: BTreeMap<Tensor, Value>,
    abandoned: Vec<(Device, Ticket)>,
    deferred: Vec<(Device, Buffer)>,
    /// Not used in the rest of the run.
    excluded: BTreeSet<Device>,
    report: Vec<FaultEvent>,
}

/// A calculation in flight.
#[derive(Debug, Clone, Copy)]
struct Pending {
    ticket: Ticket,
    makes: Tensor,
}

/// One try at a graph or at the rest of one.
struct Attempt<'a> {
    graph: &'a Graph,
    rest: Rest,
    places: Vec<Device>,
    slots: Slots,
    buffers: BTreeMap<(Device, usize), Buffer>,
    /// Which tensor a slot holds.
    bound: BTreeMap<(Device, usize), Tensor>,
    /// The calculations that use what a slot holds.
    fence: BTreeMap<(Device, usize), Vec<Ticket>>,
    /// The copies on the devices. One with a ticket is not valid before that calculation was waited for.
    copies: BTreeMap<(Tensor, Device), Option<Ticket>>,
    in_flight: BTreeMap<Device, VecDeque<Pending>>,
}

impl Executor {
    pub fn new(version: Version) -> Executor {
        Executor {
            version,
            quarantined: BTreeSet::new(),
            abandoned: Vec::new(),
            deferred: Vec::new(),
        }
    }

    /// `Runtime::run_with` and `execute`.
    pub fn run(
        &mut self,
        machine: &mut Machine,
        graph: &Graph,
        devices: &[Device],
        recoveries: i64,
    ) -> Result<Ending> {
        let usable: Vec<Device> = devices
            .iter()
            .copied()
            .filter(|d| !self.quarantined.contains(d))
            .collect();
        if usable.is_empty() {
            return Ok(Ending::Failed(Cause::NoDevice(None)));
        }
        let whole = graph.whole();
        let places = place(machine, graph, &whole, &usable, 0);
        let late = self.clear_up(machine)?;
        let mut run = Run {
            version: self.version,
            machine,
            graph,
            host: (0..graph.inputs)
                .map(|t| (t, Value::given(&graph.tensors[t])))
                .collect(),
            abandoned: Vec::new(),
            deferred: Vec::new(),
            excluded: late.iter().map(|event| event.device).collect(),
            report: late,
        };
        let ended = run.go_on(self, &usable, whole, places, recoveries)?;
        self.drain(&mut run)?;
        if let Some(cause) = ended {
            return Ok(Ending::Failed(cause));
        }
        let output = |t: &Tensor| run.host.get(t).cloned();
        let Some(outputs) = graph.returns.iter().map(output).collect() else {
            return state("A run ended well without all of its outputs");
        };
        Ok(Ending::Ran {
            outputs,
            report: run.report,
        })
    }

    /// `Runtime::restore`: the error of this device, if it failed again.
    pub fn restore(&mut self, machine: &mut Machine, device: Device) -> Result<Option<Trouble>> {
        self.quarantined.remove(&device);
        let late = self.clear_up(machine)?;
        Ok(late.iter().find(|e| e.device == device).map(|e| e.trouble))
    }

    /// `Executor::clear_up`: tries what is left of earlier runs again, and gives the devices that failed meanwhile.
    fn clear_up(&mut self, machine: &mut Machine) -> Result<Vec<FaultEvent>> {
        let mut failed = Vec::new();
        let mut outstanding = BTreeSet::new();
        for (device, ticket) in std::mem::take(&mut self.abandoned) {
            if outstanding.contains(&device)
                || self.still_out(machine, device, ticket, &mut failed)?
            {
                outstanding.insert(device);
                self.abandoned.push((device, ticket));
            }
        }
        for (device, buffer) in std::mem::take(&mut self.deferred) {
            if outstanding.contains(&device)
                || self.not_freed(machine, device, buffer, &mut failed)?
            {
                outstanding.insert(device);
                self.deferred.push((device, buffer));
            }
        }
        Ok(self.quarantine_late(failed))
    }

    /// Waits for a calculation that was given up on. True if it may still run.
    fn still_out(
        &self,
        machine: &mut Machine,
        device: Device,
        ticket: Ticket,
        failed: &mut Vec<Stop>,
    ) -> Result<bool> {
        // Whatever a late calculation has to say is dropped.
        let Answer::Refused(trouble) = machine.wait(device, ticket)? else {
            return Ok(false);
        };
        if !self.version.repaired() {
            // T2: too little memory was taken for an answer about the calculation.
            return Ok(device_fault(trouble));
        }
        // `late_wait_failed`: that it is not back yet is no news.
        if trouble != Trouble::Timeout {
            failed.push(classify(device, trouble));
        }
        Ok(true)
    }

    /// Frees memory that had to wait. True if it is still there.
    fn not_freed(
        &self,
        machine: &mut Machine,
        device: Device,
        buffer: Buffer,
        failed: &mut Vec<Stop>,
    ) -> Result<bool> {
        let Some(trouble) = machine.free(device, buffer)? else {
            return Ok(false);
        };
        if !self.version.repaired() {
            // T3: the error is dropped, and the buffer with it.
            return Ok(false);
        }
        if device_fault(trouble) {
            failed.push(classify(device, trouble));
        }
        Ok(true)
    }

    /// `quarantine_late`: a device that is in quarantine already is no news.
    fn quarantine_late(&mut self, failed: Vec<Stop>) -> Vec<FaultEvent> {
        let mut news = Vec::new();
        for stop in failed {
            if self.quarantined.insert(stop.device) {
                news.push(FaultEvent {
                    device: stop.device,
                    trouble: stop.trouble,
                    sticky: true,
                    again: Vec::new(),
                });
            }
        }
        news
    }

    /// `drain`: before a run returns, each calculation that it gave up on gets one more wait, and the memory that waited
    /// for them is freed if they are all back.
    fn drain(&mut self, run: &mut Run<'_>) -> Result<()> {
        let mut failed = Vec::new();
        let mut outstanding = BTreeSet::new();
        for (device, ticket) in std::mem::take(&mut run.abandoned) {
            if outstanding.contains(&device)
                || self.still_out(run.machine, device, ticket, &mut failed)?
            {
                outstanding.insert(device);
                self.abandoned.push((device, ticket));
            }
        }
        for (device, buffer) in std::mem::take(&mut run.deferred) {
            if outstanding.contains(&device)
                || self.not_freed(run.machine, device, buffer, &mut failed)?
            {
                outstanding.insert(device);
                self.deferred.push((device, buffer));
            }
        }
        for event in self.quarantine_late(failed) {
            match run.report.iter_mut().find(|e| e.device == event.device) {
                Some(old) => {
                    let again = std::mem::take(&mut old.again);
                    *old = FaultEvent { again, ..event };
                }
                None => run.report.push(event),
            }
        }
        Ok(())
    }
}

/// The placement, which is given: each operation goes to the first of its devices that is usable.
fn place(
    machine: &mut Machine,
    graph: &Graph,
    rest: &Rest,
    usable: &[Device],
    recovery: i64,
) -> Vec<Device> {
    let device = |operation: &usize| {
        let on = &graph.operations[*operation].on;
        let first = on.iter().find(|d| usable.contains(d));
        *first.expect("every operation names every device")
    };
    let places: Vec<Device> = rest.operations.iter().map(device).collect();
    let named = |(operation, device): (&usize, &Device)| {
        let makes = graph.operations[*operation].makes;
        (graph.tensors[makes].clone(), *device)
    };
    let named = rest.operations.iter().zip(&places).map(named).collect();
    machine.note(Note::Planned {
        recovery,
        places: named,
    });
    places
}

impl<'a> Run<'a> {
    /// `run_loop`. `None` if the outputs are on the host.
    fn go_on(
        &mut self,
        executor: &mut Executor,
        usable: &[Device],
        mut rest: Rest,
        mut places: Vec<Device>,
        most: i64,
    ) -> Result<Option<Cause>> {
        // A device that failed before anything ran: plan again without it. That is no recovery.
        if let Some(event) = self.report.iter().find(|e| places.contains(&e.device)) {
            let why = event.trouble;
            rest = self.rest();
            match self.plan_rest(&rest, usable, 0) {
                Some(new) => places = new,
                None => return Ok(Some(Cause::NoDevice(Some(why)))),
            }
        }
        let mut recoveries = 0;
        loop {
            let mut attempt = Attempt::new(self.graph, rest, places);
            let stop = match attempt.run(self)? {
                Ok(()) => {
                    let met = attempt.release(self, &BTreeSet::new())?;
                    self.record(executor, met);
                    return Ok(None);
                }
                Err(stop) => stop,
            };
            let mut faults = vec![stop];
            attempt.salvage(self, &mut faults)?;
            recoveries += 1;
            let Some(first) = self.record(executor, faults) else {
                return state("An attempt stopped at a device that the run had excluded");
            };
            if recoveries > most {
                return Ok(Some(Cause::TooManyRecoveries(first)));
            }
            rest = self.rest();
            if let Some(event) = self.report.last_mut() {
                let name = |o: &usize| self.graph.tensors[self.graph.operations[*o].makes].clone();
                event.again = rest.operations.iter().map(name).collect();
            }
            if rest.operations.is_empty() {
                return Ok(None);
            }
            match self.plan_rest(&rest, usable, recoveries) {
                Some(new) => places = new,
                None => return Ok(Some(Cause::NoDevice(Some(first)))),
            }
        }
    }

    /// What the host does not have and needs.
    fn rest(&self) -> Rest {
        self.graph.rest(&self.host.keys().copied().collect())
    }

    /// `plan_rest`. `None` without a device.
    fn plan_rest(&mut self, rest: &Rest, usable: &[Device], recovery: i64) -> Option<Vec<Device>> {
        let left: Vec<Device> = usable
            .iter()
            .copied()
            .filter(|d| !self.excluded.contains(d))
            .collect();
        if left.is_empty() {
            return None;
        }
        Some(place(self.machine, self.graph, rest, &left, recovery))
    }

    /// `record_faults`: a device that is excluded already is passed over. Gives the first new error.
    fn record(&mut self, executor: &mut Executor, faults: Vec<Stop>) -> Option<Trouble> {
        let mut first = None;
        for stop in faults {
            if !self.excluded.insert(stop.device) {
                continue;
            }
            if stop.sticky {
                executor.quarantined.insert(stop.device);
            }
            first = first.or(Some(stop.trouble));
            self.report.push(FaultEvent {
                device: stop.device,
                trouble: stop.trouble,
                sticky: stop.sticky,
                again: Vec::new(),
            });
        }
        first
    }
}

/// `note_fault`: one entry for each device.
fn note_fault(version: Version, faults: &mut Vec<Stop>, new: Stop) {
    match faults.iter_mut().find(|f| f.device == new.device) {
        None => faults.push(new),
        // A device's fault takes the place of too little memory.
        Some(old) if version.repaired() => {
            if new.sticky && !old.sticky {
                *old = new;
            }
        }
        // T2: any second fault, too little memory too, put the device in quarantine.
        Some(old) => old.sticky = true,
    }
}

impl<'a> Attempt<'a> {
    fn new(graph: &'a Graph, rest: Rest, places: Vec<Device>) -> Attempt<'a> {
        let slots = slots(graph, &rest, &places);
        Attempt {
            graph,
            rest,
            places,
            slots,
            buffers: BTreeMap::new(),
            bound: BTreeMap::new(),
            fence: BTreeMap::new(),
            copies: BTreeMap::new(),
            in_flight: BTreeMap::new(),
        }
    }

    /// `Attempt::run`.
    fn run(&mut self, run: &mut Run<'_>) -> Result<Go<()>> {
        for (device, count) in self.slots.count.clone() {
            for slot in 0..count {
                match run.machine.reserve(device)? {
                    Ok(buffer) => self.buffers.insert((device, slot), buffer),
                    Err(trouble) => return Ok(Err(classify(device, trouble))),
                };
            }
        }
        for step in 0..self.rest.operations.len() {
            go!(self.dispatch(run, step));
        }
        let devices: Vec<Device> = self.in_flight.keys().copied().collect();
        for device in devices {
            go!(self.drain_device(run, device));
        }
        for tensor in self.graph.returns.clone() {
            if !run.host.contains_key(&tensor) {
                let home = self.home(tensor)?;
                let value = go!(self.read_copy(run, tensor, home));
                run.host.insert(tensor, value);
            }
        }
        Ok(Ok(()))
    }

    fn slot(&self, device: Device, tensor: Tensor) -> Result<(usize, Buffer)> {
        let slot = self.slots.of.get(&(device, tensor)).copied();
        let buffer = slot.and_then(|s| self.buffers.get(&(device, s)).copied());
        match slot.zip(buffer) {
            Some(both) => Ok(both),
            None => state(format!(
                "{} has no memory on {device}",
                self.graph.tensors[tensor]
            )),
        }
    }

    /// The device that has a copy of a tensor which the host does not have. There is one: a second copy goes over the
    /// host, which keeps it.
    fn home(&self, tensor: Tensor) -> Result<Device> {
        match self.copies.keys().find(|(t, _)| *t == tensor) {
            Some((_, device)) => Ok(*device),
            None => state(format!("{} is nowhere", self.graph.tensors[tensor])),
        }
    }

    /// `wait_until`: waits for everything on the device up to this calculation.
    fn wait_until(&mut self, run: &mut Run<'_>, device: Device, ticket: Ticket) -> Result<Go<()>> {
        let queue = self.in_flight.get(&device);
        let place = queue.and_then(|q| q.iter().position(|p| p.ticket == ticket));
        for _ in 0..place.map_or(0, |p| p + 1) {
            go!(self.wait_front(run, device));
        }
        Ok(Ok(()))
    }

    /// `wait_front`.
    fn wait_front(&mut self, run: &mut Run<'_>, device: Device) -> Result<Go<()>> {
        let front = self.in_flight.get(&device).and_then(|q| q.front().copied());
        let Some(first) = front else {
            return Ok(Ok(()));
        };
        let answer = run.machine.wait(device, first.ticket)?;
        if let Answer::Refused(trouble) = answer {
            // The calculation stays in the queue, to be given up on.
            let mut stop = classify(device, trouble);
            // `wait_fault`: nobody knows whether it still runs, so too little memory is a device's fault here.
            stop.sticky |= run.version.repaired();
            return Ok(Err(stop));
        }
        if let Some(queue) = self.in_flight.get_mut(&device) {
            queue.pop_front();
        }
        if let Answer::Failed(trouble) = answer {
            // This one and every later one on the device, which may have read what it left, are no valid copies.
            self.copies
                .retain(|(_, d), ticket| *d != device || ticket.is_none());
            return Ok(Err(classify(device, trouble)));
        }
        if self.copies.get(&(first.makes, device)) == Some(&Some(first.ticket)) {
            self.copies.insert((first.makes, device), None);
        }
        Ok(Ok(()))
    }

    /// `drain_device`.
    fn drain_device(&mut self, run: &mut Run<'_>, device: Device) -> Result<Go<()>> {
        while self.in_flight.get(&device).is_some_and(|q| !q.is_empty()) {
            go!(self.wait_front(run, device));
        }
        Ok(Ok(()))
    }

    /// `rebind`: the slot gets a new tensor. Before the host writes into it, everything that uses the old one has to be
    /// done; a calculation comes after those anyway, because it is in the same queue.
    fn rebind(
        &mut self,
        run: &mut Run<'_>,
        device: Device,
        slot: usize,
        tensor: Tensor,
        host_writes: bool,
    ) -> Result<Go<()>> {
        if host_writes {
            let users = self.fence.get(&(device, slot));
            if let Some(last) = users.and_then(|u| u.iter().max().copied()) {
                go!(self.wait_until(run, device, last));
            }
        }
        if let Some(old) = self.bound.insert((device, slot), tensor) {
            if old != tensor {
                self.copies.remove(&(old, device));
                self.fence.remove(&(device, slot));
            }
        }
        Ok(Ok(()))
    }

    /// `read_copy`.
    fn read_copy(
        &mut self,
        run: &mut Run<'_>,
        tensor: Tensor,
        device: Device,
    ) -> Result<Go<Value>> {
        if let Some(Some(ticket)) = self.copies.get(&(tensor, device)).copied() {
            go!(self.wait_until(run, device, ticket));
        }
        let name = &self.graph.tensors[tensor];
        if self.copies.get(&(tensor, device)) != Some(&None) {
            return state(format!("{name} has no valid copy on {device}"));
        }
        let (_, buffer) = self.slot(device, tensor)?;
        let read = run.machine.copy_out(device, buffer, name)?;
        Ok(read.map_err(|trouble| classify(device, trouble)))
    }

    /// `ensure_on`: a tensor goes from device to device over the host.
    fn ensure_on(&mut self, run: &mut Run<'_>, tensor: Tensor, device: Device) -> Result<Go<()>> {
        if self.copies.contains_key(&(tensor, device)) {
            return Ok(Ok(()));
        }
        let value = match run.host.get(&tensor) {
            Some(value) => value.clone(),
            None => {
                let home = self.home(tensor)?;
                let value = go!(self.read_copy(run, tensor, home));
                run.host.insert(tensor, value.clone());
                value
            }
        };
        let (slot, buffer) = self.slot(device, tensor)?;
        go!(self.rebind(run, device, slot, tensor, true));
        let name = &self.graph.tensors[tensor];
        if let Some(trouble) = run.machine.copy_in(device, buffer, name, &value)? {
            return Ok(Err(classify(device, trouble)));
        }
        self.copies.insert((tensor, device), None);
        Ok(Ok(()))
    }

    /// `dispatch`.
    fn dispatch(&mut self, run: &mut Run<'_>, step: usize) -> Result<Go<()>> {
        let graph = self.graph;
        let operation = &graph.operations[self.rest.operations[step]];
        let device = self.places[step];
        for tensor in &operation.from {
            go!(self.ensure_on(run, *tensor, device));
        }
        let mut inputs = Vec::new();
        for tensor in &operation.from {
            inputs.push(self.slot(device, *tensor)?);
        }
        let (slot, output) = self.slot(device, operation.makes)?;
        go!(self.rebind(run, device, slot, operation.makes, false));
        let name = &graph.tensors[operation.makes];
        let buffers = inputs.iter().map(|(_, buffer)| *buffer).collect();
        let sent = run
            .machine
            .submit(device, name, !operation.infinite, buffers, output)?;
        let ticket = match sent {
            Ok(ticket) => ticket,
            Err(trouble) => return Ok(Err(classify(device, trouble))),
        };
        self.in_flight
            .entry(device)
            .or_default()
            .push_back(Pending {
                ticket,
                makes: operation.makes,
            });
        for used in inputs.into_iter().map(|(s, _)| s).chain([slot]) {
            self.fence.entry((device, used)).or_default().push(ticket);
        }
        self.copies.insert((operation.makes, device), Some(ticket));
        Ok(Ok(()))
    }

    /// `salvage`: after a fault, gives up on the devices that failed, lets the others finish, and copies to the host
    /// what the rest of the graph needs. Further faults are added to `faults`.
    fn salvage(&mut self, run: &mut Run<'_>, faults: &mut Vec<Stop>) -> Result<()> {
        let mut done = BTreeSet::new();
        let sticky = loop {
            let faulted: BTreeSet<Device> = faults.iter().map(|f| f.device).collect();
            let sticky = faults.iter().filter(|f| f.sticky).map(|f| f.device);
            let sticky: BTreeSet<Device> = sticky.collect();
            for device in &sticky {
                if done.insert(*device) {
                    self.give_up(run, *device)?;
                }
            }
            match self.collect(run, &faulted, &sticky)? {
                Ok(()) => break sticky,
                Err(stop) => note_fault(run.version, faults, stop),
            }
        };
        for stop in self.release(run, &sticky)? {
            note_fault(run.version, faults, stop);
        }
        Ok(())
    }

    /// One pass of the loop in `salvage`, up to the next fault. A device that is only out of memory finishes its work.
    fn collect(
        &mut self,
        run: &mut Run<'_>,
        faulted: &BTreeSet<Device>,
        sticky: &BTreeSet<Device>,
    ) -> Result<Go<()>> {
        let healthy = self.in_flight.keys().filter(|d| !sticky.contains(d));
        for device in healthy.copied().collect::<Vec<_>>() {
            go!(self.drain_device(run, device));
        }
        self.download_needed(run, faulted)
    }

    /// `give_up`.
    fn give_up(&mut self, run: &mut Run<'_>, device: Device) -> Result<()> {
        for pending in self.in_flight.remove(&device).unwrap_or_default() {
            run.machine.abandon(device, pending.ticket)?;
            run.abandoned.push((device, pending.ticket));
        }
        self.copies.retain(|(_, d), _| *d != device);
        Ok(())
    }

    /// `download_needed`.
    fn download_needed(&mut self, run: &mut Run<'_>, faulted: &BTreeSet<Device>) -> Result<Go<()>> {
        let valid = |((t, d), ticket): (&(Tensor, Device), &Option<Ticket>)| {
            (ticket.is_none() && !faulted.contains(d)).then_some((*t, *d))
        };
        let there: BTreeMap<Tensor, Device> = self.copies.iter().filter_map(valid).collect();
        let available = run.host.keys().chain(there.keys()).copied().collect();
        for tensor in self.graph.rest(&available).starts_from {
            if run.host.contains_key(&tensor) {
                continue;
            }
            let Some(device) = there.get(&tensor) else {
                continue;
            };
            let value = go!(self.read_copy(run, tensor, *device));
            run.host.insert(tensor, value);
        }
        Ok(Ok(()))
    }

    /// `release`: frees the memory of the devices whose work is done, and defers that of the others. Gives the faults it
    /// met.
    fn release(&mut self, run: &mut Run<'_>, sticky: &BTreeSet<Device>) -> Result<Vec<Stop>> {
        let mut unsafe_devices = sticky.clone();
        let mut met = Vec::new();
        let healthy = self.in_flight.keys().filter(|d| !sticky.contains(d));
        for device in healthy.copied().collect::<Vec<_>>() {
            if let Err(stop) = self.drain_device(run, device)? {
                unsafe_devices.insert(device);
                met.push(stop);
            }
        }
        for device in unsafe_devices.clone() {
            self.give_up(run, device)?;
        }
        let mut buffers: Vec<(Device, Buffer)> = std::mem::take(&mut self.buffers)
            .into_iter()
            .map(|((device, _), buffer)| (device, buffer))
            .collect();
        run.machine.shuffle(&mut buffers)?;
        for (device, buffer) in buffers {
            if unsafe_devices.contains(&device) {
                run.deferred.push((device, buffer));
            } else if let Some(trouble) = run.machine.free(device, buffer)? {
                // T3: before the repair, the error was dropped and the buffer with it.
                if run.version.repaired() {
                    unsafe_devices.insert(device);
                    run.deferred.push((device, buffer));
                    met.push(classify(device, trouble));
                }
            }
        }
        Ok(met)
    }
}
