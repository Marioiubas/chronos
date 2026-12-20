---
title: "EXP-0045 — Does CodeProof read Chronos's acceptance reports and gate on its regression contracts as contract-check judges them?"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0045 — Does CodeProof read Chronos's acceptance reports and gate on its regression contracts as contract-check judges them?

This record tests the formats and commands of
[ADR-0048](../05-decisions/0048-codeproof-acceptance-reports.md). The scenario
runs behind them are **simulated results**: Chronos's educational Raft and its
ComputeMesh 1.2.1 model, in logical time. Nothing here was measured on hardware,
and no report here was sealed, signed, or reviewed by anyone.

## Question and hypothesis

1. **Does CodeProof 0.34.0 load Chronos's acceptance reports** as written by
   `accept`, with the verdict Chronos computed, graded `unverified` because they
   carry no seal?
   *Counterexample:* a parse error, or a gate that reports a different integrity.
2. **Does CodeProof's gate agree with `contract-check`** on every contract:
   accept (exit 0) where every contracted check met its expectation, block
   (exit 1) where one did not?
   *Counterexample:* any pair of exits that differ.
3. **Are changed contract files refused** before anything runs (exit 2), and is
   an edited `expect` caught?
4. **Is `accept` deterministic:** with `at=`, does the same bundle give the same
   bytes?

## Method and controls

- **Chronos:** `rust/target/release/chronos` built from `bbe0fa6` with a clean
  tree (`chronos provenance`: `tree=clean`).
- **CodeProof:** v0.34.0 at `6682300`, a read-only clone, built with
  `cargo build --release --locked` into a scratch target directory. The build
  took 4 min 16 s, exited 0, and left the clone unchanged (`git status` clean).
  It was only run locally, on files; nothing was sent anywhere.
- **Bundles:** `chronos scenario FILE b` for four scenario files:
  - `power-later-torn`, EXP-0042's run that loses a leadership by design:
    `one-leadership-per-term` fails once, "t=81 n2: leads term 1 again after its
    leadership of that term ended" (the text is in `scenario_run_tests.rs`);
  - `rust/scenarios/computemesh-partition.json`, `computemesh-power-normal.json`,
    and `computemesh-worker-crash.json` (EXP-0044).
- **`accept b acc at=2026-12-20T12:00:00Z`**, twice, into two directories.
- **Contracts:** `contract MANIFEST k expect=MODE [checks=ID]`, then
  `contract-check k r at=…`, then
  `codeproof gate --policy k/codeproof.policy.toml --policy-digest sha256:<its SHA-256> --report r/NAME-contract-acceptance.json`.
- **Policies over the plain reports**, written by hand for this record (shown in
  the observations), to see how CodeProof treats `info` checks.
- **Integrity probes:**
  - a policy with `require_signed_evidence = true`;
  - a wrong `--policy-digest`;
  - a contract report whose verdicts were edited from `fail` to `pass`;
  - `contract-check` on a contract directory with a changed policy, a changed
    scenario, and a `contract.json` whose `expect` was edited.

## Reproducibility record

- **Source:** branch `claude/blissful-gates-63nq3i` at `bbe0fa6`.
- **Toolchain:** Rust 1.97.0 (std only) on Linux 6.18.44 x86_64, executed
  2026-12-20. CodeProof 0.34.0 as above.
- **Commands:** as in the method, from a scratch directory. The scratch shell
  loop is not committed. The unit and command tests that cover the same paths
  are in `rust/src/acceptance/tests.rs` and `rust/src/app/accept_run_tests.rs`
  (`cargo test --release`: 595 unit tests, 82 parity tests, all passing).
- **The reports' SHA-256** with `at=2026-12-20T12:00:00Z`:

  | Report | SHA-256 |
  |---|---|
  | `power-later-torn-acceptance.json` | `e01e7358…0c23` |
  | `computemesh-partition-acceptance.json` | `43759576…1a63` |
  | `computemesh-power-normal-acceptance.json` | `d2fd02b7…9817` |
  | `computemesh-worker-crash-acceptance.json` | `195d1b4b…0de2` |

  They depend on the build's revision and sources, so another revision gives
  other bytes.

## Observations

**`accept`.** Four reports were written, and both runs gave identical bytes
(`diff -r`, no difference):

| Scenario | Verdict | Checks | pass | fail | info |
|---|---|---|---|---|---|
| power-later-torn | fail | 19 | 12 | 1 | 6 |
| computemesh-partition | pass | 16 | 9 | 0 | 7 |
| computemesh-power-normal | pass | 16 | 9 | 0 | 7 |
| computemesh-worker-crash | pass | 16 | 9 | 0 | 7 |

A ComputeMesh report's seven `info` checks are its two unexercised invariants,
its four hypotheses, and its measurements. CodeProof loaded every report it was
given and graded each `[unverified]`, with the note "the acceptance report
carries no seal".

**Contracts.** Every gate below had the policy's digest pinned:

