//! A `chronos-scenario/1` file for the Sandbox model (ADR-0070): its values, checked and with their defaults; the hosts
//! it builds; and the run's trace, checks, and report. File I/O stays in `app`.

use super::check;
use super::daemon::{Blow, Host, Scheduler, Setup, Strike};
use super::{Body, Command, Model, Repair, SandboxAuthority, Scope, Start, Step, MAX_LEASE};
use crate::core::{NodeId, SimTime};
use crate::digest::sha256;
use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::network::{trace_format, NetworkConditions, NodeBehavior, SimulatedNetwork, Topology};
use crate::scenario::fields::{at_of, int, only_keys, ranged, text};
use crate::scenario::report::{InvariantReport, ModelExtra};
use crate::scenario::SCHEMA;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

const KEYS: [&str; 11] = [
    "schema",
    "name",
    "model",
    "scenario",
    "seed",
    "conditions",
    "cluster",
    "horizon",
    "workload",
    "faults",
    "description",
];
pub const DEFAULT_HORIZON: i64 = 1000;
pub const DEFAULT_HOSTS: i64 = 1;
/// The scheduler's margin for clock skew and teardown before it hands over.
pub const DEFAULT_MARGIN: i64 = 20;
/// ADR-0070: a second host only for leases.
const MAX_HOSTS: i64 = 2;
const MAX_HORIZON: i64 = 100_000;
const MAX_JITTER: i64 = 1000;
/// ADR-0070: up to three attempts.
const MAX_STARTS: usize = 3;
const EVENT_BUDGET: i64 = 5_000_000;

pub const LIMITATIONS: [&str; 8] = [
    "One finite seeded run of a simulation: evidence about this run, not a proof for all runs.",
    "The model is a reading of Sandbox's source at one commit, not its code; a failure here is a reason to read and test the real code, not a finding about it.",
    "A tick is one step. Leases and work are given in ticks only to place their ends among the steps; they are no lengths of time, and nothing here says how likely an order is.",
    "Whether anything can leave the sandbox, the network proxy, credentials and cryptography are not modeled. No run says anything about them.",
    "Whether a policy allows a request is an input. The model knows only which policy version was asked for, checked and used.",
    "A record file is replaced whole or not at all, and it can always be read. Losing power, a changed audit log and a caller that dies are not modeled.",
    "A request's own deadline is not modeled, and a fence is held longer than any run, as its 7 days are.",
    "A not_exercised check had nothing to examine in this run; it is not a pass. A hypothesis is reported but does not decide the verdict.",
];

/// What takes the place of the sixth and seventh limit since `4ede5de`, and what comes with them.
const LIMITATIONS_4EDE5DE: [&str; 8] = [
    "A record file is replaced whole or not at all, and it can always be read. Losing power and a changed audit log are not modeled.",
    "A request's own deadline and its time limit are not modeled, and a fence is held longer than any run, as its 7 days are.",
    "A daemon that is told to stop is not modeled. In the source it ends its sessions, and one it gives up on gets no row for its end.",
    "Killing always works at once. A process that does not go, and the waits for it, are not modeled.",
    "A host has one daemon, which starts when a command needs it. Two daemons and the wait for an old one's lock are not modeled.",
    "An attempt has at most one MCP server with one call. Its rows are not modeled, only that it does not start while the log is down. Nor is its handshake, or that a server's own session can be revoked.",
    "Revoking by a session's id, capabilities derived from others, a caller that ends its session or sends it a signal, and a command that fails by itself are not modeled.",
    "What a dead daemon left is judged by its lease, its result and the next start alone. That its MCP server, its outputs or its missing row are left to the next daemon is not reported.",
];

/// What takes the place of the third of those since `169912a`, and what comes with it.
const LIMITATIONS_169912A: [&str; 6] = [
    "A daemon that is told to stop is not modeled: neither how it ends its sessions, nor the row that a late end still gets, nor the file with its process id.",
    "Asking whether an attempt is over and launching it, or its MCP server, are one step. In the source something can come between them: what is launched then ends with the first look after its launch, however long that takes.",
    "A revocation reads its file before its row, and that reading takes no time here. In the source a disk that does not answer holds up every other revocation meanwhile.",
    "What was revoked or stopped before an attempt's first row is held against the attempt only if the trace shows that it must count. A revocation that ran out by then, and one that could not be recorded, are passed over.",
    "A revocation is noted for what runs once, right after its row. The source notes it a second time after the file, which can end an attempt that was requested just before the revocation ran out and admitted just after.",
    "The fleet's list of revocations, tenants and managed governance are not modeled, nor what a start asks of them.",
];

