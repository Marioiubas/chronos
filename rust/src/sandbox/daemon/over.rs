//! What Sandbox has since `4ede5de` (its ADR-077 to ADR-082): a thread of its own that ends sessions from memory alone,
//! the MCP servers that work for an attempt, callers that die, and outputs that are read only while it matters. Read from
//! `enforcer.rs`, `revocation/watch.rs`, `exec/ending.rs`, `mcp/mod.rs` and `server.rs`.

use super::{Context, Host, Then, WORK};
use crate::error::Result;
use crate::sandbox::{
    End, Ender, Note, Repair, Scope, Start, Step, AFTER_END, CANCELLED, LEASE_CHECK, LEASE_EXPIRED,
    REFUSED_CANCELLED, REFUSED_LEASE, REFUSED_REVOKED, REFUSED_SUPERSEDED, REVOKED, SUPERSEDED,
};

/// The enforcing thread's next look; an attempt's MCP server starts; its call is done.
pub(super) const ENFORCE: &str = "enforce";
pub(super) const SERVE: &str = "serve-";
pub(super) const CALL: &str = "call-";

/// What the daemon notes for the sessions that are there, `Made` in the source.
#[derive(Debug, Clone)]
pub(super) enum Made {
    Revoked(Scope, Term),
    /// A revocation that could not be recorded.
    Stopped(Scope),
    /// An attempt took this fence.
    Fence(u64),
}

/// When a revocation was asked for, and when it runs out, by the host's clock.
#[derive(Debug, Clone, Copy)]
pub(super) struct Term {
    pub(super) asked: i64,
    pub(super) until: i64,
}

/// Why a session is over, unless its process just ended by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cause {
    Revoked,
    Stopped,
    Superseded,
    LeaseLapsed,
    Caller,
}

impl Cause {
    /// The result of an attempt that was ended for it, `Ending::by`.
    fn end(self) -> End {
        match self {
            Cause::Revoked => REVOKED,
            Cause::Superseded => SUPERSEDED,
            Cause::LeaseLapsed => LEASE_EXPIRED,
            Cause::Stopped | Cause::Caller => CANCELLED,
        }
    }

    /// The refusal of a start that is over before it began, `Refusal::of`.
    fn refusal(self) -> End {
        match self {
            Cause::Revoked => REFUSED_REVOKED,
            Cause::Superseded => REFUSED_SUPERSEDED,
            Cause::LeaseLapsed => REFUSED_LEASE,
            Cause::Stopped | Cause::Caller => REFUSED_CANCELLED,
        }
    }
}

/// A session as the enforcing thread knows it, `Session` and `Terms` in the source. It stays while an MCP server works
/// for it, also after the attempt has its result.
#[derive(Debug, Clone, Default)]
pub(super) struct Terms {
    /// How much had been noted when it began to watch: at its admission, before `5cf2305`.
    from: usize,
    /// When that was, in ticks and by the host's clock.
    began: (i64, i64),
    /// When its lease ends, as last seen.
    lease_ends: Option<i64>,
    cause: Option<Cause>,
    /// When its process had ended, and whether something killed it.
    ended_at: Option<i64>,
    pub(super) killed: bool,
    /// Its result is out.
    answered: bool,
}

impl Host {
    /// `Terms::new`, before admission looks at anything.
    pub(super) fn watch_from_here(
        &mut self,
        command: u64,
        lease_ends: Option<i64>,
        began: (i64, i64),
    ) {
        let terms = Terms {
            from: self.memory().made.len(),
            began,
            lease_ends,
            ..Terms::default()
        };
        self.memory().terms.insert(command, terms);
    }

