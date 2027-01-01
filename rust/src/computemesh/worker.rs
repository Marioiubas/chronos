//! A ComputeMesh worker (`src/worker.rs`) as the model runs it: connect, wait up to 10 s for `Welcome`, heartbeat
//! every 3 s, give up on a coordinator silent for 20 s, run each assigned task for a drawn time, abort on
//! `(job, slot, lease)`, kill every task when the session ends, and reconnect after a backoff of 0.5 s doubling to
//! 10 s (reset to 0.5 s after a session that was established).
//!
//! Service replicas (ADR-0053 E4, `src/service.rs` at `101532e`): a replica runs until it is killed, aborted, its
//! session ends, or its own run time (if any) is up; `check_health` reports Starting, then Ready after a passing
//! probe, Unhealthy after a failing one while Ready, and kills the replica after `threshold` failures in a row.
//! Failures while starting inside the start period are ignored. Probe outcomes come from the fault schedule.
//! Under [`Reading::Restarts`] a replica only runs and ends: it has no health, so nothing is reported.

use super::connection::Link;
use super::{
    Body, ComputeMesh, Config, Msg, Note, Reading, ReplicaRun, ReplicaState, Service,
    BACKOFF_FIRST, BACKOFF_MAX, COORDINATOR, STARTING_CHECK, WELCOME_WAIT, WORKER_HEARTBEAT,
    WORKER_IDLE,
};
use crate::error::Result;
use crate::network::{Message, NodeBehavior, NodeContext};
use std::collections::BTreeMap;
use std::rc::Rc;

const RECONNECT: &str = "reconnect";
const WELCOME: &str = "welcome";
const REFUSED: &str = "refused";
const HEARTBEAT: &str = "heartbeat";
const RTO: &str = "rto";
const IDLE: &str = "idle";

type Ctx<'a, 'b> = &'a mut NodeContext<'b, ComputeMesh>;

/// `(job, slot, lease)`, as the worker keys its running tasks.
type TaskKey = (u64, usize, u64);

/// A probe outcome from the fault schedule: from tick `at`, probes of replica `(job, slot)` pass or fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub at: i64,
    pub job: u64,
    pub slot: usize,
    pub pass: bool,
}

/// Whether a probe of `(job, slot)` at `now` passes: the latest scheduled outcome at or before `now`, else a pass.
pub fn probe_passes(probes: &[Probe], now: i64, job: u64, slot: usize) -> bool {
    probes
        .iter()
        .filter(|p| p.job == job && p.slot == slot && p.at <= now)
        .max_by_key(|p| p.at)
        .is_none_or(|p| p.pass)
}

/// A running replica, as `service.rs` tracks it.
#[derive(Debug, Clone)]
struct Replica {
    started: i64,
    state: ReplicaState,
    fails: u32,
    service: Service,
}

enum State {
    /// Waiting for the reconnect timer.
    Idle,
    Connecting {
        link: Link,
    },
    Session {
        link: Link,
        last_inbound: i64,
        tasks: BTreeMap<TaskKey, bool>,
        replicas: BTreeMap<TaskKey, Replica>,
    },
}

pub struct WorkerNode {
    config: Rc<Config>,
    /// Ticks `[start, end)` when the coordinator's process is down on a machine that is up: a connection is refused.
    refusals: Rc<Vec<(i64, i64)>>,
    probes: Rc<Vec<Probe>>,
    next_conn: u32,
    backoff: i64,
    rto_armed: bool,
    state: State,
    /// `Rules::idle_to_the_tick`: a silent coordinator is left when its time is up, not at the next heartbeat.
    idle_to_the_tick: bool,
}

impl WorkerNode {
    pub fn new(
        config: Rc<Config>,
        refusals: Rc<Vec<(i64, i64)>>,
        probes: Rc<Vec<Probe>>,
        idle_to_the_tick: bool,
    ) -> WorkerNode {
        WorkerNode {
            config,
            refusals,
            probes,
            next_conn: 0,
            backoff: BACKOFF_FIRST,
            rto_armed: false,
            state: State::Idle,
            idle_to_the_tick,
        }
    }

    fn now(ctx: Ctx) -> Result<i64> {
        Ok(ctx.now()?.ticks() as i64)
    }

    fn link(&mut self) -> Option<&mut Link> {
        match &mut self.state {
            State::Idle => None,
            State::Connecting { link } | State::Session { link, .. } => Some(link),
        }
    }

