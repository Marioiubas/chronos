//! Single-threaded discrete-event scheduler ordered by (time, insertion sequence) (ADR-0001).
//!
//! The queue owns logical time. An action runs with the scheduler and a context `C` (the state the actions
//! share, such as a network); it may schedule more events, including at the current tick, but may not
//! recursively advance the scheduler. Where the Java actions capture the scheduler, a Rust action receives it.
//!
//! If an action returns an error, the event stays consumed, the error is returned unchanged, and the scheduler
//! permanently refuses scheduling and advancement, as a thrown exception does in Java.

use crate::core::SimTime;
use crate::error::{argument, state, Result};
use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;

/// An action executed synchronously by the scheduler. Keep it deterministic.
pub type Action<C> = Box<dyn FnOnce(&mut DeterministicScheduler<C>, &mut C) -> Result<()>>;

struct ScheduledEvent<C> {
    time: SimTime,
    sequence: u64,
    action: Action<C>,
}

impl<C> ScheduledEvent<C> {
    fn key(&self) -> (SimTime, u64) {
        (self.time, self.sequence)
    }
}

impl<C> PartialEq for ScheduledEvent<C> {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}
impl<C> Eq for ScheduledEvent<C> {}
impl<C> PartialOrd for ScheduledEvent<C> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<C> Ord for ScheduledEvent<C> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

pub struct DeterministicScheduler<C> {
    events: BinaryHeap<Reverse<ScheduledEvent<C>>>,
    now: SimTime,
    next_sequence: u64,
    advancing: bool,
    failed: bool,
}

impl<C> Default for DeterministicScheduler<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C> DeterministicScheduler<C> {
    pub fn new() -> Self {
        DeterministicScheduler {
            events: BinaryHeap::new(),
            now: SimTime::ZERO,
            next_sequence: 0,
            advancing: false,
            failed: false,
        }
    }

    pub fn now(&self) -> SimTime {
        self.now
    }

    pub fn pending_events(&self) -> usize {
        self.events.len()
    }

    /// True after an action failure; a failed scheduler cannot be resumed.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Schedule at an absolute tick; the current tick is allowed, the past is not.
    pub fn schedule_at(&mut self, time: SimTime, action: Action<C>) -> Result<()> {
        self.require_healthy()?;
        if time < self.now {
            return argument("Cannot schedule in the past");
        }
        let sequence = self.next_sequence;
        self.next_sequence = sequence.checked_add(1).expect("integer overflow");
        self.events.push(Reverse(ScheduledEvent {
            time,
            sequence,
            action,
        }));
        Ok(())
    }

    /// Schedule a closure; a convenience over [`schedule_at`](Self::schedule_at).
    pub fn schedule<F>(&mut self, time: SimTime, action: F) -> Result<()>
    where
        F: FnOnce(&mut DeterministicScheduler<C>, &mut C) -> Result<()> + 'static,
    {
        self.schedule_at(time, Box::new(action))
    }

    /// Execute one event; an empty queue leaves time unchanged and returns false.
    pub fn step(&mut self, context: &mut C) -> Result<bool> {
        self.require_can_advance()?;
        self.advancing = true;
        let result = self.execute_next(context);
        self.advancing = false;
        result
    }

    /// Drain the queue, stopping before event `max_events + 1` if the budget is spent. Budget exhaustion keeps
    /// the pending events and permits a later continuation.
    pub fn run_until_idle(&mut self, max_events: i64, context: &mut C) -> Result<u64> {
        self.drain(None, max_events, context)
    }

    /// Run every event at or before `horizon` under the same budget rule, keep later events queued, then advance
    /// the clock to the horizon.
    pub fn run_until(&mut self, horizon: SimTime, max_events: i64, context: &mut C) -> Result<u64> {
        if horizon < self.now {
            return argument("Horizon is in the past");
        }
        let processed = self.drain(Some(horizon), max_events, context)?;
        self.now = horizon;
        Ok(processed)
    }

    fn drain(&mut self, limit: Option<SimTime>, max_events: i64, context: &mut C) -> Result<u64> {
        if max_events <= 0 {
            return argument("Event budget must be positive");
        }
        self.require_can_advance()?;
        self.advancing = true;
        let result = self.drain_inner(limit, max_events as u64, context);
        self.advancing = false;
        result
    }

    fn drain_inner(
        &mut self,
        limit: Option<SimTime>,
        max_events: u64,
        context: &mut C,
    ) -> Result<u64> {
        let mut processed = 0;
        while let Some(Reverse(next)) = self.events.peek() {
            if limit.is_some_and(|l| next.time > l) {
                break;
            }
            if processed == max_events {
                return state("Event budget exhausted; events remain");
            }
            self.execute_next(context)?;
            processed += 1;
        }
        Ok(processed)
    }

