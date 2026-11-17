---
title: "Foundation verification evidence"
type: reference
status: verified
created: 2026-10-17
updated: 2026-11-17
tags: [chronos]
---

# Foundation verification evidence

## v1.29 ready-to-defend gate — 2026-11-17 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**What changed:** no behaviour ([ADR-0040](../05-decisions/0040-ready-to-defend.md)).
One comment in `RaftCluster` (`47fec24`); everything else is in the vault:
- the status split `1ccd91e`;
- the core study path and code map `e812c12`;
- the presentation `8b04cfa`;
- the journal `40236ff`;
- the audit's corrections `c7a1944`.

No experiment and no mutation probe: there is no behaviour to measure, and
none changed.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` from a clean worktree at `8b04cfa` | **Passed**, exit 0. 788 passed, 0 failed. Architecture rules hold in 111 deterministic-package sources and 13 Swing/AWT sources. 172 Markdown files and 2024 local links. The packaged runs matched their fixtures |
| `report` on every committed plan from a clean worktree at `8b04cfa` (and `axis-check` on EXP-0041's), compared below the provenance line | All 150 committed CSVs equal (98 730 runs, 47 plans). The comment changed the source digest (`7ab08dc4…`), not one output |
| Every command the core study path names, and the three figure scripts, against the packaged jar | Exit 0 each; the figure scripts replayed with `invariants=ok` and rendered |
| An independent audit (a separate agent) of every name, number, and claim in the new and refreshed notes, at `8b04cfa` | 16 findings, among them four false claims in the deck: held-out seeds before EXP-0023, latency "only by region", replay "on the same build only", and "600 loss-free runs". It also found three stale sentences in the status note, and a reason the ADR missed for keeping the cluster's spare check (a spare named twice). All corrected in `c7a1944` |
| `java tools/Chronos.java verify` from a clean worktree at `c7a1944` | **Passed**, exit 0. 788 passed, 0 failed. JAR SHA-256 `7f500dc0…`, `Chronos-Source-Digest` `7ab08dc4…` |

The audit also ran the study path's commands and the test suite (788 passed)
in its own clean worktree, and ran no committed plan.

## v1.28 run-files gate — 2026-11-17 (passed)

**Mutation probe** of the integrated code at `e5eea6e`: the code of `32e9932`, which is v1.28 with its build audit's
fixes and wording; the commits after it, up to `9ddf23c`, add notes, EXP-0043's pre-registration, datasets, and
results.

The probe ran from a clean worktree, with a no-op control that passed both `test` and `verify` (788 tests). Whole-file
mutants were run in three lists side by side under `nice`, each mutant once, under the fail-fast script `probe6.sh`,
from 23:06 UTC on 2026-11-16 until 03:56 UTC on 2026-11-17. The container restarted three times. Each time the lists
resumed from their last results, with the control run again first; it passed each time (788 tests).

The 493 distinct tests named as a first failure each passed when run alone, first, in a fresh JVM, against the
unchanged code.

| Area | Mutants | Killed |
|---|---|---|
| The network's control log, its stop, and its counts by stream domain | 19 | 19 |
| The cluster as data: a setup's clients, spares, and servers, built again as they were | 9 | 9 |
| The run file: writing, the strict reading, its digest, and the replay at the controls' ticks | 51 | 49 |
| The commands: `record`, `replay`, `replay-check`, and their refusals | 20 | 19 |
| The laboratory: Save run, reopening a run, and the toolbar's second row | 10 | 10 |
| **v1.28 total** (the builder's 98: the plan's 66, the plan audit's 23, and nine of the builder's; the build audit's 11) | **109** | **106** |

- **Kills.** Every kill came in `test`, but the builder's `X19`, which `verify` kills by its exit-status check
  (`replay` of the resealed fixture must exit 1), as the builder's probe found and as intended. The build audit's
  `BA10` died by the assertion its fix added.
- **The three survivors** are the ones the builder's and the build audit's probes recorded:
  - `X9` (lines joined without the first line break) is equivalent: no line of a file or trace is empty.
  - `B5` (`ahead_and_differs` for every run that differs) is equivalent in every reachable run, since the build
    audit's fix leaves out a control the run never executed.
  - `X14` (a budget one larger than recorded) is harmless: a replay that needs more events still ends as a mismatch.
- **Rebuilding.** Two of the new mutants were re-targeted by the scratch script, each checked by hand, where the build
  audit's fixes had changed their lines.

**Regression** at `e5eea6e`: v1.27's list of 1743 earlier mutants (its 1636 and its 107 new ones), rebuilt against the
new code (`regress_build.py`).
- **1735 were rebuilt by the script.** The placement check flagged none.
- **8 were re-targeted** where v1.28 moved the lines they mutate:
  - 7 by hand. A laboratory session now builds its cluster from `LabSetup.clusterSetup()` through `RaftCluster.of`.
    The five mutants of the old construction were placed there: no clients built, spares as members, spares without
    clients built plain, every client with client 1's policy, and clients knowing only the members. The network's
    draw total is now `StreamDraws.total()` over four domains, which takes the two mutants that left a domain out.
  - 1 by v1.27's own re-targeted copy (`M22r`), whose file v1.28 did not change.

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted | 8 | 8 |
| v1.27's | 106 | 105 |
| v1.26's | 81 | 78 |
| v1.25's | 74 | 74 |
| v1.24's | 63 | 61 |
| v1.23's | 76 | 70 |
| v1.22's | 41 | 40 |
| v1.21's | 64 | 61 |
| v1.20's | 44 | 37 |
| v1.19's | 71 | 69 |
| v1.18's | 46 | 46 |
| v1.17's | 42 | 42 |
| v1.16 back to v1.5 | 1027 | 1010 |

- **Three earlier mutants survived that v1.27 killed.** Each disables a check that v1.28 repeats in a value it
  added:
  - `K4-client-anywhere` and `K5-unknown-spare` are equivalent. They stop `RaftCluster` from refusing a client on a
    node outside the topology, or a spare that is not a server. `ClusterSetup` refuses the same client or spare with
    the same message, and every cluster with clients or spares builds one (a cluster from given logs has neither).
  - `W9-schedule-unvalidated` (`scheduleClockRate` no longer checks the rate) was refused only after the change was
    scheduled, since `Control.Clock` checks the rate too. So a refused change left a bad change in the scheduler,
    which the test did not run into. The test now runs past the refused change's tick (`c93a94b`, test only), and the
    mutant fails it. Every caller in the program checks a rate first, so no run of the program differed.
- **Every other survivor** is one recorded before:
  - v1.27's `BA1`;
  - v1.26's three (`X2`, `BA5`, `BA6`);
  - v1.24's equivalent `X1`, counted twice;
  - v1.23's six;
  - v1.22's `X9`;
  - v1.21's three;
  - v1.20's seven;
  - v1.19's two equivalents;
  - v1.15's `L4`;
  - the equivalents recorded since v1.7: `L26r`, `L11`, `W9`, `R3`, `R22`, `X7`, `D15`, `M63`, `S26`, `T21`,
    `T25`, `Q17b`, and `Q18`.
- **Killed by `verify` only, as before:**
  - six earlier mutants;
  - v1.17's `M25`, and v1.19's `M27` and `M29`;
  - v1.21's `B158`;
  - v1.22's `BA6` and `BA7`;
  - v1.23's `LC12`.

  `H1` and `H2` were killed by a hang. `C2r` stops the test runner while it registers the cases.

**The final revision.** `verify` from a clean worktree at `c93a94b`, the test above: **passed**, exit 0. 788 passed, 0
failed, with the same architecture, vault, and packaged-run checks. JAR SHA-256 `0676256f…`, `Chronos-Source-Digest`
`55ab8637…` (unchanged, since the sources are).


**Environment:** the same cloud session in a container restarted several times,
Eclipse Temurin `25.0.4.1+1-LTS`, Linux 6.18 x86_64 (kernel build
`6.18.44-fc-v509`).

**Source:** clean `9ddf23c`, checked out in a separate `git worktree`. It
contains, after v1.27's gate:
- the toolbar's correction `d1ec2d1`;
- ADR-0039 `ec4b7df`;
- the code `a5a4f49`, `1a64cb4`, `e867c1b`, `99897ad`, `dc1371b`, and `01285c8`
  (with the fixtures);
- the notes `b0a7337`, EXP-0043's draft `87371e3`, the tests `c5b8bec`, and the
  journal `90e9e21`;
- the build audit's fixes `afacea9`, `c83ec08`, and `233de41`, its wording
  `32e9932`, and the integration notes `f0cf87c`;
- EXP-0043's pre-registration `e5eea6e`, its datasets `cfb3512`, and its
  results `9ddf23c`.

Tool and sources were unmodified.

**Restarts.** The container restarted once during the walkthroughs. The rest of
the gate was run again from the same worktree and build. That run kept the 19
walkthroughs already finished; each later stage was recorded as it finished.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `9ddf23c` | **Passed**, exit 0. 788 passed, 0 failed, 788 total. Architecture rules hold in 111 deterministic-package sources and 13 Swing/AWT sources. 168 Markdown files and 1889 local links. The packaged runs matched their fixtures and repeated their output, `replay` of the resealed and the changed fixture exiting 1 and 2 |
| `report` on every committed plan at `9ddf23c` (and `axis-check` on EXP-0041's), compared below the provenance line | All 150 committed CSVs equal (98730 runs) |
| `replay-check` on every committed plan, compared with EXP-0043's committed summaries below the provenance line | All 47 equal |
| The four run-file fixtures by hand | Each file's last line is the SHA-256 of the text above it, except `replicate-seed2-changed.run`, whose seed was changed from 2 to 3 under the original's digest; `replicate-seed2-edited.run` crashes `n3` instead of `n1` at t=75 and is resealed. `replay` exits 0 on `replicate-seed2.run` and `lab-session.run`, 1 on the edited file (482 recorded trace lines, 454 replayed), and 2 on the changed one |
| The build audits' property harnesses (development seeds 1–100), compiled against the gate's classes | v1.27's `Prop127`: 6800 runs, 0 bad, as at v1.27's gate. v1.28's `Prop128`: 3000 random stories written, read back, and replayed with every check equal, 16 000 of 16 000 corruptions refused, the files byte for byte the build audit's own; with the audit's never-run fix, the 100 stories ending in a control given after the last run no longer differ at the controls' ticks (100 at the audit). 1000 laboratory sessions saved, reopened, and followed, every check equal; every file equal to the audit's but for the provenance line (the audit ran its jar, the gate its classes) |

**Hashes at `9ddf23c`:** JAR SHA-256 `12fb2b72…095945bb`, with
`Chronos-Source-Digest` `55ab8637…`, the digest EXP-0043 ran with at `e5eea6e`.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `9ddf23c`, each run under a five-minute limit, all at the first
attempt, with parity `true` in each and each saved script parsing back to the
same text. Since v1.28 each walkthrough also:
- saves the run after a click back;
- opens the file as `lab walkthrough.run out=again.run` opens it, at t=0 with
  the run ahead and Save run enabled;
- follows it to the same script and view;
- saves it again.

The packaged jar's `replay` matched both saved files (exit 0) in every run. The
runs:
- the plan's three: plain (to t=61), `clients=2 reads=follower spares=1` (to
  t=79), and `disk=3 torn=on drift=40` (to t=101);
- the twenty of v1.27's gate, the 1366×768 screen included.

`maxsessions=1 clients=2` without `expiry=` printed the usage and exited 2.
By hand, `lab walkthrough.run out=FILE` from the packaged jar opened its window
and stayed open until `timeout` ended it after 40 s (exit 124), printing
nothing.

In 3 of the harness's 1000 sessions the file saved again from the opened window
has one more line than the first, a `run t=0` after the setup, as the build
audit found (its nit 1). Both files replay to a match (exit 0). "The file saved
again is identical" holds for the walkthroughs' runs.

## v1.27 disk-faults gate — 2026-11-16 (passed)

**Environment:** the same cloud session in a restarted container, Eclipse
Temurin `25.0.4.1+1-LTS`, Linux 6.18 x86_64.

**Source:** clean `a885f23`, checked out in a separate `git worktree`. It
contains, after v1.26's gate:
- ADR-0038 `483c383`;
- the code `016d63e`, `1583351`, `2fd8057`, `c183321`, and `8c21796` (with the
  fixtures);
- the notes `d2ba483` and the builder's probe line `55fbb0e`;
- the build audit's limit and its test `857c21e`, its tests `c78541a`,
  EXP-0042's wording `576e1a5`, and the integration notes `84b1aa4`;
- EXP-0042's pre-registration `54bb9ce`, its datasets `e70d6b4`, and its
  results `8d35605`;
- the probe record `a885f23`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `a885f23` | **Passed**, exit 0. 755 passed, 0 failed, 755 total. Architecture rules hold in 108 deterministic-package sources and 12 Swing/AWT sources. 165 Markdown files and 1837 local links. The packaged runs matched their fixtures and repeated their output |
| `report` on every committed plan at `a885f23` (and `axis-check` on EXP-0041's), compared below the provenance line | All 150 committed CSVs equal (98730 runs): every earlier dataset without a disk, and EXP-0042's runs and summaries |
| The build audit's property harness (`Prop127`, development seeds 1–100), compiled against the gate's classes: power, churn (membership changes down to one member), lone (one to three servers), and split families, each persisting first and answering early | 6800 runs, 0 bad: no violation, lost commit, split term, double vote, or halt persisting first; answering early, 897 runs with violations and 31 with halts, every one after lost writes and every halt at a named check. Each family's counts equal the build audit's own run byte for byte |

**Hashes at `a885f23`:** JAR SHA-256 `dfd3df67…115e4ef4`, with
`Chronos-Source-Digest` `408ebd38…`, the digest EXP-0042 ran with at `54bb9ce`.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `a885f23`, each run under a five-minute limit, all at the first
attempt, with parity `true` in each and each saved script parsing back to the
same text. The plan asked for two with a disk; each sends a write to the
leader, crashes it at once, recovers it ten ticks later, and looks for the
time axis' `DISK` mark:
- `disk=4`: `DISK` mark at t=61 on n1, "1 of 1 unsynced writes lost";
- `disk=4 persist=later torn=on clients=2`: the mark at t=61 on n1, "0 of 1
  unsynced writes lost" (the drawn prefix kept the write), the clients' write
  and read done, and the header naming the disk, its rule, and its tears.

The twenty runs of v1.26's gate passed as before, the one on a 1366×768 screen
included; `maxsessions=1 clients=2` without `expiry=` printed the usage and
exited 2.

**Mutation probe** of the integrated code at `8d35605`: the code of `576e1a5`, which is v1.27 with its build audit's
limit, tests, and EXP-0042 wording. The commits after it add notes, EXP-0042's pre-registration, datasets, and results.

The probe ran from a clean worktree, with a no-op control that passed both `test` and `verify` (755 tests). Whole-file
mutants were run in three lists side by side under `nice`, each mutant once, under the fail-fast script `probe6.sh`:
- from 18:39 to 19:54 UTC on 2026-11-10, when the container stopped;
- resumed from each list's last result at 19:30 UTC on 2026-11-16, with the control run again first (passed, 755
  tests), until 22:13 UTC.

The 462 distinct tests named as a first failure each passed when run alone, first, in a fresh JVM, against the unchanged
code.

| Area | Mutants | Killed |
|---|---|---|
| The disk: writes, the sync's replay and its check, restores, torn prefixes | 7 | 7 |
| The server: persisting first (the gate, the self-count, the candidate's self-vote), answering early, halts at the two named checks, restores, truncations and snapshots as writes | 42 | 41 |
| The monitor and the cluster: a restored term and vote, splits, final logs, a crashed server's stored log | 7 | 7 |
| The configuration and the disk stream: the options, every wither keeping the disk, the network's fourth domain | 15 | 15 |
| Plans, metrics, and the timeline: cluster lines, `metrics disk`, the split tolerated after a lost write | 17 | 17 |
| The `power-loss` demo, the command line, the laboratory, scripts, and the time axis's `DISK` mark | 19 | 19 |
| **v1.27 total** (the builder's 95: the plan's 68, the plan audit's 18, one per edit of the candidate's self-vote, the halt's catch widened back, a plain exception at each named check, and four of the builder's; the build audit's 12) | **107** | **106** |

- **Every kill came in `test`.** Each died first by the test expected to kill it, except the builder's DK7 (the replay
  keeping an old vote), which `aLostVoteIsGrantedTwiceOnlyWhenAnsweredEarly` kills first, as in the builder's and the
  plan audit's probes.
- **The survivor is the build audit's BA1:** the leader's commit index advanced before its held messages leave at a
  sync. The audit argued it harmless (its nit 2): persisting first, with two or more members no acknowledgement can
  come before the leader's own sync, so the order matters only when the leader's copy is a majority by itself, a
  one-member configuration, where no message waits on it.
- **The build audit's other survivors** (an input at a leader skipping the hold, the summary's `lost=` naming servers
  that lost nothing) and the one `verify` alone caught (timer callbacks skipping the hold) died by the two cases it
  added, in `test`.

**Regression** at `8d35605`: v1.26's list of 1636 earlier mutants (its 1555 and its 81 new ones), rebuilt against the
new code (`regress_build.py`).
- **1610 were rebuilt by the script.** The placement check flagged 21. Each was the same edit at the same line, in code
  v1.27 extended (a configuration's and a cluster line's disk fields, the lab header, the report's name, the snapshot's
  store).
- **26 were re-targeted** where v1.27 changed the lines they mutate:
  - 17 by the scratch script that repeats the same character edit, each checked by hand;
  - 9 by hand. A snapshot is now stored by one method for an installed snapshot and a compaction alike, so the four
    snapshot mutants are placed to reach only the case they reached before (a compaction stores at the applied index,
    an install above the commit index). The metrics' column order moved past the new disk group; a cluster line names
    a disk after `maxsessions=`; two withers that dropped the regions now keep the disk; a script header's keys gained
    the disk's.

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted | 26 | 26 |
| v1.26's | 81 | 78 |
| v1.25's | 73 | 73 |
| v1.24's | 61 | 59 |
| v1.23's | 73 | 67 |
| v1.22's | 41 | 40 |
| v1.21's | 64 | 61 |
| v1.20's | 44 | 37 |
| v1.19's | 68 | 66 |
| v1.18's | 47 | 47 |
| v1.17's | 41 | 41 |
| v1.16 back to v1.5 | 1017 | 1003 |

- **No new survivor.** The survivors are the ones recorded before:
  - v1.26's three (`X2` and the build audit's `BA6`, both equivalent, and `BA5`, the window's clamp, which needs a
    display);
  - v1.24's equivalent `X1`, counted twice;
  - v1.23's six (its five equivalents and `BA7`);
  - v1.22's `X9`;
  - v1.21's three;
  - v1.20's seven;
  - v1.19's two equivalents;
  - v1.15's `L4` (unreachable in a correct run);
  - the equivalent mutants recorded before: v1.13's `L26r`; v1.12's `L11`; v1.11's `W9`, `R3`, `R22`, `X7`, and
    `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- As before, these were killed by `verify` only:
  - six earlier mutants;
  - v1.17's `M25`, and v1.19's `M27` and `M29`;
  - v1.21's `B158`;
  - v1.22's `BA6` and `BA7`;
  - v1.23's `LC12`.

  `H1` and `H2` were killed by a hang. `C2r` stops the test runner while it registers the cases.

## v1.26 time-axis gate — 2026-11-10 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `1b24664`, checked out in a separate `git worktree`. It
contains, after v1.25's gate:
- ADR-0037 `b9358fe`;
- the code `d9a5697`, `c03ca25`, `394e2cc`, `afc252e`, `ec8cf3b`, `cb75592`,
  `4d27465`, and `a841a65` (with the fixtures);
- the notes `a4f84ac` and the builder's probe line `1b3c42f`;
- the build audit's width fix `e3b4526`, its tests `2228ed7`, EXP-0041's
  wording `8d0e6e1`, and the integration notes `70fce25`;
- EXP-0041's pre-registration `3440a48`, its datasets `9078540`, and its
  results `1aadb20`;
- the probe record `1b24664`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `1b24664` | **Passed**, exit 0. 721 passed, 0 failed, 721 total. Architecture rules hold in 105 deterministic-package sources and 12 Swing/AWT sources. 162 Markdown files and 1777 local links. The packaged runs matched their fixtures and repeated their output |
| `report` on every committed plan at `1b24664`, and `axis-check` on EXP-0041's, compared below the provenance line | All 144 committed CSVs equal (89730 runs): every earlier dataset with the axis unused, and EXP-0041's runs, summary, and axis tables |

**Hashes at `1b24664`:** JAR SHA-256 `1de2f053…2d54635`, with
`Chronos-Source-Digest` `61db84e8…`, the digest EXP-0041 ran with at `3440a48`.

**Window:** `tools/LabWalkthrough.java` under Xvfb, against the build at
`1b24664`, each run under a five-minute limit, all at the first attempt, with
parity `true` in each and each saved script parsing back to the same text.
Each walk clicks the time axis back, at the run's end, and into a new branch.
The plan asked for three configurations at 1440×960:
- no options: the window 1367×857; a click on the axis at t=50 went back with
  the run to t=167 kept ahead, the view equal to a headless replay of the script
  up to t=50; a click at t=167 gave the same view and script as before;
- `clients=4 reads=serializable seen=on regions=abbaa far=8`: the window
  1367×936; back at t=150 with the run to t=267 kept, and forward to it;
- `spares=1 leasevote=on lease=1200 snapshot=4`: the window 1367×888; back at
  t=60 with the run to t=207 kept, and forward to it.

The build audit asked for one more, with no options on a 1366×768 screen: the
window was clamped to 1366×768, the only run that exercises the clamp, and the
same clicks and checks passed. The eighteen runs of v1.25's gate passed as
before; `maxsessions=1 clients=2` without `expiry=` printed the usage and
exited 2.

**Mutation probe** of the integrated code at `1aadb20`: the code of `8d0e6e1`, which is v1.26 with its build audit's
width fix and tests. The commits after it add notes, EXP-0041's pre-registration, datasets, and results.

The probe ran from a clean worktree, with a no-op control that passed both `test` and `verify` (721 tests). Whole-file
mutants were run in three lists side by side under `nice`, each mutant once, under the fail-fast script `probe6.sh`,
from 12:50 to 17:46 UTC on 2026-11-10.

The 432 distinct tests named as a first failure each passed when run alone, first, in a fresh JVM, against the unchanged
code.

