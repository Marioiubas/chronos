---
title: "2026-12-31 — Constellation's repair of T6 on Linux"
type: journal
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# 2026-12-31 — Constellation's repair of T6 on Linux

## Done

- Tested `f38e3d1` on Linux ([EXP-0107](../06-experiments/EXP-0107-constellation-t6-linux.md)). The repair holds, and nothing that held before broke.
- The random runs now also forbid some devices in some runs, because the repair has a rule for that case.
- The Python tests ran on Linux from this session for the first time. No code of Chronos changed.

## Learned

- **Test the decisions, not only the fault.** Constellation settled three cases that the request did not name. Each became a check.
- **A trial that stops at once proves nothing.** Three trials ended on a mistyped argument and left empty files. They were run again.

## Next

The owner merges the pull request. Then K1, the model, on the owner's word.

## AI assistance

Claude Code ran the tests and wrote this record. Another session of Claude Code wrote the repair. The rules of the random runs come from the session that wrote the request.
