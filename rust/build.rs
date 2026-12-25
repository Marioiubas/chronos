//! Build provenance (ADR-0042): which sources, which commit, and which toolchain built this executable, decided once at
//! build time and compiled in. The program never asks git at run time which revision produced it, so an executable
//! keeps its identity when the checkout later moves to another branch.
//!
//! The source digest comes from the same code the program uses ([`sources`] and [`sha256`], included by path). The
//! revision and the tree state come from `git` when it is installed and the package is inside a work tree (a branch, a
//! detached head, or a linked worktree); otherwise both are `unknown`, written out, never guessed.

#[path = "src/digest/sha256.rs"]
#[allow(dead_code)]
mod sha256;
#[path = "src/provenance/sources.rs"]
#[allow(dead_code)]
mod sources;

use std::path::{Path, PathBuf};
use std::process::Command;

const UNKNOWN: &str = "unknown";

fn main() {
    let root =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR"));
    let manifest = sources::SourceManifest::of(&root).unwrap_or_else(|problem| panic!("{problem}"));
    for name in sources::ROOTS {
        if root.join(name).exists() {
            println!("cargo:rerun-if-changed={name}");
        }
    }
    let git = Git { root: &root };
    let revision = git.revision();
    let tree = if revision == UNKNOWN {
        UNKNOWN.to_string()
    } else {
        git.tree()
    };
    for path in git.watched() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let rustc = tool_line(&env("RUSTC"), &["-V"]);
    let rustc_release = Command::new(env("RUSTC"))
        .arg("-vV")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("release: ").map(str::to_string))
        })
        .unwrap_or_else(|| UNKNOWN.to_string());
    let cargo = tool_line(&env("CARGO"), &["--version"]);
    let constants = [
        ("SCHEMA", "chronos-build/1".to_string()),
        ("PACKAGE", env("CARGO_PKG_NAME")),
        ("VERSION", env("CARGO_PKG_VERSION")),
        ("REVISION", revision),
        ("TREE", tree),
        ("SOURCES", manifest.digest()),
        ("SOURCE_MANIFEST", manifest.text()),
        ("CARGO", cargo),
        ("RUSTC", rustc),
        ("RUSTC_RELEASE", rustc_release),
        ("TARGET", env("TARGET")),
        ("HOST", env("HOST")),
        ("PROFILE", env("PROFILE")),
        ("OPT_LEVEL", env("OPT_LEVEL")),
        ("DEBUG", env("DEBUG")),
    ];
    let mut code = String::from("// Written by build.rs (ADR-0042); do not edit.\n");
    for (name, value) in constants {
        code.push_str(&format!("pub const {name}: &str = {value:?};\n"));
    }
    let out = PathBuf::from(env("OUT_DIR")).join("provenance.rs");
    std::fs::write(&out, code).unwrap_or_else(|e| panic!("Cannot write {}: {e}", out.display()));
}

/// A variable Cargo sets for build scripts, or `unknown` when it is absent.
fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| UNKNOWN.to_string())
}

/// The first line a tool prints, as `rustc 1.97.0 (...)`, or `unknown` when it does not run.
fn tool_line(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.lines().next().map(str::trim).map(str::to_string))
        .filter(|line| !line.is_empty())
        .unwrap_or_else(|| UNKNOWN.to_string())
}

struct Git<'a> {
    root: &'a Path,
}

impl Git<'_> {
    fn run(&self, args: &[&str]) -> Option<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(self.root)
            .args(args)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8(out.stdout).ok()
    }

    /// The full commit checked out, from a branch or a detached head alike, or `unknown`.
    fn revision(&self) -> String {
        self.run(&["rev-parse", "--verify", "HEAD"])
            .map(|text| text.trim().to_string())
            .filter(|id| id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .unwrap_or_else(|| UNKNOWN.to_string())
    }

    /// `clean` when nothing in the package differs from the commit (untracked files count; ignored ones such as
    /// `target/` do not), `dirty` otherwise, `unknown` when git cannot say.
    fn tree(&self) -> String {
        match self.run(&[
            "status",
            "--porcelain=v1",
            "--untracked-files=all",
            "--",
            ".",
        ]) {
            Some(text) if text.trim().is_empty() => "clean".into(),
            Some(_) => "dirty".into(),
            None => UNKNOWN.into(),
        }
    }

    /// The git files whose change can change the revision or the tree state: the head, the index, the branch the head
    /// names, and the packed refs. Only existing paths are named, since Cargo reruns a build script on every build for
    /// a path that does not exist.
    fn watched(&self) -> Vec<PathBuf> {
        let Some(text) = self.run(&[
            "rev-parse",
            "--git-dir",
            "--git-common-dir",
            "--symbolic-full-name",
            "HEAD",
        ]) else {
            return Vec::new();
        };
        let lines: Vec<&str> = text.lines().collect();
        let [git_dir, common, head] = lines[..] else {
            return Vec::new();
        };
        let git_dir = self.root.join(git_dir);
        let common = self.root.join(common);
        let mut paths = vec![
            git_dir.join("HEAD"),
            git_dir.join("index"),
            common.join("packed-refs"),
        ];
        if head.starts_with("refs/") {
            let reference = common.join(head);
            paths.push(if reference.exists() {
                reference
            } else {
                reference
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or(reference)
            });
        }
        paths.into_iter().filter(|path| path.exists()).collect()
    }
}
