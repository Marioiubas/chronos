//! Which build produced a result (ADR-0042, after Java's `Provenance`, ADR-0011): the commit, whether the package
//! differed from it, the source digest, and the toolchain, all fixed by `build.rs` when the executable was built.
//!
//! Nothing here reads git or the clock at run time. A value the build could not learn is the word `unknown`, and
//! [`BuildProvenance::release_problems`] refuses such a build as release evidence.

pub(crate) use crate::digest::sha256;

pub mod sources;

use sources::SourceManifest;
use std::path::Path;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/provenance.rs"));
}

/// The word for a value the build could not learn.
pub const UNKNOWN: &str = "unknown";

/// What `build.rs` recorded about this executable's build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildProvenance {
    pub schema: &'static str,
    pub package: &'static str,
    pub version: &'static str,
    /// The full commit, or `unknown` outside a git work tree.
    pub revision: &'static str,
    /// `clean`, `dirty`, or `unknown`: whether the package's files differed from the commit at build time.
    pub tree: &'static str,
    /// The SHA-256 of the source manifest.
    pub sources: &'static str,
    pub source_manifest: &'static str,
    pub cargo: &'static str,
    pub rustc: &'static str,
    pub rustc_release: &'static str,
    pub target: &'static str,
    pub host: &'static str,
    pub profile: &'static str,
    pub opt_level: &'static str,
    pub debug: &'static str,
}

/// The provenance compiled into this executable.
pub fn current() -> BuildProvenance {
    BuildProvenance {
        schema: embedded::SCHEMA,
        package: embedded::PACKAGE,
        version: embedded::VERSION,
        revision: embedded::REVISION,
        tree: embedded::TREE,
        sources: embedded::SOURCES,
        source_manifest: embedded::SOURCE_MANIFEST,
        cargo: embedded::CARGO,
        rustc: embedded::RUSTC,
        rustc_release: embedded::RUSTC_RELEASE,
        target: embedded::TARGET,
        host: embedded::HOST,
        profile: embedded::PROFILE,
        opt_level: embedded::OPT_LEVEL,
        debug: embedded::DEBUG,
    }
}

impl BuildProvenance {
    /// The first line of a result file, Java's `# chronos-results/1 experiment=X runs=N revision=R sources=D java=V`
    /// with the package's tree state after the revision and the Rust release in place of Java's version.
    pub fn line(&self, experiment: &str, runs: usize) -> String {
        format!(
            "# chronos-results/1 experiment={experiment} runs={runs} revision={} tree={} sources={} rust={}",
            self.revision, self.tree, self.sources, self.rustc_release
        )
    }

    /// The fields as `name=value` lines, in a fixed order, for the `provenance` command.
    pub fn fields(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("schema", self.schema),
            ("package", self.package),
            ("version", self.version),
            ("revision", self.revision),
            ("tree", self.tree),
            ("sources", self.sources),
            ("cargo", self.cargo),
            ("rustc", self.rustc),
            ("rustc_release", self.rustc_release),
            ("target", self.target),
            ("host", self.host),
            ("profile", self.profile),
            ("opt_level", self.opt_level),
            ("debug", self.debug),
        ]
    }

    /// Why this build is not acceptable as release evidence: an unknown revision or tree, uncommitted changes, or a
    /// source digest that does not match the manifest compiled in. Empty when it is acceptable, which still says only
    /// which sources and toolchain built it; the executable's own digest must be bound outside it.
    pub fn release_problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.revision == UNKNOWN {
            problems.push("the build's revision is unknown".to_string());
        }
        match self.tree {
            "clean" => {}
            "dirty" => {
                problems.push("the package had uncommitted changes when it was built".to_string())
            }
            _ => problems.push("the build's tree state is unknown".to_string()),
        }
        if sha256::hex_digest(self.source_manifest.as_bytes()) != self.sources {
            problems.push("the source digest does not match the source manifest".to_string());
        }
        for (name, value) in self.fields() {
            if value == UNKNOWN && !matches!(name, "revision" | "tree") {
                problems.push(format!("the build's {name} is unknown"));
            }
        }
        problems
    }

    /// The source manifest compiled in.
    pub fn manifest(&self) -> Result<SourceManifest, String> {
        SourceManifest::parse(self.source_manifest)
    }
}

/// Compares the package at `root` with the manifest compiled into this executable: the differences, empty when the
/// files there are the ones it was built from.
pub fn compare_sources(build: &BuildProvenance, root: &Path) -> Result<Vec<String>, String> {
    let built = build.manifest()?;
    let found = SourceManifest::of(root)?;
    Ok(built.differences(&found))
}

