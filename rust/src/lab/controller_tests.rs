//! Java's `LabControllerTest`, case for case: selection, enablement, controls, messages, rewind, and clicks on the
//! time axis, without a window (ADR-0044).
use super::*;
use crate::consensus::RaftBody;
use crate::lab::script::parse_header;
use crate::lab::view::Status;

const DEFAULT: &str =
    "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0";

fn n(id: i64) -> NodeId {
    NodeId::new(id).unwrap()
}

fn set(ids: &[i64]) -> BTreeSet<NodeId> {
    ids.iter().map(|&id| n(id)).collect()
}

fn controller() -> LabController<'static> {
    LabController::new(LabSession::new(parse_header(DEFAULT).unwrap()).unwrap()).unwrap()
}

fn tail(script: &str) -> &str {
    &script[script.find('\n').unwrap() + 1..]
}

fn status(controller: &LabController, id: i64) -> Status {
    controller.view().node(n(id)).unwrap().status
}

#[test]
fn selection_decides_which_controls_apply() {
    let mut c = controller();
    assert!(!c.can_crash());
    assert!(!c.can_partition());
    assert!(!c.can_send_to_selected());
    assert!(!c.can_heal());
    c.select(n(2), false).unwrap();
    assert_eq!(&set(&[2]), c.selection());
    assert!(c.can_crash());
    assert!(!c.can_recover());
    assert!(c.can_partition());
    assert!(c.can_send_to_selected());
    c.select(n(1), true).unwrap();
    assert_eq!(&set(&[1, 2]), c.selection());
    assert!(!c.can_crash());
    assert!(c.can_partition());
    c.select(n(1), true).unwrap();
    assert_eq!(&set(&[2]), c.selection());
    c.select(n(1), false).unwrap();
    assert_eq!(&set(&[1]), c.selection());
    for i in 2..=5 {
        c.select(n(i), true).unwrap();
    }
    assert!(!c.can_partition());
    c.clear_selection().unwrap();
    assert!(c.selection().is_empty());
    c.select(n(2), false).unwrap();
    assert!(!c.can_transfer_to_selected());
    c.step(30).unwrap();
    assert!(c.can_transfer_to_selected());
    c.select(n(1), true).unwrap();
    assert!(!c.can_transfer_to_selected());
}

#[test]
fn controls_reach_the_session() {
    let mut c = controller();
    c.step(30).unwrap();
    assert_eq!(30, c.view().now.ticks());
    c.select(n(2), false).unwrap();
    c.crash_selected().unwrap();
    assert_eq!(Status::Down, status(&c, 2));
    assert_eq!("Crashed n2", c.message());
    assert!(c.can_recover());
    c.recover_selected().unwrap();
    assert_eq!(Status::Follower, status(&c, 2));
    c.partition_selected().unwrap();
    assert_eq!(vec![n(2)], c.view().partition_side);
    assert!(c.can_heal());
    c.heal().unwrap();
    assert!(c.view().partition_side.is_empty());
    c.send_to_leader("  y=2 ").unwrap();
    assert_eq!("Sent y=2 to n1", c.message());
    c.send_to_selected("z=3").unwrap();
    assert!(c
        .script()
        .unwrap()
        .ends_with("t=30 command n1 y=2\nt=30 command n2 z=3\nt=30 end\n"));
    c.transfer_to_selected().unwrap();
    assert_eq!("Asked n1 to transfer to n2", c.message());
    assert!(c
        .script()
        .unwrap()
        .ends_with("t=30 transfer n1 n2\nt=30 end\n"));
    c.step(20).unwrap();
    assert_eq!(Some(n(2)), c.view().leader);
}

#[test]
fn refusals_become_messages_not_errors() {
    let mut c = controller();
    c.send_to_leader("x=1").unwrap();
    assert_eq!(
        "No leader now: select a node to send the command anyway",
        c.message()
    );
    c.send_to_selected("x=1").unwrap();
    assert_eq!("Select exactly one node first", c.message());
    c.select(n(2), false).unwrap();
    c.send_to_selected("   ").unwrap();
    assert_eq!("Type a command first, for example x=1", c.message());
    c.recover_selected().unwrap();
    assert_eq!("n2 is not down", c.message());
    c.heal().unwrap();
    assert_eq!("There is no partition to heal", c.message());
    c.transfer_to_selected().unwrap();
    assert_eq!("No leader now to transfer from", c.message());
    c.step(30).unwrap();
    c.clear_selection().unwrap();
    c.transfer_to_selected().unwrap();
    assert_eq!("Select exactly one node first", c.message());
    c.select(n(2), false).unwrap();
    c.crash_selected().unwrap();
    c.crash_selected().unwrap();
    assert_eq!("n2 is already down", c.message());
    let replayed = LabSession::replay(&LabScript::parse(&c.script().unwrap()).unwrap()).unwrap();
    assert_eq!(1, replayed.actions().len());
}

