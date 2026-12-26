//! ADR-0070 S3: the scenarios of the Sandbox campaign, and the rule that chose them. They were committed with their
//! predictions before any of them ran on the real program, so neither may change afterwards.

use chronos::differential::Prediction;
use chronos::evidence::Json;
use chronos::exploration::Space;
use chronos::network::TraceEvent;
use chronos::sandbox::daemon::{Blow, Strike};
use chronos::sandbox::outcome::outcome;
use chronos::sandbox::scenario::{run, AuthorityRun, AuthorityScenario, Fault};
use chronos::sandbox::{Command, Model, Note, Scope, Step, MAX_LEASE};
use chronos::simulation::SplitMix64;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const SPACES: &str = "docs/06-experiments/data/exp-0089/spaces";
/// Smaller forms of `outputs-capability-revoked` and `outputs-revoked`, and one thing that the review of the runs found untested.
const SMALL: [&str; 3] = [
    "small-capability-revoked-while-read",
    "small-read-on-while-the-file-is-slow",
    "small-revoked-while-another-file-is-slow",
];
const SCENARIOS: &str = "rust/differential/sandbox-authority";
const PINS: [&str; 3] = [
    "sandbox-authority-b5bd38c",
    "sandbox-authority-4ede5de",
    "sandbox-authority-169912a",
];
/// How many scenarios each space gives.
const GIVES: [(&str, usize); 10] = [
    ("sandbox-revocations", 7),
    ("sandbox-leases", 7),
    ("sandbox-fences", 7),
    ("sandbox-outputs", 7),
    ("sandbox-servers", 6),
    ("sandbox-no-faults-plain", 2),
    ("sandbox-no-faults-fenced", 2),
    ("sandbox-no-faults-leased", 2),
    ("sandbox-no-faults-capability", 2),
    ("sandbox-no-faults-with-outputs", 2),
];
const ORDER_SEED: i64 = 20_261_226;
const ORDER_KEY: i64 = 70;
/// The harness's own numbers (`SHORTLY`, `AN_ATTEMPTS`, `A_FENCED_END`): how far a fault has to keep from a step before it.
const REVOKES_OR_RENEWS: i64 = 5;
const AN_ATTEMPTS: i64 = 14;
const A_FENCED_END: i64 = 20;
/// Every event is also moved alone by that many ticks.
const MOVED: i64 = 4;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(text: &str, model: &str) -> AuthorityScenario {
    let model = Model::named(model).unwrap();
    AuthorityScenario::read_as(&Json::parse(text).unwrap(), model).unwrap()
}

fn has_server(s: &AuthorityScenario) -> bool {
    s.workload
        .iter()
        .any(|w| w.line.start().is_some_and(|s| s.mcp > 0))
}

/// `b5bd38c` has no model of MCP servers.
fn pins(text: &str) -> &'static [&'static str] {
    let server = has_server(&read(text, PINS[2]));
    &PINS[usize::from(server)..]
}

/// What a real run is compared by: the outcome and every check.
fn result(s: &AuthorityScenario, run: &AuthorityRun) -> String {
    let checks = run.report.checks.iter();
    let checks: Vec<&str> = checks.map(|c| c.status()).collect();
    let outcome = outcome(run.network.trace(), s.workload.len());
    format!("{outcome} | {}", checks.join(" "))
}

fn failing(run: &AuthorityRun) -> String {
    let failing = run.report.checks.iter().filter(|c| c.status() == "fail");
    let ids: Vec<&str> = failing.map(|c| c.id.split('-').next().unwrap()).collect();
    ids.join("+")
}

/// The scenario with every length and time `k` times as long, so that its steps are `k` times as fast.
fn faster(s: &AuthorityScenario, k: i64) -> AuthorityScenario {
    let mut s = s.clone();
    s.horizon *= k;
    for w in &mut s.workload {
        w.at *= k;
        match &mut w.line {
            Command::Start(start) => {
                start.work *= k;
                start.outputs *= k;
                start.lease = start.lease.map(|t| t * k);
            }
            Command::Revoke { ticks, .. } => *ticks = ticks.map(|t| t * k),
            Command::Renew { ttl, .. } => *ttl *= k,
            _ => {}
        }
    }
    for f in &mut s.faults {
        match f {
            Fault::Strike { strike, .. } => {
                strike.at *= k;
                if let Blow::Slow { ticks } = &mut strike.what {
                    *ticks *= k;
                }
            }
            Fault::LogDown { at, ticks, .. } | Fault::RecordsDown { at, ticks, .. } => {
                *at *= k;
                *ticks = ticks.map(|t| t * k);
            }
            _ => unreachable!("the generator places no other fault"),
        }
    }
    s
}

