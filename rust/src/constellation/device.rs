//! The devices, each with its memory and its queue, and the faults that strike them. A device does its calculations in
//! the order in which they were submitted, one at a time, and reads and writes its memory when it finishes one. So a
//! host that uses memory too early gets a wrong value here, as it would there.

use super::scenario::{Fault, What};
use super::{Answer, Buffer, Call, Device, Note, Ticket, Trouble, Value};
use crate::error::{state, Result};
use crate::simulation::SplitMix64;
use std::collections::{BTreeMap, VecDeque};

/// The keys of the streams that the seed gives.
const WORK_KEY: i64 = 75;
const FREE_KEY: i64 = 76;

/// The calls that a fault can name. `Work` is the calculation itself, which fails after it was accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Reserve,
    CopyIn,
    Submit,
    Work,
    Wait,
    CopyOut,
    Free,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Reserve,
        Kind::CopyIn,
        Kind::Submit,
        Kind::Work,
        Kind::Wait,
        Kind::CopyOut,
        Kind::Free,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Kind::Reserve => "reserve",
            Kind::CopyIn => "copy-in",
            Kind::Submit => "submit",
            Kind::Work => "work",
            Kind::Wait => "wait",
            Kind::CopyOut => "copy-out",
            Kind::Free => "free",
        }
    }
}

/// How a calculation that hangs ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hang {
    Never,
    /// After so many waits have run out of time.
    After(i64),
}

#[derive(Debug, Clone)]
struct Work {
    ticket: Ticket,
    makes: String,
    inputs: Vec<Buffer>,
    output: Buffer,
    finite: bool,
    failed: Option<Trouble>,
    hang: Option<(usize, Hang)>,
    /// It cannot begin before this tick.
    from: i64,
    /// When it is finished, once that is settled.
    until: Option<i64>,
}

#[derive(Debug, Clone, Default)]
struct Queue {
    memory: BTreeMap<Buffer, Value>,
    work: VecDeque<Work>,
    /// Finished, and not waited for yet.
    finished: BTreeMap<Ticket, Option<Trouble>>,
    /// Its last calculation ended here.
    idle_from: i64,
}

/// A fault with what has come of it.
#[derive(Debug, Clone)]
struct Armed {
    fault: Fault,
    /// Commands from this tick on are counted.
    on: bool,
    /// How many calls of its kind there were.
    seen: i64,
    struck: bool,
}

/// The devices, the clock, and what the trace will tell.
#[derive(Debug)]
pub struct Machine {
    now: i64,
    jitter: i64,
    work: SplitMix64,
    order: SplitMix64,
    faults: Vec<Armed>,
    queues: BTreeMap<Device, Queue>,
    buffers: u64,
    tickets: u64,
    notes: Vec<(i64, Note)>,
}

impl Machine {
    /// A calculation takes 1 to `jitter` + 1 ticks.
    pub fn new(seed: i64, jitter: i64, faults: &[Fault]) -> Machine {
        let armed = |fault: &Fault| Armed {
            fault: *fault,
            on: false,
            seen: 0,
            struck: false,
        };
        Machine {
            now: 0,
            jitter,
            work: SplitMix64::stream(seed, &[WORK_KEY]),
            order: SplitMix64::stream(seed, &[FREE_KEY]),
            faults: faults.iter().map(armed).collect(),
            queues: BTreeMap::new(),
            buffers: 0,
            tickets: 0,
            notes: Vec::new(),
        }
    }

    /// A command begins, which the scenario gave the tick `at`. If the host was busy then, it begins later.
    pub fn begin(&mut self, at: i64) -> Result<()> {
        for armed in &mut self.faults {
            armed.on |= armed.fault.at <= at;
        }
        self.now = at.max(self.now + 1);
        self.settle()
    }

    /// The next step: a tick later, with all that the devices finished by then.
    pub fn step(&mut self) -> Result<()> {
        self.now += 1;
        self.settle()
    }

    pub fn note(&mut self, note: Note) {
        self.notes.push((self.now, note));
    }

    pub fn take_notes(&mut self) -> Vec<(i64, Note)> {
        std::mem::take(&mut self.notes)
    }

    /// The process is gone, and with it its memory and all that it had submitted.
    pub fn forget(&mut self) {
        self.queues.clear();
    }

    /// The order in which a hash map gives its entries, which is another one in each process.
    pub fn shuffle<T>(&mut self, items: &mut [T]) -> Result<()> {
        for last in (1..items.len()).rev() {
            let other = self.order.next_bounded(last as i64 + 1)? as usize;
            items.swap(last, other);
        }
        Ok(())
    }

