//! `lab` without a window (ADR-0044): the laboratory's controls typed as commands, with the view printed after each.
//!
//! Java's `lab` opens a Swing window and refuses to start without a display. The standard library has no window
//! toolkit, so the Rust `lab` reads commands from its input instead: each command is one of the window's buttons or
//! clicks, given to the same [`LabController`] the window would drive (Java's `LabController`, ported), and the
//! messages are the window's. It takes Java's options, `FILE.run` to open a run the laboratory wrote, and `out=FILE`
//! for Save run (ADR-0039); `png FILE` draws the window as `render` does. Because it needs no display, it also runs
//! where Java's `lab` refuses, such as a cloud session or a test reading commands from a file.

use super::raft::{self, is_on, raft_options};
use super::{files, run_commands, run_file};
use crate::error::{argument, Error, Result};
use crate::lab::script::parse_node;
use crate::lab::{LabController, LabScript, LabSession, LabSetup};
use crate::picture;
use std::io::{BufRead, Write};

const OUT: &str = "out=";
const MAX_SESSIONS: &str = "maxsessions=";
/// The suffix of a run file (Java's `RunCommands.SUFFIX`).
pub const SUFFIX: &str = ".run";

/// What `lab` opens: a new run of a setup or a recorded run, and where Save run writes, if anywhere.
#[derive(Debug, Clone)]
pub struct Start {
    pub setup: Option<LabSetup>,
    pub run: Option<LabScript>,
    pub out: Option<String>,
}

/// Java's `labStart`: `out=FILE` anywhere, and either a first option `FILE.run` alone, opened and checked now, or the
/// setup's options.
pub fn start(options: &[String]) -> Result<Start> {
    let mut out = None;
    let mut rest = Vec::new();
    for option in options {
        match option.strip_prefix(OUT) {
            Some(file) => out = Some(files::normalize(file)),
            None => rest.push(option.clone()),
        }
    }
    if rest.first().is_some_and(|first| first.ends_with(SUFFIX)) {
        if rest.len() != 1 {
            return argument(
                "A recorded run brings its own setup: lab FILE.run takes only out=FILE",
            );
        }
        return Ok(Start {
            setup: None,
            run: Some(openable(&rest[0])?),
            out,
        });
    }
    Ok(Start {
        setup: Some(setup(&rest)?),
        run: None,
        out,
    })
}

/// Java's `labOptions`: the Raft demos' options, plus clients, their read mode and window, FIFO order, what clients
/// have seen, spares, regions, and a bound on sessions, checked in Java's order so that the same mistake gives the
/// same message.
pub fn setup(options: &[String]) -> Result<LabSetup> {
    let mut clients = 0;
    let mut reads = crate::consensus::ReadMode::ReadIndex;
    let mut window = 1;
    let mut spares = 0;
    let mut fifo = false;
    let mut seen = false;
    let mut max_sessions: Option<i32> = None;
    let mut placement = Vec::new();
    let mut rest = Vec::new();
    for option in options {
        let number = |key: &str| super::options::number::<i32>(&option[key.len()..]);
        if option.starts_with(MAX_SESSIONS) {
            max_sessions = Some(number(MAX_SESSIONS)?);
        } else if option.starts_with("regions=") || option.starts_with("far=") {
            placement.push(option.as_str());
        } else if option.starts_with("fifo=") {
            fifo = is_on(option)?;
        } else if option.starts_with("seen=") {
            seen = is_on(option)?;
        } else if option.starts_with("spares=") {
            spares = number("spares=")?;
        } else if option.starts_with("clients=") {
            clients = number("clients=")?;
        } else if let Some(mode) = option.strip_prefix("reads=") {
            reads = crate::consensus::ReadMode::parse(mode)?;
        } else if option.starts_with("window=") {
            window = number("window=")?;
        } else {
            rest.push(option.clone());
        }
    }
    let demo = raft_options(&rest)?;
    if !demo.unported.is_empty() {
        return Err(Error::Argument(format!(
            "Not yet ported to Rust: {} (ADR-0041); the Java program runs it.",
            demo.unported.join(" ")
        )));
    }
    // Java's labSetup: the default lab (five servers 2 ticks apart, the demos' timing) with the options' conditions
    // and Raft features; the demos' timing is the lab's, so the configuration carries over whole.
    let mut setup = LabSetup {
        nodes: 5,
        latency: 2,
        config: demo.config,
        conditions: demo.conditions,
        clients: 0,
        reads: crate::consensus::ReadMode::ReadIndex,
        window: 1,
        spares: 0,
        fifo: false,
        regions: String::new(),
        far: 2,
        seen: false,
    }
    .checked()?;
    setup = LabSetup { spares, ..setup }.checked()?;
    if clients != 0 || reads != crate::consensus::ReadMode::ReadIndex || window != 1 {
        setup = LabSetup {
            clients,
            reads,
            window,
            ..setup
        }
        .checked()?;
    }
    setup = LabSetup { fifo, ..setup }.checked()?; // a FIFO lab without clients fails here (ADR-0028)
    setup = LabSetup { seen, ..setup }.checked()?; // so does one whose clients track what they have seen (ADR-0036)
    let mesh = raft::mesh(&placement, setup.nodes + setup.spares)?;
    if mesh.is_placed() {
        setup = LabSetup {
            regions: mesh.regions().to_string(),
            far: mesh.far(),
            ..setup
        }
        .checked()?;
    }
    if let Some(sessions) = max_sessions {
        let mut config = setup.config;
        config.max_sessions = sessions;
        config = config.checked()?;
        setup = LabSetup { config, ..setup }.checked()?;
    }
    Ok(setup)
}

