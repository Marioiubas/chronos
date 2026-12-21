//! CodeProof acceptance reports and regression contracts (ADR-0048, IntelligenceOS I4), built from a verified
//! `scenario` bundle. The format is CodeProof 0.34.0's acceptance report, schema `1.0.0`, as read from its
//! `src/accept/evidence.rs`; the contract's rules are its release-policy TOML (`src/accept/policy.rs`). Nothing here
//! seals or signs, and no check claims more than `observed`: these specific simulated executions behaved this way.
//! File I/O and the time of writing stay in `app`.

use crate::error::{argument, Result};
use crate::evidence::Json;

#[cfg(test)]
mod tests;

/// CodeProof's acceptance-report schema version.
pub const ACCEPTANCE_SCHEMA: &str = "1.0.0";
pub const CONTRACT_SCHEMA: &str = "chronos-contract/1";
/// Counterexample messages kept per check; the rest are counted.
pub const MAX_REASONS: usize = 20;
pub const UNSEALED: &str = "Unsealed: Chronos never seals or signs a report. CodeProof grades it unverified until a holder of an evidence key seals it, and a policy that requires signed evidence blocks it.";
pub const SIMULATED: &str = "Every check is a simulated result of Chronos's own code, observed in one seeded run: not a proof, not formal evidence, and not a measurement on hardware.";

/// The files of one verified `scenario` bundle, as `app` read them.
pub struct Bundle {
    /// The manifest's file name, its SHA-256, and its content.
    pub manifest_file: String,
    pub manifest_sha256: String,
    pub manifest: Json,
    pub report_file: String,
    pub report_sha256: String,
    pub report: Json,
    pub trace_file: String,
    pub trace_sha256: String,
    /// The first line of the trace's JSON lines.
    pub trace_header: Json,
    /// The run file's name and SHA-256, for a Raft run.
    pub run_file: Option<(String, String)>,
}

/// What a bundle says about itself, checked once.
struct Facts<'a> {
    name: &'a str,
    model: &'a str,
    scenario: &'a str,
    seed: i128,
    scenario_file: &'a str,
    scenario_sha256: &'a str,
    revision: &'a str,
    tree: &'a str,
    sources: &'a str,
    version: &'a str,
    trace_sha256: &'a str,
    trace_lines: i128,
}

fn text<'a>(json: &'a Json, path: &[&str]) -> Result<&'a str> {
    walk(json, path)?
        .as_str()
        .map_or_else(|| argument(format!("{} is not text", path.join("."))), Ok)
}

fn int(json: &Json, path: &[&str]) -> Result<i128> {
    walk(json, path)?.as_int().map_or_else(
        || argument(format!("{} is not an integer", path.join("."))),
        Ok,
    )
}

fn walk<'a>(json: &'a Json, path: &[&str]) -> Result<&'a Json> {
    let mut value = json;
    for key in path {
        value = match value.get(key) {
            Some(v) => v,
            None => return argument(format!("The bundle lacks {}", path.join("."))),
        };
    }
    Ok(value)
}

fn facts(bundle: &Bundle) -> Result<Facts<'_>> {
    let m = &bundle.manifest;
    if text(m, &["command"])? != "scenario" {
        return argument(format!(
            "{} was written by {}, not by scenario; only scenario bundles become acceptance reports",
            bundle.manifest_file,
            text(m, &["command"])?
        ));
    }
    let facts = Facts {
        name: text(m, &["identity", "resolved", "name"])?,
        model: text(m, &["identity", "resolved", "model"])?,
        scenario: text(m, &["identity", "resolved", "scenario"])?,
        seed: int(m, &["identity", "resolved", "seed"])?,
        scenario_file: text(m, &["identity", "scenario_file", "file"])?,
        scenario_sha256: text(m, &["identity", "scenario_file", "sha256"])?,
        revision: text(m, &["build", "revision"])?,
        tree: text(m, &["build", "tree"])?,
        sources: text(m, &["build", "sources"])?,
        version: text(m, &["build", "version"])?,
        trace_sha256: text(&bundle.trace_header, &["trace_sha256"])?,
        trace_lines: int(&bundle.trace_header, &["trace_lines"])?,
    };
    if text(&bundle.report, &["trace_sha256"])? != facts.trace_sha256
        || text(&bundle.report, &["name"])? != facts.name
    {
        return argument(format!(
            "{} and {} describe different runs",
            bundle.report_file, bundle.trace_file
        ));
    }
    Ok(facts)
}

