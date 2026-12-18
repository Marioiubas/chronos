//! A run file (ADR-0039), schema `chronos-run/1`, ported from Java's `RunFile`: one finished run of a Raft cluster, as
//! data. It holds the run's name, the build that wrote it, how the cluster was built (a lab header, or nodes, links,
//! clients, configuration, and conditions with the seed), every call the run's driver made on the network in order
//! (the runs to a tick and the controls given between them), the end, the events and generator draws, the trace's
//! SHA-256 and, unless left out, the trace itself, and last the SHA-256 of everything before it.
//! [`RunFile::replay`] builds the cluster again from the data alone and makes the same calls: no scenario's code
//! runs.
//!
//! Parsing is strict, as Java's is: every line has one place and one form, numbers are written as Java writes them,
//! and anything unknown, out of place, or changed after writing is refused with its line number and Java's message;
//! so is a file that reads but could not run. The SHA-256 is not a signature: a deliberate edit can be resealed.
//!
//! A file this port writes names the Rust build in its provenance line (ADR-0043): its revision, its own source
//! digest, and `java=rust-RELEASE`. Java's reader takes any value there, and so does this one, so each program
//! replays the other's files.

use super::lab::SCENARIO;
use super::raft;
use crate::consensus::{
    AfterExpiry, ClientPolicy, ClusterSetup, Membership, MembershipChange, Mode, Raft, RaftBody,
    RaftCluster, RaftConfig, ReadMode, SessionPolicy, SetupClient,
};
use crate::core::{NodeId, SimTime};
use crate::digest::sha256;
use crate::error::{argument, Error, Result};
use crate::lab::{script as lab_script, text, LabAction, LabScript, LabSession, LabSetup};
use crate::network::{
    require_rate, trace_format, Control, Link, Mesh, NetworkConditions, SimulatedNetwork,
    StreamDraws,
};
use crate::provenance::{BuildProvenance, UNKNOWN};
use std::collections::BTreeMap;
use std::rc::Rc;

pub const SCHEMA: &str = "chronos-run/1";
/// The generator every stream of a run draws from (ADR-0007); the only one this schema knows.
pub const RNG: &str = crate::simulation::SplitMix64::IDENTITY;
/// The target word of an automatic transfer, as in a lab script (ADR-0033).
const AUTO: &str = "auto";

/// Which build wrote a run file: Java's `Provenance` (revision, source digest, and the runtime's version).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub revision: String,
    pub source: String,
    pub java: String,
}

impl Provenance {
    /// Nothing known, as `replay-check` writes the files it reads back at once.
    pub fn unknown() -> Provenance {
        Provenance {
            revision: UNKNOWN.into(),
            source: UNKNOWN.into(),
            java: UNKNOWN.into(),
        }
    }

    /// This Rust build (ADR-0043): its commit, the digest of its own sources, and `rust-RELEASE` where Java writes
    /// its version. Each value is one word, as the file's field needs.
    pub fn of_build(build: &BuildProvenance) -> Provenance {
        Provenance {
            revision: build.revision.into(),
            source: build.sources.into(),
            java: format!("rust-{}", build.rustc_release),
        }
    }
}

/// One finished run, as data.
#[derive(Debug, Clone, PartialEq)]
pub struct RunFile {
    pub name: String,
    pub provenance: Provenance,
    pub lab: Option<LabSetup>,
    pub cluster: ClusterSetup,
    pub controls: Vec<Control<Raft>>,
    pub end: i64,
    pub events: i64,
    pub draws: StreamDraws,
    pub trace_lines: usize,
    pub trace_digest: String,
    pub trace: Option<Vec<String>>,
}

/// A run replayed from a file: the cluster, its trace lines, their SHA-256, and why it stopped early, if it did.
pub struct Replayed {
    pub cluster: RaftCluster,
    pub trace: Vec<String>,
    pub digest: String,
    pub stopped: Option<String>,
}