/// The SHA-256 of the running executable's file, or `unknown` when it cannot be read. Reported, not trusted: a release
/// binds the executable's digest outside the program.
pub fn executable_digest() -> String {
    std::env::current_exe()
        .and_then(std::fs::read)
        .map(|bytes| sha256::hex_digest(&bytes))
        .unwrap_or_else(|_| UNKNOWN.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// A fresh directory under the system's temporary directory, named for the test and this process.
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("chronos-provenance-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src/nested")).unwrap();
        fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        fs::write(dir.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
        fs::write(dir.join("src/nested/b.rs"), "pub fn b() {}\n").unwrap();
        fs::create_dir_all(dir.join("target/release")).unwrap();
        fs::write(dir.join("target/release/out"), "generated").unwrap();
        dir
    }

    #[test]
    fn the_manifest_lists_sources_in_order_and_leaves_out_generated_files() {
        let dir = scratch("order");
        let manifest = SourceManifest::of(&dir).unwrap();
        let paths: Vec<&str> = manifest.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["Cargo.toml", "src/lib.rs", "src/nested/b.rs"]);
        assert_eq!(manifest.entries[1].bytes, 14);
        assert_eq!(
            manifest.entries[1].sha256,
            sha256::hex_digest(b"pub fn a() {}\n")
        );
        assert!(manifest.text().starts_with("# chronos-sources/1 files=3\n"));
        assert_eq!(SourceManifest::parse(&manifest.text()).unwrap(), manifest);
        // The same files give the same digest; a generated file changes nothing.
        fs::write(dir.join("target/release/out"), "other").unwrap();
        assert_eq!(
            SourceManifest::of(&dir).unwrap().digest(),
            manifest.digest()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_source_change_changes_the_digest_and_names_the_file() {
        let dir = scratch("change");
        let before = SourceManifest::of(&dir).unwrap();
        fs::write(dir.join("src/nested/b.rs"), "pub fn b() { }\n").unwrap();
        let edited = SourceManifest::of(&dir).unwrap();
        assert_ne!(edited.digest(), before.digest());
        assert_eq!(before.differences(&edited), ["changed src/nested/b.rs"]);
        fs::write(dir.join("src/new.rs"), "").unwrap();
        fs::remove_file(dir.join("src/lib.rs")).unwrap();
        let moved = SourceManifest::of(&dir).unwrap();
        assert_eq!(
            before.differences(&moved),
            [
                "removed src/lib.rs",
                "changed src/nested/b.rs",
                "added src/new.rs"
            ]
        );
        // A build script or a lock file is a source too.
        fs::write(dir.join("build.rs"), "fn main() {}\n").unwrap();
        assert_ne!(SourceManifest::of(&dir).unwrap().digest(), moved.digest());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_are_refused_rather_than_skipped() {
        let dir = scratch("links");
        std::os::unix::fs::symlink(dir.join("src/lib.rs"), dir.join("src/alias.rs")).unwrap();
        let problem = SourceManifest::of(&dir).unwrap_err();
        assert!(problem.contains("src/alias.rs"), "{problem}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn malformed_manifests_are_refused() {
        let good = format!("# chronos-sources/1 files=1\n{} 3 a.rs\n", "0".repeat(64));
        assert!(SourceManifest::parse(&good).is_ok());
        for bad in [
            good.replace("files=1", "files=2"),
            good.replace("# chronos-sources/1", "# other/1"),
            good.replace(" 3 ", " x "),
            good.replace(&"0".repeat(64), "abc"),
            good.trim_end().to_string(),
            format!("{good}{} 3 a.rs\n", "0".repeat(64)).replace("files=1", "files=2"),
        ] {
            assert!(SourceManifest::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_compiled_provenance_is_consistent() {
        let build = current();
        assert_eq!(build.schema, "chronos-build/1");
        assert_eq!(build.package, "chronos");
        assert_eq!(
            sha256::hex_digest(build.source_manifest.as_bytes()),
            build.sources
        );
        let manifest = build.manifest().unwrap();
        assert!(manifest.entries.iter().any(|e| e.path == "build.rs"));
        assert!(manifest
            .entries
            .iter()
            .any(|e| e.path == "src/provenance/sources.rs"));
        assert!(!manifest
            .entries
            .iter()
            .any(|e| e.path.starts_with("target/")));
        assert!(
            build.revision == UNKNOWN
                || sha256::is_hex_digest(&format!("{}{}", build.revision, "0".repeat(24)))
        );
        assert!(["clean", "dirty", UNKNOWN].contains(&build.tree));
        assert!(build
            .line("x", 3)
            .starts_with("# chronos-results/1 experiment=x runs=3 revision="));
    }

    #[test]
    fn unknown_or_dirty_builds_are_not_release_evidence() {
        let mut build = current();
        build.revision = "0123456789abcdef0123456789abcdef01234567";
        build.tree = "clean";
        assert!(
            build.release_problems().is_empty(),
            "{:?}",
            build.release_problems()
        );
        build.revision = UNKNOWN;
        build.tree = UNKNOWN;
        let problems = build.release_problems();
        assert!(problems.iter().any(|p| p.contains("revision is unknown")));
        assert!(problems.iter().any(|p| p.contains("tree state is unknown")));
        build.revision = "0123456789abcdef0123456789abcdef01234567";
        build.tree = "dirty";
        assert_eq!(
            build.release_problems(),
            ["the package had uncommitted changes when it was built"]
        );
        build.tree = "clean";
        build.sources = "0000000000000000000000000000000000000000000000000000000000000000";
        assert_eq!(
            build.release_problems(),
            ["the source digest does not match the source manifest"]
        );
    }
}
