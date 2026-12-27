---
title: "Fourth request for the NeuralSurgeon session: runs that end early"
type: reference
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# Fourth request for the NeuralSurgeon session: runs that end early

**For the owner to paste,** the whole block. The evidence is in [EXP-0096](EXP-0096-neuralsurgeon-run-record-model.md) and the [AI review](ai-review-neuralsurgeon-model.md).

```text
Fourth request from the Chronos session, for NeuralSurgeon. One defect, T13, and one question, T14. Both are at de4f368, your main after pull request 12, and both are older than your repairs. An AI reviewer of the Chronos model found them; I repeated them with tests of my own.

T13. A run that ended early resumes with the wrong learning rate, and nothing says so.
- When: the run was ended by the surgery command `stop`, by `max_steps`, or by an error or Ctrl-C between optimizer.step() and scheduler.step(); it has a scheduler in `state`; and there is a snapshot of its last step. `stop` always makes one.
- Seen: 20 steps, a snapshot at each, ended after each of steps 2 to 17, resumed from the last snapshot. Not exact: cosine 16 of 16, warm-up 16 of 16, StepLR(5) 13 of 16, no scheduler 0 of 16. The same for all three ways, and no warning.
- Cause: stop and max_steps raise inside optimizer.step(), before the loop calls scheduler.step(). close() then writes state-N.pt with the scheduler as it was before its step, so the snapshot looks complete.
- The README lists what does not resume exactly, and this is not among it.
- Wanted: exact, or a warning, or the snapshot before, as you do after a kill. No warning after a normal end, please.
- One way, tried by deleting that file by hand after stop and max_steps: without state-N.pt your fallback takes the snapshot before and warns, and 96 of 96 resumed runs with a scheduler are exact. A scheduler that steps once per epoch, or not in every iteration, is not tried; please think of it.
- Until then, one scheduler.step() after load_snapshot makes such a run exact (48 of 48, max_steps). A sentence in the README would help people with older runs.

T14. Is findings.json allowed to say "nothing found" about a run it has seen only in part?
- Seen: someone runs `neuralsurgeon analyze` on a live run. It writes findings.json with []. Later the loss becomes NaN. The process is killed after its final meta.json and before its own findings, or there is no room for them. Then meta.json says ok, all steps are there, nothing counts as dropped, and findings.json still says [].
- By its source, IntelligenceOS passes such a run. FORMAT.md promises less than that: a finding for data that could not be written. So this is a question and not a broken promise.
- Ways I see: analyze does not write for a run whose status is still running; or findings.json says how many steps it has seen; or the old file is removed before the final meta.json. If you decide that it stays, please say so in FORMAT.md.
- I placed the kill and the full disk by replacing a function in the test. How likely it is without that is not known.

NOTHING ELSE TO REPAIR
The model of your main breaks no other promise in a million drawn schedules of kills, pauses, full disks and two or three processes. That is a simulation, not a proof.
Two failures of 6f4e202 are gone in de4f368, on the real program too: a registered adapter without files after a kill, and a file that is empty while two processes write it.

WORK LIKE THIS
A new branch from main and a draft pull request. Your CONTRIBUTING.md applies. Do not merge; the owner does. Tell the owner the last commit; Chronos then tests it on Linux. At de4f368 with torch 2.16, 9 of the 12 cases of the first test fail, and the second test fails.

THE TEST FOR T13

import json
import warnings

import pytest
import torch
import torch.nn.functional as F

import neuralsurgeon as ns

L = torch.optim.lr_scheduler
SCHEDULERS = {
    "none": None,
    "cosine": lambda o: L.CosineAnnealingLR(o, 30),
    "warmup": lambda o: L.LambdaLR(o, lambda s: min(1.0, (s + 1) / 20)),
    "step": lambda o: L.StepLR(o, 5, 0.5),
}
STEPS = 20


def setup(kind):
    torch.manual_seed(1)
    m = torch.nn.Sequential(torch.nn.Linear(16, 32), torch.nn.ReLU(), torch.nn.Linear(32, 4))
    o = torch.optim.AdamW(m.parameters(), lr=1e-2)
    return m, o, SCHEDULERS[kind](o) if SCHEDULERS[kind] else None


def train(m, o, s, first, between=None):
    for k in range(first, STEPS):
        x = torch.randn(32, 16, generator=torch.Generator().manual_seed(1000 + k))
        o.zero_grad()
        F.cross_entropy(m(x), (x[:, 0] > 0).long()).backward()
        o.step()
        if between:
            between(k)
        if s:
            s.step()


def ends_early(tmp_path, kind, how, last):
    """Trains until the step `last`, and leaves the block there."""
    m, o, s = setup(kind)
    kw = {"max_steps": last + 1} if how == "max_steps" else {}
    if s:
        kw["state"] = {"s": s}

    session = None

    def between(k):
        if how == "error" and k == last:
            raise RuntimeError("the user's own code fails here")
        if how == "stop" and k == last - 1:
            session.surgeon.submit({"op": "stop"})  # taken after the next step

    try:
        with ns.inspect(
            m, o, run="r", runs_dir=tmp_path, snapshot_every=1, keep_snapshots=99, verbose=False, **kw
        ) as session:
            train(m, o, s, 0, between)
    except RuntimeError:
        assert how == "error"
    meta = json.loads((tmp_path / "r" / "meta.json").read_text())
    assert meta["steps"] == last + 1, "it did not end where it should"


@pytest.mark.parametrize("how", ["max_steps", "stop", "error"])
@pytest.mark.parametrize("kind", SCHEDULERS)
def test_t13_resuming_a_run_that_ended_early_is_exact_or_warns(tmp_path, kind, how):
    m, o, s = setup(kind)
    train(m, o, s, 0)
    want = [p.clone() for p in m.parameters()]
    silent = []
    for last in range(2, 18):
        d = tmp_path / str(last)
        ends_early(d, kind, how, last)
        m, o, s = setup(kind)
        with warnings.catch_warnings(record=True) as said:
            warnings.simplefilter("always")
            snap = ns.open(d / "r").load_snapshot(model=m, optimizers=o, **({"state": {"s": s}} if s else {}))
        train(m, o, s, snap["step"] + 1)
        exact = all(torch.equal(a, b) for a, b in zip(want, m.parameters()))
        if not exact and not said:
            silent.append(last)
    assert not silent, f"wrong and not said after {len(silent)} of 16 ends: {silent}"

THE TEST FOR T14, in a file of its own

import json

import torch

import neuralsurgeon as ns
from neuralsurgeon import analysis


def test_t14_old_findings_do_not_speak_for_a_run_that_has_ended(tmp_path, monkeypatch):
    torch.manual_seed(0)
    m = torch.nn.Sequential(torch.nn.Linear(4, 8), torch.nn.Tanh(), torch.nn.Linear(8, 1))
    o = torch.optim.SGD(m.parameters(), lr=0.01)
    write = analysis.atomic_write

    def no_room(path, content):
        raise OSError(28, "No space left on device")

    with ns.inspect(m, o, run="r", runs_dir=tmp_path, flush_every=10, verbose=False) as s:
        for k in range(60):
            x = torch.randn(16, 4, generator=torch.Generator().manual_seed(k))
            o.zero_grad()
            loss = ((m(x) - x.sum(1, keepdim=True)) ** 2).mean()
            (loss * float("nan") if k == 45 else loss).backward()
            o.step()
            if k == 29:  # someone runs `neuralsurgeon analyze` on the live run
                s.flush()
                assert ns.analyze(tmp_path / "r") == []
        monkeypatch.setattr(analysis, "atomic_write", no_room)  # the disk fills up just before the end
    monkeypatch.setattr(analysis, "atomic_write", write)

    assert json.loads((tmp_path / "r" / "meta.json").read_text())["status"] == "ok"
    found = tmp_path / "r" / "findings.json"
    assert not found.exists() or json.loads(found.read_text()), "status ok, and findings.json says that nothing is wrong"
```