#[test]
fn rewind_and_reset_start_over_deterministically() {
    let mut c = controller();
    c.step(40).unwrap();
    c.send_to_leader("x=1").unwrap();
    c.step(20).unwrap();
    c.select(n(2), false).unwrap();
    c.crash_selected().unwrap();
    let before = c.script().unwrap();
    c.rewind(10).unwrap();
    assert_eq!(50, c.view().now.ticks());
    assert_eq!("Rewound to t=50", c.message());
    assert!(c.script().unwrap().contains("t=40 command n1 x=1"));
    assert!(!c.script().unwrap().contains("crash"));
    assert_eq!(&set(&[2]), c.selection());
    assert!(c.can_crash());
    c.step(10).unwrap();
    c.crash_selected().unwrap();
    assert_eq!(before, c.script().unwrap());
    c.rewind(1000).unwrap();
    assert_eq!(0, c.view().now.ticks());
    c.step(5).unwrap();
    c.reset().unwrap();
    assert_eq!(0, c.view().now.ticks());
    assert_eq!("New run", c.message());
    assert!(!c.script().unwrap().contains("t=40"));
    assert!(LabScript::parse(&c.script().unwrap())
        .unwrap()
        .actions
        .is_empty());
}

#[test]
fn an_automatic_transfer_needs_only_a_leader() {
    let mut c = controller();
    assert!(!c.can_transfer_auto());
    c.transfer_auto().unwrap();
    assert_eq!("No leader now to transfer from", c.message());
    c.step(30).unwrap();
    c.select(n(3), false).unwrap();
    assert!(c.can_transfer_auto());
    c.transfer_auto().unwrap();
    assert_eq!("Asked n1 to transfer to a target it chooses", c.message());
    assert!(c
        .script()
        .unwrap()
        .ends_with("t=30 transfer n1 auto\nt=30 end\n"));
    c.step(20).unwrap();
    assert_eq!(Some(n(2)), c.view().leader);
    // A failed run takes no control: n1 fails at t=30 on a transfer to a server that does not exist.
    let mut session = LabSession::new(parse_header(DEFAULT).unwrap()).unwrap();
    let at = SimTime::new(30).unwrap();
    session.advance_to(at).unwrap();
    let network = session.cluster_mut().network_mut();
    network
        .schedule_input(at, n(1), RaftBody::TransferLeadership { target: n(9) })
        .unwrap();
    assert!(network.run_until(at, 1000).is_err());
    let failed = LabController::new(session).unwrap();
    assert!(failed.view().failed);
    assert!(failed.view().leader.is_some());
    assert!(!failed.can_transfer_auto());
}

#[test]
fn clients_take_operations_but_neither_crash_nor_transfer() {
    let header = format!("{DEFAULT} clients=2 reads=follower window=1");
    let mut c =
        LabController::new(LabSession::new(parse_header(&header).unwrap()).unwrap()).unwrap();
    c.step(50).unwrap();
    c.select(n(6), false).unwrap();
    assert!(!c.can_crash());
    assert!(!c.can_recover());
    assert!(!c.can_transfer_to_selected());
    assert!(c.can_send_to_selected());
    assert!(c.can_partition());
    c.send_to_selected("x=1").unwrap();
    assert_eq!("Handed x=1 to client n6", c.message());
    c.select(n(1), false).unwrap();
    c.send_to_selected("?x").unwrap();
    assert_eq!("Only a client reads: hand ?x to a client", c.message());
    assert_eq!(1, c.view().client(n(6)).unwrap().operations.len());
    for i in 2..=5 {
        c.select(n(i), true).unwrap();
    }
    assert!(c.can_partition());
    for i in 6..=7 {
        c.select(n(i), true).unwrap();
    }
    assert!(!c.can_partition());
}

/// At t=60, after x=1 to the leader at t=40 and n2 crashed at t=60.
fn crashed_at_sixty() -> LabController<'static> {
    let mut c = controller();
    c.step(40).unwrap();
    c.send_to_leader("x=1").unwrap();
    c.step(20).unwrap();
    c.select(n(2), false).unwrap();
    c.crash_selected().unwrap();
    c
}

#[test]
fn a_click_back_keeps_the_run_ahead_and_a_click_forward_replays_it() {
    let mut c = crashed_at_sixty();
    let at_sixty = c.view().clone();
    let script = c.script().unwrap();
    assert_eq!(None, c.ahead_to());
    assert_eq!(60, c.axis().unwrap().end);
    c.go_to(45).unwrap();
    assert_eq!(45, c.view().now.ticks());
    assert_eq!("Back at t=45; the run to t=60 is kept ahead", c.message());
    assert_eq!(Some(60), c.ahead_to());
    let parsed = LabScript::parse(&script).unwrap();
    let cut = LabScript::new(
        parsed.setup.clone(),
        parsed.actions[..1].to_vec(),
        SimTime::new(45).unwrap(),
    )
    .unwrap();
    assert_eq!(LabSession::replay(&cut).unwrap().view().unwrap(), *c.view());
    assert_eq!(
        "t=40 command n1 x=1\nt=45 end\n",
        tail(&c.script().unwrap())
    );
    assert_eq!(60, c.axis().unwrap().end);
    assert_eq!(Status::Down, c.axis().unwrap().status(n(2), 60).unwrap());
    assert_eq!(Status::Follower, status(&c, 2));
    c.go_to(30).unwrap();
    assert_eq!("Back at t=30; the run to t=60 is kept ahead", c.message());
    c.go_to(50).unwrap();
    assert_eq!("At t=50; the run to t=60 is kept ahead", c.message());
    c.go_to(60).unwrap();
    assert_eq!("At t=60", c.message());
    assert_eq!(at_sixty, *c.view());
    assert_eq!(script, c.script().unwrap());
    assert_eq!(None, c.ahead_to());
    c.go_to(70).unwrap();
    assert_eq!(70, c.view().now.ticks());
    assert_eq!("At t=70", c.message());
    c.go_to(70).unwrap();
    assert_eq!(70, c.view().now.ticks());
    assert!(c.go_to(-1).is_err());
}

