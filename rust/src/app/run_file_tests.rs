//! Java's `RunFileTest` (ADR-0039), case for case: a run file's text, its strict reading, its replay from data alone,
//! and what the laboratory can open.

use super::*;
use crate::consensus::{AfterExpiry, Mode, RaftClient, ReadMode, SessionPolicy};
use crate::network::Topology;

const N1: NodeId = NodeId::of(1);
const N2: NodeId = NodeId::of(2);
const N3: NodeId = NodeId::of(3);
const N4: NodeId = NodeId::of(4);

fn build() -> Provenance {
    Provenance {
        revision: "r1".into(),
        source: "s1".into(),
        java: "25".into(),
    }
}

fn provenance(revision: &str, source: &str, java: &str) -> Provenance {
    Provenance {
        revision: revision.into(),
        source: source.into(),
        java: java.into(),
    }
}

fn config() -> RaftConfig {
    RaftConfig::new(20, 40, 8).unwrap()
}

fn t(ticks: u64) -> SimTime {
    SimTime::at(ticks)
}

fn command(text: &str) -> RaftBody {
    RaftBody::ClientCommand {
        command: text.into(),
    }
}

fn three() -> RaftCluster {
    RaftCluster::new(
        Topology::full_mesh(3, 2).unwrap(),
        config(),
        NetworkConditions::FIXED,
    )
    .unwrap()
}

/// Three servers, two ticks apart, exact clocks, no loss: a command given at t=0 for t=50, a run to t=60, a crash of
/// n2 given then, and a run to t=100.
fn tiny() -> RaftCluster {
    let mut cluster = three();
    let network = cluster.network_mut();
    network.schedule_input(t(50), N1, command("x=1")).unwrap();
    network.run_until(t(60), 100_000).unwrap();
    network.schedule_crash(t(60), N2).unwrap();
    network.run_until(t(100), 100_000).unwrap();
    cluster
}

fn lines_of(text: &str) -> Vec<String> {
    text::lines(text).into_iter().map(String::from).collect()
}

fn body_of(text: &str) -> String {
    text[..text.rfind("sha256 ").unwrap()].to_string()
}

fn resealed(body: &str) -> String {
    format!("{body}sha256 {}\n", sha256_hex(body))
}

