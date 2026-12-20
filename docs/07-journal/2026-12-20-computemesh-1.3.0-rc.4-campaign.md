---
title: "2026-12-20 — ComputeMesh 1.3.0-rc.4: a pin of its own, and CM13-04 against the documented contract"
type: journal
status: accepted
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — ComputeMesh 1.3.0-rc.4: a pin of its own, and CM13-04 against the documented contract

The owner's review held rc.4 and asked for a campaign against it. The review
wants a model pinned to rc.4, a separate harness, every earlier model and
observation kept, checksummed binaries, every observation bundle kept, and an
oracle that follows the intended contract rather than the implementation.

**The pin.** rc.4 answers D-1 and D-2 from ADR-0053: `restarts` adds losses,
and a replica's start is persisted at dispatch. Reading `101532e..0ed3df1`
found every change gated on a service, so the rc.4 pin shares the batch rules.
A test predicts the seven batch scenarios from committed rc.4 files and finds
the same bytes as under 1.2.1. Another test fixes all three pins, so none can
be edited.

**The contract.** The service contract came from rc.4's own documentation.
"Every exit, every lost worker and every coordinator restart while a replica
ran" makes `restarts` equal starts minus one for each replica. CM13-04 breaks
that equality by undercounting. The proposed fix (#18) is described as
allowing an overcount in the window between commit and `Assign`, which breaks
it the other way. That was the interesting part. Whether the docs or the fix
should give way is the owner's call, so ADR-0054 records it as a question
rather than choosing.

**Next.** F2, services in the model, so that CM13-04 is a prediction and not
only a reading. F3 is the harness, which waits on the user starting it as its
own session.

**Later: F2.** Services went into the rc.4 model as a reading of rc.4's
source. The model ships `Assign` first and enqueues the replica's `running` row
afterwards; restarts back off and are never given up; a restored running row
counts a loss. The checker counts replica starts from the workers' notes and
compares them with the coordinator's `restarts`. With a 5 s commit window, a
coordinator crash between the start and the commit gives 2 starts and 0
restarts in all 20 seeds, which is CM13-04 predicted rather than only read. A
crash after the commit gives 1 restart. Removing the restore rule turns the
control red, so the check is not vacuous.