| Bundle | Contract | `contract-check` | CodeProof gate |
|---|---|---|---|
| power-later-torn | `expect=detected` (one-leadership-per-term) | 0: 1 of 1 met | 0, ACCEPT |
| power-later-torn | `expect=fixed` (one-leadership-per-term) | 1: 0 of 1 met | 1, BLOCK |
| power-later-torn | `expect=fixed checks=election-safety` | 0: 1 of 1 met | 0, ACCEPT |
| computemesh-worker-crash | `expect=detected` (h4-no-orphans, 2 violations) | 0: 1 of 1 met | 0, ACCEPT |
| computemesh-worker-crash | `expect=fixed` (h4-no-orphans) | 1: 0 of 1 met | 1, BLOCK |
| computemesh-worker-crash | `expect=fixed checks=h1-durable-on-disk` | 0: 1 of 1 met | 0, ACCEPT |

Every `contract-check` printed "trace: the same as when the contract was saved".
Two contracts were refused when saved, with exit 1:

- `expect=detected checks=election-safety`: "election-safety had no violation in
  this run: there is nothing for expect=detected to keep finding";
- any contract from `computemesh-partition`: "has no check with violations".

**The first design, refuted.** ADR-0048 first wrote `expect=detected` as a rule
over the run's own report: `metric = "violations"`, `min = 1`. CodeProof
blocked it while the counterexample still reproduced: `[FAIL] d`. CodeProof
never lets a failed check satisfy a rule (`policy.rs`: "a failed check cannot be
rescued"). The ADR was changed before this record. Chronos now judges the
expectation, and the policy only requires the contract's own check to pass.

**Policies over the plain reports:**

| Policy over the run's report | Report | Gate |
|---|---|---|
| `chronos.computemesh-worker-crash.i*`, must pass | worker-crash | 3, ESCALATE: "i7-no-requeue-after-cancel: check only records measurements; give the rule a `metric`" |
| same, `metric = "violations"`, `max = 0` | worker-crash | 0, ACCEPT (11 checks) |
| `…h*`, `violations` `max = 0` | worker-crash | 1, BLOCK: "h4-no-orphans: violations=2 is above 0" |
| `chronos.power-later-torn.*`, `violations` `max = 0` | power-later-torn | 1, BLOCK, with the counterexample as the reason |

**Integrity:**

| Probe | Result |
|---|---|
| `require_signed_evidence = true` on the detected contract | 1, BLOCK: "the policy requires signed evidence but … is unverified: the acceptance report carries no seal" |
| `--policy-digest` of zeros | 1, BLOCK: "protection: Violated", the digests differ |
| the fixed contract's report with `fail` edited to `pass` | 0, **ACCEPT**, graded `[unverified]` |
| `contract-check` after changing `on_inconclusive` in the policy | 2: "codeproof.policy.toml was changed: its SHA-256 is …" |
| `contract-check` after changing the seed in `scenario.json` | 2: "scenario.json was changed …"; nothing was run |
| `contract-check` after editing `expect` in `contract.json` | 2: "codeproof.policy.toml has no rule for chronos.contract.power-later-torn.one-leadership-per-term.fixed: contract.json does not match the policy it was saved with" |

The gate's decision record (`--decision-out`) names the report with
`"integrity": "unverified"` and the subject `chronos/raft`. Chronos wrote no
decision record, no approval, and no seal.

## Analysis and limitations

- **Question 1: supported.** CodeProof 0.34.0 loaded every report and agreed
  with the verdicts Chronos computed. It graded every report `unverified`, as
  ADR-0048 intends.
- **Question 2: supported** for the six contracts here, after the redesign. The
  first design was refuted by CodeProof's own rule.
- **Question 3: supported** for the three probes here. The edited `expect` is
  caught because the mode is part of the contract check's id, and the pinned
  policy names it. Before that change, found in this record's first trial, an
  edited `expect` was judged silently.
- **Question 4: supported** for four bundles at one revision.
- **An unsealed report is trusted as found.** The forged contract report was
  accepted. Only its `[unverified]` grade shows the weakness. That is the gap a
  seal closes, and a seal belongs to a holder of an evidence key (ADR-0045), not
  to Chronos. A pipeline that gates on these reports should require signed
  evidence once someone holds a key and seals them.
- **The policy binds the checks and the mode, not the scenario.** The gate
  cannot see which scenario ran. A contract directory edited as a whole would
  still match a policy that names the same check ids. The contract directory
  belongs in CodeProof's pipeline beside the pinned policy.
- **Not tested:**
  - other CodeProof versions;
  - `codeproof seal`, which needs a key;
  - Raft runs with a script (refused by `contract`);
  - plans (not converted, ADR-0048).
- Six contracts and four bundles are examples, not a proof that the gate and
  `contract-check` agree on every input.

## Run history

- **2026-12-20, first trial.** Tree with I4 uncommitted, on top of `64dbb99`.
  - `expect=detected` was gated over the run's own report with
    `violations >= 1`. CodeProof blocked it (exit 1), while `contract-check`
    said the contract was met (exit 0). This refuted the first design.
  - A `contract.json` whose `expect` was edited from `detected` to `fixed` ran
    and was judged as `fixed` (exit 1), with no refusal.
- **2026-12-20, this record.** `bbe0fa6`, clean tree, Rust 1.97.0, Linux, and
  CodeProof 0.34.0. Results as tabled.
