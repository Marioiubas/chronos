//! The picture's texts against Java's `LabPanelTest`, `ClusterCanvas`, and `Inspector`, and its pixels against a
//! golden digest, since one build paints the same bytes everywhere (ADR-0044).
use super::*;
use crate::digest::sha256;
use crate::lab::{LabScript, LabSession};

fn fixture() -> LabScript {
    let file = format!(
        "{}/../src/test/fixtures/lab-session.script",
        env!("CARGO_MANIFEST_DIR")
    );
    LabScript::parse(&std::fs::read_to_string(file).unwrap()).unwrap()
}

fn n(id: i64) -> NodeId {
    NodeId::new(id).unwrap()
}

#[test]
fn the_sine_and_cosine_are_close_to_the_hosts() {
    for i in 0..96 {
        let turns = i as f64 / 96.0 - 0.25;
        let (sin, cos) = sin_cos(turns);
        let angle = turns * 2.0 * std::f64::consts::PI;
        assert!((sin - angle.sin()).abs() < 1e-12, "{i}");
        assert!((cos - angle.cos()).abs() < 1e-12, "{i}");
    }
}

#[test]
fn the_ring_starts_at_the_top_and_runs_clockwise() {
    let session = LabSession::replay(&fixture()).unwrap();
    let view = session.view().unwrap();
    let centers = layout(&view, 640, 520);
    let (first, second) = (centers[0].1, centers[1].1);
    assert_eq!(n(1), centers[0].0);
    assert_eq!(320, first.0);
    assert!(first.1 < second.1 && second.0 > first.0);
}

#[test]
fn texts_follow_java() {
    assert_eq!("pre-candidate", legend_label(Status::PreCandidate));
    assert_eq!("pre_candidate", status_name(Status::PreCandidate));
    assert_eq!(APPEND, message_color("AppendEntries+3"));
    assert_eq!(VOTE, message_color("PreVoteReply"));
    assert_eq!(READ, message_color("ReadIndex"));
    assert_eq!(INPUT_OTHER, message_color("Register"));
    assert!(is_cut(&[n(1)], n(1), n(2)));
    assert!(!is_cut(&[n(1), n(2)], n(1), n(2)));
    assert!(!is_cut(&[], n(1), n(2)));
    assert_eq!(Rgb(0xB1, 0xCB, 0xEF), faded(FOLLOWER));
    let session = LabSession::replay(&fixture()).unwrap();
    let view = session.view().unwrap();
    assert_eq!(
        format!("t=200   leader {}", view.leader.unwrap()),
        clock_text(&view)
    );
    assert_eq!("x", message_text(&view, "x"));
}

#[test]
fn the_inspector_shows_the_selected_node() {
    let session = LabSession::replay(&fixture()).unwrap();
    let view = session.view().unwrap();
    let none = inspect(&view, &BTreeSet::new()).unwrap();
    assert_eq!("Select a node", none.heading);
    assert!(none.fields.iter().all(|(_, value)| value.is_empty()));
    let two = inspect(&view, &[n(1), n(2)].into_iter().collect()).unwrap();
    assert_eq!("2 nodes selected", two.heading);
    let leader = view.leader.unwrap();
    let one = inspect(&view, &[leader].into_iter().collect()).unwrap();
    assert_eq!(format!("Node {leader}"), one.heading);
    assert_eq!(("status".to_string(), "leader".to_string()), one.fields[0]);
    assert_eq!(LOG_COLUMNS, one.columns);
    let node = view.node(leader).unwrap();
    assert_eq!(node.log.len(), one.rows.len());
    assert_eq!(
        format!("{} at {}/1000", node.clock, node.rate),
        one.fields[8].1
    );
}

#[test]
fn render_draws_the_same_bytes_every_time() {
    let session = LabSession::replay(&fixture()).unwrap();
    let controller = crate::app::lab::controller_for(&session).unwrap();
    let first = snapshot(&controller, WIDTH, HEIGHT).unwrap();
    let again = snapshot(&controller, WIDTH, HEIGHT).unwrap();
    assert_eq!(first, again);
    assert_eq!((WIDTH, HEIGHT), (first.width(), first.height()));
    // The leader's color is on the ring, the axis's current-tick line is black, and the panel is gray.
    assert!(first.pixels().chunks(3).any(|p| p == [0xE0, 0xA1, 0x00]));
    assert_eq!(Some(PANEL), first.get(WIDTH as i32 - 2, HEIGHT as i32 - 2));
    // Small sizes still draw, without panics.
    snapshot(&controller, 200, 150).unwrap();
    snapshot(&controller, 1, 1).unwrap();
    let digest = sha256::hex_digest(&crate::chart::png::encode(&first).unwrap());
    assert_eq!(GOLDEN, digest);
}

/// The SHA-256 of the fixture's PNG at 1280x800; a change to the drawing changes it on purpose.
const GOLDEN: &str = "35dc4ee2aad4d1bca40afdc79090977044d4e08d4ec3f5ef36072d9de78e5a8d";
