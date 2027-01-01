//! Tests of the registry and of the shared formats with a target other than Raft and ComputeMesh, one that exists only
//! here.

use super::*;
use crate::differential::{
    compare_among, observed_class, predicted_system, Observation, PredictedProperty, Prediction,
    FIXTURE_CLASS,
};

/// A real system with a model and no wait command.
struct Lamp;

impl Target for Lamp {
    fn name(&self) -> &'static str {
        "lamp"
    }

    fn title(&self) -> &'static str {
        "Lamp"
    }

    fn models(&self) -> Vec<&'static str> {
        vec!["lamp-1"]
    }

    fn source(&self, model: &str) -> Option<&'static str> {
        (model == "lamp-1").then_some("lamp@aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    }

    fn check(&self, _text: &str) -> Result<()> {
        Ok(())
    }

    fn open(&self, _file: &str, _text: &str) -> Result<Box<dyn Scenario>> {
        Err(Error::Argument("the lamp has no scenarios".into()))
    }

    fn reductions(&self) -> &'static [Round] {
        &[]
    }
}

const WITH_LAMP: Targets = Targets(&[&raft::Raft, &computemesh::Mesh, &Lamp]);

fn observation(system: &str, class: &str, exit_codes: &str) -> String {
    format!(
        r#"{{"schema":"chronos-observation/2","evidence_class":"{class}","name":"seen",
            "system":{{"name":"{system}","revision":"{}"}},"harness":{{"name":"h","revision":"r"}},
            "scenario":{{"file":"s.json","sha256":"{}"}},"time_mapping":"none","injected":[],
            "runs":[{{"run":1,"outcome":"on","properties":{{"l1":"pass"}},"measurements":{{}},
                      "exit_codes":{exit_codes},"harness_only":{{}}}}]}}"#,
        "a".repeat(40),
        "b".repeat(64),
    )
}

fn prediction(model: &str) -> Prediction {
    Prediction {
        name: "p".into(),
        model: model.into(),
        model_source: format!("lamp@{}", "a".repeat(40)),
        system_revision: "a".repeat(40),
        scenario_file: "s.json".into(),
        scenario_sha256: "b".repeat(64),
        seed_from: 1,
        seed_to: 1,
        outcomes: vec![("on".into(), 1)],
        properties: vec![PredictedProperty {
            id: "l1".into(),
            kind: "invariant".into(),
            pass: 1,
            fail: 0,
            not_exercised: 0,
        }],
        measurements: Vec::new(),
        swept: None,
    }
}

const LAMP_CLASS: &str = "implementation test (Lamp, local host)";
const MESH_CLASS: &str = "implementation test (ComputeMesh, local host)";

#[test]
fn every_name_belongs_to_one_target_and_every_real_system_is_pinned() {
    let models = ALL.models();
    for (i, model) in models.iter().enumerate() {
        assert!(!models[..i].contains(model), "{model} twice");
    }
    for target in ALL.observable() {
        for model in target.models() {
            let source = target.source(model).unwrap();
            let revision = source.rsplit('@').next().unwrap();
            let hex = revision.bytes().take(40).filter(u8::is_ascii_hexdigit);
            assert_eq!(hex.count(), 40, "{model}: {source}");
        }
    }
    let raft = ALL.of_model("raft").unwrap();
    assert!(!raft.observable());
    assert!(ALL.observed("raft").is_none());
    assert_eq!(
        observed_class(ALL.observed("computemesh").unwrap()),
        MESH_CLASS
    );
}

#[test]
fn an_observation_must_be_of_a_registered_real_system_in_its_own_class() {
    let refused = |text: &str, targets: Targets| {
        Observation::parse_among(text, targets)
            .unwrap_err()
            .to_string()
    };
    let lamp = observation("lamp", LAMP_CLASS, "{}");
    let e = Observation::parse(&lamp).unwrap_err().to_string();
    assert!(
        e.contains(
            "system.name must be computemesh or codeproof or sandbox or neuralsurgeon or constellation or intelligenceos, not lamp"
        ),
        "{e}"
    );
    assert_eq!(
        Observation::parse_among(&lamp, WITH_LAMP).unwrap().system,
        "lamp"
    );
    // Raft is a model with nothing beside it.
    let e = refused(&observation("raft", LAMP_CLASS, "{}"), WITH_LAMP);
    assert!(e.contains("must be computemesh or lamp, not raft"), "{e}");
    // One system's runs are not evidence about another.
    let e = refused(&observation("lamp", MESH_CLASS, "{}"), WITH_LAMP);
    assert!(e.contains(LAMP_CLASS), "{e}");
    assert!(Observation::parse_among(&observation("lamp", FIXTURE_CLASS, "{}"), WITH_LAMP).is_ok());
    // No exit code of the lamp is modelled, so one cannot be compared.
    let e = refused(&observation("lamp", LAMP_CLASS, r#"{"1":0}"#), WITH_LAMP);
    assert!(e.contains("no exit code of Lamp"), "{e}");
}

#[test]
fn a_comparison_names_its_system_and_refuses_another() {
    let read = |system, class| {
        Observation::parse_among(&observation(system, class, "{}"), WITH_LAMP).unwrap()
    };
    let seen = read("lamp", LAMP_CLASS);
    let p = prediction("lamp-1");
    let report = compare_among(&p, std::slice::from_ref(&seen), WITH_LAMP).unwrap();
    assert_eq!((report.title, report.count("agree")), ("Lamp", 2));
    let text = report
        .to_json(&p, ("p.json", "x"), &[(seen, "o.json".into(), "y".into())])
        .compact();
    assert!(text.contains("implementation tests of Lamp on one host"));
    assert!(!text.contains("ComputeMesh") && !text.contains("{title}"));

    let other = read("computemesh", MESH_CLASS);
    let e = compare_among(&p, &[other], WITH_LAMP)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("ran computemesh, but the prediction models lamp"),
        "{e}"
    );
    for model in ["raft", "nothing-1"] {
        assert!(predicted_system(&prediction(model), WITH_LAMP).is_err());
    }
}
