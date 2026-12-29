---
title: "Repair request for the Constellation session"
type: reference
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# Repair request for the Constellation session

**For the owner to paste,** the whole block. The trials are in [ADR-0075](../05-decisions/0075-constellation-executor-campaign.md). The seven tests at the end were run on 2026-12-29 at `0a79ab6`,
on Linux with Rust 1.97.0: six fail, and the seventh is a guard that passes. In a scratch copy with small repairs all seven pass, and so do the existing tests of the core, the CPU backend and the ComputeMesh crate.

```text
Repair request from the Chronos session, for Constellation's runtime at 0a79ab6 (runtime-rust). The owner has accepted it (Chronos ADR-0075).
Chronos found these faults by hand on Linux x86_64 with a scripted device. None is urgent. You own the repair: the causes below are what I
read and tried, and the ways to repair are suggestions. If you disagree with one, say so instead of changing it.

WORK LIKE THIS
- A new branch and a draft pull request against runtime-rust. Do not merge; the owner does. The core and task.rs are the same at 687a91e.
- These are fixes, not features, so the freeze of v0.1 allows them. The frozen Phase 0 files and the public API of the core stay as they are.
- Put the tests at the end in first and see six of them fail. Do not weaken them. If one asks for the wrong thing, tell the owner why.
- Your usual checks apply: fmt, clippy, the workspace tests, and a line in STATUS.md for each repair.

T4, FIRST. A task whose result is infinite or NaN writes a file that says ok and cannot be read.
- Seen: y = x * 1e30 with x = 1e20. result.json holds null for the value and "ok": true, the exit status is 0, and nothing mentions it.
  Your own TaskSummary refuses that file: "invalid type: null, expected f32".
- Cause: serde_json writes null for a float that is not finite, and task.rs does not look.
- Tried in a scratch copy: if an output holds such a value, ok is false, the error names the output, and the exit status is 1. Another way is
  a spelling of these values that TaskSummary can read back. The test accepts both. Choose, and write it into ARCHITECTURE.md, section 12.

T5. An attempt that fails can leave the success of an older one.
- Seen: a task ran well into out/. A second one with the same --out fails before its run (bad inputs, no usable backend) or while it writes
  (full disk). The exit status is 1, and out/result.json is still the old one with "ok": true. A full disk also leaves result.tmp.
- ComputeMesh gives every attempt an empty folder, so this matters only when somebody uses --out again by hand.
- Tried: run_task removes result.json and report.txt before it does anything else. That does not cover a missing backend, because
  cmd_mesh.rs builds the runtime before it calls run_task. See whether the removal belongs there. Remove the .tmp file if a write fails.

T3. A device error while memory is freed is ignored.
- Seen: free() returns Error::Device. The run is ok, report.faults is empty, the device is not in quarantine and is used again, and the
  buffer is never freed. ARCHITECTURE.md, section 10: an is_device_fault() error puts the device in quarantine.
- Cause: "let _ = dev.free(b)" in executor_salvage.rs (release), executor_run.rs (drain) and executor_leftovers.rs (retry).
- Tried: in release, a device fault from free is returned like the faults met while draining, and the rest of that device's buffers are deferred.
  In drain and retry the buffer stays in the deferred list, so that it is tried again. calibrate_run.rs has the same line; I did not try it.

T2. A device that is only out of memory can end up in quarantine.
- Seen: three operations wait on one device, and two of them come back with OutOfMemory. The device is quarantined until somebody restores it.
- Your documents disagree. ARCHITECTURE.md, section 10 and the table of decisions ("OOM quarantines ... a per-run exclusion only"), and
  error.rs say that this never happens. STATUS.md says that a second fault makes it lasting, so that the salvage loop ends.
- Cause: note_fault in executor_salvage.rs sets sticky at every second fault.
- Tried: set sticky only if the new fault is a device fault. BEWARE: that alone can loop for ever, if wait() itself returns OutOfMemory, because
  the ticket then stays in the queue. I treated such an error from wait() as a device fault. The guard test covers this.
- If you prefer the rule in STATUS.md, change the other three places instead, and tell the owner that the T2 test does not apply.

T1. The documents say more than the code does. I suggest changing the documents only, so there is no test.
- Seen: a device refuses a submission with nothing in flight. It is quarantined, and its memory is freed in the same run.
- ARCHITECTURE.md, section 10, step 2, and the contract of Device say "never synchronized, freed or written again in that run". Step 5 lets the
  memory go once the abandoned work has come back, and the code does that. It is safe: in about 47,000 random schedules no memory was
  freed while unfinished work could use it.
- Suggestion: "never synchronized or written again in that run, and freed only when none of its work is outstanding". If a real driver must not
  be called at all after a fault, then the code has to change instead. You know the drivers; I do not.

NOT ASKED FOR
- Two faults in one recovery: only the last FaultEvent has a list in reexecuted, and the list also names operations that had not run before.
  A sentence in the documentation would do.
- A device that hangs for ever and is restored each time keeps more memory each time (2, 4, 6 buffers in three runs). That is safe and
  documented, but Runtime has no way to ask how much is kept.
- Cargo.toml names MIT or Apache-2.0, but the repository has no licence file, and it is public.

WHAT HELD: no wrong result and no unsafe use of memory in about 47,000 random schedules with one to three faults; no device outside the
allowed set was used in 7,050 runs with a fault; 66 kills left no damaged result.json. Keep that.

WHEN YOU ARE DONE, tell the owner: the branch and last commit, what you ran with its results, what you did not run, and where you did something
else than suggested. Chronos then tests that commit on Linux.

THE TESTS. They take less than a second. Two files with the same name.

=== crates/constellation-core/tests/chronos_report.rs ===

//! Faults reported by Chronos (T2, T3): a device that is only out of
//! memory, and a device that fails while its memory is freed.

mod common;

use common::*;
use constellation_core::device::{Completion, CompletionStatus};
use constellation_core::{
    BufferHandle, Device, DeviceId, DeviceInfo, DeviceKind, Error, GraphBuilder, NodeId, Result,
    RunOptions, RuntimeConfig, Shape, Submission, Ticket,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// `oom_waits`: so many completions report out of memory, from the first.
/// `lost_waits`: so many calls of `wait` fail with out of memory themselves,
/// so the launch stays in the queue.
/// `bad_frees`: so many calls of `free` report a device error.
struct Scripted {
    inner: Arc<dyn Device>,
    oom_waits: AtomicU32,
    lost_waits: AtomicU32,
    bad_frees: AtomicU32,
    live: AtomicU32,
}

fn take(n: &AtomicU32) -> bool {
    n.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |v| v.checked_sub(1))
        .is_ok()
}

impl Scripted {
    fn new(oom_waits: u32, lost_waits: u32, bad_frees: u32) -> Arc<Scripted> {
        Arc::new(Scripted {
            inner: ref_dev("scripted", DeviceKind::Cpu, 0),
            oom_waits: AtomicU32::new(oom_waits),
            lost_waits: AtomicU32::new(lost_waits),
            bad_frees: AtomicU32::new(bad_frees),
            live: AtomicU32::new(0),
        })
    }
}

impl Device for Scripted {
    fn info(&self) -> &DeviceInfo {
        self.inner.info()
    }
    fn alloc(&self, bytes: u64) -> Result<BufferHandle> {
        let b = self.inner.alloc(bytes)?;
        self.live.fetch_add(1, Ordering::SeqCst);
        Ok(b)
    }
    fn free(&self, b: BufferHandle) -> Result<()> {
        if take(&self.bad_frees) {
            return Err(Error::device("scripted", "lost while freeing"));
        }
        self.inner.free(b)?;
        self.live.fetch_sub(1, Ordering::SeqCst);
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
        let oom = Error::OutOfMemory {
            device: "scripted".into(),
            requested: 1 << 20,
        };
        if take(&self.lost_waits) {
            return Err(oom);
        }
        let mut c = self.inner.wait(t, d)?;
        if take(&self.oom_waits) {
            c.status = CompletionStatus::Failed(oom);
        }
        Ok(c)
    }
    fn synchronize(&self) -> Result<()> {
        self.inner.synchronize()
    }
    fn abandon(&self, t: Ticket) {
        self.inner.abandon(t)
    }
}

fn pinned_to_dev0(g: &constellation_core::Graph) -> RunOptions {
    let pinned: BTreeMap<NodeId, DeviceId> = g.nodes.iter().map(|n| (n.id, DeviceId(0))).collect();
    RunOptions {
        pinned,
        ..Default::default()
    }
}

/// Three operations in a row: all three wait in the queue at once.
fn chain() -> constellation_core::Graph {
    let mut g = GraphBuilder::new();
    let x = g.input("x", Shape::vector(64)).unwrap();
    let a = g.scale(x, 2.0).unwrap();
    let b = g.relu(a).unwrap();
    let c = g.scale(b, 0.5).unwrap();
    g.output(c).unwrap();
    g.build().unwrap()
}

#[test]
fn t2_out_of_memory_never_quarantines() {
    for failures in 1..=3 {
        let dev = Scripted::new(failures, 0, 0);
        let rt = runtime(
            vec![dev, ref_dev("cpu", DeviceKind::Cpu, 0)],
            RuntimeConfig::default(),
        );
        let g = chain();
        let inputs = inputs_for(&g);
        let r = rt.run_with(&g, &inputs, &pinned_to_dev0(&g)).unwrap();
        assert_matches_reference(&g, &inputs, &r.outputs);
        assert!(!r.report.faults.is_empty());
        for f in &r.report.faults {
            assert!(!f.sticky, "{failures} failed launches: {f:?}");
        }
        assert_eq!(rt.quarantined(), vec![], "{failures} failed launches");
    }
}

/// Passes at 0a79ab6 and has to go on passing: a repair of T2 that never
/// gives up on the device would loop here for ever.
#[test]
fn t2_guard_a_wait_that_keeps_failing_ends() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let dev = Scripted::new(0, u32::MAX, 0);
        let rt = runtime(
            vec![dev, ref_dev("cpu", DeviceKind::Cpu, 0)],
            RuntimeConfig::default(),
        );
        let g = chain();
        let inputs = inputs_for(&g);
        let r = rt.run_with(&g, &inputs, &pinned_to_dev0(&g)).unwrap();
        assert_matches_reference(&g, &inputs, &r.outputs);
        tx.send(()).unwrap();
    });
    rx.recv_timeout(Duration::from_secs(20))
        .expect("the run did not end, or failed");
}

#[test]
fn t3_a_device_error_from_free_is_a_device_fault() {
    let dev = Scripted::new(0, 0, 1);
    let rt = runtime(
        vec![dev.clone(), ref_dev("cpu", DeviceKind::Cpu, 0)],
        RuntimeConfig::default(),
    );
    let g = branches(2, 64);
    let inputs = inputs_for(&g);
    let r = rt.run_with(&g, &inputs, &pinned_to_dev0(&g)).unwrap();
    // The outputs were complete before the memory was freed.
    assert_matches_reference(&g, &inputs, &r.outputs);
    assert_eq!(rt.quarantined(), vec![DeviceId(0)]);
    assert_eq!(r.report.faults.len(), 1, "{:?}", r.report.faults);
    assert!(r.report.faults[0].sticky);
}

#[test]
fn t3_memory_whose_free_failed_is_not_forgotten() {
    let dev = Scripted::new(0, 0, 1);
    let rt = runtime(
        vec![dev.clone(), ref_dev("cpu", DeviceKind::Cpu, 0)],
        RuntimeConfig::default(),
    );
    let g = branches(2, 64);
    let inputs = inputs_for(&g);
    rt.run_with(&g, &inputs, &pinned_to_dev0(&g)).unwrap();
    rt.restore(DeviceId(0)).unwrap();
    rt.run(&g, &inputs).unwrap();
    assert_eq!(dev.live.load(Ordering::SeqCst), 0, "buffers still held");
}

=== crates/constellation-computemesh/tests/chronos_report.rs ===

//! Faults reported by Chronos (T4, T5): what `out/result.json` says when a
//! value has no JSON form, and when an attempt fails in a used folder.

use constellation_computemesh::{TaskEnv, TaskSummary, run_task};
use constellation_core::testing::RefDevice;
use constellation_core::{DeviceKind, Graph, GraphBuilder, Result, Runtime, RuntimeConfig, Shape};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cst-chronos-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `y = x * 1e30`: 1e20 overflows to infinity.
fn graph() -> Graph {
    let mut b = GraphBuilder::new();
    let x = b.input("x", Shape::vector(2)).unwrap();
    let y = b.scale(x, 1e30).unwrap();
    b.name(y, "y").unwrap();
    b.output(y).unwrap();
    b.build().unwrap()
}

fn task(dir: &Path, inputs: &str) -> Result<TaskSummary> {
    std::fs::write(dir.join("graph.json"), graph().to_json().unwrap()).unwrap();
    std::fs::write(dir.join("inputs.json"), inputs).unwrap();
    let dev = RefDevice::new("cpu", DeviceKind::Cpu, Duration::ZERO).arc();
    let rt = Runtime::from_devices(vec![dev], Vec::new(), RuntimeConfig::default()).unwrap();
    run_task(
        &rt,
        &dir.join("graph.json"),
        &dir.join("inputs.json"),
        &dir.join("out"),
        &TaskEnv::default(),
    )
}

/// The file must not claim success for an attempt that failed.
fn claims_success(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("out/result.json"))
        .is_ok_and(|s| serde_json::from_str::<serde_json::Value>(&s).unwrap()["ok"] == true)
}

#[test]
fn t4_a_result_that_says_ok_can_be_read_back() {
    let dir = scratch("inf");
    let s = task(&dir, r#"{"x": [1.0, 1e20]}"#).unwrap();
    let text = std::fs::read_to_string(dir.join("out/result.json")).unwrap();
    if claims_success(&dir) {
        let back: TaskSummary = serde_json::from_str(&text).expect("a result that says ok");
        assert_eq!(back.outputs, s.outputs);
    } else {
        assert!(!s.ok, "the file and the exit status must agree");
        assert!(s.error.unwrap().contains('y'), "name the output");
    }
}

#[test]
fn t5_a_failed_attempt_leaves_no_older_success() {
    let dir = scratch("bad-inputs");
    assert!(task(&dir, r#"{"x": [1.0, 2.0]}"#).unwrap().ok);
    assert!(claims_success(&dir));
    task(&dir, "not json").unwrap_err();
    assert!(!claims_success(&dir), "result.json of the attempt before");
}

#[test]
fn t5_a_failed_write_leaves_no_older_success() {
    let dir = scratch("bad-write");
    assert!(task(&dir, r#"{"x": [1.0, 2.0]}"#).unwrap().ok);
    // A folder in the way makes the write fail, as a full disk does.
    std::fs::create_dir(dir.join("out/result.tmp")).unwrap();
    task(&dir, r#"{"x": [1.0, 2.0]}"#).unwrap_err();
    assert!(!claims_success(&dir), "result.json of the attempt before");
}
```

## AI assistance

Claude Code ran the trials, wrote the tests and this text. No other agent has reviewed it. Constellation was not changed.