/// The subject's name: Chronos's code that ran the scenario, never the system a model stands for.
pub fn subject_name(model: &str) -> String {
    if model == "raft" {
        "chronos/raft".to_string()
    } else {
        format!("chronos/{model}-model")
    }
}

/// CodeProof's `overall_verdict`: fail if any check failed, inconclusive if any is inconclusive or none passed.
pub fn overall(verdicts: &[&str]) -> &'static str {
    if verdicts.contains(&"fail") {
        "fail"
    } else if verdicts.contains(&"inconclusive") || !verdicts.contains(&"pass") {
        "inconclusive"
    } else {
        "pass"
    }
}

/// A check's id in CodeProof: `chronos.<name>.<check>`.
pub fn check_id(name: &str, check: &str) -> String {
    format!("chronos.{name}.{check}")
}

/// The id of the check that states whether a contract on `check` held:
/// `chronos.contract.<name>.<check>.<fixed|detected|exercised>`. The mode is part of the id so that the pinned policy, which
/// names it, binds the expectation: a `contract.json` whose mode was edited judges checks the policy does not name.
pub fn contract_check_id(name: &str, check: &str, expect: Expect) -> String {
    format!("chronos.contract.{name}.{check}.{}", expect.word())
}

fn chronos_kind(check: &Json) -> &str {
    check
        .get("kind")
        .and_then(Json::as_str)
        .unwrap_or("invariant")
}

fn violations(check: &Json) -> &[Json] {
    check
        .get("violations")
        .and_then(Json::as_array)
        .unwrap_or(&[])
}