/// How much faster the model can be made: a lease has a longest length, and an MCP server's last 20 s a fixed one.
fn speed(s: &AuthorityScenario) -> i64 {
    if has_server(s) {
        return 1;
    }
    let leases = s.workload.iter().filter_map(|w| match &w.line {
        Command::Start(start) => start.lease,
        Command::Renew { ttl, .. } => Some(*ttl),
        _ => None,
    });
    leases.max().map_or(10, |longest| MAX_LEASE / longest)
}

fn fault_at(f: &mut Fault) -> &mut i64 {
    match f {
        Fault::Strike { strike, .. } => &mut strike.at,
        Fault::LogDown { at, .. } | Fault::RecordsDown { at, .. } => at,
        _ => unreachable!("the generator places no other fault"),
    }
}

/// The scenario with everything that happens at one tick moved, for each tick after the first and both ways.
fn moved(s: &AuthorityScenario) -> Vec<AuthorityScenario> {
    let mut s = s.clone();
    let mut ticks: BTreeSet<i64> = s.workload.iter().map(|w| w.at).collect();
    ticks.extend(s.faults.iter_mut().map(|f| *fault_at(f)));
    let mut all = Vec::new();
    for tick in ticks.into_iter().skip(1) {
        for by in [-MOVED, MOVED] {
            let mut other = s.clone();
            let times = other.workload.iter_mut().map(|w| &mut w.at);
            for at in times.chain(other.faults.iter_mut().map(fault_at)) {
                if *at == tick {
                    *at += by;
                }
            }
            all.push(other);
        }
    }
    // A fault and a command of the same tick also happen one after the other, the fault first.
    for i in 0..s.faults.len() {
        let mut other = s.clone();
        *fault_at(&mut other.faults[i]) -= MOVED;
        all.push(other);
    }
    all
}

/// Whether steps that take longer or shorter, and events a little earlier or later, leave the result as it is.
fn steady(s: &AuthorityScenario) -> bool {
    let wanted = result(s, &run(s).unwrap());
    let same = |s: &AuthorityScenario| {
        [(0, 1), (1, 3), (3, 6)].iter().all(|&(jitter, seeds)| {
            (0..seeds).all(|i| {
                let mut s = s.clone();
                (s.jitter, s.seed) = (jitter, s.seed + i);
                result(&s, &run(&s).unwrap()) == wanted
            })
        })
    };
    // As many seeds as a prediction has, and what makes a real run differ from it: another outcome, or another check that fails.
    // Whether a check had anything to look at may vary.
    let told = |s: &AuthorityScenario| {
        let run = run(s).unwrap();
        let outcome = outcome(run.network.trace(), s.workload.len());
        (outcome, failing(&run))
    };
    let first = told(s);
    let always = || {
        (1..=1000).all(|seed| {
            let mut s = s.clone();
            (s.jitter, s.seed) = (3, seed);
            told(&s) == first
        })
    };
    same(s) && same(&faster(s, speed(s))) && moved(s).iter().all(same) && always()
}

/// A step of a command, as the harness sees it: its name, whether it was done or refused, and its time.
struct Taken {
    command: u64,
    step: Step,
    done: bool,
    at: i64,
}

fn taken(run: &AuthorityRun) -> Vec<Taken> {
    let mut all = Vec::new();
    for event in run.network.trace() {
        let TraceEvent::Observed(at, _, note) = event else {
            continue;
        };
        let (command, step, done) = match note {
            Note::Row {
                command,
                row,
                written,
                ..
            } => {
                let step = match row.word() {
                    "session.start" => Step::StartRow,
                    "session.ready" => Step::ReadyRow,
                    "session.stop" => Step::StopRow,
                    "lease.renewed" => Step::RenewRow,
                    "session.revoked" | "capability.revoked" => Step::RevokeRow,
                    "launch_refused" => Step::RefuseRow,
                    // Approvals are not in these scenarios.
                    _ => continue,
                };
                (*command, step, *written)
            }
            Note::BookStored { command, stored } => (*command, Step::StoreBook, *stored),
            Note::FenceStored {
                command, stored, ..
            } => (*command, Step::ClaimFence, *stored),
            _ => continue,
        };
        all.push(Taken {
            command,
            step,
            done,
            at: (at.ticks() as i64),
        });
    }
    all
}

/// The steps with the times they would have if no step took any time, as next to none does on the real program.
fn at_once(s: &AuthorityScenario) -> Vec<Taken> {
    let mut all = taken(&run(s).unwrap());
    let k = speed(s);
    let fast = faster(s, k);
    let fast = taken(&run(&fast).unwrap());
    for t in &mut all {
        let twin = fast
            .iter()
            .find(|f| (f.command, f.step, f.done) == (t.command, t.step, t.done));
        t.at = match twin {
            Some(f) if k > 1 => (f.at - t.at) / (k - 1),
            _ => t.at - 12,
        };
    }
    all
}

