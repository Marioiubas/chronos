//! The committed corpus, and entries that are wrong in one way each.

use super::*;
use crate::provenance;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus");

fn check(path: &str) -> Result<Checked> {
    corpus_check(path, &provenance::current())
}

/// The committed entry `finding` with `from` replaced by `to`, in a directory where its relative paths still work.
fn changed(name: &str, finding: &str, from: &str, to: &str) -> Result<Checked> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("corpus-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let text = fs::read_to_string(format!("{CORPUS}/{finding}.json")).unwrap();
    assert!(text.contains(from), "{from}");
    let text = text
        .replacen(from, to, 1)
        .replace("\"../../docs", "\"../../../docs")
        .replace("\"../differential", "\"../../differential");
    let file = dir.join(format!("{finding}.json"));
    fs::write(&file, text).unwrap();
    let checked = check(&file.to_string_lossy());
    fs::remove_dir_all(&dir).unwrap();
    checked
}

fn refusal(name: &str, finding: &str, from: &str, to: &str) -> String {
    match changed(name, finding, from, to) {
        Err(e) => e.to_string(),
        Ok(c) => panic!("accepted: {:?}", c.lines),
    }
}

/// A model that no longer has a recorded defect, or a fixed one that has it again, fails here.
#[test]
fn every_committed_entry_behaves_as_recorded() {
    let checked = check(CORPUS).unwrap();
    assert_eq!(checked.status, 0, "{:#?}", checked.lines);
    let met = checked
        .lines
        .iter()
        .filter(|l| l.starts_with("met "))
        .count();
    // Thirty-five defects on two versions each, and three that no version has a fix for.
    assert_eq!(met, 73);
    for finding in [
        "C1-1", "CM13-04", "CM13-05", "CM13-06", "CN-1", "CN-2", "CN-3", "CN-4", "CN-5", "CN-6",
        "CN-7", "CN-8", "CN-9", "CPL-1", "CPL-2", "CPL-3", "CPL-4", "IO-1", "IO-2", "IO-3", "IO-4",
        "IO-5", "IO-6", "IO-7", "IO-8", "IO-9", "IO-10", "IO-11", "NS-1", "NS-2", "NS-3", "NS-4",
        "NS-5", "NS-6", "NS-7", "SB-1", "SB-2", "SB-3",
    ] {
        assert!(checked.lines.iter().any(|l| l.contains(finding)));
    }
    assert_eq!(checked.lines, check(CORPUS).unwrap().lines);
}

#[test]
fn a_wrong_digest_is_refused() {
    let scenario = refusal("scenario", "CM13-05", "dffe3bab", "dffe3bac");
    assert!(scenario.contains("has the SHA-256 dffe3bab"), "{scenario}");
    let evidence = refusal("evidence", "C1-1", "b21fd977", "b21fd978");
    assert!(evidence.contains("has the SHA-256 b21fd977"), "{evidence}");
}

/// NeuralSurgeon's documents did not promise `n4` to `n6` at the first commit, so its model asks them as hypotheses. There
/// every check that fails counts: two of them do on the full disk, and an entry names one.
#[test]
fn a_check_that_was_not_promised_yet_is_met_only_alone() {
    let line = |checked: &Checked| checked.lines[0].clone();
    let alone = check(&format!("{CORPUS}/NS-5.json")).unwrap();
    assert_eq!(alone.status, 0);
    let said = "failing checks, promised by this version or not: n6-one-run-per-directory";
    assert!(line(&alone).ends_with(said), "{}", line(&alone));

    let sha = |file: &str| {
        let path = format!("{CORPUS}/../differential/{file}");
        crate::digest::sha256::hex_digest(&fs::read(path).unwrap())
    };
    let (one, two) = (
        "neuralsurgeon-run/two-writers-two-names.json",
        "neuralsurgeon-run-small/small-gap-on-a-full-disk.json",
    );
    let scenario = |file: &str| {
        format!(
            "\"file\": \"../differential/{file}\",\n    \"sha256\": \"{}\"",
            sha(file)
        )
    };
    let both = changed("two-fail", "NS-3", &scenario(one), &scenario(two)).unwrap();
    assert_eq!(both.status, 1);
    assert!(line(&both).starts_with("NOT MET NS-3"), "{}", line(&both));
    assert!(line(&both).contains("n4-missing-steps-are-counted n5-clean-means-all-was-seen"));
}