    /// Counts something that `what` names and gives the fault that strikes it. The first one of the file wins; the others
    /// count too.
    fn hit(&mut self, what: impl Fn(&What) -> bool) -> Option<(usize, What)> {
        let mut hit = None;
        for (i, armed) in self.faults.iter_mut().enumerate() {
            if !armed.on || !what(&armed.fault.what) {
                continue;
            }
            let seen = armed.seen;
            armed.seen += 1;
            if hit.is_none() && armed.fault.strikes_at(seen) {
                hit = Some((i, armed.fault.what));
            }
        }
        hit
    }

    /// The same for a fault that strikes at once.
    pub fn strikes(&mut self, what: impl Fn(&What) -> bool) -> Option<What> {
        let (fault, what) = self.hit(what)?;
        self.struck(fault);
        Some(what)
    }

    fn struck(&mut self, fault: usize) {
        if !std::mem::replace(&mut self.faults[fault].struck, true) {
            self.note(Note::Struck { fault: fault + 1 });
        }
    }

    fn trouble(&mut self, device: Device, kind: Kind) -> Option<Trouble> {
        let hit = self.strikes(
            |w| matches!(w, What::Device { device: d, call, .. } if (*d, *call) == (device, kind)),
        );
        match hit {
            Some(What::Device { trouble, .. }) => Some(trouble),
            _ => None,
        }
    }

    fn queue(&mut self, device: Device) -> &mut Queue {
        self.queues.entry(device).or_default()
    }

    fn told(&mut self, device: Device, call: Call, failed: Option<Trouble>) {
        let answer = failed.map_or(Answer::Ok, Answer::Refused);
        self.note(Note::Called {
            device,
            call,
            answer,
        });
    }

    pub fn reserve(&mut self, device: Device) -> Result<std::result::Result<Buffer, Trouble>> {
        self.step()?;
        if let Some(trouble) = self.trouble(device, Kind::Reserve) {
            self.told(device, Call::Reserve { buffer: None }, Some(trouble));
            return Ok(Err(trouble));
        }
        self.buffers += 1;
        let buffer = Buffer(self.buffers);
        self.queue(device).memory.insert(buffer, Value::garbage());
        let call = Call::Reserve {
            buffer: Some(buffer),
        };
        self.told(device, call, None);
        Ok(Ok(buffer))
    }

    /// Copies a value into memory at once, whatever is in the queue.
    pub fn copy_in(
        &mut self,
        device: Device,
        buffer: Buffer,
        tensor: &str,
        value: &Value,
    ) -> Result<Option<Trouble>> {
        self.step()?;
        let failed = self.trouble(device, Kind::CopyIn);
        let value = match failed {
            None => value.clone(),
            Some(_) => Value::garbage(),
        };
        match self.queue(device).memory.get_mut(&buffer) {
            Some(place) => *place = value,
            None => return state(format!("{device} has no {buffer} to copy into")),
        }
        let tensor = tensor.into();
        self.told(device, Call::CopyIn { buffer, tensor }, failed);
        Ok(failed)
    }

    pub fn submit(
        &mut self,
        device: Device,
        makes: &str,
        finite: bool,
        inputs: Vec<Buffer>,
        output: Buffer,
    ) -> Result<std::result::Result<Ticket, Trouble>> {
        self.step()?;
        let refused = self.trouble(device, Kind::Submit);
        let ticket = match refused {
            Some(_) => None,
            None => {
                self.tickets += 1;
                Some(Ticket(self.tickets))
            }
        };
        let call = Call::Submit {
            ticket,
            makes: makes.into(),
            inputs: inputs.clone(),
            output,
        };
        self.told(device, call, refused);
        let Some(ticket) = ticket else {
            return Ok(Err(refused.expect("a refused call has a trouble")));
        };
        let failed = self.trouble(device, Kind::Work);
        // A calculation that hangs is noticed at the first wait that runs out of time.
        let hang = match self.hit(|w| matches!(w, What::Hang { device: d, .. } if *d == device)) {
            Some((fault, What::Hang { waits, .. })) => {
                Some((fault, waits.map_or(Hang::Never, Hang::After)))
            }
            _ => None,
        };
        let from = self.now;
        self.queue(device).work.push_back(Work {
            ticket,
            makes: makes.into(),
            inputs,
            output,
            finite,
            failed,
            hang,
            from,
            until: None,
        });
        self.schedule(device)?;
        Ok(Ok(ticket))
    }

    /// Settles when the calculations of the queue are finished, up to one that hangs.
    fn schedule(&mut self, device: Device) -> Result<()> {
        let Machine {
            queues,
            work,
            jitter,
            ..
        } = self;
        let queue = queues.entry(device).or_default();
        let mut idle_from = queue.idle_from;
        for next in &mut queue.work {
            if next.hang.is_some() {
                break;
            }
            let until = match next.until {
                Some(until) => until,
                None => idle_from.max(next.from) + 1 + work.next_bounded(*jitter + 1)?,
            };
            next.until = Some(until);
            idle_from = until;
        }
        Ok(())
    }