fn margin(s: &AuthorityScenario, t: &Taken) -> i64 {
    let start = s.workload[t.command as usize - 1].line.start();
    match t.step {
        Step::RevokeRow | Step::RenewRow | Step::StoreBook => REVOKES_OR_RENEWS,
        Step::StopRow if start.is_some_and(|s| s.fence.is_some()) => A_FENCED_END,
        _ => AN_ATTEMPTS,
    }
}

/// What an independent review found missing here, before any run: four ways in which the model has a run that the harness cannot make
/// or cannot see.
fn can_be_shown(s: &AuthorityScenario, run: &AuthorityRun) -> bool {
    let lines = || s.workload.iter().map(|w| &w.line);
    // Only a capability that an attempt uses exists. The model takes every name for one.
    let exists = lines().all(|line| match line {
        Command::Revoke {
            scope: Scope::Capability(name),
            ..
        } => {
            let starts = lines().filter_map(|l| l.start());
            starts
                .into_iter()
                .any(|s| s.capability.as_ref() == Some(name))
        }
        _ => true,
    });
    // After a step means after it was done. The model also strikes after a refused one.
    let steps = taken(run);
    let done = run.network.trace().iter().all(|e| match e {
        TraceEvent::Observed(
            at,
            _,
            Note::Killed {
                step, after: true, ..
            },
        ) => {
            let before = |t: &&Taken| t.step == *step && t.at <= at.ticks() as i64;
            steps.iter().rfind(before).is_some_and(|t| t.done)
        }
        _ => true,
    });
    // The kill while an attempt runs is sent at its tick, so nothing else may happen then.
    let alone = s.faults.iter().all(|f| match f {
        Fault::Strike { strike, .. } if strike.step == Step::Supervise => {
            s.workload.iter().all(|w| w.at != strike.at)
        }
        _ => true,
    });
    exists && done && alone && lasts(s, run, &steps)
}

/// A lease that was extended without a row shows only in an attempt that outlives the end it had before. The harness can tell for the
/// last renewal alone.
fn lasts(s: &AuthorityScenario, run: &AuthorityRun, steps: &[Taken]) -> bool {
    let trace = || run.network.trace().iter();
    let recorded = |command: u64| {
        let row = |t: &Taken| t.command == command && t.step == Step::RenewRow && t.done;
        steps.iter().any(row)
    };
    let extended = trace().filter_map(|e| match e {
        TraceEvent::Observed(at, _, Note::Extended { command, run, .. }) => {
            Some((at.ticks() as i64, *command, *run))
        }
        _ => None,
    });
    let extended: Vec<(i64, u64, u64)> = extended.collect();
    extended.iter().all(|&(at, command, attempt)| {
        if recorded(command) {
            return true;
        }
        let ended = trace().find_map(|e| match e {
            TraceEvent::Observed(t, _, Note::Ended { run, .. }) if *run == attempt => {
                Some(t.ticks() as i64)
            }
            _ => None,
        });
        let Command::Renew { fence, .. } = s.workload[command as usize - 1].line else {
            unreachable!("only a renewal extends a lease")
        };
        // Until when its lease was, by the start and by every renewal before.
        let ends = s
            .workload
            .iter()
            .enumerate()
            .filter_map(|(i, w)| match &w.line {
                Command::Start(start) if start.fence == Some(fence) && w.at < at => {
                    start.lease.map(|l| w.at + l)
                }
                Command::Renew { fence: f, ttl } if *f == fence && recorded(i as u64 + 1) => {
                    Some(w.at + ttl)
                }
                _ => None,
            });
        // The harness can tell for one renewal without a row, and only if none comes after it.
        let own = s
            .workload
            .iter()
            .enumerate()
            .filter_map(|(i, w)| match &w.line {
                Command::Renew { fence: f, .. } if *f == fence => Some(i as u64 + 1),
                _ => None,
            });
        let own: Vec<u64> = own.collect();
        let silent = own.iter().filter(|c| !recorded(**c)).count();
        let last = silent == 1 && own.last() == Some(&command);
        last && ended.is_none_or(|t| t > ends.max().unwrap_or(0) + A_FENCED_END)
    })
}

