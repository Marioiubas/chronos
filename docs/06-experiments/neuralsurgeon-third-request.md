---
title: "Third request for the NeuralSurgeon session: leftover gradients"
type: reference
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# Third request for the NeuralSurgeon session: leftover gradients

**For the owner to paste,** the whole block. The evidence is in [EXP-0094](EXP-0094-neuralsurgeon-two-optimizers-linux.md).

```text
Third request from the Chronos session, for NeuralSurgeon. T10 is repaired. Two narrower cases of the same kind are still silent, T11 and T12, and there are two sentences for the documentation.

T10 HOLDS ON LINUX
Tested: 4ca0d92, and it merged with 00092c3 (no conflict; the merge was only local).
- Suites: 329 passed, 0 failed; with torch 2.1.2, 279 passed, 0 failed. ruff, mypy and the zoo pass. T1, T3, T4, T5, T8 and T9 hold as before.
- 952 random training loops with two or three optimizers, resumed from every snapshot: when every iteration has the same steps, 2,739 of 2,739 are
  exact. Recording never changed a training.
- On the merge one test fails, test_l2_l3_the_lab_is_clean. It comes from claude/friendly-thompson-co74i6 and passes there at 581eeaf. Nothing to do.
Not done here: a GPU, macOS, closures and gradient scalers beyond your own tests, your CI (I have no access to it), and a review by another agent.

T11. A GAN whose generator adds up its gradients over several iterations resumes wrongly, and nothing says so.
- Seen at 4ca0d92: the discriminator steps in each iteration; the generator has a backward pass of its own in each iteration and steps in every
  fourth. Resuming is not exact from 18 of 24 snapshots, and load_snapshot does not warn. Silent too before your repair.
- Cause: _held_grads() is taken at the first backward pass after the first optimizer's step. Here that is the generator's own backward pass of the
  same iteration, so what it adds is missing. I tried it: with the generator's gradients of the end of the iteration put back by hand, 23 of 23 are
  exact; as loaded, 5 of 23.
- The README says of such a loop: "Snapshots of iterations in which it did not step are not in doubt." They are.
- Wanted: exact, or a warning. As with the steps, nothing may tell whether a backward pass ends one iteration or begins the next; then a warning is
  right. Please keep plain accumulation, several backward passes and then all the steps, exact and without a warning, as it is now.

T12. After a kill, the newest snapshot can lack leftover gradients, and nothing says so.
- Seen at 4ca0d92: a GAN that clears each optimizer's gradients right after its step, so the generator's backward pass leaves some in the
  discriminator. When the run is not killed, all snapshots are exact. After a kill, the newest one is not, 10 of 10; the one before it is exact.
- Cause: the gradients are only in state-N.pt, which is written at the next step. When that file is missing, load_snapshot does not mention it.
- Wanted: exact, or a warning, or an older snapshot, as you do for a scheduler. No warning where no gradients are left over, please.

TWO SENTENCES FOR THE DOCUMENTATION, no code needed. Both are about one optimizer, and older than your repairs.
- If scheduler.step() is also called in iterations in which the optimizer does not step (gradients added up over 4 batches, the scheduler stepped
  after each), resuming is not exact: 11 of 12. The state file has the scheduler's state from just before the next optimizer step.
- With one optimizer, gradients that are never cleared are not saved: 23 of 24 not exact. With several they are.

WORK LIKE THIS
More commits on pull request 12, or a new branch and a draft pull request if the owner has merged it by then. Your CONTRIBUTING.md applies. Do not
merge; the owner does. Tell the owner the last commit; Chronos then tests it on Linux. The two tests below fail at 4ca0d92, with torch 2.16 and 2.1.

THE TEST FOR T11

import warnings

import torch

import neuralsurgeon as ns

N = 24


def setup():
    torch.manual_seed(1)
    m = torch.nn.ModuleDict({"d": torch.nn.Linear(8, 1), "g": torch.nn.Linear(4, 8)})
    return m, torch.optim.AdamW(m["d"].parameters(), lr=1e-2), torch.optim.AdamW(m["g"].parameters(), lr=1e-2)


def train(m, d, g, first, stop, every=4):
    """A GAN. The discriminator steps in each iteration; the generator adds up the gradients of `every` iterations."""
    for k in range(first, stop):
        r = torch.Generator().manual_seed(1000 + k)
        real, z = torch.randn(16, 8, generator=r) + 1, torch.randn(16, 4, generator=r)
        d.zero_grad()
        (m["d"](m["g"](z).detach()).sigmoid().mean() - m["d"](real).sigmoid().mean()).backward()
        d.step()
        (-m["d"](m["g"](z)).sigmoid().mean()).backward()
        if k % every == every - 1:
            g.step()
            g.zero_grad()


def test_t11_a_generator_that_accumulates_is_exact_or_told(tmp_path):
    m, d, g = setup()
    with ns.inspect(m, [d, g], run="r", runs_dir=tmp_path, snapshot_every=1, keep_snapshots=99, verbose=False):
        train(m, d, g, 0, N)
    want = [p.clone() for p in m.parameters()]
    silent = []
    for snap in range(N):
        m, d, g = setup()
        with warnings.catch_warnings(record=True) as told:
            warnings.simplefilter("always")
            ns.open(tmp_path / "r").load_snapshot(snap, model=m, optimizers=[d, g])
        train(m, d, g, snap + 1, N)
        exact = all(torch.equal(a, b) for a, b in zip(m.parameters(), want))
        if not exact and not any("optimizer" in str(w.message) for w in told):
            silent.append(snap)
    assert silent == []

THE TEST FOR T12, in a file of its own

import shutil
import warnings

import torch

import neuralsurgeon as ns

N = 12


def setup():
    torch.manual_seed(1)
    m = torch.nn.ModuleDict({"d": torch.nn.Linear(8, 1), "g": torch.nn.Linear(4, 8)})
    return m, torch.optim.AdamW(m["d"].parameters(), lr=1e-2), torch.optim.AdamW(m["g"].parameters(), lr=1e-2)


def train(m, d, g, first, stop, after=lambda k: None):
    """A GAN that clears the gradients after each step: the generator's backward pass leaves some in d."""
    for k in range(first, stop):
        r = torch.Generator().manual_seed(1000 + k)
        real, z = torch.randn(16, 8, generator=r) + 1, torch.randn(16, 4, generator=r)
        (m["d"](m["g"](z).detach()).sigmoid().mean() - m["d"](real).sigmoid().mean()).backward()
        d.step()
        d.zero_grad()
        (-m["d"](m["g"](z)).sigmoid().mean()).backward()
        g.step()
        g.zero_grad()
        after(k)


def test_t12_gradients_missing_after_a_kill_are_told(tmp_path):
    m, d, g = setup()
    with ns.inspect(m, [d, g], run="r", runs_dir=tmp_path, snapshot_every=1, keep_snapshots=99, verbose=False) as s:
        s._write_live_meta()
        # what a kill at the end of iteration k leaves on the disk
        train(m, d, g, 0, N, after=lambda k: shutil.copytree(tmp_path / "r", tmp_path / f"killed-{k}"))
    want = [p.clone() for p in m.parameters()]
    silent = []
    for k in range(1, N - 1):  # after iteration 0 there is no snapshot yet
        m, d, g = setup()
        with warnings.catch_warnings(record=True) as told:
            warnings.simplefilter("always")
            snap = ns.open(tmp_path / f"killed-{k}").load_snapshot(k, model=m, optimizers=[d, g])["step"]
        train(m, d, g, snap + 1, N)
        exact = all(torch.equal(a, b) for a, b in zip(m.parameters(), want))
        if not exact and not told:
            silent.append(k)
    assert silent == []
```
