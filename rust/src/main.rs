//! The `chronos` command line, ported from the Java `ChronosApplication` one command at a time (ADR-0041).
//! A command not yet ported is refused with exit status 2, as the Java program refuses an unknown one.

use chronos::app;
use chronos::consensus::{AfterExpiry, ReadMode};
use chronos::core::SimTime;
use chronos::error::{Error, Result};
use chronos::simulation::DeterministicScheduler;
use std::process::ExitCode;

/// The Java program's usage text, printed after an argument error as the Java program prints it.
const USAGE: &str = concat!(
    "Usage: java -jar chronos.jar [flood] [seed=N] [jitter=TICKS] [loss=PER_MILLE]\n",
    "       java -jar chronos.jar raft|replicate|stale-leader [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar catch-up [wide=on|off] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar partition minority-leader|majority-leader [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar client at-most-once|at-least-once|exactly-once [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar stale-read local|read-index [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar handover transfer|crash|lost-target|auto|down-target|down-auto [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar membership add|remove|remove-leader|add-ahead|replace|replace-joint [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar pipeline WINDOW [fifo=on|off] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar readers read-index|follower|serializable [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar read-back read-index|follower|serializable [seen=on|off] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar sessions stop|reregister [retried=on|off] [maxsessions=N] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar drift lease|read-index RATE [clock=leader|followers] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar power-loss writes|election [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]\n",
    "       java -jar chronos.jar lab [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off] [clients=N] [reads=local|read-index|follower|serializable] [window=W] [fifo=on|off] [seen=on|off] [spares=N] [maxsessions=N, with clients and expiry] [out=FILE]\n",
    "       java -jar chronos.jar lab FILE.run [out=FILE]\n",
    "       java -jar chronos.jar script FILE\n",
    "       java -jar chronos.jar render FILE PNG\n",
    "       java -jar chronos.jar axis FILE\n",
    "       java -jar chronos.jar axis-check PLAN [DIR]\n",
    "       java -jar chronos.jar record SCRIPT FILE.run [trace=full|digest]\n",
    "       java -jar chronos.jar record PLAN DIR [scenario=NAME] [seed=N] [trace=digest|full]\n",
    "       java -jar chronos.jar replay FILE.run|DIR\n",
    "       java -jar chronos.jar replay-check PLAN [DIR]\n",
    "       java -jar chronos.jar experiment PLAN\n",
    "       java -jar chronos.jar timeline PLAN\n",
    "       java -jar chronos.jar report PLAN DIR\n",
    "       java -jar chronos.jar ordering",
);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let demo = args.first().map(String::as_str).unwrap_or("flood");
    let options = args.get(1..).unwrap_or(&[]);
    // As in Java, the command line is checked before anything runs, so a usage error never masks a run failure.
    let selected = match select(demo, options) {
        Ok(Selection::Run(selected)) => selected,
        Ok(Selection::Unported(what)) => {
            eprintln!("Not yet ported to Rust: {what} (ADR-0041); the Java program runs it.");
            return ExitCode::from(2);
        }
        Err(error) => {
            eprintln!("{error}");
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match selected() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}

type Command = Box<dyn FnOnce() -> Result<()>>;

/// The command for a demo and its options, validated; `None` for a command not yet ported.
/// What a command line selects: a command to run, or one the port does not run yet, named as given.
enum Selection {
    Run(Command),
    Unported(String),
}

fn select(demo: &str, options: &[String]) -> Result<Selection> {
    Ok(Selection::Run(match demo {
        "flood" => {
            let conditions = app::flood::conditions(options)?;
            Box::new(move || print(app::flood::render(conditions)?))
        }
        "raft" => {
            let raft = app::raft::raft_options(options)?;
            if !raft.unported.is_empty() {
                return Ok(Selection::Unported(format!(
                    "raft {}",
                    raft.unported.join(" ")
                )));
            }
            Box::new(move || print(app::raft::render(&raft.mesh, raft.config, raft.conditions)?))
        }
        "replicate" => {
            let raft = app::raft::raft_options(options)?;
            if !raft.unported.is_empty() {
                return Ok(Selection::Unported(format!(
                    "replicate {}",
                    raft.unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::replicate::render(
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "partition" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The partition demo needs minority-leader or majority-leader".into(),
                ));
            };
            let placement = app::partition::Placement::parse(label)?;
            let raft = app::raft::raft_options(&options[1..])?;
            if !raft.unported.is_empty() {
                return Ok(Selection::Unported(format!(
                    "partition {label} {}",
                    raft.unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::partition::render(
                    placement,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "client" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The client demo needs at-most-once, at-least-once, or exactly-once".into(),
                ));
            };
            let mode = chronos::consensus::Mode::parse(label)?;
            let raft = app::raft::raft_options(&options[1..])?;
            if !raft.unported.is_empty() {
                return Ok(Selection::Unported(format!(
                    "client {label} {}",
                    raft.unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::client::render(
                    mode,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "stale-read" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The stale-read demo needs local or read-index".into(),
                ));
            };
            let mode = app::stale_read::mode(label)?;
            let raft = app::raft::raft_options(&options[1..])?;
            if !raft.unported.is_empty() {
                return Ok(Selection::Unported(format!(
                    "stale-read {label} {}",
                    raft.unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::stale_read::render(
                    mode,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "handover" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The handover demo needs transfer, crash, lost-target, auto, down-target, or down-auto".into(),
                ));
            };
            let variant = app::handover::Variant::parse(label)?;
            let raft = app::raft::raft_options(&options[1..])?;
            if !raft.unported.is_empty() {
                let mut unported = vec![label.clone()];
                unported.extend(raft.unported.iter().cloned());
                return Ok(Selection::Unported(format!(
                    "handover {}",
                    unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::handover::render(
                    variant,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "catch-up" => {
            let mut wide = false;
            let mut others = Vec::new();
            for option in options {
                if option.starts_with("wide=") {
                    wide = app::raft::is_on(option)?;
                } else {
                    others.push(option.clone());
                }
            }
            let raft = app::raft::raft_options(&others)?;
            if !raft.unported.is_empty() {
                return Ok(Selection::Unported(format!(
                    "catch-up {}",
                    raft.unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::catch_up::render(
                    wide,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "membership" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The membership demo needs add, remove, remove-leader, add-ahead, replace, or replace-joint"
                        .into(),
                ));
            };
            let variant = app::membership::Variant::parse(label)?;
            let raft = app::raft::raft_options(&options[1..])?;
            if !raft.unported.is_empty() {
                let mut unported = vec![label.clone()];
                unported.extend(raft.unported.iter().cloned());
                return Ok(Selection::Unported(format!(
                    "membership {}",
                    unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::membership::render(
                    variant,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "pipeline" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The pipeline demo needs a window, for example 4".into(),
                ));
            };
            let window = app::pipeline::window(label)?;
            let mut fifo = false;
            let mut others = Vec::new();
            for option in &options[1..] {
                if option.starts_with("fifo=") {
                    fifo = app::raft::is_on(option)?; // ADR-0028: the client's FIFO order
                } else {
                    others.push(option.clone());
                }
            }
            let raft = app::raft::raft_options(&others)?;
            if !raft.unported.is_empty() {
                let mut unported = vec![label.clone()];
                if fifo {
                    unported.push("fifo=on".to_string());
                }
                unported.extend(raft.unported.iter().cloned());
                return Ok(Selection::Unported(format!(
                    "pipeline {}",
                    unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::pipeline::render(
                    window,
                    fifo,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "drift" => {
            if options.len() < 2 {
                return Err(Error::Argument(
                    "The drift demo needs lease or read-index and a clock rate, for example lease 100".into(),
                ));
            }
            let mode = ReadMode::parse(&options[0])?;
            let rate: i32 = app::options::number(&options[1])?;
            // ADR-0029: clock=leader|followers names the clocks the fault changes; given twice, the last wins.
            let mut clock = app::drift::Clock::Leader;
            let mut rest = Vec::new();
            for option in &options[2..] {
                if let Some(label) = option.strip_prefix("clock=") {
                    clock = app::drift::Clock::parse(label)?;
                } else {
                    rest.push(option.clone());
                }
            }
            // As Java's driftOptions: the Raft options without the bound, the demo's lease, then each bound named.
            let mut raft = app::raft::raft_options(
                &rest
                    .iter()
                    .filter(|option| !option.starts_with("lease="))
                    .cloned()
                    .collect::<Vec<_>>(),
            )?;
            raft.config = app::drift::leasing(raft.config)?;
            for option in rest.iter().filter(|o| o.starts_with("lease=")) {
                raft.config.lease_bound = app::options::number(&option["lease=".len()..])?;
                raft.config = raft.config.checked()?;
            }
            // Fail on a bad mode or rate before anything runs.
            if mode != ReadMode::Lease && mode != ReadMode::ReadIndex {
                return Err(Error::Argument(format!(
                    "The drift demo reads by lease or read-index, not {}",
                    mode.label()
                )));
            }
            if !(1..=4000).contains(&rate) {
                return Err(Error::Argument(format!(
                    "A clock rate is 1 to 4000 per thousand, not {rate}"
                )));
            }
            // ADR-0029: the fault scales a drawn rate, so the drift can push a rate beyond 4000.
            app::drift::require_rate(rate, raft.conditions.max_drift_per_mille())?;
            if !raft.unported.is_empty() {
                let mut named = vec![options[0].clone(), options[1].clone()];
                named.extend(raft.unported.iter().cloned());
                return Ok(Selection::Unported(format!("drift {}", named.join(" "))));
            }
            Box::new(move || {
                print(app::drift::render(
                    mode,
                    clock,
                    rate,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "read-back" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The read-back demo needs read-index, follower, or serializable".into(),
                ));
            };
            let mode = app::read_back::mode(label)?;
            let mut seen = false;
            let mut others = Vec::new();
            for option in &options[1..] {
                if option.starts_with("seen=") {
                    seen = app::raft::is_on(option)?; // ADR-0036: the clients track the highest index they have seen
                } else {
                    others.push(option.clone());
                }
            }
            let raft = app::raft::raft_options(&others)?;
            if !raft.unported.is_empty() {
                let mut unported = vec![label.clone()];
                if seen {
                    unported.push("seen=on".to_string());
                }
                unported.extend(raft.unported.iter().cloned());
                return Ok(Selection::Unported(format!(
                    "read-back {}",
                    unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::read_back::render(
                    mode,
                    seen,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "sessions" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The sessions demo needs stop or reregister".into(),
                ));
            };
            let after_expiry = AfterExpiry::parse(label)?;
            // ADR-0030: retried=on|off, every client's registrations and keep-alives retried with their numbers.
            let mut retried = false;
            let mut retried_options = Vec::new();
            let mut others = Vec::new();
            for option in &options[1..] {
                if option.starts_with("retried=") {
                    retried = app::raft::is_on(option)?;
                    retried_options.push(option.clone());
                } else {
                    others.push(option.clone());
                }
            }
            // As Java's sessionsOptions: the Raft options without the bound, then the bound, then the default
            // timeout unless expiry= is named.
            const MAX_SESSIONS: &str = "maxsessions=";
            let mut raft = app::raft::raft_options(
                &others
                    .iter()
                    .filter(|option| !option.starts_with(MAX_SESSIONS))
                    .cloned()
                    .collect::<Vec<_>>(),
            )?;
            let mut bounds = Vec::new();
            for option in others.iter().filter(|o| o.starts_with(MAX_SESSIONS)) {
                raft.config.max_sessions = app::options::number(&option[MAX_SESSIONS.len()..])?;
                raft.config = raft.config.checked()?;
                bounds.push(option.clone());
            }
            if !others.iter().any(|option| option.starts_with("expiry=")) {
                raft.config.session_timeout = app::sessions::EXPIRY;
            }
            if !raft.unported.is_empty() {
                let mut named = vec![label.clone()];
                named.extend(retried_options);
                named.extend(bounds);
                named.extend(raft.unported.iter().cloned());
                return Ok(Selection::Unported(format!("sessions {}", named.join(" "))));
            }
            Box::new(move || {
                print(app::sessions::render(
                    after_expiry,
                    retried,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "readers" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The readers demo needs read-index, follower, or serializable".into(),
                ));
            };
            let mode = app::readers::mode(label)?;
            let raft = app::raft::raft_options(&options[1..])?;
            if !raft.unported.is_empty() {
                return Ok(Selection::Unported(format!(
                    "readers {label} {}",
                    raft.unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::readers::render(
                    mode,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "stale-leader" => {
            let raft = app::raft::raft_options(options)?;
            if !raft.unported.is_empty() {
                return Ok(Selection::Unported(format!(
                    "stale-leader {}",
                    raft.unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::stale_leader::render(
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "power-loss" => {
            let Some(label) = options.first() else {
                return Err(Error::Argument(
                    "The power-loss demo needs writes or election".into(),
                ));
            };
            let variant = app::power_loss::Variant::parse(label)?;
            // ADR-0038: the demo's disk unless disk= names one; a named disk of 0 is refused.
            let rest = &options[1..];
            let raft = if rest.iter().any(|option| option.starts_with("disk=")) {
                let raft = app::raft::raft_options(rest)?;
                if raft.config.disk_delay == 0 {
                    return Err(Error::Argument(
                        "The power-loss demo needs a disk: disk=TICKS of at least 1".into(),
                    ));
                }
                raft
            } else {
                let mut with_disk = vec![format!("disk={}", app::power_loss::DISK)];
                with_disk.extend(rest.iter().cloned());
                app::raft::raft_options(&with_disk)?
            };
            if !raft.unported.is_empty() {
                return Ok(Selection::Unported(format!(
                    "power-loss {label} {}",
                    raft.unported.join(" ")
                )));
            }
            Box::new(move || {
                print(app::power_loss::render(
                    variant,
                    &raft.mesh,
                    raft.config,
                    raft.conditions,
                )?)
            })
        }
        "experiment" | "timeline" => {
            if options.len() != 1 {
                return Err(Error::Argument(format!(
                    "The {demo} command needs one plan file"
                )));
            }
            let loaded = app::experiments::open(&options[0])?;
            let timeline = demo == "timeline";
            Box::new(move || {
                let text = if timeline {
                    app::experiments::timeline_csv(&loaded)?
                } else {
                    app::experiments::csv(&loaded)?
                };
                print!("{text}");
                Ok(())
            })
        }
        "script" => {
            if options.len() != 1 {
                return Err(Error::Argument(
                    "The script command needs one script file".into(),
                ));
            }
            let script = app::files::read_script(&options[0])?;
            Box::new(move || print(app::lab::render(&script)?))
        }
        // ADR-0044: a laboratory of typed commands, since the standard library has no window; Java's options, FILE.run,
        // and out=FILE (ADR-0039), and no display needed.
        "lab" => {
            let start = app::lab_terminal::start(options)?;
            Box::new(move || {
                use std::io::IsTerminal;
                let mut controller = app::lab_terminal::controller(&start)?;
                let stdin = std::io::stdin();
                let prompt = stdin.is_terminal();
                app::lab_terminal::run(
                    &mut controller,
                    stdin.lock(),
                    &mut std::io::stdout().lock(),
                    prompt,
                )
            })
        }
        // ADR-0044: the picture is Rust's own; the command line and the line printed are Java's.
        "render" => {
            if options.len() != 2 || !options[1].ends_with(".png") {
                return Err(Error::Argument(
                    "The render command needs a script file and a .png file".into(),
                ));
            }
            let script = app::files::read_script(&options[0])?;
            let png = options[1].clone();
            Box::new(move || {
                println!("{}", app::lab::render_png(&script, &png)?);
                Ok(())
            })
        }
        "axis" => {
            if options.len() != 1 {
                return Err(Error::Argument(
                    "The axis command needs one script file".into(),
                ));
            }
            let script = app::files::read_script(&options[0])?;
            Box::new(move || {
                print!("{}", app::lab::axis(&script)?);
                Ok(())
            })
        }
        "axis-check" => {
            if options.is_empty() || options.len() > 2 {
                return Err(Error::Argument(
                    "The axis-check command needs a plan file and, to write a table with provenance, an output \
                     directory"
                        .into(),
                ));
            }
            let loaded = app::experiments::open(&options[0])?;
            app::axis_check::require_scripts(&loaded.plan)?;
            if options.len() == 2 {
                // ADR-0042: the table with the provenance of the Rust build, and an evidence manifest.
                let directory = options[1].clone();
                return Ok(Selection::Run(Box::new(move || {
                    let build = chronos::provenance::current();
                    print(app::report::axis_check(&loaded, &directory, &build)?)
                })));
            }
            let file = options[0].clone();
            Box::new(move || {
                print!("{}", app::axis_check::table(&loaded.plan, &file)?.to_csv());
                Ok(())
            })
        }
        // ADR-0039: record SCRIPT FILE.run, or record PLAN DIR [scenario=NAME] [seed=N]; trace=full|digest chooses
        // the form. Rust's files name the Rust build in their provenance line (ADR-0043).
        "record" => {
            let mut trace = None;
            let mut scenario = None;
            let mut seed = None;
            let mut paths = Vec::new();
            for option in options {
                if option == "trace=full" {
                    trace = Some(app::run_commands::Trace::Full);
                } else if option == "trace=digest" {
                    trace = Some(app::run_commands::Trace::Digest);
                } else if let Some(name) = option.strip_prefix("scenario=") {
                    scenario = Some(name.to_string());
                } else if let Some(value) = option.strip_prefix("seed=") {
                    seed = Some(java_long(value)?);
                } else {
                    paths.push(option.clone());
                }
            }
            if paths.len() != 2 {
                return Err(Error::Argument(
                    "The record command needs a script and a run file, or a plan and a directory"
                        .into(),
                ));
            }
            let input = app::run_commands::check_record(&paths[0], scenario.as_deref(), seed)?;
            let out = paths[1].clone();
            Box::new(move || {
                let build = chronos::provenance::current();
                print(app::run_commands::record(
                    &input,
                    &out,
                    trace,
                    scenario.as_deref(),
                    seed,
                    &app::run_file::Provenance::of_build(&build),
                )?)
            })
        }
        "replay" => {
            if options.len() != 1 {
                return Err(Error::Argument(
                    "The replay command needs a run file or a directory of them".into(),
                ));
            }
            let path = options[0].clone();
            // ADR-0039: a file that cannot be read or is refused, alone or in a directory, is refused here, before
            // anything runs (exit 2).
            if std::path::Path::new(&path).is_dir() {
                app::run_commands::parse_all(&path)?;
            } else {
                app::run_commands::parse(&path)?;
            }
            Box::new(move || {
                let build = chronos::provenance::current();
                let current = app::run_file::Provenance::of_build(&build);
                let outcome = app::run_commands::replay(&path, &current)?;
                print(outcome.lines)?;
                if outcome.status != 0 {
                    use std::io::Write;
                    std::io::stdout().flush().ok();
                    std::process::exit(outcome.status);
                }
                Ok(())
            })
        }
        "replay-check" => {
            if options.is_empty() || options.len() > 2 {
                return Err(Error::Argument(
                    "The replay-check command needs a plan file and, to write tables with provenance, an output \
                     directory"
                        .into(),
                ));
            }
            let loaded = app::experiments::open(&options[0])?;
            if options.len() == 2 {
                // ADR-0042: the tables with the provenance of the Rust build, and an evidence manifest.
                let directory = options[1].clone();
                return Ok(Selection::Run(Box::new(move || {
                    let build = chronos::provenance::current();
                    print(app::report::replay_check(&loaded, &directory, &build)?)
                })));
            }
            Box::new(move || {
                print!("{}", app::run_commands::checked(&loaded)?.measures.to_csv());
                Ok(())
            })
        }
        "report" => {
            if options.len() != 2 {
                return Err(Error::Argument(
                    "The report command needs a plan file and an output directory".into(),
                ));
            }
            let loaded = app::experiments::open(&options[0])?;
            let directory = options[1].clone();
            Box::new(move || {
                let build = chronos::provenance::current();
                print(app::report::report(&loaded, &directory, &build)?)
            })
        }
        // ADR-0042, Rust only: charts drawn from a report's tables, without running the plan.
        "charts" => {
            if options.len() != 3 {
                return Err(Error::Argument(
                    "The charts command needs a plan file, a directory of tables, and an output directory".into(),
                ));
            }
            let loaded = app::experiments::open(&options[0])?;
            let (tables, directory) = (options[1].clone(), options[2].clone());
            Box::new(move || {
                let build = chronos::provenance::current();
                print(app::report::charts(&loaded, &tables, &directory, &build)?)
            })
        }
        // ADR-0042, Rust only: check an evidence bundle; exit 0 when it verifies, 1 when not, 2 for a refused manifest.
        "verify-evidence" => {
            let release = match options {
                [_] => false,
                [_, flag] if flag == "release" => true,
                _ => {
                    return Err(Error::Argument(
                        "The verify-evidence command needs a manifest or a directory, and optionally release".into(),
                    ))
                }
            };
            let path = options[0].clone();
            Box::new(move || verify_evidence(&path, release))
        }
        // ADR-0046, Rust only (IntelligenceOS I2): one run named by a chronos-scenario/1 file, written into DIR as an
        // evidence bundle; exit 0 when every invariant held, 1 when one was violated, 2 for a refused input.
        "scenario" => {
            if options.len() != 2 {
                return Err(Error::Argument(
                    "The scenario command needs a scenario file and an output directory".into(),
                ));
            }
            let opened = app::scenario_run::open(&options[0])?;
            let directory = options[1].clone();
            Box::new(move || {
                let build = chronos::provenance::current();
                let written = app::scenario_run::run(&opened, &directory, &build)?;
                print(written.lines)?;
                if written.status != 0 {
                    use std::io::Write;
                    std::io::stdout().flush().ok();
                    std::process::exit(written.status);
                }
                Ok(())
            })
        }
        // ADR-0048, Rust only (IntelligenceOS I4): CodeProof acceptance reports from verified scenario bundles, and
        // regression contracts. Refused inputs exit 2; contract-check exits 1 when a contracted check is not met.
        // ADR-0049, Rust only: bounded fault exploration over a chronos-space/1 file.
        "explore" => {
            let [space, out] = options else {
                return Err(Error::Argument(
                    "The explore command needs a space file and an output directory".into(),
                ));
            };
            let (space, out) = (space.clone(), out.clone());
            Box::new(move || {
                let build = chronos::provenance::current();
                print(app::explore_run::explore(&space, &out, &build)?)
            })
        }
        // ADR-0049, Rust only: a smaller scenario in which the same check still fails.
        "minimize" => {
            let (positional, keyed) = split_keyed(options, &["check", "passes"])?;
            let [scenario, out] = positional.as_slice() else {
                return Err(Error::Argument(
                    "The minimize command needs a scenario file, an output directory, and optionally check=ID and passes=N".into(),
                ));
            };
            let check = keyed
                .iter()
                .find(|(k, _)| k == "check")
                .map(|(_, v)| v.clone());
            let passes = match keyed.iter().find(|(k, _)| k == "passes") {
                None => 1,
                Some((_, text)) => text.parse::<usize>().map_err(|_| {
                    Error::Argument(format!("passes must be a whole number, not {text}"))
                })?,
            };
            let (scenario, out) = (scenario.clone(), out.clone());
            Box::new(move || {
                let build = chronos::provenance::current();
                print(app::explore_run::minimize(
                    &scenario,
                    &out,
                    check.as_deref(),
                    passes,
                    &build,
                )?)
            })
        }
        // ADR-0052 (D1), Rust only: a prediction from a sweep of model runs, and its comparison with observation files
        // a harness outside Chronos wrote. compare exits 1 with a discrepancy, 2 for a refused file.
        "predict" => {
            let (positional, keyed) = split_keyed(options, &["runs", "model", "sweep"])?;
            let [scenario, out] = positional.as_slice() else {
                return Err(Error::Argument(
                    "The predict command needs a scenario file, an output directory, and optionally runs=N, model=NAME and sweep=FILE".into(),
                ));
            };
            let sweep_file = keyed
                .iter()
                .find(|(k, _)| k == "sweep")
                .map(|(_, v)| v.clone());
            let model = keyed
                .iter()
                .find(|(k, _)| k == "model")
                .map(|(_, v)| v.clone());
            let runs = app::differential_run::parse_runs(
                keyed
                    .iter()
                    .find(|(k, _)| k == "runs")
                    .map(|(_, v)| v.as_str()),
            )?;
            let (scenario, out) = (scenario.clone(), out.clone());
            Box::new(move || {
                let build = chronos::provenance::current();
                print(app::differential_run::predict_with(
                    &scenario,
                    &out,
                    runs,
                    model.as_deref(),
                    sweep_file.as_deref(),
                    &build,
                )?)
            })
        }
        "compare" => {
            if options.len() < 3 {
                return Err(Error::Argument(
                    "The compare command needs a prediction file, one or more observation files, and an output directory".into(),
                ));
            }
            let prediction = options[0].clone();
            let observations = options[1..options.len() - 1].to_vec();
            let out = options[options.len() - 1].clone();
            Box::new(move || {
                let build = chronos::provenance::current();
                let compared = match app::differential_run::compare(
                    &prediction,
                    &observations,
                    &out,
                    &build,
                ) {
                    Ok(compared) => compared,
                    Err(e) => {
                        eprintln!("{e}");
                        std::process::exit(2);
                    }
                };
                print(compared.lines)?;
                if compared.status != 0 {
                    use std::io::Write;
                    std::io::stdout().flush().ok();
                    std::process::exit(compared.status);
                }
                Ok(())
            })
        }
        // ADR-0066 P2, Rust only: whether a harness's observation file is one compare can read; exit 2 if not.
        "observation-check" => {
            let [file] = options else {
                return Err(Error::Argument(
                    "The observation-check command needs an observation file".into(),
                ));
            };
            let file = file.clone();
            Box::new(
                move || match app::differential_run::observation_check(&file) {
                    Ok(lines) => print(lines),
                    Err(e) => {
                        eprintln!("{e}");
                        std::process::exit(2);
                    }
                },
            )
        }
        "envelope" => {
            let (positional, keyed) = split_keyed(options, &["bind"])?;
            let [path, out] = positional.as_slice() else {
                return Err(Error::Argument(
                    "The envelope command needs a manifest or directory, an output directory, and optionally bind=REPO".into(),
                ));
            };
            let bind = keyed
                .iter()
                .find(|(k, _)| k == "bind")
                .map(|(_, v)| v.clone());
            let lines = app::envelope_run::envelope(path, out, bind.as_deref())?;
            Box::new(move || print(lines))
        }
        "accept" => {
            let (positional, keyed) = split_keyed(options, &["at"])?;
            let [path, out] = positional.as_slice() else {
                return Err(Error::Argument(
                    "The accept command needs a scenario manifest or directory, an output directory, and optionally at=TIME".into(),
                ));
            };
            let at = keyed_at(&keyed)?;
            let lines = app::accept_run::accept(path, out, &at)?;
            Box::new(move || print(lines))
        }
        "contract" => {
            let (positional, keyed) = split_keyed(options, &["expect", "checks"])?;
            let [manifest, dir] = positional.as_slice() else {
                return Err(Error::Argument(
                    "The contract command needs a scenario manifest, a new directory, expect=fixed|detected|exercised, and optionally checks=ID,... (required for exercised)".into(),
                ));
            };
            let Some(expect) = keyed
                .iter()
                .find(|(k, _)| k == "expect")
                .map(|(_, v)| v.clone())
            else {
                return Err(Error::Argument(
                    "The contract command needs expect=fixed or expect=detected".into(),
                ));
            };
            let expect = chronos::acceptance::Expect::parse(&expect)?;
            let checks = keyed
                .iter()
                .find(|(k, _)| k == "checks")
                .map(|(_, v)| v.split(',').map(str::to_string).collect::<Vec<_>>());
            let (manifest, dir) = (manifest.clone(), dir.clone());
            Box::new(move || print(app::accept_run::contract(&manifest, &dir, expect, checks)?))
        }
        "contract-check" => {
            let (positional, keyed) = split_keyed(options, &["at"])?;
            let [dir, out] = positional.as_slice() else {
                return Err(Error::Argument(
                    "The contract-check command needs a contract directory, an output directory, and optionally at=TIME".into(),
                ));
            };
            let at = keyed_at(&keyed)?;
            let (dir, out) = (dir.clone(), out.clone());
            Box::new(move || {
                let build = chronos::provenance::current();
                // ADR-0048: a contract that cannot be checked (changed files, a refused bundle) exits 2.
                let checked = match app::accept_run::contract_check(&dir, &out, &at, &build) {
                    Ok(checked) => checked,
                    Err(e) => {
                        eprintln!("{e}");
                        std::process::exit(2);
                    }
                };
                print(checked.lines)?;
                if checked.status != 0 {
                    use std::io::Write;
                    std::io::stdout().flush().ok();
                    std::process::exit(checked.status);
                }
                Ok(())
            })
        }
        // ADR-0066 P5: exits 1 when an entry no longer behaves as recorded, 2 when one is refused.
        "corpus-check" => {
            let [path] = options else {
                return Err(Error::Argument(
                    "The corpus-check command needs a corpus entry or a directory of them".into(),
                ));
            };
            let path = path.clone();
            Box::new(move || {
                let build = chronos::provenance::current();
                let checked = match app::corpus_run::corpus_check(&path, &build) {
                    Ok(checked) => checked,
                    Err(e) => {
                        eprintln!("{e}");
                        std::process::exit(2);
                    }
                };
                print(checked.lines)?;
                if checked.status != 0 {
                    use std::io::Write;
                    std::io::stdout().flush().ok();
                    std::process::exit(checked.status);
                }
                Ok(())
            })
        }
        // ADR-0066 P6: exits 0 when every run is there and none differs, 1 when not, 2 when the campaign file is refused.
        "campaign" => {
            let [file, observations, out] = options else {
                return Err(Error::Argument(
                    "The campaign command needs a campaign file, a directory of observations, and an output directory".into(),
                ));
            };
            let (file, observations, out) = (file.clone(), observations.clone(), out.clone());
            Box::new(move || {
                let build = chronos::provenance::current();
                match app::campaign_run::campaign(&file, &observations, &out, &build) {
                    Ok(done) => {
                        print(done.lines)?;
                        if done.status != 0 {
                            use std::io::Write;
                            std::io::stdout().flush().ok();
                            std::process::exit(done.status);
                        }
                        Ok(())
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        std::process::exit(2);
                    }
                }
            })
        }
        // ADR-0042, Rust only: the build provenance compiled into this executable.
        "provenance" => match options {
            [] => Box::new(|| {
                let build = chronos::provenance::current();
                build
                    .fields()
                    .iter()
                    .for_each(|(name, value)| println!("{name}={value}"));
                Ok(())
            }),
            [what] if what == "sources" => Box::new(|| {
                print!("{}", chronos::provenance::current().source_manifest);
                Ok(())
            }),
            [what, directory] if what == "check" => {
                let directory = directory.clone();
                Box::new(move || check_sources(&directory))
            }
            _ => {
                return Err(Error::Argument(
                    "The provenance command takes nothing, sources, or check DIR".into(),
                ))
            }
        },
        "ordering" if options.is_empty() => Box::new(ordering_demo),
        "ordering" => return Err(Error::Argument("The ordering demo takes no options".into())),
        _ => return Ok(Selection::Unported(demo.to_string())),
    }))
}

/// Prints a verdict per manifest and exits 0 when every one verifies, 1 when any has a problem, 2 when a manifest is
/// refused (unreadable or not an evidence manifest).
fn verify_evidence(path: &str, release: bool) -> Result<()> {
    use chronos::evidence::verify;
    let (manifests, mut problems) = verify::manifests(std::path::Path::new(path))?;
    for problem in &problems {
        println!("FAILED {path}: {problem}");
    }
    let mut refused = false;
    for manifest in manifests {
        match verify::verify(&manifest, release) {
            Err(error) => {
                println!("REFUSED {}: {error}", manifest.display());
                refused = true;
            }
            Ok(verdict) if verdict.problems.is_empty() => println!(
                "verified {}: {} files, identity {}, results {}{}",
                manifest.display(),
                verdict.files,
                &verdict.identity[..16.min(verdict.identity.len())],
                &verdict.results[..16.min(verdict.results.len())],
                if release { ", release evidence" } else { "" }
            ),
            Ok(verdict) => {
                println!("FAILED {}", manifest.display());
                for problem in &verdict.problems {
                    println!("  - {problem}");
                }
                problems.extend(verdict.problems);
            }
        }
    }
    use std::io::Write;
    std::io::stdout().flush().ok();
    if refused {
        std::process::exit(2);
    }
    if !problems.is_empty() {
        std::process::exit(1);
    }
    Ok(())
}

/// Compares the package at `directory` with the source manifest compiled in; exits 1 when they differ.
fn check_sources(directory: &str) -> Result<()> {
    let build = chronos::provenance::current();
    let differences = chronos::provenance::compare_sources(&build, std::path::Path::new(directory))
        .map_err(Error::Argument)?;
    if differences.is_empty() {
        println!("same sources as this build: {}", build.sources);
        return Ok(());
    }
    differences.iter().for_each(|line| println!("{line}"));
    Err(Error::Failed(format!(
        "{} differs from the sources this executable was built from ({} files)",
        directory,
        differences.len()
    )))
}

/// Java's `Long.parseLong`, with its message for a string that is not a number.
fn java_long(text: &str) -> Result<i64> {
    let digits = text
        .strip_prefix('-')
        .or_else(|| text.strip_prefix('+'))
        .unwrap_or(text);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(value) = text.parse::<i64>() {
            return Ok(value);
        }
    }
    Err(Error::Argument(format!("For input string: \"{text}\"")))
}

fn print(lines: Vec<String>) -> Result<()> {
    lines.iter().for_each(|line| println!("{line}"));
    Ok(())
}

/// Three events, two at one tick: they run in time order, and ties in insertion order (ADR-0001).
fn ordering_demo() -> Result<()> {
    let mut scheduler = DeterministicScheduler::<()>::new();
    scheduler.schedule(SimTime::at(10), |s, _| {
        println!("tick={} event=first-at-ten", s.now().ticks());
        Ok(())
    })?;
    scheduler.schedule(SimTime::at(2), |s, _| {
        println!("tick={} event=earlier", s.now().ticks());
        Ok(())
    })?;
    scheduler.schedule(SimTime::at(10), |s, _| {
        println!("tick={} event=second-at-ten", s.now().ticks());
        Ok(())
    })?;
    scheduler.run_until_idle(100, &mut ())?;
    Ok(())
}

/// Positional arguments and `key=value` options with the given keys; any other `key=value` is refused.
/// Positional arguments, then `key=value` options.
type Split = (Vec<String>, Vec<(String, String)>);

fn split_keyed(options: &[String], keys: &[&str]) -> Result<Split> {
    let mut positional = Vec::new();
    let mut keyed: Vec<(String, String)> = Vec::new();
    for option in options {
        match option.split_once('=') {
            Some((key, value)) if keys.contains(&key) => {
                if keyed.iter().any(|(k, _)| k == key) {
                    return Err(Error::Argument(format!("{key}= is given twice")));
                }
                keyed.push((key.to_string(), value.to_string()));
            }
            Some((key, _)) => {
                return Err(Error::Argument(format!(
                    "Unknown option {key}=; this command takes {}",
                    keys.iter()
                        .map(|k| format!("{k}="))
                        .collect::<Vec<_>>()
                        .join(", ")
                )))
            }
            None => positional.push(option.clone()),
        }
    }
    Ok((positional, keyed))
}

/// The `at=` time, checked, or the time of writing.
fn keyed_at(keyed: &[(String, String)]) -> Result<String> {
    match keyed.iter().find(|(k, _)| k == "at") {
        Some((_, at)) if chronos::acceptance::valid_rfc3339(at) => Ok(at.clone()),
        Some((_, at)) => Err(Error::Argument(format!(
            "at= must be a UTC time as YYYY-MM-DDTHH:MM:SSZ, not {at}"
        ))),
        None => Ok(app::accept_run::now()),
    }
}
