//! One program: it runs its commands one after the other, one [`Step`] at a time, in the order of NeuralSurgeon's
//! `Session`, `RunWriter`, `Run.load_snapshot`, `analyze`, `Registry` and `adapters.register`. A command that trains
//! has two threads, and each has a timer: the training loop, and the one that writes the recorded numbers.

use super::disk::{files_of, path, temporary, Disk, Found};
use super::{
    Cause, Command, Content, Dropped, Event, File, Finding, Meta, Note, Record, RunRecords,
    Scheduler, Settings, Status, Step, Trained, Training, Unfinished, Verdict, When, Why,
};
use crate::error::{state, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

/// A heartbeat that is older than this many ticks is that of a run that was killed or is busy. In the source it is 15
/// seconds. Ticks are no lengths of time: what matters is that a heartbeat can be older and can be younger.
pub const HEARTBEAT_TICKS: i64 = 15;

type Context<'a> = NodeContext<'a, RunRecords>;

/// A place in a program: a step, and which of several with that name. Without a number it is the first to come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub step: Step,
    pub number: Option<i64>,
}

impl Place {
    fn is(self, act: &Act) -> bool {
        self.step == act.step && self.number.is_none_or(|n| n == act.number)
    }
}

/// A fault that strikes this program once: at the first step from tick `at` on that it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strike {
    Kill {
        at: i64,
        when: When,
        place: Place,
    },
    /// The thread that is to do the step stands still first.
    Pause {
        at: i64,
        before: Place,
        ticks: i64,
    },
    /// The disk is full from before one step until before another one, or for good.
    /// The other step has to be one that the program comes to without room. At `afa2700` it does not come to `open-meta` and
    /// `write-meta` then, so a disk that waits for them stays full.
    Full {
        at: i64,
        before: Place,
        until: Option<Place>,
    },
}

/// A strike, or the end of a full disk.
#[derive(Debug, Clone, Copy)]
enum Waiting {
    Strike(Strike),
    Room(Place),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Thread {
    Main,
    Writer,
}

impl Thread {
    /// The name of its timer.
    fn timer(self) -> &'static str {
        match self {
            Thread::Main => "main",
            Thread::Writer => "writer",
        }
    }
}

/// A step to do.
#[derive(Debug, Clone, Copy)]
struct Act {
    step: Step,
    number: i64,
    /// What `AppendEvent` appends.
    event: Option<Event>,
}

fn act(step: Step, number: i64) -> Act {
    let event = None;
    Act {
        step,
        number,
        event,
    }
}

fn append(event: Event) -> Act {
    Act {
        step: Step::AppendEvent,
        number: event.step(),
        event: Some(event),
    }
}

fn save(file: File, number: i64) -> [Act; 3] {
    [Step::Open(file), Step::Write(file), Step::Rename(file)].map(|step| act(step, number))
}

/// The rows of some steps, on their way to the disk.
#[derive(Debug, Clone, Copy)]
struct Batch {
    part: i64,
    first: i64,
    last: i64,
}

/// The process of the command being run: what a kill takes away.
#[derive(Debug)]
struct Process {
    command: u64,
    line: Command,
    todo: VecDeque<Act>,
    result: (i64, Why),
    /// The number of the last analysis.
    analyses: i64,
    /// The command saw a run going on, and looks again when its analysis is over.
    looks_again: bool,
    /// The file that each thread is writing: its place on the disk and the name it was opened under.
    open: [Option<(usize, String)>; 2],

    // A training.
    dir: String,
    training: Training,
    /// The step that the loop is at.
    step: i64,
    /// How many steps this process did.
    done: i64,
    closing: bool,
    /// The loop was left before its last step.
    left: bool,
    /// The first step whose rows are still in memory.
    rows_from: Option<i64>,
    part: i64,
    /// Batches that the writing thread has not finished, and what it is to do for the first of them.
    batches: VecDeque<Batch>,
    writer_todo: VecDeque<Act>,
    dropped: Dropped,
    events_waiting: VecDeque<Event>,
    /// The snapshots of this process, oldest first.
    snapshots: VecDeque<i64>,
    /// The last snapshot, whose scheduler state is written before the next step.
    state_due: Option<i64>,
    /// A heartbeat is due when the files of this step are written (`afa2700`).
    beat_due: bool,
    /// When the main thread did its last step.
    main_done: i64,
    /// It comes before the snapshot of this step.
    beat_first: bool,
    findings: Vec<Finding>,
    chosen: Option<i64>,

    // The registry.
    cache: Vec<String>,
    record: Option<Record>,
    version: Option<i64>,

    // A reader.
    status: Option<Status>,
}

pub struct Program {
    disk: Rc<RefCell<Disk>>,
    settings: Settings,
    /// A step takes one tick and up to this many more, drawn for each.
    jitter: i64,
    strikes: Vec<Waiting>,
    queue: VecDeque<(u64, Command)>,
    process: Option<Process>,
}

impl Program {
    pub fn new(
        disk: Rc<RefCell<Disk>>,
        settings: Settings,
        jitter: i64,
        strikes: impl Iterator<Item = Strike>,
    ) -> Program {
        Program {
            disk,
            settings,
            jitter,
            strikes: strikes.map(Waiting::Strike).collect(),
            queue: VecDeque::new(),
            process: None,
        }
    }

    fn schedule(&self, context: &mut Context<'_>, thread: Thread) -> Result<()> {
        let more = match self.jitter {
            0 => 0,
            jitter => context.draw(jitter + 1)?,
        };
        context.start_timer(thread.timer(), 1 + more)
    }

