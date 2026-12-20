//! The events of the lifecycle model and how each one changes the state ([`super::model`] holds the state).

use super::check;
use super::model::{
    Approval, Config, Fix, Outcome, Phase, Platform, Proc, Row, Run, Scope, State, APPROVAL_TTL,
    ATTEMPTS, MAX_TIME, NOT_AFTER, REVOKE_TTL,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    Start(u8),
    Retry(u8),
    Launch(u8),
    Check(u8),
    Exit(u8),
    OrphanExit(u8),
    Finish(u8),
    Stop(u8),
    Deadline(u8),
    Tick,
    Revoke(Scope),
    Ask,
    GrantRecord,
    GrantApply,
    Deny,
    Crash,
    /// The daemon and the `broker exec` CLI are killed together (a closed terminal, a lost host session).
    CrashAll,
    Restart,
}

impl Event {
    pub fn label(self) -> String {
        let a = |i: u8| format!("a{}", i + 1);
        match self {
            Event::Start(i) => format!("start:{}", a(i)),
            Event::Retry(i) => format!("retry:{}", a(i)),
            Event::Launch(i) => format!("launch:{}", a(i)),
            Event::Check(i) => format!("check:{}", a(i)),
            Event::Exit(i) => format!("exit:{}", a(i)),
            Event::OrphanExit(i) => format!("orphan-exit:{}", a(i)),
            Event::Finish(i) => format!("finish:{}", a(i)),
            Event::Stop(i) => format!("stop:{}", a(i)),
            Event::Deadline(i) => format!("deadline:{}", a(i)),
            Event::Tick => "tick".into(),
            Event::Revoke(s) => format!("revoke:{}", s.label()),
            Event::Ask => "approval:ask".into(),
            Event::GrantRecord => "approval:grant".into(),
            Event::GrantApply => "approval:grant-apply".into(),
            Event::Deny => "approval:deny".into(),
            Event::Crash => "daemon:crash".into(),
            Event::CrashAll => "daemon+cli:crash".into(),
            Event::Restart => "daemon:restart".into(),
        }
    }

    /// Events the scheduler, the operator or the environment choose; the rest are the system's own steps.
    pub fn external(self) -> bool {
        !matches!(
            self,
            Event::Launch(_)
                | Event::Check(_)
                | Event::Exit(_)
                | Event::OrphanExit(_)
                | Event::Finish(_)
                | Event::GrantApply
        )
    }
}

/// Every event enabled in `s`.
pub fn enabled(s: &State) -> Vec<Event> {
    let mut v = Vec::new();
    for i in 0..ATTEMPTS as u8 {
        let r = s.runs[i as usize];
        let up = s.daemon_up;
        // The scheduler starts a2 only once a1 has a result (a lost lease, a failure, a refusal).
        if up
            && r.phase == Phase::Idle
            && (i == 0 || matches!(s.runs[0].phase, Phase::Reported | Phase::Lost))
        {
            v.push(Event::Start(i));
        }
        // A stale lease sends an attempt again after its result.
        if up && matches!(r.phase, Phase::Reported | Phase::Lost) && s.retries_left > 0 {
            v.push(Event::Retry(i));
        }
        if up && r.phase == Phase::Admitted {
            v.push(Event::Launch(i));
        }
        if up && r.phase == Phase::Running && r.check_due && !r.exited {
            v.push(Event::Check(i));
        }
        if s.procs.iter().any(|p| p.attempt == i && !p.orphan) {
            v.push(Event::Exit(i));
        }
        if s.procs.iter().any(|p| p.attempt == i && p.orphan) {
            v.push(Event::OrphanExit(i));
        }
        if up && r.phase == Phase::Running && r.exited {
            v.push(Event::Finish(i));
        }
        if up && r.phase == Phase::Running && !r.exited && r.ended_by.is_none() && s.stops_left > 0
        {
            v.push(Event::Stop(i));
        }
        if up
            && r.phase == Phase::Running
            && !r.exited
            && r.ended_by.is_none()
            && s.now >= NOT_AFTER
        {
            v.push(Event::Deadline(i));
        }
    }
    if s.now < MAX_TIME {
        v.push(Event::Tick);
    }
    if s.daemon_up && s.revokes_left > 0 {
        v.push(Event::Revoke(Scope::Attempt(0)));
        v.push(Event::Revoke(Scope::Workload));
        if s.runs[0].session > 0 {
            v.push(Event::Revoke(Scope::Session(s.runs[0].session)));
        }
    }
    let r0 = s.runs[0];
    if s.asks_left > 0
        && s.approval == Approval::None
        && r0.phase == Phase::Running
        && s.registered(r0.session)
    {
        v.push(Event::Ask);
    }
    if let Approval::Pending { session, created } = s.approval {
        if s.daemon_up && s.now - created < APPROVAL_TTL && s.registered(session) {
            v.push(Event::GrantRecord);
            v.push(Event::Deny);
        }
    }
    if matches!(s.approval, Approval::Recorded { .. }) && s.daemon_up {
        v.push(Event::GrantApply);
    }
    if s.daemon_up && s.crashes_left > 0 {
        v.push(Event::Crash);
        v.push(Event::CrashAll);
    }
    if !s.daemon_up {
        v.push(Event::Restart);
    }
    v
}