impl RunFile {
    /// Java's compact constructor: the same checks, in the same order, with the same messages.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: String,
        provenance: Provenance,
        lab: Option<LabSetup>,
        cluster: ClusterSetup,
        controls: Vec<Control<Raft>>,
        end: i64,
        events: i64,
        draws: StreamDraws,
        trace_lines: usize,
        trace_digest: String,
        trace: Option<Vec<String>>,
    ) -> Result<RunFile> {
        require_text("name", &name)?;
        if let Some(setup) = &lab {
            if setup.cluster_setup()? != cluster {
                return argument("The lab header does not build this cluster");
            }
        }
        let mut run: i64 = 0;
        let mut previous_run = false;
        for control in &controls {
            let at = control.at().ticks() as i64;
            if at < run {
                return argument(format!(
                    "A control given at t={run} cannot take effect at t={at}"
                ));
            }
            if let Control::Run(to) = control {
                if previous_run {
                    return argument("Two runs in a row are written as one");
                }
                run = to.ticks() as i64;
            }
            previous_run = matches!(control, Control::Run(_));
        }
        if end != run {
            return argument(format!(
                "The run ends at its last run's tick, t={run}, not t={end}"
            ));
        }
        if events < 0 || trace_lines < 2 {
            return argument("A trace has a header and a footer, and events are counted from 0");
        }
        if let Some(lines) = &trace {
            let digest = sha256_hex(&text(lines));
            if lines.len() != trace_lines || digest != trace_digest {
                return argument(format!(
                    "The trace has {} lines and SHA-256 {digest}, not {trace_lines} lines and {trace_digest}",
                    lines.len()
                ));
            }
        }
        Ok(RunFile {
            name,
            provenance,
            lab,
            cluster,
            controls,
            end,
            events,
            draws,
            trace_lines,
            trace_digest,
            trace,
        })
    }

    /// The finished run of `cluster`, built by any code, as a file named `name`, with or without its trace.
    pub fn of(
        name: &str,
        cluster: &RaftCluster,
        provenance: &Provenance,
        with_trace: bool,
    ) -> Result<RunFile> {
        RunFile::of_setup(name, None, cluster, provenance, with_trace)
    }

    /// A laboratory session's run so far, with the lab's header as its setup so the laboratory can open it again.
    pub fn of_lab(
        name: &str,
        session: &LabSession,
        provenance: &Provenance,
        with_trace: bool,
    ) -> Result<RunFile> {
        RunFile::of_setup(
            name,
            Some(session.setup().clone()),
            session.cluster(),
            provenance,
            with_trace,
        )
    }

    /// A run of `cluster` named `name`, with the lab header that built it when a laboratory session ran it.
    pub fn of_setup(
        name: &str,
        lab: Option<LabSetup>,
        cluster: &RaftCluster,
        provenance: &Provenance,
        with_trace: bool,
    ) -> Result<RunFile> {
        let network = cluster.network();
        let controls = network.controls()?.to_vec();
        for control in &controls {
            line(control)?; // refuses an input with no line before anything is written
        }
        let trace = trace_of(name, network)?;
        RunFile::new(
            name.to_string(),
            provenance.clone(),
            lab,
            cluster.setup().clone(),
            controls,
            network.now().ticks() as i64,
            to_long(network.events())?,
            network.stream_draws(),
            trace.len(),
            sha256_hex(&text(&trace)),
            with_trace.then_some(trace),
        )
    }

    /// The same file without its trace, only the trace's SHA-256 and line count: the form for long or many runs.
    pub fn without_trace(&self) -> RunFile {
        RunFile {
            trace: None,
            ..self.clone()
        }
    }

    // ---- Writing ----

    /// The file as text; its last line is the SHA-256 of every line before it.
    pub fn format(&self) -> Result<String> {
        let mut lines = vec![
            format!("# {SCHEMA}"),
            format!("name {}", self.name),
            format!(
                "provenance revision={} source={} java={}",
                self.provenance.revision, self.provenance.source, self.provenance.java
            ),
        ];
        match &self.lab {
            Some(setup) => lines.push(format!("setup lab {}", lab_script::header(setup))),
            None => {
                lines.push("setup cluster".into());
                lines.extend(setup_lines(&self.cluster)?);
            }
        }
        for control in &self.controls {
            lines.push(line(control)?);
        }
        lines.push(format!("end t={} events={}", self.end, self.events));
        lines.push(draws_text(&self.draws));
        match &self.trace {
            Some(trace) => {
                lines.push(format!(
                    "trace lines={} sha256={}",
                    self.trace_lines, self.trace_digest
                ));
                lines.extend(trace.iter().cloned());
            }
            None => lines.push(format!(
                "digest lines={} sha256={}",
                self.trace_lines, self.trace_digest
            )),
        }
        let body = text(&lines);
        let digest = sha256_hex(&body);
        Ok(format!("{body}sha256 {digest}\n"))
    }

    // ---- Reading ----

    /// Reads a run file. Line endings may be `\r\n`; everything else must be exactly as [`format`](Self::format)
    /// writes it, or it is refused with its line number. The last line's SHA-256 is checked first.
    pub fn parse(source: &str) -> Result<RunFile> {
        let file = source.replace("\r\n", "\n");
        if file.is_empty() || !file.ends_with('\n') {
            return argument("A run file ends with a line break");
        }
        let last = file[..file.len() - 1].rfind('\n');
        let body_end = last.map_or(0, |at| at + 1);
        let body = &file[..body_end];
        let digest = &file[body_end..file.len() - 1];
        let lines = text::lines(body);
        let Some(written) = digest.strip_prefix("sha256 ") else {
            if file.starts_with("# chronos-run/") && !file.starts_with(&format!("# {SCHEMA}\n")) {
                let first = text::lines(&file).first().copied().unwrap_or("");
                return argument(format!(
                    "Line 1: this build reads {SCHEMA}, not {}",
                    &first[2..]
                ));
            }
            return argument(format!(
                "Line {}: expected the file's sha256 last",
                lines.len() + 1
            ));
        };
        let actual = sha256_hex(body);
        if written != actual {
            return argument(format!(
                "Line {}: the file changed after it was written (its lines have SHA-256 {actual})",
                lines.len() + 1
            ));
        }
        let read = Reader { lines, next: 0 }.file()?;
        // The whole file in the one form this build writes (Java's build audit, B28-m1).
        let again = read.format()?;
        if again != file {
            let given: Vec<&str> = file.split('\n').collect();
            let written: Vec<&str> = again.split('\n').collect();
            let mut line = 0;
            while line < given.len() && line < written.len() && given[line] == written[line] {
                line += 1;
            }
            return argument(format!(
                "Line {}: not written as this build writes it: {}",
                line + 1,
                written.get(line).copied().unwrap_or("(nothing)")
            ));
        }
        Ok(read)
    }

    // ---- Replaying ----

    /// Builds the cluster again from the setup and makes the recorded calls in order; no scenario code runs. Each
    /// run may process at most the recorded number of events (at least one).
    pub fn replay(&self) -> Result<Replayed> {
        self.replay_calls(&self.controls, self.events.max(1))
    }

    /// The control of EXP-0043: the executed controls, each given at the tick it takes effect, after the run reached
    /// it, in the order of those ticks, and run there at once, as the laboratory applies an action.
    pub fn replay_at_their_ticks(&self) -> Result<Replayed> {
        let mut executed = executed(&self.controls);
        executed.sort_by_key(|control| control.at());
        let mut calls = Vec::new();
        for control in executed {
            let at = control.at();
            calls.push(Control::Run(at));
            calls.push(control);
            calls.push(Control::Run(at));
        }
        calls.push(Control::Run(SimTime::new(self.end)?));
        let budget = self
            .events
            .checked_mul(4)
            .and_then(|events| events.checked_add(1_000_000))
            .ok_or_else(|| Error::Argument("long overflow".into()))?;
        self.replay_calls(&calls, budget)
    }

    fn replay_calls(&self, calls: &[Control<Raft>], budget: i64) -> Result<Replayed> {
        let mut replayed = RaftCluster::of(&self.cluster)?;
        let mut stopped = None;
        for call in calls {
            if let Err(stop) = give(replayed.network_mut(), call, budget) {
                stopped = Some(format!("t={}: {stop}", replayed.network().now().ticks()));
                break;
            }
        }
        let trace = trace_of(&self.name, replayed.network())?;
        let digest = sha256_hex(&text(&trace));
        Ok(Replayed {
            cluster: replayed,
            trace,
            digest,
            stopped,
        })
    }

    /// True when `replayed` gave exactly the recorded run: it did not stop, its trace's SHA-256 is the recorded one,
    /// and it ended at the recorded tick with the recorded events and draws by domain.
    pub fn matches(&self, replayed: &Replayed) -> bool {
        replayed.stopped.is_none()
            && replayed.digest == self.trace_digest
            && self.counts(replayed).is_none()
    }

    /// How the replayed network's end, events, or draws differ from the file's lines, or none when they do not.
    fn counts(&self, replayed: &Replayed) -> Option<String> {
        let network = replayed.cluster.network();
        let now = network.now().ticks() as i64;
        let events = network.events();
        if now != self.end || events as i128 != self.events as i128 {
            return Some(format!(
                "recorded end t={} events={}, replayed t={now} events={events}",
                self.end, self.events
            ));
        }
        if network.stream_draws() != self.draws {
            return Some(format!(
                "recorded {}, replayed {}",
                draws_text(&self.draws),
                draws_text(&network.stream_draws())
            ));
        }
        None
    }

    /// One line on how the replay compares with the record: `match`, or where it first differs, or where it stopped.
    pub fn compare(&self, replayed: &Replayed) -> String {
        if let Some(stopped) = &replayed.stopped {
            return format!("stopped at {stopped}");
        }
        if self.matches(replayed) {
            return format!(
                "match: {} trace lines, sha256 {}",
                self.trace_lines, self.trace_digest
            );
        }
        if replayed.digest == self.trace_digest {
            return format!("mismatch: {}", self.counts(replayed).unwrap_or_default());
        }
        if let Some(recorded) = &self.trace {
            let again = &replayed.trace;
            let mut line = 0;
            while line < recorded.len() && line < again.len() && recorded[line] == again[line] {
                line += 1;
            }
            return format!(
                "mismatch at trace line {}: recorded '{}', replayed '{}'",
                line + 1,
                recorded.get(line).map_or("(end)", String::as_str),
                again.get(line).map_or("(end)", String::as_str)
            );
        }
        format!(
            "mismatch: recorded {} trace lines with sha256 {}, replayed {} with sha256 {}",
            self.trace_lines,
            self.trace_digest,
            replayed.trace.len(),
            replayed.digest
        )
    }

    /// Which build wrote the file, against the one replaying it: this build, another build, or unknown.
    pub fn written_by(&self, current: &Provenance) -> String {
        let source = &self.provenance.source;
        if source == UNKNOWN || current.source == UNKNOWN {
            return format!("written by a build that cannot be compared (sources {source})");
        }
        if *source == current.source {
            "written by this build".into()
        } else {
            format!(
                "written by another build (sources {source}, revision {})",
                self.provenance.revision
            )
        }
    }

    // ---- The laboratory ----

    /// The laboratory's script of this run: its lab header, and each control as the action that gave it, at its
    /// tick. Refused for a file not written by the laboratory, or with a control the laboratory never gives.
    pub fn lab_script(&self) -> Result<LabScript> {
        let Some(setup) = &self.lab else {
            return argument(format!(
                "Run {} was not written by the laboratory (setup cluster): replay it with replay FILE",
                self.name
            ));
        };
        let mut actions = Vec::new();
        let mut run = 0;
        for (i, control) in self.controls.iter().enumerate() {
            if let Control::Run(to) = control {
                run = to.ticks();
                continue;
            }
            let next_is_run = matches!(self.controls.get(i + 1), Some(Control::Run(_)));
            if control.at().ticks() != run || !next_is_run {
                return argument(format!(
                    "Run {} gives '{}' otherwise than the laboratory does (at once, at its own tick)",
                    self.name,
                    line(control)?
                ));
            }
            actions.push(action(control)?);
        }
        LabScript::new(setup.clone(), actions, SimTime::new(self.end)?)
    }

    /// The SHA-256 of the trace a laboratory replay of `script` gives.
    pub fn lab_digest(&self, script: &LabScript) -> Result<String> {
        let session = LabSession::replay(script)?;
        Ok(sha256_hex(&text(&trace_of(
            &self.name,
            session.cluster().network(),
        )?)))
    }
}