/// What takes the place of the fifth of those since `5cf2305`.
const LIMITATIONS_5CF2305: [&str; 2] = [
    "An attempt begins to watch once. In the source its connection and the thread that ends sessions each begin to, one right after the other.",
    "That nobody is ended for a revocation that had run out at their admission is judged by how the attempt ended. If only its MCP server were ended for one, or its end were recorded as stopped, that would not be reported.",
];

pub fn limitations(model: Model) -> Vec<&'static str> {
    let mut all = LIMITATIONS.to_vec();
    if model.has_company() {
        all.splice(5..7, LIMITATIONS_4EDE5DE);
    }
    if model.counts_by_terms() {
        all.splice(7..8, LIMITATIONS_169912A);
    }
    if model.has_step(Step::Watch) {
        all.splice(11..12, LIMITATIONS_5CF2305);
    }
    all
}

/// A command and the host it is sent to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub at: i64,
    pub node: NodeId,
    pub line: Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Strike {
        node: NodeId,
        strike: Strike,
    },
    /// The audit log cannot be written, for good if `ticks` is not given.
    LogDown {
        at: i64,
        node: NodeId,
        ticks: Option<i64>,
    },
    /// The record files cannot be replaced.
    RecordsDown {
        at: i64,
        node: NodeId,
        ticks: Option<i64>,
    },
    LoseAnswer {
        at: i64,
        node: NodeId,
    },
    Clock {
        at: i64,
        node: NodeId,
        by: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorityScenario {
    pub model: Model,
    pub name: String,
    pub scenario: String,
    pub seed: i64,
    pub jitter: i64,
    pub hosts: i64,
    pub margin: i64,
    /// The sandbox dies with the daemon, as on Linux, or outlives it, as on macOS.
    pub dies_with_daemon: bool,
    /// The scheduler counts a renewal it asked for as granted.
    pub counts_asked: bool,
    pub without: BTreeSet<Repair>,
    pub horizon: i64,
    pub workload: Vec<Work>,
    pub faults: Vec<Fault>,
    pub description: Option<String>,
}

const LINUX: &str = "dies-with-daemon";
const MACOS: &str = "outlives-daemon";
const HEARD: &str = "heard";
const ASKED: &str = "asked";

/// One of two words; the first is the default.
fn either(json: &Json, key: &str, words: [&str; 2]) -> Result<bool> {
    if json.get(key).is_none() {
        return Ok(true);
    }
    let word = text(json, key)?;
    match words.iter().position(|w| *w == word) {
        Some(i) => Ok(i == 0),
        None => argument(format!(
            "{key} must be {} or {}: {word}",
            words[0], words[1]
        )),
    }
}

impl AuthorityScenario {
    pub fn from_json(json: &Json) -> Result<AuthorityScenario> {
        let model = text(json, "model")?;
        let Some(model) = Model::named(&model) else {
            let names = Model::ALL.map(Model::name).join(" or ");
            return argument(format!("Expected the model {names} but got {model}"));
        };
        AuthorityScenario::read_as(json, model)
    }

    /// The same file as another commit of Sandbox would run it, whichever model it names (as in ADR-0054).
    pub fn read_as(json: &Json, model: Model) -> Result<AuthorityScenario> {
        only_keys(json, &KEYS, "scenario")?;
        let schema = text(json, "schema")?;
        if schema != SCHEMA {
            return argument(format!("Expected the schema {SCHEMA} but got {schema}"));
        }
        text(json, "model")?;
        let name = text(json, "name")?;
        if !crate::experiment::valid_name(&name) {
            return argument(format!(
                "A scenario name is lowercase words joined by hyphens: {name}"
            ));
        }
        let scenario = text(json, "scenario")?;
        if scenario.is_empty() || scenario.contains(char::is_whitespace) {
            return argument(format!("scenario must be one word: {scenario:?}"));
        }
        let seed = int(json, "seed")?;
        if seed < 0 {
            return argument(format!("The seed must not be negative: {seed}"));
        }
        let Some(conditions) = json.get("conditions") else {
            return argument("Missing the key conditions");
        };
        only_keys(conditions, &["jitter", "loss"], "conditions")?;
        let jitter = ranged(conditions, "jitter", 0, MAX_JITTER)?;
        if int(conditions, "loss")? != 0 {
            return argument(
                "The hosts send each other no messages: loss must be 0. An answer is lost with the fault lose-answer",
            );
        }
        let empty = Json::Object(Vec::new());
        let cluster = json.get("cluster").unwrap_or(&empty);
        let keys = ["hosts", "margin", "sandbox", "scheduler", "without"];
        only_keys(cluster, &keys, "cluster")?;
        let or = |json: &Json, key: &str, low: i64, high: i64, default: i64| match json.get(key) {
            None => Ok(default),
            Some(_) => ranged(json, key, low, high),
        };
        let hosts = or(cluster, "hosts", 1, MAX_HOSTS, DEFAULT_HOSTS)?;
        let margin = or(cluster, "margin", 0, MAX_HORIZON, DEFAULT_MARGIN)?;
        let dies_with_daemon = either(cluster, "sandbox", [LINUX, MACOS])?;
        let counts_asked = !either(cluster, "scheduler", [HEARD, ASKED])?;
        let list = |json: &Json, key: &str| match json.get(key) {
            None => Ok(Vec::new()),
            Some(Json::Array(entries)) => Ok(entries.clone()),
            Some(_) => argument(format!("{key} must be an array")),
        };
        let without = list(cluster, "without")?
            .iter()
            .map(|entry| repair(entry, model))
            .collect::<Result<_>>()?;
        let horizon = or(json, "horizon", 1, MAX_HORIZON, DEFAULT_HORIZON)?;
        let workload: Vec<Work> = list(json, "workload")?
            .iter()
            .map(|entry| work(entry, horizon, hosts, model))
            .collect::<Result<_>>()?;
        if workload.iter().filter(|w| w.line.start().is_some()).count() > MAX_STARTS {
            return argument(format!("A run has at most {MAX_STARTS} starts"));
        }
        let faults = list(json, "faults")?
            .iter()
            .map(|entry| fault(entry, horizon, hosts, model))
            .collect::<Result<_>>()?;
        let description = match json.get("description") {
            None | Some(Json::Null) => None,
            Some(Json::Str(text)) => Some(text.clone()),
            Some(_) => return argument("description must be text or null"),
        };
        Ok(AuthorityScenario {
            model,
            name,
            scenario,
            seed,
            jitter,
            hosts,
            margin,
            dies_with_daemon,
            counts_asked,
            without,
            horizon,
            workload,
            faults,
            description,
        })
    }

    /// Every value, defaults included, in a fixed order.
    pub fn resolved(&self) -> Json {
        let sandbox = if self.dies_with_daemon { LINUX } else { MACOS };
        let scheduler = if self.counts_asked { ASKED } else { HEARD };
        let without = self.without.iter().map(|r| Json::str(r.word())).collect();
        Json::object([
            ("schema", Json::str(SCHEMA)),
            ("name", Json::str(&self.name)),
            ("model", Json::str(self.model.name())),
            ("scenario", Json::str(&self.scenario)),
            ("seed", Json::int(self.seed)),
            (
                "conditions",
                Json::object([("jitter", Json::int(self.jitter)), ("loss", Json::int(0))]),
            ),
            (
                "cluster",
                Json::object([
                    ("hosts", Json::int(self.hosts)),
                    ("margin", Json::int(self.margin)),
                    ("sandbox", Json::str(sandbox)),
                    ("scheduler", Json::str(scheduler)),
                    ("without", Json::Array(without)),
                ]),
            ),
            ("horizon", Json::int(self.horizon)),
            (
                "workload",
                Json::Array(self.workload.iter().map(work_json).collect()),
            ),
            (
                "faults",
                Json::Array(self.faults.iter().map(fault_json).collect()),
            ),
            (
                "description",
                self.description.as_ref().map_or(Json::Null, Json::str),
            ),
        ])
    }

    /// What the commit has and the run keeps.
    fn repairs(&self) -> BTreeSet<Repair> {
        let kept = |r: &&Repair| !self.without.contains(r);
        self.model.repairs().iter().filter(kept).copied().collect()
    }

    /// The kills, pauses and slow steps, which must each reach the step they name.
    fn strikes(&self) -> impl Iterator<Item = (NodeId, Strike)> + '_ {
        self.faults.iter().filter_map(|f| match f {
            Fault::Strike { node, strike } => Some((*node, *strike)),
            _ => None,
        })
    }

    /// How many faults must show in the trace: the strikes and the lost answers.
    fn to_strike(&self) -> usize {
        let lost = |f: &&Fault| matches!(f, Fault::LoseAnswer { .. });
        self.strikes().count() + self.faults.iter().filter(lost).count()
    }
}

