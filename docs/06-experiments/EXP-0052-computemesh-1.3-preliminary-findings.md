---
title: "EXP-0052 — ComputeMesh 1.3: preliminary findings D-1 and D-2 on rc.3 and rc.4"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0052 — ComputeMesh 1.3: preliminary findings D-1 and D-2 on rc.3 and rc.4

[ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md) Q3: a
documentation divergence is reported at once, as a preliminary finding, not held
until E6. This note is that report for D-1 and D-2. It is a **spot check**, not
the campaign: no Chronos prediction is involved, and nothing here is a
differential verdict.

## Question

Does service `restarts` in ComputeMesh 1.3.0-rc.3 count restarts after a worker
loss or a coordinator restart (D-1)? Does a replica's `attempts` count clean
exits, although json-output.md calls it "Failed attempts so far" (D-2)? And does
rc.4 (`98e8036`, rc.3 plus `97c4198`, which says it fixes both) behave
differently?

## Kind of evidence

**Implementation tests on one Linux container.** Not production observations;
the timings are not performance measurements. One run per revision for the
final procedure, plus earlier runs whose control step was faulty (below).

| Item | Value |
|---|---|
| Date | 2026-12-20, 11:42–11:52 UTC |
| Host | Linux 6.18.44 (cloud container), rustc 1.97.0 |
| rc.3 | `101532e42e9cbb011858aa4f836abb805122bd1b`, locked build, `cmesh` SHA-256 `862a2011…8d80ec` |
| rc.4 | `98e8036a338930f37613fd2da42937bf98bb38b5`, locked build, `cmesh` SHA-256 `0fa6527b…32ab8e` |
| Binaries | No checksummed 1.3 release exists, so both are locked builds of the exact revision (`cargo build --release --locked --bin cmesh`), as Q2 allows; [builds.csv](data/exp-0052/builds.csv) |
| Raw output | [data/exp-0052/](data/exp-0052/): `rc3/` and `rc4/` (steps, process tree, CLI JSON); `wrapper-kill/` (the earlier runs) |

The coordinator and worker logs are **not** committed: they print the admin and
worker tokens. They stay in the session's scratch space.

## Procedure

A scratch shell script (not committed: it uses short Python one-liners to read
the CLI's JSON). For each binary, on 127.0.0.1:

1. Start a coordinator and one worker `w1` with 2 slots.
2. `service run -n web --port --health tcp -- python3 -m http.server {port}`;
   wait until `service list` shows it ready.
3. **D-1a.** SIGKILL the worker; check whether the old replica's port still
   answers; start the worker again; wait until ready; read `restarts`.
4. **Control.** SIGKILL the replica's listening process (`python3`, found by
   `/proc/PID/comm`); wait until the endpoint changes and the service is ready;
   read `restarts`.
5. **D-1b.** SIGKILL the coordinator; start it again on the same state
   directory; wait until ready; read `restarts`.
6. **D-2.** `service run -n quick -- sh -c 'sleep 1; exit 0'`; wait 14 s; read the
   job's task `attempts`, `exit_code` and the service's `restarts`.
7. Stop both services.

Reproduce by following these steps with the two binaries. E2 ports the procedure
into the ComputeMesh harness, where it becomes repeatable in CI.

## Results

| Step | rc.3 `restarts` | rc.4 `restarts` |
|---|---|---|
| Ready | 0 | 0 |
| D-1a, worker SIGKILL and restart | **0** | 1 |
| Control, replica SIGKILL | 1 | 2 |
| D-1b, coordinator SIGKILL and restart | **1 (unchanged)** | 3 |
| D-2, `quick` after 14 s | attempts 3, last `exit_code` 0, restarts 3 | the same |

In both revisions, after the worker's SIGKILL, the old replica's port still
accepted connections (the orphan ADR-0053 describes).

## Findings

- **D-1 — documentation divergence (kind 5), observed on rc.3.**
  services.md says a replica is started again when its worker disconnected and
  that RESTARTS shows the total. On rc.3 a restart after a worker loss and a
  restart after a coordinator restart left `restarts` unchanged; a restart after
  the replica itself died was counted. **On rc.4 all three were counted.**
- **D-2 — documentation divergence (kind 5), observed on rc.3.**
  A replica that exits with code 0 increments `attempts` (3 clean exits, 3
  attempts), while rc.3's json-output.md says "Failed attempts so far". rc.4
  keeps the behaviour and changes the documentation ("Service replicas: exits so
  far, whatever the exit code"), so on rc.4 this is no longer a divergence, by
  reading.
- **Neither is a model error** (no prediction exists for services yet; E4 adds
  one) **nor, from this evidence, an implementation defect**: the code does what
  its own sum says; the documentation promised more.

## Limitations, stated plainly

- **One run per revision** for the final procedure. Not a campaign, not repeated,
  one host, Linux only; macOS not run.
- **The D-2 replica was not the one intended.** The CLI warned that the command
  runs as one shell string, so it ran `sh -c sleep 1; exit 0` unquoted: the inner
  `sleep` got no operand and the outer shell exited 0 after 4 ms. It is still a
  clean exit with code 0, which is what D-2 is about, but it is not a 1-second
  replica.
- **rc.4 is unreviewed and unpublished.** Its counts are reported, not accepted,
  and the campaign pin stays rc.3. Whether to pin rc.4 is the owner's call.
- **An earlier control step was faulty** (`wrapper-kill/`). It killed the
  `sh -c` wrapper instead of the listener. Then, in both revisions, the
  `python3` listener kept serving on the same port and no restart happened
  within 60 s. That is an **unexplained observation (insufficient
  observability)**, not a finding: one run each, and the worker's handling of a
  dead wrapper with a live grandchild is not read yet. It goes to E4's service
  recovery scenarios.

## Who acts

- **The owner and the ComputeMesh maintainer**: `97c4198` already addresses D-1
  and D-2 on `rc/1.3`. Its review is the maintainer's; this note is not a
  review of it.
- **Chronos**: E4 models `restarts` per the pinned revision's documentation, and
  E5 rechecks D-1 and D-2 differentially.