/// The acceptance report of one verified bundle, written at `generated_at` (RFC 3339).
pub fn acceptance(bundle: &Bundle, generated_at: &str) -> Result<Json> {
    if !valid_rfc3339(generated_at) {
        return argument(format!(
            "Not a UTC time as YYYY-MM-DDTHH:MM:SSZ: {generated_at}"
        ));
    }
    let f = facts(bundle)?;
    let tool_version = format!("chronos-rust {} ({})", f.version, f.revision);
    let replay = format!("chronos scenario {} DIR", f.scenario_file);
    let model_source = bundle.report.get("model_source").and_then(Json::as_str);
    let mut evidence = vec![
        Json::str(&bundle.report_file),
        Json::str(&bundle.trace_file),
    ];
    if let Some((run_file, _)) = &bundle.run_file {
        evidence.push(Json::str(run_file));
    }
    let attributes = |kind: &str, status: &str| {
        let mut a = vec![
            ("chronos_kind", Json::str(kind)),
            ("chronos_status", Json::str(status)),
            ("evidence_class", Json::str("simulated result")),
            ("model", Json::str(f.model)),
        ];
        if let Some(source) = model_source {
            a.push(("model_source", Json::str(source)));
        }
        a.extend([
            ("replay_command", Json::str(&replay)),
            ("scenario", Json::str(f.scenario)),
            ("scenario_sha256", Json::str(f.scenario_sha256)),
            ("seed", Json::str(f.seed.to_string())),
            ("source_revision", Json::str(f.revision)),
            ("source_tree", Json::str(f.tree)),
            ("tool", Json::str("chronos")),
            ("tool_version", Json::str(&tool_version)),
            ("trace_lines", Json::str(f.trace_lines.to_string())),
            ("trace_sha256", Json::str(f.trace_sha256)),
        ]);
        Json::Object(a.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    };
    let mut checks = Vec::new();
    let mut verdicts = Vec::new();
    for check in walk(&bundle.report, &["checks"])?.as_array().unwrap_or(&[]) {
        let id = text(check, &["id"])?;
        let status = text(check, &["status"])?;
        let kind = chronos_kind(check);
        let found = violations(check);
        let (verdict, mut reasons) = match (kind, status) {
            ("invariant", "pass") => ("pass", vec![]),
            ("invariant", "fail") => ("fail", vec![]),
            ("invariant", "not_exercised") => (
                "info",
                vec![Json::str("not exercised in this run: nothing to examine")],
            ),
            ("hypothesis", _) => (
                "info",
                vec![Json::str(format!(
                    "a hypothesis about the modeled code ({status}); it gives no verdict, bound its violations in a policy"
                ))],
            ),
            _ => return argument(format!("Check {id} has the kind {kind} and the status {status}")),
        };
        for v in found.iter().take(MAX_REASONS) {
            reasons.push(Json::str(format!(
                "counterexample: {}",
                text(v, &["message"])?
            )));
        }
        if found.len() > MAX_REASONS {
            reasons.push(Json::str(format!(
                "… and {} more",
                found.len() - MAX_REASONS
            )));
        }
        verdicts.push(verdict);
        checks.push(Json::Object(vec![
            ("id".into(), Json::str(check_id(f.name, id))),
            ("title".into(), Json::str(text(check, &["title"])?)),
            ("kind".into(), Json::str("observed")),
            ("verdict".into(), Json::str(verdict)),
            (
                "measurements".into(),
                Json::Object(vec![
                    (
                        "observations".into(),
                        Json::int(int(check, &["observations"])?),
                    ),
                    ("violations".into(), Json::int(found.len() as u64)),
                ]),
            ),
            ("attributes".into(), attributes(kind, status)),
            ("evidence".into(), Json::Array(evidence.clone())),
            ("reasons".into(), Json::Array(reasons)),
        ]));
    }
    if checks.is_empty() {
        return argument(format!("{} holds no checks", bundle.report_file));
    }
    if let Some(Json::Object(measured)) = bundle.report.get("measurements") {
        let numbers: Vec<(String, Json)> = measured
            .iter()
            .filter(|(_, v)| matches!(v, Json::Int(_)))
            .cloned()
            .collect();
        let unit = measured
            .iter()
            .find(|(k, _)| k == "unit")
            .and_then(|(_, v)| v.as_str())
            .unwrap_or("");
        verdicts.push("info");
        checks.push(Json::Object(vec![
            ("id".into(), Json::str(check_id(f.name, "measurements"))),
            (
                "title".into(),
                Json::str("What the run measured (no verdict)"),
            ),
            ("kind".into(), Json::str("observed")),
            ("verdict".into(), Json::str("info")),
            ("measurements".into(), Json::Object(numbers)),
            ("attributes".into(), {
                let Json::Object(mut a) = attributes("measurements", "measured") else {
                    unreachable!()
                };
                a.push(("unit".into(), Json::str(unit)));
                a.sort_by(|x, y| x.0.cmp(&y.0));
                Json::Object(a)
            }),
            (
                "evidence".into(),
                Json::Array(vec![Json::str(&bundle.report_file)]),
            ),
        ]));
    }
    let mut sources = vec![
        source(
            "chronos-evidence",
            &bundle.manifest_file,
            &bundle.manifest_sha256,
        ),
        source(
            "chronos-invariants",
            &bundle.report_file,
            &bundle.report_sha256,
        ),
        source(
            "chronos-trace-json",
            &bundle.trace_file,
            &bundle.trace_sha256,
        ),
    ];
    if let Some((run_file, sha)) = &bundle.run_file {
        sources.push(source("chronos-run", run_file, sha));
    }
    let mut limitations: Vec<Json> = walk(&bundle.report, &["limitations"])?
        .as_array()
        .unwrap_or(&[])
        .to_vec();
    limitations.push(Json::str(SIMULATED));
    limitations.push(Json::str(UNSEALED));
    if f.tree != "clean" {
        limitations.push(Json::str(format!(
            "The build's source tree was {} at {}: the subject is not exactly that revision.",
            f.tree, f.revision
        )));
    }
    Ok(Json::Object(vec![
        ("schema_version".into(), Json::str(ACCEPTANCE_SCHEMA)),
        ("tool_version".into(), Json::str(&tool_version)),
        ("generated_at".into(), Json::str(generated_at)),
        (
            "subject".into(),
            Json::object([
                ("kind", Json::str("software")),
                ("name", Json::str(subject_name(f.model))),
                ("version", Json::str(f.revision)),
                ("digest", Json::str(format!("sha256:{}", f.sources))),
            ]),
        ),
        ("verdict".into(), Json::str(overall(&verdicts))),
        ("checks".into(), Json::Array(checks)),
        ("sources".into(), Json::Array(sources)),
        ("limitations".into(), Json::Array(limitations)),
    ]))
}

fn source(kind: &str, path: &str, sha256: &str) -> Json {
    Json::object([
        ("kind", Json::str(kind)),
        ("path", Json::str(path)),
        ("digest", Json::str(format!("sha256:{sha256}"))),
    ])
}

/// `YYYY-MM-DDTHH:MM:SSZ` with a real date and time.
pub fn valid_rfc3339(text: &str) -> bool {
    let b = text.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return false;
    }
    let num = |from: usize, to: usize| -> Option<i64> {
        let part = &text[from..to];
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(s)) = (
        num(0, 4),
        num(5, 7),
        num(8, 10),
        num(11, 13),
        num(14, 16),
        num(17, 19),
    ) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    (1..=12).contains(&mo) && d >= 1 && d <= days[(mo - 1) as usize] && h < 24 && mi < 60 && s < 60
}

