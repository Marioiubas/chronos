//! Java's `RunLabTest` (a recorded run opens at tick 0 with the rest ahead; Save run hands the whole run to the saver),
//! and the terminal laboratory's commands, options, and refusals (ADR-0044).
use super::*;
use crate::core::{NodeId, SimTime};
use crate::lab::LabAction;
use std::cell::RefCell;
use std::rc::Rc;

const RUN: &str =
    "# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0\n\
                   t=0 crash n3\nt=40 command n1 x=1\nt=60 recover n3\nt=100 end\n";

fn strings(options: &[&str]) -> Vec<String> {
    options.iter().map(|s| s.to_string()).collect()
}

fn scratch(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "chronos-lab-terminal-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir.to_string_lossy().into_owned()
}

fn drive(options: &[&str], commands: &str) -> String {
    let start = start(&strings(options)).unwrap();
    let mut controller = controller(&start).unwrap();
    let mut out = Vec::new();
    run(&mut controller, commands.as_bytes(), &mut out, false).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn a_recorded_run_opens_at_tick_zero_with_the_rest_ahead() {
    let run = LabScript::parse(RUN).unwrap();
    let mut controller = LabController::following(&run).unwrap();
    assert_eq!(0, controller.view().now.ticks());
    assert_eq!(Some(100), controller.ahead_to());
    assert_eq!(
        "Opened a run to t=100: step, play, or click the time axis to follow it",
        controller.message()
    );
    assert_eq!(
        "# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0\nt=0 crash n3\nt=0 end\n",
        controller.script().unwrap()
    );
    controller.step(50).unwrap();
    assert!(controller
        .script()
        .unwrap()
        .contains("t=40 command n1 x=1\nt=50 end\n"));
    controller.go_to(100).unwrap();
    assert_eq!(run.format(), controller.script().unwrap());
    assert_eq!(None, controller.ahead_to());
    assert_eq!(
        LabSession::replay(&run)
            .unwrap()
            .view()
            .unwrap()
            .recent_events,
        controller.view().recent_events
    );
    let instant = LabScript::parse(
        "# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0\nt=0 crash n3\nt=0 end\n",
    )
    .unwrap();
    let still = LabController::following(&instant).unwrap();
    assert_eq!(None, still.ahead_to());
    assert_eq!(instant.format(), still.script().unwrap());
}

#[test]
fn save_run_hands_the_whole_run_to_the_saver() {
    let run = LabScript::parse(RUN).unwrap();
    let mut controller = LabController::following(&run).unwrap();
    assert!(!controller.can_save());
    controller.save().unwrap();
    assert_eq!(
        "Start the laboratory with out=FILE to save its runs",
        controller.message()
    );
    let saved: Rc<RefCell<Vec<LabScript>>> = Rc::default();
    let record = saved.clone();
    controller
        .save_with(Box::new(move |session: &LabSession| {
            record.borrow_mut().push(session.script()?);
            Ok(format!("Saved the run to t={}", session.now().ticks()))
        }))
        .unwrap();
    assert!(controller.can_save());
    controller.step(20).unwrap();
    controller.save().unwrap();
    assert_eq!(vec![run.clone()], *saved.borrow());
    assert_eq!("Saved the run to t=100", controller.message());
    controller.select(NodeId::new(1).unwrap(), false).unwrap();
    controller.crash_selected().unwrap();
    assert_eq!(None, controller.ahead_to());
    controller.save().unwrap();
    let last = saved.borrow().last().unwrap().clone();
    assert_eq!(SimTime::new(20).unwrap(), last.end);
    assert_eq!(
        vec![
            run.actions[0].clone(),
            LabAction::Crash(SimTime::new(20).unwrap(), NodeId::new(1).unwrap())
        ],
        last.actions
    );
    controller
        .save_with(Box::new(|_: &LabSession| {
            Err(Error::State("Cannot write out.run: disk full".into()))
        }))
        .unwrap();
    controller.save().unwrap();
    assert_eq!("Cannot write out.run: disk full", controller.message());
}

#[test]
fn options_build_java_s_setups_and_refuse_with_java_s_messages() {
    let setup = setup(&strings(&[
        "clients=2",
        "reads=follower",
        "window=3",
        "regions=abbaa",
        "far=8",
    ]))
    .unwrap();
    assert_eq!(2, setup.clients);
    assert_eq!(3, setup.window);
    assert_eq!("abbaa", setup.regions);
    assert_eq!(8, setup.far);
    let message = |options: &[&str]| start(&strings(options)).unwrap_err().to_string();
    assert_eq!("FIFO order needs clients (ADR-0028)", message(&["fifo=on"]));
    assert_eq!(
        "A read mode or a window needs clients",
        message(&["reads=follower"])
    );
    assert_eq!("For input string: \"x\"", message(&["clients=x"]));
    assert_eq!(
        "A recorded run brings its own setup: lab FILE.run takes only out=FILE",
        message(&["a.run", "b.run"])
    );
    assert_eq!(
        "regions=abbaa places 5 servers, not 6: one letter per server",
        message(&["spares=1", "regions=abbaa", "far=8"])
    );
    let out = start(&strings(&["out=some//dir/x.run"])).unwrap();
    assert_eq!(Some("some/dir/x.run".to_string()), out.out);
}

#[test]
fn commands_drive_the_controller_and_print_the_view() {
    let text = drive(
        &[],
        "step 30\nselect n2\ncrash\nsend  x=1 \nstate\ngoto 10\nstate\nbogus\ngoto -1\nselect n9\nstep 2 3\nquit\nstep 5\n",
    );
    assert!(text.starts_with("t=0   leader none\n"));
    assert!(text.contains("> Crashed n2\n"));
    assert!(text.contains("> Sent x=1 to n1\n"));
    assert!(text.contains(
        "t=30 leader=n1 failed=false ahead=- sel=n2 can=recover,partition,transfer,auto,send-selected,clock,remove \
         msg=Sent x=1 to n1\n"
    ));
    assert!(text.contains("> Back at t=10; the run to t=30 is kept ahead\n"));
    assert!(text.contains("  ahead: the run to t=30 (step or goto to follow it)\n"));
    assert!(text.contains("! Unknown command 'bogus': type help for the commands\n"));
    assert!(text.contains("! No tick -1: ticks start at 0\n"));
    assert!(text.contains("! There is no node n9 in this laboratory\n"));
    assert!(text.contains("! step takes one number at most\n"));
    // Nothing after quit runs.
    assert!(!text.contains("t=15"));
}

#[test]
fn clients_show_their_operations_and_the_inspector_lists_them() {
    let text = drive(
        &["clients=2", "reads=follower"],
        "step 50\nselect n6\nsend-selected x=1\nsend-selected ?x\nstep 30\ninspect\nselect n1 n2 +n1\nstate\n",
    );
    assert!(text.contains("> Handed x=1 to client n6\n"));
    assert!(text.contains("Client n6\n"));
    assert!(text.contains("  reads        follower\n"));
    assert!(text.contains("  # | operation | status | answer\n"));
    assert!(text.contains("  1 | x=1 | done | \n"));
    assert!(text.contains("sel=n2 "));
}

#[test]
fn save_writes_a_run_file_that_lab_opens_again() {
    let dir = scratch("save");
    let out = format!("{dir}/nested/lab.run");
    let text = drive(
        &[&format!("out={out}")],
        "step 40\nsend x=1\nstep 20\nselect n3\ncrash\nstep 5\nsave\n",
    );
    assert!(
        text.contains(&format!("> Saved the run to t=65 in {out}\n")),
        "{text}"
    );
    let reopened = start(&strings(&[&out])).unwrap();
    let run = reopened.run.clone().unwrap();
    assert_eq!(65, run.end.ticks());
    assert_eq!(2, run.actions.len());
    let again = drive(&[&out], "goto 65\nscript\n");
    assert!(again.contains("t=60 crash n3\nt=65 end\n"));
    // A changed file is refused before the laboratory opens.
    let changed = std::fs::read_to_string(&out).unwrap().replace("x=1", "x=2");
    std::fs::write(&out, changed).unwrap();
    assert!(start(&strings(&[&out]))
        .unwrap_err()
        .to_string()
        .starts_with(&format!("Refused {out}:")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn png_draws_the_window_and_help_lists_the_commands() {
    let dir = scratch("png");
    std::fs::create_dir_all(&dir).unwrap();
    let png = format!("{dir}/lab.png");
    let text = drive(&[], &format!("step 30\npng {png}\npng nothing\nhelp\n"));
    assert!(text.contains(&format!("Wrote {png} (1280x800) at t=30\n")));
    assert!(text.contains("! png takes a .png file\n"));
    assert!(text.contains(HELP));
    let decoded = crate::chart::png::decode(&std::fs::read(&png).unwrap()).unwrap();
    assert_eq!((1280, 800), (decoded.width, decoded.height));
    let _ = std::fs::remove_dir_all(dir);
}