    /// Lets the devices finish what they finish by now, in the order of time.
    fn settle(&mut self) -> Result<()> {
        loop {
            let first = |(device, queue): (&Device, &Queue)| {
                let until = queue.work.front()?.until?;
                Some((until, *device))
            };
            match self.queues.iter().filter_map(first).min() {
                Some((until, device)) if until <= self.now => self.finish(device, until),
                _ => return Ok(()),
            }
        }
    }

    fn finish(&mut self, device: Device, at: i64) {
        let queue = self.queue(device);
        let work = queue.work.pop_front().expect("a queue with a first entry");
        let input = |b: &Buffer| queue.memory.get(b).cloned().unwrap_or(Value::garbage());
        let inputs: Vec<Value> = work.inputs.iter().map(input).collect();
        let value = match work.failed {
            None => Value::made(&work.makes, &inputs, work.finite),
            Some(_) => Value::garbage(),
        };
        if let Some(place) = queue.memory.get_mut(&work.output) {
            *place = value;
        }
        queue.idle_from = at;
        queue.finished.insert(work.ticket, work.failed);
        let note = Note::Finished {
            device,
            ticket: work.ticket,
            failed: work.failed,
        };
        self.notes.push((at, note));
    }

    /// Waits until a calculation is finished. With one before it that hangs, or if it hangs itself, the time runs out.
    pub fn wait(&mut self, device: Device, ticket: Ticket) -> Result<Answer> {
        self.step()?;
        if let Some(trouble) = self.trouble(device, Kind::Wait) {
            self.told(device, Call::Wait { ticket }, Some(trouble));
            return Ok(Answer::Refused(trouble));
        }
        let queue = self.queue(device);
        let waiting = queue.work.iter().position(|w| w.ticket == ticket);
        if let Some(place) = waiting {
            let mut up_to_it = queue.work.iter().take(place + 1);
            let hanging = up_to_it.position(|w| w.hang.is_some());
            let before = hanging.unwrap_or(place + 1);
            let until = before.checked_sub(1).and_then(|i| queue.work[i].until);
            self.now = self.now.max(until.unwrap_or(0));
            self.settle()?;
            if hanging.is_some() {
                return self.run_out(device, ticket);
            }
        }
        let Some(failed) = self.queue(device).finished.remove(&ticket) else {
            return state(format!("{device} knows no {ticket} to wait for"));
        };
        let answer = failed.map_or(Answer::Ok, Answer::Failed);
        self.note(Note::Called {
            device,
            call: Call::Wait { ticket },
            answer,
        });
        Ok(answer)
    }

    /// The calculation in front hangs, and the time of a wait runs out.
    fn run_out(&mut self, device: Device, ticket: Ticket) -> Result<Answer> {
        let now = self.now;
        let first = self.queue(device).work.front_mut();
        let Some((work, (fault, hang))) = first.and_then(|w| w.hang.map(|h| (w, h))) else {
            return state(format!("{device} does not hang"));
        };
        match hang {
            Hang::Never => {}
            Hang::After(1) => {
                work.hang = None;
                work.from = now;
            }
            Hang::After(waits) => work.hang = Some((fault, Hang::After(waits - 1))),
        }
        self.struck(fault);
        self.told(device, Call::Wait { ticket }, Some(Trouble::Timeout));
        self.schedule(device)?;
        Ok(Answer::Refused(Trouble::Timeout))
    }

    /// Copies a value out of memory at once, whatever is in the queue.
    pub fn copy_out(
        &mut self,
        device: Device,
        buffer: Buffer,
        tensor: &str,
    ) -> Result<std::result::Result<Value, Trouble>> {
        self.step()?;
        let failed = self.trouble(device, Kind::CopyOut);
        let Some(value) = self.queue(device).memory.get(&buffer).cloned() else {
            return state(format!("{device} has no {buffer} to copy from"));
        };
        let tensor = tensor.into();
        self.told(device, Call::CopyOut { buffer, tensor }, failed);
        Ok(failed.map_or(Ok(value), Err))
    }

    pub fn free(&mut self, device: Device, buffer: Buffer) -> Result<Option<Trouble>> {
        self.step()?;
        let failed = self.trouble(device, Kind::Free);
        let queue = self.queue(device);
        if !queue.memory.contains_key(&buffer) {
            return state(format!("{device} has no {buffer} to free"));
        }
        if failed.is_none() {
            queue.memory.remove(&buffer);
        }
        self.told(device, Call::Free { buffer }, failed);
        Ok(failed)
    }

    pub fn abandon(&mut self, device: Device, ticket: Ticket) -> Result<()> {
        self.step()?;
        self.told(device, Call::Abandon { ticket }, None);
        Ok(())
    }
}