/// Whether the harness can place every fault, each strikes or refuses something of the scenario's own, and each keeps the distance
/// that the harness asks for. This is a reading of its rules (its `Scenario` and `confirm_*`), not its code.
fn has_room(s: &AuthorityScenario) -> bool {
    let run = run(s).unwrap();
    let struck = |f: &Strike| {
        run.network.trace().iter().any(|e| match e {
            TraceEvent::Observed(at, _, Note::Killed { step, after, .. }) => {
                f.what == (Blow::Kill { after: *after })
                    && f.step == *step
                    && (at.ticks() as i64) >= f.at
            }
            TraceEvent::Observed(at, _, Note::Slowed { before, ticks, .. }) => {
                f.what == (Blow::Slow { ticks: *ticks })
                    && f.step == *before
                    && (at.ticks() as i64) >= f.at
            }
            _ => false,
        })
    };
    // The harness asks once at each step what is due there. The model asks again after a pause, so it would strike with a kill that
    // became due meanwhile, and the harness would not.
    let paused = |now: i64, at: Step| {
        run.network.trace().iter().any(|e| match e {
            TraceEvent::Observed(t, _, Note::Slowed { before, ticks, .. }) => {
                let t = t.ticks() as i64;
                *before == at && (t..=t + ticks + 1).contains(&now)
            }
            _ => false,
        })
    };
    let twice = run.network.trace().iter().any(|e| match e {
        TraceEvent::Observed(t, _, Note::Killed { step, after, .. }) => {
            !after && paused(t.ticks() as i64, *step)
        }
        _ => false,
    });
    if twice || !can_be_shown(s, &run) {
        return false;
    }
    let steps = at_once(s);
    let rows = [
        Step::StartRow,
        Step::ReadyRow,
        Step::StopRow,
        Step::RevokeRow,
        Step::RenewRow,
        Step::RefuseRow,
    ];
    s.faults.iter().all(|fault| {
        let (at, ticks, own) = match fault {
            Fault::Strike { strike, .. } => {
                if !struck(strike) {
                    return false;
                }
                let step = if strike.step == Step::Supervise {
                    Step::StopRow
                } else {
                    strike.step
                };
                let ticks = match strike.what {
                    Blow::Slow { ticks } => Some(ticks),
                    _ => None,
                };
                // Whoever waits for its row holds up the log, so nobody else may need it.
                if let (Some(ticks), true) = (ticks, rows.contains(&strike.step)) {
                    let hit = steps
                        .iter()
                        .find(|t| t.step == step && t.at >= strike.at - 1);
                    let Some(hit) = hit else { return false };
                    let held = strike.at - 1..=hit.at + ticks + AN_ATTEMPTS;
                    let other = |t: &&Taken| t.command != hit.command && held.contains(&t.at);
                    let sent = |i: usize| i as u64 + 1 != hit.command;
                    let works = s.workload.iter().enumerate();
                    let mut sent = works.filter(|(i, w)| sent(*i) && held.contains(&w.at));
                    if steps.iter().any(|t| other(&t)) || sent.next().is_some() {
                        return false;
                    }
                    if s.workload
                        .iter()
                        .any(|w| (strike.at + 1..=strike.at + ticks).contains(&w.at))
                    {
                        return false;
                    }
                }
                (strike.at, None, vec![step])
            }
            Fault::LogDown { at, ticks, .. } => (*at, *ticks, rows.to_vec()),
            Fault::RecordsDown { at, ticks, .. } => {
                (*at, *ticks, vec![Step::StoreBook, Step::ClaimFence])
            }
            _ => return false,
        };
        let own: Vec<&Taken> = steps.iter().filter(|t| own.contains(&t.step)).collect();
        let shortly_before = |t: &Taken, end: i64| (end - margin(s, t) - 1..end).contains(&t.at);
        if own.iter().any(|t| t.done && shortly_before(t, at)) {
            return false;
        }
        match fault {
            Fault::Strike { strike, .. } => {
                // No command soon after it struck.
                let hit = own.iter().find(|t| t.at >= at - 1);
                let hit = hit.map_or(at, |t| t.at);
                let room = match strike.step {
                    Step::RevokeRow | Step::RenewRow | Step::StoreBook => REVOKES_OR_RENEWS,
                    _ => A_FENCED_END,
                };
                !s.workload
                    .iter()
                    .any(|w| (hit + 2..hit + room).contains(&w.at) && w.at > at)
            }
            _ => {
                let end = at + ticks.unwrap_or(s.horizon);
                let refused = |t: &&&Taken| !t.done && (at - 1..=end).contains(&t.at);
                let mut refused = own.iter().filter(refused).peekable();
                refused.peek().is_some() && !refused.any(|t| shortly_before(t, end))
            }
        }
    })
}

/// A way to say what a run is about: its commands, and what fails at each commit.
struct Candidate {
    text: String,
    commands: String,
    schedule: String,
    class: String,
}

fn candidates(space: &Space) -> Vec<Candidate> {
    let mut points = space.points();
    let mut random = SplitMix64::stream(ORDER_SEED, &[ORDER_KEY]);
    for i in (1..points.len()).rev() {
        points.swap(i, random.next_bounded(i as i64 + 1).unwrap() as usize);
    }
    let one = |point: &chronos::exploration::Point| {
        let text = space.scenario(point).ok()?;
        let models = pins(&text);
        let runs = models
            .iter()
            .map(|m| failing(&run(&read(&text, m)).unwrap()));
        let class: Vec<String> = runs.collect();
        Some(Candidate {
            commands: space.labels(point).join(" "),
            schedule: space.schedule(point).unwrap_or("none".into()),
            class: class.join(" / "),
            text,
        })
    };
    points.iter().filter_map(one).collect()
}