/// Java's `RunCommands.openable`: the lab script of a run file the laboratory wrote, refused when its replay gives
/// another trace than the one recorded.
pub fn openable(path: &str) -> Result<LabScript> {
    let file = run_commands::parse(path)?;
    let script = file.lab_script()?;
    if file.lab_digest(&script)? != file.trace_digest {
        return argument(format!(
            "Refused {}: the laboratory's replay of it gives another trace than the one recorded; replay FILE \
             shows where it differs",
            files::normalize(path)
        ));
    }
    Ok(script)
}

/// Java's `RunCommands.save`: the session's run as a run file with its trace, written to `out`; the message says
/// where, and a failure to write is a state error the laboratory shows as its message.
pub fn save(run: &LabSession, out: &str) -> Result<String> {
    let build = crate::provenance::current();
    let file = run_file::RunFile::of_lab(
        &run_file::lab_name(run.setup())?,
        run,
        &run_file::Provenance::of_build(&build),
        true,
    )?;
    let text = file.format()?;
    let path = std::path::Path::new(out);
    let failed = |error: std::io::Error| Error::State(format!("Cannot write {out}: {error}"));
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    std::fs::write(path, text).map_err(failed)?;
    Ok(format!("Saved the run to t={} in {out}", file.end))
}

/// Java's `LabCommands.controller`: a new session of the setup, or tick 0 of the recorded run with the rest ahead,
/// saving to `out` if given.
pub fn controller(start: &Start) -> Result<LabController<'static>> {
    let mut controller = match (&start.setup, &start.run) {
        (Some(setup), None) => LabController::new(LabSession::new(setup.clone())?)?,
        (None, Some(run)) => LabController::following(run)?,
        _ => return argument("The laboratory opens a new run or a recorded one"),
    };
    if let Some(out) = start.out.clone() {
        controller.save_with(Box::new(move |session: &LabSession| save(session, &out)))?;
    }
    Ok(controller)
}

/// The commands, as `help` prints them.
pub const HELP: &str = "\
Commands (each one a button or click of the Java window):
  step [N]            run N ticks, 1 by default (Step; +10 is step 10)
  +10                 run 10 ticks
  rewind [N]          back N ticks by re-running from tick 0, 10 by default (Rewind 10)
  reset               a new run (Reset)
  goto TICK           a click on the time axis: back to TICK keeps the run ahead, forward replays it
  select NODE...      select these nodes (a click); select +NODE adds or removes one (a ctrl-click)
  clear               select nothing
  crash | recover     crash or recover the selected server
  partition | heal    cut the selected nodes off from the rest, or heal the partition
  transfer            ask the leader to hand over to the selected server (Transfer here)
  transfer auto       ask the leader to hand over to a server it chooses (Transfer (auto))
  send CMD            send a command such as x=1 to the leader (Send to leader)
  send-selected CMD   send it to the selected node, or hand it or a read such as ?x to a client
  clock RATE          the selected server's clock rate per thousand (Set clock)
  add | remove        add the selected server to the cluster, or remove it
  save                write the run where out=FILE said (Save run)
  png FILE.png        draw the window as render does
  inspect             the inspector: the selected node's details and log, or a client's operations
  events              the newest events
  script              the run as a lab script
  state               one line for scripts: tick, leader, run ahead, selection, controls that apply, message
  help                this text
  quit                end the laboratory";

