---
title: "Second repair request for the Constellation session (T6)"
type: reference
status: verified
created: 2026-12-30
updated: 2026-12-30
tags: [chronos]
---

# Second repair request for the Constellation session (T6)

**For the owner to paste,** the whole block. It follows [EXP-0106](EXP-0106-constellation-repair-linux.md), which found T6. The owner wants it repaired before pull request 2 is merged.

## What was tried first (2026-12-30, Linux, Rust 1.100.1)

These are trials of the real program and of a scratch copy with a small repair. They are not evidence of a campaign.

| | `90d4f7e` | The scratch copy |
|---|---|---|
| The four tests of this request | 3 fail, the guard passes | all pass |
| Existing tests of the core, the CPU backend, ComputeMesh and the integration crate | all pass (EXP-0106) | 1 of 160 fails: it expects `restore` to answer "ok". With that one word changed, all pass |
| Random runs with restores | 81,164 | 262,148 |
| Restores in which the device failed again | 1,464, and all answered "ok" | 6,804, and all were told |
| A device fault without quarantine | 27 | 0 |
| A device fault that is not in the report | 9 | 0 |
| Too little memory from `free` at a later try, not in the report | 4 | 19; left alone on purpose |

Output: [`t6-90d4f7e.txt`](data/exp-0106/t6-90d4f7e.txt) and [`t6-scratch-repair.txt`](data/exp-0106/t6-scratch-repair.txt).

The first version of the new rules counted a launch that waits behind an old lost one as no fault. It was corrected, and both versions were run again.