/// The laboratory's name for a run of `setup`: `lab-script` with the configuration's suffixes.
pub fn lab_name(setup: &LabSetup) -> Result<String> {
    Ok(raft::name(SCENARIO, &setup.config, &Mesh::uniform(1)?))
}

/// The run's trace as text lines: the header (named `name`), one line per event, and the footer with the network's
/// own count of events, as `script FILE` prints them for a lab run.
pub fn trace_of(name: &str, network: &SimulatedNetwork<Raft>) -> Result<Vec<String>> {
    let mut lines = vec![trace_format::header(
        name,
        network.topology(),
        network.conditions(),
    )];
    lines.extend(network.trace().iter().map(trace_format::line));
    lines.push(trace_format::footer(network, "horizon", network.events()));
    for line in &lines {
        if line.contains('\n') || line.contains('\r') {
            return argument(format!(
                "A trace line holds a line break: {}",
                text::lines(line).first().copied().unwrap_or("")
            ));
        }
    }
    Ok(lines)
}

/// Lines joined with a line break after each, as files hold them.
pub fn text(lines: &[String]) -> String {
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// The SHA-256 of `text` in UTF-8, as lowercase hexadecimal: what `sha256sum` prints for the file.
pub fn sha256_hex(text: &str) -> String {
    sha256::hex_digest(text.as_bytes())
}

fn to_long(count: u64) -> Result<i64> {
    i64::try_from(count).map_err(|_| Error::Argument("long overflow".into()))
}

/// The controls a run with these calls executed, in order: each given before its last run and taking effect by that
/// run's tick (Java's build audit, B28-m2).
pub fn executed(calls: &[Control<Raft>]) -> Vec<Control<Raft>> {
    let Some(last) = calls
        .iter()
        .rposition(|call| matches!(call, Control::Run(_)))
    else {
        return Vec::new();
    };
    let until = calls[last].at();
    calls[..last]
        .iter()
        .filter(|control| !matches!(control, Control::Run(_)) && control.at() <= until)
        .cloned()
        .collect()
}

/// Makes one recorded call on the network.
pub fn give(network: &mut SimulatedNetwork<Raft>, call: &Control<Raft>, budget: i64) -> Result<()> {
    match call {
        Control::Run(to) => network.run_until(*to, budget).map(|_| ()),
        Control::Crash(at, node) => network.schedule_crash(*at, *node),
        Control::Recover(at, node) => network.schedule_recover(*at, *node),
        Control::Partition(at, side) => network.schedule_partition(*at, side),
        Control::Heal(at) => network.schedule_heal(*at),
        Control::Clock(at, node, rate) => network.schedule_clock_rate(*at, *node, *rate),
        Control::Input(at, node, body) => network.schedule_input(*at, *node, (**body).clone()),
    }
}

// ---- Lines ----

/// A cluster setup's lines: the links of each node, the spares, each client and its operations, config, conditions.
pub fn setup_lines(setup: &ClusterSetup) -> Result<Vec<String>> {
    let mut latency: BTreeMap<NodeId, BTreeMap<NodeId, i64>> = setup
        .nodes()
        .iter()
        .map(|&node| (node, BTreeMap::new()))
        .collect();
    for link in setup.links() {
        if let Some(row) = latency.get_mut(&link.from()) {
            row.insert(link.to(), link.latency_ticks());
        }
    }
    let mut lines = Vec::new();
    for from in setup.nodes() {
        let cells: Vec<String> = setup
            .nodes()
            .iter()
            .map(|to| {
                latency[from]
                    .get(to)
                    .map_or_else(|| "-".to_string(), i64::to_string)
            })
            .collect();
        lines.push(format!("links {from} {}", cells.join(",")));
    }
    if !setup.spares().is_empty() {
        lines.push(format!("spares {}", names(setup.spares())));
    }
    for (node, client) in setup.clients() {
        lines.push(format!("client {node} {}", policy_text(&client.policy)));
        for operation in &client.operations {
            require_text("operation", operation)?;
            lines.push(format!("operation {node} {operation}"));
        }
    }
    lines.push(format!("config {}", config_text(setup.config())));
    lines.push(format!(
        "conditions {}",
        conditions_text(setup.conditions())
    ));
    Ok(lines)
}

/// The configuration's fields as the lab header writes them: timing first, then each option only where it is used.
pub fn config_text(config: &RaftConfig) -> String {
    let mut text = format!(
        "timeout={}-{} heartbeat={}",
        config.election_timeout_min, config.election_timeout_max, config.heartbeat_interval
    );
    let mut on = |used: bool, field: String| {
        if used {
            text.push(' ');
            text.push_str(&field);
        }
    };
    on(config.pre_vote, "prevote=on".into());
    on(config.check_quorum, "checkquorum=on".into());
    on(config.vote_lease, "leasevote=on".into());
    on(
        config.snapshot_threshold > 0,
        format!("snapshot={}", config.snapshot_threshold),
    );
    on(
        config.snapshot_chunk > 0,
        format!("chunk={}", config.snapshot_chunk),
    );
    on(
        config.session_timeout > 0,
        format!("expiry={}", config.session_timeout),
    );
    on(
        config.max_sessions > 0,
        format!("maxsessions={}", config.max_sessions),
    );
    on(
        config.lease_bound > 0,
        format!("lease={}", config.lease_bound),
    );
    on(config.batch_reads, "batchreads=on".into());
    on(config.snapshot_anchor, "anchor=on".into());
    on(config.disk_delay > 0, format!("disk={}", config.disk_delay));
    on(config.persist_later, "persist=later".into());
    on(config.torn_writes, "torn=on".into());
    text
}

/// The generator, the seed, jitter, and loss, and the drift and bandwidth only where they are used.
pub fn conditions_text(conditions: &NetworkConditions) -> String {
    let mut text = format!(
        "rng={RNG} seed={} jitter={} loss={}",
        conditions.seed(),
        conditions.max_jitter_ticks(),
        conditions.loss_per_mille()
    );
    if conditions.max_drift_per_mille() > 0 {
        text += &format!(" drift={}", conditions.max_drift_per_mille());
    }
    if conditions.bandwidth() > 0 {
        text += &format!(" bandwidth={}", conditions.bandwidth());
    }
    text
}

/// A client's policy: mode, reads, the home where it has one, window, start, timeout, its session, FIFO, seen.
pub fn policy_text(policy: &ClientPolicy) -> String {
    let mut text = format!(
        "mode={} reads={}",
        policy.mode().label(),
        policy.read_mode().label()
    );
    if let Some(home) = policy.home() {
        text += &format!(" home={home}");
    }
    text += &format!(
        " window={} start={} timeout={}",
        policy.window(),
        policy.start(),
        policy.timeout()
    );
    if let Some(session) = policy.session() {
        text += &format!(
            " keepalive={} after={}",
            session.keep_alive(),
            session.after_expiry().label()
        );
        if session.retried() {
            text += " retried=on";
        }
    }
    if policy.fifo() {
        text += " fifo=on";
    }
    if policy.seen() {
        text += " seen=on";
    }
    text
}

/// A call's line: `run t=T`, or the tick a control takes effect and its words, the laboratory's where it has them,
/// and `joint` and `catch-up` for the two inputs it has no control for. Fails for an input of another kind.
pub fn line(control: &Control<Raft>) -> Result<String> {
    let at = format!("t={} ", control.at().ticks());
    Ok(match control {
        Control::Run(to) => format!("run t={}", to.ticks()),
        Control::Crash(_, node) => format!("{at}crash {node}"),
        Control::Recover(_, node) => format!("{at}recover {node}"),
        Control::Partition(_, side) => format!("{at}partition {}", names(side)),
        Control::Heal(_) => format!("{at}heal"),
        Control::Clock(_, node, rate) => format!("{at}clock {node} {rate}"),
        Control::Input(_, node, body) => match &**body {
            RaftBody::ClientCommand { command } => {
                require_text("command", command)?;
                format!("{at}command {node} {command}")
            }
            RaftBody::TransferLeadership { target } => format!("{at}transfer {node} {target}"),
            RaftBody::AutoTransfer => format!("{at}transfer {node} {AUTO}"),
            RaftBody::Change(MembershipChange::AddServer(server)) => {
                format!("{at}add {node} {server}")
            }
            RaftBody::Change(MembershipChange::RemoveServer(server)) => {
                format!("{at}remove {node} {server}")
            }
            RaftBody::Change(MembershipChange::JointChange(target)) => {
                let members: Vec<NodeId> = target.members().into_iter().collect();
                format!("{at}joint {node} {}", names(&members))
            }
            RaftBody::CatchUp { server } => format!("{at}catch-up {node} {server}"),
            other => {
                return argument(format!(
                    "A run file has no line for the input {other} ({SCHEMA})"
                ))
            }
        },
    })
}

fn draws_text(draws: &StreamDraws) -> String {
    format!(
        "draws link={} node={} clock={} disk={}",
        draws.link, draws.node, draws.clock, draws.disk
    )
}

fn names(nodes: &[NodeId]) -> String {
    nodes
        .iter()
        .map(NodeId::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Text that fits on one line of a file: not empty, no surrounding spaces, no line breaks.
fn require_text(what: &str, value: &str) -> Result<()> {
    if value.is_empty()
        || value != text::strip(value)
        || value.contains('\n')
        || value.contains('\r')
    {
        return argument(format!(
            "A run file's {what} is text on one line, not '{value}'"
        ));
    }
    Ok(())
}

fn action(control: &Control<Raft>) -> Result<LabAction> {
    let at = control.at();
    Ok(match control {
        Control::Crash(_, node) => LabAction::Crash(at, *node),
        Control::Recover(_, node) => LabAction::Recover(at, *node),
        Control::Partition(_, side) => LabAction::partition(at, side)?,
        Control::Heal(_) => LabAction::Heal(at),
        Control::Clock(_, node, rate) => LabAction::clock(at, *node, *rate as i32)?,
        Control::Input(_, node, body) => match &**body {
            RaftBody::ClientCommand { command } => LabAction::command(at, *node, command)?,
            RaftBody::TransferLeadership { target } => LabAction::Transfer(at, *node, *target),
            RaftBody::AutoTransfer => LabAction::AutoTransfer(at, *node),
            RaftBody::Change(MembershipChange::AddServer(server)) => {
                LabAction::AddServer(at, *node, *server)
            }
            RaftBody::Change(MembershipChange::RemoveServer(server)) => {
                LabAction::RemoveServer(at, *node, *server)
            }
            _ => {
                return argument(format!(
                    "The laboratory has no control for {}",
                    line(control)?
                ))
            }
        },
        Control::Run(_) => {
            return Err(Error::State("A run is not an action".into()));
        }
    })
}

// ---- The reader ----

/// Reads the lines of a file whose SHA-256 matched, in order, each in its one place.
struct Reader<'a> {
    lines: Vec<&'a str>,
    next: usize,
}

/// Java's `ArithmeticException` from `Math.toIntExact`, refused like any other bad number.
fn int(value: i64) -> Result<i32> {
    i32::try_from(value).map_err(|_| out_of_range())
}

fn out_of_range() -> Error {
    Error::Argument(OUT_OF_RANGE.into())
}

const OUT_OF_RANGE: &str = "a number out of its field's range (integer overflow)";

type Fields<'t> = BTreeMap<&'t str, &'t str>;

impl<'a> Reader<'a> {
    fn file(mut self) -> Result<RunFile> {
        match self.read() {
            Ok(file) => Ok(file),
            Err(Error::Argument(message)) => {
                argument(format!("Line {}: {message}", self.next.max(1)))
            }
            Err(other) => Err(other),
        }
    }

    fn read(&mut self) -> Result<RunFile> {
        let header = self.take()?;
        if header != format!("# {SCHEMA}") {
            return argument(if header.starts_with("# chronos-run/") {
                format!("this build reads {SCHEMA}, not {}", &header[2..])
            } else {
                format!("expected # {SCHEMA}")
            });
        }
        let name = self.rest("name")?;
        require_text("name", name)?;
        let provenance = fields(
            self.rest("provenance")?,
            &["revision", "source", "java"],
            &[],
        )?;
        let written = Provenance {
            revision: provenance["revision"].into(),
            source: provenance["source"].into(),
            java: provenance["java"].into(),
        };
        let setup = self.take()?;
        let (lab, cluster) = if let Some(lab_header) = setup.strip_prefix("setup lab ") {
            let lab_setup = lab_script::parse_header(lab_header)?;
            let again = lab_script::header(&lab_setup);
            if again != lab_header {
                return argument(format!(
                    "the lab header is not written as this build writes it: {again}"
                ));
            }
            let cluster = lab_setup.cluster_setup()?;
            (Some(lab_setup), cluster)
        } else if setup == "setup cluster" {
            (None, self.cluster_setup()?)
        } else {
            return argument("expected setup lab HEADER or setup cluster");
        };
        let mut controls: Vec<Control<Raft>> = Vec::new();
        let mut run: i64 = 0;
        while !self.peek()?.starts_with("end ") {
            let line = self.take()?;
            let control = control(line)?;
            require_runnable(&control, cluster.nodes())?;
            let at = control.at().ticks() as i64;
            if at < run {
                return argument(format!(
                    "a control given at t={run} cannot take effect at t={at}"
                ));
            }
            if let Control::Run(to) = &control {
                if matches!(controls.last(), Some(Control::Run(_))) {
                    return argument("two runs in a row are written as one");
                }
                run = to.ticks() as i64;
            }
            controls.push(control);
        }
        let end = fields(self.rest("end")?, &["t", "events"], &[])?;
        let end_tick = number(end["t"])?;
        if end_tick != run {
            return argument(format!("the run ends at its last run's tick, t={run}"));
        }
        let drawn = fields(self.rest("draws")?, &["link", "node", "clock", "disk"], &[])?;
        let counted = [
            number(drawn["link"])?,
            number(drawn["node"])?,
            number(drawn["clock"])?,
            number(drawn["disk"])?,
        ];
        if counted.iter().any(|&count| count < 0) {
            return argument("Draws are counted from 0");
        }
        let draws = StreamDraws {
            link: counted[0] as u64,
            node: counted[1] as u64,
            clock: counted[2] as u64,
            disk: counted[3] as u64,
        };
        let kind = self.take()?;
        let full = kind.starts_with("trace ");
        if !full && !kind.starts_with("digest ") {
            return argument("expected trace lines=N sha256=HEX or digest lines=N sha256=HEX");
        }
        let traced = fields(
            &kind[kind.find(' ').map_or(kind.len(), |at| at + 1)..],
            &["lines", "sha256"],
            &[],
        )?;
        let count = int(number(traced["lines"])?)?;
        let trace_digest = traced["sha256"];
        if trace_digest.len() != 64
            || !trace_digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return argument("a SHA-256 is 64 lowercase hexadecimal digits");
        }
        let mut trace = None;
        if full {
            let found = self.lines.len() - self.next;
            if found as i64 != count as i64 {
                return argument(format!("expected {count} trace lines, found {found}"));
            }
            let lines: Vec<String> = self.lines[self.next..]
                .iter()
                .map(|line| line.to_string())
                .collect();
            let first = format!("# {} scenario={name} ", trace_format::SCHEMA);
            if !lines.first().is_some_and(|line| line.starts_with(&first)) {
                if lines.is_empty() {
                    // Java's getFirst() on an empty list.
                    return Err(Error::State("NoSuchElementException".into()));
                }
                return argument(format!(
                    "the trace starts with # {} scenario={name}",
                    trace_format::SCHEMA
                ));
            }
            trace = Some(lines);
            self.next = self.lines.len();
        } else if self.next != self.lines.len() {
            return argument("nothing follows the digest but the file's sha256");
        }
        RunFile::new(
            name.to_string(),
            written,
            lab,
            cluster,
            controls,
            end_tick,
            number(end["events"])?,
            draws,
            // A negative count is refused by the constructor, as Java's int is.
            usize::try_from(count).unwrap_or(0),
            trace_digest.to_string(),
            trace,
        )
    }

    fn cluster_setup(&mut self) -> Result<ClusterSetup> {
        let start = self.next;
        let mut nodes = Vec::new();
        let mut rows = Vec::new();
        while self.peek()?.starts_with("links ") {
            let parts = text::split_all(self.rest("links")?, ' ');
            if parts.len() != 2 {
                return argument("expected links NODE LATENCIES");
            }
            nodes.push(node(parts[0])?);
            rows.push(parts[1]);
        }
        if nodes.is_empty() {
            return argument("a cluster setup starts with a links line per node");
        }
        let mut links = Vec::new();
        for (from, row) in rows.iter().enumerate() {
            let cells = text::split_all(row, ',');
            if cells.len() != nodes.len() {
                return argument(format!(
                    "links {} needs {} cells, one per node",
                    nodes[from],
                    nodes.len()
                ));
            }
            for (to, cell) in cells.iter().enumerate() {
                if *cell == "-" {
                    continue;
                }
                if to == from {
                    return argument("a node has no link to itself: write -");
                }
                links.push(Link::new(nodes[from], nodes[to], number(cell)?)?);
            }
        }
        let spares = if self.peek()?.starts_with("spares ") {
            node_list(self.rest("spares")?)?
        } else {
            Vec::new()
        };
        let mut clients: BTreeMap<NodeId, SetupClient> = BTreeMap::new();
        while self.peek()?.starts_with("client ") {
            let parts = text::split_at_most(self.rest("client")?, ' ', 2);
            let client = node(parts[0])?;
            let policy = policy(parts.get(1).copied().unwrap_or(""))?;
            let mut operations = Vec::new();
            while self.peek()?.starts_with("operation ") {
                let operation = text::split_at_most(self.rest("operation")?, ' ', 2);
                if operation.len() != 2 || node(operation[0])? != client {
                    return argument(format!("expected operation {client} TEXT"));
                }
                require_text("operation", operation[1])?;
                operations.push(operation[1].to_string());
            }
            if clients
                .last_key_value()
                .is_some_and(|(&last, _)| last >= client)
            {
                return argument("clients are written once each, in node order");
            }
            clients.insert(client, SetupClient { operations, policy });
        }
        let config = config(self.rest("config")?)?;
        let conditions = conditions(self.rest("conditions")?)?;
        let setup = ClusterSetup::new(nodes, links, config, conditions, clients, &spares)?;
        let written = setup_lines(&setup)?;
        if written
            .iter()
            .map(String::as_str)
            .ne(self.lines[start..self.next].iter().copied())
        {
            return argument("the setup is not written as this build writes it");
        }
        if let Err(unbuildable) = RaftCluster::of(&setup) {
            return match unbuildable {
                Error::Argument(message) => {
                    argument(format!("the setup does not build a cluster: {message}"))
                }
                other => Err(other),
            };
        }
        Ok(setup)
    }

    fn take(&mut self) -> Result<&'a str> {
        let line = self.peek()?;
        self.next += 1;
        Ok(line)
    }

    fn peek(&self) -> Result<&'a str> {
        match self.lines.get(self.next) {
            Some(line) => Ok(line),
            None => argument("the file ends too early"),
        }
    }

    fn rest(&mut self, keyword: &str) -> Result<&'a str> {
        let line = self.take()?;
        match line
            .strip_prefix(keyword)
            .and_then(|rest| rest.strip_prefix(' '))
        {
            Some(rest) => Ok(rest),
            None => argument(format!("expected {keyword}")),
        }
    }
}

