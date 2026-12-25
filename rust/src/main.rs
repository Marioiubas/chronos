//! The command line. A usage error or a refused input exits 2, a bundle that does not verify exits 1.

use chronos::error::Error;
use chronos::evidence::verify;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "Usage:
  chronos verify-evidence MANIFEST|DIR [release]   check evidence bundles
  chronos envelope MANIFEST|DIR OUT [bind=REPO]    write one IntelligenceOS evidence envelope per verified bundle
  chronos provenance [sources]                     which build this is";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["verify-evidence", path] => verify_evidence(path, false),
        ["verify-evidence", path, "release"] => verify_evidence(path, true),
        ["envelope", path, out] => envelope(path, out, None),
        ["envelope", path, out, bind] if bind.starts_with("bind=") && bind.len() > 5 => {
            envelope(path, out, Some(&bind[5..]))
        }
        ["provenance"] => {
            for (name, value) in chronos::provenance::current().fields() {
                println!("{name}={value}");
            }
            ExitCode::SUCCESS
        }
        ["provenance", "sources"] => {
            print!("{}", chronos::provenance::current().source_manifest);
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn envelope(path: &str, out: &str, bind: Option<&str>) -> ExitCode {
    match chronos::app::envelope_run::envelope(path, out, bind) {
        Ok(lines) => {
            lines.iter().for_each(|line| println!("{line}"));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(if matches!(error, Error::Argument(_)) {
                2
            } else {
                1
            })
        }
    }
}

fn verify_evidence(path: &str, release: bool) -> ExitCode {
    let (manifests, unfinished) = match verify::manifests(Path::new(path)) {
        Ok(found) => found,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    for problem in &unfinished {
        println!("FAILED {path}: {problem}");
    }
    let mut failed = !unfinished.is_empty();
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
                &verdict.identity[..16],
                &verdict.results[..16],
                if release { ", release evidence" } else { "" }
            ),
            Ok(verdict) => {
                println!("FAILED {}", manifest.display());
                for problem in &verdict.problems {
                    println!("  - {problem}");
                }
                failed = true;
            }
        }
    }
    ExitCode::from(if refused { 2 } else { u8::from(failed) })
}
