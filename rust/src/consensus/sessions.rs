//! The client sessions of one server's state machine, as Java's `Sessions` keeps them (ADR-0016, ADR-0022,
//! ADR-0023; Ongaro 2014, §6.3): for each client, the sequence numbers it has executed, and the floor its requests
//! have acknowledged, if any. Every number below the floor counts as executed, so the session forgets those.
//! Volatile like the rest of the state machine: rebuilt from the snapshot and the log.
//!
//! A client may also register: its session is named by the index of its registration entry, keeps the same numbers
//! and floor, and its last activity, the time of the latest entry applied in it. A registered session can expire;
//! an implicit one, keyed by the client's node, never does. A request in a registered session this server has no
//! record of does not run. Each registered session also keeps the number its registration carried and the index of
//! its latest entry (ADR-0030), so that a copy of its registration opens nothing, and a registration that would open
//! one beyond a bound first evicts the least recently used.

use super::snapshot::{RegisteredSession, Snapshot};
use super::values::RequestId;
use crate::core::NodeId;
use crate::error::{state, Result};
use std::collections::{BTreeMap, BTreeSet};

/// What the state machine does with an applied request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Runs: its session has no record of it.
    Runs,
    /// Ignored: its session executed it already, or it lies below the session's floor.
    Duplicate,
    /// Not run: no record of its registered session (never opened, or expired).
    Expired,
}

/// One session's executed numbers and floor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Numbers {
    executed: BTreeSet<i64>,
    floor: i64,
}

impl Numbers {
    /// Whether the request runs: not below the floor nor already executed. Then the floor rises to the one the
    /// request carried, and smaller numbers are forgotten.
    fn execute(&mut self, request: RequestId) -> bool {
        let runs = request.sequence() >= self.floor && self.executed.insert(request.sequence());
        if request.floor() > self.floor {
            self.floor = request.floor();
            let floor = self.floor;
            self.executed.retain(|number| *number >= floor);
        }
        runs
    }
}

/// A registered session: whose it is, the number its registration carried, its numbers, and the time and index of
/// its latest applied entry.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Registered {
    client: NodeId,
    registration: i64,
    numbers: Numbers,
    last_active: i64,
    last_index: i64,
}

