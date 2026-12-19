//! Parity with the Java program (ADR-0041): each ported command must print exactly the bytes of the golden
//! fixture the Java `verify` checks for the same arguments (line endings normalized, as `verify` does), and
//! print them again on a second run.

use std::path::PathBuf;
use std::process::Command;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/test/fixtures")
}

fn run(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
        .args(args)
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
        .output()
        .expect("the binary runs");
    assert!(
        output.status.success(),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("UTF-8 output")
        .replace("\r\n", "\n")
}

fn check(args: &[&str], fixture: &str) {
    let expected = std::fs::read_to_string(fixtures().join(fixture))
        .expect("fixture")
        .replace("\r\n", "\n");
    let first = run(args);
    assert_eq!(expected, first, "{args:?} differs from {fixture}");
    assert_eq!(first, run(args), "{args:?} differs between runs");
}

#[test]
fn ordering() {
    check(&["ordering"], "ordering.trace");
}

#[test]
fn an_unported_command_is_refused_with_status_two() {
    let status = Command::new(env!("CARGO_BIN_EXE_chronos"))
        .arg("no-such-demo")
        .status()
        .unwrap();
    assert_eq!(Some(2), status.code());
}

#[test]
fn flood_once_is_the_default_command() {
    check(&[], "flood-once.trace");
    check(&["flood"], "flood-once.trace");
}

#[test]
fn flood_seeded() {
    check(
        &["flood", "seed=42", "jitter=3", "loss=150"],
        "flood-seeded.trace",
    );
}

#[test]
fn invalid_flood_options_are_refused_with_the_java_message_and_status_two() {
    for (args, message) in [
        (&["flood", "seed"][..], "Expected key=value but got seed"),
        (
            &["flood", "loss=1001"],
            "Loss must be within 0..1000 per mille",
        ),
        (&["flood", "seed=x"], "For input string: \"x\""),
        (
            &["flood", "drift=3"],
            "The flood demo has no clocks to drift; drift=PER_MILLE is for the Raft demos and lab",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(stderr.contains("Usage: java -jar chronos.jar [flood]"));
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn raft_election() {
    check(&["raft"], "raft.trace");
}

#[test]
fn raft_options_are_checked_as_in_java_and_unported_ones_refused() {
    for (args, message) in [
        (&["raft", "prevote=maybe"][..], "Expected prevote=on or prevote=off but got prevote=maybe"),
        (&["raft", "torn=on"], "persist= and torn= need a disk: disk=TICKS of at least 1 (ADR-0038)"),
        (&["raft", "lease=1500"], "A lease needs the vote lease or PreVote (ADR-0024)"),
        (
            &["raft", "regions=abbaa"],
            "Name the servers' regions and the latency between two together, for example regions=abbaa far=8 \
             (ADR-0035)",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn replicate() {
    check(&["replicate"], "replicate.trace");
}

#[test]
fn partition_minority_leader() {
    check(
        &["partition", "minority-leader"],
        "partition-minority-leader.trace",
    );
}

#[test]
fn partition_majority_leader() {
    check(
        &["partition", "majority-leader"],
        "partition-majority-leader.trace",
    );
}

/// The R4 demos refuse what Java refuses, with its messages, and name the options the port lacks.
#[test]
fn r4_demos_check_their_options_as_in_java() {
    for (args, message) in [
        (
            &["partition"][..],
            "The partition demo needs minority-leader or majority-leader",
        ),
        (
            &["partition", "sideways"],
            "Expected minority-leader or majority-leader but got sideways",
        ),
        (
            &["replicate", "prevote=maybe"],
            "Expected prevote=on or prevote=off but got prevote=maybe",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

/// A run with no leader to place the cut around fails with Java's message and status one, printing nothing.
#[test]
fn a_run_without_a_leader_fails_with_status_one() {
    let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
        .args(["stale-leader", "seed=0", "jitter=10", "loss=500"])
        .output()
        .unwrap();
    assert_eq!(Some(1), output.status.code());
    assert!(output.stdout.is_empty());
    assert_eq!(
        "No leader from t=80 to t=300 to place the partition around\n",
        String::from_utf8(output.stderr).unwrap()
    );
}

#[test]
fn partition_majority_leader_with_pre_vote() {
    check(
        &["partition", "majority-leader", "prevote=on"],
        "partition-majority-leader-prevote.trace",
    );
}

#[test]
fn stale_leader_with_pre_vote_and_check_quorum() {
    check(
        &["stale-leader", "prevote=on", "checkquorum=on"],
        "stale-leader-prevote-checkquorum.trace",
    );
}

#[test]
fn client_exactly_once() {
    check(&["client", "exactly-once"], "client-exactly-once.trace");
}

#[test]
fn client_at_least_once() {
    check(&["client", "at-least-once"], "client-at-least-once.trace");
}

#[test]
fn client_at_most_once() {
    check(&["client", "at-most-once"], "client-at-most-once.trace");
}

/// The client demo refuses what Java refuses, with its messages, and names the options the port lacks.
#[test]
fn the_client_demo_checks_its_options_as_in_java() {
    for (args, message) in [
        (
            &["client"][..],
            "The client demo needs at-most-once, at-least-once, or exactly-once",
        ),
        (
            &["client", "twice"],
            "Expected at-most-once, at-least-once, or exactly-once but got twice",
        ),
        (
            &["client", "exactly-once", "prevote=maybe"],
            "Expected prevote=on or prevote=off but got prevote=maybe",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn stale_read_local() {
    check(&["stale-read", "local"], "stale-read-local.trace");
}

#[test]
fn stale_read_read_index() {
    check(&["stale-read", "read-index"], "stale-read-read-index.trace");
}

/// The stale-read demo refuses what Java refuses, with its messages, and names the options the port lacks.
#[test]
fn the_stale_read_demo_checks_its_options_as_in_java() {
    for (args, message) in [
        (
            &["stale-read"][..],
            "The stale-read demo needs local or read-index",
        ),
        (
            &["stale-read", "linearizable"],
            "Expected local, read-index, follower, lease, or serializable but got linearizable",
        ),
        (
            &["stale-read", "follower"],
            "The stale-read demo reads at the leader: local or read-index, not follower",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn handover_transfer() {
    check(&["handover", "transfer"], "handover-transfer.trace");
}

#[test]
fn handover_lost_target() {
    check(&["handover", "lost-target"], "handover-lost-target.trace");
}

/// ADR-0033: the leader chooses its target, the most caught-up member it heard from lately.
#[test]
fn handover_auto() {
    check(&["handover", "auto"], "handover-auto.trace");
}

/// ADR-0033: the server after the leader is down; two timeouts later the leader chooses another.
#[test]
fn handover_down_auto() {
    check(&["handover", "down-auto"], "handover-down-auto.trace");
}

/// The handover demo refuses what Java refuses, with its messages, and names options of later milestones as not
/// yet ported.
#[test]
fn the_handover_demo_checks_its_options_as_in_java() {
    for (args, message) in [
        (
            &["handover"][..],
            "The handover demo needs transfer, crash, lost-target, auto, down-target, or down-auto",
        ),
        (
            &["handover", "LOST_TARGET"],
            "Expected transfer, crash, lost-target, auto, down-target, or down-auto but got LOST_TARGET",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn catch_up() {
    check(&["catch-up"], "catch-up.trace");
}

#[test]
fn catch_up_with_snapshots() {
    check(&["catch-up", "snapshot=8"], "catch-up-snapshot8.trace");
}

#[test]
fn catch_up_wide_in_chunks_over_a_bandwidth() {
    check(
        &[
            "catch-up",
            "wide=on",
            "snapshot=8",
            "chunk=4",
            "bandwidth=2",
        ],
        "catch-up-wide-snapshot8-chunk4-bandwidth2.trace",
    );
}

#[test]
fn catch_up_anchored_at_the_snapshot() {
    check(
        &["catch-up", "snapshot=4", "anchor=on"],
        "catch-up-snapshot4-anchor.trace",
    );
}

/// The catch-up demo refuses what Java refuses, with its messages, and names what the port lacks: a key per write,
/// a bandwidth, chunks, and the anchor (ADR-0034).
#[test]
fn the_catch_up_demo_checks_its_options_as_in_java() {
    for (args, message) in [
        (
            &["catch-up", "wide=yes"][..],
            "Expected wide=on or wide=off but got wide=yes",
        ),
        (
            &["catch-up", "snapshot=-1"],
            "The snapshot threshold is 0 (never) or a number of entries",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

/// `wide=off` is the default: the four keys' run.
#[test]
fn catch_up_with_wide_off_is_the_default() {
    assert_eq!(
        run(&["catch-up", "wide=off", "snapshot=8"]),
        run(&["catch-up", "snapshot=8"])
    );
}

#[test]
fn membership_add() {
    check(&["membership", "add"], "membership-add.trace");
}

#[test]
fn membership_remove() {
    check(&["membership", "remove"], "membership-remove.trace");
}

#[test]
fn membership_remove_leader() {
    check(
        &["membership", "remove-leader"],
        "membership-remove-leader.trace",
    );
}

/// ADR-0021's vote lease: the removed server's elections no longer disturb the others.
#[test]
fn membership_remove_with_the_vote_lease() {
    check(
        &["membership", "remove", "leasevote=on"],
        "membership-remove-leasevote.trace",
    );
}

/// The membership demo refuses what Java refuses, with the same messages, and names options of later
/// milestones as not yet ported.
#[test]
fn the_membership_demo_checks_its_options_as_in_java() {
    for (args, message) in [
        (
            &["membership"][..],
            "The membership demo needs add, remove, remove-leader, add-ahead, replace, or replace-joint",
        ),
        (
            &["membership", "sideways"],
            "Expected add, remove, remove-leader, add-ahead, replace, or replace-joint but got sideways",
        ),
        (
            &["membership", "add", "leasevote=maybe"],
            "Expected leasevote=on or leasevote=off but got leasevote=maybe",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

/// ADR-0032: a spare caught up ahead of its addition.
#[test]
fn membership_add_ahead() {
    check(&["membership", "add-ahead"], "membership-add-ahead.trace");
}

/// ADR-0032: two members replaced one server at a time.
#[test]
fn membership_replace() {
    check(&["membership", "replace"], "membership-replace.trace");
}

/// ADR-0032: two members replaced in one joint change, through C_old,new.
#[test]
fn membership_replace_joint() {
    check(
        &["membership", "replace-joint"],
        "membership-replace-joint.trace",
    );
}

#[test]
fn pipeline_window_one() {
    check(&["pipeline", "1"], "pipeline-1.trace");
}

/// ADR-0022: four writes in flight, each carrying the client's acknowledged floor.
#[test]
fn pipeline_window_four() {
    check(&["pipeline", "4"], "pipeline-4.trace");
}

#[test]
fn readers_read_index() {
    check(&["readers", "read-index"], "readers-read-index.trace");
}

/// ADR-0022: reads at followers, which ask the leader for a read index.
#[test]
fn readers_follower() {
    check(&["readers", "follower"], "readers-follower.trace");
}

/// ADR-0028: a client with four writes in flight and FIFO order, without jitter.
#[test]
fn pipeline_4_fifo() {
    check(&["pipeline", "4", "fifo=on"], "pipeline-4-fifo.trace");
}

/// ADR-0028: FIFO order under jitter, where leaders hold writes that arrive before the one they name.
#[test]
fn pipeline_4_fifo_with_jitter() {
    check(
        &["pipeline", "4", "fifo=on", "seed=1", "jitter=2"],
        "pipeline-4-fifo-jitter2.trace",
    );
}

/// ADR-0027: leader reads that share probe rounds while one is outstanding.
#[test]
fn readers_read_index_batched() {
    check(
        &["readers", "read-index", "batchreads=on"],
        "readers-read-index-batchreads.trace",
    );
}

/// ADR-0027: follower reads whose read-index requests share the leader's probe rounds.
#[test]
fn readers_follower_batched() {
    check(
        &["readers", "follower", "batchreads=on"],
        "readers-follower-batchreads.trace",
    );
}

/// Serializable reads (ADR-0035): each reader's home answers at once from its own state.
#[test]
fn readers_serializable() {
    check(&["readers", "serializable"], "readers-serializable.trace");
}

/// Follower reads with servers in regions (ADR-0035): each reader's home is in its own region.
#[test]
fn readers_follower_in_regions() {
    check(
        &["readers", "follower", "regions=abbaa", "far=8"],
        "readers-follower-regions-abbaa-far8.trace",
    );
}

/// The pipeline and readers demos refuse what Java refuses, with the same messages, and name the options of later
/// milestones as not yet ported.
#[test]
fn the_pipeline_and_readers_demos_check_their_options_as_in_java() {
    for (args, message) in [
        (
            &["pipeline"][..],
            "The pipeline demo needs a window, for example 4",
        ),
        (
            &["pipeline", "0"],
            "The pipeline demo needs a window of at least 1, not 0",
        ),
        (
            &["pipeline", "x"],
            "The pipeline demo needs a window of at least 1, not x",
        ),
        (
            &["pipeline", "4", "fifo=maybe"],
            "Expected fifo=on or fifo=off but got fifo=maybe",
        ),
        (
            &["readers"],
            "The readers demo needs read-index, follower, or serializable",
        ),
        (
            &["readers", "lease"],
            "The readers demo compares read-index, follower, and serializable, not lease",
        ),
        (
            &["readers", "bogus"],
            "Expected local, read-index, follower, lease, or serializable but got bogus",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

/// R21 (ADR-0036): four clients that write a key and read it back at their home, tracking what they have seen.
#[test]
fn read_back_serializable_seen_in_regions() {
    check(
        &[
            "read-back",
            "serializable",
            "seen=on",
            "regions=abbaa",
            "far=8",
        ],
        "read-back-serializable-seen-regions-abbaa-far8.trace",
    );
}

/// The last `seen=` wins: `seen=off` after `seen=on` is the twin that tracks nothing and misses five own writes.
#[test]
fn read_back_seen_off_is_the_twin() {
    let output = run(&[
        "read-back",
        "serializable",
        "seen=on",
        "seen=off",
        "regions=abbaa",
        "far=8",
    ]);
    assert!(output.lines().last().unwrap().starts_with(
        "# read-back mode=serializable clients=[n6, n7, n8, n9] writes=24/24 reads=24/24 missed-own=5"
    ));
    let header = run(&["read-back", "read-index"]);
    assert!(header
        .lines()
        .next()
        .unwrap()
        .contains(" scenario=raft-read-back-read-index nodes=9 "));
}

/// The read-back demo's refusals, as Java's, and `seen=` only where clients track.
#[test]
fn read_back_options_refusals() {
    for (args, message) in [
        (
            &["read-back"][..],
            "The read-back demo needs read-index, follower, or serializable",
        ),
        (
            &["read-back", "local"],
            "The read-back demo compares read-index, follower, and serializable, not local",
        ),
        (
            &["read-back", "serializable", "seen=yes"],
            "Expected seen=on or seen=off but got seen=yes",
        ),
        (&["readers", "follower", "seen=on"], "Unknown option seen"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

/// `fifo=off` is the default.
#[test]
fn pipeline_with_fifo_off_is_the_default() {
    check(&["pipeline", "4", "fifo=off"], "pipeline-4.trace");
}

/// R12 (ADR-0023): registered clients, one cut off longer than the session timeout, that stops after the expiry.
#[test]
fn sessions_stop() {
    check(&["sessions", "stop"], "sessions-stop.trace");
}

/// R12 (ADR-0023): the cut-off client registers again after the expiry and resends what it had outstanding.
#[test]
fn sessions_reregister() {
    check(&["sessions", "reregister"], "sessions-reregister.trace");
}

/// The demo's default timeout is 60, so naming it changes nothing; `retried=off` and `maxsessions=0` are the
/// defaults too.
#[test]
fn sessions_defaults_named() {
    check(
        &[
            "sessions",
            "stop",
            "expiry=60",
            "retried=off",
            "maxsessions=0",
        ],
        "sessions-stop.trace",
    );
}

/// R16 (ADR-0030): retried session requests under a bound of four open sessions, Java's golden check.
#[test]
fn sessions_reregister_retried_maxsessions4() {
    check(
        &[
            "sessions",
            "reregister",
            "retried=on",
            "maxsessions=4",
            "expiry=0",
        ],
        "sessions-reregister-retried-maxsessions4.trace",
    );
}

/// The sessions demo refuses what Java refuses, with the same messages, and names what is not yet ported.
#[test]
fn the_sessions_demo_checks_its_options_as_in_java() {
    for (args, message) in [
        (
            &["sessions"][..],
            "The sessions demo needs stop or reregister",
        ),
        (
            &["sessions", "later"],
            "Expected stop or reregister but got later",
        ),
        (
            &["sessions", "stop", "retried=maybe"],
            "Expected retried=on or retried=off but got retried=maybe",
        ),
        (
            &["sessions", "stop", "maxsessions=-1"],
            "The bound on open sessions is 0 (none) or a number of sessions, not -1",
        ),
        (
            &["sessions", "stop", "expiry=-1"],
            "The session timeout is 0 (never) or a number of ticks",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

/// R13 (ADR-0024): lease reads, the cut-off leader's clock at a tenth of true time; its stale lease reads are the
/// monitor's violations, as in Java.
#[test]
fn drift_lease_100() {
    check(&["drift", "lease", "100"], "drift-lease-100.trace");
}

/// R13 (ADR-0024): lease reads with exact clocks.
#[test]
fn drift_lease_1000() {
    check(&["drift", "lease", "1000"], "drift-lease-1000.trace");
}

/// R13 (ADR-0029): every server's clock drawn from 1000 ± 300 before the start.
#[test]
fn drift_lease_1000_under_drift() {
    check(
        &["drift", "lease", "1000", "drift=300"],
        "drift-lease-1000-drift300.trace",
    );
}

/// R13 (ADR-0029): every other server's clock at four times true time.
#[test]
fn drift_lease_followers_4000() {
    check(
        &["drift", "lease", "4000", "clock=followers"],
        "drift-lease-followers-4000.trace",
    );
}

/// The drift demo refuses what Java refuses, with the same messages, and names batched rounds (ADR-0027) as not yet
/// ported.
#[test]
fn the_drift_demo_checks_its_options_as_in_java() {
    for (args, message) in [
        (
            &["drift"][..],
            "The drift demo needs lease or read-index and a clock rate, for example lease 100",
        ),
        (
            &["drift", "lease"],
            "The drift demo needs lease or read-index and a clock rate, for example lease 100",
        ),
        (
            &["drift", "bogus", "100"],
            "Expected local, read-index, follower, lease, or serializable but got bogus",
        ),
        (&["drift", "lease", "x"], "For input string: \"x\""),
        (
            &["drift", "local", "100"],
            "The drift demo reads by lease or read-index, not local",
        ),
        (
            &["drift", "lease", "0"],
            "A clock rate is 1 to 4000 per thousand, not 0",
        ),
        (
            &["drift", "lease", "4001"],
            "A clock rate is 1 to 4000 per thousand, not 4001",
        ),
        (
            &["drift", "lease", "4000", "drift=300"],
            "A rate of 4000 under drift 300 could run a clock at 5200 per thousand, beyond 1 to 4000",
        ),
        (
            &["drift", "lease", "100", "clock=all"],
            "Expected clock=leader or clock=followers, not all",
        ),
        (
            &["drift", "lease", "100", "lease=900"],
            "The lease bound is 0 (no lease) or at least 1000 per thousand, not 900",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

/// v1.27 (ADR-0038, R22): the power-loss demo persisting first, answering early, and answering early on seed 1 in the
/// election variant.
#[test]
fn power_loss_writes() {
    check(&["power-loss", "writes"], "power-loss-writes.trace");
}

#[test]
fn power_loss_writes_answering_early() {
    check(
        &["power-loss", "writes", "persist=later"],
        "power-loss-writes-later.trace",
    );
}

#[test]
fn power_loss_election_answering_early_on_seed_1() {
    check(
        &["power-loss", "election", "persist=later", "seed=1"],
        "power-loss-election-later-seed1.trace",
    );
}

/// The demo's disk is 4 unless `disk=` names one; a named disk of 0 is refused, and the disk options are checked as
/// in Java, in its order.
#[test]
fn the_power_loss_demo_checks_its_options_as_in_java() {
    for (args, message) in [
        (
            &["power-loss"][..],
            "The power-loss demo needs writes or election",
        ),
        (
            &["power-loss", "off"],
            "Expected writes or election but got off",
        ),
        (
            &["power-loss", "writes", "disk=0"],
            "The power-loss demo needs a disk: disk=TICKS of at least 1",
        ),
        (
            &["power-loss", "writes", "disk=0", "torn=on"],
            "persist= and torn= need a disk: disk=TICKS of at least 1 (ADR-0038)",
        ),
        (
            &["power-loss", "writes", "disk=-1"],
            "A disk delay is 0 (every write durable at once) or a number of ticks, not -1",
        ),
        (
            &["power-loss", "writes", "persist=maybe"],
            "Expected persist=first or persist=later but got persist=maybe",
        ),
        (
            &["power-loss", "writes", "torn=maybe"],
            "Expected torn=on or torn=off but got torn=maybe",
        ),
        (&["power-loss", "writes", "bogus=1"], "Unknown option bogus"),
        (
            &["raft", "disk=0", "persist=first"],
            "persist= and torn= need a disk: disk=TICKS of at least 1 (ADR-0038)",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(Some(message), stderr.lines().next(), "{args:?}");
        assert!(output.stdout.is_empty());
    }
    // A named disk replaces the demo's, and its name shows in the header.
    let named = run(&["power-loss", "writes", "disk=6"]);
    assert!(named.starts_with("# chronos-trace/4 scenario=raft-power-loss-writes-disk6 "));
    assert!(named.contains("# power-loss variant=writes disk=6 persist=first "));
}

/// The command lines R4 to R21 refused as not yet ported now run (ADR-0038): every Raft demo takes a disk.
#[test]
fn every_raft_demo_takes_a_disk() {
    for args in [
        &[
            "raft",
            "prevote=on",
            "snapshot=8",
            "chunk=4",
            "disk=4",
            "seed=3",
        ][..],
        &["partition", "majority-leader", "leasevote=on", "disk=4"],
        &["stale-leader", "prevote=on", "checkquorum=on", "disk=4"],
        &["client", "at-most-once", "disk=4"],
        &["stale-read", "read-index", "disk=4"],
        &["handover", "down-auto", "leasevote=on", "disk=4"],
        &["catch-up", "wide=on", "snapshot=8", "chunk=4", "disk=4"],
        &["membership", "add", "disk=4", "persist=later"],
        &["pipeline", "4", "fifo=on", "disk=4"],
        &["readers", "follower", "disk=4", "torn=on"],
        &["read-back", "serializable", "seen=on", "disk=4"],
        &["sessions", "stop", "disk=4"],
        &["drift", "lease", "100", "disk=4"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(Some(0), output.status.code(), "{args:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(
            stdout.lines().next().unwrap().contains("-disk4"),
            "{args:?}"
        );
    }
}

/// The experiment and timeline fixtures Java's `verify` checks, every one whose plan names no lab script (ADR-0011,
/// ADR-0014); the plans with scripts come with the laboratory (ADR-0041).
#[test]
fn experiment_and_timeline_fixtures() {
    for (command, plan, fixture) in [
        ("experiment", "experiment-clients", "experiment-clients.csv"),
        ("experiment", "experiment-reads", "experiment-reads.csv"),
        (
            "experiment",
            "experiment-transfers",
            "experiment-transfers.csv",
        ),
        (
            "experiment",
            "experiment-auto-transfers",
            "experiment-auto-transfers.csv",
        ),
        (
            "experiment",
            "experiment-snapshots",
            "experiment-snapshots.csv",
        ),
        ("experiment", "experiment-sizes", "experiment-sizes.csv"),
        ("experiment", "experiment-joint", "experiment-joint.csv"),
        (
            "experiment",
            "experiment-membership",
            "experiment-membership.csv",
        ),
        (
            "experiment",
            "experiment-clients-v111",
            "experiment-clients-v111.csv",
        ),
        ("experiment", "experiment-expiry", "experiment-expiry.csv"),
        ("experiment", "experiment-lease", "experiment-lease.csv"),
        (
            "timeline",
            "experiment-confirmed",
            "experiment-confirmed-timeline.csv",
        ),
        ("experiment", "experiment-rounds", "experiment-rounds.csv"),
        ("experiment", "experiment-fifo", "experiment-fifo.csv"),
        ("experiment", "experiment-clocks", "experiment-clocks.csv"),
        (
            "experiment",
            "experiment-retention",
            "experiment-retention.csv",
        ),
        (
            "timeline",
            "experiment-committing",
            "experiment-committing-timeline.csv",
        ),
        ("experiment", "experiment-regions", "experiment-regions.csv"),
        ("experiment", "experiment-seen", "experiment-seen.csv"),
        ("experiment", "experiment-disk", "experiment-disk.csv"),
    ] {
        check(
            &[command, &format!("src/test/fixtures/{plan}.plan")],
            fixture,
        );
    }
}

/// The lab scripts Java's `verify` replays as traces (ADR-0010, ADR-0022, ADR-0026, ADR-0033).
#[test]
fn lab_scripts_replay_as_their_traces() {
    for name in [
        "lab-session",
        "lab-clients",
        "lab-membership",
        "lab-auto-transfer",
    ] {
        check(
            &["script", &format!("src/test/fixtures/{name}.script")],
            &format!("{name}.trace"),
        );
    }
}

/// The time axis of the four lab scripts, and the axis check of a plan of them (ADR-0037).
#[test]
fn time_axes_and_the_axis_check() {
    for name in [
        "lab-session",
        "lab-clients",
        "lab-membership",
        "lab-auto-transfer",
    ] {
        check(
            &["axis", &format!("src/test/fixtures/{name}.script")],
            &format!("{name}.axis"),
        );
    }
    check(
        &["axis-check", "src/test/fixtures/axis-check.plan"],
        "axis-check.csv",
    );
}

/// The experiment fixtures whose plans name lab scripts, read relative to the plan (ADR-0011, ADR-0015, ADR-0017).
#[test]
fn plans_with_lab_scripts() {
    for (command, plan, fixture) in [
        ("experiment", "experiment-smoke", "experiment-smoke.csv"),
        (
            "timeline",
            "experiment-smoke",
            "experiment-smoke-timeline.csv",
        ),
        (
            "experiment",
            "experiment-clusters",
            "experiment-clusters.csv",
        ),
        ("experiment", "experiment-latency", "experiment-latency.csv"),
    ] {
        check(
            &[command, &format!("src/test/fixtures/{plan}.plan")],
            fixture,
        );
    }
}

/// A fresh output directory under the system's temporary directory.
fn output(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chronos-parity-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A written table below its provenance line, which names the Rust build where Java's names the JAR (ADR-0042).
fn body(file: &std::path::Path) -> String {
    let text = std::fs::read_to_string(file)
        .expect("table")
        .replace("\r\n", "\n");
    assert!(
        text.starts_with("# chronos-results/1 "),
        "{file:?} has no provenance line"
    );
    text.split_once('\n')
        .expect("a provenance line")
        .1
        .to_string()
}

fn data() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../docs/06-experiments/data")
}

/// `report PLAN DIR` writes, below the provenance line, exactly the tables Java committed for the same plan, and an
/// evidence manifest that verifies (ADR-0042).
#[test]
fn report_tables_match_the_committed_datasets() {
    for (plan, tables) in [
        ("exp-0002", &["runs", "summary"][..]),
        ("exp-0017", &["runs", "summary", "timeline", "series"][..]),
    ] {
        let dir = output(plan);
        let printed = run(&[
            "report",
            &format!("docs/06-experiments/data/{plan}.plan"),
            dir.to_str().unwrap(),
        ]);
        assert!(
            printed.ends_with("-report-evidence.json (evidence manifest)\n"),
            "{printed}"
        );
        for table in tables {
            let name = format!("{plan}-{table}.csv");
            let committed = std::fs::read_to_string(data().join(&name))
                .unwrap()
                .replace("\r\n", "\n");
            let committed = committed.split_once('\n').unwrap().1;
            assert_eq!(committed, body(&dir.join(&name)), "{name}");
        }
        let manifest = dir.join(format!("{plan}-report-evidence.json"));
        let verified = run(&["verify-evidence", manifest.to_str().unwrap()]);
        assert!(verified.starts_with("verified "), "{verified}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// `report` refuses Java's way: no directory, status 2 with Java's message.
#[test]
fn report_needs_a_plan_and_a_directory() {
    let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
        .args(["report", "src/test/fixtures/experiment-smoke.plan"])
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
        .output()
        .unwrap();
    assert_eq!(Some(2), output.status.code());
    assert!(String::from_utf8_lossy(&output.stderr)
        .starts_with("The report command needs a plan file and an output directory"));
}

/// `axis-check PLAN DIR` writes the table `axis-check PLAN` prints, as `NAME-axis.csv` below its provenance line.
#[test]
fn axis_check_with_a_directory_writes_the_printed_table() {
    let dir = output("axis");
    let printed = run(&[
        "axis-check",
        "src/test/fixtures/axis-check.plan",
        dir.to_str().unwrap(),
    ]);
    assert!(
        printed.starts_with(&format!("# wrote {}/axis-check-axis.csv (", dir.display())),
        "{printed}"
    );
    let expected = std::fs::read_to_string(fixtures().join("axis-check.csv"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(expected, body(&dir.join("axis-check-axis.csv")));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The binary's exit status, standard output, and standard error, run from the repository's root.
fn outcome(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
        .args(args)
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
        .output()
        .expect("the binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n"),
        String::from_utf8(output.stderr)
            .unwrap()
            .replace("\r\n", "\n"),
    )
}

/// An empty directory under `target/`, relative to the repository's root as the binary runs there.
fn scratch(name: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/parity-runs")
        .join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    format!("rust/target/parity-runs/{name}")
}

/// ADR-0039: the four run files Java's `verify` replays, two that match their printed fixtures, one whose recorded
/// trace another run gave (status 1), and one changed after it was written (status 2, refused before anything runs).
#[test]
fn replayed_run_files_match_java_verify() {
    check(
        &["replay", "src/test/fixtures/lab-session.run"],
        "lab-session-replay.txt",
    );
    check(
        &["replay", "src/test/fixtures/replicate-seed2.run"],
        "replicate-seed2-replay.txt",
    );
    let (status, out, err) = outcome(&["replay", "src/test/fixtures/replicate-seed2-edited.run"]);
    assert_eq!(1, status, "{err}");
    assert!(out
        .lines()
        .last()
        .unwrap()
        .starts_with("# replay mismatch: recorded 482 trace lines with sha256 cc09cd0c"));
    let (status, out, err) = outcome(&["replay", "src/test/fixtures/replicate-seed2-changed.run"]);
    assert_eq!(2, status);
    assert_eq!("", out);
    assert!(err.starts_with(
        "Refused src/test/fixtures/replicate-seed2-changed.run: Line 25: the file changed after it was written"
    ));
}

/// Java's `RunCommandsTest.commandLinesAreCheckedBeforeAnythingRuns`: what record, replay, and replay-check can check
/// is refused with status 2 before anything runs or is written.
#[test]
fn run_file_command_lines_are_checked_before_anything_runs() {
    let script = "src/test/fixtures/lab-session.script";
    let smoke = "src/test/fixtures/experiment-smoke.plan";
    let none = scratch("refused") + "/none";
    for args in [
        vec!["record"],
        vec!["record", script],
        vec!["record", script, "a.run", "b.run"],
        vec!["record", script, "a.run", "trace=lines"],
        vec!["record", script, "a.run", "seed=x"],
        vec!["record", script, "a.run", "scenario=raft"],
        vec!["record", script, "a.run", "seed=1"],
        vec!["record", "rust/target/parity-runs/missing.plan", &none],
        vec!["record", smoke, &none, "scenario=nothing"],
        vec!["record", smoke, &none, "seed=99"],
        vec!["replay"],
        vec!["replay", "a", "b"],
        vec!["replay-check"],
        vec!["replay-check", smoke, "a", "b"],
    ] {
        let (status, out, err) = outcome(&args);
        assert_eq!(2, status, "{args:?}: {out}{err}");
        assert!(!err.is_empty(), "{args:?}");
    }
    assert!(!std::path::Path::new(&format!("../{none}")).exists());
    let (status, _, err) = outcome(&["replay", "rust/target/parity-runs/missing.run"]);
    assert_eq!(2, status);
    assert!(err.starts_with("Cannot read "), "{err}");
    // Run: trace=digest leaves a script's trace out, trace=full keeps it, and the file replays.
    let out = scratch("select") + "/a.run";
    let (status, printed, _) = outcome(&["record", script, &out, "trace=digest"]);
    assert_eq!(0, status);
    assert_eq!(
        format!("# wrote {out} (15 calls, 606 trace lines)\n"),
        printed
    );
    let text = std::fs::read_to_string(format!("../{out}")).unwrap();
    assert!(text.contains("\ndigest lines=606 sha256="));
    let (status, _, _) = outcome(&["record", script, &out, "trace=full"]);
    assert_eq!(0, status);
    let (status, replayed, _) = outcome(&["replay", &out]);
    assert_eq!(0, status);
    let last = replayed.lines().last().unwrap();
    assert!(
        last.starts_with("# replay match: 606 trace lines, sha256 "),
        "{last}"
    );
    assert!(last.ends_with("; written by this build"), "{last}");
    // A plan's runs keep their SHA-256 alone by default, and their trace with trace=full.
    let plan = scratch("select-plan");
    let (status, _, _) = outcome(&["record", smoke, &plan, "scenario=raft", "seed=1"]);
    assert_eq!(0, status);
    let first = std::fs::read_to_string(format!("../{plan}/smoke-00001.run")).unwrap();
    assert!(first.contains("\ndigest lines="));
    let (status, _, _) = outcome(&[
        "record",
        smoke,
        &plan,
        "scenario=raft",
        "seed=1",
        "trace=full",
    ]);
    assert_eq!(0, status);
    let first = std::fs::read_to_string(format!("../{plan}/smoke-00001.run")).unwrap();
    assert!(first.contains("\ntrace lines="));
    let (status, printed, _) = outcome(&["replay", &plan]);
    assert_eq!(0, status);
    assert!(printed.ends_with("# replay 2 of 2 files matched\n"));
}

/// R28 (ADR-0044): `render` and `lab` take Java's command lines and refuse bad ones with Java's message, its usage
/// text, and status 2.
#[test]
fn render_and_lab_refuse_bad_command_lines_as_java_does() {
    for (args, message) in [
        (&["render"][..], "The render command needs a script file and a .png file"),
        (
            &["render", "src/test/fixtures/lab-session.script", "out.gif"],
            "The render command needs a script file and a .png file",
        ),
        (&["lab", "fifo=on"], "FIFO order needs clients (ADR-0028)"),
        (&["lab", "reads=follower"], "A read mode or a window needs clients"),
        (&["lab", "clients=-1"], "A lab has no clients or more, each with a window of at least 1"),
        (&["lab", "spares=-2"], "A lab has no spares or more, not -2"),
        (
            &["lab", "maxsessions=3"],
            "maxsessions=3 needs clients and expiry=T in the lab: only lab clients register, and only with a \
             session timeout (ADR-0023, ADR-0030)",
        ),
        (
            &["lab", "a.run", "b.run"],
            "A recorded run brings its own setup: lab FILE.run takes only out=FILE",
        ),
        (&["lab", "missing.run"], "Cannot read missing.run: missing.run"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_chronos"))
            .args(args)
            .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
            .output()
            .unwrap();
        assert_eq!(Some(2), output.status.code(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.starts_with(&format!("{message}\nUsage: ")), "{args:?}: {stderr}");
    }
}

/// `render FILE PNG` prints Java's line and writes a 1280x800 PNG; the pixels are Rust's own (ADR-0044).
#[test]
fn render_prints_java_s_line_and_writes_the_picture() {
    let png = std::env::temp_dir().join(format!("chronos-render-{}.png", std::process::id()));
    let png = png.to_string_lossy().into_owned();
    let printed = run(&["render", "src/test/fixtures/lab-session.script", &png]);
    assert_eq!(
        format!("# wrote {png} (1280x800) at t=200 after 7 actions\n"),
        printed
    );
    let bytes = std::fs::read(&png).unwrap();
    let decoded = chronos::chart::png::decode(&bytes).unwrap();
    assert_eq!((1280, 800), (decoded.width, decoded.height));
    // The same script draws the same bytes again.
    run(&["render", "src/test/fixtures/lab-session.script", &png]);
    assert_eq!(bytes, std::fs::read(&png).unwrap());
    let _ = std::fs::remove_file(png);
}

/// `lab` reads its commands from standard input and needs no display, where Java's refuses without one.
#[test]
fn lab_reads_commands_without_a_display() {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_chronos"))
        .args(["lab", "clients=1"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"step 40\nselect n6\nsend-selected x=1\nstep 20\nstate\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("> Handed x=1 to client n6\n"), "{text}");
    assert!(
        text.contains("t=60 leader=n1 failed=false ahead=- sel=n6 "),
        "{text}"
    );
}