/// Seconds since the Unix epoch as `YYYY-MM-DDTHH:MM:SSZ` (Howard Hinnant's civil-from-days).
pub fn rfc3339(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

// ---- regression contracts ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// The counterexample must no longer reproduce.
    Fixed,
    /// The checker must go on finding it.
    Detected,
    /// The check must go on being exercised and holding (ADR-0054): it guards a fix whose old fault was a check
    /// that never ran, where there is no counterexample to keep.
    Exercised,
}

impl Expect {
    pub fn parse(text: &str) -> Result<Expect> {
        match text {
            "fixed" => Ok(Expect::Fixed),
            "detected" => Ok(Expect::Detected),
            "exercised" => Ok(Expect::Exercised),
            _ => argument(format!(
                "expect must be fixed, detected or exercised, not {text}"
            )),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Expect::Fixed => "fixed",
            Expect::Detected => "detected",
            Expect::Exercised => "exercised",
        }
    }
}

/// A contract's two files, before they are written.
pub struct Contract {
    pub contract: Json,
    pub policy: String,
}

pub const SCENARIO_FILE: &str = "scenario.json";
pub const CONTRACT_FILE: &str = "contract.json";
pub const POLICY_FILE: &str = "codeproof.policy.toml";

/// A contract from a verified bundle: the checks named by `selected`, or every check with violations.
pub fn contract(bundle: &Bundle, expect: Expect, selected: Option<&[String]>) -> Result<Contract> {
    let f = facts(bundle)?;
    let m = &bundle.manifest;
    if walk(m, &["identity", "inputs"]).is_ok_and(|i| !i.as_array().unwrap_or(&[]).is_empty()) {
        return argument(
            "A scenario that names a lab script cannot be saved as a contract: the manifest records the script's digest, not its text",
        );
    }
    let scenario_text = text(m, &["identity", "scenario_file", "text"])?;
    let all = walk(&bundle.report, &["checks"])?.as_array().unwrap_or(&[]);
    let chosen: Vec<&Json> = match selected {
        Some(ids) => {
            let mut out = Vec::new();
            for id in ids {
                match all
                    .iter()
                    .find(|c| c.get("id").and_then(Json::as_str) == Some(id))
                {
                    Some(c) => out.push(c),
                    None => return argument(format!("{} has no check {id}", bundle.report_file)),
                }
            }
            out
        }
        None if expect == Expect::Exercised => {
            return argument(
                "expect=exercised needs checks=ID,...: a check that holds has no violation to choose it by",
            )
        }
        None => all.iter().filter(|c| !violations(c).is_empty()).collect(),
    };
    if chosen.is_empty() {
        return argument(format!(
            "{} has no check with violations: there is no counterexample to save",
            bundle.report_file
        ));
    }
    let mut entries = Vec::new();
    let mut rules = String::new();
    for check in &chosen {
        let id = text(check, &["id"])?;
        let kind = chronos_kind(check);
        let found = violations(check);
        if expect == Expect::Detected && found.is_empty() {
            return argument(format!(
                "{id} had no violation in this run: there is nothing for expect=detected to keep finding"
            ));
        }
        let observed = int(check, &["observations"])?;
        if expect == Expect::Exercised && (observed < 1 || !found.is_empty()) {
            return argument(format!(
                "{id} has {observed} observations and {} violations in this run: expect=exercised needs a check that was exercised and held",
                found.len()
            ));
        }
        let first = match found.first() {
            Some(v) => text(v, &["message"])?.to_string(),
            None => String::new(),
        };
        let codeproof = check_id(f.name, id);
        entries.push(Json::object([
            ("id", Json::str(&codeproof)),
            (
                "contract_id",
                Json::str(contract_check_id(f.name, id, expect)),
            ),
            ("check", Json::str(id)),
            ("kind", Json::str(kind)),
            ("violations", Json::int(found.len() as u64)),
            ("counterexample", Json::str(&first)),
        ]));
        let contract_id = contract_check_id(f.name, id, expect);
        let description = match expect {
            Expect::Detected => format!("Chronos must go on finding this counterexample: {first}"),
            Expect::Fixed if kind == "hypothesis" => {
                format!("This hypothesis must hold again (no violations): {first}")
            }
            Expect::Fixed => format!("This invariant must pass again: {first}"),
            Expect::Exercised => format!(
                "This check must stay exercised and hold (it was observed {observed} times with no violation)"
            ),
        };
        rules.push_str(&format!(
            "\n[[rules]]\nid = {}\ndescription = {}\nchecks = {}\nkinds = [\"observed\"]\n",
            toml_string(&contract_id),
            toml_string(&description),
            toml_string(&contract_id),
        ));
    }
    let policy = format!(
        "# {CONTRACT_SCHEMA} rules for {name} (ADR-0048), expect={expect}. Pin this file by its digest in CodeProof's\n# pipeline; it belongs there, not with the change it judges. Evidence: NAME-contract-acceptance.json from contract-check.\n[policy]\nname = {policy_name}\nversion = \"1\"\nsubjects = [\"software\"]\non_inconclusive = \"block\"\n{rules}",
        name = f.name,
        expect = expect.word(),
        policy_name = toml_string(&format!("chronos-contract-{}", f.name)),
    );
    let contract = Json::Object(vec![
        ("schema".into(), Json::str(CONTRACT_SCHEMA)),
        ("name".into(), Json::str(f.name)),
        ("expect".into(), Json::str(expect.word())),
        ("model".into(), Json::str(f.model)),
        ("seed".into(), Json::int(f.seed)),
        (
            "scenario_file".into(),
            Json::object([
                ("file", Json::str(SCENARIO_FILE)),
                (
                    "sha256",
                    Json::str(crate::digest::sha256::hex_digest(scenario_text.as_bytes())),
                ),
            ]),
        ),
        (
            "captured".into(),
            Json::object([
                ("trace_sha256", Json::str(f.trace_sha256)),
                ("source_revision", Json::str(f.revision)),
                ("source_tree", Json::str(f.tree)),
                ("sources_sha256", Json::str(f.sources)),
            ]),
        ),
        ("checks".into(), Json::Array(entries)),
        (
            "policy".into(),
            Json::object([
                ("file", Json::str(POLICY_FILE)),
                (
                    "sha256",
                    Json::str(crate::digest::sha256::hex_digest(policy.as_bytes())),
                ),
            ]),
        ),
        ("replay".into(), Json::str("chronos contract-check DIR OUT")),
    ]);
    Ok(Contract { contract, policy })
}