/// Reads commands from `input` until it ends or says `quit`, printing the view after each one to `output`; a prompt
/// `lab> ` precedes each when `prompt` is set.
pub fn run(
    controller: &mut LabController,
    mut input: impl BufRead,
    output: &mut impl Write,
    prompt: bool,
) -> Result<()> {
    let io = |error: std::io::Error| {
        Error::Failed(format!("Cannot write the laboratory's output: {error}"))
    };
    write!(output, "{}", frame(controller)?).map_err(io)?;
    loop {
        if prompt {
            write!(output, "lab> ").map_err(io)?;
            output.flush().map_err(io)?;
        }
        let mut line = String::new();
        let read = input
            .read_line(&mut line)
            .map_err(|error| Error::Failed(format!("Cannot read a command: {error}")))?;
        if read == 0 {
            break;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&verb, args)) = words.split_first() else {
            continue;
        };
        if verb == "quit" || verb == "exit" {
            break;
        }
        match command(controller, verb, args, &line) {
            Ok(Some(text)) => write!(output, "{text}").map_err(io)?,
            Ok(None) => write!(output, "{}", frame(controller)?).map_err(io)?,
            // A typing mistake is shown and the laboratory goes on, as the window shows a refusal.
            Err(Error::Argument(message)) => writeln!(output, "! {message}").map_err(io)?,
            Err(other) => return Err(other),
        }
    }
    Ok(())
}

/// Runs one command; `Some` text to print instead of the view, `None` to print the view.
fn command(
    controller: &mut LabController,
    verb: &str,
    args: &[&str],
    line: &str,
) -> Result<Option<String>> {
    let count = |default: i64| -> Result<i64> {
        match args {
            [] => Ok(default),
            [n] => super::options::number(n),
            _ => argument(format!("{verb} takes one number at most")),
        }
    };
    let none = |args: &[&str]| {
        if args.is_empty() {
            Ok(())
        } else {
            argument(format!("{verb} takes nothing more"))
        }
    };
    // The text after the verb, as typed: a command keeps its own spaces.
    let rest = line.trim_start()[verb.len()..].to_string();
    match verb {
        "step" => controller.step(count(1)?)?,
        "+10" => {
            none(args)?;
            controller.step(10)?
        }
        "rewind" => controller.rewind(count(10)?)?,
        "reset" => {
            none(args)?;
            controller.reset()?
        }
        "goto" => match args {
            [tick] => {
                let tick: i64 = super::options::number(tick)?;
                if tick < 0 {
                    return argument(format!("No tick {tick}: ticks start at 0"));
                }
                controller.go_to(tick)?
            }
            _ => return argument("goto takes a tick"),
        },
        "select" => {
            if args.is_empty() {
                return argument("select takes one node or more, for example select n2");
            }
            for (i, token) in args.iter().enumerate() {
                let (toggle, name) = match token.strip_prefix('+') {
                    Some(name) => (true, name),
                    None => (false, *token),
                };
                let node = parse_node(name)?;
                let view = controller.view();
                if !view.is_server(node) && view.client(node).is_err() {
                    return argument(format!("There is no node {node} in this laboratory"));
                }
                if toggle {
                    controller.select(node, true)?;
                } else if i == 0 {
                    controller.select(node, false)?;
                } else if !controller.selection().contains(&node) {
                    controller.select(node, true)?;
                }
            }
        }
        "clear" => {
            none(args)?;
            controller.clear_selection()?
        }
        "crash" => {
            none(args)?;
            controller.crash_selected()?
        }
        "recover" => {
            none(args)?;
            controller.recover_selected()?
        }
        "partition" => {
            none(args)?;
            controller.partition_selected()?
        }
        "heal" => {
            none(args)?;
            controller.heal()?
        }
        "transfer" => match args {
            [] => controller.transfer_to_selected()?,
            ["auto"] => controller.transfer_auto()?,
            _ => return argument("transfer takes nothing, or auto"),
        },
        "send" => controller.send_to_leader(&rest)?,
        "send-selected" => controller.send_to_selected(&rest)?,
        "clock" => controller.set_clock_of_selected(&rest)?,
        "add" => {
            none(args)?;
            controller.add_selected()?
        }
        "remove" => {
            none(args)?;
            controller.remove_selected()?
        }
        "save" => {
            none(args)?;
            controller.save()?
        }
        "png" => match args {
            [file] if file.ends_with(".png") => {
                let picture = picture::snapshot(controller, picture::WIDTH, picture::HEIGHT)?;
                let bytes = crate::chart::png::encode(&picture)?;
                let file = files::normalize(file);
                std::fs::write(&file, bytes)
                    .map_err(|error| Error::Argument(format!("Cannot write {file}: {error}")))?;
                return Ok(Some(format!(
                    "Wrote {file} ({}x{}) at t={}\n",
                    picture::WIDTH,
                    picture::HEIGHT,
                    controller.view().now.ticks()
                )));
            }
            _ => return argument("png takes a .png file"),
        },
        "inspect" => {
            none(args)?;
            return Ok(Some(inspection(controller)?));
        }
        "events" => {
            none(args)?;
            let events = &controller.view().recent_events;
            let shown = &events[events.len().saturating_sub(picture::EVENT_ROWS)..];
            return Ok(Some(shown.iter().map(|e| format!("{e}\n")).collect()));
        }
        "script" => {
            none(args)?;
            return Ok(Some(controller.script()?));
        }
        "state" => {
            none(args)?;
            return Ok(Some(state(controller)));
        }
        "help" => return Ok(Some(format!("{HELP}\n"))),
        _ => {
            return argument(format!(
                "Unknown command '{verb}': type help for the commands"
            ))
        }
    }
    Ok(None)
}