impl Registered {
    fn touch(&mut self, time: i64, index: i64) {
        self.last_active = time;
        self.last_index = index;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sessions {
    implicit: BTreeMap<NodeId, Numbers>,
    registered: BTreeMap<i64, Registered>,
}

impl Sessions {
    /// Records the request of an applied entry at `index`, of time `time`: in its implicit session, which every
    /// client has; or in its registered session, if this server has a record of it for that client, which then was
    /// active at `time` and `index`, a duplicate included.
    pub fn execute(&mut self, request: RequestId, time: i64, index: i64) -> Verdict {
        if request.session() == 0 {
            let numbers = self.implicit.entry(request.client()).or_default();
            return if numbers.execute(request) {
                Verdict::Runs
            } else {
                Verdict::Duplicate
            };
        }
        match self.registered.get_mut(&request.session()) {
            Some(session) if session.client == request.client() => {
                session.touch(time, index);
                if session.numbers.execute(request) {
                    Verdict::Runs
                } else {
                    Verdict::Duplicate
                }
            }
            _ => Verdict::Expired,
        }
    }

    /// Applies the registration entry at `index`, of time `time`, and names the session it uses with the sessions it
    /// evicted, by client (ADR-0030). If an open session of the same client was opened by a registration with the
    /// same number, this is a copy of it: it opens nothing and is activity in that session. Otherwise, while `bound`
    /// sessions or more are open (0 sets no bound), the least recently used is evicted, the open session whose latest
    /// entry has the lowest index, and then the registration opens session `index`.
    pub fn register(
        &mut self,
        index: i64,
        registration: RequestId,
        time: i64,
        bound: i32,
    ) -> Result<(i64, BTreeMap<i64, NodeId>)> {
        let mut evicted = BTreeMap::new();
        for (id, session) in self.registered.iter_mut() {
            if session.client == registration.client()
                && session.registration == registration.sequence()
            {
                session.touch(time, index);
                return Ok((*id, evicted));
            }
        }
        while bound > 0 && self.registered.len() >= bound as usize {
            let mut least_recent = *self.registered.keys().next().expect("a bound above 0");
            for (id, session) in &self.registered {
                if session.last_index < self.registered[&least_recent].last_index {
                    least_recent = *id;
                }
            }
            let gone = self
                .registered
                .remove(&least_recent)
                .expect("an open session");
            evicted.insert(least_recent, gone.client);
        }
        self.open(index, registration, time)?;
        Ok((index, evicted))
    }

    /// Opens session `session`, the index of `registration`'s entry, of time `time`; that entry is its latest.
    fn open(&mut self, session: i64, registration: RequestId, time: i64) -> Result<()> {
        if self.registered.contains_key(&session) {
            return state(format!("Session {session} is already open"));
        }
        self.registered.insert(
            session,
            Registered {
                client: registration.client(),
                registration: registration.sequence(),
                numbers: Numbers::default(),
                last_active: time,
                last_index: session,
            },
        );
        Ok(())
    }

    /// ADR-0023: before applying an entry of time `time`, forgets every registered session last active before
    /// `time - timeout`, and returns them with their clients in session order. A timeout of 0 never expires one.
    pub fn expire(&mut self, time: i64, timeout: i64) -> BTreeMap<i64, NodeId> {
        let mut expired = BTreeMap::new();
        if timeout == 0 {
            return expired;
        }
        for (id, session) in &self.registered {
            if session.last_active < time - timeout {
                expired.insert(*id, session.client);
            }
        }
        for id in expired.keys() {
            self.registered.remove(id);
        }
        expired
    }

    /// ADR-0028: whether this state machine has a record of `request`: it ran, or its number lies below its
    /// session's floor. A request in a registered session this server has no record of, or one of another client,
    /// has none.
    pub fn done(&self, request: RequestId) -> bool {
        let numbers = if request.session() == 0 {
            self.implicit.get(&request.client())
        } else {
            self.registered
                .get(&request.session())
                .filter(|session| session.client == request.client())
                .map(|session| &session.numbers)
        };
        numbers.is_some_and(|numbers| {
            request.sequence() < numbers.floor || numbers.executed.contains(&request.sequence())
        })
    }
    /// Each client's executed numbers at or above its floor in its implicit session, as a snapshot keeps them.
    pub fn executed(&self) -> BTreeMap<NodeId, BTreeSet<i64>> {
        self.implicit
            .iter()
            .map(|(client, numbers)| (*client, numbers.executed.clone()))
            .collect()
    }

    /// The floor of each implicit session that has one.
    pub fn floors(&self) -> BTreeMap<NodeId, i64> {
        self.implicit
            .iter()
            .filter(|(_, numbers)| numbers.floor > 0)
            .map(|(client, numbers)| (*client, numbers.floor))
            .collect()
    }

    /// The registered sessions open now, by identifier, as a snapshot keeps them.
    pub fn registered(&self) -> Result<BTreeMap<i64, RegisteredSession>> {
        self.registered
            .iter()
            .map(|(id, session)| {
                Ok((
                    *id,
                    RegisteredSession::new(
                        session.client,
                        session.registration,
                        session.numbers.executed.clone(),
                        session.numbers.floor,
                        session.last_active,
                        session.last_index,
                    )?,
                ))
            })
            .collect()
    }

    /// How many registered sessions are open.
    pub fn live(&self) -> usize {
        self.registered.len()
    }

    /// The most numbers one session keeps, implicit or registered; 0 without sessions.
    pub fn largest(&self) -> usize {
        let implicit = self.implicit.values().map(|numbers| numbers.executed.len());
        let registered = self
            .registered
            .values()
            .map(|session| session.numbers.executed.len());
        implicit.chain(registered).max().unwrap_or(0)
    }

    /// No sessions, as at the start of the log.
    pub fn clear(&mut self) {
        self.implicit.clear();
        self.registered.clear();
    }

    /// The sessions a snapshot kept.
    pub fn load(&mut self, snapshot: &Snapshot) {
        self.clear();
        for (client, numbers) in snapshot.sessions() {
            self.implicit
                .entry(*client)
                .or_default()
                .executed
                .extend(numbers);
        }
        for (client, floor) in snapshot.floors() {
            self.implicit.entry(*client).or_default().floor = *floor;
        }
        for (id, kept) in snapshot.registered() {
            self.registered.insert(
                *id,
                Registered {
                    client: kept.client(),
                    registration: kept.registration(),
                    numbers: Numbers {
                        executed: kept.executed().clone(),
                        floor: kept.floor(),
                    },
                    last_active: kept.last_active(),
                    last_index: kept.last_index(),
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(number: u32) -> NodeId {
        NodeId::of(number)
    }

    fn request(client: u32, sequence: i64, session: i64) -> RequestId {
        RequestId::in_session(n(client), sequence, 0, session).unwrap()
    }

    fn registration(client: u32, sequence: i64) -> RequestId {
        RequestId::new(n(client), sequence).unwrap()
    }

    #[test]
    fn an_implicit_session_runs_each_number_once_and_never_expires() {
        let mut sessions = Sessions::default();
        assert_eq!(Verdict::Runs, sessions.execute(request(7, 1, 0), 10, 2));
        assert_eq!(
            Verdict::Duplicate,
            sessions.execute(request(7, 1, 0), 11, 3)
        );
        assert!(sessions.expire(1_000, 5).is_empty());
        assert_eq!(0, sessions.live());
        assert_eq!(1, sessions.largest());
    }

    #[test]
    fn a_registration_opens_the_session_its_index_names() {
        let mut sessions = Sessions::default();
        assert_eq!(
            4,
            sessions.register(4, registration(7, 1), 30, 0).unwrap().0
        );
        assert_eq!(1, sessions.live());
        assert_eq!(Verdict::Runs, sessions.execute(request(7, 2, 4), 35, 5));
        assert_eq!(
            Verdict::Duplicate,
            sessions.execute(request(7, 2, 4), 36, 6)
        );
        let kept = sessions.registered().unwrap();
        assert_eq!("n7#1:2@36 last=6", kept[&4].to_string());
    }

    #[test]
    fn a_request_in_an_unknown_or_foreign_session_does_not_run() {
        let mut sessions = Sessions::default();
        assert_eq!(Verdict::Expired, sessions.execute(request(7, 1, 4), 10, 5));
        sessions.register(4, registration(8, 1), 10, 0).unwrap();
        assert_eq!(Verdict::Expired, sessions.execute(request(7, 1, 4), 10, 5));
    }

    #[test]
    fn a_copy_of_a_registration_opens_nothing() {
        let mut sessions = Sessions::default();
        sessions.register(4, registration(7, 1), 30, 0).unwrap();
        assert_eq!(
            4,
            sessions.register(9, registration(7, 1), 50, 0).unwrap().0
        );
        assert_eq!(1, sessions.live());
        assert_eq!(
            9,
            sessions.register(9, registration(7, 2), 50, 0).unwrap().0
        );
        assert!(sessions.register(9, registration(8, 1), 50, 0).is_err());
    }

    #[test]
    fn sessions_last_active_before_time_minus_timeout_expire() {
        let mut sessions = Sessions::default();
        sessions.register(2, registration(6, 1), 40, 0).unwrap();
        sessions.register(3, registration(7, 1), 40, 0).unwrap();
        sessions.execute(request(6, 2, 2), 61, 4);
        // At 100 with a timeout of 60 nothing is older than 40.
        assert!(sessions.expire(100, 60).is_empty());
        let expired = sessions.expire(101, 60);
        assert_eq!(vec![(3, n(7))], expired.into_iter().collect::<Vec<_>>());
        assert_eq!(1, sessions.live());
        assert!(sessions.expire(10_000, 0).is_empty());
        assert_eq!(Verdict::Expired, sessions.execute(request(7, 2, 3), 102, 5));
    }

    #[test]
    fn a_snapshot_keeps_registered_sessions() {
        let mut sessions = Sessions::default();
        sessions.register(2, registration(6, 1), 40, 0).unwrap();
        sessions.execute(request(6, 3, 2), 45, 3);
        sessions.execute(request(9, 1, 0), 46, 4);
        let snapshot = Snapshot::new(4, 1, BTreeMap::new(), sessions.executed(), 4, None, 46)
            .unwrap()
            .with_floors(sessions.floors())
            .unwrap()
            .with_registered(sessions.registered().unwrap())
            .unwrap();
        let mut loaded = Sessions::default();
        loaded.load(&snapshot);
        assert_eq!(sessions, loaded);
    }
}
