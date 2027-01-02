//! ComputeMesh 1.7.0's persister (`src/persist.rs`, ADR-0078), used under [`Rules::saves_retried`]. The earlier one is
//! in `coordinator`: it drops a batch that fails twice, also one whose change already happened in memory.
//!
//! This one works in rounds. A round takes what is queued. If somebody waits for an answer, or a second has passed
//! since the last try, it first tries again what could not be saved, as one transaction. Then it writes the new batches:
//! as one transaction if nothing is left unsaved, else, or when that fails, each on its own. A change that already
//! happened in memory ([`Ack::kept`]) and fails stays in `unsaved`, and no later batch of the same job is written before
//! it. Any other batch that fails is dropped, and whoever waits is told.
//!
//! An attempt fails in two ways. A held disk refuses it after [`BUSY_TIMEOUT`]: then nothing else of the round is tried
//! (`Outcome::Down`). A batch that `batch_fail` drew fails on its own, and the others are still written
//! (`Outcome::Failed`). The draw is made again at every retry.
//!
//! Not modelled: rows of a job the database does not have (`has_job`), and `flush`, with which an ordinary stop
//! of the coordinator waits until everything is saved.
//!
//! [`Rules::saves_retried`]: super::Rules::saves_retried

use super::coordinator::{Ack, Batch, CoordinatorNode, Ctx, RETRY};
use super::disk::Op;
use super::{Note, BUSY_TIMEOUT, MAX_GROUP, SAVE_RETRY};
use crate::error::Result;
use std::collections::{BTreeSet, VecDeque};

/// `persist::Writer`, and where its round stands while an attempt waits for the held disk.
#[derive(Default)]
pub(super) struct Writer {
    /// Kept batches that failed, oldest first.
    unsaved: Vec<Batch>,
    /// When they are tried again.
    retry_at: i64,
    /// The disk refused the last attempt.
    down: bool,
    round: Option<Round>,
}

impl Writer {
    /// Does an attempt wait for the held disk?
    pub(super) fn waits(&self) -> bool {
        self.round.is_some()
    }
}

struct Round {
    /// The new batches, until their turn comes.
    batches: Vec<Batch>,
    step: Step,
    /// When the attempt that runs now began.
    since: i64,
    /// Attempts of a batch or a group that failed, for the trace.
    failed: usize,
}

enum Step {
    /// What could not be saved, as one transaction; one by one after that if `each`.
    Retry { each: bool },
    /// The new batches as one transaction, if nothing is unsaved.
    Group,
    /// One by one; `retried` if these are the unsaved ones, after which the new batches have their turn.
    Each {
        todo: VecDeque<Batch>,
        retried: bool,
    },
}

enum Outcome {
    Committed,
    Failed,
    Down,
    /// The attempt still waits for the disk, until this tick at most.
    Waits(i64),
}

impl Batch {
    /// `Op::job_id` of its ops.
    fn jobs(&self) -> impl Iterator<Item = u64> + '_ {
        self.ops.iter().filter_map(|op| match op {
            Op::Epoch(_) | Op::NextJob(_) => None,
            Op::InsertJob { id, .. } | Op::MarkCancelled(id) | Op::MarkFinished(id) => Some(*id),
            Op::Task { job, .. } => Some(*job),
        })
    }
}

impl CoordinatorNode {
    /// The timer [`RETRY`]: the attempt that waited goes on, or unsaved changes are tried again.
    pub(super) fn retry_due(&mut self, ctx: Ctx, now: i64) -> Result<()> {
        if !self.up().writer.waits() {
            self.start_round(ctx, now, Vec::new())?;
        }
        self.save(ctx, now)
    }

    /// Runs the started round, and plans what comes after it: one second after a failed try the next one, and the commit
    /// of what was queued meanwhile.
    pub(super) fn save(&mut self, ctx: Ctx, now: i64) -> Result<()> {
        if let Some(until) = self.run_round(ctx, now)? {
            return ctx.start_timer(RETRY, until - now);
        }
        self.arm_commit(ctx)?;
        let writer = &self.up().writer;
        if writer.unsaved.is_empty() {
            return ctx.cancel_timer(RETRY);
        }
        // The time can have passed while the round waited for the disk; a timer needs a tick.
        let wait = (writer.retry_at - now).max(1);
        ctx.start_timer(RETRY, wait)
    }

    /// The head of `persist::run`'s loop body, for the batches taken from the queue.
    pub(super) fn start_round(&mut self, ctx: Ctx, now: i64, batches: Vec<Batch>) -> Result<()> {
        let fail = self.config.batch_fail;
        let writer = &mut self.up().writer;
        let due = now >= writer.retry_at;
        let retry = due || batches.iter().any(|b| !b.ack.kept());
        if retry && fail > 0 {
            for b in &mut writer.unsaved {
                b.bad = ctx.draw_disk(1000)? < fail;
            }
        }
        writer.round = Some(Round {
            batches,
            step: if retry {
                Step::Retry { each: due }
            } else {
                Step::Group
            },
            since: now,
            failed: 0,
        });
        Ok(())
    }

    /// Runs the round to its end, or until an attempt waits: then this returns the tick to go on at.
    fn run_round(&mut self, ctx: Ctx, now: i64) -> Result<Option<i64>> {
        let mut round = self.up().writer.round.take().expect("a round has started");
        loop {
            let waits = match round.step {
                Step::Retry { each } => self.retry(ctx, now, &mut round, each)?,
                Step::Group => self.write_group(ctx, now, &mut round)?,
                Step::Each { .. } => match self.write_next(ctx, now, &mut round)? {
                    Progress::Done => break,
                    Progress::More => None,
                    Progress::Waits(until) => Some(until),
                },
            };
            if let Some(until) = waits {
                self.up().writer.round = Some(round);
                return Ok(Some(until));
            }
        }
        if round.failed > 0 {
            let batches = self.up().writer.unsaved.len();
            ctx.observe(Note::Kept { batches });
        }
        Ok(None)
    }