/// A control the network would refuse fails a replay where a file has nothing wrong in its form: the node it is given
/// to must be one of the setup's, and a partition must leave a node on the other side.
fn require_runnable(control: &Control<Raft>, nodes: &[NodeId]) -> Result<()> {
    let given: Vec<NodeId> = match control {
        Control::Run(_) | Control::Heal(_) => Vec::new(),
        Control::Crash(_, node)
        | Control::Recover(_, node)
        | Control::Clock(_, node, _)
        | Control::Input(_, node, _) => vec![*node],
        Control::Partition(_, side) => side.clone(),
    };
    for node in given {
        if !nodes.contains(&node) {
            return argument(format!("the setup has no node {node}"));
        }
    }
    if let Control::Partition(_, side) = control {
        if side.len() == nodes.len() {
            return argument("a partition must leave a node on the other side");
        }
    }
    Ok(())
}

fn policy(source: &str) -> Result<ClientPolicy> {
    let fields = fields(
        source,
        &["mode", "reads", "window", "start", "timeout"],
        &["home", "keepalive", "after", "retried", "fifo", "seen"],
    )?;
    let mut session = None;
    if ["keepalive", "after", "retried"]
        .iter()
        .any(|key| fields.contains_key(key))
    {
        if !fields.contains_key("keepalive") || !fields.contains_key("after") {
            return argument("a session needs keepalive=TICKS and after=stop|reregister");
        }
        let keep_alive = number(fields["keepalive"])?;
        let after = AfterExpiry::parse(fields["after"])?;
        let retried = on(&fields, "retried")?;
        session = Some(SessionPolicy::new(keep_alive, after)?.with_retries(retried));
    }
    let mode = Mode::parse(fields["mode"])?;
    let reads = ReadMode::parse(fields["reads"])?;
    let home = match fields.get("home") {
        Some(home) => Some(node(home)?),
        None => None,
    };
    let window = int(number(fields["window"])?)?;
    let start = number(fields["start"])?;
    let timeout = number(fields["timeout"])?;
    let fifo = on(&fields, "fifo")?;
    let seen = on(&fields, "seen")?;
    ClientPolicy::new(
        mode, reads, home, window, start, timeout, session, fifo, seen,
    )
}