    fn execute_next(&mut self, context: &mut C) -> Result<bool> {
        let Some(Reverse(event)) = self.events.pop() else {
            return Ok(false);
        };
        self.now = event.time;
        if let Err(failure) = (event.action)(self, context) {
            // Partial mutations cannot be rolled back safely, so the scheduler stays failed.
            self.failed = true;
            return Err(failure);
        }
        Ok(true)
    }

    fn require_healthy(&self) -> Result<()> {
        if self.failed {
            return state("Scheduler failed; create a fresh simulation");
        }
        Ok(())
    }

    fn require_can_advance(&self) -> Result<()> {
        self.require_healthy()?;
        if self.advancing {
            return state("Recursive scheduler advancement is forbidden");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    type Trace = Vec<String>;
    type S = DeterministicScheduler<Trace>;

    fn t(ticks: u64) -> SimTime {
        SimTime::at(ticks)
    }

    fn noop(_: &mut S, _: &mut Trace) -> Result<()> {
        Ok(())
    }

    fn record_now(s: &mut S, trace: &mut Trace) -> Result<()> {
        trace.push(s.now().ticks().to_string());
        Ok(())
    }

    #[test]
    fn run_until_stops_at_horizon_and_advances_clock() {
        let mut s = S::new();
        let mut trace = Trace::new();
        for tick in [3, 5, 5, 8] {
            s.schedule(t(tick), record_now).unwrap();
        }
        assert_eq!(3, s.run_until(t(5), 10, &mut trace).unwrap());
        assert_eq!(vec!["3", "5", "5"], trace);
        assert_eq!(t(5), s.now());
        assert_eq!(1, s.pending_events());
        assert_eq!(0, s.run_until(t(7), 10, &mut trace).unwrap());
        assert_eq!(t(7), s.now());
        assert!(matches!(s.schedule(t(6), noop), Err(Error::Argument(_))));
        assert_eq!(1, s.run_until(t(8), 10, &mut trace).unwrap());
        assert_eq!(vec!["3", "5", "5", "8"], trace);
    }

    #[test]
    fn run_until_rejects_past_horizon_and_keeps_budget_rule() {
        let mut s = S::new();
        let mut trace = Trace::new();
        for tick in [1, 2, 3] {
            s.schedule(t(tick), noop).unwrap();
        }
        assert!(matches!(
            s.run_until(t(3), 2, &mut trace),
            Err(Error::State(_))
        ));
        assert_eq!(t(2), s.now());
        assert_eq!(1, s.pending_events());
        assert!(matches!(
            s.run_until(t(1), 5, &mut trace),
            Err(Error::Argument(_))
        ));
        assert!(matches!(
            s.run_until(t(9), 0, &mut trace),
            Err(Error::Argument(_))
        ));
        assert_eq!(1, s.run_until(t(3), 1, &mut trace).unwrap());
    }

    #[test]
    fn orders_by_time_then_insertion_sequence() {
        let mut s = S::new();
        let mut trace = Trace::new();
        s.schedule(t(10), |_, tr: &mut Trace| {
            tr.push("10:first".into());
            Ok(())
        })
        .unwrap();
        s.schedule(t(2), |_, tr: &mut Trace| {
            tr.push("2:earlier".into());
            Ok(())
        })
        .unwrap();
        s.schedule(t(10), |_, tr: &mut Trace| {
            tr.push("10:second".into());
            Ok(())
        })
        .unwrap();
        assert_eq!(3, s.run_until_idle(3, &mut trace).unwrap());
        assert_eq!(vec!["2:earlier", "10:first", "10:second"], trace);
        assert_eq!(t(10), s.now());
        assert_eq!(0, s.pending_events());
    }

    #[test]
    fn empty_step_does_not_advance_time() {
        let mut s = S::new();
        let mut trace = Trace::new();
        assert!(!s.step(&mut trace).unwrap());
        assert_eq!(SimTime::ZERO, s.now());
        assert_eq!(0, s.run_until_idle(1, &mut trace).unwrap());
    }

    #[test]
    fn step_executes_exactly_one_event_and_exposes_its_time() {
        let mut s = S::new();
        let mut trace = Trace::new();
        s.schedule(t(4), record_now).unwrap();
        s.schedule(t(6), record_now).unwrap();
        assert!(s.step(&mut trace).unwrap());
        assert_eq!(vec!["4"], trace);
        assert_eq!(1, s.pending_events());
    }

    #[test]
    fn rejects_past_events_without_changing_queue() {
        let mut s = S::new();
        let mut trace = Trace::new();
        s.schedule(t(8), noop).unwrap();
        s.step(&mut trace).unwrap();
        assert!(matches!(s.schedule(t(7), noop), Err(Error::Argument(_))));
        assert_eq!(t(8), s.now());
        assert_eq!(0, s.pending_events());
    }

    #[test]
    fn nested_same_tick_event_follows_events_already_queued_at_that_tick() {
        let mut s = S::new();
        let mut trace = Trace::new();
        s.schedule(SimTime::ZERO, |s: &mut S, tr: &mut Trace| {
            tr.push("parent".into());
            s.schedule(s.now(), |_, tr: &mut Trace| {
                tr.push("child".into());
                Ok(())
            })
        })
        .unwrap();
        s.schedule(SimTime::ZERO, |_, tr: &mut Trace| {
            tr.push("sibling".into());
            Ok(())
        })
        .unwrap();
        s.run_until_idle(3, &mut trace).unwrap();
        assert_eq!(vec!["parent", "sibling", "child"], trace);
    }

    fn repeat(s: &mut S, _: &mut Trace) -> Result<()> {
        s.schedule(s.now(), repeat)
    }

    #[test]
    fn budget_stops_zero_time_loops_and_allows_continuation() {
        let mut s = S::new();
        let mut trace = Trace::new();
        s.schedule(SimTime::ZERO, repeat).unwrap();
        assert!(matches!(
            s.run_until_idle(5, &mut trace),
            Err(Error::State(_))
        ));
        assert_eq!(1, s.pending_events());
        assert!(!s.failed());
        assert!(s.step(&mut trace).unwrap());
        assert_eq!(SimTime::ZERO, s.now());
    }

    #[test]
    fn budget_executes_exactly_max_events_before_stopping() {
        let mut s = S::new();
        let mut trace = Trace::new();
        for tick in [1, 2, 3] {
            s.schedule(t(tick), record_now).unwrap();
        }
        assert!(matches!(
            s.run_until_idle(2, &mut trace),
            Err(Error::State(_))
        ));
        assert_eq!(vec!["1", "2"], trace);
        assert_eq!(t(2), s.now());
        assert_eq!(1, s.pending_events());
        assert!(!s.failed());
        assert_eq!(1, s.run_until_idle(1, &mut trace).unwrap());
        assert_eq!(vec!["1", "2", "3"], trace);
    }

    #[test]
    fn action_failure_propagates_and_freezes_further_mutation() {
        let mut s = S::new();
        let mut trace = Trace::new();
        let failure = Error::Failed("scenario failure".into());
        let thrown = failure.clone();
        s.schedule(t(3), move |_, _| Err(thrown)).unwrap();
        s.schedule(t(5), noop).unwrap();
        assert_eq!(Err(failure), s.step(&mut trace));
        assert!(s.failed());
        assert_eq!(t(3), s.now());
        assert_eq!(1, s.pending_events());
        assert!(matches!(s.step(&mut trace), Err(Error::State(_))));
        assert!(matches!(
            s.run_until_idle(1, &mut trace),
            Err(Error::State(_))
        ));
        assert!(matches!(s.schedule(t(6), noop), Err(Error::State(_))));
    }

    #[test]
    fn recursive_step_is_rejected() {
        let mut s = S::new();
        let mut trace = Trace::new();
        s.schedule(SimTime::ZERO, |s: &mut S, tr: &mut Trace| {
            s.step(tr).map(|_| ())
        })
        .unwrap();
        assert!(matches!(s.step(&mut trace), Err(Error::State(_))));
        assert!(s.failed());
    }

    #[test]
    fn recursive_drain_is_rejected() {
        let mut s = S::new();
        let mut trace = Trace::new();
        s.schedule(SimTime::ZERO, |s: &mut S, tr: &mut Trace| {
            s.run_until_idle(1, tr).map(|_| ())
        })
        .unwrap();
        assert!(matches!(s.step(&mut trace), Err(Error::State(_))));
        assert!(s.failed());
    }

    #[test]
    fn validates_arguments_before_queue_mutation() {
        let mut s = S::new();
        let mut trace = Trace::new();
        assert!(matches!(
            s.run_until_idle(0, &mut trace),
            Err(Error::Argument(_))
        ));
        assert!(matches!(
            s.run_until_idle(-1, &mut trace),
            Err(Error::Argument(_))
        ));
        assert_eq!(0, s.pending_events());
        assert_eq!(SimTime::ZERO, s.now());
    }

    fn scenario_trace() -> Trace {
        let mut s = S::new();
        let mut trace = Trace::new();
        for tick in [9, 1, 9, 2] {
            s.schedule(t(tick), |s: &mut S, tr: &mut Trace| {
                tr.push(format!("{}:start", s.now().ticks()));
                s.schedule(s.now(), |s: &mut S, tr: &mut Trace| {
                    tr.push(format!("{}:follow-up", s.now().ticks()));
                    Ok(())
                })
            })
            .unwrap();
        }
        s.run_until_idle(8, &mut trace).unwrap();
        trace
    }

    #[test]
    fn deterministic_scenario_produces_identical_traces() {
        assert_eq!(scenario_trace(), scenario_trace());
    }
}