#[test]
fn steps_follow_the_run_ahead_and_controls_branch_from_it() {
    let mut c = crashed_at_sixty();
    c.go_to(55).unwrap();
    c.step(10).unwrap();
    assert_eq!(65, c.view().now.ticks());
    assert_eq!(Status::Down, status(&c, 2));
    assert!(c.script().unwrap().contains("t=60 crash n2\n"));
    assert_eq!(None, c.ahead_to());
    c.go_to(55).unwrap();
    c.step(-1).unwrap();
    assert_eq!("Cannot advance by a negative number of ticks", c.message());
    assert_eq!(55, c.view().now.ticks());
    assert_eq!(Some(65), c.ahead_to());
    c.select(n(1), false).unwrap();
    c.recover_selected().unwrap();
    assert_eq!("n1 is not down", c.message());
    assert_eq!(Some(65), c.ahead_to());
    c.send_to_leader("y=2").unwrap();
    assert_eq!("Sent y=2 to n1; the run ahead was dropped", c.message());
    assert_eq!(None, c.ahead_to());
    c.step(10).unwrap();
    assert_eq!(Status::Follower, status(&c, 2));
    assert!(!c.script().unwrap().contains("crash"));
    assert_eq!(65, c.axis().unwrap().end);
    c.go_to(50).unwrap();
    c.rewind(10).unwrap();
    assert_eq!("Rewound to t=40; the run ahead was dropped", c.message());
    assert_eq!(None, c.ahead_to());
    assert_eq!(40, c.axis().unwrap().end);
    c.go_to(20).unwrap();
    c.reset().unwrap();
    assert_eq!("New run; the run ahead was dropped", c.message());
    assert_eq!(None, c.ahead_to());
    assert_eq!(0, c.axis().unwrap().end);
}

#[test]
fn a_click_back_to_tick_zero_keeps_the_actions_there() {
    let mut c = controller();
    c.select(n(3), false).unwrap();
    c.crash_selected().unwrap();
    c.select(n(1), false).unwrap();
    c.partition_selected().unwrap();
    c.step(30).unwrap();
    let script = c.script().unwrap();
    c.go_to(0).unwrap();
    assert_eq!("Back at t=0; the run to t=30 is kept ahead", c.message());
    assert_eq!(
        "t=0 crash n3\nt=0 partition n1\nt=0 end\n",
        tail(&c.script().unwrap())
    );
    assert_eq!(Status::Down, status(&c, 3));
    assert_eq!(vec![n(1)], c.view().partition_side);
    c.go_to(30).unwrap();
    assert_eq!(script, c.script().unwrap());
    assert_eq!(None, c.ahead_to());
}

#[test]
fn a_click_at_the_current_tick_changes_nothing() {
    let mut c = crashed_at_sixty();
    c.go_to(45).unwrap();
    c.select(n(1), false).unwrap();
    assert_eq!("", c.message());
    c.go_to(45).unwrap();
    assert_eq!("", c.message());
    assert_eq!(45, c.view().now.ticks());
    assert_eq!(Some(60), c.ahead_to());
    c.go_to(60).unwrap();
    c.select(n(2), false).unwrap();
    c.go_to(60).unwrap();
    assert_eq!("", c.message());
    assert_eq!(None, c.ahead_to());
}

#[test]
fn save_and_clock_messages() {
    let mut c = controller();
    assert!(!c.can_save());
    c.save().unwrap();
    assert_eq!(
        "Start the laboratory with out=FILE to save its runs",
        c.message()
    );
    c.select(n(2), false).unwrap();
    assert!(c.can_set_clock());
    c.set_clock_of_selected("abc").unwrap();
    assert_eq!(
        "Type a rate from 1 to 4000 per thousand, for example 500",
        c.message()
    );
    c.set_clock_of_selected(" 500 ").unwrap();
    assert_eq!("n2's clock runs at 500/1000", c.message());
    let saved = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let record = saved.clone();
    c.save_with(Box::new(move |session: &LabSession| {
        record.borrow_mut().push(session.now().ticks());
        Ok("Saved".to_string())
    }))
    .unwrap();
    assert!(c.can_save());
    c.save().unwrap();
    assert_eq!("Saved", c.message());
    assert_eq!(vec![0], *saved.borrow());
}