/// Java's chain of `with` calls: each one checks the configuration so far, so the first refusal is Java's.
fn config(source: &str) -> Result<RaftConfig> {
    let fields = fields(
        source,
        &["timeout", "heartbeat"],
        &[
            "prevote",
            "checkquorum",
            "leasevote",
            "snapshot",
            "chunk",
            "expiry",
            "maxsessions",
            "lease",
            "batchreads",
            "anchor",
            "disk",
            "persist",
            "torn",
        ],
    )?;
    let timeout = text::split_all(fields["timeout"], '-');
    if timeout.len() != 2 {
        return argument("expected timeout=MIN-MAX");
    }
    if fields.get("persist").is_some_and(|value| *value != "later") {
        return argument("expected persist=later or nothing (first is written as nothing)");
    }
    let min = number(timeout[0])?;
    let max = number(timeout[1])?;
    let heartbeat = number(fields["heartbeat"])?;
    let mut config = RaftConfig::new(min, max, heartbeat)?;
    config.pre_vote = on(&fields, "prevote")?;
    config = config.checked()?;
    config.check_quorum = on(&fields, "checkquorum")?;
    config = config.checked()?;
    config.vote_lease = on(&fields, "leasevote")?;
    config = config.checked()?;
    config.snapshot_threshold = int(count(&fields, "snapshot")?)?;
    config = config.checked()?;
    config.snapshot_chunk = int(count(&fields, "chunk")?)?;
    config = config.checked()?;
    config.session_timeout = count(&fields, "expiry")?;
    config = config.checked()?;
    config.max_sessions = int(count(&fields, "maxsessions")?)?;
    config = config.checked()?;
    config.lease_bound = int(count(&fields, "lease")?)?;
    config = config.checked()?;
    config.batch_reads = on(&fields, "batchreads")?;
    config = config.checked()?;
    config.snapshot_anchor = on(&fields, "anchor")?;
    config = config.checked()?;
    config.disk_delay = int(count(&fields, "disk")?)?;
    config = config.checked()?;
    config.persist_later = fields.contains_key("persist");
    config = config.checked()?;
    config.torn_writes = on(&fields, "torn")?;
    config.checked()
}