fn fits(text: &str) -> bool {
    pins(text)
        .iter()
        .map(|m| read(text, m))
        .all(|s| has_room(&s) && steady(&s))
}

/// The rule: in a drawn order, the first fitting run of each class, a class with fewer runs first; then more in that order, commands
/// not used yet first. A run without its fault is left to the group without faults.
fn choose(name: &str, gives: usize) -> Vec<Candidate> {
    let text = std::fs::read_to_string(root().join(format!("{SPACES}/{name}.json"))).unwrap();
    let space = Space::parse(&text).unwrap();
    let mut all = candidates(&space);
    all.retain(|c| space.generate.is_none() || c.schedule != "none");
    let mut sizes: BTreeMap<String, usize> = BTreeMap::new();
    for c in &all {
        *sizes.entry(c.class.clone()).or_default() += 1;
    }
    let mut chosen: Vec<Candidate> = Vec::new();
    let mut classes: Vec<(&String, &usize)> = sizes.iter().collect();
    classes.sort_by_key(|(class, size)| (**size, (*class).clone()));
    for (class, size) in &classes {
        let found = all.iter().position(|c| c.class == **class && fits(&c.text));
        println!(
            "{name}: {size} runs fail {class:?}{}",
            if found.is_some() { "" } else { ", none fits" }
        );
        if let (Some(i), true) = (found, chosen.len() < gives) {
            chosen.push(all.remove(i));
        }
    }
    for fresh in [true, false] {
        let mut i = 0;
        while i < all.len() && chosen.len() < gives {
            let used = chosen.iter().any(|c| c.commands == all[i].commands);
            if used != fresh && fits(&all[i].text) {
                chosen.push(all.remove(i));
            } else {
                i += 1;
            }
        }
    }
    chosen
}

/// Two results that EXP-0079 predicted and nobody tried: its file, a name here, and what is said of it. The second had two
/// ticks between its steps, too few for a real run, so its times are set again. The others of that record need a fault that
/// the harness cannot place.
const EARLIER: [(&str, &str, &str); 2] = [
    (
        "untried-capability-not-stored",
        "capability-not-stored",
        "From EXP-0079: a capability's revocation cannot be stored.",
    ),
    (
        "untried-revoked-between-row-and-file",
        "ends-between-row-and-file",
        "From EXP-0079, with more time between the steps: the attempt ends between the row of its revocation and the file.",
    ),
];

fn spaced(name: &str, text: String) -> String {
    if name != "ends-between-row-and-file" {
        return text;
    }
    let changes = [
        ("{\"at\": 1,", "{\"at\": 5,"),
        ("\"work\": 30", "\"work\": 45"),
        ("\"at\": 33", "\"at\": 25"),
        ("\"ticks\": 20", "\"ticks\": 50"),
    ];
    changes.iter().fold(text, |text, (from, to)| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    })
}

/// The trial in which a check failed on the real program before this campaign, or `new`.
fn known(s: &AuthorityScenario, pin: &str, check: &str) -> &'static str {
    let mut revoked = s.workload.iter().filter_map(|w| match &w.line {
        Command::Revoke { scope, .. } => Some(scope),
        _ => None,
    });
    match (pin, check) {
        // T1, T2 and T6 revoked an attempt or its workload. A capability has code of its own.
        ("b5bd38c", "b2") if revoked.all(|r| matches!(r, Scope::Capability(_))) => "new",
        ("b5bd38c", "b1") => "T6",
        ("b5bd38c", "b2") => "T1, T2 or T6",
        ("b5bd38c", "b3" | "b4" | "b7") => "T3",
        ("b5bd38c", "b8") => "T4",
        ("4ede5de", "b18") => "T20",
        // T20's cause, but only the model has shown it for outputs.
        ("4ede5de", "b22") => "new",
        ("4ede5de", "b20") => "T19 or T20",
        (_, "b10") => "T5",
        _ => panic!("{check} never failed at {pin} on the real program"),
    }
}

/// What a scenario says of itself: that it was not tried, and which of its failures were seen before in another one.
fn description(text: &str, made: &str) -> String {
    let mut fails = Vec::new();
    for model in pins(text) {
        let pin = model.rsplit('-').next().unwrap();
        let scenario = read(text, model);
        let class = failing(&run(&scenario).unwrap());
        let checks = class.split('+').filter(|c| !c.is_empty());
        let checks: Vec<String> = checks
            .map(|c| format!("{c} ({})", known(&scenario, pin, c)))
            .collect();
        fails.push(match checks.is_empty() {
            true => format!("none at {pin}"),
            false => format!("{} at {pin}", checks.join(", ")),
        });
    }
    let without = if has_server(&read(text, PINS[2])) {
        " Not for b5bd38c, whose model has no servers."
    } else {
        ""
    };
    format!(
        "Not tried. {made} Checks predicted to fail, and the trial that showed such a failure before, or new: {}.{without}",
        fails.join("; ")
    )
}

