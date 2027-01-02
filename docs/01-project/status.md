---
title: "Current implementation and verification status"
type: reference
status: verified
created: 2026-10-17
updated: 2027-01-02
tags: [chronos]
---

# Current implementation and verification status

**Current configuration: pure Java, JDK-only.**
- v0.1 scheduler: complete.
- v0.2 virtual network: complete (fixed latency; seeded jitter and loss, v0.2.1).
- v0.3 Raft elections and heartbeats: complete.
- v0.4 Raft log replication, recovery, partitions, and client commands: complete.
- v0.5 Swing/AWT laboratory: complete.
- v1.0 experiment runner, datasets, charts, and presentation drafts: complete
  (the end of the original roadmap).
- v1.1 PreVote: complete, chosen by the owner after v1.0.
- v1.2 CheckQuorum: complete, chosen by the owner after v1.1.
- v1.3 time-series metrics: complete, chosen by the owner with v1.2.
- v1.4 cluster size and Raft timing in plans: complete, chosen by the owner
  after v1.3.
- v1.5 client retries with deduplication: complete, chosen with v1.4.
- v1.6 timing beyond the heartbeat ratio (latency in cluster lines): complete,
  chosen by the owner after v1.5.
- v1.7 read-only queries with several clients: complete, chosen with v1.6.
- v1.8 leadership transfer: complete, the first of four milestones the owner
  chose after v1.7.
- v1.9 snapshots and log compaction: complete, the second of the four.
- v1.10 membership changes: complete, the third of the four.
- v1.11 client features: complete, the last of the four.
- v1.12 session expiry: complete, the first of six milestones the owner chose
  after v1.11.
- v1.13 lease-based reads with clocks that drift: complete, the second of the
  six.
- v1.14 availability under message loss: complete, the third of the six.
- v1.15 membership controls in the laboratory: complete, the fourth of the
  six.
- v1.16 one probe round for many reads: complete, the fifth of the six.
- v1.17 FIFO client order as an option: complete, the last of the six.
- **Chosen next** (2026-10-24): the eleven backlog candidates, in order, as
  v1.18 to v1.28.
- v1.18 clocks, continued: complete, the first of the eleven.
- v1.19 sessions, continued: complete, the second of the eleven.
- v1.20 availability with client load: complete, the third of the eleven.
- v1.21 membership, continued: complete, the fourth of the eleven.
- v1.22 transfers to an automatic target: complete, the fifth of the eleven.
- v1.23 message sizes and chunked snapshots: complete, the sixth of the
  eleven.
- v1.24 servers in regions, and serializable reads at a near server:
  complete, the seventh of the eleven.
- v1.25 reads that follow what a client has seen: complete, the eighth of
  the eleven.
- v1.26 a time axis in the laboratory: complete, the ninth of the eleven.
- v1.27 disks and lost writes: complete, the tenth of the eleven.
- **v1.28 replayable runs from files: complete**, the last of the eleven, and
  verified on Java 25 (2026-11-17; final revision in
  [verification](verification.md)). No milestone is chosen after it.
- **v1.29 ready to defend: complete** (2026-11-17;
  [ADR-0040](../05-decisions/0040-ready-to-defend.md), gate in
  [verification](verification.md)): no new behaviour; a
  [core study path](../03-java-oop/core-study-path.md), a
  [code map](../02-architecture/code-map.md), the presentation refreshed, and
  this note split.