    fn transmit(&mut self, ctx: Ctx, msg: Msg) -> Result<()> {
        let Some(link) = self.link() else {
            return Ok(());
        };
        let frame = link.send(msg);
        let rto = link.rto();
        ctx.send(COORDINATOR, frame)?;
        if !self.rto_armed {
            self.rto_armed = true;
            ctx.start_timer(RTO, rto)?;
        }
        Ok(())
    }

    fn connect(&mut self, ctx: Ctx) -> Result<()> {
        self.next_conn += 1;
        self.state = State::Connecting {
            link: Link::new(self.next_conn),
        };
        let slots = self.config.slots;
        self.transmit(ctx, Msg::Hello { slots })?;
        let arrival = Self::now(ctx)? + self.config.latency;
        if self
            .refusals
            .iter()
            .any(|&(start, end)| start <= arrival && arrival < end)
        {
            ctx.start_timer(REFUSED, 2 * self.config.latency)?;
        } else {
            ctx.start_timer(WELCOME, WELCOME_WAIT)?;
        }
        Ok(())
    }

    fn quiet(&mut self, ctx: Ctx) -> Result<()> {
        for timer in [WELCOME, REFUSED, HEARTBEAT, RTO, IDLE] {
            ctx.cancel_timer(timer)?;
        }
        self.rto_armed = false;
        Ok(())
    }

    /// A connection attempt failed: sleep the backoff, then double it.
    fn attempt_failed(&mut self, ctx: Ctx) -> Result<()> {
        self.quiet(ctx)?;
        self.state = State::Idle;
        ctx.start_timer(RECONNECT, self.backoff)?;
        self.backoff = (self.backoff * 2).min(BACKOFF_MAX);
        Ok(())
    }

    /// An established session ended: every task is killed, and the backoff starts over.
    fn session_lost(&mut self, ctx: Ctx, reason: &'static str) -> Result<()> {
        let state = std::mem::replace(&mut self.state, State::Idle);
        let State::Session {
            link,
            tasks,
            replicas,
            ..
        } = state
        else {
            self.state = state;
            return self.attempt_failed(ctx);
        };
        // The two readings recorded the kills of one instant in different orders: batch tasks before replicas, or all by
        // key. No check depends on it; both are kept so that no recorded trace changes.
        let by_key = replicas
            .values()
            .any(|r| r.service.reading == Reading::Restarts);
        let mut killed: Vec<TaskKey> = tasks.into_keys().chain(replicas.into_keys()).collect();
        if by_key {
            killed.sort_unstable();
        }
        for (job, slot, lease) in killed {
            ctx.cancel_timer(&task_timer(job, slot, lease))?;
            ctx.cancel_timer(&probe_timer(job, slot, lease))?;
            ctx.observe(Note::TaskEnded {
                job,
                slot,
                lease,
                how: "killed",
            });
        }
        ctx.observe(Note::SessionEnded {
            conn: link.conn,
            reason,
        });
        self.quiet(ctx)?;
        self.backoff = BACKOFF_FIRST;
        ctx.start_timer(RECONNECT, self.backoff)?;
        self.backoff = (self.backoff * 2).min(BACKOFF_MAX);
        Ok(())
    }

    fn heartbeat(&mut self, ctx: Ctx) -> Result<()> {
        let now = Self::now(ctx)?;
        let State::Session {
            last_inbound,
            tasks,
            replicas,
            ..
        } = &self.state
        else {
            return Ok(());
        };
        if now - *last_inbound > WORKER_IDLE {
            return self.session_lost(ctx, "idle");
        }
        let running = (tasks.len() + replicas.len()) as u32;
        self.transmit(ctx, Msg::Heartbeat { running })?;
        ctx.start_timer(HEARTBEAT, WORKER_HEARTBEAT)
    }

    /// The time of a silent coordinator may be up: 1.7.0's `sleep_until(last_inbound + idle_timeout)`. What arrived
    /// since the timer started moves it.
    fn idle(&mut self, ctx: Ctx) -> Result<()> {
        let now = Self::now(ctx)?;
        let State::Session { last_inbound, .. } = &self.state else {
            return Ok(());
        };
        let left = *last_inbound + WORKER_IDLE - now;
        if left <= 0 {
            return self.session_lost(ctx, "idle");
        }
        ctx.start_timer(IDLE, left)
    }