fn conditions(source: &str) -> Result<NetworkConditions> {
    let fields = fields(
        source,
        &["rng", "seed", "jitter", "loss"],
        &["drift", "bandwidth"],
    )?;
    if fields["rng"] != RNG {
        return argument(format!(
            "this build draws from {RNG} only, not {}",
            fields["rng"]
        ));
    }
    let seed = number(fields["seed"])?;
    let jitter = number(fields["jitter"])?;
    let loss = int(number(fields["loss"])?)?;
    let drift = int(count(&fields, "drift")?)?;
    let bandwidth = int(count(&fields, "bandwidth")?)?;
    NetworkConditions::new(seed, jitter, loss, drift, bandwidth)
}

/// An optional count: absent is 0; present, a positive number (0 is written as nothing).
fn count(fields: &Fields, key: &str) -> Result<i64> {
    let Some(value) = fields.get(key) else {
        return Ok(0);
    };
    let value = number(value)?;
    if value < 1 {
        return argument(format!("{key}=0 is written as nothing"));
    }
    Ok(value)
}

/// An optional switch: absent is off; present, `on` (off is written as nothing).
fn on(fields: &Fields, key: &str) -> Result<bool> {
    match fields.get(key) {
        None => Ok(false),
        Some(&"on") => Ok(true),
        Some(_) => argument(format!("expected {key}=on or nothing")),
    }
}