#[test]
fn a_model_that_does_not_behave_as_recorded_is_not_met() {
    // rc.6 has the fix, so as the affected version it does not fail.
    let rc5 = "\"computemesh-1.3.0-rc.5\",\n    \"revision\": \"7dfe920a9c07eb8a6747f9e0a356aeb78317a27b\"";
    let rc6 = "\"computemesh-1.3.0-rc.6\",\n    \"revision\": \"f5f01e22b87cca1e3b07bdcba2b449b331be98ba\"";
    let checked = changed("fixed", "CM13-05", rc5, rc6).unwrap();
    assert_eq!(checked.status, 1);
    assert!(checked.lines[0].starts_with("NOT MET CM13-05 on computemesh-1.3.0-rc.6"));
    let checked = changed("broken", "CM13-05", rc6, rc5).unwrap();
    assert_eq!(checked.status, 1);
    assert!(checked.lines[1].starts_with("NOT MET CM13-05 on computemesh-1.3.0-rc.5"));
    // A check that the scenario does not exercise is not a pass.
    let checked = changed(
        "idle",
        "CM13-05",
        "\"s3b-restart-bound\"\n  },\n  \"real",
        "\"i7-no-requeue-after-cancel\"\n  },\n  \"real",
    );
    let lines = checked.unwrap().lines;
    assert!(
        lines[1].contains("NOT MET") && lines[1].contains("found not_exercised"),
        "{lines:?}"
    );
    // The failure must be the recorded one.
    let checked = changed(
        "other",
        "C1-1",
        "\"check\": \"s1-replicas-stay-up\"",
        "\"check\": \"s2-restart-backoff\"",
    );
    assert_eq!(checked.unwrap().status, 1);
}

#[test]
fn an_incomplete_or_mistaken_entry_is_refused() {
    for (name, finding, from, to, why) in [
        (
            "schema",
            "C1-1",
            "chronos-corpus/1",
            "chronos-corpus/3",
            "schema is neither",
        ),
        (
            "name",
            "C1-1",
            "\"C1-1\"",
            "\"C1-2\"",
            "not the file's name",
        ),
        (
            "kind",
            "C1-1",
            "\"kind\": 4",
            "\"kind\": 5",
            "kind is not 1 to 4",
        ),
        (
            "unknown",
            "C1-1",
            "\"kind\": 4",
            "\"kind\": 4, \"note\": 1",
            "unknown key note",
        ),
        (
            "missing",
            "C1-1",
            "\"kind\": 4,",
            "",
            "has no kind; write \"not recorded\"",
        ),
        (
            "revision",
            "C1-1",
            "95f7339c",
            "95f7339d",
            "was not read from the revision",
        ),
        (
            "model",
            "C1-1",
            "\"computemesh-1.3.0\"",
            "\"computemesh-9\"",
            "was not read from",
        ),
        (
            "check",
            "C1-1",
            "\"check\": \"s1-",
            "\"check\": \"s0-",
            "has no check s0-",
        ),
        (
            "result",
            "C1-1",
            "\"result\": \"fail\"",
            "\"result\": \"not recorded\"",
            "cannot be",
        ),
        (
            "binary",
            "C1-1",
            "\"1628cc34",
            "\"1628CC34",
            "64 lowercase hex digits",
        ),
        (
            "runs",
            "CM13-05",
            "\"runs\": 3",
            "\"runs\": 4",
            "one of observations_sha256 per run",
        ),
        (
            "record",
            "C1-1",
            "EXP-0069-",
            "EXP-0000-",
            "there is no file",
        ),
        (
            "tests",
            "C1-1",
            "\"upstream_tests\": [",
            "\"upstream_tests\": [], \"x\": [",
            "unknown key x",
        ),
        (
            "both",
            "C1-1",
            "\"in file\"",
            "\"not recorded\"",
            "either a file and",
        ),
    ] {
        let e = refusal(name, finding, from, to);
        assert!(e.contains(why), "{name}: {e}");
    }
}

/// A repository that uses SHA-256 names a commit with 64 digits. Only version 2 of the format takes that (ADR-0074).
#[test]
fn version_2_takes_a_commit_of_64_digits_and_version_1_does_not() {
    let one = "chronos-corpus/1";
    let old = "\"harness_revision\": \"";
    let text = fs::read_to_string(format!("{CORPUS}/C1-1.json")).unwrap();
    let from = text.find(old).unwrap() + old.len();
    let commit = &text[from..from + 40];
    let with = |schema: &str, digits: usize| {
        let long: String = commit.chars().cycle().take(digits).collect();
        let new = text.replace(one, schema).replace(commit, &long);
        changed(
            &format!("commit-{digits}-{}", &schema[15..]),
            "C1-1",
            &text,
            &new,
        )
    };
    assert_eq!(with("chronos-corpus/2", 40).unwrap().status, 0);
    assert_eq!(with("chronos-corpus/2", 64).unwrap().status, 0);
    let error = |r: Result<Checked>| r.err().unwrap().to_string();
    assert!(error(with(one, 64)).contains("is not 40 lowercase hex digits"));
    for digits in [39, 41, 63, 65] {
        let e = error(with("chronos-corpus/2", digits));
        assert!(e.contains("is not 40 or 64 lowercase hex digits"), "{e}");
    }
}