/// The attempt a session belongs to.
pub fn owner(s: &State, session: u8) -> u8 {
    s.owners[session as usize]
}

/// Apply `e`, which must be enabled.
pub fn step(c: Config, s: &State, e: Event) -> State {
    let mut n = s.clone();
    match e {
        Event::Start(i) | Event::Retry(i) => {
            if e == Event::Retry(i) {
                n.retries_left -= 1;
            }
            let r = &mut n.runs[i as usize];
            *r = Run::IDLE;
            // `exec::admit`: expired, then revoked (a new session matches only attempt and workload scopes).
            if s.now >= NOT_AFTER {
                report(&mut n, i, 0, Outcome::RefusedExpired);
            } else if s.revoked(i, 0) {
                report(&mut n, i, 0, Outcome::RefusedRevoked);
            } else {
                n.runs[i as usize].phase = Phase::Admitted;
                n.admitted_at[i as usize] = s.now;
            }
        }
        Event::Launch(i) => {
            n.launches += 1;
            let session = n.launches;
            n.runs[i as usize] = Run {
                phase: Phase::Running,
                session,
                exited: false,
                check_due: true,
                ended_by: None,
            };
            n.procs.push(Proc {
                attempt: i,
                session,
                orphan: false,
            });
            n.procs.sort();
            n.audit.push(Row::Started {
                attempt: i,
                session,
                admitted_at: s.admitted_at[i as usize],
            });
            n.owners[session as usize] = i;
            check::on_launch(&mut n, i);
        }
        Event::Check(i) => {
            let r = n.runs[i as usize];
            n.runs[i as usize].check_due = false;
            if n.revoked(i, r.session) {
                n.runs[i as usize].ended_by = Some(Outcome::Revoked);
                end_process(&mut n, i, r.session);
            }
        }
        Event::Exit(i) => {
            let session = n.runs[i as usize].session;
            end_process(&mut n, i, session);
        }
        Event::OrphanExit(i) => {
            let at = n
                .procs
                .iter()
                .position(|p| p.attempt == i && p.orphan)
                .expect("enabled");
            n.procs.remove(at);
        }
        Event::Finish(i) => {
            let r = n.runs[i as usize];
            let mut outcome = r.ended_by.unwrap_or(Outcome::Succeeded);
            // ADR-063: the result reflects every revocation on record when it is written.
            if c.has(Fix::ResultRecheck) && outcome == Outcome::Succeeded && n.revoked(i, r.session)
            {
                outcome = Outcome::Revoked;
            }
            // Teardown kills what is left of the session and drops its approvals.
            n.kill_session(r.session);
            unregister(&mut n, r.session);
            report(&mut n, i, r.session, outcome);
        }
        Event::Stop(i) => {
            n.stops_left -= 1;
            let session = n.runs[i as usize].session;
            n.runs[i as usize].ended_by = Some(Outcome::Cancelled);
            end_process(&mut n, i, session);
        }
        Event::Deadline(i) => {
            let session = n.runs[i as usize].session;
            n.runs[i as usize].ended_by = Some(Outcome::Expired);
            end_process(&mut n, i, session);
        }
        Event::Tick => n.now += 1,
        Event::Revoke(scope) => {
            n.revokes_left -= 1;
            n.audit.push(Row::Revoked {
                scope,
                at: s.now,
                not_after: s.now + REVOKE_TTL,
            });
            n.revocations.push((scope, s.now, s.now + REVOKE_TTL));
            n.book.push((scope, s.now + REVOKE_TTL));
            for r in n.runs.iter_mut().filter(|r| r.phase == Phase::Running) {
                r.check_due = true;
            }
        }
        Event::Ask => {
            n.asks_left -= 1;
            n.approval = Approval::Pending {
                session: s.runs[0].session,
                created: s.now,
            };
        }
        Event::GrantRecord => {
            let Approval::Pending { session, created } = s.approval else {
                unreachable!()
            };
            // ADR-063: a grant for a revoked session is refused (an error to the approver; nothing is recorded).
            if c.has(Fix::AtomicGrant) && s.revoked(owner(s, session), session) {
                check::after_step(&mut n);
                return n;
            }
            n.audit.push(Row::Granted { session, at: s.now });
            check::on_grant(&mut n, session);
            // ADR-063: the check, the row and the grant are one step that teardown cannot split.
            n.approval = if c.has(Fix::AtomicGrant) {
                Approval::Granted { session }
            } else {
                Approval::Recorded { session, created }
            };
        }
        Event::GrantApply => {
            let Approval::Recorded { session, created } = s.approval else {
                unreachable!()
            };
            // `grant_until` looks the approval up again (TTL-filtered) and needs the session registered.
            n.approval = if s.now - created < APPROVAL_TTL && s.registered(session) {
                Approval::Granted { session }
            } else {
                Approval::Void
            };
        }
        Event::Deny => {
            let Approval::Pending { session, .. } = s.approval else {
                unreachable!()
            };
            n.audit.push(Row::Denied { session });
            n.denied |= 1 << session;
            n.approval = Approval::Denied;
        }
        Event::Crash => {
            n.crashes_left -= 1;
            n.daemon_up = false;
            for i in 0..ATTEMPTS as u8 {
                let r = n.runs[i as usize];
                if matches!(r.phase, Phase::Admitted | Phase::Running) {
                    // The sandbox dies with the daemon on Linux; on macOS it lives on unless (ADR-063) the CLI
                    // stops the session's processes before it reports.
                    if c.platform == Platform::Linux || c.has(Fix::CliSweep) {
                        n.kill_session(r.session);
                    } else {
                        for p in n
                            .procs
                            .iter_mut()
                            .filter(|p| p.session == r.session && r.session > 0)
                        {
                            p.orphan = true;
                        }
                    }
                    report(&mut n, i, r.session, Outcome::BrokerUnavailable);
                }
            }
            n.procs.sort();
            // Memory: pending and granted approvals go with the daemon.
            n.approval = match n.approval {
                Approval::Recorded { .. } => Approval::Void,
                Approval::Pending { .. } | Approval::Granted { .. } => Approval::None,
                other => other,
            };
        }
        Event::CrashAll => {
            n.crashes_left -= 1;
            n.daemon_up = false;
            for i in 0..ATTEMPTS as u8 {
                let r = n.runs[i as usize];
                if matches!(r.phase, Phase::Admitted | Phase::Running) {
                    // No CLI is left to sweep or to report; only Linux's parent-death signal ends the sandbox.
                    if c.platform == Platform::Linux {
                        n.kill_session(r.session);
                    } else {
                        for p in n
                            .procs
                            .iter_mut()
                            .filter(|p| p.session == r.session && r.session > 0)
                        {
                            p.orphan = true;
                        }
                    }
                    let run = &mut n.runs[i as usize];
                    run.phase = Phase::Lost;
                    run.check_due = false;
                }
            }
            n.procs.sort();
            n.approval = match n.approval {
                Approval::Recorded { .. } => Approval::Void,
                Approval::Pending { .. } | Approval::Granted { .. } => Approval::None,
                other => other,
            };
        }
        Event::Restart => {
            n.daemon_up = true;
            // ADR-063: a starting daemon stops what earlier instances left running.
            if c.has(Fix::StartSweep) {
                n.procs.retain(|p| !p.orphan);
            }
        }
    }
    check::after_step(&mut n);
    n
}

fn end_process(n: &mut State, attempt: u8, session: u8) {
    n.procs.retain(|p| !(p.session == session && !p.orphan));
    n.runs[attempt as usize].exited = true;
}

fn unregister(n: &mut State, session: u8) {
    n.approval = match n.approval {
        Approval::Pending { session: s, .. } | Approval::Granted { session: s } if s == session => {
            Approval::None
        }
        other => other,
    };
}

fn report(n: &mut State, attempt: u8, session: u8, outcome: Outcome) {
    let r = &mut n.runs[attempt as usize];
    r.phase = Phase::Reported;
    r.check_due = false;
    let at = n.now;
    n.audit.push(Row::Result {
        attempt,
        session,
        outcome,
        at,
    });
    if session > 0 {
        n.reported |= 1 << session;
    }
    if outcome == Outcome::Succeeded {
        check::on_success(n, attempt, session);
    }
}