    /// `Session::over`, from memory alone.
    pub(super) fn over(&mut self, run: u64, host_now: i64) -> Option<Cause> {
        let start = self.start_of(run);
        let watch = self.has(Repair::Watch);
        let lease = self.memory().lease;
        let terms = self.memory().terms.get_mut(&run)?;
        if terms.cause.is_some() {
            return terms.cause;
        }
        if let Some(lease) = lease.filter(|l| start.lease.is_some() && Some(l.fence) == start.fence)
        {
            terms.lease_ends = Some(lease.until);
        }
        let (from, began, lease_ends) = (terms.from, terms.began, terms.lease_ends);
        let any =
            |is: &dyn Fn(&Made) -> bool| self.memory.iter().any(|m| m.made[from..].iter().any(is));
        if watch && any(&|m| self.revokes(m, &start, began)) {
            return Some(Cause::Revoked);
        }
        if self.stopped(&start, from) {
            return Some(Cause::Stopped);
        }
        let above = |fence: u64| start.fence.is_none_or(|own| fence > own);
        if any(&|m| matches!(m, Made::Fence(fence) if above(*fence))) {
            return Some(Cause::Superseded);
        }
        lease_ends
            .is_some_and(|until| until <= host_now)
            .then_some(Cause::LeaseLapsed)
    }

    /// Whether this is a revocation of a start that began then, `Watch::within`: always if that was before it was asked
    /// for, and later only while it lasts.
    pub(super) fn revokes(&self, made: &Made, start: &Start, began: (i64, i64)) -> bool {
        let Made::Revoked(scope, term) = made else {
            return false;
        };
        let within = began.0 <= term.asked || began.1 < term.until;
        scope.covers(start) && (within || !self.has(Repair::OnlyWhileItLasts))
    }

    /// `Watch::stopped`.
    pub(super) fn stopped(&self, start: &Start, from: usize) -> bool {
        let made = self.memory.as_ref().map_or(&[][..], |m| &m.made);
        let stops = |m: &Made| matches!(m, Made::Stopped(scope) if scope.covers(start));
        made[from..].iter().any(stops)
    }

    /// What a start does once it has its workload for itself.
    pub(super) fn once_alone(&self) -> Step {
        match self.setup.company {
            true => Step::ReadProgram,
            false => Step::StartRow,
        }
    }

    /// The running attempt that asks for an approval. Its session need not be registered yet.
    pub(super) fn asking(&self, attempt: &str) -> Option<u64> {
        let terms = &self.memory.as_ref()?.terms;
        let own = |run: &&u64| self.start_of(**run).attempt == attempt;
        let running = terms.keys().filter(|run| self.sandboxes.contains(run));
        running.rev().find(own).copied()
    }

    /// The attempt whose approval is pending.
    pub(super) fn asked(&self, attempt: &str) -> Option<u64> {
        let memory = self.memory.as_ref()?;
        let own = |run: &&u64| self.start_of(**run).attempt == attempt;
        let there =
            |run: &&u64| !self.has(Repair::GrantAsksRegistered) || memory.sessions.contains(run);
        let pending = memory.pending.iter().rev();
        pending.filter(own).find(there).copied()
    }

    /// Why a start may not go on, once its files are read (ADR-082, 4).
    pub(super) fn over_before(&mut self, command: u64, host_now: i64) -> Option<End> {
        self.over(command, host_now).map(Cause::refusal)
    }

    /// The thread looks now, not at its next tick.
    pub(super) fn wake_enforcer(&mut self, context: Context<'_, '_>) -> Result<()> {
        match self.memory.as_ref().is_some_and(|m| !m.terms.is_empty()) {
            true => context.start_timer(ENFORCE, 1),
            false => Ok(()),
        }
    }

