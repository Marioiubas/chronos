//! The `chronos` command line, ported from the Java `ChronosApplication` one command at a time (ADR-0041).
//! A command not yet ported is refused with exit status 2, as the Java program refuses an unknown one.

use chronos::core::SimTime;
use chronos::error::Result;
use chronos::simulation::DeterministicScheduler;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("ordering") if args.len() == 1 => ordering_demo(),
        Some("ordering") => Err(chronos::error::Error::Argument(
            "The ordering demo takes no options".into(),
        )),
        Some(other) => {
            eprintln!("Not yet ported to Rust: {other} (ADR-0041); the Java program runs it.");
            return ExitCode::from(2);
        }
        None => {
            eprintln!("Not yet ported to Rust: the default flood demo (ADR-0041); the Java program runs it.");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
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
