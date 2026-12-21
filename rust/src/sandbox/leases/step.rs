//! The events of the two-host lease model and how each one changes the state ([`super::model`] holds the state).

use super::check;
use super::model::{
    host_label, Config, Phase, Proc, Receiver, State, HOSTS, LEASE_TTL, MAX_EFFECTS,
    MAX_PARTITIONS, MAX_REASSIGNS, MAX_TIME, TEARDOWN,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    /// The environment fixes host `.0`'s clock offset from the scheduler.
    Clock(u8, i8),
    /// The scheduler gives the workload to a host for the first time (fence 1).
    Assign(u8),
    /// A start in flight reaches its host's broker, which admits or refuses it.
    Deliver(u8),
    /// The broker launches an admitted attempt `(host, fence)`.
    Launch(u8, u8),
    /// The scheduler renews the holder's lease (an atomic `exec.renew` call; refused while partitioned).
    Renew,
    /// The scheduler loses contact with a host; a start in flight to it is lost.
    Partition(u8),
    Heal(u8),
    /// The scheduler gives the workload to another host with a higher fence, after losing contact with the holder.
    Reassign(u8),
    /// The broker ends `(host, fence)` because its lease lapsed by the host's clock.
    Lapse(u8, u8),
    /// Teardown of `(host, fence)` completes.
    Reap(u8, u8),
    /// The running attempt `(host, fence)` sends an effect to the receiver.
    Effect(u8, u8),
    /// An effect sent by the attempt with this fence reaches the receiver.
    Land(u8),
    Tick,
}

impl Event {
    pub fn label(self) -> String {
        let h = host_label;
        match self {
            Event::Clock(x, off) => format!("clock:{}:{off:+}", h(x)),
            Event::Assign(x) => format!("assign:{}", h(x)),
            Event::Deliver(x) => format!("deliver:{}", h(x)),
            Event::Launch(x, f) => format!("launch:{}:f{f}", h(x)),
            Event::Renew => "renew".into(),
            Event::Partition(x) => format!("partition:{}", h(x)),
            Event::Heal(x) => format!("heal:{}", h(x)),
            Event::Reassign(x) => format!("reassign:{}", h(x)),
            Event::Lapse(x, f) => format!("lapse:{}:f{f}", h(x)),
            Event::Reap(x, f) => format!("reap:{}:f{f}", h(x)),
            Event::Effect(x, f) => format!("effect:{}:f{f}", h(x)),
            Event::Land(f) => format!("land:f{f}"),
            Event::Tick => "tick".into(),
        }
    }

    /// Who takes the step.
    pub fn actor(self) -> &'static str {
        match self {
            Event::Clock(..) | Event::Partition(_) | Event::Heal(_) | Event::Tick => "environment",
            Event::Assign(_) | Event::Renew | Event::Reassign(_) => "scheduler",
            Event::Deliver(_) | Event::Launch(..) | Event::Lapse(..) | Event::Reap(..) => "host",
            Event::Effect(..) => "attempt",
            Event::Land(_) => "receiver",
        }
    }
}

/// Something must happen before time may advance: a lapse the host has to act on, or a teardown due now.
fn urgent(c: Config, s: &State) -> bool {
    s.procs.iter().any(|p| match p.phase {
        Phase::Waiting | Phase::Running => c.host_lapse && s.lapsed(p),
        Phase::Stopping { until } => until <= s.now,
    })
}

/// The events enabled in `s`, in a fixed order.
pub fn enabled(c: Config, s: &State) -> Vec<Event> {
    let mut out = Vec::new();
    if let Some(h) = s.offset.iter().position(Option::is_none) {
        let k = c.actual_skew as i8;
        out.extend((-k..=k).map(|off| Event::Clock(h as u8, off)));
        return out;
    }
    let hosts = || 0..HOSTS as u8;
    if s.holder.is_none() {
        out.extend(
            hosts()
                .filter(|&h| !s.partitioned[h as usize])
                .map(Event::Assign),
        );
    }
    out.extend(
        hosts()
            .filter(|&h| s.pending[h as usize].is_some())
            .map(Event::Deliver),
    );
    for p in &s.procs {
        let busy = s
            .procs
            .iter()
            .any(|q| q.host == p.host && q.fence != p.fence && q.alive());
        if p.phase == Phase::Waiting && !(c.host_fences && busy) {
            out.push(Event::Launch(p.host, p.fence));
        }
    }
    if let Some(h) = s.holder {
        if !s.partitioned[h as usize] && s.now + LEASE_TTL > s.lease_sent {
            out.push(Event::Renew);
        }
        // The scheduler moves the workload only off a host it has lost contact with.
        let due = u16::from(s.now) > u16::from(s.lease_sent) + u16::from(c.policy.margin());
        if s.partitioned[h as usize] && due && s.reassigns < MAX_REASSIGNS {
            out.extend(
                hosts()
                    .filter(|&y| y != h && !s.partitioned[y as usize])
                    .map(Event::Reassign),
            );
        }
    }
    for h in hosts() {
        if s.partitioned[h as usize] {
            out.push(Event::Heal(h));
        } else if s.partitions < MAX_PARTITIONS {
            out.push(Event::Partition(h));
        }
    }
    for p in &s.procs {
        match p.phase {
            Phase::Waiting | Phase::Running if c.host_lapse && s.lapsed(p) => {
                out.push(Event::Lapse(p.host, p.fence))
            }
            Phase::Stopping { .. } => out.push(Event::Reap(p.host, p.fence)),
            _ => {}
        }
        if p.phase == Phase::Running && s.effects < MAX_EFFECTS {
            out.push(Event::Effect(p.host, p.fence));
        }
    }
    let mut landing = s.in_flight.clone();
    landing.dedup();
    out.extend(landing.into_iter().map(Event::Land));
    if s.now < MAX_TIME && !urgent(c, s) {
        out.push(Event::Tick);
    }
    out
}