/// The scenario file a contract saves: the bundle's, byte for byte.
pub fn scenario_text(bundle: &Bundle) -> Result<&str> {
    text(&bundle.manifest, &["identity", "scenario_file", "text"])
}

/// A TOML basic string.
pub fn toml_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One contracted check, judged against a fresh acceptance report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    pub id: String,
    pub expectation: String,
    pub observed: String,
    pub met: bool,
}

/// Checks a contract's own consistency: its schema and its two files' digests.
pub fn check_contract_files(contract: &Json, scenario: &str, policy: &str) -> Result<()> {
    if contract.get("schema").and_then(Json::as_str) != Some(CONTRACT_SCHEMA) {
        return argument(format!("Not a {CONTRACT_SCHEMA} file"));
    }
    for (path, content, file) in [
        (["scenario_file", "sha256"], scenario, SCENARIO_FILE),
        (["policy", "sha256"], policy, POLICY_FILE),
    ] {
        let recorded = text(contract, &path)?;
        let actual = crate::digest::sha256::hex_digest(content.as_bytes());
        if recorded != actual {
            return argument(format!(
                "{file} was changed: its SHA-256 is {actual}, the contract records {recorded}"
            ));
        }
    }
    // The policy is the pinned half: the contract must judge exactly the checks its rules name, in its mode.
    let expect = Expect::parse(text(contract, &["expect"])?)?;
    let name = text(contract, &["name"])?;
    let entries = walk(contract, &["checks"])?.as_array().unwrap_or(&[]);
    let rules = policy.lines().filter(|l| l.trim() == "[[rules]]").count();
    if entries.is_empty() || rules != entries.len() {
        return argument(format!(
            "{CONTRACT_FILE} lists {} checks and {POLICY_FILE} has {rules} rules",
            entries.len()
        ));
    }
    for entry in entries {
        let id = contract_check_id(name, text(entry, &["check"])?, expect);
        if !policy
            .lines()
            .any(|l| l.trim() == format!("checks = {}", toml_string(&id)))
        {
            return argument(format!(
                "{POLICY_FILE} has no rule for {id}: {CONTRACT_FILE} does not match the policy it was saved with"
            ));
        }
    }
    Ok(())
}

