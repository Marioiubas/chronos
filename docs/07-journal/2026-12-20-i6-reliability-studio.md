---
title: "2026-12-20 — I6: the Reliability Studio specification and IntelligenceOS envelopes"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — I6: the Reliability Studio specification and IntelligenceOS envelopes

## Intent

The owner asked: "Start I6". I6 is the last IntelligenceOS milestone of
[ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md): the
Reliability Studio specification. The decision is
[ADR-0050](../05-decisions/0050-reliability-studio-and-envelopes.md), written
before the code. The specification is
[RELIABILITY_STUDIO_SPEC.md](../../RELIABILITY_STUDIO_SPEC.md), and the
evidence is [EXP-0047](../06-experiments/EXP-0047-intelligenceos-envelopes.md).

## Changes and rationale

- **IntelligenceOS was inspected first**, read-only, at `cc06e28`: it was
  attached to the session for reading and cloned outside the Chronos checkout.
  The rule "do not invent a competing schema" decided the design: it already
  has an evidence envelope v1, a ledger with posture and gates, and a Studio
  with a capability register and a "Rehearsal" entry naming Chronos, maturity
  `research`. Earlier milestones had not looked at it.
- **`rust/src/envelope/`** (new module, pure): one envelope per verified
  bundle, with IntelligenceOS's status rules:
  - a failed invariant is `fail`;
  - a `pass` needs at least one exercised invariant and a build from a clean
    tree with a known revision, otherwise `inconclusive`;
  - hypotheses are listed and never change the status;
  - explorations and minimizations are `info`;
  - no timestamp, so the same bundle gives the same bytes and is recorded once.
- **`rust/src/app/envelope_run.rs`:** the `envelope` command. It refuses a
  bundle that does not pass `verify-evidence` before anything is written, and
  with `bind=REPO` adds git and file bindings, refused for an unclean build.
- **Why the subject starts with `simulation:`:** a gate written for a real
  system (`computemesh`, `codeproof/...`) must never be met by a simulation,
  and a reader should see what the record is about.
- **Why Chronos does not ingest:** that would write into another system's
  ledger. The operator runs `intelos ingest envelope FILE`.
- **The specification** proposes views, register entries, labels, and
  acceptance criteria. It writes no Studio code: IntelligenceOS is not changed
  from Chronos.

## Corrections made during the work

- A local helper `count` clashed with a closure of the same name; renamed
  `plural`.
- The pinned IntelligenceOS revision was first written as 40 hexadecimal
  digits. IntelligenceOS's repository uses SHA-256 object ids (64 digits),
  which its envelope schema also accepts for `binds.git.commit`; the constant
  was corrected before commit.
- In the first trial `intelos -C ws init` created the workspace in the current
  directory (`init` takes the directory as an argument); redone.

## Verification

- **`cargo fmt`; `cargo clippy --release --all-targets`:** no warnings.
- **`cargo test --release`:** 618 unit tests (1 ignored, EXP-0044's sweep) and
  82 parity tests pass, among them 8 envelope tests.
- **EXP-0047, at `5469d43` with a clean tree:** `intelos` 0.1.0, built locally
  from its locked dependencies into the scratchpad, recorded 12 envelopes with
  Chronos's statuses; gates, idempotency, and staleness behaved as intended;
  `intelos verify` found the chain intact. The IntelligenceOS clone stayed
  unchanged.
- **`java rust/tests/jdk/ParitySweep.java rust/target/release/chronos`:**
  `checks=87 failures=0`.
- **`java tools/Chronos.java verify`:** passes, with 788 tests, the
  architecture rules, the vault's Markdown files and local links, and the
  packaged demos against their fixtures (Temurin JDK 25, Linux).

## Limitations

- **Found, not solved:** a simulation that fails by design makes an
  IntelligenceOS workspace's posture FAIL. The practice until IntelligenceOS
  decides: designed counterexamples as contracts, or a separate workspace.
- **The Studio views do not exist.** The Studio was not run.
- **Unsealed evidence.** Envelopes and bundles are unsigned; IntelligenceOS
  records them as given.
- **Not reviewed.** The code and the specification were written by an AI
  assistant (Claude) and have not been independently reviewed.
- **Hosted CI is still blocked** by the account's billing.

## Next

ADR-0045's milestones I1–I6 are done. The next step is the owner's choice: the
open questions are in the integration document §9 and the specification §6.