- **A parallel Rust port** ([ADR-0041](../05-decisions/0041-rust-port.md), in
  `rust/`, chosen 2026-12-14): R1 (the engine), R2 (the network), R3 (the
  Raft core), R4 (replication, client commands, partitions), R5 (PreVote
  and CheckQuorum), R6 (clients on the network), R7 (reads at the leader),
  R8 (leadership transfer), R9 (snapshots and log compaction), R10
  (membership changes), R11 (client features), R12 (session expiry), R13 (lease reads), R14 (one probe round for many reads), R15 (FIFO client order), R16 (sessions continued), R17 (catching up ahead and joint consensus), R18 (transfers to an automatic target), R19 (message sizes and chunked snapshots), R20 (serializable reads), R21 (reads that follow what a client has seen), R22 (disk faults), R23 (the experiment runner: `experiment` and `timeline`), R24 (lab scripts, the headless session, `script`, and plans with lab scripts), and R25 (the laboratory's read model and time axis: `axis` and `axis-check PLAN`), and R26 (charts, build provenance, and evidence manifests: `report` and `axis-check PLAN DIR`, ADR-0042), and R27 (run files: `record`, `replay`, and `replay-check`, ADR-0043), and R28 (`render` and a terminal `lab` without Swing, ADR-0044) done, so every Java command has a Rust counterpart;
  `ordering`, both `flood` demos, `raft`, `replicate`, both `partition`
  placements (also with `prevote=on`), `stale-leader prevote=on
  checkquorum=on`, the three `client` modes, both `stale-read` modes, the
  `handover` variants `transfer`, `lost-target`, `auto`, and `down-auto`,
  `catch-up` with and without `snapshot=8` (also `wide=on snapshot=8 chunk=4
  bandwidth=2` and `snapshot=4 anchor=on`), and the `membership` variants
  `add`, `remove` (also with `leasevote=on`), `remove-leader`, `add-ahead`,
  `replace`, and `replace-joint`, `pipeline 1` and `pipeline 4` (also with `fifo=on`, without and with jitter),
  the `readers` modes `read-index`, `follower`, and `serializable` (also in
  regions and with `batchreads=on`), `read-back serializable seen=on` in
  regions, and
  `sessions stop` and `sessions reregister` (also `reregister retried=on maxsessions=4 expiry=0`), and the four `drift lease` runs
  (rates 100 and 1000, under `drift=300`, and `clock=followers 4000`) match
  their Java fixtures byte for byte, as do the twenty `experiment` and `timeline`
  fixtures whose plans name no lab script, and every committed dataset plan
  without one. `report` and plans with lab scripts are not ported yet. The Java project is unchanged and authoritative.
- **IntelligenceOS reliability engine**
  ([ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md),
  [integration document](../../CHRONOS_STARTUP_INTEGRATION.md)): I1 done
  (2026-12-19), I2 to I6 done (2026-12-20).
  - The whole port was re-verified at `f3f89e2`
    ([parity verification report](../06-experiments/rust-parity-verification.md)).
  - ComputeMesh 1.2.1 and CodeProof 0.34.0 were read from source
    ([ComputeMesh protocol](../02-architecture/computemesh-1.2.1-protocol.md)).
  - Every result is to name its evidence class.
  - I2 ([ADR-0046](../05-decisions/0046-scenario-interface-and-reports.md),
    [journal](../07-journal/2026-12-20-i2-scenario-interface-and-reports.md)):
    `scenario FILE DIR` runs one `chronos-scenario/1` file and writes its run
    file, its trace as JSON lines, a `chronos-invariants/1` report of 19
    invariant families, and an evidence manifest. On 1,244 runs of the
    committed datasets the reports' violation counts equal the datasets'.
  - I3 ([ADR-0047](../05-decisions/0047-computemesh-model.md),
    [EXP-0044](../06-experiments/EXP-0044-computemesh-model.md)): a model of
    ComputeMesh 1.2.1 runs from scenario files with `"model":
    "computemesh-1.2.1"`. In 160 seeded runs no invariant failed. In the model,
    a power loss with `synchronous=NORMAL` loses acknowledged results (H2, H3)
    and a worker process crash leaves orphaned tasks (H4): simulated results
    about a model, not findings about ComputeMesh's code. Since 2026-12-22 one model with
    a rule table covers 1.2.1 and 1.3.0-rc.3 to rc.9
    ([ADR-0063](../05-decisions/0063-one-computemesh-services-model.md),
    [EXP-0066](../06-experiments/EXP-0066-one-model-same-outputs.md)). `computemesh-1.3.0-rc.9+m2`
    adds the service checks s1 to s6 to rc.9's rules
    ([ADR-0064](../05-decisions/0064-computemesh-rc9-service-checks.md), C1 and C2,
    [EXP-0067](../06-experiments/EXP-0067-computemesh-rc9-m2-predictions.md)); no real run has
    tested them on rc.9. [ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md)
    (accepted) plans those runs on the released 1.3.0. Its predictions, under
    `computemesh-1.3.0`, are committed
    ([EXP-0068](../06-experiments/EXP-0068-computemesh-1.3.0-predictions.md)). The harness is a
    draft pull request in ComputeMesh (computemesh#36). Ten runs of each scenario completed on
    Linux and on macOS, with the same verdicts and no discrepancy
    ([EXP-0069](../06-experiments/EXP-0069-computemesh-1.3.0-campaign.md)). They confirm finding C1-1, a stop
    reported as not saved that still takes effect for good. It is reported to ComputeMesh as three failing
    tests (draft computemesh#42), which also fail on 1.4.0. The maintainer fixed it in 1.4.1 (`c5da8ee`). At 1.7.0 the repair holds in 309 of 310 runs
    ([ADR-0078](../05-decisions/0078-computemesh-1.7.0-restart-repair.md), [EXP-0123](../06-experiments/EXP-0123-computemesh-1.7.0-campaign.md)). An [AI review](../06-experiments/ai-review-computemesh-1.7.0.md) found one more way to lose
    such a service: the clean-up of finished jobs deletes it.
  - Campaign files of version 3 say before the runs what nobody can see, and anything else that is missing is a gap
    ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2027-01-02-what-nobody-saw)). Nine of the 15 recorded campaigns had passed
    something over, and no result changes ([EXP-0124](../06-experiments/EXP-0124-what-campaigns-passed-over.md)).
  - Phase 2, one toolkit for several repositories
    ([ADR-0066](../05-decisions/0066-shared-reliability-infrastructure.md), accepted): P1 is done. Every
    invariant check has a test that makes it fail
    ([EXP-0070](../06-experiments/EXP-0070-negative-controls.md)). One check, `i7`, was wrong after a coordinator
    restart and is corrected as `computemesh-1.3.0+m2`
    ([ADR-0067](../05-decisions/0067-i7-across-restarts.md)). P2 is done: Raft and
    ComputeMesh are behind one interface, `rust/src/target/`, and no output changed. P3 is done: `minimize
    passes=2` removes events by component and group
    ([EXP-0071](../06-experiments/EXP-0071-minimize-by-component.md)). P4 is done: `chronos-space/2`
    generates schedules, and its first sample found three of the four known defects
    ([EXP-0072](../06-experiments/EXP-0072-generated-schedules.md)). It showed that `s5` was wrong for a
    run of no length, corrected as `computemesh-1.3.0+m3`
    ([ADR-0068](../05-decisions/0068-s5-counts-the-first-report.md)). P5 is done: `rust/corpus/` holds the
    confirmed findings and `corpus-check` reruns them. P6 is
    done: `campaign` compares all runs of a `chronos-campaign/1` file at once
    ([EXP-0073](../06-experiments/EXP-0073-campaign-file.md)). It is proposed to IntelligenceOS as draft
    [IntelligenceOS#17](https://github.com/Marioiubas/intelligenceos/pull/17), with no consumer yet.
  - Phase 3, campaigns for other repositories: the first is on CodeProof's transparency log
    ([ADR-0069](../05-decisions/0069-codeproof-log-campaign.md), accepted). L1 is done: a model of the log gives what the
    trials by hand gave ([EXP-0074](../06-experiments/EXP-0074-codeproof-log-model.md)). Of L3,
    the generated schedules and 33 predictions are done
    ([EXP-0075](../06-experiments/EXP-0075-codeproof-log-predictions.md)); these are
    simulated results. L2, the harness, is draft [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63). In Linux CI it
    reproduces the trials on real CodeProof processes ([EXP-0076](../06-experiments/EXP-0076-codeproof-log-harness.md)).
    The [campaign file](../../rust/campaigns/codeproof-1.0.0-rc.5-log.json) was committed before any run
    of the campaign. L4, its 330 runs in Linux CI, shows no discrepancy: the predicted failures happen in the real program, and one log was damaged without any
    added delay ([EXP-0077](../06-experiments/EXP-0077-codeproof-log-campaign.md)). L5, the triage, is done
    ([EXP-0078](../06-experiments/EXP-0078-codeproof-log-triage.md)): five causes, two of them proposed as defects and now in the corpus. Two writers that take over
    one dead lock damaged the log in 17 of 1,500 trials without any delay. Which causes are defects is for CodeProof's maintainer. Nobody has reviewed either side
    independently.
  - This branch lands on `main` in parts ([ADR-0072](../05-decisions/0072-landing-the-work-branch.md), proposed). Part 1, the envelope, is a draft pull request and is not merged.
  - Phase 3, the second campaign, on Sandbox, is accepted ([ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md)). S1 is done: a model of Sandbox
    `b5bd38c` gives what the trials by hand showed, and it predicted one more failure, which the real program then showed in 3 of 3 trials
    ([EXP-0079](../06-experiments/EXP-0079-sandbox-authority-model.md)). Trials are not campaign evidence, and nothing of this is published.
    Sandbox's session has repaired five of the six in a local commit, and the repair holds on Linux
    ([EXP-0080](../06-experiments/EXP-0080-sandbox-repair-linux.md)). A second repair, of T5 and T7 to T11, holds on Linux too, but one
    attempt that cannot die at once still delays the end of others ([EXP-0081](../06-experiments/EXP-0081-sandbox-second-repair-linux.md)). A third repair ends that,
    but it can report finished work as timed out ([EXP-0082](../06-experiments/EXP-0082-sandbox-third-repair-linux.md)). A fourth repairs that too,
    and all eighteen faults are gone on Linux ([EXP-0083](../06-experiments/EXP-0083-sandbox-fourth-repair-linux.md)). The repairs are public and merged into Sandbox's `main`, `4ede5de` ([EXP-0084](../06-experiments/EXP-0084-sandbox-draft-pull-request-linux.md)). The model of the merged version
    shows three more faults, T19 to T21, which the real program has too ([EXP-0085](../06-experiments/EXP-0085-sandbox-merged-model.md)). The draft Sandbox pull request 33
    repairs them, and it holds on Linux ([EXP-0086](../06-experiments/EXP-0086-sandbox-fifth-repair-linux.md)). A model of it breaks no promise
    in four million drawn schedules ([EXP-0087](../06-experiments/EXP-0087-sandbox-row-on-model.md)). It is merged. S2, a harness that repeats these faults on the real program, is a draft pull request in Sandbox ([EXP-0088](../06-experiments/EXP-0088-sandbox-authority-harness.md)). S3 is done: 132 predictions for 46 scenarios that nobody has tried, committed before any run ([EXP-0089](../06-experiments/EXP-0089-sandbox-predictions.md)). S4 is done: 1,320 runs of the real program agree with them, and three failures that only the model had shown came true at the older commits ([EXP-0090](../06-experiments/EXP-0090-sandbox-campaign-runs.md)). S5 is done: an independent AI review supports the runs and says that they prove less than was claimed, and the three failures are in the corpus ([EXP-0091](../06-experiments/EXP-0091-sandbox-campaign-triage.md)). A fifth model, of Sandbox's newest `main`, breaks no promise either, and 60 runs of the real program agree with it ([EXP-0092](../06-experiments/EXP-0092-sandbox-once-model.md)). AegisQ still waits: it has nothing to model yet.
  - Phase 3, the third campaign, on NeuralSurgeon, is accepted ([ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md)). NeuralSurgeon repaired the seven faults that were reported, and the repairs hold on Linux ([EXP-0093](../06-experiments/EXP-0093-neuralsurgeon-repair-linux.md)). T10, two optimizers, is repaired too ([EXP-0094](../06-experiments/EXP-0094-neuralsurgeon-two-optimizers-linux.md)). So are two narrower ones, T11 and T12, at `6264cbb` ([EXP-0095](../06-experiments/EXP-0095-neuralsurgeon-leftover-gradients-linux.md)). They are merged. N1 is done: a model of the older commit gives what the trials showed, and one of the merged commit keeps its promises under every kill, pause and full disk tried. An AI review found one more defect, T13: a run that ended early resumes with the wrong learning rate. It and a question, T14, are in the [fourth request](../06-experiments/neuralsurgeon-fourth-request.md) ([EXP-0096](../06-experiments/EXP-0096-neuralsurgeon-run-record-model.md)). T13 is repaired and merged, and T14 for what was reported ([EXP-0097](../06-experiments/EXP-0097-neuralsurgeon-early-end-linux.md)); its two small remains, T15 and T16, are repaired and merged too ([EXP-0098](../06-experiments/EXP-0098-neuralsurgeon-findings-file-linux.md)). A third model describes the repaired commit ([EXP-0099](../06-experiments/EXP-0099-neuralsurgeon-settled-model.md)). It keeps its promises except in two rare cases that the real program has too; they are in the [sixth request](../06-experiments/neuralsurgeon-sixth-request.md), are repaired, and hold on Linux ([EXP-0101](../06-experiments/EXP-0101-neuralsurgeon-last-steps-linux.md)). A fourth model describes that commit and shows one narrow case more, T20 ([EXP-0102](../06-experiments/EXP-0102-neuralsurgeon-kept-model.md)). N2, a harness for the real program, is a draft pull request in NeuralSurgeon; N2 is done: here and in Linux CI all 318 runs agree with the models ([EXP-0100](../06-experiments/EXP-0100-neuralsurgeon-harness.md)). N3 has 163 scenarios that nobody has tried, 222 predictions at two commits, and the campaign files ([EXP-0103](../06-experiments/EXP-0103-neuralsurgeon-predictions.md)). An AI review found ten wrong predictions and a blind spot in the comparison; both are corrected ([AI review](../06-experiments/ai-review-neuralsurgeon-predictions.md)). N4 is done: 2,220 runs of the real program. In 216 of 222 cases they are as predicted, and no check fails at `afa2700`. Four scenarios do not agree ([EXP-0104](../06-experiments/EXP-0104-neuralsurgeon-campaign-runs.md)). N5 is done, and with it the campaign: trials show that the harness or the simulator was wrong each time, an AI review supports the runs and limits what they prove, and seven small failures, all repaired, are in the corpus ([EXP-0105](../06-experiments/EXP-0105-neuralsurgeon-campaign-triage.md)).
    Trials by hand found that a training resumed with a learning-rate scheduler goes on with the old rate, and that a run with missing data can look healthy.
  - Phase 3, the fourth campaign, on Constellation's executor, is accepted ([ADR-0075](../05-decisions/0075-constellation-executor-campaign.md)). K1, the model, K2, the harness, K3, the predictions, and K4, the runs, are done.
    Trials by hand found it strong: no wrong result and no unsafe use of memory in about 47,000 random schedules. They found five small faults, which are in a [repair request](../06-experiments/constellation-repair-request.md) with tests. Constellation repaired them at `90d4f7e`, and the repairs hold on Linux ([EXP-0106](../06-experiments/EXP-0106-constellation-repair-linux.md)). The last small gap, T6, is repaired at `f38e3d1`, which holds too ([EXP-0107](../06-experiments/EXP-0107-constellation-t6-linux.md)). K1 is a model of both commits: it makes the same calls to every device as the real executor in 49,424 random cases, shows T1 to T6 before the repair and none of them after it, and found one small gap that is left, T7, which is not dangerous ([EXP-0108](../06-experiments/EXP-0108-constellation-executor-model.md)). K2 is done: a harness for the real executor is a draft pull request in Constellation, and its 1,720 runs agree with the model at both commits ([EXP-0109](../06-experiments/EXP-0109-constellation-harness.md)). K3 is done: 474 predictions for 246 fault schedules that nobody is known to have tried, committed before any run ([EXP-0110](../06-experiments/EXP-0110-constellation-predictions.md)). K4 is done: all 9,890 runs of the real executor are as predicted, and at the repaired commit only T7 shows ([EXP-0111](../06-experiments/EXP-0111-constellation-campaign-runs.md)). K5 is done, and with it the campaign: an AI review found the data sound and the record too strong, which is corrected; nine small failures are in the regression corpus, and the maintainer's report is ready ([EXP-0112](../06-experiments/EXP-0112-constellation-campaign-triage.md)). T7 is still open.
  - Phase 3, the fifth and last campaign, on how IntelligenceOS decides from its evidence, is accepted ([ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md)). Trials by hand found the ledger strong and ten faults or questions in the decisions. Their repair is merged as `f9a021b` and holds on Linux ([EXP-0113](../06-experiments/EXP-0113-intelligenceos-repair-on-linux.md)). W1 is done: a model of both commits gives the same answers as the real programs in 2,438 comparisons, shows the ten faults before the repair and none of them after it, and found one small gap that is left ([EXP-0114](../06-experiments/EXP-0114-intelligenceos-control-model.md)). W2 is done: a harness for the real program is a draft pull request in IntelligenceOS, and its CI is green. 1,360 runs agree with the model, and 93 of 97 damaged copies of the program are caught ([EXP-0115](../06-experiments/EXP-0115-intelligenceos-control-harness.md)). Corrected models date a record as the program does, and agree with it in 3,796 random runs ([EXP-0116](../06-experiments/EXP-0116-intelligenceos-record-times.md)). W3 is done: 617 new scenarios and 1,204 predictions are fixed before any run. An AI review stopped a first version, of which a quarter would have been wrong, and the model and the harness were corrected ([EXP-0117](../06-experiments/EXP-0117-intelligenceos-control-predictions.md)). W4 is done: 12,040 runs of the real program, and 616 of 617 scenarios decide as predicted at both commits. In one the model is wrong about the control API. No check found a new fault of IntelligenceOS ([EXP-0118](../06-experiments/EXP-0118-intelligenceos-control-runs.md)). W5 is done, and the campaign with it: an AI review supports the runs and found a second small gap, a corrected model is right about 36 new schedules, eleven examples are in the corpus, and the owner has a [report](../06-experiments/intelligenceos-campaign-report.md) to paste ([EXP-0119](../06-experiments/EXP-0119-intelligenceos-campaign-triage.md)). With it the five campaigns of Phase 3 are finished.
  - CodeProof's log after its repair ([ADR-0077](../05-decisions/0077-codeproof-log-repaired.md)): the four repairs hold at 1.0.0-rc.14 in 819 of 820 runs of the real program, and one run could not be judged
    ([EXP-0121](../06-experiments/EXP-0121-codeproof-log-repaired-campaign.md)). An [AI review](../06-experiments/ai-review-codeproof-log-repaired.md) supports this and found one promise that the program does not keep: a killed
    writer's lock stops others on the same host when `HOSTNAME` differs. It is reported, not repaired. The corpus has 38 entries.
  - I4 ([ADR-0048](../05-decisions/0048-codeproof-acceptance-reports.md),
    [EXP-0045](../06-experiments/EXP-0045-codeproof-acceptance.md)): `accept`
    turns verified scenario bundles into CodeProof acceptance reports `1.0.0`,
    unsealed and `observed`. `contract` saves a counterexample with a CodeProof
    policy, and `contract-check` reruns it. CodeProof 0.34.0, built locally,
    loaded the reports as `unverified`, and its gate agreed with
    `contract-check` on six contracts.
  - I5 ([ADR-0049](../05-decisions/0049-fault-exploration-and-minimization.md),
    [EXP-0046](../06-experiments/EXP-0046-fault-benchmarks.md)): `explore`
    runs every point of a `chronos-space/1` file (axes over a base scenario,
    a seed range, a target) and `minimize` shrinks a failing scenario with
    fixed passes, keeping its seed. A suite of five spaces (570 runs) is
    committed with its results in `rust/benchmarks/`, and a test reproduces
    them. Every positive cell found its target and no control cell did:
    simulated results over finite seeds, not proofs or measurements.
  - I6 ([ADR-0050](../05-decisions/0050-reliability-studio-and-envelopes.md),
    [EXP-0047](../06-experiments/EXP-0047-intelligenceos-envelopes.md),
    [specification](../../RELIABILITY_STUDIO_SPEC.md)): IntelligenceOS was
    inspected read-only at `cc06e28`. `envelope` writes its evidence envelopes
    v1 from verified bundles (source `chronos`, subjects
    `simulation:MODEL/NAME`); a real `intelos` built locally ingested 12 of
    them with the statuses Chronos chose, and gates and staleness behaved as
    intended. The Reliability Studio specification proposes the Rehearsal
    views over those records and the bundles' files; no Studio code was
    written. A simulation that fails by design makes a workspace's posture
    FAIL, an open question for IntelligenceOS.
  - The milestones of ADR-0045 are done. The owner answered the open
    questions ([ADR-0051](../05-decisions/0051-shared-simulation-evidence-contract.md)).
    The envelope's canonical definition is IntelligenceOS's shared contract
    `chronos.simulation-evidence/1`, pinned by digest. A posture correction,
    which puts simulations in their own group and makes the workspace verdict
    operational-only, is a draft IntelligenceOS pull request, not merged.
    Chronos's code is unchanged.

Application, tests, build/package utility, architecture check, and vault checker use
only the standard JDK.

| Area | Current implementation | Observed verification (Temurin 25.0.4.1+1) |
|---|---|---|
| Scheduler | `(time, sequence)` order, bounded drain, `Throwable` freeze, `runUntil(horizon)` | Tests pass at `6e9483a` |
| Randomness | Project-owned `SplitMix64`; keyed streams per link and per node | Published vectors reproduced |
| Network | Topology, messages, seeded jitter/loss, named timers, `draw`, typed `Observation`s; crash, **recovery**, **partitions** (delivery-time rule), **client input**; **a clock per node** (a rate per thousand of true time, timers in the node's own ticks) and the `ClockChanged` fault (ADR-0024); **seeded drift**: `NetworkConditions.maxDriftPerMille` and `driftClocks`, one rate per named clock drawn before the start from its own stream, traced at t=0 (ADR-0029); **message sizes and a bandwidth**: `MessageBody.payload()` (records, 0 by default) and an opt-in `NetworkConditions.bandwidth` that delays a message by `floor(records / bandwidth)` ticks, with no draws and no queue (ADR-0034); **servers in regions**: `Mesh` (one latency within a region, another between two, the same both ways; nodes after the named ones placed with the first ones in turn; without regions exactly `Topology.fullMesh`; ADR-0035); **a disk stream per node** (`NodeContext.drawDisk`, SplitMix64 domain 4, created at a node's first draw and counted in the footer's draws; ADR-0038); trace schema 4 | Facility, fault, seeded, and clock tests passed |
| Raft | `RaftNode` (Figure 2, and chapter 4's single-server changes and joint consensus): elections, heartbeats, replication with consistency check and conflict-only truncation, current-term commit with a no-op, ordered apply, recovery, command rejection; client requests with per-client sessions (ADR-0016) and `RaftClient` (three retry modes); **read-only queries, `LOCAL` or ReadIndex with an echoed probe round** (ADR-0018), and clients that mix reads and writes; opt-in PreVote (`RaftConfig.preVote`: a pre-candidate role, the voter's lease rule; ADR-0012); **opt-in CheckQuorum** (`RaftConfig.checkQuorum`: a `quorum` timer every `electionTimeoutMin`, step-down in the same term; ADR-0013); `RaftCluster` wiring; `RaftInvariants` trace and final-log monitors, including "a pre-candidate keeps its term", "a node leads a term at most once", "a request runs at most once per incarnation", **"a read's value matches the log; a ReadIndex read is never stale"** (`Reads`), "a transferring leader appends nothing" (ADR-0019), and **the snapshot rules: taken at the applied index, the term of the applied entry, apply order and exactly-once across a snapshot, final logs with offsets** (ADR-0020); leadership transfer: `TransferLeadership` input, refusals with the target as hint, `TimeoutNow` once the target is caught up, the target's election without a pre-vote, abort after the minimum timeout; `Transfers` decides each transfer's outcome; **since v1.22, a target the leader chooses** (ADR-0033): `AutoTransfer`, the most caught-up member it heard from (an `AppendReply` or, since v1.23, a `SnapshotReply` of its term) within the minimum election timeout, ties to the first after it, chosen once and then a named transfer; `AutoTransferRejected` (`NOT_LEADER`, `BUSY`, `NO_TARGET`); the monitor's rule that a transfer goes to another member of the leader's latest membership; **opt-in snapshots** (`RaftConfig.snapshotThreshold`): a durable key-value `Snapshot` with the sessions, absolute indexes over an offset log, `InstallSnapshot` for a peer that needs compacted entries, recovery from the snapshot; **membership changes** (ADR-0021): `AddServer` and `RemoveServer` inputs, a configuration entry used as soon as it is stored, majorities over members only, a learner caught up in rounds, the entry appended after a commit in the leader's term, a leader removing itself, spares (`RaftCluster.withSpares`), the opt-in vote lease (`RaftConfig.voteLease`) with a transfer flag on `RequestVote`, snapshots that keep the configuration, and the monitor over each node's membership; **client features** (ADR-0022): a `ClientPolicy`, a window of operations in flight with a retry timer per slot, an acknowledged floor in `RequestId` and in each server's `Sessions` (kept in snapshots), follower reads through `ReadIndex` and `ReadIndexReply` (one request at a time, batching, the `readindex` timer), and the monitor's linearizability check over follower reads; **session expiry** (ADR-0023): `RegisterClient` and `RegisterReply`, sessions numbered by their registration's index, entries stamped with the leader's tick when `RaftConfig.sessionTimeout` is above 0, expiry just before each entry applies (`SessionExpired`), the expired answer, a client `SessionPolicy` (keep-alives, stop or register again), snapshots that keep registered sessions, and the monitor's session checks; **lease reads** (ADR-0024): an opt-in `RaftConfig.leaseBound` that needs the vote lease or PreVote, a lease from the start of the latest round a majority echoed for `electionTimeoutMin × 1000 / bound` of the leader's ticks, `ReadMode.LEASE` answered at once under the lease or else by ReadIndex, the lease given up on a transfer, and entries stamped with the later of the leader's reading and the previous entry's time; since v1.18, with a lease bound, every server refuses a `RequestVote` while it hears from a leader and a server that recovers counts its restart as contact (ADR-0024, corrected), and `RaftCluster` drifts its servers' clocks, never its clients' (ADR-0029); **read batching** (ADR-0027): an opt-in `RaftConfig.batchReads`, one probe round outstanding at a leader, the reads it serves meanwhile (its own queries and followers' requests) waiting for the next round, the read index fixed when a read is served, and the outstanding round judged again against the membership before a read waits; **FIFO client order** (ADR-0028): an opt-in `ClientPolicy.fifo` for exactly-once clients, `after` in `ClientRequest` and `RequestId` (`identity()` and `predecessor()`), a leader that holds a write until it has the write it names, in its log or its state machine (`RequestHeld`), appends the held writes behind it with one broadcast, and refuses them on a step-down or a transfer, a client that completes a write only on a success of its current session, and the monitor's FIFO check per incarnation; **sessions, continued** (ADR-0030): a registered session keeps its registration's number and its latest index, a registration copy opens nothing while its session is open, `SessionPolicy.retried` (one number per registration, retried keep-alives that hold the floor through refusals), the opt-in `RaftConfig.maxSessions` that evicts the least recently used session, `RaftNode.peakSessions`, and the monitor's registration and eviction rules; **joint consensus as an opt-in input** (ADR-0032): `JointChange`, C_old,new with a majority of each half for every decision (votes, pre-votes, commitment, CheckQuorum, ReadIndex confirmations, the lease), then C_new, any leader leaving a committed joint configuration, every change and transfer refused while joint or while the leader's own configuration entry is uncommitted, and the monitor's joint transitions; **a catch-up ahead of a change** (`CatchUp`): a learner with no rounds and no deadline, kept by a later addition, forgotten with the leadership; **since v1.23** (ADR-0034): messages sized in records (`AppendEntries` its entries, `InstallSnapshot` its snapshot's keys, clients, and registered sessions), **opt-in chunks** (`RaftConfig.snapshotChunk`: one chunk in flight per peer, resumed from the follower's `SnapshotReply`, a started transfer keeping its snapshot, the follower's part in memory and lost in a crash, a chunk's answer of the leader's term counted as hearing for CheckQuorum and the automatic transfer, and as a learner's catch-up progress past its high-water mark), **an opt-in anchor** (`RaftConfig.snapshotAnchor`: an `AppendEntries` anchored at the snapshot instead of the snapshot for a follower already sent its last entry in this term, with no refusal since, heard from within the minimum election timeout), and **the monitor's final-state check** (servers that applied through the same index hold the same state machine); **since v1.24, serializable reads** (ADR-0035): `ReadMode.SERIALIZABLE`, answered at once by any server in any role from its own state machine with the index it applied and its hint, possibly stale, exempt from the linearizability check (`ReadMode.linearizable()`), sent home first by the client (`ReadMode.readsAtHome()`, `ClientPolicy.readingAt(server, mode)`); **since v1.25, reads that follow what a client has seen** (ADR-0036): an opt-in `ClientPolicy.seen`, a client that keeps the highest index any answer gave it and sends it as `seen` on every query, write, and keep-alive (`ClientQuery.seen`, `ClientRequest.seen`, kept in `RequestId.seen`), a success to a request that carried it naming its entry's index (`ClientReply.index`), a serializable read held at a server that has applied less until it has, a local or lease read below it served by ReadIndex (`QueryHeld`), and the monitor's rule for tracking clients (no read below an own write acknowledged, or an answer heard, before the query was sent; `Reads.Before`); **since v1.27, an opt-in disk** (ADR-0038): `RaftConfig.diskDelay`, `persistLater`, and `tornWrites`; a package-private `Disk` that records each change to the term and vote, the log, a truncation, or a snapshot as a write, durable at a `sync` timer `diskDelay` of the server's ticks after its first unsynced write, checked at every sync against the state in memory; a crash that loses the unsynced writes or keeps a prefix drawn from the disk stream (`DiskRestored`); persisting first, a `Gate` context that holds every send while writes are unsynced, a leader that counts itself only for entries its disk holds (§10.2.1), and a candidate that counts its own vote only once synced (chapter 8, p. 113); answering early, a halt (`Halted`) at two named checks only, every other failure failing the run; `RaftCluster` reporting a crashed server's log and snapshot index as its disk holds them; and the monitor checking a restored server from its disk's term and vote, with a halt a violation | Scripted-peer, cluster, scenario, and monitor tests passed ([EXP-0009](../06-experiments/EXP-0009-raft-replication.md); membership: [EXP-0025](../06-experiments/EXP-0025-membership-changes.md); client features: [EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md); session expiry: [EXP-0027](../06-experiments/EXP-0027-session-expiry.md); lease reads: [EXP-0028](../06-experiments/EXP-0028-lease-reads.md); read batching: [EXP-0031](../06-experiments/EXP-0031-one-round-for-many-reads.md); FIFO order: [EXP-0032](../06-experiments/EXP-0032-fifo-client-order.md); PreVote: [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md), [EXP-0014](../06-experiments/EXP-0014-prevote-loss.md); CheckQuorum: [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md), [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md)) |
| Laboratory (v0.5) | `visualization`: `LabSession` (controls at the current tick, recorded), `LabScript` (`chronos-lab/1`, with `transfer NODE TARGET` since v1.8 (**`transfer NODE auto`** since v1.22) and a `snapshot=N` header field since v1.9, `leasevote=on` since v1.10, `clients=N reads=MODE window=W` since v1.11, `expiry=T` since v1.12, `lease=B` and `clock NODE RATE` since v1.13, `spares=N` and `add NODE SERVER`, `remove NODE SERVER` since v1.15, **`fifo=on`** since v1.17, **`drift=D`** since v1.18, **`maxsessions=N`** since v1.19, with clients and a timeout, **`bandwidth=B`, `chunk=C`, and `anchor=on`** since v1.23, **`regions=LETTERS far=TICKS`** and `reads=serializable` since v1.24, **`seen=on`** since v1.25, with clients, **`disk=D persist=later torn=on`** since v1.27, the last two only with a disk), `ClusterView` read model (absolute indexes and the snapshot index; a `ClientView` per client, with its session; each node's clock and a leader's lease; **each server's membership, the committed one, and which servers are outside the membership that counts**); `ui`: Swing window that owns its components (Transfer here since v1.8; a snapshot row in the inspector since v1.9; clients as squares under the ring, and their operations in the inspector, since v1.11; a session row, and "session expired" under a client that stopped, since v1.12; clock and lease rows and a Set clock control since v1.13; **Add to cluster and Remove from cluster, a members row, and a dashed ring for a server outside the membership** since v1.15; **Transfer (auto) in the inspector, below them,** since v1.22; **a time axis under the canvas with a readout and zoom, a click on it moving the run to a tick and keeping the run left as a recording ahead** since v1.26, with **`DISK` marks for a restore and a halt** since v1.27), controller without Swing (`goTo`, `axis()`, `aheadTo()` since v1.26); `LabSession.follow` and `TimeAxis` since v1.26 | Parity, script, read-model, controller, and headless Swing tests; real window under Xvfb ([EXP-0010](../06-experiments/EXP-0010-laboratory.md)) |
| Experiments (v1.0, v1.3, v1.4, v1.6) | `experiment`: `ExperimentPlan` (`chronos-experiment/1`, optional `series` and `cluster` lines, a cluster's optional latency, snapshot threshold, **session timeout**, **bound on open sessions**, since v1.23 **bandwidth** and **snapshot chunk**, since v1.24 **regions and the latency between two**, and since v1.27 **a disk, its rule, and its tears**), `Scenario` (own cluster, minimum size), `ClusterShape`, 14 run `Metric`s computed from the trace plus optional client, read, transfer, snapshot, membership, session and load, expiry, lease, rounds, **fifo**, **clocks**, **retention**, **sizes**, **places** (`far_messages`, `first_leader`, v1.24), **seen** (`missed_own_writes`, `backward_reads`, `held_reads`, v1.25), and **disk** (`syncs`, `writes_lost`, `double_votes`, `split_terms`, `lost_commits`, `halts`, v1.27) groups (`metrics` lines; a plan keeps the set it measures; `lease_overlaps`, `clock_spread`, and `first_leader_rank` since v1.18; the five retention metrics since v1.19), conditions lines with an optional **`drift=D`** (all or none; a `drift` column after `loss`, ADR-0029), `Timeline` (6 `Series` at every tick, among them **`confirmed`**, which replays deliveries, and since v1.20 **`committing`**, which replays the available leader's applies of client commands of its own term; since v1.27 a tick with two available leaders after a lost write has none, election safety being left to the monitor; 6 `TimeMetric`s, **`unconfirmed_ticks`** only in plans with `series confirmed`, **`stalled_ticks`** and **`longest_stall`** only in plans with `series committing`), `ExperimentRunner` (one execution, three tables, cluster columns only when clusters vary), `ResultTable` (CSV, summaries, `rowsWhere`); `chart`: `BarChart`, `LineChart`; `app`: scenario catalog (demos on any size they make sense on, and `script:PATH`), provenance from the JAR manifest | Plan, shape, metric, timeline, runner, table, chart, and command tests; smoke fixtures (run and timeline tables), a cluster fixture, a latency fixture, **a confirmed timeline fixture**, and **a committing timeline fixture**; probes ([EXP-0012](../06-experiments/EXP-0012-experiment-runner.md); v1.3, v1.4, and v1.6 in [verification](verification.md)) |
| Demos and commands | `flood`, `raft`, `replicate`, `partition minority-leader\|majority-leader`, `stale-leader`, `client at-most-once\|at-least-once\|exactly-once`, `stale-read local\|read-index`, `handover transfer\|crash\|lost-target\|auto\|down-target\|down-auto`, `catch-up [wide=on]`, `membership add\|remove\|remove-leader\|add-ahead\|replace\|replace-joint`, `pipeline WINDOW [fifo=on]`, `readers read-index\|follower\|serializable`, **`read-back read-index\|follower\|serializable [seen=on]`**, `sessions stop\|reregister [retried=on] [maxsessions=N]`, **`drift lease\|read-index RATE [clock=leader\|followers]`**, since v1.27 **`power-loss writes\|election`**, `ordering`; `lab` (with `clients=N reads=MODE window=W`, `expiry=T`, `lease=B`, `spares=N`, **`fifo=on`**, **`seen=on`**, and **`maxsessions=N`** with clients and `expiry=T`), `script FILE`, `render FILE PNG`, since v1.26 **`axis FILE`** and **`axis-check PLAN [DIR]`**, since v1.28 **`record SCRIPT FILE.run`**, **`record PLAN DIR [scenario=NAME] [seed=N]`**, **`replay FILE.run\|DIR`**, **`replay-check PLAN [DIR]`**, and the lab's **`out=FILE`** and **`lab FILE.run`**; `experiment PLAN`, `timeline PLAN`, `report PLAN DIR`; `prevote=on\|off`, `checkquorum=on\|off`, `snapshot=ENTRIES`, `leasevote=on\|off`, `expiry=TICKS`, `lease=BOUND`, **`batchreads=on\|off`**, since v1.18 **`drift=PER_MILLE`**, since v1.23 **`bandwidth=RECORDS`**, **`chunk=RECORDS`**, and **`anchor=on\|off`**, since v1.24 **`regions=LETTERS far=TICKS`**, and since v1.27 **`disk=TICKS`**, **`persist=first\|later`**, and **`torn=on\|off`** for the Raft demos and `lab` | Eighty-one packaged runs (ten demos, one with PreVote, one with PreVote and CheckQuorum; the smoke experiment's run and timeline tables; a cluster plan's run table; the `client` demo in three modes; a client plan's run table; a latency plan's run table; the `stale-read` demo in two modes; a reads plan's run table; the `handover` demo's `transfer` and `lost-target`; a transfers plan's run table; the `catch-up` demo with and without snapshots; a snapshots plan's run table; the `membership` demo's three variants, and `remove` with the vote lease; a membership plan's run table; a lab script with clients; the `pipeline` demo with windows 1 and 4; the `readers` demo in both modes; a clients plan's run table; the `sessions` demo in both variants; an expiry plan's run table; the `drift` demo's lease reads at rates 1000 and 100; a lease plan's run table; a confirmed plan's timeline table; a lab script with a spare added and a member removed; **the `readers` demo in both modes with `batchreads=on`; a rounds plan's run table; **the `pipeline` demo with FIFO order at window 4, without jitter and at seed 1 with jitter 2; a FIFO plan's run table**; **the `drift` demo with the followers at 4000, and at rate 1000 under drift 300; a clocks plan's run table**; **the `sessions` demo with retried clients under a bound of four; a retention plan's run table**; **a committing plan's timeline table**; **the `membership` demo's `add-ahead`, `replace`, and `replace-joint`; a joint plan's run table**; **the `handover` demo's `auto` and `down-auto`; an automatic-transfers plan's run table; a lab script with automatic transfers under the vote lease**; **the `catch-up` demo with `snapshot=4 anchor=on`, and `wide=on snapshot=8 chunk=4 bandwidth=2`; a sizes plan's run table**; **the `readers` demo's `serializable` mode, `follower` on servers in regions `abbaa` with far 8, and a regions plan's run table**; **the `read-back` demo's `serializable` mode with `seen=on` on `abbaa` at far 8, and a seen plan's run table**; **the time axis of four lab scripts, and an axis-check table**; **the `power-loss` demo's `writes` persisting first and answering early, its `election` answering early at seed 1, and a disk plan's run table**; **the replays of a lab run's file and of a demo run's digest file**) matched fixtures twice; since v1.28 `replay` exits 1 on a resealed file whose control was changed and 2 on a file with a changed byte |
| Experiment records | [EXP-0002](../06-experiments/EXP-0002-majority-partition.md) (80-run partition sweep); [EXP-0011](../06-experiments/EXP-0011-loss-and-elections.md) (150 runs, loss 0–300‰); [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md) and [EXP-0014](../06-experiments/EXP-0014-prevote-loss.md) (PreVote before and after, 160 and 300 runs); [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md) and [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md) (CheckQuorum, 240 and 600 runs); [EXP-0017](../06-experiments/EXP-0017-stale-leader-time.md) and [EXP-0018](../06-experiments/EXP-0018-availability-under-loss.md) (time series, 160 and 600 runs, with timeline and series tables); [EXP-0019](../06-experiments/EXP-0019-timing-and-size.md) (five clusters, 1800 runs); [EXP-0020](../06-experiments/EXP-0020-client-retries.md) (client retries, 480 runs); [EXP-0021](../06-experiments/EXP-0021-window-and-ratios.md) (the window against the ratios, two plans, 2000 runs); [EXP-0022](../06-experiments/EXP-0022-stale-reads.md) (stale reads and ReadIndex, 960 runs); [EXP-0023](../06-experiments/EXP-0023-leadership-transfer.md) (leadership transfer before maintenance, two plans, 3600 runs); [EXP-0024](../06-experiments/EXP-0024-snapshots-catch-up.md) (snapshots for a server that recovers far behind, 1500 runs); [EXP-0025](../06-experiments/EXP-0025-membership-changes.md) (a removed server left running, and adding over distance, two plans, 3200 runs); [EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md) (writes in flight and follower reads, two plans, 1800 runs); [EXP-0027](../06-experiments/EXP-0027-session-expiry.md) (session expiry with a client cut off, 1800 runs); [EXP-0028](../06-experiments/EXP-0028-lease-reads.md) (lease reads against ReadIndex as a cut-off leader's clock slows, 3000 runs); [EXP-0029](../06-experiments/EXP-0029-confirmed-under-loss.md) (a confirmed leader under loss, 2000 runs, with timeline and series tables); [EXP-0030](../06-experiments/EXP-0030-lab-membership-replay.md) (membership changes recorded in the laboratory, replayed on other seeds, 600 runs); [EXP-0031](../06-experiments/EXP-0031-one-round-for-many-reads.md) (one probe round for many reads, 1200 runs); [EXP-0032](../06-experiments/EXP-0032-fifo-client-order.md) (FIFO client order, 2400 runs); [EXP-0033](../06-experiments/EXP-0033-clocks-continued.md) (clocks continued, 4800 runs); [EXP-0034](../06-experiments/EXP-0034-sessions-continued.md) (sessions continued, 10 800 runs; RB3 not supported); [EXP-0035](../06-experiments/EXP-0035-commands-that-commit.md) (commands that commit, 6000 runs); [EXP-0036](../06-experiments/EXP-0036-catch-up-ahead-and-joint-consensus.md) (catch-up ahead and joint consensus, 5200 runs; H9 not supported); [EXP-0037](../06-experiments/EXP-0037-automatic-transfer-target.md) (transfers to a target the leader chooses, 9600 runs); [EXP-0038](../06-experiments/EXP-0038-message-sizes-and-chunked-snapshots.md) (message sizes, chunks, and the anchor, 6000 runs); [EXP-0039](../06-experiments/EXP-0039-servers-in-regions.md) (servers in regions and serializable reads, 6000 runs); [EXP-0040](../06-experiments/EXP-0040-reads-that-follow-what-a-client-has-seen.md) (reads that follow what a client has seen, 9900 runs); [EXP-0041](../06-experiments/EXP-0041-time-axis.md) (the time axis against the view, and the way back, 2800 runs); [EXP-0042](../06-experiments/EXP-0042-disks-and-lost-writes.md) (disks: the rule, lost writes, and the cost, 9000 runs); [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md) (every committed plan's runs replayed from files, 98 730 runs) | Committed datasets under `docs/06-experiments/data/` regenerate byte for byte; 0 violations in every row (each control arm repeats an earlier dataset row for row) |
| Tests | Explicit runner, 788 registered cases | 788 passed, 0 failed; v1.28, v1.27, v1.26, v1.25, v1.24, v1.23, v1.22, v1.21, v1.20, v1.19, v1.18, v1.17, v1.16, v1.15, v1.14, v1.13, v1.12, v1.11, v1.10, v1.9, v1.8, v1.7, v1.6, v1.5, v1.4, v1.3, v1.2, and v1.1 probes in [verification](verification.md); v1.0 probe in [EXP-0012](../06-experiments/EXP-0012-experiment-runner.md); v0.5: 48/48 ([EXP-0010](../06-experiments/EXP-0010-laboratory.md)); v0.4: 127/127 ([EXP-0009](../06-experiments/EXP-0009-raft-replication.md)) |
| Build tooling | `verify` = build, test, `check-architecture`, docs, packaged-run fixtures; the JAR manifest records the commit and a source digest; `tools/LabWalkthrough.java` for a real display | `verify` exit 0 (see [verification](verification.md)) |
| Architecture rules | Deterministic rules for `core`/`simulation`/`network`/`consensus`/`experiment`/`visualization`; AWT rules for `ui` and `chart` | 111 deterministic and 13 AWT sources passed; injected violations rejected |
| GitHub | [Marioiubas/chronos](https://github.com/Marioiubas/chronos), private | Work branch `claude/blissful-gates-63nq3i`, pushed under the user's standing authorization |
| Hosted CI | Foundation CI (Temurin 25) | Not running: account Actions spending-limit/payment block |
| Presentation | Draft deck outline with speaker notes, figure commands, live-demo plan, rehearsal checklist, defense questions | Figures regenerated; live-demo steps replayed through `LabController`. Not rehearsed by the student |
| Run files (v1.28) | `network.Control` and `SimulatedNetwork.controls()` (the driver's calls in order), `StreamDraws`; `consensus.ClusterSetup` (`RaftCluster.setup()`, `of`); `app.RunFile` (`chronos-run/1`, strict reading, replay by re-execution) and `RunCommands` (`record`, `replay`, `replay-check`); the laboratory's `lab FILE.run`, `out=FILE`, and Save run ([ADR-0039](../05-decisions/0039-replayable-runs-from-files.md)) | Tests and four fixtures in `verify`, with the exit status of a mismatching and a refused file; walkthroughs under Xvfb; [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md) (every run of every committed plan replayed from its file, 98 730 runs) |
| Future | None chosen: v1.28 is the last of the eleven milestones chosen after v1.17 (see the [backlog](../99-claude/backlog.md) and the [roadmap](roadmap.md)) | — |

## What each milestone does

Each milestone's design, what it added, and how it was verified, from v1.28
back to v0.4, is in the [milestone history](milestone-history.md), moved there
unchanged in v1.29 ([ADR-0040](../05-decisions/0040-ready-to-defend.md)).

## Not claimed

- The laboratory has been run on a virtual display (Xvfb) only, not yet on a
  physical desktop. Since v1.26 it has a graphical time axis (ADR-0037): each
  server's status and term at the end of every tick, the partitions, the
  actions, and marks for a closed list of notes, read from the trace. It shows
  the run that was executed, not runs that could have been; marks say what was
  noted, not why; a client's lane shows only marks; one pixel column shows one
  status (zoom in to see every tick); messages, commit indexes, and
  configurations are not drawn. A click back re-executes from tick 0, so its
  cost grows with the tick clicked, and the event budget of one advance can
  refuse a very long one; the recording ahead lives in the window only and is
  not saved. That the axis agrees with the view at every tick held on the
  held-out seeds (EXP-0041, 2800 runs), which is evidence, not proof.
- PreVote and CheckQuorum are opt-in and off by default, so the demos still show
  the disruptive rejoin and the stale leader unless switched on.
- CheckQuorum bounds a cut-off leader's losses but does not end them: commands
  it accepts in its first 20 to 30 ticks are still lost.
- The vote lease on real votes (§4.2.3) is opt-in and off by default too.
- An automatic transfer's target is chosen from the log and recent replies
  only: a server that fails within an election timeout of the request can be
  chosen, and the transfer then aborts; in a leadership's first round trip
  the choice is by position alone.
- Joint changes and catch-ups ahead are inputs only, with no laboratory
  control; a catch-up ahead lives as long as its leader's leadership; a joint
  change cannot be abandoned once C_old,new is appended; and the laboratory's
  controls hand a change to the server leading at that tick and record it, so
  a script replayed on another seed applies it only where that server leads
  (EXP-0030).
- Follower reads ask the leader for a read index, so on servers in regions
  (ADR-0035) they are never faster than the same reads at a stable leader: with
  two latency levels the trip from the reader to the leader is never longer
  than the trip through the reader's server. Serializable reads, answered by
  the reader's home from its own state, are faster and may be stale; they are
  neither linearizable nor monotonic (a client that retries at another server
  may see an older state), unless the client tracks what it has seen (v1.25). Latency has two levels, symmetric and fixed for the
  run; timing is stated, not enforced (a far leader's round can reach the
  follower's give-up time or a lease's length, and a cluster split evenly
  across two regions needs a far vote for every election). The leader runs one
  probe round per read-index request or query, unless `batchreads=on`, which
  keeps one round outstanding (ADR-0027).
- Lease reads are opt-in and safe only while no clock drifts beyond the bound;
  the demo breaks the bound on purpose with one slow leader at a fixed tick.
  Every server's clock may drift (a rate drawn once per run); clients' clocks
  stay exact; rates do not wander; a lease counts from its round's start.
- A client's writes in flight have no FIFO order unless the client asks for
  it (`fifo=on`), which holds a write until the one before it reaches the
  leader's log. Even then reads are not ordered with writes (unless the client
  tracks what it has seen, v1.25), a lost write
  holds the writes behind it until it is retried, and across a session expiry
  a write that ran in the old session may run again after later ones. The
  pipeline demo changes leader only under loss; FIFO order across crashes,
  partitions, and expiry is checked by property tests, not measured.
- Sessions expire only by the log's time, stamped by leaders whose clocks may
  drift since v1.13; the stamps never run backwards. Time moves only when entries are appended,
  so an idle cluster expires nothing. Keep-alives are retried and
  registrations keep their number only with `retried=on`; a registration can
  open a second session once its first is gone, and a late copy can open one
  its client never uses; the optional bound evicts by recency, can evict a
  live client, and gives no progress guarantee to clients that register
  again; implicit sessions are unbounded; drift ages sessions at the leader's
  rate.
- Message sizes are records, not bytes, and a header costs nothing. The
  bandwidth is one rate for every link, rounded down per message (two
  one-record messages cost nothing where one two-record message costs a tick),
  and links do not queue, so a large message never delays a heartbeat sent
  after it; messages without records never wait. The only gap a bandwidth opens
  is before the first large message to a live follower (with CheckQuorum, the
  leader's side of that gap too). One chunk is in flight per peer, a partial
  snapshot is lost in a crash, a new leader restarts a transfer from record 0,
  and a transfer can lose the race against compaction (a small threshold, a
  large state, a low bandwidth). The anchor uses only the leader's view and
  costs a refusal when it is wrong. A member receiving chunks counts as heard
  from for an automatic transfer. The final-state check compares end states
  only (ADR-0034's limits).
- Reads that follow what a client has seen (`seen=on`, v1.25) are a guarantee
  per client and only for what that client heard: a tracking client's read can
  still miss another client's acknowledged write, and a write of its own still
  in flight (with FIFO order it follows every write issued before an
  acknowledged one). There is no causal order across clients (no client hands
  another what it has seen), and nothing survives a client crash, since
  clients do not recover. The guarantee is about indexes, not values: an
  earlier write of the same client that runs again later (an at-least-once
  retry, or a write re-run after a session expiry) can overwrite a later one,
  and a tracked read then shows the earlier value, correctly by the rule. A read
  below what its client has seen waits at the server with no server timer, one
  entry per attempt, until the server applies that far or crashes; at a server
  that never will (a spare, a removed server, one cut off for good) it stays for
  the whole run, and the client's own timeout sends the read on. The inspector
  does not show a client's index.
- Without `disk=`, durable writes are modeled as instantaneous and atomic.
  With a disk (v1.27, ADR-0038) a sync takes the same time whatever it
  carries and covers every write made before it completes; a crash and a sync
  due at one tick run in the order they were scheduled; torn writes tear
  between records, never inside one, and keep a prefix in the order written
  (no reordering disk); only crashes lose writes, a server that loses data it
  had synced is modeled only as answering early, within one delay, and no
  server knows it lost anything or recovers specially (no new identity, no
  abstaining from votes, no recovery from replicas); corruption and latent
  sector errors are not modeled. Persisting first holds every message,
  heartbeats included, so a disk delay near the election timeout costs
  elections (at `disk=8` the demos' timing breaks §3.9's requirement on
  purpose); timing is stated, not enforced. After the first lost write the
  timeline leaves election safety to the monitor for the rest of the run.
  Answering early, the monitor sees a vote granted twice only through what
  follows from it. A halted server stays up and ignores everything; the
  laboratory shows it as the follower it last noted. While a server is down,
  the report and the laboratory show its log in memory, writes its recovery
  will drop included. On the held-out seeds, persisting first kept every power
  loss safe in 4 200 runs (EXP-0042), which is evidence, not proof; its cost
  bound failed in one seed (group commit).
- Run files (v1.28, ADR-0039) replay a run on the build that wrote it; on
  another build a match or a mismatch is reported, not promised. They cover
  runs of a `RaftCluster` built without given logs (not `flood`, `ordering`,
  or a network driven alone) that did not stop early. The file's SHA-256 is not
  a signature: a resealed edit is refused only where it breaks the written form
  or changes the replay. A replay compares the trace (every line, through its
  SHA-256) and the file's end, events, and draws, not the nodes' state beyond
  what the trace shows; notes are compared as text. The network keeps the whole
  trace in memory while a run lasts, so a very long run is bounded by memory;
  a full file is about 100 bytes a trace line (about 53 MB for 100 000 ticks at
  the development rate), a digest file about a kilobyte. The laboratory opens
  only its own runs. Every run behind every committed dataset replayed from its
  file on the build that wrote it (EXP-0043, 98 730 runs).
- Leader election and convergence are liveness observations under the stated
  timing; finite seeded runs are evidence, not proofs.
- Experiment metrics are in ticks and counts, not performance benchmarks.
  `converged` is a snapshot at the horizon. The v1.3 timelines add per-tick
  series, but `available` sees partitions, not message loss (since v1.14
  `confirmed` sees loss as unheard replies, and since v1.20 `committing` sees
  commands that commit, but only under a load a plan supplies), and the
  series tables sample every 10 ticks.
- Plans vary seeds and network conditions, and since v1.4 cluster lines vary
  the size, the Raft timing, the latency, the snapshot threshold, the session
  timeout, since v1.19 the bound on open sessions, since v1.23 the bandwidth
  and the snapshot chunk, since v1.24 regions with a far latency between them,
  and since v1.27 a disk; without regions, a line's latency applies to every
  link.
- The presentation materials are drafts. They are not evidence that the student
  understands the code, and the course has not approved them.

Earlier evidence: [verification](verification.md) and experiments
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md) through
[EXP-0010](../06-experiments/EXP-0010-laboratory.md).