/// The file of a scenario: small delays, one command or fault in each line.
fn file(text: &str, name: &str, made: &str) -> String {
    let json = Json::parse(text).unwrap();
    let list = |key: &str| {
        let items = json.get(key).and_then(Json::as_array).unwrap_or_default();
        let lines: Vec<String> = items
            .iter()
            .map(|i| format!("    {}", i.compact()))
            .collect();
        match lines.is_empty() {
            true => "[]".to_string(),
            false => format!("[\n{}\n  ]", lines.join(",\n")),
        }
    };
    format!(
        "{{\n  \"schema\": \"chronos-scenario/1\",\n  \"name\": \"{name}\",\n  \"model\": \"{}\",\n  \"scenario\": \"{name}\",\n  \"seed\": 1,\n  \"conditions\": {{\"jitter\": 3, \"loss\": 0}},\n  \"cluster\": {{\"hosts\": 1}},\n  \"horizon\": {},\n  \"workload\": {},\n  \"faults\": {},\n  \"description\": {}\n}}\n",
        PINS[2],
        json.get("horizon").unwrap().compact(),
        list("workload"),
        list("faults"),
        Json::str(description(text, made)).compact(),
    )
}

/// Every scenario of the campaign, by name.
fn scenarios() -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    let chosen: Vec<(&str, Vec<Candidate>)> = std::thread::scope(|scope| {
        let threads = GIVES.map(|(name, gives)| scope.spawn(move || (name, choose(name, gives))));
        threads.map(|t| t.join().unwrap()).into()
    });
    for (space, chosen) in chosen {
        for c in chosen {
            let group = space.trim_start_matches("sandbox-");
            let mut name = format!("{group}-{}", c.commands);
            if all.contains_key(&name) {
                let free = |n: &i32| !all.contains_key(&format!("{name}-{n}"));
                name = format!("{name}-{}", (2..).find(free).unwrap());
            }
            let made = format!(
                "Generated from the space {space}: {}, events {}.",
                c.commands, c.schedule
            );
            all.insert(name.clone(), file(&c.text, &name, &made));
        }
    }
    for (from, name, made) in EARLIER {
        let path = root().join(format!("rust/scenarios/sandbox/{from}.json"));
        let text = spaced(name, std::fs::read_to_string(path).unwrap());
        assert!(fits(&text), "{name}");
        all.insert(name.into(), file(&text, name, made));
    }
    all
}

#[test]
fn the_scenarios_are_what_the_rule_gives() {
    let given = scenarios();
    let files = std::fs::read_dir(root().join(SCENARIOS)).unwrap();
    let files: BTreeSet<String> = files
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let names: BTreeSet<String> = given.keys().map(|n| format!("{n}.json")).collect();
    assert_eq!(files, names);
    for (name, text) in given {
        let committed =
            std::fs::read_to_string(root().join(format!("{SCENARIOS}/{name}.json"))).unwrap();
        assert!(committed == text, "{name} is not what the rule gives");
    }
}

/// Wrote the committed files, once. It never replaces one.
#[test]
#[ignore = "writes the scenario files"]
fn write_the_scenarios() {
    std::fs::create_dir_all(root().join(SCENARIOS)).unwrap();
    for (name, text) in scenarios() {
        let path = root().join(format!("{SCENARIOS}/{name}.json"));
        assert!(!path.exists(), "{name} is there already");
        std::fs::write(path, text).unwrap();
    }
}

const PREDICTIONS: &str = "docs/06-experiments/data/exp-0089/predictions";

fn committed(model: &str) -> Vec<(String, String)> {
    let pin = model.rsplit('-').next().unwrap();
    let folder = root().join(format!("{PREDICTIONS}/{pin}"));
    let files = std::fs::read_dir(&folder).unwrap();
    let names = files.map(|e| e.unwrap().file_name().into_string().unwrap());
    let end = "-prediction.json";
    let names = names.filter_map(|n| n.strip_suffix(end).map(String::from));
    let read = |n: String| {
        let text = std::fs::read_to_string(folder.join(format!("{n}{end}"))).unwrap();
        (n, text)
    };
    let mut all: Vec<(String, String)> = names.map(read).collect();
    all.sort();
    all
}

fn chronos(args: &[&str]) -> std::process::Output {
    let mut program = std::process::Command::new(env!("CARGO_BIN_EXE_chronos"));
    program.args(args).current_dir(root()).output().unwrap()
}