/// The view as text: the clock, each server and client with its state, the partition, the time axis's line for the
/// current tick, the run ahead, the controls that apply now, and the message.
pub fn frame(controller: &LabController) -> Result<String> {
    let view = controller.view();
    let selection = controller.selection();
    let mut text = format!("{}\n", picture::clock_text(view));
    for node in &view.nodes {
        let log = if node.snapshot_index == 0 {
            node.log.len().to_string()
        } else {
            format!("{}+{}", node.snapshot_index, node.log.len())
        };
        text += &format!(
            "  {}{:<4} {:<13} term {:<3} log {:<6} commit {}{}\n",
            if selection.contains(&node.id) {
                '*'
            } else {
                ' '
            },
            node.id.to_string(),
            picture::status_name(node.status).replace('_', "-"),
            node.term,
            log,
            node.commit_index,
            if view.outside_membership(node.id)? {
                "  (outside the membership)"
            } else {
                ""
            }
        );
    }
    for client in &view.clients {
        text += &format!(
            "  {}{:<4} client        {}/{}  {}\n",
            if selection.contains(&client.id) {
                '*'
            } else {
                ' '
            },
            client.id.to_string(),
            picture::finished(client),
            client.operations.len(),
            picture::client_line(client)
        );
    }
    if !view.partition_side.is_empty() {
        let side: Vec<String> = view.partition_side.iter().map(|n| n.to_string()).collect();
        text += &format!("  partition: {} cut off from the rest\n", side.join(","));
    }
    let axis = controller.axis()?;
    text += &format!("  axis: {}\n", axis.describe(view.now.ticks() as i64)?);
    if let Some(end) = controller.ahead_to() {
        text += &format!("  ahead: the run to t={end} (step or goto to follow it)\n");
    }
    let mut enabled = Vec::new();
    for control in picture::toolbar(controller).into_iter().flatten() {
        // The terminal has no Play timer (ADR-0044): `step N` runs N ticks at once.
        if control.enabled && control.label != "Play" {
            enabled.push(control.label);
        }
    }
    for row in picture::inspector_controls(controller) {
        for control in row {
            if control.enabled {
                enabled.push(control.label);
            }
        }
    }
    text += &format!("  controls: {}\n", enabled.join(", "));
    let message = picture::message_text(view, controller.message());
    if !message.is_empty() {
        text += &format!("> {message}\n");
    }
    Ok(text)
}

/// One line for comparisons: the tick, the leader, the end of the run ahead, the selection, the controls that apply
/// (the controller's `can_*` checks in a fixed order), and the message.
pub fn state(controller: &LabController) -> String {
    let view = controller.view();
    let selection: Vec<String> = controller
        .selection()
        .iter()
        .map(|n| n.to_string())
        .collect();
    let checks = [
        ("crash", controller.can_crash()),
        ("recover", controller.can_recover()),
        ("partition", controller.can_partition()),
        ("heal", controller.can_heal()),
        ("transfer", controller.can_transfer_to_selected()),
        ("auto", controller.can_transfer_auto()),
        ("send-selected", controller.can_send_to_selected()),
        ("clock", controller.can_set_clock()),
        ("add", controller.can_add_selected()),
        ("remove", controller.can_remove_selected()),
        ("save", controller.can_save()),
    ];
    let enabled: Vec<&str> = checks
        .iter()
        .filter(|(_, on)| *on)
        .map(|(name, _)| *name)
        .collect();
    format!(
        "t={} leader={} failed={} ahead={} sel={} can={} msg={}\n",
        view.now.ticks(),
        view.leader.map_or("-".into(), |n| n.to_string()),
        view.failed,
        controller
            .ahead_to()
            .map_or("-".into(), |end| end.to_string()),
        selection.join(","),
        enabled.join(","),
        controller.message()
    )
}

/// The inspector as text: its heading, fields, and table.
fn inspection(controller: &LabController) -> Result<String> {
    let shown = picture::inspect(controller.view(), controller.selection())?;
    let mut text = format!("{}\n", shown.heading);
    if controller.selection().len() != 1 {
        return Ok(text);
    }
    for (name, value) in &shown.fields {
        text += &format!("  {name:<12} {value}\n");
    }
    text += &format!("  {}\n", shown.columns.join(" | "));
    for row in &shown.rows {
        text += &format!("  {}\n", row.join(" | "));
    }
    Ok(text)
}

#[cfg(test)]
#[path = "lab_terminal_tests.rs"]
mod tests;