| Area | Mutants | Killed |
|---|---|---|
| The read model `TimeAxis`: spans by the end-of-tick rule, leaders and terms, cuts, actions, every kind of mark, validation | 17 | 16 |
| `LabSession.follow`: continuing along a recorded run, replay as following from tick 0, actions at t=0 | 7 | 7 |
| Clicks in the controller: back keeps the recording, steps and clicks ahead follow it, controls, Rewind 10, and Reset drop it and say so, a click at the current tick | 14 | 14 |
| The window: the canvas's lanes, cuts, marks, faded recording, current tick, zoom, and readout; the panel's clicks and scroll; the frame's clamp | 27 | 26 |
| `axis-check`: the comparisons at every tick and one tick late, the one-jump replay, the way back, the rows' identity | 16 | 15 |
| **v1.26 total** (the builder's 71: the plan's 52, the plan audit's 12, five of the builder's, and two more after the way back's arguments were split; the build audit's 10) | **81** | **78** |

- **Every kill came in `test`,** each first by the test expected to kill it, except X29, for which none was named.
- **The three survivors are those the builder and the build audit argued:**
  - **X2** (the leader rule's tie goes to the last server) is equivalent: a tie needs two up servers leading one term,
    which election safety excludes and the monitor checks in every run.
  - **The build audit's BA6** (the way back's step skipped) is equivalent for a correct controller: a step along the
    recording followed by a click at the run's end reaches the same view, script, and axis as the click alone.
  - **The build audit's BA5** (the window's clamp computed but not applied) needs a display. The gate's walkthrough on a
    1366x768 screen exercises it.
- **The build audit's other eight** died by the three cases it added.

**Regression** at `1aadb20`: v1.25's list of 1555 earlier mutants (its 1481 and its 74 new ones), rebuilt against the
new code (`regress_build.py`).
- **1546 were rebuilt by the script.** The placement check flagged none.
- **9 were re-targeted by the scratch script** that repeats the same character edit, each checked by hand:
  - eight that no longer applied, in code v1.26 moved: the catalog's script setups, and the controller's Add server;
  - v1.11's `M22r`, whose two hunks swap a pair of lines, so that the rebuild applied them back to back and changed
    nothing.

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted | 9 | 9 |
| v1.25's | 74 | 74 |
| v1.24's | 61 | 59 |
| v1.23's | 76 | 70 |
| v1.22's | 41 | 40 |
| v1.21's | 64 | 61 |
| v1.20's | 44 | 37 |
| v1.19's | 71 | 69 |
| v1.18's | 47 | 47 |
| v1.17's | 42 | 42 |
| v1.16 back to v1.5 | 1026 | 1012 |

- **No new survivor.** The survivors are the ones recorded before:
  - v1.24's equivalent `X1`, counted twice;
  - v1.23's six (its five equivalents and `BA7`);
  - v1.22's `X9`;
  - v1.21's three;
  - v1.20's seven;
  - v1.19's two equivalents;
  - v1.15's `L4` (unreachable in a correct run);
  - the equivalent mutants recorded before: v1.13's `L26r`; v1.12's `L11`; v1.11's `W9`, `R3`, `R22`, `X7`, and
    `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- As before, these were killed by `verify` only:
  - six earlier mutants;
  - v1.17's `M25`, and v1.19's `M27` and `M29`;
  - v1.21's `B158`;
  - v1.22's `BA6` and `BA7`;
  - v1.23's `LC12`.

  `H1` and `H2` were killed by a hang. `C2r` stops the test runner while it registers the cases.

## v1.25 read-back gate — 2026-11-10 (passed)

**Environment:** the same cloud session in a restarted container, Eclipse
Temurin `25.0.4.1+1-LTS`, Linux 6.18 x86_64.

**Source:** clean `f109f5e`, checked out in a separate `git worktree`. It
contains, after v1.24's gate:
- the comment corrections `2583f45` and ADR-0036 `cad75f8`;
- the code `c3ba1e5`, `beda471`, `6c22963`, `2617712`, and `3a72984` (with the
  fixtures);
- the notes `e6f5c50` and the builder's probe line `d784d71`;
- the build audit's tests `bef5c3c`, EXP-0040's wording `5c0f45e`, and the
  integration notes `23b7aee`;
- EXP-0040's pre-registration `201029a`, its datasets `b1d8f03`, and its
  results `4fa05a1`;
- the probe record `f109f5e`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `f109f5e` | **Passed**, exit 0. 695 passed, 0 failed, 695 total. Architecture rules hold in 104 deterministic-package sources and 11 Swing/AWT sources. 159 Markdown files and 1727 local links. The packaged runs matched their fixtures and repeated their output |
| `report` on every committed plan at `f109f5e`, compared below the provenance line | All 141 committed CSVs equal (86930 runs): every earlier dataset with `seen` off, EXP-0039's above all, and EXP-0040's own |

**Hashes at `f109f5e`:** JAR SHA-256 `c4686878…29a42bc`, with
`Chronos-Source-Digest` `80fda791…`, the digest EXP-0040 ran with at `201029a`.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `f109f5e`, each run under a five-minute limit, all at the first
attempt, with parity `true` in each and each saved script parsing back to the
same text. The plan asked for two with `seen=on`:
- `clients=4 reads=serializable seen=on`: client n7 wrote `w=1` and read `w` at
  its home n2, which held the read at t=121 (`QueryHeld` with seen 5, applied
  4) and answered `DONE:1 @5`; the queries carried `seen`;
- the same with `regions=abbaa far=8`: the hold at n2 at t=133, the same
  answer, and the header naming the regions.

A third combined `seen=on` with sessions and read-index reads (`expiry=40
clients=2 reads=read-index seen=on`): no hold, as ADR-0036 says for reads that
go through ReadIndex. The fifteen runs of v1.24's gate passed as before;
`maxsessions=1 clients=2` without `expiry=` printed the usage and exited 2.

**Mutation probe** of the integrated code at `4fa05a1`: the code of `bef5c3c`, which is v1.25 with its build audit's
tests. The commits after it add EXP-0040's wording, notes, EXP-0040's pre-registration, datasets, and results.

The probe ran from a clean worktree, with a no-op control that passed both `test` and `verify` (695 tests). Whole-file
mutants were run in three lists side by side under `nice`, each mutant once, under the fail-fast script `probe6.sh`:
- from 04:40 UTC on 2026-11-04 to 09:52 UTC, when the container stopped;
- resumed from each list's last result at 11:33 UTC on 2026-11-10, with the control run again first (passed, 695
  tests), until 11:56 UTC.

The 409 distinct tests named as a first failure each passed when run alone, first, in a fresh JVM, against the unchanged
code.

| Area | Mutants | Killed |
|---|---|---|
| Holding reads at the server: serializable reads held until applied, local and lease reads below `seen` served by ReadIndex, the note, the hint, a snapshot, a crash, a step-down, a deposed leader | 15 | 15 |
| Successes naming their entry's index: only for a request that carried `seen`, a duplicate copy's, a keep-alive's | 6 | 6 |
| The client: the highest index it was given, sent with queries, writes, and keep-alives (retried ones included) | 7 | 7 |
| The monitor's two rules: a missed own write and a read that went back, from the highest index read or written | 10 | 10 |
| Values and withers: `ClientPolicy`, `RequestId`, `ClientReply`, `QueryHeld` | 8 | 8 |
| Metrics, the `read-back` demo, the catalog, the laboratory, scripts, and the command line | 28 | 28 |
| **v1.25 total** (the builder's 65: the plan's 41, the plan audit's 13, and one per wither of `LabSetup` not otherwise covered; the build audit's 9) | **74** | **74** |

- **No survivor, and none killed by `verify` only.** Each of the 74 died in `test`, first by the test expected to kill it.
- **The build audit's eight** that had survived its own probe died by the tests it added:
  - `held_reads` counting serializable holds only;
  - the seen metrics declared before the places metrics;
  - a retried keep-alive without `seen`;
  - a held read dropped at a step-down;
  - the monitor keeping the latest answer or acknowledged write, not the highest;
  - a deposed leader answering a local read below `seen`;
  - a keep-alive's success without its index.
- The audit's ninth (a follower read joining the outstanding request) dies in an ADR-0022 test.

**Regression** at `4fa05a1`: v1.24's list of 1481 earlier mutants (its 1418 and its 63 new ones), rebuilt against the new
code (`regress_build.py`).
- **1444 were rebuilt by the script.** The placement check flagged 25:
  - 22 were the same edit at the same place, in code v1.25 reshaped (the read paths in `RaftNode`, the client's sends,
    the monitor's `Reads`, and `RunMetrics`);
  - three (`L9`, `Q3`, `Q4`) had landed on the held-read branch of local reads and were placed by hand on the branch
    that answers at once.
- **40 were re-targeted** where v1.25 changed the lines they mutate:
  - 22 by the scratch script that repeats the same character edit, each checked by hand;
  - 18 by hand: eleven the script could not place, four it placed on a constructor that does not exist, and the three
    above.
- Reasons for the re-targeting: `LabSetup` has a twelfth component, `seen`, and its withers carry it; the client policy
  carries `seen`; `LabScript` has a `SEEN` key; `RequestId` keeps `seen` out of its order; a success names its index; a
  local read below `seen` is held before probing.

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted | 40 | 40 |
| v1.24's | 58 | 56 |
| v1.23's | 76 | 70 |
| v1.22's | 41 | 40 |
| v1.21's | 64 | 61 |
| v1.20's | 44 | 37 |
| v1.19's | 71 | 69 |
| v1.18's | 47 | 47 |
| v1.17's | 37 | 37 |
| v1.16 back to v1.5 | 1003 | 989 |

- **No new survivor.** The survivors are the ones recorded before:
  - v1.24's equivalent `X1`, counted twice;
  - v1.23's six (its five equivalents and `BA7`);
  - v1.22's `X9`;
  - v1.21's three;
  - v1.20's seven;
  - v1.19's two equivalents;
  - v1.15's `L4` (unreachable in a correct run);
  - the equivalent mutants recorded before: v1.13's `L26r`; v1.12's `L11`; v1.11's `W9`, `R3`, `R22`, `X7`, and
    `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- As before, these were killed by `verify` only:
  - six earlier mutants;
  - v1.17's `M25`, and v1.19's `M27` and `M29`;
  - v1.21's `B158`;
  - v1.22's `BA6` and `BA7`;
  - v1.23's `LC12`.

  `H1` and `H2` were killed by a hang. `C2r` stops the test runner while it registers the cases.

## v1.24 regions gate — 2026-11-04 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `14e0caa`, checked out in a separate `git worktree`. It
contains, after v1.23's gate:
- the comment corrections `f2be54c` and ADR-0035 `40e7161`;
- the code `7938391`, `2e935bc`, `77609aa`, and `0b1f065` (with the fixtures);
- the notes `2617094` and the builder's probe line `b56077b`;
- the build audit's tests `a06ddaf`, its ADR wording `d6e6d39`, and its notes
  `a592202`;
- EXP-0039's pre-registration `068e1f0`, its datasets `8263832`, and its
  results `51c26a2`;