fn control(line: &str) -> Result<Control<Raft>> {
    if let Some(tick_text) = line.strip_prefix("run ") {
        return Ok(Control::Run(tick(tick_text)?));
    }
    let words = text::split_at_most(line, ' ', 3);
    if words.len() < 2 {
        return argument("expected run t=T or t=T CONTROL");
    }
    let at = tick(words[0])?;
    let given = words.get(2).copied().unwrap_or("");
    let pair = text::split_all(given, ' ');
    let input = |node: NodeId, body: RaftBody| Control::Input(at, node, Rc::new(body));
    let control = match words[1] {
        "crash" => Control::Crash(at, node(given)?),
        "recover" => Control::Recover(at, node(given)?),
        "partition" => {
            let mut side = node_list(given)?;
            side.sort();
            side.dedup();
            Control::Partition(at, side)
        }
        "heal" => {
            if words.len() != 2 {
                return argument("heal takes no argument");
            }
            Control::Heal(at)
        }
        "clock" => {
            let node = node(pair_of(&pair, 0)?)?;
            let rate = int(number(pair_of(&pair, 1)?)?)?;
            require_rate(rate.into())?;
            Control::Clock(at, node, rate as u32)
        }
        "command" => {
            let target = text::split_at_most(given, ' ', 2);
            if target.len() != 2 {
                return argument("expected command NODE TEXT");
            }
            require_text("command", target[1])?;
            input(
                node(target[0])?,
                RaftBody::ClientCommand {
                    command: target[1].to_string(),
                },
            )
        }
        "transfer" => {
            let from = node(pair_of(&pair, 0)?)?;
            let target = pair_of(&pair, 1)?;
            if target == AUTO {
                input(from, RaftBody::AutoTransfer)
            } else {
                input(
                    from,
                    RaftBody::TransferLeadership {
                        target: node(target)?,
                    },
                )
            }
        }
        "add" => {
            let from = node(pair_of(&pair, 0)?)?;
            let server = node(pair_of(&pair, 1)?)?;
            input(from, RaftBody::Change(MembershipChange::AddServer(server)))
        }
        "remove" => {
            let from = node(pair_of(&pair, 0)?)?;
            let server = node(pair_of(&pair, 1)?)?;
            input(
                from,
                RaftBody::Change(MembershipChange::RemoveServer(server)),
            )
        }
        "joint" => {
            let from = node(pair_of(&pair, 0)?)?;
            let target = Membership::of(node_list(pair_of(&pair, 1)?)?);
            input(from, RaftBody::Change(MembershipChange::joint(target)?))
        }
        "catch-up" => {
            let from = node(pair_of(&pair, 0)?)?;
            let server = node(pair_of(&pair, 1)?)?;
            input(from, RaftBody::CatchUp { server })
        }
        other => return argument(format!("unknown control {other}")),
    };
    if self::line(&control)? != line {
        return argument("the control is not written as this build writes it");
    }
    Ok(control)
}