fn refusal(text: &str) -> String {
    match RunFile::parse(text) {
        Err(Error::Argument(message)) => message,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_run_is_written_as_its_setup_calls_and_trace() {
    let cluster = tiny();
    let network = cluster.network();
    let file = RunFile::of("tiny", &cluster, &build(), true).unwrap();
    let lines = lines_of(&file.format().unwrap());
    let trace = trace_of("tiny", network).unwrap();
    let expected = vec![
        "# chronos-run/1".to_string(),
        "name tiny".into(),
        "provenance revision=r1 source=s1 java=25".into(),
        "setup cluster".into(),
        "links n1 -,2,2".into(),
        "links n2 2,-,2".into(),
        "links n3 2,2,-".into(),
        "config timeout=20-40 heartbeat=8".into(),
        "conditions rng=splitmix64 seed=0 jitter=0 loss=0".into(),
        "t=50 command n1 x=1".into(),
        "run t=60".into(),
        "t=60 crash n2".into(),
        "run t=100".into(),
        format!("end t=100 events={}", network.events()),
        format!(
            "draws link=0 node={} clock=0 disk=0",
            network.stream_draws().node
        ),
        format!(
            "trace lines={} sha256={}",
            trace.len(),
            sha256_hex(&text(&trace))
        ),
    ];
    assert_eq!(expected, lines[..16]);
    // The trace: its header, every event, and the footer with the network's own count of events.
    assert_eq!(trace, lines[16..16 + trace.len()]);
    assert_eq!(
        "# chronos-trace/4 scenario=tiny nodes=3 links=6 rng=splitmix64 seed=0 jitter=0 loss=0",
        trace[0]
    );
    assert!(trace
        .last()
        .unwrap()
        .starts_with(&format!("# horizon t=100 events={} ", network.events())));
    assert!(trace.contains(&"t=50 INPUT n1 ClientCommand[command=x=1]".to_string()));
    assert!(trace.contains(&"t=60 CRASH n2".to_string()));
    // Every draw is an election timeout: no jitter, loss, drift, or disk.
    assert_eq!(network.draws(), network.stream_draws().node);
    // The last line is the SHA-256 of everything before it, as sha256sum computes it.
    let written = file.format().unwrap();
    let body = body_of(&written);
    assert_eq!(
        vec![format!("sha256 {}", sha256_hex(&body))],
        lines[16 + trace.len()..]
    );
    // Without the trace, only its count and SHA-256 remain, and the rest of the file is the same.
    let digest = lines_of(&file.without_trace().format().unwrap());
    assert_eq!(lines[..15], digest[..15]);
    assert_eq!(
        format!(
            "digest lines={} sha256={}",
            trace.len(),
            sha256_hex(&text(&trace))
        ),
        digest[15]
    );
    assert_eq!(17, digest.len());
}

#[test]
fn a_file_read_back_replays_to_the_recorded_trace() {
    let cluster = tiny();
    let file = RunFile::of("tiny", &cluster, &build(), true).unwrap();
    let read = RunFile::parse(&file.format().unwrap()).unwrap();
    assert_eq!(file, read);
    // Windows line endings read the same.
    assert_eq!(
        file,
        RunFile::parse(&file.format().unwrap().replace('\n', "\r\n")).unwrap()
    );
    let replayed = read.replay().unwrap();
    assert!(read.matches(&replayed));
    assert_eq!(trace_of("tiny", cluster.network()).unwrap(), replayed.trace);
    assert_eq!(
        cluster.network().events(),
        replayed.cluster.network().events()
    );
    assert_eq!(
        cluster.network().controls().unwrap(),
        replayed.cluster.network().controls().unwrap()
    );
    assert_eq!(
        format!(
            "match: {} trace lines, sha256 {}",
            file.trace_lines, file.trace_digest
        ),
        read.compare(&replayed)
    );
    // A file with its digest alone replays to the same SHA-256.
    let digest = RunFile::parse(&file.without_trace().format().unwrap()).unwrap();
    assert_eq!(None, digest.trace);
    assert!(digest.matches(&digest.replay().unwrap()));
    // Writing again gives the same text: nothing in a file depends on when or where it was written.
    assert_eq!(
        file.format().unwrap(),
        RunFile::of("tiny", &tiny(), &build(), true)
            .unwrap()
            .format()
            .unwrap()
    );
}

/// A file of four servers with these calls and a placeholder trace, for reading and writing only.
fn with_controls(controls: Vec<Control<Raft>>, end: i64) -> RunFile {
    let cluster = RaftCluster::new(
        Topology::full_mesh(4, 1).unwrap(),
        config(),
        NetworkConditions::FIXED,
    )
    .unwrap();
    let trace = vec![
        "# chronos-trace/4 scenario=calls nodes=4".to_string(),
        format!("# horizon t={end}"),
    ];
    RunFile::new(
        "calls".into(),
        build(),
        None,
        cluster.setup().clone(),
        controls,
        end,
        0,
        StreamDraws::default(),
        2,
        sha256_hex(&text(&trace)),
        Some(trace),
    )
    .unwrap()
}

#[test]
fn every_control_and_input_has_one_line() {
    let t5 = t(5);
    let input = |body: RaftBody| Control::Input(t5, N1, Rc::new(body));
    let controls: Vec<Control<Raft>> = vec![
        Control::Crash(t5, N1),
        Control::Recover(t5, N1),
        Control::Partition(t5, vec![N1, N3]),
        Control::Heal(t5),
        Control::Clock(t5, N2, 500),
        input(command("x = 1")),
        input(RaftBody::TransferLeadership { target: N2 }),
        input(RaftBody::AutoTransfer),
        input(RaftBody::Change(MembershipChange::AddServer(N4))),
        input(RaftBody::Change(MembershipChange::RemoveServer(N3))),
        input(RaftBody::Change(
            MembershipChange::joint(Membership::of([N2, N4, N3])).unwrap(),
        )),
        input(RaftBody::CatchUp { server: N4 }),
        Control::Run(t(7)),
    ];
    let written: Vec<String> = controls.iter().map(|c| line(c).unwrap()).collect();
    assert_eq!(
        vec![
            "t=5 crash n1",
            "t=5 recover n1",
            "t=5 partition n1,n3",
            "t=5 heal",
            "t=5 clock n2 500",
            "t=5 command n1 x = 1",
            "t=5 transfer n1 n2",
            "t=5 transfer n1 auto",
            "t=5 add n1 n4",
            "t=5 remove n1 n3",
            "t=5 joint n1 n2,n3,n4",
            "t=5 catch-up n1 n4",
            "run t=7"
        ],
        written
    );
    // The laboratory's actions are written with the same words.
    let actions = [
        LabAction::Crash(t5, N1),
        LabAction::Recover(t5, N1),
        LabAction::partition(t5, &[N3, N1]).unwrap(),
        LabAction::Heal(t5),
        LabAction::clock(t5, N2, 500).unwrap(),
        LabAction::command(t5, N1, "x = 1").unwrap(),
        LabAction::Transfer(t5, N1, N2),
        LabAction::AutoTransfer(t5, N1),
        LabAction::AddServer(t5, N1, N4),
        LabAction::RemoveServer(t5, N1, N3),
    ];
    let lab: Vec<String> = actions.iter().map(LabAction::line).collect();
    assert_eq!(lab, written[..10]);
    // Each line reads back as the control it was written from.
    let file = with_controls(controls.clone(), 7);
    assert_eq!(
        controls,
        RunFile::parse(&file.format().unwrap()).unwrap().controls
    );
}

fn every_option() -> RaftConfig {
    let mut every = RaftConfig::new(30, 60, 10).unwrap();
    every.pre_vote = true;
    every.check_quorum = true;
    every.vote_lease = true;
    every.snapshot_threshold = 8;
    every.snapshot_chunk = 4;
    every.session_timeout = 60;
    every.max_sessions = 3;
    every.lease_bound = 1100;
    every.batch_reads = true;
    every.snapshot_anchor = true;
    every.disk_delay = 4;
    every.persist_later = true;
    every.torn_writes = true;
    every.checked().unwrap()
}

#[test]
fn clients_and_every_option_are_written_as_the_lab_writes_them() {
    let every = every_option();
    let config_line = config_text(&every);
    assert_eq!(
        "timeout=30-60 heartbeat=10 prevote=on checkquorum=on leasevote=on snapshot=8 chunk=4 expiry=60 \
         maxsessions=3 lease=1100 batchreads=on anchor=on disk=4 persist=later torn=on",
        config_line
    );
    // Every option is written with the lab header's key and value, in the lab header's order.
    let header = lab_script::header(
        &LabSetup {
            nodes: 5,
            latency: 2,
            config: every,
            conditions: NetworkConditions::FIXED,
            clients: 3,
            reads: ReadMode::ReadIndex,
            window: 1,
            spares: 0,
            fifo: false,
            regions: String::new(),
            far: 2,
            seen: false,
        }
        .checked()
        .unwrap(),
    );
    let mut from = 0;
    for token in config_line.split(' ') {
        let at = header[from..]
            .find(&format!(" {token}"))
            .unwrap_or_else(|| panic!("{token} not in {header} after {from}"))
            + from;
        from = at;
    }
    let conditions = NetworkConditions::new(4, 2, 50, 30, 5).unwrap();
    assert_eq!(
        "rng=splitmix64 seed=4 jitter=2 loss=50 drift=30 bandwidth=5",
        conditions_text(&conditions)
    );

    // A client with every field, and one with the fewest; operations in order after their client.
    let full = ClientPolicy::of(Mode::ExactlyOnce, 10, 30)
        .unwrap()
        .reading_at_in(N2, ReadMode::Serializable)
        .unwrap()
        .with_window(4)
        .unwrap()
        .with_session(Some(
            SessionPolicy::new(20, AfterExpiry::Reregister)
                .unwrap()
                .with_retries(true),
        ))
        .unwrap()
        .with_fifo(true)
        .unwrap()
        .with_seen(true)
        .unwrap();
    let least = ClientPolicy::of(Mode::AtMostOnce, 1, 40).unwrap();
    assert_eq!(
        "mode=exactly-once reads=serializable home=n2 window=4 start=10 timeout=30 keepalive=20 after=reregister \
         retried=on fifo=on seen=on",
        policy_text(&full)
    );
    assert_eq!(
        "mode=at-most-once reads=read-index window=1 start=1 timeout=40",
        policy_text(&least)
    );
    let servers = [N1, N2, N3];
    let clients = BTreeMap::from([
        (N4, RaftClient::new(&servers, &["x=1", "?x"], full).unwrap()),
        (
            NodeId::of(5),
            RaftClient::new(&servers, &[], least).unwrap(),
        ),
    ]);
    let mut cluster = RaftCluster::with_clients(
        Topology::full_mesh(5, 2).unwrap(),
        every,
        conditions,
        clients,
    )
    .unwrap();
    cluster.network_mut().run_until(t(30), 100_000).unwrap();
    let file = RunFile::of("clients", &cluster, &build(), false).unwrap();
    let setup = setup_lines(cluster.setup()).unwrap();
    assert_eq!(
        vec![
            format!("client n4 {}", policy_text(&full)),
            "operation n4 x=1".into(),
            "operation n4 ?x".into(),
            format!("client n5 {}", policy_text(&least)),
            format!("config {config_line}"),
            "conditions rng=splitmix64 seed=4 jitter=2 loss=50 drift=30 bandwidth=5".into(),
        ],
        setup[5..11]
    );
    let read = RunFile::parse(&file.format().unwrap()).unwrap();
    assert_eq!(*cluster.setup(), read.cluster);
    assert!(read.matches(&read.replay().unwrap()));
    // The same fields in another order are refused: a setup has one written form.
    let body = body_of(&file.format().unwrap());
    let swapped = body.replace(
        "client n5 mode=at-most-once reads=read-index",
        "client n5 reads=read-index mode=at-most-once",
    );
    assert!(
        refusal(&resealed(&swapped)).contains("the setup is not written as this build writes it")
    );
}

#[test]
fn anything_changed_unknown_or_out_of_place_is_refused() {
    let written = RunFile::of("tiny", &tiny(), &build(), true)
        .unwrap()
        .format()
        .unwrap();
    let body = body_of(&written);
    // One character changed anywhere is refused before anything is read.
    let changed = written.replacen("t=60 crash n2", "t=60 crash n3", 1);
    assert!(refusal(&changed).contains("the file changed after it was written"));
    assert!(refusal(&written[..written.len() - 1]).contains("ends with a line break"));
    assert!(refusal(&format!("{written}extra\n")).contains("expected the file's sha256 last"));
    // Resealed with a correct SHA-256, a line out of form is still refused, with its number.
    let refused = |from: &str, to: &str| refusal(&resealed(&body.replace(from, to)));
    assert!(refused("# chronos-run/1", "# chronos-run/2")
        .contains("Line 1: this build reads chronos-run/1, not chronos-run/2"));
    assert!(refused("heartbeat=8", "heartbeat=8 prevote=off").starts_with("Line 8:"));
    assert!(refused("heartbeat=8", "heartbeat=8 color=red")
        .contains("unexpected or repeated field 'color=red'"));
    assert!(refused("heartbeat=8", "heartbeat=8 persist=first").starts_with("Line 8:"));
    assert!(refused("seed=0", "seed=00").contains("Line 9: expected 0, not '00'"));
    assert!(refused("rng=splitmix64", "rng=xoshiro").contains("draws from splitmix64 only"));
    assert!(refused("run t=60\n", "run t=55\nrun t=60\n")
        .contains("two runs in a row are written as one"));
    assert!(refused("t=60 crash n2", "t=59 crash n2")
        .contains("Line 12: a control given at t=60 cannot take effect at t=59"));
    assert!(refused("t=60 crash n2", "t=60 crash n2 now").contains("expected a node like n3"));
    assert!(refused("t=60 crash n2", "t=60 explode n2").contains("unknown control explode"));
    assert!(refused("end t=100", "end t=90").contains("the run ends at its last run's tick"));
    assert!(refused("links n3 2,2,-", "links n3 2,2,2").contains("a node has no link to itself"));
    assert!(refused("trace lines=", "trace lines=1").starts_with("Line 16:"));
    assert!(refused("setup cluster", "setup lab # chronos-lab/1 nodes=3").starts_with("Line 4:"));
    assert!(refused("end t=100 events=", "end t=100 t=100 events=")
        .contains("Line 14: unexpected or repeated field 't=100'"));
    // The trace names the run as the file does.
    assert!(refused("name tiny\n", "name other\n")
        .contains("the trace starts with # chronos-trace/4 scenario=other"));
    let digest = RunFile::of("tiny", &tiny(), &build(), false)
        .unwrap()
        .format()
        .unwrap();
    let digest_body = body_of(&digest);
    assert!(refusal(&resealed(&format!("{digest_body}t=0 NOTE\n")))
        .contains("nothing follows the digest"));
    assert!(refused("t=60 crash n2", "t=60 partition n3,n1")
        .contains("Line 12: the control is not written as this build writes it"));
    // Every provenance field is written, the Java version too (the plan audit's X12).
    assert!(refused(" java=25\n", "\n").contains("Line 3: missing java="));
    // The trace's lines are held to the trace's SHA-256 even in a resealed file (the plan audit's X11).
    let edited = body.replace("t=60 CRASH n2\n", "t=60 CRASH n3\n");
    assert!(edited != body && refusal(&resealed(&edited)).contains("The trace has "));
}

#[test]
fn a_replay_that_differs_says_where() {
    let file = RunFile::of("tiny", &tiny(), &build(), true).unwrap();
    let mut trace = file.trace.clone().unwrap();
    let crash = trace
        .iter()
        .position(|line| line == "t=60 CRASH n2")
        .unwrap();
    trace[crash] = "t=60 CRASH n3".into();
    let other = RunFile::new(
        "tiny".into(),
        build(),
        None,
        file.cluster.clone(),
        file.controls.clone(),
        file.end,
        file.events,
        file.draws,
        trace.len(),
        sha256_hex(&text(&trace)),
        Some(trace.clone()),
    )
    .unwrap();
    let replayed = other.replay().unwrap();
    assert!(!other.matches(&replayed));
    assert_eq!(
        format!(
            "mismatch at trace line {}: recorded 't=60 CRASH n3', replayed 't=60 CRASH n2'",
            crash + 1
        ),
        other.compare(&replayed)
    );
    let digest = other.without_trace();
    assert_eq!(
        format!(
            "mismatch: recorded {} trace lines with sha256 {}, replayed {} with sha256 {}",
            trace.len(),
            digest.trace_digest,
            trace.len(),
            file.trace_digest
        ),
        digest.compare(&digest.replay().unwrap())
    );
    // A replay may not run more events than the recorded run did: one that would, stops. With one event recorded the
    // budget is one, and three servers start at t=0.
    let fewer = RunFile::new(
        "tiny".into(),
        build(),
        None,
        file.cluster.clone(),
        file.controls.clone(),
        file.end,
        1,
        file.draws,
        file.trace_lines,
        file.trace_digest.clone(),
        None,
    )
    .unwrap();
    let stopped = fewer.replay().unwrap();
    assert_eq!(
        Some("t=0: Event budget exhausted; events remain".to_string()),
        stopped.stopped
    );
    assert_eq!(
        "stopped at t=0: Event budget exhausted; events remain",
        fewer.compare(&stopped)
    );
    assert!(!fewer.matches(&stopped));
    // A replay that stopped never matches, even one whose digest and counts were the recorded ones (RY5).
    let faithful = file.replay().unwrap();
    assert!(file.matches(&faithful));
    let forged = Replayed {
        cluster: faithful.cluster,
        trace: file.trace.clone().unwrap(),
        digest: file.trace_digest.clone(),
        stopped: Some("t=0: stopped".into()),
    };
    assert!(!file.matches(&forged));
    let stopped_forged = Replayed {
        cluster: stopped.cluster,
        trace: file.trace.clone().unwrap(),
        digest: file.trace_digest.clone(),
        stopped: Some("t=0: stopped".into()),
    };
    assert!(!file.matches(&stopped_forged));
    let honest = Replayed {
        stopped: None,
        ..forged
    };
    assert!(file.matches(&honest));
    // Who wrote it: this build, another, or a build that cannot be compared.
    assert_eq!(
        "written by this build",
        file.written_by(&provenance("r2", "s1", "26"))
    );
    assert_eq!(
        "written by another build (sources s1, revision r1)",
        file.written_by(&provenance("r1", "s2", "25"))
    );
    assert_eq!(
        "written by a build that cannot be compared (sources s1)",
        file.written_by(&provenance("r1", UNKNOWN, "25"))
    );
}

/// n1 cut off from t=0, and a heal given at t=0 for t=25, before any run. Given at t=0, the heal sits ahead of n1's
/// two vote requests in tick 25's queue, so they are delivered; given at t=25 after the run reached it, as the trace's
/// own line would place it, it comes after them, and the partition drops them.
#[test]
fn controls_given_ahead_need_the_tick_they_were_given() {
    let mut cluster = three();
    let network = cluster.network_mut();
    network.schedule_partition(SimTime::ZERO, &[N1]).unwrap();
    network.schedule_heal(t(25)).unwrap();
    network.run_until(t(80), 100_000).unwrap();
    let file = RunFile::parse(
        &RunFile::of("ahead", &cluster, &build(), true)
            .unwrap()
            .format()
            .unwrap(),
    )
    .unwrap();
    assert!(file.matches(&file.replay().unwrap()));
    let at_their_ticks = file.replay_at_their_ticks().unwrap();
    assert!(!file.matches(&at_their_ticks));
    // The traces agree up to the heal; then the vote requests are delivered in one and dropped in the other.
    let recorded = file.trace.clone().unwrap();
    let again = &at_their_ticks.trace;
    let first = (0..).find(|&i| recorded[i] != again[i]).unwrap();
    let vote = " #1 n1->n2 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]";
    assert_eq!("t=25 HEAL", recorded[first]);
    assert_eq!(format!("t=25 DELIVERED{vote}"), recorded[first + 1]);
    assert_eq!(format!("t=25 DROPPED{vote} partitioned"), again[first]);
    assert!(recorded[..first].contains(&"t=23 TIMER n1 election".to_string()));

    // Controls given ahead in another order than their ticks are replayed at their ticks in the order of the ticks.
    let mut unordered = three();
    unordered.network_mut().schedule_heal(t(30)).unwrap();
    unordered.network_mut().schedule_crash(t(10), N3).unwrap();
    unordered.network_mut().run_until(t(40), 100_000).unwrap();
    let sorted = RunFile::of("unordered", &unordered, &build(), false)
        .unwrap()
        .replay_at_their_ticks()
        .unwrap();
    assert_eq!(None, sorted.stopped);
    assert!(sorted.trace.contains(&"t=10 CRASH n3".to_string()));

    let lab = LabSession::replay(
        &LabScript::parse(
            "# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0\nt=0 partition \
             n1\nt=25 heal\nt=80 end\n",
        )
        .unwrap(),
    )
    .unwrap();
    let lab_file = RunFile::parse(
        &RunFile::of_lab("lab", &lab, &build(), true)
            .unwrap()
            .format()
            .unwrap(),
    )
    .unwrap();
    assert!(lab_file.matches(&lab_file.replay().unwrap()));
    assert!(lab_file.matches(&lab_file.replay_at_their_ticks().unwrap()));
}

fn lab_refusal(file: &RunFile) -> String {
    match file.lab_script() {
        Err(Error::Argument(message)) => message,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn the_laboratory_opens_only_its_own_runs() {
    let script = LabScript::parse(
        "# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 clients=1\nt=0 crash \
         n2\nt=40 command n4 x=1\nt=40 transfer n1 auto\nt=50 transfer n1 n3\nt=90 recover n2\nt=120 end\n",
    )
    .unwrap();
    let session = LabSession::replay(&script).unwrap();
    let name = lab_name(&script.setup).unwrap();
    let file = RunFile::parse(
        &RunFile::of_lab(&name, &session, &build(), true)
            .unwrap()
            .format()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        format!("setup lab {}", lab_script::header(&script.setup)),
        lines_of(&file.format().unwrap())[3]
    );
    assert_eq!(script, file.lab_script().unwrap());
    assert_eq!(
        file.trace_digest,
        file.lab_digest(&file.lab_script().unwrap()).unwrap()
    );
    assert!(file.matches(&file.replay().unwrap()));
    // The laboratory's name and trace header, as script FILE prints them.
    assert_eq!("lab-script", file.name);

    // A run not written by the laboratory, one with a control given ahead, or one with an input it has no control
    // for, does not open.
    let demo = RunFile::of("tiny", &tiny(), &build(), true).unwrap();
    assert!(lab_refusal(&demo).contains("was not written by the laboratory"));
    let mut ahead = LabSession::new(script.setup.clone()).unwrap();
    ahead
        .cluster_mut()
        .network_mut()
        .schedule_crash(t(10), N2)
        .unwrap();
    ahead.advance_to(t(20)).unwrap();
    let ahead_file = RunFile::of_lab("lab-script", &ahead, &build(), false).unwrap();
    assert!(lab_refusal(&ahead_file)
        .contains("gives 't=10 crash n2' otherwise than the laboratory does"));
    // Two controls given at one tick without a run between them: the laboratory runs each at once.
    let mut twice = LabSession::new(script.setup.clone()).unwrap();
    twice.advance_to(t(50)).unwrap();
    twice
        .cluster_mut()
        .network_mut()
        .schedule_crash(t(50), N2)
        .unwrap();
    twice
        .cluster_mut()
        .network_mut()
        .schedule_crash(t(50), N3)
        .unwrap();
    twice.advance_to(t(60)).unwrap();
    let twice_file = RunFile::of_lab("lab-script", &twice, &build(), false).unwrap();
    assert!(lab_refusal(&twice_file)
        .contains("gives 't=50 crash n2' otherwise than the laboratory does"));
    let mut joint = LabSession::new(script.setup.clone()).unwrap();
    joint.advance_to(t(50)).unwrap();
    let change = MembershipChange::joint(Membership::of([N1, N2])).unwrap();
    joint
        .cluster_mut()
        .network_mut()
        .schedule_input(t(50), N1, RaftBody::Change(change))
        .unwrap();
    joint.advance_to(t(60)).unwrap();
    let joint_file = RunFile::of_lab("lab-script", &joint, &build(), false).unwrap();
    assert!(
        lab_refusal(&joint_file).contains("The laboratory has no control for t=50 joint n1 n1,n2")
    );
}

/// The plan audit's M2, first check: a resealed lab header must be the one this build writes for the setup it reads.
#[test]
fn a_lab_header_is_read_only_in_the_form_this_build_writes_it() {
    let script = LabScript::parse(
        "# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 disk=4\nt=0 crash \
         n2\nt=30 end\n",
    )
    .unwrap();
    let session = LabSession::replay(&script).unwrap();
    let written = RunFile::of_lab("lab-script", &session, &build(), false)
        .unwrap()
        .format()
        .unwrap();
    let body = body_of(&written);
    let header =
        "# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 disk=4";
    assert!(body.contains(&format!("\nsetup lab {header}\n")));
    assert!(RunFile::parse(&written).unwrap().lab.is_some());
    for variant in [
        "# chronos-lab/1 latency=2 nodes=3 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 disk=4"
            .to_string(),
        format!("{header} checkquorum=off"),
        format!("{header} persist=first"),
        header.replace("seed=0", "seed=000"),
        header.replace("latency=2", "latency=+2"),
    ] {
        let changed = body.replace(
            &format!("setup lab {header}\n"),
            &format!("setup lab {variant}\n"),
        );
        assert!(changed != body);
        // Each reads as the same lab setup through the script's parser, and each is refused here.
        assert_eq!(
            lab_script::parse_header(header).unwrap(),
            lab_script::parse_header(&variant).unwrap()
        );
        assert!(refusal(&resealed(&changed))
            .starts_with("Line 4: the lab header is not written as this build writes it"));
    }
}

/// The plan audit's M2, second check: a resealed file that reads but could not run is refused with its line.
#[test]
fn a_file_that_could_not_run_is_refused_with_its_line() {
    let written = RunFile::of("tiny", &tiny(), &build(), false)
        .unwrap()
        .format()
        .unwrap();
    let body = body_of(&written);
    let refused = |from: &str, to: &str| refusal(&resealed(&body.replace(from, to)));
    assert!(
        refused("t=60 crash n2", "t=60 crash n9").starts_with("Line 12: the setup has no node n9")
    );
    assert!(refused("t=50 command n1 x=1", "t=50 command n7 x=1")
        .starts_with("Line 10: the setup has no node n7"));
    assert!(refused("t=60 crash n2", "t=60 partition n1,n2,n3")
        .starts_with("Line 12: a partition must leave a node on the other side"));
    assert!(refused("links n3 2,2,-\n", "links n3 2,2,-\nspares n1,n2,n3\n").starts_with(
        "Line 10: the setup does not build a cluster: At least one server must be an initial member"
    ));
    // A client with a home that is not a server.
    let servers = [N1, N2, N3];
    let reader = ClientPolicy::of(Mode::ExactlyOnce, 10, 30)
        .unwrap()
        .reading_at_in(N2, ReadMode::Follower)
        .unwrap();
    let mut cluster = RaftCluster::with_clients(
        Topology::full_mesh(4, 2).unwrap(),
        config(),
        NetworkConditions::FIXED,
        BTreeMap::from([(N4, RaftClient::new(&servers, &["?x"], reader).unwrap())]),
    )
    .unwrap();
    cluster.network_mut().run_until(t(40), 100_000).unwrap();
    let clients = RunFile::of("clients", &cluster, &build(), false)
        .unwrap()
        .format()
        .unwrap();
    let clients_body = body_of(&clients);
    assert!(clients_body.contains(" home=n2 "));
    let read = RunFile::parse(&clients).unwrap();
    assert!(read.matches(&read.replay().unwrap()));
    // Refused at the setup's last line, its conditions.
    assert!(
        refusal(&resealed(&clients_body.replace(" home=n2 ", " home=n4 "))).starts_with(
            "Line 12: the setup does not build a cluster: Home n4 is not one of the servers"
        )
    );
}

/// The build audit's B28-m1: fields in another order, a lone carriage return, or a number too large for its field are
/// refused at their line.
#[test]
fn another_field_order_or_a_number_out_of_range_is_refused_with_its_line() {
    let cluster = tiny();
    let written = RunFile::of("tiny", &cluster, &build(), false)
        .unwrap()
        .format()
        .unwrap();
    let body = body_of(&written);
    let node = cluster.network().stream_draws().node;
    let events = cluster.network().events();
    let refused = |from: &str, to: &str| refusal(&resealed(&body.replace(from, to)));
    assert!(refused(
        "provenance revision=r1 source=s1 java=25",
        "provenance java=25 source=s1 revision=r1"
    )
    .starts_with("Line 3: not written as this build writes it"));
    assert!(refused(
        &format!("end t=100 events={events}"),
        &format!("end events={events} t=100")
    )
    .starts_with("Line 14: not written as this build writes it"));
    assert!(refused(
        &format!("draws link=0 node={node} clock=0 disk=0"),
        &format!("draws disk=0 clock=0 node={node} link=0")
    )
    .starts_with("Line 15: not written as this build"));
    let digest = text::lines(&body)
        .into_iter()
        .find(|line| line.starts_with("digest "))
        .unwrap()
        .to_string();
    let fields: Vec<&str> = digest["digest ".len()..].split(' ').collect();
    assert!(
        refused(&digest, &format!("digest {} {}", fields[1], fields[0]))
            .starts_with("Line 16: not written as this build writes it")
    );
    // A lone carriage return read as a line break.
    assert!(refused("x=1\nrun t=60\n", "x=1\rrun t=60\n")
        .starts_with("Line 10: not written as this build writes it"));
    for big in ["2147483648", "9999999999", "9223372036854775807"] {
        assert!(refused(" loss=0", &format!(" loss={big}"))
            .starts_with("Line 9: a number out of its field's range"));
        assert!(refused("t=60 crash n2", &format!("t=60 clock n2 {big}"))
            .starts_with("Line 12: a number out of its field's range"));
        assert!(refused(fields[0], &format!("lines={big}"))
            .starts_with("Line 16: a number out of its field's range"));
    }
}

/// The plan audit's M2, third check: a replay compares the file's end, events, and draws by domain too.
#[test]
fn a_replay_compares_the_end_events_and_draws_too() {
    let cluster = tiny();
    let network = cluster.network();
    let written = RunFile::of("tiny", &cluster, &build(), false)
        .unwrap()
        .format()
        .unwrap();
    let body = body_of(&written);
    let node = network.stream_draws().node;
    let draws_line = format!("draws link=0 node={node} clock=0 disk=0");
    assert!(body.contains(&format!("\n{draws_line}\n")));
    let moved = RunFile::parse(&resealed(&body.replace(
        &draws_line,
        &format!("draws link=1 node={} clock=0 disk=0", node - 1),
    )))
    .unwrap();
    let replayed = moved.replay().unwrap();
    assert_eq!(moved.trace_digest, replayed.digest);
    assert!(!moved.matches(&replayed));
    assert_eq!(
        format!(
            "mismatch: recorded draws link=1 node={} clock=0 disk=0, replayed {draws_line}",
            node - 1
        ),
        moved.compare(&replayed)
    );
    let end_line = format!("end t=100 events={}", network.events());
    let more = RunFile::parse(&resealed(&body.replace(
        &end_line,
        &format!("end t=100 events={}", network.events() + 1),
    )))
    .unwrap();
    let again = more.replay().unwrap();
    assert!(!more.matches(&again));
    assert_eq!(
        format!(
            "mismatch: recorded end t=100 events={}, replayed t=100 events={}",
            network.events() + 1,
            network.events()
        ),
        more.compare(&again)
    );
    let read = RunFile::parse(&written).unwrap();
    assert!(read.matches(&read.replay().unwrap()));
}

/// The plan audit's X8: a command with a character outside ASCII is written in UTF-8, and both SHA-256 values are of
/// the UTF-8 bytes.
#[test]
fn text_is_digested_as_utf8() {
    let mut cluster = three();
    cluster
        .network_mut()
        .schedule_input(t(50), N1, command("x=\u{e9}"))
        .unwrap();
    cluster.network_mut().run_until(t(70), 100_000).unwrap();
    let file = RunFile::of("accent", &cluster, &build(), true).unwrap();
    let written = file.format().unwrap();
    assert!(written.contains("t=50 command n1 x=\u{e9}\n"));
    let body = body_of(&written);
    // An independent digest of the bytes: the two-byte UTF-8 form of the accent, by its known value.
    assert!(body.as_bytes().windows(2).any(|pair| pair == [0xC3, 0xA9]));
    assert_eq!(
        format!("sha256 {}\n", sha256::hex_digest(body.as_bytes())),
        written[body.len()..]
    );
    let trace = text(file.trace.as_ref().unwrap());
    assert!(trace.contains("ClientCommand[command=x=\u{e9}]"));
    assert_eq!(sha256::hex_digest(trace.as_bytes()), file.trace_digest);
    let read = RunFile::parse(&written).unwrap();
    assert_eq!(file, read);
    assert!(read.matches(&read.replay().unwrap()));
}

#[test]
fn what_has_no_line_is_refused_before_writing() {
    let mut cluster = three();
    cluster
        .network_mut()
        .schedule_input(t(5), N1, RaftBody::TimeoutNow { term: 1 })
        .unwrap();
    match RunFile::of("x", &cluster, &build(), true) {
        Err(Error::Argument(message)) => {
            assert!(message.contains("A run file has no line for the input TimeoutNow[term=1]"))
        }
        other => panic!("{other:?}"),
    }
    let mut broken = three();
    broken
        .network_mut()
        .schedule_input(t(5), N1, command("x=1\ny=2"))
        .unwrap();
    assert!(matches!(
        RunFile::of("x", &broken, &build(), true),
        Err(Error::Argument(_))
    ));
    // A run that stopped inside a tick has no file.
    let mut stopped = three();
    assert!(matches!(
        stopped.network_mut().run_until(t(10), 1),
        Err(Error::State(_))
    ));
    assert!(matches!(
        RunFile::of("x", &stopped, &build(), true),
        Err(Error::State(_))
    ));
    // A name is one line of text.
    assert!(matches!(
        RunFile::of(" x", &tiny(), &build(), true),
        Err(Error::Argument(_))
    ));
    assert_eq!(vec![N1, N2, N3], tiny().setup().servers());
}

/// ADR-0043: a file this port writes names the Rust build, and reads back with that provenance.
#[test]
fn a_rust_build_names_itself_in_the_java_field() {
    let build = crate::provenance::current();
    let written = Provenance::of_build(&build);
    assert_eq!(format!("rust-{}", build.rustc_release), written.java);
    assert_eq!(build.sources, written.source);
    let file = RunFile::of("tiny", &tiny(), &written, false).unwrap();
    let read = RunFile::parse(&file.format().unwrap()).unwrap();
    assert_eq!(written, read.provenance);
    assert_eq!("written by this build", read.written_by(&written));
}