fn repair(json: &Json, model: Model) -> Result<Repair> {
    let words = || {
        let words: Vec<&str> = model.repairs().iter().map(|r| r.word()).collect();
        words.join(", ")
    };
    match json {
        Json::Str(word) => match Repair::named(word).filter(|r| model.repairs().contains(r)) {
            Some(repair) => Ok(repair),
            None => argument(format!(
                "Unknown repair {word}; the repairs are {}",
                words()
            )),
        },
        _ => argument(format!("without lists repairs: {}", words())),
    }
}

fn node_of(entry: &Json, hosts: i64) -> Result<NodeId> {
    let node = text(entry, "node")?;
    match node.strip_prefix('n').and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if (1..=hosts).contains(&i64::from(n)) => Ok(NodeId::of(n)),
        _ => argument(format!("Unknown node {node}; the hosts are n1 to n{hosts}")),
    }
}

/// An attempt, a capability: one word.
fn word(json: &Json, key: &str) -> Result<String> {
    let word = text(json, key)?;
    if word.is_empty() || !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return argument(format!(
            "{key} is one word of letters, digits and hyphens: {word:?}"
        ));
    }
    Ok(word)
}

fn some<T>(json: &Json, key: &str, read: impl Fn(&Json, &str) -> Result<T>) -> Result<Option<T>> {
    match json.get(key) {
        None => Ok(None),
        Some(_) => read(json, key).map(Some),
    }
}

