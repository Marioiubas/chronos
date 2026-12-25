//! The `envelope` command against the shared contract. `bundles/` holds two evidence bundles Chronos wrote at
//! `7a81738` (simulated runs: one whose invariants held, one where an invariant failed). IntelligenceOS pins the
//! envelopes written from them, by SHA-256, as valid fixtures of `chronos.simulation-evidence/1`
//! (`contracts/MANIFEST.json` there). This program must still write those same bytes.

use chronos::app::envelope_run::envelope;
use chronos::digest::sha256::hex_digest;
use std::fs;
use std::path::PathBuf;

const PINNED: [(&str, &str, &str); 2] = [
    (
        "pass",
        "computemesh-worker-crash-r11-min-scenario-envelope.json",
        "155a9cebdd72daea81da5f74a139fa7fa237e222f038cc79acc3d6510e3d59e1",
    ),
    (
        "fail",
        "power-later-torn-scenario-envelope.json",
        "fbe7da3bd18272b834504eb927a8f4addf45e0af0f794069db4d2ced5f2a45a6",
    ),
];

#[test]
fn the_envelopes_intelligenceos_pins_are_written_byte_for_byte() {
    let out: PathBuf =
        std::env::temp_dir().join(format!("chronos-contract-{}", std::process::id()));
    for (bundle, file, sha256) in PINNED {
        let from = format!("{}/tests/bundles/{bundle}", env!("CARGO_MANIFEST_DIR"));
        envelope(&from, &out.to_string_lossy(), None).unwrap();
        let written = fs::read(out.join(file)).unwrap();
        assert_eq!(hex_digest(&written), sha256, "{file}");
        let text = String::from_utf8(written).unwrap();
        assert!(text.contains(&format!("\n  \"status\": \"{bundle}\"")));
        assert!(text.contains("\"evidence_class\": \"simulated result\""));
    }
    fs::remove_dir_all(&out).unwrap();
}