/// They were committed before any run of these scenarios on the real program, so a change here would move a prediction after the
/// fact: a new model name is needed instead.
#[test]
fn the_132_committed_predictions() {
    std::thread::scope(|scope| {
        for (model, count) in PINS.into_iter().zip([40, 46, 46]) {
            scope.spawn(move || {
                let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(model);
                std::fs::create_dir_all(&out).unwrap();
                let all = committed(model);
                assert_eq!(all.len(), count, "{model}");
                for (name, committed) in all {
                    let scenario = format!("{SCENARIOS}/{name}.json");
                    let model = format!("model={model}");
                    let run = chronos(&[
                        "predict",
                        &scenario,
                        out.to_str().unwrap(),
                        "runs=1000",
                        &model,
                    ]);
                    assert!(run.status.success(), "{name}: {run:?}");
                    let now = out.join(format!("{name}-prediction.json"));
                    let now = std::fs::read_to_string(now).unwrap();
                    assert!(committed == now, "{model} {name} is not what was committed");
                }
            });
        }
    });
}

/// One result each, whatever the small delays, and every fault strikes. The description says which checks fail and where.
#[test]
fn a_prediction_has_one_result_and_its_scenario_says_what_was_known() {
    let mut new = Vec::new();
    for model in PINS {
        let pin = model.rsplit('-').next().unwrap();
        for (name, text) in committed(model) {
            let p = Prediction::parse(&text).unwrap();
            assert_eq!(p.outcomes.len(), 1, "{model} {name}");
            let missed = p.measurements.iter().find(|m| m.0 == "faults_not_struck");
            assert_eq!(missed.map(|m| (m.1, m.2)), Some((0, 0)), "{model} {name}");
            let scenario = root().join(format!("{SCENARIOS}/{name}.json"));
            let scenario = std::fs::read_to_string(scenario).unwrap();
            let mut fails = Vec::new();
            for property in &p.properties {
                assert_ne!(property.predicted(), "varies", "{model} {name}");
                if property.predicted() == "fails" {
                    let id = property.id.split('-').next().unwrap();
                    let trial = known(&read(&scenario, model), pin, id);
                    if trial == "new" {
                        new.push(format!("{name} {pin} {id}"));
                    }
                    fails.push(format!("{id} ({trial})"));
                }
            }
            if fails.is_empty() {
                fails.push("none".into());
            }
            assert!(
                scenario.contains("\"description\": \"Not tried. "),
                "{name}"
            );
            let said = format!("{} at {pin}", fails.join(", "));
            assert!(scenario.contains(&said), "{name} does not say {said}");
        }
    }
    // Written by hand from the records of the trials, so that `known` does not only agree with itself.
    let by_hand = [
        "capability-not-stored b5bd38c b2",
        "outputs-capability-revoked b5bd38c b2",
        "outputs-revoked 4ede5de b22",
    ];
    assert_eq!(new, by_hand);
}

/// The scenarios that an independent review showed to be unfit are refused, each by the rule made for it.
#[test]
fn what_the_harness_cannot_show_is_refused() {
    let dir = root().join("docs/06-experiments/data/exp-0089/withdrawn");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let shown = |model: &&str| {
            let s = read(&text, model);
            can_be_shown(&s, &run(&s).unwrap())
        };
        let refused: Vec<&str> = PINS.into_iter().filter(|m| !shown(m)).collect();
        match path.file_stem().unwrap().to_str().unwrap() {
            // The lease was extended without a row at this commit only.
            "leases-renewed-twice" => assert_eq!(refused, [PINS[0]]),
            name => assert_eq!(refused, PINS, "{name}"),
        }
        assert!(!fits(&text), "{path:?}");
        seen += 1;
    }
    assert_eq!(seen, 9);

    // A second renewal without a row hides whether the first extended the lease.
    let text = root().join(format!("{SCENARIOS}/leases-renewed.json"));
    let text = std::fs::read_to_string(text).unwrap();
    let one = "{\"at\":65,\"node\":\"n1\",\"renew\":{\"fence\":1,\"ttl\":80}}";
    let two = text.replace(one, &format!("{one},{}", one.replace(":65", ":72")));
    assert_ne!(two, text);
    for (text, expected) in [(text, true), (two, false)] {
        let s = read(&text, PINS[0]);
        assert_eq!(can_be_shown(&s, &run(&s).unwrap()), expected);
    }
}