fn ticks(json: &Json, key: &str) -> Result<i64> {
    ranged(json, key, 1, MAX_HORIZON)
}

fn count(json: &Json, key: &str) -> Result<u64> {
    Ok(ranged(json, key, 1, MAX_HORIZON)? as u64)
}

fn lease_ticks(json: &Json, key: &str) -> Result<i64> {
    ranged(json, key, 1, MAX_LEASE)
}

fn start(json: &Json, hosts: i64, model: Model) -> Result<Start> {
    let mut keys = vec![
        "attempt",
        "fence",
        "lease",
        "work",
        "outputs",
        "policy",
        "capability",
        "hand_over",
    ];
    if model.has_company() {
        keys.extend(["mcp", "mcp_start"]);
    }
    only_keys(json, &keys, "start")?;
    let start = Start {
        attempt: word(json, "attempt")?,
        fence: some(json, "fence", count)?,
        lease: some(json, "lease", lease_ticks)?,
        work: ticks(json, "work")?,
        outputs: some(json, "outputs", ticks)?.unwrap_or(0),
        policy: some(json, "policy", count)?.unwrap_or(1),
        capability: some(json, "capability", word)?,
        mcp: some(json, "mcp", ticks)?.unwrap_or(0),
        mcp_start: some(json, "mcp_start", ticks)?.unwrap_or(0),
        hand_over: match json.get("hand_over") {
            None => false,
            Some(Json::Bool(yes)) => *yes,
            Some(_) => return argument("hand_over must be true or false"),
        },
    };
    if start.lease.is_some() && start.fence.is_none() {
        return argument("A lease needs a fence");
    }
    if start.mcp_start > 0 && start.mcp == 0 {
        return argument("mcp_start is for an attempt with an mcp call");
    }
    if start.hand_over && (hosts < 2 || start.lease.is_none()) {
        return argument("A hand-over needs a second host and a lease");
    }
    Ok(start)
}

const WORKS: [&str; 6] = ["start", "revoke", "renew", "ask", "grant", "policy"];