    fn start_next(&mut self, context: &mut Context<'_>) -> Result<()> {
        let Some((command, line)) = self.queue.pop_front() else {
            return Ok(());
        };
        context.observe(Note::Started {
            command,
            line: line.clone(),
        });
        let mut process = Process {
            command,
            todo: VecDeque::new(),
            result: (0, Why::Done),
            analyses: 0,
            looks_again: false,
            open: [None, None],
            dir: String::new(),
            training: Training {
                weights: Vec::new(),
                rate: self.settings.scheduler.first(),
                calls: 0,
                random: 0,
            },
            step: 0,
            done: 0,
            closing: false,
            left: false,
            rows_from: None,
            part: 0,
            batches: VecDeque::new(),
            writer_todo: VecDeque::new(),
            dropped: Dropped::default(),
            events_waiting: VecDeque::new(),
            snapshots: VecDeque::new(),
            state_due: None,
            beat_due: false,
            main_done: 0,
            beat_first: false,
            findings: Vec::new(),
            chosen: None,
            cache: Vec::new(),
            record: None,
            version: None,
            status: None,
            line,
        };
        process.begin(&self.settings, &self.disk.borrow());
        self.process = Some(process);
        self.schedule(context, Thread::Main)
    }

    /// Takes the first strike that this finds, if there is one.
    fn take<T>(&mut self, find: impl Fn(&Waiting) -> Option<T>) -> Option<T> {
        let i = self.strikes.iter().position(|w| find(w).is_some())?;
        find(&self.strikes.remove(i))
    }

    fn killed(&mut self, now: i64, here: &Act, at_this: When) -> bool {
        self.take(|w| match w {
            Waiting::Strike(Strike::Kill { at, when, place }) => {
                (*at <= now && *when == at_this && place.is(here)).then_some(())
            }
            _ => None,
        })
        .is_some()
    }

    /// The disk fills up, or has room again, just before this step.
    fn change_room(&mut self, context: &mut Context<'_>, now: i64, here: &Act) {
        let room = self.take(|w| match w {
            Waiting::Room(place) => place.is(here).then_some(()),
            Waiting::Strike(_) => None,
        });
        let full = self.take(|w| match w {
            Waiting::Strike(Strike::Full { at, before, until }) => {
                (*at <= now && before.is(here)).then_some(*until)
            }
            _ => None,
        });
        if room.is_some() {
            self.disk.borrow_mut().full = false;
            context.observe(Note::DiskFull { full: false });
        }
        if let Some(until) = full {
            self.disk.borrow_mut().full = true;
            self.strikes.extend(until.map(Waiting::Room));
            context.observe(Note::DiskFull { full: true });
        }
    }

    /// The process is gone. What it wrote stays; its lock is free.
    fn end(&mut self, context: &mut Context<'_>, command: u64) -> Result<()> {
        self.disk.borrow_mut().unlock(command);
        self.process = None;
        context.cancel_timer(Thread::Main.timer())?;
        context.cancel_timer(Thread::Writer.timer())?;
        self.start_next(context)
    }

    /// One turn of one thread.
    fn turn(&mut self, context: &mut Context<'_>, thread: Thread) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        let Some(process) = self.process.as_mut() else {
            return Ok(());
        };
        let command = process.command;
        let Some(here) = process.next(thread, &self.settings) else {
            return Ok(()); // the writing thread waits for a batch
        };
        let pause = self.take(|w| match w {
            Waiting::Strike(Strike::Pause { at, before, ticks }) => {
                (*at <= now && before.is(&here)).then_some(*ticks)
            }
            _ => None,
        });
        if let Some(ticks) = pause {
            context.observe(Note::Paused {
                command,
                before: here.step,
                number: here.number,
                ticks,
            });
            return context.start_timer(thread.timer(), ticks);
        }
        self.change_room(context, now, &here);
        let killed = |when| Note::Killed {
            command,
            when,
            step: here.step,
            number: here.number,
        };
        if self.killed(now, &here, When::Before) {
            context.observe(killed(When::Before));
            return self.end(context, command);
        }
        let Some(mut process) = self.process.take() else {
            return Ok(());
        };
        let idle = process.batches.is_empty();
        let done = {
            let mut world = World {
                disk: &mut self.disk.borrow_mut(),
                settings: &self.settings,
                now,
                notes: Vec::new(),
            };
            let done = process.perform(&mut world, thread, here);
            world.notes.into_iter().for_each(|n| context.observe(n));
            done
        };
        let wake = idle && !process.batches.is_empty();
        self.process = Some(process);
        if done == Done::Ended {
            return self.end(context, command);
        }
        if done == Done::Yes && self.killed(now, &here, When::After) {
            context.observe(killed(When::After));
            return self.end(context, command);
        }
        if wake {
            self.schedule(context, Thread::Writer)?;
        }
        match thread {
            // It waits for something: it looks again a tick later.
            _ if done == Done::Blocked => context.start_timer(thread.timer(), 1),
            Thread::Writer if self.process.as_ref().is_some_and(Process::writer_is_idle) => Ok(()),
            _ => self.schedule(context, thread),
        }
    }
}

impl NodeBehavior<RunRecords> for Program {
    fn on_start(&mut self, _context: &mut Context<'_>) -> Result<()> {
        Ok(())
    }

    fn on_message(
        &mut self,
        _context: &mut Context<'_>,
        _message: &Message<super::Run>,
    ) -> Result<()> {
        state("Programs meet on the disk alone")
    }

    fn on_input(&mut self, context: &mut Context<'_>, input: &super::Run) -> Result<()> {
        self.queue.push_back((input.command, input.line.clone()));
        match self.process {
            None => self.start_next(context),
            Some(_) => Ok(()),
        }
    }

