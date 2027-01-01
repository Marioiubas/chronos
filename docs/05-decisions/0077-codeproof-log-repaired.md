---
title: "ADR-0077 — CodeProof's log again, after its repair"
type: adr
status: accepted
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# ADR-0077 — CodeProof's log again, after its repair

**Status: accepted 2027-01-01.** The owner asked for this test ("Do all three"). [ADR-0069](0069-codeproof-log-campaign.md) said beforehand what it needs: the repaired commit, a new model name, an
adapted harness, and a campaign file before the runs. This record adds only what the repair made new.

**In short:** the campaign of ADR-0069 found four ways to break CodeProof's decision log by commands that report success. CodeProof says that 1.0.0-rc.8 repairs them. Chronos now checks
that on the newest release, with the old schedules and with new ones aimed at the new code.

## Context

- **The pin is `8cf309c6cac0bf36a20a95d7cdd84220ee82aae3`,** CodeProof's `main` on 2027-01-01: release 1.0.0-rc.14. rc.8 missed one case of a file-size limit that rc.9 repaired, and rc.11 changed how
  a nameless lock is treated, so an older release would test code that is no longer there. It is a research pin. It accepts nothing.
- **rc.15 is an open pull request** and is not looked at.

What changed in the log between the two pins, read in the source:

| Cause in [EXP-0078](../06-experiments/EXP-0078-codeproof-log-triage.md) | The repair |
|---|---|
| 1. Two writers take over one dead lock | The operating system holds the lock (`flock`) on the lock file. A writer that has it checks that the file is still the one at the path. Only then does it put its own name over a dead one |
| 2. A missing newline is not noticed | An entry and its newline are one write. After a line without an end the entry starts a new line |
| 3. An append does not compare its time with the last entry | It waits for a clock that is a little behind and refuses a larger difference before it writes |
| 4. Serials are not checked again under the lock | The gate reads floors and revocations again while it has the lock |
| 5. Half an entry is not repaired | After a kill this stays, and the documents say so. What a **failed** write left is now taken back |

CodeProof's documents now promise more as well. A command that exits 0 has its record in a log that verifies. One that exits 2 leaves the log as it was, or says otherwise. `--decision-out` never holds a
decision that is not in the log. A lock that a killed writer left stops nobody on the same host; one that names nobody costs five seconds.

## Decision

1. **A new model, `codeproof-log-1.0.0-rc.14`,** beside the old one. The old model, its scenarios, predictions and data keep their behaviour and their bytes. The two share the words of a scenario file, so
   one file can run on both.
2. **Steps keep their old name where they still mean the same.** `take-over` now puts a name over a dead one. `write-newline` is the last byte of the one write, so only a kill can be placed before it. New
   steps: `look-lock`, `open-lock`, `take-lock`, `check-lock`, `read-clock`, `prepare-decision`, `open-log`, `take-back`.
3. **One new fault, `fail`:** a write, a sync or a cut reports an error of the disk.
4. **Checks.** A rule that did not change keeps its name, and a hypothesis that is now promised becomes an invariant: `l3`, `l6`, `l7b`. A new promise is a new check
   ([ADR-0076](0076-intelligenceos-control-campaign.md)'s rule). The old `l4` mixed a lock with a broken entry and missed an `INVALID` log. It gives way to two:

   | Check | Kind | Rule |
   |---|---|---|
   | `l1`, `l2`, `l5`, `l7` | invariant | as before |
   | `l3`, `l6`, `l7b` | invariant now | as before |
   | `l8-refused-leaves-nothing` | invariant | A command that exits 2 has nothing in the log, unless it says so |
   | `l9-dead-lock-stops-nobody` | invariant | A killed writer's lock file refuses nobody: at once if it names the writer, after five seconds if it does not |
   | `l10-decision-is-logged` | invariant | A decision file is there only if the decision is in the log, and a gate that exits 0, 1 or 3 has written it |
   | `l11-dead-entry-stops-nobody` | hypothesis | After a writer is killed, its entry keeps nobody from appending. The documents say that half an entry does |
5. **The harness is a new folder,** `tests/chronos-log-rc14/`, on the branch of [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63). The old folder and its revision stay as the old campaign names them.
6. **The harness has to show that it can see each fault.** The repaired program should pass everything, and a harness that is blind would pass it too. So each repair is taken out of CodeProof's source, one at a
   time, and the harness has to report the failure. These builds are made locally and are never pushed to CodeProof.
7. **Order.** Model, scenarios and predictions are committed first, then the campaign file, then the runs. An AI that wrote neither side reviews the result ([ADR-0071](0071-ai-review-counts.md)).
8. **Then the corpus.** `CPL-1` and `CPL-2` get a fixed side, and causes 3 and 4 get an entry each.

## Not looked at

- **Interrupts** (Ctrl-C, SIGTERM) during a write, which CodeProof now makes wait.
- **Links, hard links and mounts** that give a log several names, and the second lock that they need.
- **Releases up to rc.7 on the same log.** The documents say that they can still break it.
- **Several hosts, a power cut, Windows, macOS.** Evidence freshness and the rest of the gate wait for the second ADR that ADR-0069 names.
- **Chronos proposes no patch here.** If something is found, CodeProof repairs it.

## Alternatives

- **Run the old scenarios only.** Cheaper, but they are aimed at code that is gone. A new lock has new places to fail.
- **Change the old model.** Its predictions were committed before its runs. They must stay what they were.
- **Test rc.8.** It is the release that names the repair, but nobody should use it any more.

## Consequences

The checker is written a second time, for the new kinds of step, and its controls with it. In return nothing that the old campaign rests on moves. The result says what these schedules do on one host. It
does not show that the log is safe under every schedule, and it says nothing about how CodeProof behaves in use.

## Validation

- The 33 predictions of EXP-0075 come out byte for byte as before.
- Every check fails on a trace changed to break it, and every repair that is taken out is seen by the harness.
- `corpus-check` passes with the two new entries and the two fixed sides.

## Done

**2027-01-01** ([EXP-0120](../06-experiments/EXP-0120-codeproof-repaired-log-model.md), [EXP-0121](../06-experiments/EXP-0121-codeproof-log-repaired-campaign.md)). The four repairs hold: 819 of 820 runs could be
judged, and each is as predicted. One stays inconclusive through a limit of the harness. `CPL-1` to `CPL-4` have a fixed side.

An [AI review](../06-experiments/ai-review-codeproof-log-repaired.md) supports that and corrects three things said here:

- **"A lock that a killed writer left stops nobody on the same host" is not true** when the two writers have different values of `HOSTNAME`. The model knows no host names, so no scenario tried it. It is for CodeProof to repair.
- **"Every repair that is taken out is seen by the harness"** is true of the scenarios in the last round of controls. Two others had been tried first and saw nothing.
- The fixed side of `CPL-2` never reached the repaired code. It has another scenario now, and a test asks of all four entries that they do.