fn work(entry: &Json, horizon: i64, hosts: i64, model: Model) -> Result<Work> {
    let mut keys = vec!["at", "node"];
    keys.extend(WORKS);
    only_keys(entry, &keys, "workload")?;
    let at = at_of(entry, horizon)?;
    let node = node_of(entry, hosts)?;
    let named: Vec<(&str, &Json)> = WORKS
        .iter()
        .filter_map(|key| entry.get(key).map(|json| (*key, json)))
        .collect();
    let [(key, json)] = named[..] else {
        return argument(format!("A workload entry has one of {}", WORKS.join(", ")));
    };
    let line = match key {
        "start" => Command::Start(start(json, hosts, model)?),
        "revoke" => {
            only_keys(json, &["attempt", "capability", "ticks"], "revoke")?;
            let scope = match (
                some(json, "attempt", word)?,
                some(json, "capability", word)?,
            ) {
                (None, None) => Scope::Workload,
                (Some(attempt), None) => Scope::Attempt(attempt),
                (None, Some(capability)) => Scope::Capability(capability),
                _ => return argument("A revocation names an attempt or a capability, not both"),
            };
            let ticks = some(json, "ticks", ticks)?;
            match (&scope, ticks) {
                (Scope::Capability(_), Some(_)) => {
                    return argument("A capability's revocation does not run out: no ticks")
                }
                (Scope::Capability(_), None) => Command::Revoke { scope, ticks: None },
                // A day by default in the source: longer than any run.
                (_, ticks) => Command::Revoke {
                    scope,
                    ticks: Some(ticks.unwrap_or(MAX_HORIZON)),
                },
            }
        }
        "renew" => {
            only_keys(json, &["fence", "ttl"], "renew")?;
            Command::Renew {
                fence: count(json, "fence")?,
                ttl: lease_ticks(json, "ttl")?,
            }
        }
        "policy" => {
            only_keys(json, &["version"], "policy")?;
            Command::Policy {
                version: count(json, "version")?,
            }
        }
        _ => {
            only_keys(json, &["attempt"], key)?;
            let attempt = word(json, "attempt")?;
            match key {
                "ask" => Command::Ask { attempt },
                _ => Command::Grant { attempt },
            }
        }
    };
    Ok(Work { at, node, line })
}

fn step_of(entry: &Json, key: &str, model: Model) -> Result<Step> {
    let name = text(entry, key)?;
    let known = |s: &Step| model.has_step(*s);
    match Step::named(&name).filter(known) {
        Some(step) => Ok(step),
        None => {
            let words: Vec<&str> = Step::ALL
                .iter()
                .filter(|s| known(s))
                .map(|s| s.word())
                .collect();
            argument(format!(
                "Unknown step {name}; the steps are {}",
                words.join(", ")
            ))
        }
    }
}

const FAULTS: &str = "kill, pause, slow, log-down, records-down, lose-answer, clock";

/// The steps at which a caller can die: all of its start's but the row of a refusal.
pub(super) const CALLED: [Step; 15] = [
    Step::Admit,
    Step::ClaimFence,
    Step::WaitAlone,
    Step::ReadProgram,
    Step::StartRow,
    Step::Launch,
    Step::ReadyRow,
    Step::Register,
    Step::Supervise,
    Step::Settle,
    Step::ReadOutputs,
    Step::EndSession,
    Step::Decide,
    Step::StopRow,
    Step::Answer,
];