    fn deliver(&mut self, ctx: Ctx, msg: Msg) -> Result<()> {
        let now = Self::now(ctx)?;
        match &mut self.state {
            State::Idle => Ok(()),
            State::Connecting { link } => {
                let Msg::Welcome { worker } = msg else {
                    return Ok(());
                };
                let link = link.clone();
                ctx.cancel_timer(WELCOME)?;
                ctx.cancel_timer(REFUSED)?;
                ctx.observe(Note::Connected {
                    conn: link.conn,
                    worker,
                });
                self.state = State::Session {
                    link,
                    last_inbound: now,
                    tasks: BTreeMap::new(),
                    replicas: BTreeMap::new(),
                };
                if self.idle_to_the_tick {
                    ctx.start_timer(IDLE, WORKER_IDLE)?;
                }
                // A tokio interval's first tick is immediate.
                self.heartbeat(ctx)
            }
            State::Session {
                last_inbound,
                tasks,
                replicas,
                ..
            } => {
                *last_inbound = now;
                match msg {
                    Msg::Assign {
                        job,
                        slot,
                        attempt,
                        lease,
                        service: Some(service),
                    } => {
                        if now < self.config.start_fails_until {
                            // ADR-0057: the replica's process cannot be started (no port, workspace or inputs, a
                            // failed spawn); the worker says so (rc.7's `started: false`).
                            ctx.observe(Note::TaskEnded {
                                job,
                                slot,
                                lease,
                                how: "not-started",
                            });
                            return self.replica_done(ctx, (job, slot, lease), &service, None);
                        }
                        let until = service.run.map(|r| now + r);
                        replicas.insert(
                            (job, slot, lease),
                            Replica {
                                started: now,
                                state: ReplicaState::Starting,
                                fails: 0,
                                service,
                            },
                        );
                        if let Some(run) = service.run {
                            ctx.start_timer(&task_timer(job, slot, lease), run)?;
                        }
                        ctx.observe(Note::ReplicaStarted {
                            job,
                            slot,
                            lease,
                            attempt,
                            until,
                            reading: service.reading,
                        });
                        if service.reading == Reading::Restarts {
                            return Ok(());
                        }
                        match service.health {
                            None => {
                                if let Some(r) = replicas.get_mut(&(job, slot, lease)) {
                                    r.state = ReplicaState::Ready;
                                }
                                self.report(ctx, job, slot, lease, ReplicaState::Ready)
                            }
                            Some(h) => {
                                ctx.start_timer(
                                    &probe_timer(job, slot, lease),
                                    h.interval.min(STARTING_CHECK),
                                )?;
                                self.report(ctx, job, slot, lease, ReplicaState::Starting)
                            }
                        }
                    }
                    Msg::Abort { job, slot, lease }
                        if replicas.contains_key(&(job, slot, lease)) =>
                    {
                        self.end_replica(ctx, (job, slot, lease), "aborted")
                    }
                    Msg::Assign {
                        job,
                        slot,
                        attempt,
                        lease,
                        service: None,
                    } => {
                        let config = Rc::clone(&self.config);
                        let duration =
                            config.task_min + ctx.draw(config.task_max - config.task_min + 1)?;
                        let success = config.task_fail == 0 || ctx.draw(1000)? >= config.task_fail;
                        tasks.insert((job, slot, lease), success);
                        ctx.start_timer(&task_timer(job, slot, lease), duration)?;
                        ctx.observe(Note::TaskStarted {
                            job,
                            slot,
                            lease,
                            attempt,
                            until: now + duration,
                        });
                        Ok(())
                    }
                    Msg::Abort { job, slot, lease } => {
                        if tasks.remove(&(job, slot, lease)).is_none() {
                            return Ok(());
                        }
                        ctx.cancel_timer(&task_timer(job, slot, lease))?;
                        ctx.observe(Note::TaskEnded {
                            job,
                            slot,
                            lease,
                            how: "aborted",
                        });
                        self.transmit(
                            ctx,
                            Msg::TaskDone {
                                job,
                                slot,
                                attempt: 0,
                                lease,
                                success: false,
                                started: true,
                                replica: None,
                            },
                        )
                    }
                    _ => Ok(()),
                }
            }
        }
    }

    /// A `ReplicaStatus` sent, and noted.
    fn report(
        &mut self,
        ctx: Ctx,
        job: u64,
        slot: usize,
        lease: u64,
        state: ReplicaState,
    ) -> Result<()> {
        ctx.observe(Note::ReplicaHealth {
            job,
            slot,
            lease,
            state,
        });
        self.transmit(
            ctx,
            Msg::ReplicaStatus {
                job,
                slot,
                lease,
                state,
            },
        )
    }