- the probe record `14e0caa`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `14e0caa` | **Passed**, exit 0. 675 passed, 0 failed, 675 total. Architecture rules hold in 103 deterministic-package sources and 11 Swing/AWT sources. 156 Markdown files and 1667 local links. The packaged runs (seventy-two in status's count) matched their fixtures and repeated their output |
| `report` on every committed plan at `14e0caa`, compared below the provenance line | All 139 committed CSVs equal (77030 runs): every earlier dataset with regions off, EXP-0031's above all, and EXP-0039's own |

**Hashes at `14e0caa`:** JAR SHA-256 `d9bb1eb4…7e0a2b`, with
`Chronos-Source-Digest` `b7f4bf90…`, the digest EXP-0039 ran with at `068e1f0`.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `14e0caa`, each run under a five-minute limit, all at the first
attempt, with parity `true` in each and each saved script parsing back to the
same text. The plan asked for two with regions:
- `regions=abbaa far=8 clients=3 reads=serializable`: client n8's read of `x`
  went to its home n3 and was answered at once from index 0, before n3 had
  applied anything (`04-clients.png` shows the inspector's "reads serializable,
  home n3" and the answer `- @0`): a stale read, as ADR-0035 allows;
- `spares=1 regions=abbaab far=8`: the spare added and a member removed, with
  the header naming the six letters.

A third combined regions with a spare, bandwidth, drift, and follower readers
(the header `drift=50 bandwidth=2 regions=abbaab far=8 clients=2 reads=follower
window=2 spares=1`). The twelve runs of v1.23's gate passed as before;
`maxsessions=1 clients=2` without `expiry=` printed the usage and exited 2.

**Mutation probe** of the integrated code at `51c26a2` (the code of `d6e6d39`,
v1.24 with its build audit's tests and ADR wording; the commits after it add
notes, EXP-0039's pre-registration, datasets, and results), from a clean
worktree, with a no-op control that passed both `test` and `verify` (675
tests). Whole-file mutants, three lists side by side under `nice`, each mutant
once, under the fail-fast script `probe6.sh`: from 23:09 UTC on 2026-11-03 to
01:51 UTC on 2026-11-04, when the container restarted, and resumed from each
list's last result until 04:00 UTC. The 393 distinct tests named as a first
failure each passed when run alone, first, in a fresh JVM, against the
unchanged code.

| Area | Mutants | Killed |
|---|---|---|
| The mesh: latency near and far, later nodes placed with the first in turn, validation, clients placed with a server | 8 | 8 |
| Serializable reads at a server in every role: the branch, the index, the hint, a transferring leader, a spare, a removed server, a part of a chunked snapshot, no leader known | 12 | 10 |
| The mode and its clients: reads at home, the guess for writes, not linearizable | 6 | 6 |
| The monitor's read rule: serializable reads measured, LEASE reads judged | 3 | 3 |
| Plans and measurement: regions in cluster lines, all lines or none, columns and tags, `far_messages`, `first_leader` | 13 | 13 |
| Demos, the command line, the laboratory, and scripts: the readers' third mode, letters and far, homes, withers keeping the regions, a placed script's own links | 21 | 21 |
| **v1.24 total** (the builder's 55: the plan's 37, the plan audit's 15, and three for the merge with v1.23; the build audit's 8, one of them the builder's `X1` again) | **63** | **61** |

- **The survivor is equivalent,** as the builder and both audits found: `X1`
  (a serializable answer naming the commit index instead of the applied one;
  it appears twice, from the builder's list and the build audit's). The commit
  index is raised in two places, each followed in the same handler by the loop
  that applies up to it, and a loaded snapshot sets both, so the two are equal
  whenever a query is handled; the build audit's harness found 0 of 300 trace
  hashes different.
- **The build audit's seven** that had survived its own probe (a spare, a
  removed server, a part of a chunked snapshot, and no leader known refusing
  serializable reads; `first_leader` first and missing; a repeated option; an
  empty `regions=`) died by the tests it added.

**Regression** at `51c26a2`: v1.23's list of 1418, rebuilt against the new
code (`regress_build.py`).
- 1378 were rebuilt by the script. The placement check flagged 13; each was
  the same edit at the same place, in code v1.24 reshaped (the mesh in the
  demos, two more `LabSetup` components, a home for serializable reads).
- 40 were re-targeted where v1.24 changed the lines they mutate: 27 by the
  scratch script that repeats the same character edit, each checked by hand,
  and 13 by hand. `LabSetup`'s withers carry the regions, the demos build their
  clusters from a mesh, a client has a home for serializable reads too, and a
  placed script keeps its own links in the catalog.

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted | 40 | 40 |
| v1.23's, as its probe ran them | 76 | 70 |
| v1.22's | 41 | 40 |
| v1.21's | 64 | 61 |
| v1.20's | 44 | 37 |
| v1.19's | 69 | 67 |
| v1.18's | 47 | 47 |
| v1.17's | 39 | 39 |
| v1.16 back to v1.5 | 998 | 984 |

- **No new survivor.** The survivors are v1.23's six (its five equivalents and
  `BA7`), v1.22's `X9`, v1.21's three, v1.20's seven, and v1.19's two
  equivalents, v1.15's `L4` (unreachable in a correct run), and the equivalent
  mutants recorded before: v1.13's `L26r`; v1.12's `L11`; v1.11's `W9`, `R3`,
  `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's `T21` and `T25`;
  and v1.7's `Q17b` and `Q18`.
- As before, these were killed by `verify` only:
  - six earlier mutants;
  - v1.17's `M25` and v1.19's `M27` (both re-targeted), and v1.19's `M29`;
  - v1.21's `B158`;
  - v1.22's `BA6` and `BA7`;
  - v1.23's `LC12`.

  `H1` and `H2` were killed by a hang. `C2r` stops the test runner while it
  registers the cases.

## v1.23 sizes-and-chunks gate — 2026-11-03 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `f4c0c87`, checked out in a separate `git worktree`. It
contains, after v1.22's gate:
- ADR-0034 `bcb1b8f`;
- the code `5cf23df`, `b34c55f`, `f262ffa`, `045c2af`, `d7bad66`, `2d42bf5`,
  and `eb359d4` (with the fixtures);
- the notes `a361c1a` and the builder's probe tests `7b19038`;
- the build audit's tests `90584cb`, the walkthrough's options `77c0c4d`, and
  its notes `fed58d4`;
- EXP-0038's pre-registration `79c874c`, its datasets `8422374`, and its
  results `fea1f27`;
- the probe record `f4c0c87`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `f4c0c87` | **Passed**, exit 0. 648 passed, 0 failed, 648 total. Architecture rules hold in 102 deterministic-package sources and 11 Swing/AWT sources. 153 Markdown files and 1598 local links. The packaged runs (sixty-nine in status's count) matched their fixtures and repeated their output |
| `report` on every committed plan at `f4c0c87`, compared below the provenance line | All 135 committed CSVs equal (71030 runs): every earlier dataset with every new option off, EXP-0024's above all, and EXP-0038's own |

**Hashes at `f4c0c87`:** JAR SHA-256 `3e3fc2ed…8d2bb6`, with
`Chronos-Source-Digest` `901c43c8…`, the digest EXP-0038 ran with at `79c874c`.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `f4c0c87`, each run under a five-minute limit, all at the first
attempt, with parity `true` in each and, new in v1.23's walkthrough tool, each
saved script parsing back to the same text, header included. The plan asked
for one with the new options: `bandwidth=2 snapshot=4 chunk=2 anchor=on`. The
leader, asked to transfer, handed over to n1, which led at t=157 with a
snapshot at 4; n1, asked to choose, chose n2, which led at t=167 and took a
snapshot at 5 (`07-auto-transferred.png` shows n1's inspector with snapshot 4,
and n2 leading term 4). The saved header was `# chronos-lab/1 nodes=5
latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 bandwidth=2
snapshot=4 chunk=2 anchor=on`. The eleven runs of v1.22's gate passed as
before; `maxsessions=1 clients=2` without `expiry=` printed the usage and
exited 2.

**Mutation probe** of the integrated code at `fea1f27` (the code of `77c0c4d`,
v1.23 with its build audit's tests and the walkthrough's options; the commits
after it add notes, EXP-0038's pre-registration, datasets, and results), from a
clean worktree, with a no-op control that passed both `test` and `verify` (648
tests). Whole-file mutants, three lists side by side under `nice`, each mutant
once, under the fail-fast script `probe6.sh`: from 11:28 to 13:45 UTC on
2026-10-28, when the container restarted, and resumed from each list's last
result from 19:33 to 22:31 UTC on 2026-11-03. The 370 distinct tests named as a
first failure each passed when run alone, first, in a fresh JVM, against the
unchanged code.

| Area | Mutants | Killed |
|---|---|---|
| Sizes and the bandwidth: payloads in records, the delay's floor, the trace header | 7 | 7 |
| Snapshot records and slices | 4 | 4 |
| The follower's assembly: order, a gap, a duplicate, another snapshot, a crash, a covered snapshot | 8 | 8 |
| The leader's chunks: one in flight, resumed from the answer, kept across compaction, forgotten, an answer as hearing | 17 | 15 |
| A learner's progress: the slowest learner's records, the high-water mark | 11 | 10 |
| The anchor: the sent index, the window, a refusal, a new leadership | 11 | 8 |
| The monitor's final-state check | 2 | 2 |
| Measurement, plans, the demo, and the laboratory | 16 | 16 |
| **v1.23 total** (the builder's 68: the plan's 51, the plan audit's 11, and the builder's 6; the build audit's 8) | **76** | **70** |

- **The six survivors are equivalent or efficiency only,** as argued before
  the probe and checked by the build audit's harness (0 of 8 000 stories
  differ for the five equivalents): `LC13` (a transfer kept below the next
  index; a covering reply removes it), `AN6` (the sent index put, not raised;
  each send reaches as far as the one before, and a refusal sets it anyway),
  `X3` (no next-index guard on a chunk answer; a server no longer replicated
  to has no transfer), `X40` (a refusal removes the sent index instead of
  setting it to the match; below the snapshot both decide alike), and `GD1`
  (no guard after the catch-up in a chunk answer; a round ends only on match
  indexes). `BA7` (an anchored message's reach counted from the next index)
  changes only how often a snapshot is sent, when the leader compacts again
  inside the window; no test pins it.
- **`AN7` is killed,** by the build audit's test of a new leadership: the
  builder had argued it equivalent; the build audit found it observable.
- **`LC12`** (a finished transfer not removed) **died by `verify` only,**
  through the sizes plan's fixture, as the plan expected.

**Regression** at `fea1f27`: v1.22's list of 1342, rebuilt against the new
code (`regress_build.py`).
- 1297 were rebuilt by the script. The placement check flagged 17; each was
  the same edit at the same place, in code v1.23 reshaped (the snapshot's
  install now goes through the chunk assembly, `RaftConfig` gained two
  components, `ClusterShape` two fields).
- 45 were re-targeted where v1.23 changed the lines they mutate: 27 by the
  scratch script that repeats the same character edit, each checked by hand,
  and 18 by hand. `ClusterShape.parse` became one loop over its optional
  fields, the leader forgets a peer in one method, and the snapshot's install
  goes through the chunk assembly.

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted | 45 | 45 |
| v1.22's, as its probe ran them | 41 | 40 |
| v1.21's | 63 | 60 |
| v1.20's | 44 | 37 |
| v1.19's | 68 | 66 |
| v1.18's | 45 | 45 |
| v1.17's | 41 | 41 |
| v1.16 back to v1.5 | 995 | 981 |

- **No new survivor.** The survivors are v1.22's `X9`, v1.21's three, v1.20's
  seven, and v1.19's two equivalents, v1.15's `L4` (unreachable in a correct
  run), and the equivalent mutants recorded before: v1.13's `L26r`; v1.12's
  `L11`; v1.11's `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's
  `S26`; v1.8's `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- As before, these were killed by `verify` only:
  - six earlier mutants;
  - v1.17's `M25`;
  - v1.19's `M27` and `M29`;
  - v1.21's `B158`;
  - v1.22's `BA6` and `BA7`.

  `H1` and `H2` were killed by a hang. `C2r` stops the test runner while it
  registers the cases.

## v1.22 automatic-transfer gate — 2026-10-27 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `0f97140`, checked out in a separate `git worktree`. It
contains, after v1.21's gate:
- ADR-0033 `4ad52bd`;
- the code `3d3ca1a`, `c7fa16c` (with the fixtures and the build audit's fix
  of the demo's wait), and `8bb029b`;
- the notes `4d7be97` and the builder's probe line `335b7e6`;
- the build audit's tests `b5da006`;
- EXP-0037's pre-registration `416d476`, its datasets `653db7e`, and its
  results `dd61431`;
- the probe record `0f97140`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `0f97140` | **Passed**, exit 0. 605 passed, 0 failed, 605 total. Architecture rules hold in 102 deterministic-package sources and 11 Swing/AWT sources. 150 Markdown files and 1529 local links. The packaged runs (sixty-six in status's count) matched their fixtures and repeated their output |
| `report` on every committed plan at `0f97140`, compared below the provenance line | All 125 committed CSVs equal (65030 runs): every earlier dataset, EXP-0023's above all (the handover demo changed), EXP-0030's (lab scripts), and EXP-0037's own |

**Hashes at `0f97140`:** JAR SHA-256 `4e374632…2b4d05`, with
`Chronos-Source-Digest` `be150b23…`, the digest EXP-0037 ran with at `416d476`.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `0f97140`, each run under a five-minute limit, all at the first
attempt, with parity `true` in each. The plan asked for three:
- without options: the leader was asked to transfer to n1, which led at
  t=157; then n1, asked to choose, chose n2, which led at t=167. The screenshot `07-auto-transferred.png`
  shows **Transfer (auto)** as its own row in the inspector, below Add to
  cluster and Remove from cluster, and n2 leading term 4;
- with `spares=1`, the same, then n6 added with Add to cluster
  (`members=[n1, n2, n3, n4, n5, n6]` at t=187) and n3 removed (t=197);
- with `leasevote=on`, the same transfers: n2, elected on the transfer's
  flag, led at t=167 under the vote lease.

The eight other runs of v1.21's gate passed as before. `maxsessions=1 clients=2`
without `expiry=` printed the usage and exited 2.

**Mutation probe** of the integrated code at `dd61431` (the code of `b5da006`,
v1.22 with the build audit's fix of the demo's wait and its tests; the commits
after it add EXP-0037's pre-registration, datasets, and results), from a clean
worktree, with a no-op control that passed both `test` and `verify` (605
tests). Whole-file mutants, four lists side by side under `nice`, each mutant
once, under the fail-fast script `probe6.sh`, from 05:34 to 08:57 UTC on
2026-10-27. The 335 distinct tests named as a first failure each passed when
run alone, first, in a fresh JVM, against the unchanged code.

| Area | Mutants | Killed |
|---|---|---|
| The choice: the match index, the window of the minimum election timeout and its boundary, counted from the election and reset in each leadership (a crash included), ties to the first after the leader with wrap-around, learners never chosen, refusals (`NOT_LEADER`, `BUSY` while joint or with its own entry uncommitted, `NO_TARGET`), the shared busy rule | 25 | 24 |
| The monitor: a transfer's target is a member and not the leader | 2 | 2 |
| The demo: the down variants (the server after the leader down at M, the leader of the tick two timeouts after M asked), its recovery, the wait, the summary | 9 | 9 |
| The laboratory: `transfer NODE auto` in scripts, the action's line, the control and a failed run, a client refused | 5 | 5 |
| **v1.22 total** (the builder's 33: the plan's 24 and the plan audit's 9; the build audit's 8) | **41** | **40** |

- **The survivor is equivalent,** as the builder and the build audit found:
  `X9` records no reply time for a learner. It differs only for a member whose
  latest reply came while it was a learner, until it answers as a member. A
  transfer is refused until the entry that made it a member commits, and that
  commit needs a reply from another member after the append, with a higher
  match index. So whenever the learner's old reply would count, that member
  counts too and outranks it. The build audit's targeted search gave identical
  traces in 5600 stories.
- **Two died by `verify` only,** through the fixtures, as the build audit
  noted: `BA6` (the wait's events not counted) and `BA7` (`down=` printed for
  `lost-target`).

**Regression** at `dd61431`: v1.21's list of 1301 (with `M59` and `M60` as
re-targeted by hand), rebuilt against the new code (`regress_build.py`).
- 1292 were rebuilt by the script. The placement check flagged four; each was
  the same edit at the same place, in code v1.22 reshaped: `H5`, `H1`, `H2`,
  and `I7`.
- 9 were re-targeted where v1.22 changed the lines they mutate: 6 by the
  scratch script that repeats the same character edit, each checked by hand,
  and 3 by hand. v1.22 moved the transfer's busy rule into a method that both
  kinds of transfer use, and the down variants share the target's crash with
  `lost-target`.

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted | 9 | 9 |
| v1.21's, as its probe ran them | 62 | 59 |
| v1.20's | 44 | 37 |
| v1.19's | 71 | 69 |
| v1.18's | 47 | 47 |
| v1.17's | 42 | 42 |
| v1.16 back to v1.5 | 1026 | 1012 |

- **No new survivor.** The survivors are v1.21's three, v1.20's seven, and
  v1.19's two equivalents, v1.15's `L4` (unreachable in a correct run), and the
  equivalent mutants recorded before: v1.13's `L26r`; v1.12's `L11`; v1.11's
  `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's
  `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- As before, these were killed by `verify` only:
  - six earlier mutants;
  - v1.17's `M25`;
  - v1.19's `M27` and `M29`;
  - v1.21's `B158`.

  `H1` and `H2` were killed by a hang. `C2r` stops the test runner while it
  registers the cases.

## v1.21 joint-consensus gate — 2026-10-27 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `2ea5f61`, checked out in a separate `git worktree`. It
contains, after v1.20's gate:
- ADR-0032 with the build audit's text fixes `e230307`;
- the code `1b3adf8`, `71ba036`, `90801a1`, and `fb32f5d` (with the fixtures);
- the notes `19239b4` and the builder's probe line `49fa5e3`;
- the build audit's tests `ebde907`;
- EXP-0036's pre-registration `9d0eb4b`, its datasets `47cc092`, and its
  results `21f1fd9`;
- the probe record `2ea5f61`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `2ea5f61` | **Passed**, exit 0. 590 passed, 0 failed, 590 total. Architecture rules hold in 100 deterministic-package sources and 11 Swing/AWT sources. 147 Markdown files and 1474 local links. The packaged runs (sixty-two in status's count) matched their fixtures and repeated their output |
| `report` on every committed plan at `2ea5f61`, compared below the provenance line | All 105 committed CSVs equal (55430 runs): every earlier dataset, EXP-0025's above all (the membership code changed), EXP-0030's (lab scripts with membership changes), and EXP-0036's own |

**Hashes at `2ea5f61`:** JAR SHA-256 `a1fc1eac…4134f0`, with
`Chronos-Source-Digest` `0717cd25…`, the digest EXP-0036 ran with at `9d0eb4b`.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `2ea5f61`, each run under a five-minute limit, all at the first
attempt, with parity `true` in each. The plan asked for two:
- without options;
- with `spares=1`, since the membership controls read `Membership.members()`.
  The header was `# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8
  seed=0 jitter=0 loss=0 spares=1`. Add to cluster made n6 a member
  (`members=[n1, n2, n3, n4, n5, n6]` at t=177), and Remove from cluster took
  n2 out (`members=[n1, n3, n4, n5, n6]`, n2 outside, at t=187).

The eight runs of v1.20's gate passed as before. `maxsessions=1 clients=2`
without `expiry=` printed the usage and exited 2.

**Mutation probe** of the integrated code at `21f1fd9` (the code of `ebde907`,
v1.21 with the build audit's tests; the commits after it add EXP-0036's
pre-registration, datasets, and results), from a clean worktree, with a no-op
control that passed both `test` and `verify` (590 tests). Whole-file mutants,
four lists side by side under `nice`, each mutant once, under the fail-fast
script `probe6.sh`, from 01:23 to 05:02 UTC on 2026-10-27, without a restart.
The 325 distinct tests named as a first failure each passed when run alone,
first, in a fresh JVM, against the unchanged code.

| Area | Mutants | Killed |
|---|---|---|
| Joint memberships: a majority of each half, the members and the halves, the transitions allowed, a joint change's target, the checks on a joint membership | 14 | 14 |
| Joint changes in the leader: refusals while joint or with its own entry uncommitted, C_new appended by any leader whose latest configuration is a committed C_old,new, servers of C_old only leaving replication, a joint change with no new server, inputs that name a node that is not a server | 15 | 13 |
| Decisions that need both halves: commitment, votes and pre-votes, CheckQuorum, the lease, ReadIndex; PreVote asking both halves | 6 | 6 |
| Catching up ahead: progress kept by a later change, the timer and its progress rule, aborts, step-down and recovery forgetting it, refusals, several learners | 20 | 19 |
| The monitor: the transitions it allows, C_new after an applied entry of its term, final logs of a committed C_old,new judged by both halves | 4 | 4 |
| The demo driver: a change handed again after an abort or a refusal, to the leader of the moment; a removed server shut down after its removal commits; additions first | 5 | 5 |
| **v1.21 total** (the builder's 44, the build audit's 20) | **64** | **61** |

- **The three survivors are equivalent,** as the plan and the build audit
  found:
  - `RN16` drops the membership test in `startCatchUp`. At a leader every member
    but itself is in `nextIndex`, so the `nextIndex` test already refuses a
    member.
  - `B32` decides whether a reply came from a learner after
    `advanceCommitIndex` rather than before. A learner's reply cannot cause a
    commit, so the learners are the same either way. The build audit's
    instrumented search saw 18 339 learner replies and none of them committed
    anything.
  - `B104` returns from `afterCommit` after appending C_new. What follows finds
    the change cleared or not yet committed, C_new uncommitted or already
    handled by the nested call, and `appendConfigurationIfReady` refused.
- **One died by `verify` only:** `B158` (no first `AppendEntries` at a change's
  start to a learner caught up ahead) removes a message that every broadcast
  sends anyway, and only the fixture `membership-add-ahead.trace` sees it.

**Regression** at `21f1fd9`: v1.20's list of 1237, rebuilt against the new
code (`regress_build.py`). v1.21 rewrote the membership change in `RaftNode`
for several learners and joint changes, and the demo's spares by variant.
- 1217 mutants were rebuilt by the script. A new check compared the lines
  around each rebuilt edit with the lines around the original. It found two
  placed elsewhere: `M59` and `M60` had matched a line with the old indentation
  in another method (`M60`'s copy hung). Both were re-targeted by hand and run
  again. On v1.20's rebuild the same check found no misplaced mutant.
- 20 were re-targeted where v1.21 changed the lines they mutate: 10 by the
  scratch script that repeats the same character edit, each checked by hand,
  and 10 by hand (`m121_retarget.py`).

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted (20, and `M59` and `M60` again) | 22 | 22 |
| v1.20's, as its probe ran them | 44 | 37 |
| v1.19's | 71 | 69 |
| v1.18's | 47 | 47 |
| v1.17's | 42 | 42 |
| v1.16 back to v1.5 | 1011 | 997 |

- **No new survivor.** The survivors are v1.20's seven and v1.19's two
  equivalents, v1.15's `L4` (unreachable in a correct run), and the
  equivalent mutants recorded before: v1.13's `L26r`; v1.12's `L11`; v1.11's
  `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's
  `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- As before, these were killed by `verify` only:
  - six earlier mutants;
  - v1.17's `M25`;
  - v1.19's `M27` and `M29`.

  `H1` and `H2` were killed by a hang. `C2r` stops the test runner while it
  registers the cases.

## v1.20 commands-that-commit gate — 2026-10-27 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64. The machine restarted twice during the probe; the scratch
space and the repository survived.

**Source:** clean `c452691`, checked out in a separate `git worktree`. It
contains, after v1.19's gate:
- ADR-0031 with the build audit's text fixes `7cf1996`; the code `102b9df` and
  `5843349`, the fixture `19b3202`, the notes `c9dc7d6`, and the builder's
  probe line `f465296`; the build audit's test `3bc29e1`;
- EXP-0035's pre-registration `55779a9`, its datasets `747d7b2`, and its
  results `52a024f`;
- the probe record `c452691`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `c452691` | **Passed**, exit 0. 563 passed, 0 failed, 563 total. Architecture rules hold in 96 deterministic-package sources and 11 Swing/AWT sources. 144 Markdown files and 1420 local links. Fifty-eight packaged runs matched their fixtures and repeated their output |
| `report` on every committed plan at `c452691`, compared below the provenance line | All 98 committed CSVs equal (50230 runs): EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, both EXP-0026 plans, and EXP-0027 to EXP-0032. Also both plans each of EXP-0033, EXP-0034, and EXP-0035, with EXP-0018's and EXP-0029's timelines among them (the timeline code changed) |

**Hashes at `c452691`:** JAR SHA-256 `524e2c21…7b3c42ad`, with
`Chronos-Source-Digest` `728d5c9f…`, the digest EXP-0035 ran with at `55779a9`.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `c452691`, each run under a five-minute limit, all at the first
attempt, with parity `true` in each. The laboratory is unchanged in v1.20.
Nine runs passed as in v1.19's gate:
- without options;
- `expiry=40 maxsessions=1 clients=2`;
- `drift=300 leasevote=on lease=1100 clients=2 reads=lease`;
- `fifo=on clients=2 window=4`;
- `batchreads=on clients=2 window=4 fifo=on`;
- `batchreads=on clients=2`;
- `spares=1 leasevote=on clients=1`;
- `leasevote=on lease=1100 clients=2 reads=lease`;
- `expiry=40 clients=2`.

`maxsessions=1 clients=2` without `expiry=` printed the usage and exited 2.

**Mutation probe** of the integrated code at `52a024f` (the code of `3bc29e1`,
v1.20 with the build audit's test; the commits after it add EXP-0035's record,
datasets, and results), from a clean worktree, with a no-op control that passed
both `test` and `verify` (563 tests). Whole-file mutants, four lists side by
side, each mutant once, under the fail-fast script `probe6.sh`, as in v1.19's
probe. The lanes started at 20:37 UTC on 2026-10-26. The machine restarted
twice: after 912 mutants (about 22:43 UTC), and again after 1214 (about 00:43
UTC on 2026-10-27). Each lane resumed after its last recorded mutant, and the
last finished at 00:50 UTC. The 302 distinct tests named as a first failure
each passed when run alone, first, in a fresh JVM, against the unchanged code.

| Area | Mutants | Killed |
|---|---|---|
| Which commits count: client commands of the leader's own term; no-ops, configurations, registrations, and keep-alives do not; copies and requests of expired sessions do | 11 | 9 |
| The window and the sample: a commit within the window, at the available leader, not tied to `confirmed` | 8 | 8 |
| What forgets a commit: a new term and a crash, and nothing else (not a partition, heal, membership change, recovery, or snapshot) | 10 | 6 |
| Stalls: `stalled_ticks` and `longest_stall`, counted from the first committing tick, a stall open at the end included | 10 | 10 |
| Metrics and series: when the stall columns are reported, the `Series` constants | 3 | 2 |
| The consensus behaviour the load relies on: applies keep up with the commit index, a retry timeout moves the client's guess | 2 | 2 |
| **v1.20 total** (the builder's 23, the plan audit's 5, the build audit's 16) | **44** | **37** |

- **The seven survivors are equivalent,** as the plan and the build audit
  found:
  - `A1` counts an apply only while the replay knows the node as leader. Only
    the available leader's last commit is read, and a leader applies its own
    entries while the replay knows it as leader.
  - `A5` forgets a commit on recovery, not on the crash. A crashed node is
    never available, so the value is not read in between.
  - `B19` and `B12b` count a restored or installed snapshot as a commit. Only
    followers restore or install snapshots, and a follower leads again only in
    a new term, which forgets the commit.
  - `B20` uses `>=` in the own-term check. An applied entry's term is above the
    known term only inside the handler that raises the term, and that handler's
    `RaftState` forgets the commit before the sample.
  - `B02` forgets a commit only on a higher term. Terms never decrease.
  - `B28` adds a `Series` constant before `COMMITTING`. No plan names it, and
    the earlier constants keep their order.

  The build audit ran the four in the middle against an oracle over 956 stories
  and 4704 demo runs each, with no mismatch.

**Regression** at `52a024f`: v1.19's list of 1193, rebuilt against the new
code (`regress_build.py`). Five were re-targeted:
- `C18`, where v1.20 changed the line it mutates, by the scratch script that
  repeats the same character edit, checked by hand;
- four by hand: v1.14's `M1` and `M2` (v1.20 rewrote the switch that reports a
  metric), `C16` (the new-term case now also forgets a commit), and v1.16's
  `M22r`, which swaps two blocks and so cannot be replayed by the script, as in
  every probe since v1.17.

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted | 5 | 5 |
| v1.19's, as its probe ran them | 71 | 69 |
| v1.18's | 47 | 47 |
| v1.17's | 42 | 42 |
| v1.16 back to v1.5 | 1028 | 1014 |

- **No new survivor.** The survivors are v1.19's `B01` and `EQ2`, v1.15's `L4`
  (unreachable in a correct run), and the equivalent mutants recorded before:
  v1.13's `L26r`; v1.12's `L11`; v1.11's `W9`, `R3`, `R22`, `X7`, and `D15`;
  v1.10's `M63`; v1.9's `S26`; v1.8's `T21` and `T25`; and v1.7's `Q17b` and
  `Q18`.
- As before, these were killed by `verify` only:
  - six earlier mutants;
  - v1.17's `M25`;
  - v1.19's `M27` and `M29`.

  `H1` and `H2` were killed by a hang. `C2r` stops the test runner while it
  registers the cases.

## v1.19 sessions gate — 2026-10-26 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64. The machine restarted twice between the integration and the
gate; the scratch space and the repository survived.

**Source:** clean `001e124`, checked out in a separate `git worktree`. It
contains, after v1.18's gate:
- the correction of ADR-0022's floor for keep-alives `a7892a3`, found while
  planning v1.19;
- ADR-0030 `8521b56`; the code from `69735e4` to `9c57e73`, the notes `7b1406d`
  and the builder's probe line `fe80231`; the build audit's tests `4ba6549` and
  the refusal of a script's own bound `3aa6bcb`;
- EXP-0034's pre-registration `17f599d`, its datasets `311817d`, and its
  results `a1a4b34`;
- the test from the probe `a8b6fc3` and the probe record `001e124`.

Tool and sources were unmodified. After the gate, `5061218` corrected a
sentence of v1.18's record (docs only).

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `001e124` | **Passed**, exit 0. 554 passed, 0 failed, 554 total. Architecture rules hold in 96 deterministic-package sources and 11 Swing/AWT sources. 141 Markdown files and 1363 local links. Fifty-seven packaged runs matched their fixtures and repeated their output |
| `report` on every committed plan at `001e124`, compared below the provenance line | All 88 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, both EXP-0026 plans, EXP-0027 to EXP-0032, and both EXP-0033 and EXP-0034 plans (44230 runs) |

**Hashes at `001e124`:** JAR SHA-256 `2035ddbb…886d776`, with
`Chronos-Source-Digest` `540f2ba9…`, the digest EXP-0034 ran with at `17f599d`
(`a8b6fc3` changed a test only).

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `001e124`, each run under a five-minute limit, all at the first
attempt. With `expiry=40 maxsessions=1 clients=2`:
- the recorded header is `# chronos-lab/1 nodes=5 latency=2 timeout=20-40
  heartbeat=8 seed=0 jitter=0 loss=0 expiry=40 maxsessions=1 clients=2`;
- n6 registered as session 2 and n7 as session 3, which evicted n6's session,
  so n6's write `x=2` was answered that its session expired and abandoned,
  and n6 showed `session=expired`; n7's read of `x` was answered `1 @5`;
- the cut of n6, the partition (n5 leading at t=227), the heal, and the
  transfer to n1 at t=267, by which n7's session had expired too; the recorded
  script replayed headlessly to the same view.

`maxsessions=1 clients=2` without `expiry=` printed the usage and exited 2.
The runs with `drift=300 leasevote=on lease=1100 clients=2 reads=lease`, with
`fifo=on clients=2 window=4`, with `batchreads=on clients=2 window=4 fifo=on`,
with `batchreads=on clients=2`, with `spares=1 leasevote=on clients=1`, with
`leasevote=on lease=1100 clients=2 reads=lease`, with `expiry=40 clients=2`,
and without options passed as in v1.18's gate.

**Mutation probe** of the integrated code at `a1a4b34` (the code of `3aa6bcb`,
v1.19 with the build audit's tests and the refusal of a script's own bound;
the commits after it add EXP-0034's record, datasets, and results), from a
clean worktree, with a no-op control that passed both `test` and `verify` (554
tests). Whole-file mutants, four lists side by side, each mutant once, under
the fail-fast script v1.18's probe introduced (`probe6.sh`: the tests stop at
a mutant's first failure, the tests that killed it before tried first; a
mutant that passes every test runs the full `verify`). The lanes started at
21:30 UTC on 2026-10-24; the machine restarted after 868 mutants, and the other
326 ran from 19:11 to about 20:15 UTC on 2026-10-26, each lane resuming after
its last recorded mutant. The 297 distinct tests named as a first failure
each passed when run alone, first, in a fresh JVM, against the unchanged code.

| Area | Mutants | Killed |
|---|---|---|
| The session table: a registration's number, copies, the LRU scan and its ties, eviction before opening, touches by copies and requests | 13 | 11 |
| The server: applying a registration, the duplicate's answer, the peak, snapshots that keep a session's registration and latest index, evicted expiries | 9 | 9 |
| The client: the floor with a keep-alive on its way (step 0), retried registrations keeping their number, retried keep-alives, the retry timer, the hint | 14 | 14 |
| The monitor: one session per open registration, evictions of the least recently used, copies, answers | 8 | 8 |
| Metrics and plans: `metrics retention`, `maxsessions=N` in cluster lines | 10 | 10 |
| The command line, the catalog, the demo, and the laboratory: `retried=on`, `maxsessions=N` and where it is refused, script headers | 17 | 17 |
| **v1.19 total** (the builder's 47, the build audit's 23, and one for the refusal `3aa6bcb` added) | **71** | **69** |

- **The two survivors are equivalent,** as the build audit found: latest
  indexes never tie (each index touches at most one session), so `<` and `<=`
  in the LRU scan pick the same session; and at most the bound's number of
  sessions are open before any index, so one eviction always makes room
  (`while` and `if` agree).
- **Two died by `verify` only,** through the fixture
  `sessions-reregister-retried-maxsessions4.trace`, as the plan expected.

**Regression** at `a1a4b34`, v1.18's list rebuilt against the new code
(`regress_build.py`), 45 re-targeted where v1.19 changed the lines they
mutate: 28 by a scratch script that anchors on a unique line and repeats the
same character edit, each checked by hand, and 17 by hand
(`m119_retarget.py`). v1.19 added `maxSessions` to every `RaftConfig` copy and
to `ClusterShape`, a third field to `SessionPolicy`, and `touch` and
`register` to the session table, so most of them edit those lines.

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted | 45 | 45 |
| v1.18's, as its probe ran them | 47 | 47 |
| v1.17's | 41 | 41 |
| v1.16 back to v1.5 | 989 | 974 |

- **X1** (`RunMetrics` counting keep-alives as requests) was rebuilt by the
  script into code that no longer compiles: v1.19 added a keep-alive case
  that the unguarded case dominates. A compile failure is no kill, so it was
  re-targeted by hand (the keep-alive case counts a request too) and run
  again: killed by a test.
- **One new survivor, now killed:** v1.12's `V20` drops the check that a
  snapshot's session is named by an index it covers. ADR-0030's check on the
  session's latest entry refuses the same snapshot with another message, and no
  test read the message. `a8b6fc3` pins it; against `V20` the test fails.
- **Survivors:** v1.15's `L4`, unreachable in a correct run, and only the
  equivalent mutants recorded before: v1.13's `L26`; v1.12's `L11`; v1.11's
  `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's
  `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- Six earlier mutants and v1.17's `M25` were killed by `verify` only, as
  before; `H1` and `H2` by a hang; `C2r` stops the test runner as it registers
  the cases.

## v1.18 clock-drift gate — 2026-10-24 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64. The machine restarted between the probe and the gate; the
scratch space and the repository survived.

**Source:** clean `5b7a2af`, checked out in a separate `git worktree`. It
contains:
- the correction of ADR-0024's voters' rules `51b3415`, found while planning
  v1.18;
- ADR-0029 `5b8e117` and its index row `46889f3`; the code from `4984838` to
  `090435d` and the build audit's tests `3965cb8`;
- EXP-0033's pre-registration `1a9a001`, its datasets `3753d83`, and its
  record `5886df7`;
- the notes `37eec0e`, the test from the probe `713aa22`, and the probe
  record `5b7a2af`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `5b7a2af` | **Passed**, exit 0. 528 passed, 0 failed, 528 total. Architecture rules hold in 96 deterministic-package sources and 11 Swing/AWT sources. 138 Markdown files and 1315 local links. Fifty-five packaged runs matched their fixtures and repeated their output |
| `report` on every committed plan at `5b7a2af`, compared below the provenance line | All 84 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, both EXP-0026 plans, EXP-0027 to EXP-0032, and both EXP-0033 plans (33430 runs) |

**Hashes at `5b7a2af`:** JAR SHA-256 `743f3155…ef1b3d96`, with
`Chronos-Source-Digest` `c7b5deee…`, the digest EXP-0033 ran with at
`1a9a001` (the digest covers `src/main/java` only, and `713aa22` changed a
test; corrected 2026-10-26, the first version of this record said the digests
differed); EXP-0033's datasets regenerate unchanged here, as every other
committed dataset does.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `5b7a2af`, each run under a five-minute limit, all eight at the
first attempt. With `drift=300 leasevote=on lease=1100 clients=2
reads=lease`:
- the recorded header is `# chronos-lab/1 nodes=5 latency=2 timeout=20-40
  heartbeat=8 seed=0 jitter=0 loss=0 drift=300 leasevote=on lease=1100
  clients=2 reads=lease`;
- n4 led at t=41; its inspector showed `clock=60 rate=1194 lease=71` at
  t=51, and n1's clock row `38 at 758/1000`;
- the clock control set n4 to 500/1000 (`clock=65 rate=500 lease=79` at
  t=61); n7's lease read of `x` was answered `1 @2`;
- the partition, the heal (n1 leading at t=177), and the transfer to n2 at
  t=187; the recorded script replayed headlessly to the same view.

The runs with `fifo=on clients=2 window=4`, with `batchreads=on clients=2
window=4 fifo=on`, with `batchreads=on clients=2`, with `spares=1
leasevote=on clients=1`, with `leasevote=on lease=1100 clients=2
reads=lease`, with `expiry=40 clients=2`, and without options passed as in
v1.17's gate.

**Mutation probe** of the integrated code at `3753d83` (the code of `37eec0e`;
the commits after it add EXP-0033's datasets and record and the notes), from a
clean worktree, with a no-op control that passed both `test` and `verify` (528
tests). Whole-file mutants, four lists side by side, each mutant once. The
builder's mutants, written against its own branch, were rebuilt for the
integrated code (`regress_build.py`); all applied.

- **Two probe scripts.** 343 mutants ran from 15:30 to 18:10 UTC as before
  (`probe5.sh`: the whole test suite under a 300-second limit, then `verify`
  for a survivor under 600 seconds). Under a load near 20 on four cores this
  was too slow, so the other 780, and `M63` again (below), ran from 18:14 to
  about 20:45 UTC under
  `probe6.sh`, a scratch script that is not committed. It compiles the sources
  as `tools/Chronos.java` does (`javac --release 25 -Xlint:all -Werror`) and
  stops a mutant's tests at the first failure, trying first the tests that
  killed the same mutant in an earlier probe. A mutant that passes every test
  runs the full `verify` as before, now under 1200 seconds.
- **The fast script changes no verdict.** On seven mutants already run by the
  first script, and on the control, it gave the same verdicts. The 224
  distinct tests it named as a first failure each passed when run alone,
  first, in a fresh JVM, against the unchanged code: no kill depends on test
  order.
- **One verdict of the first script was wrong:** v1.10's `M63` read "killed by
  `verify` only" because its `verify` hit the 600-second limit under the load
  (the log ends after the docs check). Run again under the second script, it
  survives, as in every earlier round.

| Area (plan section f) | Mutants | Killed |
|---|---|---|
| Step 0, the voters' rules of `51b3415`: the refusal under the vote lease alone and under PreVote, the contact on recovery with and without a lease | 4 | 4 |
| The lease's start: from the first reply, on one reply | 2 | 2 |
| Seeded drift in the network: the clock domain, the draw bound, the trace, draws without clocks, `setRate`, validation, drift after the start, the count of calls | 8 | 8 |
| Which clocks drift: clients exact, spares too | 2 | 2 |
| `metrics clocks`: overlaps, the first leader's rank, the spread, clients among servers, the newest term | 8 | 8 |
| The drift demo: the targets, the absolute rate, the range check and its rounding, the floor of one | 5 | 5 |
| Trace and lab-script headers carrying the drift | 3 | 3 |
| Plans: the `drift=` condition, all or none, the column, groups, bar and line charts | 7 | 7 |
| The command line and the catalog: `drift=`, `clock=` (first or last wins, passed on), the flood demo, the rate check | 8 | 8 |
| **v1.18 total** | **47** | **47** |

All 47 died by `test`.

**Regression** at `3753d83`, the earlier mutants rebuilt against the new code,
seven re-targeted by hand (`m118_retarget.py`) where v1.18 changed the lines
they mutate, run in the same four lists after the new mutants:

| Earlier mutants | Mutants | Killed |
|---|---|---|
| Re-targeted (the snapshot's recovery, the lease's flag and timing, the spares key, the clock, the refusal order) | 7 | 7 |
| v1.17's, as its probe ran them | 42 | 42 |
| v1.16 back to v1.5, as v1.17 ran them | 1026 | 1011 |

- **One new survivor, now killed:** v1.13's `D11` removes the command line's
  check that a drift demo's rate is 1 to 4000. v1.18's `requireRate` refuses
  the same rates with another message, and no test read the message. `713aa22`
  pins the command line's message for rates 0 and 4001; against `D11` the test
  fails, at the unchanged code it passes.
- **Survivors:** v1.15's `L4`, unreachable in a correct run, and only the
  equivalent mutants recorded before: v1.13's `L26`; v1.12's `L11`; v1.11's
  `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's
  `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- Six earlier mutants and v1.17's `M25` were killed by `verify` only, as in
  v1.17's round. Three were killed by a hang (`T24` under the first script;
  `H1` and `H2` under the second); `T12` and `T35`, hangs before, now fail a
  test before the test that hangs. One (`C2r`) makes a test class's
  initializer throw, which stops the test runner as it registers the cases.

## v1.17 FIFO-order gate — 2026-10-24 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `9627856`, checked out in a separate `git worktree`. It
contains:
- ADR-0028 `8bb1885`; the values `85544ca`, the client `61735ee`, the leader
  `dc183dd`, the monitor `48e05ad`, the demo `644e710`, FIFO order across the
  program `e5795fd`, and the tests from the builder's probe `03a26cd` and the
  build audit `d80d32e`;
- EXP-0032's pre-registration `5c82599`, its datasets `93e4970`, and its
  record `011afc7`;
- the notes `68fa98d` and the probe record `9627856`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `9627856` | **Passed**, exit 0. 506 passed, 0 failed, 506 total. Architecture rules hold in 96 deterministic-package sources and 11 Swing/AWT sources. 135 Markdown files and 1272 local links. Fifty-two packaged runs matched their fixtures and repeated their output |
| `report` on all twenty-six committed plans at `9627856`, compared below the provenance line | All 80 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, both EXP-0026 plans, EXP-0027 to EXP-0031, and EXP-0032 (28630 runs) |

**Hashes at `9627856`:** JAR SHA-256 `4710dcde…edf3aaa`, with
`Chronos-Source-Digest` `2051baff…`, the digest EXP-0032 ran with at
`5c82599`; its datasets regenerate unchanged here, as every other committed
dataset does.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `9627856`, each run under a five-minute limit, all seven at the first
attempt. With `fifo=on clients=2 window=4`:
- the recorded header is `# chronos-lab/1 nodes=5 latency=2 timeout=20-40
  heartbeat=8 seed=0 jitter=0 loss=0 clients=2 window=4 fifo=on`;
- the client n6 wrote `x=2` and n7's read of `x` was answered `2 @3`;
- n6 wrote `y=1` and was cut off at once, so the request was lost; healed, it
  wrote `y=2`, which named `y=1` (`after=2`), and at t=76 the event log
  showed `RequestHeld[request=n6#3, floor=2, after=2]` at n1, with both
  writes outstanding in the inspector;
- once `y=1` was retried both completed, and the leader's log held `y=1`
  before `y=2`;
- the partition, the heal (n3 leading at t=232), and the transfer to n4 at
  t=242; the recorded script replayed headlessly to the same view.

With `batchreads=on clients=2 window=4 fifo=on` the same steps gave the same
views, the header carrying `batchreads=on` too. The runs with `batchreads=on
clients=2`, with `spares=1 leasevote=on clients=1`, with `leasevote=on
lease=1100 clients=2 reads=lease`, with `expiry=40 clients=2`, and without
options passed as in v1.16's gate.

**Mutation probe** of the integrated code at `011afc7` (the code of `d80d32e`;
the commits between them add EXP-0032 and its plan's name in a test list),
from a clean worktree, with a no-op control that passed both `test` and
`verify` (506 tests). Whole-file mutants ran as for v1.16 (`probe5.sh`, a
300-second limit on `test`), four lists side by side, each mutant once, from
06:27 to 09:43 UTC. The builder's mutants, written against its own branch,
were rebuilt for the integrated code (`regress_build.py`); all forty applied.

| Area (plan section f) | Mutants | Killed |
|---|---|---|
| The hold condition and `holds`: the log scan, the state machine, identities (items 1–4) | 5 | 5 |
| `Sessions.done`: the floor and the registered branch (5) | 2 | 2 |
| Release and replacement: the cascade, the key, a newer copy (6–8) | 3 | 3 |
| Refusing held writes on a step-down or a transfer, the hint, recovery clearing them (9) | 5 | 5 |
| The client: which write it names, resending in order, the old-session guard and its gate (10–12, 19, 20) | 6 | 6 |
| The values and the policy: FIFO only with exactly-once, the bounds, `identity()` (13, 14, 16) | 7 | 7 |
| The monitor (15) | 3 | 3 |
| The metric and the demo's summary (17, 18) | 2 | 2 |
| Every copy and entry point keeping FIFO order: the lab setup's copies and policy, the script header, the catalog, the command line, the policy's window copy | 7 | 7 |
| The build audit's: a step-down that refuses its held writes but keeps them (`KEEP`); v1.16's `withBatchReads` dropping `fifo` (`LABSETUP8`) | 2 | 2 |
| **v1.17 total** | **42** | **42** |

- **One by `verify` only:** the command line's `pipeline` ignoring `fifo=`,
  caught by the `pipeline-4-fifo.trace` fixture, as in the builder's probe.
- **The builder's survivor** (the registered branch of `Sessions.done`) is
  killed here by S3(d), added for it; the audit's two by S4b and the lab
  merge test.
- **No survivor, so no new test.**

**Regression** at `011afc7`, the earlier mutants rebuilt against the new code
(`regress_build.py`), 38 re-targeted by hand (`m117_retarget.py`) where v1.17
changed the lines they mutate, run in the same four lists after the new
mutants:

| Earlier mutants | Mutants | Killed |
|---|---|---|
| v1.16's, as its probe ran them, 2 re-targeted | 39 | 39 |
| v1.15's, its re-check included, 12 re-targeted | 61 | 60 |
| v1.14, v1.13, v1.12, v1.11, v1.10, v1.9, v1.8, v1.7, v1.6, and v1.5 as v1.16 ran them, 24 re-targeted | 933 | 920 |

- **Re-targeted:** 38 mutants whose lines v1.17 changed: sixteen edit
  `LabSetup`, whose copies now carry a ninth component and whose client
  policy now asks for FIFO order (dropping spares, clients, or the batching
  flag in a copy; a copy ignored; the policy's timeout or mode); three the
  script's header and key list, which now carry `fifo`; and the others lines
  that now carry `after` or a held write: `RequestId`'s identity, order, and
  printing, `ClientRequest`'s printing, the leader's request identity, the
  client's request and its resend after registering, `ClientPolicy`'s window
  copy, the monitor's two identity lines, the pipeline's policy, the command
  line's lab options, and a step-down that now refuses held writes beside its
  transfer target and its reads. All 38 died by `test`.
- **Survivors:** v1.15's `L4`, unreachable in a correct run, and only the
  equivalent mutants recorded before: v1.13's `L26`; v1.12's `L11`; v1.11's
  `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's
  `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- Five were killed by a hang and six by `verify` only, as in v1.16's round.

## v1.16 read-batching gate — 2026-10-24 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `cd91f59`, checked out in a separate `git worktree`. It
contains:
- ADR-0027 `d40d627`; the flag `66526e9`, batching at the leader `51c16f1`,
  the metric `5cd9fb9`, demos and catalog `33c3a47`, the laboratory
  `b78a3f9`, and the tests from the probe and the build audit `585ae42`;
- EXP-0031's pre-registration `6ba504f`, its datasets `b57ab2d`, and its
  record `48680e5`;
- the notes `3811be1`, the status `6a6394f`, and the probe record `cd91f59`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `cd91f59` | **Passed**, exit 0. 473 passed, 0 failed, 473 total. Architecture rules hold in 95 deterministic-package sources and 11 Swing/AWT sources. 132 Markdown files and 1234 local links. Forty-nine packaged runs matched their fixtures and repeated their output |
| `report` on all twenty-five committed plans at `cd91f59`, compared below the provenance line | All 78 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, both EXP-0026 plans, EXP-0027 to EXP-0030, and EXP-0031 (26230 runs) |

**Hashes at `cd91f59`:** JAR SHA-256 `52e1a676…0fd6a56`, with
`Chronos-Source-Digest` `485d59e2…`. EXP-0031 ran at `6ba504f`, whose code
equals this revision's; its datasets regenerate unchanged here, as every
other committed dataset does.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `cd91f59`, each run under a five-minute limit, all five at the first
attempt. With `batchreads=on clients=2`:
- the recorded header is `# chronos-lab/1 nodes=5 latency=2 timeout=20-40
  heartbeat=8 seed=0 jitter=0 loss=0 batchreads=on clients=2`;
- n1 led from t=41; the client n6 wrote `x=2` and n7's read-index read of
  `x` was answered `2 @3` by t=71;
- the partition, the heal (n5 leading at t=167), and the transfer back to n1
  at t=177 as in earlier walkthroughs;
- the recorded script replayed headlessly to the same view.

The runs with `spares=1 leasevote=on clients=1`, with `leasevote=on
lease=1100 clients=2 reads=lease`, with `expiry=40 clients=2`, and without
options passed as in v1.15's gate.

**Mutation probe** of the integrated code at `48680e5` (the code of `3811be1`;
the commits between them change notes only), from a clean worktree, with a
no-op control that passed both `test` and `verify` (473 tests). Whole-file
mutants ran as for v1.15 (`probe5.sh`, a 300-second limit on `test`), four
lists side by side, each mutant once, from 03:29 to 06:11 UTC.

| Area | Mutants | Killed |
|---|---|---|
| The builder's mutants (plan section f), rebuilt for the integrated code (`regress_build.py`) | 35 | 35 |
| Three of them re-targeted by hand, where the build audit's simpler re-check changed their lines (17, 19, 22) | 3 | 3 |
| The build audit's unsafe join: a read served in the tick its round went out joins that round | 1 | 1 |
| **v1.16 total** | **39** | **39** |

- **Mutant 18** of the builder's probe (the re-check also without batching),
  equivalent there, has no counterpart: the simpler re-check runs only while
  batching, inside the condition that decides whether a read waits.
- **The builder's two survivors** (5a, 8b) are killed here by T13 and T14,
  which were added for them; the audit's join by T15.
- **No survivor, so no new test.** The echo correction (`948ca4c`) was
  probed when it was made (v1.14's section below).

**Regression** at `48680e5`, the earlier mutants rebuilt against the new code
(`regress_build.py`), 16 re-targeted by hand (`m116_retarget.py`) where v1.16
changed the lines they mutate, run in the same four lists after the new
mutants:

| Earlier mutants | Mutants | Killed |
|---|---|---|
| v1.15's, its re-check included, 1 re-targeted | 61 | 60 |
| v1.14, v1.13, v1.12, v1.11, v1.10, v1.9, v1.8, v1.7, v1.6, and v1.5 as v1.15 ran them, 15 re-targeted | 933 | 920 |

- **Re-targeted:** sixteen mutants whose lines v1.16 changed: every copy in
  `RaftConfig` now carries the batching flag (seven mutants dropping or
  ignoring a field in a copy), the lab script's key list and lease header, the command line's
  lab options (two), the cluster shape's copy, the lease metrics' group, the
  name's lease suffix, the entries metric, and recovery clearing the reads.
  All sixteen died by `test`.
- **Survivors:** v1.15's `L4`, unreachable in a correct run, and only the
  equivalent mutants recorded before: v1.13's `L26`; v1.12's `L11`; v1.11's
  `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's
  `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- Five were killed by a hang and six by `verify` only, as in v1.15's round.

## v1.15 lab-membership gate — 2026-10-24 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `4f3cf65`, checked out in a separate `git worktree`. It
contains:
- ADR-0026 `d902dfd`, and the membership controls `a187de7`;
- EXP-0030's pre-registration `478a5d2`, its datasets `8dcaa4b`, and its
  record `8b5af60`;
- the notes `60ef132`, the probe's fixes and tests `98fd4e2`, and the probe
  record and status `4f3cf65`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `4f3cf65` | **Passed**, exit 0. 454 passed, 0 failed, 454 total. Architecture rules hold in 95 deterministic-package sources and 11 Swing/AWT sources. 129 Markdown files and 1197 local links. Forty-six packaged runs matched their fixtures and repeated their output |
| `report` on all twenty-four committed plans at `4f3cf65`, compared below the provenance line | All 76 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, both EXP-0026 plans, EXP-0027, EXP-0028, EXP-0029, and EXP-0030 (25030 runs) |

**Hashes at `4f3cf65`:** JAR SHA-256 `751f599a…9a15f20`, with
`Chronos-Source-Digest` `a17d24c7…`. EXP-0030 ran at `478a5d2`, before the
probe's fixes; its datasets regenerate unchanged here, as every other
committed dataset does.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `4f3cf65`, each run under a five-minute limit, all four at the first
attempt. With `spares=1 leasevote=on clients=1`:
- n1 led from t=41; the client n7 wrote `x=2` and read `x`, answered `2 @3`;
- the partition, the heal, and the transfer back to n1 as in earlier
  walkthroughs;
- Add to cluster with the spare n6 selected: at t=197 the leader's membership
  was n1 to n6, and n6 was no longer drawn outside;
- Remove from cluster with n2 selected: at t=207 the membership was n1, n3,
  n4, n5, n6; n2 was drawn with the dashed ring and the legend's "outside"
  entry, its members row still listing itself (it had not yet received the
  entry removing it), with Add to cluster enabled and Remove from cluster
  disabled;
- the recorded script (`add n1 n6`, `remove n1 n2`) replayed headlessly to the
  same view.

The runs with `leasevote=on lease=1100 clients=2 reads=lease`, with
`expiry=40 clients=2`, and without options passed as in v1.14's gate.

**Mutation probe** of the new code at `8b5af60`, from a clean worktree, with a
no-op control that passed both `test` and `verify` (454 tests). Whole-file
mutants ran as for v1.14 (`probe5.sh`, a 300-second limit on `test`), four
lists side by side, each mutant once.

| Area | Mutants | Killed |
|---|---|---|
| The setup (numbering, the topology, every copy keeping the spares, validation) | 14 | 13 |
| The script (the header field, the two lines, their arity, the nodes they name) | 10 | 9 |
| The actions' lines | 2 | 2 |
| The session (each line's input and recipient, refusals, the cluster with spares, what clients know) | 9 | 9 |
| The read model (the memberships, the rule for "outside", their order) | 8 | 5 |
| The inspector and the canvas (the members row, the dashed ring, the legend) | 6 | 4 |
| The controller and the panel (which control is enabled, the message without a leader, the buttons) | 10 | 8 |
| The command line and the catalog | 3 | 3 |
| **v1.15 total** | **62** | **53** |

- **Rules enforced twice over (2).** The views re-sorted members that
  `Membership` already keeps sorted (`N1`, `V1`). `98fd4e2` removed the sorts;
  the Javadoc says whose order it is.
- **Tests were missing (6),** each checked against its mutant rebuilt for the
  new code (`98fd4e2`):
  - a lease bound's copy of a setup keeping the spares (`S10`);
  - an unknown server in a `remove` line (`C10`), and an unknown recipient in
    either line;
  - the leader's own membership counting a server between its configuration's
    append and its commit (`V3`): the earlier check came after the commit, when
    the leader's membership and the committed one agree;
  - the legend's rule for the dashed ring, never or always shown (`K2`, `K3`),
    now `ClusterCanvas.legendShowsOutside`, tested with and without a spare;
  - the controls' message when no server leads (`L7`).
- **Unreachable in a correct run (1):** `L4` allows Remove from cluster in a
  failed run. A run fails only when a node's callback throws, which no correct
  run does; every control has the same guard, and none of them is tested.
- **Re-check** at `98fd4e2`: the six above rebuilt for the new code, and one
  more (an `add` line naming only its server), all died by `test`.

**Regression** at `8b5af60`, the earlier mutants rebuilt against the new code
(`regress_build.py`), 15 re-targeted by hand (`m115_retarget.py`) where v1.15
changed the lines they mutate, run in the same four lists after the new
mutants (a container restart stopped them after 493; the other 440 ran from
the same worktree afterwards):

| Earlier mutants | Mutants | Killed |
|---|---|---|
| v1.14's, its re-check included, 2 re-targeted; `C11` dropped, its filter removed at `137a667` | 27 | 27 |
| v1.13, v1.12, v1.11, v1.10, v1.9, v1.8, v1.7, v1.6, and v1.5 as v1.14 ran them, 13 re-targeted | 906 | 893 |

- **Re-targeted:** thirteen lab mutants whose lines v1.15 changed (the setup's
  topology, numbering, and copies, the script's node check and window field,
  the session's cluster, the view's applied count and lease, and the catalog's
  size rule), and v1.14's two window mutants, whose line `137a667` changed. All
  fifteen died by `test`.
- **Survivors:** only the equivalent mutants recorded before: v1.13's `L26`;
  v1.12's `L11`; v1.11's `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`;
  v1.9's `S26`; v1.8's `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- Five were killed by a hang and six by `verify` only, as in v1.14's round.

## v1.14 confirmed-leader gate — 2026-10-23 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `ae2a5a1`, checked out in a separate `git worktree`. It
contains:
- ADR-0025 `c41c49e`, and the confirmed series `eaf8398`;
- EXP-0029's pre-registration `3d3d029`, its datasets `513914e`, and its
  record `6269a95`;
- the notes `5c53d4e`, the probe's filter removal and tests `137a667`, the
  echo correction `948ca4c`, and the probe record and status `ae2a5a1`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `ae2a5a1` | **Passed**, exit 0. 449 passed, 0 failed, 449 total. Architecture rules hold in 95 deterministic-package sources and 11 Swing/AWT sources. 126 Markdown files and 1164 local links. Forty-five packaged runs matched their fixtures and repeated their output |
| `report` on all twenty-three committed plans at `ae2a5a1`, compared below the provenance line | All 74 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, both EXP-0026 plans, EXP-0027, EXP-0028, and EXP-0029 (24430 runs) |

**Hashes at `ae2a5a1`:** JAR SHA-256 `9011cf80…8b911bae7e`, with
`Chronos-Source-Digest` `aa21af19…`. EXP-0029 ran at `3d3d029`, before the
probe's filter removal and the echo correction; its datasets regenerate
unchanged here, as every other committed dataset does.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `ae2a5a1`, each run under a five-minute limit, all three at the
first attempt. With `leasevote=on lease=1100 clients=2 reads=lease`, n1 led
from t=41 with a lease to 61 at t=51; the clock control halved its rate (at
t=61 its clock read 56 and its lease ran to 69); n7's lease read answered
`1 @2` concurrently with n6's write; the partition, the heal, the transfer,
and the headless replay of the recorded script gave the same view. The runs
with `expiry=40 clients=2` (both sessions expired, as in v1.12's gate) and
without options passed too. The window has no `confirmed` view: v1.14
changed no laboratory code.

**Mutation probe** of the new code at `6269a95`, from a clean worktree, with a
no-op control that passed both `test` and `verify` (448 tests). Whole-file
mutants ran as for v1.13 (`probe5.sh`, a 300-second limit on `test`), four
lists side by side, each mutant once.

| Area | Mutants | Killed |
|---|---|---|
| The confirmed series (what counts as heard: the reply's kind, its term, votes, refusals, sender and receiver; the window; the majority; what a new term and a crash forget; the sample; the first confirmed tick) | 23 | 21 (1 by `verify` only) |
| Reporting only where asked (`TimeMetric.reported`, the runner's summary and header) | 4 | 4 |
| The window's source (`RaftCluster.config()`) | 1 | 1 |
| **v1.14 total** | **28** | **26** |

- **A rule enforced twice (1).** `C11` let servers outside the leader's
  membership count as heard. It survived because `Membership.isMajority`
  counts members only. `137a667` removed the timeline's own filter, and the
  Javadoc says where the rule lives.
- **A test was missing (1).** `C13` took the majority of every server in the
  cluster instead of the leader's own membership. No test had a leader whose
  membership is smaller than the cluster; a spare's reply and a member's, one
  tick apart, now show the difference (`137a667`).
- **Killed by `verify` only (1), given a unit test:** `C14` took the window
  from the maximum election timeout; the confirmed timeline fixture caught it.
  A unit test now shows a run's window is its minimum election timeout, which
  differs from the maximum under loss.
- **Re-check** at `137a667`, `C13` and `C14` rebuilt for the new code: both
  died by `test` (2 and 1 failures).

**Regression** at `6269a95`, the earlier mutants rebuilt against the new code
(`regress_build.py`), run in the same four lists after the new mutants:

| Earlier mutants | Mutants | Killed |
|---|---|---|
| v1.13's, its re-check included, 3 re-targeted | 105 | 104 |
| v1.12, v1.11, v1.10, v1.9, v1.8, v1.7, v1.6, and v1.5 as v1.13 ran them, 1 re-targeted | 801 | 789 |

- **Ten of v1.13's were dropped:** they mutated the lease code as it stood at
  `2a8989f`, which `e298113` restructured, and v1.13's twelve re-check
  mutants, included above, cover the same rules in the new structure.
- **Survivors:** only the equivalent mutants recorded before: v1.13's `L26`;
  v1.12's `L11`; v1.11's `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`;
  v1.9's `S26`; v1.8's `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- Five were killed by a hang and six by `verify` only, as in v1.13's round.

**After the probe:** the v1.16 planning pass found that a server refusing an
`AppendEntries` of an earlier term echoed its probe round in its own, newer
term. Rounds restart after a crash, so that echo could have confirmed a read
or extended a lease of the same server leading again. `948ca4c` removed the
echo from that refusal and corrected ADR-0018's rule. Two golden traces
changed in print only, and all 74 committed CSVs (24430 runs) regenerated
unchanged before the commit. A mutant restoring the echo fails
`RaftNodeTest.followersEchoTheProbeOnlyInATermTheyAccept`.

## v1.13 lease-read gate — 2026-10-23 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `701a0fb`, checked out in a separate `git worktree`. It
contains:
- ADR-0024 `d2237f2`, and clocks per node, lease reads in the server, the
  demo and metrics, and the laboratory (`8445f2e`, `1387047`, `5faf1f8`,
  `df1a462`);
- EXP-0028's pre-registration `d2e2412`, its datasets `fcba035`, and its
  record `2a8989f`;
- the notes `e298291`, the lease rules in one place `e298113`, the probe's
  tests (`610482d`, `717fe1f`), and the probe record and status `701a0fb`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `701a0fb` | **Passed**, exit 0. 445 passed, 0 failed, 445 total. Architecture rules hold in 95 deterministic-package sources and 11 Swing/AWT sources. 123 Markdown files and 1129 local links. Forty-four packaged runs matched their fixtures and repeated their output |
| `report` on all twenty-two committed plans at `701a0fb`, compared below the provenance line | All 69 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, both EXP-0026 plans, EXP-0027, and EXP-0028 (22430 runs) |

**Hashes at `701a0fb`:** JAR SHA-256 `d3778096…46a52e95`, with
`Chronos-Source-Digest` `d4a3c6fb…`. EXP-0028 ran at `d2e2412`, before the
probe moved the lease's rules into one place; its datasets regenerate
unchanged here, as every other committed dataset does.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `701a0fb`, each run under a five-minute limit. With `leasevote=on
lease=1100 clients=2 reads=lease`:
- n1 led from t=27; at t=51 the inspector showed its clock at 51, rate 1000,
  and its lease until 61;
- the Set clock control halved n1's clock: at t=61 it read 56, rate 500, the
  lease until 69 in its own ticks;
- n6 wrote `x=2` while n7 read `x` under the lease, at the same tick: the read
  was answered at t=65 with `1 @2`, before the write completed at t=69, so the
  two were concurrent and either value was linearizable (the replay's
  monitor: `invariants=ok`);
- the partition, the heal, and the transfer as in earlier walkthroughs, and
  the recorded script (with its `clock n1 500` line) replayed headlessly to
  the same view.

The runs with `expiry=40 clients=2` and without options passed too. All three
passed at the first attempt: the clicks on Play that were lost in v1.11 and
v1.12 have not recurred since the walkthrough stopped moving its window.

**Mutation probe** of the new code at `2a8989f`, from a clean worktree, with a
no-op control that passed both `test` and `verify` (440 tests). Whole-file
mutants ran as for v1.12 (`probe5.sh`, a 300-second limit on `test`), four
lists side by side, each mutant once.

| Area | Mutants | Killed |
|---|---|---|
| The clock (`NodeClock`: readings, due ticks, changes of rate) | 9 | 7 |
| The network (readings for nodes, timers in their ticks, the clock fault, its trace line) | 11 | 11 |
| The configuration and cluster lines (`leaseBound`, `leaseTicks`, validation) | 7 | 7 |
| The lease in the server (rounds, echoes, the lease's start and end, serving, giving up, clearing) | 29 | 15 |
| The log's time (the later-of stamp, the snapshot's time) | 3 | 3 |
| Values (`QueryReply`, `QueryAnswered`, `Snapshot`, `RaftClient`, `NodeView`) | 10 | 9 |
| Metrics (`metrics lease`) | 3 | 3 |
| The demo, the catalog, and the command line | 15 | 15 (1 by `verify` only) |
| The laboratory (setup, script, session, view, inspector, controller, panel) | 16 | 14 |
| **v1.13 total** | **103** | **84** |

- **Rules enforced twice over (7).** The lease was cleared on stepping down,
  on recovery, and on becoming leader; given up by a flag and by zeroing its
  end, with the extension guarded too; and the role and bound were checked
  both in the accessor and in `holdsLease`. Removing one copy changed no
  test (`L10`, `L13`, `L15`, `L25`). The lease end's `Math.max` (`L7`; the
  lease never shrinks, since echoes only grow and older starts are pruned),
  the read index a lease read set but never used (`L23`), and a clamp in
  `NodeClock.tickAt` that the clamp to now covered (`K9`) were redundant too.
  `e298113` removed them: becoming leader clears the lease, and `leaseEnd()`
  is the one predicate.
- **Tests were missing (10),** each checked against its mutant rebuilt for
  the new code:
  - **the server:** a late echo of an earlier round replacing a later one
    (`L4`); a lease read answered before the term's first commit (`L20`), or
    after it by a new round instead of the lease (`L21`); the lease not
    cleared, or its surrender kept, when a leader is elected again (`L14`,
    `L16`, which the clear on stepping down had masked); the accessor's role
    check (`L24`; a former leader showed its old lease);
  - **the clock:** a due tick before now (`K4`; no path reaches it, but it is
    `tickAt`'s contract);
  - **the laboratory:** a lease shown for a crashed leader (`B9`), the clock
    control offered for a client (`B12`), and the view's checks on clocks and
    leases (`V10`).
- **Killed by `verify` only (1), given a unit test:** the cut taking n1
  instead of the server leading at t=79 (`D1`).
- **Equivalent (2):** finding an echoed round's start by floor or ceiling
  (`L8`; every round a reply can echo has a start, since a ReadIndex round is
  followed at once by a broadcast round whose number the messages carry; the
  code now looks the round up directly), and pruning one start more (`L26`;
  the pruned start could only give back the lease end already held).
- **Re-check** at `610482d` against the final code: the ten above, `D1`, and
  five more written for the new structure (a transfer that keeps the lease, a
  lease that holds at its end, one never renewed, the accessor without the
  surrender, and a clear that keeps the echoes) all died by `test`, except the
  last. It survived: becoming leader clears the echoes, but no test showed
  why. A recovered leader's rounds count from 1 again, so an echo from before
  its crash would stretch its lease; a test added at `717fe1f` kills it.

**Regression** at `2a8989f`, the earlier mutants rebuilt against the new code
(`regress_build.py`), 25 re-targeted by hand (`m113_retarget.py`) where v1.13
changed the code around them, run in the same four lists after the new
mutants:

| Earlier mutants | Mutants | Killed |
|---|---|---|
| v1.12's, 8 re-targeted | 139 | 138 |
| v1.11, v1.10, v1.9, v1.8, v1.7, v1.6, and v1.5 as v1.12 ran them, 17 re-targeted | 662 | 651 |

- **One newly equivalent:** v1.12's `L11-inspector-rows-for-servers` sizes the
  inspector by the server's fields alone. Since v1.13 a server shows nine
  fields and a client eight, so the larger of the two is the server's.
- The other eleven survivors are the equivalent mutants recorded before:
  v1.11's `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's `S26`;
  v1.8's `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- Five were killed by a hang and six by `verify` only, as in v1.12's round.
- **One kill reads like a broken mutant and is not.** The probe script
  reported v1.10's `C2-lease-switch-ignored` (`withVoteLease` ignoring its
  switch) as a compile failure. It compiled; the test runner stopped in
  `LeaseReadTest`'s initializer, whose lease configuration the mutant made
  invalid, so no summary line was printed. It counts as killed by `test`.

## v1.12 session-expiry gate — 2026-10-23 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `18ae3b0`, checked out in a separate `git worktree`. It
contains:
- ADR-0023 `ccf2165`, and session expiry in the server, the client, the demo
  and metrics, and the laboratory (`d581c18`, `0d45061`, `d3a78e2`,
  `5a6d3a6`);
- EXP-0027's pre-registration `6b53753`, its datasets `8f8a86c`, and its
  record `b1b6e50`;
- the notes `82dd122`, the probe's tests (`b665a85` to `20bd470`), and the
  probe record and status `18ae3b0`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `18ae3b0` | **Passed**, exit 0. 419 passed, 0 failed, 419 total. Architecture rules hold in 94 deterministic-package sources and 11 Swing/AWT sources. 120 Markdown files and 1093 local links. Forty-one packaged runs matched their fixtures and repeated their output |
| `report` on all twenty-one committed plans at `18ae3b0`, compared below the provenance line | All 67 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, both EXP-0026 plans, and EXP-0027 (19430 runs) |

**Hashes at `18ae3b0`:** JAR SHA-256 `f74b83be…acce367dc`, with
`Chronos-Source-Digest` `184fa597…`, the digest EXP-0027 ran with: the probe
added tests only.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `18ae3b0`. With `expiry=40 clients=2`:
- both clients registered (sessions 2 and 3), n6 wrote `x=2`, and n7 read
  `x`, answered `2 @5`;
- n6, cut off alone from t=71 to t=121, longer than the timeout, showed its
  session expired;
- n7 lost its session too while n1 and n2 were cut off, though it stayed on
  the majority's side: its keep-alives went to n1 and n2, which it still
  guessed at, and are not retried, so the new leader n5 expired it at index
  13 (t=192). This is §6.3's "expired too soon", as in EXP-0027; the replay of
  the recorded script shows it;
- the recorded script replayed headlessly to the same view.

The runs without clients and with `clients=2` alone passed too.
- **Two failed attempts first.** The first two runs with `expiry=40
  clients=2` stopped with "Play did not start after three clicks": the clicks
  were lost before the window took them, the harness race noted for v1.11.
  The window itself had opened normally (its first screenshot). The third
  run passed, matching the walkthrough of `5a6d3a6` state for state, with
  tick counts one apart from Play's real-time duration.
- **A failure left the JVM running.** After the exception the window stayed
  open, so the gate script never reached its second walkthrough and was
  stopped at the session's one-hour limit for a background command. The
  walkthroughs then ran one by one, each under a five-minute limit.

**Mutation probe** of the new code at `b1b6e50`, from a clean worktree, with a
no-op control that passed both `test` and `verify` (418 tests). Whole-file
mutants ran as for v1.11 (`probe5.sh`, a 300-second limit on `test`), four
lists side by side, each mutant once.

| Area | Mutants | Killed |
|---|---|---|
| Sessions (registered sessions, the verdict, expiry, snapshots, `clear`) | 16 | 14 |
| The server (registration, entry times, expiry before apply, the expired answer, compaction) | 19 | 19 |
| The client (registration, keep-alives, the guess, stopping, registering again) | 29 | 28 (2 by `verify` only) |
| `RaftInvariants` (the session checks, recovery, snapshots) | 11 | 9 |
| Values (`RegisterClient`, `RegisterReply`, `SessionExpired`, `SessionPolicy`, `LogEntry`, `EntryApplied`, `RequestId`, `ClientRequest`, `ClientReply`, `RaftConfig`, `Snapshot`) | 25 | 25 |
| Metrics, plans, and cluster lines (`metrics expiry`, `expiry=T`) | 16 | 15 (1 by `verify` only) |
| The demo, the catalog, and the command line | 12 | 12 (1 by `verify` only) |
| The laboratory (setup, script, view, inspector, canvas, command line) | 11 | 11 |
| **v1.12 total** | **139** | **133** |

- **One mutant did not compile.** `C14-keepalive-reply-unmatched` replaced a
  guard with the constant `false`, which `javac` rejects in a case label. It
  was rebuilt with a guard no reply meets (`reply.sequence() < 0`) and run at
  `20bd470`; tests killed it. It is counted as killed above, from that run.
- **Tests were missing (6).** Each new test was checked against its mutant:
  - **sessions:** a duplicate not counted as activity (`S4`), and `clear`
    keeping registered sessions (`S16`; no test recovered a server while a
    registered session was open there);
  - **the client:** an unanswered keep-alive moving a guess that a refusal had
    already moved (`C12`);
  - **the monitor:** recovery keeping a node's open sessions (`I8`), and
    expiries kept after their index applied (`I11`; it shows only when
    another server restores a snapshot past that index);
  - **metrics:** the open sessions as the fewest on any member instead of the
    most (`X5`; a crashed member has none).
- **Killed by `verify` only (4), each given a unit test too:** refusal hints
  ignored for a registration (`C7`) and for a keep-alive (`C13`), keep-alives
  counted as requests (`X1`), and the demo's steady client stopping instead of
  registering again (`D5`).
- **Re-check:** at `20bd470`, the final suite killed all ten and the rebuilt
  `C14` by `test` alone. No equivalent mutant was found.

**Regression** at `20bd470`, the earlier mutants rebuilt against the current
code (`regress_build.py`), 55 re-targeted by hand (`m112_retarget.py`) where
v1.12 changed the code around them:

| Earlier mutants | Mutants | Killed |
|---|---|---|
| v1.11's, 21 re-targeted where v1.12 changed the client, the sessions, and the requests | 184 | 179 |
| v1.10, v1.9, v1.8, v1.7, v1.6, and v1.5 as v1.11 ran them, 34 re-targeted | 478 | 472 |

- The eleven survivors are the equivalent mutants recorded before: v1.11's
  `W9`, `R3`, `R22`, `X7`, and `D15`; v1.10's `M63`; v1.9's `S26`; v1.8's
  `T21` and `T25`; and v1.7's `Q17b` and `Q18`.
- Five were killed by a hang and six by `verify` only, as in v1.11's round.
- **The run was interrupted once.** A restart of the session's worker stopped
  it after 53 mutants; the other 609 ran afterwards from the same worktree,
  each list resuming after its last finished mutant. The mutant running at
  the restart in each list ran again from the start.

## v1.11 client-features gate — 2026-10-22 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `c384e04`, checked out in a separate `git worktree`. It
contains:
- ADR-0022 `0e18f6c`, and the client features in the client, the server, the
  monitor, the metrics, the demos, and the laboratory (`b52310d`, `4509dc3`,
  `5d89425`, `4485f62`), with the walkthrough's client options `5884b7e`;
- EXP-0026's pre-registration `314b110`, its datasets `30db84a`, and its
  record `1ab25a4`;
- the notes `f557fc3`, the probe's tests (`dba017b` to `6362485`), the
  testing strategy and handoff `28b74ca`, and the probe record (`03b91e1`,
  `c384e04`).

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `c384e04` | **Passed**, exit 0. 397 passed, 0 failed, 397 total. Architecture rules hold in 87 deterministic-package sources and 11 Swing/AWT sources. 117 Markdown files and 1057 local links. Thirty-eight packaged runs matched their fixtures and repeated their output |
| `report` on all twenty committed plans at `c384e04`, compared below the provenance line | All 65 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, both EXP-0025 plans, and both EXP-0026 plans (17630 runs) |

**Hashes at `c384e04`:** JAR SHA-256 `2b4b8e93…161c2e5a2`, with
`Chronos-Source-Digest` `4f2128fd…`, the digest EXP-0026 ran with: the probe
added tests only.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960, against the
build at `c384e04`. With `clients=2 reads=follower window=2`:
- client n6 wrote `x=2` and client n7 read `x` at its home n2, answered
  `2 @3`;
- the inspector showed n7's fields and operations, and the canvas drew both
  clients under the ring;
- the recorded script replayed headlessly to the same view.

The run without clients passed too, twice each way. The first attempts
failed in the walkthrough, not in the laboratory: its first click on Play,
sent 450 ms after the window opened, was sometimes lost. With or without
clients it then found no Pause button, and the window it left open looked
like a hang. The walkthrough now waits until the window shows and has the
focus. It also checks that Play started, and retries up to three times,
logging any retry; none was needed in the four passing runs. The same race
was there before v1.11; earlier runs passed on timing.

**Mutation probe** of the new code at `1ab25a4`, from a clean worktree, with a
no-op control that passed both `test` and `verify` (395 tests). Whole-file
mutants ran with a 300-second limit on `test` (`probe5.sh`, which keeps only
each mutant's output), four lists side by side, each mutant once. The run
stopped at the session's two-hour limit for a background command with 25
mutants left, all regression; they ran afterwards from the same worktree.

| Area | Mutants | Killed |
|---|---|---|
| The window (slots, timers, outcomes, operations handed in) | 23 | 20 (1 by `verify` only) |
| Follower reads at the client (home, guess, hints) | 6 | 4 |
| The floor (client, request, identity) | 12 | 11 |
| Sessions (the floor rule, snapshots) | 16 | 15 |
| Follower reads at the follower (queue, batch, timer, answers, recovery) | 30 | 23 (1 by `verify` only) |
| Follower reads at the leader (terms, the commit wait, grants, refusals) | 9 | 7 |
| Values (`ReadIndex`, `ReadIndexReply`, `QueryReply`, `ClientPolicy`, `ClientView`) | 14 | 12 |
| `RaftInvariants` (copies with floors, follower reads checked) | 4 | 4 |
| Metrics (finish, reordering, sessions, the busiest server, groups) | 13 | 11 (2 by `verify` only) |
| Demos (`pipeline`, `readers`, `stale-read`, catalog, command line) | 21 | 17 (1 by `verify` only) |
| The laboratory (setup, script, session, view, controller, inspector, canvas) | 36 | 30 |
| **v1.11 total** | **184** | **154** |

The thirty survivors:
- **Tests were missing (25).** Each new test was checked against its mutant.
  A re-check against the final suite killed all 25 and the five killed by
  `verify` only; the five equivalent mutants still survive. Many hid where
  no demo goes:
  - **the client:** an abandoned write's outcome (`W18`), `outcome` past the
    end (`W16`), and a follower reader's guess after a refusal with or
    without a hint (`C2`, `C3`);
  - **values:** a request's order without its floor (`F12`), a null read
    (`V2`), and the largest session as a sum (`S7`; every measured run had one
    client with a session);
  - **the follower:** recovery keeping its request or its reads (`R29`,
    `R30`), a follower without a leader queueing (`R4`), one elected with
    reads queued asking itself (`R24`), and an installed snapshot answering
    nothing (`R27`);
  - **the leader:** a request from an earlier term served (`L1`; the old test
    refused only because the leader had been deposed), and a grant of the
    current commit index instead of the saved one (`L5`);
  - **metrics and demos:** the reordering count over last executions (`X6`,
    caught by an independent pairwise count under at-least-once retries),
    the busiest tie (`D11`), the pipeline summary at n1 (`D5`; at seed 0 n1
    leads), and the size rule for a script with clients (`D17`; the old case
    failed anyway because its read landed on a server);
  - **the laboratory:** setup changes dropping clients (`B9`, `B10`), the
    answer text of an unset key (`B25`), cutting every server off from the
    clients (`B28`), the inspector's abandoned count (`B32`), the clients'
    band (`B36`), and a view's finished count (`V14`).
- **Equivalent, and kept (5):**
  - `W9` and `R22`: a timer that fires with no request. Every path cancels or
    consumes a slot's or the follower's timer before freeing it, and a crash
    cancels timers. Both stay as explicit failures on an invalid state.
  - `R3`: a pre-candidate or a candidate has no leader, so the role check in
    `serveAtFollower` adds nothing to `leader == null`. It stays: it states
    ADR-0022's item 8.
  - `X7`: two distinct writes never first execute at the same index.
  - `D15`: without the stale-read demo's own mode check, the reader's
    `ClientPolicy` refuses a follower mode with the same exception, but a less
    specific message. The check stays for its message.
- **Killed by `verify` only (5), each given a unit test too:** `W6` (a slot
  timer for a window of 1), `R9` (every request in term 1), `X3` and `X4`
  (reads left out of the finish tick), and `D1` (a timeout of 21).

**Regression** at `1ab25a4`, the earlier mutants rebuilt against the current
code (`regress_build.py`):

| Earlier mutants | Mutants | Killed |
|---|---|---|
| v1.10's, two re-targeted (`M21`, `M77`) | 144 | 143 |
| v1.9, v1.8, v1.7, v1.5, and v1.6 as v1.10 ran them; 27 re-targeted where v1.11 rewrote the client, the sessions, and the reads, and five not run | 334 | 329 |

- **Not run (5):** four would now be exact duplicates of new mutants
  (`C3-invoked-each-attempt` is `W14`, `I2` is `I4`, `C3-start-zero` is `V9`,
  `C7-earlier-answers-count` is `W13`). `C17-attempts-kept` mutated a field
  v1.11 removed: attempts now live in each operation's own slot.
- **Two mutants had never compiled.** `S4-executions-count-duplicates` (since
  v1.5: its lambda parameter shadowed a local) and `V8b-extra-fields` (its
  rebuilt line was garbled) failed to compile in every earlier round. Each
  was counted as killed. Both were fixed to valid mutants (`filter(value ->
  true)` and `fields.length < optional`) and run at `1ab25a4`. Tests killed
  both.
- Five were killed by a hang and six by `verify` only. The survivors are the
  equivalent mutants recorded before: v1.10's `M63`, v1.9's `S26`, v1.8's
  `T21` and `T25`, and v1.7's `Q17b` and `Q18`.

## v1.10 membership-change gate — 2026-10-22 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `861433b`, checked out in a separate `git worktree`. It
contains:
- ADR-0021 `3216541`, and the membership changes in the server, the monitor,
  the cluster, the metrics, the interfaces, and the `membership` demo
  (`cec8249`, `2991bd6`, `1bf130c`);
- EXP-0025's pre-registration `83e410c`, its datasets `54b8e3c`, and its
  record `91de82b`;
- the probe's tests `4f15634`, and the notes and probe record `861433b`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `861433b` | **Passed**, exit 0. 369 passed, 0 failed, 369 total. Architecture rules hold in 84 deterministic-package sources and 11 Swing/AWT sources. 114 Markdown files and 1022 local links. Thirty-two packaged runs matched their fixtures and repeated their output |
| `report` on all eighteen committed plans at `861433b`, compared below the provenance line | All 61 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, EXP-0024, and both EXP-0025 plans (15830 runs) |

**Hashes at `861433b`:** JAR SHA-256 `e77cdaa9…26cfb7984`, with
`Chronos-Source-Digest` `3ea93b20…`, the digest EXP-0025 ran with: the probe
added tests only.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960 (at `861433b`,
with the walkthrough taught a `leasevote=on` option afterwards), with the vote
lease on: the header carried `leasevote=on`; n5 led after the partition, and
the transfer from n5 to n1 completed within 10 ticks, its vote requests
flagged `transfer=true` and granted; the recorded script replayed headlessly
to the same view.

**Mutation probe** of the new code at `91de82b`, from a clean worktree, with a
no-op control that passed both `test` and `verify` (367 tests). Whole-file
mutants ran with a 300-second limit on `test` (`probe4.sh`), three lists side
by side, each mutant once.

| Area | Mutants | Killed |
|---|---|---|
| Messages and the lease (the sender check, the lease and its flag, `TimeoutNow`) | 9 | 9 |
| Standing (an empty membership, an outsider, standing again after a message, the timer) | 8 | 7 |
| Following a membership (truncation, installing, compaction, loading, observations) | 16 | 15 |
| Majorities (whom to ask, votes, commitment, CheckQuorum, reads) | 7 | 5 |
| Replies from servers no longer replicated to | 4 | 4 |
| Catch-up (rounds, progress, the timer, the learner) | 15 | 14 |
| Appending and committing the configuration (readiness, the wait for a commit in the term, the change index, stepping down, aborts, recovery) | 16 | 14 |
| Refusals of changes and transfers | 12 | 11 |
| Values (`Membership`, the two changes, `LogEntry`, `EntryApplied`, `RequestVote`, `Snapshot`, `RaftConfig`, `ClusterShape`) | 16 | 16 |
| `RaftInvariants` (legitimacy over a membership, the configuration rule, adoptions, the applied term, final logs over the committed membership) | 12 | 12 |
| `RaftCluster` (convergence, bootstraps, spares) | 6 | 5 |
| `Timeline` and `RunMetrics` | 8 | 7 |
| Interfaces (`MembershipScenario`, `ScenarioCatalog`, `ChronosApplication`, `RaftReport`, `LabScript`) | 15 | 15 (1 by `verify` only) |
| **v1.10 total** | **144** | **134** |

The ten survivors:
- **Tests were missing (9).** Each new test was checked against its mutant;
  all nine were killed, each by the test written for it.
  - `M10`: an empty membership standing. No leader can make one, but an
    initial log can hold one.
  - `M39` and `M40`: CheckQuorum and ReadIndex confirmations counting any
    server, the leader included; no test had a leader outside its own
    membership. A leader removing itself now hears from one of the two members
    left: it neither answers the read nor survives the check.
  - `M84`: removing one of two members refused as the last; only a single
    member had been tested.
  - `M77`: a recovery keeping the change in progress; no test crashed a leader
    in the middle of a change. The only member, leading again after a
    recovery, now starts another.
  - `M48`: a ready learner's progress restarting the cancelled catch-up timer,
    whose firing then fails; no learner had progressed while the
    configuration waited for a commit.
  - `M23`: the same membership, from a later snapshot, not observed again; the
    monitor checks a configuration entry against where the membership comes
    from.
  - `K3`: the final logs checked against every server, spares included, until
    a change commits; no test stopped a member of a cluster with spares.
  - `N3`: the aborted-changes metric; no measured run had aborted.
- **Equivalent, and kept (1).** `M63`: the check that the previous
  configuration entry has committed before the next is appended. It cannot
  fail: an entry of the leader's term has committed, so every earlier
  leader's entries have, and the leader's own changes end only when their
  entries commit. It stays as an explicit failure on an invalid state.

**Regression** at `91de82b`, the earlier mutants rebuilt against the current
code (`regress_build.py` reapplies each mutant's hunks with their context):

| Earlier mutants | Mutants | Killed |
|---|---|---|
| v1.9, rebuilt from their patterns, eight re-targeted (the threshold now sits beside the lease in `RaftConfig`, `ClusterShape`, and the lab; the final-log check takes the bootstrap; two snapshot lines v1.10 changed) | 110 | 109 |
| v1.8, v1.7, v1.5, and v1.6 as v1.9 ran them, sixteen re-targeted where v1.10 rewrote the lines (the transfer's refusals, its clean-up, and `TimeoutNow`, the inputs' default, reads over the membership, the cluster's servers and clients, the monitor's applied entry, two printed values) | 229 | 225 |

Five were killed by a hang and five by `verify` only. The survivors are the
equivalent mutants recorded before: v1.9's `S26`, v1.8's `T21` and `T25`, and
v1.7's `Q17` and `Q18`. Every mutant applied.

## v1.9 snapshot gate — 2026-10-21 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `99a3f5e`, checked out in a separate `git worktree`. It
contains:
- ADR-0020 `b4cc10c`, and the snapshots in the server, the monitor, the
  metrics, the plans, the interfaces, and the `catch-up` demo `65dbbbe`;
- EXP-0024's pre-registration `47dc664`, its datasets `3cb9588`, its record
  `28e4657`, and its correction `f993fa3`;
- the committed-plans test fixed `1901a84`, the notes `baaf0d0`, the probe's
  tests (`ea01280`, `290d70b`, `a6f0c8d`, `9fbccb9`), the walkthrough's
  threshold `cea939a`, and the probe record `99a3f5e`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `99a3f5e` | **Passed**, exit 0. 336 passed, 0 failed, 336 total. Architecture rules hold in 75 deterministic-package sources and 11 Swing/AWT sources. 111 Markdown files and 989 local links. Twenty-seven packaged runs matched their fixtures and repeated their output |
| `report` on all sixteen committed plans at `99a3f5e`, compared below the provenance line | All 54 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, both EXP-0023 plans, and EXP-0024 (12630 runs) |

**Hashes at `99a3f5e`:** JAR SHA-256 `3feae397…80140b28e`, with
`Chronos-Source-Digest` `94b4af65…`, the digest EXP-0024 ran with: the probe
added tests only.

**Mutation probe** of the new code at `1901a84`, from a clean worktree, with a
no-op control that passed both `test` and `verify`. Whole-file mutants ran
with a 300-second limit on `test` (`probe4.sh`), three lists side by side,
each mutant once.
- **A first attempt was stopped:** its control failed. The commit that added
  EXP-0024's plan (`47dc664`) broke a test that lists every committed plan;
  `1901a84` fixed the test, and the probe started again there.
- **A session restart interrupted it** after 40 mutants; the other 70 ran
  afterwards from the same worktree.

| Area | Mutants | Killed |
|---|---|---|
| `RaftNode` and `KeyValue` (compaction and its threshold, sending and installing snapshots, the consistency check across the snapshot, log helpers, recovery, the key-value state) | 39 | 34 |
| Values (`RaftConfig`, `Snapshot`, `InstallSnapshot`, the three observations) | 18 | 16 |
| `RaftInvariants` (taken at the applied index, the snapshot's term, apply order and exactly-once after a load, final logs with offsets) | 15 | 15 |
| `RaftCluster`, `Timeline`, `RunMetrics` (`converged()`, offsets, applied jumps, snapshot metrics) | 11 | 11 (3 by `verify` only) |
| `ClusterShape`, `ExperimentPlan` (the optional threshold, all or none) | 9 | 9 |
| Interfaces (`LabScript`, `ChronosApplication`, `RaftReport`, `ClusterView`, `NodeView`, `Inspector`) | 11 | 10 |
| Scenarios (`ClientScenario`'s crash rule, `CatchUpScenario`) | 7 | 6 |
| **v1.9 total** | **110** | **101** |

The nine survivors:
- **Tests were missing (8).** Each new test was checked against its mutant;
  all eight were killed.
  - `S24`: entries at or below a follower's snapshot not skipped; no test sent
    an `AppendEntries` reaching below the snapshot.
  - `S27`: `last()` ignoring the snapshot; no election came after a
    compaction. A voter whose snapshot ends at 3 now refuses a candidate whose
    log ends at 1.
  - `S28`: truncation without the offset; no conflict came after a snapshot.
  - `K10`: a command split at its last `=`; the state machine must agree with
    the read check when a value contains `=`.
  - `P5` and `P9`: the record's constructor not copying its values, and `of()`
    casting sessions instead of copying them (a `Set.of(...)` session).
  - `V4`: the read model's check of a negative snapshot index; the old test
    case broke another rule too.
  - `Q2`: the client demo's crash rule at a snapshot ending exactly at the
    command.
- **Equivalent, and kept (1).** `S26`: without the bounds check, reading a
  compacted or missing entry still throws (from `List.get`), with a less
  useful message.

**Regression** at `9fbccb9`, the earlier mutants rebuilt against the current
code:

| Earlier mutants | Mutants | Killed |
|---|---|---|
| v1.8, rebuilt from their patterns, three re-targeted (`log.size()` became `lastIndex()`), and the three abort-rule mutants v1.8 wrote anew | 103 | 101 |
| v1.7, rebuilt from their patterns, with the seven v1.8 wrote anew and `Q17` re-targeted | 58 | 56 |
| v1.5 and v1.6, re-targeted to the current lines, six written anew where v1.9 rewrote the code (`ClusterShape`'s columns and parsing, the plan's latency check, the request count) | 68 | 68 |

Five were killed by a hang and two by `verify` only. The survivors are the
equivalent mutants recorded before: v1.8's `T21` and `T25`, and v1.7's `Q17`
and `Q18`. Four mutants no longer apply: v1.8's `X2` and `L6` mutated code that
v1.8 removed, and v1.7's `Q19` targets a line that already sends no hint.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960 (at `cea939a`),
without snapshots and with `snapshot=2`: both recorded scripts replayed
headlessly to the same view; with the threshold, the header carried
`snapshot=2`, the inspector showed the snapshot row, and the canvas wrote
`log 2+0`.

## v1.8 leadership-transfer gate — 2026-10-21 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `3c898ee`, checked out in a separate `git worktree`. It
contains:
- the record of the owner's choice `ea78ad2` and ADR-0019 `a1c176f`;
- the transfer in `RaftNode`, the monitor, and the metrics `8b772bf`;
- the demo, the catalog, and the lab action `c3e784f`;
- EXP-0023's pre-registration `ed46078`, its amendment `42d39ed`, its datasets
  `67eb86b`, and its record `09561ae`;
- the simplified wait `9e25ab7`, the notes, the probe's fixes and tests
  `5484e52`, and the probe record `3c898ee`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `3c898ee` | **Passed**, exit 0. 314 passed, 0 failed, 314 total. Architecture rules hold in 71 deterministic-package sources and 11 Swing/AWT sources. 108 Markdown files and 953 local links. Twenty-four packaged runs matched their fixtures and repeated their output |
| `report` on all fifteen committed plans at `3c898ee`, compared below the provenance line | All 49 committed CSVs equal: EXP-0002, 0011, 0013 to 0022, and both EXP-0023 plans (11130 runs) |

**Hashes at `3c898ee`:** JAR SHA-256 `7b3a9b06…f1b0b6c9b`, with
`Chronos-Source-Digest` `fe36ab8b…118ddc1d`. The digest differs from EXP-0023's
(`0fde7294…`) because the probe fixed `Transfers` and removed redundant checks;
EXP-0023's 3600 rows regenerate unchanged.

**Window:** `tools/LabWalkthrough.java` under Xvfb at 1440×960 (at `c3e784f`):
the leader handed over from n5 to n1 within 10 ticks, and the recorded script
replayed headlessly to the same view.

**Mutation probe** at `9e25ab7`, from a clean worktree, with a no-op control
that passed both `test` and `verify`. The new mutants replaced whole files and
ran with a 300-second limit on `test` (`probe4.sh`): mutants that remove the
abort make the `handover` scenario wait for ever, and a hang counts as
detected. The earlier mutants were rebuilt from their patterns (v1.7) or
re-targeted to their current lines (v1.5 and v1.6). Three lists ran side by
side; each mutant ran once.

| Area | Mutants | Killed |
|---|---|---|
| `RaftNode` (refusals and hints, rejections, the start, the catch-up, `TimeoutNow` once, the abort timer, step-down and recovery, the target's election) | 36 | 32 (3 by a hang, 1 by `verify` only) |
| `RaftMessage` and the transfer records (term and null checks) | 8 | 8 |
| `RaftInvariants` (the discipline check: appends, starts, ends) | 8 | 8 |
| `Transfers` (aborts, later leaders, results, open transfers, undecided ones) | 10 | 8 |
| `RunMetrics`, `ExperimentPlan`, `ExperimentRunner` (transfer columns, the set of groups) | 12 | 10 |
| `HandoverScenario`, `ScenarioCatalog`, `ChronosApplication` (target, variants, crash and recovery ticks, sizes, summary, catalog, CLI) | 19 | 18 (2 by a hang) |
| Laboratory (`LabAction`, `LabScript`, `LabSession`, `LabController`, `LabPanel`) | 12 | 10 |
| **v1.8 total** | **105** | **94** |
| v1.7 mutants rebuilt from their patterns, with seven written anew where v1.8 changed the code (regression) | 58 | 56 |
| v1.5 and v1.6 mutants re-targeted to the current lines (regression) | 79 | 78 |

The eleven v1.8 survivors:
- **Tests were missing (7).** Each new test was checked against its mutant at
  `5484e52`, together with three new mutants of the rewritten abort rule; all
  ten were killed.
  - `X8`: a decided transfer decided again by a still later leader.
  - `E2`: a failed transfer counted as aborted; the test uses EXP-0023's seed
    116 at 100‰, where n2 stood but lost votes and n3 led first.
  - `P8`: a plan that does not copy the set of groups it is given.
  - `T27`: a stepped-down leader that keeps its target, so its refusals point
    at it.
  - `T36`: a second transfer after an abort that never sends `TimeoutNow`.
  - `H18`: the leader's delay ignored. **Its test found a defect:** under 300‰
    a cut-off leader aborted its transfer after a later leader had been
    observed, and `Transfers` threw instead of keeping the earlier decision.
    Fixed in `5484e52`. No EXP-0023 run had this case, or its report would have
    stopped.
  - `L12`: a lab transfer action without a target.
- **Redundant code, removed (2).** `X2`: an abort was matched by leader and
  term, but a term has one leader. `L6`: the session checked the node a
  transfer is handed to, which the network already checks (the same check on
  commands went too).
- **Equivalent, and kept (2).** `T21`: the handover check runs on the target's
  replies only, and no other reply can change the target's match index; the
  condition keeps the rule readable. `T25`: the transfer timer's check that it
  fires on a transferring leader can never fail, because stepping down cancels
  the timer; it stays so that `T26` (a timer left running) fails loudly, as it
  did.

Regression: v1.7's `Q17` and `Q18` survive as before (equivalent, kept). The
v1.5 mutant `S4` does not compile (its lambda's parameter shadows a local
variable); its twin `S4b`, which does, was killed.

## v1.7 read-only query gate — 2026-10-21 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `b7f5b65`, checked out in a separate `git worktree`. It
contains:
- ADR-0018 `0f44849`;
- reads, clients, the monitor checks, the demo, the metrics, and tests `f338746`;
- EXP-0022's pre-registration `1b2fb68` and its datasets `19538a9`;
- the notes `6c165b7`, the survivor tests and simplifications `740a43b`,
  `0aba155`, and `42d765c`, and the probe record `b7f5b65`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `b7f5b65` | **Passed**, exit 0. 298 passed, 0 failed, 298 total. Architecture rules hold in 66 deterministic-package sources and 11 Swing/AWT sources. 105 Markdown files and 915 local links. Twenty-one packaged runs matched their fixtures and repeated their output |
| `report` on all thirteen committed plans at `b7f5b65`, compared below the provenance line | All 39 committed CSVs equal: EXP-0002, 0011, 0013 to 0021, and EXP-0022 (7530 runs) |

**Hashes at `b7f5b65`:** JAR SHA-256 `988b8b49…ca3ca1391`, with
`Chronos-Source-Digest` `6ce59982…ced89838c7`. The digest differs from
EXP-0022's (`071e0038…`) because the probe's simplifications changed sources;
EXP-0022's 960 rows regenerate unchanged.

**Mutation probe** at `19538a9`, from a clean worktree, with a no-op control that
passed both `test` and `verify`. The new mutants replaced whole files
(`probe3.sh`); the earlier ones were re-targeted to their current lines
(`probe2.sh`). The two lists ran side by side; each mutant ran once.

| Area | Mutants | Killed by tests |
|---|---|---|
| `RaftNode` (query refusal and hints, both modes, the commit wait, rounds, echoes, the majority, step-down and recovery, step 4) | 19 | 13 |
| `RaftMessage` (the probe printed only when nonzero, the negative probe) | 2 | 2 |
| `RaftClient` (read retries and numbering, `invokedAt`, input while idle or before the start, read mode, commands, reply kinds) | 11 | 10 |
| `Reads` and `KeyValue` (first executions, acknowledgement order, the stale rule, value matching, ticks) | 10 | 9 |
| `RaftInvariants` (the stale check, the mode, the value check) | 3 | 3 |
| `RunMetrics`, `ExperimentRunner`, `ExperimentPlan` (read columns, `metrics reads`, charts, format) | 7 | 7 |
| `StaleReadScenario`, `ScenarioCatalog`, `ChronosApplication` (the cut, the timing, the deadline, the clients, the catalog, the CLI) | 11 | 9 |
| v1.5 and v1.6 mutants re-targeted to the current lines (regression) | 87 | 87 |
| **Total** | **150** | **140** |

The ten survivors:
- **Tests were missing (5).** Each new test was checked against its mutant.
  - `Q8`: half of an even cluster counted as a majority for a read
    (`halfOfAnEvenClusterDoesNotConfirmARead`).
  - `Q14` and `Q15`: waiting reads kept across a step-down or a recovery
    (`readsDoNotOutliveTheLeadershipThatTookThem`).
  - `R2`: a write's latest execution used instead of its first (a case in
    `readsAreJudgedAgainstAcknowledgedWrites`).
  - `D4`: the scenario's deadline ignoring a late first leader
    (`theDeadlineMovesWithALateLeader`, a rule over thirty lossy seeds, some of
    which need the moved deadline).
- **Equivalent, and the code was simplified (3).**
  - `Q19`: a stepping-down leader's refusal hint was always empty, because it
    steps down on a higher term before hearing from its successor. It now
    refuses with no hint (`0aba155`).
  - `C5`: the client's `started` flag repeated what its operation list tells
    (`0aba155`).
  - `D8`: the scenario checked that the *writer* completed `x=2`; only the
    writer writes, so the check names no client now (`42d765c`).
- **Equivalent, and kept (2).** `Q17` (answer at the commit index) and `Q18`
  (no check that the state machine reached the read index): the leader applies
  as it commits, so both indexes are always equal. The answer still reports the
  applied index, which is what it read, and step 4 stays checked so a later
  change that applies asynchronously fails loudly instead of answering early.

## v1.6 latency gate — 2026-10-21 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `88a697c`, checked out in a separate `git worktree`. It
contains:
- the owner's choice and ADR-0017 `cbabca9`;
- latency in cluster lines, the fixture, and tests `1214867`;
- EXP-0021's pre-registration `1f42719` and its datasets `6116674`;
- the null-latency test `6e7487c`, the notes `8e82346`, the redundant check
  removed `0f67aaf`, and the probe record `88a697c`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `88a697c` | **Passed**, exit 0. 275 passed, 0 failed, 275 total. Architecture rules hold in 60 deterministic-package sources and 11 Swing/AWT sources. 102 Markdown files and 872 local links. Eighteen packaged runs matched their fixtures and repeated their output |
| `report` on all twelve committed plans at `88a697c`, compared below the provenance line | All 37 committed CSVs equal: EXP-0002, 0011, 0013 to 0020, and both EXP-0021 plans (6570 runs) |
| `verify` on the working tree then committed as `1214867` | **Passed**, exit 0. 275 passed, 0 failed. Eighteen packaged runs, including the new latency plan |
| `report` on all ten earlier plans, same working tree | All 27 earlier CSVs unchanged (4570 runs): plans without a latency write exactly what they wrote before |
| `report` for both EXP-0021 plans at `1f42719`, from a clean worktree | 2000 runs in about 4 seconds; the datasets in [EXP-0021](../06-experiments/EXP-0021-window-and-ratios.md) |

**Hashes at `88a697c`:** JAR SHA-256 `030ffa4a…1c3953a9`, with
`Chronos-Source-Digest` `f177ec3c…9ac643`. The digest differs from EXP-0021's
(`fc8e4e95…`) because `0f67aaf` removed a redundant check; EXP-0021's 2000 rows
regenerate unchanged. New fixtures: `experiment-latency.plan` and
`experiment-latency.csv`.

**Mutation probe** at `6e7487c` from a clean worktree (`probe2.sh`; a no-op
control passed both `test` and `verify`). The list was split in two halves
run side by side; each mutant ran once.

| Area | Mutants | Killed by tests |
|---|---|---|
| `ClusterShape` (latency validation and null check, `latencyOr`, `withLatency`, columns, cells, format, tag, parsing) | 11 | 11 |
| `ExperimentPlan` (the all-or-none rule, `clusterColumns`) | 4 | 4 |
| `ExperimentRunner` and `ExperimentCommands` (cluster columns, chart cells) | 2 | 2 |
| `ScenarioCatalog` (each demo kind's and the script's latency, both fallbacks) | 8 | 8 |
| `RaftScenario` and `ClientScenario` (the mesh latency, the default, the constant) | 4 | 4 |
| v1.4 mutants re-targeted to the current lines (regression) | 48 | 47 |
| v1.5 mutants re-targeted to the current lines (regression) | 59 | 59 |
| **Total** | **136** | **135** |

- **The survivor:** v1.4's `R3` (no early return for a plan without clusters in
  `ExperimentRunner.withClusters`). It is equivalent now:
  `ExperimentPlan.clusterColumns()` is empty for such a plan, so the general
  path builds the same list. The early return was removed (`0f67aaf`), so the
  mutant no longer exists.
- **Re-targeting:** the earlier mutants are line-addressed. Each was moved to
  the line that now holds its pattern; ambiguous ones were placed by hand, and
  a dry run checked that every mutant changes its file.

## v1.5 client gate — 2026-10-21 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `46c416a`, checked out in a separate `git worktree`. It
contains:
- ADR-0016 `95fa252`;
- the clients, sessions, demo, metrics, and tests `624c599`;
- EXP-0020's pre-registration `e0cc076` and its datasets `3eedce7`;
- the notes `088fdf3`, the survivor tests `2f6c6d4` and `1013754`, and the
  probe record `46c416a`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `46c416a` | **Passed**, exit 0. 268 passed, 0 failed, 268 total. Architecture rules hold in 60 deterministic-package sources and 11 Swing/AWT sources. 99 Markdown files and 820 local links. Seventeen packaged runs matched their fixtures and repeated their output |
| `experiment` on all ten committed plans at `46c416a` | Every run row equals the committed datasets: EXP-0002, 0011, 0013 to 0020 (4570 runs) |
| `timeline`, and `report`'s summary, series, and timeline-summary tables, for EXP-0017 to EXP-0019, and EXP-0020's summary | Every row equals the committed tables below the provenance line |
| `verify` on the working tree then committed as `624c599` | **Passed**, exit 0. 267 passed, 0 failed. 60 deterministic and 11 Swing/AWT sources. Seventeen packaged runs matched their fixtures twice, including the three `client` traces and the client plan |
| `experiment` on all nine earlier plans, same working tree | Every run row unchanged, and EXP-0017 to EXP-0019's timeline tables too: the request field prints nothing when absent |
| `report` for EXP-0020 at `e0cc076`, from a clean worktree | 480 runs in about a second; the datasets in [EXP-0020](../06-experiments/EXP-0020-client-retries.md) |

**Hashes at `46c416a`:** JAR SHA-256 `f34bfb62…3904`, with
`Chronos-Source-Digest` `17c8b6d4…bef6df8`. The digest differs from EXP-0020's
(`462d032c…`) because `1013754` made one helper package-private for a test;
EXP-0020's 480 rows regenerate unchanged. New fixtures: the three `client`
traces, `experiment-clients.plan`, and `experiment-clients.csv`.

**Mutation probe,** first round at `3eedce7` from a clean worktree
(`probe2.sh`; a no-op control passed both `test` and `verify`):

| Area | Mutants | Killed by tests |
|---|---|---|
| `RaftNode` (member as client, follower appends, hint, request ID, replication, sessions, duplicates executed, which leader answers, followers answering, sessions across a crash, applied index) | 11 | 11 |
| `RaftClient` (validation, first guess, own server, timeout and refusal targets, stale answers, cancelling, hints, the three modes, attempts, the timer) | 18 | 18 |
| `RaftCluster` (clients as members, servers check, `converged`, client on an unknown node) | 4 | 4 |
| `RaftInvariants` (repeat allowed, ignore before execution, reset on recovery, request in the state check) | 4 | 4 |
| `RunMetrics` (requests, acknowledged, executions, per-client key, duplicates, commands) | 6 | 5 |
| `ExperimentPlan` and `ExperimentRunner` (`metrics clients`, client charts, columns) | 6 | 6 |
| `ClientScenario` (the crash rule's command, tick, and majority; executions; client node) | 5 | 3 |
| Values (printing, `ClientReply` and `EntryApplied` validation) | 4 | 4 |
| **Total** | **58** | **55** |

- **Survivors:**
  - `R4` (executions keyed by command text alone): equivalent with one
    client. Killed by a test with two clients sending the same text
    (`2f6c6d4`).
  - `S3` (half the members counted as a majority): equivalent on odd sizes,
    and on even ones with fixed latency, where all followers store an entry
    in the same tick. Killed by a test on a four-member cluster built from
    initial logs (`1013754`).
- **An invalid mutant:** `S4` failed to compile (its lambda parameter clashed
  with a local variable), so its "kill" tested nothing. Rewritten as `S4b`.
- **Second round** at `1013754` (control, `R4`, `S3`, `S4b`): all three killed
  by tests; the control passed.

## v1.4 cluster-shape gate — 2026-10-21 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `82abb26`, checked out in a separate `git worktree`. It
contains:
- ADR-0015 `600e95d`;
- the cluster lines, demos on other sizes, and tests `ba5dca3`;
- EXP-0019's pre-registration `d6b2c20` and its datasets `07e7b1c`;
- the notes `82abb26`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `82abb26` | **Passed**, exit 0. 242 passed, 0 failed, 242 total. Architecture rules hold in 54 deterministic-package sources and 11 Swing/AWT sources. 96 Markdown files and 780 local links. Thirteen packaged runs matched their fixtures and repeated their output |
| `experiment` on all nine committed plans at `82abb26` | Every run row equals the committed datasets: EXP-0002, 0011, 0013, 0014, 0015, 0016, 0017, 0018, and 0019 (4090 runs) |
| `timeline`, and `report`'s summary and series tables, for EXP-0017, EXP-0018, and EXP-0019, and EXP-0019's timeline summary | Every row equals the committed tables below the provenance line |
| `verify` on the working tree then committed as `ba5dca3` (before the experiment) | **Passed**, exit 0. 242 passed, 0 failed. 54 deterministic and 11 Swing/AWT sources. Thirteen packaged runs matched their fixtures twice, including the new cluster plan |
| `report` for EXP-0019 at `d6b2c20`, from a clean worktree | 1800 runs in about 4 seconds; the datasets in [EXP-0019](../06-experiments/EXP-0019-timing-and-size.md) |

**Hashes at `82abb26`:** JAR SHA-256 `5203c0ea…7a7696`, with
`Chronos-Source-Digest` `e4c88643…f914` (unchanged since `ba5dca3`: the later
commits touched only data and notes). New fixtures: `experiment-clusters.plan`
and `experiment-clusters.csv`.

**Regeneration before the experiment** (the working tree then committed as
`ba5dca3`; source digest `e4c88643…f914`, the same as in EXP-0019's
provenance lines): all eight earlier plans gave their committed run rows, and
EXP-0017's and EXP-0018's timeline, summary, and series tables were unchanged.
The new timeline summaries reproduced every mean EXP-0018's record computed
outside the tool (for example 57.80 and 22.83 unavailable ticks at 300‰), and
EXP-0017's stale and unavailable means. EXP-0017 records `settled_tick`
relative to the cut; the summary's absolute means are exactly 80 higher.

**Mutation probe** at `07e7b1c`, from a clean worktree (`probe2.sh`: one
`sed` edit per mutant on a full copy, the unmodified tool's `test`, then
`verify` for survivors). A no-op control passed both.

| Area | Mutants | Killed by tests |
|---|---|---|
| `ClusterShape` (node check, `applyTo` keeping each flag, timing order, cells, tag, parsing, `of`) | 9 | 9 |
| `ExperimentPlan` (repeats, run order, format, parse, null cluster) | 5 | 5 |
| `ExperimentRunner` (minimum check off or off by one, column insertion and order, ignored cluster, identity, both summaries' groups) | 8 | 8 |
| `ResultTable.rowsWhere` (any instead of all, no filter) | 2 | 2 |
| `ExperimentCommands` (file tag, per-cluster bar and line charts, caption, one chart per metric, timeline summary of the wrong table) | 6 | 6 |
| `ScenarioCatalog` (each demo's minimum, timing, and size; script latency, options, minimum, own cluster) | 10 | 10 |
| Demos (size check off, fixed size, each minimum changed) | 6 | 6 |
| `LabScript.minimumNodes` | 2 | 2 |
| **Total** | **48** | **48** |

No survivor and no equivalent mutant.

## v1.3 time-series gate — 2026-10-21 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `149582b`, checked out in a separate `git worktree`. It
contains:
- ADR-0014 `2021dd6`;
- the timelines `fd2e3c6`;
- the line charts and outputs `bab51e7`;
- the pre-registered experiments `cdf713f`;
- the datasets `6aaa410`;
- the survivor tests `9f75dcd` and `149582b`;
- the notes `1eb08fb`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `149582b` | **Passed**, exit 0. 226 passed, 0 failed, 226 total. Architecture rules hold in 53 deterministic-package sources and 11 Swing/AWT sources. 93 Markdown files and 737 local links (before these notes). Twelve packaged runs matched their fixtures and repeated their output: ten demos, the smoke experiment's run table, and its new timeline table |
| `experiment` on all eight committed plans at `149582b` | Every run row equals the committed datasets: EXP-0002, 0011, 0013, 0014, 0015, 0016, 0017, and 0018 (2290 runs) |
| `timeline`, and `report`'s series and summary tables, for EXP-0017 and EXP-0018 | Every row equals the committed tables below the provenance line |
| `verify` at `cdf713f` | **Passed**, exit 0 with 226 tests. This is the build that produced the EXP-0017 and EXP-0018 datasets |

**Hashes at `149582b`:** JAR SHA-256 `2859b535…c177`, with
`Chronos-Source-Digest` `1a4d942b…7499`. New fixture:
`experiment-smoke-timeline.csv`.

**Mutation probe.** 39 single-edit mutants plus a control. They cover:
- the timeline's rules and time metrics;
- the runner's grouping and sampling;
- the plan's `series` directive;
- the report's new outputs and the `timeline` command;
- the line chart.

| Revision | Mutants | Killed | Survivors |
|---|---|---|---|
| `6aaa410` (226 cases) | 39 | 32 by `test`; 1 (L9) only by the timeline fixture | L4, L8, X4, C3, C5, C6 |
| `149582b` (226 cases), full set | 39 | **39 by `test`**, including L9, which only the fixture caught before | None |

| Mutant | Defect | Resolution |
|---|---|---|
| L4 | A tie counts as a majority | A four-node case: two of four up is not available |
| L8 | The applied spread includes crashed nodes | The crashed node now holds the highest index, so counting it would widen the spread |
| L9 | A heal is ignored | Healed before anyone else stood, the old leader is available again |
| X4 | Line charts plot the minimum, not the mean | Every point must equal the sample's mean, and the test checks that means and minimums differ in its data |
| C3 | No axis below zero | Negative values extend the axis to a nice number |
| C5 | No legend | Each legend sample is drawn in its line's color |
| C6 | A one-point line is not drawn | The point is drawn as a dot |

## v1.2 CheckQuorum gate — 2026-10-21 (passed)

**Environment:** the same cloud session, Eclipse Temurin `25.0.4.1+1-LTS`,
Linux 6.18 x86_64.

**Source:** clean `c68dba8efd48a5188aae6ee6b564abbf7b1a44e2`, checked out in a
separate `git worktree`. It contains:
- ADR-0013 `eb9dda3`;
- CheckQuorum in consensus `fe60e2f`;
- the surface and the `stale-leader` demo `a107866`;
- the pre-registered experiments `1b2c29b`;
- the chart width `f026b65`;
- the datasets `eee8adf` and `03066e1`;
- the survivor tests `bdc31fc`;
- the notes `c68dba8`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `c68dba8` | **Passed**, exit 0. 210 passed, 0 failed, 210 total. Architecture rules hold in 50 deterministic-package sources and 9 Swing/AWT sources. 89 Markdown files and 678 local links (before these notes). Eleven packaged runs matched their fixtures and repeated their output: ten demos, among them `partition majority-leader prevote=on` and `stale-leader prevote=on checkquorum=on`, plus the smoke experiment |
| `experiment` on all six committed plans at `c68dba8` | Every row equals the committed datasets: EXP-0002 (80), EXP-0011 (150), EXP-0013 (160), EXP-0014 (300), EXP-0015 (240), and EXP-0016 (600) |
| `stale-leader checkquorum=on` | Exit 0; summary line printed |
| `raft checkquorum=maybe` | Exit 2: `Expected checkquorum=on or checkquorum=off but got checkquorum=maybe` |
| `verify` at `1b2c29b` | **Passed**, exit 0 with 209 tests. This is the build that produced the EXP-0015 and EXP-0016 datasets |

**Hashes at `c68dba8`:**
- JAR SHA-256 `eee3e91e…f0b2`, with `Chronos-Source-Digest` `648c3997…421d`;
- the new golden master `stale-leader-prevote-checkquorum.trace`: SHA-256
  `1b2cc5aa…3689` (808 lines), checked by hand against ADR-0013 (journal).

With CheckQuorum off, every earlier fixture and dataset is unchanged.

**Mutation probe.** 48 single-edit mutants plus a control. They cover:
- the quorum timer, the set, and the step-down;
- the configuration's withers;
- the monitor check;
- the option, the lab header, and the catalog;
- the `stale-leader` schedule and outcomes;
- the shared wait for a leader;
- the chart width.

| Revision | Mutants | Killed | Survivors |
|---|---|---|---|
| `03066e1` (209 cases) | 48 | 40 by `test`; 4 (Q3a, T7, T9, T10) only by the `stale-leader` golden master | Q4, Q14, Q16, W6 |
| `c68dba8` (210 cases), full set | 48 | 46 by `test`, including all four that only the golden master caught before | Q14 and Q16 only, both kept by design (survive `test` and `verify`) |

| Mutant | Defect | Resolution |
|---|---|---|
| Q3a | The first window lasts the maximum timeout | Every scripted test used min = max. A single-node run with timeouts drawn from [5, 9] now pins every check to exactly 5 ticks after the previous one |
| Q4 | A tie counts as a majority | Odd clusters cannot tie. A four-node test now requires 3 of 4 |
| T7 | The cut also takes a follower | The test now checks that the cut side is exactly the old leader |
| T9, T10 | `y=1` sent to the old leader; `applied` never reported | Without loss, `y=1` must reach the other side's leader and be applied |
| W6 | `report` ignores the wider chart width | A report with eleven groups must draw a 1210-pixel chart |
| Q14 | No guard against a quorum timer on a non-leader | **Unreachable guard, kept on purpose:** every step-down cancels the timer |
| Q16 | Recovery does not empty the set | **Equivalent by design:** every new leadership starts with an empty set. The reset is kept so that `onRecover` resets every volatile field, as the class documents |

## v1.1 PreVote gate — 2026-10-21 (passed)

Environment: same cloud session and Eclipse Temurin `25.0.4.1+1-LTS`, Linux 6.18
x86_64. Source: clean `2af293be5ff586328a299c238082069941f24e4a` in a separate
`git worktree`. It contains:
- ADR-0012 `535326e`;
- PreVote in consensus `bf9bb8a`;
- the surface `9cc451e`;
- the pre-registered experiments `75e61f2`;
- the scenario fix `3053ad2`;
- the chart labels `8c361a0`;
- the datasets `b0168f0`;
- the survivor tests `5ea951c` and `2af293b`;
- the notes `0ffeaa6`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `2af293b` | **Passed**, exit 0: 196 passed, 0 failed, 196 total; architecture rules hold in 50 deterministic-package sources and 9 Swing/AWT sources; 85 Markdown files, 606 local links (before these notes); ten packaged runs (nine demos including `partition majority-leader prevote=on`, and the smoke experiment) matched their fixtures and repeated output |
| `experiment` on `exp-0002`, `exp-0011`, `exp-0013`, `exp-0014` at `2af293b` | Every row equals the committed dataset (recorded at `1c19591` and `3053ad2`) |
| `partition majority-leader prevote=on` | Exit 0; ends `leaders=term1:n1 converged=yes invariants=ok` |
| `raft prevote=maybe` | Exit 2: `Expected prevote=on or prevote=off but got prevote=maybe` |
| `verify` at `3053ad2` | **Passed**, exit 0 with 194 tests: the build that produced the EXP-0013 and EXP-0014 datasets |

JAR SHA-256 at `2af293b`: `9d0ef62a…0e0b`, with `Chronos-Source-Digest`
`20643681…b38c`. The golden master `partition-majority-leader-prevote.trace` has
SHA-256 `29e29918…e925` (786 lines). With PreVote off, every earlier fixture is
unchanged.

**Mutation probe** (57 single-edit mutants of the PreVote code, the monitor check,
the options, the lab header, the catalog, the scenario delay, the chart labels,
and the window colors, plus a control):

| Revision | Mutants | Killed | Survivors |
|---|---|---|---|
| `b0168f0` (194 cases) | 57 | 50 by `test`, 1 (N18) only by the PreVote golden master | N15, N21, N26, A3, U2, U3 |
| `2af293b` (196 cases), full set | 56: the 53 that still apply as written, N14b and N16b (N14 and N16 re-aimed at the consolidated code), and N26b | 55 by `test`, N18 included | N26b only, the unreachable guard kept on purpose (survives `test` and `verify`) |

At `2af293b`, N15 and N26 no longer apply: the line N15 changed is gone, and
N26b replaces N26. A container restart stopped the first run after 29 entries.
The other 29 ran in a second clean worktree at the same revision, and both
controls passed `test` and `verify`.

| Mutant | Defect | Resolution |
|---|---|---|
| N18 | A pre-candidate keeps its old leader | `preCandidateForgetsItsLeader` |
| N21 | A pre-vote round counts last term's real votes | `preVoteRoundsStartFromSelfOnly` |
| A3 | `lab prevote=on` ignored | `ChronosApplication.labSetup`, tested without a display |
| U2 | PreVote messages drawn as "other" | `messageColor` tested for every kind |
| U3 | The legend shows `pre_candidate` | `legendLabel` tested |
| N15 | Refusals counted as pre-votes | **Equivalent:** a refusal's term is never `currentTerm + 1` while the node is still a pre-candidate. The redundant check is removed, with the reason in a comment |
| N26 | A leader's election timer starts a pre-vote | **Unreachable guard, kept on purpose:** a leader cancels its election timer. The guard is now in one place for both paths (N26b) |

## v1.0 experiment gate — 2026-10-20 (passed)

Environment: same cloud session and Eclipse Temurin `25.0.4.1+1-LTS`, Linux 6.18
x86_64. Source: clean `b84267e79fb02a5626dfd55ccad1fae77183470c` in a separate
`git worktree`. It contains:
- ADR-0011 `56ec260`;
- the experiment package `589324a`;
- charts, provenance, and commands `92c9955`;
- the pre-registered plans `1c19591` and the datasets `587bb4b`;
- the survivor tests `3a7d8c8`;
- the notes `b84267e`.

Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `b84267e` | **Passed**, exit 0: 181 passed, 0 failed, 181 total; architecture rules hold in 50 deterministic-package sources and 9 Swing/AWT sources; 81 Markdown files, 540 local links (before these notes); nine packaged runs (eight demos and the smoke experiment) matched their fixtures and repeated output |
| `java tools/Chronos.java verify` at `1c19591` | **Passed**, exit 0 with 176 tests: the build that produced both datasets |
| `report docs/06-experiments/data/exp-0002.plan` and `exp-0011.plan` at `b84267e` | Exit 0. Every row of both run tables and both summaries equals the committed datasets (recorded at `1c19591`); only the provenance line differs |
| `render` of the three presentation scripts | Exit 0; 1280x800 PNGs at t=60, 160, and 200 |
| `script docs/10-presentation/figures/healed.script` | Ends `# lab actions=4 leaders=term1:n1,term2:n4 converged=yes invariants=ok` |
| `report` (no arguments), `experiment no-such.plan` | Exit 2 with a message (and the usage text) |

The JAR built by this gate (SHA-256 `2d5c64ff…6f70`) records:
- `Chronos-Revision: b84267e7…470c`;
- `Chronos-Source-Digest: 014858f9…d735`.

The digest differs from the datasets' `f50b41ae…d044` because `3a7d8c8` changed
`BarChart` and `Provenance`. The simulation code did not change, which is why
the rows are equal.

Revision reading, the source digest, and injected architecture violations were
checked by hand. The mutation probe is recorded with them in
[EXP-0012](../06-experiments/EXP-0012-experiment-runner.md). Vault counts after
these notes: [v1.0 journal](../07-journal/2026-10-20-v1.0-experiments.md).

## v0.5 laboratory gate — 2026-10-20 (passed)

Environment: same cloud session and Eclipse Temurin `25.0.4.1+1-LTS`, Linux 6.18
x86_64. Source: clean `d3f9e41e2b45f692bc14c80f3ee994076541b921` in a separate
`git worktree`. It contains ADR-0010 `45fbe75`, the headless model `8109744`,
the window and commands `b11c056`, the walkthrough tool `71fedc7`, and the
survivor tests `d3f9e41`. Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `d3f9e41` | **Passed**, exit 0: 153 passed, 0 failed, 153 total; architecture rules hold in 42 deterministic-package sources and 6 UI sources; 72 Markdown files, 387 local links (before these notes); eight packaged runs matched their fixtures and repeated traces |
| `java tools/Chronos.java verify` at `71fedc7` | **Passed**, exit 0 with 150 tests (the first gate, before the mutation probe) |
| `java -jar build/chronos.jar script src/test/fixtures/lab-session.script` | Exit 0; ends `# lab actions=7 leaders=term1:n1,term2:n5,term3:n3 converged=yes invariants=ok` |
| `java -jar build/chronos.jar render src/test/fixtures/lab-session.script build/lab.png` | Exit 0; `# wrote build/lab.png (1280x800) at t=200 after 7 actions`, with no display |
| `java -jar build/chronos.jar lab` (no display) and `script` (no file) | Exit 2 with a message and the usage text |
| `xvfb-run … java -cp build/classes/main tools/LabWalkthrough.java OUT` at `71fedc7` | Exit 0: five screenshots; parity `true` ([EXP-0010](../06-experiments/EXP-0010-laboratory.md)) |

Generated-file SHA-256 at `d3f9e41`:
- `lab-session-trace.txt` `ad43e1c9…c79c`, equal to the fixture;
- `raft-trace.txt` `15885f02…fdcc` and `replicate-trace.txt` `dcf1ff89…aef6`,
  unchanged since v0.4;
- JAR `577c1492…e42f`.

`check-architecture` also rejected scratch copies with injected UI and
visualization violations; see EXP-0010. Vault counts after these notes:
[v0.5 journal](../07-journal/2026-10-20-v0.5-laboratory.md).

## v0.4 replication gate — 2026-10-20 (passed)

Environment: same cloud session and Eclipse Temurin `25.0.4.1+1-LTS`, Linux 6.18
x86_64. Final source: clean `6e9483acedbc98795ba8b9e2e1d5c5d23a37dfa4`. It contains
the network commit `c7f47e0`, the Raft commit `777be7c`, the demo commit `beb036f`,
and the survivor-test commit `6e9483a`. Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` at `6e9483a` | **Passed**, exit 0: 124 passed, 0 failed, 124 total; architecture rules hold in 33 sources; 69 Markdown files, 340 local links (before these notes); seven packaged demos matched their fixtures and repeated traces |
| `java tools/Chronos.java verify` at `beb036f` | **Passed**, exit 0 with 120 tests (the first gate, before the mutation probe) |
| `java tools/Chronos.java verify` at `777be7c` | **Passed**, exit 0 with 112 tests and four demos, in a clean worktree, to show that commit is green alone |
| `java -jar build/chronos.jar replicate` | Exit 0; 528 lines ending `converged=yes invariants=ok` |
| `java -jar build/chronos.jar partition minority-leader` / `majority-leader` | Exit 0; `a=1:not-applied` / `a=1:applied`, both `converged=yes invariants=ok` |
| `java -jar build/chronos.jar partition` and `partition sideways` | Exit 2 with a usage message |

Generated-file SHA-256 at `6e9483a` (each equal to its fixture):
- `raft-trace.txt` `15885f02…fdcc` (351 lines);
- `replicate-trace.txt` `dcf1ff89…aef6`;
- `partition-minority-leader-trace.txt` `bfd69ff7…a6a6`;
- `partition-majority-leader-trace.txt` `fd71e254…6a6`;
- `demo-trace.txt` `dbaa1647…25d0` and `seeded-trace.txt` `1810c31d…b1bf` (flood, schema 4);
- `ordering-trace.txt` `df4e7972…8e97e`, unchanged since v0.1;
- JAR `2a75c80c…6268`.

The re-recorded `raft` fixture keeps the v0.3 timeline: the event, message,
drop, timer, and draw counts are identical; message contents and notes changed.
Experiments: [EXP-0009](../06-experiments/EXP-0009-raft-replication.md) (mutation
probe) and [EXP-0002](../06-experiments/EXP-0002-majority-partition.md) (80-run
partition sweep at `beb036f`). Vault counts after these notes:
[v0.4 journal](../07-journal/2026-10-20-v0.4-replication.md).

## v0.3 Raft-election gate — 2026-10-20 (passed)

Environment: same cloud session and Eclipse Temurin `25.0.4.1+1-LTS`. Source:
clean `757d184d810ca88804b42dfce0834c7e8b2b07c2`. It contains the engine/network
commit `12bf76a`, the Raft commit `2d6906d`, and one test commit. Tool and sources
were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` | **Passed**, exit 0: 89 passed, 0 failed, 89 total; architecture rules hold in 28 sources; 66 Markdown files, 309 local links; four packaged demos matched their fixtures and repeated traces |
| `java -jar build/chronos.jar raft` | Exit 0; 335 lines ending `# raft crash=n1@80 leaders=term1:n1,term2:n2 invariants=ok` |
| `java -jar build/chronos.jar raft seed=3 jitter=2 loss=100` | `leaders=term1:n1,term2:n3 invariants=ok` (checked on the working tree before the commit) |

Generated-file SHA-256:
- `raft-trace.txt` `f77793a4…097b`, equal to the fixture;
- `ordering-trace.txt` `df4e7972…8e97e`, unchanged since v0.1;
- `demo-trace.txt` `e54644d3…7f`;
- `seeded-trace.txt` `6dc03672…4d7`;
- JAR `449c9505…9e005`.

The flood fixtures changed only in their schema-3 header and footer lines.
Experiment and mutation probe: [EXP-0008](../06-experiments/EXP-0008-raft-elections.md).
Vault counts after these notes: [v0.3 journal](../07-journal/2026-10-20-v0.3-raft-elections.md).

## v0.2.1 seeded-variability gate — 2026-10-20 (passed)

Environment: the same cloud session and Eclipse Temurin `25.0.4.1+1-LTS` as below.
Source: clean `f36afa4`, which includes the code commit `87edd72` and two test
commits. Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` | **Passed**, exit 0: 60 passed, 0 failed, 60 total; architecture rules hold in 19 sources; 63 Markdown files, 283 local links; three packaged demos matched their fixtures and repeated traces |
| `java -jar build/chronos.jar flood seed=42 jitter=3 loss=150` | Exit 0; ends `# idle t=7 events=9 sent=6 delivered=4 dropped=2 draws=10` |
| `java -jar build/chronos.jar flood loss=5000` | Exit 2: `Loss must be within 0..1000 per mille` plus usage (checked on the working tree) |

Generated-file SHA-256:
- `demo-trace.txt` `4ce4c862…3740b` (fixed flood, schema 2);
- `seeded-trace.txt` `33f53a03…737a`, equal to `src/test/fixtures/flood-seeded.trace`;
- `ordering-trace.txt` `df4e7972…8e97e`, unchanged since v0.1;
- JAR `27e74a7a…00767`.

The fixed-flood fixture changed only in its schema-2 header and footer; its 16
event lines are byte-identical to the v0.2 hand prediction.
Mutation probe and generator cross-checks:
[EXP-0007](../06-experiments/EXP-0007-seeded-variability.md). Vault counts after
these notes: see the [v0.2.1 journal](../07-journal/2026-10-20-v0.2.1-seeded-variability.md).

## v0.2 network gate — 2026-10-20 (passed)

Environment: Claude Code cloud session; Ubuntu 24.04.5 LTS, Linux 6.18 x86_64;
Eclipse Temurin `25.0.4.1+1-LTS` (the same checksum-verified download as the v0.1
gate below). Source: clean checkout of `c92e786a39468a91b682233410fc3c89491789b1`.
Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` | **Passed**, exit 0: JAR built; 42 passed, 0 failed, 42 total; architecture rules hold in 16 deterministic-package sources; 59 Markdown files, 245 local links, metadata present; packaged demos matched their fixtures and repeated traces |
| `java -jar build/chronos.jar` | Exit 0; 18 lines ending `# idle t=7 events=13 sent=8 delivered=8 dropped=0` |
| `java -jar build/chronos.jar ordering` | Exit 0; the three v0.1 ordering lines |
| `java -jar build/chronos.jar bogus` | Exit 2 with a usage message (checked once on the working tree) |

Generated-file SHA-256 (ignored `build/`):
- `demo-trace.txt` `5cded30adc611e9ae3715d95e103bb12e3cd6de8c06911cd98f83def19c268f8`,
  identical to `src/test/fixtures/flood-once.trace` and to the hash recorded for
  the hand prediction **before** the first run;
- `ordering-trace.txt` `df4e797220e1a224610afdf717dbe683ab7e1d2882e69a4293e0584840a8e97e`,
  identical to the v0.1 demo trace;
- test results `87e28e1d3ef17deea2db320dc45f5b5c8d32efc954c4fd6bee65293e96220fb5`;
- JAR `6924900430afd420d61c2f13aab8144f09e89be5df77e0a0da16b39e0db19719`.

`check-architecture` was also run on scratch copies with injected violations: a
`HashMap` import in `network`, a `chronos.app` import in `network`, and
`System.currentTimeMillis` in `simulation`. All three were rejected. A copy that
mentioned `Thread` and `HashMap` only in a comment passed. Mutation probes:
[EXP-0006](../06-experiments/EXP-0006-network-mutation-probe.md); trace prediction:
[EXP-0005](../06-experiments/EXP-0005-five-node-flood-trace.md).

Hosted CI was not used: the GitHub account's Actions spending-limit/payment block
from run 5 still applies. The vault notes committed after `c92e786` change the
Markdown counts; the final count is in the
[v0.2 journal](../07-journal/2026-10-20-v0.2-network.md).

## Java 25 gate — 2026-10-20 (passed)

Same Claude Code cloud session as the audit below, after the user widened its
network access. JDK: Eclipse Temurin `25.0.4.1+1-LTS` (Linux x64), downloaded from
the Adoptium API/GitHub release into a scratch directory outside the repository.
Archive SHA-256 `dbb698396d478e7fa2b1e50f4103324b2a99b90569ee27c33f2261f9215cf41e`
matched both the Adoptium API value and the release's published `.sha256.txt`.
OS: Ubuntu 24.04.5 LTS, Linux 6.18 x86_64.

Source: clean checkout of `6c17477561d054ee395284581149e3c5ae9d2e04`, which equals the
pushed `origin/claude/blissful-gates-63nq3i`. It contains the audited code commit
`5d7a3d2` plus notes. Tool and sources were unmodified.

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` | **Passed**, exit 0: JAR built; 15 passed, 0 failed, 15 total; 58 Markdown files, 227 local links, metadata present; packaged demo matched expected and repeated trace |
| `java -jar build/chronos.jar` | **Passed**, exit 0: `tick=2 event=earlier`, `tick=10 event=first-at-ten`, `tick=10 event=second-at-ten` |

Generated report SHA-256 (ignored `build/`, not committed): test results
`22abc94cb1e1a58764c4cd2550fd1184849d3e55d4826d333143b330aba79a61` and demo trace
`df4e797220e1a224610afdf717dbe683ab7e1d2882e69a4293e0584840a8e97e`. Both are
identical to the JDK 21 diagnostic below. JAR
`37fa80b6ef03bb9919c2dd6668ab325a4de95954e474423fb47b4d8efa4e4669`. The mutation probe
was repeated with the unmodified utility on this JDK; see
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md).

Hosted Foundation CI [run 5](https://github.com/Marioiubas/chronos/actions/runs/39401967980)
at `6c17477` **did not execute**. Both attempts ended in 1–2 seconds with no runner
assigned and no log. GitHub's annotation, as relayed by the user: "The job was not
started because recent account payments have failed or your spending limit needs
to be increased." The account's billed Actions amount was $0. This is an account
billing state, not a Chronos failure, and is not counted as evidence either way.

## v0.1 audit — 2026-10-20 (Java 25 gate initially blocked)

Environment: Claude Code cloud session; Ubuntu 24.04.5 LTS, Linux 6.18 x86_64;
OpenJDK 21.0.12.1 (Ubuntu build `21.0.12.1+1-1-24.04.4-Ubuntu`) was the only JDK.
No JDK 25 was installed or available from the OS package index. The session's
network policy denied `api.adoptium.net`, GitHub release downloads,
`download.java.net`, and other vendor JDK hosts, so no JDK 25 was obtained.

Required commands at clean revision `5d7a3d24714c0385782157f9ff569a4870b2d11c`:

| Command | Actual result |
|---|---|
| `java tools/Chronos.java verify` | **Blocked**: exit 1, `ERROR: Chronos requires JDK 25 or newer (targets Java 25)` |
| `java -jar build/chronos.jar` | **Blocked**: exit 1, `Unable to access jarfile build/chronos.jar` (never built) |

The same outcomes occurred at the base revision `256022f` before any change.

**Diagnostic only — not the acceptance gate.** A scratch copy of the utility was
changed in exactly three lines (version guard 25 → 21, `--release 25` → `--release 21`,
build directory moved to scratch) and run as `java <scratch>/Chronos.java verify`
from the repository root:

| Stage | Base `256022f` | Audited `5d7a3d2` |
|---|---|---|
| Compile with `-Xlint:all -Werror` and package JAR | Passed | Passed |
| Registered tests | 13 passed, 0 failed | 15 passed, 0 failed |
| Vault checker | 55 Markdown files, 188 local links | 55 Markdown files, 188 local links |
| Two packaged JAR runs vs expected trace | Passed | Passed |

Diagnostic report SHA-256 at `5d7a3d2`: test results
`22abc94cb1e1a58764c4cd2550fd1184849d3e55d4826d333143b330aba79a61`; demo trace
`df4e797220e1a224610afdf717dbe683ab7e1d2882e69a4293e0584840a8e97e` (scratch files,
not committed). The vault notes added afterwards change the Markdown counts; the
final count is recorded in the [audit journal](../07-journal/2026-10-20-v0.1-audit.md).
Mutation-probe evidence is in [EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md).

These runs show the changed code compiles and behaves as specified on Java 21
bytecode. They do not show it compiles with `--release 25`. Hosted
[Foundation CI](../../.github/workflows/ci.yml) (Temurin 25) on the next authorized
push is the intended closing check.

GitHub metadata read on 2026-10-20: `Marioiubas/chronos` is **private**, default
branch `main` at `256022f`. Hosted Foundation CI
[run 4](https://github.com/Marioiubas/chronos/actions/runs/39069166109) concluded
`success` at `256022f` (notes-only change after `a1120e1`). The audit commits are
local and unpushed.

## JDK-only configuration — hosted verification, 2026-10-17

The user requested a JDK-only project after the original verified bootstrap.
The changed configuration has now passed [hosted verification](https://github.com/Marioiubas/chronos/actions/runs/39069034508)
at source revision `a1120e141ab542495a74eff86749610da0dea349` on 2026-10-17
(Europe/Athens). Environment: Ubuntu 24.04.5 x64, Temurin 25.0.4+1.

Executed command: `java tools/Chronos.java verify`.

| Stage | Actual result |
|---|---|
| Standard JDK compilation (`--release 25`, warnings as errors) | Passed |
| Standalone `build/chronos.jar` packaging | Passed |
| Explicit Java tests without a third-party runner | 13 passed, 0 failed, 13 total |
| Java vault checker | 55 Markdown files, 188 local links; metadata present |
| Two packaged JAR executions versus expected/repeated output | Passed |

The current checkout has no external build configuration/wrapper, third-party Java
libraries, or non-Java project scripts. No dependency download occurs in the Java
utility. Native Obsidian/Claude Code were not launched and no local Java pass is
claimed. No scheduler behavior changed during this conversion.

Earlier commands/results below are preserved as historical evidence; see
[EXP-0003](../06-experiments/EXP-0003-jdk-only-foundation.md) and
[ADR-0005](../05-decisions/0005-jdk-only-project.md).

## Local bootstrap — 2026-10-17

Environment: macOS arm64; Java launcher shims present but no installed JDK reported
by `/usr/libexec/java_home -V`. Gradle was not installed. Git and GitHub CLI were
available and the connected account was `Marioiubas`.

A Temurin 25.0.4.1+1 archive matched vendor SHA-256
`61979887f7506a24a57439ff99adb8b3a7fc89977d9cfe3b8984f58a981b7b9d`.
The initial launcher was terminated with exit 137. Native extraction later reported
`No space left on device`; no usable local Java build/test execution occurred.
A Gradle wrapper-generation attempt exited on the failed Java launcher before
executing the wrapper task. Temporary downloads/toolchains were removed to recover
space. The exact original launcher-termination cause was not established.

The official Gradle 9.1.0 wrapper files were then fetched from the upstream release
revision. Its JAR SHA-256 matched the separately published value:
`76805e32c009c0cf0dd5d206bddc9fb22ea42e84db904b764f3047de095493f3`.
The configured distribution SHA-256 is:
`a17ddd85a26b6a7f5ddb71ff8b05fc5104c0202c6e64782429790c933686c806`.

Local documentation check: `python3 scripts/check-vault.py` passed over 52 Markdown
files and 166 local file links, with required knowledge-note metadata present.
GitHub metadata confirms `Marioiubas/chronos` is private.

## Original configuration — hosted execution, verified 2026-10-17

- Run: [Foundation CI](https://github.com/Marioiubas/chronos/actions/runs/39067839236), conclusion **success**.
- Source revision: `aeb94730c44bc9d8b99fb0a45f4ab806eda47178`; clean committed source checked out by CI.
- Runner: Ubuntu 24.04.5 LTS x64, image `20261012.334.1`.
- Java: Temurin `25.0.4+1`; Gradle wrapper `9.1.0`; JUnit `5.13.4`.

| Executed check | Observed result |
|---|---|
| `./gradlew clean test build --console=plain` | Build/package succeeded; 13 tests passed, none failed or skipped |
| First `./gradlew --quiet run` versus predefined expected trace | `diff` succeeded |
| Second `./gradlew --quiet run` versus first run | `diff` succeeded; identical output |
| `python3 scripts/check-vault.py` | 52 Markdown files and 166 local links passed; note metadata present |

Observed test cases: two `SimTimeTest` cases and eleven
`DeterministicSchedulerTest` cases. The hosted log prints each `PASSED` result.
Compilation warnings are errors in this build. No runtime benchmark was collected.
The console comparison verifies exactly this output:

```text
tick=2 event=earlier
tick=10 event=first-at-ten
tick=10 event=second-at-ten
```

The first successful run reported deprecated Node 20 action helpers. The handoff
commit pins current official action release commits and fixes the runner to
`ubuntu-24.04` instead of a moving `ubuntu-latest` label. This changes CI tooling,
not Java behavior; its final hosted run is checked separately before delivery.
GitHub metadata confirms the repository is private and its main revision matches
the local pushed commit. Local wrapper checksum and documentation checks are
separate from the hosted Java test evidence.

## Limits

No Raft/network/UI/replay code, no benchmark, and no consensus correctness claim.
Native Obsidian UI and Claude Code were not launched. Opus 5.5 availability remains
unverified. [EXP-0001](../06-experiments/EXP-0001-scheduler-determinism.md) tracks
repeatability evidence; [status](status.md) is the current feature summary.
