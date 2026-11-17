---
title: "Presentation figures"
type: reference
status: accepted
created: 2026-10-20
updated: 2026-11-17
tags: [chronos]
---

# Presentation figures

Every figure in the [deck](presentation-outline.md) is produced by a command from
committed inputs, into the ignored `build/figures/` directory. Figures are
regenerated, not committed ([ADR-0011](../05-decisions/0011-experiment-runner.md)):
their pixels depend on the machine's fonts, while their inputs do not.
Since v1.26 each picture `render` writes has the time axis under the ring
([ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md)): every
server's status over the whole run, the cut on the network row, and the actions
above; the figures' scripts are unchanged. Since v1.28's toolbar correction
([v1.28 journal](../07-journal/2026-11-10-v1.28-run-files.md)) a picture shows
the toolbar's second row (Send to selected) at the picture's 1 280 pixels, and
everything below it sits 29 pixels lower.

## Regenerate everything

From the repository root, with JDK 25:

```sh
java tools/Chronos.java verify
mkdir -p build/figures
java -jar build/chronos.jar render docs/10-presentation/figures/elected.script build/figures/elected.png
java -jar build/chronos.jar render docs/10-presentation/figures/split.script build/figures/split.png
java -jar build/chronos.jar render docs/10-presentation/figures/healed.script build/figures/healed.png
java -jar build/chronos.jar report docs/06-experiments/data/exp-0002.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0011.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0013.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0014.plan build/figures
java -jar build/chronos.jar partition majority-leader prevote=on > build/figures/prevote-trace.txt
java -jar build/chronos.jar report docs/06-experiments/data/exp-0015.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0016.plan build/figures
java -jar build/chronos.jar stale-leader prevote=on checkquorum=on > build/figures/checkquorum-trace.txt
java -jar build/chronos.jar report docs/06-experiments/data/exp-0017.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0018.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0019.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0020.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0021-short.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0021-long.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0022.plan build/figures
java -jar build/chronos.jar report docs/06-experiments/data/exp-0023-base.plan build/figures
java -jar build/chronos.jar handover transfer > build/figures/handover-trace.txt
java -jar build/chronos.jar report docs/06-experiments/data/exp-0024.plan build/figures
java -jar build/chronos.jar catch-up snapshot=8 > build/figures/catch-up-trace.txt
java -jar build/chronos.jar client exactly-once > build/figures/client-trace.txt
java -jar build/chronos.jar report docs/06-experiments/data/exp-0042-power.plan build/figures
java -jar build/chronos.jar power-loss writes > build/figures/power-loss-first.txt
java -jar build/chronos.jar power-loss writes persist=later > build/figures/power-loss-later.txt
java -jar build/chronos.jar replay src/test/fixtures/replicate-seed2.run > build/figures/replay.txt
```

`report` also rewrites the CSVs in `build/figures/`. Their rows (every line
after the provenance line) must equal the committed datasets in
`docs/06-experiments/data/` while the simulation code is unchanged. If they
differ, the code has changed since the experiment, so re-run the experiment
before presenting its numbers.

## Figure list