    /// A replica's process is gone (`how`): its timers stop and its result goes to the coordinator, with how
    /// long it ran.
    fn end_replica(&mut self, ctx: Ctx, key: TaskKey, how: &'static str) -> Result<()> {
        let now = Self::now(ctx)?;
        let State::Session { replicas, .. } = &mut self.state else {
            return Ok(());
        };
        let Some(replica) = replicas.remove(&key) else {
            return Ok(());
        };
        let (job, slot, lease) = key;
        ctx.cancel_timer(&task_timer(job, slot, lease))?;
        ctx.cancel_timer(&probe_timer(job, slot, lease))?;
        ctx.observe(Note::TaskEnded {
            job,
            slot,
            lease,
            how,
        });
        self.replica_done(ctx, key, &replica.service, Some(now - replica.started))
    }

    /// A replica's result: never a success, with how long it ran, or `None` if its process never started.
    fn replica_done(
        &mut self,
        ctx: Ctx,
        (job, slot, lease): TaskKey,
        service: &Service,
        ran: Option<i64>,
    ) -> Result<()> {
        self.transmit(
            ctx,
            Msg::TaskDone {
                job,
                slot,
                attempt: 0,
                lease,
                success: false,
                started: ran.is_some(),
                replica: Some(ReplicaRun {
                    reading: service.reading,
                    ran: ran.unwrap_or(0),
                }),
            },
        )
    }

    /// `check_health`: one probe of a replica, and the next one armed unless the replica is killed.
    fn probe(&mut self, ctx: Ctx, key: TaskKey) -> Result<()> {
        let now = Self::now(ctx)?;
        let (job, slot, lease) = key;
        let pass = probe_passes(&self.probes, now, job, slot);
        let State::Session { replicas, .. } = &mut self.state else {
            return Ok(());
        };
        let Some(r) = replicas.get_mut(&key) else {
            return Ok(());
        };
        let Some(health) = r.service.health else {
            return Ok(());
        };
        let mut report = None;
        let mut kill = false;
        if pass {
            r.fails = 0;
            if r.state != ReplicaState::Ready {
                r.state = ReplicaState::Ready;
                report = Some(ReplicaState::Ready);
            }
        } else if r.state == ReplicaState::Starting && now - r.started < health.start_period {
            // A failure inside the start period does not count.
        } else {
            r.fails += 1;
            if r.state == ReplicaState::Ready {
                r.state = ReplicaState::Unhealthy;
                report = Some(ReplicaState::Unhealthy);
            }
            kill = r.fails >= health.threshold.max(1);
        }
        let next = if r.state == ReplicaState::Starting {
            health.interval.min(STARTING_CHECK)
        } else {
            health.interval
        };
        if let Some(state) = report {
            self.report(ctx, job, slot, lease, state)?;
        }
        if kill {
            return self.end_replica(ctx, key, "unhealthy");
        }
        ctx.start_timer(&probe_timer(job, slot, lease), next.max(1))
    }

    fn task_done(&mut self, ctx: Ctx, job: u64, slot: usize, lease: u64) -> Result<()> {
        if let State::Session { replicas, .. } = &self.state {
            if replicas.contains_key(&(job, slot, lease)) {
                return self.end_replica(ctx, (job, slot, lease), "failed");
            }
        }
        let State::Session { tasks, .. } = &mut self.state else {
            return Ok(());
        };
        let Some(success) = tasks.remove(&(job, slot, lease)) else {
            return Ok(());
        };
        let how = if success { "done" } else { "failed" };
        ctx.observe(Note::TaskEnded {
            job,
            slot,
            lease,
            how,
        });
        self.transmit(
            ctx,
            Msg::TaskDone {
                job,
                slot,
                attempt: 0,
                lease,
                success,
                started: true,
                replica: None,
            },
        )
    }

    fn current_conn(&self) -> Option<u32> {
        match &self.state {
            State::Idle => None,
            State::Connecting { link } | State::Session { link, .. } => Some(link.conn),
        }
    }
}

fn task_timer(job: u64, slot: usize, lease: u64) -> String {
    format!("task:{job}:{slot}:{lease}")
}

fn probe_timer(job: u64, slot: usize, lease: u64) -> String {
    format!("probe:{job}:{slot}:{lease}")
}