/// Each contracted check against the acceptance report of a new run of the saved scenario.
pub fn judge(contract: &Json, acceptance: &Json) -> Result<Vec<Judged>> {
    let expect = Expect::parse(text(contract, &["expect"])?)?;
    let checks = walk(acceptance, &["checks"])?.as_array().unwrap_or(&[]);
    let mut out = Vec::new();
    for entry in walk(contract, &["checks"])?.as_array().unwrap_or(&[]) {
        let id = text(entry, &["id"])?;
        let kind = text(entry, &["kind"])?;
        let expectation = match (expect, kind) {
            (Expect::Detected, _) => "violations >= 1",
            (Expect::Fixed, "hypothesis") => "violations = 0",
            (Expect::Fixed, _) => "verdict pass",
            (Expect::Exercised, "hypothesis") => "observations >= 1, violations = 0",
            (Expect::Exercised, _) => "observations >= 1, verdict pass",
        };
        let found = checks
            .iter()
            .find(|c| c.get("id").and_then(Json::as_str) == Some(id));
        let (observed, met) = match found {
            None => ("missing from the report".to_string(), false),
            Some(c) => {
                let verdict = c.get("verdict").and_then(Json::as_str).unwrap_or("");
                let count = c
                    .get("measurements")
                    .and_then(|m| m.get("violations"))
                    .and_then(Json::as_int)
                    .unwrap_or(-1);
                let seen = c
                    .get("measurements")
                    .and_then(|m| m.get("observations"))
                    .and_then(Json::as_int)
                    .unwrap_or(-1);
                let met = match expectation {
                    "violations >= 1" => count >= 1,
                    "violations = 0" => count == 0,
                    "observations >= 1, violations = 0" => seen >= 1 && count == 0,
                    "observations >= 1, verdict pass" => seen >= 1 && verdict == "pass",
                    _ => verdict == "pass",
                };
                let observed = if expect == Expect::Exercised {
                    format!("verdict {verdict}, {seen} observations, {count} violations")
                } else {
                    format!("verdict {verdict}, {count} violations")
                };
                (observed, met)
            }
        };
        out.push(Judged {
            id: id.to_string(),
            expectation: expectation.to_string(),
            observed,
            met,
        });
    }
    Ok(out)
}

/// What the contract report says it is.
pub const CONTRACT_LIMITATION: &str = "Each check states whether a saved regression contract held in this run, as Chronos's contract-check judged it against the run's acceptance report: a pass for expect=detected means the checker still finds the counterexample, not that the modeled system is correct.";

/// What a contract report in the `exercised` mode adds (ADR-0054).
pub const EXERCISED_LIMITATION: &str = "A pass for expect=exercised means the check ran on this scenario and held in this run, not that the modeled system is correct.";

