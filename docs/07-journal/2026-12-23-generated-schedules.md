---
title: "2026-12-23 — Generated schedules"
type: journal
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — Generated schedules

[ADR-0066](../05-decisions/0066-shared-reliability-infrastructure.md), P4.

- **Built.** `explore` reads `chronos-space/2`, which generates fault schedules, and writes what they covered.
- **Tested on the known defects.** The first sample found CM13-04, CM13-05 and CM13-06, and missed C1-1
  ([EXP-0072](../06-experiments/EXP-0072-generated-schedules.md)).
- **Found an error of ours.** Check `s5` misjudges a replica that starts and ends in one tick. The owner approved
  the correction, `computemesh-1.3.0+m3` ([ADR-0068](../05-decisions/0068-s5-counts-the-first-report.md)).
- **To explain.** Why a sample misses C1-1: about 1 combination in 100 is tried, and very few of them have the three
  events in the right order.

AI assistance: Claude wrote the code, the tests and this entry.