fn find(s: &mut State, host: u8, fence: u8) -> &mut Proc {
    s.procs
        .iter_mut()
        .find(|p| p.host == host && p.fence == fence)
        .expect("an attempt the event names")
}

/// Apply `e` (which must be enabled) to `s`.
pub fn step(c: Config, s: &State, e: Event) -> State {
    let mut n = s.clone();
    let now = n.now;
    match e {
        Event::Clock(h, off) => n.offset[h as usize] = Some(off),
        Event::Assign(h) | Event::Reassign(h) => {
            if matches!(e, Event::Reassign(_)) {
                n.reassigns += 1;
            }
            n.fence += 1;
            n.holder = Some(h);
            n.lease_sent = now + LEASE_TTL;
            n.pending[h as usize] = Some((n.fence, n.lease_sent));
        }
        Event::Deliver(h) => {
            let (fence, lease) = n.pending[h as usize].take().expect("a start in flight");
            let expired = n.host_now(h) >= i16::from(lease);
            let superseded = c.host_fences && fence <= n.high[h as usize];
            if !expired && !superseded {
                if c.host_fences {
                    n.high[h as usize] = fence;
                    // An older attempt here is ended first; one still waiting is dropped.
                    n.procs.retain(|p| p.host != h || p.phase != Phase::Waiting);
                    for p in n.procs.iter_mut().filter(|p| p.host == h) {
                        if p.phase == Phase::Running {
                            p.phase = Phase::Stopping {
                                until: now + TEARDOWN,
                            };
                        }
                    }
                }
                n.procs.push(Proc {
                    host: h,
                    fence,
                    lease,
                    phase: Phase::Waiting,
                });
            }
        }
        Event::Launch(h, f) => find(&mut n, h, f).phase = Phase::Running,
        Event::Renew => {
            let h = n.holder.expect("a holder");
            let until = now + LEASE_TTL;
            n.lease_sent = n.lease_sent.max(until);
            let fence = n.fence;
            let live = n
                .procs
                .iter()
                .position(|p| p.host == h && p.fence == fence && p.phase == Phase::Running);
            if let Some(k) = live {
                let p = n.procs[k];
                // Refused for a lapsed lease: a lapsed lease is never revived.
                if !n.lapsed(&p) && until > p.lease {
                    n.procs[k].lease = until;
                    check::reach(&mut n, "W2-renewal-extends-a-lease");
                }
            }
        }
        Event::Partition(h) => {
            n.partitions += 1;
            n.partitioned[h as usize] = true;
            n.pending[h as usize] = None;
        }
        Event::Heal(h) => n.partitioned[h as usize] = false,
        Event::Lapse(h, f) => {
            if n.partitioned[h as usize] {
                check::reach(&mut n, "W3-partitioned-attempt-ends-on-lapse");
            }
            let p = find(&mut n, h, f);
            if p.phase == Phase::Waiting {
                n.procs.retain(|p| !(p.host == h && p.fence == f));
            } else {
                p.phase = Phase::Stopping {
                    until: now + TEARDOWN,
                };
            }
        }
        Event::Reap(h, f) => n.procs.retain(|p| !(p.host == h && p.fence == f)),
        Event::Effect(_, f) => {
            n.effects += 1;
            n.in_flight.push(f);
            n.in_flight.sort_unstable();
        }
        Event::Land(f) => {
            let k = n.in_flight.iter().position(|&x| x == f).expect("in flight");
            n.in_flight.remove(k);
            let accepted = c.receiver == Receiver::Unchecked || f == n.fence;
            if !accepted {
                check::reach(&mut n, "W4-stale-effect-refused");
            } else if f < n.fence {
                check::reach(&mut n, "E1-no-stale-effect-accepted");
            }
        }
        Event::Tick => n.now += 1,
    }
    n.procs.sort_unstable();
    check::after_step(&mut n);
    n
}