fn fault(entry: &Json, horizon: i64, hosts: i64, model: Model) -> Result<Fault> {
    let kind = text(entry, "kind")?;
    let own: &[&str] = match kind.as_str() {
        "kill" => &["before", "after"],
        "pause" | "slow" => &["before", "ticks"],
        "log-down" | "records-down" => &["ticks"],
        "lose-answer" => &[],
        "clock" => &["by"],
        "caller-dies" if model.has_company() => &["before"],
        _ => {
            let more = if model.has_company() {
                ", caller-dies"
            } else {
                ""
            };
            return argument(format!(
                "Unknown fault {kind}; the faults are {FAULTS}{more}"
            ));
        }
    };
    let keys: Vec<&str> = ["at", "kind", "node"]
        .into_iter()
        .chain(own.iter().copied())
        .collect();
    only_keys(entry, &keys, "fault")?;
    let at = at_of(entry, horizon)?;
    let node = node_of(entry, hosts)?;
    let strike = |step: Step, what: Blow| Fault::Strike {
        node,
        strike: Strike { at, step, what },
    };
    Ok(match kind.as_str() {
        "kill" => match (entry.get("before"), entry.get("after")) {
            (Some(_), None) => strike(
                step_of(entry, "before", model)?,
                Blow::Kill { after: false },
            ),
            (None, Some(_)) => strike(step_of(entry, "after", model)?, Blow::Kill { after: true }),
            _ => return argument("A kill names one step, with before or after"),
        },
        "pause" => {
            let ticks = ticks(entry, "ticks")?;
            strike(step_of(entry, "before", model)?, Blow::Pause { ticks })
        }
        "slow" => {
            let ticks = ticks(entry, "ticks")?;
            strike(step_of(entry, "before", model)?, Blow::Slow { ticks })
        }
        "caller-dies" => {
            let step = step_of(entry, "before", model)?;
            if !CALLED.contains(&step) {
                let words = CALLED.map(Step::word).join(", ");
                return argument(format!("A caller dies before one of {words}"));
            }
            strike(step, Blow::CallerDies)
        }
        "log-down" => Fault::LogDown {
            at,
            node,
            ticks: some(entry, "ticks", ticks)?,
        },
        "records-down" => Fault::RecordsDown {
            at,
            node,
            ticks: some(entry, "ticks", ticks)?,
        },
        "lose-answer" => Fault::LoseAnswer { at, node },
        _ => Fault::Clock {
            at,
            node,
            by: ranged(entry, "by", -MAX_HORIZON, MAX_HORIZON)?,
        },
    })
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

fn work_json(work: &Work) -> Json {
    let named = |attempt: &String| object(vec![("attempt", Json::str(attempt))]);
    let (key, value) = match &work.line {
        Command::Start(s) => {
            let mut fields = vec![("attempt", Json::str(&s.attempt))];
            fields.extend(s.fence.map(|fence| ("fence", Json::int(fence))));
            fields.extend(s.lease.map(|lease| ("lease", Json::int(lease))));
            fields.push(("work", Json::int(s.work)));
            if s.outputs > 0 {
                fields.push(("outputs", Json::int(s.outputs)));
            }
            fields.push(("policy", Json::int(s.policy)));
            if let Some(capability) = &s.capability {
                fields.push(("capability", Json::str(capability)));
            }
            if s.mcp > 0 {
                fields.push(("mcp", Json::int(s.mcp)));
            }
            if s.mcp_start > 0 {
                fields.push(("mcp_start", Json::int(s.mcp_start)));
            }
            if s.hand_over {
                fields.push(("hand_over", Json::Bool(true)));
            }
            ("start", object(fields))
        }
        Command::Revoke { scope, ticks } => {
            let mut fields = match scope {
                Scope::Workload => Vec::new(),
                Scope::Attempt(attempt) => vec![("attempt", Json::str(attempt))],
                Scope::Capability(capability) => vec![("capability", Json::str(capability))],
            };
            fields.extend(ticks.map(|ticks| ("ticks", Json::int(ticks))));
            ("revoke", object(fields))
        }
        Command::Renew { fence, ttl } => (
            "renew",
            object(vec![("fence", Json::int(*fence)), ("ttl", Json::int(*ttl))]),
        ),
        Command::Ask { attempt } => ("ask", named(attempt)),
        Command::Grant { attempt } => ("grant", named(attempt)),
        Command::Policy { version } => ("policy", object(vec![("version", Json::int(*version))])),
    };
    object(vec![
        ("at", Json::int(work.at)),
        ("node", Json::str(work.node.to_string())),
        (key, value),
    ])
}

fn fault_json(fault: &Fault) -> Json {
    let common = |at: i64, kind: &str, node: NodeId, more: Vec<(&'static str, Json)>| {
        let mut fields = vec![
            ("at", Json::int(at)),
            ("kind", Json::str(kind)),
            ("node", Json::str(node.to_string())),
        ];
        fields.extend(more);
        object(fields)
    };
    let lasting = |ticks: Option<i64>| ticks.map(|t| ("ticks", Json::int(t))).into_iter().collect();
    match *fault {
        Fault::Strike { node, strike } => {
            let step = Json::str(strike.step.word());
            match strike.what {
                Blow::Kill { after } => {
                    let when = if after { "after" } else { "before" };
                    common(strike.at, "kill", node, vec![(when, step)])
                }
                Blow::Pause { ticks } => {
                    let more = vec![("before", step), ("ticks", Json::int(ticks))];
                    common(strike.at, "pause", node, more)
                }
                Blow::Slow { ticks } => {
                    let more = vec![("before", step), ("ticks", Json::int(ticks))];
                    common(strike.at, "slow", node, more)
                }
                Blow::CallerDies => common(strike.at, "caller-dies", node, vec![("before", step)]),
            }
        }
        Fault::LogDown { at, node, ticks } => common(at, "log-down", node, lasting(ticks)),
        Fault::RecordsDown { at, node, ticks } => common(at, "records-down", node, lasting(ticks)),
        Fault::LoseAnswer { at, node } => common(at, "lose-answer", node, Vec::new()),
        Fault::Clock { at, node, by } => common(at, "clock", node, vec![("by", Json::int(by))]),
    }
}

/// One run: its network with the trace, and what was made of it.
pub struct AuthorityRun {
    pub network: SimulatedNetwork<SandboxAuthority>,
    pub trace_lines: usize,
    pub trace_sha256: String,
    pub report: InvariantReport,
}

pub fn run(scenario: &AuthorityScenario) -> Result<AuthorityRun> {
    run_with(scenario, &[])
}

/// The run with repairs that its commit does not have.
pub(super) fn run_with(scenario: &AuthorityScenario, more: &[Repair]) -> Result<AuthorityRun> {
    let topology = Topology::full_mesh(scenario.hosts as i32, 1)?;
    // The seed draws each step's extra ticks, from the host's own stream; no message is ever sent.
    let conditions = NetworkConditions::seeded(scenario.seed, 0, 0)?;
    let lines: Vec<Command> = scenario.workload.iter().map(|w| w.line.clone()).collect();
    let setup = Setup {
        jitter: scenario.jitter,
        dies_with_daemon: scenario.dies_with_daemon,
        company: scenario.model.has_company(),
        tells_fence: scenario.model.has_step(Step::TellFence),
        watches_first: scenario.model.has_step(Step::Watch),
        repairs: scenario
            .repairs()
            .into_iter()
            .chain(more.iter().copied())
            .collect(),
        commands: Rc::new(lines),
    };
    let scheduler = Rc::new(RefCell::new(Scheduler::new(
        scenario.margin,
        scenario.counts_asked,
    )));
    let mut network = SimulatedNetwork::new(
        topology.clone(),
        |id| -> Box<dyn NodeBehavior<SandboxAuthority>> {
            let own = scenario.strikes().filter(|(node, _)| *node == id);
            Box::new(Host::new(
                setup.clone(),
                Rc::clone(&scheduler),
                own.map(|(_, strike)| strike).collect(),
            ))
        },
        conditions,
    );
    network.start()?;
    let mut input = |at: i64, node: NodeId, body: Body| -> Result<()> {
        network.schedule_input(SimTime::new(at)?, node, body)
    };
    for fault in &scenario.faults {
        match *fault {
            Fault::Strike { .. } => {}
            Fault::LogDown { at, node, ticks } => {
                input(at, node, Body::LogWritable(false))?;
                if let Some(ticks) = ticks {
                    input(at + ticks, node, Body::LogWritable(true))?;
                }
            }
            Fault::RecordsDown { at, node, ticks } => {
                input(at, node, Body::RecordsWritable(false))?;
                if let Some(ticks) = ticks {
                    input(at + ticks, node, Body::RecordsWritable(true))?;
                }
            }
            Fault::LoseAnswer { at, node } => input(at, node, Body::LoseAnswer)?,
            Fault::Clock { at, node, by } => input(at, node, Body::Clock { by })?,
        }
    }
    for (i, work) in scenario.workload.iter().enumerate() {
        input(work.at, work.node, Body::Run(i as u64 + 1))?;
    }
    let events = network.run_until(SimTime::new(scenario.horizon)?, EVENT_BUDGET)?;
    let mut lines = vec![trace_format::header(
        &scenario.scenario,
        &topology,
        &conditions,
    )];
    lines.extend(network.trace().iter().map(trace_format::line));
    lines.push(trace_format::footer(&network, "horizon", events));
    let trace_sha256 = sha256::hex_digest((lines.join("\n") + "\n").as_bytes());
    let given = check::Given {
        jitter: scenario.jitter,
        horizon: scenario.horizon,
        faults: scenario.to_strike(),
        model: scenario.model,
    };
    let checked = check::check(network.trace(), &given);
    let report = InvariantReport::from_checks(
        &scenario.name,
        scenario.model.name(),
        &scenario.scenario,
        scenario.seed,
        &trace_sha256,
        checked.checks,
        ModelExtra {
            model_source: scenario.model.source().to_string(),
            limitations: limitations(scenario.model),
            measurements: checked.measurements,
        },
    );
    Ok(AuthorityRun {
        network,
        trace_lines: lines.len(),
        trace_sha256,
        report,
    })
}
