# Chronos evidence envelopes

Checks an evidence bundle (`chronos-evidence/1`) and writes its IntelligenceOS
evidence envelope with a `chronos.simulation-evidence/1` detail. Rust standard
library only.

```sh
cd rust && cargo build --release
target/release/chronos verify-evidence tests/bundles/pass release
target/release/chronos envelope tests/bundles/pass out
target/release/chronos provenance
```

| Exit code | `verify-evidence` | `envelope` |
|---|---|---|
| 0 | every bundle verifies | every envelope was written |
| 1 | a bundle does not verify | a file could not be written |
| 2 | the input is not a manifest, or wrong usage | a bundle does not verify or cannot be converted, or wrong usage |

- `envelope` checks every bundle before it writes anything.
- **It cannot make a bundle.** The simulator comes in later parts of
  [ADR-0072](../docs/05-decisions/0072-landing-the-work-branch.md), and so do the
  readers of some file kinds. A bundle holding one of those does not verify.
- `tests/bundles/` holds two bundles written at `7a81738`. They are simulated runs
  of models, not observations of a real system.
- SHA-256 here identifies files. Nothing is signed.