/// The acceptance report of a contract's judgements: one check per contracted check, pass when the
/// expectation held and fail when it did not. `acceptance_file` and `acceptance_sha256` name the run's
/// own report, which supplies the subject, the sources, and the limitations; `trace_same` says whether
/// the new trace has the captured digest (information only).
pub fn contract_report(
    contract: &Json,
    contract_sha256: &str,
    acceptance: &Json,
    acceptance_file: &str,
    acceptance_sha256: &str,
    judged: &[Judged],
    generated_at: &str,
) -> Result<Json> {
    if !valid_rfc3339(generated_at) {
        return argument(format!(
            "Not a UTC time as YYYY-MM-DDTHH:MM:SSZ: {generated_at}"
        ));
    }
    let name = text(contract, &["name"])?;
    let mode = Expect::parse(text(contract, &["expect"])?)?;
    let expect = mode.word();
    let captured = text(contract, &["captured", "trace_sha256"])?;
    let policy_sha256 = text(contract, &["policy", "sha256"])?;
    let run_checks = walk(acceptance, &["checks"])?.as_array().unwrap_or(&[]);
    let entries = walk(contract, &["checks"])?.as_array().unwrap_or(&[]);
    if entries.len() != judged.len() {
        return argument("The judgements do not match the contract's checks");
    }
    let mut checks = Vec::new();
    let mut verdicts = Vec::new();
    for (entry, j) in entries.iter().zip(judged) {
        let check = text(entry, &["check"])?;
        let run = run_checks
            .iter()
            .find(|c| c.get("id").and_then(Json::as_str) == Some(&j.id));
        let verdict = if j.met { "pass" } else { "fail" };
        verdicts.push(verdict);
        let mut attributes: Vec<(String, Json)> = match run.and_then(|c| c.get("attributes")) {
            Some(Json::Object(a)) => a.clone(),
            _ => Vec::new(),
        };
        let trace = run
            .and_then(|c| c.get("attributes"))
            .and_then(|a| a.get("trace_sha256"))
            .and_then(Json::as_str);
        attributes.extend([
            ("contract_check".to_string(), Json::str(&j.id)),
            ("contract_expect".to_string(), Json::str(expect)),
            (
                "contract_expectation".to_string(),
                Json::str(&j.expectation),
            ),
            ("contract_observed".to_string(), Json::str(&j.observed)),
            ("contract_sha256".to_string(), Json::str(contract_sha256)),
            (
                "contract_policy_sha256".to_string(),
                Json::str(policy_sha256),
            ),
            ("captured_trace_sha256".to_string(), Json::str(captured)),
            (
                "trace_as_captured".to_string(),
                Json::str(if trace == Some(captured) { "yes" } else { "no" }),
            ),
        ]);
        attributes.sort_by(|x, y| x.0.cmp(&y.0));
        let mut measurements = vec![("met".to_string(), Json::int(u64::from(j.met)))];
        if let Some(Json::Object(m)) = run.and_then(|c| c.get("measurements")) {
            measurements.extend(m.iter().cloned());
        }
        let mut reasons = vec![Json::str(format!(
            "expected {}, observed {}",
            j.expectation, j.observed
        ))];
        if let Some(r) = run.and_then(|c| c.get("reasons")).and_then(Json::as_array) {
            reasons.extend(r.iter().cloned());
        }
        checks.push(Json::Object(vec![
            ("id".into(), Json::str(contract_check_id(name, check, mode))),
            (
                "title".into(),
                Json::str(format!("Regression contract (expect={expect}) on {}", j.id)),
            ),
            ("kind".into(), Json::str("observed")),
            ("verdict".into(), Json::str(verdict)),
            ("measurements".into(), Json::Object(measurements)),
            ("attributes".into(), Json::Object(attributes)),
            (
                "evidence".into(),
                Json::Array(vec![Json::str(acceptance_file), Json::str(CONTRACT_FILE)]),
            ),
            ("reasons".into(), Json::Array(reasons)),
        ]));
    }
    let mut sources = vec![
        source("chronos-contract", CONTRACT_FILE, contract_sha256),
        source("chronos-acceptance", acceptance_file, acceptance_sha256),
    ];
    if let Some(s) = acceptance.get("sources").and_then(Json::as_array) {
        sources.extend(s.iter().cloned());
    }
    let mut limitations = vec![Json::str(CONTRACT_LIMITATION)];
    if mode == Expect::Exercised {
        limitations.push(Json::str(EXERCISED_LIMITATION));
    }
    if let Some(l) = acceptance.get("limitations").and_then(Json::as_array) {
        limitations.extend(l.iter().cloned());
    }
    Ok(Json::Object(vec![
        ("schema_version".into(), Json::str(ACCEPTANCE_SCHEMA)),
        (
            "tool_version".into(),
            Json::str(text(acceptance, &["tool_version"])?),
        ),
        ("generated_at".into(), Json::str(generated_at)),
        ("subject".into(), walk(acceptance, &["subject"])?.clone()),
        ("verdict".into(), Json::str(overall(&verdicts))),
        ("checks".into(), Json::Array(checks)),
        ("sources".into(), Json::Array(sources)),
        ("limitations".into(), Json::Array(limitations)),
    ]))
}