    fn on_timer(&mut self, context: &mut Context<'_>, name: &str) -> Result<()> {
        match name {
            "main" => self.turn(context, Thread::Main),
            _ => self.turn(context, Thread::Writer),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Done {
    Yes,
    /// Nothing happened: another thread or process has to be done first.
    Blocked,
    Ended,
}

/// What a step works on beside its own process.
struct World<'a> {
    disk: &'a mut Disk,
    settings: &'a Settings,
    now: i64,
    notes: Vec<Note>,
}

/// Why a step did not work.
enum Trouble {
    /// An `OSError`.
    Os,
    Why(Why),
}

impl Process {
    fn begin(&mut self, settings: &Settings, disk: &Disk) {
        match &self.line {
            Command::Train { .. } => self.start_run(settings),
            Command::Resume { .. } => {
                self.todo.push_back(act(Step::ListSnapshots, 1));
            }
            Command::Hash { .. } | Command::Register { .. } => {
                self.todo.push_back(act(Step::ReadCache, 1));
            }
            Command::Analyze { run } => {
                self.dir = run.clone();
                // Since the repair of T19 the command looks for itself, if there is a `meta.json` to look at.
                if settings.version.kept() && disk.exists(&path(run, File::Meta, 0)) {
                    self.todo.push_back(act(Step::ReadStatus, 4));
                }
                self.analyze_and_save(settings);
            }
            Command::Judge { .. } => {
                let reads = [Step::ReadMeta, Step::ReadFindings, Step::Exit];
                self.todo.extend(reads.map(|step| act(step, 1)));
            }
        }
    }

    /// `inspect(...)`: a directory and a first `meta.json`.
    fn start_run(&mut self, settings: &Settings) {
        match settings.version.repaired() {
            false => {
                let steps = [Step::PickName, Step::MakeDir];
                self.todo.extend(steps.map(|step| act(step, 1)));
            }
            true => self.todo.push_back(act(Step::ClaimDir, 1)),
        }
        self.todo.extend(save(File::Meta, self.step));
    }

    fn writer_is_idle(&self) -> bool {
        self.batches.is_empty() && self.writer_todo.is_empty()
    }

    /// The step a thread is at.
    fn next(&mut self, thread: Thread, settings: &Settings) -> Option<Act> {
        match thread {
            Thread::Main => {
                if self.todo.is_empty() {
                    match self.step < settings.steps && !self.left {
                        true => self.iterate(settings),
                        false => self.close(settings),
                    }
                }
                self.todo.front().copied()
            }
            Thread::Writer => {
                if let (true, Some(batch)) = (self.writer_todo.is_empty(), self.batches.front()) {
                    self.writer_todo.extend(save(File::Stats, batch.part));
                    self.writer_todo.extend(save(File::Scalars, batch.part));
                }
                self.writer_todo.front().copied()
            }
        }
    }

    /// One iteration of the training loop, as far as nothing goes wrong. What follows a snapshot is added when it is
    /// there.
    fn iterate(&mut self, settings: &Settings) {
        let k = self.step;
        self.save_state();
        self.todo.push_back(act(Step::OptimizerStep, k));
        let waiting = k + 1 - self.rows_from.unwrap_or(k);
        if waiting >= settings.flush_every {
            self.todo.push_back(act(Step::QueueBatch, self.part));
            // It is written within the step, before the count goes up.
            self.todo.extend(save(File::Meta, k));
        }
        // `max_steps` counts from the first step of the whole training, and is looked at after each step. That is so in
        // the older commits too; their models stop only at the step itself, and stay as they were recorded.
        let counts_on = settings.version.settled();
        let end = self.line.end().filter(|end| match end.by {
            Cause::MaxSteps if counts_on => k >= end.after,
            _ => k == end.after,
        });
        let asked = end.is_some_and(|end| end.by == Cause::Stop);
        let regular = settings.snapshot_every > 0 && k % settings.snapshot_every == 0;
        self.beat_first = asked && !regular;
        if asked || regular {
            self.todo.extend(save(File::Snapshot, k));
        }
        if let Some(end) = end {
            self.left = true;
            if matches!(end.by, Cause::Error | Cause::LateError | Cause::Interrupt) {
                self.result = (1, Why::Raised);
            }
            if end.by != Cause::Interrupt {
                return;
            }
        }
        if settings.scheduler != Scheduler::None {
            self.todo.push_back(act(Step::SchedulerStep, k));
        }
    }

    /// `_flush_extra_state`
    fn save_state(&mut self) {
        if let Some(step) = self.state_due.take() {
            self.todo.extend(save(File::State, step));
        }
    }

    /// `Session.close`
    fn close(&mut self, settings: &Settings) {
        self.closing = true;
        self.save_state();
        let kept = settings.version.kept();
        if settings.version.settled() && !kept {
            self.todo.push_back(act(Step::RemoveHeartbeat, 1));
        }
        let last = self.rows_from.map(|_| act(Step::QueueBatch, self.part));
        let end = save(File::FinalMeta, self.step);
        match settings.version.repaired() {
            false => {
                self.todo.extend(end);
                self.todo.extend(last);
                self.todo.push_back(act(Step::Join, 1));
            }
            true => {
                self.todo.extend(last);
                let steps = [Step::Join, Step::CloseEvents];
                self.todo.extend(steps.map(|step| act(step, 1)));
                let settled = settings.version.settled();
                let remove = |n| settled.then(|| act(Step::RemoveFindings, n));
                if settled {
                    self.todo.extend(save(File::Tensors, 1));
                }
                self.todo.extend(kept.then(|| act(Step::Heartbeat, 1)));
                self.todo.extend(remove(1));
                self.todo.extend(end);
                self.todo.extend(remove(2));
                self.todo
                    .extend(kept.then(|| act(Step::RemoveHeartbeat, 1)));
            }
        }
        self.analyze_and_save(settings);
    }

    /// `analyze(path)`. Since `1c74c4f` what is saved depends on what is seen, so that the steps come one by one.
    fn analyze_and_save(&mut self, settings: &Settings) {
        self.todo.push_back(act(Step::Analyze, 1));
        if !settings.version.settled() {
            self.save_findings(1);
        }
    }

    fn save_findings(&mut self, number: i64) {
        self.todo.extend(save(File::Findings, number));
        self.analyzed();
    }

    /// An analysis is over. A command that saw the run going on before it looks once more.
    fn analyzed(&mut self) {
        self.todo.push_back(match self.looks_again {
            true => act(Step::ReadStatus, 5),
            false => act(Step::Exit, 1),
        });
    }

    fn todo(&mut self, thread: Thread) -> &mut VecDeque<Act> {
        match thread {
            Thread::Main => &mut self.todo,
            Thread::Writer => &mut self.writer_todo,
        }
    }

    /// Puts steps before what is left to do.
    fn first(&mut self, thread: Thread, acts: impl DoubleEndedIterator<Item = Act>) {
        let todo = self.todo(thread);
        acts.rev().for_each(|a| todo.push_front(a));
    }

    /// Ends the command with this result. It lets go of the lock on the way out.
    fn leave(&mut self, world: &mut World<'_>, code: i64, why: Why) {
        self.result = (code, why);
        self.todo.clear();
        if world.disk.holds(self.command) {
            self.todo.push_back(act(Step::Unlock, 2));
        }
        self.todo.push_back(act(Step::Exit, 1));
    }

    /// Does one step. What comes next is in `todo`.
    fn perform(&mut self, world: &mut World<'_>, thread: Thread, here: Act) -> Done {
        if here.step == Step::Join && !self.writer_is_idle() {
            return Done::Blocked;
        }
        if here.step == Step::Lock && !world.disk.try_lock(self.command) {
            return Done::Blocked;
        }
        self.todo(thread).pop_front();
        if here.step == Step::Exit {
            let (code, why) = self.result.clone();
            let command = self.command;
            world.notes.push(Note::Exited { command, code, why });
            return Done::Ended;
        }
        let result = match here.step {
            Step::Open(file) => {
                self.open_file(world, thread, file, here.number);
                Ok(())
            }
            Step::Write(file) => self.write_file(world, thread, file, here.number),
            Step::Rename(file) => self.rename_file(world, thread, file, here.number),
            _ => self.step(world, thread, here),
        };
        match result {
            Ok(()) => {}
            Err(Trouble::Os) => self.failed(world, thread, here),
            Err(Trouble::Why(why)) => self.leave(world, 1, why),
        }
        if thread == Thread::Writer && self.writer_todo.is_empty() {
            self.batches.pop_front();
        }
        self.skip_live_meta(world);
        self.beat_when_due(world);
        if thread == Thread::Main {
            self.main_done = world.now;
        }
        Done::Yes
    }

    /// While a run goes on, `tensors.json` is written right before `meta.json`. If there is no room for it, the program
    /// does not come to `meta.json`. The older models write `meta.json` alone, and stay as they were recorded.
    fn skip_live_meta(&mut self, world: &World<'_>) {
        let next = self.todo.front().map(|act| act.step);
        if world.settings.version.kept() && world.disk.full && next == Some(Step::Open(File::Meta))
        {
            self.todo.drain(..3);
        }
    }

    /// The source writes its heartbeat last, after the numbers and the snapshot of the step; but the snapshot of a run that
    /// is asked to stop comes after it, unless one was due anyway. The two models that have a heartbeat before `afa2700`
    /// write it with the step itself, and stay as they were recorded.
    fn beat_when_due(&mut self, world: &mut World<'_>) {
        let of_the_step = |act: &Act| {
            matches!(
                act.step,
                Step::Open(File::Snapshot) if !self.beat_first
            ) || matches!(
                act.step,
                Step::QueueBatch
                    | Step::Open(File::Meta)
                    | Step::Write(File::Meta | File::Snapshot)
                    | Step::Rename(File::Meta | File::Snapshot)
                    | Step::RemoveSnapshot
                    | Step::RemoveState
                    | Step::AppendEvent
            )
        };
        if self.beat_due && !self.todo.front().is_some_and(of_the_step) {
            self.beat_due = false;
            self.beat(world, None);
        }
    }

    /// `taken`: when the source looks at the clock, if that is before this step.
    fn beat(&self, world: &mut World<'_>, taken: Option<i64>) {
        world.disk.beat(&self.dir, taken.unwrap_or(world.now));
        let (command, ok) = (self.command, !world.disk.full);
        world.notes.push(Note::Beat { command, ok, taken });
    }

    fn path(&self, file: File, number: i64) -> String {
        match &self.line {
            Command::Register { adapter, .. } => path(adapter, file, number),
            _ => path(&self.dir, file, number),
        }
    }

    fn open_file(&mut self, world: &mut World<'_>, thread: Thread, file: File, number: i64) {
        // The state is only written if its snapshot is still there.
        if file == File::State && !world.disk.exists(&self.path(File::Snapshot, number)) {
            self.skip_file(thread, file);
            return;
        }
        let command = self.command;
        let path = temporary(world.settings.version, &self.path(file, number), command);
        self.open[thread as usize] = Some((world.disk.open(&path), path.clone()));
        world.notes.push(Note::Opened { command, path });
    }

    /// What is left to do for a file is not done.
    fn skip_file(&mut self, thread: Thread, file: File) {
        self.todo(thread)
            .retain(|a| a.step != Step::Write(file) && a.step != Step::Rename(file));
    }

    fn write_file(
        &mut self,
        world: &mut World<'_>,
        thread: Thread,
        file: File,
        number: i64,
    ) -> std::result::Result<(), Trouble> {
        let content = self.content(world.settings, file, number);
        let (id, path) = self.open[thread as usize].clone().expect("a file is open");
        let ok = world.disk.write(id, content.clone());
        world.notes.push(Note::Wrote {
            command: self.command,
            path,
            content,
            ok,
        });
        ok.then_some(()).ok_or(Trouble::Os)
    }

    fn rename_file(
        &mut self,
        world: &mut World<'_>,
        thread: Thread,
        file: File,
        number: i64,
    ) -> std::result::Result<(), Trouble> {
        let to = self.path(file, number);
        let (_, from) = self.open[thread as usize].take().expect("a file is open");
        self.rename(world, from, to)?;
        match file {
            File::Snapshot => self.snapshot_is_there(world.settings, number),
            File::Meta if world.settings.version.kept() => self.beat_due |= self.done == 0,
            File::Meta => world.disk.beat(&self.dir, world.now),
            _ => {}
        }
        if file == File::Record {
            let record = self.record.clone().expect("the record was written");
            self.result = (0, Why::Registered(record));
        }
        Ok(())
    }

    fn rename(
        &mut self,
        world: &mut World<'_>,
        from: String,
        to: String,
    ) -> std::result::Result<(), Trouble> {
        let ok = world.disk.rename(&from, &to);
        let command = self.command;
        world.notes.push(Note::Renamed {
            command,
            from,
            to,
            ok,
        });
        ok.then_some(()).ok_or(Trouble::Os)
    }

    fn snapshot_is_there(&mut self, settings: &Settings, step: i64) {
        if settings.scheduler != Scheduler::None {
            self.state_due = Some(step);
        }
        self.snapshots.push_back(step);
        let mut acts = Vec::new();
        while self.snapshots.len() as i64 > settings.keep_snapshots {
            let old = self.snapshots.pop_front().expect("there are some");
            acts.push(act(Step::RemoveSnapshot, old));
            if settings.scheduler != Scheduler::None {
                acts.push(act(Step::RemoveState, old));
            }
        }
        acts.push(append(Event::Snapshot { step }));
        self.first(Thread::Main, acts.into_iter());
    }

    /// What a file says when it is written now.
    fn content(&mut self, settings: &Settings, file: File, number: i64) -> Content {
        let command = self.command;
        let meta = |status| {
            Content::Meta(Meta {
                command,
                status,
                steps: number,
                dropped: self.dropped,
            })
        };
        match file {
            File::Stats | File::Scalars => {
                let batch = self.batches.front().expect("a batch is being written");
                Content::Rows {
                    command,
                    first: batch.first,
                    last: batch.last,
                }
            }
            File::Meta => meta(Status::Running),
            File::FinalMeta => meta(match self.result.0 {
                0 => Status::Ok,
                _ => Status::Error,
            }),
            File::Snapshot => Content::Snapshot {
                command,
                step: number,
                saved: Rc::new(self.training.clone()),
            },
            File::State => Content::State {
                command,
                step: number,
                calls: self.training.calls,
                rate: (settings.version.repaired()).then(|| self.training.rate.clone()),
                unfinished: self.unfinished(settings),
            },
            File::Findings => Content::Findings(self.findings.clone()),
            File::Tensors => Content::Tensors,
            File::Cache => Content::Cache(self.cache.clone()),
            File::Record => {
                let Command::Register { adapter, name } = &self.line else {
                    unreachable!("only register writes a record")
                };
                let record = Record {
                    adapter: adapter.clone(),
                    name: name.clone(),
                    version: self.version,
                };
                self.record = Some(record.clone());
                Content::Record(record)
            }
        }
    }

    /// `_unfinished`, for a loop that calls the scheduler once after each optimizer step. It must have done so after two
    /// of them before anything is concluded.
    fn unfinished(&self, settings: &Settings) -> Option<Unfinished> {
        if !(settings.version.settled() && self.closing && self.left) {
            return None;
        }
        match self.line.end()?.by {
            Cause::Interrupt => None, // the call was counted
            by if by.is_seen() => Some(match self.done > 2 {
                true => Unfinished::Missing,
                false => Unfinished::Unknown,
            }),
            // Since the repair of T18 an error in what looks like the next iteration is told of from the start.
            Cause::LateError if settings.version.kept() => Some(Unfinished::Unknown),
            // It looks like a normal end, after which the loop may still have called the scheduler or not.
            _ => (self.done > 2).then_some(Unfinished::Unknown),
        }
    }

    /// Every other step.
    fn step(
        &mut self,
        world: &mut World<'_>,
        thread: Thread,
        here: Act,
    ) -> std::result::Result<(), Trouble> {
        let command = self.command;
        let settings = world.settings;
        match here.step {
            Step::PickName => {
                self.dir = world.disk.free_name(self.line.run().expect("it trains"));
                let dir = self.dir.clone();
                world.notes.push(Note::NamePicked { command, dir });
            }
            Step::MakeDir | Step::ClaimDir => {
                if here.step == Step::ClaimDir {
                    self.dir = world.disk.free_name(self.line.run().expect("it trains"));
                }
                let made = world.disk.make_dir(&self.dir);
                let dir = self.dir.clone();
                world.notes.push(Note::DirReady { command, dir, made });
            }
            Step::OptimizerStep => {
                let with = Trained {
                    data: here.number,
                    rate: self.training.rate.clone(),
                    random: self.training.random,
                };
                self.training.weights.push(with.clone());
                self.training.random += 1;
                self.rows_from.get_or_insert(here.number);
                self.step += 1;
                self.done += 1;
                match settings.version.kept() {
                    true => self.beat_due = true,
                    false => world.disk.beat(&self.dir, world.now),
                }
                world.notes.push(Note::Stepped {
                    command,
                    step: here.number,
                    with,
                });
            }
            Step::SchedulerStep => {
                self.training.calls += 1;
                let calls = self.training.calls;
                if !self.left {
                    self.training.rate = settings.scheduler.next(&self.training.rate, calls);
                }
                let rate = self.training.rate.clone();
                world.notes.push(Note::Scheduled {
                    command,
                    calls,
                    rate,
                });
            }
            Step::QueueBatch => {
                let first = self.rows_from.take().expect("there are rows");
                let last = self.step - 1;
                let dropped = self.batches.len() as i64 >= settings.queue;
                let part = self.part;
                self.part += 1;
                world.notes.push(Note::Queued {
                    command,
                    part,
                    first,
                    last,
                    dropped,
                });
                if dropped {
                    self.lose(Thread::Main, first, last);
                } else {
                    self.batches.push_back(Batch { part, first, last });
                }
            }
            Step::RemoveSnapshot | Step::RemoveState => {
                let file = match here.step {
                    Step::RemoveSnapshot => File::Snapshot,
                    _ => File::State,
                };
                if !self.remove(world, self.path(file, here.number)) && file == File::Snapshot {
                    // Both are removed in one go, and the first error ends that.
                    self.todo
                        .retain(|a| (a.step, a.number) != (Step::RemoveState, here.number));
                }
            }
            Step::AppendEvent => return self.append_event(world, here),
            Step::Join => world.notes.push(Note::Joined { command }),
            Step::CloseEvents => {
                self.append_waiting(world);
                let lost = self.events_waiting.len() as i64;
                self.dropped.events += lost;
                world.notes.push(Note::EventsClosed { command, lost });
            }
            Step::Heartbeat => self.beat(world, Some(self.main_done)),
            Step::RemoveHeartbeat => {
                world.disk.stop_heartbeat(&self.dir);
                world.notes.push(Note::HeartbeatGone { command });
            }
            Step::RemoveFindings => {
                self.remove(world, path(&self.dir, File::Findings, 1));
            }
            Step::Analyze => self.analyze(world, here.number)?,
            Step::ReadStatus => self.read_status(world, here.number)?,
            Step::ListSnapshots => self.list_snapshots(world)?,
            Step::LoadSnapshot | Step::LoadState => self.load(world, here)?,
            Step::ReadMeta | Step::ReadFindings => self.judge(world, here.step)?,
            _ => return self.register(world, thread, here),
        }
        Ok(())
    }

    fn remove(&self, world: &mut World<'_>, path: String) -> bool {
        let there = world.disk.remove(&path);
        let command = self.command;
        world.notes.push(Note::Removed {
            command,
            path,
            there,
        });
        there
    }

    /// A batch that will not be on the disk: it is counted, and an event says so.
    fn lose(&mut self, thread: Thread, first: i64, last: i64) {
        self.dropped.batches += 1;
        self.dropped.steps += last + 1 - first;
        let event = append(Event::DroppedRecords { first, last });
        self.first(thread, [event].into_iter());
    }

    fn append_event(
        &mut self,
        world: &mut World<'_>,
        here: Act,
    ) -> std::result::Result<(), Trouble> {
        self.events_waiting
            .push_back(here.event.expect("an event to append"));
        if self.append_waiting(world) || world.settings.version.repaired() {
            return Ok(());
        }
        self.events_waiting.clear();
        Err(Trouble::Os)
    }

    /// Appends the events that wait, oldest first, until one finds no room.
    fn append_waiting(&mut self, world: &mut World<'_>) -> bool {
        while let Some(&event) = self.events_waiting.front() {
            let ok = world.disk.append(&self.dir, event);
            let command = self.command;
            world.notes.push(Note::Appended { command, event, ok });
            if !ok {
                return false;
            }
            self.events_waiting.pop_front();
        }
        true
    }

    /// The detectors read the run from the disk.
    fn analyze(&mut self, world: &mut World<'_>, number: i64) -> std::result::Result<(), Trouble> {
        self.analyses = number;
        let dir = &self.dir;
        let meta = path(dir, File::Meta, 0);
        let Found::Whole(Content::Meta(meta)) = world.disk.read(&meta) else {
            return Err(Trouble::Why(Why::Unreadable(meta)));
        };
        let mut findings = Vec::new();
        for kind in ["stats", "scalars"] {
            let start = format!("runs/{dir}/{kind}/");
            for (name, content) in world.disk.within(&start) {
                let Some(Content::Rows { first, last, .. }) = content else {
                    return Err(Trouble::Why(Why::Unreadable(name.into())));
                };
                let bad = world.settings.bad_step;
                let bad = bad.filter(|b| kind == "stats" && (*first..=*last).contains(b));
                findings.extend(bad.map(Finding::BadStep));
            }
        }
        findings.dedup();
        let events = world.disk.events(dir);
        let snapshots = events
            .iter()
            .any(|e| matches!(e, Event::SnapshotFailed { .. }));
        if world.settings.version.repaired() && (meta.dropped != Dropped::default() || snapshots) {
            findings.push(Finding::LostRecords);
        }
        world.notes.push(Note::Analyzed {
            command: self.command,
            dir: dir.clone(),
            findings: findings.clone(),
        });
        self.findings = findings;
        if world.settings.version.settled() {
            // The findings about a run that goes on are about a part of it.
            match meta.status {
                Status::Running => self.todo.push_back(act(Step::ReadStatus, 1)),
                _ => self.save_findings(number),
            }
        }
        Ok(())
    }

    /// An analysis that saw a run going on saves nothing next to a status that says that it has ended.
    fn read_status(
        &mut self,
        world: &mut World<'_>,
        number: i64,
    ) -> std::result::Result<(), Trouble> {
        let meta = path(&self.dir, File::Meta, 0);
        let Found::Whole(Content::Meta(meta)) = world.disk.read(&meta) else {
            return Err(Trouble::Why(Why::Unreadable(meta)));
        };
        let running = meta.status == Status::Running;
        let live = world.disk.is_live(&self.dir, world.now, HEARTBEAT_TICKS);
        world.notes.push(Note::StatusRead {
            command: self.command,
            dir: self.dir.clone(),
            status: meta.status,
            live: (number == 1).then_some(live),
        });
        match (number, running) {
            // The analysis itself is in `todo` already.
            (4, _) => self.looks_again = running,
            (5, true) => self.todo.push_back(act(Step::Exit, 1)),
            (5, false) => {
                self.looks_again = false;
                self.todo.push_back(act(Step::Analyze, self.analyses + 1));
            }
            (1, true) if live => self.analyzed(), // told, and not saved
            (1, _) => self.todo.push_back(act(Step::ReadStatus, 2)),
            (2, true) => {
                self.todo.extend(save(File::Findings, 1));
                self.todo.push_back(act(Step::ReadStatus, 3));
            }
            (3, true) => self.analyzed(),
            (_, false) => {
                if number == 3 {
                    self.todo.push_back(act(Step::RemoveFindings, 3));
                }
                self.todo.push_back(act(Step::Analyze, self.analyses + 1));
            }
            _ => unreachable!("it looks three times, and the command twice"),
        }
        Ok(())
    }

    /// The first half of `load_snapshot`: which one.
    fn list_snapshots(&mut self, world: &mut World<'_>) -> std::result::Result<(), Trouble> {
        let Command::Resume { from, step, .. } = &self.line else {
            unreachable!("only resume lists snapshots")
        };
        let start = format!("runs/{from}/snapshots/step-");
        let names = world.disk.within(&start);
        let mut steps: Vec<i64> = names
            .filter_map(|(name, _)| name[start.len()..].parse().ok())
            .collect();
        steps.sort_unstable();
        let mut may: Vec<i64> = steps
            .iter()
            .copied()
            .filter(|s| *s <= step.unwrap_or(*s))
            .collect();
        if may.is_empty() {
            may.extend(steps.first());
        }
        let scheduled = world.settings.scheduler != Scheduler::None;
        let newest = may.last().copied();
        let complete = may.iter().rev().copied();
        let complete = complete.filter(|s| world.disk.exists(&path(from, File::State, *s)));
        let chosen = match scheduled {
            true => complete.max().or(newest),
            false => newest,
        };
        world.notes.push(Note::Listed {
            command: self.command,
            run: from.clone(),
            asked: *step,
            chosen,
            warned: chosen != newest,
        });
        self.chosen = chosen;
        let Some(chosen) = chosen else {
            return Err(Trouble::Why(Why::NoSnapshots));
        };
        self.todo.push_back(act(Step::LoadSnapshot, chosen));
        if scheduled {
            self.todo.push_back(act(Step::LoadState, chosen));
        }
        Ok(())
    }

    /// The second half: model, optimizer and random numbers, and then the scheduler.
    fn load(&mut self, world: &mut World<'_>, here: Act) -> std::result::Result<(), Trouble> {
        let Command::Resume { from, .. } = &self.line else {
            unreachable!("only resume loads a snapshot")
        };
        let (file, k) = match here.step {
            Step::LoadSnapshot => (File::Snapshot, here.number),
            _ => (File::State, here.number),
        };
        let path = path(from, file, k);
        let command = self.command;
        let found = world.disk.read(&path);
        let ok = matches!(found, Found::Whole(_));
        let mut left = None;
        let trouble = match found {
            Found::Whole(Content::Snapshot { saved, .. }) => {
                self.training = (**saved).clone();
                // The scheduler's state is not in this file. A new scheduler has not been called.
                self.training.calls = 0;
                None
            }
            Found::Whole(Content::State {
                calls,
                rate,
                unfinished,
                ..
            }) => {
                self.training.calls = *calls;
                left = *unfinished;
                if let Some(rate) = rate {
                    self.training.rate = rate.clone();
                }
                None
            }
            Found::Whole(_) => unreachable!("each path has its kind of file"),
            Found::Half => Some(Why::Unreadable(path.clone())),
            Found::Nothing if file == File::State => Some(Why::NoState(k)),
            Found::Nothing => Some(Why::Missing(path.clone())),
        };
        world.notes.push(Note::Loaded { command, path, ok });
        if let Some(why) = trouble {
            return Err(Trouble::Why(why));
        }
        if let Some(left) = left {
            self.finish_iteration(world, k, left);
        }
        if self.todo.is_empty() {
            self.step = k + 1;
            self.start_run(world.settings);
        }
        Ok(())
    }

    /// `_finish_iteration`: the scheduler's step that the run did not come to. It warns in both cases.
    fn finish_iteration(&mut self, world: &mut World<'_>, step: i64, left: Unfinished) {
        let training = &mut self.training;
        if left == Unfinished::Missing {
            training.calls += 1;
            training.rate = world
                .settings
                .scheduler
                .next(&training.rate, training.calls);
        }
        world.notes.push(Note::EndedEarly {
            command: self.command,
            step,
            left,
            rate: training.rate.clone(),
        });
    }

    /// `ingest_run`, which is IntelligenceOS's and not NeuralSurgeon's.
    fn judge(&mut self, world: &mut World<'_>, step: Step) -> std::result::Result<(), Trouble> {
        let run = match &self.line {
            Command::Judge { run } => run,
            _ => unreachable!("only judge reads a run"),
        };
        let file = match step {
            Step::ReadMeta => File::Meta,
            _ => File::Findings,
        };
        let path = path(run, file, 0);
        let command = self.command;
        let found = world.disk.read(&path);
        world.notes.push(Note::ReadBack {
            command,
            path: path.clone(),
            there: !matches!(found, Found::Nothing),
        });
        let findings = match found {
            Found::Half => return Err(Trouble::Why(Why::Unreadable(path))),
            Found::Nothing if file == File::Meta => return Err(Trouble::Why(Why::Missing(path))),
            Found::Whole(Content::Meta(meta)) => {
                self.status = Some(meta.status);
                return Ok(());
            }
            Found::Whole(Content::Findings(findings)) => Some(&findings[..]),
            _ => None,
        };
        let status = self.status.expect("meta.json was read first");
        self.result = (0, Why::Judged(Verdict::of(status, findings)));
        Ok(())
    }

    /// `file_hash` and `register`.
    fn register(
        &mut self,
        world: &mut World<'_>,
        thread: Thread,
        here: Act,
    ) -> std::result::Result<(), Trouble> {
        let command = self.command;
        let repaired = world.settings.version.repaired();
        let (adapter, name) = match &self.line {
            Command::Hash { adapter } => (adapter.clone(), None),
            Command::Register { adapter, name } => (adapter.clone(), name.clone()),
            _ => unreachable!("it registers nothing"),
        };
        let registers = matches!(self.line, Command::Register { .. });
        let copy = format!("{}.tmp", files_of(&adapter));
        match here.step {
            Step::ReadCache => {
                self.cache = match world.disk.read(&path("", File::Cache, 1)) {
                    Found::Whole(Content::Cache(known)) => known.clone(),
                    _ => Vec::new(), // not there, or unreadable: it starts anew
                };
                let known = self.cache.contains(&adapter);
                world.notes.push(Note::CacheRead { command, known });
                let mut acts = Vec::new();
                if here.number == 2 {
                    self.cache.retain(|a| *a != adapter);
                    self.cache.push(adapter);
                    self.cache.sort();
                    return Ok(());
                }
                if !known {
                    acts.extend(repaired.then(|| act(Step::Lock, 1)));
                    acts.push(act(Step::ReadCache, 2));
                    acts.extend(save(File::Cache, 1));
                    acts.extend(repaired.then(|| act(Step::Unlock, 1)));
                }
                if registers {
                    acts.extend(repaired.then(|| act(Step::Lock, 2)));
                    acts.push(act(Step::ReadRecord, 1));
                } else {
                    acts.push(act(Step::Exit, 1));
                }
                self.first(thread, acts.into_iter());
            }
            Step::Lock => {
                let taken = true;
                world.notes.push(Note::LockTried { command, taken });
            }
            Step::Unlock => {
                world.disk.unlock(command);
                world.notes.push(Note::Unlocked { command });
            }
            Step::ReadRecord => {
                let path = path(&adapter, File::Record, 1);
                let found = match world.disk.read(&path) {
                    Found::Whole(Content::Record(record)) => Some(record.clone()),
                    // The second look overwrites what it cannot read; the first one is not prepared for it.
                    Found::Half if here.number == 1 => {
                        return Err(Trouble::Why(Why::Unreadable(path)))
                    }
                    _ => None,
                };
                world.notes.push(Note::RecordRead {
                    command,
                    found: found.is_some(),
                });
                if let Some(record) = found {
                    self.leave(world, 0, Why::Registered(record));
                } else if here.number == 1 {
                    let mut acts: Vec<Act> = [
                        Step::ClearCopy,
                        Step::MakeCopy,
                        Step::FillCopy,
                        Step::RemoveFiles,
                        Step::RenameCopy,
                    ]
                    .map(|step| act(step, 1))
                    .to_vec();
                    acts.extend(name.map(|_| act(Step::ReadVersions, 1)));
                    acts.push(act(Step::ReadRecord, 2));
                    acts.extend(save(File::Record, 1));
                    acts.extend(repaired.then(|| act(Step::Unlock, 2)));
                    acts.push(act(Step::Exit, 1));
                    self.first(thread, acts.into_iter());
                }
            }
            Step::ClearCopy => {
                self.remove(world, copy);
            }
            Step::MakeCopy => {
                let ok = !world.disk.exists(&copy);
                if ok {
                    world.disk.open(&copy);
                }
                world.notes.push(Note::CopyMade {
                    command,
                    path: copy,
                    ok,
                });
                return ok.then_some(()).ok_or(Trouble::Os);
            }
            Step::FillCopy => {
                let files = Content::Files {
                    adapter: adapter.clone(),
                };
                let ok = world.disk.write_at(&copy, files);
                world.notes.push(Note::CopyFilled {
                    command,
                    path: copy,
                    adapter,
                    ok,
                });
                return ok.then_some(()).ok_or(Trouble::Os);
            }
            Step::RemoveFiles => {
                self.remove(world, files_of(&adapter));
            }
            Step::RenameCopy => {
                let to = files_of(&adapter);
                if world.disk.exists(&to) {
                    // A directory cannot be renamed over one that has files.
                    let (from, ok) = (copy, false);
                    world.notes.push(Note::Renamed {
                        command,
                        from,
                        to,
                        ok,
                    });
                    return Err(Trouble::Os);
                }
                return self.rename(world, copy, to);
            }
            Step::ReadVersions => {
                let records = world.disk.within("registry/adapters/");
                let versions = records.filter_map(|(_, content)| match content {
                    Some(Content::Record(r)) if r.name == name => r.version,
                    _ => None, // one that cannot be read is passed over
                });
                let next = versions.max().unwrap_or(0) + 1;
                self.version = Some(next);
                world.notes.push(Note::VersionsRead { command, next });
            }
            other => unreachable!("{} belongs elsewhere", other.word()),
        }
        Ok(())
    }

    /// What NeuralSurgeon does when the system says no.
    fn failed(&mut self, world: &mut World<'_>, thread: Thread, here: Act) {
        let repaired = world.settings.version.repaired();
        let word = here.step.word();
        let (Step::Open(file) | Step::Write(file) | Step::Rename(file)) = here.step else {
            // Before the repair an event that found no room ended the training.
            match here.step {
                Step::AppendEvent if !self.closing => self.raise(world, word),
                _ => self.leave(world, 1, Why::Failed(word)),
            }
            return;
        };
        self.skip_file(thread, file);
        // `atomic_write` cleans up. Before the repair the recorded numbers and `meta.json` had their own way.
        let own_way = matches!(
            file,
            File::Stats | File::Scalars | File::Meta | File::FinalMeta
        );
        let from = temporary(
            world.settings.version,
            &self.path(file, here.number),
            self.command,
        );
        if (repaired || !own_way) && world.disk.exists(&from) {
            self.remove(world, from);
        }
        match (file, repaired) {
            (File::Stats | File::Scalars, _) => {
                self.writer_todo.clear();
                if repaired {
                    let batch = *self.batches.front().expect("a batch is being written");
                    self.lose(Thread::Writer, batch.first, batch.last);
                }
            }
            (File::Meta, _) => {} // the next one may do
            (File::Snapshot | File::State, true) => {
                let step = here.number;
                self.first(
                    Thread::Main,
                    [append(Event::SnapshotFailed { step })].into_iter(),
                );
            }
            (File::Snapshot | File::State, false) if !self.closing => self.raise(world, word),
            (File::FinalMeta | File::Tensors, true) => {
                // The error that ended the training goes on; the second model does not say so.
                let code = match world.settings.version.settled() {
                    true => self.result.0,
                    false => 0,
                };
                self.leave(world, code, Why::Incomplete);
                if world.settings.version.kept() {
                    self.first(thread, [act(Step::RemoveHeartbeat, 1)].into_iter());
                }
            }
            // It is said, and what `findings.json` says stays as it was.
            (File::Findings, true) if self.closing => {}
            _ => self.leave(world, 1, Why::Failed(word)),
        }
    }

    /// An exception within the training loop: the run is closed, with status `error`.
    fn raise(&mut self, world: &mut World<'_>, word: String) {
        self.result = (1, Why::Failed(word));
        self.todo.clear();
        self.close(world.settings);
    }
}