/// Each campaign file is read, with every scenario and prediction it names, and has no run yet to compare.
#[test]
fn the_three_campaigns_are_whole() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sandbox-campaigns");
    let nothing = out.join("nothing");
    std::fs::create_dir_all(nothing.join("linux/observations")).unwrap();
    for (model, runs) in PINS.into_iter().zip([400, 460, 460]) {
        let file = format!("rust/campaigns/{model}.json");
        let folder = out.join(model);
        let run = chronos(&[
            "campaign",
            &file,
            nothing.to_str().unwrap(),
            folder.to_str().unwrap(),
        ]);
        let said = String::from_utf8(run.stdout).unwrap();
        let wanted = format!("incomplete: 0 of {runs} runs compared, {runs} gaps, 0 discrepancies");
        assert!(said.contains(&wanted), "{model}: {said}");
        let text = std::fs::read_to_string(root().join(file)).unwrap();
        for (name, _) in committed(model) {
            assert!(
                text.contains(&format!("\"name\": \"{name}\"")),
                "{model} {name}"
            );
        }
    }
}

/// The runs of 2026-12-26 on the real program (EXP-0090), compared again with the predictions that were made before them. This holds
/// only as long as nobody changes a prediction, a scenario, a campaign file or a run.
#[test]
fn the_runs_agree_with_the_predictions() {
    let data = "docs/06-experiments/data/exp-0090";
    for (model, runs) in PINS.into_iter().zip([400, 460, 460]) {
        let pin = model.rsplit('-').next().unwrap();
        let file = format!("rust/campaigns/{model}.json");
        let observations = format!("{data}/observations/{pin}");
        let out = std::env::temp_dir().join(format!("chronos-{model}-{}", std::process::id()));
        let done = chronos(&["campaign", &file, &observations, out.to_str().unwrap()]);
        let said = String::from_utf8(done.stdout).unwrap();
        assert!(done.status.success(), "{model}: {said}");
        let all = format!("agrees: {runs} of {runs} runs compared, 0 gaps, 0 discrepancies");
        assert_eq!(said.lines().last(), Some(&*all));
        let name = format!("{model}-campaign.json");
        let made = std::fs::read_to_string(out.join(name)).unwrap();
        let kept = root().join(format!("{data}/results/{pin}.json"));
        assert_eq!(made, std::fs::read_to_string(kept).unwrap(), "{model}");
        std::fs::remove_dir_all(out).unwrap();
    }
}

/// Two failures that the campaign saw, without what they do not need, and one gap. They are ruled by the same distances (EXP-0091).
#[test]
fn the_small_counterexamples_fit_the_harness() {
    for name in SMALL {
        let file = format!("rust/differential/sandbox-authority-small/{name}.json");
        let text = std::fs::read_to_string(root().join(file)).unwrap();
        for model in PINS {
            let s = read(&text, model);
            assert!(has_room(&s), "{name} {model}");
            // Whether a check had anything to look at may vary here, but no outcome and no failing check.
            let told = |s: &AuthorityScenario| {
                let run = run(s).unwrap();
                let outcome = outcome(run.network.trace(), s.workload.len());
                (outcome, failing(&run))
            };
            let first = told(&s);
            let quick = faster(&s, speed(&s));
            for mut other in moved(&s).into_iter().chain([quick, s]) {
                for (jitter, seeds) in [(0, 1), (1, 100), (3, 1000)] {
                    for seed in 1..=seeds {
                        (other.jitter, other.seed) = (jitter, seed);
                        assert_eq!(told(&other), first, "{name} {model} {other:?}");
                    }
                }
            }
        }
    }
}

/// The runs of the small scenarios, compared again (EXP-0091).
#[test]
fn the_small_runs_agree_with_their_predictions() {
    let data = root().join("docs/06-experiments/data/exp-0091");
    let out = std::env::temp_dir().join(format!("chronos-small-{}", std::process::id()));
    for pin in PINS.map(|model| model.rsplit('-').next().unwrap()) {
        for name in SMALL {
            let prediction = data.join(format!("predictions/{pin}/{name}-prediction.json"));
            // In the order in which they were compared.
            let mut runs: Vec<_> = (1..=10).map(|i| format!("run-{i}.json")).collect();
            runs.sort();
            let runs = runs.iter().map(|run| {
                let file = data.join(format!("observations-{pin}/{name}/{run}"));
                file.to_str().unwrap().to_string()
            });
            let mut args = vec!["compare".to_string(), prediction.to_str().unwrap().into()];
            args.extend(runs);
            args.push(out.to_str().unwrap().into());
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let done = chronos(&args);
            let said = String::from_utf8_lossy(&done.stdout).to_string();
            assert!(done.status.success(), "{name} {pin}: {said}");
            let file = format!("{name}-differential.json");
            let made = std::fs::read_to_string(out.join(&file)).unwrap();
            let kept = data.join(format!("differentials/container/{pin}/{file}"));
            assert_eq!(made, std::fs::read_to_string(kept).unwrap(), "{name} {pin}");
        }
    }
    std::fs::remove_dir_all(out).unwrap();
}