    /// `Writer::retry`.
    fn retry(&mut self, ctx: Ctx, now: i64, round: &mut Round, each: bool) -> Result<Option<i64>> {
        let unsaved = &self.up().writer.unsaved;
        let n = unsaved.len().min(MAX_GROUP);
        let bad = unsaved[..n].iter().any(|b| b.bad);
        if n == 0 {
            round.step = Step::Group;
            return Ok(None);
        }
        match self.attempt(ctx, now, round, n, bad, false) {
            Outcome::Waits(until) => return Ok(Some(until)),
            Outcome::Committed => {
                let saved: Vec<Batch> = self.up().writer.unsaved.drain(..n).collect();
                self.committed(ctx, saved)?;
                if !self.up().writer.unsaved.is_empty() {
                    return Ok(None);
                }
            }
            Outcome::Down => {}
            Outcome::Failed if each => {
                round.step = Step::Each {
                    todo: std::mem::take(&mut self.up().writer.unsaved).into(),
                    retried: true,
                };
                return Ok(None);
            }
            // The time of the next retry stays, or a steady stream of requests would put it off.
            Outcome::Failed => {
                round.step = Step::Group;
                return Ok(None);
            }
        }
        self.up().writer.retry_at = now + SAVE_RETRY;
        round.step = Step::Group;
        Ok(None)
    }

    /// `Writer::write`: everything in one transaction, if nothing is unsaved.
    fn write_group(&mut self, ctx: Ctx, now: i64, round: &mut Round) -> Result<Option<i64>> {
        if !round.batches.is_empty() && self.up().writer.unsaved.is_empty() {
            let bad = round.batches.iter().any(|b| b.bad);
            let n = round.batches.len();
            match self.attempt(ctx, now, round, n, bad, false) {
                Outcome::Waits(until) => return Ok(Some(until)),
                Outcome::Committed => {
                    let batches = std::mem::take(&mut round.batches);
                    self.committed(ctx, batches)?;
                }
                // One bad batch must not discard the others.
                Outcome::Failed | Outcome::Down => {}
            }
        }
        round.step = Step::Each {
            todo: std::mem::take(&mut round.batches).into(),
            retried: false,
        };
        Ok(None)
    }

    /// One batch of `Writer::write_each`.
    fn write_next(&mut self, ctx: Ctx, now: i64, round: &mut Round) -> Result<Progress> {
        let Step::Each { todo, retried } = &mut round.step else {
            unreachable!("only a round that writes one by one");
        };
        let Some(batch) = todo.pop_front() else {
            if !*retried {
                return Ok(Progress::Done);
            }
            self.up().writer.retry_at = now + SAVE_RETRY;
            round.step = Step::Group;
            return Ok(Progress::More);
        };
        let waiting = todo.len() + 1;
        let writer = &self.up().writer;
        let behind: BTreeSet<u64> = writer.unsaved.iter().flat_map(Batch::jobs).collect();
        if !writer.down && !batch.jobs().any(|j| behind.contains(&j)) {
            match self.attempt(ctx, now, round, waiting, batch.bad, true) {
                Outcome::Waits(until) => {
                    if let Step::Each { todo, .. } = &mut round.step {
                        todo.push_front(batch);
                    }
                    return Ok(Progress::Waits(until));
                }
                Outcome::Committed => {
                    self.committed(ctx, vec![batch])?;
                    return Ok(Progress::More);
                }
                Outcome::Failed | Outcome::Down => {}
            }
        }
        round.failed += 1;
        self.refused(ctx, now, batch)?;
        Ok(Progress::More)
    }

    /// `try_apply` without the writing: may `batches` batches be committed now?
    fn attempt(
        &mut self,
        ctx: Ctx,
        now: i64,
        round: &mut Round,
        batches: usize,
        bad: bool,
        alone: bool,
    ) -> Outcome {
        let held = self.holds.iter().find(|(h, r)| (*h..*r).contains(&now));
        let outcome = match held {
            None if bad => Outcome::Failed,
            None => Outcome::Committed,
            Some(_) if now - round.since >= BUSY_TIMEOUT => Outcome::Down,
            Some(&(_, release)) => {
                ctx.observe(Note::CommitBlocked { batches, alone });
                return Outcome::Waits(release.min(round.since + BUSY_TIMEOUT));
            }
        };
        self.up().writer.down = matches!(outcome, Outcome::Down);
        round.since = now;
        outcome
    }

    /// Writes the batches in one transaction and tells whoever waits.
    fn committed(&mut self, ctx: Ctx, batches: Vec<Batch>) -> Result<()> {
        let batches = batches.into_iter().map(|b| Batch { bad: false, ..b });
        self.write(ctx, batches.collect(), false)
    }

    /// A batch that is not saved: a kept one waits for the next retry, any other is dropped, and its sender is told.
    fn refused(&mut self, ctx: Ctx, now: i64, mut batch: Batch) -> Result<()> {
        if !batch.ack.kept() {
            return self.write(ctx, vec![Batch { bad: true, ..batch }], true);
        }
        // The outputs are published after the first attempt, however it went.
        if let Ack::Persist { pubs, .. } = &mut batch.ack {
            let pubs = std::mem::take(pubs);
            self.publish(ctx, pubs);
        }
        let writer = &mut self.up().writer;
        if writer.unsaved.is_empty() {
            writer.retry_at = now + SAVE_RETRY;
        }
        writer.unsaved.push(batch);
        Ok(())
    }
}

enum Progress {
    More,
    Done,
    Waits(i64),
}
