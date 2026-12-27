---
title: "Repair request for the NeuralSurgeon session"
type: reference
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# Repair request for the NeuralSurgeon session

**For the owner to paste,** the whole block. The trials are in [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md). The tests at the end were run on 2026-12-27, on Linux with torch 2.16 for
the CPU. At `6f4e202` all 11 fail. At `ceaeebe`, the newest commit of `claude/friendly-thompson-co74i6`, 10 fail: one race did not happen in its six tries, and T9 fails there only because the test uses the old `promote()`.

```text
Repair request from the Chronos session, for NeuralSurgeon main at 6f4e202. The owner has accepted it (Chronos ADR-0073).
Chronos found these faults by hand on Linux x86_64, Python 3.13, torch 2.16 CPU. You own the repair: the causes below are what I read and
tried, and the ways to repair are suggestions. If you disagree with one, say so instead of changing it.

WORK LIKE THIS
- T1 to T5: a new branch from main and a draft pull request. T8 and T9: where personalize/ is being rewritten,
  claude/friendly-thompson-co74i6. Do not push to main and do not merge; the owner does.
- Put the tests at the end in first and see them fail. Do not weaken them. If one asks for the wrong thing, tell the owner why.
- Your CONTRIBUTING.md applies: ruff, mypy, the whole suite, the zoo, a line in CHANGELOG.md for each repair.

T1, THE MOST SERIOUS. A training resumed with a scheduler goes on with the wrong learning rate, and nothing says so.
- Seen: load_snapshot(k, model=, optimizers=, state={"sched": s}) and then training from k+1, compared with the uninterrupted run.
  CosineAnnealingLR: wrong from 36 of 36 snapshots, to the end of the run. Warm-up with LambdaLR: 36 of 36, for one step.
  StepLR(7): from the snapshots just after which the rate changes, to the end. Without a scheduler all 36 are exact, bit for bit.
- Cause: step-k.pt is written inside optimizer.step(), so its param_groups have the rate from before scheduler.step(). The scheduler's
  state goes into state-k.pt one step later. Loading a scheduler does not write its rate into the optimizer.
- Tried in a scratch copy: save every param_groups value except "params" in state-k.pt too, and put them back after the optimizer is loaded.
  All four schedulers of the test are then exact. The rate alone is not enough for OneCycleLR, which changes the momentum.
  test_store, test_safety and test_timetravel gave the same result with and without it.
- Replay is affected in the same way, through restore(). bisect's check of one step does not see it, because the first loss is still right.
- Decide what happens with snapshots that exist already: put the rate back from the scheduler's own state, or warn.

T2. verify() says "exact" when it compared nothing.
- Seen: train_step returns no loss, batch_at gives the wrong data: VerifyResult(exact: 0 losses compared).
- It should say no_reference, or something new, whenever compared is 0. See whether bisect's first check has the same gap.

T3. A run with missing data can look healthy.
- Seen: disk full during steps 20 to 39 of 60. The run is "ok" with 60 steps, 20 are missing, dropped_records is 0, findings are []. With
  room on the disk the same run gets a loss_dynamics warning. IntelligenceOS passes a run that is "ok" without findings (read there).
- Cause: RunWriter._worker prints "failed to write data" and goes on. close() writes meta.json before the last batches are written.
- Wanted: the lost steps are counted in the record, also when the last batch fails, and a run with lost data does not come out as healthy, for
  example through a finding of severity warning. The same for batches dropped because the queue is full. Training should not stop for it.
- Also seen: on a full disk add_event raises inside the training and ends it, although the comments say recording never does that.

T4. Two processes that start a run of the same name at the same moment share one directory.
- Seen in 9 of 24 pairs. In the 7 looked at, all rows of one run were gone; in 1 of them both programs ended normally.
- Cause: Session.__init__ picks a free name, and RunWriter makes the directory later with exist_ok=True. Default names hold only the
  second, so a sweep can meet this. Making the directory must be what claims the name. distributed.setup picks its group in the same way.

T5. Two processes that register an adapter at the same moment.
- Seen in 12 of 12 pairs: one fails with FileNotFoundError on filehash.json.tmp, and its adapter is not registered. atomic_write uses the same
  temporary name in every process.
- Seen in 9 of 12 pairs whose digests were cached: both become version 1 of the name, so name@1 finds only one.
- Cause: the lock in tune/registry.py is a threading.Lock, and register() reads the highest version and writes its record in two steps.

T8. personalize, add_artifact: killed during copyfile, the half copy keeps the final name, and adding the same file is refused each time.
- Seen in 3 of 3 with a real kill. Copy to a temporary name, check the digest, rename. Repair or replace a copy that does not match.

T9. personalize, Deployments.rollback fails if the candidate to return to was itself reached by a rollback.
- Seen on main: promote A, promote B, rollback, promote C, rollback: KeyError, and C stays deployed.
- Read, not tried, on ceaeebe: recorded = next(r.get("candidate_digest") for r in reversed(h) if r["candidate"] == prev) finds the rollback row,
  which has no digest, so it would say that the identity changed. Write a test for the new promote(); the one below fits only main.
- Also seen on main: promote A, B, C and roll back three times. The third fails with KeyError. Say in a test what should happen there.

NOT ASKED FOR
- experiment() killed with record=False leaves nothing of the finished arms. That is worth a sentence in its documentation.
- Nothing is synced to the disk, so loss of power is not covered. FORMAT.md promises only kills. A sentence would help here too.
- A changed bit in a snapshot is usually not noticed (refused in 4 of 200 cases; in 59 the weights changed).

WHAT HELD: 54 kills left no damaged file, and the fallback to an older snapshot worked with its warning. Keep that.

WHEN YOU ARE DONE, tell the owner: the branch and last commit, what you ran with its results, what you did not run, and where you did something
else than suggested. Chronos then tests that commit on Linux.

THE TESTS, for example as tests/test_chronos_report.py. They take about a minute. Make them quicker if you like, as long as they still
fail at 6f4e202. test_t5[warm] is a race and can pass by luck.

import json
import subprocess
import sys
from pathlib import Path

import pytest
import torch
import torch.nn.functional as F

import neuralsurgeon as ns
from neuralsurgeon.recorder import Session
from neuralsurgeon.store import RunWriter

L = torch.optim.lr_scheduler
SCHEDULERS = {
    "step": lambda o: L.StepLR(o, 7, 0.5),
    "cosine": lambda o: L.CosineAnnealingLR(o, 40),
    "warmup": lambda o: L.LambdaLR(o, lambda s: min(1.0, (s + 1) / 20)),
    "onecycle": lambda o: L.OneCycleLR(o, 1e-3, total_steps=60),
}


def setup(kind=None):
    torch.manual_seed(1)
    m = torch.nn.Sequential(torch.nn.Linear(16, 64), torch.nn.ReLU(), torch.nn.Linear(64, 4))
    o = torch.optim.AdamW(m.parameters(), lr=1e-3)
    return m, o, SCHEDULERS[kind](o) if kind else None


def batch(k):
    x = torch.randn(32, 16, generator=torch.Generator().manual_seed(1000 + k))
    return x, (x[:, 0] > 0).long()


def train(m, o, s, first, stop):
    for k in range(first, stop):
        x, y = batch(k)
        loss = F.cross_entropy(m(x), y)
        o.zero_grad()
        loss.backward()
        o.step()
        if s:
            s.step()


@pytest.mark.parametrize("kind", SCHEDULERS)
def test_t1_resuming_with_a_scheduler_is_exact(tmp_path, kind):
    m, o, s = setup(kind)
    with ns.inspect(
        m, o, run="r", runs_dir=tmp_path, snapshot_every=1, keep_snapshots=99, state={"s": s}, verbose=False
    ):
        train(m, o, s, 0, 30)
    want = [p.clone() for p in m.parameters()]
    wrong = []
    for snap in range(2, 28):
        m, o, s = setup(kind)
        ns.open(tmp_path / "r").load_snapshot(snap, model=m, optimizers=o, state={"s": s})
        train(m, o, s, snap + 1, 30)
        if not all(torch.equal(a, b) for a, b in zip(m.parameters(), want)):
            wrong.append(snap)
    assert wrong == []


def test_t2_verify_does_not_say_exact_when_it_compared_nothing(tmp_path):
    m, o, _ = setup()
    with ns.inspect(m, o, run="r", runs_dir=tmp_path, snapshot_every=1, keep_snapshots=99, verbose=False):
        train(m, o, None, 0, 6)

    def step_without_loss(m, o, b):
        o.zero_grad()
        F.cross_entropy(m(b[0]), b[1]).backward()
        o.step()

    r = ns.Replay(tmp_path / "r", m, o, step_without_loss, lambda k: batch(k + 500)).verify(1, 4)
    assert r.compared == 0 and r.status != "exact"


def test_t3_a_batch_that_could_not_be_written_is_in_the_record(tmp_path, monkeypatch):
    real, n = RunWriter._write_batch, []

    def full_disk(self, *a):
        n.append(1)
        if len(n) in (2, 3):
            raise OSError(28, "No space left on device")
        real(self, *a)

    monkeypatch.setattr(RunWriter, "_write_batch", full_disk)
    m, o, _ = setup()
    with ns.inspect(m, o, run="r", runs_dir=tmp_path, flush_every=10, verbose=False):
        train(m, o, None, 0, 60)
    r = ns.open(tmp_path / "r")
    assert r.meta["dropped_records"]["steps"] == 60 - len(r.scalar("loss")[0])


def test_t4_two_sessions_never_share_a_directory(tmp_path):
    a, b = (Session(*setup()[:2], run="job", runs_dir=tmp_path, verbose=False) for _ in range(2))
    a.start()
    b.start()
    a.close()
    b.close()
    assert a.path != b.path


REGISTER = """import sys
from neuralsurgeon.tune import adapters as A, registry as R
r = R.Registry(sys.argv[1])
if sys.argv[3] == 'warm': A.adapter_hash(sys.argv[2], 'b', r)
print('ready', flush=True); input()
print(A.register(sys.argv[2], name='bot', registry=r)['version'])
"""


@pytest.mark.parametrize("cache", ["cold", "warm"])
def test_t5_adapters_registered_at_once_get_their_own_versions(tmp_path, cache):
    bad = []
    for t in range(6):
        ps = []
        for i in range(2):
            d = tmp_path / f"{t}-src{i}"
            d.mkdir()
            (d / "adapter_config.json").write_text("{}")
            (d / "adapter_model.safetensors").write_bytes(f"w{i}".encode() * 1000)
            (d / "neuralsurgeon.json").write_text(json.dumps({"base_id": "b", "meta": {}}))
            ps.append(
                subprocess.Popen(
                    [sys.executable, "-c", REGISTER, str(tmp_path / f"{t}-home"), str(d), cache],
                    stdin=-1,
                    stdout=-1,
                    stderr=-1,
                    text=True,
                )
            )
            if cache == "warm":
                ps[-1].stdout.readline()
        if cache == "cold":
            for p in ps:
                p.stdout.readline()
        for p in ps:
            p.stdin.write("\n")
            p.stdin.flush()
        got = sorted(p.communicate()[0].strip() for p in ps)
        if got != ["1", "2"]:
            bad.append(got)
    assert bad == []


def test_t8_an_interrupted_artifact_copy_can_be_repeated(tmp_path, monkeypatch):
    import shutil

    from neuralsurgeon.personalize.registry import Registry

    src = tmp_path / "a.bin"
    src.write_bytes(b"x" * 1000)

    def killed(s, d, **k):
        Path(d).write_bytes(b"x" * 10)
        raise KeyboardInterrupt

    reg = Registry(tmp_path / "reg")
    with monkeypatch.context() as mp:
        mp.setattr(shutil, "copyfile", killed)
        with pytest.raises(KeyboardInterrupt):
            reg.add_artifact(src)
    assert reg.artifact_path(reg.add_artifact(src)).read_bytes() == src.read_bytes()


def test_t9_a_second_rollback_works(tmp_path):
    from neuralsurgeon.personalize import registry as R

    reg = R.Registry(tmp_path)
    dep = R.Deployments(reg)
    base = reg.add_base(R.BaseIdentity("m", "r", "sha256:0"))
    ids = {
        n: reg.add(R.InterventionSpec(name=n, kind="none", base_id=base, base_weights_digest="sha256:0", producer="p"))
        for n in "ABC"
    }

    def promote(n):
        d = R.sha256_file(reg.manifest_path(ids[n]))
        dep.promote(
            "x",
            ids[n],
            {"outcome": "accept", "decision_digest": "d", "subjects": [{"digest": d}]},
            R.Approval("someone", d, "d", "r"),
        )

    promote("A")
    promote("B")
    dep.rollback("x", "someone", "r")
    promote("C")
    dep.rollback("x", "someone", "r")
    assert dep.current("x") == ids["A"]
```

## Limits

Trials on one machine, without a GPU. The tests for T3 and T8 replace a real fault with one placed in Python; the trials used a full disk and a real kill. The scratch repair of T1 was tried with three of NeuralSurgeon's test files, not with
the whole suite. In those, `test_replay_example_runs` failed with and without it, because the examples had not been copied. No other agent has reviewed this request.