    /// `Enforcer::run`, one look at everything.
    pub(super) fn enforce(&mut self, context: Context<'_, '_>) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        if self.memory.is_none() {
            return Ok(());
        }
        if now < self.paused_until {
            return context.start_timer(ENFORCE, self.paused_until - now);
        }
        let host_now = now + self.clock;
        let known: Vec<u64> = self.memory().terms.keys().copied().collect();
        for run in known {
            let over = self.over(run, host_now);
            if self.has(Repair::Enforcer) && over.is_some() && self.sandboxes.contains(&run) {
                self.memory().terms.get_mut(&run).expect("known").cause = over;
                self.end(context, run, Ender::Enforcer)?;
                self.loop_sees_the_end(context, run)?;
            }
            // A server works for its attempt: what ends that ends it too, and it has only so long after a normal end.
            let ended_at = self.memory().terms[&run].ended_at;
            let late = ended_at.is_some_and(|at| now >= at + AFTER_END);
            if late || (over.is_some() && self.has(Repair::ServersToo)) {
                self.end_server(context, run, Ender::Enforcer)?;
            }
        }
        match self.memory().terms.is_empty() {
            true => Ok(()),
            false => context.start_timer(ENFORCE, LEASE_CHECK),
        }
    }

    /// The session's process has ended: its connection sees that, and an MCP server with nothing left to do ends.
    pub(super) fn loop_sees_the_end(&mut self, context: Context<'_, '_>, run: u64) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        let task = self.memory.as_ref().and_then(|m| m.tasks.get(&run));
        if let Some(task) = task.filter(|t| t.next == Step::Supervise) {
            let ticks = (task.held_until - now).max(1);
            self.arm(context, run, ticks)?;
        }
        Ok(())
    }

    /// `Session::let_go`: what ended the process is noted, and an idle server has no caller any more.
    pub(super) fn process_ended(
        &mut self,
        context: Context<'_, '_>,
        run: u64,
        by: Ender,
    ) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        if let Some(terms) = self.memory.as_mut().and_then(|m| m.terms.get_mut(&run)) {
            terms.ended_at = Some(now);
            terms.killed = by != Ender::Itself;
        }
        if !self.calls.contains(&run) {
            self.end_server(context, run, Ender::Itself)?;
        }
        Ok(())
    }

    /// `Guard::ended_early`: what works for the session ends with it.
    pub(super) fn ended_early(
        &mut self,
        context: Context<'_, '_>,
        run: u64,
        host_now: i64,
    ) -> Result<()> {
        let cause = self.over(run, host_now).unwrap_or(Cause::Caller);
        self.memory().terms.get_mut(&run).expect("it runs").cause = Some(cause);
        self.wake_enforcer(context)
    }

    /// One round of the loop in `Server::session`. It ends the session for a revocation too, but no longer for the
    /// lease. The step is over once the process has ended.
    pub(super) fn supervise(
        &mut self,
        context: Context<'_, '_>,
        command: u64,
        start: &Start,
        task: &mut super::Task,
        now: i64,
    ) -> Result<Then> {
        let host_now = now + self.clock;
        let gone = self.gone.get(&command).copied();
        if self.sandboxes.contains(&command) {
            if std::mem::take(&mut task.signalled) {
                if self.revoked_now(start, task, host_now) {
                    task.end = Some(REVOKED);
                } else if self.stopped(start, task.watches_from) {
                    task.end = Some(CANCELLED);
                }
            }
            if !self.has(Repair::Enforcer)
                && start.lease.is_some()
                && self.lapsed(command, host_now)
            {
                task.end = task.end.or(Some(LEASE_EXPIRED));
            }
            if task.end.is_none() && gone.is_none() {
                return Ok(Then::In(Step::Supervise, LEASE_CHECK));
            }
            self.end(context, command, Ender::Daemon)?;
            self.ended_early(context, command, host_now)?;
        } else {
            // Which of the two the loop sees first is chance, if both came since it last looked. Here it is the order.
            let ended_at = self.memory().terms[&command].ended_at;
            if gone.is_some_and(|gone| ended_at.is_some_and(|ended| gone < ended)) {
                self.ended_early(context, command, host_now)?;
            }
        }
        if task.end.is_none() {
            task.end = match self.memory().terms[&command].cause {
                Some(Cause::Caller) | None => None,
                // Which of the two it was, the look at the fences says.
                Some(Cause::Superseded) => Some(REVOKED),
                Some(cause) => Some(cause.end()),
            };
        }
        Ok(Then::Go(Step::Settle))
    }

    /// The outputs are read piece by piece, and before each the daemon asks whether that can still matter.
    pub(super) fn read_outputs(
        &mut self,
        context: Context<'_, '_>,
        command: u64,
        start: &Start,
        task: &mut super::Task,
        now: i64,
    ) -> Then {
        let until = match task.reading_until {
            Some(until) => until,
            None => {
                context.observe(Note::ReadingBegan { command });
                now + start.outputs
            }
        };
        task.reading_until = Some(until);
        let over = match self.has(Repair::StopReading) {
            true => self.over(command, now + self.clock),
            false => None,
        };
        if over.is_none() && now < until {
            let piece = match self.has(Repair::StopReading) {
                true => LEASE_CHECK.min(until - now),
                false => until - now,
            };
            return Then::In(Step::ReadOutputs, piece);
        }
        if let Some(cause) = over {
            task.end = Some(cause.end());
        }
        context.observe(Note::ReadingEnded { command });
        Then::Go(Step::EndSession)
    }

    /// The attempt connects to its MCP server, which the daemon starts for it: `mcp::serve`. It asks first whether the
    /// attempt is over. Then it assembles the server's session, hashes its program and writes its rows, and asks again only
    /// since `asks-before-launch`; the enforcing thread looks as soon as the server runs.
    pub(super) fn start_server(&mut self, context: Context<'_, '_>, run: u64) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        if self.memory.is_none() {
            return Ok(());
        }
        if now < self.paused_until {
            return context.start_timer(&format!("{SERVE}{run}"), self.paused_until - now);
        }
        let start = self.start_of(run);
        if !self.starting.remove(&run) {
            if !self.sandboxes.contains(&run) || self.over(run, now + self.clock).is_some() {
                return Ok(());
            }
            self.starting.insert(run);
            if self.has(Repair::ServersToo) {
                self.memory().slots.insert((run, true));
            }
            context.observe(Note::ServerAsked { run });
            let ticks = match start.mcp_start {
                0 => self.a_step(context)?,
                ticks => ticks,
            };
            return context.start_timer(&format!("{SERVE}{run}"), ticks);
        }
        if !self.log_writable {
            // Not without its own rows.
            return self.end_server(context, run, Ender::Itself);
        }
        if self.has(Repair::AsksBeforeLaunch) && self.over(run, now + self.clock).is_some() {
            return self.end_server(context, run, Ender::Itself);
        }
        self.servers.insert(run);
        self.calls.insert(run);
        context.observe(Note::ServerStarted { run });
        context.start_timer(&format!("{CALL}{run}"), start.mcp)?;
        self.wake_enforcer(context)
    }

    /// The call is done. The server stays for the next one as long as its attempt runs.
    pub(super) fn call_done(&mut self, context: Context<'_, '_>, run: u64) -> Result<()> {
        self.calls.remove(&run);
        match self.sandboxes.contains(&run) {
            true => Ok(()),
            false => self.end_server(context, run, Ender::Itself),
        }
    }

    pub(super) fn end_server(
        &mut self,
        context: Context<'_, '_>,
        run: u64,
        by: Ender,
    ) -> Result<()> {
        if self.starting.contains(&run) {
            // Nothing of it runs yet that could be ended.
            return Ok(());
        }
        if self.servers.remove(&run) {
            self.calls.remove(&run);
            context.cancel_timer(&format!("{CALL}{run}"))?;
            context.observe(Note::ServerEnded { run, by });
        }
        if let Some(memory) = &mut self.memory {
            memory.slots.remove(&(run, true));
            if memory.terms.get(&run).is_some_and(|t| t.answered) {
                memory.terms.remove(&run);
            }
        }
        Ok(())
    }

    /// The session is gone from the daemon, but what works for it keeps to its terms.
    pub(super) fn let_go(&mut self, run: u64, host_now: i64) {
        // A renewal that no look has seen yet still counts for a server.
        self.over(run, host_now);
        let serving = self.servers.contains(&run) || self.starting.contains(&run);
        let terms = &mut self.memory().terms;
        match terms.get_mut(&run) {
            Some(own) if serving => own.answered = true,
            _ => drop(terms.remove(&run)),
        }
    }

    /// Ends what runs of an attempt by its own exit.
    pub(super) fn exited(&mut self, context: Context<'_, '_>, run: u64) -> Result<()> {
        self.sandboxes.remove(&run);
        context.observe(Note::Ended {
            run,
            by: Ender::Itself,
        });
        self.process_ended(context, run, Ender::Itself)?;
        // Its session's loop sees the exit, if a daemon is there and the loop has begun.
        self.loop_sees_the_end(context, run)
    }

    pub(super) fn end(&mut self, context: Context<'_, '_>, run: u64, by: Ender) -> Result<()> {
        if self.sandboxes.remove(&run) {
            context.cancel_timer(&format!("{WORK}{run}"))?;
            context.observe(Note::Ended { run, by });
            self.process_ended(context, run, by)?;
        }
        Ok(())
    }
}