```text
Second repair request from the Chronos session, for Constellation's runtime at 90d4f7e (pull request 2). The owner wants this one fixed before
the merge. T1 to T5 hold on Linux: your whole suite passes, and nothing that was tried got worse. T6 is small and older than your repair.
You own the repair. The cause is what I read, and the way to repair it is what I tried in a scratch copy. If you disagree, say so.

WORK LIKE THIS
- New commits on fix-fault-and-result-reporting, so that pull request 2 carries them. No force-push. Do not merge; the owner does.
- It is a fix, so the freeze of v0.1 allows it. The frozen Phase 0 files stay as they are, and so do the signatures of the core's public API.
- Put the tests at the end in first. Three of the four fail at 90d4f7e; the fourth is a guard that passes and has to go on passing.
- Your usual checks apply: fmt, clippy, the workspace tests, and a line in STATUS.md.

T6. A device that fails while old work or memory is cleared up is reported nowhere.
- Seen, a) Runtime::restore frees the old buffers, free() returns Error::Device, and restore answers Ok. The device is in use again.
  b) The same at the start of the next run: the run is ok, report.faults is empty, and the device is not in quarantine.
  c) In one run, free() first returns OutOfMemory and later, when the run ends, Error::Device. The device is not in quarantine.
  Results stay right and the memory is tried again, so nothing is lost except the news.
- ARCHITECTURE.md, section 10, says: "A device fault returned by free quarantines the device like any other."
- Cause: Leftovers::retry (executor_leftovers.rs) and drain (executor_run.rs) keep the buffer and drop the error.

WHAT I TRIED. It passes the four tests and the existing tests of the core, the CPU backend, ComputeMesh and the integration crate, except one, see below.
- retry and drain also return the errors that say a device failed. A device that is in quarantine already is not reported again.
- restore: if this device failed again, it is back in quarantine and restore returns that error. The operator can simply try again.
- Start of a run: the device goes into quarantine, and the run gets a FaultEvent with an empty reexecuted. If the plan uses the device, the graph
  is planned again without it, as after a fault in the run, so the run still succeeds. Executor::reclaim keeps its signature.
- End of a run (drain): the device goes into quarantine. If the run already has an OutOfMemory event for it, that event now names the device fault.

TAKE CARE
- A TIMEOUT of old work must not count as a new fault, although is_device_fault() says yes to it. The work is merely not back yet. Else a device
  with one lost launch could never be restored. The guard test covers this. OutOfMemory from wait() itself does count, as in your repair of T2.
- Can a device be shut out for ever? I looked at the code of all backends: free() forgets a buffer at the first try, and wait() on an old ticket
  returns only a timeout or "unknown ticket". So each buffer can fail only once.

DECISIONS THAT ARE YOURS
- Your own test a_free_that_keeps_failing_is_tried_again expects restore to answer Ok when free fails there. With my repair it returns the error, and
  only that unwrap() had to become unwrap_err(). If you want restore to stay Ok, there has to be another way to tell the caller. Then change my
  first test, and tell the owner why.
- With one device only, a run that used to succeed now ends with NoDevices, because its only device has just failed. That follows from the rule for quarantine.
- restore(A) also clears up after B. If B fails there, B goes into quarantine and restore(A) answers Ok. Only quarantined() shows it. I left that.
- OutOfMemory from free() at a later try: I left it alone. The buffer is kept and tried again, and nobody is told. A sentence in section 10 would do.

ONE SENTENCE TO CORRECT. The contract of Device says that "an error of wait itself" keeps the buffer. The code does that for a device error, a
timeout and OutOfMemory. Any other error means that the ticket is unknown, and the memory is freed. The comment at may_hold_memory says it right.

WHEN YOU ARE DONE, tell the owner: the last commit, what you ran with its results, what you did not run, and what you decided on the points above.
Chronos then tests that commit on Linux.

THE TESTS. They take less than a second.

=== crates/constellation-core/tests/later_faults.rs ===

//! T6: a device that fails while old work and memory are cleared up, after
//! the attempt that left them.

mod common;

use common::*;
use constellation_core::device::Completion;
use constellation_core::{
    BufferHandle, Device, DeviceId, DeviceInfo, DeviceKind, Error, Graph, NodeId, Result,
    RunOptions, Runtime, RuntimeConfig, Submission, Ticket,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::time::Duration;

/// `late`: while set, no launch comes back. `full_frees`: so many calls of
/// `free` report out of memory. `bad_frees`: so many after those report a
/// device error. `live`: buffers held.
struct Scripted {
    inner: Arc<dyn Device>,
    late: AtomicBool,
    full_frees: AtomicU32,
    bad_frees: AtomicU32,
    live: AtomicU32,
}

fn take(n: &AtomicU32) -> bool {
    let v = n.load(SeqCst);
    n.store(v.saturating_sub(1), SeqCst);
    v > 0
}

impl Device for Scripted {
    fn info(&self) -> &DeviceInfo {
        self.inner.info()
    }
    fn alloc(&self, bytes: u64) -> Result<BufferHandle> {
        let b = self.inner.alloc(bytes)?;
        self.live.fetch_add(1, SeqCst);
        Ok(b)
    }
    fn free(&self, b: BufferHandle) -> Result<()> {
        if take(&self.full_frees) {
            return Err(Error::OutOfMemory {
                device: "scripted".into(),
                requested: 0,
            });
        }
        if take(&self.bad_frees) {
            return Err(Error::device("scripted", "lost while freeing"));
        }
        self.inner.free(b)?;
        self.live.fetch_sub(1, SeqCst);
        Ok(())
    }
    fn write(&self, b: BufferHandle, o: u64, d: &[u8]) -> Result<()> {
        self.inner.write(b, o, d)
    }
    fn read(&self, b: BufferHandle, o: u64, d: &mut [u8]) -> Result<()> {
        self.inner.read(b, o, d)
    }
    fn submit(&self, w: Submission) -> Result<Ticket> {
        self.inner.submit(w)
    }
    fn wait(&self, t: Ticket, d: Duration) -> Result<Completion> {
        if self.late.load(SeqCst) {
            return Err(Error::Timeout {
                device: "scripted".into(),
                after: d,
            });
        }
        self.inner.wait(t, d)
    }
    fn synchronize(&self) -> Result<()> {
        self.inner.synchronize()
    }
    fn abandon(&self, t: Ticket) {
        self.inner.abandon(t)
    }
}

/// The scripted device is 0, a healthy one is 1.
fn setup(late: bool, full_frees: u32, bad_frees: u32) -> (Arc<Scripted>, Runtime) {
    let dev = Arc::new(Scripted {
        inner: ref_dev("scripted", DeviceKind::Cpu, 0),
        late: AtomicBool::new(late),
        full_frees: AtomicU32::new(full_frees),
        bad_frees: AtomicU32::new(bad_frees),
        live: AtomicU32::new(0),
    });
    let rt = runtime(
        vec![dev.clone(), ref_dev("cpu", DeviceKind::Cpu, 0)],
        RuntimeConfig::default(),
    );
    (dev, rt)
}

fn on_device_0(g: &Graph) -> RunOptions {
    let pinned: BTreeMap<NodeId, DeviceId> = g.nodes.iter().map(|n| (n.id, DeviceId(0))).collect();
    RunOptions {
        pinned,
        ..Default::default()
    }
}

/// `free` fails when the attempt ends, when the run ends, and on restore.
#[test]
fn t6_restore_says_that_the_device_failed_again() {
    let (dev, rt) = setup(false, 0, 3);
    let g = branches(2, 64);
    let inputs = inputs_for(&g);
    rt.run_with(&g, &inputs, &on_device_0(&g)).unwrap();
    assert_eq!(rt.quarantined(), vec![DeviceId(0)]);
    let e = rt
        .restore(DeviceId(0))
        .expect_err("the device failed again");
    assert!(e.to_string().contains("lost while freeing"), "{e}");
    assert_eq!(rt.quarantined(), vec![DeviceId(0)]);
    // It is well again, and the operator tries once more.
    rt.restore(DeviceId(0)).unwrap();
    assert_eq!(rt.quarantined(), vec![]);
    assert_eq!(dev.live.load(SeqCst), 0, "buffers still held");
}

/// The old work comes back after the restore, and freeing its memory fails
/// when the next run begins.
#[test]
fn t6_the_next_run_reports_that_the_device_failed_again() {
    let (dev, rt) = setup(true, 0, 0);
    let g = branches(2, 64);
    let inputs = inputs_for(&g);
    rt.run_with(&g, &inputs, &on_device_0(&g)).unwrap();
    rt.restore(DeviceId(0)).unwrap();
    assert!(dev.live.load(SeqCst) > 0);
    dev.late.store(false, SeqCst);
    dev.bad_frees.store(1, SeqCst);
    let r = rt.run_with(&g, &inputs, &on_device_0(&g)).unwrap();
    assert_matches_reference(&g, &inputs, &r.outputs);
    assert_eq!(rt.quarantined(), vec![DeviceId(0)]);
    assert_eq!(r.report.faults.len(), 1, "{:?}", r.report.faults);
    let f = &r.report.faults[0];
    assert!(f.sticky && f.device == DeviceId(0), "{f:?}");
    assert!(f.error.contains("lost while freeing"), "{f:?}");
    rt.restore(DeviceId(0)).unwrap();
    assert_eq!(dev.live.load(SeqCst), 0, "buffers still held");
}

/// `free` first says out of memory (no quarantine), then, when the run ends,
/// that the device failed.
#[test]
fn t6_a_device_error_after_a_full_free_quarantines() {
    let (_, rt) = setup(false, 1, 1);
    let g = branches(2, 64);
    let inputs = inputs_for(&g);
    let r = rt.run_with(&g, &inputs, &on_device_0(&g)).unwrap();
    assert_matches_reference(&g, &inputs, &r.outputs);
    assert_eq!(rt.quarantined(), vec![DeviceId(0)]);
    assert_eq!(r.report.faults.len(), 1, "{:?}", r.report.faults);
    let f = &r.report.faults[0];
    assert!(f.sticky && f.error.contains("lost while freeing"), "{f:?}");
}

/// Passes at 90d4f7e and has to go on passing: old work that is merely not
/// back yet is no new fault. Else a device with one lost launch could never
/// be restored.
#[test]
fn t6_guard_old_work_that_is_not_back_does_not_stop_a_restore() {
    let (dev, rt) = setup(true, 0, 0);
    let g = branches(2, 64);
    let inputs = inputs_for(&g);
    rt.run_with(&g, &inputs, &on_device_0(&g)).unwrap();
    assert_eq!(rt.quarantined(), vec![DeviceId(0)]);
    rt.restore(DeviceId(0)).unwrap();
    assert_eq!(rt.quarantined(), vec![]);
    assert!(dev.live.load(SeqCst) > 0, "freed under a launch");
    dev.late.store(false, SeqCst);
    let r = rt.run_with(&g, &inputs, &on_device_0(&g)).unwrap();
    assert_matches_reference(&g, &inputs, &r.outputs);
    assert!(r.report.faults.is_empty(), "{:?}", r.report.faults);
    assert_eq!(dev.live.load(SeqCst), 0, "buffers still held");
}
```