| Figure | Input | Slide | What to point at |
|---|---|---|---|
| `elected.png` | [elected.script](figures/elected.script): default cluster, seed 0, t=60 | 9 | n1 leads term 1; every log is `1:noop`, committed |
| `split.png` | [split.script](figures/split.script): `n1,n2` cut off at t=80; `a=1` to n1 at t=90, `b=2` to n4 at t=150; t=160 | 8–9 | Two leaders in different terms; n1's `a=1` uncommitted; n4's `b=2` committed on the three-node side; dashed cut links |
| `healed.png` | [healed.script](figures/healed.script): the same, healed at t=170; t=200 | 9 | n1 is a follower; every log is `noop, noop, b=2`; `a=1` is gone |
| `exp-0002-accepted_not_applied.png` | [exp-0002.plan](../06-experiments/data/exp-0002.plan) | 11 | 1.00 for every minority-leader group, 0.00 for every majority-leader group |
| `exp-0002-final_term.png` | same plan | 11 (optional) | Higher terms after a majority-leader split: the disruptive rejoin |
| `exp-0011-first_leader_tick.png` | [exp-0011.plan](../06-experiments/data/exp-0011.plan) | B1 | The mean rises with loss, and so does the spread (whiskers) |
| `exp-0011-leader_terms.png` | same plan | B1 | Exactly 1 at 0‰; 3.93 on average at 300‰ |
| `exp-0013-leader_terms.png` | [exp-0013.plan](../06-experiments/data/exp-0013.plan) | 12 | 2.00 or 2.10 in every group without PreVote; 1.00 in both majority-leader groups with it |
| `exp-0013-rejected.png` | same plan | 12 (cost) | Minority-leader with PreVote at 50‰: 1.25, against 1.10; the extra refusals are leaderless three-node sides |
| `exp-0014-leader_terms.png` | [exp-0014.plan](../06-experiments/data/exp-0014.plan) | 12 | The EXP-0011 bars on the left; 1.00 at every loss level with PreVote on the right |
| `prevote-trace.txt` | `partition majority-leader prevote=on` | 12 | t=110: n2 becomes a pre-candidate in term 1; t=177: back to follower in term 1; the last line shows one leader |
| `exp-0015-accepted_not_applied.png` | [exp-0015.plan](../06-experiments/data/exp-0015.plan) | B2 | 8.00 in every stale-leader group without CheckQuorum; 2.00–2.55 with it; 0.00 for majority-leader |
| `exp-0015-leader_terms.png` | same plan | B2 (interaction) | 2.70 and 2.60 with CheckQuorum alone; 2.00 and 2.05 with PreVote as well |
| `exp-0016-leader_terms.png` | [exp-0016.plan](../06-experiments/data/exp-0016.plan) | B2 (cost) | 20 bars, drawn wider: the CheckQuorum bars equal their twins up to 100‰; 1.07 and 1.40 at 200‰ and 300‰ with PreVote |
| `checkquorum-trace.txt` | `stale-leader prevote=on checkquorum=on` | B2 | t=111: n1's quorum check fails and it steps down in term 1; t=120: `x=4` refused with no hint; the last line shows the outcomes |
| `exp-0017-leaders-j0-l0.png` | [exp-0017.plan](../06-experiments/data/exp-0017.plan) | B3 | Without CheckQuorum the mean reaches 2.00 (a stale leader beside the real one) during the cut; with it, about 1; CheckQuorum alone dips to 0.30 after the heal |
| `exp-0018-available-j0-l300.png` | [exp-0018.plan](../06-experiments/data/exp-0018.plan) | B3 | PreVote reaches 1.00 by t=160 and stays; without it the curve hovers at 0.7–0.9 |
| `exp-0019-available-n5-t20-40-h4-j0-l300.png` | [exp-0019.plan](../06-experiments/data/exp-0019.plan) | B4 | Only two lines are visible: each CheckQuorum arm lies under its twin; all reach 1.00 by about t=160 |
| `exp-0019-available-n5-t20-40-h12-j0-l300.png` | same plan | B4 | PreVote alone near 1.00 with small dips; the other three arms, PreVote with CheckQuorum included, hover at about 0.5–0.9 |
| `exp-0019-leader_terms-n5-t20-40-h12.png` | same plan | B4 (optional) | 3.07 with PreVote and CheckQuorum at 300‰ against 1.13 with PreVote alone; its own vertical scale |
| `exp-0020-client_duplicates.png` | [exp-0020.plan](../06-experiments/data/exp-0020.plan) | B5 | 1.00, 1.53, 1.63, and 0.80 for at-least-once; 0.00 in every other bar |
| `exp-0021-short-leader_terms-n5-t20-40-h8-lat2.png` | [exp-0021-short.plan](../06-experiments/data/exp-0021-short.plan) | B6 | Cluster C: 2.68 and 3.80 without options, 1.00 with PreVote, 1.06 and 1.46 with PreVote and CheckQuorum |
| `exp-0021-long-leader_terms-n5-t40-80-h16-lat4.png` | [exp-0021-long.plan](../06-experiments/data/exp-0021-long.plan) | B6 | Cluster D, every length doubled: 2.28 and 3.64, 1.00 and 1.02, 1.08 and 1.42; the same picture as C |
| `exp-0021-long-leader_terms-n5-t40-80-h8-lat2.png` | same plan | B6 | Cluster W: 1.02 and 1.28 without options, 1.00 in every other bar; its own vertical scale (0–5) |
| `exp-0022-stale_reads.png` | [exp-0022.plan](../06-experiments/data/exp-0022.plan) | 13 | 32 bars: only the `LOCAL` arms without CheckQuorum are above 0 (1.00, 1.00, 0.83, 0.30 and 1.00, 0.97, 0.73, 0.30) |
| `exp-0023-base-transfers_completed.png` | [exp-0023-base.plan](../06-experiments/data/exp-0023-base.plan) | B7 | 18 bars: the `transfer` arms at 1.00 without loss and 0.85 and 0.87 at 100‰; every `crash` and `lost-target` arm at 0 |
| `exp-0024-snapshots_sent-n5-t20-40-h8-snap8.png` | [exp-0024.plan](../06-experiments/data/exp-0024.plan) | B8 | Threshold 8: 44.83, 43.89, and 26.17 snapshots sent (jitter 0, jitter 1, and 100‰); its own chart per threshold, so compare thresholds in the table, not by height |
| `catch-up-trace.txt` | `catch-up snapshot=8` | B8 | t=106: n1's first snapshot; t=301: n2 installs the snapshot at 24; the summary line: 17 snapshots, 282 entries carried, logs of five |
| `client-trace.txt` | `client exactly-once` | B5 | t=61: n1 crashes before learning that x=3 is on a majority; t=100: the retry reaches n2; t=106: `duplicate=true`, and n2 answers |
| Terminal: `java -jar build/chronos.jar ordering` | none | 3 | Three lines; predict them first |
| `exp-0042-power-lost_commits-n5-t20-40-h8-disk4-later.png` | [exp-0042-power.plan](../06-experiments/data/exp-0042-power.plan) | 14 | Answering early at disk 4: 0.66 and 0.21 of the `power-loss-writes` runs lost a committed write (jitter 0, 1); `power-loss-election` 0 |
| `exp-0042-power-lost_commits-n5-t20-40-h8-disk4.png` | same plan | 14 | Persisting first at disk 4: every bar 0 |
| `exp-0042-power-split_terms-n5-t20-40-h8-disk4-later.png` | same plan | 14 | Answering early at disk 4: 0.57 and 0.15 of the `power-loss-election` runs had a term with two leaders; `power-loss-writes` 0 |
| `exp-0042-power-split_terms-n5-t20-40-h8-disk4.png` | same plan | 14 | Persisting first at disk 4: every bar 0 |
| `power-loss-first.txt`, `power-loss-later.txt` | `power-loss writes`, with and without `persist=later` | 14 | The third write from the leader's append to its application: t=74 to 86 persisting first, t=58 to 62 answering early (study plan item 113) |
| `replicate-seed2.run` | [the fixture](../../src/test/fixtures/replicate-seed2.run) | 15 | 25 lines: the setup, the calls (`run t=…` and the controls), the end, the draws, the trace's SHA-256, the file's own SHA-256 |
| `replay.txt` | `replay src/test/fixtures/replicate-seed2.run` | 15 | `# replay match: 482 trace lines`, and the trace's SHA-256 |

The three scripts follow the default-seed partition story of
[EXP-0002](../06-experiments/EXP-0002-majority-partition.md), without its rejected
`c=3`. They are exactly what the [live demo](live-demo.md)'s button presses record
(checked by driving `LabController`, which the buttons call). Replay any of them
as text with `java -jar build/chronos.jar script FILE`. The last line summarizes
the leaders, convergence, and the monitors' result.

[Deck outline](presentation-outline.md) · [Live demo](live-demo.md)