fn parse_key(name: &str, prefix: &str) -> Option<TaskKey> {
    let mut parts = name.strip_prefix(prefix)?.split(':');
    let job = parts.next()?.parse().ok()?;
    let slot = parts.next()?.parse().ok()?;
    let lease = parts.next()?.parse().ok()?;
    Some((job, slot, lease))
}

impl NodeBehavior<ComputeMesh> for WorkerNode {
    fn on_start(&mut self, ctx: Ctx) -> Result<()> {
        self.connect(ctx)
    }

    /// A new process (after a crash or a power loss): it knows nothing of the old session or its tasks.
    fn on_recover(&mut self, ctx: Ctx) -> Result<()> {
        self.state = State::Idle;
        self.rto_armed = false;
        self.backoff = BACKOFF_FIRST;
        self.connect(ctx)
    }

    fn on_message(&mut self, ctx: Ctx, message: &Message<Body>) -> Result<()> {
        let current = self.current_conn();
        match message.body() {
            Body::Frame {
                conn,
                seq,
                ack,
                msg,
            } => {
                if Some(*conn) != current {
                    return ctx.send(COORDINATOR, Body::Reset { conn: *conn });
                }
                let Some(link) = self.link() else {
                    return Ok(());
                };
                let received = link.receive(*seq, *ack, msg);
                let empty = !link.has_unacked();
                ctx.send(COORDINATOR, received.ack)?;
                if empty && self.rto_armed {
                    self.rto_armed = false;
                    ctx.cancel_timer(RTO)?;
                }
                match received.message {
                    Some(msg) => self.deliver(ctx, msg),
                    None => Ok(()),
                }
            }
            Body::Ack { conn, ack } => {
                if Some(*conn) != current {
                    return Ok(());
                }
                let Some(link) = self.link() else {
                    return Ok(());
                };
                if link.acknowledged(*ack) {
                    if link.has_unacked() {
                        let rto = link.rto();
                        self.rto_armed = true;
                        ctx.start_timer(RTO, rto)?;
                    } else if self.rto_armed {
                        self.rto_armed = false;
                        ctx.cancel_timer(RTO)?;
                    }
                }
                Ok(())
            }
            Body::Reset { conn } if Some(*conn) == current => self.session_lost(ctx, "reset"),
            _ => Ok(()),
        }
    }

    fn on_timer(&mut self, ctx: Ctx, timer: &str) -> Result<()> {
        match timer {
            RECONNECT => self.connect(ctx),
            WELCOME | REFUSED => self.attempt_failed(ctx),
            HEARTBEAT => self.heartbeat(ctx),
            IDLE => self.idle(ctx),
            RTO => {
                self.rto_armed = false;
                let Some(link) = self.link() else {
                    return Ok(());
                };
                if !link.has_unacked() {
                    return Ok(());
                }
                let frames = link.retransmit();
                let rto = link.rto();
                for frame in frames {
                    ctx.send(COORDINATOR, frame)?;
                }
                self.rto_armed = true;
                ctx.start_timer(RTO, rto)
            }
            other => {
                if let Some((job, slot, lease)) = parse_key(other, "task:") {
                    return self.task_done(ctx, job, slot, lease);
                }
                match parse_key(other, "probe:") {
                    Some(key) => self.probe(ctx, key),
                    None => Ok(()),
                }
            }
        }
    }

    fn on_input(&mut self, ctx: Ctx, input: &Body) -> Result<()> {
        match input {
            Body::Eof { peer } if *peer == COORDINATOR && self.current_conn().is_some() => {
                self.session_lost(ctx, "eof")
            }
            Body::ReplicaExit { job, slot, reading } => {
                let State::Session {
                    tasks, replicas, ..
                } = &self.state
                else {
                    return Ok(());
                };
                let named = |k: &&TaskKey| k.0 == *job && k.1 == *slot;
                match (replicas.keys().find(named).copied(), reading) {
                    (Some(key), Reading::Endpoints) => self.end_replica(ctx, key, "exited"),
                    (Some(key), Reading::Restarts) => self.end_replica(ctx, key, "failed"),
                    (None, Reading::Endpoints) => Ok(()),
                    // An `exit` that names a batch task ends it with the outcome it had drawn. That is how the recorded
                    // runs of this reading behave; no scenario of a campaign uses it.
                    (None, Reading::Restarts) => match tasks.keys().find(named).copied() {
                        Some((job, slot, lease)) => self.task_done(ctx, job, slot, lease),
                        None => Ok(()),
                    },
                }
            }
            _ => Ok(()),
        }
    }
}