fn pair_of<'t>(pair: &[&'t str], index: usize) -> Result<&'t str> {
    if pair.len() != 2 {
        return argument("expected two words after the control");
    }
    Ok(pair[index])
}

/// Fields `key=value` separated by single spaces: the required ones and any of the optional ones, once.
fn fields<'t>(source: &'t str, required: &[&str], optional: &[&str]) -> Result<Fields<'t>> {
    let mut fields = Fields::new();
    for token in text::split_all(source, ' ') {
        let pair = text::split_at_most(token, '=', 2);
        let known = pair.len() == 2
            && !pair[1].is_empty()
            && (required.contains(&pair[0]) || optional.contains(&pair[0]));
        if !known || fields.insert(pair[0], pair[1]).is_some() {
            return argument(format!("unexpected or repeated field '{token}'"));
        }
    }
    for key in required {
        if !fields.contains_key(key) {
            return argument(format!("missing {key}="));
        }
    }
    Ok(fields)
}

/// A whole number written as Java writes it: no sign but a minus, no leading zeros.
fn number(source: &str) -> Result<i64> {
    let value = java_parse_long(source)
        .ok_or_else(|| Error::Argument(format!("expected a number, not '{source}'")))?;
    if value.to_string() != source {
        return argument(format!("expected {value}, not '{source}'"));
    }
    Ok(value)
}

/// Java's `Long.parseLong`: an optional sign, then ASCII digits, within range.
fn java_parse_long(source: &str) -> Option<i64> {
    let digits = source
        .strip_prefix('-')
        .or_else(|| source.strip_prefix('+'))
        .unwrap_or(source);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    source.parse::<i64>().ok()
}

fn tick(token: &str) -> Result<SimTime> {
    let Some(ticks) = token.strip_prefix("t=") else {
        return argument(format!("expected t=TICK, not {token}"));
    };
    SimTime::new(number(ticks)?)
}

fn node(token: &str) -> Result<NodeId> {
    let digits = token.strip_prefix('n').unwrap_or("");
    let well_formed = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !digits.starts_with('0');
    if !well_formed {
        return argument(format!("expected a node like n3, not '{token}'"));
    }
    match digits.parse::<i32>() {
        Ok(number) => NodeId::new(number.into()),
        // Java's Integer.parseInt on a number past int.
        Err(_) => argument(format!("For input string: \"{digits}\"")),
    }
}

fn node_list(source: &str) -> Result<Vec<NodeId>> {
    text::split_all(source, ',').into_iter().map(node).collect()
}

#[cfg(test)]
#[path = "run_file_tests.rs"]
mod tests;
