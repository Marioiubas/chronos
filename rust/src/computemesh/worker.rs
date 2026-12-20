//! A ComputeMesh worker (`src/worker.rs`) as the model runs it: connect, wait up to 10 s for `Welcome`, heartbeat
//! every 3 s, give up on a coordinator silent for 20 s, run each assigned task for a drawn time, abort on
//! `(job, slot, lease)`, kill every task when the session ends, and reconnect after a backoff of 0.5 s doubling to
//! 10 s (reset to 0.5 s after a session that was established).

use super::connection::Link;
use super::{
    Body, ComputeMesh, Config, Msg, Note, BACKOFF_FIRST, BACKOFF_MAX, COORDINATOR, WELCOME_WAIT,
    WORKER_HEARTBEAT, WORKER_IDLE,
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

type Ctx<'a, 'b> = &'a mut NodeContext<'b, ComputeMesh>;

/// `(job, slot, lease)`, as the worker keys its running tasks.
type TaskKey = (u64, usize, u64);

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
    },
}

pub struct WorkerNode {
    config: Rc<Config>,
    /// Ticks `[start, end)` when the coordinator's process is down on a machine that is up: a connection is refused.
    refusals: Rc<Vec<(i64, i64)>>,
    next_conn: u32,
    backoff: i64,
    rto_armed: bool,
    state: State,
}

impl WorkerNode {
    pub fn new(config: Rc<Config>, refusals: Rc<Vec<(i64, i64)>>) -> WorkerNode {
        WorkerNode {
            config,
            refusals,
            next_conn: 0,
            backoff: BACKOFF_FIRST,
            rto_armed: false,
            state: State::Idle,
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
        for timer in [WELCOME, REFUSED, HEARTBEAT, RTO] {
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
        let State::Session { link, tasks, .. } = state else {
            self.state = state;
            return self.attempt_failed(ctx);
        };
        for (job, slot, lease) in tasks.into_keys() {
            ctx.cancel_timer(&task_timer(job, slot, lease))?;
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
            ..
        } = &self.state
        else {
            return Ok(());
        };
        if now - *last_inbound > WORKER_IDLE {
            return self.session_lost(ctx, "idle");
        }
        let running = tasks.len() as u32;
        self.transmit(ctx, Msg::Heartbeat { running })?;
        ctx.start_timer(HEARTBEAT, WORKER_HEARTBEAT)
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
                };
                // A tokio interval's first tick is immediate.
                self.heartbeat(ctx)
            }
            State::Session {
                last_inbound,
                tasks,
                ..
            } => {
                *last_inbound = now;
                match msg {
                    Msg::Assign {
                        job,
                        slot,
                        attempt,
                        lease,
                        service: true,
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
                            return self.transmit(
                                ctx,
                                Msg::TaskDone {
                                    job,
                                    slot,
                                    attempt: 0,
                                    lease,
                                    success: false,
                                    started: false,
                                },
                            );
                        }
                        // 1.3: a replica runs until it exits or is killed; it draws nothing.
                        tasks.insert((job, slot, lease), false);
                        ctx.observe(Note::TaskStarted {
                            job,
                            slot,
                            lease,
                            attempt,
                            until: i64::MAX,
                        });
                        Ok(())
                    }
                    Msg::Assign {
                        job,
                        slot,
                        attempt,
                        lease,
                        service: false,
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
                            },
                        )
                    }
                    _ => Ok(()),
                }
            }
        }
    }

    fn task_done(&mut self, ctx: Ctx, job: u64, slot: usize, lease: u64) -> Result<()> {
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

fn parse_task_timer(name: &str) -> Option<TaskKey> {
    let mut parts = name.strip_prefix("task:")?.split(':');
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
            other => match parse_task_timer(other) {
                Some((job, slot, lease)) => self.task_done(ctx, job, slot, lease),
                None => Ok(()),
            },
        }
    }

    fn on_input(&mut self, ctx: Ctx, input: &Body) -> Result<()> {
        match input {
            Body::Exit { job, slot } => {
                // 1.3: the replica's process exits (killed with -9): a failed run, reported like any other.
                let State::Session { tasks, .. } = &self.state else {
                    return Ok(());
                };
                let Some(&(j, s, lease)) = tasks.keys().find(|(j, s, _)| j == job && s == slot)
                else {
                    return Ok(());
                };
                self.task_done(ctx, j, s, lease)
            }
            Body::Eof { peer } if *peer == COORDINATOR && self.current_conn().is_some() => {
                self.session_lost(ctx, "eof")
            }
            _ => Ok(()),
        }
    }
}
